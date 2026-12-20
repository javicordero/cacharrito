//! Translation from Rune's logical key events to Cacharrito's input contract.
//!
//! The terminal encoder in `cacharrito-core` decides the actual bytes (legacy xterm, Kitty
//! keyboard protocol, application cursor keys); this module only maps the platform-neutral
//! key and modifier names. It also resolves configured chords to actions before the key
//! is encoded, so a bound chord never reaches the PTY.

use std::collections::BTreeMap;

use cacharrito_config::keybind::{
    self, Action, Chord, Key as ChordKey, Modifiers as ChordModifiers,
};
use cacharrito_core::{KeyCode, KeyInput, KeyKind, Modifiers};
use rune::{Key, KeyEvent};

/// One Rune key event as Cacharrito input, or `None` when the terminal has no use for it.
pub fn key_input(event: &KeyEvent) -> Option<KeyInput> {
    let modifiers = Modifiers {
        ctrl: event.mods.ctrl,
        alt: event.mods.alt,
        shift: event.mods.shift,
        logo: event.mods.logo,
    };

    let (code, text) = match &event.key {
        Key::Text(value) if !value.is_empty() => {
            let first = value.chars().next()?;
            (KeyCode::Char(first), Some(value.clone()))
        }
        Key::Command(c) => (KeyCode::Char(*c), None),
        Key::Enter => (KeyCode::Enter, None),
        Key::Tab => (KeyCode::Tab, None),
        Key::Backspace => (KeyCode::Backspace, None),
        Key::Escape => (KeyCode::Escape, None),
        Key::Delete => (KeyCode::Delete, None),
        Key::Insert => (KeyCode::Insert, None),
        Key::Up => (KeyCode::Up, None),
        Key::Down => (KeyCode::Down, None),
        Key::Left => (KeyCode::Left, None),
        Key::Right => (KeyCode::Right, None),
        Key::Home => (KeyCode::Home, None),
        Key::End => (KeyCode::End, None),
        Key::PageUp => (KeyCode::PageUp, None),
        Key::PageDown => (KeyCode::PageDown, None),
        Key::Function(number) => (KeyCode::Function(*number), None),
        // Modifier-only keys, media keys and browser keys are not terminal input.
        _ => return None,
    };

    Some(KeyInput {
        code,
        modifiers,
        kind: KeyKind::Press,
        text,
    })
}

/// The configured chord for one Rune key event, if it names a key chords can use.
pub fn chord(event: &KeyEvent) -> Option<Chord> {
    let key = match &event.key {
        Key::Text(value) => {
            let first = value.chars().next()?;
            ChordKey::Char(first.to_ascii_lowercase())
        }
        Key::Command(c) => ChordKey::Char(c.to_ascii_lowercase()),
        Key::Enter => ChordKey::Enter,
        Key::Escape => ChordKey::Escape,
        Key::Tab => ChordKey::Tab,
        Key::Backspace => ChordKey::Backspace,
        Key::Delete => ChordKey::Delete,
        Key::Insert => ChordKey::Insert,
        Key::Home => ChordKey::Home,
        Key::End => ChordKey::End,
        Key::PageUp => ChordKey::PageUp,
        Key::PageDown => ChordKey::PageDown,
        Key::Up => ChordKey::ArrowUp,
        Key::Down => ChordKey::ArrowDown,
        Key::Left => ChordKey::ArrowLeft,
        Key::Right => ChordKey::ArrowRight,
        Key::Function(number) => ChordKey::Function(*number),
        _ => return None,
    };
    Some(Chord {
        modifiers: ChordModifiers {
            ctrl: event.mods.ctrl,
            alt: event.mods.alt,
            shift: event.mods.shift,
            super_key: event.mods.logo,
        },
        key,
    })
}

/// The action bound to `event`, if any.
///
/// Shifted punctuation reports the shifted character (`Ctrl+Plus` is `Ctrl+Shift+=` on a
/// US layout), so when no exact chord matches a shifted non-letter, the unshifted spelling
/// is tried too. Letters keep shift significant (`Ctrl+T` is not `Ctrl+Shift+T`).
pub fn action(bindings: &BTreeMap<Chord, Action>, event: &KeyEvent) -> Option<Action> {
    let chord = chord(event)?;
    if let Some(action) = bindings.get(&chord) {
        return Some(*action);
    }
    if chord.modifiers.shift
        && !matches!(chord.key, ChordKey::Char(character) if character.is_ascii_alphabetic())
    {
        let mut unshifted = chord;
        unshifted.modifiers.shift = false;
        return bindings.get(&unshifted).copied();
    }
    None
}

/// Bindings this UI can act on.
///
/// The command palette has no UI yet, so its default chords stay with the
/// terminal instead of being swallowed by a no-op.
pub fn is_supported(action: Action) -> bool {
    matches!(
        action,
        Action::Copy
            | Action::Paste
            | Action::Search
            | Action::SplitRight
            | Action::SplitDown
            | Action::ClosePane
            | Action::FocusNextPane
            | Action::FocusPreviousPane
            | Action::NewTab
            | Action::CloseTab
            | Action::NextTab
            | Action::PreviousTab
            | Action::ReloadConfig
            | Action::OpenSettings
            | Action::ToggleFullscreen
            | Action::IncreaseFontSize
            | Action::DecreaseFontSize
            | Action::ResetFontSize
            | Action::Quit
    )
}

/// Parse the configured chord → action map, keeping only the actions this UI implements.
///
/// Invalid entries are reported on stderr and never discard the rest of the map.
pub fn bindings(configured: &BTreeMap<String, String>) -> BTreeMap<Chord, Action> {
    let parsed = keybind::parse_bindings(configured);
    for diagnostic in parsed.diagnostics.entries {
        eprintln!("cacharrito: keybinding: {}", diagnostic.message);
    }
    let mut kept = BTreeMap::new();
    let mut unsupported = Vec::new();
    for (chord, action) in parsed.bindings {
        if is_supported(action) {
            kept.insert(chord, action);
        } else {
            unsupported.push(action.id());
        }
    }
    if !unsupported.is_empty() {
        unsupported.sort_unstable();
        unsupported.dedup();
        eprintln!(
            "cacharrito: actions without a UI yet (their chords stay with the terminal): {}",
            unsupported.join(", ")
        );
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Key, KeyEvent, Mods};

    fn event(key: Key, mods: Mods) -> KeyEvent {
        KeyEvent { key, mods }
    }

    #[test]
    fn text_keeps_the_commit_and_modifiers() {
        let input = key_input(&event(
            Key::Text(String::from("ñ")),
            Mods {
                ctrl: true,
                ..Mods::NONE
            },
        ))
        .unwrap();
        assert_eq!(input.code, KeyCode::Char('ñ'));
        assert_eq!(input.text.as_deref(), Some("ñ"));
        assert!(input.modifiers.ctrl);
        assert_eq!(input.kind, KeyKind::Press);
    }

    #[test]
    fn named_keys_map_to_terminal_codes() {
        assert_eq!(
            key_input(&event(Key::Enter, Mods::NONE)).unwrap().code,
            KeyCode::Enter
        );
        assert_eq!(
            key_input(&event(Key::Up, Mods::SHIFT)).unwrap().code,
            KeyCode::Up
        );
        assert_eq!(
            key_input(&event(Key::Function(5), Mods::NONE))
                .unwrap()
                .code,
            KeyCode::Function(5)
        );
        assert!(key_input(&event(Key::Text(String::new()), Mods::NONE)).is_none());
        assert!(key_input(&event(Key::CapsLock, Mods::NONE)).is_none());
    }

    #[test]
    fn chords_lowercase_text_and_keep_modifiers() {
        let typed = chord(&event(
            Key::Text(String::from("T")),
            Mods {
                ctrl: true,
                shift: true,
                ..Mods::NONE
            },
        ))
        .unwrap();
        assert_eq!(typed.key, ChordKey::Char('t'));
        assert!(typed.modifiers.ctrl && typed.modifiers.shift);

        let function = chord(&event(Key::Function(11), Mods::NONE)).unwrap();
        assert_eq!(function.key, ChordKey::Function(11));
        assert!(chord(&event(Key::CapsLock, Mods::NONE)).is_none());
    }

    #[test]
    fn default_bindings_resolve_and_unsupported_ones_are_dropped() {
        let mut defaults = cacharrito_config::keybind::default_bindings();
        defaults.insert("ctrl+shift+enter".into(), "split-right".into());
        let bindings = bindings(&defaults);
        assert_eq!(
            bindings.get(&"ctrl+shift+q".parse().unwrap()),
            Some(&Action::Quit)
        );
        for (chord, action) in [
            ("ctrl+shift+t", Action::NewTab),
            ("ctrl+shift+w", Action::CloseTab),
            ("ctrl+shift+f", Action::Search),
            ("ctrl+shift+enter", Action::SplitRight),
            ("ctrl+comma", Action::OpenSettings),
            ("ctrl+shift+backspace", Action::ClosePane),
            ("f6", Action::FocusNextPane),
            ("shift+f6", Action::FocusPreviousPane),
            ("ctrl+tab", Action::NextTab),
            ("ctrl+shift+tab", Action::PreviousTab),
            ("ctrl+pagedown", Action::NextTab),
            ("ctrl+pageup", Action::PreviousTab),
        ] {
            assert_eq!(bindings.get(&chord.parse().unwrap()), Some(&action));
        }
        assert!(
            bindings.values().all(|action| is_supported(*action)),
            "unsupported defaults must not be captured"
        );
        // split-right was inserted as a user binding above; with its
        // UI now supported it must be captured.
        assert_eq!(
            bindings.get(&"ctrl+shift+enter".parse().unwrap()),
            Some(&Action::SplitRight)
        );
    }

    #[test]
    fn shifted_punctuation_falls_back_to_the_character_binding() {
        let mut bindings = BTreeMap::new();
        bindings.insert("ctrl+plus".parse().unwrap(), Action::IncreaseFontSize);
        bindings.insert("ctrl+t".parse().unwrap(), Action::NewTab);
        // US layout: Ctrl+Plus arrives as the shifted '=' key, text '+'.
        let plus = event(
            Key::Text(String::from("+")),
            Mods {
                ctrl: true,
                shift: true,
                ..Mods::NONE
            },
        );
        assert_eq!(action(&bindings, &plus), Some(Action::IncreaseFontSize));
        // Shift stays significant for letters.
        let shifted_t = event(
            Key::Text(String::from("T")),
            Mods {
                ctrl: true,
                shift: true,
                ..Mods::NONE
            },
        );
        assert_eq!(action(&bindings, &shifted_t), None);
    }
}
