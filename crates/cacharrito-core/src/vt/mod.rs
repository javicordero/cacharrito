//! M1: terminal emulator wrapper, grid/scrollback and damage.
//!
//! [`VtEmulator`] wraps `alacritty_terminal::Term` behind Cacharrito's frozen
//! [`Emulator`](crate::Emulator) contract: it owns the `vte::ansi::Processor`,
//! enforces the parse budget, converts the engine's damage into
//! [`FrameDamage`](crate::FrameDamage), exposes the visible screen as
//! [`ScreenView`](crate::ScreenView), fills a reusable
//! [`ViewBuffer`](crate::ViewBuffer) from damage and maps `TermMode` to
//! [`TermModes`](crate::TermModes).
//!
//! Scrollback follows docs/architecture/01-core-engine-pty.md §5: 10,000 lines
//! by default, 100,000 hard maximum and a per-pane byte budget (64 MiB by
//! default) approximated as `budget / (cols * size_of::<Cell>())`. The
//! effective limit is the minimum of the three.

mod damage;
pub mod engine;
mod links;
mod modes;
mod view;

pub use engine::VtEmulator;
pub use links::{DetectedLink, detect_link_at, file_uri_to_path};

use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::search::RegexSearch;

/// Compiled search pattern owned by Cacharrito.
///
/// Wraps the engine's regex handle so callers can keep a query between
/// searches without depending on `alacritty_terminal`.
#[derive(Clone, Debug)]
pub struct SearchQuery {
    regex: RegexSearch,
    /// The literal text and its case sensitivity when `literal` built this
    /// query; `None` for a raw regex. `search_all` uses it for a direct scan
    /// (see the `view` module); single-step `search` always uses the engine
    /// DFA. Case-insensitive follows the engine rule: a pattern with no
    /// uppercase character matches case-insensitively.
    literal: Option<(String, bool)>,
}

impl SearchQuery {
    /// Compile `pattern`; `None` when it is not a valid regex.
    pub fn new(pattern: &str) -> Option<Self> {
        RegexSearch::new(pattern).ok().map(|regex| Self {
            regex,
            literal: None,
        })
    }

    /// Compile `text` as a literal search: every regex metacharacter is
    /// escaped first, so the user-facing find box never exposes regex
    /// syntax (a typed `[` finds a bracket, not an error). `None` for
    /// empty text, which by definition matches nothing.
    pub fn literal(text: &str) -> Option<Self> {
        if text.is_empty() {
            return None;
        }
        RegexSearch::new(&escape_regex_literal(text))
            .ok()
            .map(|regex| {
                let case_insensitive = !text.chars().any(|ch| ch.is_uppercase());
                Self {
                    regex,
                    literal: Some((text.to_string(), case_insensitive)),
                }
            })
    }

    /// Engine handle for the VT internals.
    pub(crate) fn regex(&mut self) -> &mut RegexSearch {
        &mut self.regex
    }

    /// Literal text and case-insensitivity, when built via `literal`.
    pub(crate) fn literal_text(&self) -> Option<(&str, bool)> {
        self.literal.as_ref().map(|(text, ci)| (text.as_str(), *ci))
    }
}

/// Escape every character with special meaning in the regex dialect the
/// engine compiles, so `pattern` matches `text` itself.
fn escape_regex_literal(text: &str) -> String {
    const META: &[char] = &[
        '\\', '.', '+', '*', '?', '(', ')', '|', '[', ']', '{', '}', '^', '$', '#', '&', '-', '~',
    ];
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        if META.contains(&ch) {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

/// Scrollback lines kept by default (docs/ARCHITECTURE.md §4, ADR 01 §5).
pub const SCROLLBACK_DEFAULT_LINES: usize = 10_000;

/// Hard cap on scrollback lines, mirroring Alacritty's own maximum.
pub const SCROLLBACK_MAX_LINES: usize = 100_000;

/// Default byte budget for scrollback (ADR 01 §5; to be measured, Q3).
pub const SCROLLBACK_DEFAULT_BYTES: usize = 64 * 1024 * 1024;

/// Scrollback policy for one pane: a line cap and a byte budget.
///
/// The byte budget is approximated from the cell size, so the effective line
/// limit shrinks as the grid gets wider and is recomputed on every resize.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollbackConfig {
    /// Requested history lines; values above [`SCROLLBACK_MAX_LINES`] are clamped.
    pub lines: usize,
    /// Approximate memory budget for the history.
    pub max_bytes: usize,
}

impl Default for ScrollbackConfig {
    fn default() -> Self {
        Self {
            lines: SCROLLBACK_DEFAULT_LINES,
            max_bytes: SCROLLBACK_DEFAULT_BYTES,
        }
    }
}

impl ScrollbackConfig {
    pub const fn new(lines: usize, max_bytes: usize) -> Self {
        Self { lines, max_bytes }
    }

    /// Effective history lines for a grid `cols` wide.
    pub fn effective_lines(&self, cols: u16) -> usize {
        effective_scrollback_lines(self.lines, self.max_bytes, cols)
    }
}

/// The minimum of the requested lines, the hard maximum and the byte budget.
///
/// One history line costs roughly `cols * size_of::<Cell>()` bytes; the byte
/// budget is converted to lines with that approximation (ADR 01 §5).
pub fn effective_scrollback_lines(lines: usize, max_bytes: usize, cols: u16) -> usize {
    let cols = usize::from(cols.max(1));
    let line_bytes = cols.saturating_mul(std::mem::size_of::<Cell>()).max(1);
    lines.min(SCROLLBACK_MAX_LINES).min(max_bytes / line_bytes)
}

/// Approximate bytes of `lines` history lines on a grid `cols` wide.
///
/// One cell costs `size_of::<Cell>()`; per-cell extras (combining marks,
/// hyperlink pointers) live behind `Cell::extra` and are not counted, so this
/// is a lower bound for the real scrollback footprint.
pub fn history_bytes(lines: usize, cols: usize) -> usize {
    lines
        .saturating_mul(cols)
        .saturating_mul(std::mem::size_of::<Cell>())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TermSize;

    #[test]
    fn literal_query_escapes_regex_metacharacters() {
        // Each of these is invalid or special as regex; as literal text
        // every one must still compile.
        for text in ["[", "(", "a.b", "a\\b", "^$", "a+b*", "x|y", "{2}", "#tag"] {
            assert!(SearchQuery::literal(text).is_some(), "literal: {text}");
        }
        assert!(SearchQuery::literal("").is_none(), "empty matches nothing");
    }

    #[test]
    fn default_scrollback_is_ten_thousand_lines() {
        let config = ScrollbackConfig::default();
        assert_eq!(config.lines, SCROLLBACK_DEFAULT_LINES);
        assert_eq!(config.max_bytes, SCROLLBACK_DEFAULT_BYTES);
    }

    #[test]
    fn line_limit_is_capped_at_one_hundred_thousand() {
        assert_eq!(
            effective_scrollback_lines(1_000_000, usize::MAX, 80),
            SCROLLBACK_MAX_LINES
        );
        assert_eq!(
            effective_scrollback_lines(SCROLLBACK_MAX_LINES, usize::MAX, 80),
            SCROLLBACK_MAX_LINES
        );
    }

    #[test]
    fn byte_budget_limits_history_on_wide_grids() {
        let line_bytes = 200 * std::mem::size_of::<Cell>();
        let budget = line_bytes * 7;
        assert_eq!(effective_scrollback_lines(10_000, budget, 200), 7);
        // The same budget allows more lines on a narrow grid.
        assert_eq!(effective_scrollback_lines(10_000, budget, 100), 14);
    }

    #[test]
    fn effective_limit_is_the_minimum_of_the_three() {
        let line_bytes = 80 * std::mem::size_of::<Cell>();
        // Lines are the smallest.
        assert_eq!(effective_scrollback_lines(5, line_bytes * 100, 80), 5);
        // Bytes are the smallest.
        assert_eq!(effective_scrollback_lines(100_000, line_bytes * 5, 80), 5);
        // The hard maximum is the smallest.
        assert_eq!(
            effective_scrollback_lines(usize::MAX, usize::MAX, 80),
            SCROLLBACK_MAX_LINES
        );
    }

    #[test]
    fn zero_columns_still_has_a_positive_line_cost() {
        assert_eq!(effective_scrollback_lines(10, usize::MAX, 0), 10);
        assert_eq!(effective_scrollback_lines(10, 0, 80), 0);
    }

    #[test]
    fn history_bytes_scale_with_lines_and_columns() {
        let line = 80 * std::mem::size_of::<Cell>();
        assert_eq!(history_bytes(10, 80), line * 10);
        assert_eq!(history_bytes(0, 80), 0);
        assert_eq!(history_bytes(10, 0), 0);
        assert_eq!(history_bytes(usize::MAX, 2), usize::MAX);
    }

    #[test]
    fn sizes_are_clamped_to_one_cell() {
        assert_eq!(TermSize::new(0, 0).normalised(), TermSize::new(1, 1));
        assert_eq!(TermSize::new(80, 24).normalised(), TermSize::new(80, 24));
    }
}
