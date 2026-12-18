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
# shellcheck source=test/serve_lib.sh
. "$(dirname "$0")/serve_lib.sh" || exit 1
real_console

# plant_adapter <world.json>: the operator's road for the install run.
# Every release install puts tehas-adapter in the home's libexec; the
# reads then settle on the served site, and with the stub variable empty
# a stray gh meets the deny shim. The record of ids starts the program as
# a child host (console/adapter-api/src/child.rs), so the planter is a
# real child: on --child it stands a serve-fake of the case's world over
# the project's folder, says ready with that directory, holds the caller's
# pipe until the caller ends it, and carries the served account out to
# the case's files first, because the child's directory goes with it.
plant_adapter() {
  local world=$1
  mkdir -p "$th/libexec"
  # The one file the planter stands where a release install puts the
  # adapter host; the fixture case expects it by this name and by no other.
  planted_adapter_file=./tehas/libexec/tehas-adapter
  rm -f "$T/asked-child.json" "$T/writes-child.json"
  cat >"$th/libexec/tehas-adapter" <<EOF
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
d=\$(mktemp -d "$T/child-XXXXXX")
s="\$d/\$owner/\$name"  # the caller reads the child's sockets under the project's two steps
mkdir -p "\$s"
# The child host binds only where no group or other may write, as its own
# directory stands 0700: the planter holds the folders it makes to the same.
chmod 700 "\$d/\$owner" "\$s"
mkfifo "\$d/in"
$T_SERVE_BIN "$world" "\$s" <"\$d/in" 2>/dev/null &
sf=\$!
exec 3<>"\$d/in"
for w in \$(seq 200); do [ -e "\$s/ready" ] && break; kill -0 "\$sf" 2>/dev/null || { echo "plant: the served fake died before binding" >&2; exit 78; }; sleep 0.05; done; echo "ready \$d"  # the ready line names the child's directory, whose project folder holds the bound sockets and the evidence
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
  T_ENV+=(TEHAS_TEST_GH_STUB= TEHAS_ADAPTER_SOCK_DIR="$SERVE_DIR")
}
JQ=$(command -v jq)

# The control issue of the carry cases, paused: the pause mark as the port
# names it, the read of the carry judging it as on a host. The label making
# of the first install faults beside it, as in the labels case: the law of
# these two is the carry's own traffic, and a refused making writes nothing.
world_pause() { printf '{"faults":[{"op":"ensure_mark","fault":"server"}],"tickets":{"1":{"title":"control","text":"","marks":[{"type":"Act","value":"Pause"}]}},"accounts":{"alice":%s}}\n' "$(t_uid alice)" >"$1"; }

t_case "labels that cannot be made leave only the labels owed: the core units are enabled"
fresh
instance
plant_adapter "$T/world.json"
printf '{"faults":[{"op":"ensure_mark","fault":"server"}],"accounts":{"alice":%s}}\n' "$(t_uid alice)" >"$T/world.json"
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
# The labels read the board before and after each making they asked for: the
# first install's, and the rerun's after the records were cleared; the site's
# failure wrote nothing through the port, and no gh ran.
t_eq "$(asked_count tickets:Marks)" 4
[ "$(asked_count tickets:EnsureMark)" -gt 0 ] || t_bad "the labels asked for no making: $(cat "$SERVE_DIR/asked.json")"
t_eq "$(writes_total)" 0
t_eq "$(t_calls gh)" ""

t_case "an id that is not the recorded one stops the install with 78 and names both"
fresh
instance
plant_adapter "$T/world.json"
printf '{"accounts":{"alice":%s}}\n' "$(t_uid alice)" >"$T/world.json"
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
plant_adapter "$T/w-fixture.json"
printf '{"accounts":{"alice":%s}}\n' "$(t_uid alice)" >"$T/w-fixture.json"
t_serve "$T/w-fixture.json"
t_run "$planted_fixture/install.sh"
t_eq "$t_rc" 0
t_serve_end
t_eq "$(t_calls gh)" ""
t_eq "$(cd "$home" && find . -name 'zz-untracked.md' -o -name 'polyfill-zz.sh')" ""
# The planter of this case stands the release-carried adapter host in the
# home, the file a release install gives it and a checkout copies of none:
# the home holds it as a release's home does, so the list expects the one
# name the planter set. An install that brought the file by itself, from a
# tree outside this suite, would still fall for the list not knowing it.
t_eq "$(install_list_report "$(sorted "$files" "$planted_adapter_file")" "$(core_files)")" ""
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
plant_adapter "$T/w-pause.json"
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
plant_adapter "$T/w-pause.json"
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
