# Cacharrito 1.0.3

Cacharrito now has an RPM package for Fedora and openSUSE. The terminal itself
is unchanged since 1.0.2.

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/Cacharrito-1.0.3-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/cacharrito_1.0.3-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/cacharrito-1.0.3-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/Cacharrito-1.0.3-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/Cacharrito-1.0.3-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.3/SHA256SUMS)

## What's new since 1.0.2

- **Fedora and openSUSE:** there is now an `.rpm` package. It is not signed, so
  openSUSE needs an extra option:

  ```sh
  sudo dnf install ./cacharrito-1.0.3-1.x86_64.rpm                            # Fedora
  sudo zypper install --allow-unsigned-rpm ./cacharrito-1.0.3-1.x86_64.rpm    # openSUSE
  ```

- **License:** Cacharrito is now released under the MIT license.

The other downloads only change their number and license.

## Requirements

- **Windows:** Windows 11 x64 is the test target. The installer is unsigned
  (SmartScreen may warn) and installs per user without administrator
  access under `%LOCALAPPDATA%\Programs\cacharrito`.
- **Linux:** the artifacts are built on Ubuntu 22.04 (glibc 2.35 or later),
  plus a Vulkan driver and the libxkbcommon, libwayland, libxcb and
  libfontconfig runtime libraries. For source builds on Arch see
  [Building](https://github.com/javicordero/cacharrito/blob/v1.0.3/docs/BUILD.md).

## Verify the download

Linux: `sha256sum -c SHA256SUMS` after downloading the checksums file from
this release. Windows: `Get-FileHash .\Cacharrito-1.0.3-x64-setup.exe -Algorithm SHA256` and compare it with the matching line in
`SHA256SUMS`.
