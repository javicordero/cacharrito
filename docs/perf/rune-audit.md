# Cacharrito · row projection and idle audit (2026-12-12)

Windows 11 MSVC, Ryzen 7 7800X3D, Rust 1.99.1, release, locked dependencies,
Rune 037b027. Base 594dc966 with only the ignored probe added; candidate
is the working tree accompanying this report. These are development diagnostics,
not M12 results. [Raw observations](rune-audit.json).

## Preparing a damaged row

Run `cargo test --locked --release -p cacharrito --bin cacharrito row_projection_probe -- --ignored --nocapture`.
For the base, copy just this test into the same test module. Alternate fresh test
processes AB/BA three times. Each process runs blank, ASCII and indexed colour
in that order, 50,000 calls to the actual `paint_row` per case after one sample.
200 columns, default appearance, 8 × 14 metrics, foreground changes every
cell and background every four in the last case. The host used the platform
monospace fallback. Medians of six elapsed times divided by the iteration count:

| Case | Base ns/row | Candidate ns/row | Output capacity in bytes, base → candidate |
|---|---:|---:|---:|
| Blank | 222.8 | 153.6 | 496 → 0 |
| ASCII | 1399.1 | 609.1 | 696 → 200 |
| Indexed | 2900.9 | 2691.2 | 25800 → 20648 |

Capacity is text bytes plus the two vector capacities times element size,
not allocator overhead, peak memory or retained Rune nodes. Timing includes
dropping the output, excludes row capture, memo lookup, shaping, layout and GPU.
There is no claim about full frames or mixed real-world terminal workloads.

The common path skips both style painters when the visible prefix has default
colours and attributes. On filling the first four spans, foreground transitions
give a reservation hint, never a styling decision. Attribute-only changes can
underestimate it and colours resolving to the same value can overestimate it.
An earlier combined text/style loop with lazy vectors took 3136.5 vs 2871.4
ns/row for indexed colour in its own comparison. We discarded that combination;
the experiment does not isolate which change caused the difference.

## Wakes and ownership

The configuration watcher now receives the initial source list, queues the
owned event and invokes a callback. The UI drains it directly. This removes
the second configuration load at watcher startup, the relay thread with a
100 ms timeout, and its shadow copy of the active configuration. The separate
PTY bridge already blocks without a timeout. The test
`notification_follows_publication_and_survives_rejection` checks both outcomes.

Rune's [visibility contract](https://github.com/anomalyco/rune/blob/037b027/crates/rune/src/el/tx/window.rs)
wakes poll on a visibility change. Only cursor blink scheduling is gated.
After processing the PTY, poll schedules the earliest outstanding engine
deadline via [wake_after](https://github.com/anomalyco/rune/blob/037b027/crates/rune/src/el/tx.rs).
`visible_damage_can_coexist_with_a_pending_sync_deadline` exercises visible
text followed by DEC 2026 in one batch; the old empty-damage heuristic missed
this case. The session test checks that expiry needs no PTY wake.

Idle smoke: build with `cargo build --release --locked -p cacharrito`, launch
each executable without arguments in ABBA order, allow 3 s to settle, then
sample the parent process for 6 s without input. Windows Process.TotalProcessorTime
delta, Threads.Count and WorkingSet64 at the end; a window handle was present.
28 → 27 threads in both pairs. CPU samples were quantized in 15.625 ms steps
and working sets varied; neither supports a process-level improvement claim.
No wake trace, pixel comparison or native Arch/KDE validation was performed.
