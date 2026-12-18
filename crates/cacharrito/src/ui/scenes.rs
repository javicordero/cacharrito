//! Reproducible named states for headless captures (`--list-scenes`, `--snap --scene`).
//!
//! Scenes never spawn a PTY: each one feeds a fixed ANSI script to the real `VtEmulator`
//! (or builds a blank grid) and renders the resulting viewport, so they reproduce on any
//! host. Colours and language are forced to the bundled defaults instead of the user's
//! config.
//!
//! Two states from the performance backlog cannot be reproduced here without touching
//! `app.rs`: hyperlinks (`OwnedScreen` has no link table and `ViewBuffer::update_from_view`
//! clears the destination one) and OSC titles (the title lives in `Cacharrito` and `load_scene`
//! never sets it; the emulator's title events are dropped with the view).

use std::fmt::Write as _;

use cacharrito_core::vt::{ScrollbackConfig, VtEmulator};
use cacharrito_core::{CursorShape, CursorView, Emulator, ParseBudget, TermSize};

use super::app::Cacharrito;
use super::screen::OwnedScreen;

/// One named scene: its CLI name and the state it builds.
pub type Scene = (&'static str, fn(&mut Cacharrito));

/// Every scene, in the order `--list-scenes` prints them.
pub const SCENES: &[Scene] = &[
    ("terminal-empty", terminal_empty),
    ("terminal-daily", terminal_daily),
    ("terminal-256", terminal_256),
    ("terminal-scrollback", terminal_scrollback),
    ("terminal-attrs", terminal_attrs),
    ("terminal-widths", terminal_widths),
    ("tabs-dark", tabs_dark),
    ("tabs-light", tabs_light),
    ("tabs-finished", tabs_finished),
    ("settings-dark", settings_dark),
    ("settings-light", settings_light),
];

const COLS: u16 = 80;
const ROWS: u16 = 24;

/// History lines the scrollback scene writes: the default scrollback cap.
const SCROLLBACK_LINES: usize = 10_000;

/// A deterministic shell transcript for checking the default palette and spacing.
/// The prompt and command output are fixture data, not UI chrome.
fn daily_screen() -> OwnedScreen {
    let mut emulator = VtEmulator::new(TermSize::new(COLS, ROWS), ScrollbackConfig::default());
    feed(
        &mut emulator,
        concat!(
            "\x1b[32m~/src/cacharrito\x1b[0m  \x1b[90mmain\x1b[0m\r\n",
            "\x1b[32m❯\x1b[0m ls\r\n",
            "\x1b[34massets  crates  docs  packaging  scripts\x1b[0m  Cargo.toml  README.md\r\n\r\n",
            "\x1b[32m❯\x1b[0m git status --short\r\n",
            " \x1b[31mM\x1b[0m crates/cacharrito/src/ui/terminal.rs\r\n",
            "\x1b[32m??\x1b[0m assets/themes/cacharrito-dark.toml\r\n\r\n",
            "\x1b[32m❯\x1b[0m cargo run -p cacharrito",
        ),
    );
    OwnedScreen::from_view(&emulator.view())
}

fn terminal_daily(app: &mut Cacharrito) {
    app.load_scene("terminal-daily", daily_screen());
}

const TABS: &[(&str, bool)] = &[("build", true), ("cacharrito", false), ("logs", false)];

fn tabs_dark(app: &mut Cacharrito) {
    app.load_scene("tabs-dark", daily_screen());
    app.set_scene_tabs(TABS);
}

fn tabs_light(app: &mut Cacharrito) {
    app.load_scene("tabs-light", daily_screen());
    app.set_scene_theme("cacharrito-ember-light");
    app.set_scene_tabs(TABS);
}

fn tabs_finished(app: &mut Cacharrito) {
    app.load_scene("tabs-finished", daily_screen());
    app.set_scene_tabs(TABS);
    app.set_scene_finished(1);
}

fn settings_dark(app: &mut Cacharrito) {
    app.load_scene("settings-dark", daily_screen());
    app.set_scene_tabs(TABS);
    app.open_settings_for_scene(super::settings::PanelSection::Appearance);
}

fn settings_light(app: &mut Cacharrito) {
    app.load_scene("settings-light", daily_screen());
    app.set_scene_theme("cacharrito-ember-light");
    app.set_scene_tabs(TABS);
    app.open_settings_for_scene(super::settings::PanelSection::Notifications);
}

fn terminal_empty(app: &mut Cacharrito) {
    let size = TermSize::new(COLS, ROWS);
    let mut screen = OwnedScreen::blank(size);
    screen.cursor = CursorView {
        row: 0,
        col: 0,
        shape: CursorShape::Block,
        visible: true,
    };
    app.load_scene("terminal-empty", screen);
}

fn terminal_256(app: &mut Cacharrito) {
    let size = TermSize::new(COLS, ROWS);
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::default());
    let script = ansi_script_256();
    let _ = emulator.advance(script.as_bytes(), ParseBudget::default());
    let mut screen = OwnedScreen::from_view(&emulator.view());
    screen.cursor = CursorView {
        row: usize::from(ROWS) - 1,
        col: 0,
        shape: CursorShape::Block,
        visible: true,
    };
    app.load_scene("terminal-256", screen);
}

/// Fixed 80×24 script: a header, the full 256-colour cube and styled text.
fn ansi_script_256() -> String {
    let mut out = String::new();
    out.push_str(
        "\x1b[1;32mCacharrito\x1b[0m  terminal surface · Rune / Cacharrito Dark · 80×24\r\n",
    );
    out.push_str("\r\n");
    for index in 0..=255u16 {
        let _ = write!(out, "\x1b[48;5;{index}m  ");
        if index % 16 == 15 {
            out.push_str("\x1b[0m\r\n");
        }
    }
    out.push_str("\r\n");
    out.push_str(
        "\x1b[1mBold\x1b[0m \x1b[3mItalic\x1b[0m \x1b[4mUnderline\x1b[0m \
         \x1b[7mReverse\x1b[0m \x1b[38;2;232;106;51mTruecolor\x1b[0m \x1b[2mDim\x1b[0m\r\n",
    );
    out.push_str("wide: \x1b[38;5;81m界\x1b[0m  combining: e\u{301}  emoji: 🦀\r\n");
    out.push_str("\x1b[38;5;244mScene terminal-256 · deterministic VT output · no PTY\x1b[0m\r\n");
    out
}

/// The 10k-line default scrollback, filled line by line, showing only its tail.
///
/// `OwnedScreen` carries the viewport, not the history: this scene exercises history
/// allocation and eviction while it is built, but its frames cost the same as any other
/// 80×24 viewport.
fn terminal_scrollback(app: &mut Cacharrito) {
    let size = TermSize::new(COLS, ROWS);
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::default());
    feed(&mut emulator, &ansi_script_scrollback());
    let mut screen = OwnedScreen::from_view(&emulator.view());
    screen.cursor = CursorView {
        row: usize::from(ROWS) - 1,
        col: 0,
        shape: CursorShape::Block,
        visible: true,
    };
    app.load_scene("terminal-scrollback", screen);
}

/// Every cell of the 80×24 grid with its own colour or attribute.
fn terminal_attrs(app: &mut Cacharrito) {
    let size = TermSize::new(COLS, ROWS);
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::default());
    feed(&mut emulator, &ansi_script_attrs());
    let mut screen = OwnedScreen::from_view(&emulator.view());
    screen.cursor = CursorView {
        row: 0,
        col: 0,
        shape: CursorShape::Block,
        visible: true,
    };
    app.load_scene("terminal-attrs", screen);
}

/// Wide, combining and emoji clusters mixed in every row.
fn terminal_widths(app: &mut Cacharrito) {
    let size = TermSize::new(COLS, ROWS);
    let mut emulator = VtEmulator::new(size, ScrollbackConfig::default());
    feed(&mut emulator, &ansi_script_widths());
    let mut screen = OwnedScreen::from_view(&emulator.view());
    screen.cursor = CursorView {
        row: 0,
        col: 0,
        shape: CursorShape::Block,
        visible: true,
    };
    app.load_scene("terminal-widths", screen);
}

/// Feed a whole script despite the per-call parse budget: a scene must not be truncated.
fn feed(emulator: &mut VtEmulator, script: &str) {
    let mut rest = script.as_bytes();
    while !rest.is_empty() {
        let outcome = emulator.advance(rest, ParseBudget::default());
        assert!(
            outcome.consumed > 0,
            "the VT parser stopped before consuming the scene script"
        );
        rest = &rest[outcome.consumed..];
    }
}

/// Fixed script: `SCROLLBACK_LINES` coloured history lines, narrower than the grid.
fn ansi_script_scrollback() -> String {
    let mut out = String::new();
    for index in 0..SCROLLBACK_LINES {
        let _ = write!(
            out,
            "\x1b[38;5;{}m{index:05} │ sb · lorem ipsum · {index:03} · abcdefghijklmnopqrstuvwxyz",
            index % 256
        );
        out.push_str("\x1b[0m");
        if index + 1 < SCROLLBACK_LINES {
            out.push_str("\r\n");
        }
    }
    out
}

/// Fixed 80×24 script: every cell gets a colour, and rows cycle attribute groups.
fn ansi_script_attrs() -> String {
    let mut out = String::new();
    for row in 0..usize::from(ROWS) {
        for col in 0..usize::from(COLS) {
            let index = row * usize::from(COLS) + col;
            match row % 4 {
                0 => {
                    let _ = write!(
                        out,
                        "\x1b[38;5;{}m\x1b[48;5;{}m",
                        index % 256,
                        (index * 3) % 256
                    );
                }
                1 => {
                    let _ = write!(
                        out,
                        "\x1b[38;2;{};{};{}m",
                        index % 256,
                        (index * 5) % 256,
                        (index * 11) % 256
                    );
                }
                2 => {
                    let _ = write!(out, "\x1b[1;3;4;38;5;{}m", index % 256);
                }
                _ => {
                    let _ = write!(out, "\x1b[2;7;38;5;{}m", index % 256);
                }
            }
            out.push(char::from(b'!' + (index % 90) as u8));
        }
        out.push_str("\x1b[0m");
        if row + 1 < usize::from(ROWS) {
            out.push_str("\r\n");
        }
    }
    out
}

/// Fixed 80×24 script: wide, combining and emoji clusters mixed in every row.
fn ansi_script_widths() -> String {
    const PIECES: &[&str] = &["界", "e\u{301}", "🦀", "한", "→", "é", "abc", "❤\u{fe0f}"];
    let mut out = String::new();
    for row in 0..usize::from(ROWS) {
        for turn in 0..5 {
            for (slot, piece) in PIECES.iter().enumerate() {
                let color = (row * 31 + turn * 7 + slot * 13) % 256;
                let _ = write!(out, "\x1b[38;5;{color}m{piece}");
            }
        }
        out.push_str("\x1b[0m");
        if row + 1 < usize::from(ROWS) {
            out.push_str("\r\n");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed_script(script: &str) -> VtEmulator {
        let mut emulator = VtEmulator::new(TermSize::new(COLS, ROWS), ScrollbackConfig::default());
        feed(&mut emulator, script);
        emulator
    }

    #[test]
    fn scene_names_are_unique() {
        let mut names = SCENES.iter().map(|(name, _)| *name).collect::<Vec<_>>();
        let listed = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), listed);
    }

    #[test]
    fn script_fits_the_demo_grid() {
        let emulator = feed_script(&ansi_script_256());
        let view = emulator.view();
        assert_eq!(view.size, TermSize::new(COLS, ROWS));
        assert_eq!(view.rows().count(), usize::from(ROWS));
        // The cube leaves visible colour behind instead of an empty screen.
        assert!(
            view.cells
                .iter()
                .any(|cell| cell.bg != cacharrito_core::Color::Default)
        );
    }

    #[test]
    fn attrs_script_colours_every_cell() {
        let emulator = feed_script(&ansi_script_attrs());
        let view = emulator.view();
        assert!(
            view.cells
                .iter()
                .all(|cell| cell.fg != cacharrito_core::Color::Default)
        );
    }

    #[test]
    fn widths_script_leaves_wide_and_combining_cells() {
        let emulator = feed_script(&ansi_script_widths());
        let view = emulator.view();
        assert!(view.cells.iter().any(|cell| cell.width == 0));
        assert!(view.cells.iter().any(|cell| cell.extras_len > 0));
    }

    #[test]
    fn scrollback_script_fills_the_history_and_the_viewport() {
        let emulator = feed_script(&ansi_script_scrollback());
        let view = emulator.view();
        assert_eq!(view.size, TermSize::new(COLS, ROWS));
        assert!(view.cells.iter().any(|cell| cell.ch != ' '));
    }
}
