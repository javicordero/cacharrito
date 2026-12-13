# 06 - Modern terminal research: Rio, Contour, Tabby, Warp, Windows Terminal

Date: 2026-12-11. Target context: Cacharrito (Rust + Rune terminal, Arch Linux + KDE Plasma + Wayland).

Method: shallow clones of the real repositories in `%TEMP%\opencode\research\modern-terminals`, source inspected directly; Warp documentation queried through `docs.warp.dev` (its retrieval endpoint) and, since Warp is now open source, its Rust workspace was cloned too. Maintenance dates come from `git log -1` on each clone. No benchmarks were executed by this research; performance figures below are quoted only when a project published them (`docs/extensions.md` in Contour) or when a user measured them (Warp issue #13158), and are marked as such.

## Snapshot

| Terminal | Language / stack | Renderer | License | Latest commit (measured) | Notes |
|---|---|---|---|---|---|
| Rio | Rust workspace (`sugarloaf`, `rio-vt`, `rio-backend`, `corcovado`, `rio-window`) | Metal / Vulkan / wgpu / CPU via `sugarloaf` | MIT (`Cargo.toml`, `LICENSE`) | 2026-12-08 | v0.6.0 |
| Contour | C++23 + Qt6 QML | GPU-accelerated OpenGL rasterizer (`src/vtrasterizer`) | Apache-2.0 (`LICENSE.txt`) | 2026-12-05 | Daemon-based sessions |
| Tabby | Electron 43 + Angular 15 + TypeScript | xterm.js 6 + WebGL addon | MIT | 2026-12-02 | Node/Electron footprint |
| Warp | Rust workspace (`warp_terminal`, `warpui`) | wgpu / Metal, glyph atlas | AGPL-3.0-only (workspace; `LICENSE-AGPL` + `LICENSE-MIT`) | 2026-12-10 | Open-sourced; docs at docs.warp.dev |
| Windows Terminal | C++/WinRT + WinUI XAML, DirectWrite/D3D11 | `AtlasEngine` (D3D glyph cache, D2D fallback) | MIT | 2026-12-11 | v1.27 (custom.props) |

All five are actively maintained as of December 2026.

## Rio

Architecture (`rio/Cargo.toml`): a workspace split into `sugarloaf` (rendering), `rio-vt` (VT parser), `rio-backend` (config, grid, graphics), `corcovado` (PTY), `rio-window` (windowing), `rio-fonts`, `rio-graphics`, `frontends/rioterm` (app) and `librio` / `librio-wasm` (embeddable library targets).

- Rendering: `sugarloaf/src/context/` contains four backends: `metal.rs` (objc2-metal), `vulkan.rs`, `webgpu.rs` (wgpu) and `cpu.rs` (softbuffer). Per the comment in `sugarloaf/Cargo.toml`, wgpu is default-off on macOS/Linux because the native Metal/Vulkan backends are preferred; Windows and WASM enable wgpu. Shaders exist in three dialects (`.wgsl`, `.glsl`, `.metal`).
- Text: `sugarloaf/src/text.rs` keeps separate grayscale and color glyph atlases, caches shaped runs by `shape_hash(font_id, size_bucket, style_flags, text)`, and uses `swash`, `ttf-parser`, `font-kit` and `fontconfig-parser` for shaping/fallback. `sugarloaf/src/renderer/image_cache` handles image uploads; `librashader` provides CRT-style filters (wgpu-only).
- Engineering detail worth noting: `Sugarloaf` in `sugarloaf/src/sugarloaf.rs` documents that field order is load-bearing because Vulkan handles must drop before the context.
- UI: tabs and splits live in `frontends/rioterm/src/application.rs` (e.g. `manager.tab_index_for_route`); `rio-backend/src/config/navigation.rs` defines `NavigationMode::{Plain, Tab, NativeTab}`, `unfocused_split_opacity` (default 0.7, clamped 0.15-1.0), `max_tab_width` (default 240, clamped 80-280) and hiding the tab strip for a single tab on macOS.
- Config: TOML at `~/.config/rio/config.toml` (`rio-backend/src/config/mod.rs`), with sections for cursor, navigation, window, shell, platform, keyboard, theme, fonts, margin, panel, renderer, bindings, bell, hints, etc. Adaptive theme/colors are supported.
- License: MIT. Maintenance: v0.6.0, active.

What Rio does well: clean crate boundaries (VT / renderer / frontend / embeddable lib), a renderer abstraction with several backends behind features, a rich TOML configuration, image protocols, a WASM target, and sensible tab/split ergonomics. Weak spots: it is still 0.6.0, wgpu is secondary on Linux, and no published benchmark suite was found.

## Contour

Architecture: C++23 with a Qt6 QML GUI (`src/contour/qml/Main.qml`, `Breadcrumb.qml`, `CommandPalette.qml`, ...), an OpenGL rasterizer (`src/vtrasterizer/Renderer.cpp`, `TextRenderer.cpp`, `TextureAtlas.hpp`, `ImageRenderer.cpp`), a VT backend (`src/vtbackend`), a PTY layer (`src/vtpty`), a session daemon (`src/vthost/Daemon.cpp`, `SessionHost.cpp`) and a VT conformance suite (`src/vtconformance`).

- Sessions: a background daemon hosts shells by default; sessions survive closing the window or losing SSH, and can be re-attached locally, over SSH or TLS, with tmux interop. Documented in `docs/persistent-sessions.md` and `docs/remote-hosts.md`.
- UI/UX: tabs with colors and badges, split panes, drag-and-drop of panes/tabs between windows, workspace sidebar, quick terminal (global hotkey), command blocks with an exit-status rail, folding, line numbers, timestamps and a sticky header, vi-like input modes, hint mode, settings window, command palette, runtime configuration reload.
- Graphics: Sixel, kitty graphics (including animation), ReGIS vector graphics.
- Config: YAML `contour.yml` with profiles, color schemes, layouts and key bindings.
- Performance (measured, published): `docs/extensions.md` reports `bench-headless throughput` on a 32-thread Linux machine, release build, 16 MiB per workload: ascii 613 MiB/s, colored 384 MiB/s, sgr 200 MiB/s, utf8 72 MiB/s, tui 553 MiB/s with no extensions. The README also claims the PTY-to-grid pipeline is measured for key-press latency under load.
- License: Apache-2.0 (permissive, reusable with attribution). Maintenance: active.

Contour is the strongest reference for session persistence, terminal conformance testing and structured command blocks.

## Tabby

Architecture: Electron desktop app with an Angular frontend, exactly as described in `HACKING.md` ("Tabby is an Electron app, with the frontend written in Typescript with the help of Angular framework"). Terminal emulation is delegated to xterm.js 6 (`tabby-terminal/package.json`: `@xterm/xterm`, `@xterm/addon-webgl`, ligatures, image, search, serialize, unicode11) and PTYs to `node-pty` ^1.2.0-beta.8; on Windows `tabby-local` sets `useConPTY: true`.

- Everything is a plugin: `tabby-core/src/api` exposes `configProvider`, `profileProvider`, `hostApp`, `tabRecovery`, `toolbarButtonProvider`, etc., and the repo ships `tabby-local`, `tabby-ssh`, `tabby-serial`, `tabby-telnet`, `tabby-web`, `tabby-settings` and a plugin manager.
- UI/UX: Angular settings GUI, profiles, themes, split panes, SSH/serial profiles.
- Stack cost: Electron 43 (`app/package.json`) plus a Node runtime means high memory and startup cost versus native terminals; the WebGL xterm addon mitigates rendering cost but the architecture is web-based.
- License: MIT. Maintenance: active (2026-12-02).

Adopt from Tabby: the plugin API shape and a GUI settings/profile model. Do not adopt its runtime stack.

## Warp

Status: Warp is no longer only closed source. Its client is published at `warpdotdev/warp` under AGPL-3.0 (workspace `license = "AGPL-3.0-only"`; `LICENSE-AGPL` and `LICENSE-MIT` both exist), documented at docs.warp.dev ("Open source under AGPL v3").

- Architecture: a large Rust workspace. `crates/warp_terminal` holds the VT model (`model/blockgrid.rs`, `model/block_filter.rs`, `model/ansi`, `model/kitty.rs`, `model/iterm_image.rs`); it depends on `vte` for parsing. `crates/warpui` holds the UI: `rendering/atlas`, `rendering/wgpu/renderer.rs` (optional `experimental-wgpu-renderer`), `windowing/winit`, platforms `linux`, `mac`, `windows`, `wasm`, `headless`, and a fork of `cosmic-text` for shaping. `crates/editor` uses the workspace `sum_tree` crate for text-buffer indexing.
- Block model: the viewport is an ordered list of blocks rather than one flat grid. `BlockGrid`, `BlockId`, `BlockIndex` and `BlockFilterQuery` in `warp_terminal/src/model` implement the storage and filtering. Docs (`docs.warp.dev/terminal/blocks`) describe a block as one command plus its output, copyable, searchable, filterable, bookmarkable and shareable independently.
- UI/UX: tabs and vertical tabs, split panes, tab configs, themes and custom themes, pane dimming, command palette, sticky command header, block actions.
- Performance: docs claim "built in Rust with GPU rendering". A real user measurement in open issue #13158 (Linux/Wayland, Intel Iris Xe, 4K) reports ~12-16% GPU when idle and ~60% while typing, attributing it to over-invalidation and full-window repaints per keystroke. Treat that as user-measured, not an official benchmark, but it is directly relevant to Wayland.
- License risk: AGPL-3.0 is viral. Code from Warp must not be copied into Cacharrito unless Cacharrito itself adopts AGPL. Ideas and behavior can be studied independently.

## Windows Terminal and ConPTY

Architecture: C++/WinRT with a WinUI XAML app (`src/cascadia/TerminalApp`: `TerminalPage.cpp`, `Tab.cpp`, `Pane.cpp`), the control layer (`TerminalControl/TermControl.cpp`), the terminal core including the VT parser and dispatch (`src/terminal/adapter/adaptDispatch.cpp`), the classic console host (`src/host`), the `AtlasEngine` renderer (`src/renderer/atlas`: `BackendD3D.cpp` custom glyph cache, `BackendD2D.cpp` fallback for RDP/old GPUs) and ConPTY (`src/winconpty`).

ConPTY is the key lesson for a future Windows build. `src/winconpty/winconpty.h` defines the ABI:

- `PseudoConsole { HANDLE hSignal; HANDLE hPtyReference; HANDLE hConPtyProcess; }`: `hSignal` is an out-of-band pipe, `hPtyReference` keeps conhost alive through handle inheritance, `hConPtyProcess` is the spawned conhost.
- Signals: `PTY_SIGNAL_SHOWHIDE_WINDOW`, `PTY_SIGNAL_CLEAR_WINDOW`, `PTY_SIGNAL_REPARENT_WINDOW`, `PTY_SIGNAL_RESIZE_WINDOW`.
- Flags: `PSEUDOCONSOLE_INHERIT_CURSOR`, `PSEUDOCONSOLE_GLYPH_WIDTH_*` (graphemes / wcswidth / console), `PSEUDOCONSOLE_AMBIGUOUS_IS_WIDE`.
- API surface: `_CreatePseudoConsole`, `_ResizePseudoConsole`, `_ShowHidePseudoConsole`, `_ReparentPseudoConsole`, `_ClosePseudoConsoleMembers`, plus `ConptyCreatePseudoConsoleAsUser`.

Design implications: on Windows there is no raw PTY like Unix; ConPTY runs a conhost that re-renders a console screen, so a modern terminal must treat it as a screen-scraping protocol with quirks (resize/reflow, glyph-width flags). Windows Terminal itself is the client and conhost the server. WT's settings are JSON (`TerminalSettingsModel/defaults.json`, `profiles.schema.json`, fragments), and panes/tabs have detailed specs in `doc/specs` (e.g. `#532 - Panes and Split Windows.md`, `#13000 - In-process ConPTY.md`).

For Cacharrito: keep a platform PTY abstraction (`vtpty`-style) so Unix PTY now and ConPTY later share the same frontend. Do not reuse WinUI/XAML or the C++ stack.

## Ideas Cacharrito should adopt

Functional:
1. Session persistence: a small daemon owning PTYs, UI attach/detach (Contour `vthost`). High value on Wayland where the compositor or app can restart.
2. Structured blocks on top of a normal VT grid: shell-integration marks (OSC 133/633, OSC 7 cwd) add block metadata without breaking compatibility (Warp, Contour).
3. Tabs/panes/workspaces with drag-and-drop, layouts and vertical tabs (Contour, Warp, WT).
4. TOML config with runtime reload, profiles, themes, adaptive light/dark, customizable keybindings (Rio).
5. Mature VT parsing and conformance tests instead of a from-scratch parser (Contour `vtconformance`, Warp uses `vte`).
6. Platform PTY abstraction now, ConPTY later (WT/Tabby).
7. Plugin/extension model: Tabby's API shape for power, Contour's WASM/WIT model for sandboxing later.
8. Image protocols (kitty, Sixel, iTerm2 inline images), synchronized output (`SM ? 2026`), kitty keyboard protocol, vi mode and hint mode.

Visual/UX (without copying identity):
- Colored tab badges and exit-status rails (Contour), pane dimming for inactive splits (Warp; Rio defaults 0.7), sticky command headers, breadcrumbs and command palette.
- Hide the tab strip when only one tab exists, with platform-specific behavior (Rio navigation config).
- Theme system with custom themes and adaptive light/dark (Rio, Warp).
- Optional background image/blur and CRT shader filters (Rio `librashader`) as opt-in, never default.

## Risks and what not to copy

- Warp's AGPL-3.0 code is a license trap for Cacharrito; study behavior, do not copy code.
- Tabby's Electron/Angular stack brings memory and startup overhead; native Rust is Cacharrito's advantage.
- Windows Terminal's WinUI/C++ architecture is Windows-only; only ConPTY is portable knowledge.
- Contour's Qt6 GUI is not Rune; adopt its daemon and feature ideas, not its UI stack.
- Warp issue #13158 is a warning about over-invalidating and repainting the whole window per keystroke, especially on Wayland/iGPU. Cacharrito should use damage tracking, cached shaped runs and glyph atlases.
- Rio at 0.6.0 shows how hard multi-backend GPU support is; keep the renderer surface small and driven by what Rune actually provides.
- ConPTY is a console host, not a raw PTY; test resize/reflow and glyph-width behavior early on Windows.

## Recommendation

Build Cacharrito around a daemonized PTY/session host and a thin UI client from the start; add blocks as metadata over a standards-compliant VT grid driven by shell integration; keep configuration declarative (TOML) with runtime reload; and invest in a damage-driven glyph-atlas renderer with shape caching. Rio (MIT) and Contour (Apache-2.0) are the safest sources for reusable code/ideas; Tabby and Warp are best studied for product design; Windows Terminal for ConPTY semantics when a Windows target arrives.

## Sources

- Rio: `Cargo.toml`, `sugarloaf/Cargo.toml`, `sugarloaf/src/sugarloaf.rs`, `sugarloaf/src/text.rs`, `sugarloaf/src/context/{metal,vulkan,webgpu,cpu}.rs`, `rio-backend/src/config/{mod.rs,navigation.rs}`, `frontends/rioterm/src/application.rs`, `README.md`, `CHANGELOG.md`.
- Contour: `CMakeLists.txt`, `src/vtrasterizer/*`, `src/vtbackend`, `src/vthost/Daemon.cpp`, `src/contour/qml/*`, `docs/{features.md,persistent-sessions.md,extensions.md}`, `README.md`, `LICENSE.txt`.
- Tabby: `HACKING.md`, `app/package.json`, `tabby-core/src/api`, `tabby-terminal/src/frontends/xtermFrontend.ts`, `tabby-local/src/session.ts`, `tabby-terminal/package.json`.
- Warp: `Cargo.toml`, `LICENSE-AGPL`, `LICENSE-MIT`, `crates/warp_terminal/src/model/{blockgrid.rs,block_filter.rs}`, `crates/warpui/src/{rendering,windowing,platform}`, `crates/editor`, https://docs.warp.dev/terminal/blocks, https://docs.warp.dev/terminal/windows/{tabs,vertical-tabs,split-panes}, https://github.com/warpdotdev/warp/issues/13158.
- Windows Terminal: `src/winconpty/winconpty.h`, `src/renderer/atlas/README.md`, `src/renderer/atlas/BackendD3D.cpp`, `src/cascadia/TerminalApp`, `src/cascadia/TerminalControl`, `src/terminal/adapter/adaptDispatch.cpp`, `src/cascadia/TerminalSettingsModel/defaults.json`, `doc/specs`, `custom.props`, `LICENSE`.
