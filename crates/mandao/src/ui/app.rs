//! Application state and the Rune hooks that drive one terminal session.
//!
//! `setup` opens the session/PTY, attaches the rendering emulator and starts the wake
//! bridge and hot reload; `poll` drains the PTY only when something woke it, pumps config
//! reloads and core events, and reports whether anything visible changed; `on_key`
//! resolves configured chords before encoding keys into the focused pane; `view` paints
//! the shared row buffer.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use mandao_config::keybind::{Action, Chord};
use mandao_config::watch::{ReloadEvent, WatchSettings};
use mandao_config::{
    ConfigLoader, ConfigPaths, Language, Loaded, MandaoConfig, TermTheme, ThemeMode, ThemeRegistry,
};
use mandao_core::session::{PaneState, SessionManager};
use mandao_core::{
    ClipboardTarget, CoreConfig, CursorView, FrameDamage, PaneId, PasteInput, TabId, TermEvent,
    TermSize, UiInput, ViewBuffer,
};
use rune::{Cx, El, KeyEvent, Tx, Waker, memo};

use crate::i18n::Messages;

use super::appearance::Appearance;
use super::keys;
use super::reload::ReloadWatch;
use super::screen::{self, OwnedScreen, SharedRender};
use super::terminal::{self, Metrics, RuneTerminalSurface, TerminalSurface};
use super::wake;

/// Half period of the block-cursor blink, in seconds.
const CURSOR_BLINK_SECONDS: f64 = 0.53;

/// Follow-up delay after output that changed no grid row: the engine may be holding a
/// synchronized update whose timeout is not a PTY wake.
const ENGINE_TIMER_RETRY: Duration = Duration::from_millis(200);

/// Lifecycle of the terminal shown by the window.
#[derive(Clone, Debug, Default)]
pub enum Status {
    #[default]
    NoSession,
    Running,
    Exited(Option<i32>),
    Failed(String),
}

/// Everything the Rune view and hooks share.
pub struct Mandao {
    config: MandaoConfig,
    theme: TermTheme,
    appearance: Appearance,
    /// Last `(appearance.revision, Metrics)` measured; the font only changes with the
    /// appearance revision, so frames in between reuse the shaping result.
    metrics: Cell<Option<(u64, Metrics)>>,
    messages: Messages,
    bindings: BTreeMap<Chord, Action>,
    paths: Option<ConfigPaths>,
    session: Option<SessionManager>,
    /// One render target per pane; the view paints the focused pane's.
    renders: BTreeMap<PaneId, SharedRender>,
    /// Screen of a reproducible scene, used instead of a session.
    scene_render: Option<SharedRender>,
    focused: Option<PaneId>,
    tab: Option<TabId>,
    title: String,
    cwd: Option<PathBuf>,
    /// Last text a pane offered as the X11 primary selection.
    primary_selection: String,
    cursor: CursorView,
    applied_size: TermSize,
    /// Grid size computed by the last view, applied by the next poll (views only get `&S`).
    requested_size: Cell<TermSize>,
    reduced_motion: Cell<bool>,
    blink_on: bool,
    status: Status,
    scene: Option<&'static str>,
    bridge: Option<wake::WakeBridge>,
    reload: Option<ReloadWatch>,
    /// Rune's waker, kept so a reload can be restarted from a keybinding.
    waker: Option<Waker>,
}

/// Build the app state from the user's configuration, falling back to defaults.
pub fn init() -> Mandao {
    let loaded = match ConfigPaths::discover() {
        Ok(paths) => ConfigLoader::new(paths).load(),
        Err(error) => {
            eprintln!("mandao: cannot discover configuration paths, using defaults: {error}");
            Loaded::default()
        }
    };
    Mandao::new(loaded)
}

impl Mandao {
    fn new(loaded: Loaded) -> Self {
        let Loaded { config, paths, .. } = loaded;
        let theme = resolve_theme(&config, &paths);
        let appearance = Appearance::from_config(&config, &theme);
        let messages = Messages::new(config.ui.language);
        let bindings = keys::bindings(&config.keybindings);
        Self {
            config,
            theme,
            appearance,
            metrics: Cell::new(None),
            messages,
            bindings,
            paths: Some(paths),
            session: None,
            renders: BTreeMap::new(),
            scene_render: None,
            focused: None,
            tab: None,
            title: String::from("Mandao"),
            cwd: None,
            primary_selection: String::new(),
            cursor: CursorView::default(),
            applied_size: TermSize::default(),
            requested_size: Cell::new(TermSize::default()),
            reduced_motion: Cell::new(false),
            blink_on: true,
            status: Status::NoSession,
            scene: None,
            bridge: None,
            reload: None,
            waker: None,
        }
    }

    /// Replace the screen with a reproducible scene; no PTY is involved.
    pub fn load_scene(&mut self, name: &'static str, screen: OwnedScreen) {
        self.scene = Some(name);
        self.messages = Messages::new(Language::En);
        self.theme = TermTheme::default();
        self.appearance = Appearance::from_config(&MandaoConfig::default(), &self.theme);
        self.bindings.clear();
        let mut buffer = ViewBuffer::with_size(screen.size.normalised());
        buffer.update_from_view(&screen.view(), &FrameDamage::whole());
        self.scene_render = Some(Arc::new(Mutex::new(screen::RenderTarget {
            buffer,
            cursor: screen.cursor,
        })));
        self.cursor = screen.cursor;
        self.status = Status::Running;
        self.blink_on = true;
    }

    fn padding(&self) -> (f32, f32) {
        if self.scene.is_some() {
            // Scenes pin geometry to the defaults so captures do not depend on user config.
            (8.0, 8.0)
        } else {
            (
                self.config.window.padding_x as f32,
                self.config.window.padding_y as f32,
            )
        }
    }

    fn grid_size(&self, width: f32, height: f32, metrics: Metrics) -> TermSize {
        let (pad_x, pad_y) = self.padding();
        TermSize::new(
            cells(width - 2.0 * pad_x, metrics.cell_w),
            cells(height - 2.0 * pad_y, metrics.line_h),
        )
    }

    /// Cell metrics for the current appearance, measured once per appearance revision.
    fn metrics(&self) -> Metrics {
        let revision = self.appearance.revision;
        if let Some((cached, metrics)) = self.metrics.get()
            && cached == revision
        {
            return metrics;
        }
        let metrics = Metrics::measure(self.appearance.font);
        self.metrics.set(Some((revision, metrics)));
        metrics
    }

    fn cursor_shown(&self, cursor: CursorView, reduced_motion: bool) -> bool {
        cursor.visible && (reduced_motion || self.blink_on)
    }

    fn detail(&self) -> Option<Cow<'_, str>> {
        match &self.status {
            Status::Failed(message) => Some(Cow::Borrowed(message)),
            Status::Exited(Some(code)) => Some(Cow::Owned(format!("exit {code}"))),
            Status::Exited(None) => Some(Cow::Borrowed("exited")),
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
        memo("mandao.empty", version, || {
            terminal::empty_state(self.messages, &self.appearance, detail)
        })
    }

    /// The buffer the view paints: the scene's, or the focused pane's.
    fn current_render(&self) -> Option<&SharedRender> {
        self.scene_render
            .as_ref()
            .or_else(|| self.focused.and_then(|pane| self.renders.get(&pane)))
    }

    /// Attach a rendering emulator to `pane` unless it already has one.
    ///
    /// A free function over the fields so the session and the render map borrow separately.
    fn attach_pane(
        renders: &mut BTreeMap<PaneId, SharedRender>,
        session: &mut SessionManager,
        pane: PaneId,
        fallback: TermSize,
    ) {
        if renders.contains_key(&pane) {
            return;
        }
        let size = session
            .pane(pane)
            .map(|pane| pane.size)
            .unwrap_or(fallback)
            .normalised();
        let config = session.config().clone();
        let shared: SharedRender = Arc::new(Mutex::new(screen::RenderTarget::default()));
        let emulator = screen::RenderEmulator::new(size, &config, Arc::clone(&shared));
        if let Some(target) = session.pane_mut(pane) {
            target.terminal.attach_emulator(Box::new(emulator));
        }
        renders.insert(pane, shared);
    }

    /// Copy the engine's damage into the cached cursor state; true when pixels changed.
    fn absorb_damage(&mut self, damage: FrameDamage) -> bool {
        // Copy the cursor out in a short borrow instead of cloning the Arc every poll.
        let Some(cursor) = self
            .current_render()
            .map(|shared| screen::lock(shared).cursor)
        else {
            return false;
        };
        let cursor_changed = self.cursor != cursor;
        self.cursor = cursor;
        let rows_changed = damage.full || !damage.rows.is_empty();
        rows_changed || cursor_changed || damage.cursor || damage.selection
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
        self.reload = ReloadWatch::start(paths, waker, WatchSettings::default());
    }

    /// Apply settled reloads delivered by the watcher thread.
    fn pump_reload(&mut self) -> bool {
        let mut events = Vec::new();
        if let Some(reload) = &self.reload {
            while let Some(event) = reload.try_recv() {
                events.push(event);
            }
        }
        let mut changed = false;
        for event in events {
            match event {
                ReloadEvent::Applied(loaded) => changed |= self.apply_loaded(*loaded),
                ReloadEvent::Rejected { diagnostics } => {
                    eprintln!(
                        "mandao: configuration not reloaded:\n{}",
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
            let fallback = self.applied_size;
            Self::attach_pane(&mut self.renders, session, pane, fallback);
        }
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
                    self.cwd = Some(PathBuf::from(cwd));
                    self.refresh_window_title(tx);
                }
            }
            TermEvent::ClipboardStore { target, text } => match target {
                ClipboardTarget::Clipboard => tx.copy(text),
                ClipboardTarget::Primary | ClipboardTarget::Selection => {
                    self.primary_selection = text;
                    tx.offer_primary_selection(|state: &Mandao| state.primary_selection.clone());
                }
            },
            TermEvent::ClipboardLoad { target } => {
                if focused {
                    match target {
                        ClipboardTarget::Clipboard => {
                            tx.read_clipboard(|state: &mut Mandao, content, tx| {
                                let text = content.text().to_owned();
                                if !text.is_empty() {
                                    state.paste(&text, tx);
                                }
                            })
                        }
                        ClipboardTarget::Primary | ClipboardTarget::Selection => {
                            tx.read_primary_selection(|state: &mut Mandao, text, tx| {
                                if let Some(text) = text.filter(|text| !text.is_empty()) {
                                    state.paste(&text, tx);
                                }
                            });
                        }
                    }
                }
            }
            TermEvent::CursorShape(shape) if focused => self.cursor.shape = shape,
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
            String::from("Mandao")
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

    fn paste(&mut self, text: &str, tx: &mut Tx) {
        if self.send(UiInput::Paste(PasteInput {
            text: text.to_owned(),
        })) {
            tx.request_poll();
        }
    }

    /// Visible screen as text, for the copy action.
    fn visible_text(&self) -> String {
        let Some(shared) = self.current_render().cloned() else {
            return String::new();
        };
        let target = screen::lock(&shared);
        let mut lines = Vec::new();
        for row in target.buffer.rows() {
            let mut line = String::new();
            for cell in row.cells {
                if cell.width == 0 {
                    continue;
                }
                if cell.attrs.hidden() {
                    line.push(' ');
                    continue;
                }
                if cell.ch.is_control() {
                    line.push(' ');
                } else {
                    line.push(cell.ch);
                }
                line.extend(&cell.extras[..usize::from(cell.extras_len)]);
            }
            lines.push(line.trim_end().to_owned());
        }
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.join("\n")
    }

    fn action_new_tab(&mut self, tx: &mut Tx) -> bool {
        let Some(mut session) = self.session.take() else {
            return false;
        };
        let size = if self.applied_size.cols == 0 {
            TermSize::new(80, 24)
        } else {
            self.applied_size.normalised()
        };
        let opened = session.open_tab(size);
        let done = match opened {
            Ok(tab) => {
                self.tab = Some(tab);
                if let Some(pane) = session.focused_pane() {
                    self.focused = Some(pane);
                    Self::attach_pane(&mut self.renders, &mut session, pane, size);
                }
                tx.request_poll();
                true
            }
            Err(error) => {
                eprintln!("mandao: cannot open a tab: {error}");
                false
            }
        };
        self.session = Some(session);
        done
    }

    fn action_close_tab(&mut self, tx: &mut Tx) -> bool {
        let Some(mut session) = self.session.take() else {
            return false;
        };
        let Some(tab) = self.tab.or(session.layout().focused_tab) else {
            self.session = Some(session);
            return false;
        };
        let closed = session.close_tab(tab);
        if closed {
            self.renders.retain(|pane, _| session.pane(*pane).is_some());
            self.tab = session.layout().focused_tab;
            self.focused = session.focused_pane();
            if let Some(pane) = self.focused {
                let fallback = self.applied_size;
                Self::attach_pane(&mut self.renders, &mut session, pane, fallback);
            }
            if session.tab_count() == 0 {
                tx.quit();
            } else {
                tx.request_poll();
            }
        }
        self.session = Some(session);
        closed
    }

    fn action_cycle_tab(&mut self, delta: isize, tx: &mut Tx) -> bool {
        let Some(mut session) = self.session.take() else {
            return false;
        };
        let (ids, current) = {
            let layout = session.layout();
            let ids: Vec<TabId> = layout.tabs.iter().map(|tab| tab.id).collect();
            let current = layout
                .focused_tab
                .and_then(|id| ids.iter().position(|candidate| *candidate == id))
                .unwrap_or(0);
            (ids, current)
        };
        if ids.len() < 2 {
            self.session = Some(session);
            return false;
        }
        let next = (current as isize + delta).rem_euclid(ids.len() as isize) as usize;
        let id = ids[next];
        let focused = session.focus_tab(id);
        if focused {
            self.tab = Some(id);
            self.focused = session.focused_pane();
            if let Some(pane) = self.focused {
                let fallback = self.applied_size;
                Self::attach_pane(&mut self.renders, &mut session, pane, fallback);
            }
            tx.request_poll();
        }
        self.session = Some(session);
        focused
    }

    fn action_reload_config(&mut self, tx: &mut Tx) -> bool {
        let Some(paths) = self.paths.clone() else {
            return false;
        };
        let loaded = ConfigLoader::new(paths).load();
        if loaded.diagnostics.has_errors() {
            eprintln!(
                "mandao: configuration not reloaded:\n{}",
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
        let size = MandaoConfig::default().font.size;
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
                let text = self.visible_text();
                if text.is_empty() {
                    return false;
                }
                tx.copy(text);
                true
            }
            Action::Paste => {
                tx.read_clipboard(|state: &mut Mandao, content, tx| {
                    let text = content.text().to_owned();
                    if !text.is_empty() {
                        state.paste(&text, tx);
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
                tx.quit();
                true
            }
            // `keys::bindings` never captures actions without a UI.
            _ => false,
        }
    }
}

/// Resolve the terminal theme from the configuration and installed theme files.
fn resolve_theme(config: &MandaoConfig, paths: &ConfigPaths) -> TermTheme {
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
pub fn setup(state: &mut Mandao, waker: Waker) {
    // Rune re-runs setup after a live code edit; the session and bridges must survive it.
    if state.scene.is_some() || state.session.is_some() {
        return;
    }
    let core = CoreConfig {
        scrollback_lines: state.config.general.scrollback_lines,
        shell: state.config.general.shell.clone(),
        // TODO(terminfo): TERM=mandao once the terminfo entry ships; xterm-256color until then.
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

    let tab = match sessions.open_tab(size) {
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
    Mandao::attach_pane(&mut state.renders, &mut sessions, pane, size);
    state.focused = Some(pane);

    state.applied_size = size;
    state.status = Status::Running;
    state.bridge = wake::WakeBridge::spawn(sessions.wake().clone(), waker.clone());
    state.waker = Some(waker);
    state.start_reload();
    state.session = Some(sessions);
}

/// Per-frame drain. Returns true only when something visible changed.
pub fn poll(state: &mut Mandao, t: f64, tx: &mut Tx) -> bool {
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
    if requested.cols > 0
        && requested.rows > 0
        && requested.normalised() != state.applied_size
        && let (Some(session), Some(tab)) = (state.session.as_mut(), state.tab)
        && session.resize_tab(tab, requested.normalised())
    {
        state.applied_size = requested.normalised();
    }

    let budget = state
        .session
        .as_ref()
        .map(|session| session.config().parse_budget())
        .unwrap_or_default();
    let had_wake = state.session.as_ref().is_some_and(SessionManager::has_wake);
    let damage = state
        .session
        .as_mut()
        .and_then(|session| session.poll_if_needed(budget));
    if let Some(damage) = damage {
        // Output that changed no row may be a synchronized update: its timeout is an
        // engine timer, not a PTY wake, so ask for one follow-up frame.
        if had_wake && damage.is_empty() {
            tx.wake_after(ENGINE_TIMER_RETRY);
        }
        changed |= state.absorb_damage(damage);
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

    let exit = state.focused.and_then(|pane| {
        state
            .session
            .as_ref()
            .and_then(|session| session.pane(pane))
            .and_then(|pane| match pane.terminal.state() {
                PaneState::Exited(status) => Some(status.code),
                PaneState::Running | PaneState::Terminating => None,
            })
    });
    if let Some(code) = exit
        && !matches!(state.status, Status::Exited(_))
    {
        state.status = Status::Exited(code);
        changed = true;
    }

    let blinking = matches!(state.status, Status::Running)
        && state.cursor.visible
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
pub fn on_key(state: &mut Mandao, event: &KeyEvent, tx: &mut Tx) -> bool {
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
    let Some(input) = keys::key_input(event) else {
        return false;
    };
    let handled = state.send(UiInput::Key(input));
    if handled {
        // The echo returns through the PTY wake; this event changes nothing the view reads.
        tx.live_only();
    }
    handled
}

/// Paint the window: terminal grid, cursor overlay or the empty state.
pub fn view(state: &Mandao, cx: &mut Cx<Mandao>) -> El {
    let (width, height) = cx.window_size();
    let reduced_motion = cx.is_reduced_motion();
    state.reduced_motion.set(reduced_motion);

    let metrics = state.metrics();
    state
        .requested_size
        .set(state.grid_size(width, height, metrics));

    let root = rune::col()
        .w_full()
        .h_full()
        .fill(state.appearance.background);
    let Some(shared) = state.current_render() else {
        let detail = state.detail();
        return root.child(state.empty_state(detail.as_deref()));
    };
    let target = screen::lock(shared);
    if target.buffer.row_count() == 0 {
        let detail = state.detail();
        return root.child(state.empty_state(detail.as_deref()));
    }

    let (pad_x, pad_y) = state.padding();
    root.child(
        RuneTerminalSurface
            .view(
                &target.buffer,
                target.cursor,
                &state.appearance,
                metrics,
                state.cursor_shown(target.cursor, reduced_motion),
            )
            .px(pad_x)
            .py(pad_y),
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
            config: MandaoConfig::default(),
            paths: ConfigPaths::default(),
            ..Loaded::default()
        };
        let mut app = Mandao::new(loaded);
        let first = app.metrics();
        let cached = app.metrics.get().expect("cached after the first read");
        assert_eq!(cached.1, first);

        app.config.font.size += 2.0;
        app.appearance = Appearance::from_config(&app.config, &app.theme);
        let second = app.metrics();
        assert_ne!(app.metrics.get().unwrap().0, cached.0);
        assert!(second.cell_w > 0.0);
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
            config: MandaoConfig::default(),
            paths: ConfigPaths::default(),
            ..Loaded::default()
        };
        let mut app = Mandao::new(loaded);
        let before = app.appearance.revision;

        let mut config = MandaoConfig::default();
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
}
