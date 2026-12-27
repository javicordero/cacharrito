# Cacharrito Architecture

- **Status:** v1 architecture, reconciled from ADRs 01-03 and research 00-16 · **Date:** 2026-12-11
- **Project:** Cacharrito, a native terminal emulator in Rust with a Rune UI · **Target:** Arch Linux + KDE Plasma 6 + Wayland · **Dev host:** Windows 11 + WSL2 Arch
- **Companion:** `docs/PLAN.md` for milestones, ownership and verifiable acceptance

## 1. Vision

Cacharrito targets simple daily terminal use: a native Rust process, a Rune-drawn UI, no
Electron or web runtime, and no second windowing stack. VT correctness comes first, then latency,
then features. The core is Rune-free so it is headlessly testable and survives Rune's 0.0.x churn;
Rune owns window, GPU, text and platform. Output is untrusted (OSC 52 reads denied, links never
auto-open, payloads capped). The default dark palette follows the project website.

**v1 scope:** VT core, PTY, scrollback, selection, clipboard, keyboard and paste, tabs (tab bar,
open/switch/close, per-tab sessions), split panes, scrollback search, clickable links,
manual tab rename, last-cwd restore, TOML configuration, themes and hot reload. Search,
splits, links and rename landed on 2026-12-18 and are pending validation on the real
Arch/KDE machine. The shell handles completion, suggestions and command history. See the
scope update in [PLAN.md](PLAN.md).
**Not v1:** tab drag/reorder, settings editor, command palette,
context menus, session daemon/attach-detach, command blocks, bidi/RTL, sixel/Kitty graphics,
plugins, multi-window, Windows as a product target, process resurrection.

## 2. Layers

```text
┌────────────────────────────────────────────────────────────────────┐
│ Rune: window · wgpu/Vulkan · shaping · input/IME · clipboard/primary│
│       accessibility · Wayland connection (the only one)            │
├────────────────────────────────────────────────────────────────────┤
│ cacharrito (bin): ui/terminal · tabs · panes · settings · menu     │
│        links · i18n facade · CLI · wiring                          │
├────────────────────────────────────────────────────────────────────┤
│ cacharrito-config: TOML schema · merge · validate · themes · keys ·│
│                XDG paths · hot reload                              │
├────────────────────────────────────────────────────────────────────┤
│ cacharrito-core: session · pty · osc · vt · unicode                │
├────────────────────────────────────────────────────────────────────┤
│ OS: Unix PTY (target) / ConPTY (Windows dev) · XDG · terminfo      │
└────────────────────────────────────────────────────────────────────┘
```

Dependencies point downward only. `cacharrito-core` and `cacharrito-config` never depend on Rune,
winit, wgpu or Wayland; `cacharrito` is the only Rune-dependent crate. Rune is not substituted.

## 3. Crates and modules

```text
cacharrito/
├─ Cargo.toml · Cargo.lock · rust-toolchain.toml · deny.toml
├─ crates/
│  ├─ cacharrito-core/        # lib, no Rune
│  │  └─ src/{lib,vt,unicode,osc,pty,session}/   # input encoding in session/encoder.rs
│  ├─ cacharrito-config/      # lib, no Rune
│  │  └─ src/{lib,schema,merge,validate,theme,keybind,watch,paths,state}
│  └─ cacharrito/             # bin + Rune UI
│     └─ src/{main,cli,ui/{app,appearance,keys,screen,tabs,terminal,scenes,wake},i18n}/  # settings and menu are pending
├─ locales/{en,es}/       # catalogs, embedded in the binary
├─ assets/{icons,desktop,terminfo,shell-integration,themes}/
├─ packaging/arch/ · scripts/ · tests/ · benches/
└─ docs/{architecture,research,ARCHITECTURE.md,PLAN.md}
```

Public interfaces (frozen at scaffold): `cacharrito-core` exposes `Emulator`, `PtySession`,
`SessionManager`, `FrameDamage`, `ScreenView`, `CellView`, `TermModes`, `TermEvent`, the input
types and `CoreConfig` (plain structs, no file I/O). `cacharrito-config` exposes `CacharritoConfig`,
`ConfigPaths`, `Loaded` and `Diagnostics`. The Rune crate consumes only these types.

## 4. Pinned dependencies

2026-12-11 snapshot; `Cargo.lock` is canonical and every pin is re-resolved at scaffold.

| Dependency | Pin | Notes |
|---|---|---|
| Rust toolchain | `1.99.1` | Rune's `rust-toolchain.toml`; edition 2024, resolver 3 |
| `rune`, `rune-kit` (pkg `rune-kit-core`) | one git rev + matching `[patch.crates-io]` | Rev pending confirmation (Q1); candidate `037b027` |
| `wgpu` | Rune's `~30.0.1` only | Never a direct dependency |
| `alacritty_terminal` | `=0.26.0` | `Term`/`Grid`/`Selection` only, no default features |
| `portable-pty` | `=0.9.0` | Behind `PtySession`; `rustix`/`windows-sys` only in `pty/` |
| `vte` | `0.15.0` | Transitive via `alacritty_terminal`; never added directly |
| `unicode-width` / `unicode-segmentation` | `0.2.3` / `1.14.0` | Rune may carry `unicode-segmentation` 1.13 until bumped |
| `serde` / `toml` / `toml_edit` | `1.0.230` / `1.2.3` / pin at scaffold | TOML 1.1; `toml_edit` preserves comments |
| `thiserror` / `anyhow` / `log` | `2.0.21` / `1.0.105` / `0.4` | Library errors, app boundary, logging |

`notify` is not a dependency: the config watcher polls file metadata and content hashes behind
its own `Watcher` trait (a native backend can replace it later). `serde_json` is used by
`cacharrito-config` to emit the JSON Schema.

Banned in v1: a second `wgpu`/`winit`/`vte`, `arboard`, `copypasta`, `termwiz`, `wezterm-term`, `avt`,
and GPL/AGPL code. `deny.toml` allows MIT, Apache-2.0, BSD-3-Clause, CC0-1.0 and Unicode-3.0
(ICU4X), and checks duplicate crates in CI.

## 5. PTY → core → UI data flow

```text
child process ──master PTY──► reader thread (read 64 KiB)
                                   │ append to bounded buffer (8 MiB) + Waker
                                   ▼
        SessionManager::poll ── input first, resize once per frame ──
                                   ▼
   OscRouter (side scan 0/2/7/8/52/133) ─► vte::ansi::Processor
                                   ▼
                     alacritty_terminal::Term (grid, scrollback, modes)
                                   ▼
              FrameDamage + TermEvent → ViewBuffer (damaged rows)
                                   ▼
   cacharrito ui/terminal ─► Rune commit/layout/paint ─► wgpu ─► Vulkan/Wayland
```

- **Threads per pane:** three OS threads. One reader (blocking reads, backpressure when the
  buffer is full, never drops bytes), one writer (`Write(bytes)`, `Resize(size)`, `Shutdown`;
  unbounded queue because input is human-paced) and one exit watcher that reaps the child and
  publishes its status without blocking the UI thread. No async runtime in the core.
- **Parse budget:** round-robin across panes, 256 KiB or 2 ms per frame (p95 ≤ 2 ms). Leftover
  bytes wait for the next frame. DEC 2026 synchronized updates hold painting until the end
  sequence or the timeout, then `stop_sync`.
- **Engine events:** `EventListener` forwards `PtyWrite` replies to the PTY and queues title,
  bell, clipboard store/load, color request, cursor-shape, hyperlink, working-directory and
  prompt-mark events. The `OscRouter` scans the stream without rewriting it, keeps
  split-sequence state and caps payloads (1 MiB; 8 MiB for OSC 52/8). OSC 133 maps
  `A` (PromptStart), `B` (CommandStart), `C` (CommandOutput, added for the snippets) and
  `D[;exit]` (CommandFinished); trailing `;options` after any mark are accepted and ignored.
- **Input:** Rune `WindowEvent` → `ui/` mapping → `KeyInput`/`MouseInput`/`PasteInput`/
  `FocusInput` → Cacharrito `InputEncoder` → writer queue. Keyboard and paste are wired. Wheel and drag control the local viewport;
  mouse reporting to applications and focus mapping remain pending. IME preedit is rendered only; `Commit` is the only text written to the
  PTY. Ctrl+C is the byte `0x03`, never a terminal-generated signal.

## 6. Session model

```text
SessionManager
└─ TabId → Tab { title, LayoutNode, focused: PaneId }
   └─ LayoutNode = Leaf(PaneId) | Split { axis, ratio, first, second }
      └─ PaneId → Pane { TerminalSession, title, cwd, exit_status }
         └─ TerminalSession { PtySession, Emulator, InputEncoder, Selection }
```

One PTY per terminal pane; IDs are generation-tagged `u64` newtypes in maps, never process-global
singletons. Closing a pane terminates its PTY, removes the leaf and gives the space to the
sibling; closing a tab drops all panes; closing the last tab closes the window. A shell exiting
closes its pane (its tab when it was the last pane). Focus is per tab; directional focus walks the tree; split resize
changes `ratio`. New tabs spawn in the active pane's cwd (validated `is_dir`); the focused pane's
cwd is tracked from OSC 7, Windows OSC 9;9 (including the PowerShell and CMD prompt hooks)
and, on Linux, `/proc/<pgid>/cwd` via `tcgetpgrp`, with the initial
spawn directory as fallback. `$XDG_STATE_HOME/cacharrito/state.toml` stores `last-cwd`
(`schema-version = 1`, 0700/0600, atomic write); startup precedence is CLI > explicit config >
last saved > fallback, and corrupt/future/missing state is ignored. No daemon and no
attach/detach in v1; v1.1 persists layout + cwd only, never running processes.
`SessionManager::poll_panes` drains all panes, applies at most one resize per frame and returns
one `FrameDamage` per pane under its id; the UI absorbs each visible pane's damage into its
own render target (`poll`/`poll_focused` merge on top for single-pane callers).

## 7. Damage and rendering

The engine's `TermDamage` becomes `FrameDamage { full, rows: [{ row, left, right }], cursor,
selection, links }` in viewport coordinates. Resize, alternate-screen switch, theme change and
scrollback jumps force `full`; cursor-only moves are detected by state comparison. The session owns its emulator; polling and rendering
run on the UI thread. A single UI-owned `ViewBuffer` serves the focused session.
The UI borrows the engine synchronously after a poll; there is no second emulator
or render-buffer mutex. Switching focus repaints all rows. Memo versions include
pane, row generation, appearance, metrics and the selected columns of that row.
Text rows are Rune `rich` spans, backgrounds are `Shape` rects and the cursor is a separate
memoized overlay. Rune presents at most 8 damage rects and falls back to a union or a whole
frame above 60%; logging `PresentedDamage` from `Tx::read_frame_damage` is still pending.
Tests exercise row generations, selection across history and visibility of the cursor.

v1 renderer is **Path A**: Rune text rows (`rich`) + `Shape` cell backgrounds, behind a
`TerminalSurface` trait. **Path B** (`Pixels` + `update_rects` + `positioned_text`) is
pre-approved only if a gate fails: full-repaint commit p95 > 6 ms, steady frame or key-to-present
p95 > 16 ms, cell seams at 100/125/150% beyond rounding, or `cat` of 200 MB base64 < 25 MB/s.
**Path C** (shader/Compositor) is out of scope for v1.

## 8. Configuration, themes and i18n

- **Format:** TOML 1.1 via `toml` + `serde`; programmatic writes via `toml_edit` (comments
  preserved, temp file + fsync + atomic rename + one backup). One `config.toml` plus
  `themes/*.toml`; optional `[general] include`. Keybindings are a TOML map
  `"chord" = "action"` merged over defaults; `[[keybindings.rules]]` is reserved for context bindings.
- **Paths:** XDG Base Directory. User `$XDG_CONFIG_HOME/cacharrito/`, system
  `$XDG_CONFIG_DIRS/cacharrito/` (usually `/etc/xdg/cacharrito/`), themes also under `$XDG_DATA_DIRS`;
  state/cache under their XDG roots. Windows dev: `%APPDATA%\cacharrito\`.
- **Precedence:** built-in defaults → system config → includes → user config → CLI. Tables merge
  recursively; scalars and arrays are replaced; keybindings merge by chord.
- **Defaults/validation:** embedded defaults, nothing in `config.toml` is created on first run;
  `working-directory` defaults to `last` (`inherit`/`home` overrides). `state.toml` lives under
  the XDG state dir and is never treated as config by the watcher. Collect all diagnostics;
  unknown keys warn and are ignored. `Loaded::exit_code` already returns 0 valid / 2 invalid /
  1 I/O; `--working-directory DIR` is implemented via `rune::extra_args()`, while
  `--check-config`, `--default-config`, `--init-config` and `--show-config` are planned.
- **Hot reload:** `cacharrito-config`'s polling watcher (no `notify`) checks the config and theme
  files every 100 ms, debounces 250 ms, ignores Cacharrito's own writes by content hash, parses
  off-thread and keeps the last-known-good config with a diagnostics banner on error. The Rune
  UI still loads the config once at startup; applying reloads and drawing the banner is pending.
- **Themes:** Alacritty `[colors.*]` compatible plus optional `[ui]`; paired light/dark.
  `theme = "auto"` is meant to follow the XDG portal `color-scheme` but currently resolves to
  dark (portal read pending); KDE accent for chrome only, never the ANSI palette.
- **i18n:** Cacharrito's own `Messages` facade over embedded Rust catalogs
  (`crates/cacharrito/src/i18n/{en,es}.rs`); English default, Spanish shipped;
  `language = "auto" | "en" | "es"`; `auto` resolves `LC_ALL` → `LC_MESSAGES` → `LANG`.
  `rune-i18n` was evaluated but is not used; a `locales/<lang>/` tree is the target layout.
  `en`/`es` parity is enforced by a test. Terminal output, commands, paths, action ids and key
  names are never translated.

## 9. Performance budgets

All values are acceptance targets, not measurements; nothing has been measured on the target yet.

| Metric | Budget |
|---|---|
| Parse per frame @200×50 | p95 ≤ 2 ms, max ≤ 8 ms, ≤ 256 KiB |
| Full repaint commit / 3-row frame | p95 ≤ 6 ms / p95 ≤ 2 ms |
| Key-to-present latency | p95 ≤ 16 ms |
| Typing damage | ≤ 8 rects and < 5% of the window |
| Idle CPU | < 1% |
| Throughput (vtebench ASCII) | ≥ 50 MB/s and ≥ 70% of Alacritty on the same host |
| Memory | ≤ 64 MiB PSS per 200×50 pane with 10k scrollback lines |

Measure on Arch with report 11's protocol (fixed governor, font, geometry, A/B/A/B order, medians
and p95 in raw JSON). Startup and multi-tab memory are measured first; targets come from the baseline.

## 10. Platform-specific

- **Unix/Arch (product):** `openpty` + `setsid`/`TIOCSCTTY`, `TIOCSWINSZ` → `SIGWINCH`,
  SIGHUP/SIGKILL termination, job control; shell from the passwd entry, then `$SHELL`, then
  `/bin/sh`; `TERM=cacharrito` when terminfo is installed, otherwise `xterm-256color` + warning;
  `TERM_PROGRAM=cacharrito`; XDG paths; Wayland and SSD through Rune; XDG portals; PKGBUILD/AUR.
- **Windows (development only):** ConPTY, no Unix signals/process groups (Ctrl+C is input),
  `%APPDATA%`, DX12 through Rune, Job Object with kill-on-close, close the output pipe before
  `ClosePseudoConsole` and never from the reader thread. Debug builds need a 64 MiB main-thread
  stack (`/STACK:67108864`); release builds do not.
- **WSL2 Arch (development/test):** runs the Linux core, PTY and unit tests; WSLg is not KWin and
  proves nothing about Plasma, fractional scaling, IME, clipboard or performance.

## 11. High risks

| ID | Risk | Sev | Mitigation |
|---|---|---|---|
| H1 | Rune 0.0.1 churn and its forked dependency set | H | One rev + matching patches, committed `Cargo.lock`, core/config stay Rune-free |
| H2 | Grapheme/width model mismatch (base char + 9 extras, per-char width) | H | Cluster layer for render/copy, kitty/GraphemeBreakTest vectors, fork trigger on emoji/Indic failures |
| H3 | Engine gaps (47/1047/1048, OSC 7/133, 2027) force a fork | H | OscRouter for OSC, tmux/vim/less/htop/fzf compatibility tests, fork trigger documented |
| H4 | Wayland details unvalidated (fractional scale, IME, clipboard, decorations) | H | Early Arch test matrix; fix in the Rune layer, never a second connection |
| H5 | Reproducible AUR builds with Rune git pins and patched forks | H | `cargo vendor`/mirror, `--locked --frozen`, clean chroot |
| M | UI-thread parse jank, 8-rect damage cap, scrollback memory, ConPTY quirks, config watcher churn | M | Budgets, telemetry, byte caps, debounce, content hashes |

## 12. Reconciliation decisions

Resolved contradictions between ADRs 01-03 and research 00-16; each row is a decision record (Decision / Alternative / Rationale, i.e. Decisión / Alternativa / Motivo). Rows marked **Implemented** are in the code; the rest are v1 design unless the row says otherwise.

| ID | Decisión | Alternativa | Motivo |
|---|---|---|---|
| D1 | Emulation engine `alacritty_terminal =0.26.0` behind Cacharrito's `Emulator` trait | `avt 0.21` (08), `libghostty-vt` (03/10), `vte` + own screen (15), `wezterm-term` (04) | It exposes the mode surface input encoding needs, per-line damage, reflow, selection and ref tests; `avt` lacks modes/OSC, `libghostty-vt` is an unstable C ABI, `wezterm-term` is unpublished, an own screen is months of edge cases |
| D2 | Parse on the UI thread with a 256 KiB / 2 ms budget; move off-thread only if measured p95 exceeds it | Parse on a worker now (11) | One owner of `Term` state is simpler; the move is a gated fallback behind the same interface |
| D3 | Three workspace crates: `cacharrito-core`, `cacharrito-config`, `cacharrito` | Two crates (01), seven native crates (03 D14) | Core and config build and test without Rune's multi-minute build; splitting the Rune crate further adds no compile win |
| D4 | Keep `Term::resize` reflow; drop the "no reflow" wording | Disable reflow (03 D11), reflow as P1 (15) | The engine reflows and is tested; disabling it is worse UX. Scrollback fidelity is simply not a v1 acceptance gate. **Implemented:** `Term::resize` reflows and the resize suite covers it |
| D5 | Alternate screen: 1049 only in v1; a fork is triggered if tmux/vim/less/htop/fzf fail | Implement 47/1047/1048 now (15 P0), accept the gap (01) | The engine lacks the grid semantics and the OSC router cannot fix them; a real-app failure decides |
| D6 | Reader thread + bounded 8 MiB output buffer + `Waker`; unbounded writer queue | 1 MiB bounded channel (03) | Never drops bytes and applies backpressure; the exact cap is measured, not asserted |
| D7 | Core owns the logical split tree; `rune-kit` widgets are presentation | `rune-kit` owns tabs/splits (03 D2) | One testable source of truth, headless layout tests, UI can change without losing session semantics |
| D8 | System config under `$XDG_CONFIG_DIRS/cacharrito` (usually `/etc/xdg`) | `/etc/cacharrito` (14) | XDG Base Directory compliance; packaging respects the same rule |
| D9 | Scrollback 10k default, 100k hard max, 64 MiB byte budget; config range 100-100,000 | Config range up to 1,000,000 (02) | Memory must be bounded by lines and bytes; the effective limit is the minimum of the three |
| D10 | Cacharrito's `Messages` facade over embedded EN/ES catalogs; `rune-i18n` evaluated but not used | Fluent now (12) | One engine only; the catalogs and locale negotiation stay in Cacharrito |
| D11 | Ship `cacharrito` terminfo; `TERM=cacharrito` when installed, else `xterm-256color` + warning | xterm only (01), cacharrito entry (02) | Correct caps when possible, safe fallback always |
| D12 | Search is exposed by core as `SearchQuery` (a Cacharrito newtype over the engine's regex search) over scrollback; the UI search (literal text, matches capped at 10,000 and cached, rebuilt lazily) is implemented; a cancellable UI worker is still pending and only justified if measurement shows jank | Rune selection-only search | The grid lives in core; the worker keeps the UI responsive |
| D13 | No session daemon in v1; layout + cwd restore in v1.1 | Daemonized PTY host from the start (06) | Attach/detach/resurrection is a different product; replacing Kitty does not require it |
| D14 | Clipboard and primary only through Rune `Tx`; OSC 52 copy-only, reads denied, focus-gated | `arboard` (08) | No second Wayland/X11 connection and no blocking OS clipboard call on the UI thread |
| D15 | Identity `io.github.javicordero.Cacharrito` for app_id, desktop basename and `Icon=` | `org.example.Cacharrito` placeholder (14) | One stable id everywhere; the final reverse-DNS is confirmed by Javier before the first public release |
| D16 | One Rune git rev plus the matching `[patch.crates-io]` set, recorded in `Cargo.lock`; candidate `037b027` (build-verified, 16) pending confirmation | `e13b774` (03/09), `3c6fb2a` (10) | Forks and patches must move together; only a revision verified by a build spike is safe to pin |
| D17 | License allow-list MIT/Apache-2.0/BSD-3-Clause/CC0-1.0/Unicode-3.0; Cacharrito itself is MIT | MIT/Apache/BSD only (01) | `notify` is CC0 and ICU4X is Unicode-3.0; Javier chose MIT for the project |
| D18 | v1 input: mouse 1000/1002/1003/1005/1006, focus 1004, paste 2004, Kitty flags 1/2/4 + basic modifyOtherKeys; 1015 v1.x, 1016 later | Full P0 list immediately (15) | The encoder is cheap, but every mode needs an application test matrix; parity comes first |

## 13. Open questions (Javier/Main)

- **Q1:** Confirm the Rune revision and fork set to pin (D16); it blocks `M0` reproducibility.
- **Q2:** Confirm the final app id reverse-DNS (D15).
- **Q3:** Settings GUI scope in v1 (basic page vs file-only + `--check-config`).
- **Q4:** Single-instance default and cwd forwarding; whether attach/detach is ever a goal (v1 says no, D13).
- **Q5:** Default scrollback line count, byte budget and PTY buffer cap after measurement (D6, D9).
- **Q6:** Which failure (a real app, emoji/Indic or an OSC) first justifies forking the engine (D5, H2, H3).
