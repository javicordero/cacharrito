//! Randomised checks: arbitrary input must never panic, and resize must keep
//! the public view consistent.

use std::time::Duration;

use cacharrito_core::vt::{ScrollbackConfig, VtEmulator};
use cacharrito_core::{Emulator, FrameDamage, ParseBudget, TermSize, ViewBuffer};

use crate::common;

/// Bytes biased towards escape-sequence syntax and multi-byte text.
const ALPHABET: &[u8] =
    b"\x1b[]?;0123456789mHJKh lABCDEFGHPrsu\x00\x01\x07\x08\x0a\x0d\x7f\xff\xc3\xa9abcxyz-+@`";

/// Small deterministic xorshift, so a failing case is reproducible from its seed.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

fn check_damage(damage: &FrameDamage, size: TermSize, seed: u64) {
    let rows = usize::from(size.rows);
    let cols = usize::from(size.cols);
    for row in &damage.rows {
        assert!(
            row.row < rows,
            "seed {seed}: damage row {} outside {rows}",
            row.row
        );
        assert!(
            row.left <= row.right,
            "seed {seed}: inverted damage {row:?}"
        );
        assert!(
            row.right < cols,
            "seed {seed}: damage column {} outside {cols}",
            row.right
        );
    }
}

fn check_view(emu: &VtEmulator, seed: u64) {
    let size = emu.size();
    assert!(
        size.cols >= 1 && size.rows >= 1,
        "seed {seed}: zero size {size:?}"
    );
    let view = emu.view();
    assert_eq!(view.size, size, "seed {seed}");
    assert_eq!(
        view.cells.len(),
        usize::from(size.cols) * usize::from(size.rows),
        "seed {seed}"
    );
    assert!(view.cursor.row < usize::from(size.rows), "seed {seed}");
    assert!(view.cursor.col < usize::from(size.cols), "seed {seed}");
    assert!(
        emu.history_size() <= emu.scrollback_limit(),
        "seed {seed}: history {} above limit {}",
        emu.history_size(),
        emu.scrollback_limit()
    );
}

/// Repaint both ways and check that damage-guided rendering reproduces a
/// full repaint: incremental updates must never miss or stale a row.
fn check_repainted(
    emu: &mut VtEmulator,
    incremental: &mut ViewBuffer,
    full: &mut ViewBuffer,
    seed: u64,
) {
    check_view(emu, seed);
    let size = emu.size();
    let damage = emu.take_damage();
    check_damage(&damage, size, seed);

    emu.render(incremental, &damage);
    emu.render(full, &FrameDamage::whole());
    assert_same_screen(incremental, full, size, seed);
}

/// Every row (cells and resolved hyperlinks) must match between the two buffers.
fn assert_same_screen(incremental: &ViewBuffer, full: &ViewBuffer, size: TermSize, seed: u64) {
    assert_eq!(incremental.size(), full.size(), "seed {seed}: buffer size");
    for row in 0..usize::from(size.rows) {
        let actual = incremental.row(row).expect("incremental row");
        let expected = full.row(row).expect("full row");
        assert_eq!(
            actual.cells, expected.cells,
            "seed {seed}: row {row} differs between incremental and full repaint"
        );
        for (col, cell) in actual.cells.iter().enumerate() {
            let actual_link = actual.link(cell.link).map(|link| (&link.uri, &link.id));
            let expected_link = expected.link(cell.link).map(|link| (&link.uri, &link.id));
            assert_eq!(
                actual_link, expected_link,
                "seed {seed}: row {row} col {col} hyperlink differs"
            );
        }
    }
}

fn run_case(seed: u64) {
    let mut rng = Rng::new(seed);
    let cols = 1 + rng.below(30) as u16;
    let rows = 1 + rng.below(10) as u16;
    let history = rng.below(64);
    let max_bytes = match rng.below(3) {
        0 => usize::MAX,
        1 => 4096,
        _ => 1 + rng.below(8192),
    };
    let mut emu = VtEmulator::new(
        TermSize::new(cols, rows),
        ScrollbackConfig::new(history, max_bytes),
    );
    let mut incremental = ViewBuffer::with_size(emu.size());
    let mut full = ViewBuffer::with_size(emu.size());
    check_repainted(&mut emu, &mut incremental, &mut full, seed);

    // Keep numeric parameters short: CSI b repeats the preceding char up to
    // 65535 times, and long digit runs would only slow the case down.
    let mut digit_run = 0;

    for _ in 0..rng.below(60) + 10 {
        if rng.below(8) == 0 {
            let cols = rng.below(40) as u16;
            let rows = rng.below(12) as u16;
            let before = emu.size();
            emu.resize(TermSize::new(cols, rows));
            let expected = TermSize::new(cols.max(1), rows.max(1));
            assert_eq!(emu.size(), expected, "seed {seed}");
            if expected != before {
                let damage = emu.take_damage();
                assert!(
                    damage.full,
                    "seed {seed}: resize must request a full repaint"
                );
                check_damage(&damage, expected, seed);
                emu.render(&mut incremental, &damage);
                emu.render(&mut full, &FrameDamage::whole());
                assert_same_screen(&incremental, &full, expected, seed);
            }
            check_view(&emu, seed);
            continue;
        }

        let mut bytes = Vec::new();
        for _ in 0..rng.below(40) + 1 {
            let mut byte = ALPHABET[rng.below(ALPHABET.len())];
            if byte.is_ascii_digit() {
                if digit_run >= 3 {
                    byte = b' ';
                    digit_run = 0;
                } else {
                    digit_run += 1;
                }
            } else {
                digit_run = 0;
            }
            bytes.push(byte);
        }

        let mut offset = 0;
        while offset < bytes.len() {
            let outcome = emu.advance(
                &bytes[offset..],
                ParseBudget {
                    max_bytes: 1 + rng.below(16),
                    max_time: Duration::from_secs(30),
                },
            );
            assert!(outcome.consumed > 0, "seed {seed}: parser made no progress");
            offset += outcome.consumed;
            check_repainted(&mut emu, &mut incremental, &mut full, seed);
        }
    }
}

#[test]
fn arbitrary_input_keeps_the_public_view_consistent() {
    for seed in 1..=200 {
        run_case(seed);
    }
}

#[test]
fn parsing_is_deterministic() {
    for seed in 1..=50 {
        let mut rng = Rng::new(seed);
        let size = TermSize::new(1 + rng.below(24) as u16, 1 + rng.below(8) as u16);
        let mut bytes = Vec::with_capacity(400);
        for _ in 0..400 {
            bytes.push(ALPHABET[rng.below(ALPHABET.len())]);
        }

        let mut a = common::emulator(size.cols, size.rows);
        let mut b = common::emulator(size.cols, size.rows);
        common::feed(&mut a, &bytes);
        common::feed(&mut b, &bytes);

        assert_eq!(
            common::screen_rows(&a),
            common::screen_rows(&b),
            "seed {seed}"
        );
        assert_eq!(a.view().cursor, b.view().cursor, "seed {seed}");
        assert_eq!(a.modes(), b.modes(), "seed {seed}");
        assert_eq!(a.history_size(), b.history_size(), "seed {seed}");
    }
}

#[test]
fn resize_invariants_hold_for_arbitrary_sizes() {
    for seed in 1..=100 {
        let mut rng = Rng::new(seed);
        let mut emu = common::emulator_with_history(20, 6, 32);
        for _ in 0..20 {
            let cols = rng.below(120) as u16;
            let rows = rng.below(40) as u16;
            let before = emu.size();
            emu.resize(TermSize::new(cols, rows));
            let expected = TermSize::new(cols.max(1), rows.max(1));
            assert_eq!(emu.size(), expected, "seed {seed}");

            let damage = emu.take_damage();
            if expected != before {
                assert!(
                    damage.full,
                    "seed {seed}: resize must request a full repaint"
                );
            }
            check_damage(&damage, expected, seed);
            check_view(&emu, seed);
        }
    }
}
