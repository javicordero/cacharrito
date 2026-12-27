# Shell integration

On Windows, Cacharrito embeds `windows-cwd.ps1` for interactive PowerShell sessions.
It reports drive-letter paths via OSC 9;9 without enabling predictions or changing
titles. The hook skips setup if the profile already loaded `pwsh.ps1`. See
[configuration](../../docs/CONFIG.md) for the `powershell-cwd` switch.

Optional snippets that make Cacharrito aware of the shell's working directory
and command boundaries, and that give tabs a clean title. They are sourced by
the user's shell; nothing here edits `~/.bashrc`, `~/.zshrc`,
`~/.config/fish/config.fish` or your PowerShell `$PROFILE`.

| File | Shell | Emits |
|---|---|---|
| `bash.sh` | bash | OSC 7, OSC 0, OSC 133 A/C/D |
| `zsh.sh` | zsh | OSC 7, OSC 0, OSC 133 A/C/D |
| `fish.fish` | fish | OSC 7, OSC 0, OSC 133 A/C/D |
| `pwsh.ps1` | pwsh | OSC 7, OSC 0, OSC 133 A/B/D (no C, see below) |

## What they emit

- **OSC 7** `ESC ] 7 ; file://HOST/PATH ST`: the current directory,
  percent-encoded. Cacharrito uses it to inherit the cwd for new tabs and
  windows. The host is the short hostname (the terminal only changes
  directory locally when it matches).
- **OSC 0** `ESC ] 0 ; TITLE ST` (BEL in fish): a clean tab title.
  - At the prompt it is the current folder name, or `~` in your home
    directory and `/` at the filesystem root.
  - While a command runs it is the basename of the first command word (for
    example `cargo` or `sleep`), skipping leading
    `VAR=value` assignments.
  - On the next prompt it returns to the folder name. If a program sets its
    own title while it runs (vim, ssh, ...), that title stays until the program
    exits and the prompt restores the folder title.
  - ASCII control characters are stripped from the title. In bash the title
    hook runs last in `PROMPT_COMMAND`, so it also replaces the
    `user@host: path` title that some system `/etc/bash.bashrc`
    files emit. A prompt or hook that sets the title even later still wins.
- **OSC 133** prompt marks: `A` prompt start, `C` command output start,
  `D ; <exit>` command finished with its status. They enable prompt
  navigation, exit-status marks and "command finished" notifications.
  `B` (command start / end of prompt) is deliberately not emitted by the
  bash, zsh and fish snippets: it would require wrapping the user's prompt
  string (`PS1`/prompt function), which conflicts with themes. The UI
  already records the latest mark per pane (record-only, no UI yet), so if
  an external snippet — for example Starship's own OSC 133 output — emits
  `B`, Cacharrito stores it. The pwsh snippet below does emit `B` at the
  end of the returned prompt (and `D` at the start of the next prompt),
  because in PowerShell the previous `prompt` function can be preserved
  and wrapped without changing its output.

## Enable (one line in your rc file)

```bash
# ~/.bashrc
[ -f ~/.local/share/cacharrito/shell-integration/bash.sh ] && . ~/.local/share/cacharrito/shell-integration/bash.sh
```

```zsh
# ~/.zshrc
[ -f ~/.local/share/cacharrito/shell-integration/zsh.sh ] && source ~/.local/share/cacharrito/shell-integration/zsh.sh
```

```fish
# ~/.config/fish/config.fish
test -f ~/.local/share/cacharrito/shell-integration/fish.fish; and source ~/.local/share/cacharrito/shell-integration/fish.fish
```

```powershell
# $PROFILE (pwsh)
if (Test-Path "$HOME/.local/share/cacharrito/shell-integration/pwsh.ps1") { . "$HOME/.local/share/cacharrito/shell-integration/pwsh.ps1" }
```

For pwsh the summary is: it preserves your existing `prompt` function
(calling it and adding sequences around its returned text), emits OSC 7
with a percent-escaped `file://` URI, OSC 0 with the folder/`~` title,
and OSC 133 `D;<exit>` at the start of the next prompt (using the `$?` /
`$LASTEXITCODE` captured before the saved prompt runs, restoring
`$LASTEXITCODE` afterwards), `A` at the start of the returned prompt and
`B` at its end. `C` is omitted: PowerShell has no safe, simple
pre-execution hook for it, and this snippet never replaces PSReadLine key
handlers to fake one.

System-wide installs live in `/usr/share/cacharrito/shell-integration/`; adjust
the path. Snippets are idempotent: sourcing them twice is a no-op.

Bash keeps an existing `PROMPT_COMMAND` (string or array), an existing
`PS0` and an existing `DEBUG` trap. A `DEBUG` trap set after sourcing
replaces the hook that updates the running-command title; the other OSC marks
and the prompt folder title keep working.

## Shell-driven suggestions (opt-in, no terminal-side ghost)

Cacharrito draws no suggestions of its own. Any ghost text comes from the
shell's own line editor, and accepting it is that editor's job: the modified
cursor keys Cacharrito sends to the PTY in legacy mode (ESC[1;{mod}C and
friends for Ctrl/Alt/Shift) are what those editors decode, so e.g.
Alt+Right reaches ble.sh as word-wise acceptance instead of a bare Right.
The app never installs ble.sh or any plugin and never edits your rc files;
both snippets below are lines you add yourself, only if you already want
the plugin. The ble.sh face and keys below were verified in a PTY against
ble.sh 0.4.0-devel3 on Arch Linux (muted `fg=244` ghost with no background,
Tab/C-i and Right acceptance, and the Tab completion listing when no
suggestion is showing). The pwsh side remains **pending validation**
(experiment E3b in the research notes) and was not installed where this
was written.

### Bash + ble.sh (only if you already installed ble.sh)

Add ble.sh's own attach line to your ~/.bashrc yourself, e.g.:

    # ~/.bashrc — your line, your install; Cacharrito never adds it
    [ -f ~/.local/share/blesh/ble.sh ] && source ~/.local/share/blesh/ble.sh --attach

Suggested order to validate (E3a): source the Cacharrito snippet first and
the ble.sh line after it, so ble.sh attaches last as the line editor; check
that the folder/command titles and OSC 7 still arrive. If titles break, try
the reverse order and report which one works. The app itself is agnostic:
it only forwards keys and paints ANSI.

ble.sh paints its suggestion with the `auto_complete` face, whose default is
`bg=254,fg=238` — a light block behind the ghost on a dark terminal. To get
a plain muted-grey ghost on the terminal's default background instead, add
the following lines to your ~/.bashrc **after** the ble.sh attach line (the
`ble-face`/`ble-bind` commands need ble.sh loaded; if the `auto_complete`
keymap is not defined yet ble.sh queues the bindings until it is):

    # ~/.bashrc — after the ble.sh attach line
    if [[ ${TERM_PROGRAM-} == cacharrito ]] && declare -F ble-face >/dev/null 2>&1; then
      ble-face auto_complete=fg=244
      ble-bind -m auto_complete -f TAB auto_complete/insert-on-end
      ble-bind -m auto_complete -f C-i auto_complete/insert-on-end
    fi

`fg=244` alone (no `bg=`) is the whole styling: this ble.sh version's face
spec has no dim/faint attribute, so a mid-grey foreground with no background
gives the faint look. The two `ble-bind` lines only take effect inside the
`auto_complete` keymap, which ble.sh pushes while a suggestion is showing:
Tab (delivered as C-i by most terminals, hence both names) then accepts the
whole suggestion like Right does, and wins over the completion menu for
that first Tab. With no suggestion showing, Tab keeps ble.sh's usual
completion/menu behaviour, and the menu's selected candidate keeps its own
highlight — only the inline suggestion loses its background.

| Key (in ble.sh) | Accepts / does |
|---|---|
| Right, End, Ctrl+f, Ctrl+e (at end of line) | Whole ghost suggestion |
| Tab, C-i (only with the lines above, suggestion showing) | Whole ghost suggestion |
| Alt+f, Alt+Right | First word / C-word of the suggestion |
| Tab, Tab again | Completion menu (Tab does not accept the ghost by default) |
| Ctrl+j | Accept and execute |

Test: type the start of a command you ran before (e.g. 'git che'), pause,
and a faint ghost completion should appear after the cursor in muted grey
on the default background. Right/End/Ctrl+f should accept it into the
line; Alt+Right/Alt+f accept one word. With the lines above, Tab accepts
the whole suggestion while it is showing; with no suggestion (e.g. a fresh
partial path) Tab still opens ble.sh completion as usual.

### pwsh + PSReadLine Predictive IntelliSense

The pwsh.ps1 snippet above already contains a conditional block: only
when $env:TERM_PROGRAM -eq 'cacharrito' does it run, in a try/catch:

    Set-PSReadLineOption -PredictionSource HistoryAndPlugin -PredictionViewStyle InlineView

falling back to -PredictionSource History on PSReadLine builds without
predictor-plugin support. Outside Cacharrito it changes nothing. If you
only want prediction and not OSC 7/0/133 from the snippet, paste that same
one-liner (wrapped in the TERM_PROGRAM check above and idempotent via a
$global: flag) into your $PROFILE yourself. No key handlers are touched:
PSReadLine's defaults stay — RightArrow accepts the whole suggestion,
Ctrl+f accepts the next word, and F2 toggles between the inline ghost
(InlineView) and the candidate list (ListView) if you prefer the list.

Test (E3b, pending): in pwsh inside Cacharrito, start typing a previous
command; a grey inline ghost should follow the cursor. RightArrow (or
Ctrl+f for a word) accepts it; F2 switches to the list view.

## Disable / uninstall

Remove the line from your rc file. `scripts/uninstall.sh` deletes the
installed snippets but never touches your rc files or your shell config.

## Remote sessions

Over SSH the remote host usually lacks Cacharrito's terminfo entry. Either
forward it (`infocmp -x cacharrito | ssh host tic -x`) or use
`TERM=xterm-256color` for the remote shell. OSC 7 keeps working; the
terminal treats a foreign hostname as metadata and does not chdir.
