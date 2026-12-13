# 11. Performance techniques and benchmark protocol

Research for Cacharrito (terminal emulator, Rust + Rune). Scope: documented performance
mechanisms in ghostty, alacritty, kitty, wezterm and rio; measurement tools; a reproducible
benchmark protocol; and which techniques make sense for a Rune-based UI.

Evidence is labelled:
- **source** - read in the upstream source tree (local clones of the upstream repos).
- **vendor measurement** - a number published by the terminal's own project.
- **claim** - a statement without a reproducible measurement attached.

No Cacharrito performance numbers exist yet; this report defines how to produce them.

---

## 1. What the reference terminals do

All five share the same pipeline: PTY read -> VT parser -> grid/scrollback -> damage
tracking -> GPU renderer -> swapchain present. They differ in where they put the work.

### 1.1 Damage tracking

- **Ghostty** (source): the terminal screen carries page-level and row-level dirty flags
  (`src/terminal/Screen.zig:86-95`). The renderer rebuilds only dirty rows into preallocated
  per-row GPU cell buffers (`src/renderer/generic.zig:2728-2740`); the cell buffers are laid
  out for cheap row-wise clearing (`src/renderer/cell.zig:37-40`).
- **Alacritty** (source): per-line damage bounds store the leftmost/rightmost damaged column
  (`alacritty_terminal/src/term/mod.rs:137-176`), exposed as `TermDamage::Full` or
  `TermDamage::Partial`. The display keeps two frames of damage (`[FrameDamage; 2]`,
  `alacritty/src/display/damage.rs`) so the current frame is diffed against the last presented
  one.
- **Kitty** (source): line-level dirty bits in both the line buffer and the history buffer
  (`linebuf_mark_line_dirty`, `kitty/screen.c:637-679`) plus a global `is_dirty`.
- **Wezterm** (source): `RangeSet` collapses adjacent dirty integers into ranges
  (`rangeset/src/lib.rs:1-20`); `Screen` marks lines dirty (`term/src/screen.rs:340-342`).
- **Rio** (source): the render state is host-pulled with per-row dirty tracking
  (`librio/README.md`, `libsugarloaf/src/capi.rs:1254-1366`).

Pattern: real terminals track damage per **line/row with column bounds**, not per-cell
rectangles. That is cheap and fits a row-oriented grid.

### 1.2 Glyph atlas

- **Ghostty** (source): texture atlas with `reserve`/`set`/`grow` and a `modified` counter used
  to decide GPU uploads (`src/font/Atlas.zig:1-50`).
- **Alacritty** (source): 1024x1024 atlas with shelf packing and a `HashMap` glyph cache
  (`alacritty/src/renderer/text/atlas.rs`, `glyph_cache.rs`).
- **Kitty** (source/claim): keeps a cache of every rendered glyph in VRAM so font rendering is
  not a bottleneck (`docs/performance.rst`).
- **Wezterm** (source): `GlyphCache` over a texture `Atlas` with hit/miss metrics
  (`wezterm-gui/src/glyphcache.rs:559-617`).
- **Rio** (source): libsugarloaf owns the glyph atlas texture and caches glyphs by key
  (`libsugarloaf/src/lib.rs:1-15`).

### 1.3 Batching

- **Kitty** (claim): "Updates to the screen typically require sending just a few bytes to the
  GPU" (`docs/performance.rst`).
- **Ghostty** (source): flat CPU-side arrays per cell type (`bg`, `text`, `underline`, ...) and
  one row slice uploaded at a time (`src/renderer/cell.zig`, `generic.zig`).
- **Rune itself** (source): one instanced uber-quad pipeline consuming 128-byte `Instance`
  records (`rune-core/ARCHITECTURE.md`).

### 1.4 Double buffering

- **Alacritty** (source): swapchain plus a two-frame damage history (`display/damage.rs`).
- All five rely on the platform swapchain; none hand-rolls presentation. Double buffering is a
  property of the windowing/GPU stack, not something a terminal re-implements.

### 1.5 Zero-copy

- **Ghostty** (source): exports GPU textures as DMA-BUFs for GTK
  (`src/renderer/Dmabuf.zig:1-10`).
- **Rune** (source): `rune-media` provides zero-copy native surfaces (IOSurface, D3D shared
  textures, Linux dmabufs) per `rune-core/ARCHITECTURE.md`.
- The **text path cannot be zero-copy**: PTY bytes must be parsed and stored as cells.
  Zero-copy applies to images/video/clipboard payloads, not to VT text.

### 1.6 SIMD parsing

- **Ghostty** (source): SIMD UTF-8 decode up to the next ESC, with vectorized `indexOf` and
  UTF-8 counting (`src/simd/vt.zig:1-30`, `src/simd/main.zig`).
- **Kitty** (source): the VT parser includes `simd-string.h` (`kitty/vt-parser.c:15`).
- **Alacritty** (source): the `vte` parser uses `memchr` to find ESC, then validates UTF-8
  (`vte/src/lib.rs:606-611`).
- **Rio** (source): `simdutf` for UTF-8 validation plus `memchr`
  (`rio-vt/src/simd_utf8.rs`, `rio-vt/Cargo.toml`).

Pattern: find the next control byte with SIMD/`memchr`, consume the printable run in bulk, and
only fall back to the byte-at-a-time state machine at escapes.

### 1.7 Ring buffers and scrollback

- **Alacritty** (source): ring buffer with a `zero` offset; rotation is modular arithmetic,
  not `memmove` (`alacritty_terminal/src/grid/storage.rs:8-40`), with up to 1000 buffered lines
  outside the grid.
- **Rio** (source): forked Alacritty storage (`rio-vt/src/crosswords/grid/storage.rs` header).
- **Kitty** (source): segmented ring history (`kitty/history.h`: `ringbuf`, `maximum_size`,
  `start_of_data`, `count`).
- **Wezterm** (source): `VecDeque<Line>` preallocated to screen + scrollback
  (`term/src/screen.rs:6,25`).
- **Ghostty** (source): linked list of page-aligned pages; pages may be LZ4-compressed and
  their physical memory decommitted (`src/terminal/PageList.zig:82-96,256-287`,
  `src/terminal/compress.zig`).

### 1.8 Grid structures

- **Ghostty** (source): page layout with typed arrays; styles are interned per page in a
  ref-counted set and `Style` is a packed `u128` (`terminal/style.zig:1-40`,
  `terminal/page.zig:216`).
- **Alacritty** (source): `Row<T>` cells + ring storage (`grid/storage.rs`, `grid/row.rs`).
- **Kitty** (source): line buffers plus a separate history buffer (`line-buf.c`,
  `history.c`).
- **Wezterm** (source): `VecDeque<Line>` and `RangeSet`.
- **Rio** (source): Alacritty-derived crosswords grid (`rio-vt/src/crosswords/grid/`).

### 1.9 Frame pacing and threading

- **Kitty** (source/claim): parses output as it arrives, redraws only on change, and paces
  redraws with Wayland frame callbacks, the macOS display link, or X11 Present
  (`docs/performance.rst`). Child interaction runs on a separate thread from rendering.
- **Ghostty** (source): dedicated render thread (`src/renderer/Thread.zig`) and a
  CVDisplayLink on macOS (`src/renderer/DisplayLink.zig`).
- **Wezterm** (source): the GUI spawns a mux server and panes are multiplexed
  (`wezterm-gui/src/main.rs:419`, `mux/`).
- **Rune** (source): single-thread frame model today; background work goes through
  `rune::task::spawn`; an opt-in `ThreadedPresenter` exists for retained layers
  (`rune-core/ARCHITECTURE.md`).

### 1.10 Measured throughput (vendor-published)

Kitty's comparative benchmark table (`kitty/docs/performance.rst`, measured by the kitty
project on an AMD Ryzen AI 7 PRO 360, Linux 7.3, Wayland, DejaVu Sans Mono 11pt, 120x40 cells):

| Terminal | ASCII | Unicode | CSI | Colors | Images | Average |
|---|---:|---:|---:|---:|---:|---:|
| kitty 1.0.0 | 570.1 | 198.4 | 207.1 | 282.9 | 836.9 | 419.1 |
| ghostty 1.4.0 | 524.8 | 150.5 | 164.7 | 192.8 | 843.1 | 375.2 |
| foot 1.28.0 | 306.6 | 101.9 | 64.4 | 328.5 | 496.7 | 259.6 |
| alacritty 0.17.0 | 161.9 | 119.6 | 79.4 | 239.7 | 421.8 | 204.5 |
| ptyxis 50.1 | 280.1 | 97.8 | 40.0 | 148.7 | 263.2 | 165.9 |
| wezterm 20260716 | 32.5 | 39.0 | 15.2 | 45.6 | 272.1 | 80.9 |
| konsole 26.08.3 | 47.3 | 64.6 | 46.3 | 113.1 | 31.8 | 60.6 |

MB/s, higher is better, median of several runs. These are **kitty's own measurements with
kitty's own harness**; they are not independent. The same document notes that the benchmark
suppresses actual rendering except in `render`/`bidi`, and that modern terminals render
asynchronously, so cross-terminal numbers partly measure input batching.

`vtebench`'s README is explicit: it only stresses PTY read speed and "lacks support for
critical factors like frame rate or latency".

---

## 2. What makes sense for Cacharrito (Rust + Rune)

### 2.1 Rune already provides - do not rebuild

From `rune-core/ARCHITECTURE.md` (source):

- GPU renderer and backends (wgpu; Vulkan on Linux), swapchain/double buffering, and the
  instanced uber-quad pipeline (128-byte `Instance`).
- Glyph atlas management and uploads ("uploads dirty glyph-atlas pages"), text shaping and
  rasterization (`rune-text`, Parley).
- Retained layers and the retained runtime (`El::retained_layer`, `ThreadedPresenter`).
- A documented custom `Compositor` extension point (`App::compositor` / `rune::run_with`) and
  `El::effect` slots.
- Zero-copy media surfaces, frame pacing through the window host, IME, accessibility.
- `rune::task::spawn`/`serve`, `Latest`, `procwatch`, and the opt-in `rune-perf-monitor`.

Consequence: Cacharrito must not implement its own GPU renderer, glyph atlas, swapchain, frame
timer, or input stack. That would duplicate Rune and fork the UI stack.

### 2.2 Terminal core: adopt

1. **Run-based parser with SIMD scanning.** `memchr`/SIMD to the next control byte, bulk
   printable runs, byte-wise only at escapes (Ghostty, Kitty, Alacritty, Rio all do this).
   Highest leverage, lowest risk.
2. **Row damage with column bounds** (Alacritty model) plus a full-damage flag on
   resize/scroll. Coalesce into row ranges before painting.
3. **Compact cells and interned styles** (Ghostty: `u128` style IDs); keep grapheme clusters
   in a side table.
4. **Ring-buffer scrollback with stable row indices** (Alacritty/Kitty/Wezterm); cap by both
   lines and bytes.
5. **Large PTY reads, parse off the UI thread** via `rune::task::spawn`, deliver a damage
   snapshot, and coalesce several reads into one frame.
6. **A per-frame parse budget** (bytes or milliseconds), so `cat hugefile` cannot starve
   input handling.
7. **Synchronized updates (DEC 2026) and write coalescing.** Kitty notes that terminals
   supporting synchronized updates suppress rendering during benchmarks
   (`docs/performance.rst`); it is also the correct way to avoid flicker.
8. **Scrollback compression only after measuring.** Ghostty compresses cold pages with LZ4
   and decommits them (`PageList.zig`, `compress.zig`); this is a memory/latency trade-off,
   not an automatic win.

### 2.3 Rendering in Rune

- Start with Rune instances for cell backgrounds and glyphs. Measure instance count and frame
  time with `rune-perf-monitor` before optimizing.
- If the terminal pane dominates the frame, use the documented `Compositor`/`El::effect` path
  for a dedicated cell-grid pass. A terminal cell is tiny and uniform; a compact per-cell GPU
  buffer (the shape Rio exposes as `CellBg`/`CellText`) is a better fit than a 128-byte generic
  `Instance` per cell.
- Put the terminal pane in a retained layer so cursor blink or typing does not repaint the
  rest of the UI.
- Never add a second frame timer: draw at most once per compositor frame.

### 2.4 Doesn't make sense

- Own GPU renderer, swapchain, double buffering, glyph rasterization/atlas, or display link:
  Rune owns these.
- DMA-BUF zero-copy for text: text must be parsed; only images/video benefit.
- A Wezterm-style separate mux server unless detach/attach is a product requirement: it adds
  a process boundary and latency.
- SIMD in the UI layer: the parser is the hot path, not Rune's layout.
- Copying kitty's Python/C split or Ghostty's Zig data structures literally: adopt the
  mechanism, not the implementation.
- Page compression for UI state: only terminal scrollback is worth compressing.

---

## 3. Measurement tools

| Tool | Measures | Notes |
|---|---|---|
| `vtebench` | PTY read/parse throughput | Only PTY speed; no latency or frame rate (README) |
| `kitten __benchmark__` | Parse throughput per payload type | Kitty's harness; suppresses rendering except `render`/`bidi` |
| `comparative_benchmark.py` | Runs the above across terminals | Same font/size/window, pins CPUs, sets governor |
| `hyperfine` | Wall-clock of a command | Warmup, runs, JSON export; `--shell=none` avoids shell noise |
| `/usr/bin/time -v` | Max RSS, CPU time, faults, context switches | One-shot process, not steady-state |
| `perf stat` / `perf record` | CPU counters, flame graphs | Needs `kernel.perf_event_paranoid` <= 1 for tracepoints |
| `pidstat` (sysstat) | Per-process CPU over an interval | Steady-state idle CPU |
| `/proc/<pid>/smaps_rollup` | RSS/PSS/private/shared memory | PSS is the right cross-process number |
| `powertop` | Package power estimate | Needs root; coarse |
| `amdgpu_top` / `intel_gpu_top` / `nvidia-smi` | GPU/VRAM usage | Per-vendor; record before/after |
| `typometer` | Key-to-pixel latency | Java; XLib on Linux. See Wayland caveat below |
| `WAYLAND_DEBUG=1` | Wayland protocol including frame callbacks | Timestamps protocol events, not pixels |
| `bloaty` / `cargo bloat` | Binary size by section/symbol | Binary size is a Cacharrito-only metric |
| `heaptrack` / `strace` | Allocations / syscalls | For investigating, not for the scoreboard |
| `rune-perf-monitor` + `procwatch` | In-app frame time, memory, CPU | Rune's own tools (`rune-core/ARCHITECTURE.md`) |

Install on Arch (official repos; versions checked 2026-12-11):

```bash
sudo pacman -S --needed kitty hyperfine perf time sysstat powertop \
  bloaty cargo-bloat heaptrack strace libinput evtest cpupower ttf-dejavu gnuplot
# vtebench: build from source
git clone https://github.com/alacritty/vtebench && cd vtebench && cargo build --release
# typometer: download the release zip from https://github.com/pavelfatin/typometer
```

`vtebench` and `typometer` are not in the official Arch repositories.

### Wayland latency caveat

Typometer generates OS input events and reads pixels back; on Linux its fast path is XLib
(`typometer/README.md`). Under a Wayland session it can only see XWayland surfaces, so it is
not a valid measurement of a native Wayland window. Valid alternatives:

1. **Instrumented latency** (preferred): Cacharrito logs `CLOCK_MONOTONIC` at key-event receipt
   and at frame present, one CSV row per keystroke.
2. **Hardware camera**: 240+ fps phone filming keyboard and screen; count frames from key
   actuation to glyph appearance. This is the ground truth, but manual.
3. **Protocol tracing**: `WAYLAND_DEBUG=1` shows `wl_callback.done` and input events with
   timestamps; useful to separate compositor delay from app delay, but it does not tell when
   pixels actually reached the display.

---

## 4. Reproducible benchmark protocol for Cacharrito

### 4.1 Fixed conditions

Record these with every run:

- Arch Linux, KDE Plasma Wayland, one monitor at a fixed refresh rate, 100% scale.
- Compositor effects fixed: same session settings for every terminal; disable blur,
  transparency, and window animations.
- CPU governor `performance`, terminals pinned with `taskset`, AC power, no background builds.
- Same font (`DejaVu Sans Mono 11`), same window geometry (120x40 cells), same shell and
  scrollback limit, one tab unless the metric says otherwise.
- Same GPU driver and kernel; report `uname -r` and the driver version.
- Alternate terminal order between runs (A/B/A/B) to cancel thermal drift.
- Report median, p95, n and the raw JSON, never a single run.

### 4.2 M1 - Startup time

`true` exits immediately, so this measures process start + window + GPU init + shutdown:

```bash
hyperfine --warmup 5 --runs 30 --shell=none \
  'kitty -o font_family="DejaVu Sans Mono" -o font_size=11 true' \
  'cacharrito -e true'
```

Cacharrito must expose an equivalent of `-e <command>` (run a command and exit with it) or a
`--benchmark-exit-after-first-frame` flag. Record which one was used.

### 4.3 M2 - Idle RAM

One tab, idle 60 s after startup:

```bash
cacharrito & pid=$!
sleep 60
grep -E '^(Rss|Pss|Private_Clean|Private_Dirty|Shared_Clean|Shared_Dirty):' \
  /proc/$pid/smaps_rollup
```

Sum PSS across the process tree (GPU helper processes, render threads, etc.):

```bash
descendants() { echo "$1"; for c in $(pgrep -P "$1"); do descendants "$c"; done; }
pss_tree() {
  local t=0 p
  for p in $(descendants "$1"); do
    [ -r /proc/$p/smaps_rollup ] && \
      t=$((t + $(awk '/^Pss:/{print $2}' /proc/$p/smaps_rollup)))
  done
  echo "$t"
}
pss_tree "$pid"
```

Record GPU memory separately (atlas + surfaces): `amdgpu_top --smi` (AMD),
`sudo intel_gpu_top -J -s 1000 -o gpu.json` (Intel), or
`nvidia-smi --query-gpu=memory.used --format=csv -l 1` (NVIDIA).

### 4.4 M3 - Idle CPU and wakeups

```bash
pidstat -p "$pid" 1 60 | tail -n 2
perf stat -p "$pid" -e task-clock,context-switches,cpu-migrations,page-faults \
  -- sleep 60
sudo perf stat -p "$pid" -e sched:sched_switch -- sleep 60   # wakeups
sudo powertop --time=60 --csv=/tmp/powertop.csv              # energy estimate
```

### 4.5 M4 - Input latency

Instrumented CSV (`--trace-latency` to be implemented; columns `key_ts,present_ts`):

```bash
cacharrito --trace-latency=/tmp/lat.csv
awk -F, 'NR>1{print $2-$1}' /tmp/lat.csv | sort -n | \
  awk '{a[NR]=$1} END{print "p50",a[int(NR*.5)],"p95",a[int(NR*.95)],"p99",a[int(NR*.99)]}'
```

Type a fixed 1000-keystroke sequence (e.g. `printf 'a%.0s' {1..1000}` via synthetic input) and
repeat three times. Validate one run with the camera method. Use Typometer only for an X11
baseline, never for the native Wayland number.

### 4.6 M5 - Throughput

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

Report wall time and `200 MB / (median_wall - median_startup)` as derived MB/s; say that the
subtraction is approximate.

### 4.7 M6 - Frame time and hotspots

While scrolling a large file in `less`:

```bash
perf record -F 999 -g -p "$pid" -- sleep 10
perf report --stdio --sort=dso,symbol | head -60
perf stat -p "$pid" -e cycles,instructions,branches,branch-misses,cache-misses \
  -- sleep 10
```

Also run with `rune-perf-monitor` enabled and record frame time p50/p95 and dropped frames.

### 4.8 M7 - Binary size

```bash
cargo build --release
stat -c '%s %n' target/release/cacharrito
bloaty target/release/cacharrito --domain=vm -n 20
cargo bloat --release -n 30
```

Compare Cacharrito builds against each other (stripped/unstripped, features on/off). Do not
compare binary size with kitty: kitty is a Python application with a compiled extension.

### 4.9 M8 - Multi-tab memory

Kitty session file:

```bash
cat > /tmp/bench.kitty-session <<'EOF'
new_tab
launch sleep 3600
new_tab
launch sleep 3600
new_tab
launch sleep 3600
EOF
kitty --session /tmp/bench.kitty-session & pid=$!
sleep 60
pss_tree "$pid"
```

Cacharrito needs the equivalent (`--session` or repeated `--new-tab`). Measure 1, 5 and 10 tabs,
then fill each tab with 20,000 lines (`seq 1 20000`) and repeat, to separate fixed per-tab cost
from scrollback cost. Record PSS and GPU memory each time.

### 4.10 Kitty comparison recipe

```bash
kitty -o font_family='DejaVu Sans Mono' -o font_size=11 \
      -o scrollback_lines=10000 -o background_opacity=1 \
      -o cursor_blink_interval=0 -o enable_audio_bell=no
```

Cacharrito uses the same font, size, geometry, scrollback limit, no opacity, no animation, one
window. Do not pass `--single-instance` to kitty: it would measure IPC instead of startup.

### 4.11 Report format

One JSON record per run, then a table:

```json
{"metric":"m2_idle_pss_kb","terminal":"cacharrito","value":123456,"n":5,
 "env":{"kernel":"...","gpu":"...","governor":"performance","font":"DejaVu Sans Mono 11"}}
```

Summary columns: metric, terminal, median, p95, n, environment hash.

---

## 5. Interpretation risks

1. **Vendor numbers are not independent.** Kitty's table is produced by kitty with its own
   harness; use it as a reference, not as proof.
2. **`vtebench` is not a terminal score.** It measures PTY read speed only (its README says
   so); a fast parser says nothing about latency or frame rate.
3. **Rendering is often suppressed during throughput benchmarks.** Cross-terminal throughput
   differences can reflect batching, not rendering quality.
4. **RSS double-counts shared pages**, especially GPU/ICD mappings. Use PSS and record GPU
   memory separately.
5. **`/usr/bin/time -v` max RSS is a startup peak**, not steady-state idle memory.
6. **Typometer on Wayland measures XWayland at best**; do not present it as native Wayland
   latency.
7. **Font fallback changes atlas size and glyph cache behaviour**; verify the requested font
   is actually used (`fc-match 'DejaVu Sans Mono'`).
8. **Hyperfine on GUI apps has high variance** from compositor scheduling; use many runs,
   `--shell=none`, and report p95, not just the mean.
9. **Thermal drift and background load** can exceed the difference between terminals; pin
   CPUs, fix the governor, and alternate order.

---

## 6. Sources

Upstream source trees (read from local clones of the upstream repos, 2026-12-11):

- Ghostty: https://github.com/ghostty-org/ghostty
- Alacritty: https://github.com/alacritty/alacritty
- Kitty: https://github.com/kovidgoyal/kitty (especially `docs/performance.rst`)
- Wezterm: https://github.com/wez/wezterm
- Rio: https://github.com/raphamorim/rio
- Rune: https://github.com/anomalyco/rune (`ARCHITECTURE.md`)

Tools and docs:

- vtebench: https://github.com/alacritty/vtebench
- hyperfine: https://github.com/sharkdp/hyperfine
- typometer: https://github.com/pavelfatin/typometer
- GNU `time`: https://man.archlinux.org/man/time.1
- `perf`: https://man.archlinux.org/man/perf-stat.1
- `/proc/<pid>/smaps_rollup`: https://man.archlinux.org/man/proc_pid_smaps.5
- Arch package database: https://archlinux.org/packages/