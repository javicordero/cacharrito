//! M4 PTY integration tests.
//!
//! `mock` runs on every host; `unix` and `windows` spawn real pseudo terminals and are
//! compiled only on their platform.

mod mock;
#[cfg(unix)]
mod unix;
mod wake;
#[cfg(windows)]
mod windows;

#[cfg(any(unix, windows))]
use std::time::{Duration, Instant};

#[cfg(any(unix, windows))]
use cacharrito_core::{ExitStatus, PtySession};

/// Drain a PTY until `predicate` matches or `timeout` elapses; returns everything read.
#[cfg(any(unix, windows))]
fn wait_for_output(
    pty: &mut impl PtySession,
    timeout: Duration,
    predicate: impl Fn(&[u8]) -> bool,
) -> Vec<u8> {
    let deadline = Instant::now() + timeout;
    let mut seen = Vec::new();
    let mut answered_cursor_query = false;
    loop {
        seen.extend_from_slice(&pty.drain_output(64 * 1024));
        // ConPTY asks for the cursor position (DSR 6) and waits for the answer before it
        // forwards output; a real terminal answers through the VT engine.
        const DSR_CURSOR_QUERY: &[u8] = b"\x1b[6n";
        if !answered_cursor_query
            && seen
                .windows(DSR_CURSOR_QUERY.len())
                .any(|window| window == DSR_CURSOR_QUERY)
        {
            let _ = pty.write_input(b"\x1b[1;1R");
            answered_cursor_query = true;
        }
        if predicate(&seen) || Instant::now() >= deadline {
            return seen;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Poll `try_exit` until the child exits or `timeout` elapses.
#[cfg(any(unix, windows))]
fn wait_for_exit(pty: &mut impl PtySession, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = pty.try_exit().expect("try_exit failed") {
            return Some(status);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
