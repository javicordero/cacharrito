# Third optimisation pass (2026-12-18, Arch host)

**Status:** measured pass on this Arch Linux + KDE Plasma 6 + Wayland host (x86_64,
12 cores, kernel 7.3.8-arch1-1). The host was **calm** this time (1-minute load
average 0.6-2.5, versus 18 -> 6 in the two previous passes), but still shared.
All builds ran sequentially with `CARGO_BUILD_JOBS=2`, one cargo process at a
time, per the host-protection instruction after the earlier hangs. No `git
add`/`commit`/`push` was run. The only repository change adopted on evidence is
the comment above `[profile.release]` in the root `Cargo.toml` (`strip = true`
stays; LTO was measured and reverted, see below). No source code changed: every
re-profiled item in Task 2 was left intact with the number that discards it.

## Task 1 - LTO, measured (the main pending item)

Variants were built sequentially with `CARGO_BUILD_JOBS=2 cargo build --release
-p cacharrito` and timed with wall clock. Runtime micro-measurement: the durable
release harness `vt_probe` (`crates/cacharrito-core/examples/vt_probe.rs`,
`--runs 15 --warmups 3 --mib 4`), plus a secondary process-exec timing of the
release binary's `--help` argument-error exit (n=25). The first thin-LTO probe
run, taken right after the 11m36s build at load ~2.4, read 10-15% slower; an
interleaved re-run of the saved thin probe binary against the no-LTO probe at
the same load (~2.0) disproved that transient, so only the interleaved pair is
used as evidence below.

| Variant | Release binary | Build (jobs=2) | `vt_probe` median (interleaved, load ~2) |
|---|---:|---|---|
| (a) current: `strip = true`, no LTO | **60,729,736 B** | 29.24 s warm incremental (3 workspace crates); one-crate touch rebuild 20.70 s | text 96.1-97.2 MB/s, sgr 79.2-79.6, mixed 80.3-80.6, view 200x50 80.5-85.6 us/op |
| (b) `lto = "thin"` (+ `strip = true`) | **60,406,840 B** (-322,896 B, -0.53%) | 696.92 s full rebuild (the profile change invalidates every fingerprint); one-crate touch rebuild **287.01 s** | text 97.8-98.1 MB/s, sgr 79.7, mixed 80.6-81.3, view 200x50 80.4-87.5 us/op |

Notes on the numbers:

- The (a) size is a rebuild of the current tree. The size pass recorded
  60,420,488 B at 23:15 on an earlier tree with the identical profile; the
  source grew between builds, the profile did not change. The thin comparison
  above is same-tree, so the -0.53% is the LTO effect, not tree drift.
- The `vt_probe` binary itself shrank more under thin LTO (709,128 ->
  651,600 B, -8.1%): small binaries gain proportionally more. The shipping
  60 MB binary gains only 0.53% because Rune/wgpu code dominates and is
  already one large crate graph.
- Runtime: interleaved medians overlap within ~2% on every stream (the `osc`
  stream swings both ways between runs and is not used as a signal). The
  `--help` exec median (1.549 ms without LTO vs 1.686 ms with, ranges
  1.35-2.49 ms) also overlaps. **No runtime gain was measured.**
- Build cost is the deciding factor: a one-crate incremental release rebuild
  took **287.01 s with thin LTO versus 20.70 s without it** (same touched
  file, same jobs=2, back to back) - roughly 14x, paid on every release
  relink. On a cold CI build the LTO link is paid every time as well; at
  higher job counts the thin link parallelises better than at jobs=2 here
  (unmeasured: this session capped jobs at 2 to protect the host). Javier
  should weigh that CI cost explicitly if thin LTO is ever adopted for
  packaging-only release builds.
- Variant (c), `lto = "fat"` with `codegen-units = 1`, was **not run**, per
  the pass rule (only if thin shows a gain with defensible build time): thin
  showed no runtime gain, and its full build already took 697 s at jobs=2;
  fat LTO with one codegen unit serialises codegen per crate and merges all
  bitcode in a single link, so the expected cost is a multiple of thin for an
  expected additional saving well under ~1%. Not defensible here.

**Decision: revert to (a).** The root `[profile.release]` is again exactly
`strip = true` (60,729,736 B on this tree), preserving the proven -21.8%
strip saving from the size pass. `panic = "abort"` remains rejected (Rune-core
uses `catch_unwind` pervasively; see the size pass).

**To revert/adopt LTO in one line:** delete the `lto = "thin"` line under
`[profile.release]` in the root `Cargo.toml` (keep `strip = true`); to retry
thin LTO, add that one line back.

## Task 2 - Re-profiling the items left "without evidence"

Method: the durable `vt_probe` (release), a temporary in-workspace harness
example linking `cacharrito-core` (built, run, then deleted; its numbers are
recorded here), the ignored `row_projection_probe` test (debug),
`scripts/bench.sh` (debug, `--skip-tests`), headless `--frames` traces (debug),
`wait4` rusage peak RSS per child, and `/proc/<pid>/smaps_rollup` on the live
release binary. No sudo tools: `perf` and `/usr/bin/time` are absent on this host.

| Item | Measured (this pass) | Verdict |
|---|---|---|
| `format!` keys (cursor/divider/pane/tab) per frame | 25.2 ns per divider key, 24.9-25.2 ns pane, 25.3 ns cursor (1M iterations each). Even ~25 keys/frame is ~0.6 us against a ~0.9-2.0 ms frame. | No evidence; intact. |
| Row-memo clones (`paint_row`/`paint_spans`) | `row_projection_probe` (debug, 50k rows/case): blank 2.93 us/row, ascii 6.77 us/row, styled 31.63 us/row. The cost sits in span painting; the highlight scan was already fixed by the advancing pointer in pass 2 (233 -> 48 us/row with 100 highlights, debug). Memo rows only repaint when invalidated. | No new evidence against the clone; intact. |
| `app.rs` poll/idle | Core idle `take_damage`: 53.3 ns/call (200k calls). Headless at-rest frames draw none; the forced empty-scene frame (p50 0.884 ms, debug) is Rune layout/render, not poll. Pass 2's mock-PTY session poll (~1 us idle) stands. | No evidence; intact. |
| Reflow with large scrollback | 9.34 / 9.43 ms per resize cycle (200x50 <-> 80x24, two resizes + two views, 9,951 history lines), i.e. ~4.6 ms per resize, almost all inside alacritty's reflow (`view()` itself is ~80-90 us at 200x50 in `vt_probe`). | Real but library-internal; the only lever is the history cap (already 10k lines / 64 MiB per pane). Intact. |
| Search (re-confirmation) | 200-col grid, 10k lines of ~64 chars: needle sparse 10.20 / 10.06 ms, no-match 10.05 / 10.00 ms, `"e"` at the 10k cap 2.44 / 2.40 ms, two runs. Pass 2's KMP scan holds. | Already optimised; an incremental search would be architectural and speculative. Intact. |
| Startup to first frame | `--list-scenes --json` (debug, `bench.sh`, n=10+2 warmup): median 9.247 ms, mean 9.040 ms, min 7.075 ms, max 9.779 ms; peak RSS max 38,105,088 B via the `/proc` polling fallback (no `/usr/bin/time`; may miss the true peak). Headless `--frames 301` (debug): GPU init 192-218 ms; first frame empty 12.24 ms, scrollback 35.67 ms, tabs-dark 35.22 ms; frame CPU p50 empty 0.884 ms, scrollback 2.036 ms, tabs 1.754 ms. | Dominated by Rune GPU init (~200 ms) plus one-off first-frame scene paint; no app-level bottleneck identified. Intact. |

### Memory scenarios (calm host this time)

Core harness (release, two runs agreeing within ~130 KiB per stage; VmRSS from
`/proc/self/status`, history bytes from `history_usage`):

| Stage | VmRSS | Delta / note |
|---|---:|---|
| start | 2,896 KiB | |
| empty 200x50 emulator | 4,168-4,304 KiB | idle pane ~+1.3 MB over start |
| + 10,000 lines at 200x50 | 51,620-51,748 KiB | history 9,951 lines, 47,764,800 B - scrollback cells dominate |
| + search `"e"` retained (10k cap) | 52,444-52,508 KiB | payload 320,000 B; ~+0.8 MB RSS with allocator arenas |
| + 2nd pane 100x40 with 10k lines (split proxy) | 77,580-77,644 KiB | +25.1 MB for 23,906,400 history bytes |
| + each further 80x24 tab with 10k lines | 96,236 -> 116,220 -> 135,548 KiB | +~19.5 MB per tab (19,155,840 history bytes each) |
| all dropped | 105,060-105,124 KiB | allocator high-water retained by the process, reused by later allocations; not a leak |

Reading: identical conclusions to the size pass, now reproducible on a calm
host. One 200x50 pane at the 10k cap is ~51.7 MB VmRSS (PSS <= RSS; the harness
has no window/GPU), inside the 64 MiB-per-pane budget. Idle panes cost ~1 MB,
search results are capped at 320 KiB payload, and scrollback remains bounded by
the documented config cap and 64 MiB/pane byte budget. No cap was missing; no
change made.

App level: debug headless scenes, `wait4` peak RSS (n=3 medians):
`terminal-empty` 125,092 KiB, `terminal-scrollback` 128,448 KiB, `tabs-dark`
128,156 KiB (the size pass recorded 114,660 / 116,780 / 117,536 KiB on the
earlier binary; the source has grown since and the profile only affects
release, so the delta is not profile-attributable - and the
scrollback-over-empty delta stays small, ~3.4 MB, because the scene emulator is
dropped before the GPU peak). Live windowed release binary, idle at 9 s on KDE
Wayland: RSS 80,220 KiB, PSS 65,149 KiB, Private_Dirty 19,800 KiB, 28 threads -
unchanged within variance from the size pass (RSS 77.41 MiB, PSS 62.98 MiB,
Private_Dirty 18.80 MiB), as expected since no runtime code changed.

## Task 3 - cargo-deny

`cargo deny --version` and `cargo deny check` both fail with exit 101
(`error: no such command: deny`): cargo-deny is not installed on this host and
was not installed (heavy install prohibited by the task). **Manual check
pending for Javier:** run `cargo deny check` (or install cargo-deny) when
convenient.

## Verification (this pass, sequential, CARGO_BUILD_JOBS=2)

- `cargo check -p cacharrito-core -p cacharrito-config` - pass (pre-existing
  manifest warning: unused `unicode-segmentation` dependency in core)
- `cargo check -p cacharrito` - pass
- `cargo test --workspace` - pass: 434 passed, 0 failed, 1 ignored
- `cargo fmt --all --check` - pass
- `cargo clippy --workspace -- -D warnings` - pass (pre-existing manifest
  unused-dependency warnings only: `unicode-segmentation` in core, `thiserror`
  in config; these are cargo lints, not denied rustc warnings, and predate
  this pass)
- `git diff --check` - pass
- `cargo deny check` - not available (see Task 3)

## Not measurable on this host/session

- Windows (MSVC) paths and the pwsh shell-integration snippet: no Windows
  host, no `pwsh`/`powershell` binary here.
- `perf` profiles: `perf` is absent and no sudo tooling was used; hotspots
  above come from harnesses/probes, not sampling.
- GPU time, frame pacing and key-to-screen latency: headless traces use Rune's
  virtual 60 fps clock (CPU work per frame only).
- Thin LTO at CI job counts above 2 (the jobs=2 cap here inflates the link
  cost) and fat LTO / `codegen-units = 1` (not run, per the decision rule).
- Release-mode equivalents of the debug scene/startup figures: release omits
  Rune's headless tooling (verified in the size pass), so those remain
  debug-profile numbers.