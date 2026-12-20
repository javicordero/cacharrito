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
        Message::MenuRenameTab => "Rename Tab",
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
        Message::SettingsTerminal => "Terminal",
        Message::SettingsNotifications => "Notifications",
        Message::SettingsUpdates => "Updates",
        Message::SettingsConfigFile => "Configuration file",
        Message::SettingsTheme => "Theme",
        Message::SettingsFontSize => "Font size",
        Message::SettingsShell => "Default shell",
        Message::SettingsShellHint => {
            "Applies to new tabs and panes; panes already open keep their shell. Empty keeps the current value: remove the line by hand to use the platform default."
        }
        Message::SettingsWorkingDirectory => "New tabs start in",
        Message::SettingsNotifyEnabled => "Mark finished tabs",
        Message::SettingsNotifyAfter => "After a command runs at least",
        Message::SettingsNotifySystem => "System notifications",
        Message::SettingsNotifySystemHint => {
            "Not yet: only the in-app tab mark works today. This switch is saved but has no effect yet."
        }
        Message::SettingsUpdatesCheck => "Check now",
        Message::SettingsUpdatesAuto => "Check automatically",
        Message::SettingsUpdatesSource => {
            "This build has no update channel: it is a source build, so update with 'git pull' and rebuild. When a packaged release exists, update notices will appear here and in the tab bar."
        }
        Message::UpdatePill => "Update",
        Message::UpdatePending => "Pending",
        Message::SettingsOpenConfig => "Open with the system editor",
        Message::SettingsRestartHint => {
            "Theme, font, language and these switches apply at once. The shell applies to new tabs. Decorations and startup mode still need a restart."
        }
        Message::SettingsReadOnly => {
            "The file uses a newer schema version and loads read-only; settings cannot be saved."
        }
        Message::SettingsOn => "On",
        Message::SettingsOff => "Off",
        Message::SettingsSeconds => "seconds",
        Message::SettingsNoFile => "No configuration file yet: changing any setting creates it.",
        Message::TabFinished => "finished",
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
        // search
        Message::SearchPlaceholder => "Search scrollback",
        Message::SearchNoResults => "No results",
        Message::SearchNext => "Next match",
        Message::SearchPrevious => "Previous match",
        Message::SearchClose => "Close search",
    }
}
