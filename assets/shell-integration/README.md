# Shell integration

Optional snippets that make Cacharrito aware of the shell's working directory
and command boundaries, and that give tabs a clean title. They are sourced by
the user's shell; nothing here edits `~/.bashrc`, `~/.zshrc` or
`~/.config/fish/config.fish`.

| File | Shell | Emits |
|---|---|---|
| `bash.sh` | bash | OSC 7, OSC 0, OSC 133 A/C/D |
| `zsh.sh` | zsh | OSC 7, OSC 0, OSC 133 A/C/D |
| `fish.fish` | fish | OSC 7, OSC 0, OSC 133 A/C/D |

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
  `B` (command start) is deliberately not emitted: it would require
  wrapping the user's prompt string, which conflicts with themes.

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

System-wide installs live in `/usr/share/cacharrito/shell-integration/`; adjust
the path. Snippets are idempotent: sourcing them twice is a no-op.

Bash keeps an existing `PROMPT_COMMAND` (string or array), an existing
`PS0` and an existing `DEBUG` trap. A `DEBUG` trap set after sourcing
replaces the hook that updates the running-command title; the other OSC marks
and the prompt folder title keep working.

## Disable / uninstall

Remove the line from your rc file. `scripts/uninstall.sh` deletes the
installed snippets but never touches your rc files or your shell config.

## Remote sessions

Over SSH the remote host usually lacks Cacharrito's terminfo entry. Either
forward it (`infocmp -x cacharrito | ssh host tic -x`) or use
`TERM=xterm-256color` for the remote shell. OSC 7 keeps working; the
terminal treats a foreign hostname as metadata and does not chdir.
