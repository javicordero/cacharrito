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

The M11 skeleton exists: `packaging/arch/PKGBUILD`, desktop entry, icons, terminfo,
shell integration and the install/uninstall scripts. The PKGBUILD is an **unpublished,
unvalidated template** (`sha256sums=('SKIP')`, dependencies still to be derived, `pkgver`
tracks the workspace version `0.0.1`); validate it with `makepkg --printsrcinfo`, `namcap`
and a clean chroot build in WSL Arch before publishing. Do not install it as-is.

## Pending

- [x] M0 workspace scaffold (Rune pinned at `037b027`; Q1 final confirmation pending).
- [ ] Verify the Windows debug stack fix end to end.
- [ ] Build and run on the real Arch + KDE Plasma + Wayland machine (WSLg is not enough).
- [ ] Measure build time and binary size for Cacharrito itself.