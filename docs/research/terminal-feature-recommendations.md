# Terminal feature recommendations: what to build next, and what not to

**Project:** Cacharrito (#002), a native terminal emulator in Rust whose entire UI is drawn by
Rune · **Type:** research and recommendation report · **Date:** 2026-12-18 · **Status:**
research only. Nothing in this report is implemented by virtue of being described here.

**Labels used throughout:** **Implemented** = verified in this checkout's code or docs;
**Designed** = proposed with a concrete shape (e.g. in `docs/PLAN.md` or
`docs/research/post-mvp-roadmap.md`); **Pending validation** = claimed by a source or by static
inspection but not exercised against a running Cacharrito on the real Arch + KDE machine.
External-terminal claims are summarised from official documentation checked on 2026-12-18
(section 11); they are not reproduced locally and were not re-tested.

**Open decisions left untouched:** Q1 (final Rune revision/fork set, pinned at
`037b02768f45a04c81775a2c343dbeda7373f67f`) and Q2 (project licence) are Javier's decisions.
This report does not settle, recommend, or change either. Toolchain (Rust 1.99.1) and
`Cargo.lock` are likewise untouched.

**A note on superseded advice:** earlier research in this repository
(`docs/research/post-mvp-roadmap.md` section 5, design B; `docs/research/autocomplete-suggestions.md`
section 6) proposed VS Code-style shell profiles. **That proposal is superseded by the user's
closed decision in section 2 below.** Where this report mentions profiles, it does so only as a
comparative note about other terminals.

**A note on the working tree:** at the time of writing (2026-12-18) this checkout carries
pre-existing uncommitted work by others (xterm modifier encoding in
`crates/cacharrito-core/src/session/encoder.rs`, a `pwsh` shell-integration snippet, ble.sh
opt-in documentation, icon/README changes). Those changes are **not** part of this report, are
not counted here as shipped, and remain pending validation on the real Arch machine (E3a/E3b in
`docs/research/autocomplete-suggestions.md`). They do not affect the ranking below except where
noted.

---

## 1. Executive summary and method

### Method and sources

- **Internal sources (read in full and contrasted against the code):** `AGENTS.md`,
  `docs/ARCHITECTURE.md`, `docs/PLAN.md`, `CONTRIBUTING.md`, `docs/research/post-mvp-roadmap.md`,
  `docs/research/autocomplete-suggestions.md`, plus `docs/USAGE.md`, `docs/CONFIG.md` and
  `docs/BUILD.md` for configuration and packaging claims.
- **Code verification:** every claim about Cacharrito below was checked against the source
  (file/line citations where it matters). Claims that could not be verified are labelled
  Designed or Pending validation, never Implemented.
- **External sources:** official documentation for eight terminals — Kitty, Ghostty, Alacritty,
  WezTerm, Windows Terminal, VS Code, iTerm2, Warp — checked on **2026-12-18** (section 11).
  Only behaviour those sources state is summarised; nothing beyond them is invented.

### Headline conclusions

1. **Tabs always open the configured default shell. There will be no profile selector**
   (section 2). This matches Alacritty's single-global-shell model and is a deliberate
   divergence from Windows Terminal / VS Code / iTerm2.
2. **Keep the existing order from `post-mvp-roadmap.md`: C1 scrollback search → C2 clickable
   OSC 8 links → C3 split-pane UI.** The external comparison reinforces it: search and
   clickable links are table stakes everywhere; splits are universal but are the only one of
   the three needing new UI architecture, and Cacharrito's core cost for all three is already
   sunk (section 6).
3. **Cheap fast-follows** (bell badge, prompt-to-prompt navigation with ✓/✗ decorations,
   copy-last-command-output, manual tab rename, multi-line paste warning) can be slotted
   after C3 — or between increments if their cost stays as low as estimated.
4. **Do not build now:** inline images by three protocols at once, a session daemon/mux with
   attach-detach and process resurrection, Warp-style Blocks with cloud AI, executable regex
   triggers, a built-in GUI editor, and a complete settings UI (section 6).

---

## 2. Closed decision: tabs open the configured default shell — no profiles

**Decision (Javier, 2026-12-18):** every tab opens the shell configured in `[general] shell`.
There is **no profile picker** in the style of VS Code or Windows Terminal. If the user wants
PowerShell, they type `pwsh` inside the tab. Profiles are discarded at the user's request;
in the comparison table (section 3) they appear only as a comparative note.

### Verified behaviour today

| Aspect | Verified behaviour | Evidence |
|---|---|---|
| Config key | `[general] shell`, optional string; unset means platform default | `crates/cacharrito-config/src/schema/mod.rs:67-70`; `GeneralConfig.shell: Option<String>` in `crates/cacharrito-config/src/lib.rs:202` |
| Single spawner | One `ShellSpawner` built once in `setup()` feeds **all** tabs; there is no per-tab shell choice anywhere in the UI | `crates/cacharrito/src/ui/app.rs:897-910` |
| Resolution | A configured value is split into program + args (e.g. `/bin/zsh --login`); empty/whitespace falls back to the default; default on Unix = passwd entry → `$SHELL` → `/bin/sh` | `crates/cacharrito-core/src/pty/shell.rs:56-60,140-144` |
| Nonexistent configured shell | **No fallback**: the spawn error propagates. First tab shows a `Failed` status; later tabs log `cannot open a tab` | `app.rs` setup/open-tab error paths |
| First-tab cwd | `--working-directory` > `general.working-directory` (`"last"` by default) > last-cwd in state > current dir → `$HOME` | `crates/cacharrito/src/ui/app.rs:115-130` (`resolve_start_dir`, `fallback_start_dir`) |
| Later-tab cwd | Inherits the active tab's cwd, validated with `is_dir`, then start dir, then fallback | `crates/cacharrito/src/ui/app.rs:321-326` (`inherited_cwd`) |
| Persisted state | `state.toml` stores **only** `last-cwd` (schema-version 1, mode 0700/0600) | `crates/cacharrito-config/src/state.rs`; `docs/USAGE.md` § Configuration |

Consequences worth stating plainly:

- Changing `[general] shell` requires a restart (it is in the restart-required set,
  `docs/CONFIG.md` § Hot reload). Running tabs keep their shell — which is correct: a tab is a
  live PTY, not a label.
- Running `pwsh`, `exec zsh` or `ssh host` inside a tab works exactly as in any terminal,
  because the PTY byte stream is shell-agnostic. The terminal never needs to identify the
  running shell.
- A future Settings UI (PLAN milestone M9) would edit this same single `[general] shell` key;
  it does not contradict this decision.

---

## 3. Comparison: eight terminals on official documentation (2026-12-18)

**Legend:** ● documented and present · ◐ present in limited/experimental form · — absent by
design or by documentation · ? not reliably determinable from official docs alone.
**Profiles column note:** several terminals offer launch profiles. Per the closed decision in
section 2, profiles are **comparative information only** for Cacharrito.

| Terminal | Clickable links / search / prompt navigation | Splits and tabs | Shell launch / sessions | Images / text shaping | Signature extras |
|---|---|---|---|---|---|
| **Kitty** (Linux/Wayland) | ● OSC 8 clickable, `detect_urls`; hints for paths/URLs/lines; search with marks; `scroll_to_prompt` | ● Splits with layouts; `set_tab_title`; `move_tab` + drag tabs | ● Declarative sessions, restore incl. scrollback | ● Kitty graphics protocol; ligatures + fallback | OSC 99 notifications + visual bell; bracketed-paste confirmation for control chars; file drag-and-drop (signal feature, works over SSH); themes + `background_opacity`/blur "on platforms that support it"; full keybindings; command palette; no GUI editor |
| **Ghostty** (Linux/macOS) | ● OSC 8 + URL matching; search (since 1.3); `jump_to_prompt` | ● Native splits (1.4: drag panes between tabs/windows) | ● Window state save: position, size, tabs, splits + cwd | ● Kitty graphics; ligatures + grapheme clustering/emoji | Ctrl/Cmd+triple-click = select command output (signal feature); notify-on-command-finish-after (5 s, only when unfocused); paste protection; background blur via `ext-background-effect-v1` on Wayland ("not always supported"); palette since 1.2 |
| **Alacritty** (Linux/macOS/Windows) | ● Hints incl. OSC 8 targets (no direct click observed in docs); search + vi mode/semantic selection | — no splits, tabs, or images **by design** (delegates to WM/tmux) | ● One global shell | — no ligatures by design | Visual bell; blur documented as working on macOS/KDE Wayland; deliberately minimal |
| **WezTerm** (cross-platform) | ● OSC 8 + `hyperlink_rules`; search + Quick Select; `ScrollToPrompt` | ● H/V splits + zoom/rotate; `set-tab-title` + `MoveTab` | ● **Mux**: attach/detach, workspaces, SSH/WSL domains (signal feature) | ● **All three image protocols**: Kitty + iTerm2 + Sixel (experimental); ligatures/emoji via HarfBuzz | Bell + `notification_handling`; bracketed paste; `quote_dropped_files`; blur with separate Wayland/KDE handling; palette + launcher; Lua configuration |
| **Windows Terminal** (Windows) | ● Ctrl+click OSC 8 (product docs are thin); Ctrl+Shift+F search | ● Advanced splits (swap/move/toggle); double-click rename | ● Profiles (comparative only); restores **layout but not per-tab cwd** (known bug #14270) | ◐ Conditional formatting; experimental retro CRT effect | Acrylic/opacity = DWM compositor features (not transferable to Wayland/Rune) |
| **VS Code** (editor terminal) | ● Elaborate link detection (incl. validated `file:line:col`); full Find; OSC 633/133 command navigation with ✓/✗ decorations and sticky scroll | ● Split editor groups | ● Profiles (comparative only); **reconnect** to live shells vs **revive** (relaunch — processes do not survive) | ◐ Sixel/iTerm2 images exist but are **off by default and lost on reload** | Multi-line paste warning without bracketed paste; file drag → escaped path; editor command palette/settings |
| **iTerm2** (macOS) | ● Smart Selection (Cmd+click); Find + Global Search; ⇧⌘↑/↓ prompt jumps; click = select command output | ● Slicing splits + tmux `-CC` integration; rename/groups | ● Profiles with automatic profile switching (comparative only); processes survive app crashes | ● OSC 1337 + Kitty images | Rich Notification Center integration (BEL/finish); regex triggers → actions; Lua/Python scripting |
| **Warp** (macOS/Linux) | ● Universal palette | ◐ Own block-based model rather than classic splits | ● Cloud/agent features; crash recovery falls back Wayland → X11 | — (own rendering model) | **Blocks** — copy/search/filter output per command — are its defining feature; its own docs note the global hotkey is disabled on Wayland because the protocol does not expose it |

Reading of the table:

- **Links, search, splits and prompt navigation are universal** among full-featured terminals.
  Alacritty is the principled exception: it refuses splits/tabs/images/ligatures by design.
- **Images are the most fragmented feature**: three incompatible protocols (Kitty, iTerm2
  OSC 1337, Sixel), with VS Code shipping them off by default.
- **Session persistence splits into two honest tiers**: relaunch-with-layout (VS Code revive,
  Ghostty window state) vs true process survival (WezTerm mux, iTerm2 crash survival). Only the
  second tier keeps running processes, and it needs a daemon architecture Cacharrito
  deliberately does not have (`docs/ARCHITECTURE.md` §1: session daemon/attach-detach and
  process resurrection are "Not v1", D13).

---

## 4. Classification: table stakes, signature features, sales tricks

### 4.1 "Everyone has it" (table stakes)

Search in scrollback; clickable OSC 8 links (or hints carrying them); split panes; prompt
navigation (jump between prompts); bracketed paste; a bell of some kind; themes; a command
palette in the feature-rich tier. Alacritty's documented refusals prove the rule by being
deliberate and explained.

### 4.2 "Only one has it, and it is their signature" (señas)

| Feature | Owner | Transferable lesson for Cacharrito |
|---|---|---|
| Blocks: per-command output as a copyable/searchable/filterable unit | Warp | Transfer only the distilled concept via OSC 133 (copy last command's output, navigate prompt-to-prompt) — not Warp's closed block model, cloud or AI parts |
| Mux: attach/detach, workspaces, SSH/WSL domains | WezTerm | Warns what the real cost of "session persistence" is; see section 6 "do not build now" |
| Triple-click (Ctrl/Cmd) = select command output | Ghostty (prompt/output selection also in iTerm2) | Cheap once OSC 133 marks are recorded; a good fast-follow candidate (section 9) |
| Notification on command finish after N seconds, only when unfocused | Ghostty | The *policy* is the feature (don't nag); the delivery needs KDE validation first (section 7) |
| File drag-and-drop → path insertion, even over SSH | Kitty | Depends on `wl_data_device` through Rune — unvalidated locally (section 7) |
| Regex triggers (output pattern → action) | iTerm2 | Executable triggers are a security surface; parked (section 6) |
| Declarative sessions restoring scrollback | Kitty | A relaunch-tier restore (layout + cwd + shell) is the honest Cacharrito-sized version |

### 4.3 "Sales tricks" (impressive in a demo, weak or non-transferable here)

- **Windows Terminal Acrylic/opacity**: DWM compositor features. They say nothing about a
  Wayland/Rune terminal and must not be counted as a feature gap.
- **Retro CRT effect** (Windows Terminal, experimental): decoration, not terminal function.
- **Three image protocols at once** (WezTerm): breadth as marketing; each protocol is separate
  work, and VS Code's off-by-default, lost-on-reload state shows even a large vendor treats
  images as secondary.
- **Global hotkey to summon the terminal**: Warp's own documentation states it is disabled on
  Wayland because the protocol does not expose it. Not a Cacharrito gap (section 7).
- **Background blur as a headline feature**: only available where the compositor supports it
  (Ghostty's Wayland blur is "not always supported"). On KDE it may work; it must be validated
  behind Rune's single Wayland connection before being promised (section 7).

---

## 5. Cross-check against real Cacharrito

Labels below are about **this checkout on 2026-12-18**, verified in code.

| Capability | Status | Evidence / notes |
|---|---|---|
| Tabs: open/switch/close/cycle, 32 px Rune tab bar, per-tab PTY/session | **Implemented** | `crates/cacharrito/src/ui/tabs.rs`, `ui/app.rs`; `docs/PLAN.md` 2026-12-18 update |
| Last-cwd persistence; `--working-directory`; `general.working-directory` | **Implemented** | section 2 table; `state.toml` holds only `last-cwd` |
| TOML config: layered merge, validation, themes, keybindings, hot-reload watcher | **Implemented** (config crate + UI wiring for theme/appearance/keys/language/tab-bar) | `crates/cacharrito-config/src/`; `docs/CONFIG.md`. Diagnostics *banner* for rejected reloads: stderr only today (Designed, C8 in roadmap) |
| Scrollback search | **Base in core, no UI** | `SearchQuery` (`vt/mod.rs:31`), `Emulator::search` (`vt/engine.rs:255-268`). Keybinding chord for Search currently falls through to the PTY (`ui/keys.rs:116-118`, `is_supported`) |
| OSC 8 hyperlinks | **Base in core, no UI** | `LinkTable` per row (`lib.rs:185`), `hyperlink_at` (`vt/engine.rs:266-268`); router emits `TermEvent::Hyperlink` (`osc/mod.rs:355-363`). UI discards it today (`app.rs:588`, "Bell and hyperlinks have no visible UI yet") |
| Split panes | **Base in core, no UI** | `LayoutNode` (`lib.rs:1316`), `split_leaf`/focus/ratios (`session/layout.rs:76`, unit-tested). UI paints a single focused pane. Deferred in `docs/PLAN.md` |
| OSC 133 prompt marks A/B/C/D | **Parsed in core; UI records latest mark per pane, paints nothing** | `osc/mod.rs:369-383`; `app.rs:580-588` (`prompt_marks`, record-only). Bundled snippets emit A/C/D; B is not emitted by them (would mean wrapping the user's prompt) |
| Bell | **Event exists, UI discards it** | `TermEvent::Bell`; `app.rs:588` |
| Ligatures / emoji shaping | **Config plumbing implemented, correctness pending** | `font.ligatures` (default `false`) reaches Rune text features (`ui/appearance.rs:179`); shaping/emoji correctness is Pending validation (risk H2 in `docs/ARCHITECTURE.md`) |
| Tab rename (manual), drag/reorder | **Pending** (deferred in PLAN) | Titles today come from OSC 0/2, then directory name |
| Search UI, command palette, context menus, settings UI | **Designed/deferred** | PLAN milestones M9/M10 deferred per 2026-12-12 scope update; strings and `toml_edit` save exist for settings, no page |
| OSC 9/99/777 notifications | **Pending** | Router handles 0/2, 7, 8, 52, 133; 9/99/777 not yet parsed (PLAN M3 note) |
| Session restore beyond last-cwd; process resurrection | **Pending / explicitly not v1** | `docs/ARCHITECTURE.md` §1, D13 |
| Completion & suggestions | **Shell-side by design** | ble.sh / PSReadLine paint over the VT grid; ARCHITECTURE §1, PLAN §1. Terminal-side ghost text: gated prototype only, after Increment 0 (`post-mvp-roadmap.md` §4) |

**Constraints that bind every recommendation** (ARCHITECTURE §2–4, AGENTS.md): Rune is the only
UI/windowing/GPU/Wayland stack; `cacharrito-core` and `cacharrito-config` never depend on Rune;
output is untrusted (links never auto-open, OSC 52 reads denied, payloads capped). Any feature
below that needs compositor, portal or clipboard behaviour must live in the `cacharrito` crate
and degrade honestly if Rune exposes no API.

---

## 6. Ranking: qualitative value, cost, risk, dependencies

Ranking criteria: daily value for an Arch/KDE user, implementation cost given the existing
core, risk (security, Wayland/portal unknowns), and dependencies. **The external comparison
reinforces the order already decided in `post-mvp-roadmap.md`; this report does not change it,
because no evidence contradicts it:** C1 removes daily friction with UI-only work over finished
core; C2 is near-finished core with a *policy* risk (opening URLs), not an architecture risk;
C3 is the only step needing new UI architecture, and its core cost is already sunk.

### 6.1 Quick wins / fast-follows (cheap, independently shippable)

- **Bell badge on background tabs** — `TermEvent::Bell` exists and is discarded today; showing
  a badge/dot costs the core nothing.
- **Prompt-to-prompt navigation + ✓/✗ decorations + copy last command's output** — distils
  Warp's Blocks and VS Code's 633/133 decorations into Rune painting over marks the UI already
  records. Start record-only if needed; painting is incremental.
- **Manual tab rename** overriding OSC 0/2 with explicit precedence (drag/reorder when
  convenient). Universally present in comparators (double-click rename in Windows Terminal,
  `set-tab-title` in Kitty/WezTerm).
- **Multi-line paste warning** — VS Code warns on multi-line paste without bracketed paste;
  Cacharrito sanitises the bracketed-paste terminator already (PLAN M2). A confirmation for
  pastes containing control characters mirrors Kitty's bracketed-paste confirmation.

### 6.2 Medium, with existing base: C1 → C2 → C3 (order maintained)

1. **C1 — Scrollback search UI.** Core `Emulator::search` is done; work is a Rune search bar
   (open by chord, next/previous with wrap, match count, highlight, Esc returns focus). No
   worker thread unless measurement shows UI-thread jank (ARCHITECTURE D12).
2. **C2 — Clickable OSC 8 links.** Core `LinkTable`/`hyperlink_at` done; work is hit-testing,
   hover affordance, and opening **only on an explicit gesture** (see open question in
   section 10), scheme allowlist, never auto-open. If Rune/portal offers no open-URL API,
   copying the URI is the honest degradation — not a silent fallback.
3. **C3 — Split-pane UI over the existing core tree.** Layout tree, split/focus/ratio logic
   are implemented and unit-tested (`session/layout.rs`); work is presentational: multiple
   surfaces, per-pane geometry/resize, divider, click and directional focus.

Fast-follows from 6.1 slot in after C3, or between increments if their cost stays as estimated.
After C3, in this order:

- **KDE notifications (OSC 9/99/777)**: parse in core first (router extension, caps kept);
  delivery via the freedesktop notification portal/service to be **validated on real Arch**
  before any UI promise. Ghostty's policy is worth copying: notify only when unfocused, and
  only after a delay.
- **Minimal revive**: after C3, persist layout + per-tab cwd + shell (the relaunch tier
  VS Code/Ghostty prove useful) — explicitly **not** process resurrection, which needs a
  daemon Cacharrito does not have.

### 6.3 Differentiating bets (medium term, only with gates)

- **Prompt-aware surface** (jump-to-prompt, select/copy command output, ✓/✗ exit decorations
  from OSC 133 D): the one place Cacharrito can match Warp/iTerm2-class polish without their
  closed models. Depends on snippet quality (OSC 133 B emission is the known gap) and on
  real-shell validation.
- **Own predictions** (terminal-side ghost/popups): only as the gated experiment design in
  `post-mvp-roadmap.md` §4 / `autocomplete-suggestions.md` §8, after Increment 0 gates pass.
  Never by stealing Right/Tab from the shell.

### 6.4 Do not build now

| Item | Why not now |
|---|---|
| Inline images (Sixel + Kitty graphics + iTerm2 OSC 1337) | Triple protocol cost; renderer surface in Rune unproven; VS Code ships images off by default and loses them on reload. Revisit only if a single protocol is chosen deliberately (section 10) |
| Mux / session daemon / attach-detach / reconnect / process resurrection | Architecture-level commitment (WezTerm-style); ARCHITECTURE D13 parks it. Minimal revive (6.2) covers the daily need |
| Warp Blocks + cloud AI / LLM suggestions | Closed model, privacy and cost grounds already rejected in `autocomplete-suggestions.md`; distil the OSC 133 concept instead (6.1/6.3) |
| Executable regex triggers (iTerm2-style) | Running actions on untrusted output is a security surface; no user demand evidence |
| Built-in GUI editor (Kitty/WezTerm-class or VS Code settings editor) | Out of product scope; TOML + hot-reload serves the alpha audience |
| Global summon hotkey | Not exposed by the Wayland protocol (Warp's own docs); no evidence it can be built behind Rune (section 7) |
| Acrylic / DWM-style effects | Windows compositor features; not transferable. Wayland blur only after local KDE validation (section 7) |
| Shell profiles | **Closed decision** (section 2) |
| Full command palette / settings UI | Parked until action count / user base justifies it (PLAN M9/M10 deferred); TOML editing works today (section 8) |

---

## 7. Wayland / KDE risks — evidence only

Only claims with evidence are listed; each names its source. Anything requiring a local test
on the real Arch + KDE machine is marked as such.

- **Background blur is compositor-dependent.** Ghostty documents Wayland blur via
  `ext-background-effect-v1` as "not always supported"; Alacritty documents blur working on
  macOS/KDE Wayland; Kitty qualifies opacity/blur with "on platforms that support it". For
  Cacharrito, blur would have to arrive through Rune's single Wayland connection — **Pending
  validation on KDE**; do not promise it.
- **Notifications need a validated delivery path.** OSC 9/99/777 are not yet parsed (PLAN M3).
  Even after parsing, delivery on KDE (freedesktop Notifications service / portal, and popup
  positioning while `xdg_popup` grab behaviour is unvalidated locally) must be proven on the
  real machine before any UI ships.
- **Drag-and-drop is unvalidated.** Kitty proves file DND (even over SSH) is possible in a
  Wayland terminal, but `wl_data_device` handling through Rune is unverified in Cacharrito.
- **Global hotkeys are not exposed by Wayland.** Warp's documentation states its global hotkey
  is disabled on Wayland for exactly this reason. Treat "summon terminal" features as
  unavailable-by-protocol unless Rune proves otherwise.
- **Crash recovery that falls back to X11** (Warp) is not an option here: Rune owns the only
  Wayland connection by architecture rule; there is no second stack to fall back to.

---

## 8. Configuración y actualización (para Javier)

> Section title kept literally as requested. Content is the verified, honest version:
> paths, a copy-paste opening command, what changes live, and how updating actually works
> today. Sources: `crates/cacharrito-config/src/paths/mod.rs:18-22,39,61`,
> `docs/USAGE.md:54,59-60`, `docs/CONFIG.md:19,80-82,180-181`, `crates/cacharrito/src/cli.rs:3-5`.

### Exact path

- User config: **`$XDG_CONFIG_HOME/cacharrito/config.toml`**, normally
  **`~/.config/cacharrito/config.toml`**.
- System config under `/etc/xdg/cacharrito/config.toml` has lower precedence
  (built-in defaults → system → `[general] include` files → user → CLI flags).
- User themes: `~/.config/cacharrito/themes/*.toml` (theme name = file stem; user themes win
  over bundled ones), plus `$XDG_DATA_DIRS/cacharrito/themes/*.toml`.
- **First run creates nothing.** `--init-config` is planned, not implemented; there is no
  `--config` flag today (the only Cacharrito CLI argument is `--working-directory`;
  `--check-config` / `--show-config` / `--init-config` are planned — `docs/USAGE.md` table).

### Open it (plain shell command)

```sh
mkdir -p "${XDG_CONFIG_HOME:-$HOME/.config}/cacharrito"
nano "${XDG_CONFIG_HOME:-$HOME/.config}/cacharrito/config.toml"   # or: code … / nvim … / kate …
```

### Minimal demo `config.toml` (theme switches live)

```toml
schema-version = 1

[general]
shell = "/bin/bash --login"     # optional; omit for the platform default
working-directory = "last"

[ui]
theme = "auto"                  # auto | theme name | "/absolute/path.toml"
theme-dark = "cacharrito-dark"
theme-light = "cacharrito-ember-light"
```

- Bundled themes are **embedded in the binary** via `include_str!` from `assets/themes/`
  (`crates/cacharrito-config/src/theme/mod.rs:19-33`): `cacharrito-dark`,
  `cacharrito-ember-dark`, `cacharrito-ember-light`. The installer does not copy theme files.
- Your own themes use the same format and accept the Alacritty `[colors.*]` shape
  (`docs/CONFIG.md` § Theme file), so existing Alacritty themes work unchanged.
- `theme = "auto"` currently **always selects dark** (XDG portal colour-scheme detection is
  pending, `crates/cacharrito/src/ui/app.rs:879-884`). Hot-reload applies a theme change
  immediately (watcher polls 100 ms backing off to 1 s, 250 ms debounce,
  `live-reload = true` by default; an invalid TOML keeps the last-known-good config and
  reports the error to stderr).

### Live vs restart-required

| Applies live (hot-reload) | Requires restart |
|---|---|
| Colours/theme, font, `opacity`, padding, keybindings, language, tab-bar (`docs/CONFIG.md:180-181`) | `shell`, decorations mode, render backend |

### Updating today — the honest procedure

There is **no published package** yet: the package is "unpublished and unvalidated on Arch"
(`docs/USAGE.md:20-21`), the PKGBUILD is a template with `sha256sums=('SKIP')` marked
"Do not install it as-is" (`docs/BUILD.md:106-112`), and this checkout has no git tags.
An updater hook exists in Rune (`vendor/rune-updater`, active only if a distributor embeds
`RUNE_UPDATE_KEY` + `RUNE_UPDATE_FEED` — `vendor/rune-updater/src/lib.rs:95-96,325`); a
from-source build is offline and shows no update notice in the UI.

Honest Arch update procedure, from a checkout on the **Linux filesystem** (never `/mnt/c`):

```sh
cd ~/src/cacharrito        # your Linux-side checkout
git pull
cargo build --release
bash scripts/install.sh    # idempotent; installs to ~/.local; never touches config/state
                           # (scripts/install.sh:3-6,72-105)
```

`install.sh` installs the binary, desktop entry, icons, terminfo and shell snippets under
`~/.local` and **never touches** `config.toml` or `state.toml` — your settings and last
directory survive updates.

---

## 9. Usage examples: "you type X and it does Y"

For each main recommendation, the concrete interaction a user would see.

- **C1 — Search:** You press the search chord and type `error`. The bar shows
  `3/17`, matches highlight in the scrollback, Enter jumps to the next match (wrapping),
  Esc returns keyboard focus to the shell exactly where your cursor was.
- **C2 — Clickable links:** A build log prints an OSC 8 link. You Ctrl+click it (policy in
  section 10) and your default browser opens it. A plain click still selects text / goes to
  the shell — links never open on their own, and a disallowed scheme (e.g. `file://` from
  untrusted output) is refused or copied as text, never executed.
- **C3 — Splits:** You press the split chord. The pane divides; both panes keep their own
  shell and cwd; the divider drags to resize; click or directional keys move focus; closing
  a pane returns its space to the sibling (core `remove_leaf` already behaves this way).
- **Fast-follow — prompt navigation:** You press "previous prompt". The view jumps to the
  last prompt start; finished commands show ✓ (exit 0) or ✗ with the code from OSC 133 D.
  A "copy last command output" action puts exactly that command's output on the clipboard —
  the distilled Warp-Blocks idea, without blocks.
- **Fast-follow — select command output:** You triple-click (Ghostty-style) on a command and
  its output — and only its output — is selected for copying.
- **Fast-follow — bell badge:** A background tab's `sleep 300` finishes and rings the bell.
  You see a dot/badge on that tab; switching to it clears it. No popup steals focus.
- **Fast-follow — manual rename:** You double-click a tab, type `db`, Enter. The title stays
  `db` even when the shell later emits OSC 0/2 — until you clear the manual name.
- **Fast-follow — paste warning:** You paste three lines containing a control character.
  Cacharrito asks before sending them to the shell (Kitty-style confirmation), because the
  bytes are untrusted input.
- **Later — KDE notification:** A long command finishes after 5 s+ while Cacharrito is
  unfocused. KDE shows one notification (Ghostty's policy); clicking it focuses the right
  tab. If no portal/service path validates on Arch, this degrades to the bell badge — said
  out loud, not silently missing.
- **Later — minimal revive:** You quit and relaunch. Tabs, split layout, per-tab cwd and
  shell come back as fresh processes (VS Code "revive" tier). Running processes do **not**
  come back, and the UI/docs must say so.

---

## 10. Questions and decisions for Javier

Nothing below is decided by this report; Q1/Q2 remain open exactly as before.

1. **Inline images:** single-protocol later (Kitty graphics is the Linux-native candidate),
   or never? If later: which protocol, and what is the acceptance test on KDE?
2. **OSC 8 open policy:** Ctrl+click (VS Code/Windows Terminal style, selection-safe) or
   plain click (Kitty style)? And which schemes are allowed (`https` only, or also `http`)?
   What is the honest degradation if Rune exposes no open-URL API — copy-to-clipboard?
3. **Notifications:** tab bell-badge first (recommended, already cheap), and only then KDE
   notifications after portal validation — agreed? Delay threshold (Ghostty uses 5 s,
   unfocused-only)?
4. **Revive scope:** after C3, is layout + per-tab cwd + shell the right revival tier, with
   an explicit "processes are not restored" message?
5. **Blur/opacity:** is KDE background blur a goal at all, given it depends on compositor
   support behind Rune's connection? (`opacity` config already exists; blur is separate.)
6. **Prompt decorations:** ✓/✗ from OSC 133 D — paint in the gutter, or only use marks for
   navigation/copy-output? (VS Code paints; either is defensible, costs differ slightly.)
7. **Settings UI timing:** keep parked until M9, with section 8's TOML flow as the documented
   path — confirm?

---

## 11. Official sources consulted (2026-12-18)

External claims above come from official documentation only. Base documentation roots (checked
2026-12-18); absence claims are limited to what these sources state.

| Terminal | Official documentation |
|---|---|
| Kitty | kitty terminal documentation (`kitty.readthedocs.io`) — hints, sessions, graphics, notifications (OSC 99), clipboard/bracketed paste |
| Ghostty | Ghostty documentation (`ghostty.org/docs`) — search, splits, command-finish notification, window state, Wayland background blur |
| Alacritty | Alacritty documentation and config reference (`alacritty.org`) — hints, vi mode, documented non-goals (splits/tabs/images/ligatures), blur notes |
| WezTerm | WezTerm documentation (`wezterm.org`) — multiplexing, hyperlink rules, `ScrollToPrompt`, image protocols, notifications |
| Windows Terminal | Microsoft Learn, Windows Terminal documentation (`learn.microsoft.com`) — profiles, splits, restore behaviour |
| VS Code | VS Code terminal documentation (`code.visualstudio.com/docs/terminal`) — shell integration (OSC 633/133), links, revive vs reconnect, images |
| iTerm2 | iTerm2 documentation (`iterm2.com/documentation.html`) — Smart Selection, triggers, notifications, tmux integration, images |
| Warp | Warp documentation (`docs.warp.dev`) — Blocks model, Wayland global-hotkey limitation, crash-recovery fallback |

Internal sources: `AGENTS.md`, `docs/ARCHITECTURE.md`, `docs/PLAN.md`, `CONTRIBUTING.md`,
`docs/research/post-mvp-roadmap.md`, `docs/research/autocomplete-suggestions.md`,
`docs/USAGE.md`, `docs/CONFIG.md`, `docs/BUILD.md`, and the source files cited inline.

---

*End of report. Documentation only — no code was changed by this task, and Q1 (Rune pin) and
Q2 (licence) are unaffected.*