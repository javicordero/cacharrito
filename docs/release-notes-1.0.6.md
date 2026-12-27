# Cacharrito 1.0.6

Cacharrito now remembers the last local folder in interactive PowerShell and
Command Prompt sessions on Windows. Change folders, wait for the next prompt,
then reopen Cacharrito to resume there.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/Cacharrito-1.0.6-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/cacharrito_1.0.6-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/cacharrito-1.0.6-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/Cacharrito-1.0.6-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/Cacharrito-1.0.6-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.6/SHA256SUMS)

## What's new since 1.0.4

- Release artifact checksums now work on Ubuntu 22.04 with Python 3.10.

- Windows PowerShell, PowerShell 7 and CMD report directory changes automatically
  without editing your profile or the registry. New tabs inherit the current folder.
- Windows accepts OSC 9;9 directory reports. The optional PowerShell OSC 7 script
  now preserves the drive letter.
- Set `powershell-cwd = false` or `cmd-cwd = false` under `[general]` to disable
  either integration for new sessions. Custom startup commands are left alone.
  The automatic integrations handle drive-letter paths.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.6/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.6-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
