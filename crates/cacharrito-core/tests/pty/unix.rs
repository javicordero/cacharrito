//! Real PTY lifecycle tests on Unix (openpty, SIGWINCH, SIGHUP -> SIGKILL).

use std::time::{Duration, Instant};

use cacharrito_core::pty::{PtyOptions, ShellSpec, spawn};
use cacharrito_core::{PtySession, PtySize};

use crate::{wait_for_exit, wait_for_output};

const TIMEOUT: Duration = Duration::from_secs(10);

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        ..PtySize::default()
    }
}

fn sh(script: &str) -> ShellSpec {
    ShellSpec::new("/bin/sh").args(["-c", script])
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn spawn_reads_output_and_exit_status() {
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        sh("printf cacharrito-pty-ok; exit 3"),
    ))
    .expect("spawn");
    let output = wait_for_output(&mut pty, TIMEOUT, |bytes| {
        contains(bytes, "cacharrito-pty-ok")
    });
    assert!(
        contains(&output, "cacharrito-pty-ok"),
        "output: {:?}",
        String::from_utf8_lossy(&output)
    );

    let status = wait_for_exit(&mut pty, TIMEOUT).expect("child exit");
    assert_eq!(status.code, Some(3));
    assert!(!status.success);
}

#[test]
fn resize_updates_size_and_the_child_tty() {
    let mut pty = spawn(PtyOptions::new(size(24, 80), ShellSpec::new("/bin/sh"))).expect("spawn");
    pty.resize(size(40, 120)).expect("resize");
    assert_eq!((pty.size().rows, pty.size().cols), (40, 120));

    pty.write_input(b"stty size\n").expect("write");
    let output = wait_for_output(&mut pty, TIMEOUT, |bytes| contains(bytes, "40 120"));
    assert!(
        contains(&output, "40 120"),
        "output: {:?}",
        String::from_utf8_lossy(&output)
    );
}

#[test]
fn terminate_kills_a_child_that_ignores_hangup() {
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        sh("trap '' HUP; echo ready; sleep 60"),
    ))
    .expect("spawn");
    let output = wait_for_output(&mut pty, TIMEOUT, |bytes| contains(bytes, "ready"));
    assert!(contains(&output, "ready"), "child never printed ready");

    let started = Instant::now();
    pty.terminate(Duration::from_millis(100));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "teardown took {:?}",
        started.elapsed()
    );
    assert!(pty.try_exit().expect("try_exit").is_some());
}

#[test]
fn terminate_kills_process_group_descendants() {
    let dir = std::env::temp_dir().join(format!("cacharrito-pty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let pid_file = dir.join("sleep.pid");
    let script = format!("sleep 60 & echo $! > '{}'; wait", pid_file.display());
    let mut pty = spawn(PtyOptions::new(size(24, 80), sh(&script))).expect("spawn");

    let deadline = Instant::now() + TIMEOUT;
    let pid = loop {
        if let Some(pid) = std::fs::read_to_string(&pid_file)
            .ok()
            .and_then(|text| text.trim().parse::<u32>().ok())
        {
            break pid;
        }
        assert!(
            Instant::now() < deadline,
            "the shell never wrote the sleep pid"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(process_alive(pid), "sleep should be running");

    pty.terminate(Duration::from_millis(100));

    let deadline = Instant::now() + TIMEOUT;
    while process_alive(pid) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!process_alive(pid), "descendant {pid} survived terminate");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Linux exposes the foreground process group's cwd through `/proc`.
#[cfg(target_os = "linux")]
#[test]
fn foreground_cwd_follows_the_child_process() {
    let dir = std::env::temp_dir().join(format!("cacharrito-pty-cwd-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("temp dir");
    let script = format!(
        "cd '{}' && printf cacharrito-cwd-ready && sleep 60",
        dir.display()
    );
    let mut pty = spawn(PtyOptions::new(size(24, 80), sh(&script))).expect("spawn");
    let output = wait_for_output(&mut pty, TIMEOUT, |bytes| {
        contains(bytes, "cacharrito-cwd-ready")
    });
    assert!(
        contains(&output, "cacharrito-cwd-ready"),
        "output: {:?}",
        String::from_utf8_lossy(&output)
    );

    let expected = std::fs::canonicalize(&dir).expect("canonical temp dir");
    let deadline = Instant::now() + TIMEOUT;
    loop {
        if pty
            .foreground_cwd()
            .is_some_and(|cwd| std::fs::canonicalize(cwd).is_ok_and(|cwd| cwd == expected))
        {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "foreground cwd never became {}",
            expected.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    pty.terminate(Duration::from_millis(100));
    let _ = std::fs::remove_dir_all(&dir);
}

/// True when `pid` exists and is not a zombie.
fn process_alive(pid: u32) -> bool {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        // Field 3 is the process state; a zombie is already dead for our purposes.
        return !stat
            .split_whitespace()
            .nth(2)
            .is_some_and(|state| state == "Z");
    }
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}
