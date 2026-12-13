//! Character width helpers for the UI layer.
//!
//! **Decision.** The grid's cell widths are owned by \`alacritty_terminal\`:
//! [\`CellView::width\`](crate::CellView) mirrors its \`WIDE_CHAR\` flag, so
//! re-deriving layout here would only risk disagreeing with the engine. What
//! the engine cannot provide is the width of arbitrary text the UI draws
//! outside the grid (tabs, window titles, IME preedit, selection overlays,
//! clipboard previews), so this module implements exactly that and nothing
//! else.
//!
//! Widths follow \`unicode-width\`: East Asian Wide/Fullwidth characters are 2
//! columns, combining marks and other zero-width characters are 0, control
//! characters (which \`unicode-width\` reports as \`None\`) are 0, and everything
//! else is 1. East Asian Ambiguous characters stay narrow, which is what
//! terminals do by default.

use unicode_width::UnicodeWidthChar;

/// Display width of one character in terminal columns.
///
/// Returns 0 for control characters (including \`\t\`, whose real width depends
/// on the current column), 2 for wide characters and 1 for the rest.
pub fn char_width(ch: char) -> u8 {
    match ch.width() {
        Some(width) if width >= 2 => 2,
        Some(width) => width as u8,
        None => 0,
    }
}

/// Sum of [\`char_width\`] over \`text\`.
pub fn str_width(text: &str) -> usize {
    text.chars().map(|ch| usize::from(char_width(ch))).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ascii_is_one_column() {
        assert_eq!(char_width('a'), 1);
        assert_eq!(char_width(' '), 1);
        assert_eq!(str_width("hello"), 5);
    }

    #[test]
    fn wide_characters_are_two_columns() {
        assert_eq!(char_width('界'), 2);
        assert_eq!(char_width('😀'), 2);
        assert_eq!(str_width("a界"), 3);
    }

    #[test]
    fn combining_and_zero_width_are_zero() {
        assert_eq!(char_width('\u{301}'), 0); // combining acute
        assert_eq!(char_width('\u{200b}'), 0); // zero width space
        assert_eq!(str_width("e\u{301}"), 1);
    }

    #[test]
    fn control_characters_are_zero() {
        assert_eq!(char_width('\0'), 0);
        assert_eq!(char_width('\t'), 0);
        assert_eq!(char_width('\u{7f}'), 0);
    }

    #[test]
    fn empty_text_is_zero() {
        assert_eq!(str_width(""), 0);
    }
}
