# Troubleshooting

**Status:** the core, PTY/sessions, configuration and the Rune terminal surface are
implemented (M1-M5, M8; M2/M3 acceptance suites still pending), so entries mix
development-environment issues with expected behaviour. Each item is labelled **verified** (reproduced in the research/spikes or by a
test) or **expected** (predicted from the architecture, not yet reproduced in Cacharrito).

## Nothing builds

**Symptom:** `cargo build` fails before compiling Cacharrito.
**Cause:** wrong working directory, a toolchain that is not the project pin, or Cargo cannot
fetch the Rune git dependency.
**Fix:** run from the repository root; `rustup show` must select 1.99.1 (see below); make sure
git and network access to `github.com/anomalyco/rune` work. See [BUILD.md](BUILD.md).

## Toolchain

**Symptom:** `rustc --version` shows 1.100.1 instead of the project's 1.99.1.
**Cause:** the distro/host default toolchain.
**Fix:** run `rustup show` inside the repo; `rustup` reads `rust-toolchain.toml` and installs
1.99.1 automatically. Do not override it with `rustup override`. *(verified in the Rune spike)*

## Windows

**Symptom:** a debug build crashes with `0xC00000FD` ("thread 'main' has overflowed its
stack") during GPU/first-frame work.
**Cause:** the default 1 MiB PE main-thread stack is too small for Rune debug builds.
**Fix:** the 64 MiB stack flag is documented but **commented out** in `.cargo/config.toml`
(`rustflags = ["-C", "link-arg=/STACK:67108864"]`). Uncomment it only after reproducing the
overflow, then rebuild and verify the fix; release builds are not affected. See
[BUILD.md](BUILD.md). *(verified in the Rune build spike)*

**Symptom:** `rust-lld` or MSVC linker errors.
**Cause:** missing Visual Studio Build Tools / Windows SDK.
**Fix:** install the "Desktop development with C++" workload and use the
`x86_64-pc-windows-msvc` toolchain. *(expected)*

## WSL2 / Arch

**Symptom:** builds are extremely slow or the config watcher behaves oddly.
**Cause:** the checkout lives on `/mnt/c`.
**Fix:** clone/copy to the Linux filesystem (for example `~/src/cacharrito`) and build there.
*(verified in the Rune spike)*

**Symptom:** `vulkaninfo` warm-up or the app prints "dzn is not a conformant Vulkan
implementation".
**Cause:** WSL has no `/dev/dri`; Vulkan runs through Mesa Dozen over D3D12, with lavapipe as
fallback.
**Fix:** none needed for development; treat it as testing-only. It is not the target's GPU
path. *(verified in the Rune spike)*

**Symptom:** the window looks wrong or input/fonts/scale are off under WSLg.
**Cause:** WSLg is an emulated Wayland server, not KWin.
**Fix:** validate these on the real Arch + KDE Plasma machine; do not file them as Cacharrito bugs
from WSLg alone. *(verified limitation)*

**Symptom:** missing `libxkbcommon` / `wayland` / Vulkan libraries.
**Fix:**
`sudo pacman -S --needed libxkbcommon wayland mesa vulkan-icd-loader fontconfig freetype2`.
*(verified in the Rune spike environment)*

**Symptom:** `pacman` refuses to run because `/var/lib/pacman/db.lck` exists.
**Fix:** check `ps aux | grep [p]acman` first; wait if another transaction is running. Do not
delete the lock blindly. *(from research 00)*

## Rune and dependencies

**Symptom:** duplicate `wgpu`/`vte`/`winit` or a patch mismatch.
**Cause:** a second version was added, or the Rune revision and `[patch.crates-io]` set do not
match.
**Fix:** use one Rune revision plus matching patches, keep `Cargo.lock` committed, inspect with
`cargo tree -d`. Never add `wgpu` directly. Rune is pinned to `037b027` (Q1 final
confirmation pending); `Cargo.lock` records the resolved revision. *(expected)*

## Configuration

**Symptom:** a config reload is rejected.
**Cause:** invalid TOML or a semantic error.
**Fix:** `cacharrito-config`'s `HotReload` keeps the last-known-good config and exposes the
diagnostics banner (`file:line:column`); the Rune UI does not draw that banner yet and hot
reload is not wired into it. The `--check-config` CLI flag is planned. Unknown keys are only
warnings. *(config side implemented and tested; UI side planned)*

## Terminal behaviour

**Symptom:** `TERM=cacharrito` is unknown inside the terminal.
**Cause:** the `cacharrito` terminfo entry is not installed, and the UI still exports
`TERM=xterm-256color` while that wiring is pending.
**Fix:** install the terminfo entry from `assets/terminfo` (M11); `TERM_PROGRAM=cacharrito` is
already set. *(expected)*

**Symptom:** a shortcut never reaches Cacharrito.
**Cause:** KWin grabbed it first.
**Fix:** check System Settings → Shortcuts and rebind either side. See
[KEYBINDINGS.md](KEYBINDINGS.md). *(expected)*

**Symptom:** pasting from OSC 52 does not work.
**Cause:** by design: the OSC router's default policy denies reads and allows copy-only
writes; the UI clipboard path is not wired yet.
**Fix:** use the clipboard/primary actions once they exist (M6). *(security rule implemented
in the router; UI pending)*

## Performance

**Symptom:** the terminal feels slow.
**Cause:** unknown; there are no target-hardware Cacharrito measurements yet.
**Fix:** reproduce with the protocol in [BENCHMARKS.md](BENCHMARKS.md) on the real Arch
machine. WSL numbers are not valid. Do not claim a fix without raw data.

## Reporting

There is no public issue tracker configured yet. Until the repository is published, report
problems to Javier directly. Include host (Windows/WSL/Arch), `rustc -V`, the Rune revision
from `Cargo.lock`, the command and the full error.