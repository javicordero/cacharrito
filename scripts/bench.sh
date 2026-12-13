#!/usr/bin/env bash
# Cacharrito benchmark harness for Linux / WSL Arch.
#
# Measures the same metric names as scripts/bench.ps1: incremental (and optional cold)
# cargo build time, debug binary size, test results per target, and idle startup via
# "cacharrito --list-scenes --json" (wall time, peak RSS, CPU). Writes a markdown table and a
# CSV that can be compared with --compare.
#
# The startup path is the headless CLI scene listing: no window, no frames, so GPU time,
# frame pacing and key-to-screen latency are reported as not measurable.
#
# Usage: bash scripts/bench.sh [options]
#   --label NAME          artifact name (default: current)
#   --runs N              recorded startup runs (default: 10)
#   --warmup N            warmup startup runs (default: 2)
#   --out-dir DIR         artifact directory (default: target/bench)
#   --cold-target DIR     also run a cold build with CARGO_TARGET_DIR=DIR (expensive)
#   --compare FILE.csv    previous run CSV: add previous/delta/delta%% columns
#   --skip-build          do not run cargo build
#   --skip-tests          do not run cargo test
#   --skip-startup        do not run the startup measurements
#   -h, --help            show this help
#
# /usr/bin/time -v (GNU time) is used for startup memory when available; otherwise the
# script falls back to polling /proc, which can miss the peak of a ~20 ms process.

set -u

repo_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)
label=current
runs=10
warmup=2
out_dir=
cold_target=
compare=
skip_build=0
skip_tests=0
skip_startup=0

usage() {
    sed -n '3,30p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while (( $# )); do
    case $1 in
        --label)        label=${2:?--label needs a value}; shift 2 ;;
        --label=*)      label=${1#*=}; shift ;;
        --runs)         runs=${2:?--runs needs a value}; shift 2 ;;
        --runs=*)       runs=${1#*=}; shift ;;
        --warmup)       warmup=${2:?--warmup needs a value}; shift 2 ;;
        --warmup=*)     warmup=${1#*=}; shift ;;
        --out-dir)      out_dir=${2:?--out-dir needs a value}; shift 2 ;;
        --out-dir=*)    out_dir=${1#*=}; shift ;;
        --cold-target)  cold_target=${2:?--cold-target needs a value}; shift 2 ;;
        --cold-target=*) cold_target=${1#*=}; shift ;;
        --compare)      compare=${2:?--compare needs a value}; shift 2 ;;
        --compare=*)    compare=${1#*=}; shift ;;
        --skip-build)   skip_build=1; shift ;;
        --skip-tests)   skip_tests=1; shift ;;
        --skip-startup) skip_startup=1; shift ;;
        -h|--help)      usage; exit 0 ;;
        *) printf 'bench.sh: unknown option: %s\n' "$1" >&2; exit 2 ;;
    esac
done

cd -- "$repo_dir" || exit 1
[[ -n $out_dir ]] || out_dir="$repo_dir/target/bench"
mkdir -p -- "$out_dir"
stamp=$(date +%Y%m%d-%H%M%S)
rows_file=$(mktemp)
trap 'rm -f "$rows_file"' EXIT

add_row() {
    local metric=$1 value=${2-} unit=${3-} n=${4-} notes=${5-}
    notes=${notes//$'\t'/ }
    notes=${notes//$'\n'/ }
    printf '%s\t%s\t%s\t%s\t%s\n' "$metric" "$value" "$unit" "$n" "$notes" >>"$rows_file"
}

now_ns() { date +%s%N; }
elapsed_s() { awk -v a="$1" -v b="$2" 'BEGIN { printf "%.2f", (b - a) / 1000000000 }'; }

stats() { # stats FILE -> "mean median min max"
    sort -n "$1" | awk '
        { a[NR] = $1; s += $1 }
        END {
            if (NR == 0) { print "n/a n/a n/a n/a"; exit }
            m = (NR % 2) ? a[(NR + 1) / 2] : (a[NR / 2] + a[NR / 2 + 1]) / 2
            printf "%.3f %.3f %.3f %.3f\n", s / NR, m, a[1], a[NR]
        }'
}

echo "== Cacharrito bench ($label) in $repo_dir"

# --- environment -------------------------------------------------------------------------
add_row env.platform linux "" "" "$(uname -sr)"
cpu_name=$(awk -F': ' '/model name/ { print $2; exit }' /proc/cpuinfo 2>/dev/null || true)
[[ -n ${cpu_name-} ]] && add_row env.cpu "$cpu_name"
mem_bytes=$(awk '/MemTotal/ { print $2 * 1024; exit }' /proc/meminfo 2>/dev/null || true)
[[ -n ${mem_bytes-} ]] && add_row env.ram_bytes "$mem_bytes" B
add_row env.rustc "$(rustc --version 2>&1 | head -n1)"
add_row env.cargo "$(cargo --version 2>&1 | head -n1)"
git_rev=$(git rev-parse --short HEAD 2>/dev/null || true)
add_row env.git "${git_rev:-no-commit}"
if [[ -f Cargo.lock ]]; then
    lock_count=$(grep -c '^\[\[package\]\]' Cargo.lock || true)
    add_row lock.packages "${lock_count:-0}" packages 1 "Cargo.lock [[package]] entries"
fi

# --- build -------------------------------------------------------------------------------
if (( skip_build == 0 )); then
    echo "== cargo build --workspace (incremental)"
    build_note=
    [[ -d target/debug ]] || build_note=" (fresh target dir: effectively cold)"
    t0=$(now_ns)
    cargo build --workspace 2>&1 | tee "$out_dir/build-$stamp.log"
    code=${PIPESTATUS[0]}
    t1=$(now_ns)
    add_row build.incremental_s "$(elapsed_s "$t0" "$t1")" s 1 "cargo build --workspace; exit $code$build_note"
    if [[ -n $cold_target ]]; then
        mkdir -p -- "$cold_target"
        echo "== cargo build --workspace (cold, CARGO_TARGET_DIR=$cold_target)"
        t0=$(now_ns)
        CARGO_TARGET_DIR="$cold_target" cargo build --workspace 2>&1 | tee "$out_dir/build-cold-$stamp.log"
        code=${PIPESTATUS[0]}
        t1=$(now_ns)
        add_row build.cold_s "$(elapsed_s "$t0" "$t1")" s 1 "cold cargo build --workspace into $cold_target; exit $code"
    fi
fi

# --- binary size -------------------------------------------------------------------------
binary="$repo_dir/target/debug/cacharrito"
if [[ -f $binary ]]; then
    add_row binary.size_bytes "$(stat -c %s -- "$binary")" B 1 "target/debug/cacharrito"
else
    add_row binary.size_bytes n/a B 0 "target/debug/cacharrito not found"
fi

# --- tests -------------------------------------------------------------------------------
if (( skip_tests == 0 )); then
    test_log="$out_dir/tests-$stamp.log"
    echo "== cargo test --workspace --no-fail-fast"
    t0=$(now_ns)
    cargo test --workspace --no-fail-fast 2>&1 | tee "$test_log"
    code=${PIPESTATUS[0]}
    t1=$(now_ns)
    add_row tests.exit_code "$code" "" 1 "cargo test --workspace --no-fail-fast in $(elapsed_s "$t0" "$t1") s"

    parsed=$(mktemp)
    awk '
        /^[[:space:]]+Running / {
            line = $0
            sub(/.*\(/, "", line)
            sub(/\).*/, "", line)
            n = split(line, parts, "/")
            t = parts[n]
            sub(/-[0-9a-f]+$/, "", t)
            cur = t
            next
        }
        /^[[:space:]]+Doc-tests / { cur = "doc-" $2; next }
        /^test result:/ {
            status = $3
            sub(/\.$/, "", status)
            if (cur == "") cur = "unknown"
            key[cur] = 1
            P[cur] = $4
            F[cur] = $6
            S[cur] = status
            next
        }
        /^error: could not compile/ {
            t = cur
            if (match($0, /\(test "[^"]+"\)/)) {
                s = substr($0, RSTART, RLENGTH)
                gsub(/.*"|".*/, "", s)
                t = s
            } else if (match($0, /`[^`]+`/)) {
                t = substr($0, RSTART + 1, RLENGTH - 2)
            }
            if (t == "") t = "unknown"
            if (!(t in S)) { key[t] = 1; P[t] = ""; F[t] = ""; S[t] = "compile-error" }
            next
        }
        END {
            for (k in key) print k "\t" P[k] "\t" F[k] "\t" S[k]
        }' "$test_log" | sort -u >"$parsed"

    while IFS=$'\t' read -r target passed failed status; do
        [[ -z ${target-} ]] && continue
        if [[ $status == compile-error ]]; then
            add_row "tests.$target.status" compile-error "" 1 "did not compile"
        else
            add_row "tests.$target.passed" "$passed" tests 1 ""
            add_row "tests.$target.failed" "$failed" tests 1 ""
            add_row "tests.$target.status" "$status" "" 1 ""
        fi
    done <"$parsed"
    read -r total_passed total_failed < <(awk -F'\t' '$4 != "compile-error" { p += $2; f += $3 } END { print p + 0, f + 0 }' "$parsed")
    add_row tests.total.passed "$total_passed" tests 1 "sum over parsed targets"
    add_row tests.total.failed "$total_failed" tests 1 "sum over parsed targets"
    rm -f "$parsed"
fi

# --- startup (headless --list-scenes --json) ----------------------------------------------
if (( skip_startup == 0 )); then
    if [[ ! -x $binary ]]; then
        add_row startup.status missing-binary "" 0 "target/debug/cacharrito not found or not executable"
    else
        for ((i = 0; i < warmup; i++)); do "$binary" --list-scenes --json >/dev/null 2>&1 || true; done
        wall_file=$(mktemp)
        rss_file=$(mktemp)
        cpu_file=$(mktemp)
        ok=0
        exit_codes=
        last_out=
        use_time=0
        [[ -x /usr/bin/time ]] && use_time=1
        for ((i = 0; i < runs; i++)); do
            if (( use_time )); then
                tf=$(mktemp)
                start=$(now_ns)
                out=$(/usr/bin/time -v "$binary" --list-scenes --json 2>"$tf")
                code=$?
                end=$(now_ns)
                maxrss_kb=$(sed -n 's/.*Maximum resident set size (kbytes): //p' "$tf" | tail -n1)
                user_s=$(sed -n 's/^\tUser time (seconds): //p' "$tf" | tail -n1)
                sys_s=$(sed -n 's/^\tSystem time (seconds): //p' "$tf" | tail -n1)
                rm -f "$tf"
                wall_ms=$(awk -v a="$start" -v b="$end" 'BEGIN { printf "%.3f", (b - a) / 1000000 }')
                cpu_ms=$(awk -v u="${user_s:-0}" -v s="${sys_s:-0}" 'BEGIN { printf "%.3f", (u + s) * 1000 }')
                rss_b=$(( ${maxrss_kb:-0} * 1024 ))
            else
                out=
                start=$(now_ns)
                "$binary" --list-scenes --json >/dev/null 2>&1 &
                pid=$!
                hwm_kb=0
                while kill -0 "$pid" 2>/dev/null; do
                    if [[ -r /proc/$pid/status ]]; then
                        value=$(awk '/VmHWM/ { print $2 }' "/proc/$pid/status" 2>/dev/null || true)
                        [[ -n ${value-} ]] && hwm_kb=$value
                    fi
                done
                wait "$pid"
                code=$?
                end=$(now_ns)
                wall_ms=$(awk -v a="$start" -v b="$end" 'BEGIN { printf "%.3f", (b - a) / 1000000 }')
                rss_b=$(( hwm_kb * 1024 ))
                cpu_ms=n/a
            fi
            if (( code == 0 )); then
                printf '%s\n' "$wall_ms" >>"$wall_file"
                printf '%s\n' "$rss_b" >>"$rss_file"
                [[ $cpu_ms != n/a ]] && printf '%s\n' "$cpu_ms" >>"$cpu_file"
                ok=$((ok + 1))
                last_out=$out
            fi
            exit_codes="$exit_codes $code"
            echo "   startup $((i + 1))/$runs: ${wall_ms} ms, ${rss_b} B peak RSS, exit $code"
        done
        add_row startup.runs "$ok" "" "$runs" "successful --list-scenes --json runs"
        if (( ok > 0 )); then
            read -r wmean wmed wmin wmax < <(stats "$wall_file")
            add_row startup.wall_ms.mean "$wmean" ms "$ok" "wall clock from date +%s%N (time -v is used for RSS and CPU only)"
            add_row startup.wall_ms.median "$wmed" ms "$ok" ""
            add_row startup.wall_ms.min "$wmin" ms "$ok" ""
            add_row startup.wall_ms.max "$wmax" ms "$ok" ""
            read -r rmean rmed rmin rmax < <(stats "$rss_file")
            add_row startup.peak_ws_bytes.max "$(printf '%.0f' "$rmax")" B "$ok" "peak RSS (/usr/bin/time Maximum resident set size); 0 means the fallback missed it"
            if [[ -s $cpu_file ]]; then
                read -r cmean cmed cmin cmax < <(stats "$cpu_file")
                add_row startup.cpu_ms.mean "$cmean" ms "$ok" "user+system time from /usr/bin/time -v (0.01 s resolution)"
                add_row startup.cpu_ms.max "$cmax" ms "$ok" ""
            fi
            unique_codes=$(printf '%s\n' $exit_codes | sort -u | paste -sd+ -)
            add_row startup.exit_code "$unique_codes" "" "$runs" ""
            if [[ $last_out == "[]" ]]; then
                add_row startup.scenes 0 scenes 1 "--list-scenes --json output: []"
            else
                add_row startup.stdout "${last_out:-empty}" "" 1 "last successful --list-scenes --json output"
            fi
        else
            add_row startup.status failed "" "$runs" "no successful run; exit codes:$exit_codes"
        fi
        rm -f "$wall_file" "$rss_file" "$cpu_file"
    fi
fi
add_row not_measurable.gpu_time n/a "" 0 "needs the real Arch+KDE Wayland target and GPU counters"
add_row not_measurable.frame_pacing n/a "" 0 "the startup path is headless --list-scenes; no frames are rendered"
add_row not_measurable.key_to_screen_latency n/a "" 0 "needs an instrumented window on the target (docs/BENCHMARKS.md M4)"

# --- output ------------------------------------------------------------------------------
csv="$out_dir/bench-$label-$stamp.csv"
md="$out_dir/bench-$label-$stamp.md"

{
    echo "metric,value,unit,n,notes"
    awk -F'\t' '
        function q(s) {
            if (s ~ /[",\n]/) { gsub(/"/, "\"\"", s); return "\"" s "\"" }
            return s
        }
        { print q($1) "," q($2) "," q($3) "," q($4) "," q($5) }' "$rows_file"
} >"$csv"

{
    echo "# Cacharrito bench: Linux ($label)"
    echo
    echo "- Platform: $(uname -sr)"
    echo "- Timestamp: $(date -Iseconds)"
    echo "- Runs: $runs startup runs (+$warmup warmup)"
    echo "- Binary: $binary"
    echo
    echo "| Metric | Value | Unit | n | Notes |"
    echo "|---|---:|---|---:|---|"
    awk -F'\t' '{
        n = $5
        gsub(/\|/, "\\|", n)
        printf "| `%s` | %s | %s | %s | %s |\n", $1, $2, $3, $4, n
    }' "$rows_file"
    if [[ -n $compare ]]; then
        echo
        if [[ ! -f $compare ]]; then
            echo "_Compare CSV not found: $compare_"
        else
            echo "## Comparison against $compare"
            echo
            echo "| Metric | Previous | Current | Delta | Delta % |"
            echo "|---|---:|---:|---:|---:|"
            awk -F, '
                NR == FNR { if (FNR > 1) prev[$1] = $2; next }
                FNR > 1 {
                    m = $1
                    c = $2
                    if (m ~ /^(env|not_measurable)\./) next
                    if (m in prev) {
                        p = prev[m]
                        if (p ~ /^-?[0-9.]+$/ && c ~ /^-?[0-9.]+$/) {
                            d = c - p
                            pct = (p != 0) ? sprintf("%.1f%%", d / p * 100) : "n/a"
                            printf "| `%s` | %s | %s | %.2f | %s |\n", m, p, c, d, pct
                        } else {
                            printf "| `%s` | %s | %s | n/a | n/a |\n", m, p, c
                        }
                    }
                }' "$compare" "$csv"
        fi
    fi
} >"$md"

cat "$md"
echo
echo "CSV: $csv"
echo "Markdown: $md"