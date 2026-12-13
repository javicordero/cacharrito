//! Scrollback line and byte budgets.

use cacharrito_core::vt::{
    SCROLLBACK_DEFAULT_BYTES, SCROLLBACK_DEFAULT_LINES, SCROLLBACK_MAX_LINES, ScrollbackConfig,
    VtEmulator, effective_scrollback_lines,
};
use cacharrito_core::{Emulator, TermSize};

use crate::common;

#[test]
fn default_config_is_ten_thousand_lines_and_64_mib() {
    let config = ScrollbackConfig::default();
    assert_eq!(config.lines, SCROLLBACK_DEFAULT_LINES);
    assert_eq!(config.max_bytes, SCROLLBACK_DEFAULT_BYTES);
    assert_eq!(SCROLLBACK_DEFAULT_LINES, 10_000);
    assert_eq!(SCROLLBACK_MAX_LINES, 100_000);
    assert_eq!(SCROLLBACK_DEFAULT_BYTES, 64 * 1024 * 1024);
}

#[test]
fn default_emulator_uses_the_default_budget() {
    let emu = common::emulator(80, 24);
    assert_eq!(
        emu.scrollback_limit(),
        ScrollbackConfig::default().effective_lines(80)
    );
}

#[test]
fn effective_lines_is_capped_and_monotonic_in_width() {
    assert_eq!(
        effective_scrollback_lines(usize::MAX, usize::MAX, 80),
        SCROLLBACK_MAX_LINES
    );
    assert_eq!(effective_scrollback_lines(42, usize::MAX, 80), 42);
    assert_eq!(effective_scrollback_lines(10_000, 0, 80), 0);

    let budget = 256 * 1024;
    let mut previous = usize::MAX;
    for cols in (0..=300).step_by(7) {
        let lines = effective_scrollback_lines(10_000, budget, cols);
        assert!(lines <= previous, "not monotonic at {cols} columns");
        previous = lines;
    }
}

#[test]
fn line_limit_bounds_history() {
    let mut emu = common::emulator_with_history(10, 3, 5);
    assert_eq!(emu.scrollback_limit(), 5);

    for i in 0..50 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }
    assert_eq!(emu.history_size(), 5);
}

#[test]
fn zero_byte_budget_disables_history() {
    let mut emu = VtEmulator::new(TermSize::new(10, 3), ScrollbackConfig::new(10_000, 0));
    assert_eq!(emu.scrollback_limit(), 0);

    for _ in 0..20 {
        common::feed(&mut emu, b"x\r\n");
    }
    assert_eq!(emu.history_size(), 0);
}

#[test]
fn byte_budget_bounds_history() {
    let config = ScrollbackConfig::new(10_000, 4096);
    let mut emu = VtEmulator::new(TermSize::new(80, 5), config);
    let limit = config.effective_lines(80);
    assert_eq!(emu.scrollback_limit(), limit);
    assert!(limit < 10_000, "the byte budget must bite, got {limit}");

    for i in 0..200 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }
    // 200 lines saturate whatever the byte budget allows.
    assert_eq!(emu.history_size(), limit);
}

#[test]
fn resize_recomputes_the_byte_budget() {
    let config = ScrollbackConfig::new(10_000, 4096);
    let mut emu = VtEmulator::new(TermSize::new(40, 4), config);
    let narrow = emu.scrollback_limit();
    assert_eq!(narrow, config.effective_lines(40));

    emu.resize(TermSize::new(200, 4));
    let wide = emu.scrollback_limit();
    assert_eq!(wide, config.effective_lines(200));
    assert!(wide <= narrow, "wider grids cost more bytes per line");

    for i in 0..100 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }
    assert!(emu.history_size() <= wide);
}

#[test]
fn shrinking_the_budget_on_resize_clips_history() {
    let config = ScrollbackConfig::new(10_000, 64 * 1024);
    let mut emu = VtEmulator::new(TermSize::new(20, 4), config);
    for i in 0..200 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }
    let before = emu.history_size();
    assert!(before > 0);

    emu.resize(TermSize::new(200, 4));
    let limit = config.effective_lines(200);
    assert_eq!(emu.scrollback_limit(), limit);
    assert!(emu.history_size() <= limit);
    // When the wider grid really has a smaller budget, the excess is dropped.
    if limit < before {
        assert_eq!(emu.history_size(), limit);
    }
}

#[test]
fn line_limited_history_survives_a_taller_resize() {
    let config = ScrollbackConfig::new(8, usize::MAX);
    let mut emu = VtEmulator::new(TermSize::new(20, 4), config);
    for i in 0..40 {
        common::feed(&mut emu, format!("line {i}\r\n").as_bytes());
    }
    assert_eq!(emu.history_size(), 8);

    emu.resize(TermSize::new(20, 6));
    assert_eq!(emu.scrollback_limit(), 8);
    assert!(emu.history_size() <= 8);
}
