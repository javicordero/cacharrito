# ADR-03 · Rune UI and terminal rendering

- **Status:** accepted for v1 · **Date:** 2026-12-11 · **Project:** Cacharrito #002
- **Scope:** Rune app structure, terminal grid rendering, damage flow, input, clipboard, PTY→UI pipeline, resize/scaling, i18n/themes, Rust/Rune boundary.
- **Evidence:** `docs/research/09-rune-core.md`, `10-rune-ecosystem.md`, `11-performance.md`, `12-ux-config-design.md`, `14-desktop-integration.md`, `16-rune-build-spike.md` (Rune `0.0.1`, pinned revision `037b027`).

## Implementation status (2026-12-11)

| Decision | Status |
|---|---|
| D1 one `App`/`AppSpec` window | **Implemented** |
| D2 tabs/splits | Tabs **implemented** with Rune primitives (`ui/tabs.rs`, no `rune-kit` dependency); splits pending (M7) |
| D3 Path A terminal surface | **Implemented** (`ui/terminal.rs`: `rich` rows + `Shape` backgrounds) |
| D4 row damage + overlays | Row damage **implemented**; retained overlays for selection/preedit are pending |
| D5 stick-to-bottom scroll | Core scroll model implemented; UI scroll input pending |
| D6 core-owned selection | Core selection implemented; UI paint/copy pending |
| D7 keys through `on_key` + encoder | Keyboard **implemented** (`ui/keys.rs`, `session/encoder.rs`); mouse/paste/focus mapping pending |
| D8 IME | Pending |
| D9 clipboard/primary via `Tx` | Pending |
| D10 PTY thread + bounded output + UI-thread parse | **Implemented** (bounded buffer + `Waker`) |
| D11 metrics, resize, reflow | Metrics/resize **implemented**; `Term::resize` reflows (no "no reflow" limitation) |
| D12 fonts | Preferred family is JetBrains Mono with platform-mono fallback; the font is not bundled |
| D13 i18n/themes | Themes **implemented**; i18n is a Cacharrito `Messages` facade (no `rune-i18n`) |
| D14 crate boundary | **Implemented** as three crates: `cacharrito-core`, `cacharrito-config`, `cacharrito` |

## Context

Cacharrito is a native Rust terminal on Rune. Rune owns the window, GPU surface, layout, text shaping and glyph atlas, input, IME, clipboard/primary selection, accessibility and Wayland integration; it has no PTY, VT parser or screen model (`09-rune-core.md` §14). Frames are single-threaded on the UI thread (`input → poll → view → layout → paint → GPU`), so **commit (view + layout + shaping), not the GPU, is the budget**. Partial damage is real but bounded: `MAX_RECTS = 8`, whole-frame above 60 % of the window, and shader layers always force whole frames.

## Decisions

| ID | Decision | Rejected alternative |
|---|---|---|
| D1 | One `App` + one `AppSpec<AppState>` window in v1; `WindowSpec` reserved for detachable tabs/multi-window; Settings is an in-window page. | Multi-window from day one (per-window state pairs complicate shared PTY ownership). |
| D2 | Tabs/splits from `rune-kit` (`TabStrip`, `TabItem`, `SplitPane`) wrapped by the `cacharrito` UI; own components only for the terminal surface and overlays. | Hand-written tab strip/splitter in v1. **Update 2026-12-18:** the 32 px tab bar is implemented with Rune primitives in `ui/tabs.rs` (no `rune-kit` dependency, `Cargo.lock` unchanged); splits remain pending. |
| D3 | v1 grid = **Path A**: Rune text rows (`rich`) + `Shape` cell backgrounds; a `TerminalSurface` trait hides the renderer. | Path B (`Pixels` + `update_rects`) now; Path C (`ElementShader`/`Compositor`) in v1. |
| D4 | Damage crosses the boundary as row ranges with column bounds + a full flag; the UI bumps per-row generations; cursor/selection/preedit are separate overlays in a retained layer. | Per-cell rectangles; whole-grid rebuild per byte. |
| D5 | `stick_bottom` while at the bottom, disabled when the user scrolls up; scrollback from the core ring buffer. | Custom scroll state; always-sticky. |
| D6 | Selection is owned by the terminal core (cell/word/line/block); `positioned_text` publishes it for accessibility. | Rune's text selection as the source of truth. |
| D7 | All terminal keys enter through `AppSpec::on_key` (`KeyEvent`); encoding lives in `cacharrito-core`'s `InputEncoder` (legacy xterm first, Kitty keyboard protocol when the app enables it). | Widget-level `on_key` per cell; platform-specific shortcuts. |
| D8 | IME via `WindowEvent::Ime`; preedit is rendered only, `Commit` is the only thing written to the PTY; grid sets `ime_cursor()` + `ImePurpose::Terminal`. | Sending preedit to the shell; IME only through text fields. |
| D9 | Clipboard/primary through `Tx` (`copy`, `read_clipboard`, `read_primary_selection`, `offer_primary_selection`); OSC 52 writes gated by config, reads denied. | Direct OS clipboard calls on the UI thread. |
| D10 | PTY I/O on a background thread → bounded channel → parse on the UI thread in `poll` with a byte/time budget (256 KiB / 2 ms), coalesced per frame. | Parse everything per wake; unbounded buffering. |
| D11 | Cell metrics from Rune text advances ('M' and ' ' must agree) and the style's line height; PTY resize coalesced to once per frame with `TIOCSWINSZ` + `SIGWINCH`; `Term::resize` reflows the primary grid. | Logical-pixel metrics; disabling reflow. |
| D12 | Prefer JetBrains Mono (not bundled); primary family `Family::Named("JetBrains Mono")`, `Family::Mono` as the configured slot, `SystemMono` as fallback; ligatures off. | Rely on system monospace; ligatures on by default. |
| D13 | i18n through Cacharrito's `Messages` facade with en + es catalogs (`rune-i18n` is not used); themes are Cacharrito TOML mapped onto Rune tokens and the ANSI palette. | Fluent/`.ftl`; JSON-only themes. |
| D14 | `cacharrito-core` (VT, PTY, sessions, input encoding) and `cacharrito-config` never depend on Rune; only the `cacharrito` binary crate does. | Terminal core inside the Rune app crate. |

## App structure

The `cacharrito` crate builds `AppSpec<Cacharrito>` (`init`, `view`, `poll`, `setup`, `on_key`, `scenes`) in `ui/app.rs`; state (PTY sessions/tabs, screen, config, row buffer, cursor) lives in `Cacharrito`, the 32 px tab bar is drawn with Rune primitives in `ui/tabs.rs`, and `cli.rs` parses `--working-directory` from `rune::extra_args()`. `poll` drains PTY bytes when woken, resizes every tab when the requested grid changes, and applies at most one pending PTY resize per frame; `setup` opens the first tab, attaches the publishing emulator and starts the wake bridge. The terminal pane paints rows through `TerminalSurface` and keeps the cursor in its own memoized element; `ui/scenes.rs` defines deterministic captures. Settings (M9) is not implemented.

## Terminal grid rendering (D3)

| Path | Mechanism | Partial damage | Main cost / risk |
|---|---|---|---|
| **A. Rune rows** | `rich` per row + run-merged `Shape` backgrounds | Yes, glyph-level | Row reshape on change; spans cannot live-update; cell fidelity depends on Rune mono quantization |
| **B. Pixels** | Own raster into `Pixels`, `update_rects`, `positioned_text` overlay | Yes, dirty atlas rects | Own shaping/raster/atlas/fallback/emoji; full-window RGBA; CPU per damaged rect |
| **C. Shader/Compositor** | `El::shader(ElementShader)` or `Compositor` | Shader: **no**; compositor: opt-in | Two renderers to maintain; shader redraws the window every frame |

**Decision:** A for v1, behind `TerminalSurface`. A uses Rune's shaper, glyph atlas, mono cell quantization (EAW wide = 2 cells) and a11y, and keeps glyph-level damage; a 200×60 grid is only 60 text nodes and the text cache reshapes only changed rows. B is pre-approved as the successor if a gate below fails; C is out of scope for v1.

**Gates to switch to B** (first on the WSL dev host, then confirmed on Arch):

1. 200×60 full repaint commit p95 > 6 ms, or steady-state frame p95 > 16 ms at 60 Hz.
2. Key-to-present latency p95 > 16 ms (instrumented CSV, `11-performance.md` §4.5).
3. Cell misalignment or background/glyph seams at 100/125/150 % in the font matrix (JetBrains Mono + fallback), beyond fixable rounding.
4. `cat` of 200 MB base64 < 25 MB/s parse+render (rendering coalesced).
5. Shaping > 50 % of frame time during scrollback scroll in `perf`.

## Damage flow, scroll and selection

- Core contract (**implemented**): `Emulator::take_damage() -> FrameDamage { full, rows: RowDamage { row, left, right }, cursor, selection, links }`. Full damage on resize, alt-screen switch, reflow or theme change.
- UI mapping (**implemented**): row key `(row, generation)` in `ViewBuffer`; a damaged row bumps its generation and the Rune memo keyed by it rebuilds only that row. `virtual_rows_append_only`, `virtual_rows_version` and retained overlay layers are **design only**, not implemented.
- Cursor blink is a separate memoized element today; selection and IME preedit overlays are pending.
- Telemetry (**pending**): `Tx::read_frame_damage` in `poll` logs `PresentedDamage::{Rects, Whole(reason)}`; typing must stay ≤ 8 rects and < 5 % of the window, otherwise row granularity is wrong.
- Scroll: the core `ScrollPosition`/`ScrollCommand` model is implemented; `stick_bottom` and scroll input in the UI are pending.
- Selection: core owns anchor/focus, word/line/block modes and soft-wrap mapping (**implemented**); UI painting/copy and the `positioned_text` AccessKit path are pending.

## Input

- `RawKeyEvent` supplies physical/logical keys, `key_without_modifiers`, `location`, `pressed`/`repeat`, `text`, `mods` and `consumed_mods`; `ui/keys.rs` maps it to Cacharrito's `KeyInput` and `cacharrito-core`'s `InputEncoder` produces the bytes.
- Default encoding: legacy xterm (Ctrl-letter, Alt = ESC prefix, function/nav sequences). Kitty keyboard protocol (CSI-u progressive flags) is enabled per application via `CSI > u`; `key_without_modifiers` provides base-layout keys, `location` disambiguates numpad and left/right modifiers, releases are sent only when the protocol asks. `modifyOtherKeys` is a later flag.
- IME: `Preedit` renders at the cursor cell and is never forwarded; `Commit` goes to the PTY; `Select` re-opens conversion; the grid element carries `ime_cursor()` and `ime_purpose(ImePurpose::Terminal)`.
- Mouse: the core encoder handles X10, UTF-8, SGR, urxvt and pixel reports; mapping `PointerMoved`/`PointerButton`/`Wheel` from Rune is **pending**. Without mouse mode they will select/scroll.
- Focus: `Focused(bool)` emits CSI I/O only when mode 1004 is on. Bracketed paste wraps in `ESC[200~`/`ESC[201~` when mode 2004 is on.

## Clipboard and primary selection

**Design only** (the UI does not wire clipboard input yet). Use `Tx::copy`, `copy_then`, `read_clipboard`, `read_primary_selection`, `offer_primary_selection` so the UI thread never blocks. PRIMARY is offered on selection (config) and pasted on middle click; bracketed paste is respected; pasted text strips control bytes except newline/tab. OSC 52 writes are opt-in and reads denied by the router's default policy; OSC 9/777 notifications are not implemented. Serving a clipboard data source keeps it alive and streams large payloads from a worker (`14-desktop-integration.md` §1.1).

## PTY → UI pipeline (D10)

- `cacharrito-core::pty` spawns the shell through `portable-pty`, with a reader thread, a writer thread and an exit watcher that reaps the child; it exposes `resize`, `write`, `drain_output`, `try_exit` and `terminate` (no signal API).
- The reader thread does blocking reads into a **bounded** output buffer (8 MiB default, backpressure); the `Waker` from `AppSpec::setup` requests a frame.
- `poll` drains at most 256 KiB or 2 ms per frame, feeds the VT parser and returns `true` if the screen changed; several reads coalesce into one commit. Input is drained before output.
- Synchronized updates (DEC 2026) defer presentation while the application is mid-update; the frame budget always yields to the next input event.
- If parse p95 > 2 ms, the parser moves to a worker with a snapshot + damage channel (documented fallback, not v1).

## Resize, fractional scaling and fonts (D11, D12)

- `cell_w` = `rune::text::advance` of 'M' and ' ' (they must agree for a monospaced face); `cell_h` = the style's line height (`line_px`); recompute on font family/size/scale change.
- `cols = floor((width − 2·pad) / cell_w)`, `rows` likewise (minimum 1×1). Metrics are computed in physical pixels and snapped; background rects and cursor are pixel-snapped to avoid seams at 125/150 % (`Cx::env().scale`).
- Resize is coalesced to once per frame, then `TIOCSWINSZ` + `SIGWINCH`; the core resizes with `Term::resize` (which reflows the primary grid), marks full damage and clamps the cursor.
- Fonts: JetBrains Mono is the preferred family, not bundled; `Family::Named(...)` is used when installed. `Family::Mono` is the app's configured mono slot (`AppSpec::families`) and `Family::SystemMono` the platform UI mono (fontconfig `monospace` on Linux), used as fallback. Fallbacks cover CJK/emoji/box drawing; `features("'liga' 0, 'calt' 0, 'kern' 0")`; line height 1.25; evaluate `App::font_smoothing` at each scale.

## i18n and themes (D13)

The i18n runtime is Cacharrito's own `Messages` facade with embedded `en`/`es` catalogs (no `rune-i18n` dependency); translate chrome only (menus, tabs, settings, errors), never terminal output. Themes are one Cacharrito TOML (Alacritty-compatible `[colors.*]` + `[ui]`): the ANSI table becomes terminal `Color`s and `[ui]` maps onto Cacharrito's `Appearance` tokens (no `rune-kit` dependency). `theme = "auto"` follows `Cx::env().system_dark`/the XDG portal; hot reload applies atomically, keeps the last known good config and updates fonts via `Tx::set_font_families`/`add_font`.

## Rust/Rune boundary (D14)

| Side | Owns |
|---|---|
| **Cacharrito (native, Rune-free)** | VT parser and screen model, scrollback ring, selection, damage model, PTY/process control, key/mouse/paste encoding, config/themes/keybindings, session model (tabs/panes), terminfo, packaging |
| **Rune** | Window and GPU surface, layout, text shaping/rasterization/atlas, glyph-level partial damage, input events, IME (`zwp_text_input_v3`), clipboard/primary, accessibility, `task`/`Waker`, Wayland integration |
| **`cacharrito` (UI modules)** | Views and widgets, theme/i18n mapping, config application, PTY channel wiring, telemetry |

No scripting/plugin layer in v1 (`rune-psychoscript` is not used); no second Wayland connection; no custom GPU renderer unless Path C is ever approved.

## Alternatives considered

| Alternative | Why not |
|---|---|
| Path B from day one | Duplicates shaping/raster/atlas/fallback before measuring A; kept as gated successor. |
| Path C (`El::shader`) | Shader layers force whole-frame damage; a full-window terminal shader redraws everything each frame. |
| `Compositor` cell pass | Viable later, but a second renderer and its own partial-frame logic in v1. |
| Parse on a worker in v1 | Snapshot/locking complexity; UI-thread parse with a budget is simpler and measurable. |
| Multi-window in v1 | Per-window `AppSpec` state pairs; shared PTY/session ownership is not stable yet. |
| Scripting layer (PsychoScript) | No product need in v1; adds churn and attack surface. |

## Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Rune is 0.0.1 pre-release | API churn breaks builds | Pin one rev + forks, commit `Cargo.lock`, isolate Rune inside the `cacharrito` UI crate |
| Commit/shaping cost | Dropped frames, typing lag | Row-level memo, damage gates, switch to B |
| 8-rect damage cap | Whole-frame fallbacks | Overlays in retained layer, measure `PresentedDamage` |
| Glyph atlas churn | Whole frames on new CJK/emoji | Preload ASCII, measure `whole_reasons` |
| Spans cannot live-update | Row rebuild per change | One row element per line; cursor overlay separate |
| `virtual_rows` remount | Scroll jank in long scrollback | `append_only`, tune overscan, fixed row height |
| PTY parse on UI thread | Input starvation under `cat` | Byte/time budget, input priority, worker fallback |
| Fractional scaling rounding | Seams, misplaced cursor/IME at 125–175 % | Physical-pixel snapping, test matrix |
| Wayland protocol gaps in Rune | Missing IME/primary/decorations | Audit early on Arch; fix in the Rune layer, never a second connection |
| IME preedit leak | Garbage in the shell | Core API accepts only `Commit`; unit test with a fake IME |
| Clipboard source lifetime | Frozen UI / lost copy | Async serving, keep the source alive |
| Selection across soft wraps | Wrong copy | Core owns selection mapping |

## Acceptance criteria

Only the deterministic scene captures and the unit tests exist today; the performance, IME, clipboard and Wayland criteria below are pending. Measurable on the WSL dev host (headless `Runtime` + `--snap`, `RUNE_FRAME_LOG`, `Tx::read_frame_damage`):

1. 200×60 grid snapshot with 256 colours, wide/combining glyphs, emoji fallback, cursor, selection, underline and reverse video.
2. Full repaint commit p95 ≤ 6 ms; a 3-row output frame p95 ≤ 2 ms.
3. Typing 1 000 keys: key-to-present p95 ≤ 16 ms; presented damage ≤ 8 rects and < 5 % of the window.
4. 10 MB PTY payload parsed without loss; per-frame budget respected; no input event is delayed > 16 ms.
5. Resize at 100/125/150 %: integer cell grid, cursor on the right cell, no seams in the snapshot.
6. IME preedit never reaches the PTY; OSC 52 read denied, write gated; PRIMARY round-trip.
7. Config hot reload keeps the last known good file on parse errors.

Pending on Arch Linux + KDE Plasma + Wayland (cannot be proven on WSL): Vulkan partial present, fractional scale from the compositor, fcitx5/ibus IME, primary selection, KWin decorations/`app_id`, frame pacing and real latency. `16-rune-build-spike.md` only proves Rune builds and opens a window under WSLg.
