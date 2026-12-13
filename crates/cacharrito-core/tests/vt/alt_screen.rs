//! Alternate screen behaviour through the public `Emulator` API.

use cacharrito_core::Emulator;

use crate::common;

const ENTER: &[u8] = b"\x1b[?1049h";
const LEAVE: &[u8] = b"\x1b[?1049l";

#[test]
fn entering_and_leaving_alt_screen_toggles_the_mode() {
    let mut emu = common::emulator(20, 5);
    assert!(!emu.modes().alternate_screen);

    common::feed(&mut emu, ENTER);
    assert!(emu.modes().alternate_screen);

    // Entering again while active is a no-op, not a double swap.
    common::feed(&mut emu, ENTER);
    assert!(emu.modes().alternate_screen);

    common::feed(&mut emu, LEAVE);
    assert!(!emu.modes().alternate_screen);
}

#[test]
fn alt_screen_starts_blank_and_primary_content_returns() {
    let mut emu = common::emulator(20, 5);
    common::feed(&mut emu, b"primary");

    common::feed(&mut emu, ENTER);
    assert_eq!(common::screen_rows(&emu)[0], "");
    // 1049 keeps the primary cursor position, so home before writing.
    common::feed(&mut emu, b"\x1b[Halternate");
    assert_eq!(common::screen_rows(&emu)[0], "alternate");

    common::feed(&mut emu, LEAVE);
    assert_eq!(common::screen_rows(&emu)[0], "primary");
}

#[test]
fn alt_screen_is_cleared_on_each_entry() {
    let mut emu = common::emulator(20, 4);
    common::feed(&mut emu, ENTER);
    common::feed(&mut emu, b"ghost");
    common::feed(&mut emu, LEAVE);

    common::feed(&mut emu, ENTER);
    assert_eq!(common::screen_rows(&emu), vec![""; 4]);
}

#[test]
fn alt_screen_restores_the_primary_cursor() {
    let mut emu = common::emulator(20, 6);
    common::feed(&mut emu, b"\x1b[3;5H");
    let cursor = emu.view().cursor;
    assert_eq!((cursor.row, cursor.col), (2, 4));

    common::feed(&mut emu, ENTER);
    common::feed(&mut emu, b"\x1b[6;1Hmoved");
    common::feed(&mut emu, LEAVE);

    let cursor = emu.view().cursor;
    assert_eq!((cursor.row, cursor.col), (2, 4));
}

#[test]
fn alt_screen_does_not_grow_scrollback() {
    let mut emu = common::emulator_with_history(10, 3, 100);
    common::feed(&mut emu, ENTER);
    for _ in 0..20 {
        common::feed(&mut emu, b"line\r\n");
    }
    assert_eq!(emu.history_size(), 0);

    common::feed(&mut emu, LEAVE);
    assert_eq!(emu.history_size(), 0);
}

#[test]
fn alt_screen_switch_requests_full_damage() {
    let mut emu = common::emulator(20, 5);
    let _ = emu.take_damage(); // initial frame

    common::feed(&mut emu, ENTER);
    let damage = emu.take_damage();
    assert!(damage.full);
    assert!(damage.rows.is_empty());

    common::feed(&mut emu, LEAVE);
    assert!(emu.take_damage().full);
}
