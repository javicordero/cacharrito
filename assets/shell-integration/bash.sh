# Cacharrito shell integration for bash.
#
# Emits OSC 7 (current working directory) and OSC 133 (prompt marks) so
# Cacharrito can inherit the cwd for new tabs and annotate commands. It only
# defines functions and appends to PROMPT_COMMAND/PS0 in the running shell;
# it never edits your rc files.
#
# Enable it from ~/.bashrc (one line, optional):
#   [ -f ~/.local/share/cacharrito/shell-integration/bash.sh ] && . ~/.local/share/cacharrito/shell-integration/bash.sh
# Disable it by removing that line (or the package that installed it).

if [[ -n ${__CACHARRITO_BASH_INTEGRATION-} ]]; then
  # shellcheck disable=SC2317 # exit is only reached when run, not sourced
  return 0 2>/dev/null || exit 0
fi
__CACHARRITO_BASH_INTEGRATION=1

# Percent-encode $PWD and emit OSC 7: ESC ] 7 ; file://HOST/PATH ST
__cacharrito_osc7() {
  local st=$'\033\\' host path char hex encoded=''
  host=${HOSTNAME:-$(uname -n 2>/dev/null)}
  host=${host%%.*}
  path=${PWD-}
  local LC_ALL=C
  for ((i = 0; i < ${#path}; i++)); do
    char=${path:i:1}
    case ${char} in
      [a-zA-Z0-9/._~-]) encoded+=${char} ;;
      *) printf -v hex '%%%02X' "'${char}"; encoded+=${hex} ;;
    esac
  done
  printf '\033]7;file://%s%s%s' "${host}" "${encoded}" "${st}"
}

__cacharrito_precmd() {
  local status=$? st=$'\033\\'
  __cacharrito_osc7
  printf '\033]133;D;%s%s' "${status}" "${st}"
  printf '\033]133;A%s' "${st}"
}

# Keep any existing PROMPT_COMMAND (string or array) and run first so $? is
# still the exit status of the last command.
# shellcheck disable=SC2178,SC2128 # PROMPT_COMMAND is a string or an array
if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a"* ]]; then
  PROMPT_COMMAND=(__cacharrito_precmd "${PROMPT_COMMAND[@]}")
elif [[ ${PROMPT_COMMAND-} != *__cacharrito_precmd* ]]; then
  PROMPT_COMMAND="__cacharrito_precmd${PROMPT_COMMAND:+; ${PROMPT_COMMAND}}"
fi

# OSC 133 ; C marks the start of command output. PS0 is printed after a
# command line is read and before it runs.
if [[ ${PS0-} != *133\;C* ]]; then
  PS0='\[\e]133;C\e\\\]'"${PS0-}"
fi
