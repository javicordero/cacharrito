//! Sessions: tabs, split panes, focus and the PTY/emulator glue (M4).
//!
//! [`SessionManager`] owns every pane, tab and PTY and is the single source of truth for
//! the layout (ARCHITECTURE D7). It runs on the UI thread: [`SessionManager::poll`]
//! drains the PTYs within a [`ParseBudget`] and merges their damage, while
//! [`SessionManager::handle`] encodes UI input into [`PtyWrite`] commands for the
//! focused pane.
//!
//! Two rules keep the UI thread cheap:
//!
//! - Per-pane buffering is bounded ([`DEFAULT_PENDING_LIMIT`]): a pane only drains from
//!   its PTY while there is room in its parse buffer, so the PTY's bounded output
//!   buffer keeps applying backpressure to the child instead of being copied into an
//!   unbounded `Vec`.
//! - Teardown is handed to a background reaper with one deadline for the whole batch;
//!   closing a pane never waits for the child on the UI thread.
//!
//! [`Wake`] is a coalescing flag that producers (PTY readers, the UI) set to tell the
//! event loop that [`SessionManager::poll`] has work; [`SessionManager::poll_if_needed`]
//! consumes it. A wake also signals a condition variable, so an event-loop bridge can
//! block in [`Wake::wait`] instead of polling the flag.

pub mod encoder;
pub mod layout;

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::pty::{self, PtyOptions};
use crate::{
    CoreConfig, Emulator, EngineEvent, ExitStatus, FrameDamage, Hyperlink, LayoutNode, PaneId,
    ParseBudget, PromptMark, PtyError, PtySession, PtySize, PtyWrite, SearchMatch, SearchQuery,
    SessionTree, SplitAxis, Tab, TabId, TermEvent, TermModes, TermSize, UiInput,
};

pub use encoder::{BasicEncoder, InputEncoder};
pub use layout::FocusDirection;

/// Grace given to a child before it is killed during teardown.
pub const DEFAULT_TERMINATE_GRACE: Duration = Duration::from_millis(500);

/// Maximum bytes a pane keeps buffered between the PTY and the parser.
///
/// Draining stops at this cap, which is what makes the PTY's bounded output buffer
/// (and therefore the child) feel backpressure. It matches the default parse budget
/// so one frame can always make progress on a full buffer.
pub const DEFAULT_PENDING_LIMIT: usize = 256 * 1024;

/// Consumed bytes are only moved out of the pending buffer once this much has piled up.
const PENDING_COMPACT_THRESHOLD: usize = 64 * 1024;

/// Maximum semantic events kept per pane for the UI.
///
/// Events are state notifications (bell, clipboard, hyperlink, prompt marks);
/// dropping the oldest keeps the most recent state when a program floods them.
pub const MAX_PENDING_EVENTS: usize = 256;

/// Session-layer failure.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error(transparent)]
    Pty(#[from] PtyError),
    #[error("unknown pane {0:?}")]
    UnknownPane(PaneId),
    #[error("unknown tab {0:?}")]
    UnknownTab(TabId),
}

/// Coalescing wake flag shared between event producers and the session loop.
///
/// Any number of [`WakeHandle::wake`] calls collapse into one pending notification;
/// the consumer drains it with [`Wake::take`]. Every wake also bumps a stamp and
/// signals a condition variable, so a waiter (the UI wake bridge) blocks in
/// [`Wake::wait`] without a polling timeout. Handles are cheap to clone and safe to
/// move to PTY reader threads.
#[derive(Clone, Debug, Default)]
pub struct Wake {
    state: Arc<WakeState>,
}

#[derive(Debug, Default)]
struct WakeState {
    dirty: AtomicBool,
    /// Bumped by every wake; waiters sleep until it moves past their stamp.
    stamp: Mutex<u64>,
    signal: Condvar,
}

impl Wake {
    pub fn new() -> Self {
        Self::default()
    }

    /// Mark the session as having work and release any thread waiting in
    /// [`Wake::wait`].
    pub fn wake(&self) {
        let mut stamp = self
            .state
            .stamp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *stamp += 1;
        self.state.dirty.store(true, Ordering::Release);
        self.state.signal.notify_all();
    }

    /// True while a notification is pending, without consuming it.
    pub fn is_woken(&self) -> bool {
        self.state.dirty.load(Ordering::Acquire)
    }

    /// Consume the notification; true when there was one.
    pub fn take(&self) -> bool {
        self.state.dirty.swap(false, Ordering::AcqRel)
    }

    /// Current wake stamp, to hand back to [`Wake::wait`].
    pub fn stamp(&self) -> u64 {
        *self
            .state
            .stamp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Block until a wake newer than `seen` arrives; returns the new stamp.
    ///
    /// The pending flag is not consumed (the session loop still drains it with
    /// [`Wake::take`]). Waiting on the stamp instead of the flag means a waiter that
    /// already reacted to a pending wake sleeps until the next one, while a wake that
    /// arrives before the wait cannot be lost.
    pub fn wait(&self, seen: u64) -> u64 {
        let mut stamp = self
            .state
            .stamp
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        while *stamp == seen {
            stamp = self
                .state
                .signal
                .wait(stamp)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        *stamp
    }

    /// Producer-side handle for other threads (PTY readers, UI callbacks).
    pub fn handle(&self) -> WakeHandle {
        WakeHandle(self.clone())
    }
}

/// Producer side of a [`Wake`]: only `wake` is exposed, and it shares the
/// single implementation with [`Wake::wake`].
#[derive(Clone, Debug)]
pub struct WakeHandle(Wake);

impl WakeHandle {
    pub fn wake(&self) {
        self.0.wake();
    }
}

/// Lifecycle of one terminal pane.
///
/// `Running -> Exited -> Terminating`; a close request moves straight to
/// `Terminating` and hands the PTY to the reaper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PaneState {
    /// PTY attached; the child may still be running.
    Running,
    /// The child exited; the last screen stays until the pane is closed.
    Exited(ExitStatus),
    /// Close requested; the PTY belongs to the background reaper.
    Terminating,
}

/// One pane's terminal: the PTY, the emulator (when M1 is attached) and its state.
pub struct TerminalSession {
    pty: Option<Box<dyn PtySession>>,
    emulator: Option<Box<dyn Emulator>>,
    pending: Vec<u8>,
    /// Start of the unparsed bytes in `pending`; the prefix before it was parsed.
    pending_start: usize,
    pending_limit: usize,
    state: PaneState,
    /// Pane title shown in the tab/window. Starts as the `Cacharrito`
    /// placeholder; OSC titles are ignored until the first line is
    /// submitted (see `note_input`), so startup noise (e.g. ble.sh's
    /// `[[`) never replaces it.
    title: String,
    /// Whether the user has submitted a line (Enter) to this pane.
    submitted_line: bool,
    cwd: Option<PathBuf>,
    /// Damage produced outside the parse loop (resize) and not returned yet.
    pending_damage: FrameDamage,
    /// Bounded semantic events waiting for the UI.
    events: VecDeque<TermEvent>,
}

impl TerminalSession {
    pub fn new(pty: Box<dyn PtySession>) -> Self {
        Self {
            pty: Some(pty),
            emulator: None,
            pending: Vec::new(),
            pending_start: 0,
            pending_limit: DEFAULT_PENDING_LIMIT,
            state: PaneState::Running,
            title: String::from("Cacharrito"),
            submitted_line: false,
            cwd: None,
            pending_damage: FrameDamage::default(),
            events: VecDeque::new(),
        }
    }

    /// Attach the emulator once the terminal engine exists (M1).
    pub fn attach_emulator(&mut self, emulator: Box<dyn Emulator>) {
        self.emulator = Some(emulator);
    }

    /// Borrow the session's engine for a synchronous render on the UI thread.
    pub fn emulator(&self) -> Option<&dyn Emulator> {
        self.emulator.as_deref()
    }

    /// Consume viewport damage immediately so direct UI gestures need no PTY wake.
    pub fn scroll(&mut self, command: crate::ScrollCommand) -> FrameDamage {
        let Some(engine) = self.emulator.as_mut() else {
            return FrameDamage::default();
        };
        engine.scroll(command);
        engine.take_damage()
    }

    pub fn apply_selection(
        &mut self,
        command: crate::SelectionCommand,
    ) -> Option<crate::SelectionRange> {
        let engine = self.emulator.as_mut()?;
        engine.apply_selection(command);
        engine.selection()
    }

    pub fn selection_text(&self) -> Option<String> {
        self.emulator.as_ref()?.selection_text()
    }

    /// Every match of `query` in this pane, scrollback included, in grid
    /// order and bounded by `limit`. Empty without an emulator.
    pub fn search_all(&self, query: &mut SearchQuery, limit: usize) -> Vec<SearchMatch> {
        self.emulator
            .as_ref()
            .map(|engine| engine.search_all(query, limit))
            .unwrap_or_default()
    }

    /// Hyperlink covering `point` in this pane, if any. `None` without an
    /// emulator (Phase B plumbing; no UI consumes this yet).
    pub fn hyperlink_at(&self, point: crate::GridPoint) -> Option<Hyperlink> {
        self.emulator.as_ref()?.hyperlink_at(point)
    }

    /// Bring `point` into this pane's viewport and consume the resulting
    /// damage immediately, like `scroll`.
    pub fn scroll_to(&mut self, point: crate::GridPoint) -> FrameDamage {
        let Some(engine) = self.emulator.as_mut() else {
            return FrameDamage::default();
        };
        engine.scroll_to(point);
        engine.take_damage()
    }

    /// The PTY, or `None` once the pane is terminating and the reaper owns it.
    pub fn pty(&self) -> Option<&dyn PtySession> {
        self.pty.as_deref()
    }

    pub fn pty_mut(&mut self) -> Option<&mut (dyn PtySession + 'static)> {
        self.pty.as_deref_mut()
    }

    pub fn state(&self) -> PaneState {
        self.state
    }

    pub fn exit_status(&self) -> Option<ExitStatus> {
        match self.state {
            PaneState::Exited(status) => Some(status),
            PaneState::Running | PaneState::Terminating => None,
        }
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
    }

    /// Mark the first submitted line: drop the `Cacharrito` placeholder
    /// (an empty title falls back to the cwd basename) and start
    /// accepting OSC titles.
    fn mark_line_submitted(&mut self) {
        if self.submitted_line {
            return;
        }
        self.submitted_line = true;
        if self.title == "Cacharrito" {
            self.title.clear();
        }
    }

    /// Note user input delivered to the PTY: a newline/CR means a command
    /// line was submitted. Typing alone does not open the title gate.
    fn note_input(&mut self, bytes: &[u8]) {
        if bytes.iter().any(|byte| matches!(byte, b'\n' | b'\r')) {
            self.mark_line_submitted();
        }
    }

    pub fn cwd(&self) -> Option<&PathBuf> {
        self.cwd.as_ref()
    }

    pub fn set_cwd(&mut self, cwd: Option<PathBuf>) {
        self.cwd = cwd;
    }

    /// Current terminal modes (defaults until an emulator is attached).
    pub fn modes(&self) -> TermModes {
        self.emulator
            .as_ref()
            .map(|emulator| emulator.modes())
            .unwrap_or_default()
    }

    /// Unparsed bytes still buffered in this pane.
    fn pending_available(&self) -> usize {
        self.pending.len() - self.pending_start
    }

    fn has_pending(&self) -> bool {
        self.pending_available() > 0
    }

    /// Drain at most `max` bytes from the PTY into the pending buffer, never beyond
    /// `pending_limit`. Leaving the rest in the PTY is what preserves backpressure.
    fn refill(&mut self, max: usize) {
        let space = self.pending_limit.saturating_sub(self.pending_available());
        let max = space.min(max);
        if max == 0 {
            return;
        }
        let Some(pty) = self.pty.as_mut() else {
            return;
        };
        let bytes = pty.drain_output(max);
        if bytes.is_empty() {
            return;
        }
        if self.pending_start == self.pending.len() {
            // Everything buffered was already parsed: take ownership of the drained
            // buffer instead of copying it into `pending` (the common case).
            self.pending = bytes;
            self.pending_start = 0;
        } else {
            self.pending.extend_from_slice(&bytes);
        }
    }

    /// Drop the parsed prefix. Moving the tail is amortised: either everything was
    /// consumed, or enough was consumed to be worth one move.
    fn compact(&mut self, half: bool) {
        if self.pending_start == 0 {
            return;
        }
        let all = self.pending_start == self.pending.len();
        if all
            || self.pending_start >= PENDING_COMPACT_THRESHOLD
            || (half && self.pending_start * 2 >= self.pending.len())
        {
            self.pending.drain(..self.pending_start);
            self.pending_start = 0;
        }
    }

    /// Drain output, parse it within `budget` and return (damage, bytes parsed).
    ///
    /// Timers and events are drained even when no bytes are pending, so a
    /// synchronized-update timeout or a queued DA/DSR reply never waits for the
    /// next output.
    fn poll(&mut self, budget: ParseBudget) -> (FrameDamage, usize) {
        let started = Instant::now();
        let mut damage = std::mem::take(&mut self.pending_damage);
        let mut parsed = 0usize;
        let mut remaining = budget.max_bytes;

        if let Some(emulator) = self.emulator.as_mut()
            && emulator.poll_timers()
        {
            damage.merge(emulator.take_damage());
        }
        self.drain_engine_events();

        if self.pty.is_some() && self.emulator.is_some() {
            let mut advanced = false;
            loop {
                if remaining == 0 || started.elapsed() >= budget.max_time {
                    break;
                }
                self.refill(remaining);
                if !self.has_pending() {
                    break;
                }
                self.compact(false);
                let time_left = budget.max_time.saturating_sub(started.elapsed());
                let emulator = self.emulator.as_mut().expect("checked above");
                let slice = &self.pending[self.pending_start..];
                let outcome = emulator.advance(
                    slice,
                    ParseBudget {
                        max_bytes: remaining,
                        max_time: time_left,
                    },
                );
                advanced = true;
                let consumed = outcome.consumed.min(self.pending_available());
                if consumed == 0 {
                    break;
                }
                self.pending_start += consumed;
                parsed += consumed;
                remaining = remaining.saturating_sub(consumed);
                if outcome.budget_exhausted {
                    break;
                }
            }
            // One damage snapshot per poll instead of per parsed chunk: the emulator
            // accumulates it internally and nothing reads it between advances.
            if advanced && let Some(emulator) = self.emulator.as_mut() {
                damage.merge(emulator.take_damage());
            }
        }

        // Events produced by the bytes just parsed (DA/DSR replies, title,
        // clipboard...) must leave the engine in the same poll: a child blocked
        // on a cursor report produces no further wake to route them later.
        self.drain_engine_events();

        self.compact(true);
        self.reap_exit();
        self.refresh_foreground_cwd();
        (damage, parsed)
    }

    /// Refresh the pane's working directory from the PTY foreground process group when
    /// the platform can report it (Linux `/proc/<pgid>/cwd`). OSC 7 and the initial spawn
    /// directory remain the fallback when the query is unavailable.
    fn refresh_foreground_cwd(&mut self) {
        let Some(cwd) = self.pty.as_ref().and_then(|pty| pty.foreground_cwd()) else {
            return;
        };
        if !cwd.is_dir() || self.cwd.as_ref() == Some(&cwd) {
            return;
        }
        self.cwd = Some(cwd);
    }

    /// Drain the engine event queue into the PTY and the UI queue.
    fn drain_engine_events(&mut self) {
        let Some(emulator) = self.emulator.as_mut() else {
            return;
        };
        let events = emulator.take_events();
        self.route_events(events);
    }

    /// Route engine events: PTY replies go back to the child, title/cwd become
    /// pane state and the rest is queued (bounded) for the UI.
    fn route_events(&mut self, events: Vec<EngineEvent>) {
        for event in events {
            match event {
                EngineEvent::PtyReply(bytes) => {
                    let Some(pty) = self.pty.as_mut() else {
                        continue;
                    };
                    if let Err(error) = pty.write_input(&bytes) {
                        log::debug!("dropping PTY reply: {error}");
                    }
                }
                EngineEvent::Term(TermEvent::Title(title)) => {
                    // Until the first command line is submitted, OSC titles
                    // are startup noise (shell rc / ble.sh internals such
                    // as `[[`) and must not replace the placeholder.
                    if self.submitted_line {
                        self.title = title;
                    }
                }
                EngineEvent::Term(TermEvent::WorkingDirectory(cwd)) => {
                    self.cwd = Some(PathBuf::from(cwd));
                }
                EngineEvent::Term(event) => {
                    // An integrated shell reaching command start/output also
                    // proves a command ran.
                    if matches!(
                        event,
                        TermEvent::PromptMark(PromptMark::CommandStart | PromptMark::CommandOutput)
                    ) {
                        self.mark_line_submitted();
                    }
                    self.push_event(event);
                }
            }
        }
    }

    fn push_event(&mut self, event: TermEvent) {
        if self.events.len() == MAX_PENDING_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    /// Drain the semantic events queued for the UI.
    pub fn take_events(&mut self) -> Vec<TermEvent> {
        self.events.drain(..).collect()
    }

    /// True when bytes or damage still need a poll.
    fn has_pending_work(&self) -> bool {
        self.has_pending() || !self.pending_damage.is_empty()
    }

    /// Deadline of the next engine timer, if any.
    fn next_deadline(&self) -> Option<Instant> {
        self.emulator
            .as_ref()
            .and_then(|emulator| emulator.next_deadline())
    }

    fn reap_exit(&mut self) {
        if !matches!(self.state, PaneState::Running) {
            return;
        }
        let Some(pty) = self.pty.as_mut() else {
            return;
        };
        if let Ok(Some(status)) = pty.try_exit() {
            self.state = PaneState::Exited(status);
        }
    }

    fn resize(&mut self, size: TermSize) -> Result<(), PtyError> {
        if let Some(emulator) = &mut self.emulator {
            emulator.resize(size);
            // A resize reflows the grid: the full repaint it requests must
            // survive until the next poll even when no bytes arrive.
            let damage = emulator.take_damage();
            self.pending_damage.merge(damage);
        }
        match self.pty.as_mut() {
            Some(pty) => pty.resize(size.into()),
            None => Ok(()),
        }
    }

    /// Detach the PTY for the reaper. Returns `None` when it was already taken.
    fn begin_termination(&mut self) -> Option<Box<dyn PtySession>> {
        if matches!(self.state, PaneState::Terminating) {
            return None;
        }
        self.state = PaneState::Terminating;
        self.pending.clear();
        self.pending_start = 0;
        self.pending_damage = FrameDamage::default();
        self.events.clear();
        self.pty.take()
    }
}

/// One pane in the layout tree.
pub struct Pane {
    pub id: PaneId,
    pub terminal: TerminalSession,
    pub size: TermSize,
}

/// Creates the terminal behind a new pane.
///
/// Production uses [`ShellSpawner`]; tests inject a mock PTY/emulator pair. `wake` is
/// the session's producer handle: spawners that run threads (the real PTY reader)
/// must call it when there is work, so the event loop never polls blindly.
pub trait PaneSpawner: Send {
    fn spawn(&mut self, size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError>;

    /// Spawn in an explicit working directory when the spawner supports it.
    ///
    /// The default preserves existing test spawners and ignores the directory; production
    /// uses [`ShellSpawner`], which passes it to the child and remembers it as the initial cwd.
    fn spawn_in(
        &mut self,
        size: TermSize,
        wake: WakeHandle,
        cwd: Option<&Path>,
    ) -> Result<TerminalSession, PtyError> {
        let _ = cwd;
        self.spawn(size, wake)
    }

    /// Retarget shells spawned from now on; live panes keep their shell.
    /// The default ignores the change (test spawners), like `spawn_in`.
    fn set_shell(&mut self, _shell: Option<String>) {}

    fn set_windows_cwd_hooks(&mut self, _powershell: bool, _cmd: bool) {}
}

/// Spawns the configured (or platform default) shell on a real PTY.
pub struct ShellSpawner {
    config: CoreConfig,
}

impl ShellSpawner {
    pub fn new(config: CoreConfig) -> Self {
        Self { config }
    }
}

impl PaneSpawner for ShellSpawner {
    fn set_windows_cwd_hooks(&mut self, powershell: bool, cmd: bool) {
        self.config.powershell_cwd = powershell;
        self.config.cmd_cwd = cmd;
    }

    fn set_shell(&mut self, shell: Option<String>) {
        self.config.shell = shell;
    }

    fn spawn(&mut self, size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError> {
        self.spawn_in(size, wake, None)
    }

    fn spawn_in(
        &mut self,
        size: TermSize,
        wake: WakeHandle,
        cwd: Option<&Path>,
    ) -> Result<TerminalSession, PtyError> {
        let mut shell = pty::shell::from_config(&self.config);
        if let Some(cwd) = cwd {
            shell = shell.cwd(cwd);
        }
        let initial_cwd = shell.cwd.clone();
        let pty = pty::spawn(PtyOptions {
            size: size.into(),
            shell,
            buffer_bytes: self.config.pty_buffer_bytes,
            wake: Some(pty::WakeNotify::new(move || wake.wake())),
        })?;
        let mut terminal = TerminalSession::new(Box::new(pty));
        terminal.set_cwd(initial_cwd);
        terminal.attach_emulator(Box::new(crate::vt::VtEmulator::from_config(
            size,
            &self.config,
        )));
        Ok(terminal)
    }
}

// ---------------------------------------------------------------------------
// Background reaper
// ---------------------------------------------------------------------------

struct ReapJob {
    pty: Box<dyn PtySession>,
    deadline: Instant,
    ack: Sender<()>,
}

/// Terminates detached PTYs on one background thread, earliest deadline first.
///
/// The UI thread only enqueues; `flush` waits for acknowledgements until a single
/// global deadline, and never past it even if a PTY's own teardown blocks longer.
struct Reaper {
    jobs: Option<Sender<ReapJob>>,
    acks: Receiver<()>,
    ack_tx: Sender<()>,
    pending: usize,
    worker: Option<JoinHandle<()>>,
}

impl Reaper {
    fn new() -> Self {
        let (jobs_tx, jobs_rx) = mpsc::channel::<ReapJob>();
        let (ack_tx, acks) = mpsc::channel::<()>();
        let worker = thread::Builder::new()
            .name(String::from("cacharrito-session-reaper"))
            .spawn(move || {
                while let Ok(job) = jobs_rx.recv() {
                    let grace = job.deadline.saturating_duration_since(Instant::now());
                    let mut pty = job.pty;
                    pty.terminate(grace);
                    drop(pty);
                    let _ = job.ack.send(());
                }
            })
            .ok();
        Self {
            jobs: Some(jobs_tx),
            acks,
            ack_tx,
            pending: 0,
            worker,
        }
    }

    fn submit(&mut self, pty: Box<dyn PtySession>, deadline: Instant) {
        let grace = deadline.saturating_duration_since(Instant::now());
        let job = ReapJob {
            pty,
            deadline,
            ack: self.ack_tx.clone(),
        };
        match self.jobs.as_ref() {
            Some(tx) => match tx.send(job) {
                Ok(()) => self.pending += 1,
                // The worker is gone: terminate inline rather than leak the PTY.
                Err(error) => {
                    let mut pty = error.0.pty;
                    pty.terminate(grace);
                }
            },
            None => {
                let mut pty = job.pty;
                pty.terminate(grace);
            }
        }
    }

    /// Wait until every submitted job acknowledges or `deadline` passes.
    fn flush(&mut self, deadline: Instant) -> bool {
        while self.pending > 0 {
            if self.worker.as_ref().is_some_and(JoinHandle::is_finished) {
                return false;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return false;
            }
            match self.acks.recv_timeout(remaining) {
                Ok(()) => self.pending -= 1,
                Err(_) => return false,
            }
        }
        true
    }

    fn shutdown(&mut self, deadline: Instant) {
        // Closing the queue lets the worker exit after the jobs already submitted.
        self.jobs = None;
        self.flush(deadline);
        // Join a finished worker; otherwise detach: the reaper finishes on its
        // own and the UI never waits for it.
        if let Some(worker) = self.worker.take()
            && worker.is_finished()
        {
            let _ = worker.join();
        }
    }
}

impl Drop for Reaper {
    fn drop(&mut self) {
        self.shutdown(Instant::now());
    }
}

// ---------------------------------------------------------------------------
// Session manager
// ---------------------------------------------------------------------------

/// Tabs, split panes, focus and their PTYs.
pub struct SessionManager {
    config: CoreConfig,
    spawner: Box<dyn PaneSpawner>,
    encoder: Box<dyn InputEncoder>,
    tree: SessionTree,
    panes: BTreeMap<PaneId, Pane>,
    next_pane: u64,
    next_tab: u64,
    /// Latest requested size per pane; a resize never overwrites another pane's.
    pending_resizes: BTreeMap<PaneId, PtySize>,
    /// Viewport of each tab, used to relayout panes after split/close.
    tab_sizes: BTreeMap<TabId, TermSize>,
    round_robin: usize,
    /// Scratch round-robin order for `poll`; reused so polling never allocates.
    poll_order: Vec<PaneId>,
    wake: Wake,
    reaper: Option<Reaper>,
    /// Bounded (pane, event) queue drained by the UI.
    events: VecDeque<(PaneId, TermEvent)>,
}

impl SessionManager {
    /// Empty manager that spawns real shells for new panes.
    pub fn new(config: CoreConfig) -> Self {
        let spawner = ShellSpawner::new(config.clone());
        Self::with_spawner(config, Box::new(spawner))
    }

    /// Change the shell for panes spawned from now on (settings panel and
    /// hot reloads). Live panes keep the shell they started with.
    pub fn set_shell(&mut self, shell: Option<String>) {
        self.config.shell = shell.clone();
        self.spawner.set_shell(shell);
    }

    /// Apply the prompt setting only to future shells.
    pub fn set_windows_cwd_hooks(&mut self, powershell: bool, cmd: bool) {
        self.config.powershell_cwd = powershell;
        self.config.cmd_cwd = cmd;
        self.spawner.set_windows_cwd_hooks(powershell, cmd);
    }

    /// Manager with an injected pane spawner (used by tests).
    pub fn with_spawner(config: CoreConfig, spawner: Box<dyn PaneSpawner>) -> Self {
        Self {
            config,
            spawner,
            encoder: Box::new(BasicEncoder::default()),
            tree: SessionTree::default(),
            panes: BTreeMap::new(),
            next_pane: 0,
            next_tab: 0,
            pending_resizes: BTreeMap::new(),
            tab_sizes: BTreeMap::new(),
            round_robin: 0,
            poll_order: Vec::new(),
            wake: Wake::new(),
            reaper: None,
            events: VecDeque::new(),
        }
    }

    /// Replace the input encoder (M2 plugs its full encoder here).
    pub fn set_encoder(&mut self, encoder: Box<dyn InputEncoder>) {
        self.encoder = encoder;
    }

    pub fn config(&self) -> &CoreConfig {
        &self.config
    }

    /// The current layout tree, for rendering and directional focus.
    pub fn layout(&self) -> &SessionTree {
        &self.tree
    }

    pub fn pane_count(&self) -> usize {
        self.panes.len()
    }

    pub fn tab_count(&self) -> usize {
        self.tree.tabs.len()
    }

    pub fn panes(&self) -> impl Iterator<Item = &Pane> {
        self.panes.values()
    }

    pub fn pane(&self, id: PaneId) -> Option<&Pane> {
        self.panes.get(&id)
    }

    pub fn pane_mut(&mut self, id: PaneId) -> Option<&mut Pane> {
        self.panes.get_mut(&id)
    }

    /// Focused pane of the focused tab, if any.
    pub fn focused_pane(&self) -> Option<PaneId> {
        let tab = self
            .tree
            .tabs
            .iter()
            .find(|tab| Some(tab.id) == self.tree.focused_tab)?;
        tab.focused_pane.filter(|id| self.panes.contains_key(id))
    }

    /// Coalescing wake flag for this session.
    pub fn wake(&self) -> &Wake {
        &self.wake
    }

    /// Producer handle other threads can use to wake the session loop.
    pub fn wake_handle(&self) -> WakeHandle {
        self.wake.handle()
    }

    /// True while a wake notification is pending.
    pub fn has_wake(&self) -> bool {
        self.wake.is_woken()
    }

    /// Consume the pending wake notification.
    pub fn take_wake(&self) -> bool {
        self.wake.take()
    }

    fn next_pane_id(&mut self) -> PaneId {
        let id = PaneId::new(self.next_pane);
        self.next_pane += 1;
        id
    }

    /// Tab containing `pane`, if any.
    pub fn tab_of(&self, pane: PaneId) -> Option<TabId> {
        self.tree
            .tabs
            .iter()
            .find(|tab| layout::contains(&tab.layout, pane))
            .map(|tab| tab.id)
    }

    /// Open a tab with one pane in the manager's default directory and focus it.
    pub fn open_tab(&mut self, size: TermSize) -> Result<TabId, SessionError> {
        self.open_tab_in(size, None)
    }

    /// Open a tab with one pane in `cwd` (or the process default when `None`) and focus it.
    pub fn open_tab_in(
        &mut self,
        size: TermSize,
        cwd: Option<&Path>,
    ) -> Result<TabId, SessionError> {
        let size = size.normalised();
        let mut terminal = self.spawner.spawn_in(size, self.wake.handle(), cwd)?;
        if terminal.cwd().is_none() {
            terminal.set_cwd(cwd.map(Path::to_path_buf));
        }
        let pane_id = self.next_pane_id();
        self.panes.insert(
            pane_id,
            Pane {
                id: pane_id,
                terminal,
                size,
            },
        );
        let tab_id = TabId::new(self.next_tab);
        self.next_tab += 1;
        let title = format!("Terminal {}", self.tree.tabs.len() + 1);
        self.tree.tabs.push(Tab {
            id: tab_id,
            title,
            manual_title: None,
            focused_pane: Some(pane_id),
            layout: LayoutNode::Leaf(pane_id),
        });
        self.tree.focused_tab = Some(tab_id);
        self.tab_sizes.insert(tab_id, size);
        self.wake.wake();
        Ok(tab_id)
    }

    /// Split `target` in half along `axis` and focus the new pane.
    pub fn split(&mut self, target: PaneId, axis: SplitAxis) -> Result<PaneId, SessionError> {
        self.split_with_ratio(target, axis, 0.5)
    }

    /// Split `target` with an explicit first-child ratio.
    pub fn split_with_ratio(
        &mut self,
        target: PaneId,
        axis: SplitAxis,
        ratio: f32,
    ) -> Result<PaneId, SessionError> {
        let tab_index = self
            .tree
            .tabs
            .iter()
            .position(|tab| layout::contains(&tab.layout, target))
            .ok_or(SessionError::UnknownPane(target))?;
        let tab_id = self.tree.tabs[tab_index].id;
        let size = self
            .panes
            .get(&target)
            .ok_or(SessionError::UnknownPane(target))?
            .size;
        let half = split_size(size, axis);
        // The new pane is born in the origin pane's directory, like a
        // new tab; without a known cwd the spawner default applies.
        let origin_cwd = self
            .panes
            .get(&target)
            .and_then(|pane| pane.terminal.cwd().cloned());
        let terminal = self
            .spawner
            .spawn_in(half, self.wake.handle(), origin_cwd.as_deref())?;
        let new_id = self.next_pane_id();
        if !layout::split_leaf(
            &mut self.tree.tabs[tab_index].layout,
            target,
            new_id,
            axis,
            ratio,
        ) {
            return Err(SessionError::UnknownPane(target));
        }
        self.tree.tabs[tab_index].focused_pane = Some(new_id);
        self.panes.insert(
            new_id,
            Pane {
                id: new_id,
                terminal,
                size: half,
            },
        );
        self.recompute_tab(tab_id);
        self.wake.wake();
        Ok(new_id)
    }

    /// Close a pane, terminate its PTY and give the space to its sibling.
    pub fn close_pane(&mut self, id: PaneId) -> bool {
        self.close_pane_with_grace(id, DEFAULT_TERMINATE_GRACE)
    }

    pub fn close_pane_with_grace(&mut self, id: PaneId, grace: Duration) -> bool {
        let Some(mut pane) = self.panes.remove(&id) else {
            return false;
        };
        let deadline = Instant::now() + grace;
        if let Some(pty) = pane.terminal.begin_termination() {
            self.submit_reap(pty, deadline);
        }
        self.pending_resizes.remove(&id);

        let Some(tab_index) = self
            .tree
            .tabs
            .iter()
            .position(|tab| layout::contains(&tab.layout, id))
        else {
            self.wake.wake();
            return true;
        };
        let tab_id = self.tree.tabs[tab_index].id;
        match layout::remove_leaf(self.tree.tabs[tab_index].layout.clone(), id) {
            Some(node) => {
                let tab = &mut self.tree.tabs[tab_index];
                tab.layout = node;
                if tab.focused_pane == Some(id) {
                    tab.focused_pane = layout::first_leaf(&tab.layout);
                }
                self.recompute_tab(tab_id);
            }
            None => {
                self.tree.tabs.remove(tab_index);
                self.tab_sizes.remove(&tab_id);
                if self.tree.focused_tab == Some(tab_id) {
                    self.tree.focused_tab = self
                        .tree
                        .tabs
                        .get(tab_index.min(self.tree.tabs.len().saturating_sub(1)))
                        .map(|tab| tab.id);
                }
            }
        }
        self.wake.wake();
        true
    }

    /// Close a tab and every pane in it.
    pub fn close_tab(&mut self, id: TabId) -> bool {
        self.close_tab_with_grace(id, DEFAULT_TERMINATE_GRACE)
    }

    pub fn close_tab_with_grace(&mut self, id: TabId, grace: Duration) -> bool {
        let Some(index) = self.tree.tabs.iter().position(|tab| tab.id == id) else {
            return false;
        };
        let deadline = Instant::now() + grace;
        for leaf in layout::leaves(&self.tree.tabs[index].layout) {
            if let Some(mut pane) = self.panes.remove(&leaf) {
                if let Some(pty) = pane.terminal.begin_termination() {
                    self.submit_reap(pty, deadline);
                }
                self.pending_resizes.remove(&leaf);
            }
        }
        self.tree.tabs.remove(index);
        self.tab_sizes.remove(&id);
        if self.tree.focused_tab == Some(id) {
            self.tree.focused_tab = self
                .tree
                .tabs
                .get(index.min(self.tree.tabs.len().saturating_sub(1)))
                .map(|tab| tab.id);
        }
        self.wake.wake();
        true
    }

    /// Focus a pane (and its tab).
    pub fn focus_pane(&mut self, id: PaneId) -> bool {
        if !self.panes.contains_key(&id) {
            return false;
        }
        let Some(tab) = self
            .tree
            .tabs
            .iter_mut()
            .find(|tab| layout::contains(&tab.layout, id))
        else {
            return false;
        };
        tab.focused_pane = Some(id);
        self.tree.focused_tab = Some(tab.id);
        true
    }

    /// Set (or clear) a tab's manual title. The value is trimmed;
    /// whitespace-only and `None` both clear it, returning the tab to
    /// its automatic title. Manual titles live only in this session.
    pub fn set_tab_title(&mut self, tab: TabId, title: Option<String>) -> bool {
        let Some(tab) = self.tree.tabs.iter_mut().find(|t| t.id == tab) else {
            return false;
        };
        tab.manual_title = title.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
        true
    }

    /// Focus a tab.
    pub fn focus_tab(&mut self, id: TabId) -> bool {
        if !self.tree.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        self.tree.focused_tab = Some(id);
        true
    }

    /// Move focus to the nearest pane in `direction`.
    pub fn focus_direction(&mut self, direction: FocusDirection) -> Option<PaneId> {
        let current = self.focused_pane()?;
        let tab = self
            .tree
            .tabs
            .iter_mut()
            .find(|tab| layout::contains(&tab.layout, current))?;
        let next = layout::neighbor(&tab.layout, current, direction)?;
        tab.focused_pane = Some(next);
        Some(next)
    }

    /// Grow or shrink the split around the focused pane; false when no split matches.
    pub fn resize_focused(&mut self, axis: SplitAxis, delta: f32) -> bool {
        let Some(current) = self.focused_pane() else {
            return false;
        };
        let Some(tab) = self
            .tree
            .tabs
            .iter_mut()
            .find(|tab| layout::contains(&tab.layout, current))
        else {
            return false;
        };
        if !layout::adjust_ratio(&mut tab.layout, current, axis, delta) {
            return false;
        }
        let tab_id = tab.id;
        self.recompute_tab(tab_id);
        self.wake.wake();
        true
    }

    /// Set the ratio of the split whose first subtree starts at
    /// `first_leaf` (the identity a divider drag carries), then relayout
    /// the owning tab. False when no such split exists.
    pub fn set_split_ratio_for(&mut self, first_leaf: PaneId, ratio: f32) -> bool {
        let Some(tab) = self
            .tree
            .tabs
            .iter_mut()
            .find(|tab| layout::contains(&tab.layout, first_leaf))
        else {
            return false;
        };
        if !layout::set_ratio(&mut tab.layout, first_leaf, ratio) {
            return false;
        }
        let tab_id = tab.id;
        self.recompute_tab(tab_id);
        self.wake.wake();
        true
    }

    /// Resize a tab's viewport and relayout every pane in it.
    pub fn resize_tab(&mut self, id: TabId, size: TermSize) -> bool {
        if !self.tree.tabs.iter().any(|tab| tab.id == id) {
            return false;
        }
        self.tab_sizes.insert(id, size.normalised());
        self.recompute_tab(id);
        self.wake.wake();
        true
    }

    /// Drain every pane, apply at most one pending resize and merge the damage.
    ///
    /// Leaves a wake pending when there is still work (leftover bytes or queued
    /// resizes) so the loop can call again without guessing.
    pub fn poll(&mut self, budget: ParseBudget) -> FrameDamage {
        self.poll_for(budget, None)
    }

    /// Poll every pane, but return only the focused pane's damage.
    ///
    /// Background tabs keep draining their PTYs (backpressure and events stay live), yet
    /// their output never touches the focused view buffer; switching tabs repaints from the
    /// focused emulator with `FrameDamage::whole()`.
    pub fn poll_focused(&mut self, budget: ParseBudget, focused: PaneId) -> FrameDamage {
        self.poll_for(budget, Some(focused))
    }

    /// Drain every pane and return each pane's damage under its own id,
    /// so a multi-pane view can repaint every visible pane into its own
    /// buffer. Panes that produced no damage are omitted. The parse
    /// budget is still shared and split round-robin across panes.
    pub fn poll_panes(&mut self, budget: ParseBudget) -> Vec<(PaneId, FrameDamage)> {
        self.wake.take();
        let started = Instant::now();
        let mut damages: Vec<(PaneId, FrameDamage)> = Vec::new();

        if let Some((pane_id, size)) = self.pending_resizes.pop_first() {
            let _ = self.apply_resize(pane_id, size);
        }

        // Reuse one scratch buffer for the round-robin order: no allocation per poll.
        let mut order = std::mem::take(&mut self.poll_order);
        order.clear();
        order.extend(self.panes.keys().copied());
        let count = order.len();
        if count > 0 {
            let start = self.round_robin;
            let mut remaining = budget.max_bytes;
            for offset in 0..count {
                if remaining == 0 || started.elapsed() >= budget.max_time {
                    break;
                }
                let id = order[(start + offset) % count];
                let Some(pane) = self.panes.get_mut(&id) else {
                    continue;
                };
                // Split what is left instead of letting the first pane drain it all:
                // unused budget flows forward because the share is recomputed.
                let left = count - offset;
                let time_left = budget.max_time.saturating_sub(started.elapsed());
                let pane_budget = ParseBudget {
                    max_bytes: (remaining / left).max(1),
                    max_time: time_left / left as u32,
                };
                let (pane_damage, consumed) = pane.terminal.poll(pane_budget);
                let pane_events = pane.terminal.take_events();
                remaining = remaining.saturating_sub(consumed);
                if !pane_damage.is_empty() {
                    damages.push((id, pane_damage));
                }
                for event in pane_events {
                    self.push_event(id, event);
                }
            }
            self.round_robin = (start + 1) % count;
        }
        self.poll_order = order;

        if self.has_pending_work() {
            self.wake.wake();
        }
        damages
    }

    fn poll_for(&mut self, budget: ParseBudget, only: Option<PaneId>) -> FrameDamage {
        let mut damage = FrameDamage::default();
        for (id, pane_damage) in self.poll_panes(budget) {
            if only.is_none_or(|pane| pane == id) {
                damage.merge(pane_damage);
            }
        }
        damage
    }

    fn push_event(&mut self, pane: PaneId, event: TermEvent) {
        if self.events.len() == MAX_PENDING_EVENTS {
            self.events.pop_front();
        }
        self.events.push_back((pane, event));
    }

    /// Drain the semantic events queued for the UI, tagged with their pane.
    pub fn take_events(&mut self) -> Vec<(PaneId, TermEvent)> {
        self.events.drain(..).collect()
    }

    /// Earliest engine timer across all panes, independent of PTY activity.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.panes
            .values()
            .filter_map(|pane| pane.terminal.next_deadline())
            .min()
    }

    /// Poll on a pending wake or due timer; `None` means there was nothing to do.
    ///
    /// This is the loop-friendly entry point once PTY readers hold a
    /// [`WakeHandle`]; [`SessionManager::poll`] remains available for callers that
    /// deliberately poll every frame.
    pub fn poll_if_needed(&mut self, budget: ParseBudget) -> Option<FrameDamage> {
        self.poll_if_needed_for(budget, None)
    }

    /// Wake/timer-gated variant of [`Self::poll_panes`]: `None` when
    /// there was nothing to do, exactly like [`Self::poll_if_needed`].
    pub fn poll_if_needed_panes(
        &mut self,
        budget: ParseBudget,
    ) -> Option<Vec<(PaneId, FrameDamage)>> {
        if self.wake.take() {
            return Some(self.poll_panes(budget));
        }
        if self
            .next_deadline()
            .is_none_or(|deadline| deadline > Instant::now())
        {
            return None;
        }
        Some(self.poll_panes(budget))
    }

    /// Like [`Self::poll_if_needed`], returning only the focused pane's damage when given.
    pub fn poll_if_needed_for(
        &mut self,
        budget: ParseBudget,
        focused: Option<PaneId>,
    ) -> Option<FrameDamage> {
        if self.wake.take() {
            return Some(self.poll_for(budget, focused));
        }
        if self
            .next_deadline()
            .is_none_or(|deadline| deadline > Instant::now())
        {
            return None;
        }
        Some(self.poll_for(budget, focused))
    }

    fn has_pending_work(&self) -> bool {
        !self.pending_resizes.is_empty()
            || self
                .panes
                .values()
                .any(|pane| pane.terminal.has_pending_work())
    }

    fn apply_resize(&mut self, pane_id: PaneId, size: PtySize) -> Result<(), PtyError> {
        let Some(pane) = self.panes.get_mut(&pane_id) else {
            return Ok(());
        };
        let size = TermSize::new(size.cols, size.rows).normalised();
        pane.size = size;
        pane.terminal.resize(size)
    }

    /// Recompute every pane size of a tab from its viewport and split ratios.
    fn recompute_tab(&mut self, tab_id: TabId) {
        let Some(area) = self.tab_sizes.get(&tab_id).copied() else {
            return;
        };
        let sizes = {
            let Some(tab) = self.tree.tabs.iter().find(|tab| tab.id == tab_id) else {
                return;
            };
            let mut sizes = Vec::new();
            layout_sizes(&tab.layout, area, &mut sizes);
            sizes
        };
        for (id, size) in sizes {
            let Some(pane) = self.panes.get_mut(&id) else {
                continue;
            };
            if pane.size != size {
                pane.size = size;
                self.pending_resizes.insert(id, size.into());
            }
        }
    }

    fn submit_reap(&mut self, pty: Box<dyn PtySession>, deadline: Instant) {
        self.reaper
            .get_or_insert_with(Reaper::new)
            .submit(pty, deadline);
    }

    /// Wait for reaped PTYs until `timeout`; false when the deadline passed first.
    pub fn flush_terminations(&mut self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        match self.reaper.as_mut() {
            Some(reaper) => reaper.flush(deadline),
            None => true,
        }
    }

    /// Encode UI input and route it to the focused pane's writer queue.
    ///
    /// Resizes are queued per pane and applied once by a later
    /// [`SessionManager::poll`]; they are not returned as writes, so a resize is
    /// never applied twice. The returned writes are what the UI should deliver to
    /// the PTY writer threads; [`SessionManager::deliver`] does that here.
    pub fn handle(&mut self, input: UiInput) -> Vec<PtyWrite> {
        match input {
            UiInput::Resize { pane, size } => {
                if !self.panes.contains_key(&pane) {
                    return Vec::new();
                }
                self.pending_resizes.insert(pane, size);
                if let Some(tab_id) = self.tab_of(pane) {
                    let single = self
                        .tree
                        .tabs
                        .iter()
                        .find(|tab| tab.id == tab_id)
                        .is_some_and(|tab| layout::leaves(&tab.layout).len() == 1);
                    if single {
                        self.tab_sizes
                            .insert(tab_id, TermSize::new(size.cols, size.rows).normalised());
                    }
                }
                self.wake.wake();
                Vec::new()
            }
            input => {
                let Some(pane) = self.focused_pane() else {
                    return Vec::new();
                };
                let modes = self
                    .panes
                    .get(&pane)
                    .map(|pane| pane.terminal.modes())
                    .unwrap_or_default();
                let bytes = self.encoder.encode(&input, modes);
                if bytes.is_empty() {
                    Vec::new()
                } else {
                    vec![PtyWrite::Input { pane, bytes }]
                }
            }
        }
    }

    /// Deliver one [`PtyWrite`] to its pane (input, resize or shutdown).
    pub fn deliver(&mut self, write: PtyWrite) -> Result<(), PtyError> {
        match write {
            PtyWrite::Input { pane, bytes } => match self.panes.get_mut(&pane) {
                Some(pane) => {
                    pane.terminal.note_input(&bytes);
                    match pane.terminal.pty_mut() {
                        Some(pty) => pty.write_input(&bytes),
                        None => Ok(()),
                    }
                }
                None => Ok(()),
            },
            PtyWrite::Resize { pane, size } => {
                // A direct delivery supersedes any queued resize for this pane.
                self.pending_resizes.remove(&pane);
                let applied = self.apply_resize(pane, size);
                // The resize damage must reach the UI through a poll.
                self.wake.wake();
                applied
            }
            PtyWrite::Shutdown { pane } => {
                self.close_pane(pane);
                Ok(())
            }
        }
    }

    /// Terminate every PTY and clear the layout, waiting no longer than `grace`.
    pub fn terminate_all(&mut self, grace: Duration) {
        let deadline = Instant::now() + grace;
        for (_, mut pane) in std::mem::take(&mut self.panes) {
            if let Some(pty) = pane.terminal.begin_termination() {
                self.submit_reap(pty, deadline);
            }
        }
        self.tree = SessionTree::default();
        self.tab_sizes.clear();
        self.pending_resizes.clear();
        self.wake.wake();
        // One deadline for the whole batch, not a fresh grace per wait.
        if let Some(reaper) = self.reaper.as_mut() {
            let _ = reaper.flush(deadline);
        }
    }
}

impl Drop for SessionManager {
    fn drop(&mut self) {
        self.terminate_all(Duration::from_millis(200));
    }
}

fn split_size(size: TermSize, axis: SplitAxis) -> TermSize {
    match axis {
        SplitAxis::Horizontal => TermSize::new((size.cols / 2).max(1), size.rows.max(1)),
        SplitAxis::Vertical => TermSize::new(size.cols.max(1), (size.rows / 2).max(1)),
    }
}

/// Split a viewport between two children, keeping at least one cell each.
fn split_area(area: TermSize, axis: SplitAxis, ratio: f32) -> (TermSize, TermSize) {
    let ratio = ratio.clamp(layout::MIN_RATIO, layout::MAX_RATIO);
    match axis {
        SplitAxis::Horizontal => {
            let cols = area.cols.max(1);
            let first = ((f32::from(cols) * ratio).round() as u16).clamp(1, cols);
            let second = cols.saturating_sub(first).max(1);
            (
                TermSize::new(first, area.rows.max(1)),
                TermSize::new(second, area.rows.max(1)),
            )
        }
        SplitAxis::Vertical => {
            let rows = area.rows.max(1);
            let first = ((f32::from(rows) * ratio).round() as u16).clamp(1, rows);
            let second = rows.saturating_sub(first).max(1);
            (
                TermSize::new(area.cols.max(1), first),
                TermSize::new(area.cols.max(1), second),
            )
        }
    }
}

/// Flatten a layout into (pane, size) pairs for a given viewport.
fn layout_sizes(node: &LayoutNode, area: TermSize, out: &mut Vec<(PaneId, TermSize)>) {
    match node {
        LayoutNode::Leaf(id) => out.push((*id, area)),
        LayoutNode::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let (first_area, second_area) = split_area(area, *axis, *ratio);
            layout_sizes(first, first_area, out);
            layout_sizes(second, second_area, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pty::{MockPty, MockPtyHandle};
    use crate::{KeyCode, KeyInput, KeyKind, Modifiers, ParseOutcome, PasteInput, ScreenView};
    use std::sync::Mutex;

    /// Emulator double: consumes a fixed number of bytes per call and records them.
    struct TestEmulator {
        consume: usize,
        received: Arc<Mutex<Vec<u8>>>,
        damage: FrameDamage,
        size: TermSize,
        modes: TermModes,
        events: Vec<EngineEvent>,
        timer_damage: Option<FrameDamage>,
        deadline: Option<Instant>,
    }

    impl TestEmulator {
        fn new(consume: usize) -> Self {
            Self {
                consume,
                received: Arc::new(Mutex::new(Vec::new())),
                damage: FrameDamage::default(),
                size: TermSize::default(),
                modes: TermModes::default(),
                events: Vec::new(),
                timer_damage: None,
                deadline: None,
            }
        }

        fn log(&self) -> Arc<Mutex<Vec<u8>>> {
            Arc::clone(&self.received)
        }
    }

    impl Emulator for TestEmulator {
        fn advance(&mut self, bytes: &[u8], budget: ParseBudget) -> ParseOutcome {
            let consumed = self.consume.min(bytes.len()).min(budget.max_bytes);
            self.received
                .lock()
                .unwrap()
                .extend_from_slice(&bytes[..consumed]);
            ParseOutcome {
                consumed,
                budget_exhausted: consumed < bytes.len(),
            }
        }

        fn resize(&mut self, size: TermSize) {
            self.size = size;
            self.damage = FrameDamage::whole();
        }

        fn take_damage(&mut self) -> FrameDamage {
            std::mem::take(&mut self.damage)
        }

        fn view(&self) -> ScreenView<'_> {
            ScreenView::empty()
        }

        fn modes(&self) -> TermModes {
            self.modes
        }

        fn take_events(&mut self) -> Vec<EngineEvent> {
            std::mem::take(&mut self.events)
        }

        fn poll_timers(&mut self) -> bool {
            self.deadline = None;
            match self.timer_damage.take() {
                Some(damage) => {
                    self.damage = damage;
                    true
                }
                None => false,
            }
        }

        fn next_deadline(&self) -> Option<Instant> {
            self.deadline
        }
    }

    #[derive(Clone, Default)]
    struct SpawnLog {
        handles: Arc<Mutex<Vec<MockPtyHandle>>>,
        cwds: Arc<Mutex<Vec<Option<PathBuf>>>>,
        shells: Arc<Mutex<Vec<Option<String>>>>,
    }

    impl SpawnLog {
        fn handles(&self) -> Vec<MockPtyHandle> {
            self.handles.lock().unwrap().clone()
        }

        fn cwds(&self) -> Vec<Option<PathBuf>> {
            self.cwds.lock().unwrap().clone()
        }

        fn shells(&self) -> Vec<Option<String>> {
            self.shells.lock().unwrap().clone()
        }
    }

    struct TestSpawner {
        log: SpawnLog,
        consume: usize,
        shell: Option<String>,
    }

    impl PaneSpawner for TestSpawner {
        fn set_shell(&mut self, shell: Option<String>) {
            self.shell = shell;
        }

        fn spawn(&mut self, size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError> {
            self.spawn_in(size, wake, None)
        }

        fn spawn_in(
            &mut self,
            size: TermSize,
            _wake: WakeHandle,
            cwd: Option<&Path>,
        ) -> Result<TerminalSession, PtyError> {
            let _ = size;
            self.log.shells.lock().unwrap().push(self.shell.clone());
            self.log
                .cwds
                .lock()
                .unwrap()
                .push(cwd.map(Path::to_path_buf));
            let pty = MockPty::new();
            self.log.handles.lock().unwrap().push(pty.handle());
            let mut terminal = TerminalSession::new(Box::new(pty));
            terminal.set_cwd(cwd.map(Path::to_path_buf));
            terminal.attach_emulator(Box::new(TestEmulator::new(self.consume)));
            Ok(terminal)
        }
    }

    fn manager(consume: usize) -> (SessionManager, SpawnLog) {
        let log = SpawnLog::default();
        let spawner = TestSpawner {
            log: log.clone(),
            consume,
            shell: None,
        };
        (
            SessionManager::with_spawner(CoreConfig::default(), Box::new(spawner)),
            log,
        )
    }

    #[test]
    fn set_shell_retargets_only_future_panes() {
        let (mut manager, log) = manager(0);
        manager.open_tab(TermSize::new(80, 24)).expect("first tab");
        manager.set_shell(Some("/bin/zsh".to_owned()));
        manager.open_tab(TermSize::new(80, 24)).expect("second tab");
        assert_eq!(log.shells(), vec![None, Some("/bin/zsh".to_owned())]);
    }

    fn budget(max_bytes: usize) -> ParseBudget {
        ParseBudget {
            max_bytes,
            max_time: Duration::from_secs(60),
        }
    }

    #[test]
    fn pending_buffer_stops_at_the_limit() {
        let (pty, _handle) = MockPty::with_output(&[b'x'; DEFAULT_PENDING_LIMIT + 4096]);
        let mut terminal = TerminalSession::new(Box::new(pty));
        terminal.attach_emulator(Box::new(TestEmulator::new(0)));

        let (_, consumed) = terminal.poll(budget(usize::MAX));

        assert_eq!(consumed, 0);
        assert_eq!(terminal.pending_available(), DEFAULT_PENDING_LIMIT);
        // The rest is still in the PTY, preserving backpressure.
        let rest = terminal.pty_mut().unwrap().drain_output(usize::MAX);
        assert_eq!(rest.len(), 4096);
    }

    #[test]
    fn pending_is_parsed_in_order_across_compactions() {
        let (pty, _handle) = MockPty::with_output(b"0123456789");
        let mut terminal = TerminalSession::new(Box::new(pty));
        let emulator = TestEmulator::new(1);
        let received = emulator.log();
        terminal.attach_emulator(Box::new(emulator));

        for _ in 0..10 {
            terminal.poll(budget(1));
        }
        assert_eq!(*received.lock().unwrap(), b"0123456789");
        assert_eq!(terminal.pending_available(), 0);
    }

    #[test]
    fn consumed_prefix_is_kept_until_it_is_worth_moving() {
        let (pty, _handle) = MockPty::with_output(b"");
        let mut terminal = TerminalSession::new(Box::new(pty));
        terminal.pending = b"abcdefgh".to_vec();
        terminal.pending_start = 2;

        terminal.compact(true);

        // Two bytes parsed out of eight: the prefix stays (no move).
        assert_eq!(terminal.pending_start, 2);

        terminal.pending_start = 5;
        terminal.compact(true);

        // More than half consumed: one move, then the buffer starts clean.
        assert_eq!(terminal.pending_start, 0);
        assert_eq!(terminal.pending, b"fgh".to_vec());
    }

    #[test]
    fn exit_moves_the_pane_to_exited() {
        let (pty, handle) = MockPty::with_output(b"");
        let mut terminal = TerminalSession::new(Box::new(pty));
        let status = ExitStatus {
            code: Some(0),
            success: true,
        };
        handle.set_exit(Some(status));

        terminal.poll(budget(16));

        assert_eq!(terminal.state(), PaneState::Exited(status));
        assert_eq!(terminal.exit_status(), Some(status));
    }

    #[test]
    fn resize_is_queued_per_pane_and_applied_once() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();

        assert!(
            manager
                .handle(UiInput::Resize {
                    pane,
                    size: PtySize {
                        rows: 30,
                        cols: 100,
                        ..PtySize::default()
                    },
                })
                .is_empty()
        );
        manager.handle(UiInput::Resize {
            pane,
            size: PtySize {
                rows: 40,
                cols: 120,
                ..PtySize::default()
            },
        });

        manager.poll(budget(64));
        let handle = log.handles()[0].clone();
        assert_eq!(handle.resizes().len(), 1);
        assert_eq!(handle.resizes()[0].cols, 120);

        manager.poll(budget(64));
        assert_eq!(handle.resizes().len(), 1);
        assert_eq!(manager.pane(pane).unwrap().size, TermSize::new(120, 40));
    }

    #[test]
    fn split_recomputes_both_pane_sizes() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        manager.split(first, SplitAxis::Horizontal).unwrap();

        // One resize per poll; drain the queue.
        for _ in 0..4 {
            manager.poll(budget(64));
        }
        let handles = log.handles();
        assert_eq!(handles.len(), 2);
        assert_eq!(handles[0].resizes().last().unwrap().cols, 40);
        assert_eq!(handles[0].resizes().last().unwrap().rows, 24);
        assert!(handles[1].resizes().is_empty()); // spawned at its final size
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(40, 24));
    }

    #[test]
    fn split_inherits_the_origin_pane_cwd() {
        let (mut manager, log) = manager(usize::MAX);
        manager
            .open_tab_in(TermSize::new(80, 24), Some(Path::new("/tmp/origin")))
            .unwrap();
        let first = manager.focused_pane().unwrap();
        manager.split(first, SplitAxis::Horizontal).unwrap();
        assert_eq!(
            log.cwds(),
            [
                Some(PathBuf::from("/tmp/origin")),
                Some(PathBuf::from("/tmp/origin"))
            ]
        );
    }

    #[test]
    fn poll_panes_keeps_damage_identity_per_pane() {
        // The test emulator only reports damage on resize, and one
        // pending resize is applied per poll, so each poll_panes call
        // surfaces exactly the resized pane, under its own id.
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        let second = manager.split(first, SplitAxis::Horizontal).unwrap();
        let tab = manager.layout().focused_tab.unwrap();

        let panes = manager.poll_panes(budget(usize::MAX));
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].0, first);
        assert!(panes[0].1.full);

        assert!(manager.resize_tab(tab, TermSize::new(100, 24)));
        let panes = manager.poll_panes(budget(usize::MAX));
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].0, first);
        assert!(panes[0].1.full);
        let panes = manager.poll_panes(budget(usize::MAX));
        assert_eq!(panes.len(), 1);
        assert_eq!(panes[0].0, second);
        assert!(panes[0].1.full);
        // Nothing left pending: no phantom entries.
        assert!(manager.poll_panes(budget(usize::MAX)).is_empty());
    }

    #[test]
    fn closing_a_middle_pane_restores_sibling_sizes_and_focus() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(90, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        let second = manager.split(first, SplitAxis::Horizontal).unwrap();
        let third = manager.split(second, SplitAxis::Horizontal).unwrap();
        for _ in 0..6 {
            manager.poll(budget(64));
        }
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(45, 24));
        assert_eq!(manager.pane(second).unwrap().size, TermSize::new(23, 24));
        assert_eq!(manager.pane(third).unwrap().size, TermSize::new(22, 24));

        assert!(manager.close_pane(second));
        for _ in 0..6 {
            manager.poll(budget(64));
        }
        // The sibling subtree inherits the whole second half; the tab
        // and its surviving panes stay alive with focus on a survivor.
        assert_eq!(manager.tab_count(), 1);
        assert_eq!(manager.pane_count(), 2);
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(45, 24));
        assert_eq!(manager.pane(third).unwrap().size, TermSize::new(45, 24));
        assert_eq!(manager.focused_pane(), Some(third));
        let leaves = layout::leaves(&manager.layout().tabs[0].layout);
        assert_eq!(leaves, [first, third]);
    }

    #[test]
    fn set_split_ratio_for_relayouts_by_first_leaf() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        let second = manager.split(first, SplitAxis::Horizontal).unwrap();
        assert!(manager.set_split_ratio_for(first, 0.25));
        for _ in 0..4 {
            manager.poll(budget(64));
        }
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(20, 24));
        assert_eq!(manager.pane(second).unwrap().size, TermSize::new(60, 24));
        // Ratios clamp to the layout limits.
        assert!(manager.set_split_ratio_for(first, 5.0));
        for _ in 0..4 {
            manager.poll(budget(64));
        }
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(72, 24));
        // An unknown leaf does not match.
        assert!(!manager.set_split_ratio_for(PaneId::new(999), 0.5));
    }

    #[test]
    fn manual_tab_title_wins_over_osc_and_cwd_and_clears() {
        let (mut manager, _log) = manager(usize::MAX);
        let tab = manager
            .open_tab_in(TermSize::new(80, 24), Some(Path::new("/tmp/proj")))
            .unwrap();
        let pane = manager.focused_pane().unwrap();
        let display = |manager: &SessionManager| {
            let tab = &manager.layout().tabs[0];
            let pane = manager.pane(tab.focused_pane.unwrap()).unwrap();
            crate::tab_display_title(
                tab,
                Some(pane.terminal.title()),
                pane.terminal.cwd().map(|p| p.as_path()),
            )
        };

        // No manual title yet: the `Cacharrito` placeholder is shown
        // until the first command line is submitted.
        assert_eq!(display(&manager).as_deref(), Some("Cacharrito"));
        // OSC title beats cwd.
        manager.pane_mut(pane).unwrap().terminal.set_title("build");
        assert_eq!(display(&manager).as_deref(), Some("build"));

        // Manual (trimmed on set) beats both, and a later OSC title
        // does not overwrite it.
        assert!(manager.set_tab_title(tab, Some("  db  ".into())));
        assert_eq!(display(&manager).as_deref(), Some("db"));
        manager.pane_mut(pane).unwrap().terminal.set_title("later");
        assert_eq!(display(&manager).as_deref(), Some("db"));

        // Whitespace-only clears back to the automatic title.
        assert!(manager.set_tab_title(tab, Some("   ".into())));
        assert_eq!(display(&manager).as_deref(), Some("later"));
        assert!(manager.set_tab_title(tab, None));
        assert_eq!(display(&manager).as_deref(), Some("later"));
        assert!(!manager.set_tab_title(TabId::new(999), Some("x".into())));
    }

    #[test]
    fn manual_tab_title_survives_pane_focus_changes_in_a_split() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        let second = manager.split(first, SplitAxis::Horizontal).unwrap();
        let tab = manager.layout().focused_tab.unwrap();
        manager.pane_mut(first).unwrap().terminal.set_title("left");
        manager
            .pane_mut(second)
            .unwrap()
            .terminal
            .set_title("right");
        assert!(manager.set_tab_title(tab, Some("db".into())));

        for pane_id in [first, second] {
            assert!(manager.focus_pane(pane_id));
            let snapshot = manager.layout().tabs[0].clone();
            let pane = manager.pane(pane_id).unwrap();
            let shown = crate::tab_display_title(
                &snapshot,
                Some(pane.terminal.title()),
                pane.terminal.cwd().map(|p| p.as_path()),
            );
            assert_eq!(
                shown.as_deref(),
                Some("db"),
                "manual survives focus on {pane_id:?}"
            );
        }
    }

    #[test]
    fn close_returns_space_to_the_sibling() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let first = manager.focused_pane().unwrap();
        let second = manager.split(first, SplitAxis::Horizontal).unwrap();
        for _ in 0..4 {
            manager.poll(budget(64));
        }

        assert!(manager.close_pane(second));
        for _ in 0..4 {
            manager.poll(budget(64));
        }
        let handle = log.handles()[0].clone();
        assert_eq!(handle.resizes().last().unwrap().cols, 80);
        assert_eq!(manager.pane(first).unwrap().size, TermSize::new(80, 24));
    }

    #[test]
    fn closing_a_pane_reaps_off_the_ui_thread() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();

        assert!(manager.close_pane(pane));
        assert!(manager.flush_terminations(Duration::from_secs(2)));
        assert!(log.handles()[0].terminated());
    }

    #[test]
    fn terminate_all_uses_one_global_deadline() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();
        manager.split(pane, SplitAxis::Vertical).unwrap();

        let started = Instant::now();
        manager.terminate_all(Duration::from_secs(1));
        assert!(started.elapsed() < Duration::from_secs(2));
        let handles = log.handles();
        assert_eq!(handles.len(), 2);
        assert!(handles.iter().all(MockPtyHandle::terminated));
        assert_eq!(manager.pane_count(), 0);
    }

    #[test]
    fn wake_is_coalesced_and_consumed_once() {
        let (mut manager, _log) = manager(usize::MAX);
        assert!(!manager.has_wake());
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        manager.wake().wake();
        assert!(manager.has_wake());
        assert!(manager.take_wake());
        assert!(!manager.take_wake());
    }

    #[test]
    fn wait_sleeps_until_a_new_wake_arrives() {
        let wake = Wake::new();
        let seen = wake.stamp();
        let producer = wake.handle();
        let (started_tx, started_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let waiter = thread::spawn(move || {
            started_tx.send(()).expect("signal start");
            let stamp = wake.wait(seen);
            done_tx.send(stamp).expect("report the stamp");
        });
        started_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("waiter started");
        producer.wake();
        let stamp = done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("the wake reaches the waiter");
        assert!(stamp > seen);
        waiter.join().expect("waiter thread");
    }

    #[test]
    fn poll_if_needed_skips_an_idle_session() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        assert!(manager.poll_if_needed(budget(64)).is_some());
        assert!(manager.poll_if_needed(budget(64)).is_none());
    }

    #[test]
    fn leftover_bytes_wake_the_next_poll() {
        let (mut manager, log) = manager(1);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        log.handles()[0].push_output(&[b'x'; 16]);
        manager.take_wake();

        manager.poll(budget(4));

        assert!(manager.has_wake());
        assert!(manager.poll_if_needed(budget(64)).is_some());
    }

    #[test]
    fn poll_propagates_link_damage_from_a_pane() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();
        log.handles()[0].push_output(b"x");
        let mut emulator = TestEmulator::new(usize::MAX);
        emulator.damage = FrameDamage {
            links: true,
            ..FrameDamage::default()
        };
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        let damage = manager.poll(budget(64));

        assert!(damage.links);
    }

    #[test]
    fn input_is_encoded_for_the_focused_pane() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let writes = manager.handle(UiInput::Key(KeyInput {
            code: KeyCode::Char('c'),
            modifiers: Modifiers {
                ctrl: true,
                ..Modifiers::default()
            },
            kind: KeyKind::Press,
            text: None,
        }));
        assert_eq!(writes.len(), 1);
        for write in writes {
            manager.deliver(write).unwrap();
        }
        assert_eq!(log.handles()[0].written(), vec![0x03]);
    }

    #[test]
    fn terminal_modes_reach_the_encoder() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();
        let mut emulator = TestEmulator::new(usize::MAX);
        emulator.modes = TermModes {
            bracketed_paste: true,
            ..TermModes::default()
        };
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        let writes = manager.handle(UiInput::Paste(PasteInput {
            text: String::from("hi"),
        }));

        assert_eq!(
            writes,
            vec![PtyWrite::Input {
                pane,
                bytes: b"\x1b[200~hi\x1b[201~".to_vec(),
            }]
        );
    }

    #[test]
    fn resize_damage_is_returned_in_the_same_poll() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        manager.poll(budget(64));

        let pane = manager.focused_pane().unwrap();
        manager.handle(UiInput::Resize {
            pane,
            size: PtySize {
                rows: 40,
                cols: 120,
                ..PtySize::default()
            },
        });
        let damage = manager.poll(budget(64));

        assert!(damage.full, "the resize repaint must not wait for output");
    }

    #[test]
    fn engine_replies_go_to_the_pty_and_state_events_are_routed() {
        let (mut manager, log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();
        let mut emulator = TestEmulator::new(usize::MAX);
        emulator.events = vec![
            EngineEvent::PtyReply(b"\x1b[1;1R".to_vec()),
            // Command output proves a command ran, opening the title gate.
            EngineEvent::Term(TermEvent::PromptMark(PromptMark::CommandOutput)),
            EngineEvent::Term(TermEvent::Title("build".into())),
            EngineEvent::Term(TermEvent::WorkingDirectory("/tmp".into())),
            EngineEvent::Term(TermEvent::Bell),
        ];
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        manager.poll(budget(64));

        assert_eq!(log.handles()[0].written(), b"\x1b[1;1R");
        let terminal = &manager.pane(pane).unwrap().terminal;
        assert_eq!(terminal.title(), "build");
        assert_eq!(terminal.cwd(), Some(&PathBuf::from("/tmp")));
        assert_eq!(
            manager.take_events(),
            vec![
                (pane, TermEvent::PromptMark(PromptMark::CommandOutput)),
                (pane, TermEvent::Bell),
            ]
        );
    }

    #[test]
    fn startup_titles_are_ignored_until_the_first_line_is_submitted() {
        let (mut manager, _log) = manager(usize::MAX);
        manager
            .open_tab_in(TermSize::new(80, 24), Some(Path::new("/tmp/proj")))
            .unwrap();
        let pane = manager.focused_pane().unwrap();
        let feed_title = |manager: &mut SessionManager, title: &str| {
            let mut emulator = TestEmulator::new(usize::MAX);
            emulator.events = vec![EngineEvent::Term(TermEvent::Title(title.into()))];
            manager
                .pane_mut(pane)
                .unwrap()
                .terminal
                .attach_emulator(Box::new(emulator));
            manager.poll(budget(64));
        };

        // Startup noise (e.g. ble.sh's `[[`) must not replace the
        // placeholder before any command is written.
        feed_title(&mut manager, "[[");
        assert_eq!(manager.pane(pane).unwrap().terminal.title(), "Cacharrito");

        // Typing without submitting a line does not open the gate.
        manager
            .deliver(PtyWrite::Input {
                pane,
                bytes: b"ec".to_vec(),
            })
            .unwrap();
        feed_title(&mut manager, "[[");
        assert_eq!(manager.pane(pane).unwrap().terminal.title(), "Cacharrito");

        // Submitting the line drops the placeholder (cwd fallback shows
        // through an empty title) and later OSC titles are accepted.
        manager
            .deliver(PtyWrite::Input {
                pane,
                bytes: b"echo hi\r".to_vec(),
            })
            .unwrap();
        assert_eq!(manager.pane(pane).unwrap().terminal.title(), "");
        feed_title(&mut manager, "build");
        assert_eq!(manager.pane(pane).unwrap().terminal.title(), "build");
    }

    #[test]
    fn poll_if_needed_runs_a_due_timer_without_a_wake() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        manager.take_wake();
        let pane = manager.focused_pane().unwrap();
        let mut emulator = TestEmulator::new(usize::MAX);
        let due = Instant::now();
        emulator.deadline = Some(due);
        emulator.timer_damage = Some(FrameDamage::whole());
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        assert!(!manager.has_wake());
        assert_eq!(manager.next_deadline(), Some(due));
        assert!(manager.poll_if_needed(budget(64)).is_some());
        assert_eq!(manager.next_deadline(), None);
    }

    #[test]
    fn timer_damage_is_returned_without_new_bytes() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        manager.poll(budget(64));
        let pane = manager.focused_pane().unwrap();
        let mut emulator = TestEmulator::new(usize::MAX);
        emulator.timer_damage = Some(FrameDamage::whole());
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        assert!(manager.poll(budget(64)).full);
    }

    #[test]
    fn pending_events_are_bounded() {
        let (mut manager, _log) = manager(usize::MAX);
        manager.open_tab(TermSize::new(80, 24)).unwrap();
        let pane = manager.focused_pane().unwrap();
        let mut emulator = TestEmulator::new(usize::MAX);
        emulator.events = (0..MAX_PENDING_EVENTS + 10)
            .map(|_| EngineEvent::Term(TermEvent::Bell))
            .collect();
        manager
            .pane_mut(pane)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(emulator));

        manager.poll(budget(64));

        let events = manager.take_events();
        assert_eq!(events.len(), MAX_PENDING_EVENTS);
        assert!(
            events
                .iter()
                .all(|(id, event)| *id == pane && *event == TermEvent::Bell)
        );
    }

    #[test]
    fn tabs_open_focus_cycle_and_close_active_or_inactive() {
        let (mut manager, _log) = manager(usize::MAX);
        let size = TermSize::new(80, 24);
        let first = manager.open_tab(size).unwrap();
        let p1 = manager.focused_pane().unwrap();
        let second = manager.open_tab(size).unwrap();
        let p2 = manager.focused_pane().unwrap();
        let third = manager.open_tab(size).unwrap();
        let p3 = manager.focused_pane().unwrap();
        assert_eq!(manager.layout().tabs.len(), 3);
        assert_eq!(manager.tab_of(p1), Some(first));
        assert_eq!(manager.tab_of(p2), Some(second));
        assert_eq!(manager.tab_of(p3), Some(third));

        assert!(manager.focus_tab(second));
        assert_eq!(manager.focused_pane(), Some(p2));
        // Closing the active middle tab moves focus to a surviving tab.
        assert!(manager.close_tab(second));
        assert_eq!(manager.tab_count(), 2);
        assert_eq!(manager.focused_pane(), Some(p3));
        // Closing an inactive tab leaves the active pane untouched.
        assert!(manager.close_tab(first));
        assert_eq!(manager.tab_count(), 1);
        assert_eq!(manager.focused_pane(), Some(p3));
        assert!(manager.close_tab(third));
        assert_eq!(manager.tab_count(), 0);
        assert_eq!(manager.focused_pane(), None);
        assert_eq!(manager.pane_count(), 0);
    }

    #[test]
    fn open_tab_in_passes_and_records_cwd_per_tab() {
        let (mut manager, log) = manager(usize::MAX);
        let size = TermSize::new(80, 24);
        let temp = std::env::temp_dir();
        let current = std::env::current_dir().expect("current dir");
        manager.open_tab_in(size, Some(&temp)).unwrap();
        let p1 = manager.focused_pane().unwrap();
        manager.open_tab_in(size, Some(&current)).unwrap();
        let p2 = manager.focused_pane().unwrap();
        assert_ne!(p1, p2);
        assert_eq!(manager.pane(p1).unwrap().terminal.cwd(), Some(&temp));
        assert_eq!(manager.pane(p2).unwrap().terminal.cwd(), Some(&current));
        assert_eq!(
            log.cwds(),
            vec![Some(temp), Some(current)],
            "each tab receives its own spawn cwd"
        );
    }

    #[test]
    fn closing_many_tabs_reaps_every_pty() {
        let (mut manager, log) = manager(usize::MAX);
        let size = TermSize::new(40, 12);
        for _ in 0..100 {
            let tab = manager.open_tab(size).unwrap();
            assert!(manager.close_tab(tab));
        }
        assert_eq!(manager.tab_count(), 0);
        assert_eq!(manager.pane_count(), 0);
        assert!(manager.flush_terminations(Duration::from_secs(5)));
        let handles = log.handles();
        assert_eq!(handles.len(), 100);
        assert!(handles.iter().all(MockPtyHandle::terminated));
    }

    #[test]
    fn focused_poll_does_not_return_background_tab_damage() {
        let (mut manager, log) = manager(usize::MAX);
        let size = TermSize::new(80, 24);
        manager.open_tab(size).unwrap();
        let background = manager.focused_pane().unwrap();
        manager.open_tab(size).unwrap();
        let focused = manager.focused_pane().unwrap();
        log.handles()[0].push_output(b"background");
        let mut bg_emulator = TestEmulator::new(usize::MAX);
        bg_emulator.damage = FrameDamage::whole();
        manager
            .pane_mut(background)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(bg_emulator));
        assert!(
            manager.poll_focused(budget(64), focused).is_empty(),
            "background damage must not reach the active view"
        );

        log.handles()[1].push_output(b"focused");
        let mut fg_emulator = TestEmulator::new(usize::MAX);
        fg_emulator.damage = FrameDamage::whole();
        manager
            .pane_mut(focused)
            .unwrap()
            .terminal
            .attach_emulator(Box::new(fg_emulator));
        assert!(manager.poll_focused(budget(64), focused).full);
    }

    #[test]
    fn foreground_cwd_fallback_updates_a_pane_when_valid() {
        let (pty, handle) = MockPty::with_output(b"");
        let temp = std::env::temp_dir();
        handle.set_foreground_cwd(Some(temp.clone()));
        let mut terminal = TerminalSession::new(Box::new(pty));
        terminal.attach_emulator(Box::new(TestEmulator::new(usize::MAX)));
        terminal.poll(budget(64));
        assert_eq!(terminal.cwd(), Some(&temp));

        handle.set_foreground_cwd(Some(temp.join("definitely-missing-cacharrito")));
        terminal.poll(budget(64));
        assert_eq!(
            terminal.cwd(),
            Some(&temp),
            "invalid fallback must be ignored"
        );
    }
}
