# shellcheck shell=bash
# Tehas environment. Sourced from ~/.bashrc and by the systemd units.
#
# This file is the same on every host. What differs between instances is in
# <instance dir>/instance.env, loaded at the end through lib/config.sh.
export TEHAS_HOME="${TEHAS_HOME:-$HOME/tehas}"
export TMPDIR="$TEHAS_HOME/tmp"
# The tool homes and their bin directories come from lib/paths.sh, the same
# list install.sh and bootstrap.sh use, installed beside this file. A home that
# has this one without that one is an install that did not finish: --check says
# so, and the rest of this file still leaves a usable shell.
if [ -r "$TEHAS_HOME/lib/paths.sh" ]; then
  # shellcheck source=lib/paths.sh
  . "$TEHAS_HOME/lib/paths.sh"
  tehas_tool_paths
fi
# What the shell says while it reads one of the two files below is kept in a
# file with no name, and the numbers of the lines are said in its place. Where no
# such file can be made, the shell's words are dropped and nothing is said. What
# the file prints itself is not shown. The console does the same for instance.env
# (console/ops/src/settings.rs). A file that ends the shell is in most cases named
# by an exit trap, set only while the file is read and only in a shell that has
# none.
_tehas_catch() {
  local dir kept
  _tehas_file=$1
  [ -n "$(trap -p EXIT)" ] || trap 'echo "tehas: $_tehas_file ended the shell; the text is not shown here" >&2' EXIT
  _tehas_fd='' _tehas_words=/dev/null
  for dir in "${XDG_RUNTIME_DIR:-/dev/shm}" /dev/shm /tmp; do
    kept=$(command mktemp "$dir/tehas-env.XXXXXX" 2>/dev/null) || continue
    exec {_tehas_fd}<>"$kept"
    command rm -f "$kept"
    if [ -e "$kept" ]; then
      exec {_tehas_fd}>&-
      _tehas_fd=''
      return 0
    fi
    [ ! -w "/dev/fd/$_tehas_fd" ] || _tehas_words=/dev/fd/$_tehas_fd
    return 0
  done
}
_tehas_tell() {
  local - line at=''
  set +x
  case $(trap -p EXIT) in *'_tehas_file ended the shell'*) trap - EXIT ;; esac
  if [ -s "$_tehas_words" ]; then
    # "<file>: line 2: ...", the word for "line" in the person's language. A
    # shell at a terminal gives a number only for a line it cannot parse.
    while IFS= read -r line; do
      case $line in *"$1: "*) line=${line#*"$1: "} ;; *) continue ;; esac
      line=${line#*' '}
      line=${line%%[!0-9]*}
      [ -n "$line" ] || continue
      case "$at," in *", $line,"*) ;; *) at="$at, $line" ;; esac
    done <"$_tehas_words"
    at=${at#', '}
    case $at in
      '') at='about a line that is not NAME=value' ;;
      *,*) at="at lines $at" ;;
      *) at="at line $at" ;;
    esac
    echo "tehas: $1: the shell complained $at; the text is not shown here" >&2
  fi
  [ -z "$_tehas_fd" ] || exec {_tehas_fd}>&-
}
# The model endpoints' tokens (TEHAS_MODEL_KEY_*, named by models.json). The
# file is chmod 600 and stays outside the tehas tree.
# shellcheck source=/dev/null
if [ -r "$HOME/.config/tehas/env" ]; then
  _tehas_catch "$HOME/.config/tehas/env"
  set -a
  . "$HOME/.config/tehas/env" >/dev/null 2>>"$_tehas_words"
  set +a
  _tehas_tell "$HOME/.config/tehas/env"
fi
# The adapter host's socket directory, which bootstrap.sh plugins writes for
# the login user beside the credential file, and exports from there: the
# person's commands reach the mint port the way the instance's units do.
# A link, a pipe or a directory at the name is not sourced: the first would
# be read from wherever it points, and the others would block the login
# shell. Only the regular file bootstrap.sh wrote is read.
sock_env="$HOME/.config/tehas/adapter-sock.env"
# shellcheck source=/dev/null
if [ ! -L "$sock_env" ] && [ -f "$sock_env" ] && [ -r "$sock_env" ]; then
  _tehas_catch "$sock_env"
  set -a
  . "$sock_env" >/dev/null 2>>"$_tehas_words"
  set +a
  _tehas_tell "$sock_env"
fi
unset -f _tehas_catch _tehas_tell
unset _tehas_fd _tehas_file _tehas_words
# Instance settings: the served repository, who may label, limits, the model
# for every pi-rukas role, the sandbox image. A broken instance.env prints one
# line here and leaves the shell usable; the commands refuse to run until it
# is fixed.
if [ -r "$TEHAS_HOME/lib/config.sh" ]; then
  # shellcheck source=lib/config.sh
  . "$TEHAS_HOME/lib/config.sh"
  tehas_load || true
fi
# The GitHub App: git acts as the app, and a user token left in the
# environment is dropped so nothing acts with it. tehas installs no gh. The gh
# an older bootstrap.sh put in bin stays, first on PATH by tehas_tool_paths
# above, for a version before 2.2; nothing of 2.2 calls it.
if [ -r "$TEHAS_HOME/lib/adapter-app.sh" ]; then
  # shellcheck source=lib/adapter-app.sh
  . "$TEHAS_HOME/lib/adapter-app.sh"
  tehas_github_app_env
elif [ -r "$TEHAS_HOME/lib/github-app.sh" ]; then
  # The upgrade window: a home laid down by v2.1 or an earlier alpha holds the
  # library under its old name while the scripts here are new. The old file is
  # still read, with a notice, as the other old words are.
  echo "tehas: file \`lib/github-app.sh\` is deprecated since 2.2: use \`lib/adapter-app.sh\`. The old name is still read; a later release ends that and says so one release ahead." >&2
  # shellcheck source=/dev/null
  . "$TEHAS_HOME/lib/github-app.sh"
  tehas_github_app_env
fi
