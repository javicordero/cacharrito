# Size and memory pass (2026-12-18, Arch host)

**Status:** measured pass on this Arch Linux + KDE Plasma 6 + Wayland host (x86_64, 12 cores,
kernel 7.3.8-arch1-1). The host was shared and heavily loaded (1-minute load average 18 -> 6
during the session; the machine hung and restarted twice mid-session, and another session was
building concurrently in a separate checkout). After the hang, all builds ran sequentially with
`CARGO_BUILD_JOBS=2`. Absolute RSS values carry that variance; before/after pairs were taken
back to back in the same session where the method allows it. Only one repository change was
adopted: `strip = true` in the root `[profile.release]`. No source code changed, so the
second-pass speed numbers in [second-pass-2026-12-18.md](second-pass-2026-12-18.md) are
unaffected and were not re-run; no encoder/search path was touched.

## Binary size

| Build | Bytes | Method |
|---|---:|---|
| release, before | 77,311,944 | fresh `cargo build --release -p cacharrito` of the current tree |
| `strip` on a copy in /tmp | 60,433,792 | `cp` + `strip`, cargo artifact untouched |
| release, after (`strip = true`) | 60,420,488 | same build command; cost under load not a clean figure (see below) |

Delta: **-16,891,456 B (-21.8%)** from the profile change; the manual-strip cross-check agrees
within 13,304 B (build-id/content). Nothing else in the profile changed: `opt-level` stays the
release default (3), no LTO, no `codegen-units` change, `panic =` stays `unwind`.

Section sizes of the before binary (`size -A`): `.text` 42,373,875 B, `.rodata` 7,577,552 B,
`.eh_frame` 4,023,528 B, `.gcc_except_table` 2,508,216 B, `.rela.dyn` 1,871,544 B,
`.data.rel.ro` 1,367,720 B. The stripped copy has identical `size` totals; the 16.9 MB saving
is the symbol table (136,101 `nm` symbols) that `size` does not count as sections.

Sized-symbol attribution (`nm -S`, overlapping groups, 55.79 MB of sized symbols total; groups
overlap because Rune subcrates match the `rune` substring): rune (any) 25.06 MB, cacharrito
itself 2.70 MB, `image`/`png` 2.55 MB, wgpu 2.61 MB, naga 1.78 MB, aws_lc 1.57 MB, winit
1.06 MB, rustls 0.63 MB, svg/resvg 0.59 MB, rune-media 0.35 MB, regex 0.32 MB, alacritty 0.17 MB,
icu 0.06 MB, pdf 0.00 MB, hunspell 0.01 MB. Conclusions: the binary is dominated by Rune + wgpu/
naga + text shaping, as expected; the optional Rune features that a terminal does not use
(media, pdf-preview, web-video, svg) contribute little linked code because unreferenced rlib
objects are already excluded by the linker.

Verified from Rune's manifest at the pinned revision: the `tooling` feature (release
headless/`--snap`/`--frames` agent tooling, ~3.5 MB in Rune's own example figures) is **not**
in Rune's default features, and this release binary confirms it at runtime: it rejects
`--list-scenes` and `--headless`. Debug builds keep the tooling; the profile change does not
affect them.

### Evaluated and not adopted

- **`panic = "abort"` — rejected on source evidence, not measured by building.** Rune-core uses
  `catch_unwind` pervasively in its runtime (task pool, reply/task queue, lazy/selector cells in
  `crates/rune-core/src/task/`, `lazy.rs`), and rune-transfer does so for clipboard/drag
  callbacks. Under `panic = "abort"` those catches become process aborts, changing Rune's
  failure semantics. The upper bound of the saving is `.eh_frame` + `.gcc_except_table`
  (6.53 MB), part of which other unwind consumers keep anyway. Not worth the semantic risk.
- **LTO (thin/fat) — not measured in this pass.** The host hung and restarted twice during the
  session under parallel builds; the user's priority instruction then limited compilation to
  `CARGO_BUILD_JOBS=2` sequential. A thin-LTO experiment invalidates every fingerprint (full
  rebuild) and its link phase parallelises internally beyond that knob, so it was not run on a
  host that had just frozen. For scale: the plain unstripped->stripped release rebuild of the
  two changed crates at jobs=2 under concurrent load took 14m10s wall, so an LTO figure from
  this session would have measured contention, not LTO. Re-measure on a calm host; expected
  incremental gain over strip alone is modest next to the proven -21.8%.
- **`codegen-units = 1` — not changed.** No measured net size/performance gain was available
  without the same expensive rebuild; with LTO deferred it would also multiply build time at
  jobs=2. Revisit together with LTO.
- **Rune feature pruning — not changed.** Defaults left as-is: `png` backs the window-icon
  decode path, `embedded-fonts` is the text fallback (Cacharrito sets no `AppSpec::fonts`),
  `dbus`/`x11`/`accessibility` are platform surface. Measured linked sizes of the unused
  optional areas are already small (above), so pruning would trade behaviour risk for well
  under 1 MB.
- **rune-updater TLS stack (~2.3 MB of aws_lc + rustls symbols) — identified, not changed.**
  `rune_updater::entry` is called unconditionally from `main`, so the inactive-without-a-key
  updater (and its TLS stack) is linked. Gating it behind a non-default cargo feature would
  remove those bytes from source builds but changes self-update availability for distributor
  builds; that is a product/packaging decision for Javier, not a silent optimisation.
- **`unicode-segmentation` dependency — flagged by cargo's manifest lint, not removed.**
  `grep` finds no use in any crate source; cargo warns `consider removing the dependency`.
  Because it is unused, the linker already excludes it from the binary (no size effect).
  Removing it churns the canonical `Cargo.lock`; recommend a dedicated small change by Main
  rather than bundling it here.

## Memory (RSS/PSS)

Tools available without sudo on this host: none of heaptrack, valgrind/massif, perf, smem or
`/usr/bin/time` exist (checked). Measurements use `/proc/<pid>/smaps_rollup`, `wait4`
rusage peak RSS, and a temporary release harness in /tmp linking `cacharrito-core` by path
(deleted with /tmp on the host restart; the harness fed a real `VtEmulator` and printed
`VmRSS` from `/proc/self/status` per stage). Two harness runs agreed within ~40 KiB per stage.

### Core harness (200x50, default scrollback policy)

Real caps in code: `SCROLLBACK_DEFAULT_LINES = 10_000`, hard max 100,000, byte budget
64 MiB/pane converted at `cols * size_of::<Cell>()` (`Cell` = 24 B), so the effective limit is
`min(10_000, 64 MiB / (cols*24))` — 10,000 lines at 80 and 200 cols; the byte budget binds from
~280 cols up. `SEARCH_MATCH_LIMIT = 10_000` matches.

| Stage | VmRSS | Delta |
|---|---:|---:|
| harness start | 2.8 MB | — |
| empty `VtEmulator` 200x50 | 3.5 MB | +0.7 MB |
| after feeding 10,000 lines (~70 cols of text) | 50.9 MB | +47.4 MB (history: 9,951 lines, 1,990,200 cells, 47,764,800 B by `history_usage`) |
| search `"e"` at the 10k match cap, result retained | 51.6 MB | +0.7 MB (payload 10,000 x 32 B = 320,000 B) |
| `ViewBuffer` rendered from the emulator | 52.8 MB | +1.2 MB |
| second pane fed 10,000 lines | 101.3 MB | +48.5 MB |
| third pane, idle/empty | 101.3 MB | +0.004 MB |
| everything dropped | 8.8 MB | allocator high-water retention ~5 MB over start |

Reading: **scrollback cells dominate own-code RAM** (~4.8 MB per 1,000 lines at 200 cols;
~1.9 MB at 80 cols) and are already bounded by the documented config cap and 64 MiB/pane byte
budget — not changed, because lowering the default would visibly reduce history. An idle pane
costs ~nothing (the alacritty grid grows the ring buffer on demand), search results are capped
at 320 KiB payload, and the rendered `ViewBuffer` adds ~1.2 MB. One full 200x50 pane with
10k scrollback lines sits at ~51 MB RSS in the harness, inside the 64 MiB PSS acceptance budget
(PSS <= RSS, and this harness has no GPU/window). No cap was missing: PTY output buffer
(`VecDeque::new`, grows to high-water, 8 MiB cap), session pending buffer (256 KiB limit,
drained buffer adopted in place; retained capacity <= ~0.5 MiB/pane and intentionally reused),
pending events (256/pane), per-row `LinkTable` (visible rows only, cleared on rebuild; the
per-row hash capacity is retained but bounded by grid size), `VtEmulator::cells` viewport cache
(dropped on scroll/resize), UI `search_matches` (replaced with an empty `Arc` — no allocation —
when search closes or new output arrives). The Windows 64 MiB stack workaround is compile-time
debug-only and virtual; on Linux the live sample below shows VmSize 973,296 KiB vs VmRSS
74,508 KiB, i.e. not resident.

### Process level

Headless debug binary, `--frames 301`, peak RSS via `wait4` rusage, n=5 medians:
`terminal-empty` 114,660 KiB, `terminal-scrollback` 116,780 KiB, `tabs-dark` 117,536 KiB
(the scrollback scene is only ~2.1 MB over empty because its emulator is dropped before the
GPU peak; the scene feeds 10,000 lines at 80x24). `--list-scenes --json` peak median
43,848 KiB (n=5). These are debug-profile figures; release omits Rune tooling (verified above),
so no release headless equivalent exists.

Live windowed release binary on KDE Wayland, idle, `smaps_rollup` at 6 s and 16 s (identical
both times — no idle growth):

| | RSS | PSS | Private_Dirty |
|---|---:|---:|---:|
| before (unstripped) | 72.76 MiB | 67.92 MiB | 55.87 MiB |
| after (`strip = true`) | 77.41 MiB | 62.98 MiB | 18.80 MiB |

The deltas point in opposite directions and the two samples straddle a host restart (cold page
cache, GPU/shared-memory accounting, a concurrent build session), so **no RAM change is claimed**:
strip removes file-backed symbol pages but touches no runtime allocation, and no source changed.
Treat idle release RAM as ~63-68 MiB PSS on this host, dominated by Rune/GPU/font caches after
the first frame (25 threads live).

## Verification (this host, sequential, CARGO_BUILD_JOBS=2)

- `cargo check -p cacharrito-core -p cacharrito-config` — pass
- `cargo check -p cacharrito` — pass
- `cargo build --release -p cacharrito` — pass, 60,420,488 B (14m10s wall under concurrent
  load at jobs=2; contention figure, not a build-cost claim)
- `cargo fmt --all --check` — pass
- `cargo clippy --workspace -- -D warnings` — pass (one pre-existing manifest warning about
  the unused `unicode-segmentation` dependency, not introduced by this change and not denied)
- `cargo test --workspace` — pass, 421 passed / 0 failed on this host
- `git diff --check` — pass for `Cargo.toml` (the only code-adjacent file this pass touched)

## Host incident note

Mid-session the machine hung (1-minute load average ~18) and restarted twice, losing /tmp.
Per the priority instruction: builds were stopped, parallelism limited to jobs=2 sequential,
and processes were inspected with bounded `ps`. The only cargo/rustc processes found belonged
to another checkout (`/home/javi/Escritorio/marco`) and were left alone; no orphaned
cacharrito build of this session was found or killed. No other checkout was touched.
