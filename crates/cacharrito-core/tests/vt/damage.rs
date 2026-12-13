//! Damage bounds and cursor deltas reported by `take_damage`.

use cacharrito_core::{Emulator, FrameDamage, TermSize};

use crate::common;

fn assert_in_bounds(damage: &FrameDamage, size: TermSize) {
    let rows = usize::from(size.rows);
    let cols = usize::from(size.cols);
    for row in &damage.rows {
        assert!(row.row < rows, "damage row {} outside {rows}", row.row);
        assert!(row.left <= row.right, "inverted damage bounds {row:?}");
        assert!(
            row.right < cols,
            "damage column {} outside {cols}",
            row.right
        );
    }
}

#[test]
fn first_frame_is_full() {
    let mut emu = common::emulator(20, 5);
    let first = emu.take_damage();
    assert!(first.full);
    assert!(first.rows.is_empty());
}

#[test]
fn cursor_delta_is_only_reported_when_the_cursor_moves() {
    let mut emu = common::emulator(20, 5);
    assert!(emu.take_damage().cursor);

    let idle = emu.take_damage();
    assert!(!idle.cursor);
    assert!(!idle.full);

    common::feed(&mut emu, b"\x1b[3;3H");
    let moved = emu.take_damage();
    assert!(moved.cursor);
    assert!(!moved.full);
    assert_in_bounds(&moved, emu.size());

    // Moving to the same absolute position is not a cursor change.
    common::feed(&mut emu, b"\x1b[3;3H");
    assert!(!emu.take_damage().cursor);
}

#[test]
fn written_cells_are_damaged() {
    let mut emu = common::emulator(20, 5);
    let _ = emu.take_damage();

    common::feed(&mut emu, b"hello");
    let damage = emu.take_damage();
    assert!(!damage.full);

    let row0 = damage
        .rows
        .iter()
        .find(|row| row.row == 0)
        .expect("row 0 damaged");
    assert_eq!(row0.left, 0);
    assert!(row0.right >= 4, "{row0:?}");
    assert_in_bounds(&damage, emu.size());
}

#[test]
fn wrapped_and_scrolled_output_stays_in_bounds() {
    let mut emu = common::emulator_with_history(8, 4, 20);
    let _ = emu.take_damage();

    common::feed(&mut emu, &[b'x'; 100]);
    assert_in_bounds(&emu.take_damage(), emu.size());

    common::feed(&mut emu, b"\r\n");
    for _ in 0..10 {
        common::feed(&mut emu, b"line\r\n");
    }
    assert_in_bounds(&emu.take_damage(), emu.size());

    // Erase, insert and delete operations damage whole lines.
    common::feed(&mut emu, b"\x1b[2J\x1b[3;2H\x1b[K\x1b[2P\x1b[3@");
    assert_in_bounds(&emu.take_damage(), emu.size());
}

#[test]
fn wide_characters_stay_in_bounds() {
    let mut emu = common::emulator(5, 3);
    let _ = emu.take_damage();

    common::feed(&mut emu, "界aé".as_bytes());
    let damage = emu.take_damage();
    assert!(!damage.full);
    assert_in_bounds(&damage, emu.size());
}

#[test]
fn resize_produces_full_damage() {
    let mut emu = common::emulator(20, 5);
    let _ = emu.take_damage();
    common::feed(&mut emu, b"partial");

    emu.resize(TermSize::new(10, 3));
    let damage = emu.take_damage();
    assert!(damage.full);
    assert!(damage.rows.is_empty());
    assert_in_bounds(&damage, emu.size());
}
