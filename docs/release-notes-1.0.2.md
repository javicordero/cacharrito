# Cacharrito 1.0.2

Cacharrito now runs on more Linux distributions, starting with Ubuntu 22.04.
The terminal itself is unchanged since 1.0.1.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.2/Cacharrito-1.0.2-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.2/cacharrito_1.0.2-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.2/Cacharrito-1.0.2-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.2/Cacharrito-1.0.2-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.2/SHA256SUMS)

## What's new since 1.0.1

- **More distributions:** the Linux downloads need glibc 2.35 or later. The
  1.0.1 ones needed a much newer system.
- **X11:** the AppImage includes `libxkbcommon-x11` for systems that lack it;
  without it Cacharrito closed on startup. The `.deb` declares every X11
  library it needs.
- **Updatable AppImage:** from this version on, AppImageUpdate can update the
  file without a manual download.
- The launcher entry is also valid on older desktops.

The Windows version only changes its number.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.2/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.2-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
