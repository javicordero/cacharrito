//! Mapping from the engine's \`TermMode\` to Cacharrito's [\`TermModes\`], plus a small
//! scanner for the DEC private modes \`alacritty_terminal\` 0.26 does not track.
//!
//! \`TermMode\` covers every mode [\`TermModes\`] exposes except the mouse
//! encodings 1015 (urxvt) and 1016 (SGR pixels): the engine parses them but
//! discards them as unknown. [\`ModeTracker\`] watches the same byte stream for
//! \`CSI ? <modes> h|l\` and remembers the most recently enabled encoding among
//! 1005/1006/1015/1016, so [\`term_modes\`] can report all five
//! [\`MouseEncoding\`] variants.

use alacritty_terminal::term::TermMode;

use crate::{KittyKeyboard, MouseEncoding, MouseMode, TermModes};

/// Mouse encoding modes tracked outside \`TermMode\`, in precedence order.
const TRACKED_ENCODINGS: [u16; 4] = [1005, 1006, 1015, 1016];

/// Extra DEC private modes that \`TermMode\` does not expose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ExtraModes {
    /// Most recently enabled mouse encoding among 1005/1006/1015/1016.
    pub last_mouse_encoding: Option<u16>,
}

/// Map the engine's mode flags plus [\`ExtraModes\`] to Cacharrito's [\`TermModes\`].
pub(crate) fn term_modes(mode: TermMode, extra: ExtraModes) -> TermModes {
    TermModes {
        alternate_screen: mode.contains(TermMode::ALT_SCREEN),
        application_cursor: mode.contains(TermMode::APP_CURSOR),
        application_keypad: mode.contains(TermMode::APP_KEYPAD),
        bracketed_paste: mode.contains(TermMode::BRACKETED_PASTE),
        focus_reporting: mode.contains(TermMode::FOCUS_IN_OUT),
        insert: mode.contains(TermMode::INSERT),
        line_wrap: mode.contains(TermMode::LINE_WRAP),
        origin: mode.contains(TermMode::ORIGIN),
        cursor_visible: mode.contains(TermMode::SHOW_CURSOR),
        mouse: mouse_mode(mode),
        mouse_encoding: mouse_encoding(mode, extra),
        kitty_keyboard: KittyKeyboard {
            disambiguate: mode.contains(TermMode::DISAMBIGUATE_ESC_CODES),
            event_types: mode.contains(TermMode::REPORT_EVENT_TYPES),
            alternate_keys: mode.contains(TermMode::REPORT_ALTERNATE_KEYS),
            all_keys_as_escape: mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC),
            text_as_codepoints: mode.contains(TermMode::REPORT_ASSOCIATED_TEXT),
        },
    }
}

fn mouse_mode(mode: TermMode) -> MouseMode {
    if mode.contains(TermMode::MOUSE_MOTION) {
        MouseMode::AnyMotion
    } else if mode.contains(TermMode::MOUSE_DRAG) {
        MouseMode::ButtonMotion
    } else if mode.contains(TermMode::MOUSE_REPORT_CLICK) {
        MouseMode::Click
    } else {
        MouseMode::Off
    }
}

fn mouse_encoding(mode: TermMode, extra: ExtraModes) -> MouseEncoding {
    // 1015/1016 are invisible to TermMode, so the tracker's most recently
    // enabled mode wins when it knows one. Otherwise fall back to the flags
    // alacritty itself maintains for 1005/1006.
    match extra.last_mouse_encoding {
        Some(1016) => MouseEncoding::SgrPixels,
        Some(1015) => MouseEncoding::Urxvt,
        Some(1006) => MouseEncoding::Sgr,
        Some(1005) => MouseEncoding::Utf8,
        _ => {
            if mode.contains(TermMode::SGR_MOUSE) {
                MouseEncoding::Sgr
            } else if mode.contains(TermMode::UTF8_MOUSE) {
                MouseEncoding::Utf8
            } else {
                MouseEncoding::X10
            }
        }
    }
}

const MAX_PARAMS: usize = 16;
const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;
const C1_CSI: u8 = 0x9b;
const C1_OSC: u8 = 0x9d;
const C1_ST: u8 = 0x9c;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ScanState {
    #[default]
    Ground,
    Escape,
    Csi,
    Osc,
    OscEscape,
}

/// Incremental scanner for \`CSI ? <modes> h|l\`.
///
/// It is OSC-aware (payloads of OSC strings are not interpreted as modes), and
/// keeps partial state between calls so chunk boundaries do not matter.
#[derive(Clone, Debug, Default)]
pub struct ModeTracker {
    state: ScanState,
    params: [u16; MAX_PARAMS],
    params_len: usize,
    current: u16,
    has_current: bool,
    private: bool,
    /// Enabled tracked encodings, oldest first.
    order: [u16; TRACKED_ENCODINGS.len()],
    order_len: usize,
}

impl ModeTracker {
    /// The extra modes observed so far.
    pub fn extra(&self) -> ExtraModes {
        ExtraModes {
            last_mouse_encoding: self.order[..self.order_len].last().copied(),
        }
    }

    /// Feed the next bytes of the terminal stream.
    pub fn advance(&mut self, bytes: &[u8]) {
        let mut i = 0;
        while i < bytes.len() {
            if self.state == ScanState::Ground {
                // Ordinary text dominates the stream: skip ahead to the
                // next byte that can start a sequence instead of
                // dispatching the state machine per byte.
                match bytes[i..]
                    .iter()
                    .position(|&b| b == ESC || b == C1_CSI || b == C1_OSC)
                {
                    Some(off) => i += off,
                    None => return,
                }
            }
            let byte = bytes[i];
            i += 1;
            match self.state {
                ScanState::Ground => match byte {
                    ESC => self.state = ScanState::Escape,
                    C1_CSI => self.begin_csi(),
                    C1_OSC => self.state = ScanState::Osc,
                    _ => {}
                },
                ScanState::Escape => match byte {
                    b'[' => self.begin_csi(),
                    b']' => self.state = ScanState::Osc,
                    ESC => {}
                    _ => self.state = ScanState::Ground,
                },
                ScanState::Csi => self.csi_byte(byte),
                ScanState::Osc => match byte {
                    BEL | C1_ST => self.state = ScanState::Ground,
                    ESC => self.state = ScanState::OscEscape,
                    _ => {}
                },
                ScanState::OscEscape => {
                    self.state = ScanState::Ground;
                    match byte {
                        ESC => self.state = ScanState::Escape,
                        C1_OSC => self.state = ScanState::Osc,
                        _ => {}
                    }
                }
            }
        }
    }

    fn begin_csi(&mut self) {
        self.state = ScanState::Csi;
        self.params_len = 0;
        self.current = 0;
        self.has_current = false;
        self.private = false;
    }

    fn csi_byte(&mut self, byte: u8) {
        match byte {
            b'?' if !self.private && !self.has_current && self.params_len == 0 => {
                self.private = true;
            }
            b'0'..=b'9' => {
                self.current = self
                    .current
                    .saturating_mul(10)
                    .saturating_add(u16::from(byte - b'0'));
                self.has_current = true;
            }
            b';' | b':' => {
                self.push_param();
                self.has_current = false;
                self.current = 0;
            }
            0x20..=0x2f => {} // intermediates
            0x40..=0x7e => {
                self.push_param();
                if self.private && (byte == b'h' || byte == b'l') {
                    self.apply(byte == b'h');
                }
                self.state = ScanState::Ground;
            }
            _ => self.state = ScanState::Ground,
        }
    }

    fn push_param(&mut self) {
        if self.params_len < MAX_PARAMS {
            self.params[self.params_len] = if self.has_current { self.current } else { 0 };
            self.params_len += 1;
        }
    }

    fn apply(&mut self, set: bool) {
        for index in 0..self.params_len {
            let mode = self.params[index];
            if !TRACKED_ENCODINGS.contains(&mode) {
                continue;
            }
            self.remove(mode);
            if set && self.order_len < self.order.len() {
                self.order[self.order_len] = mode;
                self.order_len += 1;
            }
        }
    }

    fn remove(&mut self, mode: u16) {
        let mut write = 0;
        for read in 0..self.order_len {
            if self.order[read] != mode {
                self.order[write] = self.order[read];
                write += 1;
            }
        }
        self.order_len = write;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_modes_have_no_mouse() {
        let modes = term_modes(TermMode::default(), ExtraModes::default());
        assert_eq!(modes.mouse, MouseMode::Off);
        assert_eq!(modes.mouse_encoding, MouseEncoding::X10);
        assert!(modes.cursor_visible);
        assert!(modes.line_wrap);
    }

    #[test]
    fn urxvt_and_sgr_pixels_are_reported() {
        let mut tracker = ModeTracker::default();
        tracker.advance(b"\x1b[?1015h");
        assert_eq!(
            term_modes(TermMode::default(), tracker.extra()).mouse_encoding,
            MouseEncoding::Urxvt
        );

        tracker.advance(b"\x1b[?1016h");
        assert_eq!(
            term_modes(TermMode::default(), tracker.extra()).mouse_encoding,
            MouseEncoding::SgrPixels
        );

        tracker.advance(b"\x1b[?1016l");
        assert_eq!(
            term_modes(TermMode::default(), tracker.extra()).mouse_encoding,
            MouseEncoding::Urxvt
        );

        tracker.advance(b"\x1b[?1015l");
        assert_eq!(
            term_modes(TermMode::default(), tracker.extra()).mouse_encoding,
            MouseEncoding::X10
        );
    }

    #[test]
    fn most_recent_encoding_wins() {
        let mut tracker = ModeTracker::default();
        tracker.advance(b"\x1b[?1006h");
        assert_eq!(
            term_modes(TermMode::empty(), tracker.extra()).mouse_encoding,
            MouseEncoding::Sgr
        );
        tracker.advance(b"\x1b[?1015h");
        assert_eq!(
            term_modes(TermMode::empty(), tracker.extra()).mouse_encoding,
            MouseEncoding::Urxvt
        );
        tracker.advance(b"\x1b[?1015l");
        assert_eq!(
            term_modes(TermMode::empty(), tracker.extra()).mouse_encoding,
            MouseEncoding::Sgr
        );
    }

    #[test]
    fn split_sequences_are_tracked() {
        let mut tracker = ModeTracker::default();
        tracker.advance(b"\x1b[?10");
        tracker.advance(b"16");
        tracker.advance(b"h");
        assert_eq!(tracker.extra().last_mouse_encoding, Some(1016));
    }

    #[test]
    fn osc_payloads_are_not_modes() {
        let mut tracker = ModeTracker::default();
        tracker.advance(b"\x1b]0;title \x1b[?1015h\x07");
        assert_eq!(tracker.extra().last_mouse_encoding, None);
    }

    #[test]
    fn multiple_params_in_one_sequence() {
        let mut tracker = ModeTracker::default();
        tracker.advance(b"\x1b[?1006;1015h");
        assert_eq!(tracker.extra().last_mouse_encoding, Some(1015));
        tracker.advance(b"\x1b[?1015;1006l");
        assert_eq!(tracker.extra().last_mouse_encoding, None);
    }

    #[test]
    fn mouse_mode_and_kitty_flags_are_mapped() {
        let mode = TermMode::MOUSE_MOTION
            | TermMode::SGR_MOUSE
            | TermMode::DISAMBIGUATE_ESC_CODES
            | TermMode::REPORT_EVENT_TYPES;
        let modes = term_modes(mode, ExtraModes::default());
        assert_eq!(modes.mouse, MouseMode::AnyMotion);
        assert_eq!(modes.mouse_encoding, MouseEncoding::Sgr);
        assert!(modes.kitty_keyboard.disambiguate);
        assert!(modes.kitty_keyboard.event_types);
    }
}
