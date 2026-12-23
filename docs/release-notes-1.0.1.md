# Cacharrito 1.0.1

Patch release fixing the extra console window on Windows release builds.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.1/Cacharrito-1.0.1-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.1/cacharrito_1.0.1-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.1/Cacharrito-1.0.1-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.1/Cacharrito-1.0.1-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.1/SHA256SUMS)

## What's new since 1.0.0

- **Windows:** release builds now use the `windows` subsystem
  (`#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`), so
  launching Cacharrito no longer opens a second console window behind it (whose
  closing terminated Cacharrito). Debug builds keep the console for logs and
  headless CLI tools.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Arch Linux (glibc 2.44 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.1/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.1-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
