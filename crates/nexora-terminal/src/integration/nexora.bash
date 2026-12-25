# Shell integration of NEXORA for bash. Read in place of ~/.bashrc by the
# terminals of NEXORA; or by hand: source nexora.bash
if [ -n "$NEXORA_SHELL_LOGIN" ]; then
  unset NEXORA_SHELL_LOGIN
  [ -r /etc/profile ] && . /etc/profile
  for __nx_file in ~/.bash_profile ~/.bash_login ~/.profile; do
    if [ -r "$__nx_file" ]; then
      . "$__nx_file"
      break
    fi
  done
  unset __nx_file
fi

if [ -z "$__nx_on" ]; then
  __nx_on=1
  __nx_ran=
  __nx_first=1
  __nx_folder=
  __nx_ps1=

  __nx_before() {
    local code=$?
    if [ -n "$__nx_ran" ]; then
      printf '\033]133;D;%s\007' "$code"
    elif [ -z "$__nx_first" ]; then
      printf '\033]133;D\007'
    fi
    __nx_ran=
    __nx_first=
    return "$code"
  }

  __nx_after() {
    local code=$?
    if [ "$PWD" != "$__nx_folder" ]; then
      __nx_folder=$PWD
      # The Windows path in Git Bash.
      __nx_shown=$(pwd -W 2>/dev/null || pwd)
    fi
    printf '\033]633;P;Cwd=%s\007' "$__nx_shown"
    if [ "$PS1" != "$__nx_ps1" ]; then
      __nx_ps1='\[\033]133;A\007\]'"$PS1"'\[\033]133;B\007\]'
      PS1=$__nx_ps1
    fi
    return "$code"
  }

  PROMPT_COMMAND="__nx_before;${PROMPT_COMMAND:+${PROMPT_COMMAND%;};}__nx_after"
  # Shown once the line is read, before the command runs (bash 4.4).
  PS0='${__nx_on:$((__nx_ran=1)):0}\033]133;C\007'"$PS0"
fi
