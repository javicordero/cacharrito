//! The Rune terminal surface: one element per screen row, memoized by row generation.
//!
//! Path A from docs/ARCHITECTURE.md §7: each row is a `rich` text run plus a `Shape` canvas
//! for cell backgrounds, keyed by `(row, generation)` so untouched rows keep their retained
//! subtree. The cursor is a separate overlay element instead of part of a row, so moving it
//! rebuilds one small node rather than two rows.

use std::fmt::Write as _;
use std::sync::OnceLock;

use cacharrito_config::Rgb;
use cacharrito_core::{
    CellAttrs, CellView, Color as TermColor, CursorShape, CursorView, LinkId, RowView,
    UnderlineStyle, ViewBuffer,
};
use rune::{Color, El, Shape, Span, TextStyle, canvas, col, el, memo, rich, text};

use crate::i18n::{Message, Messages};

use super::appearance::{Appearance, cell_advance, srgb};
use super::screen::RenderTarget;
use std::ops::Range;

/// Cell geometry for the current font, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Metrics {
    pub cell_w: f32,
    pub line_h: f32,
}

impl Metrics {
    /// Measure one cell of the terminal grid in `font`, and report whether it resolved to
    /// a fixed-pitch face.
    ///
    /// The width comes from the monospaced reference advances rather than a single glyph:
    /// 'M' (the widest common ASCII glyph) and ' ' (the narrowest) must agree, which the family
    /// resolution in `appearance` validates together with a wide glyph spanning two cells.
    /// `cell_advance` keeps painted text from overlapping if a proportional face ever slips
    /// through, and the line height stays the style's own.
    ///
    /// A live window loads system fonts asynchronously: until `Family::SystemMono` registers,
    /// the first shaping silently falls back to the sans face (Inter) and returns its wider
    /// advances. `fixed_pitch` separates that provisional result from the real grid face so
    /// the caller can avoid caching it as final.
    pub(super) fn measure_checked(font: TextStyle) -> (Self, bool) {
        let line_h = font.line_px().max(1.0);
        if let Some((advances, _widest, fixed_pitch)) = rune::text::ascii_metrics(font)
            && fixed_pitch
            && let Some(&cell) = advances.get(usize::from(b'M' - b' '))
            && cell >= 1.0
        {
            return (
                Self {
                    cell_w: cell,
                    line_h,
                },
                true,
            );
        }
        let m = rune::text::advance("M", font);
        let space = rune::text::advance(" ", font);
        (
            Self {
                cell_w: cell_advance(m, space),
                line_h,
            },
            false,
        )
    }
}

/// Draws the terminal grid.
pub trait TerminalSurface {
    fn view(
        &self,
        target: &RenderTarget,
        appearance: &Appearance,
        metrics: Metrics,
        blink_on: bool,
    ) -> El;
}

/// Path A implementation on top of Rune text rows and `Shape`.
pub struct RuneTerminalSurface(pub Option<cacharrito_core::PaneId>);

impl TerminalSurface for RuneTerminalSurface {
    fn view(
        &self,
        target: &RenderTarget,
        appearance: &Appearance,
        metrics: Metrics,
        blink_on: bool,
    ) -> El {
        let buffer = &target.buffer;
        let cursor = target.cursor;
        let pane_key = self.0.map(|p| p.value()).unwrap_or(u64::MAX);
        // One key buffer for every row: a borrowed key hits the memo cache without
        // allocating, where `format!` allocated a fresh `String` per row and frame.
        let mut id = String::with_capacity(48);
        let mut rows = Vec::with_capacity(buffer.row_count());
        for row in buffer.rows() {
            id.clear();
            let _ = write!(id, "cacharrito.term.row.{pane_key}.{}", row.row);
            rows.push(row_memo(
                row,
                appearance,
                metrics,
                &id,
                self.0,
                target.selected_columns(row.row),
                target.search_columns(row.row),
            ));
        }
        let grid = col().w_full().h_full().children(rows).child(cursor_memo(
            buffer, cursor, appearance, metrics, blink_on, self.0,
        ));
        el().w_full().h_full().child(grid)
    }
}

/// One row, rebuilt only when its generation or the appearance changes.
///
/// Each row is its own memo keyed by generation; a `region` would need `Tracked` reads to know
/// when to rebuild, while the row generation already names exactly which rows changed.
fn row_memo(
    row: RowView<'_>,
    appearance: &Appearance,
    metrics: Metrics,
    id: &str,
    pane: Option<cacharrito_core::PaneId>,
    selected: Range<usize>,
    highlights: Vec<(Range<usize>, bool)>,
) -> El {
    let version = (
        pane,
        selected.clone(),
        highlights.clone(),
        row.generation,
        appearance.revision,
        metrics.cell_w.to_bits(),
        metrics.line_h.to_bits(),
    );
    // `id` is borrowed: `IntoMemoKey` copies it into the cache only on a miss.
    memo(id, version, move || {
        row_el(&row, appearance, metrics, selected, &highlights)
    })
}

fn row_el(
    row: &RowView<'_>,
    appearance: &Appearance,
    metrics: Metrics,
    selected: Range<usize>,
    highlights: &[(Range<usize>, bool)],
) -> El {
    let painted = if selected.is_empty() && highlights.is_empty() {
        paint_row(row, appearance, metrics)
    } else {
        let end = visible_end(row.cells);
        let mut backgrounds = paint_backgrounds(row, appearance, metrics, end);
        if !selected.is_empty() {
            backgrounds.push((
                rect(selected.start, selected.end, metrics),
                appearance.selection,
            ));
        }
        for (range, current) in highlights {
            backgrounds.push((
                rect(range.start, range.end, metrics),
                if *current {
                    appearance.ui.accent
                } else {
                    appearance.selection
                },
            ));
        }
        PaintedRow {
            text: paint_text(row, end),
            spans: paint_spans(row, appearance, end, selected, highlights),
            backgrounds,
        }
    };
    let mut container = el().h(metrics.line_h).w_full();

    if !painted.backgrounds.is_empty() {
        let mut shape = Shape::new();
        for (rect, color) in &painted.backgrounds {
            shape = shape.rect(*rect, *color);
        }
        container = container.child(canvas(shape).absolute(0.0, 0.0).w_full().h_full());
    }

    if !painted.text.is_empty() {
        container = container.child(
            rich(painted.text, painted.spans)
                .font(appearance.font)
                .nowrap()
                .color(appearance.foreground)
                .h(metrics.line_h),
        );
    }
    container
}

struct PaintedRow {
    text: String,
    spans: Vec<Span>,
    /// Background rectangles as `[x, y, w, h]` plus their colour.
    backgrounds: Vec<([f32; 4], Color)>,
}

fn paint_row(row: &RowView<'_>, appearance: &Appearance, metrics: Metrics) -> PaintedRow {
    let end = visible_end(row.cells);
    let text = paint_text(row, end);
    // Plain rows need neither style resolution nor the two run buffers.
    if row.cells[..end].iter().all(unstyled) {
        return PaintedRow {
            text,
            spans: Vec::new(),
            backgrounds: Vec::new(),
        };
    }
    PaintedRow {
        text,
        spans: paint_spans(row, appearance, end, 0..0, &[]),
        backgrounds: paint_backgrounds(row, appearance, metrics, end),
    }
}

fn unstyled(cell: &CellView) -> bool {
    cell.fg == TermColor::Default
        && cell.bg == TermColor::Default
        && cell.attrs == CellAttrs::default()
        && cell.link == LinkId::NONE
}

fn paint_text(row: &RowView<'_>, end: usize) -> String {
    // `end` bytes fit every ASCII cell exactly; wide clusters and combining extras may grow.
    let mut text = String::with_capacity(end);
    for cell in &row.cells[..end] {
        if cell.width == 0 {
            // Wide-glyph spacer: the wide cluster already advanced two columns.
            continue;
        }
        let hidden = cell.attrs.hidden();
        let mut ch = cell.ch;
        if ch.is_control() || hidden {
            ch = ' ';
        }
        text.push(ch);
        if !hidden {
            text.extend(&cell.extras[..usize::from(cell.extras_len)]);
        }
    }
    text
}

fn paint_backgrounds(
    row: &RowView<'_>,
    appearance: &Appearance,
    metrics: Metrics,
    end: usize,
) -> Vec<([f32; 4], Color)> {
    let mut rects = Vec::with_capacity(4);
    let mut run: Option<(usize, Color)> = None;

    for (col, cell) in row.cells.iter().enumerate() {
        // Nothing past the last visible cell can start a run: stop once the open run, if
        // any, has been closed. A blank row leaves the loop immediately.
        if run.is_none() && col >= end {
            break;
        }
        if cell.width == 0 {
            continue;
        }
        let bg = if cell.attrs.reverse() {
            fg_color(appearance, cell.fg)
        } else {
            bg_color(appearance, cell.bg)
        };
        let visible = bg != appearance.background;
        match run {
            Some((_start, color)) if visible && color == bg => {}
            Some((start, color)) => {
                rects.push((rect(start, col, metrics), color));
                run = visible.then_some((col, bg));
            }
            None if visible => run = Some((col, bg)),
            None => {}
        }
    }
    if let Some((start, color)) = run {
        rects.push((rect(start, row.cells.len(), metrics), color));
    }
    rects
}

fn rect(start: usize, end: usize, metrics: Metrics) -> [f32; 4] {
    [
        start as f32 * metrics.cell_w,
        0.0,
        (end - start) as f32 * metrics.cell_w,
        metrics.line_h,
    ]
}

/// 8-bit sRGB to linear, tabulated once for all 256 channel values.
///
/// `appearance::srgb` evaluates a `powf(2.4)` per channel, and truecolor cells paid it for
/// every cell, channel and repainted row. The table is filled with that same function, so
/// every lookup returns the identical value and painted colours do not change.
fn srgb_table() -> &'static [f32; 256] {
    static TABLE: OnceLock<[f32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        std::array::from_fn(|value| {
            let channel = u8::try_from(value).expect("a table index is one 8-bit channel");
            srgb(Rgb::new(channel, channel, channel)).r
        })
    })
}

/// Rune colour for an 8-bit sRGB triple, resolved through the table.
fn rgb(r: u8, g: u8, b: u8) -> Color {
    let table = srgb_table();
    Color {
        r: table[usize::from(r)],
        g: table[usize::from(g)],
        b: table[usize::from(b)],
        a: 1.0,
    }
}

/// `Appearance::fg` with truecolor channels taken from the table.
fn fg_color(appearance: &Appearance, colour: TermColor) -> Color {
    match colour {
        TermColor::Rgb(r, g, b) => rgb(r, g, b),
        other => appearance.fg(other),
    }
}

/// `Appearance::bg` with truecolor channels taken from the table.
fn bg_color(appearance: &Appearance, colour: TermColor) -> Color {
    match colour {
        TermColor::Rgb(r, g, b) => rgb(r, g, b),
        other => appearance.bg(other),
    }
}

/// `Appearance::term` with truecolor channels taken from the table.
fn term_color(appearance: &Appearance, colour: TermColor) -> Color {
    match colour {
        TermColor::Rgb(r, g, b) => rgb(r, g, b),
        other => appearance.term(other),
    }
}

/// Style of one run of cells; spans are emitted only when it differs from the row default.
#[derive(Clone, Copy, PartialEq)]
struct RunStyle {
    fg: Color,
    bold: bool,
    italic: bool,
    underline: Option<Color>,
}

impl RunStyle {
    fn of(cell: &CellView, appearance: &Appearance) -> Self {
        let mut fg = if cell.attrs.reverse() {
            bg_color(appearance, cell.bg)
        } else {
            fg_color(appearance, cell.fg)
        };
        if cell.attrs.dim() {
            fg = fg.brightness(0.65);
        }
        if cell.attrs.hidden() {
            fg = appearance.background;
        }
        let underline = match cell.attrs.underline() {
            UnderlineStyle::None => None,
            _ => Some(if cell.underline_color == TermColor::Default {
                fg
            } else {
                term_color(appearance, cell.underline_color)
            }),
        };
        // TODO(terminal): blink and strikethrough have no Rune span attribute yet.
        Self {
            fg,
            bold: cell.attrs.bold(),
            italic: cell.attrs.italic(),
            underline,
        }
    }
}

fn paint_spans(
    row: &RowView<'_>,
    appearance: &Appearance,
    end: usize,
    selected: Range<usize>,
    highlights: &[(Range<usize>, bool)],
) -> Vec<Span> {
    const INITIAL_SPANS: usize = 4;
    let mut spans = Vec::with_capacity(INITIAL_SPANS);
    let mut run: Option<(usize, RunStyle)> = None;
    let mut offset = 0usize;
    let mut hl = 0usize;

    for (col, cell) in row.cells[..end].iter().enumerate() {
        if cell.width == 0 {
            continue;
        }
        let start = offset;
        // Mirror paint_text exactly: hidden and control cells become one space, and hidden
        // cells drop their combining extras.
        let hidden = cell.attrs.hidden();
        let ch = if cell.ch.is_control() || hidden {
            ' '
        } else {
            cell.ch
        };
        offset += ch.len_utf8();
        if !hidden {
            for extra in &cell.extras[..usize::from(cell.extras_len)] {
                offset += extra.len_utf8();
            }
        }

        let mut style = RunStyle::of(cell, appearance);
        // OSC 8 cells are underlined, inside the run loop that already
        // walks this row: one compare per cell, no extra scan.
        if cell.link != LinkId::NONE && style.underline.is_none() {
            style.underline = Some(style.fg);
        }
        if selected.contains(&col) {
            style.fg = appearance.selection_text;
            style.underline = style.underline.map(|_| style.fg);
        }
        // Highlights arrive sorted and non-overlapping (search_columns
        // splits grid-ordered matches per row), so one advancing pointer
        // replaces a full scan of every range per cell.
        while hl < highlights.len() && highlights[hl].0.end <= col {
            hl += 1;
        }
        if hl < highlights.len() && highlights[hl].0.contains(&col) {
            style.fg = if highlights[hl].1 {
                appearance.background
            } else {
                appearance.selection_text
            };
            style.underline = style.underline.map(|_| style.fg);
        }
        match run {
            Some((_, current)) if current == style => {}
            Some((run_start, current)) => {
                push_span(&mut spans, run_start, start, current, appearance.foreground);
                // Only estimate dense rows once the initial allocation fills.
                // Sparse prompts pay no extra scan, and the hint never affects styling.
                if spans.len() == INITIAL_SPANS && spans.capacity() == INITIAL_SPANS {
                    let changes = row.cells[..end]
                        .windows(2)
                        .filter(|pair| pair[1].width != 0 && pair[0].fg != pair[1].fg)
                        .count();
                    spans.reserve((changes + 1).saturating_sub(spans.len()).max(1));
                }
                run = Some((start, style));
            }
            None => run = Some((start, style)),
        }
    }
    if let Some((start, style)) = run {
        push_span(&mut spans, start, offset, style, appearance.foreground);
    }
    spans
}

fn visible_end(cells: &[CellView]) -> usize {
    cells
        .iter()
        .rposition(|cell| {
            cell.width != 0 && (cell.ch != ' ' || cell.extras_len != 0 || !unstyled(cell))
        })
        .map_or(0, |index| index + 1)
}

fn push_span(spans: &mut Vec<Span>, start: usize, end: usize, style: RunStyle, base_fg: Color) {
    if start >= end {
        return;
    }
    if style.fg == base_fg && !style.bold && !style.italic && style.underline.is_none() {
        return;
    }
    let mut span = Span::new(start, end).color(style.fg);
    if style.bold {
        span = span.weight(600.0);
    }
    if style.italic {
        span = span.italic();
    }
    if let Some(color) = style.underline {
        span = span.underline(color);
    }
    spans.push(span);
}

fn cursor_memo(
    buffer: &ViewBuffer,
    cursor: CursorView,
    appearance: &Appearance,
    metrics: Metrics,
    blink_on: bool,
    pane: Option<cacharrito_core::PaneId>,
) -> El {
    let visible = cursor.visible && blink_on && cursor.row < buffer.row_count();
    let cell = buffer.cell(cursor.row, cursor.col);
    let version = (
        cursor.row,
        cursor.col,
        cursor.shape as u8,
        visible,
        appearance.revision,
        metrics.cell_w.to_bits(),
        metrics.line_h.to_bits(),
        cell.map(|cell| cell.ch),
        buffer.row(cursor.row).map(|row| row.generation),
    );
    // Keyed per pane: two panes can show a cursor at the same cell.
    let id = format!(
        "cacharrito.term.cursor.{}",
        pane.map(|p| p.value()).unwrap_or(u64::MAX)
    );
    memo(id, version, move || {
        cursor_el(buffer, cursor, appearance, metrics, visible)
    })
}

fn cursor_el(
    buffer: &ViewBuffer,
    cursor: CursorView,
    appearance: &Appearance,
    metrics: Metrics,
    visible: bool,
) -> El {
    if !visible {
        return el();
    }
    let x = cursor.col as f32 * metrics.cell_w;
    let y = cursor.row as f32 * metrics.line_h;
    let glyph = buffer
        .cell(cursor.row, cursor.col)
        .map(|cell| {
            if cell.width == 0 || cell.attrs.hidden() {
                ' '
            } else {
                cell.ch
            }
        })
        .filter(|ch| !ch.is_control())
        .unwrap_or(' ');

    match cursor.shape {
        CursorShape::Bar => el()
            .absolute(x, y)
            .w(2.0)
            .h(metrics.line_h)
            .fill(appearance.cursor),
        CursorShape::Underline => el()
            .absolute(x, y + metrics.line_h - 2.0)
            .w(metrics.cell_w)
            .h(2.0)
            .fill(appearance.cursor),
        CursorShape::HollowBlock => el()
            .absolute(x, y)
            .w(metrics.cell_w)
            .h(metrics.line_h)
            .border(1.0, appearance.cursor)
            .child(
                text(glyph)
                    .font(appearance.font)
                    .color(appearance.foreground),
            ),
        CursorShape::Block => el()
            .absolute(x, y)
            .w(metrics.cell_w)
            .h(metrics.line_h)
            .fill(appearance.cursor)
            .child(
                text(glyph)
                    .font(appearance.font)
                    .color(appearance.background),
            ),
    }
}

/// Centered empty state shown before a session exists.
pub fn empty_state(messages: Messages, appearance: &Appearance, detail: Option<&str>) -> El {
    let body = TextStyle::new(appearance.font.size, 400.0)
        .family(appearance.font.family)
        .lh(appearance.font.line_px());
    let title = TextStyle {
        weight: 600.0,
        ..body
    };
    el().w_full().h_full().center().child(
        col()
            .w(460.0)
            .gap(8.0)
            .px(24.0)
            .py(20.0)
            .radius(12.0)
            .fill(appearance.ui.surface)
            .border(1.0, appearance.ui.border)
            .child(el().h(2.0).w(32.0).radius(1.0).fill(appearance.ui.accent))
            .child(
                text(messages.get(Message::TerminalEmptyTitle))
                    .font(title)
                    .color(appearance.ui.text),
            )
            .child(
                text(messages.get(Message::TerminalEmptyHint))
                    .font(body)
                    .color(appearance.ui.text_muted),
            )
            .child(match detail {
                Some(detail) => text(detail).font(body).color(appearance.ui.text_muted),
                None => el(),
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use cacharrito_config::{CacharritoConfig, TermTheme};
    use cacharrito_core::{CursorView, FrameDamage, ScreenView, TermSize, ViewBuffer};

    #[test]
    fn metrics_use_the_monospace_reference() {
        let style = TextStyle::new(11.5, 400.0).family(rune::Family::SystemMono);
        let m = rune::text::advance("M", style);
        let space = rune::text::advance(" ", style);
        let (metrics, resolved) = Metrics::measure_checked(style);
        assert!(resolved);
        assert!(metrics.cell_w > 1.0);
        assert_eq!(metrics.cell_w, cell_advance(m, space));
        assert_eq!(metrics.line_h, style.line_px().max(1.0));
    }

    #[test]
    fn provisional_sans_fallback_is_reported_unresolved() {
        let sans = TextStyle::new(14.0, 400.0).family(rune::Family::Sans);
        let (metrics, resolved) = Metrics::measure_checked(sans);
        assert!(!resolved, "a proportional face is not a resolved grid face");
        assert!(metrics.cell_w > 1.0);

        let mono = TextStyle::new(14.0, 400.0).family(rune::Family::SystemMono);
        let (mono_metrics, resolved) = Metrics::measure_checked(mono);
        assert!(resolved);
        assert!(mono_metrics.cell_w > 1.0);
        assert!(mono_metrics.cell_w < metrics.cell_w);
    }

    #[test]
    fn wide_and_combining_cells_keep_span_offsets_on_char_boundaries() {
        let mut combining = CellView {
            ch: 'e',
            ..CellView::default()
        };
        combining.extras[0] = '\u{301}';
        combining.extras_len = 1;
        let cells = [
            CellView {
                ch: 'a',
                fg: TermColor::Indexed(1),
                ..CellView::default()
            },
            CellView {
                ch: '界',
                width: 2,
                ..CellView::default()
            },
            CellView {
                ch: ' ',
                width: 0,
                ..CellView::default()
            },
            combining,
        ];
        let screen = ScreenView {
            size: TermSize::new(4, 1),
            cursor: CursorView::default(),
            cells: &cells,
        };
        let mut buffer = ViewBuffer::with_size(TermSize::new(4, 1));
        buffer.update_from_view(&screen, &FrameDamage::whole());
        let row = buffer.row(0).expect("one row");
        let appearance =
            Appearance::from_config(&CacharritoConfig::default(), &TermTheme::default());
        let painted = paint_row(
            &row,
            &appearance,
            Metrics {
                cell_w: 8.0,
                line_h: 14.0,
            },
        );

        assert_eq!(painted.text, "a界e\u{301}");
        for span in &painted.spans {
            assert!(painted.text.is_char_boundary(span.start as usize));
            assert!(painted.text.is_char_boundary(span.end as usize));
        }
    }

    fn default_appearance() -> Appearance {
        Appearance::from_config(&CacharritoConfig::default(), &TermTheme::default())
    }

    fn test_metrics() -> Metrics {
        Metrics {
            cell_w: 8.0,
            line_h: 14.0,
        }
    }

    fn buffer_from_cells(cells: &[CellView]) -> ViewBuffer {
        let size = TermSize::new(cells.len() as u16, 1);
        let screen = ScreenView {
            size,
            cursor: CursorView::default(),
            cells,
        };
        let mut buffer = ViewBuffer::with_size(size);
        buffer.update_from_view(&screen, &FrameDamage::whole());
        buffer
    }

    #[test]
    fn blank_row_paints_no_text_spans_or_backgrounds() {
        let buffer = ViewBuffer::with_size(TermSize::new(200, 1));
        let row = buffer.row(0).expect("one row");
        let painted = paint_row(&row, &default_appearance(), test_metrics());
        assert!(
            painted.text.is_empty(),
            "blank row painted {:?}",
            painted.text
        );
        assert!(painted.spans.is_empty());
        assert!(painted.backgrounds.is_empty());
    }

    #[test]
    fn trailing_default_cells_are_not_painted() {
        let cells = [
            CellView {
                ch: 'a',
                ..CellView::default()
            },
            CellView {
                ch: 'b',
                fg: TermColor::Indexed(1),
                ..CellView::default()
            },
            CellView::default(),
            CellView::default(),
        ];
        let buffer = buffer_from_cells(&cells);
        let row = buffer.row(0).expect("one row");
        let painted = paint_row(&row, &default_appearance(), test_metrics());
        assert_eq!(painted.text, "ab");
        for span in &painted.spans {
            assert!(span.end as usize <= painted.text.len());
        }
    }

    #[test]
    fn trailing_wide_glyph_background_covers_its_spacer() {
        let cells = [
            CellView {
                ch: '界',
                width: 2,
                bg: TermColor::Rgb(255, 0, 0),
                ..CellView::default()
            },
            CellView {
                width: 0,
                ..CellView::default()
            },
            CellView::default(),
            CellView::default(),
        ];
        let buffer = buffer_from_cells(&cells);
        let row = buffer.row(0).expect("one row");
        let painted = paint_row(&row, &default_appearance(), test_metrics());
        assert_eq!(painted.backgrounds.len(), 1);
        assert_eq!(painted.backgrounds[0].0[2], 2.0 * test_metrics().cell_w);
    }

    #[test]
    fn srgb_table_matches_the_reference_conversion() {
        for value in 0..=255u8 {
            assert_eq!(
                srgb_table()[usize::from(value)],
                srgb(Rgb::new(value, value, value)).r,
                "channel {value}"
            );
        }
    }

    #[test]
    fn truecolor_cells_resolve_to_the_same_colour_as_appearance() {
        let appearance = default_appearance();
        for colour in [
            TermColor::Rgb(0, 0, 0),
            TermColor::Rgb(1, 2, 3),
            TermColor::Rgb(255, 128, 64),
            TermColor::Rgb(0x12, 0x34, 0x56),
        ] {
            assert_eq!(fg_color(&appearance, colour), appearance.fg(colour));
            assert_eq!(bg_color(&appearance, colour), appearance.bg(colour));
            assert_eq!(term_color(&appearance, colour), appearance.term(colour));
        }
    }

    #[test]
    #[ignore = "release-only diagnostic; run with --nocapture"]
    fn row_projection_probe() {
        use std::hint::black_box;
        let appearance = default_appearance();
        for case in ["blank", "ascii", "styled"] {
            let mut cells = [CellView::default(); 200];
            for (i, cell) in cells.iter_mut().enumerate() {
                if case != "blank" {
                    cell.ch = 'x';
                }
                if case == "styled" {
                    cell.fg = TermColor::Indexed((i % 16) as u8);
                    cell.bg = TermColor::Indexed((i / 4) as u8);
                }
            }
            let buffer = buffer_from_cells(&cells);
            let row = buffer.row(0).expect("one row");
            let sample = paint_row(&row, &appearance, test_metrics());
            let bytes = sample.text.capacity()
                + sample.spans.capacity() * size_of::<Span>()
                + sample.backgrounds.capacity() * size_of::<([f32; 4], Color)>();
            let start = std::time::Instant::now();
            for _ in 0..50_000 {
                black_box(paint_row(black_box(&row), &appearance, test_metrics()));
            }
            println!("{case} {bytes} {}", start.elapsed().as_nanos());
        }
    }
}
