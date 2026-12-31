# Cacharrito 1.0.9

Themes now show the secondary text colour written in their files.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito_1.0.9-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito-1.0.9-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/SHA256SUMS)

## What's new since 1.0.8

- **Theme colours fixed:** `text-muted` and `surface-hover` were ignored in theme files, so Cacharrito
  used calculated colours instead. Inactive tabs, hints, placeholders and shortcuts now use the
  colour of the theme and are easier to read in the three bundled themes.
- **Your own themes keep working:** the old spellings `text_muted` and `surface_hover` still load and
  print a deprecation warning. If a file has both spellings, the one with the hyphen wins.
- **Warnings for mistyped keys:** an unknown key under `[ui]` in a theme file is reported on stderr
  with its line, instead of being dropped silently.
- **Readable everywhere:** muted text keeps at least a 4.5:1 contrast on tabs, cards and focused
  settings rows, and the shortcut of the highlighted menu entry uses the main text colour.

The terminal, shortcuts and your configuration are unchanged.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.9/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.9-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
