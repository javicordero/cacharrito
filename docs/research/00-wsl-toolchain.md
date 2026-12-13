# 00. WSL2 toolchain for Linux builds and tests

Status: environment note. Platform: WSL2 distro `archlinux` (WSL 2, running as root) on a
Windows host. Purpose: compile and test the Linux side of Cacharrito without touching the host
Windows setup. WSLg is present (X11 plus an emulated Wayland server), but it is **not** a
substitute for validating against real KDE Plasma/Wayland on the target machine.

## TL;DR

1. Toolchain lives inside the existing `archlinux` WSL2 distro; no additional distribution
   was installed.
2. `rustup` + stable Rust, `gcc`, `pkgconf`, `git`; host target
   `x86_64-unknown-linux-gnu` (same architecture as the Pavilion).
3. `cargo new` + `cargo build` + `cargo test` + `cargo run` succeed in `/tmp`.
4. WSLg only proves the toolchain compiles and runs. KDE Plasma/Wayland behavior, input,
   fonts, scaling and GPU paths must still be validated on the real Arch install.
5. No performance numbers are claimed here: hardware benchmarks remain pending for the
   real Arch machine (Pavilion, i7-1255U, Iris Xe).

## Install commands

Executed inside WSL as root (`wsl -d archlinux -- bash <script>`), from the Windows host:

```sh
pacman -S --needed --noconfirm rustup gcc pkgconf git
rustup default stable
rustup component add rustfmt clippy
```

Notes:

- `rustup` was the only package actually installed; `gcc`, `pkgconf` and `git` were
  already up to date.
- If `/var/lib/pacman/db.lck` exists, first check `ps aux | grep [p]acman`. Another
  transaction may be running; wait for it to finish instead of deleting the lock.

## Resulting versions

| Tool | Version |
| --- | --- |
| rustc | 1.100.1 (20ddd0171 2026-11-25) |
| cargo | 1.100.1 (3acc79c0c 2026-11-05) |
| rustup | 1.29.3 (2026-11-11) |
| rustfmt | 1.11.0-stable (20ddd01716 2026-11-25) |
| clippy | 0.1.100 (20ddd01716 2026-11-25) |
| gcc | 16.2.1 20260810 |
| pkg-config (pkgconf) | 3.0.11 |
| git | 2.56.1 |

Pacman packages: `rustup 1.29.3-1`, `gcc 16.2.1+r23+gd564253eb6c8-1`,
`pkgconf 3.0.11-1`, `git 2.56.1-1`. Host target: `x86_64-unknown-linux-gnu`.

## Smoke test

```sh
cargo new /tmp/cacharrito-smoke
cd /tmp/cacharrito-smoke
cargo build   # finished in 0.25s, exit 0
cargo test    # 0 tests, ok, exit 0
cargo run     # Hello, world!, exit 0
```

The directory was removed afterwards.

## Limitations and pending work

- WSLg's Wayland server is an emulation rendered into Windows; it does not reproduce the
  KDE Plasma compositor, real input devices, HiDPI scaling, font setup or the Iris Xe GPU
  path. Rendering, keyboard/IME and clipboard behavior need a real test on the Pavilion.
- Benchmarks (startup time, VT throughput, frame latency, memory) must be measured on the
  real Arch Linux + KDE Plasma + Wayland machine, not in WSL.
