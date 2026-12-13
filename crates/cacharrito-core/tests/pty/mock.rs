//! Deterministic mock PTY behavior (runs on every host).

use std::time::Duration;

use cacharrito_core::pty::MockPty;
use cacharrito_core::{ExitStatus, PtyError, PtySession, PtySize};

#[test]
fn writes_resizes_and_terminate_are_captured() {
    let (mut pty, handle) = MockPty::with_output(b"hello");
    pty.write_input(b"ls\r").unwrap();
    pty.resize(PtySize {
        rows: 40,
        cols: 120,
        ..PtySize::default()
    })
    .unwrap();

    assert_eq!(handle.written(), b"ls\r");
    assert_eq!(handle.resizes().len(), 1);
    assert_eq!(handle.resizes()[0].cols, 120);
    assert_eq!(pty.drain_output(2), b"he");
    assert_eq!(pty.drain_output(64), b"llo");
    assert!(pty.drain_output(64).is_empty());

    pty.terminate(Duration::from_millis(1));
    assert!(handle.terminated());
    assert!(matches!(pty.write_input(b"x"), Err(PtyError::Closed)));
}

#[test]
fn exit_status_is_scripted() {
    let mut pty = MockPty::new();
    let handle = pty.handle();
    assert_eq!(pty.try_exit().unwrap(), None);
    handle.set_exit(Some(ExitStatus {
        code: Some(3),
        success: false,
    }));
    assert_eq!(
        pty.try_exit().unwrap().and_then(|status| status.code),
        Some(3)
    );
}
