#!/usr/bin/env bash
# Tests for install.sh: what a fresh install puts, the update lock, the units
# a first install enables and the install list. install_check_test.sh and
# install_first_test.sh hold the other cases of a fresh install.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/install_lib.sh
. "$(dirname "$0")/install_lib.sh" || exit 1
# install_lib.sh sources test/serve_lib.sh, the served fake and its planters.
real_console

t_case "--check on a home not made yet makes nothing, the marker neither"
fresh
instance
t_run "$install --check"
t_eq "$(find "$th" -mindepth 1 ! -path "$th/libexec" ! -path "$th/libexec/tehas-adapter")" ""

t_case "a fresh install: exactly these files"
fresh
instance
# The operator's road, as the first-install cases take it: the release-carried
# adapter host stands in the home, the reads settle on the served site and the
# record of ids asks the child. No gh of the person's runs on this road.
saved_env=("${T_ENV[@]}")
plant_adapter "$T/world.json"
printf '{"accounts":{"alice":%s}}\n' "$(t_uid alice)" >"$T/world.json"
t_serve "$T/world.json"
t_run "$install"
t_eq "$t_rc" 0
# The planter stands the one file no checkout copy brings, so the list expects it.
t_eq "$(install_list_report "$files" "$(core_files)")" ""
# The console's loader is installed beside the other commands, ready to run, and
# the table of labels beside the libraries.
t_eq "$([ -x "$th/libexec/console" ] && cmp -s "$fixture/host/labels.tsv" "$th/lib/labels.tsv" && echo both)" "both"
# Every script in libexec/ is installed: a command bin/tehas knows has its script.
missing=""
for f in "$fixture"/libexec/*; do [ -x "$th/libexec/${f##*/}" ] || missing="$missing ${f##*/}"; done
for f in "$fixture"/lib/*.sh; do [ -f "$th/lib/${f##*/}" ] || missing="$missing ${f##*/}"; done
t_eq "$missing" ""
# The follow-ups these copies call for are asked for by id and recorded as owed.
t_eq "$(printf '%s\n' "$t_out" | sed -n 's/^next: //p')" "$(next_steps)"
t_eq "$(cat "$th/state/update-pending")" "$(next_steps)"
# Every file in lib/ is installed: the commands source them from there. The
# fixture has no git, so the names come from the checkout and the files from the
# fixture the install above read.
t_eq "$(git -C "$T_ROOT" ls-files lib | while read -r f; do [ -f "$fixture/$f" ] || echo "$f"; done)" ""
# A first install makes the labels and enables the core units, and asks systemd
# nothing else: a copied unit file is not in effect until the step that
# restarts the units has reloaded it.
t_eq "$(t_calls systemctl)" "--user daemon-reload
--user enable --now tehas-dispatch.timer tehas-dispatch.path"
t_contains "$t_out" "first install: labels made in acme/widget, enabled tehas-dispatch.timer tehas-dispatch.path"
t_eq "$([ -e "$th/state/first-install" ] && echo owed)" ""
t_serve_end
# The label makings went to the served site as writings through the port, and
# no gh of the person's ran anywhere on this road.
[ "$(asked_count tickets:EnsureMark)" -gt 0 ] || t_bad "the labels asked for no making: $(cat "$SERVE_DIR/asked.json" "$T/asked-child.json" 2>/dev/null)"
[ "$(writes_total)" -gt 0 ] || t_bad "the first install wrote nothing through the port"
t_eq "$(t_calls gh)" ""
T_ENV=("${saved_env[@]}")  # the next cases of this file run on the gh stubs again
# It makes the previews' network where there is none, and asks nothing else.
t_eq "$(t_calls docker)" "$net_inspect"
t_lacks "$t_out" "tehas-previews"
t_eq "$([ -d "$th/preview" ] && [ -d "$th/items" ] && echo there)" "there"
# A host gets its tools from bootstrap.sh before its first install.
t_lacks "$t_out" "bootstrap.sh user"
t_eq "$(grep -rl TEHAS_ADAPTER_SOCK_DIR "$home/.config/systemd" "$fixture/host/systemd")" "" # no caller names the socket directory: bootstrap.sh's plugin part gives it
# The run that makes the home leaves the mark that says it is tehas's.
t_eq "$([ -f "$th/$install_marker" ] && echo there)" "there"

# With an upstream named this release leaves the labels out, and industry create and upgrade make them.
t_case "a first install with an upstream named enables the units and makes no labels"
fresh
instance TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org "TEHAS_ADAPTER_UPSTREAM_SPKI='00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100'" TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key
t_run "$install"
t_eq "$t_rc" 0
t_lacks "$(t_calls gh)" "label create tehas:ready"
t_contains "$t_out" "first install: enabled tehas-dispatch.timer tehas-dispatch.path, no labels made here: with an upstream named this release leaves the labels out; industry create and upgrade make the labels"
t_eq "$([ -e "$th/state/first-install" ] && echo owed)" ""
# The upstream skip takes out the labels only: systemd is asked the same
# two calls the direct case pins, or the factory gets no dispatcher.
t_eq "$(t_calls systemctl)" "--user daemon-reload
--user enable --now tehas-dispatch.timer tehas-dispatch.path"
# The record cannot mint through an upstream whose units are not up yet:
# the first install asks once more at its end and says what is then missing.
t_contains "$t_out" "bin/tehas update   (no user id of an account is recorded: until then no label, no answer and no comment of anyone counts)"

t_case "an installed upstream factory stops with 78 when no token can be minted, and goes on on setup's first install word"
fresh
instance TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org "TEHAS_ADAPTER_UPSTREAM_SPKI='00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100'" TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key
# The home of a factory installed before: env.sh and the marker stand.
mkdir -p "$th/state" && : >"$th/env.sh" && : >"$th/.tehas-home"
t_run "$install"
t_eq "$t_rc" 78
t_contains "$t_out" "no token minted through the upstream"
t_contains "$t_out" "tehas: nothing was installed"
t_lacks "$t_out" "asked for again at the end"
t_eq "$([ -e "$th/bin/tehas" ] || [ -e "$th/state/account-ids" ] || echo none)" none
# The same home is what setup's first install leaves its second run.
t_run "TEHAS_FIRST_INSTALL=1 $install"
t_eq "$t_rc" 0
t_contains "$t_out" "tehas: the ids of the accounts are asked for again at the end of this install"

# The mint port has no host in these tests, and the folder planted here is
# the one an older alpha leaves behind: a token, its expiry and the mark
# that it came through the upstream, with no name file beside them. Such a
# folder answers for nothing (console/ops/src/github.rs), and the mint,
# holding its lock, completes it: the name is known on the host, so the
# token answers with it and no ask of the network goes out. The record
# then gets past the mint and the ids are asked of the home's adapter
# program, whose world holds no alice. The record ends 78, not 75, and the first
# install stops with it: the go-on word belongs to 75 alone. This is the
# upgrade in the small, proved by the install itself.
t_case "a first upstream install whose record ends 78 stops with 78, not with the word of a later ask"
fresh
instance TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org "TEHAS_ADAPTER_UPSTREAM_SPKI='00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100'" TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key
mkdir -p "$th/state/adapter-cycle"
printf '%s\n' ghs_planted_upstream_token >"$th/state/adapter-cycle/token"
printf '%s\n' $(( $(date +%s) + 3600 )) >"$th/state/adapter-cycle/token.expires"
: >"$th/state/adapter-cycle/token.upstream"
echo '{"accounts":{}}' >"$T/no-alice.json"
plant_home_child "$T/no-alice.json"
t_run "$install"
t_eq "$t_rc" 78
t_contains "$t_out" "tehas: nothing was installed"
t_lacks "$t_out" "asked for again at the end"
t_eq "$([ -e "$th/bin/tehas" ] || [ -e "$th/state/account-ids" ] || echo none)" none
# The folder gained its name while keeping its token: the completion ran
# under the lock, and 78 (not the 75 of an ask that found no host) is the
# proof that the token answered with it and nothing was asked.
t_eq "$([ -e "$th/state/adapter-cycle/user" ] && echo some || echo none)" some

# An unfinished first install: the copies of a run that stopped midway left
# env.sh and the marker, and the units never came up, so the owed file
# stands. The record cannot mint (no adapter host here) and ends 75, and the
# run still reads itself as the first install: it says that it asks for the ids
# again at its end and goes on.
t_case "an unfinished first install with an upstream named goes on as a first install"
fresh
instance TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org "TEHAS_ADAPTER_UPSTREAM_SPKI='00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100'" TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/tehas/adapter.crt TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/tehas/adapter.key
mkdir -p "$th/state" && : >"$th/env.sh" && : >"$th/.tehas-home"
: > "$th/state/first-install"
t_run "$install"
t_eq "$t_rc" 0
t_contains "$t_out" "tehas: the ids of the accounts are asked for again at the end of this install"
t_contains "$t_out" "first install:"
t_eq "$([ -e "$th/state/first-install" ] && echo owed)" ""

t_case "another update holding the lock stops a real run before it installs anything"
fresh
instance
mkdir -p "$th/state"
lock=$th/state/update.lock
# The case below that asks for the same refusal is timed; this one does the
# steps that cost seconds before it gets to the lock, so it is not. The exact
# line is what pins the knob: the 0 in it is the value the case exported, so a
# wait install.sh made up for itself would name other seconds here.
t_run "$no_wait exec 8>>'$lock'; flock -n 8 || exit 9; '$install'"
t_eq "$t_rc" 1
t_contains "$t_out" "tehas: another update is running ($lock), still held after 0s; nothing was installed"
t_eq "$(core_files)" ""
t_eq "$(t_calls cargo)" ""

t_case "the lock handed over by the update holding it is taken"
t_run "exec 8>>'$lock'; flock -n 8 || exit 9; TEHAS_UPDATE_LOCK_FD=8 '$install'"
t_eq "$t_rc" 0
t_eq "$(core_files)" "$(sorted "$files")"

t_case "a descriptor on the lock file that does not hold the lock is not taken for it"
fresh
instance
mkdir -p "$th/state"
# Timed with the same bound as the case in test/update_test.sh: the refusal is
# meant to come at once and the default wait is 10 seconds, so a knob that does
# not reach install.sh is red here. no_wait is named beside t_run in test/lib.sh.
t_start
t_run "$no_wait ( exec 6>>'$lock'; flock -n 6 && : >'$T/held' && exec sleep 20 ) &
n=0; while [ ! -e '$T/held' ] && kill -0 \$! 2>/dev/null && [ \$((n += 1)) -le 300 ]; do sleep 0.1; done
exec 8>>'$lock'; TEHAS_UPDATE_LOCK_FD=8 '$install'; rc=\$?; kill \$!; wait; exit \$rc"
rm -f "$T/held"
t_eq "$t_rc" 1
t_fast 5000
t_contains "$t_out" "another update is running"
t_eq "$(core_files)" ""

# The other half of the wait: a run that finds the lock held for a moment gets
# in once it is let go. The wait is derived from the hold below, so the two
# cannot drift apart, and the output is read for a refusal. It runs on a home of
# its own, so the home below stays unfinished for the --check of the next case.
t_case "an install that finds the lock held waits for it and installs when it is let go"
mkdir -p "$th/state"
lock=$th/state/update.lock
late=$T/home/late/tehas
# A second shorter than the copy of a fresh install, so the install is stopped at
# the lock rather than by the holder letting go first; no bound is put on the run,
# because the copy's own cost would have to fit inside one.
hold_s=1
wait_s=$((hold_s + 4))
( exec 6>>"$lock"; flock -n 6; sleep "$hold_s" ) & holder=$!
th=$late plant_home_child "$T/ids-world.json"
t_run "export TEHAS_UPDATE_LOCK_WAIT=$wait_s; TEHAS_HOME='$late' '$install'"
wait "$holder"
t_eq "$t_rc" 0
t_lacks "$t_out" "another update is running"
# The files of a fresh install, asked of the second home: the wait was taken,
# and the install ran. The units go where $HOME puts them, outside a home; the
# state, the pages and the marker are each asked about by a case of their own.
t_eq "$(cd "$late" && find . -type f ! -path './state/*' ! -path './docs/*' ! -path './fun/*' ! -name '.tehas-home' ! -path ./libexec/tehas-adapter | LC_ALL=C sort)" \
  "$(printf '%s\n' "${files[@]}" | grep -v -e '^\./\.bashrc$' -e '^\./\.config/' -e '^\./\.pi/' -e '^\./tehas/docs/' -e '^\./tehas/fun/' -e '^\./tehas/state/' -e "^\./tehas/$install_marker$" | sed 's|^\./tehas/|./|' | LC_ALL=C sort)"
t_eq "$([ -f "$late/.tehas-home" ] && echo there)" "there"

t_case "--check runs while an update holds the lock"
t_run "exec 8>>'$lock'; flock -n 8 || exit 9; '$install' --check"
t_lacks "$t_out" "another update is running"
t_contains "$t_out" "Installed:    DRIFT"

t_case "the optional units are enabled on a first install only when their setting is on"
fresh
instance TEHAS_DOMAIN=widget.test TEHAS_PREVIEWS=1
# Energy use left core in 2.0: a host file that still sets it enables nothing.
mkdir -p "$home/.config/tehas" && echo TEHAS_ENERGY=on >"$home/.config/tehas/env"
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(sed -n 2p "$T/calls/systemctl")" \
  "--user enable --now tehas-dispatch.timer tehas-dispatch.path tehas-preview.timer tehas-preview-sweep.timer"

t_case "a domain without previews enables no timer of its own"
fresh
instance TEHAS_DOMAIN=widget.test
t_run "$install"
t_eq "$(sed -n 2p "$T/calls/systemctl")" "--user enable --now tehas-dispatch.timer tehas-dispatch.path"

# The round trip of install_list_report (test/install_lib.sh): a home with one
# file too many, and a home that lacks a file the list promises.
t_case "the install list and the home are compared in both directions"
fresh
instance
t_run "$install"
t_eq "$t_rc" 0
# A file no install list names, in a directory install.sh owns and takes whole:
# the name cannot be on the list without the list being changed.
echo '# a file no install list names' >"$th/libexec/stray-probe"
t_eq "$(install_list_report "$(sorted "$files")" "$(core_files)")" \
  "new installed file ./tehas/libexec/stray-probe: add it to the files= list of install.sh and of test/install_lib.sh, or stop shipping it"
# The same report with the stray named by a list of its own: the file is no
# longer extra, and the report says nothing.
t_eq "$(install_list_report "$(sorted "$files" ./tehas/libexec/stray-probe)" "$(core_files)")" ""
# The other half: a name the list promises and the home does not hold.
rm -f "$th/libexec/stray-probe" "$th/libexec/setup"
t_eq "$(install_list_report "$(sorted "$files")" "$(core_files)")" \
  "missing installed file ./tehas/libexec/setup: install.sh does not copy it into the home"

# The page the host gets, not a copy of the checkout's, read with its line
# breaks turned into spaces so a reflowed paragraph still matches. The list file
# is the pin; the count guards against a page that came out empty.
pin=$(tr '\n' ' ' <"$th/docs/operating.md")
t_eq "$(printf '%s' "$pin" | grep -c 'test/install_lib\.sh')" "1"
t_contains "$pin" "must name \`install.sh\` and \`test/install_lib.sh\`"
t_contains "$pin" "a cycle that changes a file outside the fence parks"
# The rule of step 1 and the brief the planner is given must keep naming the
# same section and the same reason for it. Both are read from the home, as the
# page above is.
fence_section="Out of scope"
t_contains "$pin" "The \`$fence_section\` section of the issue's spec is part of that fence"
brief=$(tr '\n' ' ' <"$th/lib/issue-brief.md")
t_contains "$brief" 'the nearby files the cycle must not touch, by path'
# The page is one of the installed manual's own: nothing planted beside it.
t_eq "$(cd "$th/docs" && find . -type f ! -name version.txt | LC_ALL=C sort)" \
  "$(cd "$fixture/host/docs" && find . -type f | LC_ALL=C sort)"

t_case "a login that does not resolve stops the install with 78 before the first copy, also with the upstream set to direct"
fresh
instance TEHAS_ADAPTER_UPSTREAM=direct
echo '{"accounts":{}}' >"$T/no-alice.json"
plant_home_child "$T/no-alice.json"
t_run "$install"
t_eq "$t_rc" 78
t_contains "$t_out" "tehas: the login alice does not resolve to an account"
t_contains "$t_out" "tehas: nothing was installed"
t_eq "$([ -e "$th/bin/tehas" ] || [ -e "$th/state/account-ids" ] || echo none)" none

t_done
