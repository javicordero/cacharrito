//! User-interface messages (i18n) for the Cacharrito chrome.
//!
//! English is the source language and the fallback; Spanish ships from day one. The catalogs
//! live in [`en`] and [`es`] as exhaustive matches over [`Message`], so a missing translation
//! is a compile error instead of a silent runtime fallback. Locale detection stays in
//! `cacharrito-config` ([`cacharrito_config::Language`]); this module only maps the resolved language
//! to a catalog.
//!
//! Terminal *output* is never translated: only Cacharrito's own chrome (menus, settings, empty
//! states) goes through this facade.

mod en;
mod es;

use cacharrito_config::Language;

/// A user-visible string in Cacharrito's own interface.
///
/// Variants are grouped by area; [`Message::key`] returns the stable `area.key` identifier
/// used by catalogs and tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Message {
    // ui
    AppTitle,
    About,
    Quit,
    // menu
    MenuFile,
    MenuEdit,
    MenuView,
    MenuTerminal,
    MenuHelp,
    MenuNewTab,
    MenuNewWindow,
    MenuSplitRight,
    MenuSplitDown,
    MenuCloseTab,
    MenuClosePane,
    MenuCopy,
    MenuPaste,
    MenuSelectAll,
    MenuFind,
    MenuZoomIn,
    MenuZoomOut,
    MenuZoomReset,
    MenuSettings,
    MenuReloadConfig,
    MenuRenameTab,
    // settings
    SettingsTitle,
    SettingsAppearance,
    SettingsLanguage,
    SettingsLanguageAuto,
    SettingsLanguageEn,
    SettingsLanguageEs,
    SettingsKeybindings,
    SettingsAdvanced,
    SettingsClose,
    SettingsCancel,
    SettingsApply,
    SettingsTerminal,
    SettingsNotifications,
    SettingsUpdates,
    SettingsConfigFile,
    SettingsTheme,
    SettingsFontSize,
    SettingsShell,
    SettingsShellHint,
    SettingsWorkingDirectory,
    SettingsNotifyEnabled,
    SettingsNotifyAfter,
    SettingsNotifySystem,
    SettingsNotifySystemHint,
    SettingsUpdatesCheck,
    SettingsUpdatesAuto,
    SettingsUpdatesSource,
    UpdatePill,
    UpdatePending,
    SettingsOpenConfig,
    SettingsRestartHint,
    SettingsReadOnly,
    SettingsOn,
    SettingsOff,
    SettingsSeconds,
    SettingsNoFile,
    TabFinished,
    // terminal
    TerminalEmptyTitle,
    TerminalEmptyHint,
    TerminalStarting,
    TerminalExited,
    TerminalExitedHint,
    TerminalNoSession,
    // tabs
    TabBar,
    TabNew,
    TabClose,
    TabUntitled,
    // search
    SearchPlaceholder,
    SearchNoResults,
    SearchNext,
    SearchPrevious,
    SearchClose,
}

impl Message {
    /// Every message, in catalog order. Keep in sync with the enum variants.
    pub const ALL: &'static [Self] = &[
        Self::AppTitle,
        Self::About,
        Self::Quit,
        Self::MenuFile,
        Self::MenuEdit,
        Self::MenuView,
        Self::MenuTerminal,
        Self::MenuHelp,
        Self::MenuNewTab,
        Self::MenuNewWindow,
        Self::MenuSplitRight,
        Self::MenuSplitDown,
        Self::MenuCloseTab,
        Self::MenuClosePane,
        Self::MenuCopy,
        Self::MenuPaste,
        Self::MenuSelectAll,
        Self::MenuFind,
        Self::MenuZoomIn,
        Self::MenuZoomOut,
        Self::MenuZoomReset,
        Self::MenuSettings,
        Self::MenuReloadConfig,
        Self::MenuRenameTab,
        Self::SettingsTitle,
        Self::SettingsAppearance,
        Self::SettingsLanguage,
        Self::SettingsLanguageAuto,
        Self::SettingsLanguageEn,
        Self::SettingsLanguageEs,
        Self::SettingsKeybindings,
        Self::SettingsAdvanced,
        Self::SettingsClose,
        Self::SettingsCancel,
        Self::SettingsApply,
        Self::SettingsTerminal,
        Self::SettingsNotifications,
        Self::SettingsUpdates,
        Self::SettingsConfigFile,
        Self::SettingsTheme,
        Self::SettingsFontSize,
        Self::SettingsShell,
        Self::SettingsShellHint,
        Self::SettingsWorkingDirectory,
        Self::SettingsNotifyEnabled,
        Self::SettingsNotifyAfter,
        Self::SettingsNotifySystem,
        Self::SettingsNotifySystemHint,
        Self::SettingsUpdatesCheck,
        Self::SettingsUpdatesAuto,
        Self::SettingsUpdatesSource,
        Self::UpdatePill,
        Self::UpdatePending,
        Self::SettingsOpenConfig,
        Self::SettingsRestartHint,
        Self::SettingsReadOnly,
        Self::SettingsOn,
        Self::SettingsOff,
        Self::SettingsSeconds,
        Self::SettingsNoFile,
        Self::TabFinished,
        Self::TerminalEmptyTitle,
        Self::TerminalEmptyHint,
        Self::TerminalStarting,
        Self::TerminalExited,
        Self::TerminalExitedHint,
        Self::TerminalNoSession,
        Self::TabBar,
        Self::TabNew,
        Self::TabClose,
        Self::TabUntitled,
        Self::SearchPlaceholder,
        Self::SearchNoResults,
        Self::SearchNext,
        Self::SearchPrevious,
        Self::SearchClose,
    ];

    /// Stable catalog key (`area.key`), independent of the language.
    pub fn key(self) -> &'static str {
        match self {
            Self::AppTitle => "ui.app-title",
            Self::About => "ui.about",
            Self::Quit => "ui.quit",
            Self::MenuFile => "menu.file",
            Self::MenuEdit => "menu.edit",
            Self::MenuView => "menu.view",
            Self::MenuTerminal => "menu.terminal",
            Self::MenuHelp => "menu.help",
            Self::MenuNewTab => "menu.new-tab",
            Self::MenuNewWindow => "menu.new-window",
            Self::MenuSplitRight => "menu.split-right",
            Self::MenuSplitDown => "menu.split-down",
            Self::MenuCloseTab => "menu.close-tab",
            Self::MenuClosePane => "menu.close-pane",
            Self::MenuCopy => "menu.copy",
            Self::MenuPaste => "menu.paste",
            Self::MenuSelectAll => "menu.select-all",
            Self::MenuFind => "menu.find",
            Self::MenuZoomIn => "menu.zoom-in",
            Self::MenuZoomOut => "menu.zoom-out",
            Self::MenuZoomReset => "menu.zoom-reset",
            Self::MenuSettings => "menu.settings",
            Self::MenuReloadConfig => "menu.reload-config",
            Self::MenuRenameTab => "menu.rename-tab",
            Self::SettingsTitle => "settings.title",
            Self::SettingsAppearance => "settings.appearance",
            Self::SettingsLanguage => "settings.language",
            Self::SettingsLanguageAuto => "settings.language-auto",
            Self::SettingsLanguageEn => "settings.language-en",
            Self::SettingsLanguageEs => "settings.language-es",
            Self::SettingsKeybindings => "settings.keybindings",
            Self::SettingsAdvanced => "settings.advanced",
            Self::SettingsClose => "settings.close",
            Self::SettingsCancel => "settings.cancel",
            Self::SettingsApply => "settings.apply",
            Self::SettingsTerminal => "settings.terminal",
            Self::SettingsNotifications => "settings.notifications",
            Self::SettingsUpdates => "settings.updates",
            Self::SettingsConfigFile => "settings.config-file",
            Self::SettingsTheme => "settings.theme",
            Self::SettingsFontSize => "settings.font-size",
            Self::SettingsShell => "settings.shell",
            Self::SettingsShellHint => "settings.shell-hint",
            Self::SettingsWorkingDirectory => "settings.working-directory",
            Self::SettingsNotifyEnabled => "settings.notify-enabled",
            Self::SettingsNotifyAfter => "settings.notify-after",
            Self::SettingsNotifySystem => "settings.notify-system",
            Self::SettingsNotifySystemHint => "settings.notify-system-hint",
            Self::SettingsUpdatesCheck => "settings.updates-check",
            Self::SettingsUpdatesAuto => "settings.updates-auto",
            Self::SettingsUpdatesSource => "settings.updates-source",
            Self::UpdatePill => "update.pill",
            Self::UpdatePending => "update.pending",
            Self::SettingsOpenConfig => "settings.open-config",
            Self::SettingsRestartHint => "settings.restart-hint",
            Self::SettingsReadOnly => "settings.read-only",
            Self::SettingsOn => "settings.on",
            Self::SettingsOff => "settings.off",
            Self::SettingsSeconds => "settings.seconds",
            Self::SettingsNoFile => "settings.no-file",
            Self::TabFinished => "tab.finished",
            Self::TerminalEmptyTitle => "terminal.empty-title",
            Self::TerminalEmptyHint => "terminal.empty-hint",
            Self::TerminalStarting => "terminal.starting",
            Self::TerminalExited => "terminal.exited",
            Self::TerminalExitedHint => "terminal.exited-hint",
            Self::TerminalNoSession => "terminal.no-session",
            Self::TabBar => "tab.bar",
            Self::TabNew => "tab.new",
            Self::TabClose => "tab.close",
            Self::TabUntitled => "tab.untitled",
            Self::SearchPlaceholder => "search.placeholder",
            Self::SearchNoResults => "search.no-results",
            Self::SearchNext => "search.next",
            Self::SearchPrevious => "search.previous",
            Self::SearchClose => "search.close",
        }
    }
}

/// Translations for one resolved interface language.
///
/// `Auto` is resolved once when the facade is built, so lookups never read the environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Messages {
    language: Language,
}

impl Messages {
    /// Build the facade for `language`; [`Language::Auto`] resolves from the locale environment.
    pub fn new(language: Language) -> Self {
        Self {
            language: language.resolve(),
        }
    }

    /// Language used for lookups (`Auto` is already resolved to `En` or `Es`).
    pub fn language(self) -> Language {
        self.language
    }

    /// Translate one message.
    pub fn get(self, message: Message) -> &'static str {
        match self.language {
            Language::Es => es::lookup(message),
            // `new` never stores `Auto`; English is the safe fallback if that changes.
            Language::Auto | Language::En => en::lookup(message),
        }
    }
}

impl Default for Messages {
    fn default() -> Self {
        Self::new(Language::default())
    }
}
