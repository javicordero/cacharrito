//! Parse budget behaviour: bounded consumption, resumable parser state and
//! equivalence between chunked and one-shot parsing.

use std::time::Duration;

use cacharrito_core::{Color, Emulator, ParseBudget, ParseOutcome};

use crate::common;

const TIME: Duration = Duration::from_secs(60);

fn budget(max_bytes: usize) -> ParseBudget {
    ParseBudget {
        max_bytes,
        max_time: TIME,
    }
}

/// Mixed text, SGR, cursor moves, UTF-8 and alt-screen toggles.
fn payload(len: usize) -> Vec<u8> {
    const PIECES: [&[u8]; 6] = [
        b"hello world ",
        b"\x1b[31mred\x1b[0m ",
        b"\x1b[2;3Hxy",
        "hé界".as_bytes(),
        b"\r\n",
        b"\x1b[?1049h\x1b[?1049l",
    ];
    let mut bytes = Vec::with_capacity(len + 16);
    let mut i = 0;
    while bytes.len() < len {
        bytes.extend_from_slice(PIECES[i % PIECES.len()]);
        i += 1;
    }
    bytes.truncate(len);
    bytes
}

#[test]
fn zero_byte_budget_consumes_nothing() {
    let mut emu = common::emulator(10, 3);
    let outcome = emu.advance(b"hello", budget(0));
    assert_eq!(outcome.consumed, 0);
    assert!(outcome.budget_exhausted);
    assert_eq!(common::screen_rows(&emu)[0], "");
}

#[test]
fn zero_time_budget_consumes_nothing() {
    let mut emu = common::emulator(10, 3);
    let outcome = emu.advance(
        b"hello",
        ParseBudget {
            max_bytes: 100,
            max_time: Duration::ZERO,
        },
    );
    assert_eq!(outcome.consumed, 0);
    assert!(outcome.budget_exhausted);
}

#[test]
fn empty_input_is_never_exhausted() {
    let mut emu = common::emulator(10, 3);
    assert_eq!(emu.advance(&[], budget(0)), ParseOutcome::default());
}

#[test]
fn budget_larger_than_input_consumes_everything() {
    let mut emu = common::emulator(10, 3);
    let outcome = emu.advance(b"hello", budget(1024));
    assert_eq!(outcome.consumed, 5);
    assert!(!outcome.budget_exhausted);
}

#[test]
fn large_chunk_is_parsed_in_budget_sized_steps() {
    let data = payload(100_000);

    let mut chunked = common::emulator(40, 10);
    let mut offset = 0;
    let mut calls = 0;
    while offset < data.len() {
        let outcome = chunked.advance(&data[offset..], budget(777));
        assert!(outcome.consumed > 0, "no progress at offset {offset}");
        assert!(outcome.consumed <= 777);
        assert_eq!(
            outcome.budget_exhausted,
            offset + outcome.consumed < data.len(),
            "budget flag at offset {offset}"
        );
        offset += outcome.consumed;
        calls += 1;
    }
    assert!(calls > 100, "payload really was split, got {calls} calls");

    let mut oneshot = common::emulator(40, 10);
    let outcome = oneshot.advance(&data, common::BIG_BUDGET);
    assert_eq!(outcome.consumed, data.len());
    assert!(!outcome.budget_exhausted);

    assert_eq!(common::screen_rows(&chunked), common::screen_rows(&oneshot));
    assert_eq!(chunked.view().cursor, oneshot.view().cursor);
    assert_eq!(chunked.modes(), oneshot.modes());
    assert_eq!(chunked.history_size(), oneshot.history_size());
}

#[test]
fn one_byte_budget_never_exceeds_the_budget() {
    let data = payload(512);
    let mut emu = common::emulator(20, 5);
    let mut offset = 0;
    while offset < data.len() {
        let outcome = emu.advance(&data[offset..], budget(1));
        assert_eq!(outcome.consumed, 1);
        offset += outcome.consumed;
    }
}

#[test]
fn leftover_bytes_wait_for_the_next_call() {
    let mut emu = common::emulator(10, 3);
    let outcome = emu.advance(b"abc", budget(2));
    assert_eq!(outcome.consumed, 2);
    assert!(outcome.budget_exhausted);
    assert_eq!(common::screen_rows(&emu)[0], "ab");

    let outcome = emu.advance(b"c", budget(10));
    assert_eq!(outcome.consumed, 1);
    assert!(!outcome.budget_exhausted);
    assert_eq!(common::screen_rows(&emu)[0], "abc");
}

#[test]
fn partial_escape_sequence_resumes_next_call() {
    let mut emu = common::emulator(10, 3);
    let first = emu.advance(b"\x1b[38;5;1", budget(usize::MAX));
    assert_eq!(first.consumed, 8);

    let second = emu.advance(b"96mX", budget(usize::MAX));
    assert_eq!(second.consumed, 4);

    let view = emu.view();
    let cell = view.cell(0, 0).expect("cell");
    assert_eq!(cell.ch, 'X');
    assert_eq!(cell.fg, Color::Indexed(196));
}

#[test]
fn invalid_utf8_is_consumed_without_panicking() {
    let mut emu = common::emulator(10, 3);
    let outcome = emu.advance(&[0xff, 0xfe, 0x80, b'a'], budget(usize::MAX));
    assert_eq!(outcome.consumed, 4);
    assert!(!outcome.budget_exhausted);
}

#[test]
fn repeat_uses_the_preceding_character() {
    let mut emu = common::emulator(10, 2);
    common::feed(&mut emu, b"a\x1b[3b");
    assert_eq!(common::screen_rows(&emu)[0], "aaaa");
}
