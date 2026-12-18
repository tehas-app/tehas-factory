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
# The model endpoints' tokens (TEHAS_MODEL_KEY_*, named by models.json). The
# file is chmod 600 and stays outside the tehas tree.
# shellcheck source=/dev/null
if [ -r "$HOME/.config/tehas/env" ]; then set -a; . "$HOME/.config/tehas/env"; set +a; fi
# The adapter host's socket directory, which bootstrap.sh plugins writes for
# the login user beside the credential file, and exports from there: the
# person's commands reach the mint port the way the instance's units do.
# A link, a pipe or a directory at the name is not sourced: the first would
# be read from wherever it points, and the others would block the login
# shell. Only the regular file bootstrap.sh wrote is read.
sock_env="$HOME/.config/tehas/adapter-sock.env"
# shellcheck source=/dev/null
if [ ! -L "$sock_env" ] && [ -f "$sock_env" ] && [ -r "$sock_env" ]; then set -a; . "$sock_env"; set +a; fi
# Instance settings: the served repository, who may label, limits, the model
# for every pi-rukas role, the sandbox image. A broken instance.env prints one
# line here and leaves the shell usable; the commands refuse to run until it
# is fixed.
if [ -r "$TEHAS_HOME/lib/config.sh" ]; then
  # shellcheck source=lib/config.sh
  . "$TEHAS_HOME/lib/config.sh"
  tehas_load || true
fi
# The GitHub App: gh and git act as the app, and a user token left in the
# environment is dropped so nothing acts with it.
if [ -r "$TEHAS_HOME/lib/adapter-app.sh" ]; then
  # shellcheck source=lib/adapter-app.sh
  . "$TEHAS_HOME/lib/adapter-app.sh"
  tehas_github_app_env
elif [ -r "$TEHAS_HOME/lib/github-app.sh" ]; then
  # The upgrade window: a home laid down by v2.1 or an earlier alpha holds the
  # library under its old name while the scripts here are new. The old file is
  # read with a notice, as the other old words are, until 2.3 takes it away.
  echo "tehas: lib/github-app.sh: 2.2 renamed it lib/adapter-app.sh, and the old name is read with a notice until 2.3" >&2
  # shellcheck source=/dev/null
  . "$TEHAS_HOME/lib/github-app.sh"
  tehas_github_app_env
fi
# A read-only instance (TEHAS_READ_ONLY=1) sends every gh through the shim: the
# console behind it refuses each write (#608).
if [ "${TEHAS_READ_ONLY:-0}" = 1 ]; then
  case ":$PATH:" in *":$TEHAS_HOME/shim:"*) ;; *) export PATH="$TEHAS_HOME/shim:$PATH" ;; esac
fi
