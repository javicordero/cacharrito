//! Terminal mode tracking through `Emulator::modes`.

use cacharrito_core::{Emulator, KittyKeyboard, MouseEncoding, MouseMode, TermModes};

use crate::common;

fn modes_after(emu: &mut cacharrito_core::vt::VtEmulator, sequence: &[u8]) -> TermModes {
    common::feed(emu, sequence);
    emu.modes()
}

#[test]
fn default_modes() {
    let emu = common::emulator(10, 3);
    let modes = emu.modes();
    assert!(!modes.alternate_screen);
    assert!(!modes.application_cursor);
    assert!(!modes.application_keypad);
    assert!(!modes.bracketed_paste);
    assert!(!modes.focus_reporting);
    assert!(!modes.insert);
    assert!(modes.line_wrap);
    assert!(!modes.origin);
    assert!(modes.cursor_visible);
    assert_eq!(modes.mouse, MouseMode::Off);
    assert_eq!(modes.mouse_encoding, MouseEncoding::X10);
    assert_eq!(modes.kitty_keyboard, KittyKeyboard::default());
}

#[test]
fn cursor_key_mode_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(modes_after(&mut emu, b"\x1b[?1h").application_cursor);
    assert!(!modes_after(&mut emu, b"\x1b[?1l").application_cursor);
}

#[test]
fn show_cursor_mode_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(!modes_after(&mut emu, b"\x1b[?25l").cursor_visible);
    assert!(modes_after(&mut emu, b"\x1b[?25h").cursor_visible);
}

#[test]
fn line_wrap_mode_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(!modes_after(&mut emu, b"\x1b[?7l").line_wrap);
    assert!(modes_after(&mut emu, b"\x1b[?7h").line_wrap);
}

#[test]
fn origin_mode_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(modes_after(&mut emu, b"\x1b[?6h").origin);
    assert!(!modes_after(&mut emu, b"\x1b[?6l").origin);
}

#[test]
fn bracketed_paste_and_focus_reporting_toggle() {
    let mut emu = common::emulator(10, 3);
    assert!(modes_after(&mut emu, b"\x1b[?2004h").bracketed_paste);
    assert!(modes_after(&mut emu, b"\x1b[?1004h").focus_reporting);
    assert!(!modes_after(&mut emu, b"\x1b[?2004l").bracketed_paste);
    assert!(!modes_after(&mut emu, b"\x1b[?1004l").focus_reporting);
}

#[test]
fn insert_mode_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(modes_after(&mut emu, b"\x1b[4h").insert);
    assert!(!modes_after(&mut emu, b"\x1b[4l").insert);
}

#[test]
fn application_keypad_toggles() {
    let mut emu = common::emulator(10, 3);
    assert!(modes_after(&mut emu, b"\x1b=").application_keypad);
    assert!(!modes_after(&mut emu, b"\x1b>").application_keypad);
}

#[test]
fn mouse_protocols_are_mutually_exclusive() {
    let mut emu = common::emulator(10, 3);
    assert_eq!(
        modes_after(&mut emu, b"\x1b[?1000h").mouse,
        MouseMode::Click
    );
    assert_eq!(
        modes_after(&mut emu, b"\x1b[?1002h").mouse,
        MouseMode::ButtonMotion
    );
    assert_eq!(
        modes_after(&mut emu, b"\x1b[?1003h").mouse,
        MouseMode::AnyMotion
    );
    // 1003 replaces the whole mouse mode set, so disabling it leaves nothing.
    assert_eq!(modes_after(&mut emu, b"\x1b[?1003l").mouse, MouseMode::Off);
}

#[test]
fn mouse_encoding_reports_the_most_recently_enabled_protocol() {
    // Each encoding is asserted on a fresh emulator: the fallback after
    // disabling one of several enabled encodings is implementation-defined.
    for (sequence, expected) in [
        (&b"\x1b[?1005h"[..], MouseEncoding::Utf8),
        (&b"\x1b[?1006h"[..], MouseEncoding::Sgr),
        (&b"\x1b[?1015h"[..], MouseEncoding::Urxvt),
        (&b"\x1b[?1016h"[..], MouseEncoding::SgrPixels),
    ] {
        let mut emu = common::emulator(10, 3);
        assert_eq!(modes_after(&mut emu, sequence).mouse_encoding, expected);
    }

    let mut emu = common::emulator(10, 3);
    // The most recently enabled encoding wins.
    assert_eq!(
        modes_after(&mut emu, b"\x1b[?1005h").mouse_encoding,
        MouseEncoding::Utf8
    );
    assert_eq!(
        modes_after(&mut emu, b"\x1b[?1006h").mouse_encoding,
        MouseEncoding::Sgr
    );

    // Disabling every encoding returns to the default.
    common::feed(&mut emu, b"\x1b[?1005l\x1b[?1006l");
    assert_eq!(emu.modes().mouse_encoding, MouseEncoding::X10);
}

#[test]
fn mode_sequences_can_be_split_across_advance_calls() {
    let mut emu = common::emulator(10, 3);
    common::feed(&mut emu, b"\x1b[?20");
    assert!(!emu.modes().bracketed_paste);
    common::feed(&mut emu, b"04h");
    assert!(emu.modes().bracketed_paste);
}

#[test]
fn unknown_private_mode_is_ignored() {
    let mut emu = common::emulator(10, 3);
    let before = emu.modes();
    common::feed(&mut emu, b"\x1b[?9999h");
    assert_eq!(emu.modes(), before);
}
