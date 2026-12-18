//! [\`VtEmulator\`]: the M1 [\`Emulator\`](crate::Emulator) over \`alacritty_terminal::Term\`.
//!
//! Besides the grid, this module owns three things the engine alone cannot do:
//!
//! - **Events.** The \`EventListener\` maps engine callbacks to [\`EngineEvent\`]s:
//!   semantic [\`TermEvent\`]s for the UI and [\`EngineEvent::PtyReply\`] bytes for
//!   the PTY (device attributes, cursor position reports, color queries...).
//! - **OSC.** [\`OscRouter\`](crate::osc::OscRouter) scans the same bytes before
//!   the parser and emits the OSC events Cacharrito owns (title, clipboard,
//!   hyperlink, cwd, prompt marks). OSC 52 is disabled inside \`Term\` so the
//!   policy is applied exactly once.
//! - **Budget.** Each call parses at most \`max_bytes\` in small slices and stops
//!   at the \`max_time\` deadline. Synchronized updates (DEC 2026) are flushed
//!   with \`Processor::stop_sync\` when their 150 ms timeout expires, so a
//!   frozen update cannot hold the grid forever.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config, Osc52, Term};
use alacritty_terminal::vte::ansi::{NamedColor, Processor, Rgb};

use crate::osc::{ClipboardPolicy, OscLimits, OscRouter};
use crate::{
    CellView, CoreConfig, CursorShape, CursorView, Emulator, EngineEvent, FrameDamage, GridPoint,
    HistoryUsage, Hyperlink, ParseBudget, ParseOutcome, ScreenView, ScrollCommand, ScrollPosition,
    SearchDirection, SearchMatch, SelectionCommand, SelectionRange, TermEvent, TermModes, TermSize,
    ViewBuffer,
};

use super::damage::{self, DamageTracker};
use super::{ScrollbackConfig, SearchQuery, modes, view};

/// Maximum bytes handed to the parser in one slice. Small enough to bound the
/// time overshoot past the deadline (the parser cannot be interrupted mid-slice).
const PARSE_CHUNK: usize = 4 * 1024;

/// Engine event sink: the session layer drains it through
/// [`Emulator::take_events`](crate::Emulator::take_events).
struct VtListener {
    events: Rc<RefCell<Vec<EngineEvent>>>,
    size: Rc<Cell<TermSize>>,
}

impl VtListener {
    fn event(&self, event: TermEvent) {
        self.events.borrow_mut().push(EngineEvent::Term(event));
    }

    fn reply(&self, bytes: String) {
        self.events
            .borrow_mut()
            .push(EngineEvent::PtyReply(bytes.into_bytes()));
    }
}

impl EventListener for VtListener {
    fn send_event(&self, event: Event) {
        match event {
            // The OSC router owns the title (OSC 0/2), clipboard (52) and
            // hyperlink (8) events; \`Term\` still updates its own state but its
            // duplicate events are dropped here.
            Event::Title(_) | Event::ResetTitle => {}
            Event::ClipboardStore(..) | Event::ClipboardLoad(..) => {}
            Event::Bell => self.event(TermEvent::Bell),
            Event::PtyWrite(text) => self.reply(text),
            Event::ColorRequest(index, formatter) => {
                match index {
                    i if i == NamedColor::Foreground as usize => {
                        self.event(TermEvent::ForegroundColorRequest)
                    }
                    i if i == NamedColor::Background as usize => {
                        self.event(TermEvent::BackgroundColorRequest)
                    }
                    i if i == NamedColor::Cursor as usize => {
                        self.event(TermEvent::CursorColorRequest)
                    }
                    _ => {}
                }
                self.reply(formatter(default_color(index)));
            }
            Event::TextAreaSizeRequest(formatter) => {
                let size = self.size.get();
                self.reply(formatter(WindowSize {
                    num_lines: size.rows,
                    num_cols: size.cols,
                    cell_width: 0,
                    cell_height: 0,
                }));
            }
            Event::MouseCursorDirty
            | Event::CursorBlinkingChange
            | Event::Wakeup
            | Event::Exit
            | Event::ChildExit(_) => {}
        }
    }
}

/// Dimensions handed to the engine when a grid is created or resized.
struct GridSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for GridSize {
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

/// Terminal emulator backed by \`alacritty_terminal\` (ADR 01 §1).
///
/// Owns the VT parser, the grid/scrollback and the damage bookkeeping for one
/// pane. The public surface is the frozen [\`Emulator\`] contract plus the
/// read-only accessors the UI needs and the event/OSC/PTY-reply hooks.
pub struct VtEmulator {
    term: Term<VtListener>,
    processor: Processor,
    config: Config,
    scrollback: ScrollbackConfig,
    limit: usize,
    size: TermSize,
    damage: DamageTracker,
    cells: OnceCell<Vec<CellView>>,
    router: OscRouter,
    mode_tracker: modes::ModeTracker,
    events: Rc<RefCell<Vec<EngineEvent>>>,
    shared_size: Rc<Cell<TermSize>>,
    last_cursor_shape: CursorShape,
}

impl VtEmulator {
    /// Create an emulator with the given grid size and scrollback policy.
    pub fn new(size: TermSize, scrollback: ScrollbackConfig) -> Self {
        let size = size.normalised();
        let limit = scrollback.effective_lines(size.cols);
        let config = Config {
            scrolling_history: limit,
            // The OSC router applies Cacharrito's clipboard policy; letting Term
            // handle 52 too would duplicate events and bypass the policy.
            osc52: Osc52::Disabled,
            ..Config::default()
        };
        let events = Rc::new(RefCell::new(Vec::new()));
        let shared_size = Rc::new(Cell::new(size));
        let listener = VtListener {
            events: Rc::clone(&events),
            size: Rc::clone(&shared_size),
        };
        let term = Term::new(
            config.clone(),
            &GridSize {
                cols: usize::from(size.cols),
                rows: usize::from(size.rows),
            },
            listener,
        );
        Self {
            term,
            processor: Processor::new(),
            config,
            scrollback,
            limit,
            size,
            damage: DamageTracker::default(),
            cells: OnceCell::new(),
            router: OscRouter::new(),
            mode_tracker: modes::ModeTracker::default(),
            events,
            shared_size,
            last_cursor_shape: CursorShape::Block,
        }
    }

    /// Create an emulator from the core configuration (M4 wiring).
    pub fn from_config(size: TermSize, config: &CoreConfig) -> Self {
        Self::new(
            size,
            ScrollbackConfig::new(config.scrollback_lines, config.scrollback_max_bytes),
        )
    }

    /// Current grid size.
    pub fn size(&self) -> TermSize {
        self.size
    }

    /// Cursor position, shape and visibility.
    ///
    /// O(1) in the grid size: unlike [`Emulator::view`] it never materializes
    /// the cells, so cursor-only damage does not copy the whole viewport.
    pub fn cursor(&self) -> CursorView {
        view::cursor(&self.term, self.size)
    }

    /// History lines currently kept (scrollback).
    pub fn history_size(&self) -> usize {
        let grid = self.term.grid();
        grid.total_lines().saturating_sub(grid.screen_lines())
    }

    /// Effective history line limit after the line cap and byte budget.
    pub fn scrollback_limit(&self) -> usize {
        self.limit
    }

    /// Scroll the viewport into the history.
    ///
    /// The engine moves the display offset without damaging rows, so the
    /// damage tracker is told to repaint the whole viewport; the cached
    /// whole-grid view is dropped for the same reason.
    pub fn scroll(&mut self, command: ScrollCommand) {
        let before = self.term.grid().display_offset();
        view::scroll(&mut self.term, command);
        if self.term.grid().display_offset() != before {
            self.damage.force_full();
            self.cells = OnceCell::new();
        }
    }

    /// Current scrollback position of the viewport.
    pub fn scroll_position(&self) -> ScrollPosition {
        view::scroll_position(&self.term)
    }

    /// Active selection in grid coordinates, if any.
    pub fn selection(&self) -> Option<SelectionRange> {
        view::selection_range(&self.term)
    }

    /// Text covered by the active selection.
    pub fn selection_text(&self) -> Option<String> {
        view::selection_text(&self.term)
    }

    /// Apply one selection command from the UI.
    pub fn apply_selection(&mut self, command: SelectionCommand) {
        view::apply_selection(&mut self.term, command);
    }

    /// Next match from `origin`, in `direction`.
    ///
    /// `query` is the compiled handle ([SearchQuery]) the caller keeps between
    /// calls.
    pub fn search(
        &self,
        query: &mut SearchQuery,
        origin: GridPoint,
        direction: SearchDirection,
    ) -> Option<SearchMatch> {
        view::search(&self.term, query, origin, direction)
    }

    /// Hyperlink covering one grid point, if any.
    pub fn hyperlink_at(&self, point: GridPoint) -> Option<Hyperlink> {
        view::hyperlink_at(&self.term, point)
    }

    /// Every match of `query` from the top of the scrollback, in grid
    /// order, bounded by `limit`. See `view::search_all`.
    pub fn search_all(&self, query: &mut SearchQuery, limit: usize) -> Vec<SearchMatch> {
        view::search_all(&self.term, query, limit)
    }

    /// Bring `point` into the viewport (see `view::scroll_to`), forcing a
    /// full repaint when the offset actually moves.
    pub fn scroll_to(&mut self, point: GridPoint) {
        let before = self.term.grid().display_offset();
        view::scroll_to(&mut self.term, point);
        if self.term.grid().display_offset() != before {
            self.damage.force_full();
            self.cells = OnceCell::new();
        }
    }

    /// Scrollback lines, cells and approximate bytes.
    pub fn history_usage(&self) -> HistoryUsage {
        view::history_usage(&self.term)
    }

    /// Current OSC 52 clipboard policy.
    pub fn clipboard_policy(&self) -> ClipboardPolicy {
        self.router.policy()
    }

    /// Change the OSC 52 clipboard policy (copy-only by default).
    pub fn set_clipboard_policy(&mut self, policy: ClipboardPolicy) {
        self.router.set_policy(policy);
    }

    /// Override the OSC payload caps.
    pub fn set_osc_limits(&mut self, limits: OscLimits) {
        self.router.set_limits(limits);
    }

    /// True while a synchronized update (DEC 2026) is open.
    ///
    /// The update starts holding bytes at `BSU`; the buffer may still be
    /// empty while the timeout is armed, so both are checked.
    pub fn sync_active(&self) -> bool {
        self.processor.sync_bytes_count() > 0
            || self.processor.sync_timeout().sync_timeout().is_some()
    }

    /// Flush a pending synchronized update immediately.
    pub fn stop_sync(&mut self) {
        if self.sync_active() {
            self.processor.stop_sync(&mut self.term);
            self.track_cursor_shape();
            self.cells = OnceCell::new();
        }
    }

    /// Flush a synchronized update whose 150 ms timeout has expired.
    ///
    /// \`vte\`'s default \`StdSyncHandler\` only reports that a timeout is armed,
    /// not whether it expired, so the engine checks the deadline itself.
    fn expire_sync(&mut self) -> bool {
        if !self.sync_active() {
            return false;
        }
        let expired = self
            .processor
            .sync_timeout()
            .sync_timeout()
            .is_some_and(|deadline| Instant::now() >= deadline);
        if expired {
            self.processor.stop_sync(&mut self.term);
            self.cells = OnceCell::new();
        }
        expired
    }

    fn queue_router_events(&mut self, events: Vec<TermEvent>) {
        if events.is_empty() {
            return;
        }
        let mut queue = self.events.borrow_mut();
        queue.extend(events.into_iter().map(EngineEvent::Term));
    }

    /// Queue [`TermEvent::CursorShape`] when DECSCUSR (or a reset) changed the
    /// shape while parsing. The cursor is also exposed in [`Self::view`], so
    /// the event is a notification, not the only way to read it.
    fn track_cursor_shape(&mut self) {
        let shape = view::cursor(&self.term, self.size).shape;
        if self.last_cursor_shape != shape {
            self.last_cursor_shape = shape;
            self.events
                .borrow_mut()
                .push(EngineEvent::Term(TermEvent::CursorShape(shape)));
        }
    }
}

impl Emulator for VtEmulator {
    fn advance(&mut self, bytes: &[u8], budget: ParseBudget) -> ParseOutcome {
        let started = Instant::now();
        let max_bytes = budget.max_bytes.min(bytes.len());
        let mut consumed = 0;

        if !budget.max_time.is_zero() {
            self.expire_sync();
        }

        while consumed < max_bytes {
            // Deadline checked before every slice, not only every 16 KiB.
            if started.elapsed() >= budget.max_time {
                break;
            }
            let end = (consumed + PARSE_CHUNK).min(max_bytes);
            let chunk = &bytes[consumed..end];

            // Both scanners see exactly the bytes the parser sees, so their
            // split-sequence state stays in sync with the budget.
            self.mode_tracker.advance(chunk);
            let events = self.router.advance(chunk);
            self.queue_router_events(events);

            self.processor.advance(&mut self.term, chunk);
            consumed = end;
        }

        if consumed > 0 {
            self.expire_sync();
            self.track_cursor_shape();
            self.cells = OnceCell::new();
        }

        ParseOutcome {
            consumed,
            budget_exhausted: consumed < bytes.len(),
        }
    }

    fn resize(&mut self, size: TermSize) {
        let size = size.normalised();
        if size == self.size {
            return;
        }

        // The byte budget depends on the column count, so the history limit
        // is recomputed on every resize (ADR 01 §5).
        let limit = self.scrollback.effective_lines(size.cols);
        if limit != self.limit {
            self.config.scrolling_history = limit;
            self.term.set_options(self.config.clone());
            self.limit = limit;
        }

        self.term.resize(GridSize {
            cols: usize::from(size.cols),
            rows: usize::from(size.rows),
        });
        self.size = size;
        self.shared_size.set(size);
        // Resize reflows/clips the grid: the UI must repaint everything.
        self.damage.force_full();
        self.cells = OnceCell::new();
    }

    fn take_damage(&mut self) -> FrameDamage {
        let cursor = view::cursor(&self.term, self.size);
        damage::take(&mut self.term, &mut self.damage, cursor, self.size)
    }

    fn view(&self) -> ScreenView<'_> {
        let cells = self
            .cells
            .get_or_init(|| view::cells(&self.term, self.size));
        ScreenView {
            size: self.size,
            cursor: view::cursor(&self.term, self.size),
            cells,
        }
    }

    /// Damage-guided fast path: only the rows in `damage` are read from the
    /// grid, straight into the buffer's reused per-row allocations.
    fn render(&self, buffer: &mut ViewBuffer, damage: &FrameDamage) {
        buffer.resize(self.size);
        buffer.invalidate(damage);
        view::render_rows(&self.term, buffer);
    }

    fn modes(&self) -> TermModes {
        modes::term_modes(*self.term.mode(), self.mode_tracker.extra())
    }

    fn cursor(&self) -> CursorView {
        VtEmulator::cursor(self)
    }
    fn scroll_position(&self) -> ScrollPosition {
        VtEmulator::scroll_position(self)
    }
    fn selection(&self) -> Option<SelectionRange> {
        VtEmulator::selection(self)
    }

    fn scroll(&mut self, command: ScrollCommand) {
        VtEmulator::scroll(self, command);
    }

    fn apply_selection(&mut self, command: SelectionCommand) {
        VtEmulator::apply_selection(self, command);
    }

    fn selection_text(&self) -> Option<String> {
        VtEmulator::selection_text(self)
    }

    fn search(
        &self,
        query: &mut SearchQuery,
        origin: GridPoint,
        direction: SearchDirection,
    ) -> Option<SearchMatch> {
        VtEmulator::search(self, query, origin, direction)
    }

    fn search_all(&self, query: &mut SearchQuery, limit: usize) -> Vec<SearchMatch> {
        VtEmulator::search_all(self, query, limit)
    }

    fn hyperlink_at(&self, point: GridPoint) -> Option<Hyperlink> {
        VtEmulator::hyperlink_at(self, point)
    }

    fn scroll_to(&mut self, point: GridPoint) {
        VtEmulator::scroll_to(self, point);
    }

    fn take_events(&mut self) -> Vec<EngineEvent> {
        std::mem::take(&mut *self.events.borrow_mut())
    }

    fn poll_timers(&mut self) -> bool {
        self.expire_sync()
    }

    fn next_deadline(&self) -> Option<Instant> {
        if !self.sync_active() {
            return None;
        }
        self.processor.sync_timeout().sync_timeout()
    }
}

/// Default colors for color queries (OSC 4/10/11/12) when the UI has not
/// provided a palette: xterm's 256-color palette plus neutral fg/bg/cursor.
fn default_color(index: usize) -> Rgb {
    const ANSI: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 0, 0),
        (0, 205, 0),
        (205, 205, 0),
        (0, 0, 238),
        (205, 0, 205),
        (0, 205, 205),
        (229, 229, 229),
        (127, 127, 127),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (92, 92, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
    const FOREGROUND: Rgb = Rgb {
        r: 0xdc,
        g: 0xdc,
        b: 0xdc,
    };
    const BACKGROUND: Rgb = Rgb {
        r: 0x1e,
        g: 0x1e,
        b: 0x1e,
    };

    match index {
        0..=15 => {
            let (r, g, b) = ANSI[index];
            Rgb { r, g, b }
        }
        16..=231 => {
            let index = index - 16;
            Rgb {
                r: CUBE[index / 36],
                g: CUBE[index / 6 % 6],
                b: CUBE[index % 6],
            }
        }
        232..=255 => {
            let level = 8 + 10 * (index - 232) as u8;
            Rgb {
                r: level,
                g: level,
                b: level,
            }
        }
        i if i == NamedColor::Background as usize => BACKGROUND,
        i if i == NamedColor::Cursor as usize => FOREGROUND,
        _ => FOREGROUND,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vt::ScrollbackConfig;
    use crate::{
        ClipboardTarget, Hyperlink, MouseEncoding, PromptMark, SelectionKind, SelectionSide,
    };
    use std::time::Duration;

    fn emulator() -> VtEmulator {
        VtEmulator::new(TermSize::new(20, 5), ScrollbackConfig::default())
    }

    fn advance_all(emulator: &mut VtEmulator, bytes: &[u8]) {
        let outcome = emulator.advance(bytes, ParseBudget::default());
        assert_eq!(outcome.consumed, bytes.len());
        assert!(!outcome.budget_exhausted);
    }

    fn term_events(events: Vec<EngineEvent>) -> Vec<TermEvent> {
        events
            .into_iter()
            .filter_map(|event| match event {
                EngineEvent::Term(event) => Some(event),
                EngineEvent::PtyReply(_) => None,
            })
            .collect()
    }

    #[test]
    fn title_and_bell_are_events() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b]0;cacharrito\x07");
        advance_all(&mut emulator, b"\x07");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::Title("cacharrito".into()), TermEvent::Bell]
        );
    }

    #[test]
    fn title_split_across_calls() {
        let mut emulator = emulator();
        for byte in b"\x1b]2;split\x07" {
            advance_all(&mut emulator, std::slice::from_ref(byte));
        }
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::Title("split".into())]
        );
    }

    fn replies(events: Vec<EngineEvent>) -> Vec<u8> {
        events
            .into_iter()
            .filter_map(|event| match event {
                EngineEvent::PtyReply(bytes) => Some(bytes),
                EngineEvent::Term(_) => None,
            })
            .flatten()
            .collect()
    }

    #[test]
    fn dsr_reply_is_queued_for_the_pty() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[6n");
        assert_eq!(replies(emulator.take_events()), b"\x1b[1;1R");
    }

    #[test]
    fn da_reply_is_queued() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[c");
        let events = emulator.take_events();
        let reply = events
            .iter()
            .find_map(EngineEvent::pty_reply)
            .expect("device attributes reply");
        assert!(reply.starts_with(b"\x1b[?"));
        assert_eq!(reply.last(), Some(&b'c'));
    }

    #[test]
    fn clipboard_policy_is_applied_once() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b]52;c;aGVsbG8=\x07");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::ClipboardStore {
                target: ClipboardTarget::Clipboard,
                text: "hello".into()
            }]
        );

        // Copy-only by default: loads are ignored.
        advance_all(&mut emulator, b"\x1b]52;c;?\x07");
        assert!(emulator.take_events().is_empty());

        emulator.set_clipboard_policy(ClipboardPolicy::CopyPaste);
        advance_all(&mut emulator, b"\x1b]52;c;?\x07");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::ClipboardLoad {
                target: ClipboardTarget::Clipboard
            }]
        );
    }

    #[test]
    fn hyperlink_events() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b]8;id=7;https://cacharrito.dev\x1b\\");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::Hyperlink(Some(Hyperlink {
                uri: "https://cacharrito.dev".into(),
                id: Some("7".into())
            }))]
        );
        advance_all(&mut emulator, b"\x1b]8;;\x1b\\");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::Hyperlink(None)]
        );
    }

    #[test]
    fn cursor_shape_changes_are_events() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[4 q");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::CursorShape(CursorShape::Underline)]
        );
        // Repeating the same shape is not a change.
        advance_all(&mut emulator, b"\x1b[4 q");
        assert!(emulator.take_events().is_empty());

        advance_all(&mut emulator, b"\x1b[2 q");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![TermEvent::CursorShape(CursorShape::Block)]
        );
    }

    #[test]
    fn synchronized_update_holds_the_grid_until_esu() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[?2026hhello");
        assert!(emulator.sync_active());
        assert_eq!(emulator.view().cell(0, 0).map(|cell| cell.ch), Some(' '));

        advance_all(&mut emulator, b"\x1b[?2026l");
        assert!(!emulator.sync_active());
        assert_eq!(emulator.view().cell(0, 0).map(|cell| cell.ch), Some('h'));
    }

    #[test]
    fn stop_sync_flushes_immediately() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[?2026habc");
        assert_eq!(emulator.view().cell(0, 0).map(|cell| cell.ch), Some(' '));
        emulator.stop_sync();
        assert!(!emulator.sync_active());
        assert_eq!(emulator.view().cell(0, 0).map(|cell| cell.ch), Some('a'));
    }

    #[test]
    fn sync_is_active_as_soon_as_bsu_arrives() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[?2026h");
        assert!(emulator.sync_active());
        emulator.stop_sync();
        assert!(!emulator.sync_active());
    }

    #[test]
    fn sync_timeout_expires_from_poll_timers() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[?2026hheld");
        assert!(emulator.sync_active());
        assert!(
            !emulator.poll_timers(),
            "the 150 ms timeout has not expired"
        );

        std::thread::sleep(Duration::from_millis(200));

        assert!(emulator.poll_timers(), "poll must flush the expired update");
        assert!(!emulator.sync_active());
        assert_eq!(emulator.view().cell(0, 0).map(|cell| cell.ch), Some('h'));
    }

    #[test]
    fn byte_budget_is_respected() {
        let mut emulator = emulator();
        let budget = ParseBudget {
            max_bytes: 3,
            max_time: Duration::from_secs(1),
        };
        let outcome = emulator.advance(b"0123456789", budget);
        assert_eq!(outcome.consumed, 3);
        assert!(outcome.budget_exhausted);

        let outcome = emulator.advance(&b"0123456789"[3..], ParseBudget::default());
        assert_eq!(outcome.consumed, 7);
        assert!(!outcome.budget_exhausted);
    }

    #[test]
    fn zero_time_budget_consumes_nothing() {
        let mut emulator = emulator();
        let outcome = emulator.advance(
            b"abc",
            ParseBudget {
                max_bytes: 100,
                max_time: Duration::ZERO,
            },
        );
        assert_eq!(outcome.consumed, 0);
        assert!(outcome.budget_exhausted);
    }

    #[test]
    fn urxvt_and_sgr_pixels_modes() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b[?1015h");
        assert_eq!(emulator.modes().mouse_encoding, MouseEncoding::Urxvt);
        advance_all(&mut emulator, b"\x1b[?1016h");
        assert_eq!(emulator.modes().mouse_encoding, MouseEncoding::SgrPixels);
        advance_all(&mut emulator, b"\x1b[?1016l");
        assert_eq!(emulator.modes().mouse_encoding, MouseEncoding::Urxvt);
    }

    #[test]
    fn color_query_is_answered_and_reported() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b]11;?\x07");
        let events = emulator.take_events();
        assert_eq!(
            events
                .iter()
                .filter_map(EngineEvent::term)
                .cloned()
                .collect::<Vec<_>>(),
            vec![TermEvent::BackgroundColorRequest]
        );
        let reply = replies(events);
        assert!(reply.starts_with(b"\x1b]11;rgb:"));
        assert!(reply.ends_with(b"\x07"));
    }

    #[test]
    fn render_reuses_rows_and_follows_damage() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"top");
        let _ = emulator.take_damage();

        let mut buffer = ViewBuffer::with_size(emulator.size());
        emulator.render(&mut buffer, &FrameDamage::whole());
        let pointer = buffer.row(3).unwrap().cells.as_ptr();
        let generation = buffer.row(3).unwrap().generation;
        assert_eq!(buffer.cell(0, 0).unwrap().ch, 't');

        advance_all(&mut emulator, b"\x1b[2;1Hsecond");
        let damage = emulator.take_damage();
        assert!(!damage.full);
        emulator.render(&mut buffer, &damage);

        let row3 = buffer.row(3).unwrap();
        assert_eq!(row3.cells.as_ptr(), pointer, "row 3 allocation is reused");
        assert_eq!(row3.generation, generation, "row 3 was not invalidated");
        assert_eq!(buffer.cell(1, 0).unwrap().ch, 's');
        assert!(!buffer.row_dirty(1));
    }

    #[test]
    fn trait_search_all_and_scroll_to_reach_the_vt_engine() {
        let mut emulator = VtEmulator::new(TermSize::new(16, 3), ScrollbackConfig::default());
        advance_all(
            &mut emulator,
            b"one\r\nneedle here\r\nthree\r\nfour\r\nfive needle",
        );
        let _ = emulator.take_damage();

        // Through the trait object, exactly like TerminalSession reaches it.
        let engine: &dyn Emulator = &emulator;
        let mut query = SearchQuery::literal("needle").unwrap();
        let all = engine.search_all(&mut query, 100);
        assert_eq!(all.len(), 2);
        // First in scrollback (line -1), second on the visible last row.
        assert_eq!(all[0].start.line, -1);
        assert_eq!(all[1].start.line, 2);
        // Single-match search through the trait agrees with search_all.
        let first = engine
            .search(&mut query, all[0].start, SearchDirection::Forward)
            .unwrap();
        assert_eq!(first.start, all[0].start);

        // scroll_to through the trait brings the scrollback match on screen.
        let engine_mut: &mut dyn Emulator = &mut emulator;
        engine_mut.scroll_to(all[0].start);
        let position = emulator.scroll_position();
        assert_eq!(position.offset(), 1);
        assert!(emulator.take_damage().full);
    }

    #[test]
    fn scroll_to_visible_match_does_not_move() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"hello world");
        let _ = emulator.take_damage();
        emulator.scroll_to(GridPoint { line: 0, col: 6 });
        assert!(emulator.scroll_position().at_bottom());
        // No scroll happened: at most the cursor-cell row damage the
        // engine reports once more, never a forced full repaint.
        let damage = emulator.take_damage();
        assert!(
            !damage.full,
            "visible scroll_to must not repaint: {damage:?}"
        );
    }

    #[test]
    fn scroll_is_forwarded_and_forces_a_full_repaint() {
        let mut emulator = emulator();
        for _ in 0..10 {
            advance_all(&mut emulator, b"line\r\n");
        }
        let _ = emulator.take_damage();
        assert!(emulator.scroll_position().at_bottom());

        emulator.scroll(ScrollCommand::Top);
        let position = emulator.scroll_position();
        assert_eq!(position.offset(), position.max());
        assert!(!position.at_bottom());
        assert!(emulator.take_damage().full);

        emulator.scroll(ScrollCommand::Bottom);
        assert!(emulator.scroll_position().at_bottom());
    }

    #[test]
    fn selection_is_forwarded_as_text() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"hello world");
        emulator.apply_selection(SelectionCommand::Start {
            anchor: GridPoint { line: 0, col: 0 },
            side: SelectionSide::Left,
            kind: SelectionKind::Simple,
        });
        emulator.apply_selection(SelectionCommand::Update {
            point: GridPoint { line: 0, col: 4 },
            side: SelectionSide::Right,
        });

        assert!(emulator.selection().is_some());
        assert_eq!(emulator.selection_text().as_deref(), Some("hello"));

        emulator.apply_selection(SelectionCommand::Clear);
        assert!(emulator.selection().is_none());
    }

    #[test]
    fn search_and_hyperlink_are_forwarded() {
        let mut emulator = emulator();
        advance_all(
            &mut emulator,
            b"\x1b]8;;https://cacharrito.dev\x1b\\hello\x1b]8;;\x1b\\ world",
        );

        let mut query = SearchQuery::new("hello").unwrap();
        let found = emulator
            .search(
                &mut query,
                GridPoint { line: 0, col: 0 },
                SearchDirection::Forward,
            )
            .expect("match");
        assert_eq!(found.start, GridPoint { line: 0, col: 0 });
        assert_eq!(found.end, GridPoint { line: 0, col: 4 });

        let link = emulator
            .hyperlink_at(GridPoint { line: 0, col: 1 })
            .expect("link");
        assert_eq!(link.uri, "https://cacharrito.dev");
        assert!(
            emulator
                .hyperlink_at(GridPoint { line: 0, col: 7 })
                .is_none()
        );
    }

    #[test]
    fn history_usage_and_bytes_are_exposed() {
        let mut emulator = emulator();
        for _ in 0..10 {
            advance_all(&mut emulator, b"x\r\n");
        }
        let usage = emulator.history_usage();
        assert!(usage.lines > 0);
        assert_eq!(usage.cells, usage.lines * usize::from(emulator.size().cols));
        assert_eq!(emulator.history_usage().bytes, usage.bytes);
    }

    #[test]
    fn prompt_marks_and_cwd() {
        let mut emulator = emulator();
        advance_all(&mut emulator, b"\x1b]133;A\x07");
        advance_all(&mut emulator, b"\x1b]133;D;0\x07");
        advance_all(&mut emulator, b"\x1b]7;file://host/tmp\x07");
        assert_eq!(
            term_events(emulator.take_events()),
            vec![
                TermEvent::PromptMark(PromptMark::PromptStart),
                TermEvent::PromptMark(PromptMark::CommandFinished(Some(0))),
                TermEvent::WorkingDirectory("/tmp".into()),
            ]
        );
    }
}
