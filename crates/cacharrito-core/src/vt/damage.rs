//! Conversion from the engine's `TermDamage` to Cacharrito's [`FrameDamage`].
//!
//! Grid damage only covers cells. Cursor, selection and hyperlink changes are
//! UI overlays the engine does not report, so the tracker remembers the last
//! frame and compares: a selection drag or an OSC 8 link under the cursor is
//! signalled exactly once.

use alacritty_terminal::event::EventListener;
use alacritty_terminal::term::{Term, TermDamage};

use alacritty_terminal::selection::Selection;

use crate::{CursorView, FrameDamage, Hyperlink, RowDamage, TermSize};

use super::view;

/// Cursor, selection and hyperlink bookkeeping between frames.
#[derive(Debug, Default)]
pub(crate) struct DamageTracker {
    last_cursor: Option<CursorView>,
    last_selection: Option<Selection>,
    last_cursor_link: Option<Hyperlink>,
    forced: bool,
}

impl DamageTracker {
    /// Force a full repaint on the next [`take`] (resize, reflow).
    pub(crate) fn force_full(&mut self) {
        self.forced = true;
    }
}

/// Take the engine damage since the last call and reset it.
///
/// Row bounds are clamped to the viewport. `links` is set when the hyperlink
/// under the cursor changed (pointer/hover UI); cells of repainted rows carry
/// their own link ids. A full damage drops the row list because the UI repaints
/// everything anyway.
pub(crate) fn take<T: EventListener>(
    term: &mut Term<T>,
    tracker: &mut DamageTracker,
    cursor: CursorView,
    size: TermSize,
) -> FrameDamage {
    let mut frame = FrameDamage::default();
    if tracker.forced {
        frame.full = true;
    }

    match term.damage() {
        TermDamage::Full => frame.full = true,
        TermDamage::Partial(lines) => {
            let rows = usize::from(size.rows);
            let last_col = usize::from(size.cols.saturating_sub(1));
            for bounds in lines {
                if bounds.line >= rows || bounds.left > bounds.right {
                    continue;
                }
                frame.add_row(RowDamage {
                    row: bounds.line,
                    left: bounds.left.min(last_col),
                    right: bounds.right.min(last_col),
                });
            }
        }
    }

    term.reset_damage();
    tracker.forced = false;

    frame.cursor = tracker.last_cursor != Some(cursor);
    tracker.last_cursor = Some(cursor);

    // Compare before cloning: a steady selection must not be copied per frame.
    frame.selection = tracker.last_selection.as_ref() != term.selection.as_ref();
    if frame.selection {
        tracker.last_selection = term.selection.clone();
    }

    // Same for the link under the cursor: its strings are only rebuilt when
    // the public value actually changed.
    frame.links = view::update_cursor_link(
        term,
        view::cursor_point(term),
        &mut tracker.last_cursor_link,
    );

    if frame.full {
        frame.rows.clear();
    }

    frame
}

#[cfg(test)]
mod tests {
    use alacritty_terminal::event::VoidListener;
    use alacritty_terminal::grid::Dimensions;
    use alacritty_terminal::index::{Column, Line, Point, Side};
    use alacritty_terminal::selection::{Selection, SelectionType};
    use alacritty_terminal::term::Config;
    use alacritty_terminal::vte::ansi::Processor;

    use super::*;
    use crate::TermSize;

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

    fn term() -> Term<VoidListener> {
        Term::new(
            Config::default(),
            &TestSize { cols: 16, rows: 4 },
            VoidListener,
        )
    }

    fn take(term: &mut Term<VoidListener>, tracker: &mut DamageTracker) -> FrameDamage {
        let cursor = view::cursor(term, TermSize::new(16, 4));
        super::take(term, tracker, cursor, TermSize::new(16, 4))
    }

    fn feed(term: &mut Term<VoidListener>, bytes: &[u8]) {
        let mut processor: Processor = Processor::new();
        processor.advance(term, bytes);
    }

    #[test]
    fn first_frame_is_full_and_later_frames_are_incremental() {
        let mut term = term();
        let mut tracker = DamageTracker::default();

        let first = take(&mut term, &mut tracker);
        assert!(first.full);
        assert!(first.cursor);

        let second = take(&mut term, &mut tracker);
        assert!(!second.cursor);
        assert!(!second.links);
        assert!(
            second.rows.iter().all(|row| row.row == 0),
            "only the cursor row keeps being redamaged: {second:?}"
        );
    }

    #[test]
    fn written_rows_are_reported_once() {
        let mut term = term();
        let mut tracker = DamageTracker::default();
        take(&mut term, &mut tracker);

        feed(&mut term, b"hi");
        let damage = take(&mut term, &mut tracker);
        assert!(!damage.full);
        assert!(damage.rows.iter().any(|row| row.row == 0));
        assert!(!damage.links, "no hyperlink under the cursor");

        let again = take(&mut term, &mut tracker);
        assert!(
            again.rows.iter().all(|row| row.row == 0),
            "only the cursor row remains: {again:?}"
        );
        assert!(!again.links);
    }

    #[test]
    fn cursor_moves_are_reported_without_staying_dirty() {
        let mut term = term();
        let mut tracker = DamageTracker::default();
        take(&mut term, &mut tracker);

        feed(&mut term, b"\x1b[3;5H");
        let damage = take(&mut term, &mut tracker);
        assert!(damage.cursor);

        let again = take(&mut term, &mut tracker);
        assert!(!again.cursor);
    }

    #[test]
    fn selection_changes_are_reported_once() {
        let mut term = term();
        let mut tracker = DamageTracker::default();
        take(&mut term, &mut tracker);

        term.selection = Some(Selection::new(
            SelectionType::Simple,
            Point::new(Line(0), Column(0)),
            Side::Left,
        ));
        let damage = take(&mut term, &mut tracker);
        assert!(damage.selection);

        let again = take(&mut term, &mut tracker);
        assert!(!again.selection);
    }

    #[test]
    fn hyperlink_under_the_cursor_is_tracked() {
        let mut term = term();
        let mut tracker = DamageTracker::default();
        feed(
            &mut term,
            b"\x1b]8;;https://example.com\x1b\\X\x1b]8;;\x1b\\",
        );
        // Put the cursor back on the linked cell.
        feed(&mut term, b"\x1b[1;1H");

        let damage = take(&mut term, &mut tracker);
        assert!(damage.links);
        let again = take(&mut term, &mut tracker);
        assert!(!again.links, "same link under the cursor");
        assert!(!again.cursor);
    }

    #[test]
    fn forced_damage_is_full_and_has_no_rows() {
        let mut term = term();
        let mut tracker = DamageTracker::default();
        take(&mut term, &mut tracker);

        feed(&mut term, b"x");
        tracker.force_full();
        let damage = take(&mut term, &mut tracker);
        assert!(damage.full);
        assert!(damage.rows.is_empty());
        assert!(!tracker.forced);
    }
}
