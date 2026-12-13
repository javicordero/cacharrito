//! Integration tests for the i18n facade.
//!
//! `cacharrito` is a binary-only crate for now and `main.rs` does not declare the i18n module yet
//! (it is wired in a later round), so this test includes the module source with `#[path]`
//! instead of importing `cacharrito::i18n`.

#[path = "../src/i18n/mod.rs"]
mod i18n;

use cacharrito_config::Language;
use i18n::{Message, Messages};

#[test]
fn explicit_languages_are_kept() {
    assert_eq!(Messages::new(Language::En).language(), Language::En);
    assert_eq!(Messages::new(Language::Es).language(), Language::Es);
}

#[test]
fn auto_resolves_to_a_shipped_catalog() {
    assert!(matches!(
        Messages::new(Language::Auto).language(),
        Language::En | Language::Es
    ));
}

#[test]
fn catalogs_share_every_key_and_have_no_empty_strings() {
    let en = Messages::new(Language::En);
    let es = Messages::new(Language::Es);
    for &message in Message::ALL {
        let english = en.get(message);
        let spanish = es.get(message);
        assert!(
            !english.trim().is_empty(),
            "empty en translation for {}",
            message.key()
        );
        assert!(
            !spanish.trim().is_empty(),
            "empty es translation for {}",
            message.key()
        );
    }
}

#[test]
fn catalog_keys_are_unique() {
    let mut keys: Vec<&str> = Message::ALL.iter().copied().map(Message::key).collect();
    let total = keys.len();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), total, "duplicate catalog key");
}

#[test]
fn spanish_catalog_is_actually_translated() {
    let en = Messages::new(Language::En);
    let es = Messages::new(Language::Es);
    for message in [
        Message::Quit,
        Message::MenuFile,
        Message::SettingsTitle,
        Message::TerminalEmptyTitle,
    ] {
        assert_ne!(
            en.get(message),
            es.get(message),
            "{} was not translated",
            message.key()
        );
    }
}

#[test]
fn app_title_is_the_product_name_in_every_language() {
    for language in [Language::En, Language::Es] {
        assert_eq!(Messages::new(language).get(Message::AppTitle), "Cacharrito");
    }
}
