# Alacritty / `alacritty_terminal` research

Snapshot: shallow clone of `github.com/alacritty/alacritty` at commit
`3eb15387addf2861e07fbc02c3aa628725199333` (master, 2026-12-11), versions
`alacritty 0.18.0-dev` / `alacritty_terminal 0.26.1-dev`. Latest release:
v0.17.0 (2026-04-06); `alacritty_terminal 0.26.0` published on crates.io the
same day (~3.57M downloads). GitHub metadata on 2026-12-11: 66.6k stars,
3.7k forks, 345 open issues, continuously active. All statements below come
from source code in the clone unless a URL is cited.

## 1. Architecture

Workspace (`Cargo.toml`): `alacritty` (binary + UI), `alacritty_terminal`
(emulation), `alacritty_config` and `alacritty_config_derive` (config).
Edition 2024, workspace `rust-version = "1.85.0"` (but `vte 0.15` declares
MSRV 1.88, so 1.88 is the effective floor).

### Threading / event loop
- The UI runs on a **winit 0.30** event loop: `alacritty/src/event.rs`
  (`Processor` implements `ApplicationHandler`), started from
  `alacritty/src/main.rs`.
- Each window spawns a **PTY I/O thread**:
  `alacritty_terminal::event_loop::EventLoop::spawn` (called from
  `WindowContext::new`, `alacritty/src/window_context.rs`), built on the
  `polling` crate (epoll/kqueue/IOCP).
- Shared terminal state is `Arc<FairMutex<Term<EventProxy>>>`
  (`alacritty_terminal/src/sync.rs`). `FairMutex` adds a second mutex
  (`lease`/`lock` vs `lock_unfair`) so the renderer cannot starve the PTY
  reader.
- PTY thread loop (`event_loop.rs`): reads up to `READ_BUFFER_SIZE = 0x10_0000`
  bytes, locks `Term`, feeds `vte::ansi::Processor::advance`, unlocks, sends
  `Event::Wakeup` to the UI. It also honours synchronized updates (DEC 2026):
  `parser.sync_bytes_count()`, `sync_timeout()`, `stop_sync()`.
- UI redraw: `WindowContext::draw` -> `Display::draw`
  (`alacritty/src/display/mod.rs:775`) on `WindowEvent::RedrawRequested`;
  `Scheduler` (`alacritty/src/scheduler.rs`) drives timers (cursor blink,
  frame throttle, selection scrolling).

### PTY management
- `alacritty_terminal/src/tty/mod.rs`: traits `EventedReadWrite`/`EventedPty`,
  `Options`, `Shell`, `ChildEvent`. Unix backend uses `rustix-openpty`;
  Windows uses **ConPTY** (`tty/windows/conpty.rs`).
- `setup_env()` sets `TERM=alacritty` (or `xterm-256color` if terminfo is
  missing) and `COLORTERM=truecolor`.

### VTE parser
- The parser is the external **`vte` 0.15** crate (github.com/alacritty/vte),
  re-exported as `alacritty_terminal::vte` (`lib.rs`). It is a state-machine
  parser with UTF-8 decoding (`vte/src/ansi.rs`: `trait Handler`,
  `Processor`).
- `Term` implements the handler: `impl<T: EventListener> Handler for Term<T>`
  at `alacritty_terminal/src/term/mod.rs:1059`. No grapheme segmentation.

### Grid / buffer
- `alacritty_terminal/src/grid/mod.rs`: `Grid<T>`, `Row<T>`
  (`grid/row.rs`), ring-buffer `Storage<T>` (`grid/storage.rs`). Rotation is
  O(1) modular index arithmetic (`Storage::rotate`), not memory moves;
  `MAX_CACHE_SIZE = 1000` spare lines.
- `Cell` (`term/cell.rs`): `char`, `fg`, `bg`, `Flags` (bitflags u16),
  `Option<Arc<CellExtra>>`. Zero-width chars per cell are capped at
  `MAX_ZEROWIDTH_CHARS = 9` (anti-DoS).
- `Term` keeps an active `grid` plus `inactive_grid`; `Term::swap_alt`
  swaps them. The alternate grid has **no scrollback** (`Grid::new(..., 0)`).
- Scrollback: `alacritty/src/config/scrolling.rs`, default 10,000 lines, max
  `MAX_SCROLLBACK_LINES = 100_000`; `term::Config::scrolling_history`.
- Resize/reflow: `grid/resize.rs`; `Term::resize` reflows only the primary
  screen (`self.grid.resize(!is_alt, ...)`).

### Damage tracking
- Terminal side: `TermDamageState`, `LineDamageBounds`,
  `TermDamage::{Full, Partial}`, `Term::damage()` / `reset_damage()`
  (`term/mod.rs`).
- UI side: `DamageTracker` with double-buffered `FrameDamage`
  (`alacritty/src/display/damage.rs`), `shape_frame_damage() -> Vec<Rect>`.
  This is the mechanism that keeps redraw cost proportional to changed cells.

### Rendering (UI-only, not reusable with Rune)
- `alacritty/src/renderer/mod.rs` and `renderer/text/*`: OpenGL via
  **glutin 0.32** (EGL/GLX/WGL), GLSL3 or GLES2 shaders, glyph atlas via
  **crossfont 0.8** (FreeType).

### Configuration
- TOML (`alacritty.toml`), imports up to `IMPORT_RECURSION_LIMIT = 5`
  (`alacritty/src/config/mod.rs`), derive-driven parsing
  (`alacritty_config_derive`: `ConfigDeserialize`, `SerdeReplace`).
- Hot reload through `ConfigMonitor` (`config/monitor.rs`, `notify` crate,
  10 ms debounce). YAML migration lives in `alacritty/src/migrate/`.

## 2. `alacritty_terminal` as a reusable engine

Its own description is "Library for writing terminal emulators"
(`alacritty_terminal/Cargo.toml`), so reuse is an intended use case.

### Public API (what a host app needs)
- `Term::new(Config, &impl Dimensions, T: EventListener)`, `Term::resize`,
  `Term::grid()/grid_mut()`, `Term::mode()`, `Term::damage()`,
  `Term::renderable_content()`, `Term::scroll_display(Scroll)`,
  `Term::selection_to_string()`, `Term::swap_alt`, vi mode
  (`toggle_vi_mode`, `vi_motion`) and `Selection` (`selection.rs`).
- `RegexSearch` for search over grid content (`term/search.rs`).
- `EventListener` receives `Event` values that need UI handling:
  `Title`, `ClipboardStore/Load`, `ColorRequest`, `PtyWrite`,
  `TextAreaSizeRequest`, `Bell`, `Wakeup`, `ChildExit`, ...; `VoidListener`
  is a no-op sink.
- `Dimensions` can be implemented by the host; `term::test::TermSize` is
  public (not cfg(test)) at `term/mod.rs:2416`.

### Headless use (the critical point for Cacharrito): **yes**
`alacritty_terminal` does **not** depend on winit, glutin or any UI crate.
`event_loop`, `tty` and `thread` are `#[cfg(not(target_family = "wasm"))]`;
`Term`, `Grid` and `vte` compile without them (0.26.1-dev changelog: "Web
Assembly build support (without the PTY modules)"). The crate's own ref tests
drive it with no PTY and no window (`alacritty_terminal/tests/ref.rs`):

```rust
let mut terminal = Term::new(options, &size, Mock);
let mut parser: ansi::Processor = ansi::Processor::new();
parser.advance(&mut terminal, &recording);
```

So inside a Rune UI you can own the `Term` yourself (optionally behind
`FairMutex`), feed it bytes from a PTY thread or a test, and render
`renderable_content()` / damaged lines with Rune. Only the OpenGL renderer and
winit input layer of the `alacritty` binary are Rune-incompatible; they are
separate from the library.

### ANSI/VT coverage
Authoritative list: `extra/man/alacritty-escapes.7.scd` (statuses
IMPLEMENTED/PARTIAL/REJECTED). Highlights:
- ESC, CSI, OSC support includes cursor movement, erase, SGR (0-9, 21-25,
  27-49, 58, 59, 90-97, 100-107), scroll regions, tabs, DECALN, origin mode,
  save/restore, hyperlinks (OSC 8), dynamic colors (OSC 4/10/11/12/104/110-112),
  clipboard (OSC 52, policy `term::Osc52`, default `OnlyCopy`), cursor shape
  (OSC 50, DECSCUSR).
- Private modes implemented: 1, 3, 6, 7, 12, 25, 1000, 1002, 1004, 1005, 1006,
  1007, 1042, 1049, 2004, 2026. Note: alternate screen is documented for
  **1049 only** (47/1047 are not in the manpage).
- Kitty keyboard protocol state is tracked in `Term` (`keyboard_mode_stack`,
  `TermMode::KITTY_KEYBOARD_PROTOCOL`).
- **Not supported**: sixel/DCS graphics (explicitly rejected in the manpage),
  kitty graphics protocol, OSC 1 icon names, most `CSI t` window ops.
- Coverage is backed by a large ref-test suite of recorded sessions
  (vttest, tmux htop/git log, vim, zsh, fish) under
  `alacritty_terminal/tests/ref/`.

### Unicode
Uses `unicode-width` for column widths and the `vte` UTF-8 decoder. There is
**no grapheme-cluster segmentation**: combining/zero-width characters are
appended to the base cell, capped at 9. Emoji ZWJ sequences and complex
clusters are therefore approximated, not rendered as single graphemes.

### Alternate screen, resize, mouse
- Alt screen: two full grids swapped in `Term::swap_alt`; no scrollback and
  no reflow while active.
- Resize: full reflow of the primary grid (`grid/resize.rs`), cursor/history
  clamping, selection rotation, damage reset.
- Mouse: the library only exposes modes (`MOUSE_REPORT_CLICK`, `MOUSE_DRAG`,
  `MOUSE_MOTION`, `SGR_MOUSE`, `UTF8_MOUSE`). The actual escape-sequence
  encoding for clicks/motion lives in the **binary** crate
  (`alacritty/src/input/mod.rs`, `mouse_report`, `sgr_mouse_report`), together
  with keyboard encoding (`input/keyboard.rs`). A host app must reimplement
  or port that code.

### Dependencies
`arrayvec`, `base64`, `bitflags`, `log`, `parking_lot`, `regex-automata`,
`unicode-width`, `vte` (default `serde` feature); `home`, `libc`, `polling`
(non-wasm); unix: `rustix-openpty`, `rustix`, `signal-hook`; windows: `piper`,
`miow`, `windows-sys`. **No winit, no glutin, no font stack.**

### License
`alacritty_terminal` is published as **Apache-2.0** (`Cargo.toml`); the repo
also ships `LICENSE-APACHE` and `LICENSE-MIT`, and the README states Apache
2.0. `vte` is Apache-2.0 OR MIT. Apache-2.0 is permissive but requires
preserving notices.

### Maintenance
Actively developed (master commit the day of this research, 2026-12-11),
with periodic releases (v0.17.0 in April 2026), 3.57M crates.io downloads.
Caveat: it is a **0.x crate**; `alacritty_terminal/CHANGELOG.md` shows breaking
API changes on every minor bump (e.g. 0.26 changed `ChildEvent::Exited` to
`ExitStatus`, 0.25 replaced `Options::hold` with `drain_on_exit`). Pin the
exact version.

## 3. Benchmarks: measured vs promotional

- **vtebench** (github.com/alacritty/vtebench, the project's own tool) states
  in its README: "This benchmark is not sufficient to get a general
  understanding of the performance... It lacks support for critical factors
  like frame rate or latency. The only factor this benchmark stresses is the
  speed at which a terminal reads from the PTY."
- Alacritty's README FAQ claims it "consistently score[s] better than the
  competition" on vtebench. That is a **project claim**, not independent
  measurement; the tool only measures PTY read/parse throughput.
- kitty publishes its own benchmark set (throughput, keyboard-to-screen
  latency, energy) at `sw.kovidgoyal.net/kitty/performance/`; methodology
  differs, so its numbers and vtebench's are not comparable. No numeric table
  could be extracted as text, so none is cited here.
- No independent, reproducible measurement was performed in this research;
  treat "fastest terminal" as marketing until measured on the target
  hardware (Arch/KDE/Wayland) with a defined workload.

## 4. Ideas for Cacharrito

**Adopt**
1. Strict separation of terminal state (`Term`) from UI, with an
   `EventListener`-style callback interface. This maps cleanly onto a Rune UI.
2. Per-line damage bounds + double-buffered frame damage for partial redraws.
3. Ring-buffer scrollback with O(1) rotation instead of `Vec` shifting.
4. A fair mutex (or equivalent backpressure) between PTY reader and renderer.
5. Synchronized updates (DEC 2026) with a timeout fallback.
6. Secure-by-default OSC 52 policy (`Osc52::OnlyCopy`).
7. Recorded-byte-stream ref tests with serialized grid snapshots as the
   regression strategy for the emulator core.
8. Bounded per-cell extra memory (`MAX_ZEROWIDTH_CHARS`) as an anti-DoS rule.

**Avoid / watch**
1. Do not drag in the OpenGL/glutin renderer or winit input layer; Cacharrito
   renders with Rune.
2. Do not assume mouse/keyboard reporting is reusable - it lives in the
   binary crate and must be ported.
3. Missing grapheme clustering, sixel and kitty graphics may matter for
   modern CLI tools; plan an extension layer.
4. A 0.x dependency with frequent breaking changes: wrap it behind a
   Cacharrito-owned trait and pin the version.
5. Full-width `Row<Cell>` per scrollback line is memory-hungry at 100k lines;
   if Cacharrito needs deep history, consider a compressed representation.

## 5. Recommendation

Use `alacritty_terminal` (pinned, e.g. `=0.26.0`) as the **emulation core**
behind a Cacharrito-owned abstraction, with Rune as the renderer and Cacharrito's own
input encoding. It is a strong ready-made Rust VT engine: headless by design, no UI dependencies, Apache-2.0, actively maintained, and
its damage-tracking API is exactly what an incremental Rune renderer needs.
Reimplement (or port with attribution) the encoding logic from
`alacritty/src/input/mod.rs` (1369 lines, mouse reporting) and
`alacritty/src/input/keyboard.rs` (632 lines), and keep a fork option open for
missing Unicode/graphics features.
