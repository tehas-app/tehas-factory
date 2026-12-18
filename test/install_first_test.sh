#!/usr/bin/env bash
# Tests for install.sh's first install: labels it could not make, the account
# ids it records, and the fixture every install of these files runs. The
# reads inside the install answer from the fake provider of tehas-ports,
# served over the real caller sockets by serve-fake, so the install settles
# them on the operator's site as it does on a host; the world each case
# seeds and what the fake was asked stand in the case.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/install_lib.sh
. "$(dirname "$0")/install_lib.sh" || exit 1
real_console

# The fake provider of this file: serve-fake binds the caller sockets of
# one directory and answers the ports from the fakes of tehas-ports
# (console/adapter-api/src/bin/serve_fake.rs). A file run alone builds it
# here, once, as lib.sh does the console, and runs a copy: another cargo
# of the workspace replaces the target's.
if [ -z "${T_SERVE_BIN:-}" ] && [ -z "${T_STORE_WHY:-}" ] && command -v cargo >/dev/null 2>&1 &&
  cargo build --locked --offline --quiet --manifest-path "$T_ROOT/console/Cargo.toml" \
    --target-dir "$T_TARGET" -p tehas-adapter-api --bin serve_fake >"$T/serve-build.log" 2>&1 &&
  cp "$T_TARGET/debug/serve_fake" "$T/serve-fake-bin"; then
  export T_SERVE_BIN=$T/serve-fake-bin
fi

# The directory the sockets of the case stand in.
SERVE_DIR=$T/site

# t_serve <world.json>: answer the ports from the world until the case
# ends it. The run is given the directory by TEHAS_ADAPTER_SOCK_DIR and
# the adapter program of a release install stands in its home (the planter
# puts it there), so the install takes the operator's road. With no
# answering stub and the stub variable empty, a stray gh reaches the deny
# shim of lib.sh and fails the case: that is the law that the install
# reads no gh.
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
asked_count() { jq -r --arg op "$1" '[.[] | select(.op == $op)] | length' "$SERVE_DIR/asked.json"; }
writes_total() { jq -r 'length' "$SERVE_DIR/writes.json"; }

# plant_adapter: the operator's road for the install run. Every release
# install puts tehas-adapter in the home's libexec; the reads then settle
# on the served site, and with the stub variable empty a stray gh meets
# the deny shim. The program of this planter is never exec'd by a read:
# only its standing marks the home as one with an adapter host.
plant_adapter() {
  mkdir -p "$th/libexec"
  printf '#!/bin/sh\nexit 78\n' >"$th/libexec/tehas-adapter"
  chmod +x "$th/libexec/tehas-adapter"
  T_ENV+=(TEHAS_TEST_GH_STUB= TEHAS_ADAPTER_SOCK_DIR="$SERVE_DIR")
}

# The control issue of the carry cases, paused: the pause mark as the port
# names it, the read of the carry judging it as on a host.
world_pause() { printf '{"tickets":{"1":{"title":"control","text":"","marks":[{"type":"Act","value":"Pause"}]}}}\n' >"$1"; }

t_case "labels that cannot be made leave only the labels owed: the core units are enabled"
fresh
instance
plant_adapter
printf '{"faults":[{"op":"ensure_mark","fault":"server"}]}\n' >"$T/world.json"
t_serve "$T/world.json"
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls systemctl)" "--user daemon-reload
--user enable --now tehas-dispatch.timer tehas-dispatch.path"
t_contains "$t_out" "the labels are not made (tehas labels failed)"
t_eq "$([ -e "$th/state/first-install" ] && echo owed)" ""
t_contains "$(cat "$th/state/update-pending")" "labels"
t_run "$install --check"
t_eq "$t_rc" 1
t_lacks "$t_out" "First install: NOT DONE"
t_contains "$t_out" "Follow-ups:   NOT DONE"
# On this installed home the copies of a rerun record nothing more, so only
# the failed first install itself can put the labels step back into a record.
: >"$th/state/first-install"
: >"$th/state/update-pending"
rm -f "$T"/calls/*
t_run "$install"
t_contains "$(cat "$th/state/update-pending")" "labels"
t_serve_end
# The labels read the board before and after the making they asked for;
# the site's failure wrote nothing through the port, and no gh ran.
t_eq "$(asked_count tickets:Marks)" 2
[ "$(asked_count tickets:EnsureMark)" -gt 0 ] || t_bad "the labels asked for no making: $(cat "$SERVE_DIR/asked.json")"
t_eq "$(writes_total)" 0
t_eq "$(t_calls gh)" ""

t_case "an id that is not the recorded one stops the install with 78 and names both"
fresh
instance
plant_adapter
printf '{}\n' >"$T/world.json"
t_serve "$T/world.json"
t_run "$install"
t_eq "$t_rc" 0
echo "alice 7" >"$th/state/account-ids"
rm -f "$T"/calls/*
t_run "$install"
t_eq "$t_rc" 78
t_contains "$t_out" "the login alice now has the user id $(t_uid alice), not the recorded 7"
t_contains "$t_out" "tehas update --accept-id alice"
t_eq "$(cat "$th/state/account-ids")" "alice 7"
t_eq "$(t_calls systemctl)" ""
t_serve_end
t_eq "$(t_calls gh)" ""

t_case "a first install with an app and no GH_TOKEN records the ids through the app's token"
# The shim is not in place before the ids are recorded, so gh (signed out
# without GH_TOKEN, exit 4) has only the token made from the app's key (#1714).
# The id read is the one read of the first install the programs still ask
# gh for themselves (console/ops/src/ids.rs ask_github): this answering
# stub stands until cut 2 of #5522 moves that read onto the served site,
# and the law it proves is not bent meanwhile.
fresh
instance TEHAS_ADAPTER_APP_ID=5452597
always=("${T_ENV_ALWAYS[@]}"); T_ENV_ALWAYS=(); for w in "${always[@]}"; do [[ $w == GH_TOKEN=* ]] || T_ENV_ALWAYS+=("$w"); done
mkdir -p "$home/.config/tehas" && printf 'a key\n' >"$home/.config/tehas/adapter-app.pem"
t_stub openssl '[ "$1" != dgst ] || { cat >/dev/null; printf signature; }'
t_stub curl 'cat >/dev/null; case "$*" in *access_tokens*) printf "{\"token\":\"ghs_minted\",\"expires_at\":\"%s\"}" "$(date -u -d "+1 hour" +%FT%TZ)" ;; */installation*) printf "{\"id\":174742089}" ;; */app*) printf "{\"slug\":\"tehas-app-bot\"}" ;; esac'
# The carry runs signed out, before the ids are recorded: this stub answers
# a read only to a gh that holds a token, as the real gh of a signed-out
# host does. The console gives its gh the app's token, the one owner below.
t_stub gh 'if [ -z "${GH_TOKEN:-}" ]; then echo "gh: not logged in" >&2; exit 4; fi; case "$*" in *"parent {"*) echo "{\"data\":{\"repository\":{\"s0\":{\"number\":1,\"parent\":null}}}}" ;; *"/events"*) echo "[]" ;; *"issues/"*[0-9]) echo "{\"title\":\"control\",\"state\":\"open\",\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\",\"html_url\":\"https://github.com/acme/widget/issues/1\",\"labels\":[]}" ;; *"api users/alice"*) printf "%s\n" "$GH_TOKEN" >"$T/gh-token" ;; esac'
rm -f "$T/gh-token"
t_run "$install"
t_eq "$(cat "$th/state/account-ids")" "code-host alice $(t_uid alice)"
t_eq "$(cat "$T/gh-token")" "ghs_minted"
t_eq "$t_rc" 0
t_lacks "$t_out" "ghs_minted"
t_lacks "$t_out" "nothing was installed"
t_eq "$([ -e "$th/state/pause-carried" ] && echo carried)" "carried"
t_eq "$([ -e "$th/state/pause" ] && echo held)" ""
t_stub gh; T_ENV_ALWAYS=("${always[@]}"); rm -f "$T/bin/openssl" "$T/bin/curl"

# The fixture of install_lib.sh is what every install runs, so this case plants
# in a checkout of its own: the test files of a run read $T_ROOT in parallel.
t_case "a fixture is the checkout's tracked files, and no file beside them"
fresh
instance
planted=$T/planted
rm -rf "$planted"
cp -R "$fixture" "$planted"
git init -q -b main "$planted"
git -C "$planted" -c user.name=t -c user.email=t@example.com add -A
git -C "$planted" -c user.name=t -c user.email=t@example.com commit -q -m fixture
# COMMIT and VERSION are the build's own output, so the tree the build reads
# holds neither: left in, a run that copied the tree and wrote nothing would
# answer for them.
rm -f "$planted/COMMIT" "$planted/VERSION"
# Two files nobody tracks, and no ignore rule that hides them: a plain copy of
# the tree would take them and an install would put them on the host.
echo '# nobody tracks this page' >"$planted/host/docs/zz-untracked.md"
echo '# nobody ships this' >"$planted/lib/polyfill-zz.sh"
# An edit to a tracked file, left uncommitted: the fixture is the working tree,
# so this is what the next case installs.
echo '# edited and not committed' >>"$planted/lib/paths.sh"
planted_fixture=$T/planted-fixture
install_fixture "$planted" "$planted_fixture"
t_eq "$([ -e "$planted_fixture/host/docs/zz-untracked.md" ] && echo there)" ""
t_eq "$([ -e "$planted_fixture/lib/polyfill-zz.sh" ] && echo there)" ""
t_eq "$(cat "$planted_fixture/lib/paths.sh")" "$(cat "$planted/lib/paths.sh")"
# COMMIT and VERSION name the tree with no git the way install.sh would have
# read them from the checkout: neither is in the tree it was built from, so
# these two lines answer for the build rather than for the copy.
t_eq "$([ -e "$planted/COMMIT" ] || [ -e "$planted/VERSION" ] && echo there)" ""
t_eq "$(cat "$planted_fixture/COMMIT")" "$(git -C "$planted" rev-parse HEAD)"
t_eq "$(cat "$planted_fixture/VERSION")" "$(git -C "$planted" rev-parse --short=7 HEAD)"
plant_adapter
printf '{}\n' >"$T/w-fixture.json"
t_serve "$T/w-fixture.json"
t_run "$planted_fixture/install.sh"
t_eq "$t_rc" 0
t_serve_end
t_eq "$(t_calls gh)" ""
t_eq "$(cd "$home" && find . -name 'zz-untracked.md' -o -name 'polyfill-zz.sh')" ""
t_eq "$(install_list_report "$(sorted "$files")" "$(core_files)")" ""
# A tracked file a person is mid-way through deleting does not stop the build,
# and a tag that is no version, above v1.2.0, is not the version it names.
rm "$planted_fixture/lib/paths.sh" "$planted/lib/paths.sh"
git -C "$planted" tag v1.2.0 && git -C "$planted" -c user.name=t -c user.email=t@example.com commit -q --allow-empty -m on && git -C "$planted" tag engine-x-0.1.0
install_fixture "$planted" "$planted_fixture"
t_eq "$t_rc" 0
t_eq "$([ -e "$planted_fixture/lib/paths.sh" ] && echo there)" ""
t_eq "$(cat "$planted_fixture/VERSION")" "v1.2.0+$(git -C "$planted" rev-parse --short=7 HEAD)"

# The carry of a live pause, run by install.sh's main path before any unit
# starts: the world seeds the control issue paused, and each of the two
# cases names the old setting itself: the carry reads the raw line, and
# the minimal instance no longer holds it.
world_pause "$T/w-pause.json"
t_case "install carries a live pause of the old control issue to the host flag"
fresh; instance TEHAS_CONTROL_ISSUE=1
plant_adapter
t_serve "$T/w-pause.json"
t_run "$install"
t_eq "$t_rc" 0
t_contains "$(cat "$th/state/pause.json")" "carried from tehas:pause on control issue #1"
t_eq "$([ -e "$th/state/pause-carried" ] && echo there)" "there"
t_serve_end
# The carry read the control issue once through the port, and the host
# flag is the install's own file: the port saw no write.
t_eq "$(asked_count tickets:Several)" 1
t_eq "$(writes_total)" 0
t_case "a pause that cannot be carried stops install.sh with 69 before a unit starts"
fresh; instance TEHAS_CONTROL_ISSUE=1
plant_adapter
t_serve "$T/w-pause.json"
mkdir -p "$th/state/pause.json.new"
t_run "$install"
t_eq "$t_rc" 69
t_contains "$t_out" "no unit is started"
t_eq "$(t_calls systemctl)" ""
t_lacks "$t_out" "first install: labels made"
t_serve_end
# The failed carry read the issue once, wrote nothing through the port,
# and started no program called gh.
t_eq "$(asked_count tickets:Several)" 1
t_eq "$(writes_total)" 0
t_eq "$(t_calls gh)" ""

t_done
