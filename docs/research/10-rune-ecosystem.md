# 10 · Rune ecosystem

Research for Cacharrito v1. Rune is Anomaly's native Rust GPU UI framework and the UI layer Cacharrito is
being built on. Both upstream repositories were cloned shallowly outside the Cacharrito repo and read at
source level.

| Ref | Version / commit | Date | License | Status |
|---|---|---|---|---|
| [anomalyco/rune](https://github.com/anomalyco/rune) | `0.0.1`, HEAD `e13b774` | 2026-12-12 | MIT (`LICENSE`) | Pre-release, active |
| [anomalyco/opencode-rune](https://github.com/anomalyco/opencode-rune) | HEAD `eb86c27`, pins Rune `3c6fb2a3f` | 2026-12-12 | MIT (`LICENSE`) | Dev-channel app, active |

Local paths: `C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-ecosystem\rune` and
`...\rune-ecosystem\opencode-rune`. The Cacharrito repo only contains research reports, so this file is
the only change.

## 1. What Rune provides

Rune is a Rust UI framework (`rune` crate) with its own GPU renderer, text pipeline, layout store,
analytic springs and native platform bridges:

- **Rendering:** wgpu on Windows/Linux/web/Android, native Metal on Apple; one instanced uber-quad
  pipeline, GPU outline text (`Windfoil`, `Slug`, `Lcd`), shadows, gradients, vector paths,
  backdrop blur and system materials.
- **Text and editing:** Parley/HarfRust/skrifa/fontique shaping, `TextEdit` (rich marks, blocks,
  multi-caret, undo, HTML clipboard), native IME bridges including Wayland `zwp_text_input_v3`,
  spellcheck.
- **Layout and state:** Taffy flex/grid/block, keyed retained `El` tree, queued `&mut S`
  handlers, `Tracked`/`Selector`/`Live<T>`, `virtual_rows`.
- **Platform integration:** winit windows, multi-window, overlays (Wayland layer-shell, X11,
  Win32, macOS NSPanel), tray, native menus, global shortcuts, file dialogs, notifications,
  clipboard and primary selection, drag and drop, single instance, credentials, launch-at-login.
- **Accessibility:** AccessKit to NSAccessibility, UI Automation, AT-SPI and a web DOM mirror.
- **Agent/headless tooling:** debug builds expose `--snap`, `--tree`, `--script`, `--trace`,
  `--video`, `--list-scenes`; `App::headless_runtime` drives tests without a display server.
- **Targets:** macOS, Windows, Linux, web, iOS, Android. Rust toolchain pinned by both repos to
  `1.99.1` (`rust-toolchain.toml`).

Rune is **pre-release**: `CHANGELOG.md` opens with "Rune has no releases yet; consumers pin `dev`
revs". There is no semver contract.

## 2. Version and dependency model

`opencode-rune\Cargo.toml` pins every Rune crate to the same revision,
`3c6fb2a3f0a5a0d528fc260517f177b041e9f9fa`: `rune`, `rune-core`, `rune-text`, `rune-kit`
(package `rune-kit-core`), `rune-mermaid`, `rune-theme-opencode`, `rune-fx`, `rune-i18n`,
`procwatch`, `rune-knobs`, `rune-mac`, `rune-notify`, `rune-perf-monitor`, `rune-register` and
`rune-psychoscript`. Its `Cargo.lock` records `rune 0.0.1`.

Because Cargo does not inherit `[patch.crates-io]` from a git dependency, the workspace also
patches Rune's forks at the same rev: `winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal` and
`naga` (AccessKit forks and `tiny-skia-path` are path dependencies inside the Rune checkout).
Rune's [`crates/rune/README.md`](https://github.com/anomalyco/rune/blob/dev/crates/rune/README.md)
documents this pin/patch procedure and a "From a mirror or without network" section (git URL
rewrite, mirror URL, or `cargo vendor`).

Rune is also staged on crates.io as `rune-ui 0.0.0-dev.N`; the supported path is still a git rev.
The `rune` library name is unrelated to the `rune` scripting-language crate.

## 3. How opencode-rune uses Rune

`opencode-rune` is OpenCode Desktop rewritten in Rust on Rune and is the reference real-world Rune
application.

**Workspace structure** (`opencode-rune/ARCHITECTURE.md`, "progressive disclosure"):

| Tier | Path | Role |
|---|---|---|
| 1 | `plugins/` | Built-in PsychoScript JS plugins (18 dirs), hot-reloaded without Rust compiles |
| 2 | `features/` | 29 decoupled Rust feature crates (`opencode-feature-*`), no cross-feature deps |
| 3 | `crates/` | 31 libraries: kernel, UI foundation, runtime, storage, search, i18n, `session-view`, `terminal`, plugin runtime/spec, embeddable views |
| 4 | `apps/` | `desktop` (native lib + bin), `web` (wasm32/WebGPU), `installer`, `browser-engine` (CEF sidecar) |

**Rune integration in Rust:** the app is a normal Cargo workspace depending on Rune crates. The
entry point builds an `AppSpec<App>` with `init`, `view`, `poll`, `on_key` and `setup`
(`apps/desktop/src/lib.rs:379`), then `rune::App::new(spec)` in `rune_app`
(`apps/desktop/src/lib.rs:408`). Views are plain functions returning `El`, composed with
`row()`/`col()`/`el()`/`text()`; shell chrome lives in `apps/desktop/src/shell/`, and per-feature
state is held in `opencode_kernel::StateSlots` rather than a growing `App` struct.

**Rune components actually used:** `rune` (with `accessibility`, `dbus`, `keys-overlay`,
`native-file-dialog`, `svg`, `tooling`, `x11`, `avif` features), `rune-kit` (markdown, mermaid,
math), `rune-theme-opencode`, `rune-fx`, `rune-i18n`, `rune-mermaid`, `rune-knobs`,
`rune-perf-monitor`, `rune-register`, `rune-psychoscript` and `procwatch`. The JS plugin layer
(`plugins/<id>/plugin.toml` + `init.js`) is itself powered by Rune's pure-Rust PsychoScript runtime,
so dialogs, panels and commands can ship without Rust rebuilds.

**Terminal integration (important for Cacharrito):** Rune has no terminal widget. `crates/terminal` in
opencode-rune wraps `libghostty-vt` v1.4.0 (MIT, commit `83fb95624b`) via a Zig `build.rs`, renders
cells/selection/scrollback/cursor in Rune, and streams PTY bytes over OpenCode's `/api/pty`
WebSocket. It is an OpenCode-server client, not a local PTY/terminal emulator, but its Ghostty-VT
integration and Rune cell rendering are a useful blueprint.

**Other native integration:** mimalloc global allocator, CEF/office sidecars, platform FFI behind
explicit unsafe allowlists, and a policy of no automated tests ("Application code is truth",
`AGENTS.md`) verified instead through headless renders and scripted input.

## 4. Ecosystem inventory (what really exists)

**Rune repository:**
- 40 example packages under [`examples/`](https://github.com/anomalyco/rune/tree/dev/examples),
  indexed in `examples/README.md`: `hello`, `todo`, `settings`, `playground`, `launcher`,
  `electron-port`, `overlay`, `drop-files`, `drag-out`, `rich-clipboard`, `live-values`,
  `video-player`, `web-hello`, `kit-gallery`, `psychoscript-panel`, labs and benchmarks.
- `rune-kit` component library: Button, IconButton, Link, Switch, SegmentedControl, Checkbox,
  Radio, Slider, RangeSlider, ColorPicker, Time/DateTime fields, TabStrip, TextInput/TextArea,
  Dialog, Popover, HoverCard, Select, Combobox, Menu/context menu, Tooltip, Toast, SplitView,
  Sidebar, Toolbar, Page, Tree/FileTree, Table, Markdown and Diff.
- Documentation: crate READMEs are the real docs (`crates/rune/README.md`,
  `crates/rune-kit/README.md`, `crates/rune-cli/README.md`), plus `ARCHITECTURE.md`, `PLAN.md`,
  `CHANGELOG.md`, `REACT.md`, `ELECTRON.md`, `WEB.md`, `ANDROID.md`, `IOS.md`.
- Web presence: docs site source in `site/` (served at `https://anoma.ly/team/rune`, Cloudflare
  Access protects `/team`) and the component gallery at `https://anoma.ly/rune/components/`
  (source in `www/`).
- `rune-cli`: `rune new <name>` scaffolds a pinned app (with `rune.toml`, live-patchable
  `src/view.rs`, a headless test), `rune dev`, `rune check`, `rune doctor`, pin verification.

**Applications:** `opencode-rune` is the only large Rune app found in these repositories. Its
releases are dev-channel only (`docs/releasing.md`: "There is no stable channel"; AppImage, DEB and
RPM for Linux x64/arm64, manual updates on Linux). The Rune examples are demos, not shipped apps.
No third-party Rune app was verified here: the web search tool was rate-limited (HTTP 429), so the
external ecosystem could not be surveyed beyond the cloned sources.

**No Rune runtime, package manager or distro package exists**: Rune is a library consumers compile
into their own binary.

## 5. Linux packaging and distribution

Nothing in the Rune repository packages an application. The reference implementation is
`opencode-rune/apps/desktop/scripts/package-linux.sh`, which builds all three formats from one
release binary:

- Install the ELF at `/usr/bin/<slug>`, hicolor icons (16–512 px), a `.desktop` entry with
  `StartupWMClass` and URL scheme handler, license/third-party notices, and an AppArmor profile for
  its browser sidecar.
- **AppImage:** pinned type2 runtime + squashfs (`mksquashfs`, zstd).
- **DEB/RPM:** normalized versions (`0.0.0-dev-484` → `0.0.0~dev.484`), rpm spec, optional strip and
  a glibc ceiling check.
- No snapshot/Flatpak. No Arch PKGBUILD exists in either repo; Cacharrito should ship its own
  `PKGBUILD` (AUR) plus the same .desktop/icon layout.

**Runtime requirements:** Rune `dlopen`s `libxkbcommon.so.0` and `libwayland-client.so.0` (no
link-time dependency). On Arch: `pacman -S libxkbcommon wayland`, plus a Vulkan driver
(`vulkan-radeon`, `vulkan-intel` or `mesa-vulkan-drivers`) or the CPU painter fallback. X11 builds
need X11/XCB libraries; `dbus` is needed for tray/Settings portal; a compositor is needed for blur
and layer-shell features.

**Build requirements** (from `opencode-rune-linux-build.yml`; some are for CEF/office, not Rune):
`clang cmake pkg-config nasm libfontconfig1-dev libxkbcommon-dev libwayland-dev libx11-dev
libxcb1-dev libdbus-1-dev libudev-dev libssl-dev rpm squashfs-tools`. Rune's own Linux tests install
`mesa-vulkan-drivers libvulkan1 libxkbcommon-dev libwayland-dev`. Zig is required only for the
Ghostty-VT terminal crate.

**Build cost:** the release profile uses fat LTO, one codegen unit and PGO; opencode-rune documents
25–60 minutes and ~10 GB RAM for one `rustc` (`docs/fast-builds.md`). Rust 1.99.1 is pinned.

## 6. Wayland notes

Rune is Wayland-native through winit plus its own Wayland host code
(`crates/rune/src/platform/wayland/`, with Sway end-to-end tests):

- Client-side decorations via `sctk-adwaita` (default features `wayland-csd-frame` and
  `wayland-csd-title`); `x11` is also enabled by default but can be disabled for Wayland-only
  builds (`default-features = false`), after which clipboard uses `wl-clipboard-rs` data-control.
- IME `zwp_text_input_v3`, clipboard and primary selection, drag-and-drop in/out, layer-shell
  overlays, presentation timestamps, touchpad pinch/rotation and phased scrolling momentum.
- Known limits: **global shortcuts return `Unsupported` on Wayland** (`App::shortcuts`; X11
  works); the tray is a StatusNotifierItem over D-Bus; window blur/system materials are
  compositor-dependent with a tint fallback; native message dialogs use `zenity`/`kdialog` on
  Linux. In-window key handling (what a terminal needs) is fully supported.
- KDE Plasma specifics: no Plasma-specific code was found; a Rune app is a normal Wayland client.
  Layer-shell overlays depend on compositor support.

## 7. What Cacharrito needs: ecosystem vs in-house

| Need | Rune ecosystem | Cacharrito |
|---|---|---|
| Window, GPU surface, layout, springs, text shaping | Rune `rune` | Use |
| Text input, IME, clipboard, selection, accessibility | Rune `rune`/`rune-edit`/`rune-kit` | Use |
| Menus, tray, notifications, file dialogs, single instance | Rune | Use |
| Settings/dialog/sidebar/tab UI | `rune-kit` + `rune-theme-opencode` | Use |
| Headless snapshots and scripted input for tests | Rune tooling | Use |
| Terminal cell grid, cursor, selection, scrollback rendering | none | **Build** on Rune text/canvas primitives |
| VT parser / escape-sequence state machine | none in Rune | **Build** or reuse `libghostty-vt` / `alacritty_terminal` / `wezterm-term` (see reports 01 and 04) |
| PTY spawn, resize, signals, process groups | none in Rune | **Build** (`openpty`/`fork`/`exec`, `TIOCSWINSZ`, `SIGWINCH`) or use `portable-pty` |
| Tabs, splits, sessions, detach/attach | none | **Build** (see report 07) |
| Config format, keybindings, profiles, themes | Rune has `prefs` only | **Build** a Cacharrito config layer |
| Shell integration, OSC 7/8/52/133 | none | **Build** |
| Linux packaging (PKGBUILD, .desktop, icons) | opencode-rune script as reference | **Build** Cacharrito packaging |

## 8. Risks

- **Maturity:** version `0.0.1`, no releases, explicitly pre-release. `CHANGELOG.md` tracks changes
  that "can move an app's output without a code change"; APIs change frequently (e.g. an
  `OverlayCapabilities` field addition broke exhaustive struct literals).
- **Breaking changes:** pin a rev and expect work when bumping. Every Rune crate and every
  `[patch.crates-io]` fork must move to the same rev; mismatched pins build two copies or skip
  patches.
- **Supply chain / build complexity:** git dependencies plus forks of winit, wgpu-hal, naga,
  parley, sctk-adwaita and AccessKit. Needs network (or vendor/mirror), a matching `Cargo.lock`,
  and long, memory-hungry builds.
- **Community and support:** Anomaly-driven; `README.md` states "We don't take pull requests"
  (issues only). Documentation is thin and partly behind Cloudflare Access. `opencode-rune` is the
  only large app and has no stable channel.
- **Wayland gaps:** global shortcuts unsupported; blur, layer-shell and tray behavior depend on
  the compositor and D-Bus.
- **Host mismatch:** development host is Windows while the target is Arch Linux + KDE Plasma +
  Wayland. Cross-compilation is not documented; build and test on Linux early.
- **License:** Rune and opencode-rune are MIT. Bundled third-party assets and forks carry their own
  licenses (`THIRD_PARTY_NOTICES.md`); `libghostty-vt` is MIT, CEF is BSD-3-Clause (only if the
  browser engine is reused).

## 9. Recommendation

1. **Use Rune for Cacharrito's UI shell** (windows, chrome, settings, dialogs, tabs) and `rune-kit`
   for standard controls; pin one Rune rev, commit `Cargo.lock`, and vendor/mirror dependencies for
   reproducible Arch builds.
2. **Keep the terminal core independent of Rune:** VT parser, screen model, PTY and scrollback as
   plain Rust crates with their own tests; Rune only renders and forwards input. This limits
   exposure to Rune churn and keeps headless testing possible.
3. **Prototype early on Arch/Wayland:** a PTY + a monospace cell grid rendered through Rune,
   verified with `--snap`/`--tree`, plus IME and clipboard checks under KDE Plasma.
4. **Reuse patterns, not unpublished crates:** copy the structure of `opencode-rune`'s
   `package-linux.sh` and `crates/terminal`'s Ghostty build, but treat `opencode-rune` as a
   reference application (no stable crates are published from it).
5. **Budget for upstream maintenance:** expect to re-pin Rune and its forks a few times per year
   and to fix compile breaks; wrap Rune behind a small Cacharrito UI module to keep that cost bounded.
