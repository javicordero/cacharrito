//! `cacharrito-core`: terminal emulation, PTY and session management.
//!
//! This crate is the headless heart of Cacharrito. It must never depend on Rune, winit, wgpu or
//! Wayland (docs/ARCHITECTURE.md §2), so everything here is plain Rust and testable without a
//! display server. The contract types below are Cacharrito-owned plain data
//! (docs/PLAN.md §2): the engine stays behind the [`Emulator`] trait, so the render
//! model ([`ViewBuffer`], [`CellView`]) can evolve without leaking
//! `alacritty_terminal` types into the UI boundary.

// Implementation modules, owned by the milestones noted in each file.
pub mod osc; // M3
pub mod pty; // M4
pub mod session; // M4
pub mod unicode; // M2
pub mod vt; // M1

use std::collections::HashMap;
use std::fmt;
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Geometry and parse budget
// ---------------------------------------------------------------------------

/// Size of a terminal grid, in cells.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TermSize {
    pub cols: u16,
    pub rows: u16,
}

impl TermSize {
    pub const fn new(cols: u16, rows: u16) -> Self {
        Self { cols, rows }
    }

    /// Clamp to at least one row and one column.
    pub const fn normalised(self) -> Self {
        Self {
            cols: if self.cols == 0 { 1 } else { self.cols },
            rows: if self.rows == 0 { 1 } else { self.rows },
        }
    }
}

/// Work allowed for one [`Emulator::advance`] call: at most `max_bytes` and `max_time`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseBudget {
    pub max_bytes: usize,
    pub max_time: Duration,
}

impl Default for ParseBudget {
    fn default() -> Self {
        // docs/ARCHITECTURE.md §5: 256 KiB or 2 ms per frame.
        Self {
            max_bytes: 256 * 1024,
            max_time: Duration::from_millis(2),
        }
    }
}

/// What an emulator consumed from a byte slice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOutcome {
    /// Bytes consumed by the parser.
    pub consumed: usize,
    /// True when the parse stopped because the budget ran out; the rest waits for the next call.
    pub budget_exhausted: bool,
}

// ---------------------------------------------------------------------------
// Screen view and damage
// ---------------------------------------------------------------------------

/// Extra zero-width characters kept next to a cell's base character (docs/ARCHITECTURE.md H2).
pub const CELL_EXTRAS: usize = 9;

/// Underline style of a cell (SGR 4:x).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum UnderlineStyle {
    #[default]
    None = 0,
    Single = 1,
    Double = 2,
    Curly = 3,
    Dotted = 4,
    Dashed = 5,
}

/// One terminal cell as seen by the UI. Plain data: no Rune types, no heap.
///
/// `width` is the number of columns the cell covers: 2 for a wide glyph, 0 for
/// its trailing spacer (and for the leading spacer written when a wide glyph
/// does not fit at the end of a row), 1 otherwise. A renderer must skip the
/// glyph and the underline of `width == 0` cells but may paint their background.
/// Hyperlinks are interned per row, so `link` is compact and resolves through
/// [`RowView::link`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellView {
    /// Base character of the grapheme cluster.
    pub ch: char,
    pub fg: Color,
    pub bg: Color,
    /// Color of the underline; [`Color::Default`] means "use `fg`".
    pub underline_color: Color,
    /// Zero-width extras of the same cluster (combining marks, ZWJ payload).
    pub extras: [char; CELL_EXTRAS],
    /// Number of used entries in [`CellView::extras`].
    pub extras_len: u8,
    /// Columns occupied by the cluster (2 wide, 1 normal, 0 spacer).
    pub width: u8,
    pub attrs: CellAttrs,
    /// Hyperlink covering this cell, scoped to its row.
    pub link: LinkId,
}

impl Default for CellView {
    fn default() -> Self {
        Self {
            ch: ' ',
            fg: Color::Default,
            bg: Color::Default,
            underline_color: Color::Default,
            extras: ['\0'; CELL_EXTRAS],
            extras_len: 0,
            width: 1,
            attrs: CellAttrs::default(),
            link: LinkId::NONE,
        }
    }
}

impl CellView {
    /// The full grapheme cluster: base character followed by its zero-width extras.
    pub fn cluster(&self) -> impl Iterator<Item = char> + '_ {
        std::iter::once(self.ch).chain(self.extras[..usize::from(self.extras_len)].iter().copied())
    }

    /// True for the first column of a two-column glyph.
    pub fn is_wide(&self) -> bool {
        self.width == 2
    }

    /// True for a wide-glyph spacer or a leading spacer: no glyph of its own.
    pub fn is_spacer(&self) -> bool {
        self.width == 0
    }

    /// The glyph to draw, or `None` for spacers.
    pub fn glyph(&self) -> Option<char> {
        (self.width != 0).then_some(self.ch)
    }
}

/// Identifier of a hyperlink inside one row's [`LinkTable`]; [`LinkId::NONE`]
/// means the cell has no link.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LinkId(u32);

impl LinkId {
    pub const NONE: Self = Self(0);

    pub(crate) const fn from_index(index: usize) -> Self {
        Self(index as u32 + 1)
    }

    pub const fn is_none(self) -> bool {
        self.0 == 0
    }

    /// Zero-based slot in the row's link table.
    pub const fn index(self) -> Option<usize> {
        if self.0 == 0 {
            None
        } else {
            Some((self.0 - 1) as usize)
        }
    }
}

/// Interned hyperlinks of one row: equal links share a [`LinkId`].
#[derive(Debug, Default)]
pub struct LinkTable {
    links: Vec<Hyperlink>,
    index: HashMap<(String, String), LinkId>,
}

impl LinkTable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every link; ids become invalid.
    pub fn clear(&mut self) {
        self.links.clear();
        self.index.clear();
    }

    /// Intern `link`, returning its row-local id.
    pub fn intern(&mut self, link: &Hyperlink) -> LinkId {
        let key = (link.id.clone().unwrap_or_default(), link.uri.clone());
        if let Some(id) = self.index.get(&key) {
            return *id;
        }
        let id = LinkId::from_index(self.links.len());
        self.links.push(link.clone());
        self.index.insert(key, id);
        id
    }

    pub fn get(&self, id: LinkId) -> Option<&Hyperlink> {
        self.links.get(id.index()?)
    }

    pub fn len(&self) -> usize {
        self.links.len()
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }
}

/// A cell color. Indexed values are ANSI palette entries; RGB values are true color.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Color {
    #[default]
    Default,
    Indexed(u8),
    Rgb(u8, u8, u8),
}

/// One row of a [`ViewBuffer`], with its generation for UI memoization.
#[derive(Clone, Copy, Debug)]
pub struct RowView<'a> {
    pub row: usize,
    /// Bumped every time the row is invalidated; `(row, generation)` is a
    /// stable memo key.
    pub generation: u64,
    pub cells: &'a [CellView],
    links: &'a LinkTable,
}

impl<'a> RowView<'a> {
    pub fn cell(&self, col: usize) -> Option<&'a CellView> {
        self.cells.get(col)
    }

    /// Resolve a cell's [`LinkId`] inside this row.
    pub fn link(&self, id: LinkId) -> Option<&'a Hyperlink> {
        self.links.get(id)
    }
}

/// Reusable row-buffered screen.
///
/// Rows are allocated once per size and rebuilt only when invalidated by
/// [`ViewBuffer::invalidate`] (the rows in a [`FrameDamage`]) or by a resize.
/// Every invalidation bumps a generation, so the UI can memoize by
/// `(row, generation)` and the renderer can skip clean rows entirely.
#[derive(Debug)]
pub struct ViewBuffer {
    size: TermSize,
    generation: u64,
    rows: Vec<RowBuffer>,
}

#[derive(Debug)]
struct RowBuffer {
    cells: Vec<CellView>,
    links: LinkTable,
    generation: u64,
    dirty: bool,
}

impl Default for ViewBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl ViewBuffer {
    pub fn new() -> Self {
        Self {
            size: TermSize::default(),
            generation: 0,
            rows: Vec::new(),
        }
    }

    /// Empty buffer already sized for a grid.
    pub fn with_size(size: TermSize) -> Self {
        let mut buffer = Self::new();
        buffer.resize(size);
        buffer
    }

    pub fn size(&self) -> TermSize {
        self.size
    }

    /// Last issued generation; each row carries the generation it was last
    /// invalidated with.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }

    /// Resize the row buffers in place.
    ///
    /// Existing row allocations survive when the width does not change, and
    /// every row is invalidated because the grid geometry changed.
    pub fn resize(&mut self, size: TermSize) {
        let cols = usize::from(size.cols);
        let rows = usize::from(size.rows);
        if self.size == size && self.rows.len() == rows {
            return;
        }

        self.rows.resize_with(rows, || RowBuffer {
            cells: Vec::new(),
            links: LinkTable::new(),
            generation: 0,
            dirty: true,
        });
        self.rows.truncate(rows);
        for row in &mut self.rows {
            row.cells.resize(cols, CellView::default());
            row.links.clear();
            row.dirty = true;
        }
        self.size = size;
        self.invalidate_all();
    }

    /// Invalidate the rows covered by `damage`.
    ///
    /// The row is the unit of rebuild, so the column bounds of each
    /// [`RowDamage`] are not used here.
    pub fn invalidate(&mut self, damage: &FrameDamage) {
        if damage.full {
            self.invalidate_all();
            return;
        }
        if damage.rows.is_empty() {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        for row in &damage.rows {
            if let Some(buffer) = self.rows.get_mut(row.row) {
                buffer.generation = generation;
                buffer.dirty = true;
            }
        }
    }

    /// Invalidate every row (full repaint, theme change, resize).
    pub fn invalidate_all(&mut self) {
        self.generation += 1;
        let generation = self.generation;
        for row in &mut self.rows {
            row.generation = generation;
            row.dirty = true;
        }
    }

    /// True when the row still has to be rebuilt.
    pub fn row_dirty(&self, row: usize) -> bool {
        self.rows.get(row).is_some_and(|buffer| buffer.dirty)
    }

    pub fn row(&self, row: usize) -> Option<RowView<'_>> {
        let buffer = self.rows.get(row)?;
        Some(RowView {
            row,
            generation: buffer.generation,
            cells: &buffer.cells,
            links: &buffer.links,
        })
    }

    pub fn rows(&self) -> impl Iterator<Item = RowView<'_>> {
        self.rows.iter().enumerate().map(|(row, buffer)| RowView {
            row,
            generation: buffer.generation,
            cells: &buffer.cells,
            links: &buffer.links,
        })
    }

    pub fn cell(&self, row: usize, col: usize) -> Option<&CellView> {
        self.rows.get(row)?.cells.get(col)
    }

    /// Resolve a hyperlink stored in a row's link table.
    pub fn link(&self, row: usize, id: LinkId) -> Option<&Hyperlink> {
        self.rows.get(row)?.links.get(id)
    }

    /// Copy the damaged rows out of a completed [`ScreenView`].
    ///
    /// This is the generic path (the default [`Emulator::render`]); the VT
    /// engine can fill rows straight from its grid instead.
    pub fn update_from_view(&mut self, view: &ScreenView<'_>, damage: &FrameDamage) {
        self.resize(view.size);
        self.invalidate(damage);

        let cols = usize::from(view.size.cols);
        let rows = usize::from(view.size.rows);
        if cols == 0 || rows == 0 || view.cells.len() < cols * rows {
            return;
        }

        for row in 0..rows {
            if !self.row_dirty(row) {
                continue;
            }
            if let Some((cells, links)) = self.row_parts_mut(row) {
                links.clear();
                let start = row * cols;
                cells.copy_from_slice(&view.cells[start..start + cols]);
            }
            self.finish_row(row);
        }
    }

    /// Row cells and link table for a rebuild (the two borrows are disjoint).
    pub(crate) fn row_parts_mut(
        &mut self,
        row: usize,
    ) -> Option<(&mut [CellView], &mut LinkTable)> {
        let buffer = self.rows.get_mut(row)?;
        Some((&mut buffer.cells, &mut buffer.links))
    }

    /// Mark a rebuilt row clean.
    pub(crate) fn finish_row(&mut self, row: usize) {
        if let Some(buffer) = self.rows.get_mut(row) {
            buffer.dirty = false;
        }
    }
}

/// SGR attributes of a cell, packed in one `u16`.
///
/// Seven independent flags plus a three-bit [`UnderlineStyle`] keep
/// [`CellView`] small and `Copy`. Read them with the accessors
/// (`attrs.bold()`, `attrs.underline()`) instead of fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct CellAttrs(u16);

impl CellAttrs {
    pub const BOLD: Self = Self(1 << 0);
    pub const DIM: Self = Self(1 << 1);
    pub const ITALIC: Self = Self(1 << 2);
    /// The engine does not report blink yet; the bit is reserved.
    pub const BLINK: Self = Self(1 << 3);
    pub const REVERSE: Self = Self(1 << 4);
    pub const HIDDEN: Self = Self(1 << 5);
    pub const STRIKETHROUGH: Self = Self(1 << 6);

    const UNDERLINE_SHIFT: u16 = 7;
    const UNDERLINE_MASK: u16 = 0b111 << Self::UNDERLINE_SHIFT;

    /// No attributes.
    pub const fn empty() -> Self {
        Self(0)
    }

    /// Attribute set from raw bits (FFI, tests).
    pub const fn from_bits(bits: u16) -> Self {
        Self(bits)
    }

    /// Raw bits (FFI, tests).
    pub const fn bits(self) -> u16 {
        self.0
    }

    /// True when every attribute in `other` is set.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// True when any attribute in `other` is set.
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// The union of both sets.
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// `self` with `attr` added or removed.
    pub const fn set(self, attr: Self, on: bool) -> Self {
        if on {
            self.union(attr)
        } else {
            Self(self.0 & !attr.0)
        }
    }

    pub const fn bold(self) -> bool {
        self.contains(Self::BOLD)
    }

    pub const fn dim(self) -> bool {
        self.contains(Self::DIM)
    }

    pub const fn italic(self) -> bool {
        self.contains(Self::ITALIC)
    }

    pub const fn blink(self) -> bool {
        self.contains(Self::BLINK)
    }

    pub const fn reverse(self) -> bool {
        self.contains(Self::REVERSE)
    }

    pub const fn hidden(self) -> bool {
        self.contains(Self::HIDDEN)
    }

    pub const fn strikethrough(self) -> bool {
        self.contains(Self::STRIKETHROUGH)
    }

    /// Underline style; [`UnderlineStyle::None`] when not underlined.
    pub const fn underline(self) -> UnderlineStyle {
        match (self.0 & Self::UNDERLINE_MASK) >> Self::UNDERLINE_SHIFT {
            1 => UnderlineStyle::Single,
            2 => UnderlineStyle::Double,
            3 => UnderlineStyle::Curly,
            4 => UnderlineStyle::Dotted,
            5 => UnderlineStyle::Dashed,
            _ => UnderlineStyle::None,
        }
    }

    /// `self` with the underline style replaced.
    pub const fn with_underline(self, style: UnderlineStyle) -> Self {
        Self((self.0 & !Self::UNDERLINE_MASK) | ((style as u16) << Self::UNDERLINE_SHIFT))
    }
}

/// Cursor shape reported by the terminal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CursorShape {
    #[default]
    Block,
    Bar,
    Underline,
    HollowBlock,
}

/// Cursor state in viewport coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorView {
    pub row: usize,
    pub col: usize,
    pub shape: CursorShape,
    pub visible: bool,
}

/// Read-only view of the visible screen for one frame.
#[derive(Clone, Copy, Debug)]
pub struct ScreenView<'a> {
    pub size: TermSize,
    pub cursor: CursorView,
    /// Row-major cells, `size.cols * size.rows` entries when complete.
    pub cells: &'a [CellView],
}

impl<'a> ScreenView<'a> {
    /// An empty view, useful for tests and early frames.
    pub fn empty() -> Self {
        Self {
            size: TermSize::default(),
            cursor: CursorView::default(),
            cells: &[],
        }
    }

    /// Cell at viewport position (`row`, `col`), if inside the grid.
    pub fn cell(&self, row: usize, col: usize) -> Option<&CellView> {
        if col >= usize::from(self.size.cols) {
            return None;
        }
        self.cells.get(row * usize::from(self.size.cols) + col)
    }

    /// One complete row, if inside the grid.
    pub fn row(&self, row: usize) -> Option<&'a [CellView]> {
        let cols = usize::from(self.size.cols);
        if row >= usize::from(self.size.rows) || cols == 0 {
            return None;
        }
        self.cells.get(row * cols..row * cols + cols)
    }

    /// Every complete row, in order.
    pub fn rows(&self) -> impl Iterator<Item = &'a [CellView]> + '_ {
        let cols = usize::from(self.size.cols);
        let rows = usize::from(self.size.rows);
        let cells = self.cells;
        (0..rows)
            .filter(move |_| cols > 0)
            .filter_map(move |row| cells.get(row * cols..row * cols + cols))
    }
}

/// One damaged row range in viewport coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RowDamage {
    pub row: usize,
    pub left: usize,
    pub right: usize,
}

/// Damage produced by one frame: what the UI must repaint.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FrameDamage {
    /// The whole viewport changed (resize, alternate screen, theme, scrollback jump).
    pub full: bool,
    pub rows: Vec<RowDamage>,
    pub cursor: bool,
    pub selection: bool,
    /// Hyperlink spans may have changed (repainted rows, cursor link).
    pub links: bool,
}

impl FrameDamage {
    /// Damage that forces a full repaint.
    pub fn whole() -> Self {
        Self {
            full: true,
            ..Self::default()
        }
    }

    pub fn is_empty(&self) -> bool {
        !self.full && self.rows.is_empty() && !self.cursor && !self.selection && !self.links
    }

    /// Record one damaged row, widening an existing entry for the same row.
    pub fn add_row(&mut self, row: RowDamage) {
        match self
            .rows
            .iter_mut()
            .find(|existing| existing.row == row.row)
        {
            Some(existing) => {
                existing.left = existing.left.min(row.left);
                existing.right = existing.right.max(row.right);
            }
            None => self.rows.push(row),
        }
    }

    /// Merge another frame's damage into this one.
    pub fn merge(&mut self, other: FrameDamage) {
        if other.full {
            *self = Self::whole();
            return;
        }
        if self.full {
            return;
        }
        for row in other.rows {
            self.add_row(row);
        }
        self.cursor |= other.cursor;
        self.selection |= other.selection;
        self.links |= other.links;
    }
}

// ---------------------------------------------------------------------------
// Scroll, selection, search and history
// ---------------------------------------------------------------------------

/// Absolute grid position: `line` counts from the top of the scrollback, so
/// negative lines are history and `0` is the first visible row when the
/// viewport is at the bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GridPoint {
    pub line: i32,
    pub col: usize,
}

/// Kind of selection the user started.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionKind {
    /// Free range between anchor and focus.
    Simple,
    /// Rectangular block.
    Block,
    /// Expanded to word boundaries.
    Semantic,
    /// Whole lines.
    Lines,
}

/// Resolved selection in grid coordinates (start <= end).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionRange {
    pub start: GridPoint,
    pub end: GridPoint,
    pub block: bool,
}

/// Which edge of a cell a selection endpoint sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionSide {
    Left,
    Right,
}

/// One selection action from the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectionCommand {
    /// Begin a selection at `anchor`.
    Start {
        anchor: GridPoint,
        side: SelectionSide,
        kind: SelectionKind,
    },
    /// Move the focus endpoint.
    Update {
        point: GridPoint,
        side: SelectionSide,
    },
    Clear,
    SelectAll,
    SelectWord(GridPoint),
    SelectLine(GridPoint),
}

/// Scrollback position of the viewport.
///
/// Fields are private so `offset <= max` always holds and `at_bottom` is
/// derived instead of stored: there is no state where the viewport claims to
/// follow the bottom while it is scrolled up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollPosition {
    offset: usize,
    max: usize,
}

impl ScrollPosition {
    /// Position `offset` lines up in a viewport with `max` history lines.
    pub const fn new(offset: usize, max: usize) -> Self {
        Self {
            offset: if offset > max { max } else { offset },
            max,
        }
    }

    /// Lines scrolled up from the live bottom; `0` is the bottom.
    pub const fn offset(self) -> usize {
        self.offset
    }

    /// Largest offset (history lines).
    pub const fn max(self) -> usize {
        self.max
    }

    /// True while the viewport follows new output (ADR-03 D5 `stick_bottom`).
    pub const fn at_bottom(self) -> bool {
        self.offset == 0
    }
}

/// One scroll request from the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollCommand {
    /// Positive values scroll up into the history, negative values back down.
    Delta(i32),
    PageUp,
    PageDown,
    Top,
    Bottom,
}

/// Direction of a search request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchDirection {
    Forward,
    Backward,
}

/// One regex match in grid coordinates (inclusive).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub start: GridPoint,
    pub end: GridPoint,
}

/// Upper bound on matches collected by one whole-scrollback search.
///
/// The UI caches the result of a single search; capping it keeps a
/// pathological screen (a full scrollback of one repeated character) from
/// allocating without bound. Matches past the cap are simply not visited.
pub const SEARCH_MATCH_LIMIT: usize = 10_000;

/// Scrollback usage of one pane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HistoryUsage {
    /// History lines kept.
    pub lines: usize,
    /// Grid cells those lines occupy (`lines * cols`).
    pub cells: usize,
    /// Approximate bytes (lower bound: per-cell extras are not counted).
    pub bytes: usize,
}

// ---------------------------------------------------------------------------
// Terminal modes
// ---------------------------------------------------------------------------

/// Mouse tracking mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseMode {
    #[default]
    Off,
    /// 1000: press and release only.
    Click,
    /// 1002: press, release and button motion.
    ButtonMotion,
    /// 1003: any motion.
    AnyMotion,
}

/// Mouse report encoding.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MouseEncoding {
    #[default]
    X10,
    Utf8,
    Sgr,
    Urxvt,
    SgrPixels,
}

/// Kitty keyboard protocol flags (subset tracked by Cacharrito).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KittyKeyboard {
    pub disambiguate: bool,
    pub event_types: bool,
    pub alternate_keys: bool,
    pub all_keys_as_escape: bool,
    pub text_as_codepoints: bool,
}

/// Terminal modes the input encoder needs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TermModes {
    pub alternate_screen: bool,
    pub application_cursor: bool,
    pub application_keypad: bool,
    pub bracketed_paste: bool,
    pub focus_reporting: bool,
    pub insert: bool,
    pub line_wrap: bool,
    pub origin: bool,
    pub cursor_visible: bool,
    pub mouse: MouseMode,
    pub mouse_encoding: MouseEncoding,
    pub kitty_keyboard: KittyKeyboard,
}

// ---------------------------------------------------------------------------
// Engine events
// ---------------------------------------------------------------------------

/// Clipboard target named by an OSC sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardTarget {
    Clipboard,
    Primary,
    Selection,
}

/// A hyperlink opened by an OSC 8 sequence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hyperlink {
    pub uri: String,
    pub id: Option<String>,
}

/// Shell-integration prompt mark (OSC 133).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptMark {
    PromptStart,
    CommandStart,
    CommandOutput,
    CommandFinished(Option<i32>),
}

/// Semantic event extracted from the terminal stream, consumed by the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TermEvent {
    Title(String),
    Bell,
    ClipboardStore {
        target: ClipboardTarget,
        text: String,
    },
    ClipboardLoad {
        target: ClipboardTarget,
    },
    ForegroundColorRequest,
    BackgroundColorRequest,
    CursorColorRequest,
    CursorShape(CursorShape),
    Hyperlink(Option<Hyperlink>),
    WorkingDirectory(String),
    PromptMark(PromptMark),
}

/// One event produced by the emulator while parsing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EngineEvent {
    /// Semantic terminal event for the UI.
    Term(TermEvent),
    /// Bytes the terminal must write back to the PTY (DA, DSR, color query,
    /// clipboard load...).
    PtyReply(Vec<u8>),
}

impl EngineEvent {
    /// The semantic event, if this is one.
    pub fn term(&self) -> Option<&TermEvent> {
        match self {
            Self::Term(event) => Some(event),
            Self::PtyReply(_) => None,
        }
    }

    /// The PTY reply bytes, if this is one.
    pub fn pty_reply(&self) -> Option<&[u8]> {
        match self {
            Self::PtyReply(bytes) => Some(bytes),
            Self::Term(_) => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Input from the UI
// ---------------------------------------------------------------------------

/// Keyboard modifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
}

/// Physical key, independent of Rune's event types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyCode {
    Char(char),
    Enter,
    Tab,
    BackTab,
    Backspace,
    Escape,
    Delete,
    Insert,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Function(u8),
}

/// Press/repeat/release, as reported by the kitty protocol.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyKind {
    #[default]
    Press,
    Repeat,
    Release,
}

/// One key event from the UI. `text` is committed text (IME), never preedit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub code: KeyCode,
    pub modifiers: Modifiers,
    pub kind: KeyKind,
    pub text: Option<String>,
}

/// Mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

/// What happened to the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEventKind {
    Press(MouseButton),
    Release(MouseButton),
    Move,
    WheelUp,
    WheelDown,
    WheelLeft,
    WheelRight,
}

/// One mouse event in viewport cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseInput {
    pub kind: MouseEventKind,
    pub row: usize,
    pub col: usize,
    pub modifiers: Modifiers,
}

/// Text pasted by the user; bracketed-paste framing is the encoder's job.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasteInput {
    pub text: String,
}

/// Window focus change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FocusInput {
    pub focused: bool,
}

/// Everything the UI can send to the core.
#[derive(Clone, Debug, PartialEq)]
pub enum UiInput {
    Key(KeyInput),
    Mouse(MouseInput),
    Paste(PasteInput),
    Focus(FocusInput),
    Resize { pane: PaneId, size: PtySize },
}

/// Bytes or control messages for a pane's PTY writer queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PtyWrite {
    Input { pane: PaneId, bytes: Vec<u8> },
    Resize { pane: PaneId, size: PtySize },
    Shutdown { pane: PaneId },
}

// ---------------------------------------------------------------------------
// PTY
// ---------------------------------------------------------------------------

/// PTY size in cells plus optional pixel dimensions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PtySize {
    pub rows: u16,
    pub cols: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl From<TermSize> for PtySize {
    fn from(size: TermSize) -> Self {
        Self {
            rows: size.rows,
            cols: size.cols,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

/// Exit status of the child process.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExitStatus {
    pub code: Option<i32>,
    pub success: bool,
}

/// PTY failure.
#[derive(Debug)]
pub enum PtyError {
    Io(std::io::Error),
    Closed,
    Unsupported(&'static str),
}

impl fmt::Display for PtyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "pty I/O error: {error}"),
            Self::Closed => f.write_str("pty is closed"),
            Self::Unsupported(what) => write!(f, "pty operation not supported: {what}"),
        }
    }
}

impl std::error::Error for PtyError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Closed | Self::Unsupported(_) => None,
        }
    }
}

impl From<std::io::Error> for PtyError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// One PTY-backed child process. Implementations must be `Send` so the session manager can
/// move them between threads.
pub trait PtySession: Send {
    fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError>;
    fn resize(&mut self, size: PtySize) -> Result<(), PtyError>;
    fn drain_output(&mut self, max: usize) -> Vec<u8>;
    fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError>;
    fn terminate(&mut self, grace: Duration);

    /// Working directory of the PTY's foreground process group, when the platform exposes it.
    ///
    /// Linux reads `/proc/<pgid>/cwd` for the group returned by `tcgetpgrp` on the PTY master;
    /// other platforms and test doubles fall back to OSC 7 and the spawn directory.
    fn foreground_cwd(&self) -> Option<std::path::PathBuf> {
        None
    }
}

// ---------------------------------------------------------------------------
// Emulator
// ---------------------------------------------------------------------------

/// Terminal emulator behind Cacharrito's own interface (docs/ARCHITECTURE.md D1).
pub trait Emulator {
    /// Feed PTY bytes to the parser, bounded by `budget`.
    fn advance(&mut self, bytes: &[u8], budget: ParseBudget) -> ParseOutcome;
    /// Resize the grid and reflow if the engine supports it.
    fn resize(&mut self, size: TermSize);
    /// Take the accumulated damage since the last call.
    fn take_damage(&mut self) -> FrameDamage;
    /// Read the visible screen.
    fn view(&self) -> ScreenView<'_>;
    /// Current terminal modes.
    fn modes(&self) -> TermModes;
    /// Metadata for a damage-guided render, without copying the grid.
    fn cursor(&self) -> CursorView {
        self.view().cursor
    }
    fn scroll_position(&self) -> ScrollPosition {
        ScrollPosition::default()
    }
    fn selection(&self) -> Option<SelectionRange> {
        None
    }

    /// Move the viewport without sending input to the child.
    fn scroll(&mut self, _command: ScrollCommand) {}

    /// Next match of `query` from `origin` in `direction`, if any.
    ///
    /// Default: no search support. The VT engine overrides this; the
    /// default keeps test doubles and partial emulators compiling.
    fn search(
        &self,
        _query: &mut SearchQuery,
        _origin: GridPoint,
        _direction: SearchDirection,
    ) -> Option<SearchMatch> {
        None
    }

    /// Every match of `query` in grid order (scrollback first), bounded
    /// by `limit`.
    ///
    /// Matches may span several rows when the searched text wraps; the
    /// caller splits them per row for painting. Default: empty.
    fn search_all(&self, _query: &mut SearchQuery, _limit: usize) -> Vec<SearchMatch> {
        Vec::new()
    }

    /// Hyperlink covering one grid point, if any (Phase B plumbing; the
    /// VT engine resolves the cell under the point).
    fn hyperlink_at(&self, _point: GridPoint) -> Option<Hyperlink> {
        None
    }

    /// Bring `point` into the viewport, scrolling the history if needed.
    /// No-op when the point is already visible. Default: no-op.
    fn scroll_to(&mut self, _point: GridPoint) {}
    /// Update the engine-owned selection without materializing its text.
    fn apply_selection(&mut self, _command: SelectionCommand) {}
    /// Resolve text only when the user requests a copy.
    fn selection_text(&self) -> Option<String> {
        None
    }

    /// Drain the events produced since the last call, in stream order.
    ///
    /// Replies the terminal owes the child (DA, DSR, color queries...) arrive
    /// as [`EngineEvent::PtyReply`]; the session layer writes them back to the
    /// PTY, because a child waiting for a cursor report can block otherwise.
    fn take_events(&mut self) -> Vec<EngineEvent> {
        Vec::new()
    }
    /// Run internal timers that are due even without new bytes (for example
    /// the synchronized-update timeout). Returns true when a timer fired and
    /// the screen may have changed, so the caller must take damage.
    fn poll_timers(&mut self) -> bool {
        false
    }
    /// Deadline of the next internal timer (for example the synchronized-update
    /// timeout), so an event loop can poll when it is due instead of spinning.
    fn next_deadline(&self) -> Option<Instant> {
        None
    }

    /// Fill `buffer` with the damaged rows of this frame, reusing its allocations.
    ///
    /// The default implementation copies the damaged rows out of
    /// [`Emulator::view`]; the VT engine overrides it to read only damaged rows
    /// straight from its grid.
    fn render(&self, buffer: &mut ViewBuffer, damage: &FrameDamage) {
        buffer.update_from_view(&self.view(), damage);
    }
}

// ---------------------------------------------------------------------------
// Core configuration
// ---------------------------------------------------------------------------

/// Plain values the core needs to spawn and run terminals. No file I/O here; the config crate
/// owns TOML parsing and the binary decides where values come from.
#[derive(Clone, Debug)]
pub struct CoreConfig {
    /// Scrollback lines kept per pane.
    pub scrollback_lines: usize,
    /// Hard byte budget for scrollback.
    pub scrollback_max_bytes: usize,
    /// Bounded PTY output buffer per pane.
    pub pty_buffer_bytes: usize,
    /// Maximum bytes parsed per frame.
    pub parse_bytes_per_frame: usize,
    /// Maximum time spent parsing per frame.
    pub parse_time_per_frame: Duration,
    /// Shell to spawn; `None` means the platform default.
    pub shell: Option<String>,
    /// Report local directories from interactive Windows PowerShell prompts.
    pub powershell_cwd: bool,
    /// Report drive paths from interactive cmd.exe prompts.
    pub cmd_cwd: bool,
    /// Extra environment variables for the child.
    pub env: Vec<(String, String)>,
    /// `TERM` value exported to the child.
    pub term: String,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            scrollback_lines: 10_000,
            scrollback_max_bytes: 64 * 1024 * 1024,
            pty_buffer_bytes: 8 * 1024 * 1024,
            parse_bytes_per_frame: 256 * 1024,
            parse_time_per_frame: Duration::from_millis(2),
            shell: None,
            powershell_cwd: true,
            cmd_cwd: true,
            env: Vec::new(),
            term: String::from("xterm-256color"),
        }
    }
}

impl CoreConfig {
    /// The parse budget derived from this configuration.
    pub fn parse_budget(&self) -> ParseBudget {
        ParseBudget {
            max_bytes: self.parse_bytes_per_frame,
            max_time: self.parse_time_per_frame,
        }
    }
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

/// Opaque pane identifier.
///
/// Values are allocated monotonically by `SessionManager` and never reused,
/// so a stale id cannot address a newer pane: the unique value itself is the
/// generation and there is no separate counter to get out of sync.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(u64);

impl PaneId {
    /// Build an id from its raw value (tests, persistence).
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Raw value, for logging and persistence.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// Opaque tab identifier; see [`PaneId`] for the allocation rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TabId(u64);

impl TabId {
    /// Build an id from its raw value (tests, persistence).
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Raw value, for logging and persistence.
    pub const fn value(self) -> u64 {
        self.0
    }
}

/// Split direction of a pane layout node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitAxis {
    Horizontal,
    Vertical,
}

/// Logical layout tree of one tab: leaves are panes.
#[derive(Clone, Debug, PartialEq)]
pub enum LayoutNode {
    Leaf(PaneId),
    Split {
        axis: SplitAxis,
        ratio: f32,
        first: Box<LayoutNode>,
        second: Box<LayoutNode>,
    },
}

/// One tab: a layout tree plus focus and title.
#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    /// Manual title set by the user (double-click rename). Wins over
    /// every automatic source; session-only, never persisted.
    pub manual_title: Option<String>,
    pub focused_pane: Option<PaneId>,
    pub layout: LayoutNode,
}

/// Display title for a tab, by precedence: the manual title, then the
/// focused pane's OSC title, then the basename of its working
/// directory. `None` means the caller supplies its own fallback (the
/// UI's translated untitled label for tabs, the app name for the
/// window). OSC titles are trimmed; the placeholder "Terminal" the
/// engine starts with does not count as a title.
pub fn tab_display_title(
    tab: &Tab,
    pane_title: Option<&str>,
    pane_cwd: Option<&std::path::Path>,
) -> Option<String> {
    if let Some(manual) = tab
        .manual_title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        return Some(manual.to_owned());
    }
    if let Some(title) = pane_title
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != "Terminal")
    {
        return Some(title.to_owned());
    }
    pane_cwd
        .and_then(|cwd| cwd.file_name())
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string_lossy().into_owned())
}

/// The session tree exposed to the UI.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionTree {
    pub tabs: Vec<Tab>,
    pub focused_tab: Option<TabId>,
}

// The real manager lives in `session`; re-exported so `cacharrito_core::SessionManager`
// keeps working without a second, stubbed type in this file.
pub use session::SessionManager;
pub use vt::{DetectedLink, SearchQuery, detect_link_at, file_uri_to_path};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_view_indexes_row_major() {
        let cells = [
            CellView::default(),
            CellView {
                ch: 'x',
                ..CellView::default()
            },
        ];
        let view = ScreenView {
            size: TermSize::new(2, 1),
            cursor: CursorView::default(),
            cells: &cells,
        };
        assert_eq!(view.cell(0, 1).map(|cell| cell.ch), Some('x'));
        assert!(view.cell(0, 2).is_none());
    }

    #[test]
    fn pty_size_follows_term_size() {
        let pty = PtySize::from(TermSize::new(80, 24));
        assert_eq!((pty.cols, pty.rows), (80, 24));
    }

    #[test]
    fn screen_view_exposes_complete_rows() {
        let cells = [CellView::default(); 6];
        let view = ScreenView {
            size: TermSize::new(3, 2),
            cursor: CursorView::default(),
            cells: &cells,
        };
        assert_eq!(view.row(0).map(<[CellView]>::len), Some(3));
        assert!(view.row(2).is_none());
        assert_eq!(view.rows().count(), 2);
    }

    #[test]
    fn cell_attrs_pack_flags_and_underline_style() {
        let attrs = CellAttrs::BOLD
            .union(CellAttrs::ITALIC)
            .with_underline(UnderlineStyle::Curly);
        assert!(attrs.bold());
        assert!(attrs.italic());
        assert!(!attrs.dim());
        assert_eq!(attrs.underline(), UnderlineStyle::Curly);
        assert_eq!(CellAttrs::from_bits(attrs.bits()), attrs);

        let plain = attrs.with_underline(UnderlineStyle::None);
        assert_eq!(plain.underline(), UnderlineStyle::None);
        assert!(plain.bold(), "changing the underline keeps the other flags");

        assert_eq!(
            CellAttrs::empty().set(CellAttrs::DIM, true).bits(),
            CellAttrs::DIM.bits()
        );
        assert!(!CellAttrs::DIM.intersects(CellAttrs::BOLD));
    }

    #[test]
    fn cell_view_stays_compact_and_copy() {
        fn assert_copy<T: Copy>() {}
        assert_copy::<CellView>();
        assert!(
            std::mem::size_of::<CellView>() <= 64,
            "CellView grew to {} bytes",
            std::mem::size_of::<CellView>()
        );
    }

    #[test]
    fn cell_view_width_semantics() {
        let wide = CellView {
            ch: '漢',
            width: 2,
            ..CellView::default()
        };
        let spacer = CellView {
            width: 0,
            ..CellView::default()
        };
        assert!(wide.is_wide());
        assert_eq!(wide.glyph(), Some('漢'));
        assert!(spacer.is_spacer());
        assert_eq!(spacer.glyph(), None);
    }

    #[test]
    fn link_table_interns_equal_links() {
        let first = Hyperlink {
            uri: String::from("https://example.com"),
            id: None,
        };
        let second = Hyperlink {
            uri: String::from("https://example.com"),
            id: None,
        };
        let other = Hyperlink {
            uri: String::from("https://example.org"),
            id: None,
        };
        let mut table = LinkTable::new();
        let a = table.intern(&first);
        let b = table.intern(&second);
        let c = table.intern(&other);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(table.len(), 2);
        assert_eq!(
            table.get(a).map(|link| link.uri.as_str()),
            Some("https://example.com")
        );
        table.clear();
        assert!(table.is_empty());
        assert!(table.get(a).is_none());
    }

    #[test]
    fn view_buffer_copies_only_damaged_rows() {
        let cells: Vec<CellView> = (0..8)
            .map(|i| CellView {
                ch: char::from(b'a' + i),
                ..CellView::default()
            })
            .collect();
        let view = ScreenView {
            size: TermSize::new(4, 2),
            cursor: CursorView::default(),
            cells: &cells,
        };
        let mut buffer = ViewBuffer::new();
        buffer.update_from_view(&view, &FrameDamage::whole());
        let row0_generation = buffer.row(0).unwrap().generation;
        let row0_pointer = buffer.row(0).unwrap().cells.as_ptr();

        let mut changed = cells.clone();
        changed[4] = CellView {
            ch: 'Z',
            ..CellView::default()
        };
        let changed_view = ScreenView {
            size: TermSize::new(4, 2),
            cursor: CursorView::default(),
            cells: &changed,
        };
        buffer.update_from_view(
            &changed_view,
            &FrameDamage {
                rows: vec![RowDamage {
                    row: 1,
                    left: 0,
                    right: 3,
                }],
                ..FrameDamage::default()
            },
        );

        assert_eq!(buffer.row(0).unwrap().generation, row0_generation);
        assert_eq!(buffer.row(0).unwrap().cells.as_ptr(), row0_pointer);
        assert_eq!(buffer.cell(0, 0).unwrap().ch, 'a');
        assert_eq!(buffer.cell(1, 0).unwrap().ch, 'Z');
        assert!(!buffer.row_dirty(0));
        assert!(!buffer.row_dirty(1));
    }

    #[test]
    fn view_buffer_resize_reuses_rows_and_invalidates() {
        let mut buffer = ViewBuffer::with_size(TermSize::new(4, 2));
        let generation = buffer.generation();
        buffer.resize(TermSize::new(4, 2));
        assert_eq!(
            buffer.generation(),
            generation,
            "same size does not invalidate"
        );

        buffer.resize(TermSize::new(6, 3));
        assert_eq!(buffer.row_count(), 3);
        assert_eq!(buffer.row(0).unwrap().cells.len(), 6);
        assert!(buffer.generation() > generation);
        assert!(buffer.row_dirty(0) && buffer.row_dirty(2));
    }

    #[test]
    fn frame_damage_merges_rows_and_flags() {
        let mut damage = FrameDamage {
            rows: vec![RowDamage {
                row: 1,
                left: 2,
                right: 3,
            }],
            cursor: true,
            ..FrameDamage::default()
        };
        damage.merge(FrameDamage {
            rows: vec![
                RowDamage {
                    row: 1,
                    left: 1,
                    right: 5,
                },
                RowDamage {
                    row: 2,
                    left: 0,
                    right: 0,
                },
            ],
            selection: true,
            links: true,
            ..FrameDamage::default()
        });

        assert_eq!(damage.rows.len(), 2);
        assert_eq!(
            damage.rows[0],
            RowDamage {
                row: 1,
                left: 1,
                right: 5
            }
        );
        assert!(damage.cursor && damage.selection && damage.links);

        damage.merge(FrameDamage::whole());
        assert!(damage.full);
        assert!(damage.rows.is_empty());
    }

    #[test]
    fn frame_damage_links_count_as_content() {
        let damage = FrameDamage {
            links: true,
            ..FrameDamage::default()
        };
        assert!(!damage.is_empty());
    }

    /// Minimal emulator that implements only the required trait methods:
    /// the search/hyperlink defaults must answer "nothing" for it.
    struct StubEmulator;

    impl Emulator for StubEmulator {
        fn advance(&mut self, _bytes: &[u8], _budget: ParseBudget) -> ParseOutcome {
            ParseOutcome::default()
        }
        fn resize(&mut self, _size: TermSize) {}
        fn take_damage(&mut self) -> FrameDamage {
            FrameDamage::default()
        }
        fn view(&self) -> ScreenView<'_> {
            ScreenView::empty()
        }
        fn modes(&self) -> TermModes {
            TermModes::default()
        }
    }

    #[test]
    fn emulator_search_defaults_answer_nothing() {
        let mut stub = StubEmulator;
        let mut query = SearchQuery::literal("hello").unwrap();
        let origin = GridPoint { line: 0, col: 0 };
        assert!(Emulator::search(&stub, &mut query, origin, SearchDirection::Forward).is_none());
        assert!(Emulator::search_all(&stub, &mut query, 10).is_empty());
        assert!(Emulator::hyperlink_at(&stub, origin).is_none());
        // Default scroll_to is a harmless no-op.
        Emulator::scroll_to(&mut stub, origin);
    }

    #[test]
    fn scroll_position_derives_at_bottom() {
        assert!(ScrollPosition::new(0, 10).at_bottom());
        assert!(!ScrollPosition::new(3, 10).at_bottom());
        // `offset` can never exceed `max`.
        let clamped = ScrollPosition::new(30, 10);
        assert_eq!((clamped.offset(), clamped.max()), (10, 10));
        assert!(!clamped.at_bottom());
    }
}
