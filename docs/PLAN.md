# Cacharrito Implementation Plan

- **Status:** v1 plan for parallel workers · **Date:** 2026-12-11
- **Architecture:** `docs/ARCHITECTURE.md` (decisions D1-D18, risks H1-H5, open questions Q1-Q6)
- **Target:** Arch Linux + KDE Plasma 6 + Wayland · **Dev/test hosts:** Windows 11 (MSVC) and WSL2 Arch

## Current scope · 2026-12-12

The first release targets one quiet terminal surface: shell input, accurate
VT output, selection, clipboard, history, resizing, low idle cost and readable
text. Completion and suggestions are shell responsibilities. The older M7,
M9, M10, advanced search and multi-pane acceptance items below are deferred
design notes, not release gates. Existing explicit tab bindings remain compatible.

**Update 2026-12-18:** tabs (open/switch/close with per-tab PTY/session state, a 32 px Rune
tab bar, default shortcuts, EN/ES strings), last-cwd persistence and restoration
(`$XDG_STATE_HOME/cacharrito/state.toml`) and the `--working-directory` CLI flag are
implemented. Later on 2026-12-18, scrollback search (Ctrl+Shift+F, literal text), clickable
links (Ctrl+click: OSC 8 and plain-text URLs/paths), split panes side by side in a tab
(Ctrl+Shift+Enter, F6/Shift+F6 focus, close-pane, divider resize on release) and manual
tab rename (double-click, runtime-only) were implemented; all four are pending validation
on the real Arch + KDE machine. Tab drag/reorder, confirmation dialogs, context menus and
multi-tab/process restoration remain deferred. Later on 2026-12-18, the M9 settings
panel MVP (in-window, Capturador-style sidebar and cards), the finished-tab notification
mark (OSC 133 C/D timing, in-app only, off by default) and the Updates section over the
already-integrated `rune-updater` were implemented and integrated into this
checkout, pending real-machine validation.

## 1. Rules for every worker

1. **One owner per path.** A worker edits only its milestone's paths; touching another milestone's
   files is a merge conflict by definition. Interface changes go through Main (M0 contract).
2. **Compile alone.** Each milestone must pass `cargo check -p <crate>`, `cargo test -p <crate>`,
   `cargo fmt --check` and `cargo clippy -- -D warnings` on Windows and WSL.
3. **No Rune below the UI.** `cacharrito-core` and `cacharrito-config` must never depend on Rune, winit,
   wgpu or Wayland; CI checks `cargo tree -p cacharrito-core | Select-String rune` is empty.
4. **One of each.** Never add a second Wayland connection, wgpu, vte, i18n engine or windowing stack.
5. **Locked deps.** `Cargo.lock` is committed; only M0 (or an explicit Main task) changes pins.
6. **Deterministic tests.** Use the mock PTY on Windows unless the milestone is explicitly ConPTY;
   never depend on a real desktop session for unit tests.
7. **No number without a report.** Performance and memory claims use M12's protocol and raw data.

## 2. Interface contracts (frozen at M0)

```rust
// cacharrito-core: no Rune, no file I/O
pub trait Emulator {
    fn advance(&mut self, bytes: &[u8], budget: ParseBudget) -> ParseOutcome;
    fn resize(&mut self, size: TermSize);
    fn take_damage(&mut self) -> FrameDamage;
    fn view(&self) -> ScreenView<'_>;
    fn modes(&self) -> TermModes;
}
pub trait PtySession: Send {
    fn write_input(&mut self, bytes: &[u8]) -> Result<(), PtyError>;
    fn resize(&mut self, size: PtySize) -> Result<(), PtyError>;
    fn drain_output(&mut self, max: usize) -> Vec<u8>;
    fn try_exit(&mut self) -> Result<Option<ExitStatus>, PtyError>;
    fn terminate(&mut self, grace: Duration);
}
pub struct SessionManager; // poll(ParseBudget) -> FrameDamage
                           // handle(UiInput) -> Vec<PtyWrite>; layout() -> &SessionTree
pub struct CoreConfig;     // plain values: scrollback, caps, env, shell, budgets

// cacharrito-config: no Rune
pub struct CacharritoConfig; pub struct ConfigPaths; pub struct Loaded; pub struct Diagnostics;

// cacharrito: Rune UI
pub trait TerminalSurface {
    fn view(&self, screen: &ScreenView, damage: &FrameDamage, theme: &TermTheme) -> El;
}
```

The types crossing a boundary are Cacharrito types only (`FrameDamage`, `ScreenView`, `CellView`,
`TermModes`, `TermEvent`, `KeyInput`, `MouseInput`, `PasteInput`, `FocusInput`). No Rune type
appears in core or config signatures.

## 3. Milestones

### M0 · Workspace scaffold and interface freeze
- **Goal:** three-crate workspace, toolchain 1.99.1, Rune pin spike, `deny.toml`, contract types, CI skeleton.
- **Exclusive ownership:** root `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `.cargo/config.toml`, `deny.toml`, `crates/*/Cargo.toml`, `crates/cacharrito-core/src/lib.rs`, `crates/cacharrito-config/src/lib.rs`, `.github/workflows/ci.yml`.
- **Depends on:** nothing; Q1 (Rune rev) must be confirmed first.
- **Acceptance:** `cargo check -p cacharrito-core -p cacharrito-config` on Windows MSVC and WSL; `cargo check -p cacharrito` on both with the pinned Rune and matching `[patch.crates-io]`; `cargo deny check`; contract types compile with `todo!()`; `cargo tree -d` report committed.
- **Pending on Arch:** none for structure; Rune under real KWin is M5+.

### M1 · Core: emulator wrapper, grid/scrollback, damage
- **Goal:** `Emulator` over `alacritty_terminal::Term`, scrollback caps, damage conversion.
- **Exclusive ownership:** `crates/cacharrito-core/src/vt/**`, `crates/cacharrito-core/tests/vt/**`.
- **Depends on:** M0.
- **Acceptance:** Alacritty `tests/ref` recordings pass unchanged through the wrapper (100%); scrollback 10k default / 100k max / 64 MiB budget tests; property test (10k cases) proves incremental repaint hashes equal full repaint; `cargo test -p cacharrito-core` on both hosts.
- **Pending on Arch:** none (pure logic).

### M2 · Core: Unicode/width and input encoding
- **Goal:** one cluster width function, cell invariants, Cacharrito-owned key/mouse/paste/focus encoders.
- **Exclusive ownership:** `crates/cacharrito-core/src/unicode/**`, `crates/cacharrito-core/src/session/encoder.rs` (input encoding; there is no `input` module), `crates/cacharrito-core/tests/unicode/**`, `crates/cacharrito-core/tests/input/**`.
- **Depends on:** M1.
- **Acceptance:** `GraphemeBreakTest` and kitty screen vectors pass; property tests (cluster widths sum to columns, no orphan wide tails, cursor in bounds); golden sequences for xterm keys, Kitty flags 1/2/4, basic modifyOtherKeys, mouse 1000/1002/1003/1005/1006, bracketed paste and focus; fuzz corpus without panics.
- **Pending on Arch:** real Neovim/Helix/fish/tmux behavior and KDE IME (also partly testable in WSL).

### M3 · Core: OSC router and engine events
- **Goal:** extract Cacharrito-owned OSC without rewriting the stream; map engine events.
- **Exclusive ownership:** `crates/cacharrito-core/src/osc/**`, `crates/cacharrito-core/tests/osc/**`.
- **Depends on:** M1.
- **Acceptance:** OSC 7/133/9/99/777 parsed correctly when split at every byte boundary; payload caps; stream bytes unchanged; `TermEvent` mapping for title, bell, clipboard store/load, color request, hyperlink, cursor shape; unit tests on both hosts. **Implemented so far:** the router handles 0/2, 7, 8, 52 and 133; 9/99/777 are pending.
- **Pending on Arch:** shell integration with real bash/zsh/fish and KDE notifications.

### M4 · PTY and sessions
- **Goal:** `PtySession` (ConPTY on Windows, openpty on Unix), reader/writer/exit-watcher threads, `SessionManager` with tabs/splits/focus.
- **Exclusive ownership:** `crates/cacharrito-core/src/pty/**`, `crates/cacharrito-core/src/session/**`, `crates/cacharrito-core/tests/pty/**`, `crates/cacharrito-core/tests/session/**`.
- **Depends on:** M0; M1 for `TerminalSession` integration.
- **Acceptance:** Windows ConPTY spawns pwsh/cmd/WSL, resize works, Ctrl+C interrupts, teardown follows the documented close order without deadlock, Job Object kills the tree; WSL openpty spawns bash, `stty size` matches within 100 ms, Ctrl+C interrupts `sleep 100`, exit status visible within 100 ms, no zombies after 100 open/close cycles; split/close/focus/ratio unit tests; mock PTY for deterministic CI.
- **Pending on Arch:** real job control, signals and KDE session launch.

### M5 · Rune layer: window, terminal surface, damage
- **Goal:** `AppSpec` shell, Path A `TerminalSurface`, row generations, scenes (retained overlays and damage telemetry are pending).
- **Exclusive ownership:** `crates/cacharrito/src/main.rs`, `crates/cacharrito/src/ui/{app,appearance,keys,screen,terminal,scenes,wake}.rs`.
- **Depends on:** M0, M1, M4 (mock PTY allowed).
- **Acceptance:** window opens on Windows DX12 and WSLg Wayland; 200×60 snapshot with 256 colors, wide/combining, emoji fallback, cursor, selection, underline and reverse; damage mapping tests; full-repaint commit p95 ≤ 6 ms and 3-row frame p95 ≤ 2 ms on the dev host; typing never forces a whole frame.
- **Pending on Arch:** Vulkan partial present, fractional scaling, frame pacing, real key-to-present latency, KWin decorations.

### M6 · Rune layer: input/IME, clipboard, selection, search
- **Goal:** `WindowEvent` mapping, preedit/commit, clipboard/primary via `Tx`, core selection, async search.
- **Exclusive ownership:** `crates/cacharrito/src/ui/input/**`, `crates/cacharrito/src/ui/selection/**`, `crates/cacharrito/src/ui/search/**`.
- **Depends on:** M2, M5.
- **Acceptance:** golden key tests through `RawKeyEvent`; fake IME proves preedit never reaches the PTY and `Commit` does; bracketed paste; clipboard and primary round-trip; selection copy across soft wraps; search worker is cancellable and capped at ~10k matches; headless `Runtime` tests.
- **Pending on Arch:** fcitx5/ibus, real primary selection, clipboard ownership lifetime.

### M7 · Tabs and panes
- **Goal:** tab bar and split pane wired to the core layout tree.
- **Exclusive ownership:** `crates/cacharrito/src/ui/tabs.rs` (or `ui/tabs/**`) and `crates/cacharrito/src/ui/panes/**`.
- **Depends on:** M4, M5.
- **Implemented so far:** a 32 px tab bar built with Rune primitives (no `rune-kit` dependency),
  open/switch/close/cycle with default shortcuts, middle-click and hover close button, per-tab
  cwd inheritance and state, isolated background damage, shell-exit tab closing, light/dark
  scenes and Runtime+MockPty tests; last-cwd state and `--working-directory` CLI.
- **Acceptance (remaining):** drag/reorder/rename tabs; split horizontal/vertical; close collapses to sibling; directional focus; ratio resize; multi-tab restore.
- **Pending on Arch:** KWin activation, tab drag, SSD/CSD interplay.

### M8 · Config, themes, i18n
- **Goal:** layered TOML, XDG paths, validation, Alacritty themes, keybindings, `Messages` facade, EN/ES catalogs, hot reload.
- **Exclusive ownership:** `crates/cacharrito-config/**`, `crates/cacharrito/src/i18n/**`, `locales/**`, `assets/themes/**`.
- **Depends on:** M0.
- **Implemented additions:** `working-directory = "last"` default (`inherit`/`home`/`last`),
  `state.rs` for `$XDG_STATE_HOME/cacharrito/state.toml` and tab-bar/i18n strings. The remaining
  acceptance items (diagnostics banner, CLI config flags) stay open.
- **Acceptance:** `--check-config` returns 0/2/1 and reports all diagnostics; precedence and merge tests; an Alacritty theme loads unchanged; theme round-trip through `toml_edit`; en/es key parity test; hot reload applies live within 1 s and keeps last-known-good on error; JSON Schema generated.
- **Pending on Arch:** portal color-scheme/accent changes, KDE font and theme integration.

### M9 · Settings UI
- **Goal:** in-window Settings page editing basic options with `toml_edit`.
- **Exclusive ownership:** `crates/cacharrito/src/ui/settings/**`.
- **Depends on:** M7, M8.
- **Acceptance:** edits Appearance/Language/Keybindings only; comments preserved; atomic save + one backup; invalid file shows line/column diagnostics; newer `schema-version` is read-only; headless snapshot.
- **Pending on Arch:** IME in fields, fractional scaling, KDE file dialog.

### M10 · Context menu and hyperlinks
- **Goal:** terminal context menu, OSC 8 handling, open/copy actions.
- **Exclusive ownership:** `crates/cacharrito/src/ui/menu/**`, `crates/cacharrito/src/ui/links/**`.
- **Depends on:** M5, M6.
- **Acceptance:** items enabled by selection/state; keyboard navigable; popup clamped; OSC 8 scheme allowlist and never auto-open; copy/paste wired; unit + headless tests.
- **Pending on Arch:** `xdg_popup` grab, portal open-URL, drag and drop.

### M11 · Desktop integration and installers
- **Goal:** desktop entry, icons, terminfo, shell integration, install/uninstall scripts, PKGBUILD.
- **Exclusive ownership:** `assets/icons/**`, `assets/desktop/**`, `assets/terminfo/**`, `assets/shell-integration/**`, `packaging/**`, `scripts/**`.
- **Depends on:** M0; M8 for config paths.
- **Acceptance:** `desktop-file-validate` passes; app_id == desktop basename == `Icon=`; `install.sh`/`uninstall.sh` idempotent, never delete config (tested in WSL); terminfo compiles with `tic` and checks with `infocmp`; PKGBUILD passes `namcap` in WSL Arch; snippets lint.
- **Pending on Arch:** Kickoff/KRunner/task-manager grouping, `pacman -U`, clean chroot, notification icon.

### M12 · Tests, benchmarks, CI
- **Goal:** one CI matrix, conformance corpus, fuzz, PTY integration, headless UI snapshots, vtebench and latency harness.
- **Exclusive ownership:** `tests/**`, `benches/**`, `.github/**`, `scripts/bench/**`.
- **Depends on:** continuous from M1; final gate after M10.
- **Acceptance:** CI green on Windows and WSL; ref/property/fuzz/PTY/headless suites; vtebench baseline and `--trace-latency` CSV per report 11; `cargo deny`; no retry-to-green; raw JSON artifacts.
- **Pending on Arch:** every performance and memory number, and the real Wayland latency measurement.

### M13 · Documentation EN/ES
- **Goal:** user and contributor docs in English and Spanish.
- **Exclusive ownership:** `README.md`, `README.es.md`, `CONTRIBUTING.md`, `docs/` except `docs/architecture/**` and `docs/research/**` (Main-owned).
- **Depends on:** continuous; final pass after M12.
- **Acceptance:** README EN/ES with build/run/test for Windows and WSL; generated config reference; architecture links; troubleshooting; packaging notes; `cargo doc` without warnings.
- **Pending on Arch:** install and usage notes from the real machine.

## 4. Parallel waves

| Wave | Milestones (workers) | Why together |
|---|---|---|
| W0 | M0 | Contracts and pins must exist before anything else |
| W1 | M1, M4, M8, M11, M13 | Independent: core VT, PTY/session (mock), config, assets, docs skeleton |
| W2 | M2, M3, M5, M12 | M2/M3 extend M1; M5 needs M1+M4; M12 builds the harness |
| W3 | M6, M7 | Both need M5; M6 also needs M2, M7 also needs M4 |
| W4 | M9, M10 | M9 needs M7+M8; M10 needs M5+M6 |
| W5 | Integration + M12 final + release gate | Cross-milestone validation on both hosts |

Workers may start a wave only when every dependency is merged and green. A blocked worker
picks a test or documentation task inside its own milestone instead of editing another path.

## 5. Release gate (v1.0)

- Every milestone accepted, no high risk left unmitigated, and Q1-Q7 either answered or
  explicitly deferred.
- `cargo test --workspace` green on Windows MSVC and WSL2 Arch; `cargo deny check` clean.
- The Arch validation checklist in `docs/ARCHITECTURE.md` is run on the real machine or every
  unchecked item is listed as deferred in the release notes.
- Performance budgets are measured and reported; none is claimed without the M12 protocol.
- `scripts/install.sh`, `uninstall.sh` and `pacman -U` verified; docs EN/ES complete.
