# Cacharrito shell integration for bash.
#
# Emits OSC 7 (current working directory), OSC 0 (clean tab title) and OSC 133
# (prompt marks) so Cacharrito can inherit the cwd for new tabs, label tabs with
# the current directory or running command, and annotate commands. It only
# defines functions and updates PROMPT_COMMAND/PS0/DEBUG in the running shell;
# it never edits your rc files.
#
# Enable it from ~/.bashrc (one line, optional):
#   [ -f ~/.local/share/cacharrito/shell-integration/bash.sh ] && . ~/.local/share/cacharrito/shell-integration/bash.sh
# Disable it by removing that line (or the package that installed it).
#
# Title policy (shared with zsh.sh and fish.fish):
#   - At the prompt: the current folder name, or "~" in $HOME and "/" at root.
#   - While a command runs: the basename of its first command word.
#   - On the next prompt: the folder name again, replacing titles that programs
#     (vim, ssh, ...) set while they ran.
#   - Control characters are stripped so directory or command names cannot
#     break the OSC sequence.

if [[ -n ${__CACHARRITO_BASH_INTEGRATION-} ]]; then
  # shellcheck disable=SC2317 # exit is only reached when run, not sourced
  return 0 2>/dev/null || exit 0
fi
__CACHARRITO_BASH_INTEGRATION=1
__cacharrito_at_prompt=0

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

# Strip ASCII control characters (C0 and DEL) from a title in REPLY.
__cacharrito_clean_title() {
  local value=${1-} out='' ch
  local LC_ALL=C i
  for ((i = 0; i < ${#value}; i++)); do
    ch=${value:i:1}
    if [[ ${ch} == [[:cntrl:]] ]]; then
      continue
    fi
    out+=${ch}
  done
  REPLY=${out}
}

# Basename of the first command word (skipping leading VAR=value assignments)
# in REPLY; quotes and backslash escapes are honoured without evaluating.
__cacharrito_command_name() {
  local cmd=${1-} token quote ch
  local LC_ALL=C i=0 len=${#cmd} name=''
  while ((i < len)); do
    while ((i < len)); do
      ch=${cmd:i:1}
      case ${ch} in
        ' ' | $'\t' | $'\n' | $'\r' | ';' | '|' | '&' | '(' | ')') ((i++)) ;;
        *) break ;;
      esac
    done
    ((i < len)) || break
    token=''
    quote=''
    while ((i < len)); do
      ch=${cmd:i:1}
      if [[ -n ${quote} ]]; then
        if [[ ${ch} == "${quote}" ]]; then
          quote=''
        elif [[ ${quote} == '"' && ${ch} == '\' ]]; then
          ((i++))
          ((i < len)) && token+=${cmd:i:1}
        else
          token+=${ch}
        fi
      else
        case ${ch} in
          ' ' | $'\t' | $'\n' | $'\r' | ';' | '|' | '&' | '<' | '>' | '(' | ')')
            if [[ -z ${token} ]]; then
              ((i++))
            fi
            break
            ;;
          "'" | '"') quote=${ch} ;;
          '\')
            ((i++))
            ((i < len)) && token+=${cmd:i:1}
            ;;
          *) token+=${ch} ;;
        esac
      fi
      ((i++))
    done
    [[ -z ${token} ]] && continue
    if [[ ${token} =~ ^[A-Za-z_][A-Za-z0-9_]*= ]]; then
      continue
    fi
    if [[ ${token} == '!' || ${token} == 'time' ]]; then
      continue
    fi
    name=${token##*/}
    break
  done
  REPLY=${name}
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
  __cacharrito_at_prompt=0
  __cacharrito_osc7
  printf '\033]133;D;%s\033\\' "${status}"
  printf '\033]133;A\033\\'
  return "${status}"
}

# Runs last in PROMPT_COMMAND so its folder title wins over other prompt-title
# writers (for example /etc/bash.bashrc's user@host title).
__cacharrito_prompt_title() {
  local status=$?
  __cacharrito_at_prompt=1
  __cacharrito_emit_dir_title
  return "${status}"
}

__cacharrito_preexec() {
  local command=${BASH_COMMAND-}
  if [[ ${__cacharrito_at_prompt-0} == 1 && ${command} != __cacharrito_precmd ]]; then
    __cacharrito_at_prompt=0
    __cacharrito_emit_command_title "${command}"
  fi
}

__cacharrito_debug_trap() {
  local status=$?
  __cacharrito_preexec
  if [[ -n ${__CACHARRITO_BASH_OLD_DEBUG-} ]]; then
    eval "${__CACHARRITO_BASH_OLD_DEBUG}"
  fi
  return "${status}"
}

# Keep any existing PROMPT_COMMAND (string or array), run __cacharrito_precmd
# first so $? is still the last command's status, and the title hook last.
# shellcheck disable=SC2178,SC2128 # PROMPT_COMMAND is a string or an array
if [[ $(declare -p PROMPT_COMMAND 2>/dev/null) == "declare -a"* ]]; then
  PROMPT_COMMAND=(__cacharrito_precmd "${PROMPT_COMMAND[@]}" __cacharrito_prompt_title)
elif [[ ${PROMPT_COMMAND-} != *__cacharrito_precmd* ]]; then
  PROMPT_COMMAND="__cacharrito_precmd${PROMPT_COMMAND:+; ${PROMPT_COMMAND}}; __cacharrito_prompt_title"
fi

# OSC 133 ; C marks the start of command output. PS0 is printed after a
# command line is read and before it runs.
if [[ ${PS0-} != *133\;C* ]]; then
  PS0='\[\e]133;C\e\\\]'"${PS0-}"
fi

# Preserve a DEBUG trap that was already installed before ours, then install
# ours so the command title follows the command about to run.
__CACHARRITO_BASH_OLD_DEBUG=''
__cacharrito_debug_decl=$(trap -p DEBUG 2>/dev/null)
if [[ -n ${__cacharrito_debug_decl} && ${__cacharrito_debug_decl} =~ ^trap\ --\ (.*)\ DEBUG$ ]]; then
  eval "__CACHARRITO_BASH_OLD_DEBUG=${BASH_REMATCH[1]}"
fi
unset __cacharrito_debug_decl
trap '__cacharrito_debug_trap' DEBUG
