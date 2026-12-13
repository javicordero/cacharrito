# 08 · Rust libraries for a terminal on Rune

**Scope:** terminal emulation, PTY, text, rendering, clipboard, config/i18n for Cacharrito
(target: Arch Linux + KDE Plasma + Wayland).
**Survey date:** 2026-12-11. Versions are the latest published on crates.io at that date.
**Host:** the dependency measurements were resolved for `x86_64-unknown-linux-gnu` (the
survey machine is Windows, the target is not).

## 1. What Rune already owns

Rune (github.com/anomalyco/rune) is not a neutral toolkit for this project: its workspace
already pins most of the stack a terminal would otherwise add.

| Area | Rune dependency | Consequence for Cacharrito |
|---|---|---|
| Window + event loop | `winit 0.30.13` (`wayland`, `wayland-dlopen`, `rwh_06`), `vendor/winit` | Rune owns the event loop and the Wayland connection. A crate with its own winit/calloop loop is a conflict. |
| GPU | `wgpu ~30.0.1` + `vendor/wgpu-hal` (`rune-gpu`, `rune-render`) | Never add a second wgpu. |
| Text | `parley 0.12`, `skrifa 0.44`, `fontique 0.12` (`rune-text`) | Shaping, layout and font discovery already exist. |
| Painting | `rune-paint`, `tiny-skia 0.12` (`std`, `simd`), vendored `tiny-skia-path` | 2D primitives are available. |
| i18n | `rune-i18n` on ICU4X 2.x | rust-i18n/fluent would be a parallel system. |
| Unicode | `unicode-segmentation 1.13` | Compatible with 1.14. |

Source: root `Cargo.toml` and `crates/rune*/Cargo.toml` of the Rune repository.

## 2. How the numbers were obtained

- **crates.io API**: version, license, release date, downloads.
- **Transitive deps** ("Deps" below): `cargo metadata --format-version 1
  --filter-platform x86_64-unknown-linux-gnu` in an isolated project per crate, default
  features; count = unique normal+build transitive crates, excluding the crate itself.
- **Last commit**: shallow `git clone` of each upstream repository (the GitHub API was
  rate-limited on the survey machine).
- Sources were unpacked from the published `.crate` files and inspected locally.

Counts are Linux-only and default-features-only; optional features (e.g. arboard's
`wayland-data-control`) are not included.

## 3. Terminal core and PTY

| Crate | Latest | License | Deps | Last commit | Role | Windowing risk | Verdict |
|---|---|---|---|---|---|---|---|
| **avt** | 0.21.0 (2026-11-17) | Apache-2.0 | 1 | 2026-11-17 | Virtual terminal: parser + primary/alternate screen + scrollback + observers (dirty rows, transcript, OSC 133). Explicitly excludes input and rendering. `no_std`+alloc. 307 inline tests. Used by asciinema CLI/player/agg. | **No** (only unicode-width) | **Recommended core** |
| **portable-pty** | 0.9.0 (2025-02-11) | MIT | 17 | 2026-12-10 (wezterm) | Cross-platform PTY: `openpty` on Unix, ConPTY on Windows; reader/writer/resize/child. Part of wezterm, 36.6M downloads. | **No** (nix, serial2, filedescriptor; no event loop) | **Recommended PTY** |
| **vt100** | 0.18.1 (2026-10-19) | MIT | 5 | 2026-10-19 | Parser + in-memory screen + scrollback, built on vte. Simple API (`Parser::process`, `screen()`). | **No** | Recommended if a simple screen is enough |
| **vte** | 0.15.0 (2025-02-02) | Apache-2.0 OR MIT | 2 | 2026-12-02 | ANSI parser state machine only (`Perform` trait); no screen. Used by alacritty_terminal and vt100. | **No** | Alternative (parser-only) |
| **alacritty_terminal** | 0.26.0 (2026-04-06) | Apache-2.0 | 33 | 2026-12-10 | Full terminal core (`Term`, `Grid`, selection, vi mode) **plus its own PTY event loop** (`src/event_loop.rs`, `polling`) and tty module. Extensive test suite. | **No window**, but brings its own event loop + PTY threads | Alternative: use `Term` only, not `EventLoop` |
| **termwiz** | 0.23.3 (2025-03-20) | MIT | 95 | 2026-12-10 (wezterm) | Escape parser, `Surface` model, input decoding, `Terminal` tty abstraction, widgets. README: "subject to fairly wild sweeping changes". | **No window**; owns a tty abstraction, no GUI | Alternative (heavy, unstable API) |
| **wezterm-term** | 0.1.0 (not on crates.io) | MIT | n/a (workspace) | 2026-12-10 | Full-featured core: images, hyperlinks, keyboard/mouse encoding, scrollback. | **No window**, but not publishable: git dependency + several unpublished `wezterm-*` crates | **Avoid** (integration cost) |
| **vterm-sys** (libvterm FFI) | 0.1.0 (2016) | MIT wrapper / MIT libvterm (not verified) | n/a | **2016-04-25** | Raw FFI to C libvterm; no maintained safe wrapper. | No window, but C dependency and dead upstream | **Avoid** |

Source paths: `avt-0.21.0/src/lib.rs`, `portable-pty-0.9.0/src/unix.rs`,
`alacritty_terminal-0.26.0/src/event_loop.rs`, `termwiz-0.23.3/src/terminal/mod.rs`,
`wezterm-src/term/Cargo.toml`, `wezterm-src/term/README.md`.

## 4. Text, fonts and Unicode

| Crate | Latest | License | Deps | Last commit | Role | Windowing risk | Verdict |
|---|---|---|---|---|---|---|---|
| **unicode-width** | 0.2.3 (2026-10-28) | MIT OR Apache-2.0 | 0 | 2026-10-27 | Display width of chars/strings (UAX #11). | **No** | **Recommended** |
| **unicode-segmentation** | 1.14.0 (2026-12-08) | MIT OR Apache-2.0 | 0 | 2026-12-08 | Grapheme/word/sentence boundaries (UAX #29). | **No** | **Recommended** (Rune already uses 1.13) |
| **swash** | 0.2.10 (2026-07-17) | Apache-2.0 OR MIT | 12 | 2026-11-13 | Font introspection, shaping and glyph rendering. | **No** | Alternative; redundant on Rune (rune-text) |
| **cosmic-text** | 0.19.0 (2026-04-22) | MIT OR Apache-2.0 | 42 | 2026-10-27 | Multi-line text layout (fontdb + harfrust + swash + skrifa). | **No** | Alternative; **duplicates** Rune's text stack |
| **fontdb** | 0.24.0 (2026-07-29) | MIT | 9 | 2026-07-29 | In-memory font database with CSS-like queries. | **No** | Alternative; Rune uses fontique |
| **rustybuzz** | 0.20.1 (2024-11-12) | MIT | 11 | 2026-07-26 | HarfBuzz shaping port. **Upstream deprecated in favour of HarfRust** (commit "Deprecate in preference to HarfRust"). | **No** | **Avoid** (superseded) |

Note: cosmic-text pulls its own `fontdb 0.23` while the latest fontdb is 0.24, so mixing
both in one binary duplicates the font database.

## 5. Graphics

| Crate | Latest | License | Deps | Last commit | Role | Windowing risk | Verdict |
|---|---|---|---|---|---|---|---|
| **tiny-skia** | 0.12.0 (2026-02-02) | BSD-3-Clause | 17 | 2026-08-20 | CPU 2D rasterizer (Skia subset). | **No** | **Recommended** for offscreen raster (same 0.12 line Rune pins) |
| **wgpu** | 31.0.1 (2026-12-05) | MIT OR Apache-2.0 | 72 | 2026-12-11 | GPU abstraction. Pulls `raw-window-handle` (types only) and `wayland-sys` (surface integration), no winit. | **No window/loop**, but **Rune pins ~30.0.1** | **Avoid adding directly**; use Rune's `rune-gpu`/`wgpu` |

## 6. Clipboard

| Crate | Latest | License | Deps | Last commit | Role | Windowing risk | Verdict |
|---|---|---|---|---|---|---|---|
| **arboard** | 3.7.0 (2026-10-15) | MIT OR Apache-2.0 | 45 | 2026-12-09 | Text/image clipboard. On Linux always links `x11rb`; Wayland only via `wayland-data-control` (`wl-clipboard-rs`). Default `image-data` pulls the whole `image` stack. | **No window**, but opens its own X11/Wayland connections | **Recommended with caveats** (`default-features = false`; test on pure Wayland) |
| **copypasta** | 0.10.2 (2025-04-25) | MIT / Apache-2.0 | 51 | 2025-05-09 | Clipboard, alacritty's. Default features on Linux pull `smithay-client-toolkit` + `calloop` + `x11-clipboard`. | **Yes**: brings a Wayland event loop (calloop) alongside winit | **Avoid** |

## 7. Config, i18n, errors, file watching

| Crate | Latest | License | Deps | Last commit | Role | Windowing risk | Verdict |
|---|---|---|---|---|---|---|---|
| **serde** | 1.0.230 (2026-12-08) | MIT OR Apache-2.0 | 1 | 2026-12-08 | Serialization framework. | **No** | **Recommended** |
| **toml** | 1.2.3 (TOML 1.1) (2026-11-25) | MIT OR Apache-2.0 | 9 | 2026-12-01 | TOML parser/writer. | **No** | **Recommended** |
| **anyhow** | 1.0.105 (2026-11-23) | MIT OR Apache-2.0 | 0 | 2026-12-05 | Application error type. | **No** | **Recommended** (app boundary) |
| **thiserror** | 2.0.21 (2026-09-23) | MIT OR Apache-2.0 | 5 | 2026-11-22 | Derive error enums for libraries. | **No** | **Recommended** (library errors) |
| **notify** | 9.0.0 (2026-11-21) | CC0-1.0 | 10 | 2026-12-09 | Filesystem watcher (inotify on Linux), runs on its own thread. | **No window**; uses `mio` poller internally | Recommended only if config hot-reload is wanted |
| **rust-i18n** | 4.2.4 (2026-09-29) | MIT | 67 | 2026-09-29 | Macro-based YAML/TOML/JSON catalogs. | **No** | Alternative; redundant on Rune (`rune-i18n`) |
| **fluent-bundle** | 0.16.0 (2025-05-22) | Apache-2.0 OR MIT | 24 | 2026-09-27 | Mozilla Fluent with plural rules. | **No** | Alternative; redundant on Rune |

## 8. Final matrix

### Recommended for Cacharrito

1. **avt 0.21** - emulation core. Only 1 transitive dep, `no_std`, tested, actively
   maintained, and it deliberately stops where Rune starts (input, rendering).
2. **portable-pty 0.9** - PTY/process spawning, no event loop.
3. **unicode-width 0.2.3** + **unicode-segmentation 1.14** - cell width and graphemes.
4. **serde 1.0.230** + **toml 1.2.3** - configuration.
5. **anyhow 1.0.105** (binary) + **thiserror 2.0.21** (libraries).
6. **tiny-skia 0.12** - only if the terminal grid is rasterized offscreen before upload;
   it is the same version line Rune already pins.
7. **arboard 3.7** with `default-features = false` - only if Rune does not expose
   clipboard through winit; verify on Wayland (its default Linux backend is X11 via
   `x11rb`; enable `wayland-data-control` if the compositor supports it).
8. **notify 9** - optional, for config hot-reload.

### Alternatives (valid, with trade-offs)

- **vt100 0.18** - simplest complete screen; less complete than avt.
- **vte 0.15** - parser only, if Cacharrito wants its own grid.
- **alacritty_terminal 0.26** - batteries included, but integrate `Term`/`Grid` only;
  its `EventLoop` owns PTY threads and would compete with Rune's loop.
- **termwiz 0.23** - input decoding and surface model; 95 deps and unstable API.
- **swash / cosmic-text / fontdb** - good general Rust libraries, but on Rune they
  duplicate `rune-text`; use Rune's text APIs instead.
- **rust-i18n / fluent-bundle** - if Cacharrito ever runs outside Rune; otherwise
  `rune-i18n`.
- **wgpu** - only through Rune's workspace version (`~30.0.1`), never as a second
  dependency.

### Discarded

- **copypasta 0.10** - drags smithay-client-toolkit + calloop (a second Wayland event
  loop) into a winit application.
- **wezterm-term** - not published on crates.io; requires a git dependency on the
  wezterm workspace and several unpublished crates.
- **vterm-sys / libvterm bindings** - last commit 2016, C library, no safe wrapper.
- **rustybuzz** - upstream is deprecated in favour of HarfRust.
- **wgpu 31 as a direct dependency** - conflicts with Rune's pinned `~30.0.1` and
  vendored `wgpu-hal`.
- **cosmic-text / swash / fontdb / rust-i18n / fluent-bundle on Rune** - not because
  they are bad crates, but because Rune already ships parley+skrifa+fontique and ICU4X.

## 9. Ranked integration risks with Rune

1. **copypasta** (HIGH): own Wayland event loop (calloop) + smithay client toolkit.
2. **wezterm-term** (HIGH): unpublished workspace crates.
3. **vterm-sys** (HIGH): dead upstream + C build dependency.
4. **wgpu direct** (HIGH): version/instance duplication with Rune's vendored stack.
5. **alacritty_terminal EventLoop** (MEDIUM): PTY threads and polling loop; use `Term` only.
6. **arboard** (MEDIUM): extra X11/Wayland clipboard connection outside winit.
7. **termwiz** (MEDIUM): 95 deps and an unstable API, though no windowing.
8. **cosmic-text / rust-i18n** (LOW technically, MEDIUM architecturally): duplicate
   Rune subsystems.
9. **avt / portable-pty / vt100 / unicode-* / serde / toml / anyhow / thiserror** (LOW):
   no windowing, no event loop, no GPU.

## 10. Evidence paths

All sources and measurements are under
`C:\Users\Usuario\AppData\Local\Temp\opencode\research\rust-libs\`:

- `<crate>-<version>/` - unpacked crates.io sources (Cargo.toml + src).
- `per-<crate>/meta.json` - cargo metadata used for dependency counts.
- `closures-excl-self.json` - computed transitive counts.
- `wezterm-src/` - sparse clone of wezterm (`term/`, `termwiz/`, `pty/`).
- `repos/` - shallow clones used for last-commit dates.
- `rune-Cargo.toml`, `rune-crates_*.toml` - Rune manifests downloaded from
  raw.githubusercontent.com.
