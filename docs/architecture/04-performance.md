# ADR-04 · Performance work: buffer reuse, O(1) cursor and memoized rows without moving the M0 contract

- **Status:** accepted for the performance wave · **Date:** 2026-12-12 · **Project:** Cacharrito #002
- **Scope:** VT engine/view/damage, OSC router, PTY/session, config themes and watcher, Rune UI, and the M0 contract boundary.
- **Evidence:** `docs/perf/wave2-baseline.md` and `docs/perf/artifacts/wave2/` (in-repo, audited by `...\cacharrito-perf\wave5\07-docs-honesty.md`); `...\cacharrito-perf\wave3\backlog.md`; `...\cacharrito-perf\wave4\theme\REPORT.md`, `...\wave4\scenes\report.md`, `...\wave4\watch-harness\`, `...\wave4\a3\`, `...\wave4\a1-key-alloc\`; `...\cacharrito-perf\wave5\09-changelog-draft.md`, `06-allocs.md`, `05-memory-check.md`, `01-windows-verify.md`, `02-wsl-verify.md` and `10-harness-index.md`. `...` is `C:\Users\Usuario\AppData\Local\Temp\opencode` throughout. Every figure below is a documented measurement on the Windows 11 MSVC development host unless stated otherwise; none is a target-hardware result or an acceptance result.

## Implementation status (2026-12-12)

| Decision | Status |
|---|---|
| D1 cursor O(1) without materializing the grid | **Applied and allocation-measured**; wall-time A/B pending, M0 contract unchanged |
| D2 row-granular damage and memo | **Applied**; mechanism measured, frame-level A/B pending |
| D3 OSC payload buffer reuse | **Applied and allocation-measured** (bytes barely move) |
| D4 PTY drain without per-byte copies | **Applied**; read path attributable, total drain not attributable (ConPTY wait dominates) |
| D5 theme registry and file cache | **Applied and measured per operation**; app-startup A/B pending |
| D6 watcher backoff | **Applied**; idle CPU wave-level, cold-reaction trade-off documented |
| D7 cursor blink through `wake_after` + PTY wake bridge | **Applied**; unit tests only, no wake-count or idle-CPU measurement |
| D8 precomputed 256-colour palette | **Applied**; equivalence tests only, no measurement |
| H6 single TOML parse (follow-up, outside D1-D8) | **Applied and A/B-measured**: `schema::parse` ~2.1x faster on the reference TOML, ~2x on a large TOML (wave-8 A/B, 8 pairs) |

## Context

Cacharrito is a native terminal in Rust whose whole UI is drawn by Rune. The product target is Arch Linux + KDE Plasma 6 + Wayland; the development hosts are Windows 11 MSVC and WSL2 Arch. This ADR fixes what the performance wave changed, what it deliberately did not change, and what is still unmeasured.

The wave-2 baseline (`docs/perf/wave2-baseline.md`, 2026-12-12) was taken on Windows 11 Pro (NT 10.0.26300), AMD Ryzen 7 7800X3D, 33,515,134,976 B RAM, NVIDIA RTX 4080 SUPER, Rust 1.99.1, on a shared desktop host with the Balanced power plan and no pinning; JetBrains Mono was not installed, so every UI run used the platform monospace font. It is a development-host baseline, **not** target hardware, and WSL2/WSLg numbers are not valid for latency, frame pacing, memory or throughput claims.

| Baseline fact | Documented figure | Artifact |
|---|---:|---|
| Headless steady-state frame CPU | median **2.21 ms** (frames 61..N, n = 3,910) | `docs/perf/artifacts/wave2/frames/summary.json` |
| Debug startup (`--list-scenes --json`) | wall median **19.12 ms** (n = 10) | `docs/perf/artifacts/wave2/startup/bench-wave2-debug-startup-20261212-001941.csv` |
| OSC stream, 4 MiB | **2,105,362** allocations / **167,117,038 B** | `...\wave5\06-allocs.md` §BASE (from `06-vt-probe-base.log`) |
| `ThemeRegistry::discover`, 20 themes | **1.037 ms** (n = 20) | `docs/perf/artifacts/wave2/config/config-bench-raw.txt` |
| `PollingWatcher::poll` | **74 µs** (n = 200) | `docs/perf/artifacts/wave2/config/config-bench-raw.txt` |
| PTY drain, 4 MiB | ConPTY child wait ≈ **76 %** of the total (294.039 / 384.089 ms, nearest-rank medians; interpolated 294.722 / 384.981) | `docs/perf/artifacts/wave2/vt-pty/raw/pty-drain.csv` |

The two dominant costs the baseline exposes are allocation churn on hot paths (cursor reads, OSC payloads, per-row memo keys, theme scans) and polling that runs forever (the config watcher). ConPTY child delivery dominates the PTY drain and is not Cacharrito's cost, so it is not attacked here. `docs/perf/wave2-baseline.md` was audited value by value in `...\wave5\07-docs-honesty.md`: no invented figure was found, but seven minor findings (nearest-rank medians, unverifiable rows, warmup inclusion) are scheduled for correction in wave 6.

Hard constraints that apply to every decision below:

- Rune stays the UI layer: no second windowing stack, no custom GPU renderer, no internal Rune API.
- The Rune pin (`037b027`) and `Cargo.lock` are unchanged; no dependency was added or bumped.
- The M0 contract (`crates/cacharrito-core/src/lib.rs`) is frozen for this wave; optimizations that would need a contract change were deferred.
- The license is TBD (Q2); no license file was touched.
- Nothing is committed: the checkout has no commits and the tree stays as working-tree changes.

## Decisions

| ID | Decision | Rejected alternative | Why it was rejected |
|---|---|---|---|
| D1 | Read the cursor through an inherent O(1) `VtEmulator::cursor()` that reads `term.grid()` directly; the UI consumes it instead of `view().cursor`. | Extending the `Emulator`/`ScreenView` contract (C01b) in this wave. | The M0 contract has an owner and needs a review; an inherent accessor gets the saving without freezing a new interface. Contract work stays open. |
| D2 | Keep damage row-granular with column bounds; bump a per-row generation that keys the Rune memo; reuse one `String` per frame for the memo key; compare selection by reference and the cursor link against cached values before cloning. | Per-cell damage, or rebuilding the whole grid per byte. | Per-cell rectangles multiply the 8-rect damage cap and the commit work; whole-grid rebuilds throw away Rune's row memo. Row granularity is the contract ADR-03 already chose. |
| D3 | Reuse the OSC payload buffer with `clear()`; release capacity above 8 KiB after dispatch; keep the documented caps. | `mem::take` on every sequence, or retaining capacity without a limit. | `mem::take` drops the capacity and reallocates on the next sequence; unlimited retention keeps large OSC 52 payloads alive. 8 KiB bounds the retained memory. |
| D4 | Drain PTY bytes with `as_slices()` + `extend_from_slice`, and take ownership of the drained `Vec` when `pending` is empty. | Copying byte by byte with `collect()`, or always copying the drained buffer into `pending`. | The copy is pure overhead; ownership transfer is only safe when `pending` is empty, which is checked. |
| D5 | Parse bundled themes once per process (`OnceLock` + clone) and cache `load_theme()` by path + mtime + length, only when mtime is settled (> 2 s), capped at 512 entries. | Re-parsing embedded themes on every scan; caching without an mtime/length key or without a bound. | Re-parsing is repeated work on every load; an unbounded or keyless cache could serve stale or grow without limit. |
| D6 | Back off the polling watcher exponentially from `poll_interval` (100 ms default) to `min(10×, 1 s)`, reset on change, and block on a stop channel instead of slicing the sleep. | Permanent 100 ms polling, or `notify`/inotify. | Permanent polling burns CPU forever; `notify` is a new dependency and `Cargo.lock` is frozen. The backoff is the bounded compromise. |
| D7 | Schedule cursor blink with `tx.wake_after(blink_remaining(t))` using `rem_euclid` on the period (never zero), so an idle blinking cursor needs ~2 wakes/s. | Leaving the blink to a 60 Hz animation loop. | A blinking cursor is a repaint every frame for no visible benefit; two wakes per second match the blink period. |
| D8 | Precompute the xterm 256-colour palette in `Appearance::from_config`; `Indexed` colours resolve against the table, truecolour still goes through `resolve`. | Converting the palette per cell on every repainted row. | The palette is fixed per appearance revision; per-cell conversion repeats the same work for every cell. |

### D1 · Cursor O(1)

`VtEmulator::cursor()` reads cursor position, VI mode, wide spacer, display offset, shape and visibility from `term.grid()` directly. `RenderEmulator::publish` used it at measurement time; `RenderTarget::update` now reads it directly. The M0 `Emulator::view()` still materializes the grid: measured at **2.00 allocations / 600,095 B** in 200×50 for both base and head (`...\wave5\06-allocs.md`), so a reader who expects `view()` to be cheap would be wrong. What improved is the frame path "advance → damage → cursor read with an invalidated view": **600,096 B / 2 allocations → 96 B / 1 allocation**, and the standalone cursor read **1 allocation / 600,000 B → 0 allocations** (`alloc_probe` scenarios I and D, `06-alloc-probe-{base,head}.txt`). No wall-time A/B exists yet.

### D2 · Row damage and memo

The damage contract is unchanged (`FrameDamage` with row ranges and column bounds, full frames on resize/alt-screen/theme change). Inside it, the damage tracker now compares selection by reference before cloning and refreshes the cursor hyperlink against cached values instead of rebuilding strings (`...\wave5\06-allocs.md` scenario G: `take_damage` alone stays at **1 allocation / 96 B**, base = head). In the UI, each row is keyed by `(row, generation)` and the memo receives a borrowed key; one `String` with capacity is reused per frame instead of a `format!` per row. The key-allocation mechanism probe (`...\wave4\a1-key-alloc\key_alloc.rs`, inventoried in `...\wave5\10-harness-index.md`) reports **50,000 → 1 allocation per 50,000 keys**; it is a mechanism check, not a frame measurement.

### D3 · OSC payload reuse

The router keeps its payload buffer across sequences and truncates to the documented caps (1 MiB, 8 MiB for 52/8); after dispatch it drops capacity above 8 KiB. On a 4 MiB OSC stream: **2,105,362 → 1,685,932 allocations (−19.92 %)** and **167,117,038 → 163,761,598 B (−2.01 %)**; the mixed stream goes **214,869 → 174,924 allocations (−18.59 %)** and **66,277,603 → 65,958,043 B (−0.48 %)** (`...\wave5\06-allocs.md`, `06-vt-probe-{base,head}.log`). The allocation win is real; the byte win is not ~19.9 % and must not be quoted as such.

### D4 · PTY drain

`drain_output` copies with `as_slices()` + `extend_from_slice` instead of a byte-by-byte `collect()`, and the session takes ownership of the drained `Vec` when `pending` is empty. In the ConPTY harness (4 MiB emitted by the child, 15 runs per pair, 10 in the final pair; `...\wave4\a3\raw-{aa,c02,final}-{base,head}\pty-drain.csv`) the `read_ns` median goes **4.7 → 0.8 ms** in the isolated C02 pair and **4.8 → 1.0 ms** in the final pair, with the same received bytes. The **total** drain time is not attributable: `wait_ns` is ~75–80 % of it and the A/A pair already varies 3.7 % in total and 10.5 % in `parse_ns`.

### D5 · Theme cache

`ThemeRegistry::bundled()` parses the embedded themes once per process; `load_theme()` caches by path + mtime + length. Six interleaved pairs were run (pairs 1–3 collided with other lanes' builds and are noisy; pairs 4–6 are the reported medians) with a scratch harness: `bundled` **24.5 → 0.2 µs (~122×)**, `discover` bundled-only **32.1 → 8.6 µs (~3.7×)**, `ConfigLoader::load` with 0 themes **47.6 → 23.1 µs (~2.1×)**, `discover` with 20 themes **1.07 → 0.391 ms (~2.7×)**, `load` 20 themes **1.11 → 0.415 ms (~2.7×)**, `validate_themes` **1.11 → 0.398 ms (~2.8×)**, `load_theme` **45.4 → 16.7 µs (~2.7×)**, `HotReload::start + drop` **2.26 → 1.67 ms (~1.35×)** (`...\wave4\theme\REPORT.md`; raw `before-run*.txt`/`after-run*.txt`). These are per-operation results, not app startup.

### D6 · Watcher backoff

The interval doubles from `poll_interval` (100 ms default) up to `min(10×, 1 s)` while nothing changes and resets on a change; the wait blocks on the stop channel. Idle CPU with the harness default 5 s sleep (the duration is not written in the artifact; scheduler quantum 15.6 ms) and 20 themes: base **171.88 / 250 / 171.88 ms** vs head **31.25 / 31.25 / 46.88 ms** (3 repetitions; `...\wave4\watch-harness\idle-cpu-ab.txt`). This is **wave-level** evidence: it mixes D5 and D6, and at 0 themes it sits at the noise floor. `PollingWatcher::poll` per call is unchanged (81/77.1 µs base vs 79.4/79.9 µs head with 0 themes; 528.7/559 vs 550.9/545.9 µs with 20 themes). Cold reaction after 3 s idle gets **worse**: median **321.6–347.3 ms → 808.98–809.13 ms** (`poll-react-ab.txt`), which is the expected 1 s ceiling plus the 250 ms debounce.

### D7 · Blink through `wake_after` and the PTY wake bridge

In `poll`, a blinking cursor schedules `tx.wake_after(blink_remaining(t))`, where `blink_remaining` uses `rem_euclid` over the period and never returns zero. Two unit tests cover the half-period advance and the deadline. There is no artifact for wake counts or idle CPU yet, so the "~2 wakes/s" is the design intent, not a measurement.

`crates/cacharrito/src/ui/wake.rs` adds `WakeBridge`: a thread blocks on `cacharrito-core`'s coalescing `Wake` condition variable and calls Rune's `Waker` when it fires, so PTY output reaches `poll` immediately instead of being polled, and it costs nothing while the session is idle (the thread is blocked, not timed). `Drop` sets a stop flag, wakes the condition variable and joins the thread. Two unit tests cover wake forwarding and drop/join. Wake counts and idle CPU were not measured in this wave, so the zero-idle-cost claim is the design, not a measurement.

### D8 · Precomputed palette

`Appearance::from_config` builds the 256-colour xterm table once per appearance revision; `fg`/`bg`/`term` map `Indexed` through it and leave the rest to `resolve`. Two equivalence tests assert the same output colour as the previous path. No allocation or frame measurement exists.

### H6 · Single TOML parse (follow-up)

`cacharrito_config::schema::parse` used to read each file twice: `toml_edit` for unknown-key and `schema-version` diagnostics, then `toml::from_str` for the values. It now parses once with `toml::de::DeTable::parse`, walks that same table for the diagnostics and deserializes `PartialConfig` from it with `toml::de::Deserializer`, so every span still points at the real key and no file is parsed twice. The frozen wave-6 base/head A/B reports `schema::parse` at **25.4 -> 11.9 us** (reference TOML) and **250 -> 119.7 us** (large TOML) in its original 15-pair run, and the wave-8 re-measurement on 8 pairs gives HL ratios **0.469** (95% CI 0.463-0.476) and **0.488** (0.476-0.508), both p = 0.0078: the same diagnostic output (11 equivalence cases, same messages, codes and file:line:column) with about half the parse time.

## Alternatives considered

| Alternative | Why it was not taken |
|---|---|
| Integrate Rune's internal `PaintKeep` | It is `pub(in crate::runtime)`, with no app-facing API; copying `PaintRec` or its flags would couple Cacharrito to internal Rune structure that can change between revisions. Node identity is already protected by the row memo (`...\wave2\06-rune-applicability.md:525-576`, via `...\wave3\backlog.md`). |
| `virtual_rows` for scrollback now | Blocked by `cacharrito-core`: no stable line id, per-line generation, global reflow revision or scroll offset is exposed to the UI, and the UI has no scrollback viewport. Building the Rune machinery before the core API would be work without a measurable saving (`...\wave2\06-rune-applicability.md:396-524`; `...\wave3\backlog.md`). |
| `RetainedRegion` around the terminal grid | The grid host is flexible (`w_full().h_full()`), so every resize produces `LayoutBoundsChanged` and falls back to a full view; `RetainedRegion` also rejects virtual lists, scroll and input inside the dirty region. Kept for future status bars/panels, not for the grid. |
| OS allocator (SegmentHeap/mimalloc + THP patch), PGO/link order, `dev-fast`/`release-quick`/`perf` profiles | They need new dependencies, CI or a representative training profile, and touch `Cargo.toml`/`Cargo.lock` (frozen); the figures that motivate them come from opencode-rune, not Cacharrito, so they are **not attributable** here. A separate task that Javier must authorize. |
| C12b · retain the event `Vec` capacity in `take_events` | Measured and **reverted** in wave 6: no attributable gain was recorded, and retaining capacity keeps memory after every event burst. The tree keeps `mem::take` (`vt/engine.rs`). No figure is cited because the wave-6 measurement record is not among the artifacts referenced here; the wave-5 changelog still lists C12b as pending. |
| Attack the ConPTY wait (~76 % of the PTY drain) | It is child delivery inside ConPTY, not Cacharrito's wrapper; `drain_output` and parsing are a small share. Optimizing Cacharrito does not move that bottleneck. |
| Merge the three byte scanners (C05) | It needs an A/B that proves the scanners cost something, which depends on C04 being measured first; parsing subtleties are a real risk. |

## Consequences

### Positive

- The cursor frame path drops from ~600 KB and 2 allocations to 96 B and 1 allocation; OSC allocations drop ~19.9 % on a 4 MiB stream; a 200-cell hyperlink row drops from 202 allocations / 6,868 B to 3 / 102 (`...\wave5\06-allocs.md`).
- Theme operations are 2.1×–122× cheaper per operation, and idle watcher CPU with 20 themes is lower in the raw harness (wave-level).
- Caches are bounded: 512 theme entries, 8 KiB retained OSC payload; the scrollback memory check shows no linear leak (private peak ~111–114 MiB from 301 to 3601 headless frames, max 114.21 MiB at 601; 10,000 scrollback lines cost 49.86 MiB, ~5,228.5 B/line, within 0.01 MiB of the wave-2 baseline; `...\wave5\05-memory-check.md`).
- The M0 contract, the Rune pin and `Cargo.lock` are untouched.

### Negative / trade-offs

- **Watcher latency:** a cold config change can take ~0.8 s to react (measured 808.98–809.13 ms median after 3 s idle vs 321.6–347.3 ms before). Hot reaction (~403–406 ms) is unchanged. Accepting this for live reload is a product decision that is still open.
- **Theme cache trust:** a replacement that preserves mtime and length (`cp -p`, `rsync -t`) can be served stale. The same trust rule already applies to the watcher.
- **OSC retention:** up to 8 KiB stays allocated between sequences; larger payloads are dropped after dispatch.
- **Event Vec:** capacity is not retained (C12b reverted), so an event burst reallocates again.
- **Cursor accessor:** the UI depends on the concrete `VtEmulator` accessor rather than the `Emulator` trait; C01b (contract) is still open.
- **Evidence scope:** everything is measured on the Windows development host. No decision here has been validated on Arch + KDE Plasma 6 + Wayland. A frame-level A/B now exists for the marginal frame cost (wave-level, wave 8: HL 0.507, p = 0.0078), but not per decision.

### Follow-ups (wave B and measurement gaps)

| Lane | Item | Status |
|---|---|---|
| B1 · M0 contract | C01b cursor in the contract, F8a `CursorView` in `FrameDamage`, C07b `add_row`/merge capacity, C09b write-input signature, C10 buffer defaults, G01 size guardrails | Pending; needs the M0 owner and Javier |
| B2 · UI integration | C01c remainder, F8b single cursor source, F7 per-frame deadlines, F9 resize during drag, H2b `resolve_theme` without rescan, H3b interruptible reload wait, H7 second synchronous load | Pending |
| B3 · Wake | F5 timed 5 ms wait in the wake bridge | Applied differently: the bridge blocks on the Wake condition variable (no timed wait); unit-tested, no wake-count measurement |
| B4 · Scanners | C05 triple scan per byte | Pending on C04 measurement |
| Outside wave B | C09a input/reply copies, M01 scrollback accounting, F10 split across H2b/H3b/F3 | Pending |
| Measurement | UI allocation harness A/A, `vt_probe` base/head timing, `bench_session` at 1/4/16 panes, stable PTY A/A, AB-w for F1/F2/F3/F4/F6/F11/R4, `powercfg`/ETW wake counts, target-hardware run | Pending |

## Evidence

| Decision | Harness | Artifact | Figure (Windows 11 MSVC dev host) | Attribution |
|---|---|---|---|---|
| D1 | `vt_probe` + `alloc_probe` | `...\wave5\06-alloc-probe-{base,head}.txt`, `06-vt-probe-{base,head}.log` | frame cursor path 600,096 B / 2 allocs → 96 B / 1 alloc; cursor read 1 alloc / 600,000 B → 0 | AB-c exact; AB-w pending |
| D2 | `alloc_probe`, `key_alloc.rs` | `...\wave5\06-alloc-probe-{base,head}.txt`; `...\wave4\a1-key-alloc\` | `take_damage` 1 alloc / 96 B → 1 / 96; memo key 50,000 → 1 alloc per 50,000 keys | Mechanism only; no frame measurement |
| D3 | `vt_probe` OSC/mixed streams | `...\wave5\06-vt-probe-{base,head}.log` (4 MiB, 20 runs) | 2,105,362 → 1,685,932 allocs (−19.92 %); 167,117,038 → 163,761,598 B (−2.01 %) | AB-c exact |
| D4 | PTY harness with ConPTY emitter | `...\wave4\a3\raw-{aa,c02,final}-{base,head}\pty-drain.csv` | `read_ns` 4.7 → 0.8 ms (C02), 4.8 → 1.0 ms (final) | Only `read_ns`; total not attributable |
| D5 | `harness-config` (theme) | `...\wave4\theme\REPORT.md` + `before/after-run*.txt` | 8 operations, ratios ~1.35×–122× | Attributable per operation |
| D6 | `watch-harness` | `...\wave4\watch-harness\idle-cpu-ab.txt`, `poll-react-ab.txt` | idle CPU 20 themes 171.88/250/171.88 → 31.25/31.25/46.88 ms; cold reaction 321.6–347.3 → 808.98–809.13 ms | Wave-level (mixes D5+D6); reaction is a direct backoff consequence |
| D7 | Unit tests only (blink + wake bridge) | - | No figure | Not attributable |
| D8 | Equivalence tests only | - | No figure | Not attributable |
| H6 | H6 harness, frozen base/head | `...\wave6\h6\REPORT.md`; `...\cacharrito-perf\wave8\raw\v-h6-parse-{ref,large}\` | reference 25.4 -> 11.9 us; large 250 -> 119.7 us (wave 6); HL 0.469 / 0.488 (wave 8) | AB-w measured (8 pairs, p = 0.0078) |

Supporting baselines that are **not** improvements and must not be read as one:

- Scene costs (`...\wave4\scenes\report.md`, debug binary 88,702,976 B, shared host, virtual 60 fps clock): marginal median ms/frame empty 0.706, 256 colours 2.017, scrollback 1.902, attributes 5.052, widths 4.255; first frame 13.86 / 35.61 / 34.03 / 58.55 / 36.30 ms. They are a new baseline for prioritizing the UI harness, not a before/after.
- Headless memory (`...\wave5\05-memory-check.md`): OS peak private 111.79 MiB at 301 frames, 114.21 MiB at 601 and 113.34 MiB at 3601 (max 114.21 MiB); no linear growth.

## Verification status

- `cargo test --workspace`: **336 passed, 0 failed** on Windows (wave-8 re-run) and **337 passed, 0 failed** in WSL2 Arch (wave-7 re-verification, `...\wave7\01-wsl-reverify.md`); `cargo clippy --workspace --all-targets -- -D warnings` clean on both hosts and `cargo fmt --all --check` clean on Windows (`...\wave5\01-windows-verify.md`, `02-wsl-verify.md`). The +1 in WSL comes from a platform-gated path test in `cacharrito-config`; PTY has platform-specific tests on both sides.
- The release build and smoke test pass (`...\wave5\08-release-smoke.md`); in release the tooling flags (`--list-scenes`, `--frames`) and `--version` are ignored and open the UI window.
- Still unverified: every decision on the target Arch + KDE Plasma 6 + Wayland hardware; AB-w for D1/D2/D7/D8; the watcher latency decision; the M0 contract items. D5 now has change-level A/B evidence (theme discover/load) and D6 wave-level CPU evidence (wave-8 re-measurement, `docs/BENCHMARKS.md`).
