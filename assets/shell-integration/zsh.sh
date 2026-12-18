# Cacharrito shell integration for zsh.
#
# Emits OSC 7 (current working directory), OSC 0 (clean tab title) and OSC 133
# (prompt marks). It registers precmd/preexec hooks in the running shell only;
# it never edits your rc files.
#
# Enable it from ~/.zshrc (one line, optional):
#   [ -f ~/.local/share/cacharrito/shell-integration/zsh.sh ] && source ~/.local/share/cacharrito/shell-integration/zsh.sh
# Disable it by removing that line (or the package that installed it).
#
# Title policy (shared with bash.sh and fish.fish):
#   - At the prompt: the current folder name, or "~" in $HOME and "/" at root.
#   - While a command runs: the basename of its first command word.
#   - On the next prompt: the folder name again, replacing titles that programs
#     (vim, ssh, ...) set while they ran.
#   - Control characters are stripped so directory or command names cannot
#     break the OSC sequence.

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

# Strip ASCII control characters (C0 and DEL) from a title in REPLY.
__cacharrito_clean_title() {
  emulate -L zsh
  local value=${1-} out='' ch
  local LC_ALL=C i
  for ((i = 1; i <= ${#value}; i++)); do
    ch=${value[i]}
    if [[ ${ch} == [[:cntrl:]] ]]; then
      continue
    fi
    out+=${ch}
  done
  REPLY=${out}
}

# Basename of the first command word (skipping leading VAR=value assignments)
# in REPLY; zsh's shell-word splitter honours quotes without evaluating.
__cacharrito_command_name() {
  emulate -L zsh
  setopt local_options noglob
  local LC_ALL=C
  local command=${1-} word
  local -a words
  words=(${(z)command})
  REPLY=''
  for word in "${words[@]}"; do
    word=${(Q)word}
    [[ -n ${word} ]] || continue
    if [[ ${word} =~ ^[A-Za-z_][A-Za-z0-9_]*= ]]; then
      continue
    fi
    if [[ ${word} == '!' || ${word} == 'time' ]]; then
      continue
    fi
    REPLY=${word:t}
    return 0
  done
}

# Emit OSC 0 with the clean folder title: "~" for $HOME, "/" for root, else
# the basename of $PWD.
__cacharrito_emit_dir_title() {
  local dir=${PWD-}
  if [[ -n ${HOME-} && ${dir} == "${HOME%/}" ]]; then
    dir='~'
  elif [[ ${dir} == / || -z ${dir} ]]; then
    dir='/'
  else
    dir=${dir##*/}
    [[ -n ${dir} ]] || dir='/'
  fi
  __cacharrito_clean_title "${dir}"
  printf '\033]0;%s\033\\' "${REPLY}"
}

# Emit OSC 0 with the clean name of a command about to run.
__cacharrito_emit_command_title() {
  __cacharrito_command_name "${1-}"
  [[ -n ${REPLY} ]] || return 0
  __cacharrito_clean_title "${REPLY}"
  printf '\033]0;%s\033\\' "${REPLY}"
}

__cacharrito_precmd() {
  local status=$?
  __cacharrito_osc7
  printf '\033]133;D;%s\033\\' "${status}"
  printf '\033]133;A\033\\'
  __cacharrito_emit_dir_title
  return "${status}"
}

__cacharrito_preexec() {
  local command=${1-}
  printf '\033]133;C\033\\'
  __cacharrito_emit_command_title "${command}"
}

autoload -Uz add-zsh-hook
add-zsh-hook precmd __cacharrito_precmd
add-zsh-hook preexec __cacharrito_preexec
