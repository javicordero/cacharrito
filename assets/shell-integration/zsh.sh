# Cacharrito shell integration for zsh.
#
# Emits OSC 7 (current working directory) and OSC 133 (prompt marks). It
# registers precmd/preexec hooks in the running shell only; it never edits
# your rc files.
#
# Enable it from ~/.zshrc (one line, optional):
#   [ -f ~/.local/share/cacharrito/shell-integration/zsh.sh ] && source ~/.local/share/cacharrito/shell-integration/zsh.sh
# Disable it by removing that line (or the package that installed it).

if (( ${+__CACHARRITO_ZSH_INTEGRATION} )); then
  return 0
fi
typeset -g __CACHARRITO_ZSH_INTEGRATION=1

# Percent-encode $PWD and emit OSC 7: ESC ] 7 ; file://HOST/PATH ST
__cacharrito_osc7() {
  local host=${HOST:-$(uname -n 2>/dev/null)}
  host=${host%%.*}
  local path=${PWD-} i char hex
  local encoded=''
  local LC_ALL=C
  for ((i = 1; i <= ${#path}; i++)); do
    char=${path[i]}
    case ${char} in
      [a-zA-Z0-9/._~-]) encoded+=${char} ;;
      *) printf -v hex '%%%02X' "'${char}"; encoded+=${hex} ;;
    esac
  done
  printf '\033]7;file://%s%s\033\\' "${host}" "${encoded}"
}

__cacharrito_precmd() {
  local status=$?
  __cacharrito_osc7
  printf '\033]133;D;%s\033\\' "${status}"
  printf '\033]133;A\033\\'
}

__cacharrito_preexec() {
  printf '\033]133;C\033\\'
}

autoload -Uz add-zsh-hook
add-zsh-hook precmd __cacharrito_precmd
add-zsh-hook preexec __cacharrito_preexec
