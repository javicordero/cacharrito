# Cacharrito post-MVP roadmap: profiles, own predictions, and what else

**Project:** Cacharrito (#002) · **Type:** research and design synthesis · **Date:** 2026-12-18 · **Status:** research
only. Nothing described here is implemented by virtue of being described. Items are labelled **Implemented** (verified
in this checkout), **Designed** (proposed, with a concrete shape or gate) or **Pending validation** (claimed by a
source or by static inspection, but not exercised against a running Cacharrito).

Priority order inherited from the previous report: Bash is the primary shell, PowerShell/pwsh the second target,
zsh/fish comparative references. The product target remains Arch Linux + KDE Plasma 6 + Wayland. Development hosts
remain Windows 11 (MSVC) and WSL2 Arch. Open decisions Q1 (Rune pin or fork set) and Q2 (project licence) are Javier's
and are not settled here.

Companion documents: docs/research/autocomplete-suggestions.md (2026-12-18, the shell-side MVP analysis this report
builds on), docs/ARCHITECTURE.md (decisions D1-D18), docs/PLAN.md (milestones M0-M13), AGENTS.md (crate rules).

External systems mentioned (Warp, Fig, WezTerm, VS Code, Windows Terminal, iTerm2, Ghostty, Kitty, Alacritty,
Nushell/Reedline, fish, zsh-autosuggestions, atuin, carapace) are **external knowledge not reproduced locally**,
except where the previous report verified them on 2026-12-18 (its sections 2, 6.1, 13). Absence claims about any of
them (for example WezTerm having no own popup) remain unverified, exactly as the previous report left them.

---

## 1. Executive summary and decided order

The order below was decided by orchestration and is reproduced unchanged. If a serious conflict were found, this
report would flag it to the orchestrator instead of silently reordering; no such conflict was found, only layering
clarifications recorded in section 8.

### Increment 0 — prerequisite, NOT closed by daily use

From the previous report's MVP, still open in code today (section 2):

1. Fix legacy-mode modifier loss on modified arrow and function keys in the encoder, so word-wise acceptance keys
   survive in legacy mode.
2. Ship the missing pwsh shell-integration snippet (OSC 7/0/133 parity with bash/zsh/fish).
3. Make the snippets emit OSC 133 B at the end of the prompt where that is viable, and make the UI record PromptMark
   events instead of discarding them (record-only, no painting change).
4. Validate E3a (ble.sh inside Cacharrito) and E3b (PSReadLine/pwsh inside Cacharrito). Neither was possible on the
   verification host: ble.sh, pwsh and carapace were absent from PATH there.

### Increment 1 — C1: search in scrollback (UI only)

The core already exposes SearchQuery and Emulator::search. The work is a Rune search bar: open by chord, next/previous
with wrap, match count, highlight, Esc returns keyboard focus to the terminal. No worker thread unless measurement
shows UI-thread jank (ARCHITECTURE D12).

### Increment 2 — C2: clickable OSC 8 links

The core already parses OSC 8 into a per-row LinkTable and exposes hyperlink_at. The work is hit-testing, hover
affordance, and opening only on an explicit user gesture (Ctrl+click), scheme allowlist, never auto-open. If
Rune/portal offers no open-URL API, copying the URI is the honest degradation, not a silent fallback.

### Increment 3 — C3: split panes UI over the existing core tree

The layout tree is already implemented and unit-tested in the core (session/layout.rs and SessionManager
split/close/focus/resize). The work is presentational: multiple surfaces, per-pane geometry and resize, divider, click
and directional focus. This is the transformative step; session restore (C5) only becomes interesting once layout
exists.

### Cheap fast-follows (slot in anywhere, each independently shippable)

- C7: CLI config flags (--check-config, --show-config, --init-config, --help, --version, maybe -e). Loaded::exit_code
  already exists.
- C8: in-window banner when a hot-reload is rejected. Today Rejected goes only to stderr.
- C6a: bell badge on background tabs. TermEvent::Bell exists and is currently discarded by the UI.
- C4 (rename half): manual tab titles overriding OSC 0, with explicit precedence. Drag/reorder follows when
  convenient.

### Profiles (design B, section 5)

TOML profiles plus the --profile CLI flag can land whenever config/CLI work is next touched: independent of
suggestions and of the increments above, low-to-medium cost. The Rune selector next to the plus button is deferred
until menu infrastructure (M10) exists; TOML+CLI is a complete product without it.

### Own predictions (design A, section 4)

- A read-only LineTracker prototype only AFTER the Increment 0 gates.
- Inline ghost, off by default, only if experiments E-A1, E-A2 and E-A3 all pass. Acceptance by a dedicated chord,
  never by stealing Right/Tab.
- External completers later, behind the E-A4 lexer oracle.
- Shelved: WASM providers, native/Lua extensibility, OSC suggestion payloads, silent auto-injection of snippets or
  accepted text.

### Explicitly parked

Command palette until the action count justifies it; full Settings UI while TOML plus hot-reload serve the alpha
audience; Sixel/Kitty graphics; multi-window, single-instance forwarding, session daemon and process resurrection;
per-profile themes/icons/colours; bidi/RTL; plugins in any in-process form; cloud/LLM suggestions (rejected in the
previous report on privacy and cost grounds); atuin as a data dependency.

First three increments justification, in one line each: C1 is UI-only over finished core and removes daily friction;
C2 is near-finished core with a policy risk, not an architecture risk; C3 is the only one needing new UI architecture,
and its core cost is already sunk.

---

## 2. Calibrated new evidence and additive correction note

### What changed on 2026-12-18

Javier uses Cacharrito daily on Arch and confirms the terminal works; the user considers the base MVP achieved.
Calibrated reading:

- This upgrades the **base terminal** (VT, PTY, tabs, last-cwd) from pending validation to **validated by real use:
  anecdotal, one user, no instrumentation, no logs or measurements in the repository**.
- It does NOT validate ble.sh or PSReadLine running inside Cacharrito, nor the performance budgets of ARCHITECTURE
  section 9 (parse p95, key-to-present latency, idle CPU, memory), which remain targets with no target-hardware
  measurement.
- On the verification host for the previous report, pwsh, ble.sh and carapace were absent from PATH (only gh was
  found), Bash 5.3.20 was present, and /etc/shells did not list pwsh. E3a/E3b therefore remain Pending validation,
  unchanged.

### What is still open in code today (verified 2026-12-18)

- Legacy encoder still drops modifiers: encode_legacy/cursor_key in crates/cacharrito-core/src/session/encoder.rs emit
  bare ESC[C for Ctrl+Right. The Kitty path preserves modifiers; the legacy path is the defect.
- No pwsh snippet: assets/shell-integration/ holds bash.sh, zsh.sh and fish.fish only. All three emit OSC 7/0 and OSC
  133 A/C/D; none emits B (the bash snippet README notes B is not emitted due to theme conflicts).
- The UI discards PromptMark, Bell and Hyperlink events (crates/cacharrito/src/ui/app.rs, handle_event fallthrough).
- General shell is restart-required: setup() builds the spawner once, so hot-reload does not propagate a general.shell
  change to running tabs.

### Additive correction note to the previous report (brief, dated)

This report does not rewrite docs/research/autocomplete-suggestions.md. Three additive points, plus one nuance from
the predictions line:

1. Base terminal: add "daily real use on Arch (self-report, 2026-12-18)" as anecdotal validation of the base terminal
   only. Sections 1 and 12 of the previous report stand: ble.sh/PSReadLine inside Cacharrito and section 9 budgets
   remain Pending validation.
2. MVP items unchanged: legacy modifier loss, missing pwsh snippet, missing B emission, and UI discarding PromptMarks
   are all still present in code. Daily use does not close any of them.
3. Terminology: "MVP achieved" in user language refers to the base terminal in daily use. It must not be conflated
   with scaffold M0 in PLAN.md (done earlier) or with the shell-side suggestion MVP of the previous report section 8
   (not done).
4. Nuance (predictions line): the verification host also lacked atuin, and carapace's runtime protocol remains
   unverified. Any design below that needs them treats them as external, not-yet-reproduced inputs.

---

## 3. Verified current state (baseline for all designs)

Labels: Implemented = present in code today; the rest is designed or pending. File references are to this checkout.

### Tabs, cwd, session

- Implemented: 32 px Rune tab bar, open/switch/close/cycle, hover and middle-click close, per-tab PTY/session, new
  tabs inherit active cwd (crates/cacharrito/src/ui/tabs.rs, ui/app.rs).
- Implemented: last-cwd only, in $XDG_STATE_HOME/cacharrito/state.toml, schema-version 1, 0700/0600, corrupt or future
  state ignored (crates/cacharrito-config/src/state.rs, SessionState{last_cwd}).
- Implemented: --working-directory is the only Cacharrito CLI argument (crates/cacharrito/src/cli.rs; unknown
  arguments are rejected).
- Designed, core only: split tree (session/layout.rs: split_leaf, remove_leaf, neighbor, adjust_ratio) and
  SessionManager split/close/ focus_direction/resize_focused. The UI paints a single focused pane.
- Pending: tab drag/reorder/rename, multi-tab or layout restore, process resurrection (explicitly not v1, ARCHITECTURE
  D13).

### VT, OSC, input

- Implemented: Emulator over alacritty_terminal, ScreenView, TermModes, damage, scrollback caps, DEC 2026 synchronised
  output with the 150 ms timeout (crates/cacharrito-core/src/vt/engine.rs).
- Implemented: OscRouter for 0/2, 7, 8, 52, 133 A/B/C/D with payload caps (1 MiB default, 8 MiB for OSC 8/52);
  incremental state across chunks (crates/cacharrito-core/src/osc/mod.rs).
- Implemented: LinkTable per row, hyperlink_at, SearchQuery and Emulator::search in the core.
- Implemented: Kitty keyboard encoding preserves modifiers; bracketed paste sanitises the embedded terminator
  (session/encoder.rs).
- Pending: OSC 9/99/777 notifications; mouse reporting and focus 1004 mapping in the UI layer (documented pending in
  ARCHITECTURE §5); Unicode/input acceptance suites M2 and OSC acceptance M3.

### Config, themes, hot-reload, keybindings

- Implemented: layered TOML (defaults, system, includes, user, CLI), recursive table merge, keybindings merged by
  chord, accumulating diagnostics, Alacritty-compatible themes, EN/ES catalogues with parity test, polling watcher
  with debounce and last-known-good (crates/cacharrito-config/src/).
- Implemented in UI: pump_reload/apply_loaded apply reloaded config, theme resolution, appearance, language and
  bindings live (crates/cacharrito/src/ui/app.rs). ARCHITECTURE section 8 still says the UI loads config once; that
  sentence is stale (section 9).
- Implemented: font.ligatures (default false) reaches Rune text features (crates/cacharrito/src/ui/appearance.rs).
  Emoji/shaping correctness is Pending validation (risk H2).
- Implemented config-side: keybindings for 18 actions exist in the schema, but the UI supports 11 (ui/keys.rs
  is_supported); Split, Search, CommandPalette and OpenSettings chords deliberately fall through to the PTY instead of
  becoming no-ops.
- Pending: diagnostics banner for rejected reloads (stderr only today); --check-config and sibling CLI flags (planned
  in docs/USAGE.md); theme = "auto" following the XDG portal (resolves to dark today); Settings UI (strings and
  toml_edit save exist; no page).

### Shells and snippets

- Implemented: one global general.shell; ShellSpec{program,args,cwd,env} consumed at spawn and not retained
  (pty/shell.rs, pty/mod.rs); TERM_PROGRAM=cacharrito injected; Unix resolution passwd, then $SHELL, then /bin/sh;
  Windows resolution pwsh, then powershell, then cmd.
- Implemented: manual opt-in snippets for bash/zsh/fish emitting OSC 7/0/133 A/C/D. The snippets never edit rc files;
  enabling is one documented line in the user's rc (assets/shell-integration/README.md).
- Pending: pwsh snippet; OSC 133 B emission; terminal-side anything (ghost, popup, menus, links UI) — zero hits for
  ghost/popup/menu code.

### Architecture constraints that bind every design below

- Only crates/cacharrito may depend on Rune. Core and config never depend on Rune, wgpu, winit or Wayland; CI checks
  the dependency tree.
- Rune stays the only windowing/GPU/text/input stack and the only Wayland connection. No second wgpu, winit, vte or
  i18n engine.
- Toolchain 1.99.1 and the Rune git pin are fixed; Cargo.lock is canonical. Dependency changes belong to M0 or an
  explicit Main task.
- Core contract is frozen at M0 (PLAN.md §2): plain structs across boundaries, core with no file I/O. Relaxing that is
  a Main decision (open question A6 in section 8), not a worker decision.
- Output is untrusted: OSC 52 reads denied by default, links never auto-open, payloads capped. Any new surface
  inherits this posture.

---

## 4. Design A — own predictions, phased and gated

### 4.1 Recommendation in one paragraph

Do not build a full own engine yet. First close Increment 0 and prove, with a read-only prototype, that the current
editable line can be reconstructed without owning the editor. If and only if that passes, the first viable engine is a
history predictor over lines observed in the own PTY, painted as a decoupled Rune overlay, off by default, accepted by
a dedicated chord separate from shell keys. External completers come later, behind a lexer oracle. Everything
in-process (WASM, Lua, native plugins) and all OSC suggestion payloads stay shelved.

### 4.2 Boundary: pure core vs I/O outside the core

- Implemented contract: cacharrito-core performs no file I/O; its public types are plain structs (PLAN.md §2, core lib
  docs). The binary crate owns filesystem and process concerns.
- Designed consequence: LineTracker and the predictor are pure core logic over in-memory inputs (bytes already
  scanned, ScreenView snapshots, UiInput observations, plain data fed in by the caller).
- File-backed sources (HISTFILE import, PATH cache refresh, git ref reading) live in the binary crate (or a future I/O
  helper in config), which reads them and passes plain structs/vectors into the core. The core never opens HISTFILE
  itself.
- Open decision for Main (section 8, A6): relax "core without file I/O" or keep I/O in the binary crate.
  Recommendation: keep the contract; the cost is a thin adapter, the benefit is headless testability, which the
  project explicitly values (ARCHITECTURE §1).
- No Rune below the UI: the overlay is drawn only in crates/cacharrito, reusing the cursor overlay precedent
  (RuneTerminalSurface cursor memo in ui/terminal.rs). Events crossing into core stay plain structs.

### 4.3 Tracking the line without owning the edit

The shell owns the buffer and the cursor. Bash stock redraws exactly its buffer (Readline has no layer outside it), so
any ghost not inserted into the buffer is erased by the next redisplay; ble.sh and PSReadLine paint their ghosts as
ordinary ANSI on the VT grid. The terminal therefore only observes. Three signals exist, in this precedence order:

1. **Shell capability announcement (Designed, highest precedence).** A plugin announces over OSC, re-sent at every OSC
   133 A (prompt start), with a lease of one prompt: "I paint my own suggestions here." The announcement is
   display-only and untrusted; it may silence the terminal's own engine, it may never cause execution. Minimal form:
   parameters on 133, or a 633-style OSC. Only needed if A ever ships.
2. **Announced line.** If a shell integration ever announces the full current line and cursor, that beats any
   reconstruction. Not implemented anywhere in this design's scope today.
3. **Reconstruction from B mark plus cursor (the working candidate).** OSC 133 B marks where the editable line starts;
   the terminal joins wrapped rows in ScreenView from B to the cursor at quiescence (no synchronised-output block
   active, no fresh PTY output pending). It fails or degrades with: multi-line prompts, right prompts (starship), PS2
   continuation, ble.sh redraws (its own ghost is indistinguishable from typed text — the double-suggestion failure),
   wide/combining clusters split across rows, and programs that never emit C.

Supporting signal, never authoritative alone: a shadow of the encoded UiInput stream the UI itself sent. It is
invalidated by kill/yank, history expansion, IME commit boundaries (only Commit reaches the PTY), pointer clicks and
full redraws. Use it only as a cross-check on the reconstruction, and discard it on any mismatch.

Hard rules:

- No B mark seen for this pane, or an expired announcement lease: the own engine stays disabled for that prompt.
  Silence is the safe state.
- Never cache shell identity as authority. Spawn-time shell, foreground process via /proc, and profile_id are birth
  hints or diagnostics only; exec, ssh and tmux invalidate all of them by construction.
- foreground_cwd via /proc on Linux (pty/mod.rs) exists for cwd, not for identity, and stays that way.

### 4.4 Sources, ordered by cost and risk

| Source | Cost | Risk | Verdict |
|---|---|---|---|
| History observed in own PTY between B and C | Low: in-memory bounded ring, no I/O | Secrets in argv (sudo tokens, passwords typed as commands); volatile, purgable | **First source.** Never written to state.toml. Clearable, capped. |
| HISTFILE import, read-only, opt-in | Low-medium: adapter in binary crate | Bash history flushed late (stale); fish_history may contain secrets | Opt-in only, off by default. Parse defensively, cap lines. |
| atuin (external knowledge, not reproduced locally) | Medium-high: own versioned SQLite schema | Coupling to a third-party store format | **Shelved.** Revisit only as an external completer input. |
| PATH scan, first word only | Low: cached directory listing | Staleness; huge PATHs | Phase F3. First-word candidates only. |
| cwd files, lazy | Medium: lexer for quotes plus cache | Lexer bugs; directory churn | Phase F3, from Pane cwd / OSC 7 (Implemented). |
| git refs without executing (HEAD, refs) | Low-medium: plain file reads in adapter | Worktree edge cases | Branch/ref candidates only. |
| git status and similar | Medium: subprocess | Execution surface | Only as external completer (allowlisted), never built in. |
| External completers (carapace, Cobra __complete, clap_complete dynamic) | Medium: lexer plus worker (§4.7) | Code execution via PATH; latency per keystroke | Phase F4, behind E-A4 oracle. carapace runtime protocol unverified. |

History handling rules: model on fish's guards (suppress after backspace, during search, when cursor is non-final
after space/quote) as design input, but every guard is reimplemented here, not copied. Completion order for the
observed-history predictor: exact line-prefix matches first (most recent wins), then validated commands (exists on
PATH, builtin or function), mirroring the shape of fish/PSReadLine behaviour described in the previous report
§2.4/§2.6 (external, verified there).

### 4.5 Acceptance: dedicated chord, anti-leak gates

Shell keys belong to the shell. Right, Tab and Ctrl+f are owned by ble.sh, PSReadLine, fish and zsh widgets;
intercepting them would break shell ghosts and ordinary cursor movement. Therefore:

- New Action accept-suggestion in cacharrito-config keybindings. is_supported returns it only while a terminal-side
  ghost is actually visible for the focused pane. No ghost: the chord falls through.
- Default chord must NOT be Tab or Right. Candidate: Ctrl+Right, which additionally requires the Increment 0 encoder
  fix to survive legacy mode. Alt+Right collides with ble.sh word acceptance; avoid. Final chord is Javier's decision
  (section 8, D1/A2).
- Delivery: inject the suffix as bracketed paste (encode_paste already sanitises the paste terminator — but that
  sanitisation is insufficient alone: accepted text is also rejected if it contains CR, LF, ESC or other controls) or
  as a plain PtyWrite. Never execute on acceptance.
- Gates, all must hold or acceptance is a no-op: prompt zone B..C open and generation unchanged; not alternate screen;
  DEC 2026 sync not active; cursor at end of line; worker generation is current; no PTY output pending in this poll;
  single-line suggestion; bounded length; engine enabled by explicit config (off by default); kill-switch config read
  live.

Residual risk that no gate removes: **echo-off has no detectable signal.** read -s and sudo prompts can be sitting in
a normal-looking zone, and injected bytes would be echoed into a password prompt or swallowed invisibly. This is the
strongest argument against injection. Experiment E-A3b (§7) tests whether termios state can be read from the PTY
master on Linux (pty/unix.rs does not expose it today). This report does not assert that it works; until E-A3b and the
≥30-case zero-leak harness pass, injection stays behind explicit opt-in. Even then, a full-screen program without
alternate screen and without a C mark is indistinguishable from a prompt — accepted residual risk, documented.

### 4.6 Ghost inline vs popup

- Inline first: a Rune overlay sibling of the cursor, grey truncated text at the cursor cell, no wrap, no scroll,
  never written into the ViewBuffer or grid. Copy, search and selection exclude it by construction; the acceptance
  test is grid-hash equality with and without the ghost (experiment E-A2, inheriting E1 of the previous report), with
  at most one stale frame.
- Popup later, only if multiple real candidates exist: a popup anchored at the cursor intercepts Up/Down/Tab and
  fights fish/zsh/Readline menus while covering output. Parked until external completers (F4) produce genuine
  candidate lists.

### 4.7 Plugin mechanism alternatives, with verdicts

| Option | Shape | Cost / risk | Verdict |
|---|---|---|---|
| A. External completers via TOML | User-declared argv arrays (no shell), absolute paths allowlisted, stdin JSON {line,cursor,cwd}, stdout JSON-lines {text,description}, hard timeout, output caps, minimal env, one-shot per request | Medium cost (lexer CURSOR words like COMP_*, worker, config validation). Highest risk of the viable options, but bounded: absolute-path allowlist, 1 MiB output cap coherent with OscRouter, 20-50 ms timeout budget | **Adopt late (F4)**, after E-A4. carapace/Cobra/clap_complete enter with zero new code. |
| B. Own OSC suggestion payloads | Shell sends candidates over OSC; terminal paints | High cost and circular: a shell able to send payloads can paint ANSI itself. Spoofing if execution follows; display-only mitigation | Only the minimum: B zone plus capability announcement. Never suggestion payloads. |
| C. WASM providers | Sandboxed modules in-process | Very high: new dependency collides with canonical Cargo.lock and Main-only pin policy; host API must be designed; pre-alpha maintenance | **Shelved indefinitely.** |
| D. Native/Lua extensibility (WezTerm-style, external) | In-process scripts with terminal API | High; ABI tied to the open Rune pin question (Q1); no sandbox; code execution by design | **Rejected for now.** A subprocess in TOML covers the use case. |
| E. Snippets: manual vs auto-injected | Manual: one rc line (current, Implemented). Auto: BASH_ENV/ZDOTDIR/--rcfile injection at spawn | Manual ~zero. Auto: high — rc ordering, login shells, DEBUG traps, PROMPT_COMMAND conflicts, mutating user environment without per-shell consent | **Manual.** Maybe a future cacharrito --print-shell-integration printer. Auto-injection is a separate decision, never silent. |

External comparison, honestly labelled (previous report §2.8-2.9, verified 2026-12-18, not reproduced here): Warp
keeps a pre-PTY editor with JSON specs and Rust generators; Fig interposed a PTY with TypeScript specs whose
generators execute commands; VS Code draws its own popup fed by OSC 633 while its TerminalCompletionProvider API
remains a proposal; WezTerm, Ghostty, Kitty and Alacritty delegate to the shell. Common lesson: a completion spec is
executable code. The safe boundary in this project is an allowlisted subprocess, never an in-process API.

### 4.8 Performance and security budget for A

- Budgets are ARCHITECTURE §9 targets, not measurements: parse p95 ≤ 2 ms per frame, key-to-present p95 ≤ 16 ms, idle
  CPU < 1%, ≤ 64 MiB PSS per pane. Nothing may be claimed without M12 protocol data in scripts/bench.sh,
  docs/BENCHMARKS.md and docs/perf/ raw artifacts.
- The predictor runs off the UI thread: debounce plus generation-based cancellation, bounded channel (precedent: the
  reaper's bounded pending queue). Reference latency in the wild: PSReadLine's hard 20 ms predictor timeout (external,
  previous report §2.4).
- Double suggestion: when ble.sh, PSReadLine, fish or zsh-autosuggestions paints its own ghost, the terminal engine
  must stay silent. Mechanism: capability announcement lease, or reconstruction failure (their redraws make the
  rebuilt line unreliable — which is itself a signal to stay silent). Stock Bash without ble.sh has no ghost to
  duplicate, but its reconstruction is the most fragile case. Both directions are gated by E-A1/E-A2 evidence, not by
  hope.
- Security: external completer equals code execution from a declared path. Rules: absolute paths only, hard timeout,
  output and candidate caps, never shell=true, never execute because an OSC announcement said so, minimal environment.
  History is treated as potentially secret: volatile memory by default, HISTFILE import opt-in only.

### 4.9 Phases 0-4 and abandonment criteria

- **F0 (Increment 0, prerequisite).** Encoder fix; pwsh snippet; emit B where viable; record PromptMark without
  painting; validate E7 (zones), then E3a, then E3b. Abandon A entirely if E3a/E3b show shell-side ghosts working
  untouched AND E-A1 reconstruction fails its thresholds: the shell-side MVP then already covers the need.
- **F1. Read-only LineTracker prototype.** Pure core module: inputs are the byte scan (B/C marks), ScreenView at
  quiescence, cursor, and the UiInput shadow. Output is (line, cursor, generation) compared against an oracle (editor
  annotation or scripted streams). No overlay, no acceptance, no persistence, no I/O.
- **F2. Inline history ghost.** Only if F1 passes. Observed-PTY history in memory, cursor-sibling overlay,
  suggestions.enabled=false default, dedicated acceptance chord enabled only after the E-A3 harness passes.
- **F3. Richer built-in sources.** PATH first-word, lazy cwd files, git refs. Popup only if multiple candidates become
  real.
- **F4. External completers.** Only after E-A4 lexer agreement ≥ 95% against a Bash COMP_WORDS oracle and latency
  under Javier's threshold.

Abandonment criteria (any one stops the line): reconstruction below 95% on the advanced corpus; ghost
indistinguishable from shell ghost in more than a handful of ble.sh cases; any leaked byte in the E-A3 harness;
termios echo state unreadable AND leak cases non-empty; M12 measurement showing the overlay breaking parse or latency
budgets.

Profiles (design B) are independent of A. Where A mentioned profiles in passing as [[profiles]] arrays, **design B's
[profiles.<id>] table schema in section 5 governs**.

---

## 5. Design B — VS Code-style shell profiles, bounded

### 5.1 Recommendation in one paragraph

Named TOML profiles in cacharrito-config ([profiles.<id>] mapping to a flat ProfileConfig, no Rune involved) plus a
--profile <id> CLI flag fix the birth shell per tab, reusing the existing ShellSpec at spawn. A Rune selector next to
the plus button arrives only when menu infrastructure exists (M10, deferred today). A profile is a birth hint, never a
live authority: after exec pwsh inside a "bash" profile, PSReadLine works exactly the same, because the plugin — not
the profile — paints.

### 5.2 Verified starting point

- Implemented: ShellSpec{program,args,cwd,env} in core (crates/cacharrito-core/src/pty/shell.rs), consumed at spawn
  (pty/mod.rs), not retained in TerminalSession or Pane. Unix default shell: passwd entry, then $SHELL, then /bin/sh.
  Windows: pwsh, then powershell, then cmd. TERM_PROGRAM=cacharrito is injected at spawn.
- Implemented: single global general.shell (config schema/lib), layered loading defaults → system → includes → user →
  CLI, recursive table merge (scalars/arrays replaced, keybindings merged by chord), toml_edit-based save preserving
  comments, accumulating validation.
- Absent today (rg-verified): any profile concept in crates/. The spawner holds one immutable CoreConfig built once in
  setup(); the plus button is a plain 28 px button with no chevron; TabEntry carries no profile; SessionState persists
  no profile; hot-reload replaces config/appearance/bindings but does not rebuild the spawner, so general.shell stays
  restart-required (docs/CONFIG.md).

### 5.3 Concrete TOML schema (Designed, governing form)

A table per id, mirroring [keybindings] (per-chord map) rather than an array: it merges cleanly under the existing
recursive merge, avoids array reordering surprises on save, and displays alphabetically by name in any future selector
(BTreeMap order), not declaration order.

    schema-version = 1

    [general]
    shell = "/bin/bash --login"
    default-profile = "bash"

    [profiles.bash]
    name = "Bash"
    program = "/usr/bin/bash"
    args = ["--login"]
    env = { EDITOR = "nvim" }
    cwd = "~/src"
    icon = "bash"
    hidden = false
    predictions = "shell"

    [profiles.powershell]
    name = "PowerShell"
    program = "pwsh"
    args = ["-NoLogo"]
    predictions = "shell"

Minimal valid form: default-profile = "bash" plus [profiles.bash] with program = "/usr/bin/bash". Legacy alternative:
command = "..." parsed by the existing parse_command_line — exactly one of program/args-form or command-form (XOR,
validated). icon defaults to the program basename and is inert until phase 3; hidden hides from the selector only,
never from --profile. predictions is stored and validated in v1 but behaviourally inert (section 5.6).

Designed Rust shapes (config crate, no Rune, no core dependency): CacharritoConfig gains profiles: BTreeMap<String,
ProfileConfig> and general.default_profile: Option<String>. ProfileConfig{name: String, program: String, args:
Vec<String>, env: BTreeMap<String,String>, cwd: Option<PathBuf>, icon: Option<String>, hidden: bool, predictions:
PredictionMode}. PartialConfig gains an optional profiles map of optional-field sections; merge is per id (fields
replace, env merges per key). spec.rs declares the keys (single source for JSON Schema generation and unknown-key
warnings). save.rs gains a profiles branch in apply_edits before any Settings UI exists, so a future settings page can
never silently drop profiles on save. Conversion ProfileConfig → ShellSpec happens in the binary crate at spawn
(config must not depend on core types).

### 5.4 Precedence rules (Designed, falsifiable)

Birth-shell precedence: --profile CLI > general.default-profile > general.shell (legacy) > default_shell() > platform
fallback (/bin/sh or cmd.exe).

Spawn cwd precedence: --working-directory CLI (first tab only) > profiles.<id>.cwd > cwd inherited from the active tab
(+ button and Ctrl+Shift+T) > start_cwd resolution (CLI > explicit home/inherit > last-cwd state > fallback) >
ShellSpec::from_config fallback.

Falsifiable consequence: a profile with a fixed cwd, opened from a tab sitting in another directory, is born in the
profile cwd, not the inherited one. If Javier prefers the reverse (section 8, B2), the order changes in exactly one
place.

### 5.5 Validation (Designed, accumulate-never-block)

Validation follows the existing model: diagnostics accumulate; only --check-config turns them into exit codes (0 valid
/ 2 invalid / 1 I/O). Rules: default-profile naming a missing id is a semantic error; neither or both of
program/command is an XOR error; empty name is an error; env keys must match [A-Za-z_][A-Za-z0-9_]*, and overriding
TERM_PROGRAM is a warning (it would break plugin detection); nonexistent or non-directory profile cwd is a warning
with runtime fallback; a nonexistent absolute executable path is a warning; a bare program name is NOT validated
against the local PATH (config must stay reviewable on another machine); predictions = "terminal" is an unknown-value
error in v1 — no dead enum variants reserved before experiments justify them.

### 5.6 The predictions field (inert in v1)

predictions = "auto" | "none" | "shell", per profile, stored and validated, behaviourally inert until design A proves
itself:

- "shell": expect the shell's own plugin (ble.sh, PSReadLine). The terminal does nothing. This is today's only
  reality.
- "none": future terminal-side features (overlay/injection from design A) stay off for panes born under this profile.
  It never filters PTY bytes: exec pwsh inside a "none" bash profile still paints its own ghost, because bytes are
  bytes.
- "auto" (default): a basename birth hint (bash → shell, pwsh → shell) that expires with the first prompt and decides
  nothing by itself.

A future "terminal" value is added only if experiments E-A1/E-A2/E-A3 justify an own engine. The real short-term lever
for plugins needs no code: profile env plus the user's rc files.

### 5.7 Passive auto-detection (Designed, phase 2-3)

Detect without executing anything, ever:

- Candidates: bash, zsh, fish, pwsh, nu, xonsh found on PATH (Unix: executable bit; Windows: existing find_on_path
  helper) plus entries from /etc/shells on Unix. This covers each other's blind spots: on the verification host
  /etc/shells listed only sh/bash/rbash/git-shell variants — PATH finds the rest, /etc/shells adds login shells PATH
  may miss.
- Dedupe by canonical path. Display name from a small curated map (pwsh → PowerShell, nu → Nushell) or the file stem.
- No extra Wayland/D-Bus connection: pure filesystem/PATH work, keeping Rune as the only connection (ARCHITECTURE
  rule).
- Missing executable handling: detected entries always exist by construction; an explicit TOML profile pointing at a
  missing binary gets a validation warning, a disabled "(not found)" selector item, and a visible spawn error with no
  new tab (pattern: action_new_tab logs and returns false). No silent fallback for an explicit --profile. For a broken
  default-profile at startup: proposed fallback chain general.shell → default_shell() with a stderr notice pending
  Javier's decision (section 8, B1); the alternative is a hard error like --profile.
- Detected/profile_id identity is at most a UI birth label. It never decides behaviour and is not persisted in
  state.toml in phase 1.

### 5.8 CLI --profile (Designed)

Same parser as --working-directory (crates/cacharrito/src/cli.rs): --profile <id> and --profile=<id>; empty or missing
value exits 2; repeated flag: last wins; ids are case-sensitive exact matches; unknown id at startup is exit 2 with
the sorted profile list in the message (mirror of the nonexistent-directory error). --profile fixes the birth shell
for the window default (plus button and Ctrl+Shift+T) until restart; a future per-tab selector may disagree per tab.
It composes with --working-directory (CLI cwd applies to the first tab only). Under --scene/--snap/--headless it is
accepted and documented as a no-op, since nothing spawns. Wiring: Cli{profile: Option<String>}; a new
SessionManager::open_tab_with_shell(size, ShellSpec, cwd) delegating to an extended PaneSpawner, with the ShellSpec
resolved by the UI layer from CacharritoConfig; existing mocks adapt.

### 5.9 Selector UI next to the plus button (Designed, blocked on M10)

Today there is no menu/popup primitive in ui/tabs.rs or the crate, and M10 (context menu and hyperlinks) is deferred
in PLAN.md. Design, for when that infrastructure exists:

- The plus button stays exactly as today (window-default profile). A separate chevron with its own hit target opens
  the selector; the two never share a button.
- Menu anchored below the 32 px tab bar, clamped to the window, with menu/menuitem roles and EN/ES labels at catalogue
  parity (i18n test).
- Items: non-hidden profiles sorted by display name, window default marked; detected-but-unconfigured shells offered
  as one-click birth shells; hidden or missing-binary profiles disabled with "(not found)" and the path as tooltip.
- If one or zero options are selectable, the chevron is NOT rendered. A chevron that opens a one-item menu is noise.
- Keyboard: Up/Down/Enter/Esc are consumed by the menu without leaking to the PTY (precedent: keys.rs chords are
  consumed even when the action is a no-op); focus returns to the terminal afterwards.
- No per-profile chords in v1: that would require parameterising keybind::Action, a separate decision.

If Rune menus never arrive, TOML+CLI remains the complete product; an ad-hoc menu duplicating M10 is explicitly
rejected.

Explicitly out of v1 for profiles: per-profile themes and keybindings (today single global appearance/bindings;
per-tab theme would break appearance memoisation — cost flagged in section 8, B4), per-profile icons/colours beyond a
stored label, automation profiles, mux domains, JSON fragments and GUIDs (contrast VS Code/Windows Terminal, external
knowledge from the previous report §6.1).

### 5.10 Phases 1a/1b/1c/2/3/4, each with a falsifiable criterion

- **1a. Schema.** profiles + default-profile in schema/spec/save/ validate with merge and cross-check tests, config
  crate only. Falsifiable: the example TOML loads with zero UnknownKey diagnostics; --check-config rejects XOR
  violations and a dangling default-profile.
- **1b. Spawn wiring.** ShellSpec resolution from profiles, Cli.profile, new-tab spawn path, cwd precedence.
  Falsifiable: --profile zsh opens zsh; unknown id exits 2 listing ids; a second tab inherits cwd unless the profile
  fixes one; bare program names spawn via the platform lookup (CommandBuilder behaviour verified here, not assumed).
- **1c. Docs.** CONFIG.md and USAGE.md in EN/ES sync. Falsifiable: every documented example executes against
  --check-config.
- **2. Passive detection.** PATH plus /etc/shells, dedupe, no execution. Falsifiable: on the verification host it
  lists only existing shells and starts no process (asserted in tests with a counting spawner).
- **3. Selector chevron.** Requires M10 menu infrastructure. Falsifiable: keyboard-only selection works; plus button
  and Ctrl+Shift+T behaviour unchanged; chevron absent with ≤1 option.
- **4. Activate predictions.** Requires design A gates E-A1/E-A2/E-A3. Falsifiable: predictions="none" panes never
  show terminal-side acceptance in tests, and never filter a byte of PTY output.

Risks: bare-name spawn lookup is platform behaviour to verify in 1b; profile env overriding TERM_PROGRAM breaks plugin
detection (warned, section 5.5); editing a profile never mutates live panes (documented as restart-per-tab, which is
still better than general.shell's restart-per-window); a future state.toml profile field could resurrect dead shells,
hence not persisted in phase 1; on Arch, pwsh must be installed by the user (absent on the verification host), while
on the Windows dev host pwsh is already the default shell; per-OS profile paths are out of v1 scope.

---

## 6. Table C — candidate catalogue after the MVP

Scoring is qualitative (Benefit/Cost: low, medium, high). "Dep." cites design A (own predictions), design B (profiles)
or other candidates. External terminal behaviour in the rationale is external knowledge as labelled in the header.

| ID | Candidate | State today | Benefit | Cost | Dep. | Infra needed | Main risk |
|---|---|---|---|---|---|---|---|
| C1 | Search in scrollback (chord, next/prev, count, highlight) | Core done (SearchQuery, Emulator::search); no UI | High | Medium-low | None | Rune bar/field; optional cancellable worker if measured | Regex cost on UI thread; invalid-pattern UX |
| C2 | Clickable OSC 8 links (Ctrl+click, allowlist) | Core done (LinkTable, hyperlink_at); UI discards | High-medium | Low-medium | C10 optional | UI hit-test; open via portal/Rune unverified, else copy URI | Untrusted URIs; file:// surprises |
| C3 | Split panes UI (H/V, focus, collapse-on-close) | Core tree done+tested; UI single-pane | High | Medium | None | N surfaces/buffers, geometry, divider, per-pane resize | Single-ViewBuffer assumption; damage budgets per pane |
| C4 | Tab rename + drag/reorder | Absent | Medium | Low rename / medium drag | None | Core manual-title flag; Vec reorder; Rune drag on tabs | Manual title vs OSC 0 precedence |
| C5 | Multi-tab session restore (layout+cwd only) | Only last_cwd persists | Medium-high | Medium | C3 for layout | state.toml v2, ignore-future migration, N-tab spawn | Stale cwds; never store command lines |
| C6 | Bell badge (a) + desktop notifications OSC 9/99/777 (b) | Bell event exists, discarded; 9/99/777 unparsed | Medium | Low (a) / medium (b) | None | (a) tab UI; (b) portal via Rune unverified | Spam from untrusted output; rate-limit, opt-in |
| C7 | CLI config flags (--check-config etc., -e, --help/--version) | Planned; exit_code helper exists | Medium | Low | None | cli.rs parser extension | Minimal |
| C8 | Hot-reload rejection banner | Rejected → stderr only | Low-medium | Low | None | UI banner state from ReloadEvent | Minimal |
| C9 | Mouse reporting + focus 1004 forwarding to apps | Encoder modes exist; UI forwarding pending per ARCH §5 | Medium | Low-medium | None | UI event routing by TermModes | Local selection vs app mouse conflicts |
| C10 | Context menus (terminal + tabs) | Strings exist; no UI | Medium | Medium | Enables C2 alt-path, C11 areas | Rune popup; xdg_popup grab pending on Arch (M10) | Wayland grab; keyboard/focus return |
| C11 | Settings UI (appearance/language/keys/font) | No page; save.rs ready | Medium | Medium-high | C10 infra shared | Rune form fields (IME pending Arch); toml_edit save | Corrupting user config; mitigated by save.rs |
| C12 | Command palette | Action defined, filtered out in UI | Low today (~11 supported actions) | Medium | C10/C11 | Overlay list + filter input | Cost exceeds value until actions grow |
| C13 | theme = "auto" follows KDE portal colour-scheme | Resolves dark; TODO portal | Medium (KDE fit) | Medium | None | Portal read via Rune unverified | Accent-vs-palette confusion (must stay chrome-only) |
| C14 | TOML profiles phase 1 (design B) | Absent | Medium-low today | Low-medium | Independent | config schema/save/validate + spawn wiring | Birth-hint mistaken for live identity |
| C15 | Unicode/emoji validation sweep (scenario, not feature) | Suites M2 pending; OFF-default ligatures wired | Medium correctness | Low to validate / high if fork needed | None | Arch/KDE matrix incl. fcitx5, fractional scale | Rune grapheme/width gaps (H2) may force fork choice |
| C16 | Sixel / Kitty graphics / APC images | Explicitly not v1 (ARCH §1) | Low-medium niche | High | None | Decode caps, textures via Rune, damage/resize/scrollback work | Decompression bombs; memory |
| C17 | Multi-window, single-instance, daemon/resurrection | Not v1 (D13, Q4) | Low | High | None | Rune multi-window; instance forwarding | Different product; scope creep |
| C18 | OSC 133 command blocks UI (jump to prompt, copy output) | Marks parsed, discarded | Medium | Medium | B-mark from Increment 0 | Zone storage per pane in UI/core events | Mis-zoning complex prompts (E7) |

### Why this order (1-2-3), and what follows

C1 first: it is the only candidate whose expensive part is already finished and tested in the core, it needs no new
protocol surface, no A/B dependency and no portal validation, and finding text in scrollback is a daily operation in
every comparable terminal. C2 second: likewise core-finished; its risk is policy (which schemes may open, on what
gesture) and one unverified platform API with a graceful degradation (copy URI). C3 third: the highest long-term value
— splits are the standard developer workflow replacement for a second window — but the only one requiring new UI
architecture (multiple live surfaces where today a single focused ViewBuffer is assumed, ARCHITECTURE §7), so it goes
after two shippable increments have banked value and flushed out any Rune overlay/input lessons C1/C2 will teach
(search field IME, hover/click routing).

Fast-follows C7/C8/C6a/C4-rename are deliberately unranked among themselves: each is small enough to land inside
another increment's margin. C5 (restore) waits for C3 because layout is its payload. C14 (design B phases 1a/1b) is
independent and can ride along with C7 whenever config/CLI is opened. C12, C16, C17 stay parked per section 1.

---

## 7. Pending validation: experiments with measurable gates

All thresholds below are criteria to pass or abandon, not aspirations. No performance number may be cited without the
M12 protocol (fixed governor/font/geometry, A/B/A/B order, medians and p95, raw JSON in docs/perf/). "External" marks
knowledge not reproduced locally.

- **E7 (inherited, gate for A). Prompt zones.** Snippets emit B; UI records zones. Corpus: 1- and 2-line prompts,
  starship-style redraws, right prompts, PS2 continuation, ble.sh re-renders. Success: exact zone 100% simple corpus,
  ≥ 95% advanced. Failure on any simple case: fix snippets before anything downstream.
- **E3a (inherited). ble.sh untouched inside Cacharrito.** Capture ghost SGR, cursor save/restore, erase-EOL, DA/CPR
  replies, acceptance keys, PS0/DEBUG-trap interaction. Success: ghost plus acceptance work with zero terminal changes
  beyond Increment 0's encoder fix. Failure: enumerate concrete byte-stream defects as fidelity bugs.
- **E3b (inherited). PSReadLine/pwsh.** InlineView, ListView, one minimal predictor plugin (external mechanism,
  previous report §2.4). Success: works with only the pwsh snippet added. Blocked until a host with pwsh exists; still
  blocked today on the verification host.
- **E-A1. Read-only line reconstruction (gate for F2).** Oracle-tagged streams: Bash+snippet, starship prompt, fish,
  zsh. Success: 100% simple single-line, ≥ 95% advanced (multi-line, right prompt, PS2, ble.sh redraw corpus). Abandon
  A if < 95% or if shell ghosts are indistinguishable from typed text in more than rare ble.sh cases.
- **E-A2. Decoupled overlay (inherits E1).** Grid hash identical with and without ghost; copy/search/selection exclude
  ghost; truncation at right edge without wrap; at most one stale frame after acceptance or cancellation. Any grid
  mutation is failure.
- **E-A3. Injection harness (inherits E2, riskiest).** ≥ 30 cases: multi-line/PS2, non-final cursor, echo-off (read
  -s, sudo), full-screen programs with and without alt-screen, program reading stdin, redraw races, double-accept
  against a shell-owned Right. Success criterion is absolute: **zero leaked bytes**. One leak keeps injection
  opt-in-off regardless of other results.
- **E-A3b. termios from the master.** Test whether slave termios (echo flag) can be read from the Linux PTY master
  (not exposed by pty/unix.rs today). Success makes echo-off detectable and upgrades E-A3's odds; failure leaves
  echo-off as an accepted residual risk. This report asserts neither outcome in advance.
- **E-A4. External completer lexer oracle (inherits E4/E5).** Rebuild COMP_WORDS-style tokens from B-zone + cursor;
  oracle is real Bash completion. Cases: quotes, VAR=x cmd --flag="a b", mid-word cursor,
  separators/pipes/redirections, multi-line. Success: ≥ 95% word agreement and p95 under Javier's threshold (proposed
  50 ms; reference external budget: PSReadLine's hard 20 ms predictor timeout). carapace runtime protocol must be
  verified here, not assumed.
- **M12 measurement.** Parse budget, repaint commits, key-to-present latency, idle CPU and PSS per pane on the real
  Arch machine, via scripts/bench.sh with raw JSON. Gates C1's worker question, C3's per-pane damage cost, and every
  A-phase performance claim.

---

## 8. Open questions for Javier (D table, consolidated)

"Closed with evidence" means the repository/code settles it; everything else needs a Javier (or Main, where noted)
decision. Recommendations are costed so a decision is a pick, not a research project.

| # | Question | Status | Recommendation and cost |
|---|---|---|---|
| D1 | Acceptance ownership and key: shell always owns acceptance in the MVP? Dedicated chord for terminal-side acceptance later? | Open (policy ratification) | Yes to shell ownership now; no global Right/Tab interception ever. Dedicated chord (candidate Ctrl+Right after encoder fix) only behind E-A1..A3. Cost of deferring A: zero; cost of A: gated phases in §4.9. |
| D2 | pwsh: Linux target via installed pwsh, or Windows dev host only? | Open | Linux: supported-if-installed, best-effort, never bundled; Windows host stays dev-only per ARCHITECTURE. Cost: snippet (low) + E3b when a pwsh host exists. |
| D3 | Snippets: auto-injected at spawn or manual rc opt-in? | **Closed with evidence: manual.** Snippet headers and README implement and document manual opt-in; nothing edits rc files. Reopening means a new explicit decision (env injection per shell), never silent. |
| D4 | Licences: ble.sh unverified (single-source BSD claim); bash-completion GPL-2.0; own licence Q2 | Open | Bundle neither; document ble.sh as user opt-in; system bash-completion only. Q2 remains Javier's. Cost: zero. |
| D5 | Retain spawn-shell basename (or profile_id) as a tab label? | Open | Hint-only label until first OSC 0 title replaces it; never authority. Cost: low (one stored field). |
| D6 | TOML profiles timing: now, later, relative to own predictions? | Open | Independent: land phases 1a/1b when config/CLI is next touched (rides with C7), before or after A is irrelevant. Cost: low-medium. Governing schema is [profiles.<id>] (§5.3), superseding any [[profiles]] phrasing. |
| D7 | E-A4 thresholds: p95 < 50 ms and ≥ 95% word agreement as gates? | Open | Adopt as proposed gates; reference budget 20 ms (PSReadLine predictor, external). Decided when E-A4 is scheduled. Cost: zero now. |
| D8 | Profile selector UI (phase 2/3) timing? | Open | Only after M10 menu infrastructure exists; TOML+CLI is complete without it. Cost: medium-high, blocked. |
| D9 | Correct docs/architecture/01 shell order to passwd → $SHELL? | **Closed with evidence: code wins.** pty/shell.rs + pty/unix.rs getpwuid implement passwd → $SHELL → /bin/sh. Owner Main fixes the doc; no code change. |
| Q1 | Rune revision/fork set confirmation (037b027 candidate) | Open, with a documented discrepancy (§9) | Pin is present in Cargo.toml; confirmation as a decision is still listed open in AGENTS.md. Javier/Main reconcile; this report does not close it. |
| Q2 | Own licence + final reverse-DNS app id | Open | Javier's alone (AGENTS.md). Not pre-empted here. |
| B1 | Broken default-profile at startup: fallback chain or hard error like --profile? | Open (design B) | Proposed: fallback general.shell → default_shell() with stderr notice. Alternative hard error costs one startup-failure mode. Javier picks. |
| B2 | Profile fixed cwd vs inherited active-tab cwd: which wins? | Open (design B) | Proposed: profile cwd wins (§5.4), one-line precedence change if reversed. |
| B3 | Selector order: alphabetical by name vs declaration order? | Open (design B) | Proposed alphabetical (BTreeMap, stable under save/merge). |
| B4 | Per-profile themes/keybindings ever, or shell-only profiles forever? | Open (design B) | Recommend shell(+env/cwd) only in v1; per-tab theme breaks appearance memoisation. Revisit only with a costed design. |
| B5 | predictions field: opt-in engine vs on-by-default if A ever ships? | Open (A+B) | Recommend off by default ("shell" expectation; "none" hard-off per profile). Inert until A gates pass. |
| A1 | Own engine default: opt-in only, or on if prototype passes? | Open (consolidated in D1/B5) | Opt-in only; acceptance chord inert without a visible ghost. |
| A2 | Acceptance chord choice (Ctrl+Right candidate needs encoder fix; Alt+Right collides with ble.sh) | Open | Javier chooses after Increment 0; must not be Tab/Right. |
| A3 | Import HISTFILE at all? (fish_history may hold secrets) | Open | Default: observed-PTY history in memory only. Import is opt-in per source, never for fish telemetry-style stores without explicit consent. |
| A4 | Emit B in shipped snippets despite theme-conflict note in snippet README? | Open | Needed for any zone-based feature; test E7 decides viability per shell. Cost: snippet change + E7 corpus. |
| A5 | Completer allowlist: absolute TOML paths only, or user PATH names? | Open | Recommend absolute paths only for v1 of F4. PATH names reopen hijack surface. |
| A6 | Relax "core without file I/O" (Main, frozen M0 interfaces) or keep I/O in binary crate? | Open (Main) | Recommend keep contract; adapter in binary crate feeds plain data to core (§4.2). |

---

## 9. Minor lateral corrections (separate note, files not changed here)

Recorded for their owners; this report changes none of these files.

1. **docs/USAGE.md validation checkbox.** "Validate real usage on Arch + KDE Plasma + Wayland" is still unchecked. The
   2026-12-18 daily-use self-report partially satisfies it for the base terminal; the formal matrix (IME, fractional
   scaling, clipboard/primary ownership) remains open. Annotate, do not just tick.
2. **ARCHITECTURE.md section 8 hot-reload.** It states the Rune UI loads config once and applying reloads is pending.
   Code contradicts this: ui/app.rs pump_reload/apply_loaded apply reloaded config, appearance, language and bindings
   live. Still true and still missing: the diagnostics banner (Rejected goes to stderr only, candidate C8).
3. **Q1 discrepancy.** AGENTS.md lists Q1 (Rune revision confirmation) as open with Javier, while
   ../mypc-platform/projects/cacharrito/status.md (2026-12-18) records "Rune 037b027 confirmado en Cargo.toml". Both can be
   literally true — pin present in Cargo.toml versus decision taken — but the pair reads as settled and unsettled at
   once. Main should reconcile the wording in one place.
4. Theme = "auto" documentation versus behaviour: docs describe portal following; code resolves auto to dark with a
   portal TODO in app.rs. Docs should mark it pending until C13 lands.

---

## 10. Method and sources

Local, verified 2026-12-18 in this checkout: AGENTS.md, docs/ARCHITECTURE.md, docs/PLAN.md, CONTRIBUTING.md,
docs/USAGE.md, docs/CONFIG.md, docs/research/autocomplete-suggestions.md (read in full), crates/cacharrito-core (vt,
osc, pty, session incl. layout.rs and encoder.rs), crates/cacharrito-config (schema, merge, validate, loader/ save,
watch, state, keybind, theme), crates/cacharrito (ui/app.rs, ui/tabs.rs, ui/keys.rs, ui/terminal.rs, ui/appearance.rs,
cli.rs), assets/shell-integration/, and ../mypc-platform/projects/cacharrito/status.md.

External knowledge (Warp, Fig, VS Code profiles and OSC 633, Windows Terminal, iTerm2, WezTerm, Ghostty, Kitty,
Alacritty, Nushell/Reedline, fish reader, zsh-autosuggestions, atuin, carapace, Cobra/clap_complete, PSReadLine
predictor timeouts) is **not reproduced locally**; where used, it rests on the previous report's 2026-12-18
verification (its §2, §6.1, §13) and is labelled external at each use. Unverified items inherited from there remain
unverified: ble.sh licence and canvas sanitising, carapace runtime protocol, WezTerm popup absence, Amazon Q/Kiro
terminal autocomplete status.

Nothing in this report authorises a dependency, pin or toolchain change, a licence choice, or a git operation.
Implementation remains one owner per path under PLAN.md, with interface changes routed through Main.
