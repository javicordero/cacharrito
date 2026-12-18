//! The UI owns one row buffer. PTY readers only wake the session; polling and
//! rendering both happen on the UI thread, so the buffer needs no lock.

use std::sync::Arc;

use cacharrito_core::{
    CellView, CursorView, Emulator, FrameDamage, ScreenView, SearchMatch, TermSize, ViewBuffer,
};

/// A `ScreenView` that owns its cells, safe to keep in app state.
///
/// Only scenes use it: live terminals render damaged rows straight into a `ViewBuffer`.
#[derive(Clone, Debug, Default)]
pub struct OwnedScreen {
    pub size: TermSize,
    pub cursor: CursorView,
    pub cells: Vec<CellView>,
}

impl OwnedScreen {
    /// A blank grid with every cell at its default.
    pub fn blank(size: TermSize) -> Self {
        let cells = usize::from(size.cols) * usize::from(size.rows);
        Self {
            size,
            cursor: CursorView::default(),
            cells: vec![CellView::default(); cells],
        }
    }

    pub fn from_view(view: &ScreenView<'_>) -> Self {
        let mut screen = Self::default();
        screen.update(view);
        screen
    }

    /// Copy `view` into the existing allocation.
    pub fn update(&mut self, view: &ScreenView<'_>) {
        self.size = view.size;
        self.cursor = view.cursor;
        self.cells.resize(view.cells.len(), CellView::default());
        self.cells.copy_from_slice(view.cells);
    }

    pub fn view(&self) -> ScreenView<'_> {
        ScreenView {
            size: self.size,
            cursor: self.cursor,
            cells: &self.cells,
        }
    }
}

/// Visible rows and overlay metadata of the focused terminal.
#[derive(Debug, Default)]
pub struct RenderTarget {
    pub buffer: ViewBuffer,
    pub offset: usize,
    pub selection: Option<cacharrito_core::SelectionRange>,
    pub cursor: CursorView,
    /// Cached search matches in grid order, shared (via Arc) with the
    /// app search state. Empty while no search is open or the cached
    /// list went stale after new output.
    pub search_matches: Arc<Vec<SearchMatch>>,
    /// Index of the current match inside search_matches, if any.
    pub search_current: Option<usize>,
}

impl RenderTarget {
    pub fn update(&mut self, engine: &dyn Emulator, damage: &FrameDamage) {
        if damage.full || !damage.rows.is_empty() {
            engine.render(&mut self.buffer, damage);
        }
        self.cursor = engine.cursor();
        self.offset = engine.scroll_position().offset();
        self.selection = engine.selection();
    }

    /// Translate the engine's inclusive grid endpoints to a visible half-open range.
    pub fn selected_columns(&self, row: usize) -> std::ops::Range<usize> {
        let Some(range) = self.selection else {
            return 0..0;
        };
        let line = row as i32 - self.offset as i32;
        if line < range.start.line || line > range.end.line {
            return 0..0;
        }
        let cols = usize::from(self.buffer.size().cols);
        let mut left = if range.block || line == range.start.line {
            range.start.col
        } else {
            0
        };
        let mut right = if range.block || line == range.end.line {
            range.end.col.saturating_add(1).min(cols)
        } else {
            cols
        };
        if left > 0 && self.buffer.cell(row, left).is_some_and(|c| c.width == 0) {
            left -= 1;
        }
        if right > 0
            && right < cols
            && self
                .buffer
                .cell(row, right - 1)
                .is_some_and(|c| c.width == 2)
        {
            right += 1;
        }
        left..right
    }

    /// Visible half-open column ranges of search matches on row, each
    /// flagged when it is the current match.
    ///
    /// A match spanning several rows contributes a full-width range to
    /// its middle rows. Matches are sorted by start line, so binary
    /// search finds the first one that can touch this row; wide-cell
    /// edges are widened exactly like selected_columns.
    pub fn search_columns(&self, row: usize) -> Vec<(std::ops::Range<usize>, bool)> {
        if self.search_matches.is_empty() {
            return Vec::new();
        }
        let line = row as i32 - self.offset as i32;
        let cols = usize::from(self.buffer.size().cols);
        let first = self.search_matches.partition_point(|m| m.end.line < line);
        let mut ranges = Vec::new();
        for (index, found) in self.search_matches.iter().enumerate().skip(first) {
            if found.start.line > line {
                break;
            }
            let mut left = if line == found.start.line {
                found.start.col.min(cols)
            } else {
                0
            };
            let mut right = if line == found.end.line {
                (found.end.col + 1).min(cols)
            } else {
                cols
            };
            if left > 0 && self.buffer.cell(row, left).is_some_and(|c| c.width == 0) {
                left -= 1;
            }
            if right > 0
                && right < cols
                && self
                    .buffer
                    .cell(row, right - 1)
                    .is_some_and(|c| c.width == 2)
            {
                right += 1;
            }
            if left < right {
                ranges.push((left..right, Some(index) == self.search_current));
            }
        }
        ranges
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cacharrito_core::{CoreConfig, ParseBudget, vt::VtEmulator};

    fn target() -> (VtEmulator, RenderTarget) {
        let mut engine = VtEmulator::from_config(TermSize::new(20, 5), &CoreConfig::default());
        let mut target = RenderTarget::default();
        publish(&mut engine, &mut target);
        (engine, target)
    }

    fn publish(engine: &mut VtEmulator, target: &mut RenderTarget) -> FrameDamage {
        let damage = engine.take_damage();
        target.update(engine, &damage);
        damage
    }

    fn row_text(buffer: &ViewBuffer, row: usize) -> String {
        buffer
            .row(row)
            .expect("row inside the grid")
            .cells
            .iter()
            .filter(|cell| cell.width != 0)
            .map(|cell| cell.ch)
            .collect::<String>()
            .trim_end()
            .to_string()
    }

    #[test]
    fn search_columns_split_matches_and_flag_the_current_one() {
        let (mut engine, mut target) = target();
        engine.advance(b"needle x needle", ParseBudget::default());
        let damage = engine.take_damage();
        target.update(&engine, &damage);
        let mut query = cacharrito_core::SearchQuery::literal("needle").unwrap();
        target.search_matches = std::sync::Arc::new(engine.search_all(&mut query, 10));
        target.search_current = Some(1);
        assert_eq!(target.search_columns(0), [(0..6, false), (9..15, true)]);
        assert!(target.search_columns(1).is_empty());
    }

    #[test]
    fn search_columns_split_a_wrapped_match_per_row() {
        let mut engine = VtEmulator::new(
            cacharrito_core::TermSize::new(4, 3),
            cacharrito_core::vt::ScrollbackConfig::default(),
        );
        engine.advance(b"abcdefgh", ParseBudget::default());
        let damage = engine.take_damage();
        let mut target = RenderTarget::default();
        target.update(&engine, &damage);
        let mut query = cacharrito_core::SearchQuery::literal("def").unwrap();
        target.search_matches = std::sync::Arc::new(engine.search_all(&mut query, 10));
        target.search_current = Some(0);
        assert_eq!(target.search_columns(0), [(3..4, true)]);
        assert_eq!(target.search_columns(1), [(0..2, true)]);
    }

    #[test]
    fn renders_damaged_rows_only() {
        let (mut emulator, mut target) = target();

        let untouched = target.buffer.row(1).expect("blank row").generation;

        emulator.advance(b"hello", ParseBudget::default());
        let damage = publish(&mut emulator, &mut target);
        assert!(!damage.full);
        assert!(damage.rows.iter().any(|row| row.row == 0));

        assert_eq!(row_text(&target.buffer, 0), "hello");
        assert_eq!(
            target.buffer.row(1).expect("blank row").generation,
            untouched,
            "rows outside the damage must keep their generation"
        );
    }

    #[test]
    fn visible_damage_can_coexist_with_a_pending_sync_deadline() {
        let (mut emulator, mut target) = target();
        emulator.advance(b"a\x1b[?2026hb", ParseBudget::default());
        assert!(!publish(&mut emulator, &mut target).is_empty());
        assert_eq!(row_text(&target.buffer, 0), "a");
        assert!(emulator.next_deadline().is_some());

        emulator.advance(b"\x1b[?2026l", ParseBudget::default());
        let _ = publish(&mut emulator, &mut target);
        assert_eq!(row_text(&target.buffer, 0), "ab");
        assert_eq!(emulator.next_deadline(), None);
    }

    #[test]
    fn cursor_follows_the_engine() {
        let (mut emulator, mut target) = target();

        emulator.advance(b"[3;7H", ParseBudget::default());
        let damage = publish(&mut emulator, &mut target);
        assert!(damage.cursor);

        assert_eq!(target.cursor.row, 2);
        assert_eq!(target.cursor.col, 6);
    }

    #[test]
    fn resize_publishes_the_full_repaint() {
        let (mut emulator, mut target) = target();

        emulator.resize(TermSize::new(10, 3));
        let damage = publish(&mut emulator, &mut target);
        assert!(damage.full);

        assert_eq!(target.buffer.size(), TermSize::new(10, 3));
        assert_eq!(target.buffer.row_count(), 3);
    }
}
