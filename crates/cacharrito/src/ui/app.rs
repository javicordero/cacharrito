//! Application state and the Rune hooks that drive one terminal session.
//!
//! `setup` opens the session/PTY, starts the wake
//! bridge and hot reload; `poll` drains the PTY only when something woke it, pumps config
//! reloads and core events, and reports whether anything visible changed; `on_key`
//! resolves configured chords before encoding keys into the focused pane; `view` paints
//! the visible row buffer.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use cacharrito_config::keybind::{Action, Chord};
use cacharrito_config::state;
use cacharrito_config::watch::{ReloadEvent, ReloadWatch, WatchSettings};
use cacharrito_config::{
    CacharritoConfig, ConfigLoader, ConfigPaths, Language, Loaded, TabBar, TermTheme, ThemeMode,
    ThemeRegistry, WorkingDirectory,
};
use cacharrito_core::session::{Pane, PaneState, SessionManager};
use cacharrito_core::{
    ClipboardTarget, CoreConfig, CursorView, FrameDamage, GridPoint, PaneId, PasteInput,
    ScrollCommand, SelectionCommand, SelectionKind, SelectionSide, TabId, TermEvent, TermSize,
    UiInput, ViewBuffer,
};
use rune::{Cx, El, KeyEvent, Tx, Waker, memo};

use crate::cli::Cli;
use crate::i18n::Messages;

use super::appearance::Appearance;
use super::keys;
use super::screen::{OwnedScreen, RenderTarget};
use super::tabs;
use super::terminal::{self, Metrics, RuneTerminalSurface, TerminalSurface};
use super::wake;

/// Half period of the block-cursor blink, in seconds.
const CURSOR_BLINK_SECONDS: f64 = 0.53;

/// Lifecycle of the terminal shown by the window.
#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    NoSession,
    Running,
    Failed(String),
}

/// One tab row for the bar, resolved from the session or a deterministic scene.
#[derive(Clone, Debug)]
pub(super) struct TabEntry {
    pub id: TabId,
    pub label: String,
    pub active: bool,
    pub close_visible: bool,
}

/// Everything the Rune view and hooks share.
pub struct Cacharrito {
    config: CacharritoConfig,
    theme: TermTheme,
    appearance: Appearance,
    /// Last `(appearance.revision, resolved, Metrics)` measured. `resolved` is false when
    /// Rune measured a provisional fallback face before its system-mono fonts finished loading;
    /// such a result is re-measured on the next view instead of being reused.
    metrics: Cell<Option<(u64, bool, Metrics)>>,
    messages: Messages,
    bindings: BTreeMap<Chord, Action>,
    paths: Option<ConfigPaths>,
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
    /// Deterministic tab rows used by headless scenes that have no PTY session.
    scene_tabs: Vec<TabEntry>,
    /// Last resolved (tab, label) pairs, so hidden-tab title/cwd changes trigger a repaint.
    tab_labels: Vec<(TabId, String)>,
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

/// Build the app state from the user's configuration, falling back to defaults.
pub fn init() -> Cacharrito {
    let loaded = match ConfigPaths::discover() {
        Ok(paths) => ConfigLoader::new(paths).load(),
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
        let Loaded { config, paths, .. } = loaded;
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
            watch_sources: loaded.sources,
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
            scene_tabs: Vec::new(),
            tab_labels: Vec::new(),
        }
    }

    /// Replace the screen with a reproducible scene; no PTY is involved.
    pub fn load_scene(&mut self, name: &'static str, screen: OwnedScreen) {
        self.scene = Some(name);
        self.hovered_tab = None;
        self.scene_tabs.clear();
        self.tab_labels.clear();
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
            })
            .collect();
    }

    pub(super) fn tab_bar_visible(&self) -> bool {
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
                    label: tab_label(pane, self.messages),
                    active,
                    close_visible: active || self.hovered_tab == Some(tab.id),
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
        let current: Vec<(TabId, String)> = self
            .tab_entries()
            .into_iter()
            .map(|entry| (entry.id, entry.label))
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

    fn absorb_damage(&mut self, damage: FrameDamage) -> bool {
        if damage.is_empty() {
            return false;
        }
        let Some(engine) = self
            .focused
            .and_then(|id| self.session.as_ref()?.pane(id)?.terminal.emulator())
        else {
            return false;
        };
        self.target.update(engine, &damage);
        true
    }

    /// Apply a reloaded configuration to the live app.
    fn apply_loaded(&mut self, loaded: Loaded) -> bool {
        let Loaded { config, paths, .. } = loaded;
        let theme = resolve_theme(&config, &paths);
        self.bindings = keys::bindings(&config.keybindings);
        self.messages = Messages::new(config.ui.language);
        self.appearance = Appearance::from_config(&config, &theme);
        self.theme = theme;
        self.config = config;
        self.paths = Some(paths);
        if self.reload.is_none() {
            self.watch_sources = loaded.sources;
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
        self.focused = focused;
        self.tab = tab;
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
            // Bell, hyperlink and prompt marks have no visible UI yet.
            _ => {}
        }
    }

    /// Window title from the pane title, falling back to its working directory.
    fn refresh_window_title(&self, tx: &mut Tx) {
        let title = if !self.title.is_empty() && self.title != "Terminal" {
            self.title.clone()
        } else if let Some(cwd) = &self.cwd {
            cwd.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| cwd.display().to_string())
        } else {
            String::from("Cacharrito")
        };
        tx.set_title(title);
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

    fn drag(&mut self, drag: &rune::Drag) {
        if drag.cancelled() {
            self.select(SelectionCommand::Clear);
            return;
        }
        let (px, py) = self.padding();
        let metrics = self.metrics();
        let (point, side) = hit_cell(
            drag.x - px,
            drag.y - py,
            metrics,
            self.target.buffer.size(),
            self.target.offset,
        );
        self.select(match drag.phase {
            rune::Phase::Down => SelectionCommand::Start {
                anchor: point,
                side,
                kind: SelectionKind::Simple,
            },
            rune::Phase::Move | rune::Phase::Up => SelectionCommand::Update { point, side },
        });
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
            tx.quit();
            return true;
        }
        if closing_active {
            self.focus_changed(tx);
            return true;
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
            Action::NewTab => self.action_new_tab(tx),
            Action::CloseTab => self.action_close_tab(tx),
            Action::NextTab => self.action_cycle_tab(1, tx),
            Action::PreviousTab => self.action_cycle_tab(-1, tx),
            Action::ReloadConfig => self.action_reload_config(tx),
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

/// Display label for a tab: OSC 0/2 title, then cwd basename, then the translated fallback.
fn tab_label(pane: Option<&Pane>, messages: Messages) -> String {
    if let Some(terminal) = pane.map(|pane| &pane.terminal) {
        let title = terminal.title().trim();
        if !title.is_empty() && title != "Terminal" {
            return title.to_owned();
        }
        if let Some(cwd) = terminal.cwd()
            && let Some(name) = cwd.file_name()
            && !name.is_empty()
        {
            return name.to_string_lossy().into_owned();
        }
    }
    messages.get(crate::i18n::Message::TabUntitled).to_owned()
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
    let damage = state
        .session
        .as_mut()
        .and_then(|session| session.poll_if_needed_for(budget, state.focused));
    if let Some(damage) = damage {
        changed |= state.absorb_damage(damage);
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

    // A shell that exits closes its tab immediately; the last tab quits the app.
    let exited_tabs: Vec<TabId> = state
        .session
        .as_ref()
        .map(|session| {
            let mut tabs = Vec::new();
            for pane in session.panes() {
                if matches!(pane.terminal.state(), PaneState::Exited(_))
                    && let Some(tab) = session.tab_of(pane.id)
                    && !tabs.contains(&tab)
                {
                    tabs.push(tab);
                }
            }
            tabs
        })
        .unwrap_or_default();
    for tab in exited_tabs {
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

/// Paint the window: terminal grid, cursor overlay or the empty state.
pub fn view(state: &Cacharrito, cx: &mut Cx<Cacharrito>) -> El {
    // Keep pointer presses on the tab bar from stealing keyboard focus from the terminal.
    cx.keyboard_focus_only();
    let (width, window_height) = cx.window_size();
    let height = if rune_updater::ready().is_some() {
        window_height - 23.0
    } else {
        window_height
    };
    let reduced_motion = cx.is_reduced_motion();
    state.reduced_motion.set(reduced_motion);

    let show_tabs = state.tab_bar_visible();
    let bar_height = if show_tabs { tabs::BAR_HEIGHT } else { 0.0 };
    let terminal_height = (height - bar_height).max(0.0);
    let metrics = state.metrics();
    state
        .requested_size
        .set(state.grid_size(width, terminal_height, metrics));

    let mut root = rune::col()
        .w_full()
        .h_full()
        .fill(state.appearance.background);
    let scheduled = rune_updater::status().is_some_and(|s| s.on_quit);
    let title = match (state.messages.language() == Language::Es, scheduled) {
        (true, false) => "Actualizar al salir",
        (false, false) => "Update on quit",
        (true, true) => "Se actualizará al salir · Cancelar",
        (false, true) => "Will update on quit · Cancel",
    };
    root = rune_updater::pill!(@label on_press, root, title, state.appearance.ui.accent, true,
        move |_: &mut Cacharrito, _: &mut rune::Tx| {
            rune_updater::request(rune_updater::Action::OnQuit(!scheduled));
        }
    );
    if show_tabs {
        let entries = state.tab_entries();
        if let Some(bar) = tabs::view(&entries, width, &state.appearance, state.messages) {
            root = root.child(bar);
        }
    }
    let target = &state.target;
    if target.buffer.row_count() == 0 {
        let detail = state.detail();
        return root.child(state.empty_state(detail.as_deref()));
    }

    let (pad_x, pad_y) = state.padding();
    let surface = RuneTerminalSurface(state.focused)
        .view(
            target,
            &state.appearance,
            metrics,
            state.cursor_shown(target.cursor, reduced_motion),
        )
        .px(pad_x)
        .py(pad_y)
        .key("cacharrito.viewport")
        .cursor(rune::Cursor::Text)
        .on_wheel(|s: &mut Cacharrito, event, tx| {
            if event.cancelled || !s.wheel(event.dy) {
                tx.live_only();
            }
            true
        })
        .on_drag(|s: &mut Cacharrito, drag, _| s.drag(drag));
    root.child(rune::el().w_full().grow(1.0).min_h(0.0).child(surface))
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
    fn osc7_updates_state_and_new_tabs_inherit_it() {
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
        let canonical = std::fs::canonicalize(&target).unwrap();
        let mut rt = runtime(app);
        let handles = log.handles();
        pump_output(
            &mut rt,
            &handles[0],
            format!("\x1b]7;file://host{}\x07", canonical.display()).as_bytes(),
            0.016,
        );
        assert_eq!(state::load_last_cwd(&paths), Some(canonical.clone()));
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
        rt.try_click("cacharrito.tab.new")
            .expect("the + action stays visible and clickable beside the scroll strip");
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
}
