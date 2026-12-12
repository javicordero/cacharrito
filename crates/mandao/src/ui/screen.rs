//! Render targets shared between the session's emulator and the view.
//!
//! `mandao-core`'s `TerminalSession` owns its emulator and drives it through the
//! `Emulator` contract, but does not expose the screen itself. The UI therefore attaches
//! `RenderEmulator`: it wraps the real `VtEmulator` and, whenever damage is taken, calls the
//! engine's damage-guided `render` straight into a shared `ViewBuffer`. The view then paints
//! that buffer, so only damaged rows are ever copied out of the grid instead of the whole
//! viewport per frame.
//!
//! `OwnedScreen` stays for reproducible scenes, which build a screen without a session.

use std::sync::{Arc, Mutex, MutexGuard};

use mandao_core::vt::VtEmulator;
use mandao_core::{
    CellView, CoreConfig, CursorView, Emulator, FrameDamage, ParseBudget, ParseOutcome, ScreenView,
    TermModes, TermSize, ViewBuffer,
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

/// Rendered rows and cursor, shared between the session's emulator and the view.
#[derive(Debug, Default)]
pub struct RenderTarget {
    pub buffer: ViewBuffer,
    pub cursor: CursorView,
}

/// Render target shared between the emulator adapter and the view.
pub type SharedRender = Arc<Mutex<RenderTarget>>;

/// Lock a shared render target without panicking on a poisoned mutex.
pub fn lock(shared: &SharedRender) -> MutexGuard<'_, RenderTarget> {
    shared
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The terminal emulator the session drives, rendering damage into a shared buffer.
pub struct RenderEmulator {
    inner: VtEmulator,
    shared: SharedRender,
}

impl RenderEmulator {
    pub fn new(size: TermSize, config: &CoreConfig, shared: SharedRender) -> Self {
        let emulator = Self {
            inner: VtEmulator::from_config(size.normalised(), config),
            shared,
        };
        emulator.publish(&FrameDamage::whole());
        emulator
    }

    /// Apply `damage` to the shared buffer with the engine's row fast path.
    fn publish(&self, damage: &FrameDamage) {
        if damage.is_empty() {
            return;
        }
        let mut target = lock(&self.shared);
        self.inner.render(&mut target.buffer, damage);
        if damage.full || damage.cursor {
            // The cursor is not part of `ViewBuffer`; the engine accessor reads
            // it in O(1) without materializing the grid.
            target.cursor = self.inner.cursor();
        }
    }
}

impl Emulator for RenderEmulator {
    fn advance(&mut self, bytes: &[u8], budget: ParseBudget) -> ParseOutcome {
        self.inner.advance(bytes, budget)
    }

    fn resize(&mut self, size: TermSize) {
        // `TerminalSession` takes the damage right after resizing, which publishes the
        // full repaint this adapter needs.
        self.inner.resize(size);
    }

    fn take_damage(&mut self) -> FrameDamage {
        let damage = self.inner.take_damage();
        self.publish(&damage);
        damage
    }

    fn view(&self) -> ScreenView<'_> {
        self.inner.view()
    }

    fn modes(&self) -> TermModes {
        self.inner.modes()
    }

    fn take_events(&mut self) -> Vec<mandao_core::EngineEvent> {
        self.inner.take_events()
    }

    fn poll_timers(&mut self) -> bool {
        self.inner.poll_timers()
    }

    fn next_deadline(&self) -> Option<std::time::Instant> {
        self.inner.next_deadline()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mandao_core::ParseBudget;

    fn target() -> (RenderEmulator, SharedRender) {
        let shared: SharedRender = Arc::new(Mutex::new(RenderTarget::default()));
        let emulator = RenderEmulator::new(
            TermSize::new(20, 5),
            &CoreConfig::default(),
            Arc::clone(&shared),
        );
        (emulator, shared)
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
    fn renders_damaged_rows_only() {
        let (mut emulator, shared) = target();
        let _ = emulator.take_damage();

        let untouched = lock(&shared).buffer.row(1).expect("blank row").generation;

        emulator.advance(b"hello", ParseBudget::default());
        let damage = emulator.take_damage();
        assert!(!damage.full);
        assert!(damage.rows.iter().any(|row| row.row == 0));

        let target = lock(&shared);
        assert_eq!(row_text(&target.buffer, 0), "hello");
        assert_eq!(
            target.buffer.row(1).expect("blank row").generation,
            untouched,
            "rows outside the damage must keep their generation"
        );
    }

    #[test]
    fn cursor_follows_the_engine() {
        let (mut emulator, shared) = target();
        let _ = emulator.take_damage();

        emulator.advance(b"[3;7H", ParseBudget::default());
        let damage = emulator.take_damage();
        assert!(damage.cursor);

        let target = lock(&shared);
        assert_eq!(target.cursor.row, 2);
        assert_eq!(target.cursor.col, 6);
    }

    #[test]
    fn resize_publishes_the_full_repaint() {
        let (mut emulator, shared) = target();
        let _ = emulator.take_damage();

        emulator.resize(TermSize::new(10, 3));
        let damage = emulator.take_damage();
        assert!(damage.full);

        let target = lock(&shared);
        assert_eq!(target.buffer.size(), TermSize::new(10, 3));
        assert_eq!(target.buffer.row_count(), 3);
    }
}
