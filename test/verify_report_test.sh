#!/usr/bin/env bash
# Tests for what the front page's steps print when they fail: the gate must
# name the failing test on its own output, not only the last forty lines of
# node's output (#2532). Each case runs the gate in a scratch repository
# whose steps are stubs, as the other verify tests do.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

tree=$T/tree
g() { git -C "$tree" -c user.name=t -c user.email=t@example.invalid "$@"; }
fresh() {
  rm -rf "$tree" "$T/logs"
  mkdir -p "$tree/scripts"
  cp "$T_ROOT/scripts/verify.sh" "$tree/scripts/"
  printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/check-generic.sh"
  printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/check-bash-lines.sh"
  printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/check-test-lines.sh"
  printf '%s\n' '#!/usr/bin/env bash' 'echo "test test/a_test.sh"' >"$tree/scripts/select-tests.sh"
  printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/test.sh"
  chmod +x "$tree/scripts/"*.sh
  echo one >"$tree/a.txt"
  g init -q -b main
  g add -A
  g commit -q -m base
  g update-ref refs/remotes/origin/main HEAD
}
gate="cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh"
# shellcheck disable=SC2016
t_stub cargo '[ "$1" != test ] || echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"; exit 0'

t_case "a failing spec run names the test its own tail cuts off"
fresh
# shellcheck disable=SC2016
t_stub node 'echo "✔ a filler"
echo "✖ the brick wall keeps its answer (1.0ms)"
for i in $(seq 1 60); do echo "  at deep.frame($i)"; done
echo "ℹ tests 2"
echo "ℹ pass 1"
echo "ℹ fail 1"
echo
echo "✖ failing tests:"
echo
echo "test at test/holder_test.mjs:7:1"
echo "✖ the brick wall keeps its answer (1.0ms)"
for i in $(seq 1 60); do echo "  at deeper.frame($i)"; done
exit 1'
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the front page's tests"
t_contains "$t_out" "the brick wall keeps its answer"
t_contains "$t_out" "ℹ fail 1"
t_lacks "$t_out" "deep.frame(1)"

t_case "a file that dies at import names the file its own tail cuts off"
fresh
# shellcheck disable=SC2016
t_stub node 'echo "✖ test/brick_wall_test.mjs (2.0ms)"
echo "ℹ tests 208"
echo "ℹ pass 207"
echo "ℹ fail 1"
for i in $(seq 1 80); do echo "    at something.deep($i)"; done
exit 1'
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the front page's tests"
t_contains "$t_out" "✖ test/brick_wall_test.mjs"

t_case "a failing tap run names the test its own tail cuts off"
fresh
# shellcheck disable=SC2016
t_stub node 'echo "not ok 1 - the brick wall keeps its answer"
echo "  ---"
echo "  failureType: testCodeFailure"
echo "  a tap diagnostic marker"
for i in $(seq 1 60); do echo "ok $i - filler"; done
echo "# tests 61"
echo "# pass 60"
echo "# fail 1"
exit 1'
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the front page's tests"
t_contains "$t_out" "the brick wall keeps its answer"
t_contains "$t_out" "# fail 1"
t_lacks "$t_out" "a tap diagnostic marker"

t_done
