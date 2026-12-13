# WezTerm deep-dive

Research for Cacharrito (project #002). Source inspected: shallow clone of https://github.com/wez/wezterm at
`01821526971234923bc13a67bb3296556b56260f` (HEAD, 2026-12-10, "overlays: add ctrl-u and ctrl-w filter shortcuts (#8027)").
All paths below are relative to the WezTerm repository root. License: MIT (`LICENSE.md`, Copyright 2018-Present Wez Furlong).
Host used for inspection: Windows; target for Cacharrito: Arch Linux + KDE Plasma + Wayland.

## 1. Architecture

WezTerm is a Rust workspace (`Cargo.toml`) split into a terminal *model*, a *mux*, a *windowing layer* and a *GUI*:

- `term/` (package `wezterm-term`): headless VT emulator core. Entry point `Terminal` (`term/src/terminal.rs`), state in `TerminalState` (`term/src/terminalstate/mod.rs`), screen/scrollback in `Screen` (`term/src/screen.rs`).
- `termwiz/`: terminal primitives (escape parser, `Surface`, cells, input, tty abstraction, optional TUI widgets). It is a support crate, not an emulator.
- `mux/`: multiplexer object model (`Mux`, `Tab`, `Pane`, `Window`, `Domain`) and the per-pane PTY reader/parser loop.
- `window/`: platform windowing and its own event loop (`ConnectionOps::run_message_loop` in `window/src/connection.rs`; `WindowOps` in `window/src/lib.rs`), with backends in `window/src/os/{windows,x11,wayland,macos}`.
- `wezterm-gui/`: the application UI (`TermWindow` in `wezterm-gui/src/termwindow/mod.rs`, `GuiFrontEnd::run_forever` in `wezterm-gui/src/frontend.rs`).
- `pty/` (package `portable-pty` 0.9.0): cross-platform PTY traits (`MasterPty`, `SlavePty`, `PtySystem`).
- `wezterm-mux-server/`: daemon that owns panes/tabs and serves clients.
- `config/`: Lua configuration and the `Config` schema.
- `codec/`, `wezterm-client/`, `wezterm-uds/`: mux client/server protocol and transport.

Process model: the GUI process renders and handles input; panes can live in-process or in a mux server. Each pane has a thread reading its PTY, parsing escape sequences once and applying actions to the terminal model (`parse_buffered_data` in `mux/src/lib.rs`, using `termwiz::escape::parser::Parser` and `Pane::perform_actions`).

## 2. Mux server, tabs, panes, multiplexing

- `Mux` (`mux/src/lib.rs`) holds `tabs`, `panes`, `windows`, `domains`, subscribers and clients behind `parking_lot` locks; it is reachable through a process-global `Mux::get()` (`static` singleton pattern).
- Notifications are an enum, `MuxNotification` (`PaneOutput`, `PaneAdded`, `WindowCreated`, `TabTitleChanged`, `AssignClipboard`, ...).
- A `Tab` (`mux/src/tab.rs`) owns a binary-tree pane layout; splits are described by `SplitRequest { direction, target_is_second, top_level, size }` with `SplitDirection::{Horizontal,Vertical}` and `SplitSize::{Cells,Percent}`.
- `Pane` (`mux/src/pane.rs:172`) is the trait the GUI consumes: `get_changed_since(lines, seqno) -> RangeSet<StableRowIndex>`, `get_lines`, `get_dimensions`, `key_down`, `mouse_event`, `send_paste`, `resize`, `palette`, `copy_user_vars`, etc.
- `Domain` (`mux/src/domain.rs:50`) abstracts where panes come from: `LocalDomain`, `SshDomain`, `TlsDomain`, `WslDomain`, `SerialDomain`, `ExecDomain`; `Domain::spawn`, `split_pane`, `attach`, `detach`.
- Client/server protocol: `codec` defines a versioned `Pdu` enum via the `pdu! { ... }` macro (e.g. `ListPanes`, `GetPaneRenderChanges`, `WriteToPane`, `SetClipboard`), with `CODEC_VERSION = 46` (`codec/src/lib.rs`). Frames use `varbincode` serialization and `zstd` compression.
- Transport: Unix-domain sockets through `wezterm-uds` (`uds_windows` on Windows); remote mux via SSH or TLS. CLI access is `wezterm cli` / `wezterm connect`; the server binary is `wezterm-mux-server` (`wezterm-mux-server/src/main.rs`).

## 3. Lua configuration

- Lua is embedded with `mlua` 0.9, `lua54`, `vendored` (`config/Cargo.toml:26`).
- Users return a table built with `wezterm.config_builder()` (`docs/config/files.md`); the config table is converted through `wezterm-dynamic` into the typed `Config` struct (`config/src/lua.rs`).
- Unknown fields are rejected by default: `FromDynamicOptions { unknown_fields: UnknownFieldAction::Deny }` in `config/src/lua.rs` (strict mode can be disabled via `config_builder:set_strict_mode(false)`).
- Runtime modules include `wezterm`, `wezterm.mux`, `wezterm.gui`, `wezterm.plugin`, `wezterm.procinfo`, `wezterm.time`, `wezterm.url`, `wezterm.serde` (documented under `docs/config/lua/`).
- File discovery: `$HOME/.wezterm.lua`, `$XDG_CONFIG_HOME/wezterm/wezterm.lua`, etc. (`docs/config/files.md`).

## 4. Rendering and front ends

- Three front ends (`config/src/frontend.rs`): `OpenGL` (default), `WebGpu`, `Software`; user option `front_end` (`docs/config/lua/config/front_end.md`).
- OpenGL path uses `glium` 0.35; WebGPU path uses `wgpu` 25.0.2 (`Cargo.toml`). `RenderState` in `wezterm-gui/src/renderstate.rs` switches between `Glium` and `WebGpu`; painting is `TermWindow::do_paint` / `do_paint_webgpu` (`wezterm-gui/src/termwindow/mod.rs`).
- Text is rasterized into glyph atlases (`wezterm-gui/src/glyphcache.rs`, `window/src/bitmaps/atlas`); shaping via harfbuzz/freetype with a shape cache (`wezterm-gui/src/shapecache.rs`).
- Windowing backends are native per OS: X11, Wayland (`smithay-client-toolkit` 0.19, `wayland-client` 0.31), Windows, macOS. The changelog currently states Wayland is "being reimplemented" and may be unstable (`docs/changelog.md:41`).

## 5. Shell integration

- Documented in `docs/shell-integration.md`: OSC 7 (current working directory), OSC 133 (prompt/input/output zones), OSC 1337 (user vars).
- The reference shell snippet is `assets/shell-integration/wezterm.sh`.
- The emulator records `SemanticZone` (`term/src/lib.rs`) and exposes `TerminalState::get_semantic_zones` (`term/src/terminalstate/mod.rs`), enabling scroll-to-prompt and command-output selection.
- Alerts flow through the `AlertHandler` trait with an `Alert` enum (bell, toast, cwd change, title change, progress, user var, ...) (`term/src/terminal.rs`).

## 6. Windows portability (ConPTY)

- `pty/src/win/` implements `ConPtySystem` (`conpty.rs`) over the Win32 pseudo-console API.
- `pseudocon.rs` loads `CreatePseudoConsole`, `ResizePseudoConsole`, `ClosePseudoConsole` dynamically from `kernel32.dll`, preferring a sideloaded `conpty.dll`; the code states Windows 10 October 2018 or newer is required.
- Windows-specific domains include WSL and serial; `TerminalState` carries `enable_conpty_quirks` and suppresses the initial ConPTY title sequence (`term/src/terminalstate/mod.rs`).
- The `window/src/os/windows` backend provides the native window/event loop.

## 7. `termwiz` as an embeddable engine

What it is: a terminal-primitives crate, not a terminal emulator.

- Modules (`termwiz/src/lib.rs`): `surface` (re-export of `wezterm-surface`: `Surface`, `Change`, `Line`), `cell`, `escape` (parser + semantic `Action`s), `input`, `keymap`, `caps`, `lineedit`, `render` (terminfo-based TTY output), `terminal` (tty abstraction), optional `widgets`.
- Window or event loop of its own? **No.** `terminal::Terminal` abstracts a tty/console (raw mode, alternate screen, `poll_input`, `render(&[Change])`); `widgets::Widget` is a TUI composition trait over a `Surface`; `LineEditor` is readline-style editing. There is no window creation, GPU, or async runtime.
- Useful API for a GUI: `Surface`, `Change` deltas, `Cell`/`CellAttributes`, `escape::parser::Parser`, `InputEvent`/`KeyCode`/`KeyModifiers`, `Capabilities`.
- Dependencies: many workspace crates plus `vtparse`, `terminfo`, `finl_unicode`, `unicode-segmentation`, `fancy-regex`, `phf`, `siphasher`. Default features: `image`, `tmux_cc`; optional `widgets`, `use_serde`.
- License: MIT. Published on crates.io as `termwiz` 0.23.3 (2025-03-20; ~39.4M downloads as of this research). The repository version is 0.24.0 and depends on `wezterm-surface`, `wezterm-cell`, `wezterm-escape-parser` and `wezterm-char-props`, which are **not published on crates.io** (HTTP 404) - the current code must be consumed as a git/path dependency.
- Maintenance: developed inside the WezTerm monorepo; HEAD is active (2026-12-10), but releases are rare (latest release tag `20240203-110809-5046fc22`).

## 8. `wezterm-term` as an embeddable engine

What it is: the full VT emulator core, explicitly UI-less and PTY-less (`term/src/lib.rs` docs: "This crate does not provide any kind of gui, nor does it directly manage a PTY").

- Construction: `Terminal::new(TerminalSize, Arc<dyn TerminalConfiguration + Send + Sync>, term_program, term_version, Box<dyn std::io::Write + Send>)`; the writer receives encoded keyboard/mouse/answerback data.
- Input to the model: `Terminal::advance_bytes(bytes)` (incremental, parser handles split sequences) or `perform_actions(Vec<Action>)`.
- Via `Deref<Target = TerminalState>` (`term/src/terminalstate/mod.rs`): `screen()`/`screen_mut()`, `resize`, `key_down/key_up` (`terminalstate/keyboard.rs`), `mouse_event` (`mouse.rs`), `send_paste`, `set_clipboard`, `set_notification_handler(Box<dyn AlertHandler>)`, `set_download_handler`, `get_semantic_zones`, `user_vars`, `get_title`, `get_current_dir`, `palette`.
- Host configuration: implement `TerminalConfiguration` (`term/src/config.rs:198`) - `scrollback_size`, `color_palette`, `enable_kitty_graphics`, `enable_kitty_keyboard`, `bidi_mode`, `canonicalize_pasted_newlines`, etc.; most methods have defaults.
- Screen model: `Screen` stores `VecDeque<Line>` with scrollback and `StableRowIndex` addressing (`term/src/screen.rs`, `term/src/lib.rs`); a `SequenceNo` tracks dirty state. Supports sixel, iTerm2 and kitty images, OSC 8 hyperlinks, bidi, kitty keyboard protocol.
- Dependencies: `termwiz`, `wezterm-surface`, `wezterm-cell`, `wezterm-escape-parser`, `wezterm-bidi`, `wezterm-dynamic`, `image`, `lru`, `miniz_oxide`, `url`, `terminfo`, `unicode-normalization`.
- License: MIT. **Not published on crates.io** (crates.io reports "crate `wezterm-term` does not exist"); repository version is 0.1.0. A git/path dependency is required, with no semver stability.
- Window/event loop of its own? **No.** You own the PTY, the reader thread, the renderer and the input loop.

## 9. Viability inside a Rune UI (critical point)

Rune is the UI framework; WezTerm's GUI stack should not be pulled in. The viable split:

1. Rune owns the window, event loop, input routing and rendering.
2. `wezterm-term` runs headless (one instance per pane, pinned git commit), fed by a PTY reader thread using `portable-pty` on Linux: PTY bytes -> `Terminal::advance_bytes`.
3. Rendering reads `TerminalState::screen()` lines/cells (or dirty ranges via `SequenceNo`) and draws text with Rune's own font/shaping pipeline; `wezterm-term` stores cells and attributes, never glyphs.
4. Input maps Rune key/mouse events to `key_down`/`key_up`/`mouse_event`; the same `writer` feeds the PTY.
5. Clipboard, bell/toast, downloads and title changes are wired through `Clipboard`, `AlertHandler` and `DownloadHandler`.
6. From `termwiz`, use only the escape parser, `Surface`/`Change` and input types; skip `terminal::Terminal` (tty) and `widgets` (TUI).

Do **not** embed `wezterm-gui`, `window` or `mux` in the first iteration: `window` brings its own message loop and a hard `glium` dependency, which conflicts with Rune's event loop. `mux` brings a process-global singleton and the full config/Lua stack. No Rune APIs were available for inspection in this session, so the integration is described only at this boundary.

## 10. Performance and benchmarks

- **No official benchmark suite with published numbers was found** in the repository. The only Criterion bench is `termwiz/benches/cell.rs` (Cell/CellAttributes construction); `wezterm-gui/src/shapecache.rs` uses the `benchmarking` crate for internal warm-up measurements.
- Performance-oriented design elements (measured by inspection, not benchmarked): per-pane reader thread with parse coalescing (`mux_output_parser_buffer_size`, `mux_output_parser_coalesce_delay_ms` in `mux/src/lib.rs`), `SequenceNo` dirty tracking and `RangeSet<StableRowIndex>` changed-line sets, `Change` deltas, glyph/shape caches, GPU atlases, `zstd`-compressed PDUs, rate limiting (`ratelim`) and `metrics` histograms.
- Qualitative claims in `docs/changelog.md` (promotional/changelog, not independently measured here): "Improved font shaping performance 2-3x by adding a shaper cache" (line 2479), improved sixel parsing, improved search, etc.

## 11. Maintenance status

- HEAD commit dated 2026-12-10: actively developed.
- Latest release tag visible in the repository: `20240203-110809-5046fc22` (2024-02-03) - a long gap between tagged releases; many users track `main`.
- `termwiz` crates.io release: 0.23.3 (2025-03-20); repository version 0.24.0 is unpublished. `wezterm-term` has never been published.
- MIT license; the project is historically led by Wez Furlong with community PRs.

## 12. Ideas to adopt / avoid

Adopt:
- Headless emulator core (`wezterm-term`) decoupled from the UI - exactly the shape a Rune-based terminal needs.
- `Surface`/`Change` deltas plus `SequenceNo` dirty tracking for cheap repaints.
- `StableRowIndex` for scrollback addressing that survives scrollback trimming.
- Per-pane reader/parser thread with coalescing and an explicit notification enum.
- Versioned PDU protocol (`CODEC_VERSION`, serde + zstd) if Cacharrito ever adds a mux/daemon mode.
- `Domain` abstraction (local/ssh/tls/wsl/serial) for future remote panes.
- Strict-schema Lua config (`mlua` vendored Lua 5.4) *if* Lua configuration is desired; otherwise keep a typed Rust config.
- OSC 7/133/1337 shell integration and semantic zones from day one.
- Kitty keyboard protocol, bracketed paste, mouse encodings and bidi support.

Avoid:
- `window`'s private message loop/promise executor and `glium` coupling.
- The global `Mux` singleton inside an embedded app (hard to test, hard to instantiate twice).
- Depending on unpublished workspace crates without vendoring or pinning a commit.
- Pulling `wezterm-gui` just to render cells.
- Relying on WezTerm's Wayland backend (changelog says it is being reimplemented).
- `termwiz`'s tty `Terminal` and TUI `widgets` in a GUI context.

## 13. Recommendation

Use `wezterm-term` (pinned to a commit, vendored if necessary) as Cacharrito's VT model behind Rune, plus `termwiz`'s escape parser and `portable-pty` for the PTY on Arch Linux. Keep the GUI/mux layers out. Wrap the model behind a small Cacharrito-owned trait so API churn in the WezTerm monorepo does not leak into the Rune UI. Budget for git dependencies and for implementing `TerminalConfiguration`; the payoff is a mature emulator with scrollback, sixel/kitty images, bidi and shell-integration zones.

## Sources

- WezTerm repository at commit `0182152` (2026-12-10), MIT `LICENSE.md`.
- Files cited above: `term/src/{lib.rs,terminal.rs,screen.rs,config.rs,terminalstate/mod.rs}`, `termwiz/src/{lib.rs,terminal/mod.rs,widgets/mod.rs}`, `mux/src/{lib.rs,tab.rs,pane.rs,domain.rs}`, `window/src/{lib.rs,connection.rs,spawn.rs}`, `pty/src/{lib.rs,win/pseudocon.rs,win/conpty.rs}`, `codec/src/lib.rs`, `config/src/{lua.rs,frontend.rs}`, `wezterm-gui/src/{frontend.rs,renderstate.rs,glyphcache.rs,termwindow/mod.rs}`, `docs/{shell-integration.md,multiplexing.md,changelog.md,config/files.md}`.
- crates.io API (queried 2026-12-11): `termwiz` 0.23.3; `wezterm-term` 404; `wezterm-surface`, `wezterm-cell`, `wezterm-escape-parser`, `wezterm-char-props` 404.
- `git ls-remote --tags` for release tags; local git HEAD for activity.
