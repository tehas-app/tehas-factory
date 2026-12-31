#!/usr/bin/env bash
# Tests for the checks scripts/verify.sh makes of the workspace's tests: the
# TMPDIR of their own left clean, the tally of a pass, a run that printed no
# "test result:" line, the capped blocks and failures print of a failing
# run, and their scratch held short under a long TMPDIR. Each case runs the gate in a scratch repository whose steps are stubs.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

tree=$T/tree
g() { git -C "$tree" -c user.name=t -c user.email=t@example.invalid "$@"; }
fresh() {
  rm -rf "$tree" "$T/cargo-tmp"; rm -f "$T/leak" "$T/fail" "$T/nored" "$T/big"
  mkdir -p "$tree/scripts" && cp "$T_ROOT/scripts/verify.sh" "$T_ROOT/scripts/target-ref.sh" "$tree/scripts/" && echo 'print("## Architecture test")' >"$tree/scripts/architecture.py"
  for s in check-generic check-bash-lines check-test-lines test select-tests; do printf '#!/usr/bin/env bash\nexit 0\n' >"$tree/scripts/$s.sh"; done && chmod +x "$tree/scripts/"*.sh
  g init -q -b main && g commit -q --allow-empty -m base && g update-ref refs/remotes/origin/main HEAD
}
gate="cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh"
# The stub notes the TMPDIR it was given, and with $T/leak leaves a root with
# one file two levels in. It prints $T/results, nothing with $T/nored, and
# with $T/fail the lines of $T/blocks, filler before them with $T/big, exiting 1.
# shellcheck disable=SC2016  # the stub body is expanded when it runs
t_stub cargo '[ "$1" = test ] || exit 0; echo "$TMPDIR" >"$T/cargo-tmp"; [ ! -e "$T/leak" ] || { mkdir -p "$TMPDIR/tehas-cargo-4242/leaky-7"; touch "$TMPDIR/tehas-cargo-4242/leaky-7/f"; }; [ -e "$T/nored" ] || cat "$T/results"; [ ! -e "$T/fail" ] || { [ ! -e "$T/big" ] || { echo "---- bulk stdout ----"; seq 1 249 | sed "s/^/filler /"; }; cat "$T/blocks"; exit 1; }'
printf '%s\n' "running 3 tests" "..." "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s" "test result: ok. 9 passed; 0 failed; 2 ignored; 0 measured; 0 filtered out; finished in 0.20s" >"$T/results" && printf '%s\n' "---- tests::slow stdout ----" "thread 'tests::slow' panicked at console/store/src/db.rs:42:1:" "failures:" "    tests::slow" "test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.30s" >"$T/blocks"
t_stub node 'exit 0'

t_case "the tests get a TMPDIR of their own and a clean run passes"
fresh
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    nothing left in the TMPDIR of cargo test"
t_contains "$(cat "$T/cargo-tmp")" "/cargo-tmp"
t_eq "$(test -d "$(cat "$T/cargo-tmp")" && echo kept)" ""

t_case "a directory the tests leave fails the gate and is named"
fresh
touch "$T/leak"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  nothing left in the TMPDIR of cargo test"
t_contains "$t_out" "tehas-cargo-4242/leaky-7/f"
t_case "after failing tests a leftover is a skip that says why, and the gate fails on the tests"
fresh
touch "$T/leak" "$T/fail"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the workspace's tests"
t_contains "$t_out" "skip  nothing left in the TMPDIR of cargo test (the tests failed"
t_eq "$(grep -c '^FAIL  nothing left' <<<"$t_out")" 0

t_case "a pass says how many tests passed, were ignored and in how many binaries"
fresh
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the workspace's tests (12 passed, 2 ignored, 2 test binaries)"

t_case "cargo test that exits 0 and prints no test result line fails the gate"
fresh
touch "$T/nored"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the workspace's tests"
t_contains "$t_out" 'printed no "test result:" line: no test ran'

t_case "a failing run prints cargo's block and failures list before its step line"
fresh
touch "$T/fail"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "---- tests::slow stdout ----"
t_contains "$t_out" "failures:"
t_eq "$(grep -n '^FAIL  the workspace' <<<"$t_out" | cut -d: -f1)" "$(( $(grep -n '^      test result: FAILED' <<<"$t_out" | head -1 | cut -d: -f1) + 1 ))"

t_case "the block print is capped at 200 lines"
fresh
touch "$T/fail" "$T/big"
t_run "$gate"
t_eq "$(awk '/^FAIL  the workspace/{exit} /^      filler /{n++} END{print n+0}' <<<"$t_out")" 199

t_case "a long TMPDIR on the build's file system: the scratch is held to 48 characters"
fresh
long=$T/a-temporary-directory-of-a-runner-longer-than-the-bound && mkdir -p "$long" "$T/target"
T_ENV=(TMPDIR="$long")
t_run "$gate"
t_eq "$t_rc" 0
t_eq "$(stat -c %d "$long")" "$(stat -c %d "$T/target")"
scratch=$(dirname "$(cat "$T/cargo-tmp")")
t_eq "$([ "${#scratch}" -le 48 ] && echo within || echo "${#scratch}: $scratch")" within

t_case "when no base gives a short scratch the gate stops at once and names the length"
fresh
t_stub mktemp "case \$* in *.tv.*) exit 1 ;; esac; exec $(command -v mktemp) \"\$@\""
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "scratch $long/tmp."
t_contains "$t_out" " is $((${#long} + 15)) characters, over the 48"
t_eq "$(test -e "$T/cargo-tmp" && echo ran)" ""
t_eq "$(ls -A "$long")" ""
T_ENV=() && rm -f "$T/bin/mktemp"
t_done
