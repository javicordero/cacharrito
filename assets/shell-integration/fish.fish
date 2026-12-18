# Cacharrito shell integration for fish.
#
# Emits OSC 7 (current working directory), OSC 0 (clean tab title) and OSC 133
# (prompt marks). It defines event functions in the running shell only; it never
# edits your config files.
#
# Enable it from ~/.config/fish/config.fish (one line, optional):
#   test -f ~/.local/share/cacharrito/shell-integration/fish.fish; and source ~/.local/share/cacharrito/shell-integration/fish.fish
# Disable it by removing that line (or the package that installed it).
#
# Title policy (shared with bash.sh and zsh.sh):
#   - At the prompt: the current folder name, or "~" in $HOME and "/" at root.
#   - While a command runs: the basename of its first command word.
#   - On the next prompt: the folder name again, replacing titles that programs
#     (vim, ssh, ...) set while they ran.
#   - Control characters are stripped so directory or command names cannot
#     break the OSC sequence.

if set -q __CACHARRITO_FISH_INTEGRATION
    return 0
end
set -g __CACHARRITO_FISH_INTEGRATION 1

# Strip ASCII control characters (C0 and DEL) from a title.
function __cacharrito_clean_title
    set -l value "$argv[1]"
    string replace -ra '[\x01-\x1f\x7f]' '' -- "$value"
end

# Basename of the first command word, skipping leading VAR=value assignments.
function __cacharrito_command_name
    set -l command (string trim -- "$argv[1]")
    while true
        if string match -qr '^[A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*[[:space:]]' -- "$command"
            set command (string replace -r '^[A-Za-z_][A-Za-z0-9_]*=[^[:space:]]*[[:space:]]+' '' -- "$command")
            continue
        end
        if string match -qr '^(!|time)[[:space:]]+' -- "$command"
            set command (string replace -r '^(!|time)[[:space:]]+' '' -- "$command")
            continue
        end
        break
    end
    set -l word (string match -r '^[^[:space:]]+' -- "$command")
    if test -z "$word"
        return 0
    end
    set word (string trim -c "'" -- "$word")
    set word (string trim -c '"' -- "$word")
    set word (string replace -r '^.*/' '' -- "$word")
    if test -n "$word"
        printf '%s\n' "$word"
    end
end

# OSC 0: clean folder title ("~" for $HOME, "/" for root, else basename).
function __cacharrito_emit_dir_title
    set -l dir "$PWD"
    set -l home ''
    if set -q HOME
        set home (string replace -r '/+$' '' -- "$HOME")
    end
    if test -n "$home"; and test "$dir" = "$home"
        set dir '~'
    else if test "$dir" = '/'; or test -z "$dir"
        set dir '/'
    else
        set dir (string replace -r '^.*/' '' -- "$dir")
        if test -z "$dir"
            set dir '/'
        end
    end
    set dir (__cacharrito_clean_title "$dir")
    printf '\e]0;%s\a' "$dir"
end

# OSC 7: ESC ] 7 ; file://HOST/PATH BEL (fish's url style percent-encodes PATH)
# plus OSC 133 ; A prompt start and the clean folder title.
function __cacharrito_prompt --on-event fish_prompt
    set -l host (hostname)
    set host (string split -f1 . -- $host)
    # BEL terminates the OSC; it avoids backslash escaping inside fish single quotes.
    printf '\e]7;file://%s%s\a' $host (string escape --style=url -- $PWD)
    printf '\e]133;A\a'
    __cacharrito_emit_dir_title
end

# OSC 133 ; C: command output starts, and OSC 0 with the command name.
function __cacharrito_preexec --on-event fish_preexec
    printf '\e]133;C\a'
    if set -q argv[1]
        set -l name (__cacharrito_command_name "$argv[1]")
        if test -n "$name"
            set name (__cacharrito_clean_title "$name")
            if test -n "$name"
                printf '\e]0;%s\a' "$name"
            end
        end
    end
end

# OSC 133 ; D ; status: command finished with its exit status.
function __cacharrito_postexec --on-event fish_postexec
    printf '\e]133;D;%s\a' $status
end
