# 05 · foot and Konsole: native-Wayland minimalism vs KDE integration

Research for Cacharrito v1. Reference implementations: **foot** (C, MIT) and **Konsole** (C++/Qt, GPL).
Both were cloned shallowly outside the repo and read at source level.

| Ref | Version / commit | Date | License | Status |
|---|---|---|---|---|
| dnkl/foot | 1.28.0 (`meson.build:2`), `9666f1a` | 2026-12-04 | MIT (`LICENSE`) | Active |
| KDE/konsole | 27.03.70 (`CMakeLists.txt:4-7`), `9f2abbe` | 2026-12-09 | GPL-2.0-or-later (`COPYING`; headers `GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL`) | Active |

Local paths: `C:\Users\Usuario\AppData\Local\Temp\opencode\research\foot-konsole\foot` and
`...\konsole`. Sizes measured by line count: foot ≈ 44,400 lines of C in 96 `.c/.h` files;
Konsole ≈ 61,400 lines of C++ under `src/`.

## 1. foot

### 1.1 Architecture

- **One process, one event loop.** `fdm.c` is a thin `epoll` reactor (`epoll_create1`, `fdm.c:79`);
  Wayland FDs, the PTY master, signals, timers and the server socket are all dispatched from it.
  There is no GUI thread and no async runtime.
- **PTY**: `posix_openpt` (`terminal.c:1194`), `grantpt`/`ptsname` (`slave.c:218-221`), then
  `fork` + `setsid` + `dup2` + `execvp` (`spawn.c:29-82`).
- **Server/client mode**: `foot --server` owns all windows; `footclient` connects over an
  `AF_UNIX`/`SOCK_STREAM` socket (`server.c:498,595,616,623`) and waits for the exit code.
  `client-protocol.h` defines `struct client_data` (cwd, argv, env, `-o` overrides, activation token).
  The README itself warns that all windows multiplex in one thread, so a busy window can starve the
  others, and a server crash kills every window. Socket activation is supported
  (`foot-server.socket`, `foot-server.service.in`).
- **Rendering is CPU-side**: `wl_shm` buffers + pixman (`render.c`), with damage tracking via
  `wl_surface_damage_buffer` and a buffer chain sized `1 + render_worker_count`
  (`terminal.c:1367`). Cell rendering is parallelised across worker threads
  (`initialize_render_workers`, `terminal.c:707`); the default is one per online CPU
  (`sysconf(_SC_NPROCESSORS_ONLN)`, `config.c:3627`), configurable with `workers` (`config.c:1140`).
- `wp_presentation` feedback is consumed to log commit→present latency statistics
  (`render.c:49-222`), which is a useful self-measurement hook.

### 1.2 Wayland protocols (the concrete lesson)

`wayland.c` binds (`registry_global` around lines 1275-1640):

- **Required**: `wl_compositor`, `wl_subcompositor`, `wl_shm`, `xdg_wm_base`, `wl_seat`,
  `wl_output`, `wl_data_device_manager`. Without them foot refuses to start (`wayland.c:1840-1890`).
- **Optional, gracefully degraded**: `zxdg_decoration_manager_v1`, `zwp_primary_selection_device_manager_v1`,
  `wp_presentation` (only fatal with `--presentation-timings`), `xdg_activation_v1`,
  `wp_viewporter` + `wp_fractional_scale_manager_v1`, `wp_cursor_shape_manager_v1`,
  `wp_single_pixel_buffer_manager_v1`, `xdg_toplevel_icon_manager_v1`, `xdg_system_bell_v1`,
  `wp_color_manager_v1`, `wl_fixes`, `xdg_toplevel_tag_manager_v1`,
  `ext_background_effect_manager_v1`, `zwp_text_input_manager_v3`.
  Missing features produce `LOG_WARN`, not failure (e.g. no IME when text-input-v3 is absent).

### 1.3 Decorations, scaling, clipboard, notifications

- **Decorations**: foot negotiates `zxdg_toplevel_decoration_v1` and logs `using CSD decorations`
  or `using SSD decorations` (`wayland.c:1193-1218`). When the compositor asks for CSD, foot draws
  its own titlebar/buttons into `wl_surface` subsurfaces (`csd_instantiate`, `wayland.c:70`;
  config in `foot.ini` `[csd]`).
- **Scaling**: listens to `wp_fractional_scale_v1.preferred_scale` and sets
  `wp_viewport_set_destination` (`wayland.c:2038-2091`), plus `wl_surface.preferred_buffer_scale`
  when available (`wayland.c:828-856`). `dpi-aware` selects font sizing by compositor scale or by
  monitor DPI (README “DPI and font size”).
- **Clipboard**: `wl_data_device` plus `zwp_primary_selection` (`selection.c`). OSC 52 is gated by
  `[security] osc52` (disabled/copy/paste/enabled, `config.h:295-299`) and ignored while the window
  is unfocused (`osc.c:63` for writes, `osc.c:200` for reads). Offered MIME types are listed in
  `selection.c:33-41` (`text/plain`, `text/plain;charset=utf-8`, `text/uri-list`, X11 aliases).
- **Notifications**: OSC 9 and OSC 777 spawn a configurable command; the default is `notify-send`
  (`config.c:3688`, `notify.c`). `[desktop-notifications]` has `command`, `command-action-argument`,
  `close` and `inhibit-when-focused`.
- **Other features** (source files): sixel (`sixel.c`), scrollback search (`search.c`), keyboard URL
  mode (`url-mode.c`), kitty keyboard protocol (`input.c`), synchronized updates, OSC 8 hyperlinks,
  IME, touch, multi-seat. There are **no tabs or splits**: foot is a single-window app and relies on
  the server mode for multiple windows.

### 1.4 Configuration and project stance

- INI file `~/.config/foot/foot.ini`, sections `[main]`, `[environment]`, `[security]`, `[bell]`,
  `[desktop-notifications]`, `[scrollback]`, `[url]`, `[cursor]`, `[mouse]`, `[touch]`,
  `[colors-dark]`/`[colors-light]`, `[csd]`, `[key-bindings]` and friends (`foot.ini`,
  `doc/foot.ini.5.scd`). No GUI settings.
- The README contains a **“No AI / LLM policy”**: generative-AI contributions (including issue
  comments) are forbidden upstream. Relevant if Cacharrito ever wants to upstream foot-derived code.

## 2. Konsole

### 2.1 Architecture and UI model

Qt6 Widgets + KF6 application. Key classes:

- `MainWindow` + `ViewManager` (`src/ViewManager.h`) own tabs; `TabbedViewContainer` is the tab bar
  and `ViewSplitter` (`src/widgets/ViewSplitter.h`, a `QSplitter`) the recursive pane tree.
  `ViewManager::createView` creates a terminal display per `Session`.
- `SessionController` (`src/session/SessionController.h`, a `KXMLGUIClient`) binds menu actions to
  one session/view pair; `Session` (`src/session/Session.h`) owns the `Pty` (`KPtyDevice`/QProcess,
  `Session.cpp:44,178`) and the emulation.
- `Emulation` / `Vt102Emulation` (`src/Emulation.h`, `src/Vt102Emulation.cpp`) parse VT sequences into
  `Screen`; `ScreenWindow` exposes a viewport; `TerminalDisplay` (`QWidget`,
  `src/terminalDisplay/TerminalDisplay.h:84`) keeps a `Character* _image` and diffs lines before
  painting (`TerminalDisplay.cpp:544-628`); `TerminalPainter` draws with `QPainter::drawText`
  (`TerminalPainter.cpp:445`). There is no GPU renderer.
- Emulation supports sixel (`Vt102Emulation.cpp:477,691-708`), kitty keyboard
  (`:41-42,153`), OSC 52 through `QClipboard` (`:1286-1316`), bracketed paste (`:2342`).

### 2.2 Profiles, color schemes, settings

- `Profile` (`src/profile/Profile.h`) is a key/value property bag with inheritance via
  `setProperty`/`property`; `ProfileManager` loads profiles and a built-in default.
  User profiles are written to `QStandardPaths::GenericDataLocation + "/konsole/<name>.profile"`
  (`ProfileWriter.cpp:34-36`), typically `~/.local/share/konsole/`.
- `ColorScheme` (`src/colorscheme/ColorScheme.h`) maps 16+ colors by index; 13 `.colorscheme`
  files ship in `data/color-schemes/` (Breeze, Solarized, Campbell, …).
- App settings live in `~/.config/konsolerc` (KConfig); keyboard layouts in
  `data/keyboard-layouts/*.keytab`; pane layouts in `data/layouts/*.json`.

### 2.3 D-Bus, KDE/Plasma integration

- Every window exports `org.kde.konsole.Window` (`ViewManager.h:57`) at `/Windows/N`, with
  `Q_SCRIPTABLE` methods such as `newSession`, `profileList`, `setCurrentSession`, `createSplit`,
  `resizeSplits`, `viewHierarchy`.
- Every session exports `org.kde.konsole.Session` (`Session.h:67`) at `/Sessions/N`
  (`Session.cpp:123`): `sendText`, `runCommand`, `getText`, `setTitle`, `processId`,
  `foregroundProcessId`, monitoring controls, badge controls, etc. The service is
  `org.kde.konsole-<pid>`; the shell receives `KONSOLE_DBUS_SERVICE`, `KONSOLE_DBUS_SESSION`
  and `KONSOLE_DBUS_ACTIVATION_COOKIE` (`Session.cpp:612-618`).
- **KPart**: `Part` extends `KParts::ReadOnlyPart` and implements `TerminalInterface`
  (`src/Part.h:34`). `konsolepart.json` advertises `KParts/ReadOnlyPart`, `Browser/View`,
  `inode/directory` and `TerminalEmulator`, which is how Kate/KDevelop embed a terminal.
- **Notifications**: `KNotification` for bell/activity/silence/finished
  (`Session.cpp:814,1155,2351`), configured by `desktop/konsole.notifyrc`.
- **Other hooks**: `KBookmarkHandler`, KIO, the `SSHManager` and `QuickCommands` plugins
  (`src/plugins/`), and the Konqueror “Run In Konsole” service (`desktop/konsolerun.desktop`).
- **Wayland**: Konsole contains essentially no Wayland code. `WindowSystemInfo` only has X11
  branches (`KWindowSystem`/`KX11Extras`); on Wayland everything goes through Qt's Wayland
  platform plugin, which handles scaling, decorations and clipboard.

## 3. Performance: measured vs claimed

- foot's README claims “Fast”; the only measured data in the repo is `doc/benchmark.md`
  (vtebench, 2022-05-12, foot 1.12.1). On the i9-9900 run: dense cells 45.46 ms (Alacritty 0.10.1:
  97.45 ms), light cells 4.40 ms (12.84 ms), unicode 10.92 ms (15.94 ms), but scrolling
  116.35 ms vs Alacritty 121.69 ms, i.e. foot was *not* faster at scrolling in that run. These are
  old measurements of an old version and should not be extrapolated to 1.28.
- Konsole ships no performance benchmark; nothing in this study measures its throughput. Both
  terminals are CPU rasterisers (SHM+pixman vs QPainter), so the difference is implementation
  quality and update strategy, not GPU acceleration.
- UX comparison from source: Konsole offers tabs, splits, profiles, color schemes, searchable tab
  list, SSH manager, quick commands, badges and a full D-Bus API; foot offers a minimal,
  keyboard-driven UX (URL jump labels, scrollback search, server mode) with no tabs.

## 4. Lessons for a Wayland terminal on KDE Plasma

1. **Protocol checklist.** Hard-require only `wl_compositor`, `wl_subcompositor`, `wl_shm`,
   `xdg_wm_base`, `wl_seat`, `wl_output`, `wl_data_device_manager`. Soft-bind and degrade for
   `xdg-decoration`, `fractional-scale` + `viewporter`, `cursor-shape`, `primary-selection`,
   `xdg-activation`, `presentation-time`, `text-input-v3`, `toplevel-icon`, `system-bell`.
2. **Decorations.** On Plasma/KWin prefer server-side decorations (`zxdg_toplevel_decoration_v1`
   mode `SERVER_SIDE`) so the theme is consistent; keep a CSD fallback (subsurface titlebar) for
   compositors that request it, as foot does.
3. **Scaling.** Handle `wp_fractional_scale_v1` + `wp_viewport_set_destination` and
   `wl_surface.preferred_buffer_scale`; decide explicitly whether font size follows compositor
   scale or monitor DPI (foot's `dpi-aware`).
4. **Clipboard.** Implement `wl_data_device` and primary selection; gate OSC 52 by policy and
   window focus; advertise `text/plain;charset=utf-8` and `text/uri-list`.
5. **Notifications.** Map OSC 9/777 to a pluggable notifier: `notify-send` in the generic case,
   `KNotification` on Plasma; honour focus and an inhibit option.
6. **Desktop integration is a feature, not a detail.** Konsole's D-Bus surface
   (`org.kde.konsole.Window`/`.Session`), environment variables, activation cookies and KPart are
   what make it feel native in KDE. A terminal that can be scripted and embedded wins.
7. **Event loop.** A single epoll-ish loop for Wayland + PTY plus a worker pool for cell rasterisation
   (foot) is simple and predictable. Avoid foot's server-mode multiplexing trap (one busy window
   blocking others) if multiple windows share a process.
8. **UX scope.** Tabs/splits, profiles, color schemes and search are expected in a KDE terminal;
   foot shows the value of a minimal keyboard-driven core (URL mode, scrollback search, shell
   integration via OSC 7/133) that can sit underneath a richer shell UI.

## 5. Risks

- **Licensing**: Konsole is GPL; copying its code into a non-GPL Cacharrito is not possible. foot is MIT
  but has a no-AI upstream contribution policy.
- **Rendering cost**: both references are CPU rasterisers; 4K/HiDPI at high refresh will need damage
  tracking and possibly a GPU path (neither provides one).
- **Server mode**: foot's shared-thread multiplexing is a latency risk; Konsole avoids it by
  one QProcess per session.
- **Integration gaps**: text-input-v3 (IME) availability varies by compositor; CSD quality is
  better left to KWin's SSD; fractional scaling requires the viewporter pair or fonts blur.
- **Scope creep**: Konsole's 61k-line C++ codebase is a warning about how much surface area
  profiles, plugins, D-Bus and KPart add.

## 6. Recommendation

Use foot as the reference for the **Wayland surface and rendering core** (minimal required
protocols, graceful optional bindings, SHM + damage tracking, render workers, presentation-time
instrumentation) and Konsole as the reference for the **KDE integration surface** (D-Bus control
API, profiles/color schemes on disk, tabs/splits, notifications, optional KPart). For Cacharrito:
keep the VT/PTY loop single-threaded, rasterise off-thread, negotiate SSD first, implement
fractional scaling with viewporter, gate OSC 52, and expose a D-Bus control interface early. Do not
port Konsole code unless the project is GPL-compatible.
