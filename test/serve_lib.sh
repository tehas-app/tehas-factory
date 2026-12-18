# shellcheck shell=bash
# What the tests that answer from the fake provider share: the build of
# serve-fake, the served run and its end, and the counts of what the fake
# was asked and told to write. Source this from a *_test.sh file, after
# test/lib.sh. The case names its own world files and puts the adapter
# program of a release install in the home, the road the served site
# answers on.

# The fake provider: serve-fake binds the caller sockets of one directory
# and answers the ports from the fakes of tehas-ports
# (console/adapter-api/src/bin/serve_fake.rs). A file run alone builds it
# here, once, as lib.sh does the console, and runs a copy: another cargo
# of the workspace replaces the target's.
if [ -z "${T_SERVE_BIN:-}" ] && [ -z "${T_STORE_WHY:-}" ] && command -v cargo >/dev/null 2>&1 &&
  cargo build --locked --offline --quiet --manifest-path "$T_ROOT/console/Cargo.toml" \
    --target-dir "$T_TARGET" -p tehas-adapter-api --bin serve_fake >"$T/serve-build.log" 2>&1 &&
  cp "$T_TARGET/debug/serve_fake" "$T/serve-fake-bin"; then
  export T_SERVE_BIN=$T/serve-fake-bin
fi

# The directory the sockets of the case stand in: exported, as the sourcing
# tests read it to place the run's sockets and to read the served account.
export SERVE_DIR=$T/site

# t_serve <world.json>: answer the ports from the world until the case
# ends it. The run is given the directory by TEHAS_ADAPTER_SOCK_DIR and
# the adapter program of a release install stands in its home, so the run
# takes the operator's road. With no answering stub and the stub variable
# empty, a stray gh reaches the deny shim of lib.sh and fails the case:
# that is the law that the read runs no gh.
t_serve() {
  [ -n "${T_SERVE_BIN:-}" ] || t_bad "serve-fake did not build offline: $(tail -n 1 "$T/serve-build.log" 2>/dev/null)"
  exec 9>&-
  rm -rf "$SERVE_DIR" "$T/serve-in"
  mkdir -p "$SERVE_DIR" && chmod 700 "$SERVE_DIR"
  mkfifo -m 600 "$T/serve-in"
  "$T_SERVE_BIN" "$1" "$SERVE_DIR" <"$T/serve-in" >"$T/serve.log" 2>&1 &
  t_serve_pid=$!
  exec 9<>"$T/serve-in"
  local waited=0
  while [ ! -e "$SERVE_DIR/ready" ]; do
    kill -0 "$t_serve_pid" 2>/dev/null || { t_bad "serve-fake stopped before binding: $(cat "$T/serve.log")"; return; }
    waited=$((waited + 1))
    [ "$waited" -lt 200 ] || { t_bad "serve-fake did not bind in time: $(cat "$T/serve.log")"; return; }
    sleep 0.05
  done
}

# End the served run: the fake writes what it was asked and what it was
# told to write into its directory and stops. The asked and wrote helpers
# read those files afterwards.
t_serve_end() {
  exec 9>&-
  wait "$t_serve_pid" || t_bad "serve-fake exited $?: $(cat "$T/serve.log")"
  [ -e "$SERVE_DIR/asked.json" ] || t_bad "serve-fake wrote no asked.json: $(cat "$T/serve.log")"
  [ -e "$SERVE_DIR/writes.json" ] || t_bad "serve-fake wrote no writes.json"
}
# The served account of the case: what the served site was asked, and what
# any child host of the run was asked beside it (the carried files of
# install_first_test.sh's planter). One object per line, both accounts.
asked_lines() {
  { [ -e "$SERVE_DIR/asked.json" ] && jq -c '.[]' "$SERVE_DIR/asked.json"
    [ -e "$T/asked-child.json" ] && jq -c '.[]' "$T/asked-child.json"; } 2>/dev/null
}
asked_count() { asked_lines | jq -rc --arg op "$1" 'select(.op == $op)' | grep -c .; }
asked_total() { asked_lines | grep -c .; }
writes_total() {
  { [ -e "$SERVE_DIR/writes.json" ] && jq -c '.[]' "$SERVE_DIR/writes.json"
    [ -e "$T/writes-child.json" ] && jq -c '.[]' "$T/writes-child.json"; } 2>/dev/null | grep -c .
}
