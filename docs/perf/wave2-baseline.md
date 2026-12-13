# Wave 2 performance baseline (Windows dev host)

This report predates the Cacharrito rename. Commands and paths refer to the original build.

**Status:** measured baseline from the wave-2 performance pass (2026-12-12). These are
development-host numbers, not target-hardware numbers, and they are not acceptance results.
The target is Arch Linux + KDE Plasma 6 + Wayland; nothing here was measured there, and
WSL2/WSLg was not used for any of these figures either (wave 2 ran on Windows 11 MSVC and in
WSL2 Arch only for the tooling checks).

The figures below are transcribed from the wave-2 reports and raw artifacts under
`C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\` (and the wave-3 snapshot
in `...\wave3\`). Nothing is estimated or extrapolated; where a source reports an approximate
value it is marked as such. **Median** in every table means p50 by nearest rank: with an even n
it is the lower middle sample (the 15th of 30, the 2nd of 4), not the average of the two middle
values; with an odd n both conventions agree. Raw artifacts that substantiate the tables are
copied under [artifacts/wave2/](artifacts/wave2/) and linked per section.

Wave 3 added no new performance measurements: `wave3/00-snapshot.md` pins the source tree and baseline
binaries, and `wave3/backlog.md` consolidates the prioritized backlog. The only wave-3
figures used here are the baseline binary hashes and sizes in §Baseline identity.

## Machine and conditions

| Item | Value |
|---|---|
| Host | Windows 11 Pro, NT 10.0.26300 (build 26300), x86_64, MSVC |
| CPU | AMD Ryzen 7 7800X3D, 8 cores / 16 logical processors, 4201 MHz |
| RAM | 33,515,134,976 B (31.2 GiB) |
| GPU | NVIDIA GeForce RTX 4080 SUPER, driver 32.0.16.1088 (2026-07-22), wgpu over DX12; an AMD Radeon iGPU is also present |
| Power plan | Balanced (`381b4222-f694-41f0-9685-ff5bb260df2e`); no affinity or priority pinning |
| Toolchain | rustc 1.99.1 (58cf8f9c3 2026-10-13), cargo 1.99.1 (5f94df478 2026-08-27) |
| Date | 2026-12-12 (local time, Europe/Madrid) |
| Isolation | Shared desktop host: other applications and an opencode session were running; no thermal or background-load control |
| Font | `JetBrains Mono` is not installed on this host, so every UI run used the platform monospace font |

The WSL2 Arch guest used for tool checks is the same physical host with 16 logical CPUs and
15 GiB visible RAM. It is not the product target and its numbers are not used for latency,
frame pacing, memory or throughput claims.

## Baseline identity (wave 3 snapshot)

The checkout has **no commits** (`git rev-parse HEAD` exits 128; the working tree is all
untracked), so the baseline is identified by source archive and binary hashes rather than a
revision. From `wave3/00-snapshot.md`:

| Artifact | Size | SHA-256 |
|---|---:|---|
| `target/debug/mandao.exe` | 88,580,608 B | `CB1E91458C28E0BB42DECE07F2037E33C869A4E1DAE0E3B68ABBB692F459BA48` |
| `target/release/mandao.exe` | 42,072,064 B | `56EFB10731C214E68C8ED8BD3C1A801E3A7756CDDEDB9C372E3864610D4E4055` |
| `Cargo.lock` | 126,374 B | `1AFEB9EFB4D30EA44EBBF88B4F07E7A15E17D78E0A97DF878FF154ECF94F4C0F` |
| `rust-toolchain.toml` | 348 B | `CC49F02422736AFD17104C85E4C29C882DEBFD17D8C708CD77E5716343E8FC3C` |
| Source archive `mandao-src-20261212-002558.tar.gz` | 536,392 B | `5ABAF4049CA2C69103724724D632AA49EC6E0D0D04DDFB913A1EDEFA0DA94FE4` |

The debug binary is the one used for startup, frames and memory; the release binary was
built for the startup-to-window probe. The VT/PTY and config harnesses are separate release
builds that link against `mandao-core`/`mandao-config`. `Cargo.lock` has 484 packages.

## Tooling and repetitions per metric

| Metric | Tool | Repetitions |
|---|---|---|
| Process/CLI startup | `scripts/bench.ps1` (Stopwatch + `GetProcessMemoryInfo`/`GetProcessTimes`) | 2 warmups + 10 runs |
| Release startup-to-window | `measure-startup.ps1` (Stopwatch + 2 ms polling of `HasExited`/`MainWindowHandle`) | 2 warmups + 10 runs per scenario |
| Headless frames | `mandao.exe --frames N --trace` (Rune frame trace, `quality.cpu_ms`) | 5 repetitions for N = 1, 301, 601 |
| VT parse throughput | External harness `mandao-perf\harness` (release, public `mandao-core` API) | 5 warmups + 30 runs per variant |
| PTY throughput | Same harness with a ConPTY child emitter | 5 warmups + 30 runs |
| Memory | `Get-Process` `WorkingSet64`/`PrivateMemorySize64` + `GetProcessMemoryInfo` | 2 warmups + 10 runs per scenario; a separate in-process harness for ViewBuffer/scrollback |
| Config, themes, watcher | `harness-config` (release, path dependency on `mandao-config`) | warmup + n iterations per case (n in each table) |
| A/B decisions | `ab_runner.py` / `run-ab.ps1` (paired non-parametric design) | Calibration 2000 trials; A/A 8 pairs; A/A 6 pairs; known shift 8 pairs |

Hyperfine 2.0.0 was available on both hosts. `perf` 7.3.8-1, valgrind 3.25.1-9 and
cargo-flamegraph 0.6.15-1 were installed only in WSL2 Arch; `perf_event_paranoid` was 2 and the
WSL distro runs as root, which bypasses that restriction. No profiling figures from those
tools are part of this baseline.

## 1. Process and CLI startup

### 1.1 Harness startup (debug, `--list-scenes --json`)

Command:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\bench.ps1 `
  -Label wave2-debug-startup `
  -OutDir C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\baseline-startup `
  -SkipBuild -SkipTests
```

The harness does 2 warmups and 10 recorded runs of
`target\debug\mandao.exe --list-scenes --json` (binary 88,580,608 B). Raw:
[startup/bench-wave2-debug-startup-20261212-001941.csv](artifacts/wave2/startup/bench-wave2-debug-startup-20261212-001941.csv).

| Metric | Value |
|---|---:|
| Wall mean | 20.06 ms |
| Wall median | **19.12 ms** |
| Wall min / max | 17.73 ms / 25.62 ms |
| Process mean / median | 17.92 ms / 17.15 ms |
| Peak working set (max) | 13,307,904 B |
| CPU mean / max | 12.5 ms / 46.88 ms |
| Exit codes | 0 in 10/10 runs |

The harness reports mean/median/min/max, not p95; with n = 10 the nearest-rank p95 equals the
maximum (25.62 ms wall). CPU time is quantized by the 15.6 ms Windows scheduler tick, so the
mean/max CPU values are coarse.

`--list-scenes --json` exits after listing scenes: this measures process startup and the CLI
path, **not** window creation, GPU initialization, rendering or input latency (see
§H4 of the wave 2 report `09-startup-config.md` and `docs/BENCHMARKS.md`).

### 1.2 Release startup-to-window probe

`target\release\mandao.exe` (42,072,064 B) ignores `--list-scenes --json` and `--version`:
Rune only parses its tooling flags when `dev_tooling_enabled()` is true, and Mandao does not
enable `rune/tooling`. In release both flags open the UI window and the process does not
exit, so only *time to window* could be measured (the process is killed on detection). The
probe polls every 2 ms, does 2 warmups + 10 runs, and is an **upper bound** by construction.
Raw: [startup/startup-raw.csv](artifacts/wave2/startup/startup-raw.csv).

| Scenario | Outcome | Median | p95 | Min | Max | Mean | Peak WS max |
|---|---|---:|---:|---:|---:|---:|---:|
| debug `--list-scenes --json` | exits (0) | 30.232 ms | 60.392 ms | 25.885 ms | 60.392 ms | 32.757 ms | 13,307,904 B |
| release `--list-scenes --json` | window, killed | 27.404 ms | 29.066 ms | 24.146 ms | 29.066 ms | 26.914 ms | 17,162,240 B |
| release `--version` | window, killed | 27.194 ms | 57.726 ms | 24.383 ms | 57.726 ms | 32.877 ms | 17,113,088 B |
| debug `--version` | window, killed | 26.356 ms | 59.136 ms | 25.483 ms | 59.136 ms | 29.642 ms | 24,616,960 B |

Calibration of the probe on the one path that does exit (debug `--list-scenes`): 30.232 ms
median versus 19.12 ms from the official harness, i.e. about +11 ms of polling overhead
(2 ms nominal plus Windows timer granularity). The release values are therefore upper bounds
and must only be compared across waves measured with the same probe, never with the harness.
With n = 10, p95 equals the maximum by nearest-rank.

### 1.3 Config variants and the `--html` probe

Independent Stopwatch probe (15 runs per variant, after warmup, debug binary), with
`XDG_CONFIG_HOME` pointing at per-variant folders. Raw:
[config/startup-raw.txt](artifacts/wave2/config/startup-raw.txt).

| Variant | Min | Median | Mean | Max |
|---|---:|---:|---:|---:|
| Empty config (defaults) | 10.48 ms | 11.42 ms | 15.72 ms | 45.09 ms |
| Reference config | 10.04 ms | 10.61 ms | 10.59 ms | 11.32 ms |
| Reference config + 20 themes | 10.37 ms | 11.57 ms | 12.04 ms | 15.56 ms |
| Empty + `--scene terminal-256` | 10.25 ms | 10.87 ms | 13.07 ms | 44.37 ms |
| `--help` † | 9.58 ms | 10.20 ms | 14.39 ms | 42.32 ms |

† Figure from report; no raw artifact retained: `--help` is not in `startup-raw.txt` and no
other capture was kept, so this row cannot be reproduced from the artifacts in this
repository.

All `--list-scenes` variants are within the noise of each other because `init()` never runs
on that path. This probe and the §1.1 harness use different harnesses and definitions and are
**not** comparable (19.12 ms vs ~11 ms for the same binary).

The `--html` probe *does* execute `init()`, render and export; 15 interleaved pairs, empty
config vs 20 themes:
[config/startup-html-paired-raw.txt](artifacts/wave2/config/startup-html-paired-raw.txt).

| Variant | Min | Median | Mean | Max |
|---|---:|---:|---:|---:|
| `--html`, empty config | 139.4 ms | 157.2 ms | 193.5 ms | 601.4 ms |
| `--html`, 20 themes | 156.1 ms | 173.8 ms | 195.9 ms | 317.6 ms |

Delta with 20 themes: **+16.6 ms median and +16.7 ms minimum**, consistent with the two
theme scans in `init()` (~8.3 ms per scan in debug, ~8x the 1.04 ms release-harness scan).

## 2. Headless frame time (debug)

Command (working directory outside the repo; defaults `--fps 60`, `--scale 2`,
960x600 pt = 1920x1200 physical, no `--settle`, no `--out`):

```powershell
& 'C:\Users\Usuario\Desktop\mandao\target\debug\mandao.exe' --frames N --trace '<dir>\fN-rR.jsonl'
& 'C:\Users\Usuario\Desktop\mandao\target\debug\mandao.exe' --frames 1 --first-pixels
```

Each run is a new process; N = 1, 301, 601 with 5 repetitions each, run sequentially. The
trace is JSONL with one line per frame and `quality.cpu_ms`; two definitions of `tN` are
reported: the sum of `quality.cpu_ms` and the wall time of the frame loop printed by Rune
(quantized to 10 ms). Raw: [frames/summary.json](artifacts/wave2/frames/summary.json).

| N | Sum CPU median (MAD) | Loop wall median (MAD) | GPU init median (MAD) | First frame median (MAD) |
|---|---:|---:|---:|---:|
| 1 | 20.97 ms (0.30) | 20 ms (0) | 342.8 ms (124.6) | 20.97 ms (0.30) |
| 301 | 793.35 ms (106.7) | 1840 ms (240) | 282.5 ms (98.1) | 18.66 ms (2.38) |
| 601 | 1599.31 ms (322.8) | 3740 ms (690) | 325.6 ms (98.1) | 20.33 ms (0.80) |

Marginal frame cost, `(t601 - t301) / 300` per repetition: values `[4.777, 3.963, 2.687,
-1.598, 1.966]` ms/frame on the trace basis, **median 2.687 ms/frame (MAD 1.276)**; on the wall
basis `[11.233, 9.700, 6.333, -3.233, 4.833]`, median 6.333 ms/frame (MAD 3.367). Excluding the
cold first repetition: 1.966 ms/frame (MAD 0.720). A stationary variant (first 60 frames of
both runs discarded): median 2.440 ms/frame (MAD 1.315).

Aggregated over all N = 301/601 runs: frames 1-50 median 3.51 ms (mean 4.94, n = 500); frames
61..N median **2.21 ms** (mean 3.17, n = 3910). There is a visible warm-up of about 50 frames
and a long tail of isolated 15-56 ms frames (2-15 per run, i.e. 0-15 frames over 16.67 ms per
run) that is part of the real load. The GPU init (0.18-1.20 s) is the largest variance source;
it is outside `tN` and cancels in the marginal, but dominates total wall time. The trace adds
per-frame I/O, which is present equally in every run and is part of these figures.

The `--first-pixels` experiment (3 repetitions: 1920x1200x4 = 9,216,000 pixel bytes) measured
frame CPU 18.33 ms median (MAD 1.55), GPU init 190.63 ms (MAD 1.08) and readback 1.42 ms. It
is **not** a usable baseline: it only measures the first frame, forces a GPU-complete pixel
readback that the normal loop does not do, and is not comparable with the normal runs
(GPU init 190.6 ms vs 342.8 ms; frame CPU 18.3 ms vs 21.0 ms). It is useful only as a
one-off breakdown.

## 3. VT parse throughput

External harness `mandao-perf\harness` (its own Cargo project, path dependency on
`crates/mandao-core`, release profile, public API only). Each run creates a fresh emulator and
parses a synthetic 4 MiB (4,194,304 B) stream mixing ASCII/UTF-8, SGR 16/256/truecolor,
CR/LF scrolling, cursor addressing, erase, scroll regions, alternate screen, OSC 0/8/133,
bell and box drawing. Two variants: `advance-oneshot` (one `advance` with a wide budget) and
`advance-default-budget` (`ParseBudget::default()`, 256 KiB / 2 ms, looped until consumed).

```powershell
$env:CARGO_TARGET_DIR='C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\harness-target'
cargo build --release --bins   # in ...\mandao-perf\harness
& "$env:CARGO_TARGET_DIR\release\harness.exe" --runs 30 --warmup 5 --vt-mib 4 --pty-mib 4 `
    --out 'C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\raw'
```

Canonical run, 30 runs per variant:
[vt-pty/raw/vt-advance.csv](artifacts/wave2/vt-pty/raw/vt-advance.csv).

| Variant | Median | p95 | Min | Max | Median ms/MB | Median MB/s |
|---|---:|---:|---:|---:|---:|---:|
| `advance-oneshot` | 56.771 ms | 68.867 ms | 53.867 ms | 74.981 ms | 13.535 | 73.88 |
| `advance-default-budget` | 54.260 ms | 69.099 ms | 51.196 ms | 70.186 ms | 12.937 | 77.30 |

Independent repeat of the full 30 runs:
[vt-pty/raw-repeat/vt-advance.csv](artifacts/wave2/vt-pty/raw-repeat/vt-advance.csv).

| Variant | Median | p95 | Min | Max | Median MB/s |
|---|---:|---:|---:|---:|---:|
| `advance-oneshot` | 54.177 ms | 62.766 ms | 51.102 ms | 63.638 ms | 77.42 |
| `advance-default-budget` | 54.138 ms | 62.429 ms | 51.095 ms | 65.264 ms | 77.47 |

The 2 ms / 256 KiB budget chunking adds no measurable cost (both variants within the ~±5%
run-to-run noise). Run-to-run dispersion is real: p95 is ~15-27% above the median.

## 4. PTY throughput (ConPTY)

Same harness, PTY variant: a child emitter writes 4 MiB of build-log-like output (SGR +
OSC title) to stdout, spawned with `mandao_core::pty::spawn` (ConPTY on Windows), grid
120x40, default 8 MiB output buffer, `WakeNotify`; drained in 256 KiB chunks, parsed with
`VtEmulator`, and `EngineEvent::PtyReply` responses are written back to the PTY. Phases are
timed separately. 30 runs: [vt-pty/raw/pty-drain.csv](artifacts/wave2/vt-pty/raw/pty-drain.csv).

| Phase | Median | p95 | Min | Max |
|---|---:|---:|---:|---:|
| Total drain + parse | 384.089 ms | 411.079 ms | 363.298 ms | 420.995 ms |
| `read` (`drain_output`) | 4.830 ms | 5.199 ms | 4.456 ms | 5.202 ms |
| `parse` (`advance`) | 62.497 ms | 68.264 ms | 49.174 ms | 71.423 ms |
| `wait` (`recv_timeout`) | 294.039 ms | 315.787 ms | 273.099 ms | 326.531 ms |
| Tail flush | 10.973 ms | 16.085 ms | 10.233 ms | 21.594 ms |
| `spawn` | 7.314 ms | 40.336 ms | 6.615 ms | 40.485 ms |
| `teardown` | 5.525 ms | 5.563 ms | 5.058 ms | 5.575 ms |

Received bytes: median **4,117,232** (min 4,117,226, max 4,117,232) of 4,194,304 emitted
(~98.2%; ConPTY re-renders and transforms the stream). End-to-end throughput over received
bytes: **10.72 MB/s** (canonical) and **10.95 MB/s** (repeat, total median 375.925 ms;
[vt-pty/raw-repeat/pty-drain.csv](artifacts/wave2/vt-pty/raw-repeat/pty-drain.csv)).

`mandao-core`'s own cost is small against the total: `drain_output` ~4.8 ms and parsing
~60-62 ms for ~4.1 MB (~66-68 MB/s of parsing, consistent with the synthetic VT baseline).
The PTY bottleneck is ConPTY delivery: `wait` is ~76% of the total. The 10.7-11 MB/s figure
characterizes the whole ConPTY -> reader -> parser path, not the parser. ConPTY also sends
`ESC [ 6 n` at startup and blocks until it receives the cursor-position reply; without
forwarding `PtyReply` any child hangs. That is a ConPTY property, not a Mandao wrapper bug.

## 5. Memory (Windows counters)

Measured with `Get-Process` `WorkingSet64`/`PrivateMemorySize64` (samples every 150 ms for the
UI, tight polling for the ~21 ms startup) plus `GetProcessMemoryInfo` `PeakWorkingSetSize`/
`PeakPagefileUsage` read through the retained handle (real OS peaks, independent of sampling).
2 warmups + 10 runs per scenario, debug binary. The wall times in this section come
from the memory-sampling script and are not the harness startup metric of §1.1. Session
20261212-001721:

| Scenario | WS median | WS max | PrivateBytes median | PrivateBytes max | OS peak WS | OS peak pagefile | Wall median |
|---|---:|---:|---:|---:|---:|---:|---:|
| `--list-scenes --json` | 2.89 MiB (3,031,040 B) | 12.69 MiB (13,307,904 B) | 0.73 MiB (761,856 B) | 2.33 MiB (2,445,312 B) | 12.68 MiB (max 12.69) | 2.35 MiB (max 2.36) | 20.95 ms (max 28.3) |
| `--frames 300` | 117.15 MiB (122,841,088 B) | 118.71 MiB (124,473,344 B) | 111.23 MiB (116,633,600 B) | 114.57 MiB (120,135,680 B) | 118.58 MiB (max 118.91) | 112.37 MiB (max 114.57) | 1097.9 ms (max 1260.3) |

The **OS peak** columns are the medians across runs of the OS-reported peaks
(`PeakWorkingSetSize` / `PeakPagefileUsage`), not the maxima; the maximum across runs is shown
in parentheses.

Reproducibility across two complete sessions:

| Scenario | Session | WS median | WS max | PB median | PB max |
|---|---|---:|---:|---:|---:|
| Startup | 001502 | 2.63 MiB | 12.68 MiB | 0.70 MiB | 2.33 MiB |
| Startup | 001721 | 2.89 MiB | 12.69 MiB | 0.73 MiB | 2.33 MiB |
| UI 300 frames | 001502 | 111.29 MiB | 113.81 MiB | 111.77 MiB | 115.26 MiB |
| UI 300 frames | 001721 | 117.15 MiB | 118.71 MiB | 111.23 MiB | 114.57 MiB |

PrivateBytes agrees between sessions (±0.5 MiB median, ±0.7 MiB max) and the startup peak is
identical; WorkingSet varies more because it counts resident shared/file-backed pages.
Raw samples: [memory/05-memory-samples-20261212-001502.csv](artifacts/wave2/memory/05-memory-samples-20261212-001502.csv),
[memory/05-memory-samples-20261212-001721.csv](artifacts/wave2/memory/05-memory-samples-20261212-001721.csv).

`--frames 300` is headless rendering: GPU init, font atlas and a real PTY with a shell, but
no window or compositor. It is not an on-screen UI memory measurement.

### ViewBuffer and scrollback (in-process harness)

Scratch harness `wave2/mem-harness` (dev profile, public `mandao-core` API), grid 200x50,
`ScrollbackConfig::new(10_000, 64 MiB)`, 10,050 ASCII lines fed (50 screen rows + 10,000
history lines). Deltas against the harness baseline:

| Measurement (200x50) | WorkingSet | PrivateBytes |
|---|---:|---:|
| Empty emulator | +0.645 MiB | +2.543 MiB |
| ViewBuffer (10,000 cells) | +0.789 MiB | +0.844 MiB |
| + 10,000 scrollback lines | +48.598 MiB | +49.867 MiB |
| Total harness | +50.031 MiB | +53.254 MiB |

These figures come from the wave-2 report (`05-memory.md`): the mem-harness output was not
retained, so they are not reproducible from the artifacts in this repository (figure from
report; no raw artifact retained). The per-line and per-1,000-line values below derive from the
unverified scrollback delta.

`history_usage().bytes` reports 48,000,000 B (45.78 MiB) for the scrollback, while the measured
private cost is ~5,229 B per retained line (49.867 MiB / 10,000) versus the ~4,800 B/line that
`history_usage()` approximates (`cols * size_of::<Cell>()`). The approximation understates the
real private bytes by ~4.09 MiB (~8.9%) for 10k lines at 200 columns; the core documents it as
a lower bound (it does not count per-cell extras). Growth is approximately linear: ~5.0 MiB
private per 1,000 lines.

## 6. Config, themes and watcher

Release harness `wave2/09-startup-config/harness-config` (path dependency on
`mandao-config`, `cargo build --release --offline`), warmup + n iterations with `Instant`.
Raw (UTF-8 transcription of the UTF-16LE console capture):
[config/config-bench-raw.txt](artifacts/wave2/config/config-bench-raw.txt).

| Operation | n | Min | Median | Mean | p95 |
|---|---:|---:|---:|---:|---:|
| `MandaoConfig::default()` | 1000 | 1.9 µs | 2.0 µs | 2.0 µs | 2.1 µs |
| `ConfigLoader::load` (no file, defaults) | 100 | 47.7 µs | 50.4 µs | 53.0 µs | 64.4 µs |
| `ConfigLoader::load` (reference config) | 100 | 167.8 µs | 181.4 µs | 189.3 µs | 238.9 µs |
| `schema::parse` (reference TOML) | 100 | 23.7 µs | 24.3 µs | 24.5 µs | 26.5 µs |
| `ConfigPaths::discover` | 100 | 1.5 µs | 1.6 µs | 1.7 µs | 1.8 µs |
| `ThemeRegistry::bundled` | 100 | 22.0 µs | 22.5 µs | 22.8 µs | 24.0 µs |
| `ThemeRegistry::discover` (bundled only) | 100 | 30.6 µs | 31.5 µs | 31.7 µs | 33.2 µs |
| `ThemeRegistry::discover` (20 themes) | 20 | 1.011 ms | 1.037 ms | 1.059 ms | 1.362 ms |
| `ConfigLoader::load` (20 themes) | 20 | 1.173 ms | 1.200 ms | 1.212 ms | 1.387 ms |
| `validate` (defaults) | 100 | 3.7 µs | 4.0 µs | 4.0 µs | 4.1 µs |
| `validate_themes` (defaults, 20 themes) | 20 | 1.009 ms | 1.051 ms | 1.067 ms | 1.326 ms |
| `parse_bindings` (18 defaults) | 100 | 3.0 µs | 3.1 µs | 3.1 µs | 3.2 µs |
| `PollingWatcher::poll` (default paths, settled) | 200 | 70.9 µs | 74.0 µs | 78.0 µs | 96.3 µs |
| `PollingWatcher::poll` (21 files, freshly written) | 100 | 1.062 ms | 1.111 ms | 1.152 ms | 1.335 ms |
| `PollingWatcher::poll` (21 files, settled) | 200 | 486 µs | 510 µs | 528 µs | 670 µs |
| `PollingWatcher::new` (21 files) | 20 | 1.075 ms | 1.136 ms | 1.185 ms | 1.553 ms |
| `HotReload::start` + `drop` (20 themes) | 10 | 2.455 ms | 2.601 ms | 2.611 ms | 2.853 ms |

With the default config, ~75% of `load` is building the theme registry (31.5 µs) plus
validation (4 µs) over the 2 µs of defaults. With 20 themes, 87% of `load` (1.05 ms of
1.20 ms) is `ThemeRegistry::discover` inside `validate_themes`.

The watcher polls at 10 Hz forever (100 ms interval) with 20 ms sleep slices, plus a second
thread with `recv_timeout(100 ms)`: ~50 wakeups/s plus 10/s derived from the code (not counted
with a profiler). At 10 Hz, 74 µs/poll is 0.07% of one core with the default config and 0.5%
with 20 themes; freshly written files cost 1.11 ms/poll while everything is re-read and hashed
during the 2 s timestamp-trust window.

## 7. A/B runner (tool, not a Mandao measurement)

`ab_runner.py` / `run-ab.ps1` compares two commands with a paired design: alternating order,
first block per side discarded, analysis on log-ratios with Wilcoxon signed-rank and
Hodges-Lehmann, a relative equivalence bound (2% by default) and a minimum of 6 pairs. It was
built, self-tested and calibrated in wave 2 but **not used to measure Mandao** (no product A/B
was run).

| Check | Result |
|---|---|
| Synthetic calibration (`--seed 1234`, sigma 0.02, 8 pairs, 2000 trials) | False-positive rate 3.10% (criterion <= 8%); power 100% at +10%; median HL ratio 1.0998; 95% CI coverage 96.15% |
| A/A, 8 pairs, `sleep 0.05`, 5 runs/block | p = 0.1484 (exact), HL ratio 1.1417 (CI 0.9872-1.5910), verdict `unclear` |
| A/A, 6 pairs via `run-ab.ps1`, `sleep 0.03` | p = 0.03125, HL ratio 0.9815 (CI 0.9147-0.9915), verdict `small` (a false positive; with n=6 the minimum exact p is 2/64) |
| Known shift, `sleep 0.05` vs `0.06`, 8 pairs | HL ratio 1.1478 (CI 1.1233-1.1640), p = 0.007812, verdict `slower` (the theoretical load ratio is 1.20, diluted by ~21 ms of Python startup) |

Limits: wall time only (process startup and system load included); no CPU, memory, GPU,
frames or input latency; no pinning; not valid across machines, power plans or profiles;
a single A/A run has ~5% chance of a false positive, so the 3.10% rate comes from the
synthetic calibration, which assumes lognormal noise and does not reproduce real OS noise.
PowerShell 5.1 corrupts embedded double quotes, so quoted commands must use
`-BaseFile`/`-HeadFile`.

## What is not measurable on this host

These are explicit gaps, not zeros:

- **GPU time, frame pacing and key-to-screen latency.** The harness marks them `n/a`.
  `--frames` uses a virtual 60 fps clock in headless mode and does not measure presentation;
  there is no instrumented window, and Typometer is an X11 baseline that cannot measure a
  native Wayland window. The frame numbers above are CPU time per frame, not displayed frame
  pacing.
- **Linux memory semantics.** Windows `WorkingSet` and `PrivateBytes` are **not** VmRSS or
  PSS. The PSS <= 64 MiB per 200x50 pane acceptance budget can only be judged on
  Arch + KDE Plasma 6 + Wayland with `smaps_rollup`.
- **WSLg is not KWin.** WSL2/WSLg has no real GPU path and is not the product target; WSL
  numbers are not valid for latency, frame pacing, memory or throughput claims. In wave 2,
  WSL2 Arch was used only to install and verify profiling tools (perf, valgrind,
  cargo-flamegraph), not to measure Mandao.
- **The Linux PTY path.** All PTY numbers are ConPTY on Windows; the Linux `openpty` path was
  not measured and the numbers are not extrapolable.
- **On-screen UI and compositor.** `--frames 300` is headless rendering; no window,
  compositor or present path is included.
- **Release-profile frames, startup and memory.** Frames and memory were measured with the
  debug binary (the only one the headless tooling supports); the release `mandao` binary was
  measured only by the startup-to-window probe. The VT/PTY and config harnesses are separate
  release builds.
- **Isolation.** The host is a shared desktop with the Balanced power plan, no CPU pinning,
  no thermal control and no background-load control. Small differences may be buried in
  noise; the frame marginal estimator, for example, has MAD ~1.3 ms/frame and cannot resolve
  fine differences.
- **p95 with small n.** Where n = 10, nearest-rank p95 equals the maximum; treat it as such.

## Reproduce

Use the same checkout (no commits; verify the binary hashes in §Baseline identity), the same
host class and the same power plan. All harnesses live outside the repository under
`C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\`.

```powershell
# 1) Startup harness (debug, --list-scenes --json)
powershell -NoProfile -ExecutionPolicy Bypass -File scripts\bench.ps1 -Label wave2-debug-startup `
  -OutDir <out> -SkipBuild -SkipTests

# 2) Release startup-to-window probe
#    (measure-startup.ps1 in wave2\baseline-startup; scenarios: debug/release x --list-scenes/--version)

# 3) Headless frames
& 'C:\Users\Usuario\Desktop\mandao\target\debug\mandao.exe' --frames 601 --trace '<out>\f601-r1.jsonl'
& 'C:\Users\Usuario\Desktop\mandao\target\debug\mandao.exe' --frames 1 --first-pixels

# 4) VT and PTY throughput
$env:CARGO_TARGET_DIR='C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\harness-target'
cargo build --release --bins   # in ...\mandao-perf\harness
& "$env:CARGO_TARGET_DIR\release\harness.exe" --runs 30 --warmup 5 --vt-mib 4 --pty-mib 4 --out <out>

# 5) Process memory
powershell -File C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\measure-mandao-memory.ps1
#    scenarios: mandao.exe --list-scenes --json  and  mandao.exe --frames 300

# 6) Config harness
cd C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\09-startup-config\harness-config
cargo build --release --offline
.\target\release\config-bench.exe

# 7) A/B runner (only for paired before/after comparisons, never for absolute figures)
cd C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\ab
.\run-ab.ps1 -Base "<command>" -AA -Pairs 8 -Runs 5
.\run-ab.ps1 -Base "<base command>" -Head "<head command>" -Pairs 8 -Runs 5
```

## Artifacts

Copied into this repository (relative links above): startup harness CSV and startup probe
CSV, frame summary JSON, VT/PTY canonical and repeat CSVs, memory sample CSVs, and the config
harness raw output plus startup/HTML probe raw text. The `config-bench-raw.txt` copy is a
UTF-8 transcription of the original UTF-16LE console capture: the console rendered the
microsecond sign as CP437 mojibake (`┬Á`), the transcription restores it to `µ`, and every
number is unchanged.

The full original workspace remains outside the repository:

- `C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave2\` - reports `01-tools.md`
  through `10-ab-runner.md`, raw and repeated CSVs, frame traces, memory samples, harnesses
  and their targets.
- `C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\wave3\` - `00-snapshot.md`
  (baseline binaries and source archive) and `backlog.md` (consolidated prioritized backlog).
- `C:\Users\Usuario\AppData\Local\Temp\opencode\mandao-perf\ab\` - the A/B runner and its
  calibration/A/A/known-shift examples.

