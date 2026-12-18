# Second optimisation pass (2026-12-18, Arch host)

**Status:** measured optimisation pass on the development host below. Only
changes with a before/after number under the same method are claimed. The
host is the product target class (Arch Linux + KDE Plasma 6 + Wayland,
x86_64, 12 cores, kernel 7.3.8-arch1-1) but it was **shared and heavily
loaded** during the session (1-minute load average between about 18 and 6;
other workloads were running). Absolute values are therefore depressed and
are not comparable with the Windows wave-2 baseline in
[wave2-baseline.md](wave2-baseline.md). Before/after pairs were taken back
to back in the same session; medians and minimums inside each run were
usually within a few percent.

Method: a temporary release harness outside the repository linked against
`cacharrito-core` by path and timed public APIs (VT parse, damage render,
`search_all`, encoder, hyperlink lookup, session poll with a mock PTY), plus
the existing `row_projection_probe` ignored test (debug profile; the release
test build is currently broken by the cfg-gated `MockPty` in app tests) and
headless `--frames` traces. The harness was deleted after the run; this note
is the aggregated record.

## Bottlenecks measured before any change

| Path | Median (before) | Notes |
|---|---:|---|
| `search_all`, literal sparsely present, 10k lines x 80 cols | 21-23 ms | includes regex compile (~0.05 ms, negligible); precompiled query same |
| `search_all`, no match, 10k x 80 | 21-22 ms | one DFA scan of ~800k cells |
| `search_all`, no match, 10k x 200 | 52-54 ms | ~2M cells |
| `search_all`, `"e"` hitting the 10k match limit, 10k x 80 | 16-17 ms | per-match DFA restart overhead dominates |
| Incremental search typing, 6 prefixes of `needle` | ~141 ms total | each keystroke in the find box re-searches the whole scrollback on the UI thread |
| VT parse, 4 MiB synthetic, `VtEmulator` | ~135 ms | alacritty alone ~109 ms; OSC router alone ~11 ms (about 10% of alacritty) |
| `paint_spans`, 200 styled cells, 100 highlights (debug probe) | 233 us/row | 41 us/row with no highlights: the per-cell scan over all ranges dominates |
| `render` full 200x50 / 1 damaged row / empty damage | 0.17 ms / 0.003 ms / ~0 | core damage path already fine |
| Idle damage take + render | ~1.8 us/call | background pane cost at core level |
| Encoder, 300k Kitty keys / SGR mouse / plain keys | 14.7 / 20.4 / 10.7 ms | 36-68 ns/event; paste 1 MiB ~0.25 ms/MB; prior pass gains intact |
| `hyperlink_at` miss, 100k calls | 0.98 ms | ~10 ns/call; hover is not a bottleneck |

## Changes (small, reversible, no new dependencies)

1. **Literal fast scan for `search_all`** (`vt/view.rs`, `vt/mod.rs`).
   Queries built by `SearchQuery::literal` now carry their text and case
   sensitivity (engine rule: no uppercase in pattern = case-insensitive).
   `search_all` streams the grid once with a KMP scan, mirroring the engine
   feed exactly: wide spacers skipped (wide glyph fed once at its leading
   cell, match end at its trailing cell), combining extras not fed,
   unwrapped breaks reset, wrapped lines joined. Single-step `search` and
   raw-regex queries keep the engine DFA walk.
   Equivalence was verified with a 35-case battery (wrapped matches, wide
   and accented text, combining sequences, metacharacters, limits,
   trailing spaces, case variants) diffed before/after: identical output,
   including the engine iterator quirk that a single-space search also
   matches one extra blank cell at (bottom + 1, 0), which the scan
   replicates. Three chars whose simple case folding differs from their
   lowercase mapping (U+03C2 final sigma, U+017F long s, U+00B5 micro sign)
   bail out to the DFA walk when either side carries them, so folding
   semantics stay identical. Side benefit observed in the probe: the DFA
   walk panicked (index out of bounds in alacritty) for a single-space
   search on one small wrapped grid; the literal path no longer takes it.
2. **Ground-state skip in the OSC router and mode tracker**
   (`osc/mod.rs`, `vt/modes.rs`). In ground state both scanners now skip
   ahead to the next ESC/C1 byte instead of dispatching per byte; state
   machines and chunk-boundary behaviour are otherwise unchanged.
3. **Advancing highlight pointer in `paint_spans`** (`ui/terminal.rs`).
   Highlights from `search_columns` are sorted and non-overlapping, so a
   pointer walk replaces the per-cell scan over every range.

## After (same harness, medians)

| Path | Before | After | Factor |
|---|---:|---:|---:|
| `search_all` needle sparse 10k x 80 | 22.5 ms | 12.0 ms | ~1.9x |
| `search_all` no-match 10k x 80 | 21.9 ms | 11.9 ms | ~1.8x |
| `search_all` needle sparse 10k x 200 | 52.6 ms | 32.4 ms | ~1.6x |
| `search_all` `"e"` at 10k limit 10k x 80 | 17.0 ms | 3.1 ms | ~5.5x |
| Incremental typing, 6 prefixes total | 141 ms | 63-77 ms | ~2x |
| OSC router alone, 4 MiB | 11.0 ms | 7.4 ms | ~1.5x (10% -> 7% of alacritty-alone parse in paired runs) |
| `paint_spans` 100 highlights (debug probe) | 233 us/row | 48 us/row | ~4.9x (no-highlight baseline 41 us/row) |

A final low-load repeat of the search benches (load ~6) read 5.0 ms
(needle sparse), 4.7 ms (no-match) and 1.1 ms (hit-limit); those absolutes
are not a before/after pair because the load changed.

Full `VtEmulator` parse improved in the same direction (135 ms before;
93-110 ms in after runs) but run-to-run load swings on this host are larger
than the remaining scanner share, so no precise parse factor is claimed.
Chunked (4 KiB) vs one-shot alacritty parse measured equal in the harness,
so the engine chunking is not a bottleneck.

## Reviewed and intentionally not changed

- **Row-memo highlight clones**: the clone is only non-trivial when a row
  carries matches, and the measured cost sits in `paint_spans` (fixed
  above), not in the version clone. Left as is.
- **`format!` keys for cursor, dividers, panes and tabs per frame**:
  single-digit allocations per pane/tab/frame, orders of magnitude below
  the ~2-3 ms steady frame CPU measured headless; left as is.
- **`app.rs` size (god-object)**: no profile evidence of a cost; poll with
  an idle split pane measured ~1 us and massive output in one pane with a
  second idle pane cost the same as a single pane (mock-PTY session bench;
  absolute latency there is dominated by the reader thread, the
  single/split delta is the signal). No refactor.
- **Damage in splits**: per-pane damage already renders only damaged rows
  into each pane buffer (0.003 ms for one row at core level).
- **Startup**: `scripts/bench.sh --skip-build --skip-tests` after the
  changes: `--list-scenes --json` median 9.94 ms, max peak RSS 43,122,688 B
  (debug binary, this host; no same-host before value was captured, so no
  delta is claimed). Headless `--frames 301` on the `terminal-scrollback`
  scene: ~2.2 ms p50 forced frame CPU in the final run (load-dependent;
  the scene carries no search highlights, so it does not exercise the
  paint change).
- **pwsh snippet overhead and Windows paths**: not measurable here (no
  pwsh/PowerShell and no Windows host on this machine).
