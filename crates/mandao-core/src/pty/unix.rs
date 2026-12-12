//! Unix-specific PTY helpers: passwd shell lookup and process-group signals.

use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;

#[repr(C)]
struct Passwd {
    pw_name: *mut i8,
    pw_passwd: *mut i8,
    pw_uid: u32,
    pw_gid: u32,
    pw_gecos: *mut i8,
    pw_dir: *mut i8,
    pw_shell: *mut i8,
}

unsafe extern "C" {
    fn getuid() -> u32;
    fn getpwuid(uid: u32) -> *mut Passwd;
    fn kill(pid: i32, signal: i32) -> i32;
}

/// Hangup request for teardown.
pub const SIGHUP: i32 = 1;
/// Last-resort signal for teardown.
pub const SIGKILL: i32 = 9;

/// Login shell from the passwd entry, when available.
pub fn passwd_shell() -> Option<OsString> {
    // SAFETY: getpwuid returns a pointer to static storage that is copied immediately;
    // both calls are side-effect free and the shell pointer is checked for null.
    unsafe {
        let entry = getpwuid(getuid());
        if entry.is_null() || (*entry).pw_shell.is_null() {
            return None;
        }
        let bytes = std::ffi::CStr::from_ptr((*entry).pw_shell).to_bytes();
        if bytes.is_empty() {
            None
        } else {
            Some(OsString::from_vec(bytes.to_vec()))
        }
    }
}

/// Send `signal` to the process group led by `pid`, falling back to the process itself.
///
/// The child is a session leader (portable-pty calls `setsid`), so its pid is also the
/// process-group id and a negative pid targets the whole group.
pub fn signal_group(pid: u32, signal: i32) -> bool {
    let Ok(pid) = i32::try_from(pid) else {
        return false;
    };
    // SAFETY: plain syscall with a pid we own; a negative pid targets the process group.
    unsafe {
        if kill(-pid, signal) == 0 {
            return true;
        }
        kill(pid, signal) == 0
    }
}
