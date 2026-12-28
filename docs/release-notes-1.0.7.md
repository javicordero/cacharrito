# Cacharrito 1.0.7

This release speeds up automatic update detection, adds retry backoff on failed
update checks, keeps the update pill inside a horizontal bar container when the
tab bar is hidden, and integrates the settings window while retaining the native
terminal frame.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/Cacharrito-1.0.7-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/cacharrito_1.0.7-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/cacharrito-1.0.7-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/Cacharrito-1.0.7-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/Cacharrito-1.0.7-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.7/SHA256SUMS)

## What's new since 1.0.6

- **Faster automatic update checks and backoff:** `rune-updater` now performs
  its first automatic check after 3 s (down from 10 s), retries failed checks
  after 5 min, 15 min and 60 min instead of waiting 6 h, resets the backoff on
  success, and checks immediately when automatic updates are re-enabled with no
  staged release.
- **Update pill bar layout:** when `tab-bar = "never"`, the fallback update
  pill now sits inside a horizontal `row()` bar container whose height is
  subtracted from the terminal viewport instead of sitting directly in the root
  column.
- **Settings window integration:** integrated settings window layout while
  retaining the native terminal frame.
- **Documentation:** added GitHub Sponsors and Ko-fi links, and recorded the
  updater auto-check and pill placement rules in `AGENTS.md`.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.7/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.7-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
