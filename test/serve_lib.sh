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
# A socket's path holds 107 bytes and the scratch of a run may take more than
# half of them, so the directory stands under /tmp by itself, not in TMPDIR.
# Every socket of a case goes below it, those of a planted child as well, and
# mktemp gives each test file its own (tehas-app/tehas-factory#5580).
T_SOCK=$(mktemp -d /tmp/ts-XXXXXX) || exit 1
trap 'rm -rf "$T" "$T_SOCK"' EXIT
export SERVE_DIR=$T_SOCK/site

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
  while [ ! -s "$SERVE_DIR/ready" ]; do
    kill -0 "$t_serve_pid" 2>/dev/null || { t_bad "serve-fake stopped before binding: $(cat "$T/serve.log")"; return; }
    [ $((waited += 1)) -lt 200 ] || { t_bad "serve-fake did not bind in time: $(cat "$T/serve.log")"; return; }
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

# plant_adapter <world.json>: the operator's road for the install run.
# Every release install puts tehas-adapter in the home's libexec; the
# reads then settle on the served site, and with the stub variable empty
# a stray gh meets the deny shim.
plant_adapter() {
  plant_home_child "$1"
  T_ENV+=(TEHAS_TEST_GH_STUB= TEHAS_ADAPTER_SOCK_DIR="$SERVE_DIR")
}

# plant_home_child <world.json>: the home's adapter program and nothing else.
# The record of ids starts it as a child host
# (console/adapter-api/src/child.rs), so the planter is a real child: on
# --child it stands a serve-fake of the case's world over the project's
# folder, says ready with that directory, holds the caller's pipe until
# the caller ends it, and carries the served account out to the case's
# files first, because the child's directory goes with it.
plant_home_child() {
  local world=$1
  # The install library, sourced before this file, names the home of the case.
  th=${th:?the home of the case, from install_lib.sh}
  mkdir -p "$th/libexec"
  # The one file the planter stands where a release install puts the
  # adapter host; the fixture case expects it by this name and by no other.
  export planted_adapter_file=./tehas/libexec/tehas-adapter
  rm -f "$T/asked-child.json" "$T/writes-child.json"
  cat >"$th/libexec/tehas-adapter" <<EOF || { t_bad "plant_home_child: the stand-in for the adapter was not written whole: $(df -h "$th" | tail -n 1)"; exit 1; }
#!/bin/sh
PATH=/usr/bin:/bin
[ "\$1" = --child ] || { echo "plant: not the child start" >&2; exit 64; }
sock=
forw=
prev=
for a in "\$@"; do
  [ "\$prev" = --socket ] && sock=\$a
  [ "\$prev" = --for ] && forw=\$a
  prev=\$a
done
owner=\${forw%%/*}
name=\${forw#*/}
if [ -z "\$sock" ] || [ -z "\$owner" ] || [ -z "\$name" ] || [ "\$owner" = "\$forw" ]; then
  echo "plant: --child asks no socket or --for names no owner/name (\$forw)" >&2
  exit 64
fi
d=\$(mktemp -d "$T_SOCK/child-XXXXXX")
s="\$d/\$owner/\$name"  # the caller reads the child's sockets under the project's two steps
mkdir -p "\$s"
# The child host binds only where no group or other may write, as its own
# directory stands 0700: the planter holds the folders it makes to the same.
chmod 700 "\$d/\$owner" "\$s"
mkfifo "\$d/in"
$T_SERVE_BIN "$world" "\$s" <"\$d/in" 2>>"$T/serve-child.log" &
sf=\$!
exec 3<>"\$d/in"
for w in \$(seq 200); do [ -s "\$s/ready" ] && break; kill -0 "\$sf" 2>/dev/null || { echo "plant: the served fake died before binding" >&2; exit 78; }; sleep 0.05; done
[ -s "\$s/ready" ] || { echo "plant: the served fake wrote no ready line, its words were: \$(cat "$T/serve-child.log" 2>/dev/null)" >&2; exit 78; }
echo "ready \$d"  # the ready line names the child's directory, whose project folder holds the bound sockets and the evidence
cat >/dev/null
exec 3>&-
wait "\$sf"
for f in asked writes; do
  [ -e "\$s/\$f.json" ] || continue
  if [ -e "$T/\$f-child.json" ]; then
    $JQ -s 'add // []' "$T/\$f-child.json" "\$s/\$f.json" \\
      >"$T/\$f-child.json.new" && mv "$T/\$f-child.json.new" "$T/\$f-child.json"
  else
    cp "\$s/\$f.json" "$T/\$f-child.json"
  fi
done
EOF
  chmod +x "$th/libexec/tehas-adapter"
}
JQ=$(command -v jq)
