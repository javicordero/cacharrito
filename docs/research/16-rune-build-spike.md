# 16 · Rune build spike: can Rune be built and run on this host?

Status: build/runtime spike, executed. Platform of record: Windows 11 host with WSL2
`archlinux`. Target platform stays Arch Linux + KDE Plasma + Wayland. This note answers one
question only: does Rune build and start on the development host, and at what cost.

Rune checkout: [anomalyco/rune](https://github.com/anomalyco/rune) at commit
`037b02768f45a04c81775a2c343dbeda7373f67f` (2026-12-12), shallow clone (`git clone --depth 1`),
MIT. Local clone: `C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-build`
(never inside the Cacharrito repo). `rust-toolchain.toml` pins Rust `1.99.1`.

## TL;DR

1. **Both hosts build Rune.** `cargo check -p hello` and `cargo build -p hello` succeed on
   Windows MSVC, and `cargo build -p hello` succeeds inside WSL2 Arch Linux.
2. **Both hosts run Rune.** Headless `--snap` renders a PNG on Windows (DX12, RTX 4080 SUPER)
   and in WSL2 (Vulkan via Mesa Dozen over D3D12). Under WSLg the windowed app creates a
   Wayland `xdg_toplevel` and keeps its event loop alive.
3. **Windows debug builds need a bigger main-thread stack.** The default 1 MiB PE stack
   overflows during GPU/first-frame work (`0xC00000FD`). With a 64 MiB stack reserve the same
   binary renders fine. The release binary runs with the default stack. Linux is unaffected
   (8 MiB main-thread stack).
4. Cost on this host: ~2.2 min for a cold debug `cargo build -p hello` per platform, 6m17s
   for the Windows release build, ~6-9 GB peak RAM on Windows, ~4.5 GiB peak in WSL,
   4.5-6 GB of `target/` per platform.
5. **Not validated:** anything about real KDE Plasma/Wayland on the target machine
   (compositor, GPU driver, input, fonts, scaling).

## Environment

| Item | Value |
| --- | --- |
| Host OS | Windows 11 Pro 10.0.26300 |
| CPU | AMD Ryzen 7 7800X3D, 8C/16T |
| RAM | 32 GB |
| GPUs | NVIDIA GeForce RTX 4080 SUPER (driver 32.0.16.1088), AMD Radeon iGPU |
| Windows toolchain | rustup 1.29.3, Rust `1.99.1-x86_64-pc-windows-msvc` (repo pin; host default is stable 1.100.1), cargo 1.99.1 |
| Windows linker | `rust-lld` (set by Rune's `.cargo/config.toml` for the MSVC target) |
| WSL distro | `archlinux`, WSL2, running as root, kernel 6.6.87.1-microsoft-standard-WSL2 |
| WSL toolchain | Rust `1.99.1-x86_64-unknown-linux-gnu` auto-installed by rustup from the repo pin (distro default: rustc/cargo 1.100.1), gcc 16.2.1, git 2.56.1 |
| WSL resources | 16 CPUs, ~15 GiB RAM, 937 GB free on ext4 |
| WSL graphics | WSLg: `DISPLAY=:0`, `WAYLAND_DISPLAY=wayland-0`, `XDG_RUNTIME_DIR=/run/user/0`; no `/dev/dri` |
| WSL Vulkan | `vulkan-icd-loader 1.4.363.0`, `vulkan-swrast` (lavapipe) and `vulkan-dzn` (Mesa Dozen over D3D12) |

## Minimal app: `examples/hello`

`examples/hello` is the smallest app in the repo: one state struct, one `view`, one switch.
Its `Cargo.toml` depends on `rune = { workspace = true, default-features = true }`; nothing else.
Documented commands (README and `examples/README.md`):

```sh
cargo run -p hello                          # opens a window
cargo run -p hello -- --snap hello.png --scene on   # headless PNG
```

The workspace has dozens of members (crates, theme, examples). `default-members` excludes the
examples, so `-p hello` is the cheapest documented target and never builds the whole workspace.

## Windows MSVC

```powershell
cd C:\Users\Usuario\AppData\Local\Temp\opencode\research\rune-build
cargo check -p hello
cargo build -p hello
```

| Step | Wall time | Peak working set (sampled) | Result |
| --- | --- | --- | --- |
| `cargo check -p hello` (cold) | 141 s (cargo: 2m20s) | 6.3 GB | exit 0 |
| `cargo check -p hello` (warm) | 3.2 s | - | exit 0 |
| `cargo build -p hello` | 132.7 s (cargo: 2m11s) | 7.0 GB | exit 0 |
| `cargo build -p hello --release` | 380.8 s (cargo: 6m17s) | 8.8 GB | exit 0 |

Artifacts: `target\debug\hello.exe` 85,608,448 B (81.6 MiB) plus `hello.pdb` 297 MB;
`target\release\hello.exe` 38.6 MB plus `hello.pdb` 12.3 MB;
the `target/` directory reached 5.97 GB after the debug check and build.

Headless run with the stock binary:

```powershell
.\target\debug\hello.exe --snap target\hello.png --scene on
# thread 'main' has overflowed its stack
# exit -1073741571 (0xC00000FD)
```

`--help` and `--list-scenes` work with the default stack; the overflow happens ~5.5 s in,
during GPU device/first-frame work. The PE header requests a 1 MiB stack reserve, and Windows
debug frames are large. Workaround verified: patch `SizeOfStackReserve` in the PE optional
header to 64 MiB on a copy of the exe (the build-system equivalent is the linker flag
`/STACK:67108864`, e.g. `RUSTFLAGS="-C link-arg=/STACK:67108864"`; rust-lld's lld-link help
lists `/stack:<value>`, but that flag path was not exercised end-to-end in this spike):

```powershell
# copy hello.exe -> hello-bigstack.exe, set SizeOfStackReserve = 64 MiB, SizeOfStackCommit = 1 MiB
.\target\debug\hello-bigstack.exe --snap target\hello.png --scene on
# rune: GPU "NVIDIA GeForce RTX 4080 SUPER" (wgpu; Dx12, DiscreteGpu, ...)
# rune: 1 frames at 60 fps, gpu init 1067.1 ms, first frame 26.50 ms, ...
# exit 0, target\hello.png written (5956 B)
```

So the framework itself runs on this Windows host on the RTX 4080 SUPER through DX12; only the
default main-thread stack size blocks a debug build.

The release binary opened its window and stayed alive for over two minutes with the default
1 MiB stack (no overflow), until it was killed. It did not honour `--snap`: release builds only
include the headless CLI with Rune's `tooling` feature (see `examples/README.md`), so the
`--snap` argument was ignored and the app ran windowed. A release headless snap would need
`--features rune/tooling` and was not tested.

## WSL2 Arch Linux

The checkout was copied to `~/rune-build` (ext4) with `.git` and `target` excluded, so the
build does not run on `/mnt/c`:

```sh
wsl -d archlinux
cd ~/rune-build
/usr/bin/time -v cargo build -p hello
```

The only package installed for this spike was GNU `time` for measurement
(`pacman -S --noconfirm --needed time`). Everything Rune needs was already present:
`libxkbcommon 1.13.3`, `wayland 1.26.0`, `mesa 26.3.1`, `vulkan-icd-loader`,
`vulkan-swrast`, `vulkan-dzn`, `fontconfig`, `freetype2`. Rune's README lists
`pacman -S libxkbcommon wayland` for the runtime libraries; both were already installed.

| Metric | Value |
| --- | --- |
| Result | exit 0 |
| Wall time | 2:18.07 |
| User / system CPU | 405.9 s / 131.5 s (parallel over 16 CPUs) |
| Maximum resident set size | 4,736,528 KB (~4.52 GiB) |
| Binary | `target/debug/hello` 327,549,112 B (312 MiB, debug info included) |
| `target/` size | 4.5 GB |

Headless run:

```sh
./target/debug/hello --snap /tmp/hello-wsl.png --scene on
# WARNING: dzn is not a conformant Vulkan implementation, testing use only.
# rune: 1 frames at 60 fps, gpu init 584.3 ms, first frame 463.58 ms, ...
# exit 0 in ~1.2 s; /tmp/hello-wsl.png = 640x400 RGBA PNG, 5902 B
```

Vulkan in WSL is Mesa Dozen over D3D12 (`vulkaninfo` reports
`Microsoft Direct3D12 (NVIDIA GeForce RTX 4080 SUPER)`, driver `Dozen 26.3.1`), with lavapipe
as the software fallback. There is no `/dev/dri`; this is not the target's GPU path.

Windowed run under WSLg:

```sh
timeout 6 ./target/debug/hello
# exit 124 (still running when timeout killed it), no panic
WAYLAND_DEBUG=1 timeout 5 ./target/debug/hello 2>&1 | grep -oE 'xdg_surface|xdg_toplevel|wl_surface' | sort | uniq -c
#   8 xdg_surface, 6 xdg_toplevel, 87 wl_surface protocol messages
```

The Wayland trace proves a surface and an `xdg_toplevel` were created on WSLg's Wayland
compositor and the event loop stayed alive. The window was not visually inspected.

## Verified vs assumed

Verified:

- Rune builds and links on Windows MSVC and WSL2 Arch Linux at the pinned commit.
- Headless GPU rendering works on both (DX12 on Windows, Dozen/Vulkan in WSL).
- A windowed app starts under WSLg Wayland (surface + xdg_toplevel + live event loop).
- Windows debug binaries overflow the default 1 MiB stack; a 64 MiB reserve fixes it,
  while the release binary runs windowed with the default stack.
- WSL2 builds and runs both headless and windowed (WSLg Wayland) without extra system packages.

Assumed or untested:

- Release headless capture on Windows (`--features rune/tooling`); the release binary was
  only observed running windowed with the default stack.
- Real KDE Plasma/Wayland on the target machine: compositor quirks, actual Vulkan driver,
  input/IME, fonts, HiDPI scaling, and the AMD/Intel GPU path are all unvalidated.
- Long-run stability and performance; only one frame was captured headless.

## Viability conclusion

Rune is viable as Cacharrito's UI framework on this development host: it compiles and runs on both
the Windows host and the WSL2 Arch environment, with WSLg standing in for a Wayland session.
The one host-specific blocker is the Windows debug stack size, which has a known linker-level
fix. What remains is validation on the real target (Arch Linux + KDE Plasma + Wayland) and a
decision on how Cacharrito sets the Windows stack reserve for debug builds.
