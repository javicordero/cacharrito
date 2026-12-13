# 09 · Rune core: the API surface a terminal needs

Research for Cacharrito v1. This report reads the Rune framework itself
([anomalyco/rune](https://github.com/anomalyco/rune)) at source level and asks one question: **what
does Rune actually provide to host a terminal UI, and where would a terminal need its own Rust
code?**

| Ref | Version / commit | Date | License | Status |
|---|---|---|---|---|
| anomalyco/rune | `0.0.1`, HEAD `e13b774cb0c982ae2c70de437b066e3d99d4028e` | 2026-12-12 | MIT (`LICENSE`) | Pre-release, no tags, active |

Cloned to `C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-core\` (never inside the
Cacharrito repo). All paths below are relative to that checkout; line numbers are for HEAD
`e13b774`. Rust is pinned to `1.99.1` (`rust-toolchain.toml`), edition 2024.

**Short answer.** Rune is a native Rust UI framework, not a terminal toolkit. It gives a terminal
a real window, GPU surface, text shaping + glyph atlas, monospace cell quantization, raw key
events, IME, clipboard and primary selection, scrollback-capable virtual lists, tabs/splits,
themes, background tasks and first-class Wayland support. It has no PTY, no VT parser and no
terminal screen model. Its renderer already does partial-damage presentation, and one of its
documented "custom input" use cases is literally terminal emulators
(`crates/rune/src/input/window_event.rs:251`). The terminal core is ours to write in Rust; Rune is
a good shell and renderer around it.

---

## 0. Mental model

An app is a state type `S` plus a view function returning an `El` tree:

```text
S  ──view(&S, &mut Cx<S>)──►  El tree  ──commit/layout──►  retained nodes
   ◄──handlers(&mut S, &mut Tx)──                        ──paint──►  Vec<Instance>
                                                        ──render──►  wgpu / Metal / CPU
```

- `AppSpec<S>` (`crates/rune/src/tooling.rs:17`): `title`, `size`, `init`, `view`, `scenes`,
  `fonts`, `families`, `setup`, `poll`, `on_key`. `view` and `init` are **fn pointers**, not
  closures, so all objects a view needs live in `S`.
- `App<S>` (`crates/rune/src/app.rs:97`) wraps a spec with platform policy; `WindowSpec<S>`
  (`crates/rune/src/window/spec.rs:72`) is one independent window/state pair.
- Handlers are ordinary Rust closures `Fn(&mut S, …) + 'static`. `Tx` exposes runtime services
  (clipboard, scrolling, focus, cursor, IME, window requests) without touching internals.
- Frames are single-threaded on the UI thread: input → `poll` → view → Taffy layout → apply →
  paint → GPU (`ARCHITECTURE.md`, "One frame"). There is no general render thread; offload work
  with `rune::task` and wake the UI (`Waker`).

Minimal app (`examples/hello/src/main.rs`):

```rust
use rune::{AppSpec, Cx, El, col, text};

fn view(s: &State, _: &mut Cx<State>) -> El {
    col().w_full().h_full().child(text(&s.title))
}

fn main() {
    rune::run(AppSpec::<State> {
        ..AppSpec::new("Cacharrito", (900.0, 600.0), State::default, view)
    });
}
```

---

## 1. Windows and app lifecycle

| API | Path | Notes |
|---|---|---|
| `rune::run(spec)` | `crates/rune/src/tooling.rs:326` | One window, quits when it closes. |
| `App::new(spec)`, `App::run()` | `crates/rune/src/app.rs:262`, `crates/rune/src/app/run.rs:59` | Builder form; `try_run` returns `Result`. |
| `App::window(WindowSpec)` | `crates/rune/src/app.rs:467` | Registers a secondary window; returns `(AppHandle<T>, WindowHandle)`. |
| `rune::run_windows(factory)` | `crates/rune/src/tooling.rs:333` | Multi-window entry point. |
| `App::overlay(OverlaySpec, state)` | `crates/rune/src/app.rs:390` | Non-activating overlay (Wayland layer-shell, Win32 tool window, NSPanel). |
| `WindowSpec::new(key, AppSpec)` | `crates/rune/src/window/spec.rs:81` | Per-window `WindowOptions`, titlebar, GPU, key hooks. |
| `WindowOptions` | `crates/rune/src/window/spec/options.rs:21` | `transparent`, `borderless`, `click_through`, `always_on_top`, `visible`, `position`, `physical_size`, `min_size`, `max_size`, `resizable`. |
| `App::titlebar(Titlebar)` | `crates/rune/src/app/options/window_policy.rs:110`; type at `crates/rune/src/window/titlebar.rs:50` | Draw your own titlebar; keep OS resize edges. |
| `App::app_id(id)` | `crates/rune/src/app/options/window_policy.rs:231` | Wayland `app_id` / X11 `WM_CLASS`. |

Multi-window sketch:

```rust
let mut app = App::new(main_spec);
app.window(WindowSpec::new("settings", settings_spec));
app.run();
```

---

## 2. Custom rendering (canvas, draw calls, pixels, shaders, compositor)

Rune exposes five levels, from easiest to most powerful. **The choice matters for damage
tracking** (section 13).

| Mechanism | API | Path | Partial damage? |
|---|---|---|---|
| Vector draw list | `canvas(Shape)`, `canvas_with`, `canvas_with_live`, `canvas_live` | `crates/rune/src/el.rs:589-622`; `Shape` at `crates/rune-core/src/shape.rs:112` | Yes (normal instances) |
| Own RGBA image | `Pixels` + `El::pixels` / `pixels_fit` / `pixels_tile` | `crates/rune-image/src/pixels.rs:150`; `crates/rune/src/el/visuals/image.rs:11` | Yes, via dirty atlas rects (`crates/rune/src/window/surface/damage/images.rs`) |
| Custom WGSL fragment | `El::shader(ElementShader)` | `crates/rune/src/el/shader.rs:300`, `:524` | **No** — shader layers force whole frames (`crates/rune-render/src/damaged/hazards.rs:1-6`) |
| Custom GPU pass | `Compositor<S>`, `App::compositor` | `crates/rune/src/compose.rs:56`; `crates/rune/src/app/options.rs:190` | Opt-in via `Compositor::partial_frames` |
| Raw instance lists | `Frame::prepare_ui_lists(&[&[Instance]])` | `crates/rune/src/compose/paint.rs:188`; `Instance` ABI `crates/rune-paint/src/instance.rs:283`, re-exported at `crates/rune/src/render.rs:215` | Follows the compositor rules |

### 2.1 Canvas / Shape

`Shape` is an immediate-mode vector list: `rect`, `rounded_rect`, `triangles` (per-vertex
colors), `line`, `stroke`, `fill`, `fill_path`, `fill_svg`, `stroke_svg`, `view_box`. It draws no
glyphs.

```rust
use rune::{Shape, canvas, el};

fn cursor_shape(cells: &[(f32, f32)], cell: (f32, f32), color: Color) -> Shape {
    let mut s = Shape::new();
    for &(x, y) in cells {
        s = s.rect([x * cell.0, y * cell.1, cell.0, cell.1], color);
    }
    s
}

let cursor = canvas(cursor_shape(&s.cells, s.cell, s.theme.cursor))
    .absolute(0.0, 0.0).w_full().h_full();
```

`canvas_with_live(&rev, |size, scale, cleared| …)` rebuilds the shape when a `LiveRev` is bumped
without re-running the view (`LiveRev` at `crates/rune-core/src/live/handles.rs:123`).

### 2.2 Pixels: our own raster

`Pixels` is a replaceable straight-alpha sRGB RGBA8 buffer shared with the view. `update_rects`
patches only listed sub-rectangles and uploads only those dirty regions next frame
(`crates/rune-image/src/pixels/update.rs:204`):

```rust
use rune::{Pixels, el};

let fb = Pixels::from_rgba(cols, rows, vec![0; (cols * rows * 4) as usize]);
// … rasterize changed cells into `rgba` …
fb.update_rects(cols, rows, &rgba, &[[x, y, w, h]]);
let surface = el().pixels(&fb).size(w, h);
```

This is the most direct way to keep full control of the cell grid while retaining Rune's
partial-damage present.

### 2.3 ElementShader (custom WGSL)

`El::shader` isolates the element subtree into an offscreen texture and runs a WGSL fragment with
`t_src` (the subtree), `t_tex0..t_tex3` (up to four `Pixels` textures), and `u_rune` with
`size`, `scale`, `time`, and `params: array<vec4<f32>, 16>` (64 floats) plus `Live`-backed
uniforms:

```rust
use rune::{Color, ElementShader, ShaderSpec, el};

let invert = ShaderSpec::new(r#"
    @fragment
    fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
        let c = rune_sample_srgb(in.uv);
        return rune_from_srgb(vec4<f32>(1.0 - c.rgb, c.a));
    }
"#);
let card = el().size(64.0, 64.0).fill(Color::WHITE).shader(ElementShader::new(&invert));
```

A cell-buffer + glyph-atlas terminal shader fits the interface (two textures, grid uniforms),
but loses Rune's partial damage; see 13.

### 2.4 Compositor and raw instances

`Compositor::render(&mut Frame)` replaces Rune's default draw while keeping layout, input,
animation, the window and headless tooling. `Frame::draw_ui()` runs the default pass;
`Frame::prepare_ui_lists` uploads caller-built `Instance` lists and returns draw ranges.
`Instance` is a public 128-byte POD ABI with `Kind::{Rect, Glyph, Image, Triangle, Segment, …}`
(`crates/rune-paint/src/instance.rs:28`, `:283`). Rune re-exports `rune::wgpu`
(`crates/rune/src/lib.rs:432`) so a compositor uses the exact wgpu version.

```rust
impl Compositor<App> for Grid {
    fn partial_frames(&self) -> bool { true }

    fn render(&mut self, f: &mut Frame<'_, App>) {
        f.prepare_ui();
        // … custom passes into f.target using f.device / f.queue / f.encoder …
        f.draw_ui();
    }
}
```

`examples/gpu-compute` is a working compute-pass compositor.

### 2.5 PositionedText: our glyphs, Rune's selection and a11y

`PositionedText` (`crates/rune-text/src/positioned.rs:46`, `:196`) pairs a string with one
`[x, y, w, h]` box per `char`; `positioned_text(&text)` (`crates/rune/src/el.rs:171`) draws **zero
glyphs** but provides selection, copy, caret browsing, AccessKit `TextRun` publication and hit
testing over whatever we painted underneath (built for PDF page bitmaps; it fits a terminal grid
exactly). This is the bridge that lets a fully custom grid keep native selection.

---

## 3. Text and monospaced fonts

| API | Path |
|---|---|
| `Family::{Sans, Mono, Named(&str), SystemMono}` | `crates/rune-core/src/tok.rs:26` |
| `TextStyle` (`size`, `weight`, `family`, `line_height`, `tracking`, `variations`, `features`, `optical_size`, `italic`) | `crates/rune-core/src/tok.rs:63` |
| `El::font(TextStyle)` | `crates/rune/src/el/text.rs:119` |
| `Span` (`color`, `bg`+`bg_pad`, `mono`, `weight`, `size`, `underline`, `italic`) | `crates/rune-text/src/layout/span.rs:34` |
| `SpanStyle` (family, OpenType features, letter spacing, baseline offset, line-height mode) | `crates/rune-text/src/layout/span/style.rs:154` |
| `rich(content, spans)` | `crates/rune/src/el.rs:549` |
| `El::mono_tab_columns(NonZeroU8)` | `crates/rune/src/el/text.rs:285` |
| `El::line_height_mode(LineHeightMode)` | `crates/rune/src/el/text.rs:318`; enum `crates/rune-text/src/layout/span/style.rs:47` |
| `El::nowrap()` | `crates/rune/src/el/text/wrap.rs:45` |
| `rune::text::measure(text, spans, style, max_width) -> (f32, f32)` | `crates/rune-text/src/measure/widths.rs:16` |
| `rune::text::advance(text, style) -> f32` | `crates/rune-text/src/measure/widths.rs:226` |
| `rune::text::ascii_metrics(style) -> ([f32; 95], widest, fixed_pitch)` | `crates/rune-text/src/measure.rs:45` |
| `rune::text::primary_extents(style) -> (ascent, descent)` | `crates/rune-text/src/measure.rs:37` |
| `AppSpec::fonts` / `AppSpec::families` | `crates/rune/src/tooling.rs:31-32` |
| `Tx::add_font` / `Tx::set_font_families` | `crates/rune/src/el/tx/appearance.rs:179`, `:76` |
| `LiveText` / `El::live_text` | `crates/rune-core/src/live.rs:75`; `crates/rune/src/el/text/effects.rs:28` |

Monospace is a first-class citizen: `crates/rune-text/src/layout/mono_cells.rs` quantizes
East-Asian Wide/Fullwidth clusters to exactly `2 × cell advance` and narrow clusters to
`1 × cell`, centering the glyph in its cell; tab stops are `DEFAULT_MONO_TAB_COLUMNS = 4`
(`crates/rune-text/src/lib.rs:271`); `ascii_metrics` reports the per-ASCII advances and whether
the face is fixed-pitch; `layout/tabular.rs` has a shaper-verified tabular-digit fast path for
live single-line updates. Ligatures can be disabled per style with `features: "'liga' 0, 'calt' 0"`.

```rust
use rune::tok::Family;
use rune::{Span, TextStyle, rich, text};

let mono = TextStyle::new(14.0, 400.0).family(Family::SystemMono)
    .features("'liga' 0, 'calt' 0, 'kern' 0").lh(18.0);
let line = rich("$ ls -la\n", vec![Span::new(0, 1).color(prompt)]).font(mono).nowrap();
```

`live_text` deliberately refuses elements with spans, links, pills or editors and keeps the
authored text instead (`crates/rune/src/el/text/effects.rs:19-27`), so per-cell colors cannot ride
a single live row; either rebuild the row or use one live element per color run.

`rune-kit-core` also ships an incremental ANSI SGR log model (`AnsiLog`, `AnsiPalette`,
`AnsiLogView`, and the virtualized `LogView`) at `crates/rune-kit-core/src/ansi_log/mod.rs:293`.
Its module docs say it is for read-only streaming output "rather than interactive PTY
emulation": it parses SGR (16/256/truecolor, underline colors, inverse, …), `CSI K`, OSC/DCS
stripping and `\r` overwrite, and keeps a bounded ring buffer with selectable views. Reusable for
scrollback text, but it is not a screen model.

---

## 4. Keyboard, modifiers, IME

| API | Path |
|---|---|
| `KeyEvent { key, mods }` | `crates/rune-edit/src/keys.rs:467` |
| `Mods { shift, cmd, alt, ctrl, logo }` | `crates/rune-edit/src/keys.rs:103` |
| `Key` (`Text`, `Enter`, `Escape`, `Tab`, `Command(char)`, `Function(u8)`, `Modifier{..}`, `Media`, …) | `crates/rune-edit/src/keys.rs:305` |
| `Modifier` (left/right, AltGraph, Hyper, Meta) | `crates/rune-edit/src/keys.rs:421` |
| `KeyModifierState` (caps/num/scroll lock, AltGr, hyper, meta) via `Tx::key_modifier_state()` | `crates/rune-edit/src/keys.rs:177` |
| `El::on_key`, `on_key_any`, `on_key_preview`, `chain_on_key` | `crates/rune/src/el/focus.rs:221`, `:243`, `:269`, `:664` |
| `El::on_key_up` | `crates/rune/src/input/canvas_input.rs:736` |
| `AppSpec::on_key`, `App::on_key_capture`, `El::key_layer` | `crates/rune/src/tooling.rs:50`; routing order in `crates/rune/README.md` |
| `App::on_window_event(fn(&mut S, &WindowEvent, &mut Tx) -> bool)` | `crates/rune/src/input/window_event.rs:302` |
| `RawKeyEvent` (physical/logical key, unmodified key, location, `pressed`, `repeat`, `text`, `consumed_mods`) | `crates/rune/src/input/window_event.rs:112` |
| `Ime` (`Preedit`, `Commit`, `Select`, `Enabled`, `Disabled`) | `crates/rune-edit/src/ime.rs:13` |
| `App::on_ime` | `crates/rune/src/app/hooks.rs:206` |
| `El::ime_cursor`, `El::ime_purpose`, `ImePurpose::Terminal` | `crates/rune/src/el/layout/pointer.rs:87`, `:142`; `crates/rune/src/el/rare.rs:65` |
| Headless `Runtime::key / key_up / ime / paste` | `crates/rune/src/runtime/input/api.rs:303-310` |

`on_window_event` is the raw hook. Its own docs name terminal emulators as the intended user
because it carries physical scancodes, logical keys, unmodified base keys, locations, key
releases and chorded mouse buttons (`crates/rune/src/input/window_event.rs:251-270`). That covers
legacy xterm encoding and Kitty/CSI-u.

```rust
App::new(spec)
    .on_window_event(|s: &mut State, ev, tx| match ev {
        WindowEvent::Key(k) => s.input.encode(k), // pressed/repeat/release, mods, base key
        WindowEvent::Ime(ime) => s.input.ime(ime),
        _ => false,
    })
    .run();
```

Per-element, the simpler path:

```rust
el().focusable(true).on_key(|s: &mut State, ev: &KeyEvent, tx: &mut Tx| {
    if ev.mods.ctrl && matches!(ev.key, Key::Text(ref t) if t == "c") { s.pty.interrupt(); true }
    else { s.pty.write_key(ev) }
})
```

---

## 5. Pointer, mouse and selection

| API | Path |
|---|---|
| `WindowEvent::{PointerMoved, PointerEntered, PointerLeft, PointerButton, Wheel, Touch, PinchGesture, RotationGesture, DoubleTapGesture}` | `crates/rune/src/input/window_event.rs:152` |
| `PointerButton` (`Primary`, `Secondary`, `Middle`, `Back`, `Forward`, `Other(u16)`) | `crates/rune/src/input/canvas_input.rs:366` |
| `WheelEvent` (`dx/dy`, `x/y`, `mods`, `phase`, `momentum`, `precise`, `notch`, `touch`, `ticks`, `page`) | `crates/rune/src/input/canvas_input.rs:80` |
| `Drag` (`phase`, `x/y`, `start_x/start_y`, `dx/dy`, `clicks`, `press_mods()`, `velocity()`, `time()`, `cancelled()`, `escaped()`) | `crates/rune/src/el/handlers.rs:93` |
| `El::on_press`, `on_drag`, `on_drag_any`, `on_secondary_press`, `pointer_buttons`, `on_button` | `crates/rune/src/el/handlers/press_drag.rs:35`, `:171`, `:177`, `:135`; `examples/sketch/src/main.rs` |
| `El::on_wheel`, `on_wheel_any`, `on_touch`, `on_gesture_arena` | `crates/rune/src/input/canvas_input.rs:487`, `:511`, `:679` |
| `El::selectable`, `selection_group`, `caret_browsing` | `crates/rune/src/el/text/selection.rs:22`, `:57`, `:90` |
| `Tx::text_selection`, `Tx::select_all_text` | `crates/rune/src/el/tx/focus.rs:154`, `:194` |

```rust
el().hit().on_drag(|s: &mut State, d: &mut Drag, _tx| {
    if d.phase == Phase::Down { s.sel.start = s.cell_at(d.x, d.y); }
    s.sel.end = s.cell_at(d.x, d.y);
})
.on_wheel(|s: &mut State, ev: WheelEvent, tx: &mut Tx| {
    if s.mouse_mode { s.pty.report_wheel(ev); true } else { false } // false = Rune scrolls
})
```

Text drawn by Rune and marked `.selectable(true)` gets drag/double/triple-click selection, Shift
extension, Cmd/Ctrl+C and Cmd/Ctrl+A, including across unmounted `virtual_rows` rows, with no
re-layout (`crates/rune/src/el/text/selection.rs`). A custom-painted grid either reuses that over
`positioned_text` or implements cell selection itself.

---

## 6. Clipboard

`rune::clipboard` (`crates/rune/src/clipboard.rs`) wraps `rune-transfer`; inside handlers prefer
`Tx` so the UI thread never blocks on OS clipboard I/O:

| API | Path |
|---|---|
| `Tx::copy(text)`, `copy_then`, `copy_rich`, `copy_formats(ClipboardOffer)` | `crates/rune/src/clipboard/tx.rs:117`, `:360` |
| `Tx::read_clipboard(|s, content, tx| …)` | `crates/rune/src/clipboard/tx.rs:376` |
| `Tx::clipboard_formats`, `Tx::read_clipboard_format` | `:416`, `:437` |
| `Tx::read_primary_selection`, `read_primary_selection_format`, `offer_primary_selection` | `:482`, `:521`, `:110` |
| `El::on_paste`, `El::on_paste_content`, `Tx::request_paste` | `crates/rune/src/el/handlers/text.rs:251`, `:258`; `crates/rune/src/clipboard/tx.rs:330` |
| Free functions `clipboard::clipboard_write_formats` etc. | `crates/rune/src/clipboard.rs` |

```rust
tx.copy_formats(ClipboardOffer::new().text(selected_text).mime("application/x-terminal", bytes));
tx.read_clipboard(|s: &mut State, content: &ClipboardContent, _| s.paste(content.text()));
```

On Wayland the backend is `wl_data_device` plus `wl-clipboard-rs` data-control (and
`zwp_primary_selection` for PRIMARY); the workspace can be built Wayland-only by disabling the
default `x11` feature.

---

## 7. Scroll

| API | Path |
|---|---|
| `El::scroll(ScrollSpec)`, `scroll_x`, `scroll_xy` | `crates/rune/src/el/scroll.rs:35` |
| `ScrollSpec { stick_bottom }`, `ScrollSpec::stick_bottom()` | `crates/rune/src/el/scroll.rs:411`, `:429` |
| `El::virtual_rows`, `virtual_row_heights`, `virtual_cols`, `virtualize` | `crates/rune/src/el/virtual_rows/builders.rs:101`, `:317`, `:138`, `:37` |
| `Tx::scroll_to`, `scroll_to_bottom`, `scroll_page`, `scroll_to_instant`, `scroll_key_to` | `crates/rune/src/el/tx/scroll.rs:229`, `:176`, `:188`, `:319`, `:341` |
| `El::on_scroll_offset`, `ScrollPos`, `ScrollSource` | `crates/rune/src/el/layout_watch.rs:577` |
| `WheelCurve` / `App::wheel_curve` | `crates/rune/src/app/config.rs:509` |

```rust
col().scroll(ScrollSpec::stick_bottom()).grow(1.0).child(
    col().key("rows").growth(GrowthSpec::default()).virtual_rows(
        s.lines.len(), s.cell_h,
        |s: &State, i| s.lines[i].key.as_str().into(),
        |s: &State, i| text(&s.lines[i].plain).font(s.mono),
    ),
)
```

Turned/threshold scroll paths can copy the previous frame on the GPU instead of redrawing it
(`rune-render/src/damaged/scroll_blit.rs`), which suits terminals where output shifts rows.

---

## 8. Themes and styles

- Design tokens: `tok::Theme` (`crates/rune-core/src/tok.rs:151`) and `tok::theme(dark)`
  (`:171`) give semantic colors (`bg`, `card`, `text`, `separator`, `hover`, …).
- Theme files: `rune::Theme::from_json` (`crates/rune-core/src/theme.rs:119`, parsing at
  `:125`) with palette/light/dark/numbers and sRGB-vs-linear blend metadata.
- Color: `Color`, `oklch`, `oklcha` (`crates/rune-core/src/color.rs`); blending is sRGB by
  default on desktop, linear-light when `App::srgb_blend(false)`.
- Component tokens: `rune-kit`'s `Kit` / `Palette` / `Elevation` / `Type` / `Radius` /
  `Motion` / `Metrics` (`crates/rune-kit-core`).
- Appearance: `Cx::env() -> Env { system_dark, scale }` (`crates/rune/src/runtime/api/frame.rs:350`),
  `Cx::accent()`, `Cx::selection_color()` (`crates/rune/src/runtime/cx/window.rs:548`, `:561`).
- Text smoothing: `App::font_smoothing(FontSmoothing)` (`crates/rune/src/app/options.rs:267`),
  default `WindfoilChromium` off macOS; `FontSmoothing::Off` for pixel-exact terminals.

---

## 9. Tabs and panels

rune-kit's shell components (`crates/rune-kit-core/src/shell/`) are directly reusable:

| Component | Path |
|---|---|
| `TabStrip`, `TabItem`, `TabGroup`, drag reorder / tear-out | `shell/tab_strip.rs:610` |
| `SplitPane` (horizontal/vertical, min sizes, draggable divider) | `shell/split_pane.rs:175` |
| `Dock` (drag/drop panes) | `shell/dock.rs:69` |
| `Sidebar`, `SidebarSection`, `SidebarRow` | `shell/sidebar.rs:40`, `:269`, `:354` |
| `Titlebar` (tabs slot) | `shell/titlebar.rs:100` |

```rust
let strip = TabStrip::new("tabs", TabOrientation::Horizontal)
    .tabs(s.tabs.iter().map(|t| TabItem::new(&t.id, text(&t.title))))
    .active(s.active.as_deref());
let body = SplitPane::horizontal(s.ratio, terminal_view(s), sidebar(s));
```

Core layout primitives underneath: `row()`, `col()`, `grid()`, `el()`, `.absolute(x, y)`,
`.clip_rounded(r)`, `.scroll(..)`, `.stack(..)`, plus Taffy flex/grid/block.

---

## 10. Rust integration: native code and "exposed objects"

There is no host/guest boundary: Cacharrito *is* Rust, and Rune is a library it links. The integration
patterns are:

1. **State owns everything.** Put PTY handles, the emulator grid, config and services in `S`;
   `AppSpec::view` is a plain `fn(&S, &mut Cx<S>) -> El`.
2. **Closures for behavior.** `El::on_key`, `on_press`, `on_drag`, `on_wheel` take
   `Fn(&mut S, …) + 'static`; capture `Rc`/`Arc` handles as needed.
3. **`Tx` for runtime services** (clipboard, scrolling, focus, cursor, IME, window actions).
4. **`AppHandle` / `WindowHandle`** for cross-window control (`AppHandle::wake` at
   `crates/rune/src/app/handle.rs:27`, `open_shared_window`, menu/geometry/taskbar APIs).
5. **`Waker`** (`Arc<dyn Fn() + Send + Sync>`, `crates/rune-core/src/lib.rs:89`) from
   `AppSpec::setup` lets worker threads request a frame.
6. **GPU access** via `Compositor` + `rune::wgpu`; **native widgets** via `NativeView`
   (`crates/rune/src/native_view/mod.rs:148`) only on macOS/Windows/web — Linux is a stub
   (`crates/rune/src/native_view/stub.rs`), so it is *not* a way to embed a native terminal widget
   on Wayland.
7. **Optional scripting layers** (not needed for a Rust terminal): `rune-psychoscript`
   (`crates/rune-psychoscript/src/lib.rs`) and `rune-embed`.
8. **Headless testing**: `App::headless_runtime`, `Runtime::new(state, view, size, env)`,
   then `rt.key(ev)`, `rt.pointer_down/up`, `rt.wheel_event(ev)`, `rt.ime(ev)`, `rt.paste(s)`,
   `rt.frame(dt)` (`crates/rune/src/runtime/input/api.rs`). Debug builds also expose
   `--snap`, `--tree`, `--script`, `--trace`, `--video` (`crates/rune/src/tooling`).

---

## 11. Background tasks

| API | Path |
|---|---|
| `rune::task::spawn(name, work)` | `crates/rune-core/src/task.rs:161` |
| `rune::task::spawn_after(name, delay, work)` | `:176` |
| `rune::task::serve(name, rx, each)` | `:192` |
| `rune::task::Queue`, `queue()`, `Reply`, `spawn_reply` | `crates/rune-core/src/task/queue.rs`, `reply.rs` |
| `rune::Latest<T>` (debounced latest-wins query) | `crates/rune-core/src/latest.rs` |
| `Waker` | `crates/rune-core/src/lib.rs:89` |

Canonical PTY pattern:

```rust
struct State { pty: PtyHandle, pending: Arc<Mutex<Vec<u8>>>, screen: Screen }

fn setup(s: &mut State, wake: Waker) {
    let pending = Arc::clone(&s.pending);
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    rune::task::serve("pty-reader", rx, move |bytes| {
        pending.lock().unwrap().extend(bytes);
        wake();
        std::ops::ControlFlow::Continue(())
    }).ok();
    s.pty.start_reader(tx);
}

fn poll(s: &mut State, _t: f64, _tx: &mut Tx) -> bool {
    let bytes = std::mem::take(&mut *s.pending.lock().unwrap());
    if bytes.is_empty() { return false; }
    s.screen.feed(&bytes);
    true
}

AppSpec { setup: Some(setup), poll: Some(poll), ..AppSpec::new(..) }
```

---

## 12. Wayland support

Rune targets Wayland natively through a vendored/patched winit plus its own Wayland host code
(`crates/rune/src/platform/wayland/`, with Sway end-to-end tests in-tree).

| Area | Where |
|---|---|
| Toplevel windows, xdg-shell, CSD | winit 0.30.13 fork (`vendor/winit`), `sctk-adwaita`; features `wayland-csd-frame`, `wayland-csd-title` |
| Fractional scale (`wp_fractional_scale_v1`) | `vendor/winit/src/platform_impl/linux/wayland/types/wp_fractional_scaling.rs`; layer-shell math in `crates/rune/src/platform/layer_shell_machine/scale.rs` |
| IME `zwp_text_input_v3` | `vendor/winit/src/platform_impl/linux/wayland/seat/text_input/mod.rs`; Rune side `crates/rune/src/platform/ime.rs` |
| Clipboard / DnD | `crates/rune/src/clipboard.rs`, `crates/rune/src/platform/wayland/drop/`, `rune-transfer` |
| Primary selection | `crates/rune/src/platform/wayland/primary_selection.rs` |
| Layer-shell overlays | `crates/rune/src/platform/layer_shell.rs`; `WaylandLayer`, `ExclusiveZone` in `crates/rune/src/overlay/wayland_layer.rs` |
| Presentation timestamps (`wp_presentation`) | `crates/rune/src/platform/wayland/presentation.rs` |
| Partial present (`VK_KHR_incremental_present`) | `vendor/wgpu-hal` (see `CHANGELOG.md`), via Vulkan |
| X11 (optional) | `x11` feature, on by default; disable for a Wayland-only binary |

Runtime system libraries are `libxkbcommon.so.0` and `libwayland-client.so.0`, loaded with
`dlopen` (no link-time dependency); on Arch: `pacman -S libxkbcommon wayland`, plus a Vulkan
driver. The GPU backend on Linux is Vulkan by default, with a lazy GL/GLES fallback
(`crates/rune-gpu/src/backend.rs`).

Limits: global shortcuts only through the `GlobalShortcuts` portal when the compositor exposes
it (X11 works; otherwise `ShortcutError::Unsupported`); apps cannot steal focus; blur/system
materials and layer-shell depend on the compositor; the tray is StatusNotifierItem over D-Bus.
In-window keyboard, IME, clipboard, pointer and partial present are supported.

---

## 13. Critical question: can Rune host an efficient custom terminal grid?

### 13.1 Renderer

Rune has its own GPU renderer in `crates/rune-render` + `crates/rune-paint`, built on **wgpu 30**
(WGSL uber shader), with a native Metal backend on Apple, DX12 on Windows, Vulkan on
Linux/Wayland (GL fallback), and a CPU raster path (`CpuPainter`) for first frames or software
adapters. Every visual is a 128-byte `Instance` in device pixels; glyphs are per-glyph
`KIND_GLYPH` instances sampling Rune's glyph outline/atlas (`crates/rune-text`). Text shaping is
Parley 0.12 (patched), layout is Taffy 0.15.

### 13.2 What works in our favor

- **Partial damage is real and terminal-shaped.** The window keeps its last frame in a texture,
  diffs the instance lists, skips common prefixes/suffixes, and redraws only the changed
  rectangles (`crates/rune/src/window/surface/damage.rs`). `MAX_RECTS = 8`, whole-frame above
  `MOST = 60%` of the window, and >`MANY = 1024` added/removed instances are bounded to one union
  rect if ≤60% (`crates/rune-render/src/damaged.rs`). Wayland Vulkan presents only dirty rects
  with `VK_KHR_incremental_present`; scroll shifts can be GPU blits
  (`rune-render/src/damaged/scroll_blit.rs`).
- **Glyph-level damage.** Each glyph is an instance, so typing changes only the new glyphs and
  shifted tail, not the screen.
- **Monospace is engineered for grids.** EAW cell quantization, 1/2-cell wide clusters, tab
  stops, ASCII metrics, fixed-pitch detection, tabular-digit fast path.
- **Huge lists window cheaply.** `virtual_rows` mounts only visible rows + overscan and skips
  `view` on scroll-only remounts; `memo`/`region` reuse subtrees and layout.
- **Input and platform plumbing are done:** raw key events with releases, IME, pointer, wheel,
  clipboard/primary, selection, a11y, Wayland, tabs/splits.
- **Rune explicitly considers terminal emulators a target** for `App::on_window_event`
  (`crates/rune/src/input/window_event.rs:251`) and has `ImePurpose::Terminal`
  (`crates/rune/src/el/rare.rs:65`).

### 13.3 Costs and failure modes

- **Commit, not GPU, is the budget.** A frame re-runs the view if state changed. The repo's own
  measurements (`research/31-layout-text-cost.md`, `research/38-view-rerun-and-commit-cost.md`,
  Apple Silicon, perf profile, headless): a 5,283-node / 2,040-text settings stack commits in
  ~3.25 ms p50; a 50 KB note's first frame is ~17.5 ms; a virtualized 10,000-row list averages
  0.44 ms/frame. A 200×60 terminal is only 60 text nodes but ~12k glyphs, so shaping changed rows
  is the cost; only changed rows reshape thanks to the text cache. Estimate low single-digit ms
  for a full-screen repaint and measure on the Arch target.
- **8 damage rectangles.** Scattered cursor + output + status line normally coalesce; truly
  scattered changes fall back to a union or the whole frame.
- **`El::shader` disables partial damage** (custom fragment shader layers are globally
  whole-frame, `crates/rune-render/src/damaged/hazards.rs:1-6`). A full-window terminal shader
  would redraw the window every frame.
- **Glyph-atlas churn can force whole frames** ("glyph atlas fill/reset" in
  `DamageFastPathSnapshot.whole_reasons`, `crates/rune-present/src/timing/gpu.rs:11`), mostly at
  startup or when new CJK/emoji glyphs appear.
- **Layer hazards**: content edits inside cached/turned/blurred layers or under a backdrop blur
  force whole redraws (`hazards.rs`).
- **One UI thread.** PTY parsing, shaping, layout and paint share it; keep the emulator
  incremental and move blocking I/O to `task`.

### 13.4 Three viable implementation paths

| Path | How | Pros | Cons |
|---|---|---|---|
| **A. Rune-native rows** (recommended first) | `text`/`rich` per row with spans, `Shape` for cell backgrounds/cursor/underline, `virtual_rows` for scrollback, built-in `selectable` | Uses Rune's shaper, glyph atlas, LCD smoothing, selection, a11y and glyph-level damage; least code | Cell alignment depends on font + EAW quantization; ligature/combining/emoji edge cases; spans can't live-update |
| **B. Custom raster + Pixels** | Rasterize cells ourselves (own font stack, e.g. swash/fontdue) into RGBA, `update_rects`, overlay `positioned_text` | Exact cell placement and glyph choice; keeps partial damage; native selection/a11y via overlay | We own shaping, rasterization, atlas, fallback, color/emoji; full-window buffer memory; CPU cost per damaged rect |
| **C. Custom GPU Compositor / shader** | Cell-buffer texture + glyph atlas, WGSL shader or `Compositor` pass; `on_window_event` for raw input | Maximum fidelity and speed potential; Rune explicitly supports terminal-style hosts | Most work; shader path loses partial damage; Compositor must implement its own partial frames; own text stack |

The repo's `DamageWholeReasons` categories, `MAX_RECTS`, and shader hazard rule are the evidence
for the "partial damage" column, not speculation.

### 13.5 Verdict

Yes, Rune can host a terminal grid efficiently, **if the grid is built from Rune's normal
instances** (text rows and/or `Pixels` images) rather than one giant custom shader. A
full-window `El::shader` terminal would redraw the entire window every frame; a
per-row text/pixels terminal keeps glyph- and row-level damage and still presents only dirty
rects on Wayland Vulkan. The terminal emulator itself is not something Rune provides.

---

## 14. Gaps that stay in Cacharrito's Rust code (Rune stays the UI)

1. **PTY and process control**: `openpty`/`fork`/`exec`, `TIOCSWINSZ`, `SIGWINCH`, job control,
   signals, child reaping. Use `portable-pty`, `nix`/`rustix` or hand-rolled.
2. **VT emulator core**: parser, screen/scrollback, alternate screen, modes, charsets, OSC
   (title, hyperlinks, clipboard 52, shell integration 7/133), DCS/Sixel/Kitty graphics, mouse and
   bracketed-paste modes, reflow. Use `vte`/`alacritty_terminal`/`wezterm-term`/`libghostty-vt`
   or write it.
3. **Grid layout and hit testing** if not using Rune rows: cell metrics, grapheme widths,
   wide/emoji/combining alignment, ligatures, block selection.
4. **Glyph rasterization/atlas** if custom drawing: Rune's rasterizer is private; bring
   `swash`/`fontdue`/`ab_glyph`/`cosmic-text`.
5. **Input encoding**: xterm/Kitty/CSI-u/modifyOtherKeys from `RawKeyEvent`, mouse reporting,
   paste bracketing.
6. **Accessibility content**: Rune provides the AccessKit bridge and `positioned_text`; the
   terminal must supply roles/labels/line structure.
7. **Session/config/keybindings/scrollback persistence** and shell integration.
8. **Testing harness**: Rune's headless `Runtime` covers UI; the VT/PTY need their own tests.

Prior art in this repo: `docs/research/10-rune-ecosystem.md` notes that opencode-rune's
`crates/terminal` wraps `libghostty-vt` and renders cells/selection/scrollback/cursor in Rune.

---

## 15. Recommendation for Cacharrito

1. Pin one Rune `dev` revision (plus the `[patch.crates-io]` forks at the same rev) and commit
   `Cargo.lock`; expect API churn on every bump.
2. Keep the terminal core (VT + PTY + scrollback) as plain Rust crates, independent of Rune, so
   it is testable headlessly and survives Rune churn.
3. Build the UI shell with Rune: window, tabs (`TabStrip`), splits (`SplitPane`), settings,
   dialogs, command palette, themes.
4. Start the terminal surface with **Path A** (Rune text rows + `Shape` + `virtual_rows` +
   `selectable`), measure with `Tx::read_frame_damage` and `--trace`, then move to **Path B**
   (`Pixels` + `update_rects` + `positioned_text`) only if cell fidelity or shaping cost demands
   it. Reserve **Path C** (`Compositor` + `on_window_event`) for a later, fully custom renderer.
5. Use `App::on_window_event` for raw terminal keys now, even with Path A, so Kitty/xterm
   encoding is exact from day one.
6. Validate Wayland early on Arch/KDE Plasma: fractional scale, `zwp_text_input_v3` IME,
   clipboard/primary, Vulkan partial present.
