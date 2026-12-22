# Cacharrito 1.0.0

First stable release of Cacharrito, after the 0.1.0 preview. Cacharrito is a
native terminal emulator for Linux and Windows built with Rust and Rune: your
real shell runs in a PTY behind Cacharrito's own terminal surface, with tabs,
split panes, scrollback search, links, themes and a settings window over the
validated TOML configuration.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.0/Cacharrito-1.0.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.0/cacharrito_1.0.0-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.0/Cacharrito-1.0.0-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.0/Cacharrito-1.0.0-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.0/SHA256SUMS)

## What's new since 0.1.0

- Settings opens as a separate window built on the shared `rune-settings`
  component set; it edits the same validated TOML configuration and applies
  changes immediately.
- Right-click context menus in the terminal (copy, paste, select all, search,
  split, close pane) and on tabs (rename, close).
- The release tooling was streamlined, including a candidate-promotion flow for
  verified release artifacts.

## What's included

- A native terminal over a real PTY: your shell runs inside Cacharrito and
  the keys its line editor expects are forwarded to it.
- Tabs (open, switch, close, rename), split panes, scrollback search,
  OSC 8 and plain-text links, bundled themes and the Settings window over
  the validated TOML configuration.
- Last-working-directory restore, shell integration snippets for bash,
  zsh, fish and pwsh, and signed in-app updates on managed installs (the
  Windows installer and the Linux per-user tarball). The .deb updates with
  your package manager; the AppImage by downloading the new file.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Arch Linux (glibc 2.44 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.0/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.0-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.

## Known limits

- The full target-machine validation (Arch + KDE Plasma + Wayland) and the
  complete Windows GUI smoke checklist are still pending; see the checklist in
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.0/docs/BUILD.md).
- No license has been decided yet (upstream Q2) and this release ships no
  LICENSE file; see the Privacy section of the
  [README](https://github.com/javicordero/cacharrito/blob/v1.0.0/README.md).
- The Rune revision is still provisional (upstream Q1).
- The signed updater manifests for this release are not published, so installs
  of 0.1.0 cannot use in-app updates to reach 1.0.0. Managed installs of 1.0.0
  can still receive later signed updates.
