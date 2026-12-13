# 13. Windows portability: ConPTY, shells, paths and Rune

Status: research note. Platform: Windows 10 1809+ / Windows 11. Host used for verification:
Windows 11 26100 (SDK 10.0.26100, conhost.exe strings, reference sources cloned outside the repo).

## TL;DR

1. ConPTY is the Windows PTY: `CreatePseudoConsole` + two pipe handles +
   `STARTUPINFOEX`/`PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` + `CreateProcessW`.
2. Model it as a byte-stream PTY (UTF-8 VT in/out). Do not put Unix signals, termios or
   process groups in the shared abstraction; expose read, write, resize, exit and terminate.
3. Ctrl+C is input on Windows: write `0x03` (or a Win32 key record) into the input pipe.
   `GenerateConsoleCtrlEvent` cannot reach the pseudoconsole clients.
4. `ClosePseudoConsole` is the dangerous call: drain or close the output first, never call it
   from the reader thread. Before Windows 11 24H2 it can block indefinitely.
5. Keep the terminal core (VT parser, grid, scrollback) platform-neutral and isolate OS code in
   `pty::{unix,windows}`, `shell`, `paths`, `clipboard` and `fonts`.
6. Rune already supports Windows (winit, wgpu/DX12, DirectWrite, AccessKit, clipboard). What is
   missing is terminal-specific: PTY, cell grid, key encoding. Rune is pre-release: pin a rev.

## 1. ConPTY API

Headers/libraries: `ConsoleApi.h` via `WinCon.h` (include `Windows.h`), `Kernel32.lib`,
`Kernel32.dll`. Minimum OS: Windows 10 October 2018 (1809) / Server 2019.

### 1.1 Creation sequence

1. Create the input pipe (terminal writes, conhost reads) and the output pipe (conhost writes,
   terminal reads). A single duplex overlapped pipe can serve both handles; Windows Terminal
   does exactly that.
2. `CreatePseudoConsole(COORD size, HANDLE hInput, HANDLE hOutput, DWORD flags, HPCON *phPC)`.
3. `InitializeProcThreadAttributeList` + `UpdateProcThreadAttribute` with
   `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` and the `HPCON`.
4. `CreateProcessW` with `EXTENDED_STARTUPINFO_PRESENT` (and `CREATE_UNICODE_ENVIRONMENT` when
   passing an environment block).
5. Close the child-side pipe ends and the thread handle; keep the `HPCON`, the terminal-side
   pipe ends and the process handle.
6. Read output, write input, `ResizePseudoConsole` on layout changes, then
   `ClosePseudoConsole` at teardown.

Abridged Rust (from Alacritty/WezTerm, both real implementations):

```rust
let (conout, conout_pty) = anonymous_pipe()?; // terminal reads conout
let (conin_pty, conin) = anonymous_pipe()?;   // terminal writes conin

let mut hpc: HPCON = ptr::null_mut();
CreatePseudoConsole(size, conin_pty, conout_pty, 0, &mut hpc)?;

let mut si: STARTUPINFOEXW = mem::zeroed();
si.StartupInfo.cb = mem::size_of::<STARTUPINFOEXW>() as u32;
si.StartupInfo.dwFlags = STARTF_USESTDHANDLES; // plus null/invalid stdio handles
// ... InitializeProcThreadAttributeList / UpdateProcThreadAttribute ...
si.lpAttributeList = attrs.as_mut_ptr();

CreateProcessW(/* app */ null(), cmdline.as_mut_ptr(), /* ... */,
    EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
    env_block, cwd, &mut si.StartupInfo, &mut pi)?;
```

Sources: `alacritty_terminal/src/tty/windows/conpty.rs`,
`wezterm/pty/src/win/pseudocon.rs`,
`terminal/src/cascadia/TerminalConnection/ConptyConnection.cpp`.

### 1.2 Streams and pipes

- `hInput`/`hOutput` are "currently restricted to synchronous I/O" (Microsoft docs). Two viable
  designs:
  - anonymous pipes + a dedicated reader and writer thread (Alacritty
    `tty/windows/blocking.rs`);
  - overlapped named pipe and async I/O (Windows Terminal
    `Utils::CreateOverlappedPipe(PIPE_ACCESS_DUPLEX, 128 * 1024)`).
- The stream is UTF-8 text interleaved with VT sequences in both directions. The terminal must
  tolerate invalid UTF-8 (use a lossy decoder at the parser boundary).
- Set `STARTF_USESTDHANDLES` with null or `INVALID_HANDLE_VALUE` stdio handles so the child does
  not inherit the terminal's own redirected stdio (Alacritty and WezTerm both do this).
- `CreateProcessW` takes one command-line string, not argv. Use Rust's `std::process::Command`
  or a tested MSVC quoting routine (Alacritty's `push_escaped_arg` is copied from std).

### 1.3 Flags (verified against SDK 10.0.26100 and conhost.exe)

| Flag | Value | In public SDK? | Meaning | Used by |
|---|---|---|---|---|
| `PSEUDOCONSOLE_INHERIT_CURSOR` | 0x1 | yes (`consoleapi.h`) | Ask the child cursor position. ConPTY emits a DSR (`CSI 6 n`) on output and waits for `CSI row;col R` on input. Without an answer, ConPTY can hang. | Windows Terminal only when reusing a buffer; WezTerm always; Alacritty never |
| `PSEUDOCONSOLE_RESIZE_QUIRK` | 0x2 | no | conhost accepts `--resizeQuirk`; changes resize/reflow behavior to avoid repaint artifacts. | WezTerm |
| `PSEUDOCONSOLE_WIN32_INPUT_MODE` | 0x4 | no | The terminal may send Win32 `INPUT_RECORD`-style input, encoded as `CSI Vk;Sc;Uc;Kd;Cs;Rc _`, requested with DEC private mode 9001. | WezTerm |
| `PSEUDOCONSOLE_PASSTHROUGH_MODE` | 0x8 | no | conhost accepts `--passthrough`; bypasses VT translation. | none of the three |

Only `PSEUDOCONSOLE_INHERIT_CURSOR` is defined in the public Windows SDK header. The other
values are a de-facto contract with conhost (WezTerm defines them manually; conhost.exe contains
the matching `--resizeQuirk` and `--passthrough` strings). Treat them as best-effort.

Recommended initial flags for Cacharrito: `0`. Add `WIN32_INPUT_MODE` only when the key encoder can
produce the sequences; add `INHERIT_CURSOR` only after the VT parser answers DSR.

### 1.4 Resize

- `ResizePseudoConsole(HPCON, COORD{ X: cols, Y: rows })`, Windows 10 1809+.
- `COORD` fields are `SHORT`: clamp to 32767 (Windows Terminal uses `ClampToShortMax`).
- Resize is asynchronous: conhost receives a signal-pipe message, console clients get
  `WINDOW_BUFFER_SIZE_EVENT`, and WSL receives `SIGWINCH` inside the Linux pty.
- Only rows/columns are transmitted; there is no pixel size on Windows.
- Resizing can race with output and with terminal-side reflow. Windows Terminal's spec
  `#13000 - In-process ConPTY` documents the buffer-out-of-sync problem; debounce resizes and
  apply them after layout.

### 1.5 Close, exit and deadlocks

- `ClosePseudoConsole` sends `CTRL_CLOSE_EVENT` to attached clients. Clients may keep writing
  until they disconnect.
- Microsoft docs: close the output pipe before calling it, or keep reading until after it
  returns. Before Windows 11 24H2 (26100) it waits indefinitely; from 24H2 it returns
  immediately. Never call it on the thread that reads the output pipe.
- Alacritty enforces drop order by making the ConPTY handle the first field of its `Pty` struct,
  with a comment citing the documented deadlock.
- Track the child with a process handle (`WaitForSingleObject`/`RegisterWaitForSingleObject`,
  `GetExitCodeProcess`). There is no `SIGCHLD`.
- Assign the shell to a Job Object with `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` so closing Cacharrito
  kills the whole process tree, including children that ignore `CTRL_CLOSE_EVENT`.

## 2. Unix PTY vs ConPTY

| Concept | Unix PTY | Windows ConPTY |
|---|---|---|
| Create | `openpty`/`forkpty` (or `posix_openpt`+`grantpt`+`unlockpt`) | `CreatePseudoConsole` + `CreateProcessW` |
| Master endpoint | one fd (read/write) | `HPCON` + separate input/output pipe handles |
| Child terminal setup | `setsid`, `TIOCSCTTY`, slave as stdio | `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` in `STARTUPINFOEX` |
| Line discipline | termios on the slave (`cfmakeraw`, `ISIG`, `IUTF8`) | conhost input buffer + console modes (`ENABLE_PROCESSED_INPUT`, `ENABLE_VIRTUAL_TERMINAL_INPUT`) |
| Ctrl+C | `0x03` byte; if `ISIG`, kernel sends `SIGINT` to the foreground process group; raw mode delivers the byte | `0x03` into the input pipe; with `ENABLE_PROCESSED_INPUT` conhost raises `CTRL_C_EVENT`; otherwise the app reads the byte |
| Resize | `ioctl(TIOCSWINSZ)` -> `SIGWINCH` | `ResizePseudoConsole` -> `WINDOW_BUFFER_SIZE_EVENT` (WSL: `SIGWINCH`) |
| Hangup | closing the master sends `SIGHUP` | `ClosePseudoConsole` sends `CTRL_CLOSE_EVENT` (then the process can be killed) |
| Child exit | `SIGCHLD` + `waitpid` | process handle + `WaitForSingleObject`/`GetExitCodeProcess` |
| Job control | process groups, `tcsetpgrp`, `SIGTSTP`/`SIGCONT` | no Unix-style stop/continue; Ctrl+Z is just input |
| Ctrl+Break | `SIGQUIT` (0x1C) | `CTRL_BREAK_EVENT`; hard to encode in VT, needs Win32 input mode |
| Encoding | arbitrary bytes | UTF-8 text + VT sequences |

### 2.1 Ctrl+C and console events

- The terminal is not a client of the child's pseudoconsole, and
  `GenerateConsoleCtrlEvent` only reaches processes that share the caller's console
  (Microsoft docs). So the reliable path is writing `0x03` to the input pipe.
- Console control events are `CTRL_C_EVENT`, `CTRL_BREAK_EVENT`, `CTRL_CLOSE_EVENT`,
  `CTRL_LOGOFF_EVENT` and `CTRL_SHUTDOWN_EVENT`. Handlers run on a separate thread and should
  return quickly.
- `ENABLE_PROCESSED_INPUT` decides whether Ctrl+C becomes an event or stays in the input
  buffer. `ENABLE_VIRTUAL_TERMINAL_INPUT` makes console reads produce VT sequences.
- In Win32 input mode, the terminal sends full key records (including key-up and modifier-only
  events), which is the only way to represent keys without a VT encoding. Windows Terminal
  documents the format in spec `#4999 - Improved keyboard handling in Conpty`.

## 3. How Alacritty, WezTerm and Windows Terminal do it

### Alacritty

- ConPTY only (no winpty). It optionally loads `conpty.dll` from the Windows Terminal project
  (`OpenConsole.exe`) if present, preferring it over the inbox implementation.
- Default shell on Windows is `powershell`; command line built as a string with stdlib-style
  escaping.
- Flags: `0`. Anonymous pipes are driven by two background threads (`blocking.rs`).
- Child exit via `RegisterWaitForSingleObject`; resize via `ResizePseudoConsole`.
- On Unix: `openpty`, `setsid`, `TIOCSCTTY`, `TIOCSWINSZ`, a `SIGCHLD` self-pipe, and
  `SIGHUP` on drop.

### WezTerm

- Own `pty` crate with the abstraction `PtySystem` / `PtyPair` / `MasterPty` / `SlavePty` /
  `Child`; `ConPtySystem` on Windows, `UnixPtySystem` on Unix.
- Prefers a sideloaded `conpty.dll`, otherwise `kernel32` exports.
- Flags: `INHERIT_CURSOR | RESIZE_QUIRK | WIN32_INPUT_MODE`.
- `STARTF_USESTDHANDLES` with `INVALID_HANDLE_VALUE`; `CreateProcessW`; child kill via
  `TerminateProcess`.

### Windows Terminal

- `ConptyConnection` + `winconpty` (`ConptyCreatePseudoConsole`). One overlapped duplex pipe
  (128 KiB) is passed as both input and output; reads and writes are overlapped.
- After launch it calls `ConptyReleasePseudoConsole` so conhost exits when clients disconnect.
- Close resets the `HPCON` (triggering `CTRL_CLOSE_EVENT`), then `CancelIoEx` and joins the
  output thread.
- Flags: `INHERIT_CURSOR` only when reusing a buffer; glyph-width and ambiguous-width flags.
- Sets `WT_SESSION` and `WT_PROFILE_ID`; bridges variables into WSL through `WSLENV`; turns a
  WSL starting directory into `wsl --cd <path>` (`Utils::MangleStartingDirectoryForWSL`).
- Implements OSC 52, gated by the `AllowVtClipboardWrite` setting and only while focused.
- Dynamic profiles: cmd at `%SystemRoot%\System32\cmd.exe`, Windows PowerShell, `pwsh` found in
  several install roots, and WSL distros read from
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss`.

## 4. Shell detection and launching

Cacharrito should be config-first: `shell.program`, `shell.args`, `shell.cwd`, `shell.env`, with
platform defaults only when unset.

| Shell | How to find / launch |
|---|---|
| cmd | `%COMSPEC%` (normally `C:\Windows\System32\cmd.exe`); `.bat`/`.cmd` need cmd |
| Windows PowerShell | `%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe` |
| PowerShell 7+ | `pwsh.exe` on `PATH`, or `%ProgramFiles%\PowerShell\7\pwsh.exe` |
| WSL | `wsl.exe -d <distro>`; distros from the `Lxss` registry key; cwd via `wsl --cd`; env via `WSLENV` |
| Git Bash / MSYS | `bash.exe --login -i`; nested pty emulation, expect quirks |
| Unix | `$SHELL`, then the passwd entry, then `/bin/sh` |

Recommended Windows default order: `pwsh.exe` if found, else Windows PowerShell, else
`%COMSPEC%`. Environment to set for the child: `TERM`, `COLORTERM`,
`TERM_PROGRAM=cacharrito`, `TERM_PROGRAM_VERSION`; optionally a session id akin to `WT_SESSION`.

Environment blocks on Windows are UTF-16, null-separated, case-insensitive in key names.
Deduplicate keys (Alacritty does) and pass `CREATE_UNICODE_ENVIRONMENT`.

## 5. Paths, clipboard and fonts

### Paths

- Use `PathBuf`/`OsString` end to end. Windows strings are UTF-16; never assume UTF-8.
- Expect drive letters, UNC paths, both separators, case-insensitive comparison and the
  `\\?\` extended-length prefix that `std::fs::canonicalize` returns (strip it with `dunce`
  where tools reject it).
- `CreateProcessW` receives a single command line; quoting follows MSVC/CRT rules, which differ
  from `CommandLineToArgvW` in edge cases. Prefer Rust's std implementation.
- `PATHEXT` controls executable lookup; `Command::new("foo")` does not run `foo.cmd` without
  `cmd.exe`.
- For WSL, translate the cwd (`wsl --cd`, or `wslpath`) and keep `WSLENV` in mind.
- OSC 7/OSC 8 payloads are URIs with forward slashes and percent-encoding; convert only at the
  UI boundary.

### Clipboard

- User copy/paste: selection + shortcuts (Windows convention is Ctrl+V; Unix terminals often
  use Ctrl+Shift+V), right-click paste, and bracketed paste (DECSET 2004).
- OSC 52 lets applications write the clipboard. Windows Terminal implements it but gates it on
  `AllowVtClipboardWrite` and focus; Cacharrito should do the same with an explicit policy.
- Windows formats: `CF_UNICODETEXT`, `HTML Format`, RTF, PNG. The clipboard needs a message
  loop/STA. Rune's `rune-transfer` already covers Windows multi-MIME clipboard access
  (`RegisterClipboardFormatW`).
- Clipboard APIs called by console applications are serviced by conhost, not by the terminal;
  OSC 52 is the in-band path between the two.

### Fonts

- ConPTY never renders; fonts are entirely the terminal UI's concern.
- Rune's text stack (Parley shaping + DirectWrite rasterization on Windows) can supply shaping,
  fallback and rasterization, but Cacharrito must define exact cell metrics: advance width, ascent,
  descent, line gap, and how fallback glyphs are centered in a cell.
- Handle wide CJK, emoji (ZWJ, color), combining marks, box-drawing and Powerline glyphs, and
  decide whether ligatures are allowed (they break naive cell mapping).
- Recompute metrics on DPI change (per-monitor DPI) and resize ConPTY accordingly.

## 6. Minimal abstraction for Cacharrito

The goal is one small seam, not a cross-platform process framework.

```rust
pub struct PtySize { pub cols: u16, pub rows: u16 }

pub enum PtyEvent {
    Output(Vec<u8>),        // UTF-8 VT bytes
    Exited(ExitStatus),
    Error(std::io::Error),
}

pub trait PtySession: Send {
    fn write_input(&mut self, bytes: &[u8]) -> std::io::Result<()>;
    fn resize(&mut self, size: PtySize) -> std::io::Result<()>;
    fn try_read(&mut self, buf: &mut [u8]) -> std::io::Result<usize>;
    fn poll_exit(&mut self) -> std::io::Result<Option<ExitStatus>>;
    fn terminate(&mut self);
}

pub struct ShellSpec {
    pub program: std::ffi::OsString,
    pub args: Vec<std::ffi::OsString>,
    pub cwd: Option<std::path::PathBuf>,
    pub env: Vec<(std::ffi::OsString, std::ffi::OsString)>,
}

pub fn spawn(shell: &ShellSpec, size: PtySize) -> std::io::Result<Box<dyn PtySession>>;
```

Rules that keep Windows open without over-engineering:

- Keep the interface byte-oriented. No signals, termios, file descriptors or process groups in
  the shared trait.
- `interrupt()` is not a method: it is writing `0x03` (or a Win32 key record) through
  `write_input`.
- `terminate()` maps to `SIGHUP`/`kill` on Unix and `TerminateProcess`/`ClosePseudoConsole`
  on Windows; `resize()` is always present and may be a no-op.
- Put shell defaults, path translation and environment construction in platform modules, not in
  the PTY.
- Feed output into the UI through a channel/waker; never block Rune's event loop on pipe reads.
- Test the terminal core with recorded byte streams. Alacritty's
  `alacritty_terminal/tests/ref/*.recording` fixtures are a good model.
- Do not abstract windowing, clipboard or fonts behind the PTY trait; Rune already covers those.
- Optional shortcut: WezTerm's `portable-pty` crate implements both backends. Using it as a
  reference or temporary dependency is reasonable, but Cacharrito should own its trait either way.

## 7. Rune UI on Windows: requirements and limitations

Verified from the Rune repository (`anomalyco/rune`): Rune is a native GPU-rendered Rust UI
framework for macOS, Windows, Linux, iOS, Android and the web. On Windows it uses a vendored
winit 0.30, wgpu 30 (DX12 is the default backend on Windows), DirectWrite for font
rasterization, AccessKit's Windows adapter for accessibility, `rune-transfer` for the
clipboard and IME composition in `rune-edit`.

### Requirements

- Windows 10/11 with the MSVC toolchain (`x86_64-pc-windows-msvc`, rustup's default) and the
  Visual Studio C++ build tools. The GNU toolchain additionally needs MinGW-w64 binutils.
- A D3D12-capable GPU/driver (or a verified WARP fallback). Rune defaults to DX12 on Windows;
  confirm the target VM/GPU before shipping.
- Pin a Rune `dev` revision and mirror its `[patch.crates-io]` block (`winit`, `wgpu-hal`,
  `naga`, `parley_engine`, `sctk-adwaita`). Rune is pre-release and its API moves.
- Build Cacharrito as a GUI-subsystem executable; the shell gets its console from the pseudoconsole,
  so no console window is needed.

### Cacharrito-specific work on top of Rune

- A cell-grid widget: cursor, selection, scrollback, wide/emoji/combining cells and exact
  monospace metrics.
- Key encoding: VT sequences, modifiers, AltGr, dead keys, IME composition, and optionally
  Win32 input mode.
- PTY integration and lifecycle (Section 6), plus window tabs/splits if desired.
- Accessibility semantics for a text grid (AccessKit exists, but a terminal buffer is not a
  standard widget).

### Limitations and risks

- Rune has no terminal emulator or PTY; that is all Cacharrito.
- Rune is retained-mode. High-throughput PTY output (build logs, `yes`, `cat` of a large file)
  can overwhelm per-frame commits if every chunk triggers a view rebuild. Coalesce reads, batch
  frames, repaint dirty rows, avoid one element per cell, and measure with strobe.
- Upstream winit exposes logical/physical keys and text, not the Win32 virtual-key and scan-code
  pair. Full Win32 input mode may need a Windows-specific input hook; verify against the
  vendored winit before promising it.
- Font fallback can have different metrics per face; ligatures and color emoji complicate cell
  alignment.
- DX12-only default enumeration narrows the supported hardware; check old GPUs and VMs.
- Rune's pre-release status is a schedule risk; pin and upgrade deliberately.

## 8. Recommended checklist

- Day one: platform-neutral terminal core + `PtySession` trait + Unix implementation + Windows
  ConPTY implementation behind `cfg(windows)`; `ShellSpec`; `PathBuf` everywhere.
- Windows flags: start at `0`. Add `WIN32_INPUT_MODE` after the key encoder exists; add
  `INHERIT_CURSOR` only after DSR is answered; consider `RESIZE_QUIRK` if resize artifacts show.
- Teardown: stop reading only after conhost closes the output; close the pipe before
  `ClosePseudoConsole`; call it off the reader thread; keep a Job Object for the process tree.
- Test matrix: cmd, Windows PowerShell, pwsh, WSL, Git Bash; Ctrl+C; resize during output;
  closing with a running child; Unicode/emoji; paste and OSC 52.
- Later: ship `conpty.dll`/`OpenConsole.exe` for consistent ConPTY behavior on older Windows,
  Win32 input mode, OSC 52 policy, and conhost handoff if Cacharrito ever wants to be the default
  terminal.

## Sources

Microsoft:
- https://learn.microsoft.com/en-us/windows/console/createpseudoconsole
- https://learn.microsoft.com/en-us/windows/console/resizepseudoconsole
- https://learn.microsoft.com/en-us/windows/console/closepseudoconsole
- https://learn.microsoft.com/en-us/windows/console/creating-a-pseudoconsole-session
- https://learn.microsoft.com/en-us/windows/console/setconsolectrlhandler
- https://learn.microsoft.com/en-us/windows/console/generateconsolectrlevent
- https://learn.microsoft.com/en-us/windows/console/console-control-events
- https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-createprocessw
- https://learn.microsoft.com/en-us/windows/win32/api/shellapi/nf-shellapi-commandlinetoargvw
- Windows SDK 10.0.26100 `um/consoleapi.h` (only `PSEUDOCONSOLE_INHERIT_CURSOR` is public)

Windows Terminal (`microsoft/terminal`):
- `src/winconpty/winconpty.cpp`, `src/winconpty/winconpty.h`
- `src/cascadia/TerminalConnection/ConptyConnection.cpp`
- `src/terminal/input/terminalInput.cpp`, `src/terminal/adapter/adaptDispatch.cpp`
- `src/types/utils.cpp` (`CreateOverlappedPipe`, `MangleStartingDirectoryForWSL`)
- `src/cascadia/TerminalSettingsModel/WslDistroGenerator.cpp`
- `doc/specs/#4999 - Improved keyboard handling in Conpty.md`
- `doc/specs/#13000 - In-process ConPTY.md`

Alacritty (`alacritty/alacritty`):
- `alacritty_terminal/src/tty/windows/{conpty.rs,blocking.rs,child.rs,mod.rs}`
- `alacritty_terminal/src/tty/unix/mod.rs`

WezTerm (`wez/wezterm`):
- `pty/src/win/{pseudocon.rs,conpty.rs,mod.rs}`
- `pty/src/unix.rs`

Rune (`anomalyco/rune`):
- `README.md`, `ARCHITECTURE.md`, `crates/rune/README.md`
- `changelog/unreleased/2026-12-03-windows-dx12-default-backends.md`
- `changelog/unreleased/2026-12-02-multi-mime-clipboard.md`

Local verification: conhost.exe on Windows 11 26100 contains `--inheritcursor`,
`--resizeQuirk` and `--passthrough`, and does not contain a `win32InputMode` string.
