//! Shared helpers for the M1 VT integration tests.

use std::path::{Path, PathBuf};
use std::time::Duration;

use cacharrito_core::vt::{ScrollbackConfig, VtEmulator};
use cacharrito_core::{Emulator, ParseBudget, TermSize};

/// Budget that always consumes the whole slice in one call.
pub const BIG_BUDGET: ParseBudget = ParseBudget {
    max_bytes: usize::MAX,
    max_time: Duration::from_secs(60),
};

/// A 80x24 emulator with default scrollback.
pub fn emulator(cols: u16, rows: u16) -> VtEmulator {
    VtEmulator::new(TermSize::new(cols, rows), ScrollbackConfig::default())
}

/// An emulator with unlimited approximate scrollback for tests that do not
/// exercise the byte budget.
pub fn emulator_with_history(cols: u16, rows: u16, lines: usize) -> VtEmulator {
    VtEmulator::new(
        TermSize::new(cols, rows),
        ScrollbackConfig::new(lines, usize::MAX),
    )
}

/// Feed bytes through the wrapper in 4 KiB budget slices.
pub fn feed(emulator: &mut VtEmulator, bytes: &[u8]) {
    let mut offset = 0;
    while offset < bytes.len() {
        let outcome = emulator.advance(
            &bytes[offset..],
            ParseBudget {
                max_bytes: 4096,
                max_time: Duration::from_secs(60),
            },
        );
        assert!(outcome.consumed > 0, "parser made no progress");
        offset += outcome.consumed;
    }
}

/// The visible screen as trimmed text rows.
pub fn screen_rows(emulator: &VtEmulator) -> Vec<String> {
    let view = emulator.view();
    (0..usize::from(view.size.rows))
        .map(|row| {
            let mut line = String::new();
            for col in 0..usize::from(view.size.cols) {
                line.push(view.cell(row, col).expect("cell in bounds").ch);
            }
            line.trim_end().to_string()
        })
        .collect()
}

/// The visible screen as one string, rows separated by newlines.
pub fn screen_text(emulator: &VtEmulator) -> String {
    screen_rows(emulator).join("\n")
}

/// Directory holding the vendored Alacritty reference recordings.
pub fn ref_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("vt")
        .join("ref")
}

/// Extract the first integer following `"key"` from a tiny JSON object.
///
/// The vendored `size.json`/`config.json` files only hold one or two numbers,
/// so a full JSON parser (and its dependency) is not needed.
pub fn json_number(text: &str, key: &str) -> u64 {
    let needle = format!("\"{key}\"");
    let start = text
        .find(&needle)
        .unwrap_or_else(|| panic!("missing key {key} in {text}"))
        + needle.len();
    let rest = &text[start..];
    let digits_start = rest.find(|c: char| c.is_ascii_digit()).expect("number");
    let digits: String = rest[digits_start..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse().expect("integer")
}
