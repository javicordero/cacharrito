# Building Cacharrito

**Status:** the workspace builds on Windows MSVC with the pinned toolchain; the terminal
core, PTY/sessions, configuration and the Rune terminal surface are implemented, and the
workspace test suite passes on Windows. WSL2 Arch validation is pending. This document covers
the two development hosts and the target.

- Target: Arch Linux + KDE Plasma 6 + Wayland
- Development hosts: Windows 11 (MSVC) and WSL2 Arch (`archlinux` distro)

## Toolchain

| Item | Value |
|---|---|
| Rust | **1.99.1** (pinned by `rust-toolchain.toml`; Rune's pin) |
| Edition / resolver | 2024 / resolver 3 |
| Components | `rustfmt`, `clippy` |
| Rune | one git revision + matching `[patch.crates-io]` set; pinned at `037b027` (Q1 final confirmation pending) |
| Dependencies | locked by `Cargo.lock` (committed, canonical) |

`rustup` reads `rust-toolchain.toml` and installs 1.99.1 automatically when entering the repo.
Do not force another toolchain (the WSL distro default is 1.100.1; it is not the project pin).

## Windows 11 (development host)

Prerequisites:

- Windows 11 with the `x86_64-pc-windows-msvc` Rust target via rustup.
- Visual Studio Build Tools with the **Desktop development with C++** workload (MSVC linker
  and Windows SDK), plus git.
- `.cargo/config.toml` selects `rust-lld` for the MSVC target (same choice as Rune's own
  config).

Known host issue from the Rune build spike: **debug builds need a 64 MiB main-thread stack**
(the default 1 MiB PE stack overflows with `0xC00000FD` during GPU/first-frame work). Release
builds run with the default stack. `.cargo/config.toml` documents the linker flag but keeps it
**commented out** until it is verified end to end: uncomment
`rustflags = ["-C", "link-arg=/STACK:67108864"]` only after reproducing the overflow, then
rebuild and confirm the fix. See [TROUBLESHOOTING.md](TROUBLESHOOTING.md).

### Running on Windows (from source)

Since v0.1.0 there is a per-user Inno Setup installer in the GitHub release (unsigned, so
SmartScreen may warn; it installs under `%LOCALAPPDATA%\Programs\cacharrito` without
administrator access), and building from source remains supported. The release binary
(`target\release\cacharrito.exe` after `cargo build --release -p cacharrito`) is a single
executable you can also copy anywhere and run directly. No MSIX or signed package is
promised: choosing one needs a publisher/signing decision. See `packaging/README.md` for the
release artifacts.

In PowerShell, from the repository root:

```powershell
cargo check -p cacharrito-core -p cacharrito-config
cargo check -p cacharrito
cargo run -p cacharrito          # open the terminal window (debug build)
```

What a Windows user gets out of the box:

- **Default shell:** `pwsh` when found on `PATH` (otherwise the standard
  `%ProgramFiles%\PowerShell\7\pwsh.exe` install location), then Windows PowerShell
  (`%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`), then `%COMSPEC%` (`cmd`).
  Both PowerShells start with `-NoLogo` so the banner does not eat the first prompt.
  Override with `[general] shell` in `config.toml`; on Windows a quoted program path with
  spaces works, spelled with TOML literal strings so backslashes survive:
  `shell = 'C:\Program Files\PowerShell\7\pwsh.exe -NoLogo'`.
- **Config and state:** user config under `%APPDATA%\cacharrito\config.toml` (nothing is
  created on first run), last-directory state under
  `%LOCALAPPDATA%\cacharrito\state.toml`. Explicit `XDG_CONFIG_HOME` / `XDG_STATE_HOME` /
  `XDG_CACHE_HOME` values still win when set; system config/theme dirs exist on Windows
  only when `XDG_CONFIG_DIRS` / `XDG_DATA_DIRS` are set explicitly. See
  [CONFIG.md](CONFIG.md#windows-paths).
- **Font:** the configured `JetBrains Mono` is preferred; when it is not installed the grid
  falls back to Cascadia Mono, then Consolas, then Rune's system monospace. Install
  JetBrains Mono (or set `[font] family`) for the intended face.
- **Language:** `language = "auto"` resolves `LC_ALL` -> `LC_MESSAGES` -> `LANG`, which
  Windows does not set, so the UI starts in English. Set `language = "es"` explicitly for
  Spanish.
- **PTY:** ConPTY via `portable-pty`, with a Job Object that kills the shell tree when the
  tab closes. Resize, Ctrl+C and exit detection ride on ConPTY; anything ConPTY does not
  expose (Unix job control, signals such as SIGWINCH delivered to the child shell) is not
  available on Windows.
- **Shell integration:** the PowerShell OSC 7/133 snippet (prompt title, working-directory
  tracking, prompt marks) is part of the in-progress shell-plugin work and is **not in this
  tree yet**. Until it lands, new tabs inherit only the spawn directory and last-directory
  restore cannot see PowerShell `cd` commands. Do not copy a snippet from the main checkout
  by hand; it will arrive with that work.

#### Windows smoke checklist (run on a real Windows 11 machine)

GUI behaviour on Windows cannot be validated from Linux/WSL, so record these by hand:

1. `cargo check -p cacharrito-core -p cacharrito-config`, `cargo check -p cacharrito` and
   `cargo test -p cacharrito-config -p cacharrito-core` succeed in PowerShell.
2. `cargo run -p cacharrito` opens a window with a readable monospace grid (note which font
   rendered: JetBrains Mono, Cascadia Mono or Consolas) and a `pwsh`/`powershell` prompt.
3. Type in Spanish layout: AltGr characters (`@`, `€`, `[`, `]`, `{`, `}`), dead keys
   (`á`, `é`, `ñ`) and a composed accented word reach PowerShell intact.
4. Select text with the mouse, Ctrl+Shift+C, paste into Notepad. Copy in Notepad,
   Ctrl+Shift+V into the terminal. Right-click does **not** paste (by design); Alt+Space
   opens the Windows system menu, not a Cacharrito action.
5. Drag the window corner: text reflows with no ghosting and the shell prompt stays aligned;
   `PSReadLine` history (Up arrow) and Tab completion keep working after resize.
6. Ctrl+Shift+T/Ctrl+Shift+W and Ctrl+Tab cycle tabs; closing the last tab quits cleanly
   with no orphan `pwsh` process left in Task Manager.
7. Create `%APPDATA%\cacharrito\config.toml` with e.g. a font size change: the running
   window applies it without restart (hot reload). Confirm the state file appears under
   `%LOCALAPPDATA%\cacharrito\state.toml` after the working directory changes.
8. If the debug build crashes with `0xC00000FD`, follow the 64 MiB stack note above and
   record whether the linker flag fixed it.

## Arch Linux / WSL2

Inside the `archlinux` WSL distro (same for the real Arch machine):

```sh
sudo pacman -S --needed base-devel git rustup pkgconf \
  libxkbcommon wayland mesa vulkan-icd-loader fontconfig freetype2
rustup default stable
rustup component add rustfmt clippy
```

Notes:

- Build **on the Linux filesystem** (for example `~/src/cacharrito`), never on `/mnt/c`: crossing
  the Windows/Linux filesystem boundary is slow and breaks file watching.
- WSLg provides a Wayland socket, but it is **not KWin**. It can prove that the app starts;
  it proves nothing about Plasma, fractional scaling, IME, clipboard or performance.
- No `/dev/dri` in WSL: Vulkan runs through Mesa Dozen over D3D12 (with lavapipe as software
  fallback), which is not the target's GPU path.

## Rune dependency

Rune is consumed as a pinned git dependency:

- One revision for `rune` and `rune-kit`, plus the matching
  `[patch.crates-io]` entries. Forks and patches move together.
- `Cargo.lock` records the exact revision. The workspace pins
  `037b02768f45a04c81775a2c343dbeda7373f67f` (2026-12-12); Q1 (final confirmation of the
  revision and fork set) is still open with Javier.
- Never add `wgpu` as a direct dependency: use the version Rune already pins.
- Do not clone Rune inside the Cacharrito repository; Cargo fetches the pinned revision.

## Commands

From the repository root (both hosts):

```sh
# from the repository root
cargo check -p cacharrito-core -p cacharrito-config
cargo check -p cacharrito
cargo test --workspace
cargo fmt --all --check
cargo clippy -- -D warnings
cargo deny check

cargo run -p cacharrito          # open the terminal window
```

On Windows, use PowerShell with the same commands. On WSL, run them from the ext4 checkout,
never from `/mnt/c`. `cargo test --workspace`, `cargo fmt --all --check` and `cargo clippy`
pass on Windows MSVC today; the same run on WSL2 Arch is still pending.

## Expected build cost (reference, not Cacharrito numbers)

From the Rune build spike (`docs/research/16-rune-build-spike.md`), building Rune's minimal
`hello` example at the pinned revision:

| Host | Cold debug build | Release build | Peak RAM | `target/` |
|---|---|---|---|---|
| Windows MSVC | ~2m11s | ~6m17s | ~7-9 GB | ~6 GB |
| WSL2 Arch | ~2m18s | not measured | ~4.5 GiB | ~4.5 GB |

These are Rune example numbers, not Cacharrito benchmarks; Cacharrito's own build times and sizes are
unmeasured.

## Packaging and install

Release artifacts (.deb, per-user tarball, AppImage and the Windows installer) are built
by `.github/workflows/release.yml` from the scripts and templates in `packaging/`; see
`packaging/README.md`. The M11 skeleton also exists: `packaging/arch/PKGBUILD`, desktop
entry, icons, terminfo, shell integration and the install/uninstall scripts. The PKGBUILD
is an **unpublished, unvalidated template** (`sha256sums=('SKIP')`, dependencies still to
be derived, `pkgver` tracks the workspace version `1.0.0`); validate it with `makepkg --printsrcinfo`, `namcap`
and a clean chroot build in WSL Arch before publishing. Do not install it as-is.

## Pending

- [x] M0 workspace scaffold (Rune pinned at `037b027`; Q1 final confirmation pending).
- [ ] Verify the Windows debug stack fix end to end.
- [ ] Build and run on the real Arch + KDE Plasma + Wayland machine (WSLg is not enough).
- [ ] Measure build time and binary size for Cacharrito itself.