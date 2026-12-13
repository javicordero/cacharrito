# Ghostty (03) - Technical Research Report

**Upstream:** https://github.com/ghostty-org/ghostty
**Inspected:** shallow clone of `main` at `90c60853de95b1131cb560f443e429b22950bf1f` ("prep for libghostty dev branch", 2026-12-10). `build.zig.zon` reports version `1.4.1-dev`; latest release tag on the remote is `v1.4.0`.
**Language/toolchain:** Zig (minimum 0.17.0 per `build.zig.zon`), Swift for the macOS GUI, C ABI headers in `include/ghostty.h`.
**License:** MIT (`LICENSE`: "Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors").

## Maintenance status (measured via GitHub API, 2026-12-11)

| Metric | Value |
| --- | --- |
| Stars / forks | 65,155 / 4,052 |
| Open issues | 281 |
| Last push | 2026-12-10 |
| Default branch | `main` |
| Archived | no |

The project is active and fast-moving: tag `v1.4.0` is released while `main` is at `1.4.1-dev`. `libghostty-vt` is released separately with `vt-X.Y.Z` tags (latest seen: `vt-1.1.0`).

## 1. Architecture

Ghostty is explicitly split into a shared core ("libghostty") and native frontends (`README.md`, `src/apprt.zig`, https://ghostty.org/docs/about). The GUI is native: Swift/AppKit/SwiftUI on macOS (`macos/`), Zig + GTK4 on Linux (`src/apprt/gtk`).

Layers in `src/`:

- **`terminal/` - renderer-agnostic emulation.** `Terminal.zig` (grid, screens, scrollback), `Screen.zig`, `PageList.zig` (page-based scrollback), `Parser.zig` (VT state machine modeled on the vt100.net DEC ANSI parser), `parse_table.zig` (comptime transition table), plus `osc.zig`, `csi.zig`, `dcs.zig`, kitty graphics (`kitty.zig`, `apc/`), `search.zig`, `Selection.zig`, `formatter.zig`.
- **`termio/` - PTY, subprocess and terminal state.** `Termio.zig`, `Exec.zig` (spawns the read thread at `src/termio/Exec.zig:140`), `Thread.zig` (writer thread), `mailbox.zig` (SPSC queue, capacity 64), `stream_handler.zig`, `backend.zig`.
- **`renderer/` - GPU rendering.** `generic.zig` defines `GenericRenderer(GraphicsAPI)`; `Metal.zig` for macOS and `OpenGL.zig` for Linux (requires OpenGL 4.3: `MIN_VERSION_MAJOR = 4`, `MIN_VERSION_MINOR = 3`). `Thread.zig` is the render thread (mailbox capacity 64), `State.zig` is the shared render state, `cell.zig`/`row.zig` handle cell layout, `shadertoy.zig` custom shaders.
- **`apprt/` - application runtime abstraction.** `action.zig` (frontend actions), `gtk` (Linux), `embedded.zig`, `browser.zig`, `none.zig`; macOS frontend lives under `macos/`.
- **`App.zig` / `Surface.zig`.** `App` owns surfaces, the shared render device and font caches. `Surface` is a terminal widget that owns its PTY session; its doc comment states it does not care whether the runtime presents it as a window, tab, split or preview pane.
- **`input/`.** `Binding.zig`, key encoding, kitty keyboard protocol (`kitty.zig`), mouse encoding.
- **`config/`.** `Config.zig`, `file_load.zig`, `conditional.zig`, formatters, theme handling.
- **`font/`.** Discovery, shaping (`shaper/harfbuzz.zig` on Linux, `shaper/coretext.zig` on macOS), glyph atlas (`Atlas.zig`, `SharedGrid.zig`).
- **`simd/`.** CPU-specific SIMD implementations (`vt.cpp`, `utf8_count.cpp`, `codepoint_width.cpp`, `index_of.cpp`) with Zig wrappers.

**Threading.** Per terminal/surface there is a reader thread (PTY read + parse), a writer thread (`src/termio/Thread.zig`) and a render thread (`src/renderer/Thread.zig`), coordinated through mailboxes (`BlockingQueue`) and xev async wakeups. The README describes this multi-threaded design as a core performance decision.

**Rendering.** OpenGL on Linux, Metal on macOS. The OpenGL backend uses a triple-buffered swap chain (`swap_chain_count = 3`) and display-link pacing on macOS only (`DisplayLink.zig`). Rendering is cell/row based with a glyph atlas and shaped rows.

## 2. Configuration, keybinds, tabs and splits

**Configuration.**
- `src/config/Config.zig`: every field maps directly to a CLI flag; config files use `key = value`.
- Default paths: `$XDG_CONFIG_HOME/ghostty/config.ghostty` (legacy `ghostty/config`) and, on macOS, Application Support `config.ghostty` (`src/config/file_load.zig`).
- `config-file` is a repeatable directive that loads additional files, relative to the including file; a leading `?` suppresses missing-file errors and cycles are rejected (`Config.zig`, docs around line 2604).
- Typed conditionals (`src/config/conditional.zig`) currently key off `theme` (light/dark) and `os`.
- Themes are ordinary config files.
- CLI introspection commands (`src/cli/ghostty.zig`): `+show-config`, `+validate-config`, `+edit-config`, `+explain-config`, `+list-actions`, `+list-keybinds`, `+list-themes`, `+list-colors`, `+list-fonts`, `+show-face`.

**Keybinds.**
- `src/input/Binding.zig`; syntax `keybind = trigger=action`.
- Trigger sequences use `>` (for example `ctrl+a>n=new_window`).
- Prefixes: `all:`, `global:`, `unconsumed:`, `performable:`. Key tables, `chain=` and `keybind=clear` are supported (`Config.zig` docs).
- Actions combine terminal-input actions (`Binding.Action`: `csi`, `esc`, `text`, `reset`, clipboard, ...) with application actions (`src/apprt/action.zig`).

**Tabs and splits.**
- `src/apprt/action.zig` defines the `Action` union: `new_tab`, `new_split: SplitDirection`, `close_tab`, `move_tab`, `goto_tab`, `goto_split`, `resize_split`, `equalize_splits`, `toggle_split_zoom`, among others.
- Frontends implement them: GTK classes `src/apprt/gtk/class/split_tree.zig`, `tab.zig`, `window.zig`; the macOS app in `macos/`.
- The core `Surface` stays presentation-agnostic, so tabs/splits are a frontend concern rather than terminal-core state.

## 3. Performance and latency

**Architectural claims (README, https://ghostty.org/docs/about):** dedicated read/write/render thread per terminal, SIMD-optimized parser, GPU renderer. The README claims Ghostty is in the same performance class as the fastest terminals, "usually within a few percentage points" of Alacritty and roughly 100x faster than Terminal.app/iTerm. These are project claims; no independent benchmark was run for this report.

**Project-published numbers** (`dist/doxygen/pages/release-notes.md`):
- 1.0.1: ASCII with no scrollback 23% faster on arm64 and 10% on x86_64; resizing 4-10% faster; CSI parameter parsing 14 instructions and 2 branches per digit on x86-64, down from 23 and 5.
- 1.0.2: `ls -laR --hyperlink=always` 1.3x faster; scrolling streams up to 6% faster; erase-heavy streams 3-6% faster.

These are release-note claims from the project, not independently reproduced. The about page itself says detailed benchmark write-ups are still future work.

**Benchmark harness.** `src/benchmark/` builds `ghostty-bench` with actions for `terminal-stream`, `terminal-parser`, `screen-clone`, `scrollback-search`, `page-compression`, `terminal-resize`, `terminal-snapshot`, `shaper-rows`, and others. `src/benchmark/AGENTS.md` recommends `hyperfine` and `-Doptimize=ReleaseFast`. The harness is real and reproducible, but no canonical results table is checked in.

**Latency mechanisms in code.** `State.lockDemand`/`unlockDemand` in `src/renderer/State.zig` prevent the render thread from starving behind the hot parse loop; resize messages are coalesced (25 ms) in `src/termio/Thread.zig`; synchronized-output mode has a 1 s reset timer; cursor blink is timer-driven. No end-to-end latency figures were found in the repository.

## 4. What is reusable from Rust/Rune

**Directly reusable.**
- **`libghostty-vt`** is the strongest candidate: a C ABI (`include/ghostty.h`, public Zig module `src/lib_vt.zig`), zero runtime dependencies, cross-platform (macOS, Linux, Windows, WebAssembly per README), released separately as `vt-X.Y.Z`. It covers terminal parsing and state (grid, screens, search, selection, formatter, OSC/CSI/DCS, kitty graphics) but not windowing, PTY or rendering. Rust can bind it through the C ABI.
- Caveat: `src/lib_vt.zig` states "The API is not guaranteed to be stable." Pin a release.

**Conceptually reusable (design, not code).**
- Core/frontend split: a presentation-agnostic terminal core plus an action interface.
- Threading: reader/writer/render separation, SPSC mailboxes, demand-aware locking.
- Config design: flat `key = value` where keys equal CLI flags, includes, typed conditionals, themes as config files.
- Keybind design: trigger sequences, key tables, per-binding flags.
- Renderer ideas: glyph atlas, row shaping, triple buffering, dirty-row updates.

**Not reusable.**
- The GTK4/libadwaita frontend (`src/apprt/gtk`) and the SwiftUI macOS app (`macos/`); these duplicate what Rune should provide.
- The OpenGL/Metal renderer as-is: it is coupled to Ghostty's `Surface`, `apprt` and font stack. Rune would need its own rendering integration.
- Zig config/keybind/PTY code cannot be called from Rust except through exported C ABI.

## 5. Product and performance lessons

- Position on three axes at once: fast, feature-rich, native; keep zero-config defaults usable.
- Treat the CLI as a product surface: every config option is a flag, plus introspection commands.
- Prefer platform-native conventions over a lowest-common-denominator UI.
- Keep emulation independent of the UI; make frontend features optional actions.
- Optimize with measurement: SIMD hot paths, table-driven parser, page compression, coalesced events, no locks in the parse hot path.
- Be honest about performance: Ghostty claims a class, not a crown, and ships its benchmark harness.

## 6. Recommendation for Cacharrito

1. **Prototype `libghostty-vt`** (pin `vt-1.1.0`) behind a small Rust FFI crate, while keeping PTY, config, keybinds and rendering in Rust/Rune. VT compliance is the largest correctness risk in a terminal; this buys a proven implementation.
2. **Use Ghostty as an oracle**, not a template: compare behavior and benchmark against it, but do not port its GTK/SwiftUI frontend or GPU renderer.
3. **Adopt the patterns**: core/surface split, action-based keybinds, config equals CLI, render thread with mailbox, demand-aware locking.
4. **Risks:** unstable `libghostty-vt` API, a Zig 0.17 build dependency, FFI ownership/ABI mistakes, and unverified Rune surface integration. Keep a fallback path of a pure-Rust VT core.

## Sources

- Local clone: `C:\\Users\\Usuario\\AppData\\Local\\Temp\\opencode\\research\\ghostty` at commit `90c60853` (2026-12-10).
- Files: `README.md`, `LICENSE`, `build.zig.zon`, `src/apprt.zig`, `src/App.zig`, `src/Surface.zig`, `src/terminal/*`, `src/termio/*`, `src/renderer/*`, `src/apprt/action.zig`, `src/apprt/gtk/*`, `src/config/*`, `src/input/Binding.zig`, `src/lib_vt.zig`, `src/benchmark/*`, `dist/doxygen/pages/release-notes.md`.
- GitHub REST API (`https://api.github.com/repos/ghostty-org/ghostty`) queried 2026-12-11 for stars, forks, issues, push date and license.
- https://ghostty.org/docs/about and https://ghostty.org/docs (official documentation).
