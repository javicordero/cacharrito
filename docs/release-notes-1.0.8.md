# Cacharrito 1.0.8

The buttons in Settings now show how much they matter, so the main action is easy to spot.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/Cacharrito-1.0.8-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/cacharrito_1.0.8-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/cacharrito-1.0.8-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/Cacharrito-1.0.8-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/Cacharrito-1.0.8-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.8/SHA256SUMS)

## What's new since 1.0.7

- **Clear button roles:** **Close** is filled with the accent colour; **Open with the system editor**, **Check
  now** and the **−** / **+** steppers use a quieter fill without a border.
- **Readable labels:** button roles keep at least a 4.5:1 contrast at rest, on hover and while pressed
  in the three bundled themes. Secondary text in Settings is a little stronger.

The terminal, tabs, shortcuts and your configuration are unchanged.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.8/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.8-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
