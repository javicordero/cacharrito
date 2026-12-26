//! Pseudo terminals for Cacharrito (M4).
//!
//! One [`Pty`] is one child process on a pseudo terminal: a blocking reader thread, a
//! writer thread and a bounded byte buffer between them and the session manager. There
//! is no async runtime here, and the child never outlives the terminal that owns it
//! (Job Object with kill-on-close on Windows, SIGHUP then SIGKILL to the process groups
//! on Unix).
//!
//! Teardown order (docs/research/13-windows-conpty.md §1.5):
//! 1. close the input side (drop the writer queue) but do not join the writer yet: it can
//!    be blocked writing to a child that stopped reading;
//! 2. ask the child to exit (SIGHUP to its process group), wait up to the grace period;
//! 3. if it is still alive, kill the whole tree (SIGKILL to the process groups on Unix,
//!    `TerminateJobObject` on Windows) and reap the child;
//! 4. join the writer with a bounded wait;
//! 5. abandon the output buffer, release the master (this is where `ClosePseudoConsole`
//!    runs on Windows) while the reader is still reading, then join the reader with a
//!    bounded wait. The master is never dropped from the reader thread.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty};

use crate::{ExitStatus, PtyError, PtySession, PtySize};

// The mock PTY is a test double: only tests enable it, so product builds never carry it.
#[cfg(any(test, feature = "test-support"))]
pub mod mock;
pub mod shell;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

#[cfg(any(test, feature = "test-support"))]
pub use mock::{MockPty, MockPtyHandle};
pub use shell::ShellSpec;

/// Bytes read from the PTY per blocking read.
const READ_CHUNK: usize = 64 * 1024;
/// How long teardown waits for the reader or writer thread after the child is gone.
const THREAD_JOIN_TIMEOUT: Duration = Duration::from_secs(3);
/// Poll interval while waiting for a child or a thread.
const EXIT_POLL: Duration = Duration::from_millis(5);
/// How often the exit watcher checks the child when nothing else happens.
const EXIT_WATCH_INTERVAL: Duration = Duration::from_millis(20);
/// Grace used when a `Pty` is dropped without an explicit `terminate`.
const DROP_GRACE: Duration = Duration::from_millis(500);

/// Callback a PTY thread runs when the session loop has work.
///
/// This is the whole coupling between `pty` and the session layer: a plain
/// thread-safe closure. `SessionManager` plugs in a `WakeHandle`, so the PTY never
/// depends on `session` (or any UI type). Clones share the same callback.
#[derive(Clone)]
pub struct WakeNotify(Arc<dyn Fn() + Send + Sync>);

impl WakeNotify {
    pub fn new(notify: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(notify))
    }

    /// Run the callback; the receiver coalesces repeated calls.
    pub fn notify(&self) {
        (self.0)();
    }
}

impl fmt::Debug for WakeNotify {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("WakeNotify")
    }
}

/// Everything needed to spawn one PTY-backed child.
#[derive(Clone, Debug)]
pub struct PtyOptions {
    pub size: PtySize,
    pub shell: ShellSpec,
    /// Hard cap for buffered output; the reader blocks (backpressure) when it is full.
    pub buffer_bytes: usize,
    /// Notified when output arrives, when the stream ends and when the child exits.
    /// `None` disables notifications (tests and one-shot PTYs).
    pub wake: Option<WakeNotify>,
}

impl PtyOptions {
    pub fn new(size: PtySize, shell: ShellSpec) -> Self {
        Self {
            size,
            shell,
            buffer_bytes: 8 * 1024 * 1024,
            wake: None,
        }
    }

    /// Attach the session's wake callback.
    pub fn with_wake(mut self, wake: WakeNotify) -> Self {
        self.wake = Some(wake);
        self
    }
}

/// Spawn a child on a new pseudo terminal (ConPTY on Windows, openpty on Unix).
pub fn spawn(options: PtyOptions) -> Result<Pty, PtyError> {
    let system = portable_pty::native_pty_system();
    let pair = system
        .openpty(to_portable_size(options.size))
        .map_err(anyhow_to_io)?;

    let mut command = CommandBuilder::new(&options.shell.program);
    command.args(&options.shell.args);
    if let Some(cwd) = &options.shell.cwd {
        command.cwd(cwd);
    }
    for (key, value) in &options.shell.env {
        command.env(key, value);
    }

    let mut child = pair.slave.spawn_command(command).map_err(anyhow_to_io)?;
    // The slave side must not keep the pseudoconsole alive (on Windows it shares the
    // handle that `ClosePseudoConsole` lives behind).
    drop(pair.slave);

    let master = pair.master;
    let reader = match master.try_clone_reader() {
        Ok(reader) => reader,
        Err(error) => {
            kill_and_reap(&mut child);
            return Err(anyhow_to_io(error));
        }
    };
    let writer = match master.take_writer() {
        Ok(writer) => writer,
        Err(error) => {
            kill_and_reap(&mut child);
            return Err(anyhow_to_io(error));
        }
    };

    #[cfg(windows)]
    let job = windows::JobHandle::create().and_then(|job| {
        let process = child.as_raw_handle()?;
        // SAFETY: `process` is the live process handle owned by `child` and `job` owns
        // the Job Object handle for the duration of the call.
        if unsafe { job.assign(process) } {
            Some(job)
        } else {
            log::warn!("could not assign the child to a Job Object; process-tree kill disabled");
            None
        }
    });

    let output = Arc::new(OutputBuffer::new(options.buffer_bytes.max(1)));

    let (writer_tx, writer_rx) = mpsc::channel::<Vec<u8>>();
    let writer_thread = match thread::Builder::new()
        .name(String::from("cacharrito-pty-writer"))
        .spawn(move || writer_loop(writer, writer_rx))
    {
        Ok(handle) => handle,
        Err(error) => {
            kill_and_reap(&mut child);
            return Err(PtyError::Io(error));
        }
    };

    let wake = options.wake;

    let reader_output = output.clone();
    let reader_wake = wake.clone();
    let reader_thread = match thread::Builder::new()
        .name(String::from("cacharrito-pty-reader"))
        .spawn(move || reader_loop(reader, &reader_output, reader_wake))
    {
        Ok(handle) => handle,
        Err(error) => {
            // No `Pty` will be returned, so tear down what was already started instead of
            // leaking the child and the writer thread.
            drop(writer_tx);
            kill_and_reap(&mut child);
            join_bounded(writer_thread, THREAD_JOIN_TIMEOUT, "writer");
            return Err(PtyError::Io(error));
        }
    };

    // Watch the child in its own thread: on Windows the ConPTY output pipe can stay
    // open after the client exits, so EOF alone is not a reliable exit signal.
    let child = Arc::new(Mutex::new(child));
    let exit: Arc<Mutex<Option<ExitStatus>>> = Arc::new(Mutex::new(None));
    let watch_stop = Arc::new((Mutex::new(false), Condvar::new()));
    let watcher = {
        let child = Arc::clone(&child);
        let exit = Arc::clone(&exit);
        let stop = Arc::clone(&watch_stop);
        match thread::Builder::new()
            .name(String::from("cacharrito-pty-exit"))
            .spawn(move || exit_watch_loop(child, exit, stop, wake))
        {
            Ok(handle) => Some(handle),
            Err(error) => {
                log::warn!("could not start the PTY exit watcher: {error}");
                None
            }
        }
    };

    Ok(Pty {
        reader: Some(reader_thread),
        writer: Some(writer_thread),
        writer_tx: Some(writer_tx),
        child,
        exit,
        watch_stop,
        watcher,
        #[cfg(windows)]
        job,
        master: Some(master),
        output,
        size: options.size,
        closed: false,
    })
}

/// One PTY-backed child process with its reader, writer and exit-watcher threads.
pub struct Pty {
    reader: Option<JoinHandle<()>>,
    writer: Option<JoinHandle<()>>,
    writer_tx: Option<Sender<Vec<u8>>>,
    /// Shared with the exit watcher, which may reap the status before the session asks.
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    /// Exit status filled by the watcher, `try_exit` or teardown.
    exit: Arc<Mutex<Option<ExitStatus>>>,
    /// Stops the exit watcher during teardown.
    watch_stop: Arc<(Mutex<bool>, Condvar)>,
    watcher: Option<JoinHandle<()>>,
    #[cfg(windows)]
    job: Option<windows::JobHandle>,
    /// Kept only to resize and to release the pseudoconsole at teardown; never from the reader.
    master: Option<Box<dyn MasterPty + Send>>,
    output: Arc<OutputBuffer>,
    size: PtySize,
    closed: bool,
}

impl Pty {
    /// Current PTY size.
    pub fn size(&self) -> PtySize {
        self.size
    }

    /// True when the child is assigned to a kill-on-close Job Object (Windows only).
    pub fn has_job_object(&self) -> bool {
        #[cfg(windows)]
        {
            self.job.is_some()
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    fn terminate_inner(&mut self, grace: Duration) {
        if self.closed {
            return;
        }
        self.closed = true;

        // 1. Input first: dropping the sender ends the writer loop and closes the input
        //    pipe. The writer is not joined yet because it may be blocked writing to a
        //    child that stopped reading.
        self.writer_tx = None;

        // 2. Ask the child to leave and give it the grace period. Windows has no
        //    graceful request (the Job Object is the only lever), so waiting the
        //    whole grace there would only delay the kill.
        if self.exit_status().is_none()
            && self.request_exit()
            && let Some(status) = self.wait_for_exit(grace)
        {
            self.set_exit(status);
        }

        // 3. Still alive: kill the whole process tree, then reap the child.
        if self.exit_status().is_none() {
            self.kill_tree();
            let status = self.lock_child().wait();
            match status {
                Ok(status) => self.set_exit(from_pty_status(status)),
                Err(error) => log::warn!("could not reap the PTY child: {error}"),
            }
        }
        if self.exit_status().is_none() {
            self.set_exit(ExitStatus {
                code: None,
                success: false,
            });
        }

        // The child is gone: the watcher has nothing left to observe.
        self.stop_watcher();

        // 4. The child is gone, so a blocked writer can no longer wait on it forever.
        if let Some(handle) = self.writer.take() {
            join_bounded(handle, THREAD_JOIN_TIMEOUT, "writer");
        }

        // 5. Abandon buffered output so a blocked reader can stop, then release the master
        //    (`ClosePseudoConsole` on Windows) while the reader is still alive.
        self.output.close();
        self.master = None;

        // 6. Join the reader; it sees EOF once the pseudoconsole is gone.
        if let Some(handle) = self.reader.take() {
            join_bounded(handle, THREAD_JOIN_TIMEOUT, "reader");
        }

        // 7. Dropping the Job Object kills any descendant that ignored the close event.
        #[cfg(windows)]
        {
            self.job = None;
        }
    }

    fn wait_for_exit(&self, grace: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + grace;
        loop {
            if let Some(status) = self.exit_status() {
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(EXIT_POLL);
        }
    }

    fn lock_child(&self) -> std::sync::MutexGuard<'_, Box<dyn Child + Send + Sync>> {
        self.child
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn exit_status(&self) -> Option<ExitStatus> {
        *self
            .exit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn set_exit(&self, status: ExitStatus) {
        let mut slot = self
            .exit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if slot.is_none() {
            *slot = Some(status);
        }
    }

    /// Stop and join the exit watcher; it polls at most `EXIT_WATCH_INTERVAL`.
    fn stop_watcher(&mut self) {
        let Some(watcher) = self.watcher.take() else {
            return;
        };
        let (lock, condvar) = &*self.watch_stop;
        *lock.lock().unwrap_or_else(|poison| poison.into_inner()) = true;
        condvar.notify_all();
        join_bounded(watcher, THREAD_JOIN_TIMEOUT, "exit watcher");
    }

    /// Ask the child to exit; false when the platform has no graceful request.
    fn request_exit(&self) -> bool {
        #[cfg(unix)]
        {
            self.signal_tree(unix::SIGHUP)
        }
        #[cfg(windows)]
        {
            false
        }
    }

    fn kill_tree(&mut self) {
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.terminate();
        }
        #[cfg(unix)]
        self.signal_tree(unix::SIGKILL);
        // Fallback when the group kill failed or there is no Job Object.
        let _ = self.lock_child().kill();
    }

    /// Signal the child's process group and the PTY foreground group, if different.
    /// Returns true when at least one process group was signalled.
    #[cfg(unix)]
    fn signal_tree(&self, signal: i32) -> bool {
        let mut targets = Vec::with_capacity(2);
        if let Some(pid) = self.lock_child().process_id() {
            targets.push(pid);
        }
        if let Some(leader) = self
            .master
            .as_ref()
            .and_then(|master| master.process_group_leader())
            .and_then(|leader| u32::try_from(leader).ok())
            && !targets.contains(&leader)
        {
            targets.push(leader);
        }
        let signalled = !targets.is_empty();
        for pid in targets {
            unix::signal_group(pid, signal);
        }
        signalled
    }
}

impl PtySession for Pty {
    fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        if self.closed {
            return Err(PtyError::Closed);
        }
        let sender = self.writer_tx.as_ref().ok_or(PtyError::Closed)?;
        sender.send(bytes.to_vec()).map_err(|_| PtyError::Closed)
    }

    fn resize(&mut self, size: PtySize) -> Result<(), PtyError> {
        if self.closed {
            return Err(PtyError::Closed);
        }
        let master = self.master.as_ref().ok_or(PtyError::Closed)?;
        master
            .resize(to_portable_size(size))
            .map_err(|error| PtyError::Io(io::Error::other(format!("{error:#}"))))?;
        self.size = size;
        Ok(())
    }

    fn drain_output(&mut self, max: usize) -> Vec<u8> {
        self.output.drain(max)
    }

    fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError> {
        // A live exit watcher reaps the child and fills the slot on its own (then wakes
        // the session), so reading the slot is enough: the child mutex and the
        // `try_wait` syscall are only paid when there is no watcher to rely on.
        let watched = self
            .watcher
            .as_ref()
            .is_some_and(|watcher| !watcher.is_finished());
        if self.exit_status().is_none() && !self.closed && !watched {
            match self.lock_child().try_wait() {
                Ok(Some(status)) => self.set_exit(from_pty_status(status)),
                Ok(None) => {}
                Err(error) => return Err(PtyError::Io(error)),
            }
        }
        Ok(self.exit_status())
    }

    fn terminate(&mut self, grace: Duration) {
        self.terminate_inner(grace);
    }

    fn foreground_cwd(&self) -> Option<std::path::PathBuf> {
        #[cfg(target_os = "linux")]
        {
            let master = self.master.as_ref()?;
            let pid = master.process_group_leader()?;
            if pid <= 0 {
                return None;
            }
            let cwd = std::fs::read_link(format!("/proc/{pid}/cwd")).ok()?;
            cwd.is_dir().then_some(cwd)
        }
        #[cfg(not(target_os = "linux"))]
        {
            None
        }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.terminate_inner(DROP_GRACE);
    }
}

fn writer_loop(mut writer: Box<dyn Write + Send>, rx: mpsc::Receiver<Vec<u8>>) {
    while let Ok(bytes) = rx.recv() {
        if writer.write_all(&bytes).is_err() {
            break;
        }
    }
    let _ = writer.flush();
}

fn reader_loop(mut reader: Box<dyn Read + Send>, output: &OutputBuffer, wake: Option<WakeNotify>) {
    let mut chunk = [0u8; READ_CHUNK];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                // Wake before pushing: if the buffer is full, the push blocks until the
                // session drains it, and the session only drains when woken.
                if let Some(wake) = &wake {
                    wake.notify();
                }
                output.push(&chunk[..read]);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    // EOF/EIO is also the exit signal on Unix; the session reaps the status on poll.
    output.close();
    if let Some(wake) = &wake {
        wake.notify();
    }
}

/// Waits for the child in a background thread and wakes the session exactly once.
///
/// `Pty::terminate` stops it through `stop` before joining. The status is stored in
/// the shared slot because `try_wait` consumes it (Unix reaps the child).
fn exit_watch_loop(
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    exit: Arc<Mutex<Option<ExitStatus>>>,
    stop: Arc<(Mutex<bool>, Condvar)>,
    wake: Option<WakeNotify>,
) {
    loop {
        let status = {
            let mut child = child.lock().unwrap_or_else(|poison| poison.into_inner());
            match child.try_wait() {
                Ok(status) => status,
                // Already reaped elsewhere (or an unrecoverable error): stop watching.
                Err(_) => return,
            }
        };
        if let Some(status) = status {
            let mut slot = exit.lock().unwrap_or_else(|poison| poison.into_inner());
            if slot.is_none() {
                *slot = Some(from_pty_status(status));
            }
            drop(slot);
            if let Some(wake) = &wake {
                wake.notify();
            }
            return;
        }
        let (lock, condvar) = &*stop;
        let stopped = lock.lock().unwrap_or_else(|poison| poison.into_inner());
        if *stopped {
            return;
        }
        let _ = condvar.wait_timeout(stopped, EXIT_WATCH_INTERVAL);
    }
}

/// Join `handle` if it finishes within `timeout`; otherwise detach it with a warning.
fn join_bounded(handle: JoinHandle<()>, timeout: Duration, name: &str) {
    let deadline = Instant::now() + timeout;
    while !handle.is_finished() && Instant::now() < deadline {
        thread::sleep(EXIT_POLL);
    }
    if handle.is_finished() {
        let _ = handle.join();
    } else {
        log::warn!("PTY {name} thread did not stop within {timeout:?}; detaching");
    }
}

/// Best-effort kill and reap for a child whose spawn never completed.
fn kill_and_reap(child: &mut Box<dyn Child + Send + Sync>) {
    let _ = child.kill();
    let _ = child.wait();
}

fn to_portable_size(size: PtySize) -> portable_pty::PtySize {
    portable_pty::PtySize {
        rows: size.rows,
        cols: size.cols,
        pixel_width: size.pixel_width,
        pixel_height: size.pixel_height,
    }
}

fn anyhow_to_io(error: impl std::fmt::Display) -> PtyError {
    PtyError::Io(io::Error::other(error.to_string()))
}

fn from_pty_status(status: portable_pty::ExitStatus) -> ExitStatus {
    ExitStatus {
        // A process killed by a signal has no exit code.
        code: match status.signal() {
            Some(_) => None,
            None => Some(status.exit_code() as i32),
        },
        success: status.success(),
    }
}

// ---------------------------------------------------------------------------
// Bounded output buffer
// ---------------------------------------------------------------------------

struct OutputState {
    bytes: VecDeque<u8>,
    capacity: usize,
    closed: bool,
}

/// Bounded byte buffer shared by the reader thread and the session manager.
///
/// The reader blocks while the buffer is full, which gives the child natural
/// backpressure instead of dropping output (ARCHITECTURE §5, D6).
struct OutputBuffer {
    state: Mutex<OutputState>,
    not_empty: Condvar,
    not_full: Condvar,
}

impl OutputBuffer {
    fn new(capacity: usize) -> Self {
        Self {
            state: Mutex::new(OutputState {
                bytes: VecDeque::new(),
                capacity,
                closed: false,
            }),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    fn push(&self, bytes: &[u8]) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut offset = 0;
        while offset < bytes.len() {
            while state.bytes.len() >= state.capacity && !state.closed {
                state = self
                    .not_full
                    .wait(state)
                    .unwrap_or_else(|poison| poison.into_inner());
            }
            if state.closed {
                return;
            }
            let space = state.capacity - state.bytes.len();
            let take = space.min(bytes.len() - offset);
            state.bytes.extend(&bytes[offset..offset + take]);
            offset += take;
            self.not_empty.notify_all();
        }
    }

    fn drain(&self, max: usize) -> Vec<u8> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let count = max.min(state.bytes.len());
        // Copy the two contiguous slices directly: collecting the deque's drain
        // iterator copies byte by byte, several times slower than a memcpy.
        let mut drained = Vec::with_capacity(count);
        let (front, back) = state.bytes.as_slices();
        let from_front = front.len().min(count);
        drained.extend_from_slice(&front[..from_front]);
        if from_front < count {
            drained.extend_from_slice(&back[..count - from_front]);
        }
        state.bytes.drain(..count);
        if count > 0 {
            self.not_full.notify_all();
        }
        drained
    }

    fn close(&self) {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        state.closed = true;
        self.not_empty.notify_all();
        self.not_full.notify_all();
    }
}
