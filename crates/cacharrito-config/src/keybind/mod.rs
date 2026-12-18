//! Keyboard chords and action ids.
//!
//! The configuration stores `"chord" = "action"`; this module parses chords
//! (`ctrl+shift+t`, modifiers in `ctrl, alt, shift, super` order) and validates action ids
//! without depending on Rune's keyboard types.

use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

use crate::diagnostics::{Diagnostic, DiagnosticKind, Diagnostics};

/// Modifier keys of one chord.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

impl fmt::Display for Modifiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (set, name) in [
            (self.ctrl, "ctrl"),
            (self.alt, "alt"),
            (self.shift, "shift"),
            (self.super_key, "super"),
        ] {
            if set {
                write!(f, "{name}+")?;
            }
        }
        Ok(())
    }
}

/// The non-modifier key of one chord.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Char(char),
    Enter,
    Escape,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Function(u8),
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Char(character) => write!(f, "{character}"),
            Self::Enter => f.write_str("enter"),
            Self::Escape => f.write_str("escape"),
            Self::Tab => f.write_str("tab"),
            Self::Backspace => f.write_str("backspace"),
            Self::Delete => f.write_str("delete"),
            Self::Insert => f.write_str("insert"),
            Self::Home => f.write_str("home"),
            Self::End => f.write_str("end"),
            Self::PageUp => f.write_str("pageup"),
            Self::PageDown => f.write_str("pagedown"),
            Self::ArrowUp => f.write_str("up"),
            Self::ArrowDown => f.write_str("down"),
            Self::ArrowLeft => f.write_str("left"),
            Self::ArrowRight => f.write_str("right"),
            Self::Function(number) => write!(f, "f{number}"),
        }
    }
}

/// One parsed key combination.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Chord {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl fmt::Display for Chord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.modifiers, self.key)
    }
}

/// Why a chord string is not valid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordError {
    pub message: String,
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ChordError {}

impl FromStr for Chord {
    type Err = ChordError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if value.trim().is_empty() {
            return Err(ChordError {
                message: String::from("empty chord"),
            });
        }
        let mut modifiers = Modifiers::default();
        let mut parts: Vec<&str> = value.split('+').map(str::trim).collect();
        if parts.iter().any(|part| part.is_empty()) {
            return Err(ChordError {
                message: String::from(
                    "empty chord segment: `+` must separate two parts (write `plus` for the + key)",
                ),
            });
        }
        let Some(key_part) = parts.pop() else {
            return Err(ChordError {
                message: String::from("empty chord"),
            });
        };
        for part in parts {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.ctrl = true,
                "alt" | "option" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                "super" | "meta" | "cmd" | "win" => modifiers.super_key = true,
                other => {
                    return Err(ChordError {
                        message: format!("unknown modifier `{other}`"),
                    });
                }
            }
        }
        Ok(Self {
            modifiers,
            key: parse_key(key_part)?,
        })
    }
}

fn parse_key(part: &str) -> Result<Key, ChordError> {
    let lower = part.to_ascii_lowercase();
    let key = match lower.as_str() {
        "enter" | "return" => Key::Enter,
        "escape" | "esc" => Key::Escape,
        "tab" => Key::Tab,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "insert" | "ins" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "page-up" => Key::PageUp,
        "pagedown" | "page-down" => Key::PageDown,
        "up" | "arrowup" => Key::ArrowUp,
        "down" | "arrowdown" => Key::ArrowDown,
        "left" | "arrowleft" => Key::ArrowLeft,
        "right" | "arrowright" => Key::ArrowRight,
        "space" => Key::Char(' '),
        "comma" => Key::Char(','),
        "period" | "dot" => Key::Char('.'),
        "slash" => Key::Char('/'),
        "minus" => Key::Char('-'),
        "equals" => Key::Char('='),
        "plus" => Key::Char('+'),
        "semicolon" => Key::Char(';'),
        "quote" => Key::Char('\''),
        "backtick" => Key::Char('`'),
        _ => {
            if let Some(number) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                if (1..=24).contains(&number) {
                    Key::Function(number)
                } else {
                    return Err(unknown_key(part));
                }
            } else {
                let mut chars = part.chars();
                match (chars.next(), chars.next()) {
                    (Some(character), None) => Key::Char(character.to_ascii_lowercase()),
                    _ => return Err(unknown_key(part)),
                }
            }
        }
    };
    Ok(key)
}

fn unknown_key(part: &str) -> ChordError {
    ChordError {
        message: format!("unknown key `{part}`"),
    }
}

/// An action a chord can trigger. Action ids are stable and never translated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Copy,
    Paste,
    NewTab,
    CloseTab,
    NextTab,
    PreviousTab,
    SplitRight,
    SplitDown,
    ClosePane,
    FocusNextPane,
    FocusPreviousPane,
    Search,
    CommandPalette,
    ReloadConfig,
    ToggleFullscreen,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    OpenSettings,
    Quit,
}

impl Action {
    pub const ALL: [Action; 20] = [
        Action::Copy,
        Action::Paste,
        Action::NewTab,
        Action::CloseTab,
        Action::NextTab,
        Action::PreviousTab,
        Action::SplitRight,
        Action::SplitDown,
        Action::ClosePane,
        Action::FocusNextPane,
        Action::FocusPreviousPane,
        Action::Search,
        Action::CommandPalette,
        Action::ReloadConfig,
        Action::ToggleFullscreen,
        Action::IncreaseFontSize,
        Action::DecreaseFontSize,
        Action::ResetFontSize,
        Action::OpenSettings,
        Action::Quit,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Paste => "paste",
            Self::NewTab => "new-tab",
            Self::CloseTab => "close-tab",
            Self::NextTab => "next-tab",
            Self::PreviousTab => "previous-tab",
            Self::SplitRight => "split-right",
            Self::SplitDown => "split-down",
            Self::ClosePane => "close-pane",
            Self::FocusNextPane => "focus-next-pane",
            Self::FocusPreviousPane => "focus-previous-pane",
            Self::Search => "search",
            Self::CommandPalette => "command-palette",
            Self::ReloadConfig => "reload-config",
            Self::ToggleFullscreen => "toggle-fullscreen",
            Self::IncreaseFontSize => "increase-font-size",
            Self::DecreaseFontSize => "decrease-font-size",
            Self::ResetFontSize => "reset-font-size",
            Self::OpenSettings => "open-settings",
            Self::Quit => "quit",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|action| action.id() == id)
    }
}

/// Built-in bindings, merged over by the user's map.
pub fn default_bindings() -> BTreeMap<String, String> {
    [
        ("ctrl+shift+c", "copy"),
        ("ctrl+shift+v", "paste"),
        ("ctrl+shift+t", "new-tab"),
        ("ctrl+shift+w", "close-tab"),
        ("ctrl+shift+f", "search"),
        ("ctrl+tab", "next-tab"),
        ("ctrl+shift+tab", "previous-tab"),
        ("ctrl+pagedown", "next-tab"),
        ("ctrl+pageup", "previous-tab"),
        ("ctrl+shift+comma", "reload-config"),
        ("ctrl+comma", "open-settings"),
        ("f11", "toggle-fullscreen"),
        ("ctrl+plus", "increase-font-size"),
        ("ctrl+minus", "decrease-font-size"),
        ("ctrl+0", "reset-font-size"),
        ("ctrl+shift+q", "quit"),
        ("ctrl+shift+enter", "split-right"),
        ("ctrl+shift+backspace", "close-pane"),
        ("f6", "focus-next-pane"),
        ("shift+f6", "focus-previous-pane"),
    ]
    .into_iter()
    .map(|(chord, action)| (chord.to_owned(), action.to_owned()))
    .collect()
}

/// The outcome of parsing a chord → action map: every valid binding plus the problems found.
///
/// Invalid entries never discard the rest of the map: a single typo keeps the other bindings.
#[derive(Clone, Debug, Default)]
pub struct ParsedBindings {
    pub bindings: BTreeMap<Chord, Action>,
    pub diagnostics: Diagnostics,
}

/// Parse and validate a chord → action map, collecting every problem.
pub fn parse_bindings(bindings: &BTreeMap<String, String>) -> ParsedBindings {
    let mut parsed = BTreeMap::new();
    let mut diagnostics = Diagnostics::default();
    for (chord_text, action_text) in bindings {
        let chord = match Chord::from_str(chord_text) {
            Ok(chord) => chord,
            Err(error) => {
                diagnostics.push(Diagnostic::error(
                    DiagnosticKind::Semantic,
                    format!("invalid keybinding `{chord_text}`: {error}"),
                ));
                continue;
            }
        };
        let Some(action) = Action::from_id(action_text) else {
            diagnostics.push(Diagnostic::error(
                DiagnosticKind::Semantic,
                format!(
                    "unknown action `{action_text}` for `{chord_text}` (known: {})",
                    Action::ALL.map(Action::id).join(", ")
                ),
            ));
            continue;
        };
        if let Some(previous) = parsed.insert(chord, action) {
            diagnostics.push(Diagnostic::warning(
                DiagnosticKind::Semantic,
                format!(
                    "chord `{chord_text}` is bound more than once (`{}` then `{}`); the last definition wins",
                    previous.id(),
                    action.id()
                ),
            ));
        }
    }
    ParsedBindings {
        bindings: parsed,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_modifiers_in_canonical_order() {
        let chord: Chord = "shift+ctrl+t".parse().unwrap();
        assert!(chord.modifiers.ctrl && chord.modifiers.shift);
        assert_eq!(chord.key, Key::Char('t'));
        assert_eq!(chord.to_string(), "ctrl+shift+t");
    }

    #[test]
    fn parses_named_keys_and_aliases() {
        assert_eq!("comma".parse::<Chord>().unwrap().key, Key::Char(','));
        assert_eq!(
            "ctrl+shift+comma".parse::<Chord>().unwrap().key,
            Key::Char(',')
        );
        assert_eq!("f5".parse::<Chord>().unwrap().key, Key::Function(5));
        assert_eq!("Enter".parse::<Chord>().unwrap().key, Key::Enter);
        assert_eq!("up".parse::<Chord>().unwrap().key, Key::ArrowUp);
    }

    #[test]
    fn rejects_unknown_modifiers_and_keys() {
        assert!("hyper+t".parse::<Chord>().is_err());
        assert!("ctrl+nosuchkey".parse::<Chord>().is_err());
        assert!("".parse::<Chord>().is_err());
    }

    #[test]
    fn rejects_empty_segments_instead_of_dropping_them() {
        // `ctrl++` used to parse as plain `c`; the literal + key is spelled `plus`.
        for text in ["ctrl++", "ctrl+", "+t", "+", "ctrl+ +"] {
            let error = text.parse::<Chord>().unwrap_err();
            assert!(
                error.message.contains("empty chord segment"),
                "{text}: {error}"
            );
        }
        let plus: Chord = "ctrl+plus".parse().unwrap();
        assert_eq!(plus.key, Key::Char('+'));
        assert!(plus.modifiers.ctrl);
    }

    #[test]
    fn every_default_binding_is_valid() {
        let bindings = default_bindings();
        let parsed = parse_bindings(&bindings);
        assert!(
            parsed.diagnostics.is_empty(),
            "{}",
            parsed.diagnostics.render()
        );
        assert_eq!(parsed.bindings.len(), bindings.len());
    }

    #[test]
    fn reports_unknown_actions_and_bad_chords() {
        let mut bindings = BTreeMap::new();
        bindings.insert("ctrl+shift+k".to_owned(), "explode".to_owned());
        bindings.insert("ctrl+wat".to_owned(), "copy".to_owned());
        let parsed = parse_bindings(&bindings);
        assert_eq!(parsed.diagnostics.entries.len(), 2);
        assert!(parsed.diagnostics.has_errors());
        assert!(parsed.bindings.is_empty());
    }

    #[test]
    fn keeps_valid_bindings_when_others_are_invalid() {
        let mut bindings = BTreeMap::new();
        bindings.insert("ctrl+shift+k".to_owned(), "explode".to_owned());
        bindings.insert("ctrl+wat".to_owned(), "copy".to_owned());
        bindings.insert("ctrl+shift+c".to_owned(), "copy".to_owned());
        bindings.insert("ctrl+shift+v".to_owned(), "paste".to_owned());
        let parsed = parse_bindings(&bindings);
        assert_eq!(parsed.diagnostics.entries.len(), 2);
        assert_eq!(parsed.bindings.len(), 2);
        assert_eq!(
            parsed.bindings.get(&"ctrl+shift+c".parse().unwrap()),
            Some(&Action::Copy)
        );
        assert_eq!(
            parsed.bindings.get(&"ctrl+shift+v".parse().unwrap()),
            Some(&Action::Paste)
        );
    }

    #[test]
    fn duplicate_chords_warn_and_the_last_one_wins() {
        let mut bindings = BTreeMap::new();
        // Same chord spelled differently: both parse to ctrl+shift+t.
        bindings.insert("ctrl+shift+t".to_owned(), "new-tab".to_owned());
        bindings.insert("shift+ctrl+t".to_owned(), "command-palette".to_owned());
        let parsed = parse_bindings(&bindings);
        assert_eq!(parsed.bindings.len(), 1);
        assert_eq!(
            parsed.bindings.get(&"ctrl+shift+t".parse().unwrap()),
            Some(&Action::CommandPalette)
        );
        assert_eq!(parsed.diagnostics.entries.len(), 1);
        assert!(!parsed.diagnostics.has_errors());
        assert!(parsed.diagnostics.entries[0].message.contains("new-tab"));
        assert!(
            parsed.diagnostics.entries[0]
                .message
                .contains("command-palette")
        );
    }

    #[test]
    fn action_ids_round_trip() {
        for action in Action::ALL {
            assert_eq!(Action::from_id(action.id()), Some(action));
        }
        assert_eq!(Action::from_id("nope"), None);
    }
}
