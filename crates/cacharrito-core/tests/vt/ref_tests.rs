//! Alacritty `tests/ref` recordings driven through the wrapper.
//!
//! The 45 recordings are vendored unchanged from `alacritty_terminal` 0.26.0
//! (`tests/ref/<case>/alacritty.recording`) together with their `size.json`
//! and `config.json`. The serialized `grid.json` files (~44 MB) are not
//! vendored; the expected screen is rebuilt from the same pinned engine with
//! the same size and history configuration that produced them, every cell is
//! compared one by one against the wrapper's `ScreenView`, and a compact
//! FNV-1a hash of the whole screen is checked against `ref/oracle.txt` so a
//! drift is caught even when the runtime reference is rebuilt from the same
//! engine. Regenerate the oracle with `UPDATE_ORACLE=1` after an intentional
//! engine or contract change.
//!
//! Each recording is fed through [`VtEmulator::advance`] in irregular budget
//! slices (1..1024 bytes) so partial escape sequences are exercised too.

use std::collections::BTreeMap;
use std::fs;
use std::time::Duration;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::test::TermSize as RefSize;
use alacritty_terminal::term::{Config, Term, TermMode};
use alacritty_terminal::vte::ansi::{Color as VteColor, Processor};

use cacharrito_core::vt::{ScrollbackConfig, VtEmulator};
use cacharrito_core::{
    CELL_EXTRAS, CellAttrs, CellView, Color, CursorShape, CursorView, Emulator, LinkId,
    ParseBudget, TermSize, UnderlineStyle,
};

use crate::common;

/// Irregular slice sizes: every case is parsed across many `advance` calls.
const CHUNKS: [usize; 12] = [1, 2, 3, 5, 7, 11, 13, 17, 29, 64, 127, 1024];

#[test]
fn alacritty_ref_recordings_pass_through_the_wrapper() {
    let mut dirs: Vec<_> = fs::read_dir(common::ref_dir())
        .expect("vendored ref dir")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();

    let update = std::env::var_os("UPDATE_ORACLE").is_some();
    let mut oracle = if update {
        BTreeMap::new()
    } else {
        load_oracle()
    };
    for dir in &dirs {
        run_case(dir, &mut oracle, update);
    }

    assert_eq!(dirs.len(), 45, "the whole Alacritty ref suite is vendored");
    if update {
        write_oracle(&oracle);
    }
}

fn oracle_path() -> std::path::PathBuf {
    common::ref_dir().join("oracle.txt")
}

fn load_oracle() -> BTreeMap<String, u64> {
    let text = fs::read_to_string(oracle_path()).expect(
        "ref/oracle.txt is missing; regenerate it with UPDATE_ORACLE=1 cargo test -p cacharrito-core --test vt",
    );
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (name, hash) = line.split_once(' ').expect("oracle line: <case> <hash>");
            (
                name.to_owned(),
                u64::from_str_radix(hash, 16).expect("oracle hash is hex"),
            )
        })
        .collect()
}

fn write_oracle(oracle: &BTreeMap<String, u64>) {
    let mut text = String::from(
        "# FNV-1a 64 of the wrapper screen: cells, cursor, history and alt mode.\n\
         # Regenerate with UPDATE_ORACLE=1 cargo test -p cacharrito-core --test vt.\n",
    );
    for (name, hash) in oracle {
        text.push_str(&format!("{name} {hash:016x}\n"));
    }
    fs::write(oracle_path(), text).expect("write ref/oracle.txt");
}

/// Stable FNV-1a 64 over a canonical encoding of the screen contract.
struct ScreenHash(u64);

impl ScreenHash {
    fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    fn byte(&mut self, byte: u8) {
        self.0 ^= u64::from(byte);
        self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
    }

    fn u64(&mut self, value: u64) {
        for byte in value.to_le_bytes() {
            self.byte(byte);
        }
    }

    fn color(&mut self, color: Color) {
        match color {
            Color::Default => self.byte(0),
            Color::Indexed(index) => {
                self.byte(1);
                self.byte(index);
            }
            Color::Rgb(r, g, b) => {
                self.byte(2);
                self.byte(r);
                self.byte(g);
                self.byte(b);
            }
        }
    }

    fn cell(&mut self, cell: &CellView) {
        self.u64(u64::from(cell.ch as u32));
        self.color(cell.fg);
        self.color(cell.bg);
        self.color(cell.underline_color);
        self.byte(cell.extras_len);
        for ch in &cell.extras[..usize::from(cell.extras_len)] {
            self.u64(u64::from(*ch as u32));
        }
        self.byte(cell.width);
        self.u64(u64::from(cell.attrs.bits()));
    }

    fn cursor(&mut self, cursor: CursorView) {
        self.u64(cursor.row as u64);
        self.u64(cursor.col as u64);
        self.byte(match cursor.shape {
            CursorShape::Block => 0,
            CursorShape::Bar => 1,
            CursorShape::Underline => 2,
            CursorShape::HollowBlock => 3,
        });
        self.byte(u8::from(cursor.visible));
    }

    fn finish(self) -> u64 {
        self.0
    }
}

fn run_case(dir: &std::path::Path, oracle: &mut BTreeMap<String, u64>, update: bool) {
    let name = dir
        .file_name()
        .expect("case name")
        .to_string_lossy()
        .into_owned();
    let recording = fs::read(dir.join("alacritty.recording")).expect("recording");
    let size_json = fs::read_to_string(dir.join("size.json")).expect("size.json");
    let config_json = fs::read_to_string(dir.join("config.json")).expect("config.json");

    let cols = common::json_number(&size_json, "columns") as u16;
    let rows = common::json_number(&size_json, "screen_lines") as u16;
    let history = common::json_number(&config_json, "history_size") as usize;
    let size = TermSize::new(cols, rows);

    // Reference: the pinned engine driven with the whole recording at once.
    let mut reference = Term::new(
        Config {
            scrolling_history: history,
            ..Config::default()
        },
        &RefSize::new(usize::from(cols), usize::from(rows)),
        VoidListener,
    );
    let mut reference_parser: Processor = Processor::new();
    reference_parser.advance(&mut reference, &recording);

    // Wrapper: same recording, irregular slices, unlimited byte budget so the
    // history limit equals the reference's.
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::new(history, usize::MAX));
    let mut offset = 0;
    let mut slice = 0;
    while offset < recording.len() {
        let max_bytes = CHUNKS[slice % CHUNKS.len()];
        let outcome = emulator.advance(
            &recording[offset..],
            ParseBudget {
                max_bytes,
                max_time: Duration::from_secs(60),
            },
        );
        assert!(outcome.consumed > 0, "{name}: parser made no progress");
        offset += outcome.consumed;
        assert_eq!(
            outcome.budget_exhausted,
            offset < recording.len(),
            "{name}: budget flag"
        );
        slice += 1;
    }

    let view = emulator.view();
    assert_eq!(view.size, size, "{name}: size");

    let grid = reference.grid();
    let mut hash = ScreenHash::new();
    hash.u64(u64::from(cols));
    hash.u64(u64::from(rows));
    for row in 0..usize::from(rows) {
        for col in 0..usize::from(cols) {
            let mut actual = *view.cell(row, col).expect("cell in bounds");
            let mut expected = expected_cell(&grid[Line(row as i32)][Column(col)]);
            // Link ids are interned per screen buffer and cannot be rebuilt from
            // an engine cell alone; hyperlink mapping is covered by its own tests.
            actual.link = LinkId::NONE;
            expected.link = LinkId::NONE;
            assert_eq!(actual, expected, "{name}: cell [{row}][{col}]");
            hash.cell(&actual);
        }
    }

    let point = grid.cursor.point;
    assert_eq!(
        (view.cursor.row, view.cursor.col),
        (point.line.0 as usize, point.column.0),
        "{name}: cursor"
    );

    let expected_history = grid.total_lines() - grid.screen_lines();
    assert_eq!(emulator.history_size(), expected_history, "{name}: history");

    let alternate_screen = emulator.modes().alternate_screen;
    assert_eq!(
        alternate_screen,
        reference.mode().contains(TermMode::ALT_SCREEN),
        "{name}: alternate screen"
    );

    hash.cursor(view.cursor);
    hash.u64(expected_history as u64);
    hash.byte(u8::from(alternate_screen));
    let hash = hash.finish();
    if update {
        oracle.insert(name, hash);
    } else {
        let expected = oracle.get(&name).unwrap_or_else(|| {
            panic!(
                "{name}: no oracle entry; run UPDATE_ORACLE=1 cargo test -p cacharrito-core --test vt"
            )
        });
        assert_eq!(
            hash, *expected,
            "{name}: screen hash differs from the frozen oracle (regenerate only for an intentional change)"
        );
    }
}

/// Independent mapping of an engine cell to the UI contract.
fn expected_cell(cell: &Cell) -> CellView {
    let mut view = CellView {
        ch: cell.c,
        fg: expected_color(cell.fg),
        bg: expected_color(cell.bg),
        underline_color: cell
            .underline_color()
            .map(expected_color)
            .unwrap_or(Color::Default),
        attrs: expected_attrs(cell.flags),
        width: if cell.flags.contains(Flags::WIDE_CHAR) {
            2
        } else if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            0
        } else {
            1
        },
        ..CellView::default()
    };

    let mut extras_len = 0;
    if let Some(extras) = cell.zerowidth() {
        for (slot, ch) in view.extras.iter_mut().zip(extras.iter().take(CELL_EXTRAS)) {
            *slot = *ch;
            extras_len += 1;
        }
    }
    view.extras_len = extras_len;

    view
}

fn expected_color(color: VteColor) -> Color {
    match color {
        VteColor::Named(named) => {
            let index = named as usize;
            if index < 16 {
                Color::Indexed(index as u8)
            } else {
                Color::Default
            }
        }
        VteColor::Spec(rgb) => Color::Rgb(rgb.r, rgb.g, rgb.b),
        VteColor::Indexed(index) => Color::Indexed(index),
    }
}

fn expected_attrs(flags: Flags) -> CellAttrs {
    let mut attrs = CellAttrs::empty();
    for (flag, attr) in [
        (Flags::BOLD, CellAttrs::BOLD),
        (Flags::DIM, CellAttrs::DIM),
        (Flags::ITALIC, CellAttrs::ITALIC),
        (Flags::INVERSE, CellAttrs::REVERSE),
        (Flags::HIDDEN, CellAttrs::HIDDEN),
        (Flags::STRIKEOUT, CellAttrs::STRIKETHROUGH),
    ] {
        if flags.contains(flag) {
            attrs = attrs.union(attr);
        }
    }

    let style = if flags.contains(Flags::UNDERCURL) {
        UnderlineStyle::Curly
    } else if flags.contains(Flags::DASHED_UNDERLINE) {
        UnderlineStyle::Dashed
    } else if flags.contains(Flags::DOTTED_UNDERLINE) {
        UnderlineStyle::Dotted
    } else if flags.contains(Flags::DOUBLE_UNDERLINE) {
        UnderlineStyle::Double
    } else if flags.contains(Flags::UNDERLINE) {
        UnderlineStyle::Single
    } else {
        UnderlineStyle::None
    };
    attrs.with_underline(style)
}
