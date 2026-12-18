//! Windows-specific PTY helpers: Job Objects and shell discovery.

use std::ffi::c_void;
use std::path::PathBuf;

use super::ShellSpec;

// ---------------------------------------------------------------------------
// Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
// ---------------------------------------------------------------------------

type Handle = *mut c_void;

#[repr(C)]
#[derive(Default)]
struct JobBasicLimitInformation {
    per_process_user_time_limit: i64,
    per_job_user_time_limit: i64,
    limit_flags: u32,
    minimum_working_set_size: usize,
    maximum_working_set_size: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
#[derive(Default)]
struct IoCounters {
    read_operation_count: u64,
    write_operation_count: u64,
    other_operation_count: u64,
    read_transfer_count: u64,
    write_transfer_count: u64,
    other_transfer_count: u64,
}

#[repr(C)]
#[derive(Default)]
struct JobExtendedLimitInformation {
    basic_limit_information: JobBasicLimitInformation,
    io_info: IoCounters,
    process_memory_limit: usize,
    job_memory_limit: usize,
    peak_process_memory_used: usize,
    peak_job_memory_used: usize,
}

const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x2000;
const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS: u32 = 9;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *mut c_void, name: *const u16) -> Handle;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn SetInformationJobObject(job: Handle, class: u32, info: *mut c_void, len: u32) -> i32;
    fn TerminateJobObject(job: Handle, exit_code: u32) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
}

/// Owned Job Object handle; dropping it kills every process still in the job.
pub struct JobHandle(Handle);

// SAFETY: a kernel handle is process-wide and usable from any thread; this wrapper
// only exposes &self operations and is moved, never shared.
unsafe impl Send for JobHandle {}

impl JobHandle {
    /// Create a kill-on-close Job Object, or `None` if the OS refuses.
    pub fn create() -> Option<Self> {
        // SAFETY: null attributes/name are valid for an anonymous job.
        let handle = unsafe { CreateJobObjectW(std::ptr::null_mut(), std::ptr::null()) };
        if handle.is_null() {
            return None;
        }
        let job = Self(handle);
        let mut info = JobExtendedLimitInformation {
            basic_limit_information: JobBasicLimitInformation {
                limit_flags: JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
                ..JobBasicLimitInformation::default()
            },
            ..JobExtendedLimitInformation::default()
        };
        // SAFETY: `info` is a correctly sized, initialized structure of the documented type.
        let ok = unsafe {
            SetInformationJobObject(
                job.0,
                JOB_OBJECT_EXTENDED_LIMIT_INFORMATION_CLASS,
                &mut info as *mut _ as *mut c_void,
                std::mem::size_of::<JobExtendedLimitInformation>() as u32,
            )
        };
        if ok == 0 { None } else { Some(job) }
    }

    /// Put `process` (and everything it spawns) in the job.
    ///
    /// # Safety
    ///
    /// `process` must be a valid, live process handle with the access rights
    /// `AssignProcessToJobObject` requires, and it must stay valid for the call.
    pub unsafe fn assign(&self, process: Handle) -> bool {
        // SAFETY: the caller guarantees `process` is a valid handle; `self.0` is owned.
        unsafe { AssignProcessToJobObject(self.0, process) != 0 }
    }

    /// Kill every process in the job immediately.
    pub fn terminate(&self) {
        // SAFETY: the handle is owned by `self`.
        unsafe {
            TerminateJobObject(self.0, 1);
        }
    }
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by `self` and closed exactly once.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

// ---------------------------------------------------------------------------
// Shell discovery
// ---------------------------------------------------------------------------

/// Find an executable on `PATH`.
pub fn find_on_path(exe: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(exe))
        .find(|candidate| candidate.is_file())
}

fn windows_powershell() -> Option<PathBuf> {
    let root = std::env::var_os("SystemRoot")?;
    let candidate = PathBuf::from(root)
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe");
    candidate.is_file().then_some(candidate)
}

/// Standard `%ProgramFiles%\PowerShell\<version>\pwsh.exe` install locations,
/// for hosts where the installer did not leave the directory on `PATH`.
fn known_pwsh_install() -> Option<PathBuf> {
    let program_files = std::env::var_os("ProgramFiles")?;
    ["7", "6"]
        .iter()
        .map(|version| {
            PathBuf::from(&program_files)
                .join("PowerShell")
                .join(version)
                .join("pwsh.exe")
        })
        .find(|candidate| candidate.is_file())
}

/// pwsh (on `PATH`, else its standard install directory), then Windows
/// PowerShell, then `%COMSPEC%` (cmd). The priority itself lives in
/// [`super::shell::default_shell_from`] so it stays testable on any host.
pub fn default_shell() -> ShellSpec {
    let pwsh = find_on_path("pwsh.exe").or_else(known_pwsh_install);
    super::shell::default_shell_from(pwsh, windows_powershell(), std::env::var_os("COMSPEC"))
}
