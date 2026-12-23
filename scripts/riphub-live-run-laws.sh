#!/usr/bin/env bash
# The laws of the live-run script's record: a failed-only method keeps
# its empty day, a served method takes its day once, the turn dates a
# held row without moving a day, a method the ledger does not hold gets
# no row, a root with instance/ runs, the unit word missing stops the
# run with the printed commands and nothing run, and the word there lets
# both records date their methods. The first step walks under the host
# user's start; a missing named record ends the run. A step that serves
# dates no row under its own name: a served step's refused method and a
# method with no line of its own keep their empty days, and only the
# method with an ok line takes its day.
set -u
cd "$(dirname "$0")/.." || exit 1
fail=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/root/instance" "$tmp/root/upgrade-21" "$tmp/state" "$tmp/bin" && touch "$tmp/tarball.tgz"
record=$tmp/state/live-calls.tsv ad_record=$tmp/unit-calls.tsv ledger=$tmp/ledger.tsv
printf 'method\tfirst_served_day\ntickets.law_seen\t\ncode-host.law_failed\t\nboard.law_host\t\ntickets.law_late\t\ntickets.law_step1\t\n' >"$ledger"
printf '1766116800\ttickets\tlaw_seen\tdispatch\tok\t1\n1766203200\tcode-host\tlaw_failed\tcycle\trefused\t0\n1766203200\tcode-host\tlaw_ghost\tcycle\tok\t1\n1766376000\tboard\tlaw_host\tad\tok\t1\n' >"$ad_record"
cat >"$tmp/bin/systemctl" <<'STUB'
#!/usr/bin/env bash
case $* in
  *list-units*) echo tehas-ad-1234abcd.service loaded active running the adapter host ;;
  *User*) echo tehas-ad-1234 ;;
  *Environment*) [ "${UNIT_ENV:-}" = on ] && echo "TEHAS_LIVE_CALLS=$AD_RECORD" ;;
esac
exit 0
STUB
chmod +x "$tmp/bin/systemctl"
run() { AD_RECORD=$ad_record UNIT_ENV=on PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh --ledger "$ledger" --record "$record" --record "$ad_record" "$tmp/tarball.tgz" "$(id -un)" "$tmp/root" 2>&1; }
law() { grep -qxF -- "$1" "$ledger" || { echo "LAW FAIL: $2" >&2; fail=1; }; }
# One place dates a row, the reader of the record: no step may call the marker by itself.
if [ "$(grep -cE '^[^#]*mark_ledger "' scripts/riphub-live-run.sh)" != 1 ]; then echo 'LAW FAIL: a second place dates ledger rows' >&2; fail=1; fi
out=$(run)
if grep -q 'is not empty' <<<"$out"; then echo 'LAW FAIL: the steps own trees were refused' >&2; fail=1; fi
law "$(printf 'code-host.law_failed\t')" 'a failed-only method lost its empty day'
law "$(printf 'tickets.law_seen\t2025-12-19')" 'the served method missed its line day'
if grep -qF -- 'code-host.law_ghost' "$ledger"; then
  echo 'LAW FAIL: the run wrote a row the ledger did not hold' >&2; fail=1
fi
printf '1766289600\ttickets\tlaw_seen\tmcp\tok\t1\n1766289600\ttickets\tlaw_late\tmcp\tok\t1\n' >"$ad_record.1"
run >/dev/null
law "$(printf 'tickets.law_seen\t2025-12-19')" 'a day already in the ledger moved'
law "$(printf 'tickets.law_late\t2025-12-21')" 'the turn missed its own method'

# What a good line is: the earliest day wins over the order of the files, a line without a request and
# a call that says ok when it failed date nothing and are named, a name of the socket finds its row.
keep=$ledger; ledger=$tmp/ledger-good.tsv
printf 'method\tfirst_served_day\ntickets.law_early\t\ntickets.law_unsent\t\ncode-host.link\t\nsite.names-in\t\n' >"$ledger"
printf '1766376000\ttickets\tlaw_early\tad\tok\t1\n1766376000\ttickets\tlaw_unsent\tad\tok\t0\n1766376000\tcode-host\tlink\tad\tok\t0\n1766376000\tsite\tread-names\tad\tok\t0\n' >"$record"
printf '1766116800\ttickets\tlaw_early\tad\tok\t1\n' >"$record.1"
out=$(run)
law "$(printf 'tickets.law_early\t2025-12-19')" 'a later day beat the first one'
law "$(printf 'tickets.law_unsent\t')" 'a line that sent nothing dated its row'
law "$(printf 'code-host.link\t')" 'a call that says ok when it failed dated its row'
law "$(printf 'site.names-in\t2025-12-22')" 'a name of the socket did not find its row'
if ! grep -qxF 'live-run: no day: tickets.law_unsent' <<<"$out" || ! grep -qxF 'live-run: no day: code-host.link (wants a proof of what was seen on the page)' <<<"$out"; then
  echo 'LAW FAIL: a row without a day was not named' >&2; fail=1
fi
ledger=$keep; rm -f "$record" "$record.1"

# The unit's side over a systemctl stub: no word, stop at 64 with the printed commands and nothing run; the word there, both files dated.
args=(--ledger "$ledger" --record "$record" --record "$ad_record" "$tmp/tarball.tgz" "$(id -un)" "$tmp/root")
out=$(AD_RECORD=$ad_record UNIT_ENV='' PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh "${args[@]}" 2>&1); rc=$?
if [ "$rc" != 64 ] || ! grep -qF "cat > /etc/systemd/system/tehas-ad-1234abcd.service.d/tehas-live-run-record.conf <<EOF" <<<"$out" ||
  ! grep -q "Environment=TEHAS_LIVE_CALLS=$ad_record" <<<"$out" || ! grep -q "ReadWritePaths=${ad_record%/*}" <<<"$out" ||
  ! grep -q 'systemctl restart tehas-ad-1234abcd.service' <<<"$out" || grep -q sudo <<<"$out" || [ -s "$tmp/root/tehas-live-run/status.tsv" ] ||
  ! grep -q 'mkdir -p /etc/systemd/system/tehas-ad-1234abcd.service.d' <<<"$out" ||
  ! grep -q "install -d -m 0750 -o tehas-ad-1234 -g $(id -gn) ${ad_record%/*}" <<<"$out" || ! grep -q "install -m 0640 -o tehas-ad-1234 -g $(id -gn) /dev/null $ad_record" <<<"$out" ||
  sed -n '/BEFORE this script/,/AFTER the run/p' <<<"$out" | grep -qF 'rm -f' || ! sed -n '/AFTER the run/,$p' <<<"$out" | grep -qF "rm -f /etc/systemd/system/tehas-ad-1234abcd.service.d/tehas-live-run-record.conf"; then
  echo 'LAW FAIL: the missing word did not stop the run with the printed commands' >&2; fail=1
fi
AD_RECORD=$ad_record UNIT_ENV=on PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh "${args[@]}" >/dev/null 2>&1
law "$(printf 'board.law_host\t2025-12-22')" 'the unit record missed its day'
mkdir -p "$tmp/seed/tehas-rel/libexec/adapter" && touch "$tmp/root/instance/seed"
cat >"$tmp/seed/tehas-rel/tehas-stub" <<'TEHAS'
#!/usr/bin/env bash
case ${1-} in
  update) printf '1766548800\tcode-host\treleases\tupdate\trefused\t0\n1766548800\tcode-host\tdownload\tupdate\tok\t1\n' >>"${TEHAS_LIVE_CALLS:-/dev/null}" ;;
esac
exit 0
TEHAS
cat >"$tmp/seed/tehas-rel/install.sh" <<'INSTALL'
umask 077; printf '1766462400\ttickets\tlaw_step1\tdispatch\tok\t1\n' >"$TEHAS_LIVE_CALLS"
mkdir -p "$TEHAS_HOME/bin"
cp "$(dirname "$0")/tehas-stub" "$TEHAS_HOME/bin/tehas"
chmod +x "$TEHAS_HOME/bin/tehas"
INSTALL
chmod +x "$tmp/seed/tehas-rel/install.sh" && : >"$tmp/seed/tehas-rel/libexec/adapter/adapter.wasm"
tar -czf "$tmp/real.tgz" -C "$tmp/seed" tehas-rel && rm -f "$record" "$record.1"
out=$(AD_RECORD=$ad_record UNIT_ENV=on PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh --ledger "$ledger" --record "$record" --record "$ad_record" "$tmp/real.tgz" "$(id -un)" "$tmp/root" 2>&1)
if ! grep -q 'step 1 clean_install status=served' <<<"$out" || grep -q 'the run refuses: the named record' <<<"$out" || [ "$(stat -c %a "$record" 2>/dev/null)" != 600 ]; then echo 'LAW FAIL: the first step did not walk with a child record of its own at 0600' >&2; fail=1; fi
law "$(printf 'tickets.law_step1\t2025-12-23')" 'the step-one line missed its day'

# Only the record dates a row, never the step's own name: the stub tehas
# lets step 6 serve while code-host.releases stands in the record as
# refused, code-host.latest-release has no line at all, and
# code-host.download answers ok. The ok line's day is 1766548800.
ledger2=$tmp/ledger2.tsv
printf 'method\tfirst_served_day\ncode-host.releases\t\ncode-host.latest-release\t\ncode-host.download\t\n' >"$ledger2"
rm -f "$record" "$record.1"
out=$(AD_RECORD=$ad_record UNIT_ENV=on PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh --ledger "$ledger2" --record "$record" --record "$ad_record" "$tmp/real.tgz" "$(id -un)" "$tmp/root" 2>&1)
if ! grep -q 'step 6 update status=served' <<<"$out"; then echo 'LAW FAIL: step 6 did not serve while its methods answered their own way' >&2; fail=1; fi
law2() { grep -qxF -- "$1" "$ledger2" || { echo "LAW FAIL: $2" >&2; fail=1; }; }
law2 "$(printf 'code-host.download\t2025-12-24')" 'the method with an ok line missed its own day'
law2 "$(printf 'code-host.releases\t')" 'a refused method took a day because its step served'
law2 "$(printf 'code-host.latest-release\t')" 'a method with no line of its own took a day because its step served'

rm -f "$ad_record"
out=$(AD_RECORD=$ad_record UNIT_ENV=on PATH="$tmp/bin:$PATH" scripts/riphub-live-run.sh "${args[@]}" 2>&1); rc=$?
if [ "$rc" != 1 ] || ! grep -q 'the run refuses: the named record' <<<"$out" || ! grep -qF -- "$ad_record" <<<"$out"; then
  echo 'LAW FAIL: the missing unit record passed in silence' >&2; fail=1
fi
rm -f "$record"; out=$(scripts/riphub-live-run.sh --ledger "$ledger" --record "$record" "$tmp/tarball.tgz" "$(id -un)" "$tmp/root" 2>&1); rc=$?
if [ "$rc" != 1 ] || ! grep -q 'the run refuses: the named record' <<<"$out" || ! grep -qF -- "$record" <<<"$out"; then echo 'LAW FAIL: the missing child record passed in silence' >&2; fail=1; fi
out=$(scripts/riphub-live-run.sh "$tmp/tarball.tgz" nobody "$tmp/root" 2>&1); rc=$?
if [ "$rc" != 64 ] || ! grep -q 'must be started by the host user nobody' <<<"$out"; then echo 'LAW FAIL: a foreign starter was not stopped at 64' >&2; fail=1; fi
[ "$fail" = 0 ] && echo 'the laws of the live-run record stand'
exit "$fail"
