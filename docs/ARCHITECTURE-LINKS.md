# Architecture and research index

This page only points to the canonical documents. It does not repeat their content.

- [ARCHITECTURE.md](ARCHITECTURE.md) is the reconciled v1 architecture: decisions D1-D18,
  risks H1-H5, open questions Q1-Q6 and the performance budgets.
- [PLAN.md](PLAN.md) turns that into milestones M0-M13 with path ownership, acceptance
  criteria and parallel waves.

These files are **Main-owned**: they are read, not edited by milestone workers.

## ADRs (`docs/architecture/`)

| Document | Scope |
|---|---|
| [01-core-engine-pty.md](architecture/01-core-engine-pty.md) | Terminal engine, PTY backends, threads, session model, damage, input boundary |
| [02-config-i18n-desktop.md](architecture/02-config-i18n-desktop.md) | TOML configuration, XDG paths, themes, keybindings, i18n, desktop integration |
| [03-rune-ui-render.md](architecture/03-rune-ui-render.md) | Rune app structure, grid rendering paths, damage, IME, clipboard, PTY→UI pipeline |
| [04-performance.md](architecture/04-performance.md) | Performance wave: buffer reuse, O(1) cursor, row memo, theme/watcher, wake bridge (D1-D8) |

## Research (`docs/research/`)

Background research, each report with its own scope, evidence labels and sources.

| Group | Reports |
|---|---|
| Environment and toolchain | [00-wsl-toolchain](research/00-wsl-toolchain.md) · [16-rune-build-spike](research/16-rune-build-spike.md) |
| Reference terminals | [01-alacritty](research/01-alacritty.md) · [02-kitty](research/02-kitty.md) · [03-ghostty](research/03-ghostty.md) · [04-wezterm](research/04-wezterm.md) · [05-foot-konsole](research/05-foot-konsole.md) · [06-modern-terminals](research/06-modern-terminals.md) |
| Sessions | [07-session-management](research/07-session-management.md) |
| Rust and Rune | [08-rust-libraries](research/08-rust-libraries.md) · [09-rune-core](research/09-rune-core.md) · [10-rune-ecosystem](research/10-rune-ecosystem.md) |
| Performance | [11-performance](research/11-performance.md) |
| UX and configuration | [12-ux-config-design](research/12-ux-config-design.md) |
| Platform | [13-windows-conpty](research/13-windows-conpty.md) · [14-desktop-integration](research/14-desktop-integration.md) |
| VT and Unicode | [15-vt-unicode](research/15-vt-unicode.md) |

## Other documents

- Build: [BUILD.md](BUILD.md) · Usage: [USAGE.md](USAGE.md) · Config: [CONFIG.md](CONFIG.md) ·
  Keys: [KEYBINDINGS.md](KEYBINDINGS.md) · Benchmarks: [BENCHMARKS.md](BENCHMARKS.md) ·
  Troubleshooting: [TROUBLESHOOTING.md](TROUBLESHOOTING.md) · Index: [README.md](README.md)