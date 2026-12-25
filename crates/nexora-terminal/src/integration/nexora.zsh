# Shell integration of NEXORA for zsh, to read at the end of ~/.zshrc:
#   source /path/to/nexora.zsh
if [[ -o interactive && -z "$__nx_on" ]]; then
  __nx_on=1
  __nx_ran=
  __nx_ps1=
  autoload -Uz add-zsh-hook

  __nx_preexec() {
    __nx_ran=1
    printf '\033]133;C\007'
  }

  __nx_precmd() {
    local code=$?
    if [[ -n "$__nx_ran" ]]; then
      printf '\033]133;D;%s\007' "$code"
    fi
    __nx_ran=
    printf '\033]633;P;Cwd=%s\007' "$PWD"
    if [[ "$PS1" != "$__nx_ps1" ]]; then
      __nx_ps1=$'%{\033]133;A\007%}'"$PS1"$'%{\033]133;B\007%}'
      PS1=$__nx_ps1
    fi
    return $code
  }

  add-zsh-hook preexec __nx_preexec
  add-zsh-hook precmd __nx_precmd
fi
