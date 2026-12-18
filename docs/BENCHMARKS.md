# Benchmarks

**Status:** a small pre-refactor baseline exists (below), but no full protocol run has been
done on the target hardware. The acceptance budgets are **targets, not measurements**, and
WSL2/WSLg numbers are not valid for latency, frame pacing, memory or throughput claims.

Test counts in this document are snapshots from the day of each measurement. As of
2026-12-12 the workspace has **336 tests on Windows MSVC and 337 in WSL2 Arch** (wave-8
re-run on Windows; WSL2 Arch re-verified in wave 7, `...\cacharrito-perf\wave7\01-wsl-reverify.md`);
the older 332/333, 283/285 and 274/270 counts below are kept as recorded history, not current
totals.

The reproducible protocol comes from [research/11-performance.md](research/11-performance.md).
Performance and memory numbers are only valid on the real target: **Arch Linux + KDE Plasma 6
+ Wayland**. WSL2/WSLg numbers are not valid for latency, frame pacing, memory or throughput
claims.

## Pre-refactor baseline (dev hosts)

Recorded once on the development hosts **before** the refactor, so the same
metrics can be compared after it. These are not acceptance results, not target-hardware
data, and the measurement method was not recorded for every value: treat the ranges and the
values marked approximate with care. The raw values are in
`scripts/baselines/windows-pre-refactor.csv` and `scripts/baselines/wsl-pre-refactor.csv`,
ready for the harness `-Compare` / `--compare` option.

### Windows 11 (MSVC, dev host)

| Metric | Baseline | Notes |
|---|---:|---|
| Incremental `cargo build --workspace` | 83.4 s | one run |
| `target/debug/cacharrito.exe` | 84,791,808 B | |
| `cacharrito-config` tests | 51 passed | |
| `cacharrito-core` lib tests | 17 passed | lib target only |
| VT integration suite | did not compile | |
| PTY integration suite | did not compile | |
| Startup (`--list-scenes --json`) | 15-21 ms, ~5.7 MB WS | warm; range and memory approximate |
| `Cargo.lock` packages | 484 | |

### WSL2 Arch (dev host, not the target)

| Metric | Baseline | Notes |
|---|---:|---|
| Cold `cargo check` | 19.4 s | check, not build |
| `target/debug/cacharrito` | 217,886,312 B | stale binary from an earlier build |

WSL2/WSLg is not KWin and has no real GPU path. These numbers only describe build cost and
must not be used for latency, frame pacing, memory or throughput claims.

## Post-refactor re-measurement (2026-12-11, dev hosts)

Same checkout after the refactor, measured with the harness below (`scripts/bench.ps1` on
Windows, `scripts/bench.sh` on WSL Arch) against the pre-refactor baselines. Raw artifacts:
`target/bench/bench-after-20261211-220806.csv/.md` (Windows),
`target/bench/bench-after-20261211-220856.csv/.md` and
`target/bench/bench-after-skipbuild-20261211-220917.csv/.md` (WSL Arch). Only metrics with
the same definition are marked comparable; a `n/a` delta is not a refactor verdict.

### Windows 11 (MSVC, dev host)

| Metric | Before | After | Delta | Comparable? |
|---|---:|---:|---:|---|
| Incremental `cargo build --workspace` | 83.4 s | 0.75 s | -82.65 s | **No**: the baseline was a rebuild after a source change; the after run found a warm target with nothing to recompile |
| `target/debug/cacharrito.exe` | 84,791,808 B | 88,253,440 B | +3,461,632 B (+4.1%) | Indicative only: debug binary, same target; not a release-size claim |
| `cacharrito-config` tests | 51 | 82 | +31 | Yes (test count grew with the refactor) |
| `cacharrito-core` tests | 17 (lib target only) | 123 | +106 | Partly: the baseline covered the lib target only |
| VT integration suite | did not compile | 59 passed | n/a | Yes |
| PTY integration suite | did not compile | 9 passed | n/a | Yes |
| Total tests | 68 passed, 2 suites not compiling | 283 passed, 0 failed | n/a | Yes, with the per-target caveats above |
| Startup wall (`--list-scenes --json`) | 15-21 ms (method not recorded) | mean 36.69 ms, median 33.16 ms, min 28.43 ms, max 75.4 ms (n=10) | n/a | **No**: the baseline is a documented range with an unknown method and n |
| Startup peak WS | ~5.7 MB (approximate, method not recorded) | 45,842,432 B max (n=10) | n/a | **No**: the harness reads `GetProcessMemoryInfo` `PeakWorkingSetSize`; the old value is not necessarily the same quantity |
| Startup CPU | not recorded | mean 20.31 ms, max 62.5 ms (n=10) | n/a | No baseline |
| `Cargo.lock` packages | 484 | 484 | 0 | Yes |

The closest same-method reference for startup is the harness validation below (median
20.13 ms, 13.1 MB peak WS, binary 84,800,512 B). The after run is slower and heavier than
that smoke run, but the two are single runs on a shared desktop host and nothing isolates
the cause: not attributable to the refactor without a bisection.

### WSL2 Arch (dev host, not the target)

WSL2/WSLg is not the product target (Arch + KDE Plasma 6 + Wayland on real hardware): these
numbers describe build cost and process startup only, never latency, frame pacing, memory
or GPU behavior.

| Metric | Before | After | Delta | Comparable? |
|---|---:|---:|---:|---|
| Cold `cargo check` | 19.4 s | not re-run | n/a | **No**: `check` is not a build |
| Incremental `cargo build --workspace` | not recorded | 8.93 s | n/a | No baseline |
| `target/debug/cacharrito` | 217,886,312 B (stale binary) | 227,011,128 B | +9,124,816 B (+4.2%) | **No**: the baseline was explicitly a stale binary |
| Tests | not recorded | 285 passed, 0 failed | n/a | No baseline |
| Startup (`--list-scenes --json`) | not recorded | median 12.33 ms, max peak RSS 35,520,512 B (n=10) | n/a | No baseline |

The `--skip-build` repeat is consistent: median 11.88 ms and 35,389,440 B max RSS. The
WSL tree was synced from this checkout to the ext4 mirror (`/root/src/cacharrito`) before the
run because the mirror predated the refactor; artifacts were copied back to
`target/bench/`. GNU time's CPU resolution (0.01 s) makes the WSL CPU values read as ~0.

## Measurement harness (dev hosts)

`scripts/bench.ps1` (Windows PowerShell 5.1+) and `scripts/bench.sh` (Linux / WSL Arch)
emit the same metric names as a markdown table plus a CSV under `target/bench/`, so a run
before and after a change can be diffed. Artifacts are gitignored with `target/`.

```powershell
# Windows
powershell -ExecutionPolicy Bypass -File scripts/bench.ps1 -Label before
powershell -ExecutionPolicy Bypass -File scripts/bench.ps1 -Label after `
  -Compare target/bench/bench-before-<stamp>.csv

# optional cold build in a separate target dir (expensive: minutes and several GB)
powershell -ExecutionPolicy Bypass -File scripts/bench.ps1 -ColdTarget "$env:TEMP\cacharrito-cold"
```

```bash
# WSL Arch / Linux (build on ext4, never on /mnt/c)
bash scripts/bench.sh --label before
bash scripts/bench.sh --label after --compare target/bench/bench-before-<stamp>.csv
bash scripts/bench.sh --cold-target ~/cacharrito-cold
```

Both scripts also accept `-SkipBuild`/`--skip-build`, `-SkipTests`/`--skip-tests` and
`-SkipStartup`/`--skip-startup`. Startup defaults to 10 recorded runs plus 2 warmups.

| Metric family | What it measures |
|---|---|
| `build.incremental_s`, `build.cold_s` | `cargo build --workspace` wall time (cold only with an explicit target dir) |
| `binary.size_bytes` | `target/debug/cacharrito.exe` / `cacharrito` |
| `tests.<target>.passed/failed/status`, `tests.total.*`, `tests.exit_code` | `cargo test --workspace --no-fail-fast`, parsed per test binary |
| `startup.wall_ms.*`, `startup.process_ms.*` | `--list-scenes --json` wall time (Windows: Stopwatch; Linux: `date +%s%N`), mean/median/min/max |
| `startup.peak_ws_bytes.max`, `startup.cpu_ms.*` | peak working set / RSS and user+system CPU across runs |
| `lock.packages`, `env.*` | `Cargo.lock` package count, host, CPU, RAM, toolchain and git revision |
| `not_measurable.*` | GPU time, frame pacing and key-to-screen latency: `n/a` on these hosts |

`--list-scenes --json` exits after listing scenes: it measures process startup and the CLI
path, not window creation, GPU initialization, rendering or input latency. Windows memory is
read with `GetProcessMemoryInfo` after exit; Linux uses `/usr/bin/time -v` when present and
falls back to polling `/proc` otherwise (the fallback can miss the peak of a ~20 ms process).
The original ~5.7 MB baseline above was recorded with an unrecorded method; the harness's
peak working set is not necessarily the same quantity.

## Harness validation (2026-12-11, dev hosts)

Both scripts were run end to end once on this checkout to prove the harness. These are smoke
runs, not benchmark results:

| Host | Build | Binary | Tests | Startup (`--list-scenes --json`) |
|---|---:|---:|---|---|
| Windows 11 MSVC | 13.46 s incremental | 84,800,512 B | 274 passed, 0 failed | median 20.13 ms wall, 17.98 ms process, 13.1 MB peak WS |
| WSL2 Arch (`/root/src/cacharrito`) † | 165.26 s (fresh target dir) | 220,686,720 B | 270 passed, 6 failed | median 12.65 ms wall (recheck), 34.3 MB peak RSS |

† Figure from report; no raw artifact retained: the WSL validation run was not preserved
under `target/bench/`, so this row cannot be reproduced from the repository.

The WSL2 failures were 4 `cacharrito-config` watch tests (reload timeouts) and 2
`cacharrito-core` PTY wake tests; they pass on Windows and are environment-sensitive, not a
verdict on the target. WSL2 startup RSS (~34 MB) is not comparable to the Windows peak
working set (~13 MB): different platforms and different counters. GNU time's CPU time has
0.01 s resolution, so sub-tick CPU values can read as 0.

## Wave 2 baseline (Windows dev host, 2026-12-12)

A second, more detailed baseline was recorded on the Windows development host (Ryzen 7
7800X3D, 31.2 GiB RAM, Windows 11 build 26300, MSVC) during the performance wave 2. The full
method, exact commands, medians/p95, and explicit limits are in
[perf/wave2-baseline.md](perf/wave2-baseline.md); the raw artifacts are preserved under
`docs/perf/artifacts/wave2/`. Headline medians (dev host; debug binary unless noted):

| Metric | Median | Context |
|---|---:|---|
| Startup (`--list-scenes --json`) | 19.12 ms wall | `scripts/bench.ps1`, n=10; peak WS 13,307,904 B |
| Steady-state frame CPU | 2.21 ms | headless `--frames`, frames 61..N, n=3910 |
| VT parse, 4 MiB synthetic stream | 56.771 ms (73.88 MB/s) | release harness, 30 runs |
| PTY 4 MiB through ConPTY | 384.089 ms (10.72 MB/s) | release harness, 30 runs |
| UI `--frames 300`, private bytes | 111.23 MiB | peak 114.57 MiB; Windows counter, not PSS |
| Config watcher poll | 74.0 µs | default paths, settled, n=200 |

These are dev-host numbers, not target numbers or acceptance verdicts. GPU time, frame
pacing and key-to-screen latency were not measurable on this host; Windows
WorkingSet/PrivateBytes are not Linux VmRSS/PSS; and WSLg does not substitute for KDE
Plasma on Wayland.

## Second optimisation pass (2026-12-18, Arch host)

A measured pass on this Arch + KDE Wayland host (shared, heavily loaded;
see the note for method and limits) delivered: literal scrollback search
`search_all` about 1.6-1.9x faster on full scans (10k lines, 80/200 cols)
and about 5.5x faster when hitting the 10k match limit; the OSC/mode
scanners in the parse path about 1.5x faster standalone; and dense search
highlight painting about 4.9x faster per row (debug probe). Equivalence of
the search fast path against the previous engine walk was diffed over a
35-case battery. Full numbers, method and items reviewed without change
are in [perf/second-pass-2026-12-18.md](perf/second-pass-2026-12-18.md).

## Size and memory pass (2026-12-18, Arch host)

Measured on the shared Arch + KDE Wayland host (load average 18 -> 6 during the session; the
host hung and restarted twice, after which builds ran sequentially at `CARGO_BUILD_JOBS=2`):
the release binary dropped from 77,311,944 B to 60,420,488 B (**-21.8%**) by adopting
`strip = true` in the root `[profile.release]` — the only change, with a manual-strip
cross-check of 60,433,792 B. `panic = "abort"` was rejected on source evidence (Rune-core uses
`catch_unwind` pervasively in its task runtime); LTO and `codegen-units = 1` were not measured
on a host that had just frozen, and unused Rune features already contribute little linked code
(tooling verified absent from release). RAM: a core harness shows scrollback dominating own-code
memory (~47 MB per 200x50 pane at the 10k-line cap, already config-bounded), search results
capped at 320 KiB payload, and idle panes costing ~0; live idle release PSS measured
67.9 -> 63.0 MiB across the change with RSS moving the other way, i.e. unchanged within host
variance — no runtime allocation code changed. Full method, per-scenario numbers and items
reviewed without change are in [perf/memory-size-2026-12-18.md](perf/memory-size-2026-12-18.md).

## Third optimisation pass (2026-12-18, Arch host)

Measured on a calm Arch + KDE Wayland host (load 0.6-2.5, sequential builds at
CARGO_BUILD_JOBS=2): LTO was measured and not kept. Thin LTO gave 60,406,840 B
versus 60,729,736 B for strip-only on the same tree (-322,896 B, -0.53%) with no
runtime change in the interleaved vt_probe pair, but a one-crate incremental
release build took 287.01 s versus 20.70 s (full thin rebuild 696.92 s). Fat LTO
with codegen-units=1 was not run: the pass rule required a thin runtime gain
first, and the build time was already indefensible. The release profile
therefore stays strip=true; to revert or adopt LTO, delete or add the single
lto = "thin" line under [profile.release] in the root Cargo.toml. Re-profiling
on the calm host confirmed the earlier verdicts with numbers: format! keys ~25 ns
each, idle take_damage 53 ns/call, paint_row (debug) 2.93/6.77/31.63 us per row
for blank/ascii/styled, reflow ~4.6 ms per resize at 9,951 history lines (inside
alacritty), --list-scenes median 9.247 ms and headless first frame 12.24-35.67 ms
dominated by Rune GPU init, and core RSS ~51.7 MB VmRSS for one 200x50 pane at the
10k scrollback cap (idle pane ~+1.3 MB, search retained ~+0.8 MB, each further
80x24 tab at 10k ~+19.5 MB; live idle release PSS 65,149 KiB). cargo deny is not
installed on this host; its check remains a manual pending item for Javier. Full
method and tables in [perf/third-pass-2026-12-18.md](perf/third-pass-2026-12-18.md).

## Acceptance budgets (targets, not measurements)

From [ARCHITECTURE.md](ARCHITECTURE.md) §9:

| Metric | Budget |
|---|---|
| Parse per frame @200×50 | p95 ≤ 2 ms, max ≤ 8 ms, ≤ 256 KiB |
| Full repaint commit / 3-row frame | p95 ≤ 6 ms / p95 ≤ 2 ms |
| Key-to-present latency | p95 ≤ 16 ms |
| Typing damage | ≤ 8 rects and < 5% of the window |
| Idle CPU | < 1% |
| Throughput (vtebench ASCII) | ≥ 50 MB/s and ≥ 70% of Alacritty on the same host |
| Memory | ≤ 64 MiB PSS per 200×50 pane with 10k scrollback lines |

Startup and multi-tab memory are measured first; targets come from the baseline.

## Fixed conditions for every run

Record these with each run:

- Arch Linux, KDE Plasma Wayland, one monitor at a fixed refresh rate, 100% scale.
- Same compositor settings for every terminal; blur, transparency and window animations off.
- CPU governor `performance`, terminals pinned with `taskset`, AC power, no background builds.
- Same font (`DejaVu Sans Mono 11`), geometry (120x40 cells), shell and scrollback limit;
  one tab unless the metric says otherwise.
- Same GPU driver and kernel; report `uname -r` and the driver version.
- Alternate terminal order between runs (A/B/A/B) to cancel thermal drift.
- Report median, p95, n and the raw JSON; never a single run.

## Metrics

### M1 - Startup time

`true` exits immediately, so this measures process start + window + GPU init + shutdown:

```bash
hyperfine --warmup 5 --runs 30 --shell=none \
  'kitty -o font_family="DejaVu Sans Mono" -o font_size=11 true' \
  'cacharrito -e true'
```

Requires `cacharrito -e <command>` (planned, not implemented). Record which flag was used.

### M2 - Idle RAM

One tab, idle 60 s after startup:

```bash
cacharrito & pid=$!
sleep 60
grep -E '^(Rss|Pss|Private_Clean|Private_Dirty|Shared_Clean|Shared_Dirty):' \
  /proc/$pid/smaps_rollup
```

Sum PSS across the process tree (GPU helpers, render threads) and record GPU memory
separately (`amdgpu_top`, `intel_gpu_top` or `nvidia-smi`).

### M3 - Idle CPU and wakeups

```bash
pidstat -p "$pid" 1 60 | tail -n 2
perf stat -p "$pid" -e task-clock,context-switches,cpu-migrations,page-faults -- sleep 60
sudo perf stat -p "$pid" -e sched:sched_switch -- sleep 60    # wakeups
sudo powertop --time=60 --csv=/tmp/powertop.csv               # energy estimate
```

### M4 - Input latency

Instrumented CSV (`--trace-latency`, planned), columns `key_ts,present_ts`:

```bash
cacharrito --trace-latency=/tmp/lat.csv
awk -F, 'NR>1{print $2-$1}' /tmp/lat.csv | sort -n | \
  awk '{a[NR]=$1} END{print "p50",a[int(NR*.5)],"p95",a[int(NR*.95)],"p99",a[int(NR*.99)]}'
```

Type a fixed 1000-keystroke sequence, repeat three times, and validate one run with the
camera method. Typometer is only an X11 baseline: on Wayland it cannot measure a native
window.

### M5 - Throughput

Inside the terminal under test:

```bash
~/src/vtebench/target/release/vtebench
kitten __benchmark__
```

Large-volume test (200 MB of mixed text):

```bash
head -c 200000000 /dev/urandom | base64 > /tmp/payload.txt
hyperfine --warmup 1 --runs 10 \
  'cacharrito -e cat /tmp/payload.txt' \
  'kitty cat /tmp/payload.txt'
```

Report wall time and `200 MB / (median_wall - median_startup)` as derived MB/s; the
subtraction is approximate.

### M6 - Frame time and hotspots

While scrolling a large file in `less`:

```bash
perf record -F 999 -g -p "$pid" -- sleep 10
perf report --stdio --sort=dso,symbol | head -60
perf stat -p "$pid" -e cycles,instructions,branches,branch-misses,cache-misses -- sleep 10
```

Also record frame time p50/p95 and dropped frames with `rune-perf-monitor`.

### M7 - Binary size

```bash
cargo build --release
stat -c '%s %n' target/release/cacharrito
bloaty target/release/cacharrito --domain=vm -n 20
cargo bloat --release -n 30
```

Compare Cacharrito builds against each other (stripped/unstripped, features on/off). Binary size
is a Cacharrito-only metric; do not compare it with kitty (a Python application).

### M8 - Multi-tab memory

Measure 1, 5 and 10 tabs, then fill each tab with 20,000 lines (`seq 1 20000`) and repeat, to
separate fixed per-tab cost from scrollback cost. Record PSS and GPU memory each time.
Cacharrito needs a `--session` or repeated `--new-tab` equivalent (planned).

## Report format

One JSON record per run, then a summary table:

```json
{"metric":"m2_idle_pss_kb","terminal":"cacharrito","value":123456,"n":5,
 "env":{"kernel":"...","gpu":"...","governor":"performance","font":"DejaVu Sans Mono 11"}}
```

Summary columns: metric, terminal, median, p95, n, environment hash.

## Interpretation risks

1. Vendor numbers are not independent (kitty's table is produced by kitty).
2. `vtebench` measures PTY read speed only, not latency or frame rate.
3. Rendering is often suppressed during throughput benchmarks.
4. RSS double-counts shared pages; use PSS and record GPU memory separately.
5. `/usr/bin/time -v` max RSS is a startup peak, not steady-state memory.
6. Typometer on Wayland measures XWayland at best.
7. Font fallback changes atlas size; verify the font with `fc-match`.
8. Hyperfine on GUI apps has high variance; report p95, not only the mean.
9. Thermal drift and background load can exceed the difference between terminals.

## Pending

- [x] Dev-host harness: `scripts/bench.ps1`, `scripts/bench.sh`, CSV/markdown artifacts in
  `target/bench/` and pre-refactor baselines in `scripts/baselines/`.
- [ ] M12 harness: `benches/`, raw JSON artifacts, CI job.
- [ ] Implement `-e`, `--trace-latency`, `--session`/`--new-tab` and `rune-perf-monitor` hooks.
- [ ] Run the full protocol on the Arch + KDE machine and add the real numbers (the
  pre-refactor baseline above is dev-host only).

## A/B re-measurement (2026-12-12)

Final wave-8 re-measurement of the performance wave on the Windows 11 MSVC development host
(Ryzen 7 7800X3D, shared desktop, Balanced power plan, no pinning, no thermal control). This
session ran alone, but OS services, antivirus and the agent itself were still active, so it is
"as quiet as this host gets", not an isolated machine. Base is the archived pre-wave snapshot
(`...\cacharrito-perf\baseline-snapshot\bin\debug\cacharrito.exe` and the pristine `cacharrito-config`
from `src\cacharrito-src-20261212-002558.tar.gz`); head is the current working tree.

Method: paired A/B with the wave-2 runner design (alternating order, discarded warm-up pair,
block = median of runs, analysis on `d = ln(head/base)`, Wilcoxon signed-rank, Hodges-Lehmann
ratio with 95% CI, ±2% equivalence bound, minimum 6 pairs). `ab_runner.py` times commands, so
it is used for process startup; for derived numbers (frame marginal, harness medians) the
wrapper's printed value is analysed by `value_ab.py`, which reuses `ab_runner`'s statistics
and report. Every wrapper prints one number in ms. Raw `result.json`/`report.md` files and
`results-notes.md` are under `...\cacharrito-perf\wave8\raw\`.

| Metric (harness) | Base median | Head median | HL ratio (95% CI) | p | Verdict | Attribution |
|---|---:|---:|---|---:|---|---|
| UI startup, debug `--list-scenes --json` (n=8, 10 runs/block) | 11.962 ms | 12.221 ms | 1.0232 (1.0020-1.0389) | 0.0234 | `small`: head ~2% slower, CI overlaps the 2% bound | wave-level |
| UI frame marginal, debug `(t601-t301)/300`, `sum(cpu_ms)` (n=8, 3 runs/block) | 1.992 ms/frame | 1.009 ms/frame | 0.5073 (0.4976-0.5154) | 0.0078 | `faster` (~2x) | wave-level |
| VT parse, 4 MiB synthetic stream, one-shot budget (n=8, 5 runs/block, release harness) | 53.569 ms | 53.888 ms | 0.9995 (0.9710-1.0079) | 0.9453 | `unclear`: no detectable change | wave-level (no change) |
| PTY `read` (`drain_output`), 4 MiB through ConPTY (n=8, 3 runs/block, release harness) | 4.408 ms | 0.916 ms | 0.2096 (0.2017-0.2265) | 0.0078 | `faster` (~4.8x) | change-level: D4 |
| `ThemeRegistry::discover`, 20 themes (n=8, 2 runs/block, release config harness) | 1.067 ms | 0.397 ms | 0.3703 (0.3600-0.3794) | 0.0078 | `faster` (~2.7x) | change-level: D5 |
| `ConfigLoader::load`, 20 themes (n=8, 2 runs/block) | 1.090 ms | 0.418 ms | 0.3856 (0.3743-0.3969) | 0.0078 | `faster` (~2.6x) | wave-level (D5 dominates; H6 contributes) |
| Watcher process CPU, 20 s, 20 themes (n=6, one 20 s block/pair) | 195.312 ms | 31.250 ms | 0.1543 (0.0741-0.2582) | 0.0355 | `faster` (~6.5x less CPU) | wave-level (D5+D6) |
| H6 `schema::parse`, reference TOML (n=8, 2 runs/block, frozen wave-6 base/head) | 0.026 ms | 0.012 ms | 0.4691 (0.4630-0.4756) | 0.0078 | `faster` (~2.1x) | change-level: H6 |
| H6 `schema::parse`, large TOML ~10 KB (n=8, 2 runs/block) | 0.251 ms | 0.122 ms | 0.4883 (0.4762-0.5082) | 0.0078 | `faster` (~2x) | change-level: H6 |

Attribution: **change-level** means one named decision explains the effect; **wave-level**
means several waves' changes are mixed in the binary/source pair and cannot be separated
without a bisection. D4 is the PTY drain copy/ownership change, D5 the theme registry and file
cache, D6 the watcher backoff, H6 the single TOML parse.

Honest caveats:

- **Host, not target.** Only Windows 11 MSVC was measured. The product target is Arch Linux +
  KDE Plasma 6 + Wayland, and nothing here was measured there; WSLg is not KWin and does not
  substitute. These are dev-host numbers, not acceptance results.
- **Shared machine.** No CPU pinning, Balanced power plan, no thermal or background-load
  control; small effects can be buried in noise. The A/A startup check was clean (HL 1.0012,
  p = 0.8438, `unclear`).
- **Resolution limit.** With n=8 the smallest exact two-sided Wilcoxon p is 0.0078, so that p
  means "all pairs agree in direction", not a precise effect size. The ±2% equivalence bound is
  what separates `same` from `small`.
- **Startup is ambiguous at the 2% edge.** The command-level wall-time A/B of the same
  binaries gives HL 0.9969 (CI 0.9825-1.0109), p = 0.8438, `unclear`, while the inner-process
  measurement gives +2.3% (CI 1.0020-1.0389). The effect, if real, is at the edge of what this
  host can resolve; do not quote it as a regression.
- **Frame marginal is noisy.** It is a difference of two sums; the wave-2 baseline documents
  MAD ~1.3 ms/frame. Only the paired ratio is interpreted, never the absolute values. It also
  uses Rune's headless virtual 60 fps clock: CPU work per frame, not presentation, frame pacing
  or key-to-screen latency.
- **VT phase is noisy.** Wave 2 measured run-to-run p95 ~15-27% above the median. `unclear`
  means no change was detected, not that none exists.
- **Watcher CPU is coarse.** Windows quantizes process CPU to the 15.6 ms scheduler tick, the
  values are tied (hence the normal approximation), and the harness process itself is
  included. n=6 pairs of one 20 s block each is the minimum the design can test.
- **H6 compares frozen copies.** Its base/head are the frozen wave-6 `cacharrito-config` copies,
  not the snapshot/current pair, so it isolates H6 rather than the whole wave.
- **Not re-measured here:** memory, GPU time, frame pacing, key-to-screen latency, wake counts
  and target-hardware behaviour. They remain not measurable on this host (see above).