# Autocomplete and inline suggestions: who owns the line?

**Project:** Cacharrito (#002) · **Type:** research report · **Date:** 2026-12-18
**Status:** research only. Nothing in this report is implemented by virtue of being
described here. Items are labelled **Implemented** (present in the code or docs today),
**Designed** (proposed, not built) or **Pending validation** (claimed by a source or by
static inspection, but not exercised against a running Cacharrito). Open decisions Q1
(Rune pin/fork) and Q2 (license) are Javier's and are not settled here.

**Priority order used throughout:** Bash is the primary shell (the one the user uses
most), PowerShell/`pwsh` is the second target, and zsh/fish are comparative references.
The terminal must work with several shells, not just one.

---

## 1. Executive summary

**Main recommendation — Option A (shell-side) plus the minimal elements of Option C
(hybrid OSC), defer everything else.** In the MVP the terminal implements **no ghost
text and no completion popup of its own**. It guarantees VT fidelity and transparent
key passthrough so that the shell's own line editor (`ble.sh` on Bash, PSReadLine on
PowerShell) can paint ghost text and menus as ordinary ANSI on the VT grid, exactly as
it already does in every other terminal. Cacharrito complements that with the shell
integration snippets it already ships (a `pwsh` snippet is still missing). A
terminal-side Rune popup/ghost (Option B) is a later, gated, optional, shell-driven
phase. Cloud AI suggestions (Option D-cloud) are **rejected for the MVP** on privacy and
cost grounds; Amazon Q's terminal integration was withdrawn in favour of Kiro.

This is not a new direction: it is the boundary the project documents already fix.
`docs/ARCHITECTURE.md` states *"The shell handles completion, suggestions and command
history"*; `docs/PLAN.md:11` says *"Completion and suggestions are shell
responsibilities"*; `docs/USAGE.md` tells the user *"Inline suggestions depend on the
shell."* This report respects that frontier and the crate rules: `cacharrito-core` and
`cacharrito-config` never depend on Rune; only the `cacharrito` crate may draw in Rune.

### MVP in three lines

1. Make sure `ble.sh` (Bash) and PSReadLine (`pwsh`) render and accept suggestions
   untouched — fix the one verified input-fidelity defect (§4.3) and add a `pwsh`
   shell-integration snippet.
2. Use OSC 133 prompt marks minimally (emit `B`, stop discarding marks in the UI) so a
   future shell-driven overlay knows where the editable region starts.
3. Ship no terminal-side popup, no injection of accepted text into the PTY, and no
   provider machinery.

### Answer: "How do we tell which shell is running? Can the user change it? Does it accept every command?"

**Cacharrito accepts every command from any shell, with no observable per-tab mode.**
It does not need to identify the shell to paint or to accept input: each plugin
(`ble.sh`, the PSReadLine predictor, a zsh widget, fish's reader) paints and accepts
inside the VT byte stream, and the terminal only interprets the grid.

- The user only chooses **which shell is launched when a tab is created** — today the
  single global `general.shell`; tomorrow, optionally, a named TOML profile (§6). Inside
  a live tab the user can simply type `pwsh`, `exec zsh`, `ssh host`, etc. The terminal
  neither knows nor cares; the **Implemented** mechanism is the PTY byte stream.
- The terminal→shell signal that already exists is `TERM_PROGRAM=cacharrito` (plus
  `TERM_PROGRAM_VERSION`), injected at spawn (`crates/cacharrito-core/src/pty/shell.rs:66-70`).
  A plugin therefore knows it is running inside Cacharrito without the terminal knowing
  anything about the plugin.
- If a future terminal-side feature ever needs to know capabilities, the plugin should
  **announce itself over OSC** (parameters on OSC 133 or a 633-style OSC), re-announced at
  every prompt (`133;A`), treated as **display-only and untrusted**, with a lease of one
  prompt. **Designed, not implemented.** Two things must never be used as truth: the
  spawn-time shell identity (it desynchronises on `exec`, subshells, `pwsh`-in-bash,
  `ssh`) and the foreground process from `/proc` (diagnostic/label only; the existing
  `foreground_cwd` on Linux, `pty/mod.rs:474`, is for cwd, not identity).

### Answer: "Do VS Code-style shell profiles make sense here?"

**Yes, in abounded form — but do not copy VS Code for the MVP.** Choosing the shell per
tab at launch is reasonable; the heavy VS Code/Windows Terminal machinery (platform
profile maps, JSON fragments, GUIDs, per-profile icons/colours/themes, automation
profiles, mux domains) is not. Phased proposal (§6.3): Phase 0 = today's single global
shell; Phase 1 = TOML-only spawn profiles `[[profiles]]` reusing the existing
`ShellSpec{program,args,cwd,env}`; Phase 2 = a Rune chevron selector next to "+" only
once menu/settings infrastructure exists (deferred in `docs/PLAN.md`). A profile is a
**birth hint**, never a live authority: after `exec pwsh` inside a "bash" profile,
PSReadLine must work exactly the same.

### Top risks

1. **PTY injection races** if the terminal ever writes accepted text itself (Option B):
   echo-off contexts (`read -s`, `sudo`), full-screen programs, multiline/PS2 prompts,
   redraw races. This is why injection is gated behind experiments E1/E2 (§9).
2. **Input fidelity in legacy mode**: modified arrow keys lose modifiers (§4.3), which
   degrades word-wise acceptance in `ble.sh`/PSReadLine today.
3. **Security of external completers**: running binaries found via `PATH` is code
   execution by design; `PATH` hijack and repository scripts are the threat model (§7.4).
4. **Unverified behaviour on the real host**: `ble.sh` and `pwsh` were not installed in
   the verification environment, so their behaviour inside Cacharrito is
   **Pending validation** (§12).

---

## 2. How each system works: shell vs terminal

The consensus across all investigated systems: **the shell (or its line editor) owns the
buffer and the cursor, puts the PTY into raw mode, and paints ghost text and menus as
ANSI over the VT grid. The terminal only interprets the grid.** The differences are in
*where* the extra text lives relative to the buffer, which decides whether a
non-inserted ghost is even representable.

### 2.1 Bash stock (Readline) — the hard constraint

Readline owns `rl_line_buffer` / `rl_point` / `rl_end` and `rl_redisplay` repaints
**exactly** that buffer. Programmable completion is the builtin `complete`: `-F` calls an
in-shell function with `COMP_WORDS`/`COMP_CWORD`/`COMP_LINE`/`COMP_POINT`/`COMP_TYPE`/
`COMP_KEY` and reads back `COMPREPLY[]`; `-C` runs an external command; `-W`/`-G`/`-A`
cover wordlists, globs and action names. `.inputrc` variables such as
`show-all-if-ambiguous`, `completion-ignore-case`/`map-case` and `TAB: menu-complete`
tune it. **There is no preview layer outside the buffer and no redisplay hook reachable
from `.bashrc`**: any ghost text that is not inserted into the buffer would be erased by
the next redisplay. This is the key difference from zsh's ZLE (`POSTDISPLAY` is separate
from `BUFFER`) and from fish's own reader, and it is why stock Bash cannot have ghost
text at all. **Implemented** upstream behaviour, documented at the sources in §13.

### 2.2 bash-completion

`bash-completion` (scop, **GPL-2.0**) supplies compspecs and helpers (`_init_completion`)
with lazy per-command loading. It does not change the render model. **License warning:**
project rules ban GPL code in v1 (`CONTRIBUTING.md`, `deny.toml` policy; see §11, Q4).
Use the system-installed copy; **do not bundle it**.

### 2.3 ble.sh on Bash — the MVP target

`ble.sh` is a line editor written in pure Bash that **replaces** Readline: it is sourced
from `.bashrc`, attaches via a `PROMPT_COMMAND` array (Bash ≥ 5.1) or `ble-attach
--noattach`, overrides `trap`/`bind`/`read`/`history`, uses `stty` to toggle the TTY
between cooked and raw, and paints with its own ANSI canvas (`src/decode.sh`) over an
internal buffer (`_ble_edit_str`).

- **Auto-complete** (Bash ≥ 4.0, `complete_auto_complete=1`): candidates come from
  compspecs (syntax-aware) plus history (`complete_auto_history=1`), debounced by
  `complete_auto_delay` with idle polling (~50 ms) and timeouts defined in
  `core-complete-def.sh`. The suggestion is inserted as a **marked region in its own
  buffer** and painted with the `auto_complete` face (fg 238 on bg 254, chosen to read on
  light and dark). Accepting turns the region into a real insertion; cancelling deletes it.
- **Menu-complete** (Tab ×2) with styles (`align-nowrap`, `dense`, `linewise`, `desc`),
  arrow/Tab/Shift-Tab/PgUp/PgDn navigation, Enter accepts, `C-g` cancels, typing filters.
- **Ghost acceptance keys:** Right/`C-f`/`C-e`/`End` accept the whole suggestion only at
  end of line; `M-f`/`M-Right` accept the first C-word; `M-right` the first word;
  `S-RET` anywhere; `C-j` accepts and executes. Tab does **not** accept by default
  (unless bound via `ble-bind auto_complete/insert`).

**Contradictions / unverified:** `complete_auto_delay`'s default is stated as 1 ms in the
wiki/manual but 100 ms in a template comment — the effective default is **not verified**.
Control-character sanitising in the canvas is **not verified**. `ble.sh` was not installed
on the verification host, so its behaviour inside Cacharrito is **Pending validation**
(experiment E3a, §9). Its license is reported by one worker as BSD; treat as
**not verified** and confirm before any bundling decision (§11, Q4).

### 2.4 PowerShell / PSReadLine — second target

Two distinct systems. (a) **Tab completion**: `Complete`/`MenuComplete`/
`PossibleCompletions` (Ctrl+Space opens a menu), driven by PowerShell's completion API
(`CompletionText`/`ListItemText`/`ToolTip`). (b) **Predictive IntelliSense** (≥ 2.1;
predictor plugins ≥ 2.2.2): suggests **whole commands** from PSReadLine's own history
(most recent single-line entry with the typed prefix) and/or plugins. `PredictionViewStyle`
`InlineView` (default) paints a grey ghost (`38;5;238`) after the cursor; `ListView`
shows up to 10×100 candidates capped at 50 items with a `<k/N>` header and source tag
(`[History]`/plugin name). F2 toggles the view. Acceptance: RightArrow
(`ForwardChar` → `AcceptSuggestion`) for the whole line, `AcceptNextSuggestionWord`
(Ctrl+f / `ForwardWord`) word by word. A predictor plugin is an in-process .NET DLL
implementing `ICommandPredictor.GetSuggestion(ctx) → SuggestionPackage` plus feedback
callbacks, registered through `SubsystemManager`, with a **hard 20 ms timeout** — the
reference latency budget for this whole report.

**Contradiction (reported, not hidden):** Microsoft's docs disagree on the default —
one page says predictive suggestions are disabled by default, another says default-on
when a VT is available (PowerShell ≥ 7.2: `HistoryAndPlugin`; < 7.2: `History` only;
no VT: `None`). The truth depends on version. Also **not verified locally**: `pwsh` was
not on `PATH` in the verification host, so PSReadLine behaviour inside Cacharrito is
**Pending validation** (E3b).

### 2.5 Nushell / Reedline (reference)

Reedline (Rust/crossterm crate) owns prompt and buffer. A `Completer` trait returns
`Suggestion{value,description,style,span,extra}` for `complete(line,pos)`; a separate
`Hinter` produces fish-style inline hints from history and hides while a menu is open.
The external completer is a closure in `$env.config.completions.external.completer`
receiving a record (token, `place.command`, alias-expanded or raw buffer) and returning a
list or `{completions,options}` — exemplified by carapace (`carapace ... nushell | from
json`) and by a fragile hand-escaped fish spawn. Since 0.115.1, Tab **waits** for the
external completer: `fzf` takes the TTY and Reedline re-asks the cursor position
(`TerminalTaken`), so a slow completer freezes the prompt. Lesson: who blocks on whom
matters more than who computes.

### 2.6 Fish (reference)

Fish has its own reader (no Readline helpers). Suggestions are computed in the
background, debounced and cancelled by generation (stale results discarded). Order:
full-line history prefix (exact case wins; a case-insensitive fallback is retained) →
history prefix of the line under the cursor (multiline) → validation (command exists on
`PATH`/builtin/function; `cd` honours `CDPATH`; `required_paths`) → completions
(`complete --autosuggestion`, `completions[0]`, append-only) → case-insensitive fallback.
Guards suppress autosuggestion after backspace, during active search, with no
non-whitespace typed, and when the cursor is non-final after space/quote. Rendering is
one composed line (`combine_command_and_autosuggestion`) with the ghost range marked
`HighlightRole::Autosuggestion` (`fish_color_autosuggestion`). Acceptance: Right/Ctrl-F
whole suggestion (special case of `forward-char`), Alt-Right/Alt-F one word, plus partial
acceptances by char/word/token/path-component, and `suppress-autosuggestion`. The
`complete` system (`-c`/`-p`, `-s`/`-l`/`-o`, `-a` tokenised at completion time with
descriptions after a tab, `-d`, `-n`, `-k`, `-f`/`-F`, `-r`, `-x`, `-w` wraps, `-e`,
`-C`/`--do-complete`) loads on demand from `$fish_complete_path/<cmd>.fish`. Fish does
not use terminfo (hard-coded sequences; it expects DA1 `ESC[0c` and CPR `ESC[6n`
replies) — a terminal that answers those incorrectly will visibly break fish.

### 2.7 Zsh (reference)

`zsh-autosuggestions` wraps ZLE widgets (`autosuggest-orig-*`), paints `$POSTDISPLAY`
**outside** `$BUFFER` with `region_highlight` fg=8, and offers `history` /
`match_prev_cmd` / `completion` strategies (the last via a `zpty` slave). Widgets:
modify/accept/partial-accept/execute/clear/ignore, with async cancellation.
Completions proper come from `compinit`/compsys.

### 2.8 Fig / Amazon Q / Warp — the terminal-as-editor extreme

- **Fig** (sunset 2024-09-01 → CodeWhisperer/Q): interposed a PTY (`figterm` launched
  from rc files), reconstructed the screen annotating cells, and used TypeScript
  `Fig.Spec`s (`subcommands`/`options`/`args`; generators `script`/`postProcess`/`custom`
  that **execute commands in the cwd**). Acceptance inserted `insertValue` as keystrokes;
  `autoexecute` was vetoed when `isDangerous`. **Fig specs are not JSON.**
- **Amazon Q CLI:** the exact capture mechanism is **not verified** in current docs
  (spec dropdown + inline AI accepting on Right/Tab). The Q terminal was withdrawn —
  docs state *"Q CLI has become Kiro CLI"* while Kiro declares the feature retired in
  3.0.0; an internal contradiction (§12). Treat Q as dead for planning purposes.
- **Warp:** keeps its own block-based editor **before** the PTY (buffer local, works over
  SSH too); specs are JSON derived from Fig (embedded via `rust-embed`) but generators
  are Rust — mirrors claiming JS generators are contradicted by the official repo.
  Accepting puts text in the buffer; Enter sends it to the PTY. AI features (Next
  Command / Prompt Suggestions) send context to `app.warp.dev` — Option D-cloud.

**Common risk:** a completion *spec* is executable code. Any spec/generator system is a
code-execution surface, not a data format.

### 2.9 Modern terminals (benchmarks)

| Terminal | Own popup/ghost? | Mechanism / notes |
|---|---|---|
| VS Code | **Draws its own popup** (files/commands/args) plus the shell's ghost (`suggest.inlineSuggestion`) | Fed by OSC 633 (A/B/C/D/E exact command + nonce, `P Cwd=`). `TerminalCompletionProvider` API is a **proposal**, not stable. |
| Windows Terminal | Partial Suggestions UI (recent/history via OSC 133 marks + snippets `sendInput`) | "Shell completions" (spec #1595) **not confirmed stable**. |
| iTerm2 | Auto Command Completion from its **own per-user+host registry** (does not consume shell completions) | OSC 133 + 1337, nested `aid=`. |
| WezTerm | No own popup documented (**absence not verified**) | Delegates; on Windows recommends Clink shell-side. Full Lua API. |
| Ghostty | No own suggestions documented | Injects shell integration, OSC 133. |
| Kitty | No | Only completion for the `kitty` binary itself; OSC 133 with `special_key=1` to suppress fish autosuggest. |
| Alacritty | No | No shell-integration/plugin system documented; delegates 100%. |

---

## 3. Comparative matrix

| System | Buffer owner | Ghost text? | Acceptance keys | External interface | Terminal paints? |
|---|---|---|---|---|---|
| Bash stock (Readline) | Shell (Readline) | **No** (no layer outside buffer) | n/a | `complete -F/-C/-W/-G/-A`, `.inputrc` | No — grid only |
| bash-completion | Shell (Readline) | No | n/a | compspecs (GPL-2.0, system copy) | No |
| ble.sh (Bash) | Shell (ble.sh replaces Readline) | Yes — marked region in its buffer | Right/`C-f`/`C-e`/`End` (EOL), `M-f` word, `S-RET`, `C-j` exec+accept; Tab ≠ accept | compspecs + history; `ble-bind` | No — ANSI on grid |
| PSReadLine (pwsh) | Shell (PSReadLine) | Yes (`InlineView`) / list (`ListView`) | RightArrow whole, Ctrl+f/ForwardWord word | Predictor plugins (DLL, 20 ms hard timeout) | No |
| Nushell/Reedline | Shell (Reedline) | Yes (`Hinter`) | Reedline keys | `Completer` trait; external closure completer | No |
| Fish | Shell (own reader) | Yes (autosuggestion range) | Right/Ctrl-F whole, Alt-Right/F word, partials | `complete`, `-C` | No |
| Zsh + autosuggestions | Shell (ZLE) | Yes (`POSTDISPLAY`) | widget-dependent (Right etc.) | `compinit`; zpty strategy | No |
| Fig / Q / Warp | **Terminal-as-editor** (PTY interposed / pre-PTY editor) | Yes, own UI | Own keys; accept → buffer/keystrokes | Specs/generators (**executable**) | **Yes — own popup** |
| VS Code terminal | Shell for ghost; VS Code for popup | Both | VS Code + shell keys | OSC 633 feed; proposed API | **Yes (popup)** |

Reading of the table: every shell-side system keeps the terminal a pure VT interpreter.
Only editor-first products (Warp, Fig) and IDE terminals (VS Code) paint their own UI —
and VS Code's provider API is still a proposal. That is the landscape Cacharrito's
documented boundary already assumes.

---

## 4. Cacharrito today (verified in the code)

Labels below are **Implemented** unless stated otherwise. File references are to this
checkout at the time of writing.

### 4.1 One global shell, no retained identity

- **`GeneralConfig.shell`** (`crates/cacharrito-config/src/schema/mod.rs:70`,
  `lib.rs:202`) is the single shell setting, e.g. `# shell = "/bin/zsh --login"`
  (`schema/mod.rs:365`). It is documented as restart-required
  (`docs/CONFIG.md:181`); statically, hot-reload does not propagate a shell change to
  the spawner, which is built once in `setup()` (`crates/cacharrito/src/ui/app.rs` ~886)
  — **static evidence, not verified by running** (see §12).
- `ShellSpawner` (`session/mod.rs:730/566`) reuses one `CoreConfig` for every tab;
  `spawn_in(size,wake,cwd)` varies only cwd; `open_tab_in(size,cwd)` (`session/mod.rs:839`)
  and `new_tab_from_ui`/`action_new_tab` (`app.rs:369/678`) inherit the active cwd.
  There is no per-tab shell parameter anywhere in the spawn path.
- Resolution (`pty/shell.rs from_config`, ~56-74): `parse_command_line` (program + args)
  or `default_shell` — Unix: passwd shell (`pty/unix.rs:29` `getpwuid`) → `$SHELL` →
  `/bin/sh`; Windows: `pwsh -NoLogo` → `powershell` → `%COMSPEC%`/cmd
  (`pty/windows.rs:149`). **Contradiction found:** `docs/architecture/01` documents the
  order as `$SHELL` → passwd; the code does passwd → `$SHELL`. **The code wins**; the
  doc should be corrected by its owner (not by this report).
- `ShellSpec{program,args,cwd,env}` (`shell.rs:10-15`) is consumed in `pty::spawn`
  (`pty/mod.rs:111-124`) and **not retained**: `TerminalSession` (`session/mod.rs:185`)
  and the pane have no shell field; `TabEntry` (`app.rs:54`) has only a label. So the
  terminal cannot currently answer "which shell was spawned" — by design, and §1 argues
  it should not need to.
- CLI (`crates/cacharrito/src/cli.rs`) has only `--working-directory`; there is no
  `--shell`/`--profile`. The "+" tab button (`ui/tabs.rs`) has no dropdown.
  `ui/terminal.rs` is pure rendering; the cursor is already a **separate overlay**
  (`terminal.rs:116`, 470-540) — the only existing precedent for a future ghost overlay.
  There is no settings UI (deferred); `Action::OpenSettings` (`keys.rs:116`) has no UI.

### 4.2 Environment injected at spawn

`TERM` (currently fixed `xterm-256color` in `app.rs:887`; own terminfo is TODO),
`COLORTERM=truecolor`, `TERM_PROGRAM=cacharrito`, `TERM_PROGRAM_VERSION`
(`shell.rs:66-70`); `config.env` may override afterwards. **Implemented.**

### 4.3 Input flow and one verified defect

Rune `KeyEvent` → `ui/keys.rs:17-56` → chords consumed in `app.rs:1072-1103` →
`SessionManager::handle` encodes per modes (`session/mod.rs:1256-1294`) → `encoder.rs`
(`BasicEncoder`; bracketed paste 354-372) → PTY FIFO. **Verified defect:** in legacy
mode the encoder drops modifiers on arrow keys (Ctrl+Right is emitted as `ESC[C`,
`encoder.rs:85-130`), degrading word-wise acceptance in `ble.sh`/PSReadLine.
Shift-Tab (`ESC[Z`) works. Ctrl-Tab is indistinguishable from Tab in legacy mode (only
the Kitty keyboard protocol separates them). Fixing the legacy-modifier loss is in the
MVP roadmap (§8) because it is a fidelity bug, not a suggestion feature.

### 4.4 OSC and shell-integration snippets

`OscRouter` (`crates/cacharrito-core/src/osc/mod.rs`) dispatches 0/2 (title), 7 (cwd),
8 (links), 52 (clipboard), 133 PromptMark A/B/C/D (374-383) and discards the rest; caps
payloads at 1 MiB. **The UI currently discards PromptMarks** (`app.rs:574-578`).
Snippets in `assets/shell-integration/{bash.sh,zsh.sh,fish.fish}` emit 7/0/133 A/C/D —
**none emits B** (command-start), and **no `pwsh` snippet exists**. All of the above is
**Implemented** except the missing pieces named.

---

## 5. Shell identity: spawn hint, announcement, or nothing

| Signal | What it tells | Truth value | Verdict |
|---|---|---|---|
| Spawn-time shell (`ShellSpec`) | What was launched | Birth hint only; stale after `exec`/subshell/`pwsh`-in-bash/`ssh` | Optional label; **never authority** |
| Foreground process (`/proc/<pgid>/...`) | Current foreground program | Diagnostic only; breaks under `ssh`/`tmux` nesting (remote identity invisible) | Label/debug only. (`foreground_cwd`, Linux `pty/mod.rs:474`, exists for cwd — not identity.) |
| `TERM_PROGRAM=cacharrito` (terminal→shell) | "You are inside Cacharrito" | **Implemented**, reliable | Keep; this is the direction that works |
| OSC announcement (shell→terminal), e.g. parameters on 133 or 633-style, re-sent at each `133;A` | Plugin capabilities ("I can paint ghosts", "suggest-mode on") | Display-only, untrusted; lease = one prompt | **Designed** — only if a terminal-side feature ever needs it |
| Manual config / profile | User's intent at launch | User truth, not runtime truth | Profiles (§6) |

**Live identity changes** (`exec zsh`, typing `pwsh`, `ssh`, starting `tmux`) all reduce
to the same statement: the byte stream is the truth, and any cached identity is a cache
invalidation bug waiting to happen. Nested `tmux`/`ssh` consume and re-emit OSC 133 and
make the remote shell invisible by construction. Therefore: **accept all commands, know
nothing per-tab, let plugins announce capabilities if ever needed.**

---

## 6. Shell profiles à la VS Code

### 6.1 How others do it (verified 2026-12-18)

| Terminal | Config surface | Selection UI | Notes |
|---|---|---|---|
| VS Code | `terminal.integrated.profiles.{windows,linux,osx}`: name → `{path\|source (Windows only: PowerShell/Git Bash), args[], env{} (null deletes), icon, color, overrideName}`; `defaultProfile.<plat>`; `automationProfile` for tasks/debug | Chevron next to "+"; "Select Default Profile"; `null` profile hides it | Auto-detects standard shells; warns on paths writable by others; default `$SHELL` (Linux/mac), PowerShell (Windows). E.g. `"zsh (login)": {"path":"zsh","args":["-l"]}` |
| Windows Terminal | `settings.json` `profiles:{defaults,list:[{guid,name,commandline,icon,colorScheme,startingDirectory,hidden,environment}]}`; `defaultProfile` = GUID or name | Chevron next to "+" | Third-party JSON fragments update by GUID; dynamic profiles (WSL/Azure/PowerShell); a profile's `environment` **replaces** `defaults`' |
| WezTerm | `default_prog` (argv array; on POSIX deliberately uses passwd shell, ignoring `$SHELL`) + `launch_menu`: `SpawnCommand{label,args[],cwd,set_environment_variables}` | Launch menu | Mux domains (local/SSH/WSL) are orthogonal to shell choice |
| iTerm2 | Profile = whole session bundle (`Name`+`Guid` mandatory, Command login/custom/SSH, fonts/colours…); Dynamic Profiles JSON/plist with hot-reload | Profile manager | Automatic Profile Switching changes **appearance**, not the running shell |
| Kitty | **No profiles** — one `shell .` option (=$SHELL/passwd) | — | — |
| Ghostty | **No profiles** — global `command` (+ `initial-command`, `-e`) | — | — |
| Alacritty | **No profiles** — `[terminal] shell = {program,args}` | — | — |

Pattern: heavy profiles live where multi-shell is a Windows/macOS reality; pure-Linux
terminals ship one global shell. Cacharrito's target (Arch + KDE) matches the second
group today; its Windows dev host matches the first. Its only documented shell today is
the single `general.shell`.

### 6.2 Cacharrito fit

What exists (§4.1) is already shaped for a small step: `ShellSpec{program,args,cwd,env}`
is exactly a spawn profile minus a name. Missing: a name, a list, a default-profile
pointer, CLI selection, and any spawn path that accepts a profile instead of only cwd.

### 6.3 Proposal (Designed — phased)

- **Phase 0 (today, Implemented):** single global `general.shell`.
- **Phase 1 (TOML only):** `[[profiles]]`/`[[shells]]` entries with `name` +
  `command`/`program`+`args` + `env` (+ optional cwd); a `default-profile` key falling
  back to legacy `general.shell`; touches schema/merge/validate/save in
  `cacharrito-config` (no Rune), `PaneSpawner::spawn_in`/`open_tab_in` accepting a
  profile, optional CLI `--profile`/`--shell`. Passive auto-detection from `/etc/shells`
  + `PATH` (bash/zsh/fish/pwsh) may propose example entries only — **never execute
  anything to detect, never auto-populate the UI**. (On the verification host
  `/etc/shells` lists only `sh/bash/rbash/git-shell`: it would not even find `pwsh`.)
- **Phase 2 (UI, later):** Rune chevron selector next to "+" — only once menu/settings
  infrastructure exists (deferred in `docs/PLAN.md`).

**Explicitly not in the MVP:** JSON fragments, GUIDs, per-profile icons/colours/themes,
`automationProfile`, mux domains, iTerm2-style dynamic profiles.

### 6.4 Relation to suggestions

A profile is a **birth hint**: `bash` → maybe `ble.sh`; `pwsh` → predictor available;
custom `env` for plugin flags. It is **never a live authority**: after `exec pwsh` in a
bash-born tab, PSReadLine must work identically, because the plugin — not the profile —
paints and accepts. Security exposure is low: the command is the user's own, same trust
as `general.shell` today; the only new risk is importing someone else's profiles, which
is out of scope.

---

## 7. Options A/B/C/D and recommendation

### 7.1 The options

- **A) Shell-side plugin.** Cacharrito ships/recommends snippets and documented opt-ins
  (`ble.sh` for Bash, PSReadLine predictor for pwsh). Almost zero terminal code.
  **Recommended for the MVP.**
- **B) Terminal-side Rune overlay.** Terminal computes candidates (completers/history)
  and paints a ghost/popup as a Rune overlay (the cursor overlay precedent,
  `terminal.rs:116`), injecting accepted text into the PTY. **Deferred**: gated,
  optional, shell-driven; only for Bash-without-`ble.sh`, if ever.
- **C) Hybrid OSC.** Shell generates, terminal paints via OSC/API. Minimal elements are
  **already Implemented** (OSC 7/133 parsing, `TERM_PROGRAM`); a capability announcement
  is **Designed** (§5) and only needed if B ever exists.
- **D) Prediction engines.** *D-local* (terminal/shell history predictor) is part of A —
  PSReadLine's history predictor and `ble.sh`'s history completion already are this.
  *D-cloud* (Q/Warp-style AI) is **rejected for the MVP**: privacy (context leaves the
  machine), cost, and Q's terminal was withdrawn in favour of Kiro.

### 7.2 Matrix

| Criterion | A shell-side | B terminal overlay+inject | C hybrid OSC | D-local / D-cloud |
|---|---|---|---|---|
| Terminal code cost | ~none (snippets, docs) | High (overlay, providers, injection) | Low now; medium if B | Low (in A) / high+external service |
| UX | Native per shell; best fidelity | Uniform, but fights shell redraw | Native + terminal chrome | Native / cloud latency |
| Shell compat (Bash > pwsh > zsh/fish) | Excellent (plugins exist) | Poor: must reimplement per shell | Good | Good / n/a |
| Main risks | Plugin absent on stock Bash (ghost impossible, §2.1) | PTY races, echo-off leaks, ANSI/multiline prompts (§10) | Announcement spoofing (mitigate: display-only) | History contains secrets / cloud exfiltration |
| Architecture fit | Perfect (documented boundary) | Overlay only in `cacharrito`; events as plain structs in core | New OSC = plain struct in core, no Rune below UI | Local: shell-side. Cloud: contradicts untrusted-output posture |

### 7.3 Why A wins for the MVP

Every shell that can show a ghost already paints it as ANSI on the grid; the terminal's
job reduces to **not breaking it** (fidelity, modifiers, DA/CPR replies). Option B pays
the highest cost to duplicate, worse, what `ble.sh` and PSReadLine already do, and adds
the only genuinely dangerous operation in this report: writing bytes into a PTY whose
reader is a program you do not control. C's minimal already-implemented elements
(OSC 133 zones, `TERM_PROGRAM`) are worth completing because they are cheap and because
E7 (§9) needs the `B` mark. B remains a legitimate *later* experiment for stock Bash,
where no ghost is otherwise possible.

### 7.4 Cross-cutting: providers, security, performance

- **Provider cycle (any future B/C):** request → cancel → debounce → latency budget.
  The reference budget in the wild is PSReadLine's **20 ms hard predictor timeout**.
- **Security:** an external completer *is* code execution from `PATH`. Rules for any
  future implementation: allowlist, timeout, output cap, **never `shell=true`, never
  execute because an OSC announcement said so**. The spawn cost per Tab keypress is paid
  by whoever invokes the completer (shell or terminal) — budget it accordingly.
- **Reusable completion sources (Appendix A):** Bash `-C`, Cobra's `__complete` shim
  (measured ≈23-24 ms/run for `gh`; no verified `--generate-shell-completion` flag),
  `clap_complete` (ahead-of-time scripts vs unstable `COMPLETE=<shell>` dynamic mode),
  carapace (exports `COMP_*`, `CARAPACE_COMPLINE="${COMP_LINE:0:COMP_POINT}"`, spawns a Go
  binary — attractive terminal-side because it lexes the raw line; runtime protocol
  **not verified**), history files (Bash `HISTFILE` with `#epoch` lines, zsh `HISTFILE`,
  fish `$XDG_DATA_HOME/fish/fish_history` YAML-like **and may contain secrets — treat as
  sensitive**), cached `PATH` scans, cwd from OSC 7/`/proc`, system git completions,
  cached man-page scans of `$MANPATH`. Inspiration only: WezTerm Lua plugin model, kitty
  kittens/remote, VS Code's proposed suggest API, Starship (deterministic modules/cache
  ideas, not a completer).

---

## 8. Phased roadmap

**MVP (minimum, fidelity first):**
1. Fix legacy-mode modifier loss on modified arrow keys (`encoder.rs:85-130`) — fidelity
   bug affecting `ble.sh`/PSReadLine acceptance today.
2. Add the missing `pwsh` shell-integration snippet (OSC 7/0/133 parity with bash/zsh/fish).
3. Snippets emit OSC 133 `B` at end of prompt; UI stops discarding PromptMarks
   (`app.rs:574-578`) — record-only, no painting change. Gate: E7.
4. Document `ble.sh` as the recommended Bash opt-in (do not bundle; license §11 Q4) and
   PSReadLine predictors for `pwsh`. Gate: E3a/E3b observation.
5. Optional: retain spawn basename as a tab label hint (display only, never authority).

**Then:** TOML profiles Phase 1 (§6.3) — independent of suggestions; do it when config
work is scheduled, not as a suggestion prerequisite.

**Later, gated experiments (§9):** E1 (decoupled ghost overlay) only if E3a shows
`ble.sh` insufficient; E4/E5 (external/programmatic completers) before any E2
(injection); E2 injection only behind explicit enablement; E3b once `pwsh` exists on a
host; E6 (OSC 633 parser) last — its `E` mark arrives at execute time and is useless for
live ghost text.

**Last:** profiles Phase 2 selector UI, when menus/settings land.

---

## 9. Validation experiments

Each experiment has explicit success/failure criteria. Order: **E7 → E3a → (E1 only if
needed) → E5/E4 → E2 gated → E3b → E6.**

- **E7 — Prompt-zone marks (gate for everything).** Snippet emits OSC 133 `B` at the end
  of the prompt; terminal records the editable-region start. Corpus: 1- and 2-line
  prompts, starship-style redraws, right prompts, PS2 continuation, `ble.sh` re-renders.
  *Success:* exact zone 100% on simple corpus, ≥ 95% on advanced. *Failure:* any simple
  case mis-zoned → fix snippets before proceeding.
- **E3a — `ble.sh` untouched.** Run `ble.sh` in Bash inside unmodified Cacharrito;
  capture the stream (ghost SGR, save/restore cursor, erase-EOL, DA/CPR replies,
  acceptance keys, `DEBUG`-trap/`PS0` conflicts). *Success:* ghost + acceptance work
  as-is → MVP stance "observe the shell" is validated. *Failure:* specific byte-stream
  defects listed to fix as fidelity bugs.
- **E3b — PSReadLine/`pwsh`.** `InlineView` + `ListView` + a minimal predictor.
  *Success:* works with no terminal change beyond the snippet. *Blocked:* `pwsh` absent
  on the verification host — **Pending validation**.
- **E1 — Decoupled Rune ghost overlay.** Ghost painted as overlay (cursor precedent
  `terminal.rs:5-7/116`), never wrapped; grid hash identical with/without ghost; copy
  excludes ghost; ≤ 1 stale frame. *Only if E3a insufficient.*
- **E2 — Injection on accept (riskiest).** Write accepted bytes to the PTY. Matrix:
  multiline/PS2, non-final cursor, echo-off (`read -s`, `sudo` — **never accept; no API
  exists to detect echo-off**), full-screen (`vim`/`htop`), program stdin, redraw races
  (wait for ESU/timeout or bracketed paste), double-accept if the shell already owns
  Right. Disable outside the B..C zone and on alt-screen. *Success:* harness ≥ 30 cases,
  **zero leaked bytes**.
- **E4 — External completer from terminal (carapace/`clap_complete`).** Reconstruct
  words from the B-zone + cursor; oracle = real `COMP_WORDS`. Cases: quotes,
  `VAR=x cmd --flag="a b"`, mid-word cursor, `;`/`|`/`&&`, redirections, multiline.
  *Success:* ≥ 95% word agreement and p95 < threshold (proposed 50 ms — **to be fixed by
  Javier**, §11). Carapace runtime protocol **not verified**.
- **E5 — Programmatic Bash completion.** Set `COMP_*`, invoke completion, read
  `COMPREPLY`; measure side effects.
- **E6 — OSC 633 parser (A/B/E/C/D with nonce).** Last; note `E` (exact command) arrives
  at execution, so it cannot drive a live ghost.

---

## 10. PTY risks and edge cases

Input echo-off has **no detectable signal** — the single strongest argument against
terminal-side injection. Also: alt-screen programs; IXON (Ctrl-S stalls output);
embedded paste terminators (already sanitised by `encoder.rs:356-374`, tested);
resize/`SIGWINCH`; DEC 2026 synchronised output without ESU (the `vte` 150 ms timeout
applies); the 256 KiB / 2 ms per-frame parse budget (late marks); Ctrl+C with a popup
open; `tmux`/`ssh` nesting (133 consumed/re-emitted, remote identity invisible); IME
commit-only input. Any future overlay must additionally guarantee: copy excludes ghost,
search excludes ghost, grid hash unaffected.

---

## 11. Open questions for Javier

1. Should the shell **always** own acceptance (MVP stance), with terminal-side
   acceptance only as a gated experiment? (Recommended: yes.)
2. Is `pwsh` a Linux target via installed `pwsh`, or only the Windows dev host?
3. Snippets: auto-injected at spawn or manual opt-in in rc files?
4. **Licenses:** `ble.sh` license reported as BSD by one worker — **not verified**;
   confirm before any bundling. `bash-completion` is GPL-2.0: system copy only, never
   bundled (project policy bans GPL in v1). Q2 (Cacharrito's own license) remains open.
5. Retain the spawn shell basename as a display label? (Hint only.)
6. TOML profiles now, or after suggestions? (Independent; §6.3.)
7. Latency/accuracy thresholds for E4 (proposed p95 < 50 ms, ≥ 95% word agreement)?
8. Does the profile-selector UI (Phase 2) enter the roadmap, and when?
9. Should `docs/architecture/01`'s shell-resolution order be corrected to match the code
   (passwd → `$SHELL`)? Owner: Main.

Q1 (Rune pin) and Q2 (license) are not decided or pre-empted by this report.

---

## 12. Contradictions and unverified claims

**Contradictions found between sources (reported, not resolved silently):**

1. **Shell resolution order:** `docs/architecture/01` says `$SHELL` → passwd; the code
   (`pty/shell.rs`, `pty/unix.rs:29`) does passwd → `$SHELL`. → Code wins.
2. **PSReadLine predictive default:** Microsoft docs say both "disabled by default" and
   "default-on if a VT is available" (version-dependent; §2.4).
3. **`complete_auto_delay` default:** 1 ms (wiki/manual) vs 100 ms (template comment) in
   `ble.sh` materials. Effective value **not verified**.
4. **Amazon Q docs:** "Q CLI has become Kiro CLI" vs Kiro's own retirement note (3.0.0)
   for terminal autocomplete (§2.8).

**Not verified (no worker could verify; do not rely on these):**

- `ble.sh` behaviour inside Cacharrito (not installed on verification host); its canvas
  control-character sanitising; its license (BSD claim is single-sourced).
- `pwsh`/PSReadLine behaviour inside Cacharrito (`pwsh` not on `PATH` locally).
- Hot-reload shell non-propagation: static evidence only, not exercised by running.
- WezTerm's *absence* of an own popup (no documenting source found either way).
- Amazon Q's exact capture mechanism in current docs.
- carapace's runtime protocol details; any `--generate-shell-completion` flag for Cobra.
- Windows Terminal's stable "shell completions" (spec #1595 unconfirmed).

Everything else labelled **Implemented** was checked against the cited files;
**Designed** items (§5 announcement, §6.3 profiles, §8 roadmap beyond MVP fixes, §9
experiments) are proposals with no code behind them.

---

## 13. Sources

Web sources were verified on **2026-12-18**. Local sources are Cacharrito files in this
checkout (cited inline).

**Bash / shells**
- GNU Bash manual — Programmable Completion: https://www.gnu.org/software/bash/manual/html_node/Programmable-Completion.html
- GNU Bash manual — Programmable Completion Builtins: https://www.gnu.org/software/bash/manual/html_node/Programmable-Completion-Builtins.html
- GNU Bash manual — Bash Variables: https://www.gnu.org/software/bash/manual/html_node/Bash-Variables.html
- readline(3) man page: https://man7.org/linux/man-pages/man3/readline.3.html
- bash-completion: https://github.com/scop/bash-completion
- ble.sh: https://github.com/akinomyoga/ble.sh · Manual 7 Completion: https://github.com/akinomyoga/ble.sh/wiki/Manual-%C2%A77-Completion
- Fish interactive shell: https://fishshell.com/docs/current/interactive.html · `complete`: https://fishshell.com/docs/current/cmds/complete.html · completions: https://fishshell.com/docs/current/completions.html · terminal compatibility: https://fishshell.com/docs/current/terminal-compatibility.html · reader source: https://raw.githubusercontent.com/fish-shell/fish-shell/master/src/reader/reader.rs
- zsh-autosuggestions: https://github.com/zsh-users/zsh-autosuggestions

**PowerShell**
- About using predictors: https://learn.microsoft.com/en-us/powershell/scripting/learn/shell/using-predictors
- Create a command-line predictor: https://learn.microsoft.com/en-us/powershell/scripting/dev-cross-plat/create-cmdline-predictor
- PSReadLine: https://github.com/PowerShell/PSReadLine

**Nushell / Reedline**
- External completers cookbook: https://www.nushell.sh/cookbook/external_completers.html
- Custom completions: https://www.nushell.sh/book/custom_completions.html · Line editor: https://www.nushell.sh/book/line_editor.html
- Reedline: https://github.com/nushell/reedline

**Fig / Q / Warp**
- Fig handbook — executing shell commands: https://fig.io/docs/handbook/executing-shell-commands
- Amazon Q Developer User Guide — command-line assistance: https://docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/command-line-assistance.html
- Kiro CLI autocomplete: https://kiro.dev/docs/cli/autocomplete
- Warp terminal editor: https://docs.warp.dev/terminal/editor/ · command signatures: https://github.com/warpdotdev/command-signatures

**Terminals and profiles**
- VS Code terminal shell integration: https://code.visualstudio.com/docs/terminal/shell-integration · profiles: https://code.visualstudio.com/docs/terminal/profiles
- Windows Terminal shell integration: https://learn.microsoft.com/en-us/windows/terminal/tutorials/shell-integration · profile advanced: https://learn.microsoft.com/en-us/windows/terminal/customize-settings/profile-advanced · JSON fragments: https://learn.microsoft.com/en-us/windows/terminal/customize-settings/json-fragment-extensions
- iTerm2 shell integration: https://iterm2.com/documentation-shell-integration.html · Dynamic Profiles: https://iterm2.com/documentation-dynamic-profiles.html
- WezTerm shell integration: https://wezterm.org/shell-integration.html · launch menu: https://wezterm.org/config/lua/config/launch_menu.html
- Ghostty shell integration: https://ghostty.org/docs/features/shell-integration
- Kitty shell integration: https://sw.kovidgoyal.net/kitty/shell-integration/
- Alacritty configuration: https://alacritty.org/config-alacritty.html

---

## Appendix A. Reusable completion sources (notes for any future Option B/C)

- **Bash `-C`:** external binary receives argv + `COMP_*` env, writes candidates to stdout.
- **Cobra (Go):** shim `<bin> __complete <words> <toComplete>` prints `text\tdescription`
  lines + `:<directive>`; measured ≈ 23-24 ms/run (`gh`). No verified
  `--generate-shell-completion` flag.
- **clap_complete (Rust):** ahead-of-time generated scripts (Bash/Zsh/Fish/PowerShell/
  Elvish), or unstable-dynamic via `COMPLETE=<shell>` env (interface unstable).
- **carapace (Go):** exports `COMP_*`, sets `CARAPACE_COMPLINE="${COMP_LINE:0:COMP_POINT}"`,
  invoked as `<cmd> _carapace <shell>`; lexes the raw line — convenient terminal-side.
- **Histories:** Bash `~/.bash_history` (`#epoch` comment lines), zsh `HISTFILE`, fish
  `$XDG_DATA_HOME/fish/fish_history` (YAML-like; **may contain secrets — handle as sensitive**).
- **Other cheap sources:** cached `PATH` scan, cwd via OSC 7 or `/proc`, system git
  completions, cached man-page scan over `$MANPATH`.
- **Fig specs are TypeScript/JavaScript with executable generators — not JSON data.**
