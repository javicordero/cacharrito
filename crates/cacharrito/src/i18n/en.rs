//! English catalog: source language and fallback.

use super::Message;

/// Translate one message. Exhaustive on purpose: a new [`Message`] must be translated here.
pub(super) fn lookup(message: Message) -> &'static str {
    match message {
        // ui
        Message::AppTitle => "Cacharrito",
        Message::About => "About Cacharrito",
        Message::Quit => "Quit",
        // menu
        Message::MenuFile => "File",
        Message::MenuEdit => "Edit",
        Message::MenuView => "View",
        Message::MenuTerminal => "Terminal",
        Message::MenuHelp => "Help",
        Message::MenuNewTab => "New Tab",
        Message::MenuNewWindow => "New Window",
        Message::MenuSplitRight => "Split Right",
        Message::MenuSplitDown => "Split Down",
        Message::MenuCloseTab => "Close Tab",
        Message::MenuClosePane => "Close Pane",
        Message::MenuCopy => "Copy",
        Message::MenuPaste => "Paste",
        Message::MenuSelectAll => "Select All",
        Message::MenuFind => "Find",
        Message::MenuZoomIn => "Zoom In",
        Message::MenuZoomOut => "Zoom Out",
        Message::MenuZoomReset => "Reset Zoom",
        Message::MenuSettings => "Settings",
        Message::MenuReloadConfig => "Reload Configuration",
        // settings
        Message::SettingsTitle => "Settings",
        Message::SettingsAppearance => "Appearance",
        Message::SettingsLanguage => "Language",
        Message::SettingsLanguageAuto => "Automatic",
        Message::SettingsLanguageEn => "English",
        Message::SettingsLanguageEs => "Spanish",
        Message::SettingsKeybindings => "Keybindings",
        Message::SettingsAdvanced => "Advanced",
        Message::SettingsClose => "Close",
        Message::SettingsCancel => "Cancel",
        Message::SettingsApply => "Apply",
        // terminal
        Message::TerminalEmptyTitle => "No active terminal",
        Message::TerminalEmptyHint => "Open a new tab to start a session.",
        Message::TerminalStarting => "Starting shell…",
        Message::TerminalExited => "The shell exited.",
        Message::TerminalExitedHint => "Press Enter to restart it or close this pane.",
        Message::TerminalNoSession => "No session attached",
        // tabs
        Message::TabBar => "Tabs",
        Message::TabNew => "New tab",
        Message::TabClose => "Close tab",
        Message::TabUntitled => "Terminal",
    }
}
