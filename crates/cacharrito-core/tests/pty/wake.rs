//! Wake plumbing: PTY producers notify the session and `poll_if_needed` drains once.
//!
//! The mock test proves the session side (the spawner receives the manager's wake
//! handle, and a woken poll drains the pane); the real-PTY tests prove the producer
//! side (the reader and the exit watcher call it) on ConPTY and openpty.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use cacharrito_core::pty::{MockPty, MockPtyHandle};
use cacharrito_core::session::{PaneSpawner, SessionManager, TerminalSession, WakeHandle};
use cacharrito_core::{
    CoreConfig, Emulator, FrameDamage, ParseBudget, ParseOutcome, PtyError, ScreenView, TermModes,
    TermSize,
};

/// Consumes every byte offered and reports no damage.
struct SinkEmulator;

impl Emulator for SinkEmulator {
    fn advance(&mut self, bytes: &[u8], _budget: ParseBudget) -> ParseOutcome {
        ParseOutcome {
            consumed: bytes.len(),
            budget_exhausted: false,
        }
    }

    fn resize(&mut self, _size: TermSize) {}

    fn take_damage(&mut self) -> FrameDamage {
        FrameDamage::default()
    }

    fn view(&self) -> ScreenView<'_> {
        ScreenView::empty()
    }

    fn modes(&self) -> TermModes {
        TermModes::default()
    }
}

/// Spawner that keeps the wake handle and the mock PTY so the test can drive them.
#[derive(Clone, Default)]
struct CaptureSpawner {
    wake: Arc<Mutex<Option<WakeHandle>>>,
    pty: Arc<Mutex<Option<MockPtyHandle>>>,
}

impl PaneSpawner for CaptureSpawner {
    fn spawn(&mut self, _size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError> {
        *self.wake.lock().unwrap() = Some(wake);
        let (pty, handle) = MockPty::with_output(b"");
        *self.pty.lock().unwrap() = Some(handle);
        let mut terminal = TerminalSession::new(Box::new(pty));
        terminal.attach_emulator(Box::new(SinkEmulator));
        Ok(terminal)
    }
}

fn budget() -> ParseBudget {
    ParseBudget {
        max_bytes: 1024,
        max_time: Duration::from_secs(1),
    }
}

#[test]
fn pty_output_wakes_the_session_and_poll_if_needed_drains_it() {
    let spawner = CaptureSpawner::default();
    let wake = Arc::clone(&spawner.wake);
    let pty = Arc::clone(&spawner.pty);
    let mut manager = SessionManager::with_spawner(CoreConfig::default(), Box::new(spawner));
    manager.open_tab(TermSize::new(80, 24)).unwrap();
    // Opening a tab wakes once; clear it so the next wake can only come from the PTY.
    assert!(manager.take_wake());
    assert!(
        manager.poll_if_needed(budget()).is_none(),
        "an idle session must not poll"
    );

    let wake = wake
        .lock()
        .unwrap()
        .clone()
        .expect("spawn got the wake handle");
    let pty = pty.lock().unwrap().clone().expect("mock pty");

    pty.push_output(b"hello from the pty");
    // What the reader thread does after a successful read.
    wake.wake();

    assert!(manager.has_wake(), "PTY output sets the session wake");
    assert!(
        manager.poll_if_needed(budget()).is_some(),
        "a wake must trigger exactly one poll"
    );
    assert_eq!(pty.pending_output(), 0, "the poll drained the PTY");

    // Nothing is left: the loop does not poll on its own.
    assert!(manager.poll_if_needed(budget()).is_none());
}

#[cfg(any(unix, windows))]
mod real {
    use std::time::{Duration, Instant};

    use cacharrito_core::pty::{Pty, PtyOptions, ShellSpec, WakeNotify, spawn};
    use cacharrito_core::session::{
        PaneSpawner, PaneState, SessionManager, TerminalSession, Wake, WakeHandle,
    };
    use cacharrito_core::vt::VtEmulator;
    use cacharrito_core::{CoreConfig, ExitStatus, PtyError, PtySession, PtySize, TermSize};

    use super::budget;

    const TIMEOUT: Duration = Duration::from_secs(15);

    #[cfg(windows)]
    const EXIT_SCRIPT: &str = "exit /b 7";
    #[cfg(unix)]
    const EXIT_SCRIPT: &str = "exit 7";

    #[cfg(windows)]
    const SESSION_SCRIPT: &str = "echo cacharrito-wake-ok& exit /b 3";
    #[cfg(unix)]
    const SESSION_SCRIPT: &str = "echo cacharrito-wake-ok; exit 3";

    #[cfg(windows)]
    fn shell(script: &str) -> ShellSpec {
        ShellSpec::new("cmd.exe").args(["/d", "/c", script])
    }

    #[cfg(unix)]
    fn shell(script: &str) -> ShellSpec {
        ShellSpec::new("/bin/sh").args(["-c", script])
    }

    fn size() -> PtySize {
        PtySize {
            rows: 24,
            cols: 80,
            ..PtySize::default()
        }
    }

    fn contains(haystack: &[u8], needle: &str) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle.as_bytes())
    }

    fn wait_for_wake(wake: &Wake, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        while !wake.is_woken() {
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        true
    }

    #[test]
    fn reader_wakes_on_output() {
        let wake = Wake::new();
        let handle = wake.handle();
        let mut pty = spawn(
            PtyOptions::new(size(), shell("echo cacharrito-wake-ok"))
                .with_wake(WakeNotify::new(move || handle.wake())),
        )
        .expect("spawn");

        assert!(
            wait_for_wake(&wake, TIMEOUT),
            "PTY output must wake the session"
        );

        // Drain the output, answering ConPTY's cursor query as the VT engine would.
        let mut seen = Vec::new();
        let mut answered = false;
        let deadline = Instant::now() + TIMEOUT;
        while Instant::now() < deadline {
            seen.extend_from_slice(&pty.drain_output(64 * 1024));
            if !answered && seen.windows(4).any(|window| window == b"\x1b[6n") {
                let _ = pty.write_input(b"\x1b[1;1R");
                answered = true;
            }
            if contains(&seen, "cacharrito-wake-ok") {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            contains(&seen, "cacharrito-wake-ok"),
            "output: {:?}",
            String::from_utf8_lossy(&seen)
        );
    }

    /// On Unix the command prints nothing, so the only possible wake is the exit
    /// (reader EOF); on Windows the strict exit-wake proof is the session test below,
    /// because ConPTY can hold the child on a cursor query until it is answered.
    #[test]
    fn child_exit_wakes_the_session() {
        let wake = Wake::new();
        let handle = wake.handle();
        let pty = spawn(
            PtyOptions::new(size(), shell(EXIT_SCRIPT))
                .with_wake(WakeNotify::new(move || handle.wake())),
        )
        .expect("spawn");
        let mut pty = AnsweringPty {
            inner: pty,
            answered: false,
        };

        let deadline = Instant::now() + TIMEOUT;
        let status = loop {
            // ConPTY can hold the child on a cursor query; answer it as the VT engine would.
            let _ = pty.drain_output(64 * 1024);
            if let Some(status) = pty.try_exit().expect("try_exit") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "exit status never became available"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        // The reader's EOF (Unix) or the exit watcher (Windows) sets the wake; it may
        // land after the status is visible, so wait for it instead of racing it.
        assert!(
            wait_for_wake(&wake, TIMEOUT),
            "the child exit must wake the session"
        );
        assert_eq!(status.code, Some(7));
    }

    /// Real PTY inside a session: only wakes drive `poll_if_needed`, and the pane is
    /// drained and reaped to `Exited` without a blind poll.
    struct RealSpawner {
        config: CoreConfig,
        shell: ShellSpec,
    }

    impl PaneSpawner for RealSpawner {
        fn spawn(&mut self, size: TermSize, wake: WakeHandle) -> Result<TerminalSession, PtyError> {
            let pty = spawn(PtyOptions {
                size: size.into(),
                shell: self.shell.clone(),
                buffer_bytes: 1024 * 1024,
                wake: Some(WakeNotify::new(move || wake.wake())),
            })?;
            // The VT engine answers ConPTY's cursor query now, so no
            // test-side answering wrapper is needed here.
            let mut terminal = TerminalSession::new(Box::new(pty));
            terminal.attach_emulator(Box::new(VtEmulator::from_config(size, &self.config)));
            Ok(terminal)
        }
    }

    /// A real PTY that answers ConPTY's cursor query the way the VT engine will.
    struct AnsweringPty {
        inner: Pty,
        answered: bool,
    }

    impl PtySession for AnsweringPty {
        fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
            self.inner.write_input(bytes)
        }

        fn resize(&mut self, size: PtySize) -> Result<(), PtyError> {
            self.inner.resize(size)
        }

        fn drain_output(&mut self, max: usize) -> Vec<u8> {
            let bytes = self.inner.drain_output(max);
            if !self.answered && bytes.windows(4).any(|window| window == b"\x1b[6n") {
                self.answered = true;
                let _ = self.inner.write_input(b"\x1b[1;1R");
            }
            bytes
        }

        fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError> {
            self.inner.try_exit()
        }

        fn terminate(&mut self, grace: Duration) {
            self.inner.terminate(grace);
        }
    }

    #[test]
    fn real_pty_output_wakes_the_manager_until_exit() {
        let config = CoreConfig::default();
        let mut manager = SessionManager::with_spawner(
            config.clone(),
            Box::new(RealSpawner {
                config,
                shell: shell(SESSION_SCRIPT),
            }),
        );
        manager.open_tab(TermSize::new(80, 24)).expect("open tab");
        let pane = manager.focused_pane().expect("pane");
        // Do not consume the wake with `take_wake`: the open-tab wake and any early
        // PTY wake (output, exit) coalesce into the same flag, so taking it without
        // polling could discard the only notification. The loop below drains it.
        assert!(manager.has_wake(), "opening a tab wakes once");

        let deadline = Instant::now() + TIMEOUT;
        let mut polls = 0;
        loop {
            if manager.has_wake() {
                manager.poll_if_needed(budget());
                polls += 1;
            }
            if let PaneState::Exited(status) = manager.pane(pane).unwrap().terminal.state() {
                assert_eq!(status.code, Some(3));
                break;
            }
            assert!(
                Instant::now() < deadline,
                "the session was never woken to completion"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(polls > 0, "the pane only advanced on wakes");

        // Drain the last wake(s): once idle, the loop does not poll on its own.
        while manager.poll_if_needed(budget()).is_some() {}
        assert!(manager.poll_if_needed(budget()).is_none());
    }
}
