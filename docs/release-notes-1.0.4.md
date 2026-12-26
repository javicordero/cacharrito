# Cacharrito 1.0.4

This release upgrades the Rune UI framework to `fe9b5cf` with lean features,
shrinks the release binary, and fixes a memo key collision across split panes.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/Cacharrito-1.0.4-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/cacharrito_1.0.4-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/cacharrito-1.0.4-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/Cacharrito-1.0.4-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/Cacharrito-1.0.4-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.4/SHA256SUMS)

## What's new since 1.0.3

- **Rune `fe9b5cf` with lean features:** removed the 5 former `[patch.crates-io]`
  fork entries (`winit`, `sctk-adwaita`, `parley_engine`, `wgpu-hal`, `naga`) and
  disabled unused default Rune features, reducing release binary size by
  ~12 MiB (~20.7%).
- **Split pane rendering fix:** terminal row memo keys now include the pane
  identifier (`cacharrito.term.row.<pane>.<row>`) to prevent collisions when
  multiple panes are visible.
- **Settings popup keyboard handling:** updated `rune-settings` to forward
  `Key::Tab` after closing a popup and dropped the obsolete `legacy-press`
  branch.
- **License policy:** updated `deny.toml` with a scoped `OFL-1.1` exception for
  `rune-text-fonts` and removed unused exceptions from the previous Rune pin.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.4/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.4-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
