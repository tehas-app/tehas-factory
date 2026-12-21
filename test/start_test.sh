#!/usr/bin/env bash
# Tests for tehas start: the host's approval of an issue on the state store,
# what it refuses, and --clear. The reads answer from the fake provider of
# tehas-ports, served over the real caller sockets by serve-fake, so the
# start settles its read on the operator's site as it does on a host; the
# world each case seeds and what the fake was asked stand in the case. The
# start the approval leads to is the dispatcher's, and its fixtures test it
# (console/dispatch/tests/fixtures/host_start.json).
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/serve_lib.sh
. "$(dirname "$0")/serve_lib.sh" || exit 1

t_console || t_bad "$t_console_why"
T_ENV_ALWAYS=(TEHAS_CONSOLE="$T_CONSOLE")
start_cmd="$T_ROOT/bin/tehas start"
th=$T/home/tehas
# The time of an approval, as a line prints it.
ISO='[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z'

# The worlds the cases seed: #12 open with the text the approval sums,
# #12 closed, and #12 a change rather than an issue. A number the world
# names nowhere is no item, as GitHub answers for a missing issue.
world_open() { printf '{"tickets":{"12":{"title":"A title","text":"Words."}}}\n' >"$1"; }
world_closed() { printf '{"tickets":{"12":{"title":"A title","text":"Words.","closed":"done"}}}\n' >"$1"; }
world_change() { printf '{"changes":{"12":{"title":"A change"}}}\n' >"$1"; }
# #12 open, and its read of the items' question answered with a fault: the
# meanings the stub used to inject by its error text, the fake answers as
# the site's own failures (console/src/start.rs not_read).
world_fault() { printf '{"tickets":{"12":{"title":"A title","text":"Words."}},"faults":[{"op":"%s","fault":"%s"}]}\n' "$2" "$3" >"$1"; }

reset() {
  rm -rf "$th" "$T"/calls/* "$T/home/.config"
  # The stub variable empty and the sockets named: the read asks the
  # operator's site, as it does on a host with the plugin part installed.
  T_ENV=(TEHAS_TEST_GH_STUB= TEHAS_ADAPTER_SOCK_DIR="$SERVE_DIR")
  t_instance "${T_MINIMAL[@]}"
  t_store_home "$th"
  # The adapter program of a release install: the operator's road is taken
  # only where this program stands in the home's libexec.
  mkdir -p "$th/libexec"
  printf '#!/bin/sh\nexit 78\n' >"$th/libexec/tehas-adapter"
  chmod +x "$th/libexec/tehas-adapter"
}

waiting() { t_row approval-current 12 -- '.approval | "\(.how) \(.by) \(.body_sha256)"'; }
matches() { [[ $1 =~ ^$2$ ]] || t_bad "'$1' does not match $2"; }

t_case "an open issue is approved from the host, and nothing starts"
reset
world_open "$T/world.json"
t_serve "$T/world.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 0
matches "$t_out" "approved #12 from the host at $ISO: the next poll starts it when there is room and nothing holds it"
t_eq "$(waiting)" "host host $T_WSUM"
t_eq "$(t_row approval-current 12 -- '.current')" null
t_serve_end
# The read is the port's two calls, each named by its method: what the
# number is, then the whole answer; and nothing was written through it.
t_eq "$(asked_count tickets:WhatIs)" 1
t_eq "$(asked_count tickets:Ticket)" 1
t_eq "$(writes_total)" 0

t_case "--json answers with what was recorded"
reset
world_open "$T/world.json"
t_serve "$T/world.json"
t_run "$start_cmd 12 --json"
t_eq "$t_rc" 0
t_eq "$(jq -c '[.api, .issue, .cleared, .approval.by, .approval.how, .approval.bodySha256]' <<<"$t_out")" \
  "[1,12,false,\"host\",\"host\",\"$T_WSUM\"]"
matches "$(jq -r '.approval.at' <<<"$t_out")" "$ISO"
t_eq "$(jq -r '.approval.titleSha256 | length' <<<"$t_out")" 64
t_eq "$(jq -r '.approval | keys_unsorted | join(" ")' <<<"$t_out")" "at bodySha256 by how titleSha256"
t_serve_end
t_eq "$(asked_count tickets:WhatIs)" 1
t_eq "$(asked_count tickets:Ticket)" 1
t_eq "$(writes_total)" 0

t_case "an unknown issue is the answer no, exit 3, and nothing is recorded"
reset
printf '{}\n' >"$T/world.json"
t_serve "$T/world.json"
t_run "$start_cmd 99"
t_eq "$t_rc" 3
t_contains "$t_out" "tehas start: acme/widget has no issue #99; nothing was recorded"
t_serve_end
t_eq "$(t_row approval-current 99 -- '.approval')" null
t_eq "$(writes_total)" 0

t_case "a pull request and a closed issue are refused with 3"
reset
world_change "$T/w-change.json"
t_serve "$T/w-change.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 3
t_contains "$t_out" "#12 is a pull request"
t_serve_end
world_closed "$T/w-closed.json"
t_serve "$T/w-closed.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 3
t_contains "$t_out" "#12 is closed"
t_serve_end
t_eq "$(t_row approval-current 12 -- '.approval')" null
t_eq "$(writes_total)" 0

t_case "GitHub that does not answer is a failure, exit 1, and nothing is recorded"
reset
# The site's own failure: a read changes nothing, so the failure says
# nothing was sent, in the plain words of the site's failure, and the
# store records nothing.
world_fault "$T/world.json" what_is server
t_serve "$T/world.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 1
t_contains "$t_out" "the adapter did not answer for #12: the site failed; nothing was recorded"
t_serve_end
t_eq "$(t_row approval-current 12 -- '.approval')" null
t_eq "$(asked_count tickets:WhatIs)" 1
t_eq "$(writes_total)" 0

t_case "a read that may have been sent says only that it timed out"
reset
# The words of a timeout whose call may have gone out: a read changes
# nothing, so the line says only that it timed out, never that a send
# failed or did not happen.
world_fault "$T/world.json" what_is timed_out
t_serve "$T/world.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 1
t_contains "$t_out" "the adapter did not answer for #12: timed out; nothing was recorded"
t_serve_end
t_eq "$(t_row approval-current 12 -- '.approval')" null
t_eq "$(asked_count tickets:WhatIs)" 1

t_case "a read known not sent keeps the words of a call that never went out"
reset
world_fault "$T/world.json" what_is unreachable
t_serve "$T/world.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 1
t_contains "$t_out" "the adapter did not answer for #12: the site could not be reached; nothing was recorded"
t_serve_end
t_eq "$(t_row approval-current 12 -- '.approval')" null
t_eq "$(asked_count tickets:WhatIs)" 1
t_eq "$(writes_total)" 0

t_case "a plugin host whose drop in names no directory refuses by name"
reset
# The plugin part left its drop in for the dispatcher's unit and gave no
# usable directory: the start names the file and records nothing. The
# stub variable must stand empty: set, it keeps the caller on the gh of its
# own PATH, as the suites and a lab do, and the case would answer another
# road instead. The refusal runs no gh, so the deny shim stands uncalled.
T_ENV=(TEHAS_TEST_GH_STUB=)
drop="$T/home/.config/systemd/user/tehas-dispatch.service.d/tehas-adapter.conf"
mkdir -p "$(dirname "$drop")"
printf '[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n' >"$drop"
t_run "$start_cmd 12"
T_ENV=()
t_eq "$t_rc" 1
t_contains "$t_out" "TEHAS_ADAPTER_SOCK_DIR"
t_contains "$t_out" "tehas-dispatch.service.d/tehas-adapter.conf"
t_contains "$t_out" "/var/lib/tehas/<id>/sock"
t_contains "$t_out" "nothing was recorded"
[[ "$t_out" != *"unset it"* ]] || t_bad "the start tells the person to unset a value: $t_out"
t_eq "$(t_calls gh)" ""
t_eq "$(t_row approval-current 12 -- '.approval')" null

t_case "a host with no site to ask refuses by name, records nothing and runs no gh"
reset
# Every release install puts tehas-adapter in libexec (reset puts it
# there); without a directory named nowhere does a road to GitHub remain:
# the built-in read left with #4823, which moved the approval read onto
# the tickets port, and #5178, which deleted the built-in code host crate.
# What stands now is the refusal of 2.2: it names why there is no site,
# records nothing, and starts no program called gh.
T_ENV=(TEHAS_TEST_GH_STUB=)
t_run "$start_cmd 12"
T_ENV=()
t_eq "$t_rc" 1
t_contains "$t_out" "no site serves the tickets port"
t_contains "$t_out" "nothing was recorded"
t_eq "$(t_calls gh)" ""
t_eq "$(t_row approval-current 12 -- '.approval')" null

t_case "--clear withdraws an approval that waits, and a second --clear has nothing to do"
reset
world_open "$T/world.json"
t_serve "$T/world.json"
t_run "$start_cmd 12"
t_eq "$t_rc" 0
t_serve_end
t_eq "$(asked_total)" 2
t_run "$start_cmd 12 --clear"
t_eq "$t_rc" 0
matches "$t_out" "withdrew the host's approval of #12 of $ISO"
t_eq "$(t_row approval-current 12 -- '.approval')" null
t_run "$start_cmd 12 --clear --json"
t_eq "$t_rc" 0
t_eq "$(jq -c '[.issue, .cleared, .approval]' <<<"$t_out")" "[12,false,null]"
# --clear asks the site for nothing: a serve that answers a withdrawal
# has heard no call at all.
t_serve "$T/world.json"
t_run "$start_cmd 12 --clear"
t_eq "$t_rc" 0
t_serve_end
t_eq "$(asked_total)" 0

t_case "--clear leaves an approval of another kind alone"
reset
t_approve "$th" 12 alice approved
t_run "$start_cmd 12 --clear"
t_eq "$t_rc" 0
t_contains "$t_out" "#12 has no approval from the host waiting: nothing to withdraw"
t_eq "$(t_row approval-current 12 -- '.approval.how')" approved

t_case "a bad argument writes nothing and exits 64"
reset
for args in "" "0" "12 13" "12 --soon" "x"; do
  t_run "$start_cmd $args"
  t_eq "$t_rc" 64
done
t_eq "$(t_calls gh)" ""

t_done
