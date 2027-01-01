<h1 align="center">Cacharrito</h1>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/terminal-dark.png">
    <img src="docs/assets/terminal.png" alt="Cacharrito" width="72">
  </picture>
</p>

<p align="center"><strong>Suggestions as you type. Multiple terminals in one tab.</strong></p>

<p align="center">Native terminal for Linux and Windows · Project #002 in <em>My PC, My Software</em></p>

<p align="center">
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v1.0.9"><img alt="Linux · 1.0.9" src="https://img.shields.io/badge/Linux-1.0.9-23764A?style=flat-square&amp;labelColor=202025&amp;logo=linux&amp;logoColor=8FE0A5"></a>
  <a href="https://github.com/javicordero/cacharrito/releases/tag/v1.0.9"><img alt="Windows x64 · 1.0.9" src="https://img.shields.io/badge/Windows_x64-1.0.9-23764A?style=flat-square&amp;labelColor=202025&amp;logo=data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCI%2BPHBhdGggZmlsbD0iIzhGRTBBNSIgZD0iTTAgMy40NDkgNy43NSAyLjF2OS40NTFIME0xMC45NDkgOS42MDIgMjQgMHYxMS40SDEwLjk0OU0wIDEyLjZoNy43NXY5LjQ1MUwwIDIwLjY5OU0xMC45NDkgMTIuNkgyNFYyNGwtMTMuMDUxLTEuNjAxIi8%2BPC9zdmc%2B"></a>
  <a href="Cargo.toml"><img alt="Rust + Rune" src="https://img.shields.io/badge/Rust-Rune-23764A?style=flat-square&amp;labelColor=202025&amp;logo=rust&amp;logoColor=8FE0A5"></a><br>
  <a href="https://x.com/javicordero_dev"><img alt="X: @javicordero_dev" src="https://img.shields.io/badge/-@javicordero__dev-23764A?style=flat-square&amp;labelColor=202025&amp;logo=x&amp;logoColor=8FE0A5"></a>
</p>

<p align="center">
  <strong>Enjoying Cacharrito?</strong><br>
  <a href="https://ko-fi.com/javicordero"><img alt="Support development on Ko-fi" src="https://img.shields.io/badge/Support%20development%20on%20Ko--fi-23764A?style=flat&amp;logo=ko-fi&amp;logoColor=white" height="26"></a>
</p>

<p align="center"><b>English</b> · <a href="README.es.md">Español</a></p>

<p align="center">
  <a href="#features">Features</a> · <a href="#my-pc-my-software">The project</a> · <a href="#download-cacharrito-109">Download</a> · <a href="#install-with-ai">Install with AI</a> · <a href="https://github.com/javicordero/cacharrito/releases/tag/v1.0.9">Manual installation</a>
  · <a href="#shortcuts">Shortcuts</a> · <a href="#privacy-and-documentation">Documentation</a>
</p>

[![Cacharrito in action: accepting a suggestion, splitting one tab into four terminals and finding a needle among noodles](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002.webp)](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002.mp4)

[Download the video with sound](https://raw.githubusercontent.com/javicordero/cacharrito/main/Cacharrito-002.mp4) · 0:29 · MP4 · 1080p60 · 18 MB

## Features

<table>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/suggestions.webp" alt="Typing two letters, accepting the git log --oneline --graph --all suggestion with Right arrow and running it"><br><b>Suggestions as you type</b><br>Your real shell in a PTY suggests commands as you type; Cacharrito forwards the keys and paints the result (<a href="assets/shell-integration/README.md">ble.sh / pwsh notes</a>).</td>
    <td width="50%" valign="top"><img src="docs/assets/features/splits.webp" alt="Splitting one tab into four terminals running an ASCII donut, train, fish tank and bonfire"><br><b>One tab, multiple terminals</b><br>Split with <code>Ctrl+Shift+Enter</code>, resize by dragging the divider and jump focus with <code>F6</code> / <code>Shift+F6</code>.</td>
  </tr>
  <tr>
    <td width="50%" valign="top"><img src="docs/assets/features/search.webp" alt="Searching with Ctrl+Shift+F for the word needle on a screen full of noodles"><br><b>Search the terminal</b><br>Press <code>Ctrl+Shift+F</code> to search the scrollback. <code>Enter</code> and <code>Shift+Enter</code> step through matches; <code>Esc</code> closes search.</td>
    <td width="50%" valign="top"><img src="docs/assets/features/links.webp" alt="Opening a photo of the Earth by Ctrl+clicking its path in the terminal"><br><b>Files and links</b><br><code>Ctrl+click</code> opens OSC 8 links, <code>http://</code>/<code>https://</code> and <code>file://</code> URLs, and local paths. Other schemes are never opened.</td>
  </tr>
  <tr>
    <td colspan="2" align="center" valign="top"><img src="docs/assets/features/resume.webp" width="420" alt="Closing the window in the my-site folder and reopening it in that same folder"><br><b>Pick up where you left off</b><br>Reopens in the last working directory you used. Pass <code>--working-directory DIR</code> to override it for one launch.</td>
  </tr>
</table>

- **Tabs, themes and settings**: open, switch, close and rename tabs. Pick Cacharrito dark, Ember Dark or Ember Light, and edit TOML settings with `Ctrl+Comma` (`Ctrl+Shift+Comma` reloads).

Drag over output to select it, `Ctrl+Shift+C` copies and `Ctrl+Shift+V` pastes. The wheel or `Shift+PageUp` / `Shift+PageDown` scrolls history, `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` changes font size and `F11` toggles fullscreen. Right-click the terminal or a tab for the context menu.

![Cacharrito in the dark theme, with the build, cacharrito and logs tabs open](docs/assets/app-tabs-dark-0.1.0.png)

## My PC, My Software

<p align="center"><a href="https://mypcmysoftware.com/en/"><img src="docs/assets/mypc-suite.webp" width="100%" alt="My PC My Software: a vintage computer typing 4 8 15 16 23 42 on its screen"></a></p>

Cacharrito is project **#002** in **My PC, My Software**.

The other projects:

- **#001** [Capturador](https://github.com/javicordero/capturador): Batch screenshots.
- **#003** [Marco](https://github.com/javicordero/marco): Image viewer that lets you copy text from a photo.
- **#004** [Cajonera](https://github.com/javicordero/cajonera): File manager for Linux and Windows.

Here’s the story:

I wanted to build something, but I couldn’t decide what. Then I thought: why not everything?

I started with a bare Arch Linux install and began building every app I needed.

[Explore My PC, My Software →](https://mypcmysoftware.com/en/)

## Download Cacharrito 1.0.9

Cacharrito 1.0.9. Linux artifacts are built on Ubuntu 22.04 (glibc 2.35 or later); the product target is Arch Linux + KDE Plasma 6 + Wayland. On Windows 11 the installer is unsigned, so SmartScreen may warn. Free signing through SignPath Foundation is being requested: [Code signing policy](docs/code-signing-policy.md).

| Platform | Direct download |
| --- | --- |
| Windows x64 | [Installer (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x64-setup.exe) |
| Debian / Ubuntu amd64 | [Package (.deb)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito_1.0.9-1_amd64.deb) |
| Fedora / openSUSE x86_64 | [Package (.rpm)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/cacharrito-1.0.9-1.x86_64.rpm) |
| Linux x86_64 | [Per-user install (.tar.gz)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.tar.gz) |
| Linux x86_64 | [AppImage](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x86_64.AppImage) |

[SHA256SUMS](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/SHA256SUMS) · [Release notes](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9)

The tarball and the Windows installer are managed installs: they can check for signed updates in the app. The .deb and .rpm update by installing the new package and the AppImage with AppImageUpdate or by downloading the new file; your configuration is kept in every case.

## Install with AI

To build from source on Linux, paste this into an agent with terminal access. The repository is public (v1.0.9); Linux installation is not validated on the target machine yet.

```text
Build and install Cacharrito for my Linux user from the public
repository https://github.com/javicordero/cacharrito (v1.0.9).
Install the Arch dependencies listed in docs/BUILD.md: base-devel,
git, rustup, pkgconf, libxkbcommon, wayland, mesa,
vulkan-icd-loader, fontconfig, freetype2. Ask before using sudo.
Clone the repository if needed and, from its root, stop if any
step fails:
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
Verify the executable and launcher:
test -x ~/.local/bin/cacharrito
test -f ~/.local/share/applications/io.github.javicordero.Cacharrito.desktop
Tell me how to launch it or what is missing.
```

## Manual installation

### Windows x64

[Download v1.0.9 (.exe)](https://github.com/javicordero/cacharrito/releases/download/v1.0.9/Cacharrito-1.0.9-x64-setup.exe) and check the [SHA-256 checksum and installation notes](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9) before running the unsigned installer. It installs per user, without administrator access, under `%LOCALAPPDATA%\Programs\cacharrito`; open Cacharrito from Start. Windows 11 is the test target. Managed installs can check for signed updates in the app (Settings).

<details>
<summary>Build the latest Windows version from source</summary>

Install Git, Rust for `x86_64-pc-windows-msvc`, Visual Studio Build Tools with the C++ workload and the Windows SDK. Then, from the repository root:

```powershell
git clone https://github.com/javicordero/cacharrito.git
cd cacharrito
cargo build --release -p cacharrito
.\target\release\cacharrito.exe
```

Debug builds with `cargo run -p cacharrito` may need a 64 MiB main-thread stack; see [docs/BUILD.md](docs/BUILD.md) and [docs/TROUBLESHOOTING.md](docs/TROUBLESHOOTING.md).

</details>

### Arch Linux / WSL2 Arch

Download the [v1.0.9 Linux artifacts](https://github.com/javicordero/cacharrito/releases/tag/v1.0.9) (built on Ubuntu 22.04, glibc 2.35 or newer):

```bash
# Per-user tarball, no root:
tar -xzf Cacharrito-1.0.9-x86_64.tar.gz
PREFIX="$HOME/.local" bash Cacharrito-1.0.9-x86_64/install.sh
~/.local/bin/cacharrito

# Or Debian/Ubuntu package:
sudo apt install ./cacharrito_1.0.9-1_amd64.deb
cacharrito

# Or Fedora / openSUSE package (not signed):
sudo dnf install ./cacharrito-1.0.9-1.x86_64.rpm
sudo zypper install --allow-unsigned-rpm ./cacharrito-1.0.9-1.x86_64.rpm
cacharrito

# Or the AppImage (no install; it does not use the built-in updater):
chmod +x Cacharrito-1.0.9-x86_64.AppImage
./Cacharrito-1.0.9-x86_64.AppImage
```

To build from source instead, install the dependencies from [docs/BUILD.md](docs/BUILD.md) and build on the Linux
filesystem (for example `~/src/cacharrito`), **never on `/mnt/c`**. From the repository root:

```sh
cargo build --release -p cacharrito
PREFIX="$HOME/.local" bash scripts/install.sh
~/.local/bin/cacharrito
```

`scripts/install.sh` writes the binary, desktop entry, icons, terminfo and shell snippets
under `~/.local`; it never touches your Cacharrito configuration. To try the app without
installing it, run `cargo run -p cacharrito`, type `pwd` and press Enter.

<details>
<summary>Uninstall</summary>

`PREFIX="$HOME/.local" bash scripts/uninstall.sh` removes exactly the files installed by
`install.sh`. Your configuration in `~/.config/cacharrito` and your shell rc files stay untouched.

</details>

### Arch package

`packaging/arch/PKGBUILD` is an unpublished, unvalidated template. Do not install it as-is;
see [packaging/arch/README.md](packaging/arch/README.md).

## Shortcuts

Defaults, remappable in `config.toml`:

| Action | Default shortcut |
| --- | --- |
| Select text | Drag |
| Copy the selection | `Ctrl+Shift+C` |
| Paste | `Ctrl+Shift+V` |
| Open the link under the cursor | `Ctrl+click` |
| Split pane to the right | `Ctrl+Shift+Enter` |
| Close pane | `Ctrl+Shift+Backspace` |
| Next / previous pane | `F6` / `Shift+F6` |
| Search the scrollback | `Ctrl+Shift+F` |
| Browse history | Wheel, `Shift+PageUp` / `Shift+PageDown` |
| Toggle fullscreen | `F11` |
| Larger / smaller / default font | `Ctrl+Plus` / `Ctrl+Minus` / `Ctrl+0` |
| Reload configuration | `Ctrl+Shift+Comma` |
| Settings | `Ctrl+Comma` or the gear button |
| New tab | `Ctrl+Shift+T` |
| Close tab | `Ctrl+Shift+W` |
| Next / previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab`, `Ctrl+PageDown` / `Ctrl+PageUp` |
| Quit | `Ctrl+Shift+Q` |

Tabs can also be clicked, closed with the tab's × button or a middle click, created with
the `+` button, and renamed by hand with a double-click (runtime-only; restarting the
app forgets manual names). Unbound keys go to the shell, and on KDE/Wayland the compositor may grab a
combination first. See [docs/KEYBINDINGS.md](docs/KEYBINDINGS.md).

## Privacy and documentation

On Windows, Cacharrito remembers the last local folder automatically in interactive PowerShell and `cmd.exe`.
See [Windows usage](docs/USAGE.md#windows) for details and how to disable it.

Your configuration lives in `~/.config/cacharrito/config.toml` and the last working directory
in `$XDG_STATE_HOME/cacharrito/state.toml`; nothing is created on first run. The optional
[shell-integration snippets](assets/shell-integration/README.md) for bash, zsh, fish and pwsh
report the current directory (OSC 7) and a clean folder or running-command tab title; on Linux
the foreground process's directory (`/proc`) is used as well. The `cacharrito` terminfo entry
ships with the repository, but the UI still exports `TERM=xterm-256color`. The tab bar hides
with one tab (`tab-bar = "auto"`); `always` and `never` are also available. A command palette
is not in the UI yet. Updates are only driven from managed installs (the Windows installer and the per-user
tarball); the .deb and .rpm update by installing the new package, the AppImage by replacing the file,
and source builds with `git pull` instead of showing a dead control.

**License:** [MIT](LICENSE).
Third-party projects studied or used keep their own licenses.

Built with [Rune](https://github.com/anomalyco/rune) by Anomaly (MIT), which Cacharrito does
not replace. Rust libraries used: `alacritty_terminal` (Apache-2.0), `portable-pty`,
`unicode-width`, `unicode-segmentation`, `serde`, `toml`, `toml_edit`, `thiserror`, `bitflags`
and `log`. Terminals studied as references: Alacritty, kitty, Ghostty, WezTerm, Rio, foot and
Konsole. No source code was copied from these projects; see `docs/research/` for the notes.

[All documentation](docs/README.md) · [Usage](docs/USAGE.md) · [Configuration](docs/CONFIG.md) · [Keybindings](docs/KEYBINDINGS.md) · [Building](docs/BUILD.md) · [Architecture](docs/ARCHITECTURE.md) · [Plan](docs/PLAN.md) · [Benchmarks](docs/BENCHMARKS.md) · [Code signing policy](docs/code-signing-policy.md)

---

<p align="center"><a href="https://github.com/javicordero"><strong>Javier Cordero</strong></a> · <a href="https://x.com/javicordero_dev">X</a> · <a href="https://www.linkedin.com/in/javier-cordero-toscano/\">LinkedIn</a></p>
