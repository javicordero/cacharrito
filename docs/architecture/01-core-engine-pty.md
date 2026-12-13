# ADR 01 - Terminal core engine, PTY and sessions

- **Status:** accepted for v1 · **Date:** 2026-12-11 · **Project:** Cacharrito (#002), Rust + Rune
- **Target:** Arch Linux + KDE Plasma + Wayland (dev host: Windows 11 + WSL2 Arch) · **Supersedes:** none

## Implementation status (2026-12-11)

| Decision | Status |
|---|---|
| `Emulator` over `alacritty_terminal` 0.26.0 | **Implemented** (`cacharrito-core::vt`, M1) |
| `portable-pty` behind `PtySession` | **Implemented** (`cacharrito-core::pty`, M4) |
| Per-pane threads | **Implemented**: reader, writer and exit watcher (three) |
| UI-thread parsing with a 256 KiB / 2 ms budget | **Implemented** |
| Session tree, tabs and splits | **Core implemented**; the Rune tabs/panes UI is pending (M7) |
| Scrollback, reflow and damage | **Implemented**; the resize suite covers reflow |
| Input encoders | **Implemented** in `session/encoder.rs`; the UI currently routes keyboard only (M6 pending) |
| OSC router | **Implemented** for 0/2, 7, 8, 52 and 133; notifications (9/99/777) and 1337 are not |
| Search | Core `SearchQuery` implemented; the cancellable UI worker is pending |

## Context

Cacharrito must replace Kitty for daily development while drawing through Rune. Rune owns the window, event loop, GPU surface, text shaping and input plumbing; it has no PTY, no VT parser and no screen model. This ADR fixes the terminal core Rune renders and the boundary between the two. No Rune API is assumed here: `cacharrito-core` must build and test without Rune. Inputs: research reports 01-09, 11, 13, 15 and 16 in `docs/research/`.

## Decisions

| Area | Decision |
|---|---|
| Emulation engine | `alacritty_terminal =0.26.0`, using `Term`/`Grid`/`Selection` only |
| Parser | `vte 0.15.0` via `alacritty_terminal::vte`; Cacharrito owns the `Processor` |
| PTY | `portable-pty =0.9.0` behind Cacharrito's `PtySession` trait |
| PTY backends | Unix `openpty` (portable-pty); Windows ConPTY for dev only |
| Threads | 3 per pane (reader, writer, exit watcher); VT parsing on the UI thread with a budget |
| Channels | Unbounded writer queue; bounded output buffer + `Waker` for coalesced reads |
| Session model | `SessionManager` -> `Tab` -> binary split tree -> `Pane` -> `TerminalSession` |
| Grid/scrollback | `alacritty_terminal` ring grid; 10k lines default, 100k max, byte-capped |
| Resize/reflow | `Term::resize` then `PtySession::resize`, at most once per frame |
| Damage | Row ranges with column bounds from `TermDamage` + cursor/selection deltas |
| Input | Cacharrito-owned encoders (xterm, Kitty keyboard, mouse, paste, focus) |
| Boundary | `cacharrito-core` (no UI) <-> `cacharrito` binary (Rune UI) |

## 1. Emulation engine

**Decision:** `alacritty_terminal` 0.26.0 (pinned exactly) as the v1 screen engine behind a Cacharrito-owned `Emulator` trait. Use only `Term`, `Grid`, `Selection`, `RegexSearch` (wrapped as Cacharrito's `SearchQuery`), `TermMode` and the `vte` re-export; never its `event_loop`, `tty`, `thread`, `sync` or config modules (Cacharrito owns PTY, threads and configuration).

Why: it is a complete headless VT engine with the **mode surface input encoding needs** (mouse 1000/1002/1003/1005/1006, focus 1004, bracketed paste 2004, alt screen 1049, Kitty keyboard flags, synchronized-update bookkeeping in `vte`), per-line damage with column bounds, reflow, ring scrollback, selection, vi mode and a large recorded-session ref-test suite. `avt 0.21` models only a handful of DEC modes; its parser drops the rest with `filter_map(dec_mode)`, so mouse or Kitty-keyboard modes could not even be observed. Apache-2.0; no winit, glutin or font stack.

Accepted gaps, handled outside the engine:
- No UAX #29 grapheme cells (base + up to 9 zero-width extras): cluster in the render/copy layer with `unicode-segmentation`; fork if emoji/Indic break.
- No OSC 7 (cwd), OSC 133 (shell marks) or notifications: Cacharrito `OscRouter` (section 6).
- Alt screen only 1049 (no 47/1047/1048): test tmux/vim; fork trigger if a real app breaks.
- No modifyOtherKeys, 1015/1016 mouse, sixel or Kitty graphics: v1.x or a later ADR.

It is a 0.x crate with breaking minor releases: pin, wrap, and vendor its ref recordings.

## 2. PTY

**Decision:** `portable-pty =0.9.0` behind Cacharrito's own multiplatform trait:

```rust
pub trait PtySession: Send {
    fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError>;
    fn resize(&mut self, size: PtySize) -> Result<(), PtyError>; // cols, rows, pixels
    fn drain_output(&mut self, max: usize) -> Vec<u8>;
    fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError>;
    fn terminate(&mut self, grace: Duration);
}
pub fn spawn(shell: &ShellSpec, size: PtySize, wake: Wake) -> Result<Box<dyn PtySession>>;
```

The trait is byte-oriented and carries **no signals, termios, fds or process groups**. Ctrl+C is the byte `0x03`, never a terminal-generated signal. `resize` maps to `TIOCSWINSZ` (SIGWINCH) on Unix and `ResizePseudoConsole` on Windows; `terminate` maps to SIGHUP -> SIGKILL on Unix and `TerminateProcess` + `ClosePseudoConsole` on Windows. Shell defaults, environment and path translation live in platform modules, not in the PTY. portable-pty (MIT, maintained inside WezTerm) supplies `openpty`, `setsid` + controlling tty, `TIOCSWINSZ`, ConPTY and a `ChildKiller`; the trait keeps it replaceable by `rustix` + `windows-sys` if it stalls.

## 3. Threads, channels and frame budget

Per pane, `PtySession` owns three OS threads:
- **Reader** (`cacharrito-pty-reader`): blocks on `read(64 KiB)`, appends to a shared output buffer, calls `wake()`. The buffer is capped (default 8 MiB); when full the reader blocks on a condvar, propagating backpressure to the kernel PTY and the child. Output is never dropped.
- **Writer** (`cacharrito-pty-writer`): owns the master handle and writer; consumes `Write(bytes)`, `Resize(size)` and `Shutdown`. The UI enqueues into an unbounded channel (input is human-paced) and never blocks.
- **Exit watcher** (`cacharrito-pty-exit`): reaps the child, stores its `ExitStatus` and wakes the UI. Needed because ConPTY's output pipe can stay open after the client exits; the UI thread never waits for the child.

The UI thread owns `Term` and the `vte::ansi::Processor`. Each frame: deliver input first, then handle resize; drain panes round-robin under `ParseBudget { max_bytes: 256 KiB, max_time: 2 ms }` with `processor.advance(&mut term, bytes)` (leftover bytes wait for the next frame); if a synchronized update is active (`processor.sync_bytes_count() > 0`) hold painting until the end sequence or the configured timeout, then `processor.stop_sync(&mut term)`; finally publish damage and engine events.

Coalescing: all bytes since the previous frame are parsed as one run; the reader's `Waker` is coalesced with an `AtomicBool`. No async runtime in the core. If measured parse time exceeds the budget, parsing moves to a worker behind the same `Emulator` interface; that is a documented fallback, not v1.

## 4. Sessions, tabs and panes

```text
SessionManager -> TabId -> Tab { title, LayoutNode, focused: PaneId }
  LayoutNode = Leaf(PaneId) | Split { axis, ratio, first, second }
  PaneId -> Pane { TerminalSession, title, cwd, exit_status }
  TerminalSession { PtySession, Term, Processor, InputEncoder, Selection }
```

- One PTY per terminal pane; no daemon and no attach/detach in v1 (research 07).
- IDs are generation-tagged `u64` newtypes in maps, never process-global singletons.
- Closing a pane terminates its PTY, removes the leaf and gives its space to the sibling; closing a tab drops all panes; closing the last tab closes the window. Focus is per tab; directional focus walks the split tree; split resize changes `ratio`.
- Layout restore (v1.1) persists layout + cwd, never running processes. `SessionManager::poll` drains all panes, applies resizes and returns one merged `FrameDamage`; the Rune layer maps tabs to `TabStrip` and splits to `SplitPane`.

## 5. Grid, scrollback, resize and damage

- **Grid:** `alacritty_terminal::Grid<Cell>` ring storage, O(1) rotation; the primary screen has scrollback, the alternate screen does not. Absolute `Point<Line>` addresses are stable across scrolling and back selection/marks.
- **Scrollback cap:** 10,000 lines default, 100,000 hard max, plus a per-pane byte budget (default 64 MiB) approximated as `budget / (cols * size_of::<Cell>())` and recomputed on resize; the effective limit is the minimum of the three.
- **Resize/reflow:** cell metrics come from Rune text measurement; `cols = floor(w/cell_w)`, `rows = floor(h/cell_h)`. On change: `term.resize(TermSize::new(cols, rows))` (reflows the primary grid, clips the alternate) then `pty.resize(..)`. One resize per frame, never mid-parse.
- **Damage:** `Term::damage()` yields `Full` or per-line bounds. Convert to `FrameDamage { full, rows: Vec<RowDamage { row, cols }>, cursor_moved, selection_changed }` in viewport coordinates. Resize, alt-screen switch, theme change and scrollback jumps force `full`; cursor-only moves are detected by state comparison. Every reported row must be repainted; tests assert incremental repaint equals a full repaint hash.

## 6. Input encoding and engine events

Pure encoders in `cacharrito-core`, driven by Cacharrito's `TermModes` snapshot:
- **Keyboard:** legacy xterm (DECCKM arrows, function keys, `CSI 1;m A`), Kitty keyboard (`CSI code;mods:event;text u` with flags from `TermMode`), modifyOtherKeys (v1.x), Alt as ESC prefix, Ctrl as control bytes, keypad application mode.
- **Mouse:** X10, SGR 1006, UTF-8 1005, urxvt 1015 (v1.x), pixel 1016 (later); buttons, wheel, motion, modifiers, release; alternate-scroll 1007 on the alternate screen.
- **Paste:** bracketed wrap when 2004 is set; strip embedded `CSI 201 ~`; never interpret escapes inside a paste. **Focus:** `CSI I`/`CSI O` when 1004 is set. IME preedit stays in Rune; only committed text becomes PTY bytes.

`Term`'s `EventListener` is a Cacharrito type that forwards replies to the PTY (`Event::PtyWrite`), answers size queries and queues `TermEvent` for the UI: title, bell, clipboard store/load, color request, mouse-cursor change, hyperlink. OSC 52 is gated by policy (copy-only by default) and focus. Because `vte` only exposes the OSC it models, a small incremental `OscRouter` scans the byte stream before the processor and extracts only Cacharrito-owned OSC: 0/2 (title), 7 (cwd), 8 (hyperlinks), 52 (clipboard, policy-gated) and 133 (prompt/command marks). It enforces payload caps (1 MiB; 8 MiB for 52/8), never rewrites the stream, and keeps split-sequence state so it is testable with arbitrary chunk boundaries. Notifications (9/99/777) and 1337 are not implemented; adding them means extending the router, not the engine. If it proves insufficient, the fallback is a patched `alacritty_terminal` fork, not a second full parser. The Rune layer converts `RawKeyEvent`/`WindowEvent` into Cacharrito's `KeyInput`/`MouseInput`, so the core never depends on Rune.

## 7. Process lifecycle and signals

- **Spawn:** `$SHELL` -> passwd -> `/bin/sh`; env `TERM=xterm-256color`, `COLORTERM=truecolor`, `TERM_PROGRAM=cacharrito`, `TERM_PROGRAM_VERSION`. A Cacharrito terminfo entry is v1.x.
- **Keys:** `Ctrl+C`, `Ctrl+Z` and `Ctrl+\` are bytes `0x03`/`0x1a`/`0x1c`; the line discipline signals the foreground group. The terminal never signals on key presses. **Resize:** TIOCSWINSZ -> SIGWINCH; ConPTY resize is asynchronous and must be debounced.
- **Child exit:** the reader sees EOF/EIO, reaps with `Child::wait`, stores `ExitStatus` and wakes the UI. The pane stays open showing the status unless configured to close.
- **Close/quit:** `terminate(1 s)`: stop writer, SIGHUP/CTRL_CLOSE, wait, SIGKILL, join threads, drop master last. All panes are terminated on app exit. **Windows dev only:** close the output pipe before `ClosePseudoConsole`, never from the reader thread (documented deadlock); use a Job Object with kill-on-close.

## 8. Crates, dependency rules and the Rune boundary

Three workspace crates in v1 (`cacharrito-core`, `cacharrito-config`, `cacharrito`); split later only if compile time demands it.

```text
crates/cacharrito-core/ (lib, no UI): pty/{mod,unix,windows}  vt/{engine,damage,modes,view}
  unicode/  session/{mod,layout,encoder}  osc/mod
crates/cacharrito/ (bin, Rune UI):    main.rs  ui/{app,appearance,keys,screen,terminal,scenes,wake}  i18n/
```

| Crate | Allowed dependencies | Forbidden |
|---|---|---|
| `cacharrito-core` | `alacritty_terminal =0.26.0` (no default features), `portable-pty =0.9.0`, `unicode-width =0.2.3`, `unicode-segmentation =1.14.0`, `thiserror =2.0.21`, `log 0.4`; `rustix` (unix), `windows-sys` (windows) | `rune`, `winit`, `wgpu`, `wayland-*`, `tokio`, `async-std`, GPL/AGPL code |
| `cacharrito` | `cacharrito-core`, `cacharrito-config`, `rune` (one pinned dev revision) | a second `wgpu`/`winit`, `alacritty_terminal` directly |

Enforced with `deny.toml` (cargo-deny): license allow-list (MIT, Apache-2.0, BSD-3-Clause, CC0-1.0, Unicode-3.0), the banned crates above, one `wgpu` and one `vte`, and `cargo tree -d` checked in CI.

`cacharrito-core` exposes only Cacharrito types: `SessionManager`, `TerminalSession`, `FrameDamage`, `CellView` (base char + zero-width extras + colors + attrs + link), `ScreenView`, `TermEvent`, `TermModes`, input types, `PtySession`, `ShellSpec` and `CoreConfig` (plain structs, no file I/O). It must never mention Rune, winit, wgpu or Wayland. The Rune layer owns window and event routing, `Waker` creation, IME, clipboard via `Tx`, keybindings/actions, tab and split widgets, font metrics/rendering and config loading; it calls the core from `setup`/`poll`/handlers and reads `ScreenView` only for damaged rows.

## Alternatives considered

- **`avt 0.21`** (report 08): smallest (1 dep, `no_std`), good observers, anchors, OSC 133 and dump/restore. Rejected for v1 because it exposes only a few DEC modes, stores one `char` per cell (no combining marks), and has no OSC 52/8/title/dynamic colors, selection or vi mode; parity would require forking it *and* adding a second parser. Kept as the fallback.
- **`wezterm-term`**: most complete (images, bidi, zones) but unpublished and dependent on unpublished workspace crates; git-only, no semver. Rejected on supply-chain cost.
- **`vte 0.15` + own screen** (report 15): maximum control over graphemes, OSC and modes. Rejected for v1 because it reimplements reflow, scrollback, alt screen, selection and damage - months of edge cases already solved and tested elsewhere. Remains the v2 path if the engine trait proves too limiting.
- **`termwiz`**: parser/surface only, 95 deps, unstable API. Rejected.

## Risks

| Risk | Sev | Mitigation |
|---|---|---|
| `alacritty_terminal` 0.x breaking changes | M | Pin `=0.26.0`, wrap in Cacharrito trait, vendor ref tests, upgrade deliberately |
| Grapheme/emoji/Indic gaps | M | Cluster layer for render/copy; fork trigger from kitty test vectors |
| Missing OSC 7/133 or alt-screen modes | H | OscRouter now; test tmux/vim; fork if a real app breaks |
| UI-thread parse jank under floods | M | 2 ms/256 KiB budget, backpressure; off-thread fallback documented |
| PTY/signal semantics differ from Arch | M | Trait boundary; tests on WSL2 and the real machine |
| Rune pre-release API churn | M | Pin one revision; boundary keeps core independent |
| `portable-pty` release cadence | L | Trait; replaceable by rustix/windows-sys |
| Scrollback memory blowup | M | Byte budget in addition to line cap |
| Wayland clipboard/IME unvalidated | M | Target-machine test matrix |

## Acceptance criteria (measurable)

1. Alacritty's `tests/ref` recordings pass unchanged through the Cacharrito wrapper (100%).
2. vttest menus 1-6 and 8 show no regressions; esctest >= 95% of applicable tests.
3. Grid property tests (10k cases): cluster widths sum to columns, no orphan wide tails, cursor in bounds, damage covers every mutated row (incremental == full repaint).
4. PTY on Arch: `stty size` matches the pane after resize within 100 ms; Ctrl+C interrupts `sleep 100`; exit status visible within 100 ms; no zombies after 100 open/close cycles.
5. Frame budget: parse p95 <= 2 ms and max <= 8 ms per frame at 200x50.
6. Target performance: key-to-present p95 <= 16 ms; idle CPU < 1%; vtebench ASCII >= 50 MB/s and >= 70% of Alacritty on the same machine.
7. Memory: <= 64 MiB PSS per 200x50 pane with 10k scrollback lines.
8. `cargo tree -d` shows one `vte`, one `wgpu` and zero banned crates.

## Not validated on this host (requires the Arch machine)

- Real KDE Plasma/Wayland: Vulkan driver, fractional scaling, IME (`zwp_text_input_v3`), clipboard/primary selection, presentation timing.
- Real Arch PTY job control and signal behavior (WSL2 validates basics only; WSLg is not KWin).
- All performance and memory numbers: measure on the target with report 11's protocol; none are claimed yet.
- Kitty keyboard/mouse behavior against real applications (Neovim, Helix, fish, tmux). ConPTY is a Windows-only development path; it is not the target and has not been validated here.

## Open questions

1. Fork `alacritty_terminal` for OSC 7/133 and 47/1047/1048, or keep the OscRouter? Trigger: a real application the router cannot serve.
2. Grapheme-cluster cells: extend the render/copy layer, fork the engine, or wait for v2?
3. Default scrollback byte budget (64 MiB) and output-buffer cap (8 MiB) need measurement.
4. Does off-thread parsing become necessary? Decide from measurements, not now.
