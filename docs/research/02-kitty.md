# Kitty (kovidgoyal/kitty) - research report for Cacharrito

| Field | Value |
|---|---|
| Source inspected | shallow clone of https://github.com/kovidgoyal/kitty at `C:\Users\Usuario\AppData\Local\Temp\opencode\research\kitty` |
| Commit | `68a456468afa3cad755cd20efd73c19b1c038dfb` (2026-12-11) |
| Version | 0.51.1 (`kitty/constants.py`); latest tag `v0.51.1` (2026-11-23 per `docs/changelog.rst`) |
| License | GPL-3.0-only (`LICENSE`, `pyproject.toml`: `license = "GPL-3.0-only"`) |
| Language mix (measured) | ~112,844 lines C/H (162 files), ~109,564 lines Python (289 files), ~125,131 lines Go (523 files); 1,355 tracked files |
| Target platforms | Linux and macOS only (`docs/quickstart.rst`); no Windows port |
| Maintenance | Active: releases every ~2-7 weeks through 2026; CI matrix on GitHub Actions |

The Go lines are mostly "Go kittens" (file choosers, SSH helpers, quick-access terminal), not the terminal core.

## 1. Architecture

### 1.1 Process model: one instance process plus a control socket

Kitty is **not** a tmux-style client/server multiplexer. One kitty process owns all of its OS windows, tabs and terminal windows. It is a Python application on top of a C extension module (`kitty.fast_data_types`), started by a small C launcher.

- `kitty/launcher/main.c` launches the app; `kitty/launcher/single-instance.c` implements `--single-instance`: a new `kitty` invocation connects to the existing instance and passes a file descriptor through `KITTY_SI_DATA`. `kitty/main.py` (around line 699) reads it and hands it to `Boss` as `talk_fd`.
- The same socket is the remote-control server. `Boss.listen_on()` (`kitty/boss.py:291`) binds a Unix socket (or TCP, optionally with a password). `KITTY_LISTEN_ON` is exported to children (`kitty/child.py:559-561`). Commands are dispatched by `Boss._handle_remote_command()` (`boss.py:937`) and `Boss.peer_message_received()` (`boss.py:1155`).
- Remote-control wire format is DCS-framed JSON: `ESC P @kitty-cmd {json} ESC \`, documented in `docs/rc_protocol.rst`. Client code is `kitty/remote_control.py` plus `kitty/rc/*.py` (46 files, mostly one per command). Password-protected control encrypts the command with X25519 ECDH + AES-256-GCM.
- Consequence for Cacharrito: a single Rust process per instance plus a Unix-socket JSON API is a proven, simple model. A separate daemon is only needed for session persistence.

### 1.2 PTY and I/O

- `kitty/child.py` creates the PTY with `os.openpty()` (`openpty()`, line 369) and models the shell as `Child`; `kitty/child.c` forks/execs and redirects stdin/stdout/stderr to the PTY slave (around line 261).
- `kitty/child-monitor.c` owns PTY I/O. It starts an `io_thread` and a `talk_thread` (line 63), reads in 1 KiB chunks and gathers at most 64 KiB (`PTY_READ_CHUNK`, `PTY_GATHER_MAX`, lines 2073-2084), resizes with `pty_resize()` (line 899), reaps children and feeds the VT parser.
- Parsing is eager; drawing is paced by the compositor's frame callbacks (see `docs/performance.rst`). Decoupling PTY I/O from rendering is the key latency decision.
- Consequence for Cacharrito: one reader thread (or async task) per PTY, a bounded channel into the parser, and never block the renderer on the PTY.

### 1.3 Screen state, scrollback and Unicode

- `kitty/vt-parser.c` (~1.8k lines) turns bytes into actions. `kitty/screen.c` (~11k lines) is the terminal state machine: modes, cursor, selection, resize/reflow, OSC handling, colors. `kitty/modes.h` enumerates DEC private modes, including synchronized output (`PENDING_UPDATE 2026`), mouse modes 1000/1002/1003/1005/1006/1015/1016, and bracketed paste (2004).
- Scrollback is `kitty/history.c` (segmented ring buffer, `HistoryBufSegment`) with `kitty/line.c` / `line-buf.c`; options include `scrollback_lines`, `scrollback_pager`, `scrollback_pager_history_size`.
- Unicode: `kitty/unicode-data.h`, `wcswidth.c`, `rowcolumn-diacritics.c`, `bidi.c`. Grapheme clustering, wide characters, bidi and IME pre-edit are all handled.
- Scrollback search uses `kitty/search_query_parser.py` (boolean AND/OR/NOT, quoted words) behind `Window.search_scrollback()` (`kitty/window.py:3016`).

### 1.4 GPU rendering

- `kitty/gpu.c` / `gpu.h` define a `GPUDriver` interface; backends live in `gpu/opengl`, `gpu/vulkan`, `gpu/metal` plus a software renderer, selected by the `gpu_driver` option (default `metal vulkan opengl software`, `kitty/options/types.py:607`).
- Shaders are written in Slang (`kitty/shaders/*.slang`: `cell.slang`, `background.slang`, `graphics.slang`, `blit.slang`, ...) and compiled with `slangc.py`.
- Glyphs are cached in VRAM (`glyph-cache.c`, `text-cache.c`); a redraw uploads only changed cells. `kitty/glfw.c` and the `glfw/` tree are a vendored GLFW fork (Wayland: `wl_window.c`, `wl_text_input.c`, `wl_cursors.c`; plus X11 and Cocoa).
- Frame pacing is controlled by `render_interval`: by default it syncs to the monitor through Wayland frame callbacks, the macOS display link, or X11 Present.

### 1.5 OS windows, tabs, panes, docks and overlays

- Hierarchy: `Boss` (app, `kitty/boss.py`) -> OS windows -> `TabManager` / `Tab` (`kitty/tabs.py`) -> `Window` (`kitty/window.py`), arranged by a pluggable `Layout` (`kitty/layout/{tall,fat,grid,vertical,horizontal,stack,splits}.py`).
- Tab bar: `kitty/tab_bar.py` (styles, filtering, vertical tabs since 0.48).
- Docks (0.50): `kitty/launch.py` defines `dock_launch_types = ('window-dock', 'tab-dock', 'os-window-dock')`. Docked windows sit outside the layout (status bars, file trees, log tails).
- Overlays/panels: `OverlayType` in `kitty/types.py`; `kittens/panel` and `kittens/quick_access_terminal` implement quake-style dropdowns using special windows.
- Sessions: `kitty/session.py` parses plain-text session files; `startup_session`; restore after logout (0.50).
- Mappable surface: 148 actions (counted from `@ac(...)` decorators in `boss.py`, `tabs.py`, `window.py` etc.), 134 default `map(...)` entries, and a command palette.

### 1.6 Graphics protocol

- Spec: `docs/graphics-protocol.rst`. Implementation: `kitty/graphics.c` (`GraphicsManager`), `glyph-protocol.c`, `png-reader.c`, `kitty/shm.py`.
- Framing: APC `ESC _ G <control-data> ; <payload> ESC \`, chunked base64.
- Transmission mediums (`t`): `d` direct, `f` file, `t` temp file, `s` shared memory.
- Formats (`f`): 24-bit RGB, 32-bit RGBA, PNG, and indexed palette (8/16-bit, added 0.50).
- Placement features: image id, placement id, z-index, source rectangle, pixel offsets, cursor movement policy, unicode placeholders (image tied to private-use characters), animation/frame composition.
- Kitty has **no sixel support** in this checkout (`git grep -i sixel` finds nothing under `kitty/` or `docs/`); it relies on its own protocol.

### 1.7 Kittens (plugins)

`kittens/runner.py` imports `kittens.<name>.main` or an arbitrary `.py` file. There are 26 built-in kittens: `icat`, `diff`, `hints`, `clipboard`, `ssh`, `themes`, `unicode_input`, `choose_files`, `choose_fonts`, `choose_app`, `panel`, `notify`, `broadcast`, `command_palette`, `show_key`, `query_terminal`, `transfer`, `dnd`, `pager`, `tui`, `hyperlinked_grep`, `ask`, `desktop_ui`, `quick_access_terminal`, `resize_window`, `remote_file`. Most are Python; several are Go. `kitty/kittens.c` hosts in-terminal kittens.

### 1.8 Shell integration

`kitty/shell_integration.py` plus `shell-integration/{bash,zsh,fish,ssh}` implement OSC 133 semantic marks (prompt start, command start, output start, command end), cwd/title reporting, prompt redraw on resize, click-to-move cursor, last-command pager, and `kitten ssh` bootstrapping over SSH. `kitty/marks.py` implements scrollback markers (exposed as `create_marker` / `remove_marker` remote commands).

### 1.9 Wayland / Linux notes for Cacharrito's target

Kitty's GLFW fork shows the Wayland surface a terminal needs: `wl_window.c` (xdg-shell, decorations, data device), `wl_text_input.c` (IME, text-input), `wl_cursors.c`, `wl_init.c`; optional protocols `wlr-layer-shell-unstable-v1.xml` (panels/quake mode), `kwin-blur-v1.xml`, virtual keyboard/pointer, and `xdg-toplevel-drag` for tab dragging. On KDE Plasma/KWin expect xdg-decoration negotiation (server-side decorations), `wl_data_device` for clipboard/DnD, and fractional-scale-v1 + viewporter for HiDPI.

## 2. Feature parity checklist for daily developer use

Priority is a proposal for Cacharrito: P0 = cannot replace kitty without it; P1 = expected by most developers; P2 = differentiator/ecosystem.

| Area | What kitty provides | Where | Priority |
|---|---|---|---|
| Core emulation | VT/xterm sequences, 24-bit color, alternate screen, scroll regions, origin mode, DEC charsets, truecolor SGR | `vt-parser.c`, `screen.c`, `colors.c` | P0 |
| Scrollback | Configurable history, reflow on resize, pager integration | `history.c`, `screen.c` | P0 |
| Unicode text | Grapheme clusters, wide/emoji, combining marks, bidi, IME pre-edit | `unicode-data.h`, `wcswidth.c`, `bidi.c`, `rowcolumn-diacritics.c` | P0 |
| Fonts | fontconfig fallback, ligatures, font features, variable fonts, per-style fonts | `fonts.c`, `fontconfig.c`, `font-select.c`, `freetype.c` | P0 |
| Keyboard | Legacy encodings, modifyOtherKeys, kitty keyboard protocol (disambiguate, event types, alternate keys), remapping | `keys.c`, `key_encoding.c`, `kitty/keys.py` | P0 |
| Mouse | X10/1002/1003/1005/1006/1015/1016 tracking, detailed mouse mode 5523, selection, scrollbar | `mouse.c` | P0 |
| Clipboard | OSC 52 plus OSC 5522 (MIME types), copy-on-select, primary selection, permission policy | `clipboard.py`, `docs/clipboard.rst` | P0 |
| Tabs/splits | Tabs, split panes, multiple layouts, tab bar, move/detach | `tabs.py`, `window.py`, `layout/` | P0 |
| Hyperlinks | OSC 8 links, click handling, hints kitten | `hyperlink.c`, `kittens/hints` | P1 |
| Notifications | OSC 9/99/777, D-Bus desktop notifications, filters, progress reports | `notifications.py`, `glfw/linux_notify.c` | P1 |
| Search | Boolean scrollback search, search in pager | `search_query_parser.py`, `history.c` | P1 |
| Sessions | Text session files, startup session, restore after logout | `session.py`, `docs/sessions.rst` | P1 |
| Shortcuts | 148 actions, 134 default maps, command palette | `boss.py`, `tabs.py`, `window.py` | P1 |
| Graphics | Kitty graphics protocol: PNG/RGBA, shm, placements, unicode placeholders, animation | `graphics.c` | P1 |
| Remote control | JSON over socket, window matching, encrypted password mode | `remote_control.py`, `rc/` | P1 |
| Shell integration | OSC 133 marks, cwd/title, prompt redraw, SSH bootstrap | `shell_integration.py` | P1 |
| Docks/overlays | Docked panes, floating windows, quake panel | `launch.py`, `kittens/panel` | P2 |
| Plugins | 26 kittens, custom Python kittens | `kittens/` | P2 |
| Transfer/DnD | File transfer protocol, drag-and-drop protocol | `file_transmission.py`, `dnd.c` | P2 |

Also worth matching for a developer daily driver: bracketed paste (including MIME paste), focus events, synchronized output (2026), underline styles and colored underlines, text sizing (OSC 66), multiple cursors, pointer shapes, unscroll, and the "paste events" protocol.

## 3. Performance: claims vs evidence

**Marketing claims.** `README.asciidoc` calls kitty "the fast, feature-rich, cross-platform, GPU based terminal"; `docs/changelog.rst` repeats "feature-rich, cross-platform, fast, GPU based". These are claims, not measurements.

**Project-published benchmarks (self-administered).** `docs/performance.rst` reports throughput in MB/s, measured on one machine (AMD Ryzen AI 7 PRO 360, Linux 7.3 Wayland), same font (DejaVu Sans Mono 11pt) and window size (120x40), terminals pinned to fast cores, median of several runs:

| Terminal | ASCII | Unicode | CSI | Colors | Images | Average |
|---|---|---|---|---|---|---|
| kitty (table says 1.0.0) | 570.1 | 198.4 | 207.1 | 282.9 | 836.9 | 419.1 |
| ghostty 1.4.0 | 524.8 | 150.5 | 164.7 | 192.8 | 843.1 | 375.2 |
| foot 1.28.0 | 306.6 | 101.9 | 64.4 | 328.5 | 496.7 | 259.6 |
| alacritty 0.17.0 | 161.9 | 119.6 | 79.4 | 239.7 | 421.8 | 204.5 |
| wezterm 20260716 | 32.5 | 39.0 | 15.2 | 45.6 | 272.1 | 80.9 |
| konsole 26.08.3 | 47.3 | 64.6 | 46.3 | 113.1 | 31.8 | 60.6 |

Caveats worth recording: the table labels the kitty entry "1.0.0" while this checkout is 0.51.1; the benchmark is authored by the project; and the numbers are machine-specific. The harness is in the repo (`benchmark.py`, `comparative_benchmark.py`, run as `kitten __benchmark__`), so they are reproducible, but I could not run them here: kitty does not run on Windows.

**Latency.** `docs/performance.rst` cites third-party measurements (Typometer on Linux, hardware measurement on macOS at thume.ca) as showing kitty has best-in-class keyboard-to-screen latency. No raw latency numbers are stored in the repo, and the old `input_delay` option (default 3 ms) mentioned there has since been removed.

**Energy/CPU.** The project has no energy measurement; it publishes CPU usage while scrolling in `less` on an old i7-4820K: kitty 6-8%, xterm 5-7% (visibly janky), gnome-terminal 15-17%, konsole 29-31%. This is a proxy measured with htop, not a controlled study.

**Takeaway for Cacharrito.** The credible engineering claims are architectural: eager parsing, SIMD text handling, a VRAM glyph cache, damage-based redraw and frame-callback pacing. Chasing the MB/s table is less useful than measuring p50/p99 input latency, idle CPU, and scroll smoothness on the actual KDE/Wayland target.

## 4. License: GPL-3.0 and code reuse

- `LICENSE` is GNU GPL v3; `pyproject.toml` declares `GPL-3.0-only` (not "or later"). Source headers say "License: GPL v3 Copyright: ... Kovid Goyal".
- If Cacharrito links, ports or otherwise incorporates kitty code, the combined work must be distributed under GPL-3.0 (source available, same freedoms, no extra restrictions). That is incompatible with keeping Cacharrito proprietary.
- GPL-3.0 is a copyright license with a patent grant and anti-tivoization obligations for "User Products"; it does **not** grant rights to the kitty name or logo.
- Reimplementing the *protocols* from their specifications is a different matter from copying code: the specifications in `docs/*.rst` are copyrighted text, and the code is copyrighted, but the functional ideas (escape sequences, wire formats) can be independently implemented. Do not copy spec prose or source; write Cacharrito's own tests from observed behaviour.
- Third-party bits differ: `3rdparty/base64` is BSD-style; `3rdparty/ringbuf` and `verstable.h` are permissive. Test fonts under `kitty_tests/` carry their own licenses.
- Recommendation: keep the kitty clone as a reference only, reimplement in Rust, and treat any GPL code adoption as an explicit product-license decision.

## 5. Maintenance status

- Active and releasing: `v0.51.1` was released 2026-11-23, `v0.51.0` 2026-11-18, `v0.50.0` 2026-11-03, `v0.49.2` 2026-10-01 (`docs/changelog.rst`); HEAD is from 2026-12-11. That is roughly a release every 2-7 weeks.
- Quality process: `test.py` runs 74 test modules under `kitty_tests/` with data-driven golden files (`parser_tests.json`, `screen_tests.json`, `graphics_tests.json`, ...); GitHub Actions CI tests Python 3.12/3.13/3.14 with gcc/clang and sanitizers; CodeQL is configured.
- Bus factor: the copyright headers are essentially all Kovid Goyal, and the project is a single-maintainer effort. The changelog also records security fixes and CVEs (for example 2026-54055/54056, 2026-80430/80432), which shows active security work but also a nontrivial attack surface in graphics, DnD and remote control.
- Codebase size (~350k lines across C/Python/Go, 1,355 files) is large for a terminal; the maintenance burden is visible in the monolithic files (`screen.c` ~11k lines, `boss.py` ~4.4k, `shaders.c` ~4.2k).
- GitHub repository statistics could not be fetched (API rate limit), and the shallow clone does not contain contributor history; the statements above come from the checkout itself.

## 6. Ideas to adopt or avoid

**Adopt**
1. Protocol-first design: keep the xterm/VT core compatible, and document every extension with a versioned spec (`docs/protocol-extensions.rst`).
2. PTY I/O on its own thread, eager parsing, and rendering paced by Wayland frame callbacks.
3. A GPU abstraction with a glyph atlas and damage-based redraw (kitty's `GPUDriver` interface is a good model for keeping Rune's renderer backend-agnostic).
4. OSC 133 semantic shell integration from day one: prompt navigation, command marks, cwd/title, last-command pager.
5. Text session files plus state restore; they are cheap to implement and highly valued.
6. A JSON remote-control API over a Unix socket with per-window matching and an encrypted password mode.
7. Pluggable layouts with a stable interface (`kitty/layout/interface.py`).
8. Data-driven golden tests for the parser, screen and graphics, not just unit tests.
9. A command palette and fully keyboard-driven action registry.
10. Graphics protocol support with shared memory and unicode placeholders (and consider sixel for legacy compatibility as a differentiator).

**Avoid**
1. Reusing GPL code unless Cacharrito itself is GPL-3.0.
2. The C + CPython hybrid core: two runtimes, reference cycles, and Python startup are a permanent tax; Rust + Rune should stay one runtime.
3. Forking GLFW (or any windowing toolkit): kitty maintains hundreds of platform files across Wayland, X11 and Cocoa. Prefer winit/Smithay or Rune's own Wayland layer for a Linux-only target.
4. Monolithic modules: split the VT state machine, screen buffer and app model from the start.
5. Feature sprawl: 26 kittens, 243 config options, 148 actions and 46 remote commands are a huge test matrix. Grow from P0 parity.
6. In-process Python plugins: use out-of-process helpers or a sandboxed embedded language for Cacharrito extensions.
7. Depending on one maintainer or one upstream: Cacharrito owns its core.
8. macOS-specific baggage (Cocoa, Metal, display link, global shortcuts) on a Linux/Wayland-only product.
9. Ignoring sixel entirely: kitty can afford it; a replacement terminal may need it for legacy tools.

## 7. Sources

- Local checkout: `C:\Users\Usuario\AppData\Local\Temp\opencode\research\kitty` (commit `68a4564`, 2026-12-11).
- Primary files: `kitty/main.py`, `kitty/boss.py`, `kitty/tabs.py`, `kitty/window.py`, `kitty/child.py`, `kitty/child.c`, `kitty/child-monitor.c`, `kitty/screen.c`, `kitty/vt-parser.c`, `kitty/history.c`, `kitty/gpu.c`, `kitty/gpu.h`, `kitty/graphics.c`, `kitty/hyperlink.c`, `kitty/mouse.c`, `kitty/search_query_parser.py`, `kitty/shell_integration.py`, `kitty/session.py`, `kitty/remote_control.py`, `kitty/rc/`, `kitty/launcher/single-instance.c`, `kitty/layout/`, `kittens/runner.py`, `kitty_tests/`.
- Documentation: `docs/performance.rst`, `docs/graphics-protocol.rst`, `docs/keyboard-protocol.rst`, `docs/rc_protocol.rst`, `docs/shell-integration.rst`, `docs/sessions.rst`, `docs/clipboard.rst`, `docs/desktop-notifications.rst`, `docs/protocol-extensions.rst`, `docs/changelog.rst`.
- External verification was limited: GitHub's API was rate-limited and web search was unavailable; no independent benchmark was run because kitty does not run on the Windows host.
