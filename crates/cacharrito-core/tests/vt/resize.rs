//! Reflow and geometry changes through `Emulator::resize`.

use cacharrito_core::{Emulator, TermSize};

use crate::common;

#[test]
fn resize_updates_size_and_view() {
    let mut emu = common::emulator(10, 4);
    emu.resize(TermSize::new(20, 6));

    assert_eq!(emu.size(), TermSize::new(20, 6));
    let view = emu.view();
    assert_eq!(view.size, TermSize::new(20, 6));
    assert_eq!(view.cells.len(), 120);
    assert_eq!(common::screen_rows(&emu).len(), 6);
}

#[test]
fn resize_requests_a_full_repaint() {
    let mut emu = common::emulator(10, 4);
    let _ = emu.take_damage();
    common::feed(&mut emu, b"text");

    emu.resize(TermSize::new(12, 5));
    let damage = emu.take_damage();
    assert!(damage.full);
    assert!(damage.rows.is_empty());
}

#[test]
fn same_size_resize_does_not_force_full_damage() {
    let mut emu = common::emulator(10, 4);
    let _ = emu.take_damage();
    emu.resize(TermSize::new(10, 4));
    assert!(!emu.take_damage().full);
}

#[test]
fn shrinking_rows_moves_content_into_history() {
    let mut emu = common::emulator_with_history(10, 4, 100);
    common::feed(&mut emu, b"L0\r\nL1\r\nL2\r\nL3");
    assert_eq!(common::screen_rows(&emu), vec!["L0", "L1", "L2", "L3"]);
    assert_eq!(emu.history_size(), 0);

    emu.resize(TermSize::new(10, 2));
    assert_eq!(emu.history_size(), 2);
    assert_eq!(common::screen_rows(&emu), vec!["L2", "L3"]);
}

#[test]
fn growing_rows_pulls_history_back_into_view() {
    let mut emu = common::emulator_with_history(10, 2, 100);
    common::feed(&mut emu, b"L0\r\nL1\r\nL2\r\nL3");
    assert_eq!(emu.history_size(), 2);

    emu.resize(TermSize::new(10, 4));
    assert_eq!(emu.history_size(), 0);
    assert_eq!(common::screen_rows(&emu), vec!["L0", "L1", "L2", "L3"]);
}

#[test]
fn widening_reflows_a_wrapped_line() {
    let mut emu = common::emulator(10, 4);
    common::feed(&mut emu, &[b'a'; 15]);
    assert_eq!(common::screen_rows(&emu)[0], "aaaaaaaaaa");
    assert_eq!(common::screen_rows(&emu)[1], "aaaaa");

    emu.resize(TermSize::new(20, 4));
    let rows = common::screen_rows(&emu);
    assert_eq!(rows[0], "aaaaaaaaaaaaaaa");
    assert_eq!(rows[1], "");
}

#[test]
fn narrowing_reflows_and_moves_overflow_into_history() {
    let mut emu = common::emulator_with_history(20, 5, 100);
    common::feed(&mut emu, &[b'b'; 30]);
    assert_eq!(emu.history_size(), 0);

    emu.resize(TermSize::new(10, 5));
    // 30 cells need three rows of ten. Reflow keeps the cursor row on screen,
    // so the row above it goes to scrollback.
    assert_eq!(emu.history_size(), 1);
    let rows = common::screen_rows(&emu);
    assert_eq!(rows[0], "bbbbbbbbbb");
    assert_eq!(rows[1], "bbbbbbbbbb");
    assert_eq!(rows[2], "");
}

#[test]
fn widening_preserves_all_text() {
    let words = ["alpha", "bravo", "charlie"];
    let mut emu = common::emulator(12, 5);
    for word in words {
        common::feed(&mut emu, word.as_bytes());
        common::feed(&mut emu, b" ");
    }

    emu.resize(TermSize::new(30, 5));
    let joined = common::screen_rows(&emu).join("");
    for word in words {
        assert!(joined.contains(word), "{word} lost in reflow: {joined}");
    }
}

#[test]
fn cursor_is_clamped_after_shrink() {
    let mut emu = common::emulator(10, 10);
    common::feed(&mut emu, b"\x1b[10;8H");
    let cursor = emu.view().cursor;
    assert_eq!((cursor.row, cursor.col), (9, 7));

    emu.resize(TermSize::new(4, 3));
    let cursor = emu.view().cursor;
    assert!(cursor.row < 3 && cursor.col < 4, "{cursor:?}");
}

#[test]
fn resize_to_zero_is_normalised() {
    let mut emu = common::emulator(10, 10);
    emu.resize(TermSize::new(0, 0));
    assert_eq!(emu.size(), TermSize::new(1, 1));
    assert_eq!(emu.view().cells.len(), 1);
    assert_eq!(common::screen_rows(&emu).len(), 1);

    emu.resize(TermSize::new(0, 5));
    assert_eq!(emu.size(), TermSize::new(1, 5));
    assert_eq!(emu.view().cells.len(), 5);
}

#[test]
fn alt_screen_resize_does_not_add_history() {
    let mut emu = common::emulator_with_history(10, 4, 100);
    common::feed(&mut emu, b"\x1b[?1049h");
    for _ in 0..10 {
        common::feed(&mut emu, b"x\r\n");
    }

    emu.resize(TermSize::new(8, 3));
    assert_eq!(emu.history_size(), 0);
    assert_eq!(common::screen_rows(&emu).len(), 3);
}

#[test]
fn reflow_keeps_recent_history_visible() {
    let mut emu = common::emulator_with_history(20, 5, 200);
    for i in 0..30 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }

    emu.resize(TermSize::new(10, 5));
    emu.resize(TermSize::new(30, 5));
    let text = common::screen_text(&emu);
    assert!(text.contains("line 29"), "{text}");
}
