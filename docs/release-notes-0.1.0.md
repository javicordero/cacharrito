# Cacharrito 0.1.0

First public release of Cacharrito. It is still pre-alpha (0.1.0, not 1.0):
the product target is Arch Linux + KDE Plasma 6 + Wayland, and validation on
the real target machine is still pending. Windows 11 builds come from the
same source and are installed with the per-user installer below.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/cacharrito_0.1.0-1_amd64.deb) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/Cacharrito-0.1.0-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v0.1.0/SHA256SUMS)

## What's included

- A native terminal over a real PTY: your shell runs inside Cacharrito and
  the keys its line editor expects are forwarded to it.
- Tabs (open, switch, close, rename), split panes, scrollback search,
  OSC 8 and plain-text links, bundled themes and the Settings panel over
  the validated TOML configuration.
- Last-working-directory restore, shell integration snippets for bash,
  zsh, fish and pwsh, and signed in-app updates on managed installs (the
  Windows installer and the Linux per-user tarball). The .deb updates with
  your package manager; the AppImage by downloading the new file.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** artifacts are built on Ubuntu 24.04, so glibc 2.39 or later is
  required, plus a Vulkan driver and the libxkbcommon, libwayland, libxcb
  and libfontconfig runtime libraries. For source builds on Arch, see
  [Building](https://github.com/javicordero/cacharrito/blob/v0.1.0/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-0.1.0-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.

## Known limits

- Pre-alpha: the full target-machine validation (Arch + KDE Plasma +
  Wayland) and the complete Windows GUI smoke checklist are still pending;
  see the checklist in
  [Building](https://github.com/javicordero/cacharrito/blob/v0.1.0/docs/BUILD.md).
- No license has been decided yet (upstream Q2) and this release ships no
  LICENSE file; see the Privacy section of the
  [README](https://github.com/javicordero/cacharrito/blob/v0.1.0/README.md).
