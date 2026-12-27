//! Real ConPTY lifecycle tests on Windows.

use std::time::{Duration, Instant};

use cacharrito_core::pty::{PtyOptions, ShellSpec, spawn};
use cacharrito_core::{PtySession, PtySize};

use crate::{wait_for_exit, wait_for_output};

const TIMEOUT: Duration = Duration::from_secs(15);

fn size(rows: u16, cols: u16) -> PtySize {
    PtySize {
        rows,
        cols,
        ..PtySize::default()
    }
}

fn cmd(script: &str) -> ShellSpec {
    ShellSpec::new("cmd.exe").args(["/d", "/c", script])
}

fn contains(haystack: &[u8], needle: &str) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle.as_bytes())
}

#[test]
fn powershell_reports_changed_directory_through_conpty() {
    let change = b"Set-Location -LiteralPath $env:SystemRoot\r";
    check_directory_report("powershell.exe -NoLogo -NoProfile", change);
    if cacharrito_core::pty::windows::find_on_path("pwsh.exe").is_some() {
        check_directory_report("pwsh.exe -NoLogo -NoProfile", change);
    }
}

#[test]
fn cmd_reports_changed_directory_through_conpty() {
    check_directory_report("cmd.exe /d", b"cd /d \"%SystemRoot%\"\r");
}

fn check_directory_report(program: &str, change: &[u8]) {
    use cacharrito_core::{CoreConfig, TermEvent, osc::OscRouter, pty::shell};
    let config = CoreConfig {
        shell: Some(program.into()),
        ..CoreConfig::default()
    };
    let mut pty = spawn(PtyOptions::new(size(24, 80), shell::from_config(&config))).unwrap();
    let reports = |bytes: &[u8], target: Option<&str>| {
        OscRouter::new().advance(bytes).iter().any(|e| matches!(e, TermEvent::WorkingDirectory(dir) if target.is_none_or(|t| dir.eq_ignore_ascii_case(t))))
    };
    let initial = wait_for_output(&mut pty, TIMEOUT, |bytes| reports(bytes, None));
    assert!(
        reports(&initial, None),
        "{:?}",
        String::from_utf8_lossy(&initial)
    );
    pty.write_input(change).unwrap();
    let root = std::env::var("SystemRoot").unwrap();
    let output = wait_for_output(&mut pty, TIMEOUT, |bytes| reports(bytes, Some(&root)));
    assert!(
        reports(&output, Some(&root)),
        "{:?}",
        String::from_utf8_lossy(&output)
    );
}

#[test]
fn spawn_reads_output_and_exit_status() {
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        cmd("echo cacharrito-pty-ok& exit /b 3"),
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
fn resize_is_applied_and_tracked() {
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        cmd("ping -n 60 127.0.0.1 > nul"),
    ))
    .expect("spawn");
    pty.resize(size(40, 120)).expect("resize");
    assert_eq!((pty.size().rows, pty.size().cols), (40, 120));

    pty.terminate(Duration::from_millis(100));
}

#[test]
fn terminate_does_not_wait_the_grace_without_a_graceful_request() {
    // Windows has no SIGHUP equivalent: the Job Object is the only lever, so
    // teardown must not sleep the whole grace before killing.
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        cmd("ping -n 60 127.0.0.1 > nul"),
    ))
    .expect("spawn");

    let started = Instant::now();
    pty.terminate(Duration::from_secs(5));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "teardown waited for the grace: {:?}",
        started.elapsed()
    );
}

#[test]
fn terminate_kills_the_child_and_its_job() {
    let mut pty = spawn(PtyOptions::new(
        size(24, 80),
        cmd("ping -n 60 127.0.0.1 > nul"),
    ))
    .expect("spawn");
    assert!(
        pty.has_job_object(),
        "the child should be assigned to a Job Object"
    );

    let started = Instant::now();
    pty.terminate(Duration::from_millis(100));
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "teardown took {:?}",
        started.elapsed()
    );
    assert!(pty.try_exit().expect("try_exit").is_some());
}
