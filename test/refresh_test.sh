#!/usr/bin/env bash
# Tests for tehas refresh, and tehasbot refresh, its old name: the words a
# person gives the command, the settings it stops on, and the wiring it
# reads through. The command reads its work item through the code host port
# and answers through the board port of the site its wiring holds; the laws
# that serve a site and answer the asks of --pr stand in Rust
# (console/dispatch/tests/dispatch_refresh.rs). No case here calls the
# provider: the gh stub only records and fails, so a run that reached for
# it would be seen.
# shellcheck disable=SC2016  # snippets are expanded by the shell under test
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

# shellcheck disable=SC2154  # t_dispatch_why is set by t_dispatch (test/lib.sh)
t_dispatch || t_bad "no tehas-dispatch: $t_dispatch_why"
t_console || t_bad "no console: $t_console_why"
mkdir -p "$(dirname "$T_DISPATCH")/../bin"
cp "$T_ROOT/bin/tehasbot" "$(dirname "$T_DISPATCH")/../bin/tehasbot"
cp "$T_ROOT/bin/tehas" "$(dirname "$T_DISPATCH")/../bin/tehas"
cp "$T_CONSOLE" "$(dirname "$T_DISPATCH")/console"
refresh="$(dirname "$T_DISPATCH")/../bin/tehas refresh"
alias_refresh="$(dirname "$T_DISPATCH")/../bin/tehasbot refresh"
dir=$T/home/tehas/state/refresh

# The command runs no provider: a gh that records its call and fails, so a
# run that reached for one is seen and stopped. (t_stub records the call.)
t_stub gh 'exit 1'

# requests: the request files there are, one name a line.
requests() { find "$dir" -name '*.json' -printf '%f\n' 2>/dev/null | sort; }

reset() {
  rm -rf "$T"/calls/* "$T/home/tehas"
  t_instance "${T_MINIMAL[@]}"
  t_ids "$T/home/tehas"
}
# written: the files a run left on the host, not the app's kept token and login
# or the ids the case recorded.
written() { find "$T/home/tehas" -type f ! -path '*/state/github*' ! -path '*/state/adapter*' ! -name account-ids 2>/dev/null | wc -l; }

t_case "with no --pr N it is refused with 64 and calls and writes nothing"
reset
t_run "$refresh"
t_eq "$t_rc" 64
t_contains "$t_out" "tehas refresh: --pr takes the number of one pull request"
t_eq "$(t_calls gh)" ""
t_eq "$(written)" 0

t_case "a home laid down under the old library name loads it with a notice"
reset
mkdir -p "$T/home/tehas/lib"
printf 'tehas_github_app_env() { TEHAS_OLD_APP_LIB=kept; }\n' >"$T/home/tehas/lib/github-app.sh"
t_run '. "$T_ROOT/host/env.sh"; echo "lib=${TEHAS_OLD_APP_LIB:-gone}"'
t_contains "$t_out" "lib=kept"
t_contains "$t_out" "tehas: file \`lib/github-app.sh\` is deprecated since 2.2: use \`lib/adapter-app.sh\`. The old name is still read; a later release ends that and says so one release ahead."

t_case "an unknown argument is refused with 64, and --help answers"
reset
t_run "$refresh --now"
t_eq "$t_rc" 64
t_eq "$(t_calls gh)" ""
t_run "$refresh --help"
t_eq "$t_rc" 0
t_contains "$t_out" "tehas refresh"

t_case "--help and an unknown argument need no settings"
reset
t_no_instance
t_run "$refresh --now"
t_eq "$t_rc" 64
t_contains "$t_out" "tehas refresh: unknown argument: --now"
t_run "$refresh --help"
t_eq "$t_rc" 0
t_contains "$t_out" "Usage:"

# What --help prints is the text file of the dispatcher's own package, which is
# the one `console update sources` counts in its sum. An edit of the help is the
# only way to change it, and such an edit changes this line on purpose: the last
# named the adapter where the text named GitHub.
t_case "the refresh text is the words it has"
t_eq "$(sha256sum <"$T_ROOT/console/dispatch/src/usage/refresh.txt" | cut -d' ' -f1)" \
  "39f19f122086e5d82f3875ab4aaefb007cb23a66b39ab30f83f0343b06b40edf"

t_case "the refresh text says drafts are kept, as the rule keeps them"
t_lacks "$(cat "$T_ROOT/console/dispatch/src/usage/refresh.txt")" "no draft"
t_contains "$(tr '\n' ' ' <"$T_ROOT/console/dispatch/src/usage/refresh.txt")" "A draft is kept too"

t_case "--help prints the refresh text word for word"
reset
t_run "$refresh --help"
t_eq "$t_out" "$(cat "$T_ROOT/console/dispatch/src/usage/refresh.txt")"

t_case "a setting that is missing stops it with 78 before any call or write"
reset
t_instance
t_run "$refresh --pr 50"
t_eq "$t_rc" 78
t_eq "$(t_calls gh)" ""
t_eq "$(requests)" ""
t_run "TEHAS_REPO=acme/widget $T_DISPATCH refresh --pr 50"
t_eq "$t_rc" 78
t_eq "$(t_calls gh)" ""
t_eq "$(written)" 0

t_case "with no adapter installed the ask is refused with 78 and writes nothing"
# The wiring holds no site: the command stops on the refused outcome of the
# wiring, before any read and before any write, and names what it needs.
reset
t_run "$refresh --pr 50"
t_eq "$t_rc" 78
t_contains "$t_out" "refresh has no site"
t_eq "$(requests)" ""
t_eq "$(t_calls gh)" ""

t_case "--pr without a number above 0 is refused with 64 and calls nothing"
reset
for args in "--pr 0" "--pr x" "--pr" "--pr 50 51" "--pr 50 --jsn" "--json --pr 50" "--pr 0 --json"; do
  t_run "$refresh $args"
  t_eq "$args $t_rc" "$args 64"
done
t_eq "$(t_calls gh)" ""
t_eq "$(requests)" ""

t_case "refresh --help names --pr N and exit 3"
reset
t_run "$refresh --help"
t_contains "$t_out" "tehas refresh --pr N"
t_contains "$t_out" "; 3 N is not"
t_contains "$t_out" "tehasbot refresh is the same command"

t_case "tehasbot refresh, the old name, prints the same help and refuses the same"
reset
t_run "$alias_refresh --help"
t_eq "$t_out" "$(cat "$T_ROOT/console/dispatch/src/usage/refresh.txt")"
t_run "$alias_refresh"
t_eq "$t_rc" 64
t_run "$alias_refresh --now"
t_eq "$t_rc" 64
t_eq "$(t_calls gh)" ""

t_done
