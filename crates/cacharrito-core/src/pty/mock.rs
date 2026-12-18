//! Deterministic in-memory PTY for CI and unit tests.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{ExitStatus, PtyError, PtySession, PtySize};

#[derive(Debug, Default)]
struct MockState {
    written: Vec<u8>,
    resizes: Vec<PtySize>,
    output: VecDeque<u8>,
    exit: Option<ExitStatus>,
    terminated: bool,
    foreground_cwd: Option<PathBuf>,
}

/// Shared view of a [`MockPty`], usable after the PTY was moved into a session manager.
#[derive(Clone, Debug, Default)]
pub struct MockPtyHandle(Arc<Mutex<MockState>>);

impl MockPtyHandle {
    fn state(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.0.lock().unwrap_or_else(|poison| poison.into_inner())
    }

    /// Bytes written to the PTY so far.
    pub fn written(&self) -> Vec<u8> {
        self.state().written.clone()
    }

    /// Sizes requested through [`PtySession::resize`], in order.
    pub fn resizes(&self) -> Vec<PtySize> {
        self.state().resizes.clone()
    }

    /// Queue bytes that the next `drain_output` calls will return.
    pub fn push_output(&self, bytes: &[u8]) {
        self.state().output.extend(bytes);
    }

    /// Bytes still queued in the mock's output buffer.
    pub fn pending_output(&self) -> usize {
        self.state().output.len()
    }

    /// Make `try_exit` report a status (or go back to running with `None`).
    pub fn set_exit(&self, status: Option<ExitStatus>) {
        self.state().exit = status;
    }

    /// True once [`PtySession::terminate`] was called.
    pub fn terminated(&self) -> bool {
        self.state().terminated
    }

    /// Script what [`PtySession::foreground_cwd`] reports (the Linux `/proc` fallback).
    pub fn set_foreground_cwd(&self, cwd: Option<PathBuf>) {
        self.state().foreground_cwd = cwd;
    }
}

/// A PTY that never spawns a process: scripted output, captured input.
#[derive(Debug, Default)]
pub struct MockPty {
    handle: MockPtyHandle,
}

impl MockPty {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a mock preloaded with output and a handle to inspect it.
    pub fn with_output(output: &[u8]) -> (Self, MockPtyHandle) {
        let pty = Self::default();
        let handle = pty.handle();
        handle.push_output(output);
        (pty, handle)
    }

    /// Handle shared with this mock; clones stay valid after the mock moves.
    pub fn handle(&self) -> MockPtyHandle {
        self.handle.clone()
    }
}

impl PtySession for MockPty {
    fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError> {
        let mut state = self.handle.state();
        if state.terminated {
            return Err(PtyError::Closed);
        }
        state.written.extend_from_slice(bytes);
        Ok(())
    }

    fn resize(&mut self, size: PtySize) -> Result<(), PtyError> {
        let mut state = self.handle.state();
        if state.terminated {
            return Err(PtyError::Closed);
        }
        state.resizes.push(size);
        Ok(())
    }

    fn drain_output(&mut self, max: usize) -> Vec<u8> {
        let mut state = self.handle.state();
        let count = max.min(state.output.len());
        state.output.drain(..count).collect()
    }

    fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError> {
        Ok(self.handle.state().exit)
    }

    fn terminate(&mut self, _grace: Duration) {
        self.handle.state().terminated = true;
    }

    fn foreground_cwd(&self) -> Option<PathBuf> {
        self.handle.state().foreground_cwd.clone()
    }
}
