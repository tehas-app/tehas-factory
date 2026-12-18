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
t_eq "$(find "$dir" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')" "token user "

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
  t_eq "$(cat "$T/err")" "tehas-git-credential: the origin it was given is not the shape https with one host of a name, the port kept whole, no userinfo and no path"
done

t_case "a userinfo origin is refused with the shape, and its secret seeks every output in vain"
cred_reset
cred_get 'https://user:sekret@github.com' protocol=https host=github.com
t_eq "$t_rc" 64
t_eq "$(cat "$T/out")" ""
t_eq "$(cat "$T/err")" "tehas-git-credential: the origin it was given is not the shape https with one host of a name, the port kept whole, no userinfo and no path"
if grep -q 'sekret' "$T/out" "$T/err"; then t_bad 'a line of the helper holds the userinfo secret'; fi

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


t_case "the five real lines of a fetch ask still answer the name and the token"
cred_reset
cred_get "$origin" 'capability[]=authtype' 'capability[]=state' protocol=https host=github.com 'wwwauth[]=Basic realm="GitHub"'
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" "$(printf 'username=tehas-bot\npassword=bot-token')"
t_eq "$(cat "$T/err")" ""

t_case "a second host line with another value answers nothing"
cred_reset
cred_get "$origin" protocol=https host=github.com host=notgithub.com
t_eq "$t_rc" 0
t_eq "$(cat "$T/out")" ""

# The one server of the two laws below: it asks the first request with a 401
# and a wwwauth line, and for any request that brings an Authorization it
# writes the decoded name and token as one line into the file it is given,
# over https when a key and a certificate are named, over http when not.
cat >"$T/server.py" <<'PY'
import sys, base64
from http.server import BaseHTTPRequestHandler, HTTPServer
auth = sys.argv[1]
open(auth, 'w').close()
class H(BaseHTTPRequestHandler):
    def do_GET(self):
        a = self.headers.get('Authorization')
        if not a:
            self.send_response(401); self.send_header('WWW-Authenticate', 'Basic realm="GitHub"')
        else:
            open(auth, 'a').write(base64.b64decode(a.split()[1]).decode() + '\n')
            self.send_response(404)
        self.end_headers()
    log_message = lambda *a: None
s = HTTPServer(('127.0.0.1', 0), H)
if sys.argv[2:]:
    import ssl
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); c.load_cert_chain(sys.argv[2], sys.argv[3])
    s.socket = c.wrap_socket(s.socket, server_side=True)
print(s.server_address[1], flush=True)
s.serve_forever()
PY

# start it and wait until it listens: its pid lands in srv, its port in the
# port file, which the caller reads
srv_open() { # <authfile> [certificate key]
  : >"$T/port"
  python3 -I "$T/server.py" "$@" >"$T/port" 2>/dev/null &
  srv=$!
  for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do
    [ -s "$T/port" ] && break
    sleep 0.2
  done
}

t_case "real git over https reaches the server with the name and the token"
cred_reset
openssl req -x509 -newkey rsa:2048 -keyout "$T/k" -out "$T/c" -days 1 -nodes -subj /CN=127.0.0.1 >/dev/null 2>&1 || t_bad 'no self-made certificate'
srv_open "$T/auth" "$T/c" "$T/k"
port=$(cat "$T/port")
[ -n "$port" ] || t_bad 'the https server never opened a port'
TEHAS_CREDENTIAL_DIR="$dir" GIT_TERMINAL_PROMPT=0 GIT_SSL_NO_VERIFY=1 git -c "credential.helper=!$cred https://127.0.0.1:$port" ls-remote "https://127.0.0.1:$port/" >/dev/null 2>&1
kill "$srv" 2>/dev/null; wait "$srv" 2>/dev/null
if ! grep -q '^tehas-bot:bot-token$' "$T/auth" 2>/dev/null; then t_bad 'the second request of git carried no name and token'; fi
if grep -q 'bot-token' "$T/out" "$T/err" 2>/dev/null; then t_bad 'a printed line of the run holds the token'; fi

t_case "real git over http gets nothing from the helper"
cred_reset
srv_open "$T/auth2"
port=$(cat "$T/port")
[ -n "$port" ] || t_bad 'the http server never opened a port'
TEHAS_CREDENTIAL_DIR="$dir" GIT_TERMINAL_PROMPT=0 git -c "credential.helper=!$cred https://127.0.0.1:$port" ls-remote "http://127.0.0.1:$port/" >/dev/null 2>&1
kill "$srv" 2>/dev/null; wait "$srv" 2>/dev/null
if [ -s "$T/auth2" ]; then t_bad 'git sent a credential over http'; fi

t_done
