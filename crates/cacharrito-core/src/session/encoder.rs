//! Input encoding for the session layer (M4).
//!
//! Turns the UI's [`UiInput`] into the bytes a terminal application expects:
//! legacy xterm keys (DECCKM arrows, function keys, Ctrl as control bytes, Alt as
//! an ESC prefix), the Kitty keyboard protocol when the application enabled it,
//! X10/UTF-8/SGR/urxvt mouse reports, and bracketed paste with the end marker
//! stripped from the payload.

use crate::{
    KeyCode, KeyInput, KeyKind, KittyKeyboard, Modifiers, MouseButton, MouseEncoding,
    MouseEventKind, MouseInput, MouseMode, PasteInput, TermModes, UiInput,
};

/// Turns UI input into bytes for the focused pane.
pub trait InputEncoder: Send {
    fn encode(&mut self, input: &UiInput, modes: TermModes) -> Vec<u8>;
}

/// Complete-for-v1 encoder: text, control characters, common keys, Kitty
/// keyboard, mouse and safe paste.
#[derive(Debug, Default)]
pub struct BasicEncoder {
    /// Last mouse button pressed; drag reports need to name it.
    pressed: Option<MouseButton>,
}

impl InputEncoder for BasicEncoder {
    fn encode(&mut self, input: &UiInput, modes: TermModes) -> Vec<u8> {
        match input {
            UiInput::Key(key) => encode_key(key, modes),
            UiInput::Mouse(mouse) => self.encode_mouse(mouse, modes),
            UiInput::Paste(paste) => encode_paste(paste, modes),
            UiInput::Focus(focus) => {
                if modes.focus_reporting {
                    if focus.focused {
                        b"\x1b[I".to_vec()
                    } else {
                        b"\x1b[O".to_vec()
                    }
                } else {
                    Vec::new()
                }
            }
            // Resize is routed by the session manager.
            UiInput::Resize { .. } => Vec::new(),
        }
    }
}

// ---------------------------------------------------------------------------
// Keyboard
// ---------------------------------------------------------------------------

fn encode_key(key: &KeyInput, modes: TermModes) -> Vec<u8> {
    let kitty = modes.kitty_keyboard;
    // Kitty event types are opt-in: a release only exists when requested.
    if key.kind == KeyKind::Release && !kitty.event_types {
        return Vec::new();
    }

    let text = key.text.as_deref().filter(|text| !text.is_empty());
    let plain_text =
        text.is_some() && !key.modifiers.ctrl && !key.modifiers.alt && !key.modifiers.logo;
    let has_modifiers =
        key.modifiers.ctrl || key.modifiers.alt || key.modifiers.shift || key.modifiers.logo;
    let kitty_event = key.kind != KeyKind::Press;
    let ambiguous = !plain_text && (has_modifiers || kitty_event);

    if kitty.all_keys_as_escape
        || (kitty.disambiguate && ambiguous)
        || (kitty.event_types && kitty_event)
    {
        return encode_kitty(key, kitty);
    }

    if let Some(text) = text
        && !key.modifiers.ctrl
        && !key.modifiers.alt
    {
        return text.as_bytes().to_vec();
    }
    encode_legacy(key, modes)
}

fn encode_legacy(key: &KeyInput, modes: TermModes) -> Vec<u8> {
    let mut bytes = Vec::new();
    if key.modifiers.alt {
        bytes.push(0x1b);
    }

    match &key.code {
        KeyCode::Char(c) if key.modifiers.ctrl => {
            if let Some(byte) = control_byte(*c) {
                bytes.push(byte);
            }
        }
        KeyCode::Char(c) => {
            let mut buffer = [0u8; 4];
            bytes.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
        }
        KeyCode::Enter => bytes.push(b'\r'),
        KeyCode::Tab if key.modifiers.shift => bytes.extend_from_slice(b"\x1b[Z"),
        KeyCode::Tab => bytes.push(b'\t'),
        KeyCode::BackTab => bytes.extend_from_slice(b"\x1b[Z"),
        KeyCode::Backspace => bytes.push(0x7f),
        KeyCode::Escape => bytes.push(0x1b),
        KeyCode::Delete => bytes.extend_from_slice(b"\x1b[3~"),
        KeyCode::Insert => bytes.extend_from_slice(b"\x1b[2~"),
        KeyCode::Up => bytes.extend_from_slice(&cursor_key(b'A', modes)),
        KeyCode::Down => bytes.extend_from_slice(&cursor_key(b'B', modes)),
        KeyCode::Right => bytes.extend_from_slice(&cursor_key(b'C', modes)),
        KeyCode::Left => bytes.extend_from_slice(&cursor_key(b'D', modes)),
        KeyCode::Home => bytes.extend_from_slice(&cursor_key(b'H', modes)),
        KeyCode::End => bytes.extend_from_slice(&cursor_key(b'F', modes)),
        KeyCode::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
        KeyCode::Function(number) => function_key(*number, &mut bytes),
    }
    bytes
}

fn cursor_key(final_byte: u8, modes: TermModes) -> Vec<u8> {
    if modes.application_cursor {
        vec![0x1b, b'O', final_byte]
    } else {
        vec![0x1b, b'[', final_byte]
    }
}

fn function_key(number: u8, bytes: &mut Vec<u8>) {
    match number {
        1 => bytes.extend_from_slice(b"\x1bOP"),
        2 => bytes.extend_from_slice(b"\x1bOQ"),
        3 => bytes.extend_from_slice(b"\x1bOR"),
        4 => bytes.extend_from_slice(b"\x1bOS"),
        5 => bytes.extend_from_slice(b"\x1b[15~"),
        6 => bytes.extend_from_slice(b"\x1b[17~"),
        7 => bytes.extend_from_slice(b"\x1b[18~"),
        8 => bytes.extend_from_slice(b"\x1b[19~"),
        9 => bytes.extend_from_slice(b"\x1b[20~"),
        10 => bytes.extend_from_slice(b"\x1b[21~"),
        11 => bytes.extend_from_slice(b"\x1b[23~"),
        12 => bytes.extend_from_slice(b"\x1b[24~"),
        _ => {}
    }
}

fn control_byte(c: char) -> Option<u8> {
    match c {
        ' ' | '@' => Some(0x00),
        'a'..='z' => Some(c as u8 - b'a' + 1),
        'A'..='Z' => Some(c as u8 - b'A' + 1),
        '[' => Some(0x1b),
        '\\' => Some(0x1c),
        ']' => Some(0x1d),
        '^' => Some(0x1e),
        '_' => Some(0x1f),
        _ => None,
    }
}

/// Kitty keyboard protocol: `CSI code;mods:event;text u`.
///
/// Only the flags Cacharrito tracks are honoured: event types, disambiguation,
/// all-keys-as-escape and text as codepoints. Alternate keys are not available
/// from the UI yet, so the `code:alternate` form is never produced.
fn encode_kitty(key: &KeyInput, flags: KittyKeyboard) -> Vec<u8> {
    let code = match &key.code {
        KeyCode::Char(c) => kitty_char_code(*c, key.modifiers.shift),
        other => kitty_key_code(other),
    };
    let modifiers = kitty_modifier_bits(key);
    let event = match key.kind {
        KeyKind::Press => 1,
        KeyKind::Repeat => 2,
        KeyKind::Release => 3,
    };
    let wants_event = flags.event_types && event != 1;

    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"\x1b[");
    bytes.extend_from_slice(code.to_string().as_bytes());
    if modifiers > 0 || wants_event {
        bytes.push(b';');
        bytes.extend_from_slice((modifiers + 1).to_string().as_bytes());
        if wants_event {
            bytes.push(b':');
            bytes.extend_from_slice(event.to_string().as_bytes());
        }
    }
    if flags.text_as_codepoints
        && let Some(text) = key.text.as_deref().filter(|text| !text.is_empty())
    {
        bytes.push(b';');
        for (index, ch) in text.chars().enumerate() {
            if index > 0 {
                bytes.push(b':');
            }
            bytes.extend_from_slice((ch as u32).to_string().as_bytes());
        }
    }
    bytes.push(b'u');
    bytes
}

fn kitty_char_code(c: char, shift: bool) -> u32 {
    if shift && c.is_ascii_uppercase() {
        return u32::from(c.to_ascii_lowercase() as u8);
    }
    c as u32
}

/// Functional key codes from the Kitty protocol (private use area).
fn kitty_key_code(code: &KeyCode) -> u32 {
    match code {
        KeyCode::Char(c) => *c as u32,
        KeyCode::Enter => 13,
        KeyCode::Tab | KeyCode::BackTab => 9,
        KeyCode::Backspace => 127,
        KeyCode::Escape => 27,
        KeyCode::Insert => 57348,
        KeyCode::Delete => 57349,
        KeyCode::Left => 57350,
        KeyCode::Right => 57351,
        KeyCode::Up => 57352,
        KeyCode::Down => 57353,
        KeyCode::PageUp => 57354,
        KeyCode::PageDown => 57355,
        KeyCode::Home => 57356,
        KeyCode::End => 57357,
        KeyCode::Function(number) => 57363 + u32::from(*number),
    }
}

fn kitty_modifier_bits(key: &KeyInput) -> u32 {
    let mut bits = 0;
    if key.modifiers.shift || matches!(key.code, KeyCode::BackTab) {
        bits |= 1;
    }
    if key.modifiers.alt {
        bits |= 2;
    }
    if key.modifiers.ctrl {
        bits |= 4;
    }
    if key.modifiers.logo {
        bits |= 8;
    }
    bits
}

// ---------------------------------------------------------------------------
// Mouse
// ---------------------------------------------------------------------------

fn button_code(button: MouseButton) -> u32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::Back => 8,
        MouseButton::Forward => 9,
    }
}

fn mouse_modifier_bits(modifiers: Modifiers) -> u32 {
    let mut bits = 0;
    if modifiers.shift {
        bits |= 4;
    }
    if modifiers.alt {
        bits |= 8;
    }
    if modifiers.ctrl {
        bits |= 16;
    }
    bits
}

impl BasicEncoder {
    fn encode_mouse(&mut self, mouse: &MouseInput, modes: TermModes) -> Vec<u8> {
        if modes.mouse == MouseMode::Off {
            return Vec::new();
        }
        let motion = matches!(mouse.kind, MouseEventKind::Move);
        if motion {
            match modes.mouse {
                MouseMode::Off | MouseMode::Click => return Vec::new(),
                MouseMode::ButtonMotion if self.pressed.is_none() => return Vec::new(),
                _ => {}
            }
        }

        let modifiers = mouse_modifier_bits(mouse.modifiers);
        let (button, release, motion) = match mouse.kind {
            MouseEventKind::Press(button) => {
                self.pressed = Some(button);
                (button_code(button), false, false)
            }
            MouseEventKind::Release(button) => {
                self.pressed = None;
                (button_code(button), true, false)
            }
            MouseEventKind::Move => (self.pressed.map(button_code).unwrap_or(3), false, true),
            MouseEventKind::WheelUp => (64, false, false),
            MouseEventKind::WheelDown => (65, false, false),
            MouseEventKind::WheelLeft => (66, false, false),
            MouseEventKind::WheelRight => (67, false, false),
        };
        let mut code = button + modifiers;
        if motion {
            code += 32;
        }
        let col = u32::try_from(mouse.col.saturating_add(1)).unwrap_or(u32::MAX);
        let row = u32::try_from(mouse.row.saturating_add(1)).unwrap_or(u32::MAX);

        match modes.mouse_encoding {
            // No pixel metrics reach the core yet: pixel reports use cells.
            MouseEncoding::Sgr | MouseEncoding::SgrPixels => {
                let final_byte = if release { 'm' } else { 'M' };
                format!("\x1b[<{code};{col};{row}{final_byte}").into_bytes()
            }
            MouseEncoding::Utf8 => {
                let mut bytes = vec![0x1b, b'[', b'M'];
                bytes.push(u8::try_from(code + 32).unwrap_or(255));
                push_utf8_codepoint(&mut bytes, col + 32);
                push_utf8_codepoint(&mut bytes, row + 32);
                bytes
            }
            MouseEncoding::Urxvt => format!("\x1b[{};{};{}M", code + 32, col, row).into_bytes(),
            MouseEncoding::X10 => {
                // X10 has no button identity on release: it is the generic 3.
                let code = if release { 3 + modifiers } else { code };
                let mut bytes = vec![0x1b, b'[', b'M'];
                bytes.push(u8::try_from(code + 32).unwrap_or(255));
                bytes.push(u8::try_from(col + 32).unwrap_or(255));
                bytes.push(u8::try_from(row + 32).unwrap_or(255));
                bytes
            }
        }
    }
}

fn push_utf8_codepoint(bytes: &mut Vec<u8>, value: u32) {
    let ch = char::from_u32(value).unwrap_or('\u{fffd}');
    let mut buffer = [0u8; 4];
    bytes.extend_from_slice(ch.encode_utf8(&mut buffer).as_bytes());
}

// ---------------------------------------------------------------------------
// Paste
// ---------------------------------------------------------------------------

fn encode_paste(paste: &PasteInput, modes: TermModes) -> Vec<u8> {
    let text = sanitize_paste(&paste.text);
    if modes.bracketed_paste {
        let mut bytes = Vec::with_capacity(text.len() + 12);
        bytes.extend_from_slice(b"\x1b[200~");
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(b"\x1b[201~");
        bytes
    } else {
        text.into_owned().into_bytes()
    }
}

/// Remove the bracketed-paste terminator so pasted text cannot end the frame early.
fn sanitize_paste(text: &str) -> std::borrow::Cow<'_, str> {
    const END: &str = "\x1b[201~";
    if text.contains(END) {
        std::borrow::Cow::Owned(text.replace(END, ""))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Convenience for tests and callers that only need modifiers.
pub fn modifiers(ctrl: bool, alt: bool, shift: bool) -> Modifiers {
    Modifiers {
        ctrl,
        alt,
        shift,
        logo: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, modifiers: Modifiers) -> UiInput {
        UiInput::Key(KeyInput {
            code,
            modifiers,
            kind: KeyKind::Press,
            text: None,
        })
    }

    fn key_with_kind(code: KeyCode, modifiers: Modifiers, kind: KeyKind) -> UiInput {
        UiInput::Key(KeyInput {
            code,
            modifiers,
            kind,
            text: None,
        })
    }

    fn mouse(kind: MouseEventKind, row: usize, col: usize) -> UiInput {
        UiInput::Mouse(MouseInput {
            kind,
            row,
            col,
            modifiers: Modifiers::default(),
        })
    }

    fn mouse_modes(mode: MouseMode, encoding: MouseEncoding) -> TermModes {
        TermModes {
            mouse: mode,
            mouse_encoding: encoding,
            ..TermModes::default()
        }
    }

    #[test]
    fn ctrl_c_is_the_byte_three() {
        let mut encoder = BasicEncoder::default();
        let bytes = encoder.encode(
            &key(KeyCode::Char('c'), modifiers(true, false, false)),
            TermModes::default(),
        );
        assert_eq!(bytes, vec![0x03]);
    }

    #[test]
    fn arrows_follow_application_cursor_mode() {
        let mut encoder = BasicEncoder::default();
        let normal = encoder.encode(
            &key(KeyCode::Up, Modifiers::default()),
            TermModes::default(),
        );
        assert_eq!(normal, b"\x1b[A");
        let application = encoder.encode(
            &key(KeyCode::Up, Modifiers::default()),
            TermModes {
                application_cursor: true,
                ..TermModes::default()
            },
        );
        assert_eq!(application, b"\x1bOA");
    }

    #[test]
    fn bracketed_paste_is_framed() {
        let mut encoder = BasicEncoder::default();
        let paste = UiInput::Paste(PasteInput {
            text: String::from("hello"),
        });
        assert_eq!(encoder.encode(&paste, TermModes::default()), b"hello");
        let framed = encoder.encode(
            &paste,
            TermModes {
                bracketed_paste: true,
                ..TermModes::default()
            },
        );
        assert_eq!(framed, b"\x1b[200~hello\x1b[201~");
    }

    #[test]
    fn paste_cannot_close_the_bracketed_frame_early() {
        let mut encoder = BasicEncoder::default();
        let paste = UiInput::Paste(PasteInput {
            text: String::from("a\x1b[201~b"),
        });
        let bytes = encoder.encode(
            &paste,
            TermModes {
                bracketed_paste: true,
                ..TermModes::default()
            },
        );
        assert_eq!(bytes, b"\x1b[200~ab\x1b[201~");
    }

    #[test]
    fn alt_prefixes_escape() {
        let mut encoder = BasicEncoder::default();
        let bytes = encoder.encode(
            &key(KeyCode::Char('x'), modifiers(false, true, false)),
            TermModes::default(),
        );
        assert_eq!(bytes, b"\x1bx");
    }

    #[test]
    fn release_is_dropped_without_kitty_event_types() {
        let mut encoder = BasicEncoder::default();
        let bytes = encoder.encode(
            &key_with_kind(KeyCode::Char('a'), Modifiers::default(), KeyKind::Release),
            TermModes::default(),
        );
        assert!(bytes.is_empty());
    }

    #[test]
    fn kitty_reports_release_with_event_types() {
        let mut encoder = BasicEncoder::default();
        let modes = TermModes {
            kitty_keyboard: KittyKeyboard {
                event_types: true,
                ..KittyKeyboard::default()
            },
            ..TermModes::default()
        };
        let bytes = encoder.encode(
            &key_with_kind(KeyCode::Char('a'), Modifiers::default(), KeyKind::Release),
            modes,
        );
        assert_eq!(bytes, b"\x1b[97;1:3u");
    }

    #[test]
    fn kitty_repeat_is_marked_as_event_two() {
        let mut encoder = BasicEncoder::default();
        let modes = TermModes {
            kitty_keyboard: KittyKeyboard {
                event_types: true,
                ..KittyKeyboard::default()
            },
            ..TermModes::default()
        };
        let bytes = encoder.encode(
            &key_with_kind(KeyCode::Char('a'), Modifiers::default(), KeyKind::Repeat),
            modes,
        );
        assert_eq!(bytes, b"\x1b[97;1:2u");
    }

    #[test]
    fn kitty_disambiguates_ctrl_shift_c() {
        let mut encoder = BasicEncoder::default();
        let modes = TermModes {
            kitty_keyboard: KittyKeyboard {
                disambiguate: true,
                ..KittyKeyboard::default()
            },
            ..TermModes::default()
        };
        let bytes = encoder.encode(
            &key(KeyCode::Char('c'), modifiers(true, false, true)),
            modes,
        );
        // code 99, modifiers 1 + shift(1) + ctrl(4) = 6.
        assert_eq!(bytes, b"\x1b[99;6u");
    }

    #[test]
    fn kitty_uses_functional_codes_for_arrows() {
        let mut encoder = BasicEncoder::default();
        let modes = TermModes {
            kitty_keyboard: KittyKeyboard {
                disambiguate: true,
                ..KittyKeyboard::default()
            },
            ..TermModes::default()
        };
        let bytes = encoder.encode(&key(KeyCode::Up, modifiers(true, false, false)), modes);
        assert_eq!(bytes, b"\x1b[57352;5u");
    }

    #[test]
    fn sgr_mouse_press_and_release() {
        let mut encoder = BasicEncoder::default();
        let modes = mouse_modes(MouseMode::Click, MouseEncoding::Sgr);
        let press = encoder.encode(
            &mouse(MouseEventKind::Press(MouseButton::Left), 5, 10),
            modes,
        );
        assert_eq!(press, b"\x1b[<0;11;6M");
        let release = encoder.encode(
            &mouse(MouseEventKind::Release(MouseButton::Left), 5, 10),
            modes,
        );
        assert_eq!(release, b"\x1b[<0;11;6m");
    }

    #[test]
    fn x10_mouse_press_offsets_coordinates() {
        let mut encoder = BasicEncoder::default();
        let modes = mouse_modes(MouseMode::Click, MouseEncoding::X10);
        let bytes = encoder.encode(
            &mouse(MouseEventKind::Press(MouseButton::Left), 5, 10),
            modes,
        );
        assert_eq!(bytes, vec![0x1b, b'[', b'M', 32, 32 + 11, 32 + 6]);
    }

    #[test]
    fn wheel_is_reported_even_in_click_mode() {
        let mut encoder = BasicEncoder::default();
        let modes = mouse_modes(MouseMode::Click, MouseEncoding::Sgr);
        let bytes = encoder.encode(&mouse(MouseEventKind::WheelUp, 0, 0), modes);
        assert_eq!(bytes, b"\x1b[<64;1;1M");
    }

    #[test]
    fn button_motion_only_reports_drags() {
        let mut encoder = BasicEncoder::default();
        let modes = mouse_modes(MouseMode::ButtonMotion, MouseEncoding::Sgr);
        assert!(
            encoder
                .encode(&mouse(MouseEventKind::Move, 1, 1), modes)
                .is_empty()
        );
        encoder.encode(
            &mouse(MouseEventKind::Press(MouseButton::Left), 1, 1),
            modes,
        );
        let drag = encoder.encode(&mouse(MouseEventKind::Move, 2, 3), modes);
        // button 0 + motion bit 32, at column 4, row 3.
        assert_eq!(drag, b"\x1b[<32;4;3M");
    }

    #[test]
    fn any_motion_reports_bare_moves() {
        let mut encoder = BasicEncoder::default();
        let modes = mouse_modes(MouseMode::AnyMotion, MouseEncoding::Sgr);
        let bytes = encoder.encode(&mouse(MouseEventKind::Move, 0, 0), modes);
        assert_eq!(bytes, b"\x1b[<35;1;1M");
    }

    #[test]
    fn mouse_is_ignored_when_off() {
        let mut encoder = BasicEncoder::default();
        let bytes = encoder.encode(
            &mouse(MouseEventKind::Press(MouseButton::Left), 0, 0),
            TermModes::default(),
        );
        assert!(bytes.is_empty());
    }
}
