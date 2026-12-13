# Cacharrito shell integration for fish.
#
# Emits OSC 7 (current working directory) and OSC 133 (prompt marks). It
# defines event functions in the running shell only; it never edits your
# config files.
#
# Enable it from ~/.config/fish/config.fish (one line, optional):
#   test -f ~/.local/share/cacharrito/shell-integration/fish.fish; and source ~/.local/share/cacharrito/shell-integration/fish.fish
# Disable it by removing that line (or the package that installed it).

if set -q __CACHARRITO_FISH_INTEGRATION
    return 0
end
set -g __CACHARRITO_FISH_INTEGRATION 1

# OSC 7: ESC ] 7 ; file://HOST/PATH BEL (fish's url style percent-encodes PATH)
function __cacharrito_osc7 --on-event fish_prompt
    set -l host (hostname)
    set host (string split -f1 . -- $host)
    # BEL terminates the OSC; it avoids backslash escaping inside fish single quotes.
    printf '\e]7;file://%s%s\a' $host (string escape --style=url -- $PWD)
    printf '\e]133;A\a'
end

# OSC 133 ; C: command output starts.
function __cacharrito_preexec --on-event fish_preexec
    printf '\e]133;C\a'
end

# OSC 133 ; D ; status: command finished with its exit status.
function __cacharrito_postexec --on-event fish_postexec
    printf '\e]133;D;%s\a' $status
end
