//! Application state and the Rune hooks that drive one terminal session.
//!
//! `setup` opens the session/PTY, starts the wake
//! bridge and hot reload; `poll` drains the PTY only when something woke it, pumps config
//! reloads and core events, and reports whether anything visible changed; `on_key`
//! resolves configured chords before encoding keys into the focused pane; `view` paints
//! the visible row buffer.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use cacharrito_config::keybind::{Action, Chord, Key as ChordKey};
use cacharrito_config::schema::{
    FontSection, GeneralSection, NotificationsSection, PartialConfig, UiSection,
};
use cacharrito_config::state;
use cacharrito_config::validate::{validate, validate_themes};
use cacharrito_config::watch::{ReloadEvent, ReloadWatch, WatchSettings};
use cacharrito_config::{
    CacharritoConfig, ConfigLoader, ConfigPaths, Diagnostics, Language, Loaded, TabBar, TermTheme,
    ThemeMode, ThemeRegistry, ThemeSelection, WorkingDirectory,
};
use cacharrito_core::session::{Pane, PaneState, SessionManager};
use cacharrito_core::{
    ClipboardTarget, CoreConfig, CursorView, DetectedLink, FrameDamage, GridPoint, LayoutNode,
    PaneId, PasteInput, PromptMark, SEARCH_MATCH_LIMIT, ScrollCommand, SearchMatch, SearchQuery,
    SelectionCommand, SelectionKind, SelectionSide, SplitAxis, TabId, TermEvent, TermSize, UiInput,
    ViewBuffer, detect_link_at, file_uri_to_path, tab_display_title,
};
use rune::{Cx, El, KeyEvent, Tx, Waker, memo};

use crate::cli::Cli;
use crate::i18n::Messages;

use super::appearance::Appearance;
use super::keys;
use super::menu::{self, Menu, MenuAction, MenuItem};
use super::screen::{OwnedScreen, RenderTarget};
use super::settings::{PanelAction, PanelFocus, PanelRow, PanelSection, SettingsUi};
use super::tabs;
use super::terminal::{self, Metrics, RuneTerminalSurface, TerminalSurface};
use super::wake;

/// Half period of the block-cursor blink, in seconds.
const CURSOR_BLINK_SECONDS: f64 = 0.53;

/// Height of the scrollback-search bar, including its top separator.
const SEARCH_BAR_HEIGHT: f32 = 36.0;

/// Thickness of the divider between split panes.
const DIVIDER_THICKNESS: f32 = 4.0;

/// Height of the fallback update strip when `tab-bar = "never"`, including its bottom border.
const UPDATE_BAR_HEIGHT: f32 = 28.0;

/// Lifecycle of the terminal shown by the window.
#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    NoSession,
    Running,
    Failed(String),
}

/// Scrollback-search state for the focused pane. Lives only for the
/// session (nothing is persisted). Matches are cached as an Arc shared
/// with the RenderTarget so painting never copies the list; the list is
/// rebuilt only when the query text changes or new output marks it
/// dirty, and never while painting.
#[derive(Default)]
struct SearchState {
    open: bool,
    edit: rune::TextEdit,
    matches: Arc<Vec<SearchMatch>>,
    current: Option<usize>,
    /// New output arrived (or the pane changed) since matches were built.
    dirty: bool,
    /// Query text the cached matches were built for.
    searched_text: String,
}

/// One tab row for the bar, resolved from the session or a deterministic scene.
#[derive(Clone, Debug)]
pub(super) struct TabEntry {
    pub id: TabId,
    pub label: String,
    pub active: bool,
    pub close_visible: bool,
    /// A long command finished in this hidden tab (settings > Notifications).
    pub finished: bool,
}

/// Everything the Rune view and hooks share.
pub struct Cacharrito {
    pub(super) config: CacharritoConfig,
    theme: TermTheme,
    pub(super) appearance: Appearance,
    /// Last `(appearance.revision, resolved, Metrics)` measured. `resolved` is false when
    /// Rune measured a provisional fallback face before its system-mono fonts finished loading;
    /// such a result is re-measured on the next view instead of being reused.
    metrics: Cell<Option<(u64, bool, Metrics)>>,
    pub(super) messages: Messages,
    bindings: BTreeMap<Chord, Action>,
    pub(super) paths: Option<ConfigPaths>,
    watch_sources: Vec<PathBuf>,
    session: Option<SessionManager>,
    /// The one visible viewport; refilled on focus changes.
    target: RenderTarget,
    focused: Option<PaneId>,
    tab: Option<TabId>,
    title: String,
    cwd: Option<PathBuf>,
    /// Last text a pane offered as the X11 primary selection.
    primary_selection: String,
    applied_size: TermSize,
    /// Grid size computed by the last view, applied by the next poll (views only get `&S`).
    requested_size: Cell<TermSize>,
    reduced_motion: Cell<bool>,
    blink_on: bool,
    wheel_remainder: f32,
    status: Status,
    scene: Option<&'static str>,
    bridge: Option<wake::WakeBridge>,
    reload: Option<ReloadWatch>,
    /// Rune's waker, kept so a reload can be restarted from a keybinding.
    waker: Option<Waker>,
    /// Parsed Cacharrito arguments and the resolved startup directory.
    start_cwd: Option<PathBuf>,
    /// Tab the pointer is over, so its close button shows on hover.
    hovered_tab: Option<TabId>,
    /// Last cwd successfully written to the session state, avoiding repeated writes.
    last_saved_cwd: Option<PathBuf>,
    /// Last OSC 133 prompt mark per pane. Drives the busy check for the
    /// update pill: a pane is idle only at a prompt (A) or just after a
    /// command finished (D).
    prompt_marks: BTreeMap<PaneId, PromptMark>,
    /// The update pill was clicked while a command was running: install and
    /// restart as soon as every pane is back at a prompt (or on quit).
    update_pending: bool,
    /// Deterministic tab rows used by headless scenes that have no PTY session.
    scene_tabs: Vec<TabEntry>,
    /// Last resolved (tab, label) pairs, so hidden-tab title/cwd changes trigger a repaint.
    tab_labels: Vec<(TabId, String, bool)>,
    /// Scrollback search over the focused pane (query, cached matches).
    search: SearchState,
    /// Render targets of non-focused panes, kept while their tab/pane
    /// lives. The focused pane's target is `target`, swapped in and out
    /// of this map by sync_focus, so the search/link code paths that
    /// operate on the focused pane stay unchanged.
    pane_targets: BTreeMap<PaneId, RenderTarget>,
    /// In-window settings panel state (gear button / `open-settings`).
    pub(super) settings: SettingsUi,
    /// Open context menu (right-click or the Menu key), if any.
    pub(super) menu: Option<Menu>,
    /// Last painted window size, used to anchor a keyboard-opened menu.
    viewport: Cell<(f32, f32)>,
    /// The loaded file declared a newer schema version: the panel is read-only.
    pub(super) config_read_only: bool,
    /// When each pane's current command started (OSC 133 `C`), for the
    /// finished-tab mark. Panes without shell integration never appear.
    command_started: BTreeMap<PaneId, Instant>,
    /// Tabs whose long command finished while hidden; cleared on entry.
    finished_tabs: BTreeSet<TabId>,
    /// Tab currently being renamed inline (double-click), if any.
    editing_tab: Option<TabId>,
    /// Editor model for that tab; seeded with the current manual
    /// title, or empty (placeholder shows the automatic name).
    pub(super) rename_edit: rune::TextEdit,
}

/// The startup directory from the CLI, config and persisted state.
///
/// Precedence: explicit `--working-directory` > explicit `home`/`inherit` > last valid
/// persisted cwd (`last`) > current directory/home fallback.
fn resolve_start_dir(config: &CacharritoConfig, paths: &ConfigPaths, cli: &Cli) -> Option<PathBuf> {
    if let Some(dir) = &cli.working_directory
        && dir.is_dir()
    {
        return Some(dir.clone());
    }
    match config.general.working_directory {
        WorkingDirectory::Home => home_dir().filter(|dir| dir.is_dir()),
        WorkingDirectory::Inherit => current_dir(),
        WorkingDirectory::Last => state::load_last_cwd(paths).or_else(fallback_start_dir),
    }
}

fn fallback_start_dir() -> Option<PathBuf> {
    current_dir().or_else(|| home_dir().filter(|dir| dir.is_dir()))
}

fn current_dir() -> Option<PathBuf> {
    std::env::current_dir().ok().filter(|dir| dir.is_dir())
}

fn home_dir() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Show every configuration finding on stderr, warnings included.
fn report_diagnostics(diagnostics: &Diagnostics) {
    if !diagnostics.is_empty() {
        eprintln!("cacharrito: configuration:\n{}", diagnostics.render());
    }
}

/// Build the app state from the user's configuration, falling back to defaults.
pub fn init() -> Cacharrito {
    let loaded = match ConfigPaths::discover() {
        Ok(paths) => {
            let loaded = ConfigLoader::new(paths).load();
            report_diagnostics(&loaded.diagnostics);
            loaded
        }
        Err(error) => {
            eprintln!("cacharrito: cannot discover configuration paths, using defaults: {error}");
            Loaded::default()
        }
    };
    Cacharrito::new_with_cli(loaded, crate::cli::current())
}

impl Cacharrito {
    #[cfg(test)]
    fn new(loaded: Loaded) -> Self {
        Self::new_with_cli(loaded, Cli::default())
    }

    fn new_with_cli(loaded: Loaded, cli: Cli) -> Self {
        let Loaded {
            config,
            paths,
            read_only,
            sources,
            ..
        } = loaded;
        let theme = resolve_theme(&config, &paths);
        let appearance = Appearance::from_config(&config, &theme);
        let messages = Messages::new(config.ui.language);
        let bindings = keys::bindings(&config.keybindings);
        let start_cwd = resolve_start_dir(&config, &paths, &cli);
        Self {
            config,
            theme,
            appearance,
            metrics: Cell::new(None),
            messages,
            bindings,
            paths: Some(paths),
            watch_sources: sources,
            session: None,
            target: RenderTarget::default(),
            focused: None,
            tab: None,
            title: String::from("Cacharrito"),
            cwd: None,
            primary_selection: String::new(),
            applied_size: TermSize::default(),
            requested_size: Cell::new(TermSize::default()),
            reduced_motion: Cell::new(false),
            blink_on: true,
            wheel_remainder: 0.0,
            status: Status::NoSession,
            scene: None,
            bridge: None,
            reload: None,
            waker: None,
            start_cwd,
            hovered_tab: None,
            last_saved_cwd: None,
            prompt_marks: BTreeMap::new(),
            update_pending: false,
            scene_tabs: Vec::new(),
            tab_labels: Vec::new(),
            search: SearchState::default(),
            pane_targets: BTreeMap::new(),
            settings: SettingsUi::default(),
            menu: None,
            viewport: Cell::new((0.0, 0.0)),
            config_read_only: read_only,
            command_started: BTreeMap::new(),
            finished_tabs: BTreeSet::new(),
            editing_tab: None,
            rename_edit: rune::TextEdit::default(),
        }
    }

    /// Replace the screen with a reproducible scene; no PTY is involved.
    pub fn load_scene(&mut self, name: &'static str, screen: OwnedScreen) {
        self.scene = Some(name);
        self.hovered_tab = None;
        self.scene_tabs.clear();
        self.tab_labels.clear();
        self.search = SearchState::default();
        self.settings = SettingsUi::default();
        self.menu = None;
        self.finished_tabs.clear();
        self.command_started.clear();
        self.pane_targets.clear();
        self.editing_tab = None;
        self.rename_edit = rune::TextEdit::default();
        self.last_saved_cwd = None;
        self.messages = Messages::new(Language::En);
        self.config = CacharritoConfig::default();
        self.theme = ThemeRegistry::bundled()
            .get(&self.config.ui.theme_dark)
            .cloned()
            .unwrap_or_default();
        self.appearance = Appearance::from_config(&self.config, &self.theme);
        self.bindings.clear();
        let mut buffer = ViewBuffer::with_size(screen.size.normalised());
        buffer.update_from_view(&screen.view(), &FrameDamage::whole());
        self.target = RenderTarget {
            buffer,
            cursor: screen.cursor,
            ..Default::default()
        };
        self.status = Status::Running;
        self.blink_on = true;
    }

    /// Select a bundled theme for the current scene (both themes must be reviewable headless).
    pub(super) fn set_scene_theme(&mut self, theme_name: &str) {
        if let Some(theme) = ThemeRegistry::bundled().get(theme_name).cloned() {
            self.appearance = Appearance::from_config(&self.config, &theme);
            self.theme = theme;
        }
    }

    /// Add deterministic tabs to the current scene (no PTY involved).
    pub(super) fn set_scene_tabs(&mut self, tabs: &[(&'static str, bool)]) {
        self.scene_tabs = tabs
            .iter()
            .enumerate()
            .map(|(index, (label, active))| TabEntry {
                id: TabId::new(index as u64),
                label: (*label).to_owned(),
                active: *active,
                close_visible: *active,
                finished: false,
            })
            .collect();
    }

    /// Mark one scene tab as finished (headless captures only).
    pub(super) fn set_scene_finished(&mut self, index: usize) {
        if let Some(entry) = self.scene_tabs.get_mut(index) {
            entry.finished = true;
        }
    }

    /// Open the settings panel for a headless scene (no PTY involved).
    pub(super) fn open_settings_for_scene(&mut self, section: PanelSection) {
        self.settings.open = true;
        self.settings.section = section;
        self.settings.focus = PanelFocus::Sidebar;
        self.settings.theme_options = super::settings::theme_options(&ConfigPaths::default());
        self.settings.shell_edit =
            rune::TextEdit::new(self.config.general.shell.as_deref().unwrap_or_default());
    }

    pub(super) fn tab_bar_visible(&self) -> bool {
        if self.settings.open {
            return true;
        }
        let count = if self.scene.is_some() {
            self.scene_tabs.len()
        } else {
            self.session
                .as_ref()
                .map(SessionManager::tab_count)
                .unwrap_or(0)
        };
        match self.config.ui.tab_bar {
            TabBar::Always => true,
            TabBar::Auto => count >= 2,
            TabBar::Never => false,
        }
    }

    pub(super) fn tab_entries(&self) -> Vec<TabEntry> {
        if self.scene.is_some() {
            return self.scene_tabs.clone();
        }
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        let layout = session.layout();
        layout
            .tabs
            .iter()
            .map(|tab| {
                let active = Some(tab.id) == layout.focused_tab;
                let pane = tab.focused_pane.and_then(|id| session.pane(id));
                TabEntry {
                    id: tab.id,
                    label: tab_label(tab, pane, self.messages),
                    active,
                    close_visible: active || self.hovered_tab == Some(tab.id),
                    finished: self.finished_tabs.contains(&tab.id),
                }
            })
            .collect()
    }

    pub(super) fn set_hovered_tab(&mut self, id: Option<TabId>) -> bool {
        if self.hovered_tab == id {
            return false;
        }
        self.hovered_tab = id;
        true
    }

    /// Compare tab labels with the previous frame; a background title/cwd change repaints.
    fn sync_tab_labels(&mut self) -> bool {
        if self.scene.is_some() {
            return false;
        }
        let current: Vec<(TabId, String, bool)> = self
            .tab_entries()
            .into_iter()
            .map(|entry| (entry.id, entry.label, entry.finished))
            .collect();
        if current == self.tab_labels {
            return false;
        }
        self.tab_labels = current;
        true
    }

    fn active_pane_cwd(&self) -> Option<PathBuf> {
        let pane = self.focused?;
        self.session.as_ref()?.pane(pane)?.terminal.cwd().cloned()
    }

    fn inherited_cwd(&self) -> Option<PathBuf> {
        self.active_pane_cwd()
            .filter(|dir| dir.is_dir())
            .or_else(|| self.start_cwd.clone().filter(|dir| dir.is_dir()))
            .or_else(fallback_start_dir)
    }

    fn remember_cwd(&mut self, cwd: Option<PathBuf>) {
        if self.scene.is_some() {
            return;
        }
        let Some(cwd) = cwd.filter(|dir| dir.is_dir()) else {
            return;
        };
        if self.last_saved_cwd.as_ref() == Some(&cwd) {
            return;
        }
        let Some(paths) = self.paths.as_ref() else {
            return;
        };
        if paths.state_dir.as_os_str().is_empty() {
            return;
        }
        match state::save_last_cwd(paths, &cwd) {
            Ok(()) => self.last_saved_cwd = Some(cwd),
            Err(error) => eprintln!("cacharrito: cannot save session state: {error}"),
        }
    }

    fn remember_active_cwd(&mut self) {
        let cwd = self.active_pane_cwd().or_else(|| self.cwd.clone());
        self.remember_cwd(cwd);
    }

    pub(super) fn select_tab(&mut self, id: TabId, tx: &mut Tx) -> bool {
        tx.blur();
        if self.tab == Some(id) {
            return false;
        }
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if !session.focus_tab(id) {
            return false;
        }
        self.focus_changed(tx)
    }

    pub(super) fn close_tab_from_ui(&mut self, id: TabId, tx: &mut Tx) -> bool {
        tx.blur();
        self.close_tab(id, tx)
    }

    pub(super) fn new_tab_from_ui(&mut self, tx: &mut Tx) -> bool {
        tx.blur();
        self.action_new_tab(tx)
    }

    /// Label of the chord currently bound to `action`, for menu hints.
    fn shortcut_label(&self, action: Action) -> Option<String> {
        self.bindings
            .iter()
            .find(|(_, bound)| **bound == action)
            .map(|(chord, _)| format_chord(*chord))
    }

    /// One enabled/disabled menu entry with its translated label and shortcut.
    fn menu_item(
        &self,
        key: &'static str,
        label: crate::i18n::Message,
        action: MenuAction,
        enabled: bool,
        shortcut: Option<Action>,
    ) -> MenuItem {
        MenuItem {
            key,
            label: self.messages.get(label).to_owned(),
            shortcut: shortcut.and_then(|action| self.shortcut_label(action)),
            enabled,
            action: Some(action),
            target: None,
        }
    }

    /// Number of panes in the focused tab.
    fn active_pane_count(&self) -> usize {
        let Some(session) = self.session.as_ref() else {
            return 0;
        };
        let layout = session.layout();
        layout
            .focused_tab
            .and_then(|id| layout.tabs.iter().find(|tab| tab.id == id))
            .map(|tab| cacharrito_core::session::layout::leaves(&tab.layout).len())
            .unwrap_or(0)
    }

    /// Open the terminal context menu at a window point (pointer or keyboard anchor).
    pub(super) fn open_terminal_menu(&mut self, point: (f32, f32)) {
        if self.settings.open || self.scene.is_some() {
            return;
        }
        let live = self.session.is_some();
        let split = self.active_pane_count() > 1;
        let has_selection = self.target.selection.is_some();
        use crate::i18n::Message;
        let items = vec![
            self.menu_item(
                "new-tab",
                Message::MenuNewTab,
                MenuAction::NewTab,
                live,
                Some(Action::NewTab),
            ),
            self.menu_item(
                "split-right",
                Message::MenuSplitRight,
                MenuAction::SplitRight,
                live,
                Some(Action::SplitRight),
            ),
            self.menu_item(
                "split-down",
                Message::MenuSplitDown,
                MenuAction::SplitDown,
                live,
                Some(Action::SplitDown),
            ),
            MenuItem::separator(),
            self.menu_item(
                "copy",
                Message::MenuCopy,
                MenuAction::Copy,
                has_selection,
                Some(Action::Copy),
            ),
            self.menu_item(
                "paste",
                Message::MenuPaste,
                MenuAction::Paste,
                live,
                Some(Action::Paste),
            ),
            self.menu_item(
                "select-all",
                Message::MenuSelectAll,
                MenuAction::SelectAll,
                live,
                None,
            ),
            self.menu_item(
                "find",
                Message::MenuFind,
                MenuAction::Find,
                live,
                Some(Action::Search),
            ),
            MenuItem::separator(),
            self.menu_item(
                "zoom-in",
                Message::MenuZoomIn,
                MenuAction::ZoomIn,
                true,
                Some(Action::IncreaseFontSize),
            ),
            self.menu_item(
                "zoom-out",
                Message::MenuZoomOut,
                MenuAction::ZoomOut,
                true,
                Some(Action::DecreaseFontSize),
            ),
            self.menu_item(
                "zoom-reset",
                Message::MenuZoomReset,
                MenuAction::ZoomReset,
                true,
                Some(Action::ResetFontSize),
            ),
            MenuItem::separator(),
            self.menu_item(
                "close-pane",
                Message::MenuClosePane,
                MenuAction::ClosePane,
                live && split,
                Some(Action::ClosePane),
            ),
            self.menu_item(
                "close-tab",
                Message::MenuCloseTab,
                MenuAction::CloseTab,
                live,
                Some(Action::CloseTab),
            ),
            MenuItem::separator(),
            self.menu_item(
                "settings",
                Message::MenuSettings,
                MenuAction::Settings,
                true,
                Some(Action::OpenSettings),
            ),
            self.menu_item(
                "reload-config",
                Message::MenuReloadConfig,
                MenuAction::ReloadConfig,
                true,
                Some(Action::ReloadConfig),
            ),
        ];
        self.menu = Some(Menu::new(items, point));
    }

    /// Open the tab context menu targeting one tab of the bar.
    pub(super) fn open_tab_menu(&mut self, tab_id: TabId, point: (f32, f32)) {
        if self.settings.open || self.scene.is_some() {
            return;
        }
        let live = self.session.is_some();
        use crate::i18n::Message;
        let mut rename = self.menu_item(
            "rename-tab",
            Message::MenuRenameTab,
            MenuAction::RenameTab,
            live,
            None,
        );
        rename.target = Some(tab_id);
        let mut close = self.menu_item(
            "close-tab",
            Message::MenuCloseTab,
            MenuAction::CloseTab,
            live,
            Some(Action::CloseTab),
        );
        close.target = Some(tab_id);
        let items = vec![
            rename,
            MenuItem::separator(),
            close,
            self.menu_item(
                "new-tab",
                Message::MenuNewTab,
                MenuAction::NewTab,
                live,
                Some(Action::NewTab),
            ),
        ];
        self.menu = Some(Menu::new(items, point));
    }

    /// Close the menu and run its selected action.
    pub(super) fn run_menu_action(
        &mut self,
        action: MenuAction,
        target: Option<TabId>,
        tx: &mut Tx,
    ) {
        self.menu = None;
        match action {
            MenuAction::NewTab => {
                self.action_new_tab(tx);
            }
            MenuAction::SplitRight => {
                self.action_split_right(tx);
            }
            MenuAction::SplitDown => {
                self.action_split_down(tx);
            }
            MenuAction::CloseTab => match target {
                Some(id) => {
                    self.close_tab(id, tx);
                }
                None => {
                    self.action_close_tab(tx);
                }
            },
            MenuAction::ClosePane => {
                self.action_close_pane(tx);
            }
            MenuAction::Copy => {
                self.run_action(Action::Copy, tx);
            }
            MenuAction::Paste => {
                self.run_action(Action::Paste, tx);
            }
            MenuAction::SelectAll => {
                self.select(SelectionCommand::SelectAll);
            }
            MenuAction::Find => {
                self.action_search(tx);
            }
            MenuAction::ZoomIn => {
                self.action_change_font(1.0);
            }
            MenuAction::ZoomOut => {
                self.action_change_font(-1.0);
            }
            MenuAction::ZoomReset => {
                self.action_reset_font();
            }
            MenuAction::Settings => {
                self.toggle_settings(tx);
            }
            MenuAction::ReloadConfig => {
                self.action_reload_config(tx);
            }
            MenuAction::RenameTab => {
                if let Some(id) = target {
                    self.begin_tab_rename(id, tx);
                }
            }
        }
    }

    /// Keys while a context menu is open: Up/Down/Tab navigate, Home/End jump,
    /// Enter/Space activate, Escape closes; everything else is swallowed.
    fn menu_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        use rune::Key;
        if event.key == Key::Escape {
            self.menu = None;
            return true;
        }
        let activation = match event.key {
            Key::Up => {
                if let Some(menu) = self.menu.as_mut() {
                    menu.step(false);
                }
                None
            }
            Key::Down => {
                if let Some(menu) = self.menu.as_mut() {
                    menu.step(true);
                }
                None
            }
            Key::Tab => {
                let forward = !event.mods.shift;
                if let Some(menu) = self.menu.as_mut() {
                    menu.step(forward);
                }
                None
            }
            Key::Home => {
                if let Some(menu) = self.menu.as_mut() {
                    menu.select_edge(true);
                }
                None
            }
            Key::End => {
                if let Some(menu) = self.menu.as_mut() {
                    menu.select_edge(false);
                }
                None
            }
            Key::Enter => self.menu.as_ref().and_then(Menu::selected_action),
            Key::Text(ref value) if value == " " && event.mods == rune::Mods::default() => {
                self.menu.as_ref().and_then(Menu::selected_action)
            }
            _ => None,
        };
        if let Some((action, target)) = activation {
            self.run_menu_action(action, target, tx);
        }
        true
    }

    fn padding(&self) -> (f32, f32) {
        (
            self.config.window.padding_x as f32,
            self.config.window.padding_y as f32,
        )
    }

    fn grid_size(&self, width: f32, height: f32, metrics: Metrics) -> TermSize {
        let (pad_x, pad_y) = self.padding();
        TermSize::new(
            cells(width - 2.0 * pad_x, metrics.cell_w),
            cells(height - 2.0 * pad_y, metrics.line_h),
        )
    }

    /// Cell metrics for the current appearance, measured once the font resolves to a grid face.
    ///
    /// On a live window Rune resolves `Family::SystemMono` asynchronously: the first
    /// measurement can fall back to the sans face before the mono system fonts register.
    /// Caching only by appearance revision kept that provisional width forever and drew the
    /// cursor and cell backgrounds on a wider grid. An unresolved measurement is therefore
    /// not reused; the next view re-measures it.
    fn metrics(&self) -> Metrics {
        let revision = self.appearance.revision;
        if let Some((cached_revision, resolved, metrics)) = self.metrics.get()
            && cached_revision == revision
            && resolved
        {
            return metrics;
        }
        let (metrics, resolved) = Metrics::measure_checked(self.appearance.font);
        self.metrics.set(Some((revision, resolved, metrics)));
        metrics
    }

    fn cursor_shown(&self, cursor: CursorView, reduced_motion: bool) -> bool {
        cursor.visible && (reduced_motion || self.blink_on)
    }

    fn detail(&self) -> Option<Cow<'_, str>> {
        match &self.status {
            Status::Failed(message) => Some(Cow::Borrowed(message)),
            Status::NoSession | Status::Running => None,
        }
    }

    /// The empty state, memoized on everything it draws.
    fn empty_state(&self, detail: Option<&str>) -> El {
        let version = (
            self.appearance.revision,
            std::mem::discriminant(&self.messages.language()),
            detail,
        );
        memo("cacharrito.empty", version, || {
            terminal::empty_state(self.messages, &self.appearance, detail)
        })
    }

    /// The render target that paints a pane: the focused pane uses
    /// `target`; every other live pane keeps its target in the map.
    fn target_for(&self, pane_id: PaneId) -> &RenderTarget {
        if self.focused == Some(pane_id) {
            &self.target
        } else {
            self.pane_targets.get(&pane_id).unwrap_or(&self.target)
        }
    }

    /// Absorb one pane's damage into that pane's own target.
    fn absorb_damage_for(&mut self, pane_id: PaneId, damage: FrameDamage) -> bool {
        if damage.is_empty() {
            return false;
        }
        let Some(engine) = self
            .session
            .as_ref()
            .and_then(|session| session.pane(pane_id)?.terminal.emulator())
        else {
            return false;
        };
        if self.focused == Some(pane_id) {
            self.target.update(engine, &damage);
        } else {
            self.pane_targets
                .entry(pane_id)
                .or_default()
                .update(engine, &damage);
        }
        true
    }

    fn absorb_damage(&mut self, damage: FrameDamage) -> bool {
        match self.focused {
            Some(pane_id) => self.absorb_damage_for(pane_id, damage),
            None => false,
        }
    }

    /// Rebuild theme, appearance, messages and bindings from `self.config`.
    fn rebuild_chrome(&mut self) {
        let paths = self.paths.clone().unwrap_or_default();
        let theme = resolve_theme(&self.config, &paths);
        self.bindings = keys::bindings(&self.config.keybindings);
        self.messages = Messages::new(self.config.ui.language);
        self.appearance = Appearance::from_config(&self.config, &theme);
        self.theme = theme;
    }

    /// Apply a reloaded configuration to the live app.
    fn apply_loaded(&mut self, loaded: Loaded) -> bool {
        report_diagnostics(&loaded.diagnostics);
        let Loaded {
            config,
            paths,
            read_only,
            sources,
            ..
        } = loaded;
        let shell_changed = config.general.shell != self.config.general.shell;
        self.config = config;
        self.paths = Some(paths);
        self.config_read_only = read_only;
        if self.reload.is_none() {
            self.watch_sources = sources;
        }
        self.rebuild_chrome();
        if let Some(session) = self.session.as_mut() {
            if shell_changed {
                session.set_shell(self.config.general.shell.clone());
            }
            session.set_windows_cwd_hooks(
                self.config.general.powershell_cwd,
                self.config.general.cmd_cwd,
            );
        }
        if self.settings.open || self.settings.window.visible {
            self.refresh_panel_choices();
            if !self.settings.shell_edit.focused {
                self.settings.shell_edit =
                    rune::TextEdit::new(self.config.general.shell.as_deref().unwrap_or_default());
            }
        }
        true
    }

    /// Start watching the configuration when live reload is enabled.
    fn start_reload(&mut self) {
        if self.reload.is_some() || !self.config.general.live_reload {
            return;
        }
        let (Some(paths), Some(waker)) = (self.paths.clone(), self.waker.clone()) else {
            return;
        };
        self.reload = ReloadWatch::start(
            paths,
            std::mem::take(&mut self.watch_sources),
            None,
            WatchSettings::default(),
            move || waker(),
        )
        .map_err(|error| eprintln!("cacharrito: cannot watch configuration: {error}"))
        .ok();
    }

    /// Apply settled reloads delivered by the watcher thread.
    fn pump_reload(&mut self) -> bool {
        let mut changed = false;
        while let Some(event) = self.reload.as_ref().and_then(ReloadWatch::try_recv) {
            match event {
                ReloadEvent::Applied(loaded) => changed |= self.apply_loaded(*loaded),
                ReloadEvent::Rejected { diagnostics } => {
                    eprintln!(
                        "cacharrito: configuration not reloaded:\n{}",
                        diagnostics.render()
                    );
                }
            }
        }
        // The reload itself may have switched watching off.
        if !self.config.general.live_reload {
            self.reload = None;
        }
        changed
    }

    /// Keep the focused pane and tab in step with the session.
    fn sync_focus(&mut self) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let focused = session.focused_pane();
        let tab = session.layout().focused_tab;
        if focused == self.focused && tab == self.tab {
            return false;
        }
        // Swap the outgoing pane's target into the map (its search
        // highlights cleared: they belonged to a search that the focus
        // change closes below) and load the incoming pane's target.
        if let Some(old) = self.focused {
            let mut outgoing = std::mem::take(&mut self.target);
            outgoing.search_matches = Arc::new(Vec::new());
            outgoing.search_current = None;
            self.pane_targets.insert(old, outgoing);
        }
        self.focused = focused;
        self.tab = tab;
        if let Some(tab) = tab {
            self.finished_tabs.remove(&tab);
        }
        if let Some(pane) = focused
            && let Some(stored) = self.pane_targets.remove(&pane)
        {
            self.target = stored;
        }
        // An open rename editor does not survive a focus change: the
        // edited tab/pane may no longer be the visible one.
        if self.editing_tab.is_some() {
            self.editing_tab = None;
            self.rename_edit.focused = false;
        }
        // Cached matches belong to the pane that was focused before.
        if self.search.open || !self.target.search_matches.is_empty() {
            self.search.open = false;
            self.search.edit.focused = false;
            self.search.dirty = true;
            // Direct field writes: a method call would borrow all of
            // self while the session borrow above is still live.
            self.target.search_matches = Arc::new(Vec::new());
            self.target.search_current = None;
        }
        if let Some(pane) = focused {
            if let Some(target) = session.pane(pane) {
                self.title = target.terminal.title().to_owned();
                self.cwd = target.terminal.cwd().cloned();
            }
            self.wheel_remainder = 0.0;
            self.absorb_damage(FrameDamage::whole());
        }
        self.remember_active_cwd();
        true
    }

    /// Route a core event to the UI.
    fn handle_event(&mut self, pane: PaneId, event: TermEvent, tx: &mut Tx) {
        let focused = self.focused == Some(pane);
        match event {
            TermEvent::Title(title) => {
                if focused {
                    self.title = title;
                    self.refresh_window_title(tx);
                }
            }
            TermEvent::WorkingDirectory(cwd) => {
                if focused {
                    let cwd = PathBuf::from(cwd);
                    self.cwd = Some(cwd.clone());
                    self.refresh_window_title(tx);
                    self.remember_cwd(Some(cwd));
                }
            }
            TermEvent::ClipboardStore { target, text } => match target {
                ClipboardTarget::Clipboard => tx.copy(text),
                ClipboardTarget::Primary | ClipboardTarget::Selection => {
                    self.primary_selection = text;
                    tx.offer_primary_selection(|state: &Cacharrito| {
                        state.primary_selection.clone()
                    });
                }
            },
            TermEvent::ClipboardLoad { target } => {
                if focused {
                    match target {
                        ClipboardTarget::Clipboard => {
                            tx.read_clipboard(|state: &mut Cacharrito, content, tx| {
                                let text = content.text().to_owned();
                                if !text.is_empty() {
                                    state.paste(text, tx);
                                }
                            })
                        }
                        ClipboardTarget::Primary | ClipboardTarget::Selection => {
                            tx.read_primary_selection(|state: &mut Cacharrito, text, tx| {
                                if let Some(text) = text.filter(|text| !text.is_empty()) {
                                    state.paste(text, tx);
                                }
                            });
                        }
                    }
                }
            }
            TermEvent::CursorShape(shape) if focused => self.target.cursor.shape = shape,
            // OSC 133 marks: recorded per pane, and `C`/`D` also drive the
            // finished-tab mark (settings > Notifications). B is not emitted
            // by the bundled bash/zsh/fish snippets (it would mean wrapping
            // the user's prompt), but an external snippet such as Starship's
            // may emit it and it is recorded here all the same.
            TermEvent::PromptMark(mark) => {
                self.prompt_marks.insert(pane, mark);
                match mark {
                    PromptMark::CommandStart => {
                        self.command_started.insert(pane, Instant::now());
                        if let Some(tab) = self.session.as_ref().and_then(|s| s.tab_of(pane)) {
                            self.finished_tabs.remove(&tab);
                        }
                    }
                    PromptMark::CommandFinished(_) => {
                        if let Some(started) = self.command_started.remove(&pane) {
                            let tab = self.session.as_ref().and_then(|s| s.tab_of(pane));
                            let notifications = self.config.notifications;
                            if let Some(tab) = tab
                                && super::settings::long_command_finished(
                                    notifications.enabled,
                                    started.elapsed(),
                                    notifications.after_seconds,
                                    Some(tab) == self.tab,
                                )
                            {
                                self.finished_tabs.insert(tab);
                                tx.request_poll();
                            }
                        }
                    }
                    _ => {}
                }
            }
            // Bell and hyperlinks have no visible UI yet.
            _ => {}
        }
    }

    /// Whether any running pane still has a command in progress.
    fn update_busy(&self) -> bool {
        let Some(session) = self.session.as_ref() else {
            return false;
        };
        session.panes().any(|pane| {
            pane_has_work_in_progress(
                self.prompt_marks.get(&pane.id).copied(),
                pane.terminal.state(),
            )
        })
    }

    /// Update-pill click, Capturador-style: install the signed update and
    /// restart at once when idle; while a command runs in any pane, mark
    /// the update pending instead of interrupting it. A pending update
    /// also installs on quit (the updater's own on-quit path) if the user
    /// leaves before every pane goes idle, and restarts from poll as
    /// soon as all panes are back at a prompt.
    pub(super) fn request_update(&mut self, tx: &mut Tx) {
        if self.update_pending {
            return;
        }
        if self.update_busy() {
            self.update_pending = true;
            rune_updater::request(rune_updater::Action::OnQuit(true));
            tx.request_poll();
        } else if rune_updater::restart() {
            tx.quit();
        }
    }

    /// Fire a pending update once no pane has work in progress.
    fn apply_pending_update(&mut self, tx: &mut Tx) {
        if !self.update_pending || self.update_busy() {
            return;
        }
        self.update_pending = false;
        if rune_updater::restart() {
            tx.quit();
            tx.request_poll();
        }
    }
    /// Window title from the pane title, falling back to its working directory.
    fn refresh_window_title(&self, tx: &mut Tx) {
        // Same precedence as the tab label (manual > OSC > cwd), so the
        // window title and the tab title never disagree.
        let title = self.focused_tab_display_title().unwrap_or_else(|| {
            if !self.title.is_empty() && self.title != "Terminal" {
                self.title.clone()
            } else if let Some(cwd) = &self.cwd {
                cwd.file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| cwd.display().to_string())
            } else {
                String::from("Cacharrito")
            }
        });
        tx.set_title(title);
    }

    /// Display title of the focused tab under the shared precedence
    /// rules (manual > focused pane OSC title > its cwd basename).
    fn focused_tab_display_title(&self) -> Option<String> {
        let session = self.session.as_ref()?;
        let layout = session.layout();
        let tab = layout
            .tabs
            .iter()
            .find(|t| Some(t.id) == layout.focused_tab)?;
        let pane = tab.focused_pane.and_then(|id| session.pane(id));
        tab_display_title(
            tab,
            pane.map(|p| p.terminal.title()),
            pane.and_then(|p| p.terminal.cwd().map(|c| c.as_path())),
        )
    }

    /// Encode and deliver one input to the focused pane.
    fn send(&mut self, input: UiInput) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let writes = session.handle(input);
        if writes.is_empty() {
            return false;
        }
        for write in writes {
            let _ = session.deliver(write);
        }
        true
    }

    fn paste(&mut self, text: String, tx: &mut Tx) {
        self.follow_prompt();
        if self.send(UiInput::Paste(PasteInput { text })) {
            tx.request_poll();
        }
    }

    fn focused_terminal(&mut self) -> Option<&mut cacharrito_core::session::TerminalSession> {
        Some(&mut self.session.as_mut()?.pane_mut(self.focused?)?.terminal)
    }

    fn scroll(&mut self, command: ScrollCommand) -> bool {
        let Some(terminal) = self.focused_terminal() else {
            return false;
        };
        let damage = terminal.scroll(command);
        !damage.is_empty() && self.absorb_damage(damage)
    }

    fn wheel(&mut self, dy: f32) -> bool {
        let height = self.metrics().line_h;
        self.wheel_remainder += dy;
        let delta = (self.wheel_remainder / height).trunc() as i32;
        self.wheel_remainder -= delta as f32 * height;
        delta != 0 && self.scroll(ScrollCommand::Delta(delta))
    }

    fn select(&mut self, command: SelectionCommand) {
        if let Some(terminal) = self.focused_terminal() {
            self.target.selection = terminal.apply_selection(command);
        }
    }

    fn drag(&mut self, drag: &mut rune::Drag, tx: &mut Tx, pane_id: PaneId) {
        if drag.cancelled() {
            self.select(SelectionCommand::Clear);
            return;
        }
        // A Ctrl+click that opened a link consumes the whole gesture:
        // the Drag scratch slot persists across phases, so Move/Up of
        // the same press never start a selection either.
        if drag.data == 1.0 {
            return;
        }
        // Pressing a background pane focuses it first; from here on the
        // gesture (selection or Ctrl+click) acts on that pane.
        if drag.phase == rune::Phase::Down && self.focused != Some(pane_id) {
            let _ = self.focus_pane_from_ui(pane_id, tx);
        }
        // Pane surfaces carry no padding of their own (the container
        // pads once), so local coords are already grid coords.
        let metrics = self.metrics();
        let (point, side) = hit_cell(
            drag.x,
            drag.y,
            metrics,
            self.target.buffer.size(),
            self.target.offset,
        );
        if drag.phase == rune::Phase::Down && drag.press_mods().ctrl && self.open_link_at(point, tx)
        {
            drag.data = 1.0;
            return;
        }
        self.select(match drag.phase {
            rune::Phase::Down => SelectionCommand::Start {
                anchor: point,
                side,
                kind: SelectionKind::Simple,
            },
            rune::Phase::Move | rune::Phase::Up => SelectionCommand::Update { point, side },
        });
    }

    /// Open the link under a Ctrl+click, if there is one. True means the
    /// gesture is consumed (nothing selected, nothing sent to the PTY),
    /// whether or not the scheme turned out openable.
    fn open_link_at(&mut self, point: GridPoint, tx: &mut Tx) -> bool {
        // An OSC 8 hyperlink on the clicked cell always wins over
        // plain-text detection on the same line.
        if let Some(link) = self
            .focused_terminal()
            .and_then(|terminal| terminal.hyperlink_at(point))
        {
            self.open_uri(&link.uri, tx);
            return true;
        }
        let Some((line, char_index)) = self.clicked_line(point) else {
            return false;
        };
        let home = std::env::var_os("HOME")
            .filter(|value| !value.is_empty())
            .map(PathBuf::from);
        let Some(detected) = detect_link_at(&line, char_index, home.as_deref()) else {
            return false;
        };
        match detected {
            DetectedLink::Url(url) => {
                let _ = tx.open_url(&url);
            }
            DetectedLink::LocalPath(path) => {
                // Relative paths resolve against the pane cwd only;
                // without one they stay unopened.
                let resolved = if path.is_absolute() {
                    Some(path)
                } else {
                    self.focused_terminal()
                        .and_then(|terminal| terminal.cwd().cloned())
                        .map(|cwd| cwd.join(&path))
                };
                if let Some(resolved) = resolved {
                    let _ = tx.open_path(resolved);
                }
            }
        }
        true
    }

    /// Open an OSC 8 URI through the Rune pin APIs only: http/https/
    /// mailto via open_url, file:// via open_path after decoding. Every
    /// other scheme is silently not opened.
    fn open_uri(&self, uri: &str, tx: &mut Tx) {
        let scheme = uri
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        match scheme.as_str() {
            "http" | "https" | "mailto" => {
                let _ = tx.open_url(uri);
            }
            "file" => {
                if let Some(path) = file_uri_to_path(uri) {
                    let _ = tx.open_path(path);
                }
            }
            _ => {}
        }
    }

    /// The rendered line under a grid point plus the character index the
    /// clicked cell maps to. Wide glyphs map both of their cells to the
    /// cluster's first character; combining extras count as characters,
    /// matching the detector's char-index contract.
    fn clicked_line(&self, point: GridPoint) -> Option<(String, usize)> {
        let row = point.line.checked_add(self.target.offset as i32)?;
        let row = usize::try_from(row).ok()?;
        let buffer_row = self.target.buffer.row(row)?;
        let mut line = String::new();
        let mut char_index = 0usize;
        let mut clicked = None;
        for (col, cell) in buffer_row.cells.iter().enumerate() {
            if cell.width == 0 {
                continue;
            }
            if point.col >= col && point.col < col + usize::from(cell.width) {
                clicked = Some(char_index);
            }
            line.push(cell.ch);
            char_index += 1;
            for extra in &cell.extras[..usize::from(cell.extras_len)] {
                line.push(*extra);
                char_index += 1;
            }
        }
        clicked.map(|index| (line, index))
    }

    /// Input follows the live prompt; browsing and copying leave history in place.
    fn follow_prompt(&mut self) -> bool {
        let offset = self.target.offset;
        let selected = self.target.selection.is_some();
        if selected {
            self.select(SelectionCommand::Clear);
        }
        self.wheel_remainder = 0.0;
        let moved = offset != 0 && self.scroll(ScrollCommand::Bottom);
        moved || selected
    }

    /// Open the search bar (or close it when already open), focusing its
    /// field. Reopening keeps the previous query text but rebuilds the
    /// match list, since output may have moved the grid meanwhile.
    fn action_search(&mut self, tx: &mut Tx) -> bool {
        if self.search.open {
            return self.close_search(tx);
        }
        self.search.open = true;
        self.search.edit.focused = true;
        self.search.dirty = true;
        self.recompute_search();
        tx.focus("cacharrito.search.field", false);
        true
    }

    /// Close the search bar, drop its highlights and resume following the
    /// live output at the bottom instead of staying anchored in history.
    fn close_search(&mut self, tx: &mut Tx) -> bool {
        if !self.search.open {
            return false;
        }
        self.search.open = false;
        self.search.edit.focused = false;
        self.search.dirty = true;
        tx.blur();
        self.clear_search_highlights();
        self.follow_prompt();
        true
    }

    /// Forget the on-screen highlights without touching the cached list
    /// (used when new output makes the cached grid points stale).
    fn clear_search_highlights(&mut self) {
        self.target.search_matches = Arc::new(Vec::new());
        self.target.search_current = None;
    }

    /// Push the cached matches/current index into the render target the
    /// terminal surface paints from.
    fn sync_search_target(&mut self) {
        if self.search.open {
            self.target.search_matches = Arc::clone(&self.search.matches);
            self.target.search_current = self.search.current;
        } else {
            self.clear_search_highlights();
        }
    }

    /// Rebuild the match list when the query text changed or the cache
    /// went dirty. Returns whether anything visible changed. This is the
    /// only place that searches, and it runs on user gestures (typing,
    /// opening, navigating), never while painting.
    fn recompute_search(&mut self) -> bool {
        if self.search.edit.text == self.search.searched_text && !self.search.dirty {
            return false;
        }
        self.search.dirty = false;
        self.search.searched_text = self.search.edit.text.clone();
        let text = &self.search.searched_text;
        let matches = if text.is_empty() {
            Vec::new()
        } else {
            match SearchQuery::literal(text) {
                Some(mut query) => self
                    .focused_terminal()
                    .map(|terminal| terminal.search_all(&mut query, SEARCH_MATCH_LIMIT))
                    .unwrap_or_default(),
                None => Vec::new(),
            }
        };
        self.search.matches = Arc::new(matches);
        self.search.current = None;
        self.sync_search_target();
        true
    }

    /// Move to the next (delta > 0) or previous match, wrapping around,
    /// and scroll it into view. Rebuilds the list first when dirty.
    fn search_navigate(&mut self, delta: i32) -> bool {
        if !self.search.open {
            return false;
        }
        self.recompute_search();
        let matches = Arc::clone(&self.search.matches);
        if matches.is_empty() {
            return false;
        }
        let len = matches.len() as i32;
        let next = match self.search.current {
            Some(current) => (current as i32 + delta).rem_euclid(len) as usize,
            None => {
                // No current match yet: start at the first match that is
                // not fully above the viewport (or just before it going
                // backwards), wrapping at both ends of the grid.
                let top = -(self.target.offset as i32);
                let anchor = matches.partition_point(|m| m.end.line < top) as i32;
                (if delta > 0 {
                    anchor.min(len - 1)
                } else if anchor == 0 {
                    len - 1
                } else {
                    anchor - 1
                }) as usize
            }
        };
        self.search.current = Some(next);
        self.sync_search_target();
        let mut damage = FrameDamage::default();
        if let Some(found) = matches.get(next)
            && let Some(terminal) = self.focused_terminal()
        {
            damage = terminal.scroll_to(found.start);
        }
        if !damage.is_empty() {
            let _ = self.absorb_damage(damage);
        }
        true
    }

    /// Keys handled before the search field's editor: Escape closes,
    /// Enter goes to the next match, Shift+Enter to the previous one,
    /// and the search chord toggles the bar closed. True = consumed.
    fn search_field_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if keys::action(&self.bindings, event) == Some(Action::Search) {
            self.close_search(tx);
            return true;
        }
        match event.key {
            rune::Key::Escape => {
                self.close_search(tx);
                true
            }
            rune::Key::Enter => {
                self.search_navigate(if event.mods.shift { -1 } else { 1 });
                true
            }
            _ => false,
        }
    }

    /// The search bar under the terminal: query field, match counter and
    /// previous/next/close buttons. Only built while the bar is open.
    fn search_bar(&self) -> El {
        let ui = self.appearance.ui;
        let label_font = rune::TextStyle::new(12.0, 500.0).family(self.appearance.font.family);
        let field_font = rune::TextStyle::new(13.0, 400.0).family(self.appearance.font.family);
        let placeholder = self.messages.get(crate::i18n::Message::SearchPlaceholder);
        let field = rune::text_input(&self.search.edit, field_font)
            .key("cacharrito.search.field")
            .single_line()
            .placeholder(placeholder, ui.text_muted)
            .label(placeholder)
            .help(placeholder)
            .color(ui.text)
            .focus_on_press()
            .grow(1.0)
            .min_w(0.0)
            .on_edit(|s: &mut Cacharrito| &mut s.search.edit)
            .on_input_change(|s: &mut Cacharrito, _tx| {
                s.recompute_search();
            })
            .on_input_key(|s: &mut Cacharrito, event: &KeyEvent, tx: &mut Tx| {
                s.search_field_key(event, tx)
            });
        let total = self.search.matches.len();
        let counter = if total == 0 && !self.search.edit.text.is_empty() {
            self.messages
                .get(crate::i18n::Message::SearchNoResults)
                .to_owned()
        } else {
            let current = self.search.current.map(|c| c + 1).unwrap_or(0);
            let suffix = if total == SEARCH_MATCH_LIMIT { "+" } else { "" };
            format!("{current} / {total}{suffix}")
        };
        let nav_button =
            |key: &'static str, glyph: &'static str, message: crate::i18n::Message, delta: i32| {
                rune::el()
                    .key(key)
                    .w(28.0)
                    .h(28.0)
                    .center()
                    .radius(4.0)
                    .fill(rune::Color::TRANSPARENT)
                    .hover_fill(ui.surface.alpha(0.55))
                    .press_fill(ui.accent.alpha(0.12))
                    .cursor(rune::Cursor::Pointer)
                    .role("button")
                    .label(self.messages.get(message))
                    .help(self.messages.get(message))
                    .on_press(move |s: &mut Cacharrito, tx: &mut Tx| {
                        if !s.search_navigate(delta) {
                            tx.live_only();
                        }
                    })
                    .child(rune::text(glyph).font(label_font).color(ui.text))
            };
        let close_label = self.messages.get(crate::i18n::Message::SearchClose);
        let close = rune::el()
            .key("cacharrito.search.close")
            .w(28.0)
            .h(28.0)
            .center()
            .radius(4.0)
            .fill(rune::Color::TRANSPARENT)
            .hover_fill(ui.surface.alpha(0.55))
            .press_fill(ui.accent.alpha(0.12))
            .cursor(rune::Cursor::Pointer)
            .role("button")
            .label(close_label)
            .help(close_label)
            .on_press(|s: &mut Cacharrito, tx: &mut Tx| {
                s.close_search(tx);
            })
            .child(rune::text("×").font(label_font).color(ui.text));
        rune::col()
            .key("cacharrito.searchbar")
            .w_full()
            .h(SEARCH_BAR_HEIGHT)
            .fill(ui.background)
            .role("search")
            .label(placeholder)
            .child(rune::el().w_full().h(1.0).fill(ui.border))
            .child(
                rune::row()
                    .w_full()
                    .h(SEARCH_BAR_HEIGHT - 1.0)
                    .px(8.0)
                    .gap(6.0)
                    .items_center()
                    .child(field)
                    .child(rune::text(counter).font(label_font).color(ui.text_muted))
                    .child(nav_button(
                        "cacharrito.search.prev",
                        "↑",
                        crate::i18n::Message::SearchPrevious,
                        -1,
                    ))
                    .child(nav_button(
                        "cacharrito.search.next",
                        "↓",
                        crate::i18n::Message::SearchNext,
                        1,
                    ))
                    .child(close),
            )
    }

    /// Split the focused pane to the right (side by side, 50/50). The
    /// new pane inherits the origin pane cwd (core spawn_in) and takes
    /// the focus, like a new tab.
    fn action_split_right(&mut self, tx: &mut Tx) -> bool {
        self.action_split(SplitAxis::Horizontal, tx)
    }

    /// Split the focused pane downwards. No default chord (assignable
    /// in config); the layout code treats both axes the same way.
    fn action_split_down(&mut self, tx: &mut Tx) -> bool {
        self.action_split(SplitAxis::Vertical, tx)
    }

    fn action_split(&mut self, axis: SplitAxis, tx: &mut Tx) -> bool {
        let Some(pane) = self.focused else {
            return false;
        };
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if let Err(error) = session.split(pane, axis) {
            eprintln!("cacharrito: cannot split pane: {error}");
            return false;
        }
        self.focus_changed(tx)
    }

    /// Close the focused pane. When it is the tab's last pane this is
    /// exactly close-tab (including quitting on the last tab).
    fn action_close_pane(&mut self, tx: &mut Tx) -> bool {
        let (Some(pane), Some(tab)) = (self.focused, self.tab) else {
            return false;
        };
        let leaves = self
            .session
            .as_ref()
            .and_then(|session| {
                session
                    .layout()
                    .tabs
                    .iter()
                    .find(|t| t.id == tab)
                    .map(|t| cacharrito_core::session::layout::leaves(&t.layout))
            })
            .unwrap_or_default();
        if leaves.len() <= 1 {
            return self.close_tab(tab, tx);
        }
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if !session.close_pane(pane) {
            return false;
        }
        let changed = self.focus_changed(tx);
        self.pane_targets.remove(&pane);
        changed
    }

    /// Cycle keyboard focus through the focused tab's panes in reading
    /// order, wrapping. False with a single pane.
    fn action_focus_pane_cycle(&mut self, delta: isize, tx: &mut Tx) -> bool {
        let Some(focused) = self.focused else {
            return false;
        };
        let leaves = self
            .session
            .as_ref()
            .and_then(|session| {
                session
                    .layout()
                    .tabs
                    .iter()
                    .find(|t| Some(t.id) == session.layout().focused_tab)
                    .map(|t| cacharrito_core::session::layout::leaves(&t.layout))
            })
            .unwrap_or_default();
        if leaves.len() < 2 {
            return false;
        }
        let current = leaves.iter().position(|id| *id == focused).unwrap_or(0);
        let next = leaves[(current as isize + delta).rem_euclid(leaves.len() as isize) as usize];
        self.focus_pane_from_ui(next, tx)
    }

    /// Focus a pane by id (click or F6 cycling) and repaint from it.
    fn focus_pane_from_ui(&mut self, pane_id: PaneId, tx: &mut Tx) -> bool {
        let focused = {
            let Some(session) = self.session.as_mut() else {
                return false;
            };
            session.focus_pane(pane_id)
        };
        focused && self.focus_changed(tx)
    }

    /// Scroll the pane under the wheel, focusing it first when needed.
    fn wheel_on_pane(&mut self, pane_id: PaneId, dy: f32, tx: &mut Tx) -> bool {
        if self.focused != Some(pane_id) && !self.focus_pane_from_ui(pane_id, tx) {
            return false;
        }
        self.wheel(dy)
    }

    /// Apply a divider drag (commit-on-release only): set the split
    /// ratio for the node whose first leaf is the marker pane.
    fn set_divider_ratio(&mut self, marker: PaneId, ratio: f32, tx: &mut Tx) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if !session.set_split_ratio_for(marker, ratio) {
            return false;
        }
        tx.request_poll();
        true
    }

    /// The focused tab's layout tree, when a session is attached.
    fn active_layout(&self) -> Option<&LayoutNode> {
        let session = self.session.as_ref()?;
        let layout = session.layout();
        let tab = layout.focused_tab?;
        layout.tabs.iter().find(|t| t.id == tab).map(|t| &t.layout)
    }

    /// Build the visible panes from the active tab's layout tree: one
    /// surface per leaf, a divider between siblings. Without a session
    /// (headless scenes) this is the single scene surface, as before.
    fn pane_tree_view(
        &self,
        metrics: Metrics,
        reduced_motion: bool,
        avail_w: f32,
        avail_h: f32,
    ) -> El {
        match self.active_layout() {
            Some(layout) => self.pane_node(layout, metrics, reduced_motion, avail_w, avail_h),
            None => RuneTerminalSurface(self.focused)
                .view(
                    &self.target,
                    &self.appearance,
                    metrics,
                    self.cursor_shown(self.target.cursor, reduced_motion),
                )
                .key("cacharrito.viewport")
                .cursor(rune::Cursor::Text)
                .on_wheel(|s: &mut Cacharrito, event, tx| {
                    if event.cancelled || !s.wheel(event.dy) {
                        tx.live_only();
                    }
                    true
                })
                .on_drag(|s: &mut Cacharrito, drag, tx| {
                    let pane_id = s.focused.unwrap_or(PaneId::new(0));
                    s.drag(drag, tx, pane_id);
                })
                .on_secondary_press(|s: &mut Cacharrito, press, _tx| {
                    s.open_terminal_menu((press.x, press.y));
                }),
        }
    }

    /// Recursively lay out one subtree. avail_w/avail_h are this node's
    /// points on screen, used only to turn a divider drag's pixel delta
    /// into a ratio delta on release.
    fn pane_node(
        &self,
        node: &LayoutNode,
        metrics: Metrics,
        reduced_motion: bool,
        avail_w: f32,
        avail_h: f32,
    ) -> El {
        match node {
            LayoutNode::Leaf(pane_id) => self.pane_surface(*pane_id, metrics, reduced_motion),
            LayoutNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let ratio = *ratio;
                let marker =
                    cacharrito_core::session::layout::first_leaf(first).unwrap_or(PaneId::new(0));
                match axis {
                    SplitAxis::Horizontal => {
                        let inner = (avail_w - DIVIDER_THICKNESS).max(0.0);
                        let start = ratio;
                        let divider = rune::el()
                            .key(format!("cacharrito.divider.{}", marker.value()))
                            .w(DIVIDER_THICKNESS)
                            .h_full()
                            .fill(self.appearance.ui.border)
                            .hover_fill(self.appearance.ui.accent)
                            .cursor(rune::Cursor::ResizeEw)
                            .on_drag(
                                move |s: &mut Cacharrito, drag: &mut rune::Drag, tx: &mut Tx| {
                                    if drag.phase == rune::Phase::Up
                                        && !drag.cancelled()
                                        && inner > 0.0
                                    {
                                        s.set_divider_ratio(marker, start + drag.dx / inner, tx);
                                    }
                                },
                            );
                        rune::row()
                            .w_full()
                            .h_full()
                            .child(rune::el().grow(ratio).min_w(0.0).h_full().child(
                                self.pane_node(
                                    first,
                                    metrics,
                                    reduced_motion,
                                    inner * ratio,
                                    avail_h,
                                ),
                            ))
                            .child(divider)
                            .child(rune::el().grow(1.0 - ratio).min_w(0.0).h_full().child(
                                self.pane_node(
                                    second,
                                    metrics,
                                    reduced_motion,
                                    inner * (1.0 - ratio),
                                    avail_h,
                                ),
                            ))
                    }
                    SplitAxis::Vertical => {
                        let inner = (avail_h - DIVIDER_THICKNESS).max(0.0);
                        let start = ratio;
                        let divider = rune::el()
                            .key(format!("cacharrito.divider.{}", marker.value()))
                            .w_full()
                            .h(DIVIDER_THICKNESS)
                            .fill(self.appearance.ui.border)
                            .hover_fill(self.appearance.ui.accent)
                            .cursor(rune::Cursor::ResizeNs)
                            .on_drag(
                                move |s: &mut Cacharrito, drag: &mut rune::Drag, tx: &mut Tx| {
                                    if drag.phase == rune::Phase::Up
                                        && !drag.cancelled()
                                        && inner > 0.0
                                    {
                                        s.set_divider_ratio(marker, start + drag.dy / inner, tx);
                                    }
                                },
                            );
                        rune::col()
                            .w_full()
                            .h_full()
                            .child(rune::el().grow(ratio).min_h(0.0).w_full().child(
                                self.pane_node(
                                    first,
                                    metrics,
                                    reduced_motion,
                                    avail_w,
                                    inner * ratio,
                                ),
                            ))
                            .child(divider)
                            .child(rune::el().grow(1.0 - ratio).min_h(0.0).w_full().child(
                                self.pane_node(
                                    second,
                                    metrics,
                                    reduced_motion,
                                    avail_w,
                                    inner * (1.0 - ratio),
                                ),
                            ))
                    }
                }
            }
        }
    }

    /// One pane's terminal surface: its own target, keyed element, and
    /// drag/wheel handlers bound to this pane.
    fn pane_surface(&self, pane_id: PaneId, metrics: Metrics, reduced_motion: bool) -> El {
        let target = self.target_for(pane_id);
        RuneTerminalSurface(Some(pane_id))
            .view(
                target,
                &self.appearance,
                metrics,
                self.cursor_shown(target.cursor, reduced_motion),
            )
            .key(format!("cacharrito.pane.{}", pane_id.value()))
            .cursor(rune::Cursor::Text)
            .on_wheel(move |s: &mut Cacharrito, event, tx| {
                if event.cancelled || !s.wheel_on_pane(pane_id, event.dy, tx) {
                    tx.live_only();
                }
                true
            })
            .on_drag(move |s: &mut Cacharrito, drag, tx| s.drag(drag, tx, pane_id))
            .on_secondary_press(move |s: &mut Cacharrito, press, tx: &mut Tx| {
                if s.focused != Some(pane_id) {
                    let _ = s.focus_pane_from_ui(pane_id, tx);
                }
                s.open_terminal_menu((press.x, press.y));
            })
    }

    /// Open the inline rename editor for a tab (double-click). The
    /// editor seeds with the current manual title, or empty when there
    /// is none (the automatic name shows as placeholder, so confirming
    /// untouched never pins the automatic name as a manual one).
    pub(super) fn begin_tab_rename(&mut self, tab_id: TabId, tx: &mut Tx) -> bool {
        if self.scene.is_some() {
            return false;
        }
        if self.tab != Some(tab_id) && !self.select_tab(tab_id, tx) {
            return false;
        }
        let manual = self
            .session
            .as_ref()
            .and_then(|session| session.layout().tabs.iter().find(|t| t.id == tab_id))
            .and_then(|tab| tab.manual_title.clone());
        self.rename_edit = rune::TextEdit::new(manual.as_deref().unwrap_or_default());
        self.rename_edit.focused = true;
        self.editing_tab = Some(tab_id);
        tx.focus(format!("cacharrito.tab.rename.{}", tab_id.value()), false);
        tx.request_poll();
        true
    }

    /// Confirm the editor: trimmed text becomes the manual title
    /// (empty clears it back to automatic). Focus returns to the
    /// terminal and the window title follows the tab label.
    fn confirm_tab_rename(&mut self, tx: &mut Tx) -> bool {
        let Some(tab_id) = self.editing_tab.take() else {
            return false;
        };
        self.rename_edit.focused = false;
        let text = self.rename_edit.text.clone();
        if let Some(session) = self.session.as_mut() {
            session.set_tab_title(tab_id, Some(text));
        }
        self.refresh_window_title(tx);
        tx.blur();
        tx.request_poll();
        true
    }

    /// Cancel the editor without touching the session.
    fn cancel_tab_rename(&mut self, tx: &mut Tx) -> bool {
        if self.editing_tab.take().is_none() {
            return false;
        }
        self.rename_edit.focused = false;
        tx.blur();
        true
    }

    /// Keys handled before the rename field's editor: Enter confirms,
    /// Escape cancels. True = consumed (nothing reaches the PTY).
    pub(super) fn rename_field_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match event.key {
            rune::Key::Escape => self.cancel_tab_rename(tx),
            rune::Key::Enter => self.confirm_tab_rename(tx),
            _ => false,
        }
    }

    fn action_new_tab(&mut self, tx: &mut Tx) -> bool {
        let cwd = self.inherited_cwd();
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        if let Err(error) = session.open_tab_in(self.applied_size.normalised(), cwd.as_deref()) {
            eprintln!("cacharrito: cannot open a tab: {error}");
            return false;
        }
        self.focus_changed(tx);
        // The new tab is focused; record its cwd even if the sync path returned early.
        self.remember_active_cwd();
        true
    }

    fn action_close_tab(&mut self, tx: &mut Tx) -> bool {
        let Some(tab) = self.tab else {
            return false;
        };
        self.close_tab(tab, tx)
    }

    /// Close `tab` immediately, preserving the active tab when an inactive one is closed.
    fn close_tab(&mut self, tab: TabId, tx: &mut Tx) -> bool {
        let closing_active = self.tab == Some(tab);
        let closing_cwd = if closing_active {
            self.active_pane_cwd()
        } else {
            None
        };
        // Remember the tab's panes so their cached targets can be
        // dropped once the session has forgotten them.
        let closed_panes: Vec<PaneId> = self
            .session
            .as_ref()
            .and_then(|session| {
                session
                    .layout()
                    .tabs
                    .iter()
                    .find(|t| t.id == tab)
                    .map(|t| cacharrito_core::session::layout::leaves(&t.layout))
            })
            .unwrap_or_default();
        if self.editing_tab == Some(tab) {
            self.editing_tab = None;
            self.rename_edit.focused = false;
        }
        let remaining = {
            let Some(session) = self.session.as_mut() else {
                return false;
            };
            if !session.close_tab(tab) {
                return false;
            }
            session.tab_count()
        };
        if self.hovered_tab == Some(tab) {
            self.hovered_tab = None;
        }
        if remaining == 0 {
            self.remember_cwd(closing_cwd.or_else(|| self.cwd.clone()));
            for pane_id in &closed_panes {
                self.pane_targets.remove(pane_id);
            }
            tx.quit();
            return true;
        }
        if closing_active {
            self.focus_changed(tx);
            for pane_id in &closed_panes {
                self.pane_targets.remove(pane_id);
            }
            return true;
        }
        for pane_id in &closed_panes {
            self.pane_targets.remove(pane_id);
        }
        self.remember_active_cwd();
        tx.request_poll();
        true
    }

    fn action_cycle_tab(&mut self, delta: isize, tx: &mut Tx) -> bool {
        let Some(session) = self.session.as_mut() else {
            return false;
        };
        let layout = session.layout();
        let count = layout.tabs.len();
        if count < 2 {
            return false;
        }
        let current = layout
            .tabs
            .iter()
            .position(|tab| Some(tab.id) == layout.focused_tab)
            .unwrap_or(0);
        let next = (current as isize + delta).rem_euclid(count as isize) as usize;
        let id = layout.tabs[next].id;
        session.focus_tab(id) && self.focus_changed(tx)
    }

    fn focus_changed(&mut self, tx: &mut Tx) -> bool {
        if !self.sync_focus() {
            return false;
        }
        self.status = Status::Running;
        self.refresh_window_title(tx);
        tx.request_poll();
        true
    }

    // -----------------------------------------------------------------
    // Settings panel (M9 MVP)
    // -----------------------------------------------------------------

    /// Open or focus the settings window.
    pub(super) fn toggle_settings(&mut self, tx: &mut Tx) -> bool {
        tx.blur();
        if self.settings.window.visible {
            tx.focus_window("settings");
            return true;
        }
        {
            self.settings.window.visible = true;
            tx.open_shared_window(
                rune_settings::window(
                    self.messages.get(crate::i18n::Message::SettingsTitle),
                    super::settings::window_view,
                )
                .on_key(Self::settings_key)
                .on_close(|s, _| s.close_settings())
                .on_open_failed(|s, _, _| s.close_settings()),
            );
            self.settings.section = PanelSection::Appearance;
            self.settings.focus = PanelFocus::Sidebar;
            self.settings.notice = None;
            self.refresh_panel_choices();
            self.settings.shell_edit =
                rune::TextEdit::new(self.config.general.shell.as_deref().unwrap_or_default());
        }
        true
    }

    fn close_settings(&mut self) {
        self.settings.open = false;
        self.settings.window = Default::default();
        self.settings.shell_edit.focused = false;
    }

    fn refresh_panel_choices(&mut self) {
        if let Some(paths) = &self.paths {
            self.settings.theme_options = super::settings::theme_options(paths);
        }
    }

    pub(super) fn settings_select_section(&mut self, section: PanelSection, tx: &mut Tx) {
        self.settings.section = section;
        self.settings.focus = PanelFocus::Sidebar;
        self.settings.shell_edit.focused = false;
        tx.request_poll();
    }

    /// Validate-then-save one panel edit. The candidate is built first and
    /// runs the same validation as the loader; on any error nothing is
    /// written and the panel shows the diagnostics. `save` itself is
    /// comment-preserving, atomic and refuses newer-schema files.
    fn settings_persist(
        &mut self,
        edits: PartialConfig,
        mut mutate: impl FnMut(&mut CacharritoConfig),
    ) -> bool {
        if self.config_read_only {
            self.settings.notice = Some(
                self.messages
                    .get(crate::i18n::Message::SettingsReadOnly)
                    .to_owned(),
            );
            return false;
        }
        let Some(paths) = self.paths.clone() else {
            return false;
        };
        let mut candidate = self.config.clone();
        mutate(&mut candidate);
        let mut diagnostics = Diagnostics::default();
        validate(&candidate, &mut diagnostics);
        validate_themes(&candidate, &paths, &mut diagnostics);
        if diagnostics.has_errors() {
            self.settings.notice = Some(diagnostics.render());
            return false;
        }
        match cacharrito_config::save(&paths.config_file, &edits) {
            Ok(_) => {
                let shell_changed = candidate.general.shell != self.config.general.shell;
                self.config = candidate;
                self.rebuild_chrome();
                if shell_changed && let Some(session) = self.session.as_mut() {
                    session.set_shell(self.config.general.shell.clone());
                }
                self.settings.notice = None;
                true
            }
            Err(error) => {
                self.settings.notice = Some(error.to_string());
                false
            }
        }
    }

    fn commit_shell(&mut self, announce_empty: bool) -> bool {
        let text = self.settings.shell_edit.text.trim().to_owned();
        if text.is_empty() {
            if announce_empty {
                self.settings.notice = Some(
                    self.messages
                        .get(crate::i18n::Message::SettingsShellHint)
                        .to_owned(),
                );
            }
            return false;
        }
        if self.config.general.shell.as_deref() == Some(text.as_str()) {
            return false;
        }
        self.settings_persist(
            PartialConfig {
                general: Some(GeneralSection {
                    shell: Some(text.clone()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |config| config.general.shell = Some(text.clone()),
        )
    }

    /// Shell field keys: Enter commits and blurs; Escape is handled by the
    /// panel-level guard, which closes the panel back to the terminal.
    pub(super) fn settings_shell_field_key(
        &mut self,
        event: &rune::KeyEvent,
        _tx: &mut Tx,
    ) -> bool {
        match event.key {
            rune::Key::Enter => {
                self.commit_shell(true);
                self.settings.shell_edit.focused = false;
                true
            }
            _ => false,
        }
    }

    pub(super) fn settings_row_action(&mut self, action: PanelAction, tx: &mut Tx) -> bool {
        let changed = match action {
            PanelAction::Cycle(PanelRow::Theme, dir) => {
                if self.settings.theme_options.is_empty() {
                    self.refresh_panel_choices();
                }
                let label = super::settings::cycled_theme(
                    &self.settings.theme_options,
                    &self.config.ui.theme,
                    dir,
                );
                let selection = ThemeSelection::parse(&label);
                self.settings_persist(
                    PartialConfig {
                        ui: Some(UiSection {
                            theme: Some(label),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.ui.theme = selection.clone(),
                )
            }
            PanelAction::Cycle(PanelRow::Language, dir) => {
                let language = super::settings::cycled_language(self.config.ui.language, dir);
                self.settings_persist(
                    PartialConfig {
                        ui: Some(UiSection {
                            language: Some(language),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.ui.language = language,
                )
            }
            PanelAction::Cycle(PanelRow::WorkingDirectory, dir) => {
                let value = super::settings::cycled_working_directory(
                    self.config.general.working_directory,
                    dir,
                );
                self.settings_persist(
                    PartialConfig {
                        general: Some(GeneralSection {
                            working_directory: Some(value),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.general.working_directory = value,
                )
            }
            PanelAction::Step(PanelRow::FontSize, dir) => {
                let size = super::settings::stepped_font_size(self.config.font.size, dir);
                self.settings_persist(
                    PartialConfig {
                        font: Some(FontSection {
                            size: Some(size),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.font.size = size,
                )
            }
            PanelAction::Step(PanelRow::NotifyAfter, dir) => {
                let seconds = super::settings::stepped_after_seconds(
                    self.config.notifications.after_seconds,
                    dir,
                );
                self.settings_persist(
                    PartialConfig {
                        notifications: Some(NotificationsSection {
                            after_seconds: Some(seconds),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.notifications.after_seconds = seconds,
                )
            }
            PanelAction::Toggle(PanelRow::NotifyEnabled) => {
                let enabled = !self.config.notifications.enabled;
                self.settings_persist(
                    PartialConfig {
                        notifications: Some(NotificationsSection {
                            enabled: Some(enabled),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |config| config.notifications.enabled = enabled,
                )
            }
            PanelAction::Toggle(PanelRow::UpdateAuto) => match rune_updater::status() {
                Some(status) => {
                    rune_updater::request(rune_updater::Action::Automatic(!status.automatic));
                    true
                }
                None => false,
            },
            PanelAction::Press(PanelRow::UpdateCheck) => {
                if rune_updater::status().is_some() {
                    rune_updater::request(rune_updater::Action::Check);
                    true
                } else {
                    false
                }
            }
            PanelAction::Press(PanelRow::OpenConfig) => {
                let Some(paths) = self.paths.clone() else {
                    return false;
                };
                if paths.config_file.exists() {
                    let _ = tx.open_path(paths.config_file.clone());
                } else {
                    self.settings.notice = Some(
                        self.messages
                            .get(crate::i18n::Message::SettingsNoFile)
                            .to_owned(),
                    );
                }
                false
            }
            _ => false,
        };
        if changed {
            tx.request_poll();
        }
        changed
    }

    fn settings_row_for(&self, section: PanelSection, index: usize) -> Option<PanelRow> {
        let rows: &[PanelRow] = match section {
            PanelSection::Appearance => &[PanelRow::Theme, PanelRow::Language, PanelRow::FontSize],
            PanelSection::Terminal => &[PanelRow::Shell, PanelRow::WorkingDirectory],
            PanelSection::Notifications => &[PanelRow::NotifyEnabled, PanelRow::NotifyAfter],
            PanelSection::Updates => &[PanelRow::UpdateCheck, PanelRow::UpdateAuto],
            PanelSection::ConfigFile => &[PanelRow::OpenConfig],
        };
        rows.get(index).copied()
    }

    fn settings_activate(&mut self, dir: i32, tx: &mut Tx) -> bool {
        let PanelFocus::Row(index) = self.settings.focus else {
            return false;
        };
        let Some(row) = self.settings_row_for(self.settings.section, index) else {
            return false;
        };
        let step = if dir == 0 { 1 } else { dir };
        match row {
            PanelRow::Shell => self.commit_shell(true),
            PanelRow::Theme | PanelRow::Language | PanelRow::WorkingDirectory => {
                super::settings::open_selector(self, row);
                true
            }
            PanelRow::FontSize | PanelRow::NotifyAfter => {
                self.settings_row_action(PanelAction::Step(row, step), tx)
            }
            PanelRow::NotifyEnabled | PanelRow::UpdateAuto => {
                self.settings_row_action(PanelAction::Toggle(row), tx)
            }
            PanelRow::UpdateCheck | PanelRow::OpenConfig => {
                self.settings_row_action(PanelAction::Press(row), tx)
            }
        }
    }

    fn settings_move(&mut self, delta: isize, tx: &mut Tx) {
        let managed =
            self.settings.section == PanelSection::Updates && rune_updater::status().is_some();
        match self.settings.focus {
            PanelFocus::Sidebar => {
                self.settings.section = self.settings.section.offset(delta);
            }
            PanelFocus::Row(index) => {
                let count = self.settings.row_count(self.settings.section, managed);
                if count == 0 {
                    self.settings.focus = PanelFocus::Sidebar;
                } else {
                    let next = (index as isize + delta).rem_euclid(count as isize) as usize;
                    self.settings.focus = PanelFocus::Row(next);
                }
            }
        }
        tx.request_poll();
    }

    fn settings_cycle_focus(&mut self, backwards: bool, tx: &mut Tx) {
        let managed =
            self.settings.section == PanelSection::Updates && rune_updater::status().is_some();
        let count = self.settings.row_count(self.settings.section, managed);
        if count == 0 {
            self.settings.focus = PanelFocus::Sidebar;
            return;
        }
        self.settings.focus = match (backwards, self.settings.focus) {
            (false, PanelFocus::Sidebar) => PanelFocus::Row(0),
            (false, PanelFocus::Row(index)) if index + 1 < count => PanelFocus::Row(index + 1),
            (false, PanelFocus::Row(_)) => PanelFocus::Sidebar,
            (true, PanelFocus::Sidebar) => PanelFocus::Row(count - 1),
            (true, PanelFocus::Row(0)) => PanelFocus::Sidebar,
            (true, PanelFocus::Row(index)) => PanelFocus::Row(index - 1),
        };
        if !matches!(self.settings.focus, PanelFocus::Row(0))
            && self.settings.section == PanelSection::Terminal
        {
            self.commit_shell(false);
            self.settings.shell_edit.focused = false;
        }
        tx.request_poll();
    }

    /// Keys while the panel is open: nothing reaches the PTY. Returns false
    /// only to let the focused shell field keep its editing keys.
    fn settings_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        use rune::Key;
        match event.key {
            Key::Escape => {
                if self.settings.window.visible {
                    tx.close_window()
                } else {
                    self.close_settings()
                }
                true
            }
            Key::Tab => {
                self.settings_cycle_focus(event.mods.shift, tx);
                true
            }
            Key::Up => {
                self.settings_move(-1, tx);
                true
            }
            Key::Down => {
                self.settings_move(1, tx);
                true
            }
            Key::Left => {
                let changed = self.settings_activate(-1, tx);
                if !changed {
                    tx.live_only();
                }
                true
            }
            Key::Right => {
                let changed = self.settings_activate(1, tx);
                if !changed {
                    tx.live_only();
                }
                true
            }
            Key::Enter => {
                if self.settings.shell_edit.focused {
                    // The field commits on Enter (settings_shell_field_key).
                    return false;
                }
                let changed = self.settings_activate(0, tx);
                if !changed {
                    tx.live_only();
                }
                true
            }
            Key::Text(ref value) if value == " " && event.mods == rune::Mods::default() => {
                if self.settings.shell_edit.focused {
                    return false;
                }
                let changed = self.settings_activate(0, tx);
                if !changed {
                    tx.live_only();
                }
                true
            }
            _ => {
                if self.settings.shell_edit.focused
                    && self.settings.section == PanelSection::Terminal
                    && self.settings.focus == PanelFocus::Row(0)
                {
                    return false;
                }
                tx.live_only();
                true
            }
        }
    }
    fn action_reload_config(&mut self, tx: &mut Tx) -> bool {
        let Some(paths) = self.paths.clone() else {
            return false;
        };
        let loaded = ConfigLoader::new(paths).load();
        if loaded.diagnostics.has_errors() {
            eprintln!(
                "cacharrito: configuration not reloaded:\n{}",
                loaded.diagnostics.render()
            );
            return false;
        }
        let changed = self.apply_loaded(loaded);
        self.start_reload();
        tx.request_poll();
        changed
    }

    fn action_change_font(&mut self, delta: f32) -> bool {
        let size = (self.config.font.size + delta).clamp(6.0, 72.0);
        if size == self.config.font.size {
            return false;
        }
        self.config.font.size = size;
        self.appearance = Appearance::from_config(&self.config, &self.theme);
        true
    }

    fn action_reset_font(&mut self) -> bool {
        let size = CacharritoConfig::default().font.size;
        if self.config.font.size == size {
            return false;
        }
        self.config.font.size = size;
        self.appearance = Appearance::from_config(&self.config, &self.theme);
        true
    }

    /// Run one bound action; false when it had no visible effect.
    fn run_action(&mut self, action: Action, tx: &mut Tx) -> bool {
        match action {
            Action::Copy => {
                if let Some(text) = self
                    .focused_terminal()
                    .and_then(|term| term.selection_text())
                    && !text.is_empty()
                {
                    tx.copy(text);
                }
                false
            }
            Action::Paste => {
                tx.read_clipboard(|state: &mut Cacharrito, content, tx| {
                    let text = content.text().to_owned();
                    if !text.is_empty() {
                        state.paste(text, tx);
                    }
                });
                true
            }
            Action::Search => self.action_search(tx),
            Action::SplitRight => self.action_split_right(tx),
            Action::SplitDown => self.action_split_down(tx),
            Action::ClosePane => self.action_close_pane(tx),
            Action::FocusNextPane => self.action_focus_pane_cycle(1, tx),
            Action::FocusPreviousPane => self.action_focus_pane_cycle(-1, tx),
            Action::NewTab => self.action_new_tab(tx),
            Action::CloseTab => self.action_close_tab(tx),
            Action::NextTab => self.action_cycle_tab(1, tx),
            Action::PreviousTab => self.action_cycle_tab(-1, tx),
            Action::ReloadConfig => self.action_reload_config(tx),
            Action::OpenSettings => self.toggle_settings(tx),
            Action::ToggleFullscreen => {
                tx.toggle_full_screen();
                true
            }
            Action::IncreaseFontSize => self.action_change_font(1.0),
            Action::DecreaseFontSize => self.action_change_font(-1.0),
            Action::ResetFontSize => self.action_reset_font(),
            Action::Quit => {
                self.remember_active_cwd();
                tx.quit();
                true
            }
            // `keys::bindings` never captures actions without a UI.
            _ => false,
        }
    }
}

/// Human-readable shortcut label (`Ctrl+Shift+T`) for menu hints.
fn format_chord(chord: Chord) -> String {
    let mut parts = Vec::with_capacity(5);
    if chord.modifiers.ctrl {
        parts.push(String::from("Ctrl"));
    }
    if chord.modifiers.alt {
        parts.push(String::from("Alt"));
    }
    if chord.modifiers.shift {
        parts.push(String::from("Shift"));
    }
    if chord.modifiers.super_key {
        parts.push(String::from("Super"));
    }
    parts.push(match chord.key {
        ChordKey::Char('+') => String::from("Plus"),
        ChordKey::Char(character) => character.to_ascii_uppercase().to_string(),
        ChordKey::Enter => String::from("Enter"),
        ChordKey::Escape => String::from("Esc"),
        ChordKey::Tab => String::from("Tab"),
        ChordKey::Backspace => String::from("Backspace"),
        ChordKey::Delete => String::from("Del"),
        ChordKey::Insert => String::from("Ins"),
        ChordKey::Home => String::from("Home"),
        ChordKey::End => String::from("End"),
        ChordKey::PageUp => String::from("PageUp"),
        ChordKey::PageDown => String::from("PageDown"),
        ChordKey::ArrowUp => String::from("↑"),
        ChordKey::ArrowDown => String::from("↓"),
        ChordKey::ArrowLeft => String::from("←"),
        ChordKey::ArrowRight => String::from("→"),
        ChordKey::Function(number) => format!("F{number}"),
    });
    parts.join("+")
}

/// Display label for a tab: manual title, then the focused pane's OSC
/// title, then its cwd basename, then the translated fallback. The
/// precedence itself lives in core (`tab_display_title`) so the window
/// title follows exactly the same rules.
fn tab_label(tab: &cacharrito_core::Tab, pane: Option<&Pane>, messages: Messages) -> String {
    tab_display_title(
        tab,
        pane.map(|p| p.terminal.title()),
        pane.and_then(|p| p.terminal.cwd().map(|c| c.as_path())),
    )
    .unwrap_or_else(|| messages.get(crate::i18n::Message::TabUntitled).to_owned())
}

/// Resolve the terminal theme from the configuration and installed theme files.
fn resolve_theme(config: &CacharritoConfig, paths: &ConfigPaths) -> TermTheme {
    let themes = ThemeRegistry::discover(paths);
    // TODO(theme): follow the XDG portal colour scheme once it is read on the UI thread;
    // until then `auto` resolves to the dark theme.
    themes
        .resolve(
            &config.ui.theme,
            ThemeMode::Dark,
            &config.ui.theme_dark,
            &config.ui.theme_light,
        )
        .unwrap_or_default()
}

/// One-time setup: open the shell, attach its renderer and start the bridges.
pub fn setup(state: &mut Cacharrito, waker: Waker) {
    // Rune re-runs setup after a live code edit; the session and bridges must survive it.
    if state.scene.is_some() || state.session.is_some() {
        return;
    }
    let core = CoreConfig {
        scrollback_lines: state.config.general.scrollback_lines,
        shell: state.config.general.shell.clone(),
        powershell_cwd: state.config.general.powershell_cwd,
        cmd_cwd: state.config.general.cmd_cwd,
        // TODO(terminfo): TERM=cacharrito once the terminfo entry ships; xterm-256color until then.
        term: String::from("xterm-256color"),
        ..CoreConfig::default()
    };
    let requested = state.requested_size.get();
    let size = if requested.cols == 0 || requested.rows == 0 {
        TermSize::new(80, 24)
    } else {
        requested.normalised()
    };
    let mut sessions = SessionManager::new(core);

    let tab = match sessions.open_tab_in(size, state.start_cwd.as_deref()) {
        Ok(tab) => tab,
        Err(error) => {
            state.status = Status::Failed(error.to_string());
            return;
        }
    };
    state.tab = Some(tab);

    let Some(pane) = sessions.focused_pane() else {
        state.status = Status::Failed(String::from("the session opened no pane"));
        state.session = Some(sessions);
        return;
    };
    state.focused = Some(pane);

    state.applied_size = size;
    state.status = Status::Running;
    state.bridge = wake::WakeBridge::spawn(sessions.wake().clone(), waker.clone());
    state.waker = Some(waker);
    state.start_reload();
    state.session = Some(sessions);
    state.absorb_damage(FrameDamage::whole());
    state.remember_active_cwd();
}

/// Per-frame drain. Returns true only when something visible changed.
pub fn poll(state: &mut Cacharrito, t: f64, tx: &mut Tx) -> bool {
    if state.scene.is_some() {
        return false;
    }
    let mut changed = state.pump_reload();
    let focus_changed = state.sync_focus();
    if focus_changed {
        state.refresh_window_title(tx);
    }
    changed |= focus_changed;

    let requested = state.requested_size.get();
    if requested.cols > 0 && requested.rows > 0 {
        let size = requested.normalised();
        if size != state.applied_size {
            let tabs: Vec<TabId> = state
                .session
                .as_ref()
                .map(|session| session.layout().tabs.iter().map(|tab| tab.id).collect())
                .unwrap_or_default();
            if let Some(session) = state.session.as_mut() {
                let mut resized = false;
                for tab in tabs {
                    resized |= session.resize_tab(tab, size);
                }
                if resized {
                    state.applied_size = size;
                    changed = true;
                }
            }
        }
    }

    let budget = state
        .session
        .as_ref()
        .map(|session| session.config().parse_budget())
        .unwrap_or_default();
    let panes_damage = state
        .session
        .as_mut()
        .and_then(|session| session.poll_if_needed_panes(budget));
    if let Some(panes_damage) = panes_damage {
        let focused = state.focused;
        for (pane_id, damage) in panes_damage {
            if state.absorb_damage_for(pane_id, damage) {
                changed = true;
                // New output (or a resize) in the focused pane moved
                // grid lines: cached search matches are stale. Mark
                // dirty now, rebuild lazily on the next search gesture
                // -- never here in the paint path. Background panes do
                // not invalidate the focused pane's search.
                if state.search.open && Some(pane_id) == focused {
                    state.search.dirty = true;
                    state.clear_search_highlights();
                }
            }
        }
    }
    // A synchronized update can start after visible output in the same PTY batch.
    if let Some(deadline) = state
        .session
        .as_ref()
        .and_then(SessionManager::next_deadline)
    {
        tx.wake_after(deadline.saturating_duration_since(std::time::Instant::now()));
    }
    if state.session.as_ref().is_some_and(SessionManager::has_wake) {
        // Leftover bytes or a queued resize: one more round in this frame.
        tx.request_poll();
    }

    let events = state
        .session
        .as_mut()
        .map(SessionManager::take_events)
        .unwrap_or_default();
    for (pane, event) in events {
        state.handle_event(pane, event, tx);
    }
    // A pending update fires as soon as every pane is back at a prompt.
    state.apply_pending_update(tx);
    // The core stores pane title/cwd directly (OSC 0/2/7 and the Linux /proc fallback); mirror
    // the focused pane's latest metadata into app state for the window title and persistence.
    let metadata = state
        .session
        .as_ref()
        .and_then(|session| state.focused.and_then(|pane| session.pane(pane)))
        .map(|pane| {
            (
                pane.terminal.title().to_owned(),
                pane.terminal.cwd().cloned(),
            )
        });
    if let Some((title, cwd)) = metadata {
        let mut meta_changed = false;
        if state.cwd != cwd {
            state.cwd = cwd;
            state.remember_active_cwd();
            meta_changed = true;
        }
        if state.title != title {
            state.title = title;
            meta_changed = true;
        }
        if meta_changed {
            state.refresh_window_title(tx);
            changed = true;
        }
    }
    changed |= state.sync_tab_labels();

    // A shell that exits closes only its own pane; the tab (and app)
    // survive while sibling panes remain. The last pane of a tab goes
    // through close_tab, and the last tab quits, as before.
    let exited_panes: Vec<PaneId> = state
        .session
        .as_ref()
        .map(|session| {
            session
                .panes()
                .filter(|pane| matches!(pane.terminal.state(), PaneState::Exited(_)))
                .map(|pane| pane.id)
                .collect()
        })
        .unwrap_or_default();
    let mut closed_panes: Vec<PaneId> = Vec::new();
    for pane_id in exited_panes {
        let placement = state.session.as_ref().and_then(|session| {
            let tab = session.tab_of(pane_id)?;
            let leaves = session
                .layout()
                .tabs
                .iter()
                .find(|t| t.id == tab)
                .map(|t| cacharrito_core::session::layout::leaves(&t.layout).len())
                .unwrap_or(0);
            Some((tab, leaves))
        });
        let Some((tab, leaf_count)) = placement else {
            continue;
        };
        if leaf_count > 1 {
            let closed = state
                .session
                .as_mut()
                .is_some_and(|session| session.close_pane(pane_id));
            if closed {
                closed_panes.push(pane_id);
                changed = true;
            }
        } else {
            state.close_tab(tab, tx);
            changed = true;
            if state
                .session
                .as_ref()
                .is_none_or(|session| session.tab_count() == 0)
            {
                return true;
            }
        }
    }
    if !closed_panes.is_empty() {
        // Core focus already fell to a surviving sibling; mirror that
        // into targets/search/title, then drop the dead panes' caches.
        if state.sync_focus() {
            state.refresh_window_title(tx);
        }
        for pane_id in &closed_panes {
            state.pane_targets.remove(pane_id);
        }
    }

    let blinking = tx.window_visible()
        && matches!(state.status, Status::Running)
        && state.target.cursor.visible
        && !state.reduced_motion.get();
    if blinking {
        let on = blink_on_at(t);
        if on != state.blink_on {
            state.blink_on = on;
            changed = true;
        }
        // One frame at the next blink boundary (~2 wakes/s), never a 60 Hz animation.
        tx.wake_after(blink_remaining(t));
    } else if !state.blink_on {
        state.blink_on = true;
        changed = true;
    }

    changed
}

/// Route one key: a configured chord first, then the focused PTY.
pub fn on_key(state: &mut Cacharrito, event: &KeyEvent, tx: &mut Tx) -> bool {
    if state.scene.is_some() {
        return false;
    }
    if state.menu.is_some() {
        return state.menu_key(event, tx);
    }
    if state.search.open {
        // The bar is open: nothing may reach the PTY. A focused field
        // keeps its keys (search_field_key handles Escape/Enter there);
        // this guard covers the toggle chord and the unfocused case.
        if keys::action(&state.bindings, event) == Some(Action::Search) {
            state.close_search(tx);
            return true;
        }
        match event.key {
            rune::Key::Escape => {
                state.close_search(tx);
                return true;
            }
            rune::Key::Enter => {
                if !state.search_navigate(if event.mods.shift { -1 } else { 1 }) {
                    tx.live_only();
                }
                return true;
            }
            _ => {}
        }
        if state.search.edit.focused {
            // Let the focused field keep its keys.
            return false;
        }
        // Unfocused bar: text editing goes to the query; every other key
        // is swallowed instead of reaching the shell.
        match &event.key {
            rune::Key::Text(value) if !event.mods.ctrl && !event.mods.alt && !event.mods.logo => {
                state.search.edit.text.push_str(value);
                state.recompute_search();
            }
            rune::Key::Backspace => {
                state.search.edit.text.pop();
                state.recompute_search();
            }
            _ => {}
        }
        return true;
    }
    if state.settings.open {
        // The panel is open: nothing may reach the PTY (search above is
        // the same pattern). Esc closes back to the terminal. False means
        // the shell field keeps the key (text editing).
        return state.settings_key(event, tx);
    }
    if event.key == rune::Key::ContextMenu
        || (event.mods == rune::Mods::SHIFT && event.key == rune::Key::Function(10))
    {
        state.open_terminal_menu((24.0, super::tabs::BAR_HEIGHT + 8.0));
        return true;
    }
    if let Some(action) = keys::action(&state.bindings, event) {
        // A bound chord is consumed even when the action is a no-op: letting it fall
        // through could send Ctrl+Shift+C to the shell as an interrupt.
        let visible = state.run_action(action, tx);
        if !visible {
            // Nothing the view reads changed; Tx effects (copy, quit, ...) still run.
            tx.live_only();
        }
        return true;
    }
    if event.mods == rune::Mods::SHIFT {
        let command = match event.key {
            rune::Key::PageUp => Some(ScrollCommand::PageUp),
            rune::Key::PageDown => Some(ScrollCommand::PageDown),
            _ => None,
        };
        if let Some(command) = command {
            if !state.scroll(command) {
                tx.live_only();
            }
            return true;
        }
    }
    let Some(input) = keys::key_input(event) else {
        return false;
    };
    let moved = state.follow_prompt();
    let handled = state.send(UiInput::Key(input));
    if handled && !moved {
        // The echo returns through the PTY wake; this event changes nothing the view reads.
        tx.live_only();
    }
    handled
}

/// Whether the update pill shows: only a managed install with a verified
/// new version staged (rune_updater::ready()) gets one; source builds
/// never reserve the row. The pill applies the same gate to the
/// button itself.
fn update_pill_visible(has_ready_version: bool) -> bool {
    has_ready_version
}

/// Localized visible update-pill text: a short fixed label with no
/// version. The version only goes into the pill's help text
/// (update_pill_label).
fn update_pill_label(title: &str, version: &str) -> String {
    format!("{title} · {version}")
}

fn update_pill_title(messages: Messages, pending: bool) -> &'static str {
    if pending {
        messages.get(crate::i18n::Message::UpdatePending)
    } else {
        messages.get(crate::i18n::Message::UpdatePill)
    }
}

/// The Capturador-style update pill: accent-tinted button painting the
/// short localized label plus a trailing down-arrow icon (the same
/// text-glyph approach as the gear and "+" in the tab bar). The version stays
/// out of the visible pill and only appears in its label/help text.
/// Clicking installs and restarts (`request_update`); while an update
/// is pending on busy work it stays disabled. Used in the tab bar's
/// right-hand `row()` (next to the gear) and, only when the configured
/// tab bar is `never`, inside `update_pill_bar` (a horizontal `row()`
/// strip whose height is subtracted from `terminal_height`).
pub(super) fn update_pill_button(
    accent: rune::Color,
    label: &str,
    help: &str,
    pending: bool,
    height: f32,
) -> rune::El {
    let mut button = rune::el()
        .key("rune-update")
        .h(height)
        .px(8.0)
        .center()
        .radius(10.0)
        .fill(accent.alpha(0.12))
        .role("button")
        .label(help.to_owned())
        .help(help.to_owned())
        .disabled(pending)
        .focusable(!pending)
        .child(
            rune::row()
                .gap(4.0)
                .items_center()
                .child(
                    rune::text(label.to_owned())
                        .font(rune::TextStyle::new(12.0, 600.0))
                        .color(accent),
                )
                .child(
                    rune::text("↓")
                        .font(rune::TextStyle::new(14.0, 600.0))
                        .color(accent),
                ),
        );
    if !pending {
        button = button.hover_fill(accent.alpha(0.22)).on_press(
            move |state: &mut Cacharrito, tx: &mut Tx| {
                state.request_update(tx);
            },
        );
    }
    button
}

/// Horizontal top bar used only when `tab-bar = "never"` and a signed update
/// is ready. Keeps the update pill inside a `row()` container (never directly
/// in the root `col()`), matching the tab bar's padding and 1 px bottom border.
fn update_pill_bar(appearance: &Appearance, label: &str, help: &str, pending: bool) -> El {
    let ui = appearance.ui;
    rune::col()
        .key("cacharrito.update.bar")
        .w_full()
        .h(UPDATE_BAR_HEIGHT)
        .fill(ui.background)
        .child(
            rune::row()
                .w_full()
                .h(UPDATE_BAR_HEIGHT - 1.0)
                .px(4.0)
                .gap(4.0)
                .items_center()
                .child(rune::el().grow(1.0).min_w(0.0))
                .child(update_pill_button(ui.accent, label, help, pending, 23.0)),
        )
        .child(rune::el().w_full().h(1.0).fill(ui.border))
}

/// Whether one pane has work in progress. Only a running pane back at a
/// prompt (PromptStart) or just past a finished command
/// (CommandFinished) is idle; a pane with no mark yet (shell starting,
/// or no OSC 133 shell integration) counts as busy so an update never
/// interrupts unknown work.
fn pane_has_work_in_progress(mark: Option<PromptMark>, state: PaneState) -> bool {
    matches!(state, PaneState::Running)
        && !matches!(
            mark,
            Some(PromptMark::PromptStart | PromptMark::CommandFinished(_))
        )
}
/// Paint the window: terminal grid, cursor overlay or the empty state.
pub fn view(state: &Cacharrito, cx: &mut Cx<Cacharrito>) -> El {
    // Keep pointer presses on the tab bar from stealing keyboard focus from the terminal.
    cx.keyboard_focus_only();
    let (width, window_height) = cx.window_size();
    state.viewport.set((width, window_height));
    let height = window_height;
    // The update pill lives in the tab bar's right-hand group (next to the
    // gear); it no longer reserves a row of its own above the bar.
    let update = if update_pill_visible(rune_updater::ready().is_some()) {
        rune_updater::ready().map(|version| {
            let title = update_pill_title(state.messages, state.update_pending);
            (
                title,
                update_pill_label(title, &version.to_string()),
                state.update_pending,
            )
        })
    } else {
        None
    };
    let reduced_motion = cx.is_reduced_motion();
    state.reduced_motion.set(reduced_motion);

    // A ready update pulls the bar in (unless it is configured `never`),
    // so the pill always sits next to the gear inside the tab bar's row().
    // Neither `tabs::view` nor `update_pill_bar` is wrapped in `rune::memo`,
    // so the pill appears immediately when `rune_updater::ready()` updates.
    let show_tabs = state.tab_bar_visible()
        || (update.is_some() && !matches!(state.config.ui.tab_bar, TabBar::Never));
    let show_update_bar = !show_tabs && update.is_some();
    let bar_height = if show_tabs {
        tabs::BAR_HEIGHT
    } else if show_update_bar {
        UPDATE_BAR_HEIGHT
    } else {
        0.0
    };
    let search_height = if state.search.open {
        SEARCH_BAR_HEIGHT
    } else {
        0.0
    };
    let terminal_height = (height - bar_height - search_height).max(0.0);
    let metrics = state.metrics();
    state
        .requested_size
        .set(state.grid_size(width, terminal_height, metrics));

    let mut root = rune::col()
        .w_full()
        .h_full()
        .fill(state.appearance.background);
    // Only a bar configured "never" renders a dedicated slim top bar,
    // keeping the pill inside a horizontal `row()` container (never
    // directly in the root `col()`) and reserving its height above.
    if show_update_bar && let Some((label, help, pending)) = &update {
        root = root.child(update_pill_bar(&state.appearance, label, help, *pending));
    }
    if show_tabs {
        let entries = state.tab_entries();
        let editing = state.editing_tab.map(|id| (id, &state.rename_edit));
        if let Some(bar) = tabs::view(
            &entries,
            width,
            &state.appearance,
            state.messages,
            editing,
            state.settings.open || state.settings.window.visible,
            update
                .as_ref()
                .map(|(label, help, pending)| (*label, help.as_str(), *pending)),
        ) {
            root = root.child(bar);
        }
    }
    let mut root = root;
    if state.settings.open {
        return super::settings::view(state);
    } else if state.target.buffer.row_count() == 0 {
        let detail = state.detail();
        root = root.child(state.empty_state(detail.as_deref()));
    } else {
        let (pad_x, pad_y) = state.padding();
        let body = state.pane_tree_view(
            metrics,
            reduced_motion,
            (width - 2.0 * pad_x).max(0.0),
            (terminal_height - 2.0 * pad_y).max(0.0),
        );
        root = root.child(
            rune::el()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .px(pad_x)
                .py(pad_y)
                .child(body),
        );
        if state.search.open {
            root = root.child(state.search_bar());
        }
    }
    if let Some(menu) = &state.menu {
        root = root.child(menu::view(
            menu,
            &state.appearance,
            state.messages,
            width,
            window_height,
        ));
    }
    root
}

/// Pointer positions are in local layout points, while history uses negative lines.
fn hit_cell(
    x: f32,
    y: f32,
    metrics: Metrics,
    size: TermSize,
    offset: usize,
) -> (GridPoint, SelectionSide) {
    let x = x.max(0.0) / metrics.cell_w;
    let col = (x as usize).min(usize::from(size.cols.saturating_sub(1)));
    let row = ((y / metrics.line_h) as usize).min(usize::from(size.rows.saturating_sub(1)));
    let side = if x < col as f32 + 0.5 {
        SelectionSide::Left
    } else {
        SelectionSide::Right
    };
    (
        GridPoint {
            line: row as i32 - offset as i32,
            col,
        },
        side,
    )
}

/// Whether the block cursor is in its visible half-period at time `t` (seconds).
fn blink_on_at(t: f64) -> bool {
    ((t / CURSOR_BLINK_SECONDS) as u64).is_multiple_of(2)
}

/// Time from `t` to the next blink boundary, clamped away from zero.
fn blink_remaining(t: f64) -> Duration {
    let phase = t.rem_euclid(CURSOR_BLINK_SECONDS);
    Duration::from_secs_f64((CURSOR_BLINK_SECONDS - phase).max(0.001))
}

/// Whole cells of `cell` points that fit in `available`, at least one.
///
/// Floors so a partially visible cell is never requested from the terminal, and clamps to
/// `u16` because that is the largest grid `TermSize` can address.
fn cells(available: f32, cell: f32) -> u16 {
    (available.max(cell) / cell)
        .floor()
        .clamp(1.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};

    use cacharrito_core::pty::MockPty;
    use cacharrito_core::session::{PaneSpawner, TerminalSession, WakeHandle};
    use cacharrito_core::vt::VtEmulator;
    use cacharrito_core::{ExitStatus, PtyError};
    use rune::{Env, Key as RuneKey, KeyEvent as RuneKeyEvent, Mods, PointerButton, Runtime};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir()
                .join(format!("cacharrito-ui-{label}-{}-{id}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }

        fn paths(&self) -> ConfigPaths {
            let config_dir = self.0.join("config").join("cacharrito");
            ConfigPaths {
                config_file: config_dir.join("config.toml"),
                themes_dir: config_dir.join("themes"),
                config_dir,
                system_config_dirs: Vec::new(),
                data_theme_dirs: Vec::new(),
                state_dir: self.0.join("state").join("cacharrito"),
                cache_dir: self.0.join("cache").join("cacharrito"),
            }
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[derive(Clone, Default)]
    struct UiSpawnLog {
        handles: Arc<Mutex<Vec<cacharrito_core::pty::MockPtyHandle>>>,
        cwds: Arc<Mutex<Vec<Option<PathBuf>>>>,
    }

    impl UiSpawnLog {
        fn handles(&self) -> Vec<cacharrito_core::pty::MockPtyHandle> {
            self.handles.lock().unwrap().clone()
        }

        fn cwds(&self) -> Vec<Option<PathBuf>> {
            self.cwds.lock().unwrap().clone()
        }
    }

    struct UiSpawner {
        log: UiSpawnLog,
    }

    impl PaneSpawner for UiSpawner {
        fn spawn(&mut self, size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError> {
            self.spawn_in(size, wake, None)
        }

        fn spawn_in(
            &mut self,
            size: TermSize,
            _wake: WakeHandle,
            cwd: Option<&Path>,
        ) -> Result<TerminalSession, PtyError> {
            self.log
                .cwds
                .lock()
                .unwrap()
                .push(cwd.map(Path::to_path_buf));
            let pty = MockPty::new();
            self.log.handles.lock().unwrap().push(pty.handle());
            let mut terminal = TerminalSession::new(Box::new(pty));
            terminal.set_cwd(cwd.map(Path::to_path_buf));
            terminal.attach_emulator(Box::new(VtEmulator::from_config(
                size,
                &CoreConfig::default(),
            )));
            Ok(terminal)
        }
    }

    fn app_with_mock_session(
        label: &str,
        config: CacharritoConfig,
        cli: Cli,
    ) -> (Cacharrito, UiSpawnLog, TempRoot) {
        let root = TempRoot::new(label);
        let log = UiSpawnLog::default();
        let spawner = UiSpawner { log: log.clone() };
        let size = TermSize::new(80, 24);
        let mut session = SessionManager::with_spawner(CoreConfig::default(), Box::new(spawner));
        session
            .open_tab_in(size, Some(root.path()))
            .expect("first tab");
        let loaded = Loaded {
            config,
            paths: root.paths(),
            ..Loaded::default()
        };
        let mut app = Cacharrito::new_with_cli(loaded, cli);
        app.session = Some(session);
        app.applied_size = size;
        app.status = Status::Running;
        app.sync_focus();
        (app, log, root)
    }

    fn runtime(app: Cacharrito) -> Runtime<Cacharrito> {
        let mut rt = Runtime::new(app, view, (800.0, 480.0), Env::new(true, 1.0));
        rt.on_key = Some(on_key);
        rt.poll = Some(poll);
        rt.frame(0.0);
        rt
    }

    fn key(key: RuneKey, mods: Mods) -> RuneKeyEvent {
        RuneKeyEvent { key, mods }
    }

    fn mods(ctrl: bool, shift: bool) -> Mods {
        Mods {
            ctrl,
            shift,
            ..Mods::NONE
        }
    }

    fn settle_frames(rt: &mut Runtime<Cacharrito>, t: &mut f64, frames: usize) {
        for _ in 0..frames {
            *t += 0.016;
            rt.frame(*t);
        }
    }

    fn assert_pane_size(
        rt: &Runtime<Cacharrito>,
        pane: PaneId,
        handle: &cacharrito_core::pty::MockPtyHandle,
        expected: TermSize,
    ) {
        let session = rt.state.session.as_ref().expect("session");
        let pane = session.pane(pane).expect("pane");
        assert_eq!(pane.size, expected, "pane layout size");
        assert_eq!(
            pane.terminal.emulator().expect("emulator").view().size,
            expected,
            "emulator grid size"
        );
        let pty = handle.resizes().last().copied().expect("PTY was resized");
        assert_eq!(
            (pty.cols, pty.rows),
            (expected.cols, expected.rows),
            "PTY size"
        );
    }

    fn row_text(buffer: &ViewBuffer, row: usize) -> String {
        buffer
            .row(row)
            .expect("row inside the grid")
            .cells
            .iter()
            .filter(|cell| cell.width != 0)
            .map(|cell| cell.ch)
            .collect::<String>()
            .trim_end()
            .to_owned()
    }

    fn pump_output(
        rt: &mut Runtime<Cacharrito>,
        handle: &cacharrito_core::pty::MockPtyHandle,
        bytes: &[u8],
        t: f64,
    ) {
        handle.push_output(bytes);
        rt.state.session.as_mut().unwrap().wake().wake();
        rt.frame(t);
    }

    #[test]
    fn tab_shortcuts_click_close_middle_click_and_terminal_focus() {
        let (app, log, _root) =
            app_with_mock_session("tabs-ui", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 1);
        assert!(
            rt.find("cacharrito.tabbar").is_none(),
            "auto hides a single tab"
        );

        // Ctrl+Shift+T opens a second tab and inherits the active cwd.
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        rt.frame(0.016);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 2);
        assert!(rt.find("cacharrito.tabbar").is_some());
        let cwds = log.cwds();
        assert!(cwds[0].is_some());
        assert_eq!(cwds[1], cwds[0], "new tab inherits the active tab cwd");
        let first_id = rt.state.session.as_ref().unwrap().layout().tabs[0].id;
        let second_id = rt.state.session.as_ref().unwrap().layout().tabs[1].id;
        let handles = log.handles();

        // Switch to the first tab, refill its buffer, then open a third tab by click.
        rt.click(&format!("cacharrito.tab.{}", first_id.value()));
        rt.frame(0.032);
        pump_output(&mut rt, &handles[0], b"FIRST\r\n", 0.048);
        assert_eq!(row_text(&rt.state.target.buffer, 0), "FIRST");
        rt.click("cacharrito.tab.new");
        rt.frame(0.064);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 3);
        let third_id = rt.state.session.as_ref().unwrap().layout().tabs[2].id;
        assert_eq!(rt.state.tab, Some(third_id));

        // Click the first tab and verify the active buffer shows its content.
        rt.click(&format!("cacharrito.tab.{}", first_id.value()));
        rt.frame(0.080);
        assert_eq!(rt.state.tab, Some(first_id));
        assert_eq!(row_text(&rt.state.target.buffer, 0), "FIRST");

        // Output in a hidden tab must not alter the active buffer; switching shows it.
        pump_output(&mut rt, &handles[1], b"SECOND\r\n", 0.096);
        assert_eq!(row_text(&rt.state.target.buffer, 0), "FIRST");
        rt.key(key(RuneKey::Tab, mods(true, false)));
        rt.frame(0.112);
        assert_eq!(rt.state.tab, Some(second_id));
        assert_eq!(row_text(&rt.state.target.buffer, 0), "SECOND");

        // Ctrl+Shift+Tab and Ctrl+PageUp/PageDown cycle tabs.
        rt.key(key(RuneKey::Tab, mods(true, true)));
        rt.frame(0.128);
        assert_eq!(rt.state.tab, Some(first_id));
        rt.key(key(RuneKey::PageDown, mods(true, false)));
        rt.frame(0.144);
        assert_eq!(rt.state.tab, Some(second_id));
        rt.key(key(RuneKey::PageUp, mods(true, false)));
        rt.frame(0.160);
        assert_eq!(rt.state.tab, Some(first_id));

        // Pointer clicks never take keyboard focus away from the terminal.
        assert!(!rt.has_focus(), "tab clicks must not focus a control");
        let handles = log.handles();
        let before = handles[0].written().len();
        rt.key(key(RuneKey::Tab, Mods::NONE));
        rt.key(key(RuneKey::Up, Mods::NONE));
        rt.key(key(RuneKey::Text(String::from("a")), Mods::NONE));
        rt.frame(0.176);
        assert_eq!(&handles[0].written()[before..], b"\t\x1b[Aa");

        // Close the active tab with its close button; focus moves to a surviving tab.
        rt.click(&format!("cacharrito.tab.close.{}", first_id.value()));
        rt.frame(0.192);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 2);
        assert_eq!(rt.state.tab, Some(second_id));

        // Hovering an inactive tab reveals its close button; closing it keeps the active tab.
        let third_tab = format!("cacharrito.tab.{}", third_id.value());
        let (x, y) = rt.find(&third_tab).expect("third tab");
        rt.pointer_move(x, y);
        rt.frame(0.224);
        let third_close = format!("cacharrito.tab.close.{}", third_id.value());
        assert!(
            rt.find(&third_close).is_some(),
            "hover reveals the close button"
        );
        rt.click(&third_close);
        rt.frame(0.240);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 1);
        assert_eq!(rt.state.tab, Some(second_id));

        // Open another tab, then middle-click the inactive one: the active one survives.
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        rt.frame(0.256);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 2);
        let active_id = rt.state.tab.expect("new tab active");
        let (x, y) = rt
            .find(&format!("cacharrito.tab.{}", second_id.value()))
            .expect("second tab");
        rt.button_down(x, y, PointerButton::Middle);
        rt.button_up(x, y, PointerButton::Middle);
        rt.frame(0.272);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 1);
        assert_eq!(rt.state.tab, Some(active_id));

        // Ctrl+Shift+W closes the last tab and quits the app.
        rt.key(key(RuneKey::Command('w'), mods(true, true)));
        rt.frame(0.288);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 0);
        assert_eq!(
            rt.take_shell_request(),
            Some(rune::Shell::Quit),
            "closing the last tab quits"
        );
    }

    #[test]
    fn shell_exit_closes_its_tab_and_last_tab_quits() {
        let (app, log, _root) =
            app_with_mock_session("shell-exit", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        rt.frame(0.016);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 2);
        let ids: Vec<TabId> = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .layout()
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        let handles = log.handles();

        // The inactive tab's shell exits: that tab closes, active stays put.
        handles[0].set_exit(Some(ExitStatus {
            code: Some(0),
            success: true,
        }));
        rt.state.session.as_mut().unwrap().wake().wake();
        rt.frame(0.032);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 1);
        assert_eq!(rt.state.tab, Some(ids[1]));
        assert!(!rt.quitted());

        // The last shell exits: the app quits.
        handles[1].set_exit(Some(ExitStatus {
            code: Some(0),
            success: true,
        }));
        rt.state.session.as_mut().unwrap().wake().wake();
        rt.frame(0.048);
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 0);
        assert_eq!(rt.take_shell_request(), Some(rune::Shell::Quit));
    }

    #[test]
    fn update_pill_title_is_localized() {
        let en = Messages::new(Language::En);
        let es = Messages::new(Language::Es);
        // Visible pill text is fixed and short: no version.
        assert_eq!(update_pill_title(en, false), "Update");
        assert_eq!(update_pill_title(es, false), "Actualizar");
        assert_eq!(update_pill_title(en, true), "Pending");
        assert_eq!(update_pill_title(es, true), "Pendiente");
        // The version only reaches the pill through its help text.
        assert_eq!(
            update_pill_label(update_pill_title(es, false), "0.2.0"),
            "Actualizar · 0.2.0"
        );
        assert_eq!(
            update_pill_label(update_pill_title(en, true), "0.2.0"),
            "Pending · 0.2.0"
        );
    }

    #[test]
    fn update_pill_shows_only_with_a_ready_version() {
        assert!(update_pill_visible(true));
        assert!(!update_pill_visible(false));
    }

    #[test]
    fn update_pill_bar_reserves_pill_and_border_height() {
        const { assert!(UPDATE_BAR_HEIGHT >= 23.0 + 1.0) }
    }

    #[test]
    fn work_in_progress_follows_osc133_marks() {
        // Idle at a prompt, or just past a finished command: no work.
        assert!(!pane_has_work_in_progress(
            Some(PromptMark::PromptStart),
            PaneState::Running
        ));
        assert!(!pane_has_work_in_progress(
            Some(PromptMark::CommandFinished(Some(0))),
            PaneState::Running
        ));
        // Command started or producing output: work in progress.
        assert!(pane_has_work_in_progress(
            Some(PromptMark::CommandStart),
            PaneState::Running
        ));
        assert!(pane_has_work_in_progress(
            Some(PromptMark::CommandOutput),
            PaneState::Running
        ));
        // No mark yet (shell starting, or no shell integration): busy,
        // so an update never interrupts unknown work blind.
        assert!(pane_has_work_in_progress(None, PaneState::Running));
        // Exited or terminating panes hold no work.
        assert!(!pane_has_work_in_progress(
            Some(PromptMark::CommandOutput),
            PaneState::Exited(ExitStatus {
                code: Some(0),
                success: true,
            }),
        ));
        assert!(!pane_has_work_in_progress(None, PaneState::Terminating));
    }
    #[test]
    fn reported_directory_survives_restart_and_new_tabs_inherit_it() {
        let (app, log, root) =
            app_with_mock_session("cwd-state", CacharritoConfig::default(), Cli::default());
        let paths = root.paths();
        let state_path = paths.state_dir.join(state::STATE_FILE);
        assert!(
            state_path.exists(),
            "opening the first tab persists its cwd"
        );
        let target = root.path().join("moved");
        std::fs::create_dir_all(&target).unwrap();
        #[cfg(not(windows))]
        let canonical = std::fs::canonicalize(&target).unwrap();
        #[cfg(windows)]
        let canonical = target;
        #[cfg(windows)]
        let report = format!("\x1b]9;9;{}\x07", canonical.display());
        #[cfg(not(windows))]
        let report = format!("\x1b]7;file://host{}\x07", canonical.display());
        let mut rt = runtime(app);
        let handles = log.handles();
        pump_output(&mut rt, &handles[0], report.as_bytes(), 0.016);
        assert_eq!(state::load_last_cwd(&paths), Some(canonical.clone()));
        assert_eq!(
            resolve_start_dir(&CacharritoConfig::default(), &paths, &Cli::default()),
            Some(canonical.clone())
        );
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        rt.frame(0.032);
        let cwds = log.cwds();
        assert_eq!(cwds[1], Some(canonical));
    }

    #[test]
    fn startup_precedence_cli_then_explicit_config_then_last_state() {
        let root = TempRoot::new("startup-dir");
        let paths = root.paths();
        let last = root.path().join("last");
        let cli_dir = root.path().join("cli");
        std::fs::create_dir_all(&last).unwrap();
        std::fs::create_dir_all(&cli_dir).unwrap();
        state::save_last_cwd(&paths, &last).unwrap();

        let mut config = CacharritoConfig::default();
        assert_eq!(config.general.working_directory, WorkingDirectory::Last);
        assert_eq!(
            resolve_start_dir(&config, &paths, &Cli::default()).as_deref(),
            Some(last.as_path())
        );
        let cli = Cli {
            working_directory: Some(cli_dir.clone()),
        };
        assert_eq!(
            resolve_start_dir(&config, &paths, &cli).as_deref(),
            Some(cli_dir.as_path())
        );

        config.general.working_directory = WorkingDirectory::Home;
        assert_eq!(
            resolve_start_dir(&config, &paths, &cli).as_deref(),
            Some(cli_dir.as_path()),
            "explicit CLI overrides home"
        );
        assert_eq!(
            resolve_start_dir(&config, &paths, &Cli::default()),
            home_dir().filter(|dir| dir.is_dir()),
            "home overrides the stored last cwd"
        );
        config.general.working_directory = WorkingDirectory::Inherit;
        assert_eq!(
            resolve_start_dir(&config, &paths, &Cli::default()),
            current_dir()
        );

        // Missing or corrupt state falls back to the current directory.
        std::fs::write(paths.state_dir.join(state::STATE_FILE), "[broken").unwrap();
        config.general.working_directory = WorkingDirectory::Last;
        assert_eq!(
            resolve_start_dir(&config, &paths, &Cli::default()),
            fallback_start_dir()
        );
    }

    #[test]
    fn resizing_covers_hidden_old_and_new_tabs() {
        let (app, log, _root) =
            app_with_mock_session("tab-resize", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        settle_frames(&mut rt, &mut t, 6);
        let grid0 = rt.state.requested_size.get().normalised();
        assert_eq!(rt.state.applied_size, grid0);
        let handles = log.handles();
        let first_pane = rt.state.session.as_ref().unwrap().layout().tabs[0]
            .focused_pane
            .unwrap();
        assert_pane_size(&rt, first_pane, &handles[0], grid0);

        // Opening a second tab with `tab-bar = auto` adds the 32 px bar; both tabs must shrink.
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        t += 0.016;
        rt.frame(t);
        settle_frames(&mut rt, &mut t, 8);
        let grid1 = rt.state.requested_size.get().normalised();
        assert!(grid1.rows < grid0.rows, "the tab bar reduces the grid");
        assert_eq!(rt.state.applied_size, grid1);
        let handles = log.handles();
        assert_eq!(handles.len(), 2);
        let layout = rt.state.session.as_ref().unwrap().layout();
        let first_id = layout.tabs[0].id;
        let first_pane = layout.tabs[0].focused_pane.unwrap();
        let second_pane = layout.tabs[1].focused_pane.unwrap();
        assert_pane_size(&rt, first_pane, &handles[0], grid1);
        assert_pane_size(&rt, second_pane, &handles[1], grid1);
        let settled = (handles[0].resizes().len(), handles[1].resizes().len());
        settle_frames(&mut rt, &mut t, 4);
        assert_eq!(
            (handles[0].resizes().len(), handles[1].resizes().len()),
            settled,
            "settled tabs are not resized again"
        );

        // Switching focus keeps every tab at the current grid size.
        rt.click(&format!("cacharrito.tab.{}", first_id.value()));
        settle_frames(&mut rt, &mut t, 3);
        assert_eq!(rt.state.tab, Some(first_id));
        assert_pane_size(&rt, first_pane, &handles[0], grid1);
        assert_pane_size(&rt, second_pane, &handles[1], grid1);
        assert_eq!(
            (handles[0].resizes().len(), handles[1].resizes().len()),
            settled,
            "focus changes do not resize"
        );

        // Resizing the window updates the active and hidden tabs and their PTYs.
        rt.set_viewport((520.0, 340.0), 1.0);
        settle_frames(&mut rt, &mut t, 8);
        let grid2 = rt.state.requested_size.get().normalised();
        assert_ne!(grid2, grid1);
        assert_eq!(rt.state.applied_size, grid2);
        assert_pane_size(&rt, first_pane, &handles[0], grid2);
        assert_pane_size(&rt, second_pane, &handles[1], grid2);
        let settled = (handles[0].resizes().len(), handles[1].resizes().len());
        settle_frames(&mut rt, &mut t, 4);
        assert_eq!(
            (handles[0].resizes().len(), handles[1].resizes().len()),
            settled,
            "window resize applies once per tab"
        );
    }

    #[test]
    fn scenes_and_narrow_many_tabs_render_the_bar() {
        let root = TempRoot::new("scene-tabs");
        let mut app = Cacharrito::new(Loaded {
            config: CacharritoConfig::default(),
            paths: root.paths(),
            ..Loaded::default()
        });
        app.load_scene("tabs-light", OwnedScreen::blank(TermSize::new(20, 5)));
        app.set_scene_tabs(&[
            ("a very long first tab title that must truncate", true),
            ("a very long second tab title that must truncate", false),
            ("a very long third tab title that must truncate", false),
            ("a very long fourth tab title that must truncate", false),
            ("a very long fifth tab title that must truncate", false),
            ("a very long sixth tab title that must truncate", false),
            ("a very long seventh tab title that must truncate", false),
            ("a very long eighth tab title that must truncate", false),
        ]);
        assert!(app.tab_bar_visible());
        let mut rt = Runtime::new(app, view, (360.0, 200.0), Env::new(true, 1.0));
        rt.frame(0.0);
        assert!(rt.find("cacharrito.tabbar").is_some());
        assert!(rt.find("cacharrito.tab.new").is_some());
        assert!(rt.find("cacharrito.tab.0").is_some());
        let elements = rt.elements();
        let strip = elements
            .iter()
            .find(|element| element.key.as_deref() == Some("cacharrito.tabstrip"))
            .expect("tab strip");
        assert!(strip.clips, "the strip is a clipping viewport");
        assert!(strip.scroll_axes[0], "the strip scrolls horizontally");
        assert!(
            strip.rect[0] >= 0.0 && strip.rect[0] + strip.rect[2] <= 360.01,
            "the strip stays inside the narrow window: {:?}",
            strip.rect
        );
        assert!(
            elements
                .iter()
                .any(|element| element.truncate && element.text_cut),
            "long tab titles truncate instead of overflowing"
        );
        // The + sits in the strip after the last tab, so with many tabs in a
        // narrow window it scrolls with the sequence instead of staying put.
        let new_rect = element_rect(&rt, "cacharrito.tab.new");
        let last_rect = element_rect(&rt, "cacharrito.tab.7");
        assert!(
            new_rect[0] >= last_rect[0] + last_rect[2] - 0.01,
            "the + follows the last tab: new {:?} last {:?}",
            new_rect,
            last_rect
        );
    }

    #[test]
    fn new_tab_sits_after_last_tab_before_the_gear() {
        let root = TempRoot::new("scene-tabs-order");
        let mut app = Cacharrito::new(Loaded {
            config: CacharritoConfig::default(),
            paths: root.paths(),
            ..Loaded::default()
        });
        app.load_scene("tabs-dark", OwnedScreen::blank(TermSize::new(20, 5)));
        app.set_scene_tabs(&[("build", true), ("cacharrito", false), ("logs", false)]);
        let mut rt = Runtime::new(app, view, (960.0, 600.0), Env::new(true, 1.0));
        rt.frame(0.0);
        let last_rect = element_rect(&rt, "cacharrito.tab.2");
        let new_rect = element_rect(&rt, "cacharrito.tab.new");
        let gear_rect = element_rect(&rt, "cacharrito.settings.button");
        assert!(
            new_rect[0] >= last_rect[0] + last_rect[2] - 0.01,
            "the + comes after the last tab: new {:?} last {:?}",
            new_rect,
            last_rect
        );
        assert!(
            new_rect[0] - (last_rect[0] + last_rect[2]) < 12.0,
            "the + stays glued to the last tab: new {:?} last {:?}",
            new_rect,
            last_rect
        );
        assert!(
            gear_rect[0] > new_rect[0] + new_rect[2] - 0.01,
            "the gear stays in the right-hand group: gear {:?} new {:?}",
            gear_rect,
            new_rect
        );
        assert!(
            gear_rect[0] + gear_rect[2] > 940.0,
            "the gear stays anchored right: {:?}",
            gear_rect
        );
    }

    #[test]
    fn grid_cells_floor_to_whole_cells() {
        let cell = 6.738_281;
        assert_eq!(cells(624.0, cell), 92);
        assert_eq!(cells(13.0, cell), 1);
        assert_eq!(cells(0.0, cell), 1);
        assert_eq!(cells(-5.0, cell), 1);
        assert_eq!(cells(f32::MAX, cell), u16::MAX);
    }

    #[test]
    fn blink_advances_every_half_period() {
        assert!(blink_on_at(0.0));
        assert!(!blink_on_at(CURSOR_BLINK_SECONDS));
        assert!(blink_on_at(2.0 * CURSOR_BLINK_SECONDS));
        assert!(!blink_on_at(3.0 * CURSOR_BLINK_SECONDS));
    }

    #[test]
    fn blink_deadline_is_the_next_boundary_and_never_zero() {
        assert!((blink_remaining(0.0).as_secs_f64() - CURSOR_BLINK_SECONDS).abs() < 1e-9);
        assert!((blink_remaining(0.26).as_secs_f64() - 0.27).abs() < 1e-9);
        assert!(
            (blink_remaining(CURSOR_BLINK_SECONDS).as_secs_f64() - CURSOR_BLINK_SECONDS).abs()
                < 1e-9
        );
        for step in 0..1000 {
            let t = f64::from(step) * 0.017;
            let remaining = blink_remaining(t).as_secs_f64();
            assert!(remaining > 0.0 && remaining <= CURSOR_BLINK_SECONDS + 1e-9);
        }
    }

    #[test]
    fn metrics_are_reused_until_the_appearance_changes() {
        let loaded = Loaded {
            config: CacharritoConfig::default(),
            paths: ConfigPaths::default(),
            ..Loaded::default()
        };
        let mut app = Cacharrito::new(loaded);
        let first = app.metrics();
        let cached = app.metrics.get().expect("cached after the first read");
        assert!(cached.1, "the test host has a fixed-pitch monospace face");
        assert_eq!(cached.2, first);

        app.config.font.size += 2.0;
        app.appearance = Appearance::from_config(&app.config, &app.theme);
        let second = app.metrics();
        assert_ne!(app.metrics.get().unwrap().0, cached.0);
        assert!(second.cell_w > 0.0);
    }

    #[test]
    fn unresolved_metrics_are_re_measured_on_the_next_view() {
        let mut app = Cacharrito::new(Loaded::default());
        app.appearance.font = rune::TextStyle::new(14.0, 400.0)
            .lh(18.9)
            .family(rune::Family::Sans);
        let _ = app.metrics();
        let cached = app.metrics.get().expect("measured once");
        assert!(
            !cached.1,
            "the sans fallback must not be cached as resolved"
        );

        app.appearance.font = rune::TextStyle::new(14.0, 400.0)
            .lh(18.9)
            .family(rune::Family::SystemMono);
        let mono = app.metrics();
        let cached = app.metrics.get().expect("re-measured");
        assert!(cached.1);
        assert_eq!(cached.2, mono);
        assert!(
            mono.cell_w < 12.0,
            "mono cell is narrower than the Inter fallback"
        );
    }

    #[test]
    fn eighty_columns_need_exactly_eighty_cells() {
        // Exact in binary, so the boundary does not depend on floating-point rounding.
        let cell = 6.75;
        // The grid requests whole cells: 80 cells fit, 80 cells plus a fraction still fit,
        // and one more full cell requests an 81st column.
        assert_eq!(cells(80.0 * cell, cell), 80);
        assert_eq!(cells(80.0 * cell + cell - 0.001, cell), 80);
        assert_eq!(cells(80.0 * cell + cell, cell), 81);
    }

    #[test]
    fn settings_open_in_a_separate_window_and_close_without_changing_the_terminal() {
        let root = TempRoot::new("settings-window");
        let mut app = Cacharrito::new(Loaded {
            config: CacharritoConfig::default(),
            paths: root.paths(),
            ..Loaded::default()
        });
        app.load_scene("tabs-dark", OwnedScreen::blank(TermSize::new(20, 5)));
        app.set_scene_tabs(&[("build", true), ("logs", false)]);
        let size = (960., 600.);
        let mut rt = rune::App::new(rune::AppSpec::new("Cacharrito", size, init, view))
            .init(move || app)
            .headless_runtime(size, Env::new(true, 1.));
        rt.frame(0.);
        rt.click("cacharrito.settings.button");
        rt.frame(0.);
        assert!(!rt.state.settings.open);
        rt.with_window("settings", |win| {
            win.frame(0.);
            win.state.settings.focus = PanelFocus::Row(1);
            win.key(rune::KeyEvent::from(rune::Key::Enter));
            win.frame(0.1);
            assert!(win.find("cacharrito.settings.language-option-2").is_some());
            win.key(rune::KeyEvent::from(rune::Key::Escape));
            win.frame(0.1);
            assert!(!win.state.settings.window.choice.is_open());
            win.click("settings-close");
            win.frame(0.1);
        })
        .expect("settings window");
        assert!(!rt.state.settings.window.visible);
    }
    #[test]
    fn panel_persist_validates_before_writing_and_preserves_the_file() {
        let root = TempRoot::new("panel-save");
        let paths = root.paths();
        std::fs::create_dir_all(paths.config_file.parent().unwrap()).unwrap();
        let original = "# keep me\nschema-version = 1\n[font]\nsize = 9.0\n";
        std::fs::write(&paths.config_file, original).unwrap();
        let loaded = Loaded {
            config: CacharritoConfig::default(),
            paths: paths.clone(),
            diagnostics: Diagnostics::default(),
            sources: Vec::new(),
            read_only: false,
        };
        let mut app = Cacharrito::new(loaded);
        app.settings.open = true;

        // A valid edit persists through the comment-preserving save.
        let saved = app.settings_persist(
            PartialConfig {
                notifications: Some(NotificationsSection {
                    enabled: Some(true),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |config| config.notifications.enabled = true,
        );
        assert!(saved);
        assert!(app.config.notifications.enabled);
        let written = std::fs::read_to_string(&paths.config_file).unwrap();
        assert!(written.contains("# keep me"), "{written}");
        assert!(written.contains("enabled = true"), "{written}");

        // An invalid candidate is rejected before anything is written.
        let before = std::fs::read_to_string(&paths.config_file).unwrap();
        let saved = app.settings_persist(
            PartialConfig {
                font: Some(FontSection {
                    size: Some(200.0),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |config| config.font.size = 200.0,
        );
        assert!(!saved);
        assert_eq!(app.config.font.size, CacharritoConfig::default().font.size);
        assert_eq!(std::fs::read_to_string(&paths.config_file).unwrap(), before);
        assert!(app.settings.notice.is_some());

        // Read-only (newer schema) never writes either.
        app.config_read_only = true;
        let saved = app.settings_persist(
            PartialConfig {
                notifications: Some(NotificationsSection {
                    enabled: Some(false),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |config| config.notifications.enabled = false,
        );
        assert!(!saved);
        assert!(app.config.notifications.enabled);
    }

    #[test]
    fn panel_keys_toggle_without_reaching_the_pty_and_escape_closes() {
        let (app, log, root) =
            app_with_mock_session("panel-keys", CacharritoConfig::default(), Cli::default());
        let handle = log.handles()[0].clone();
        let mut rt = runtime(app);
        rt.state.settings.open = true;
        rt.state.settings.section = PanelSection::Notifications;
        rt.state.settings.focus = PanelFocus::Sidebar;
        let mut t = 0.0;
        settle_frames(&mut rt, &mut t, 2);
        assert!(rt.find("cacharrito.settings").is_some(), "panel renders");

        // Tab into the first row, Right toggles it: saved, PTY untouched.
        rt.key(key(RuneKey::Tab, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.settings.focus, PanelFocus::Row(0));
        rt.key(key(RuneKey::Right, Mods::NONE));
        settle_frames(&mut rt, &mut t, 2);
        assert!(rt.state.config.notifications.enabled);
        assert!(
            handle.written().is_empty(),
            "panel keys must not reach the PTY"
        );
        let written = std::fs::read_to_string(root.paths().config_file).unwrap_or_default();
        assert!(written.contains("enabled = true"), "{written}");

        // Escape closes back to the terminal, still without PTY input.
        rt.key(key(RuneKey::Escape, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert!(!rt.state.settings.open);
        assert!(handle.written().is_empty());
    }
    #[test]
    fn applying_a_reload_rebuilds_config_appearance_messages_and_bindings() {
        let loaded = Loaded {
            config: CacharritoConfig::default(),
            paths: ConfigPaths::default(),
            ..Loaded::default()
        };
        let mut app = Cacharrito::new(loaded);
        let before = app.appearance.revision;

        let mut config = CacharritoConfig::default();
        config.ui.language = Language::Es;
        config.font.size = 15.0;
        config
            .keybindings
            .insert(String::from("ctrl+shift+k"), String::from("new-tab"));
        let reloaded = Loaded {
            config,
            paths: ConfigPaths::default(),
            ..Loaded::default()
        };

        assert!(app.apply_loaded(reloaded));
        assert_eq!(app.messages.language(), Language::Es);
        assert_eq!(app.config.font.size, 15.0);
        assert_ne!(app.appearance.revision, before);
        assert_eq!(
            app.bindings.get(&"ctrl+shift+k".parse().unwrap()),
            Some(&Action::NewTab)
        );
    }

    #[test]
    fn search_bar_opens_types_navigates_wraps_and_escapes_without_pty_input() {
        let (app, log, _root) =
            app_with_mock_session("search-ui", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let handle = log.handles()[0].clone();
        let mut t = 0.0;
        pump_output(
            &mut rt,
            &handle,
            b"alpha needle\r\nbeta\r\ngamma needle\r\n",
            0.0,
        );

        // Ctrl+Shift+F opens the bar; nothing reaches the PTY.
        rt.key(key(RuneKey::Command('f'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        assert!(rt.state.search.open, "search bar should open");
        assert!(rt.find("cacharrito.searchbar").is_some());

        // Typing fills the query and finds both matches in the scrollback.
        for ch in "needle".chars() {
            rt.key(key(RuneKey::Text(ch.to_string()), Mods::NONE));
            settle_frames(&mut rt, &mut t, 1);
        }
        assert_eq!(rt.state.search.edit.text, "needle");
        assert_eq!(rt.state.search.matches.len(), 2);
        assert_eq!(rt.state.search.current, None);
        assert!(
            handle.written().is_empty(),
            "query keys must not reach the PTY"
        );

        // Enter walks the matches and wraps; Shift+Enter goes back.
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.search.current, Some(0));
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.search.current, Some(1));
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.search.current, Some(0), "next wraps to the first");
        rt.key(key(RuneKey::Enter, mods(false, true)));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(
            rt.state.search.current,
            Some(1),
            "previous wraps to the last"
        );
        assert!(handle.written().is_empty());

        // Escape closes, clears highlights and leaves the PTY untouched;
        // typing afterwards reaches the shell again.
        rt.key(key(RuneKey::Escape, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert!(!rt.state.search.open);
        assert!(rt.state.target.search_matches.is_empty());
        assert!(handle.written().is_empty());
        rt.key(key(RuneKey::Text(String::from("x")), Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(handle.written(), b"x");
    }

    #[test]
    fn search_recomputes_lazily_after_new_output() {
        let (app, log, _root) =
            app_with_mock_session("search-dirty", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let handle = log.handles()[0].clone();
        let mut t = 0.0;
        pump_output(&mut rt, &handle, b"one needle\r\n", 0.0);
        rt.key(key(RuneKey::Command('f'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        for ch in "needle".chars() {
            rt.key(key(RuneKey::Text(ch.to_string()), Mods::NONE));
            settle_frames(&mut rt, &mut t, 1);
        }
        assert_eq!(rt.state.search.matches.len(), 1);

        // New output marks the cache dirty and drops the highlights, but
        // the stale list is kept until the next search gesture.
        pump_output(&mut rt, &handle, b"two needle\r\n", 1.0);
        settle_frames(&mut rt, &mut t, 1);
        assert!(rt.state.search.dirty);
        assert!(rt.state.target.search_matches.is_empty());
        assert_eq!(rt.state.search.matches.len(), 1, "stale cache kept");

        // Navigating rebuilds first, then lands on a match.
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.search.matches.len(), 2);
        assert!(rt.state.search.current.is_some());
        assert!(!rt.state.search.dirty);
    }

    fn cell_point(state: &Cacharrito, col: usize, row: usize) -> (f32, f32) {
        let metrics = state.metrics();
        let (px, py) = state.padding();
        (
            px + (col as f32 + 0.5) * metrics.cell_w,
            py + (row as f32 + 0.5) * metrics.line_h,
        )
    }

    fn ctrl_click(rt: &mut Runtime<Cacharrito>, x: f32, y: f32, t: &mut f64) {
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods {
            ctrl: true,
            ..Mods::NONE
        }));
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        *t += 0.016;
        rt.frame(*t);
        rt.physical_input(rune::PhysicalInput::Modifiers(Mods::NONE));
    }

    #[test]
    fn ctrl_click_on_osc8_cell_opens_url_plain_click_selects() {
        let (app, log, _root) =
            app_with_mock_session("link-osc8", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let handle = log.handles()[0].clone();
        let mut t = 0.0;
        pump_output(
            &mut rt,
            &handle,
            b"\x1b]8;;https://example.com\x1b\\hello\x1b]8;;\x1b\\ world\r\n",
            0.0,
        );
        let (x, y) = cell_point(&rt.state, 2, 0);

        ctrl_click(&mut rt, x, y, &mut t);
        assert_eq!(rt.take_url_requests(), ["https://example.com"]);
        assert!(rt.take_path_requests().is_empty());
        assert!(handle.written().is_empty(), "nothing reaches the PTY");
        assert!(
            rt.state.target.selection.is_none(),
            "Ctrl+click on a link must not start a selection"
        );

        // A plain press+drag still selects, exactly as before this
        // gesture existed.
        let (x2, _) = cell_point(&rt.state, 4, 0);
        rt.pointer_down(x, y);
        rt.pointer_move(x2, y);
        rt.pointer_up(x2, y);
        t += 0.016;
        rt.frame(t);
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.take_path_requests().is_empty());
        assert!(handle.written().is_empty());
        assert!(
            rt.state.target.selection.is_some(),
            "plain click still selects"
        );
    }

    #[test]
    fn ctrl_click_on_plain_url_and_paths_opens_them() {
        let (app, log, root) =
            app_with_mock_session("link-plain", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let handle = log.handles()[0].clone();
        let mut t = 0.0;
        pump_output(
            &mut rt,
            &handle,
            b"see https://example.org/docs now\r\nrun /tmp/notes.txt\r\ncat src/main.rs\r\nfile file:///tmp/my%20file.txt\r\n",
            0.0,
        );

        let (x, y) = cell_point(&rt.state, 12, 0);
        ctrl_click(&mut rt, x, y, &mut t);
        assert_eq!(rt.take_url_requests(), ["https://example.org/docs"]);

        let (x, y) = cell_point(&rt.state, 8, 1);
        ctrl_click(&mut rt, x, y, &mut t);
        let paths = rt.take_path_requests();
        assert_eq!(paths.len(), 1);
        // A leading-slash path is absolute on Unix; on Windows it is
        // rooted without a drive and resolves against the pane cwd
        // (root) instead. Mirrors open_link_at's resolution.
        let resolve = |path: &str| {
            let path = PathBuf::from(path);
            if path.is_absolute() {
                path
            } else {
                root.path().join(path)
            }
        };
        assert_eq!(paths[0].path, resolve("/tmp/notes.txt"));
        assert_eq!(paths[0].action, rune::PathAction::Open);

        // Relative paths resolve against the pane cwd (the temp root the
        // mock session spawns in).
        let (x, y) = cell_point(&rt.state, 6, 2);
        ctrl_click(&mut rt, x, y, &mut t);
        let paths = rt.take_path_requests();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].path, root.path().join("src/main.rs"));

        let (x, y) = cell_point(&rt.state, 8, 3);
        ctrl_click(&mut rt, x, y, &mut t);
        let paths = rt.take_path_requests();
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].path, resolve("/tmp/my file.txt"));

        assert!(handle.written().is_empty());
    }

    #[test]
    fn ctrl_click_never_opens_forbidden_schemes_and_maps_wide_cells() {
        let (app, log, _root) = app_with_mock_session(
            "link-forbidden",
            CacharritoConfig::default(),
            Cli::default(),
        );
        let mut rt = runtime(app);
        let handle = log.handles()[0].clone();
        let mut t = 0.0;
        pump_output(
            &mut rt,
            &handle,
            b"\x1b]8;;javascript:alert(1)\x1b\\clickme\x1b]8;;\x1b\\\r\n",
            0.0,
        );
        pump_output(
            &mut rt,
            &handle,
            "界 https://wide.example/path\r\n".as_bytes(),
            0.5,
        );

        // OSC 8 with a forbidden scheme: consumed, nothing opened.
        let (x, y) = cell_point(&rt.state, 2, 0);
        ctrl_click(&mut rt, x, y, &mut t);
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.take_path_requests().is_empty());

        // Plain URL after a wide glyph: the clicked cell column (12)
        // lands inside the URL token.
        let (x, y) = cell_point(&rt.state, 12, 1);
        ctrl_click(&mut rt, x, y, &mut t);
        assert_eq!(rt.take_url_requests(), ["https://wide.example/path"]);

        // Ctrl+click on empty space opens nothing.
        let (x, y) = cell_point(&rt.state, 60, 10);
        ctrl_click(&mut rt, x, y, &mut t);
        assert!(rt.take_url_requests().is_empty());
        assert!(rt.take_path_requests().is_empty());
        assert!(handle.written().is_empty());
    }

    fn element_rect(rt: &Runtime<Cacharrito>, key: &str) -> [f32; 4] {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("element {key} should exist"))
            .rect
    }

    #[test]
    fn split_right_makes_two_panes_typing_and_focus_follow() {
        let (app, log, _root) =
            app_with_mock_session("split-ui", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        let first = rt.state.focused.unwrap();
        let left_handle = log.handles()[0].clone();
        pump_output(&mut rt, &left_handle, b"left-content\r\n", 0.0);

        // Ctrl+Shift+Enter splits the focused pane in half.
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        let session = rt.state.session.as_ref().unwrap();
        assert_eq!(session.pane_count(), 2);
        let second = session.focused_pane().unwrap();
        assert_ne!(second, first, "the new pane takes focus");
        let first_size = session.pane(first).unwrap().size;
        let second_size = session.pane(second).unwrap().size;
        assert!(
            first_size.cols.abs_diff(second_size.cols) <= 1,
            "50/50 split: {} vs {}",
            first_size.cols,
            second_size.cols
        );
        assert_eq!(first_size.rows, second_size.rows);
        let handles = log.handles();
        assert_eq!(handles.len(), 2);

        // Both surfaces exist side by side.
        let first_rect = element_rect(&rt, &format!("cacharrito.pane.{}", first.value()));
        let second_rect = element_rect(&rt, &format!("cacharrito.pane.{}", second.value()));
        assert!(
            second_rect[0] > first_rect[0],
            "second pane is to the right"
        );
        assert!(first_rect[2] > 0.0 && second_rect[2] > 0.0);

        // Typing goes to the new focused pane only.
        rt.key(key(RuneKey::Text(String::from("x")), Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(handles[1].written(), b"x");
        assert!(handles[0].written().is_empty());

        // Clicking the left pane returns focus and typing to it.
        rt.pointer_down(
            first_rect[0] + first_rect[2] * 0.5,
            first_rect[1] + first_rect[3] * 0.5,
        );
        rt.pointer_up(
            first_rect[0] + first_rect[2] * 0.5,
            first_rect[1] + first_rect[3] * 0.5,
        );
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.focused, Some(first));
        rt.key(key(RuneKey::Text(String::from("y")), Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(handles[0].written(), b"y");

        // F6 / Shift+F6 cycle pane focus by keyboard.
        rt.key(key(RuneKey::Function(6), Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.focused, Some(second));
        rt.key(key(RuneKey::Function(6), mods(false, true)));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.focused, Some(first));
    }

    #[test]
    fn close_pane_and_shell_exit_close_only_that_pane() {
        let (app, log, _root) =
            app_with_mock_session("split-close", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        let first = rt.state.focused.unwrap();
        let left_handle = log.handles()[0].clone();
        pump_output(&mut rt, &left_handle, b"keepme\r\n", 0.0);
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        assert_eq!(rt.state.session.as_ref().unwrap().pane_count(), 2);

        // Ctrl+Shift+Backspace closes the focused (right) pane; the tab
        // and the left pane with its content survive.
        rt.key(key(RuneKey::Backspace, mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        let session = rt.state.session.as_ref().unwrap();
        assert_eq!(session.tab_count(), 1);
        assert_eq!(session.pane_count(), 1);
        assert_eq!(rt.state.focused, Some(first));
        assert!(row_text(&rt.state.target.buffer, 0).contains("keepme"));

        // Split again, then make the new shell exit: only that pane
        // closes, tab and window stay alive.
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        let right_handle = log.handles()[2].clone();
        right_handle.set_exit(Some(cacharrito_core::ExitStatus {
            code: Some(0),
            success: true,
        }));
        rt.state.session.as_ref().unwrap().wake().wake();
        settle_frames(&mut rt, &mut t, 3);
        let session = rt.state.session.as_ref().unwrap();
        assert_eq!(session.tab_count(), 1, "tab survives a pane exit");
        assert_eq!(session.pane_count(), 1, "only the exited pane closed");
        assert_eq!(rt.state.focused, Some(first));
        assert!(row_text(&rt.state.target.buffer, 0).contains("keepme"));
    }

    #[test]
    fn divider_drag_commits_ratio_on_release_only() {
        let (app, _log, _root) =
            app_with_mock_session("split-divider", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        let first = rt.state.focused.unwrap();
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        let before = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .pane(first)
            .unwrap()
            .size
            .cols;

        let divider = rt
            .elements()
            .into_iter()
            .find(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("cacharrito.divider."))
            })
            .expect("divider element")
            .rect;
        let (cx, cy) = (divider[0] + divider[2] * 0.5, divider[1] + divider[3] * 0.5);
        rt.pointer_down(cx, cy);
        rt.pointer_move(cx + 80.0, cy);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(
            rt.state
                .session
                .as_ref()
                .unwrap()
                .pane(first)
                .unwrap()
                .size
                .cols,
            before,
            "no reflow while dragging"
        );
        rt.pointer_up(cx + 80.0, cy);
        settle_frames(&mut rt, &mut t, 2);
        let after = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .pane(first)
            .unwrap()
            .size
            .cols;
        assert!(
            after > before,
            "release commits a wider first pane: {before} -> {after}"
        );
    }

    #[test]
    fn second_pane_ctrl_click_search_reset_and_tab_title() {
        let (app, log, _root) = app_with_mock_session(
            "split-interact",
            CacharritoConfig::default(),
            Cli::default(),
        );
        let mut rt = runtime(app);
        let mut t = 0.0;
        let first = rt.state.focused.unwrap();
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        let second = rt.state.focused.unwrap();
        assert_ne!(second, first);
        let handles = log.handles();

        // Ctrl+click in the second pane opens that pane's OSC 8 link.
        pump_output(
            &mut rt,
            &handles[1],
            b"\x1b]8;;https://second.example\x1b\\link2\x1b]8;;\x1b\\\r\n",
            1.0,
        );
        settle_frames(&mut rt, &mut t, 2);
        let metrics = rt.state.metrics();
        let rect = element_rect(&rt, &format!("cacharrito.pane.{}", second.value()));
        let (x, y) = (
            rect[0] + (1.5) * metrics.cell_w,
            rect[1] + metrics.line_h * 0.5,
        );
        ctrl_click(&mut rt, x, y, &mut t);
        assert_eq!(rt.take_url_requests(), ["https://second.example"]);
        assert!(handles[1].written().is_empty());

        // Opening search and then clicking the other pane closes it.
        rt.key(key(RuneKey::Command('f'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        assert!(rt.state.search.open);
        let first_rect = element_rect(&rt, &format!("cacharrito.pane.{}", first.value()));
        rt.pointer_down(
            first_rect[0] + first_rect[2] * 0.5,
            first_rect[1] + first_rect[3] * 0.5,
        );
        rt.pointer_up(
            first_rect[0] + first_rect[2] * 0.5,
            first_rect[1] + first_rect[3] * 0.5,
        );
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.focused, Some(first));
        assert!(!rt.state.search.open, "pane change closes search");
        assert!(rt.state.target.search_matches.is_empty());

        // The tab label follows the focused pane's OSC title.
        pump_output(
            &mut rt,
            &handles[0],
            b"\x1b]133;C\x1b\\\x1b]2;firstpane\x07",
            2.0,
        );
        pump_output(
            &mut rt,
            &handles[1],
            b"\x1b]133;C\x1b\\\x1b]2;secondpane\x07",
            2.5,
        );
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.tab_entries()[0].label, "firstpane");
        let second_rect = element_rect(&rt, &format!("cacharrito.pane.{}", second.value()));
        rt.pointer_down(
            second_rect[0] + second_rect[2] * 0.5,
            second_rect[1] + second_rect[3] * 0.5,
        );
        rt.pointer_up(
            second_rect[0] + second_rect[2] * 0.5,
            second_rect[1] + second_rect[3] * 0.5,
        );
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.focused, Some(second));
        assert_eq!(rt.state.tab_entries()[0].label, "secondpane");
    }

    fn double_click_at(rt: &mut Runtime<Cacharrito>, x: f32, y: f32, t: &mut f64) {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        *t += 0.05;
        rt.frame(*t);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        *t += 0.05;
        rt.frame(*t);
    }

    fn manual_title(rt: &Runtime<Cacharrito>, tab_id: TabId) -> Option<String> {
        rt.state
            .session
            .as_ref()?
            .layout()
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| t.manual_title.clone())
    }

    #[test]
    fn double_click_rename_enter_esc_and_clear() {
        let (app, log, _root) =
            app_with_mock_session("rename-ui", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        // A second tab makes the bar visible (auto hides a single tab).
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        let tabs: Vec<TabId> = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .layout()
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        let first_tab = tabs[0];
        let handles = log.handles();
        let (tab_x, tab_y) = rt
            .find(&format!("cacharrito.tab.{}", first_tab.value()))
            .expect("first tab element");

        // Double-click opens the editor on that tab (and activates it).
        double_click_at(&mut rt, tab_x, tab_y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, Some(first_tab));
        assert_eq!(rt.state.tab, Some(first_tab));
        assert!(
            rt.find(&format!("cacharrito.tab.rename.{}", first_tab.value()))
                .is_some()
        );
        assert_eq!(
            rt.state.rename_edit.text, "",
            "no manual title yet: empty seed"
        );

        // Typing stays in the editor; nothing reaches either PTY.
        for ch in "db".chars() {
            rt.key(key(RuneKey::Text(ch.to_string()), Mods::NONE));
            settle_frames(&mut rt, &mut t, 1);
        }
        assert_eq!(rt.state.rename_edit.text, "db");
        assert!(handles.iter().all(|h| h.written().is_empty()));

        // Enter applies: label and window title show the manual name.
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, None);
        assert_eq!(manual_title(&rt, first_tab).as_deref(), Some("db"));
        assert_eq!(rt.state.tab_entries()[0].label, "db");
        assert_eq!(rt.state.focused_tab_display_title().as_deref(), Some("db"));

        // A later OSC title does not overwrite the manual name.
        pump_output(
            &mut rt,
            &handles[0],
            b"\x1b]133;C\x1b\\\x1b]2;shelltitle\x07",
            1.0,
        );
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.tab_entries()[0].label, "db");

        // Reopening seeds with the manual title; clearing it (confirm
        // empty) returns to the automatic OSC name.
        double_click_at(&mut rt, tab_x, tab_y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.rename_edit.text, "db");
        for _ in 0..2 {
            rt.key(key(RuneKey::Backspace, Mods::NONE));
            settle_frames(&mut rt, &mut t, 1);
        }
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(manual_title(&rt, first_tab), None);
        assert_eq!(rt.state.tab_entries()[0].label, "shelltitle");

        // Confirming an untouched empty seed does not pin the
        // automatic name as a manual one.
        double_click_at(&mut rt, tab_x, tab_y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.rename_edit.text, "");
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(manual_title(&rt, first_tab), None);
        assert_eq!(rt.state.tab_entries()[0].label, "shelltitle");

        assert!(handles.iter().all(|h| h.written().is_empty()));
    }

    #[test]
    fn double_click_rename_escape_cancels_without_touching_pty() {
        // Separate runtime: Rune counts rapid successive presses as one
        // multi-click run, so a fourth pair in one runtime is not a
        // fresh double-click.
        let (app, log, _root) =
            app_with_mock_session("rename-esc", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        let first_tab = rt.state.session.as_ref().unwrap().layout().tabs[0].id;
        let handles = log.handles();
        let (tab_x, tab_y) = rt
            .find(&format!("cacharrito.tab.{}", first_tab.value()))
            .expect("first tab element");
        double_click_at(&mut rt, tab_x, tab_y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, Some(first_tab));
        for ch in "zz".chars() {
            rt.key(key(RuneKey::Text(ch.to_string()), Mods::NONE));
            settle_frames(&mut rt, &mut t, 1);
        }
        assert_eq!(rt.state.rename_edit.text, "zz");
        rt.key(key(RuneKey::Escape, Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, None);
        assert_eq!(manual_title(&rt, first_tab), None);
        assert!(handles.iter().all(|h| h.written().is_empty()));
    }

    #[test]
    fn rename_editor_is_cancelled_by_tab_and_pane_focus_changes() {
        let (app, log, _root) =
            app_with_mock_session("rename-cancel", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        let tabs: Vec<TabId> = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .layout()
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        let (first_tab, second_tab) = (tabs[0], tabs[1]);

        // Edit the second tab, type something, then switch tabs:
        // the editor cancels without applying.
        let (x, y) = rt
            .find(&format!("cacharrito.tab.{}", second_tab.value()))
            .unwrap();
        double_click_at(&mut rt, x, y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, Some(second_tab));
        rt.key(key(RuneKey::Text(String::from("nope")), Mods::NONE));
        settle_frames(&mut rt, &mut t, 1);
        rt.click(&format!("cacharrito.tab.{}", first_tab.value()));
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.editing_tab, None);
        assert_eq!(manual_title(&rt, second_tab), None);

        // Same for a pane focus change inside a split tab.
        rt.key(key(RuneKey::Enter, mods(true, true)));
        settle_frames(&mut rt, &mut t, 3);
        let session = rt.state.session.as_ref().unwrap();
        let leaves = cacharrito_core::session::layout::leaves(
            &session
                .layout()
                .tabs
                .iter()
                .find(|tab| Some(tab.id) == session.layout().focused_tab)
                .unwrap()
                .layout,
        );
        let (x, y) = rt
            .find(&format!("cacharrito.tab.{}", first_tab.value()))
            .unwrap();
        double_click_at(&mut rt, x, y, &mut t);
        settle_frames(&mut rt, &mut t, 1);
        assert_eq!(rt.state.editing_tab, Some(first_tab));
        let other_pane = leaves[0];
        let rect = element_rect(&rt, &format!("cacharrito.pane.{}", other_pane.value()));
        rt.pointer_down(rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
        rt.pointer_up(rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5);
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.editing_tab, None, "pane focus change cancels");
        assert_eq!(manual_title(&rt, first_tab), None);
        assert!(log.handles().iter().all(|h| h.written().is_empty()));
    }

    #[test]
    fn wheel_then_drag_selects_history_without_writing_to_the_shell() {
        use cacharrito_core::pty::MockPty;
        use cacharrito_core::session::{PaneSpawner, TerminalSession, WakeHandle};
        struct Fixture(MockPty);
        impl PaneSpawner for Fixture {
            fn spawn(
                &mut self,
                size: TermSize,
                _: WakeHandle,
            ) -> Result<TerminalSession, cacharrito_core::PtyError> {
                let mut terminal = TerminalSession::new(Box::new(std::mem::take(&mut self.0)));
                terminal.attach_emulator(Box::new(cacharrito_core::vt::VtEmulator::from_config(
                    size,
                    &CoreConfig::default(),
                )));
                Ok(terminal)
            }
        }
        let (pty, handle) = MockPty::with_output(b"hello world\r\nsecond\r\nthird\r\nfourth");
        let mut session =
            SessionManager::with_spawner(CoreConfig::default(), Box::new(Fixture(pty)));
        let size = TermSize::new(20, 3);
        session.open_tab(size).unwrap();
        let mut app = Cacharrito::new(Loaded::default());
        app.session = Some(session);
        app.sync_focus();
        let damage = app.session.as_mut().unwrap().poll(Default::default());
        app.absorb_damage(damage);
        let metrics = app.metrics();
        let (px, py) = app.padding();
        let y = py + metrics.line_h * 0.5;
        let mut rt = rune::Runtime::new(app, view, (480.0, 180.0), rune::Env::new(true, 1.0));
        rt.on_key = Some(on_key);
        rt.frame(0.0);
        rt.wheel_event(rune::WheelEvent::new(0.0, metrics.line_h * 0.6).at(px + 1.0, y));
        rt.wheel_event(rune::WheelEvent::new(0.0, metrics.line_h * 0.6).at(px + 1.0, y));
        rt.frame(0.016);
        assert_eq!(rt.state.target.offset, 1);
        rt.pointer_down(px + 1.0, y);
        rt.pointer_move(px + metrics.cell_w * 5.0, y);
        rt.pointer_up(px + metrics.cell_w * 5.0, y);
        rt.frame(0.032);
        assert_eq!(
            rt.state
                .focused_terminal()
                .unwrap()
                .selection_text()
                .as_deref(),
            Some("hello")
        );
        assert_eq!(rt.state.target.selected_columns(0), 0..5);
        assert!(handle.written().is_empty());
        assert!(!rt.state.target.cursor.visible);
        for key in [rune::Key::Tab, rune::Key::Right, rune::Key::Up] {
            rt.key(KeyEvent {
                key,
                mods: rune::Mods::NONE,
            });
        }
        rt.frame(0.048);
        assert_eq!(handle.written(), b"\t\x1b[C\x1b[A");
        let target = &rt.state.target;
        assert!(target.selection.is_none());
        assert_eq!(target.offset, 0);
        assert!(target.cursor.visible);
    }

    fn secondary_click_at(rt: &mut Runtime<Cacharrito>, x: f32, y: f32, t: &mut f64) {
        rt.secondary_down(x, y);
        rt.secondary_up(x, y);
        *t += 0.016;
        rt.frame(*t);
    }

    fn terminal_center(rt: &Runtime<Cacharrito>) -> (f32, f32) {
        let session = rt.state.session.as_ref().expect("session");
        let pane = session.focused_pane().expect("focused pane");
        let rect = element_rect(rt, &format!("cacharrito.pane.{}", pane.value()));
        (rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5)
    }

    fn menu_item_enabled(rt: &Runtime<Cacharrito>, key: &str) -> bool {
        let element = rt
            .elements()
            .into_iter()
            .find(|element| element.key.as_deref() == Some(key))
            .unwrap_or_else(|| panic!("menu item {key} should exist"));
        !element.disabled
    }

    #[test]
    fn terminal_context_menu_opens_navigates_and_runs_actions() {
        let (app, log, _root) =
            app_with_mock_session("menu-terminal", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        let (px, py) = terminal_center(&rt);
        secondary_click_at(&mut rt, px, py, &mut t);

        assert!(rt.state.menu.is_some(), "right-click opens the menu");
        assert!(rt.find("cacharrito.menu").is_some());
        for key in [
            "new-tab",
            "split-right",
            "split-down",
            "copy",
            "paste",
            "select-all",
            "find",
            "zoom-in",
            "zoom-out",
            "zoom-reset",
            "close-pane",
            "close-tab",
            "settings",
            "reload-config",
        ] {
            assert!(
                rt.find(&format!("cacharrito.menu.{key}")).is_some(),
                "{key} should be offered"
            );
        }
        let menu = rt.state.menu.as_ref().unwrap();
        assert_eq!(menu.selected, Some(0));
        let new_tab = menu
            .items
            .iter()
            .find(|item| item.key == "new-tab")
            .unwrap();
        assert_eq!(
            new_tab.label,
            rt.state.messages.get(crate::i18n::Message::MenuNewTab)
        );
        assert_eq!(new_tab.shortcut.as_deref(), Some("Ctrl+Shift+T"));
        let split_right = menu
            .items
            .iter()
            .find(|item| item.key == "split-right")
            .unwrap();
        assert_eq!(split_right.shortcut.as_deref(), Some("Ctrl+Shift+Enter"));
        assert!(!menu_item_enabled(&rt, "cacharrito.menu.copy"));
        assert!(!menu_item_enabled(&rt, "cacharrito.menu.close-pane"));
        assert!(menu_item_enabled(&rt, "cacharrito.menu.close-tab"));

        // Down moves past separators; Enter runs the highlighted action.
        rt.key(key(RuneKey::Down, Mods::NONE));
        rt.frame(0.032);
        assert_eq!(rt.state.menu.as_ref().unwrap().selected, Some(1));
        rt.key(key(RuneKey::Enter, Mods::NONE));
        rt.frame(0.048);
        assert!(rt.state.menu.is_none(), "activation closes the menu");
        assert_eq!(rt.state.session.as_ref().unwrap().pane_count(), 2);
        assert_eq!(log.handles().len(), 2);

        // With a split the close-pane entry becomes available; clicking an
        // item runs it and closes the menu.
        let (px, py) = terminal_center(&rt);
        secondary_click_at(&mut rt, px, py, &mut t);
        assert!(menu_item_enabled(&rt, "cacharrito.menu.close-pane"));
        rt.click("cacharrito.menu.new-tab");
        rt.frame(0.064);
        assert!(rt.state.menu.is_none());
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 2);
    }

    #[test]
    fn terminal_context_menu_select_all_enables_copy_and_escape_swallows_keys() {
        let (app, log, _root) =
            app_with_mock_session("menu-select", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        let handle = log.handles()[0].clone();
        let (px, py) = terminal_center(&rt);
        secondary_click_at(&mut rt, px, py, &mut t);
        assert!(!menu_item_enabled(&rt, "cacharrito.menu.copy"));
        rt.click("cacharrito.menu.select-all");
        rt.frame(0.032);
        assert!(rt.state.menu.is_none());
        assert!(rt.state.target.selection.is_some(), "Select All selects");

        secondary_click_at(&mut rt, px, py, &mut t);
        assert!(menu_item_enabled(&rt, "cacharrito.menu.copy"));

        // Keys typed while the menu is open never reach the PTY; Escape closes it.
        let before = handle.written().len();
        rt.key(key(RuneKey::Text(String::from("x")), Mods::NONE));
        rt.frame(0.048);
        assert!(rt.state.menu.is_some());
        assert_eq!(handle.written().len(), before);
        rt.key(key(RuneKey::Escape, Mods::NONE));
        rt.frame(0.064);
        assert!(rt.state.menu.is_none());
        assert_eq!(handle.written().len(), before);
    }

    #[test]
    fn terminal_context_menu_clamps_to_window_and_keyboard_opens_it() {
        let (app, _log, _root) =
            app_with_mock_session("menu-clamp", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        // Right-click near the pane's bottom-right corner: the popup stays inside 800x480.
        let pane = element_rect(&rt, "cacharrito.pane.0");
        secondary_click_at(
            &mut rt,
            pane[0] + pane[2] - 1.0,
            pane[1] + pane[3] - 1.0,
            &mut t,
        );
        let rect = element_rect(&rt, "cacharrito.menu");
        assert!(
            rect[0] >= 0.0 && rect[1] >= 0.0,
            "menu starts inside: {rect:?}"
        );
        assert!(
            rect[0] + rect[2] <= 800.01,
            "menu stays inside horizontally: {rect:?}"
        );
        assert!(
            rect[1] + rect[3] <= 480.01,
            "menu stays inside vertically: {rect:?}"
        );
        // A press outside the popup dismisses it (the popup occupies the right
        // side of this window, so the left edge is outside).
        rt.pointer_down(10.0, 200.0);
        rt.pointer_up(10.0, 200.0);
        rt.frame(0.032);
        assert!(rt.state.menu.is_none(), "outside press dismisses the menu");
        // The Menu key / Shift+F10 opens the terminal menu at a default anchor.
        rt.key(key(RuneKey::ContextMenu, Mods::NONE));
        rt.frame(0.048);
        assert!(rt.state.menu.is_some(), "the Menu key opens the menu");
        rt.key(key(RuneKey::Escape, Mods::NONE));
        rt.frame(0.064);
        rt.key(key(RuneKey::Function(10), mods(false, true)));
        rt.frame(0.080);
        assert!(rt.state.menu.is_some(), "Shift+F10 opens the menu");
    }

    #[test]
    fn tab_context_menu_renames_and_closes_the_clicked_tab() {
        let (app, _log, _root) =
            app_with_mock_session("menu-tab", CacharritoConfig::default(), Cli::default());
        let mut rt = runtime(app);
        let mut t = 0.0;
        rt.key(key(RuneKey::Command('t'), mods(true, true)));
        settle_frames(&mut rt, &mut t, 2);
        let tabs: Vec<TabId> = rt
            .state
            .session
            .as_ref()
            .unwrap()
            .layout()
            .tabs
            .iter()
            .map(|tab| tab.id)
            .collect();
        let (first, second) = (tabs[0], tabs[1]);

        let (tx, ty) = rt
            .find(&format!("cacharrito.tab.{}", first.value()))
            .unwrap();
        secondary_click_at(&mut rt, tx, ty, &mut t);
        assert!(rt.state.menu.is_some());
        for key in ["rename-tab", "close-tab", "new-tab"] {
            assert!(rt.find(&format!("cacharrito.menu.{key}")).is_some());
        }
        // The first entry is highlighted: Enter opens the inline rename editor
        // on the clicked tab, which also becomes active.
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 2);
        assert!(rt.state.menu.is_none());
        assert_eq!(rt.state.editing_tab, Some(first));
        assert_eq!(rt.state.tab, Some(first));
        rt.key(key(RuneKey::Escape, Mods::NONE));
        settle_frames(&mut rt, &mut t, 2);
        assert_eq!(rt.state.editing_tab, None);

        // Down skips the separator to Close Tab; closing the active first tab
        // leaves the other tab active.
        let (tx, ty) = rt
            .find(&format!("cacharrito.tab.{}", first.value()))
            .unwrap();
        secondary_click_at(&mut rt, tx, ty, &mut t);
        rt.key(key(RuneKey::Down, Mods::NONE));
        rt.frame(t);
        assert_eq!(rt.state.menu.as_ref().unwrap().selected, Some(2));
        rt.key(key(RuneKey::Enter, Mods::NONE));
        settle_frames(&mut rt, &mut t, 2);
        assert!(rt.state.menu.is_none());
        assert_eq!(rt.state.session.as_ref().unwrap().tab_count(), 1);
        assert_eq!(rt.state.tab, Some(second));
    }
}
