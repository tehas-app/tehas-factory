#!/usr/bin/env bash
# Tests for host/sandbox/tehas-git-credential: git's credential helper for
# the one origin of the vetted entry. TEHAS_CREDENTIAL_DIR points at a
# scratch holding the two files of the adapter directory, token and user.
# The laws here are the helper's own: the one origin it answers, the shape
# it refuses, the do-nothing verbs, the silence when the files are missing
# or empty, and that no token of the directory's travels in an argument
# list, an error line or its answer to a host it does not know. The mount
# of the folder and the git configuration that names this helper are Rust
# laws (console/core/src/sandbox.rs).
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

cred="$T_ROOT/host/sandbox/tehas-git-credential"
dir=$T/adapter
origin=https://github.com

cred_reset() {
  rm -rf "$dir" "$T/out" "$T/err" "$T/ask"
  mkdir -p "$dir"
  printf 'bot-token' >"$dir/token"
  printf 'tehas-bot' >"$dir/user"
}

# git's ask, the way git writes it: key=value lines, no trailing newline.
cred_ask() { # <lines...>
  : >"$T/ask"
  local line
  for line in "$@"; do
    printf '%s\n' "$line" >>"$T/ask"
  done
}

# the helper at the origin, asked with the lines given: out and err to files
cred_get() { # <origin> <lines...>
  local o=$1
  shift
  cred_ask "$@"
  T_ENV=(TEHAS_CREDENTIAL_DIR="$dir")
  t_run "'$cred' '$o' get <'$T/ask' >'$T/out' 2>'$T/err'"
  T_ENV=()
}

t_case "get at the exact origin answers the name and the token"
cred_reset
cred_get "$origin" protocol=https host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" "$(printf 'username=tehas-bot\npassword=bot-token')"
t_eq "$(cat "$T/err")" ""

t_case "another host answers nothing, and its answer holds no token"
cred_reset
cred_get "$origin" protocol=https host=notgithub.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
t_eq "$(cat "$T/err")" ""
if grep -q 'bot-token' "$T/out" "$T/err"; then t_bad 'a line of the helper holds the token'; fi

t_case "a protocol other than https answers nothing"
cred_reset
cred_get "$origin" protocol=http host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""

t_case "the port is part of the host, both ways"
cred_reset
cred_get https://github.example:8443 protocol=https host=github.example
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
cred_get https://github.example:8443 protocol=https host=github.example:8443
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" "$(printf 'username=tehas-bot\npassword=bot-token')"

t_case "a path asked for answers nothing"
cred_reset
cred_get "$origin" protocol=https host=github.com path=repos/x/y
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""

t_case "store and erase do nothing and answer nothing"
cred_reset
cred_get "$origin" protocol=https host=github.com
: >"$T/ask"
T_ENV=(TEHAS_CREDENTIAL_DIR="$dir")
t_run "'$cred' '$origin' store <'$T/ask' >'$T/out' 2>'$T/err'"
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
t_run "'$cred' '$origin' erase <'$T/ask' >'$T/out' 2>'$T/err'"
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
t_eq "$(ls -A "$dir" | tr '\n' ' ')" "token user "

t_case "a missing token answers nothing; an empty one too"
cred_reset
rm "$dir/token"
cred_get "$origin" protocol=https host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
: >"$dir/token"
cred_get "$origin" protocol=https host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""

t_case "a missing name answers nothing"
cred_reset
rm "$dir/user"
cred_get "$origin" protocol=https host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""

t_case "a line git sends that the helper cannot read is said, and nothing answered"
cred_reset
cred_get "$origin" protocol=https 'host github.com'
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
t_eq "$(cat "$T/err")" "tehas-git-credential: git asked with a line this helper cannot read"

t_case "an origin that is no https host is refused with the line it cannot read"
cred_reset
for bad in 'http://github.com' 'ssh://github.com' 'https://' 'https://bot@github.com' 'github.com'; do
  cred_get "$bad" protocol=https host=github.com
  t_eq "$t_rc" 64 "$bad"
  t_eq "$(cat "$T/out")" ""
  t_eq "$(cat "$T/err")" "tehas-git-credential: the origin it was given is no https host of a name: $bad"
done

t_case "a git_root with a path answers nothing"
cred_reset
cred_get 'https://github.com/tehas' protocol=https host=github.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""
t_eq "$(cat "$T/err")" ""

t_case "a usage error names the shape it holds"
cred_reset
T_ENV=(TEHAS_CREDENTIAL_DIR="$dir")
t_run "'$cred' '$origin' >'$T/out' 2>'$T/err'"
t_eq "$t_rc" 64
t_run "'$cred' '$origin' fetch <'/dev/null' >'$T/out' 2>'$T/err'"
t_eq "$t_rc" 64
t_run "'$cred' >'/dev/null' >'$T/out' 2>'$T/err'"
t_eq "$t_rc" 64
T_ENV=()

t_done
