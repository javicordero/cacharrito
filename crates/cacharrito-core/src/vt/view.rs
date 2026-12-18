//! Mapping from the engine grid to Cacharrito's render model.
//!
//! The fast path is [`render_rows`]: it rebuilds only the rows a [`ViewBuffer`]
//! marks dirty and writes into the buffer's reused per-row allocations. The
//! `cells`/`cursor` helpers are the whole-grid path used by the current
//! `ScreenView` implementation. Scroll, selection, search, hyperlink and
//! history mappings are provided here for the `VtEmulator` accessors that
//! `engine.rs` still has to forward.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Direction, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::{Cell, Flags, Hyperlink as CellHyperlink};
use alacritty_terminal::term::{Term, TermMode};
use alacritty_terminal::vte::ansi::{self, CursorShape as VteCursorShape};
use std::collections::VecDeque;

use crate::{
    CELL_EXTRAS, CellAttrs, CellView, Color, CursorShape, CursorView, GridPoint, HistoryUsage,
    Hyperlink, LinkId, ScrollCommand, ScrollPosition, SearchDirection, SearchMatch,
    SelectionCommand, SelectionKind, SelectionRange, SelectionSide, TermSize, UnderlineStyle,
    ViewBuffer,
};

use super::SearchQuery;

/// Visible cells, row-major, `cols * rows` entries.
pub(crate) fn cells<T: EventListener>(term: &Term<T>, size: TermSize) -> Vec<CellView> {
    let cols = usize::from(size.cols);
    let rows = usize::from(size.rows);
    let grid = term.grid();

    let mut cells = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        let line = viewport_line(term, row);
        for col in 0..cols {
            cells.push(cell_view(&grid[line][Column(col)]));
        }
    }
    cells
}

/// Grid line displayed at viewport `row`.
///
/// The engine indexes rows from the top of the screen (`Line(0)`) regardless
/// of the scroll position, so the displayed line is `row - display_offset`:
/// negative lines are scrollback. Clamping to the topmost line keeps the
/// index valid when the offset and the history size disagree (the alternate
/// screen has no history).
fn viewport_line<T>(term: &Term<T>, row: usize) -> Line {
    let offset = term.grid().display_offset() as i32;
    let line = row as i32 - offset;
    Line(line.max(term.topmost_line().0))
}

/// Fill the dirty rows of `buffer` from the engine viewport.
///
/// Clean rows keep their previous cells and generation, so a frame that only
/// touched one row copies one row. `buffer` must have been resized to the
/// emulator's grid; rows or columns beyond the engine are left untouched.
pub(crate) fn render_rows<T: EventListener>(term: &Term<T>, buffer: &mut ViewBuffer) {
    let grid = term.grid();
    let cols = usize::from(buffer.size().cols).min(grid.columns());
    let rows = usize::from(buffer.size().rows).min(grid.screen_lines());

    for row in 0..rows {
        if !buffer.row_dirty(row) {
            continue;
        }
        let line = viewport_line(term, row);
        let Some((cells, links)) = buffer.row_parts_mut(row) else {
            continue;
        };
        links.clear();
        // Keep the last public link and compare it against the engine link
        // before rebuilding the URI strings: a row of identical links must
        // not allocate once per cell.
        let mut last_link: Option<(Hyperlink, LinkId)> = None;
        for (col, cell) in cells.iter_mut().enumerate().take(cols) {
            let engine_cell = &grid[line][Column(col)];
            *cell = cell_view(engine_cell);
            if let Some(link) = engine_cell.hyperlink() {
                cell.link = match &last_link {
                    Some((cached, id)) if public_link_matches(cached, &link) => *id,
                    _ => {
                        let public = public_hyperlink(&link);
                        let interned = links.intern(&public);
                        last_link = Some((public, interned));
                        interned
                    }
                };
            }
        }
        // Cells beyond the engine width keep no stale link ids.
        for cell in &mut cells[cols..] {
            *cell = CellView::default();
        }
        buffer.finish_row(row);
    }
}

/// Cursor position, shape and visibility in viewport coordinates.
///
/// Reads the grid cursor directly instead of going through
/// `Term::renderable_content`, which also builds the display iterator and
/// resolves the selection range as if the whole grid were about to be drawn.
pub(crate) fn cursor<T: EventListener>(term: &Term<T>, size: TermSize) -> CursorView {
    let grid = term.grid();
    let mode = *term.mode();
    let vi_mode = mode.contains(TermMode::VI);
    let mut point = if vi_mode {
        term.vi_mode_cursor.point
    } else {
        grid.cursor.point
    };
    if grid[point].flags.contains(Flags::WIDE_CHAR_SPACER) {
        point.column -= 1;
    }

    // Same precedence as `RenderableCursor`: hidden while the terminal hides
    // it outside vi mode, otherwise the configured style.
    let shape = if !vi_mode && !mode.contains(TermMode::SHOW_CURSOR) {
        VteCursorShape::Hidden
    } else {
        term.cursor_style().shape
    };

    let rows = usize::from(size.rows);
    let cols = usize::from(size.cols).max(1);
    let row = (point.line.0 + grid.display_offset() as i32).max(0) as usize;
    let in_view = row < rows;
    let row = row.min(rows.saturating_sub(1));
    let col = point.column.0.min(cols - 1);
    let hidden = shape == VteCursorShape::Hidden;

    CursorView {
        row,
        col,
        shape: cursor_shape(shape),
        visible: in_view && !hidden && mode.contains(TermMode::SHOW_CURSOR),
    }
}

fn cursor_shape(shape: VteCursorShape) -> CursorShape {
    match shape {
        VteCursorShape::Block | VteCursorShape::Hidden => CursorShape::Block,
        VteCursorShape::Underline => CursorShape::Underline,
        VteCursorShape::Beam => CursorShape::Bar,
        VteCursorShape::HollowBlock => CursorShape::HollowBlock,
    }
}

/// One engine cell as the UI sees it.
///
/// Wide cells keep their glyph with `width == 2`; the trailing spacer, and
/// the leading spacer written when a wide glyph does not fit, become
/// `width == 0` cells without a glyph. Their colors and attributes still
/// describe the columns they occupy, so a renderer can paint the background
/// but must not draw a glyph or an underline for them.
pub(crate) fn cell_view(cell: &Cell) -> CellView {
    let flags = cell.flags;
    let width = if flags.contains(Flags::WIDE_CHAR) {
        2
    } else if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
        0
    } else {
        1
    };

    let mut view = CellView {
        ch: cell.c,
        fg: color(cell.fg),
        bg: color(cell.bg),
        underline_color: cell.underline_color().map(color).unwrap_or(Color::Default),
        attrs: attrs(flags),
        width,
        ..CellView::default()
    };

    let mut extras_len = 0;
    if let Some(extras) = cell.zerowidth() {
        for (slot, ch) in view.extras.iter_mut().zip(extras.iter().take(CELL_EXTRAS)) {
            *slot = *ch;
            extras_len += 1;
        }
    }
    view.extras_len = extras_len as u8;

    view
}

/// ANSI palette entries stay indexed; theme colors become [`Color::Default`].
pub(crate) fn color(color: ansi::Color) -> Color {
    match color {
        ansi::Color::Named(named) => match named as usize {
            0..=15 => Color::Indexed(named as u8),
            _ => Color::Default,
        },
        ansi::Color::Spec(rgb) => Color::Rgb(rgb.r, rgb.g, rgb.b),
        ansi::Color::Indexed(index) => Color::Indexed(index),
    }
}

/// SGR attributes from the engine flags.
///
/// The engine keeps at most one underline flag, so the priority below only
/// matters for a malformed combination. Blink is not tracked by the engine.
pub(crate) fn attrs(flags: Flags) -> CellAttrs {
    let mut attrs = CellAttrs::empty();
    for (flag, attr) in [
        (Flags::BOLD, CellAttrs::BOLD),
        (Flags::DIM, CellAttrs::DIM),
        (Flags::ITALIC, CellAttrs::ITALIC),
        (Flags::INVERSE, CellAttrs::REVERSE),
        (Flags::HIDDEN, CellAttrs::HIDDEN),
        (Flags::STRIKEOUT, CellAttrs::STRIKETHROUGH),
    ] {
        if flags.contains(flag) {
            attrs = attrs.union(attr);
        }
    }

    let style = if flags.contains(Flags::UNDERCURL) {
        UnderlineStyle::Curly
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        UnderlineStyle::Dashed
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        UnderlineStyle::Dotted
    } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
        UnderlineStyle::Double
    } else if flags.contains(Flags::UNDERLINE) {
        UnderlineStyle::Single
    } else {
        UnderlineStyle::None
    };
    attrs.with_underline(style)
}

fn point(point: GridPoint) -> Point {
    Point::new(Line(point.line), Column(point.col))
}

fn grid_point(point: Point) -> GridPoint {
    GridPoint {
        line: point.line.0,
        col: point.column.0,
    }
}

/// Grid point of the engine cursor, independent of the viewport scroll.
pub(crate) fn cursor_point<T>(term: &Term<T>) -> GridPoint {
    let point = term.grid().cursor.point;
    GridPoint {
        line: point.line.0,
        col: point.column.0,
    }
}

/// Current scroll offset of the viewport.
pub(crate) fn scroll_position<T>(term: &Term<T>) -> ScrollPosition {
    let grid = term.grid();
    ScrollPosition::new(grid.display_offset(), grid.history_size())
}

/// Scroll the viewport; the engine marks full damage when the offset changes.
pub(crate) fn scroll<T: EventListener>(term: &mut Term<T>, command: ScrollCommand) {
    let scroll = match command {
        ScrollCommand::Delta(lines) => Scroll::Delta(lines),
        ScrollCommand::PageUp => Scroll::PageUp,
        ScrollCommand::PageDown => Scroll::PageDown,
        ScrollCommand::Top => Scroll::Top,
        ScrollCommand::Bottom => Scroll::Bottom,
    };
    term.scroll_display(scroll);
}

/// Active selection in grid coordinates, if any.
pub(crate) fn selection_range<T>(term: &Term<T>) -> Option<SelectionRange> {
    let range = term.selection.as_ref()?.to_range(term)?;
    Some(SelectionRange {
        start: grid_point(range.start),
        end: grid_point(range.end),
        block: range.is_block,
    })
}

/// Text covered by the active selection.
pub(crate) fn selection_text<T>(term: &Term<T>) -> Option<String> {
    term.selection_to_string()
}

/// Apply one selection command to the engine.
pub(crate) fn apply_selection<T>(term: &mut Term<T>, command: SelectionCommand) {
    match command {
        SelectionCommand::Start { anchor, side, kind } => {
            term.selection = Some(Selection::new(
                selection_type(kind),
                point(anchor),
                selection_side(side),
            ));
        }
        SelectionCommand::Update { point: end, side } => {
            if let Some(selection) = term.selection.as_mut() {
                selection.update(point(end), selection_side(side));
            }
        }
        SelectionCommand::Clear => term.selection = None,
        SelectionCommand::SelectAll => {
            let start = Point::new(term.topmost_line(), Column(0));
            let end = Point::new(term.bottommost_line(), term.last_column());
            let mut selection = Selection::new(SelectionType::Lines, start, Side::Left);
            selection.update(end, Side::Right);
            selection.include_all();
            term.selection = Some(selection);
        }
        SelectionCommand::SelectWord(at) => {
            let mut selection = Selection::new(SelectionType::Semantic, point(at), Side::Left);
            selection.include_all();
            term.selection = Some(selection);
        }
        SelectionCommand::SelectLine(at) => {
            let mut selection = Selection::new(SelectionType::Lines, point(at), Side::Left);
            selection.include_all();
            term.selection = Some(selection);
        }
    }
}

fn selection_side(side: SelectionSide) -> Side {
    match side {
        SelectionSide::Left => Side::Left,
        SelectionSide::Right => Side::Right,
    }
}

fn selection_type(kind: SelectionKind) -> SelectionType {
    match kind {
        SelectionKind::Simple => SelectionType::Simple,
        SelectionKind::Block => SelectionType::Block,
        SelectionKind::Semantic => SelectionType::Semantic,
        SelectionKind::Lines => SelectionType::Lines,
    }
}

/// Next regex match from `origin`, in the given direction.
pub(crate) fn search<T>(
    term: &Term<T>,
    query: &mut SearchQuery,
    origin: GridPoint,
    direction: SearchDirection,
) -> Option<SearchMatch> {
    let (direction, side) = match direction {
        SearchDirection::Forward => (Direction::Right, Side::Right),
        SearchDirection::Backward => (Direction::Left, Side::Left),
    };
    let found = term.search_next(query.regex(), point(origin), direction, side, None)?;
    Some(SearchMatch {
        start: grid_point(*found.start()),
        end: grid_point(*found.end()),
    })
}

/// Every match of `query` from the top of the scrollback, in grid order,
/// bounded by `limit`.
///
/// Walks `search` forward, always advancing strictly past the match it
/// just took, so a zero-width or repeated match cannot loop. A match may
/// span several rows (wrapped text); it is returned as one
/// `SearchMatch` and the caller splits it per row.
pub(crate) fn search_all<T>(
    term: &Term<T>,
    query: &mut SearchQuery,
    limit: usize,
) -> Vec<SearchMatch> {
    let mut matches = Vec::new();
    if limit == 0 {
        return matches;
    }
    // Literal queries take a direct scan (see `search_all_literal`): one
    // streaming pass over the grid instead of a fresh DFA walk per match.
    // It returns `None` for the rare case-fold divergences, which fall
    // through to the engine walk below with identical results.
    if let Some((text, case_insensitive)) = query.literal_text()
        && let Some(found) = search_all_literal(term, text, case_insensitive, limit)
    {
        return found;
    }
    let cols = term.columns();
    let mut origin = GridPoint {
        line: term.topmost_line().0,
        col: 0,
    };
    while matches.len() < limit {
        let Some(found) = search(term, query, origin, SearchDirection::Forward) else {
            break;
        };
        // Advance strictly past this match (inclusive end), wrapping to
        // the next row at the right edge.
        let next = if found.end.col + 1 < cols {
            GridPoint {
                line: found.end.line,
                col: found.end.col + 1,
            }
        } else {
            GridPoint {
                line: found.end.line + 1,
                col: 0,
            }
        };
        if next <= origin {
            break;
        }
        matches.push(found);
        origin = next;
    }
    matches
}

/// Characters whose Unicode simple case folding differs from their
/// lowercase mapping (final sigma, long s, micro sign). The engine DFA
/// applies simple folding, so a case-insensitive direct scan must not
/// guess: when either side carries one of these, `search_all_literal`
/// bails out and the caller falls back to the DFA walk. They are rare
/// in real terminal text, so the fallback keeps results identical
/// without giving up the fast path for ordinary searches.
const FOLD_DIVERGENT: [char; 3] = ['\u{3c2}', '\u{17f}', '\u{b5}'];

/// Every match of a literal query, scanning the grid once.
///
/// Mirrors the engine search fed cell by cell: wide-char spacers are
/// skipped (a wide glyph is fed once, at its leading cell, and a match
/// ending on it ends at its trailing cell), combining extras are not
/// fed, unwrapped line breaks reset the match, and wrapped lines join
/// into one logical line. Matches are non-overlapping, in grid order,
/// bounded by `limit`. Returns `None` when case folding could diverge
/// from the engine (see `FOLD_DIVERGENT`), so the DFA walk takes over.
fn search_all_literal<T>(
    term: &Term<T>,
    text: &str,
    case_insensitive: bool,
    limit: usize,
) -> Option<Vec<SearchMatch>> {
    if case_insensitive && text.chars().any(|ch| FOLD_DIVERGENT.contains(&ch)) {
        return None;
    }
    let pattern: Vec<char> = text.chars().collect();
    if pattern.is_empty() || pattern.len() > 4096 {
        return None;
    }
    let folded: Vec<Option<char>> = pattern.iter().map(|&ch| single_lowercase(ch)).collect();
    // KMP prefix function over the pattern, with the same equality the
    // scan uses (exact, or single-char lowercase reps when insensitive).
    let mut pi = vec![0usize; pattern.len()];
    for i in 1..pattern.len() {
        let mut j = pi[i - 1];
        while j > 0 && !char_eq(pattern[i], pattern[j], folded[j], case_insensitive) {
            j = pi[j - 1];
        }
        if char_eq(pattern[i], pattern[j], folded[j], case_insensitive) {
            j += 1;
        }
        pi[i] = j;
    }

    let grid = term.grid();
    let cols = term.columns();
    let mut matches = Vec::new();
    let mut state = 0usize;
    // Start points of the last `pattern.len()` fed chars on this logical line;
    // at a match they are exactly the matched span.
    let mut recent: VecDeque<GridPoint> = VecDeque::with_capacity(pattern.len() + 1);
    let top = term.topmost_line().0;
    let bottom = term.bottommost_line().0;
    for line in top..=bottom {
        let row = &grid[Line(line)];
        for col in 0..cols {
            let cell = &row[Column(col)];
            if cell
                .flags
                .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
            {
                continue;
            }
            let ch = cell.c;
            if case_insensitive && FOLD_DIVERGENT.contains(&ch) {
                return None;
            }
            loop {
                if char_eq(ch, pattern[state], folded[state], case_insensitive) {
                    state += 1;
                    break;
                }
                if state == 0 {
                    break;
                }
                state = pi[state - 1];
            }
            recent.push_back(GridPoint { line, col });
            if recent.len() > pattern.len() {
                recent.pop_front();
            }
            if state == pattern.len() {
                let mstart = *recent.front().expect("match chars are recent");
                // The match ends on the current char (its trailing cell
                // when it is wide).
                let mend = GridPoint {
                    line,
                    col: col + usize::from(cell.flags.contains(Flags::WIDE_CHAR)),
                };
                matches.push(SearchMatch {
                    start: mstart,
                    end: mend,
                });
                if matches.len() >= limit {
                    return Some(matches);
                }
                // Non-overlapping, like the DFA walk advancing past the end.
                state = 0;
                recent.clear();
            }
        }
        let wrapped = cols > 0 && row[Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        if !wrapped {
            state = 0;
            recent.clear();
        }
    }
    // The engine iterator reports one extra blank cell just past the
    // bottommost line, which a single-space search matches at
    // (bottom + 1, 0). Replicate that quirk so match counts and
    // navigation stay identical to the DFA walk.
    if pattern == [' '] && matches.len() < limit {
        let line = bottom + 1;
        matches.push(SearchMatch {
            start: GridPoint { line, col: 0 },
            end: GridPoint { line, col: 0 },
        });
    }
    Some(matches)
}

/// The single lowercase mapping of `ch`, or `None` when it expands to
/// several characters (e.g. U+0130).
fn single_lowercase(ch: char) -> Option<char> {
    if ch.is_ascii() {
        return Some(ch.to_ascii_lowercase());
    }
    let mut iter = ch.to_lowercase();
    let first = iter.next()?;
    if iter.next().is_some() {
        None
    } else {
        Some(first)
    }
}

/// Pattern-side equality for the direct scan: exact, or folded equality
/// for a case-insensitive search. `pat_fold` is `single_lowercase` of the
/// pattern char, precomputed by the caller.
fn char_eq(text_ch: char, pat_ch: char, pat_fold: Option<char>, case_insensitive: bool) -> bool {
    if text_ch == pat_ch {
        return true;
    }
    if !case_insensitive {
        return false;
    }
    if text_ch.is_ascii() && pat_ch.is_ascii() {
        return text_ch.eq_ignore_ascii_case(&pat_ch);
    }
    match (single_lowercase(text_ch), pat_fold) {
        (Some(a), Some(b)) => a == b,
        _ => text_ch.to_lowercase().eq(pat_ch.to_lowercase()),
    }
}

/// Scroll so `target` becomes visible, bringing it to the top row when it
/// is outside the viewport. No-op when it is already on screen.
pub(crate) fn scroll_to<T: EventListener>(term: &mut Term<T>, target: GridPoint) {
    let offset = term.grid().display_offset() as i32;
    let rows = term.screen_lines() as i32;
    let visible_top = -offset;
    if target.line >= visible_top && target.line < visible_top + rows {
        return;
    }
    let history = term.grid().history_size() as i32;
    let desired = (-target.line).clamp(0, history);
    let delta = desired - offset;
    if delta != 0 {
        term.scroll_display(Scroll::Delta(delta));
    }
}

/// Engine hyperlink covering one grid point, if any.
fn cell_hyperlink_at<T>(term: &Term<T>, point: GridPoint) -> Option<CellHyperlink> {
    let grid = term.grid();
    if point.col >= grid.columns()
        || point.line < term.topmost_line().0
        || point.line > term.bottommost_line().0
    {
        return None;
    }
    grid[Point::new(Line(point.line), Column(point.col))].hyperlink()
}

/// Hyperlink covering one grid point, if any.
pub(crate) fn hyperlink_at<T>(term: &Term<T>, point: GridPoint) -> Option<Hyperlink> {
    cell_hyperlink_at(term, point).map(|link| public_hyperlink(&link))
}

/// Refresh the hyperlink cached for the cursor position.
///
/// Returns true when the public value changed. The engine link is compared
/// with the cached strings first, so an unchanged link allocates nothing.
pub(crate) fn update_cursor_link<T: EventListener>(
    term: &Term<T>,
    point: GridPoint,
    cached: &mut Option<Hyperlink>,
) -> bool {
    match cell_hyperlink_at(term, point) {
        Some(link) => {
            if cached
                .as_ref()
                .is_some_and(|current| public_link_matches(current, &link))
            {
                return false;
            }
            *cached = Some(public_hyperlink(&link));
            true
        }
        None => cached.take().is_some(),
    }
}

/// True when `cached` is the public value of the engine `link`.
///
/// Mirrors [`public_hyperlink`] without building the strings, so repeated
/// cells can reuse the interned link id.
fn public_link_matches(cached: &Hyperlink, link: &CellHyperlink) -> bool {
    let raw_id = link.id();
    let id_matches = if raw_id.ends_with("_alacritty") {
        cached.id.is_none()
    } else {
        cached.id.as_deref() == Some(raw_id)
    };
    id_matches && cached.uri == link.uri()
}

/// Cacharrito hyperlink from an engine cell hyperlink.
///
/// The engine generates `<n>_alacritty` ids when the application gave none;
/// those are reported as `id: None`.
fn public_hyperlink(link: &CellHyperlink) -> Hyperlink {
    let id = link.id();
    Hyperlink {
        id: (!id.ends_with("_alacritty")).then(|| id.to_owned()),
        uri: link.uri().to_owned(),
    }
}

/// Scrollback lines, cells and approximate bytes.
pub(crate) fn history_usage<T>(term: &Term<T>) -> HistoryUsage {
    let lines = term.history_size();
    let columns = term.columns();
    HistoryUsage {
        lines,
        cells: lines.saturating_mul(columns),
        bytes: super::history_bytes(lines, columns),
    }
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    use super::*;
    use crate::{FrameDamage, RowDamage, SelectionSide};

    struct TestSize {
        cols: usize,
        rows: usize,
    }

    impl Dimensions for TestSize {
        fn total_lines(&self) -> usize {
            self.rows
        }

        fn screen_lines(&self) -> usize {
            self.rows
        }

        fn columns(&self) -> usize {
            self.cols
        }
    }

    fn term(cols: u16, rows: u16) -> Term<VoidListener> {
        Term::new(
            Config::default(),
            &TestSize {
                cols: usize::from(cols),
                rows: usize::from(rows),
            },
            VoidListener,
        )
    }

    fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) {
        let mut processor: Processor = Processor::new();
        processor.advance(term, bytes);
    }

    fn view(term: &Term<VoidListener>, cols: u16, rows: u16) -> Vec<CellView> {
        cells(term, TermSize::new(cols, rows))
    }

    fn text_rows(cells: &[CellView], cols: usize, rows: usize) -> Vec<String> {
        (0..rows)
            .map(|row| {
                cells[row * cols..(row + 1) * cols]
                    .iter()
                    .map(|cell| cell.ch)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect()
    }

    #[test]
    fn wide_cells_take_two_columns_and_spacers_none() {
        let mut term = term(6, 2);
        feed(&mut term, "a漢b".as_bytes());
        let cells = view(&term, 6, 2);
        assert_eq!(cells[0].width, 1);
        assert_eq!(cells[1].width, 2);
        assert_eq!(cells[2].width, 0);
        assert_eq!(cells[3].width, 1);
        assert!(cells[1].is_wide());
        assert!(cells[2].is_spacer());
        assert_eq!(cells[2].ch, ' ');
        assert_eq!(cells[1].ch, '漢');
    }

    #[test]
    fn wide_glyphs_are_followed_by_their_spacer() {
        let mut term = term(3, 2);
        feed(&mut term, "ab漢".as_bytes());
        let cells = view(&term, 3, 2);

        for row in 0..2 {
            let line = &cells[row * 3..row * 3 + 3];
            let covered: u8 = line.iter().map(|cell| cell.width).sum();
            assert!(covered <= 3, "row {row} covers {covered} columns");
            for (col, cell) in line.iter().enumerate() {
                if cell.width == 2 {
                    assert!(col + 1 < line.len(), "wide glyph at the last column");
                    assert_eq!(line[col + 1].width, 0, "wide glyph without trailing spacer");
                }
            }
        }

        assert_eq!(cells[2].width, 0, "leading spacer at the end of row 0");
        assert_eq!(cells[3].width, 2, "wide glyph starts row 1");
        assert_eq!(cells[4].width, 0);
    }

    #[test]
    fn zero_width_extras_ride_along() {
        let mut term = term(4, 1);
        feed(&mut term, "e\u{301}x".as_bytes());
        let cells = view(&term, 4, 1);
        assert_eq!(cells[0].extras_len, 1);
        assert_eq!(cells[0].cluster().collect::<String>(), "e\u{301}");
        assert_eq!(cells[1].extras_len, 0);
    }

    #[test]
    fn underline_keeps_style_and_color() {
        let mut term = term(4, 1);
        feed(&mut term, b"\x1b[4m\x1b[58;5;3mX");
        let cells = view(&term, 4, 1);
        assert_eq!(cells[0].attrs.underline(), UnderlineStyle::Single);
        assert_eq!(cells[0].underline_color, Color::Indexed(3));

        // SGR 21 is "bold off" in vte; double underline is the colon form 4:2.
        feed(&mut term, b"\x1b[4:2mY");
        let cells = view(&term, 4, 1);
        assert_eq!(cells[1].attrs.underline(), UnderlineStyle::Double);
    }

    #[test]
    fn hyperlinks_are_interned_per_row() {
        let mut term = term(8, 1);
        feed(
            &mut term,
            b"\x1b]8;;https://example.com\x1b\\ab\x1b]8;;\x1b\\c",
        );
        let mut buffer = ViewBuffer::with_size(TermSize::new(8, 1));
        render_rows(&term, &mut buffer);

        let row = buffer.row(0).unwrap();
        let first = row.cell(0).unwrap().link;
        let second = row.cell(1).unwrap().link;
        let third = row.cell(2).unwrap().link;
        assert!(!first.is_none());
        assert_eq!(first, second);
        assert!(third.is_none());
        assert_eq!(row.link(first).unwrap().uri, "https://example.com");
        assert_eq!(row.link(first).unwrap().id, None);
    }

    #[test]
    fn only_dirty_rows_are_rebuilt_and_allocations_are_reused() {
        let mut term = term(8, 2);
        feed(&mut term, b"top");
        let mut buffer = ViewBuffer::with_size(TermSize::new(8, 2));
        render_rows(&term, &mut buffer);

        let pointer = buffer.row(0).unwrap().cells.as_ptr();
        let generation = buffer.row(0).unwrap().generation;

        // Change row 0 in the engine, but only invalidate row 1.
        feed(&mut term, b"\x1b[1;1HXY");
        buffer.invalidate(&FrameDamage {
            rows: vec![RowDamage {
                row: 1,
                left: 0,
                right: 0,
            }],
            ..FrameDamage::default()
        });
        render_rows(&term, &mut buffer);

        let row0 = buffer.row(0).unwrap();
        assert_eq!(row0.generation, generation, "row 0 was not invalidated");
        assert_eq!(row0.cells.as_ptr(), pointer, "row 0 allocation is reused");
        assert_eq!(row0.cell(0).unwrap().ch, 't', "row 0 was not re-read");
        assert_ne!(buffer.row(1).unwrap().generation, generation);
        assert!(!buffer.row_dirty(0) && !buffer.row_dirty(1));
    }

    #[test]
    fn full_damage_marks_every_row() {
        let mut buffer = ViewBuffer::with_size(TermSize::new(4, 3));
        let before: Vec<u64> = buffer.rows().map(|row| row.generation).collect();
        buffer.invalidate(&FrameDamage::whole());
        let after: Vec<u64> = buffer.rows().map(|row| row.generation).collect();
        for (row, (old, new)) in before.iter().zip(&after).enumerate() {
            assert!(new > old, "row {row} was not invalidated");
            assert!(buffer.row_dirty(row));
        }
    }

    #[test]
    fn scroll_position_tracks_display_offset() {
        let mut term = term(4, 2);
        feed(&mut term, b"a\r\nb\r\nc\r\nd");
        let position = scroll_position(&term);
        assert_eq!(position.offset(), 0);
        assert!(position.at_bottom());
        assert!(position.max() >= 2);

        scroll(&mut term, ScrollCommand::Top);
        let position = scroll_position(&term);
        assert_eq!(position.offset(), position.max());
        assert!(!position.at_bottom());

        scroll(&mut term, ScrollCommand::Bottom);
        assert!(scroll_position(&term).at_bottom());
    }

    #[test]
    fn history_usage_counts_lines_cells_and_bytes() {
        let mut term = term(4, 2);
        feed(&mut term, b"1\r\n2\r\n3\r\n4\r\n5");
        let usage = history_usage(&term);
        assert!(usage.lines >= 3);
        assert_eq!(usage.cells, usage.lines * 4);
        assert_eq!(usage.bytes, usage.cells * std::mem::size_of::<Cell>());
    }

    #[test]
    fn selection_commands_round_trip_to_text() {
        let mut term = term(11, 1);
        feed(&mut term, b"hello world");
        apply_selection(
            &mut term,
            SelectionCommand::Start {
                anchor: GridPoint { line: 0, col: 0 },
                side: SelectionSide::Left,
                kind: SelectionKind::Simple,
            },
        );
        apply_selection(
            &mut term,
            SelectionCommand::Update {
                point: GridPoint { line: 0, col: 4 },
                side: SelectionSide::Right,
            },
        );

        let range = selection_range(&term).unwrap();
        assert_eq!(range.start, GridPoint { line: 0, col: 0 });
        assert_eq!(range.end, GridPoint { line: 0, col: 4 });
        assert_eq!(selection_text(&term).as_deref(), Some("hello"));

        apply_selection(&mut term, SelectionCommand::Clear);
        assert!(selection_range(&term).is_none());
    }

    #[test]
    fn search_finds_matches_in_both_directions() {
        let mut term = term(11, 2);
        feed(&mut term, b"hello world\r\nhello again");
        let mut query = SearchQuery::new("hello").unwrap();

        let forward = search(
            &term,
            &mut query,
            GridPoint { line: 0, col: 0 },
            SearchDirection::Forward,
        )
        .unwrap();
        assert_eq!(forward.start, GridPoint { line: 0, col: 0 });
        assert_eq!(forward.end, GridPoint { line: 0, col: 4 });

        let next = search(
            &term,
            &mut query,
            GridPoint { line: 0, col: 5 },
            SearchDirection::Forward,
        )
        .unwrap();
        assert_eq!(next.start, GridPoint { line: 1, col: 0 });

        // The origin is included in a backward search.
        let back = search(
            &term,
            &mut query,
            GridPoint { line: 1, col: 0 },
            SearchDirection::Backward,
        )
        .unwrap();
        assert_eq!(back.start, GridPoint { line: 1, col: 0 });

        let previous = search(
            &term,
            &mut query,
            GridPoint { line: 0, col: 5 },
            SearchDirection::Backward,
        )
        .unwrap();
        assert_eq!(previous.start, GridPoint { line: 0, col: 0 });
    }

    #[test]
    fn search_all_covers_scrollback_and_screen_in_grid_order() {
        let mut term = term(8, 2);
        feed(&mut term, b"aa x\r\nbb aa\r\ncc aa\r\ndd aa");
        let mut query = SearchQuery::literal("aa").unwrap();
        let all = search_all(&term, &mut query, 100);
        let starts: Vec<(i32, usize)> = all.iter().map(|m| (m.start.line, m.start.col)).collect();
        // Two scrollback lines (negative), then the two visible rows.
        assert_eq!(starts, [(-2, 0), (-1, 3), (0, 3), (1, 3)]);
        for found in &all {
            assert!(found.end.line >= found.start.line);
            assert!(found.end.col >= found.start.col && found.end.col < 8);
        }
    }

    #[test]
    fn search_all_respects_the_limit_and_zero() {
        let mut term = term(8, 2);
        feed(&mut term, b"aa aa aa aa aa");
        let mut query = SearchQuery::literal("aa").unwrap();
        assert_eq!(search_all(&term, &mut query, 2).len(), 2);
        assert!(search_all(&term, &mut query, 0).is_empty());
    }

    #[test]
    fn literal_search_treats_metacharacters_as_text() {
        let mut term = term(16, 2);
        feed(&mut term, b"a[b] axb a.b");
        let dot = SearchQuery::literal(".").unwrap();
        let mut query = dot;
        let dots = search_all(&term, &mut query, 10);
        assert_eq!(dots.len(), 1, "literal dot must not match any char");
        assert_eq!(dots[0].start.col, 10);

        let mut bracket = SearchQuery::literal("[b]").unwrap();
        let found = search_all(&term, &mut bracket, 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start.col, 1);
    }

    #[test]
    fn search_all_handles_wide_and_accented_text() {
        let mut term = term(14, 2);
        feed(&mut term, "界 界 café".as_bytes());
        let mut wide = SearchQuery::literal("界").unwrap();
        let found = search_all(&term, &mut wide, 10);
        let starts: Vec<usize> = found.iter().map(|m| m.start.col).collect();
        // Wide glyphs occupy two cells: starts at columns 0 and 3.
        assert_eq!(starts, [0, 3]);
        assert!(found.iter().all(|m| m.end.col >= m.start.col));

        let mut accented = SearchQuery::literal("é").unwrap();
        let found = search_all(&term, &mut accented, 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start.col, 9);
    }

    #[test]
    fn search_all_reports_wrapped_matches_across_rows() {
        let mut term = term(4, 3);
        // Autowrap fills row 0 with "abcd" and row 1 with "efgh".
        feed(&mut term, b"abcdefgh");
        let mut query = SearchQuery::literal("def").unwrap();
        let found = search_all(&term, &mut query, 10);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].start, GridPoint { line: 0, col: 3 });
        assert_eq!(found[0].end.line, 1);
    }

    #[test]
    fn hyperlink_at_reads_the_cell_under_a_point() {
        let mut term = term(8, 2);
        feed(
            &mut term,
            b"\x1b]8;;https://example.com\x1b\\ab\x1b]8;;\x1b\\",
        );
        let link = hyperlink_at(&term, GridPoint { line: 0, col: 1 }).unwrap();
        assert_eq!(link.uri, "https://example.com");
        assert!(hyperlink_at(&term, GridPoint { line: 0, col: 2 }).is_none());
        assert!(hyperlink_at(&term, GridPoint { line: 0, col: 99 }).is_none());
        assert!(hyperlink_at(&term, GridPoint { line: 99, col: 0 }).is_none());
        assert!(hyperlink_at(&term, GridPoint { line: -1, col: 0 }).is_none());
    }

    #[test]
    fn scrolling_up_shows_history_and_back_down_restores_the_viewport() {
        let mut term = term(6, 2);
        feed(&mut term, b"one\r\ntwo\r\nthree\r\nfour");
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["three", "four"]);

        scroll(&mut term, ScrollCommand::Delta(1));
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["two", "three"]);

        scroll(&mut term, ScrollCommand::Bottom);
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["three", "four"]);
    }

    #[test]
    fn scroll_clamps_at_both_ends() {
        let mut term = term(6, 2);
        feed(&mut term, b"a\r\nb\r\nc\r\nd");

        scroll(&mut term, ScrollCommand::Top);
        let top = scroll_position(&term);
        assert_eq!(top.offset(), top.max());
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["a", "b"]);

        // Scrolling further up is a no-op.
        scroll(&mut term, ScrollCommand::Delta(10));
        assert_eq!(scroll_position(&term), top);
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["a", "b"]);

        // And so is scrolling past the bottom.
        scroll(&mut term, ScrollCommand::Delta(-100));
        assert_eq!(scroll_position(&term).offset(), 0);
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["c", "d"]);
    }

    #[test]
    fn render_rows_follows_the_scrolled_viewport() {
        let mut term = term(6, 2);
        feed(&mut term, b"a\r\nb\r\nc\r\nd");
        scroll(&mut term, ScrollCommand::Top);

        let mut buffer = ViewBuffer::with_size(TermSize::new(6, 2));
        buffer.invalidate(&FrameDamage::whole());
        render_rows(&term, &mut buffer);

        let rendered: Vec<String> = (0..2)
            .map(|row| {
                buffer
                    .row(row)
                    .unwrap()
                    .cells
                    .iter()
                    .map(|cell| cell.ch)
                    .collect::<String>()
                    .trim_end()
                    .to_string()
            })
            .collect();
        assert_eq!(rendered, ["a", "b"]);
        assert_eq!(rendered, text_rows(&view(&term, 6, 2), 6, 2));
    }

    #[test]
    fn alternate_screen_scroll_has_no_history_to_show() {
        let mut term = term(6, 2);
        feed(&mut term, b"main\r\nhistory\r\n");
        feed(&mut term, b"\x1b[?1049h\x1b[Halt");
        scroll(&mut term, ScrollCommand::Top);

        assert_eq!(scroll_position(&term).offset(), 0);
        assert_eq!(text_rows(&view(&term, 6, 2), 6, 2), ["alt", ""]);
    }
}
