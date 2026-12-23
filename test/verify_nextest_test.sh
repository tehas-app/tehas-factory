#!/usr/bin/env bash
# Tests for the order of scripts/verify.sh, its stop at the first failure, and
# the workspace's tests under the pinned cargo-nextest. Each case runs the gate
# in a scratch repository whose steps are stubs.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

tree=$T/tree
g() { git -C "$tree" -c user.name=t -c user.email=t@example.invalid "$@"; }
# A case leaves nothing running for the next one to count: what still runs in
# the tree is ended before a new tree is made, and before the file ends.
sweep() {
  local p pids=() left=()
  mapfile -t pids < <(pgrep -u "$(id -u)")
  for p in "${pids[@]}"; do
    [ "$p" != "$$" ] && [ "$p" != "$BASHPID" ] || continue
    case "$(readlink "/proc/$p/cwd" 2>/dev/null)" in "$tree" | "$tree"/*) left+=("$p") ;; esac
  done
  [ "${#left[@]}" -gt 0 ] || return 0
  kill -KILL "${left[@]}" 2>/dev/null
  for _ in $(seq 50); do
    [ "$(ps -o stat= -p "$(IFS=,; echo "${left[*]}")" 2>/dev/null | grep -cv '^Z')" != 0 ] || return 0
    sleep 0.1
  done
}
fresh() {
  sweep
  rm -rf "$tree" "$T/built"; rm -f "$T"/on.* "$T/ran"
  mkdir -p "$tree/scripts" "$tree/host" && cp "$T_ROOT/scripts/verify.sh" "$tree/scripts/"
  echo 'NEXTEST_VERSION=1.2.3' >"$tree/host/versions.env"
  for s in check-generic check-bash-lines check-test-lines; do printf '#!/usr/bin/env bash\nexit 0\n' >"$tree/scripts/$s.sh"; done
  printf '%s\n' '#!/usr/bin/env bash' 'echo cargo' >"$tree/scripts/select-tests.sh"
  cat >"$tree/scripts/test.sh" <<'EOF'
#!/usr/bin/env bash
echo shell >>"$T/ran"; echo "$TMPDIR" >"$T/shell-tmp"; [ ! -e "$T/on.late" ] || sleep 3; [ ! -e "$T/on.skip" ] || exit 3; [ ! -e "$T/on.slowshell" ] || timeout 61 sleep 60; [ ! -e "$T/on.orphan" ] || (sleep 60 & echo "$!" >"$T/orphan"); [ ! -e "$T/on.kill" ] || kill -KILL 0; [ ! -e "$T/on.shell" ]
EOF
  chmod +x "$tree/scripts/"*.sh
  g init -q -b main && g add -A && g commit -q -m base && g update-ref refs/remotes/origin/main HEAD
  echo note >"$tree/notes.md"
}
gate="cd '$tree' && CARGO_TARGET_DIR='$T/built' TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh"
t_stub node 'exit 0'
cargo_stub=$(cat <<'EOF'
case "$*" in
  "nextest --version") [ -e "$T/on.none" ] || echo "cargo-nextest 1.2.3 (abc 2026-01-01)"; exit 0 ;;
  *--version) exit 0 ;;
esac
echo "$*" >>"$T/ran"
case "$1" in
  fmt) [ ! -e "$T/on.fmt" ] ;;
  nextest)
    [ ! -e "$T/on.slow" ] || { echo "        SLOW [> 60.000s] crate-a tests::hung"; sleep 60; }
    [ ! -e "$T/on.lag" ] || sleep 3
    [ ! -e "$T/on.cargochild" ] || (sleep 60 & echo "$!" >"$T/cargo-orphan")
    [ ! -e "$T/on.empty" ] || exit 0
    [ ! -e "$T/on.zero" ] || { echo "     Summary [   0.000s] 0 tests run: 0 passed, 0 skipped"; exit 0; }
    echo "    Starting 3 tests across 2 binaries (4 tests skipped)"
    echo "        PASS [   7.250s] crate-a tests::slowest"
    echo "        PASS [   0.010s] crate-a tests::quick"
    if [ -e "$T/on.bad" ]; then
      echo "        FAIL [   0.004s] crate-b tests::bad"
      echo "     Summary [   7.300s] 3 tests run: 2 passed, 1 failed, 4 skipped"
      echo "        FAIL [   0.004s] crate-b tests::bad"
      echo "    the words of the failure"
      exit 100
    fi
    [ ! -e "$T/on.notrun" ] || printf '  stderr ---\n\n    SKIPPED a_law: no manager; no place\n'
    echo "     Summary [   7.300s] 3 tests run: 3 passed (1 slow), 4 skipped" ;;
  test)
    case "$*" in *--doc*) [ ! -e "$T/on.nolib" ] || { echo "error: no library targets found in package"; exit 101; }; [ ! -e "$T/on.doc" ] || exit 101 ;; esac
    echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out" ;;
esac
EOF
)
t_stub cargo "$cargo_stub"
at() { grep -n "$1" <<<"$t_out" | head -n 1 | cut -d: -f1; }

t_case "the cheap steps come before the tests"
fresh
t_run "$gate"
t_eq "$t_rc" 0
t_eq "$([ "$(at "the workspace's format")" -lt "$(at "the workspace's lints")" ] && echo yes)" yes
t_eq "$([ "$(at "the workspace's lints")" -lt "$(at "shellcheck and the shell tests")" ] && echo yes)" yes
t_eq "$(head -n 1 "$T/ran" | cut -d' ' -f1)" fmt

t_case "a change stops at the first failure and names what it left out"
fresh && touch "$T/on.fmt"
t_run "$gate --changed"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the workspace's format"
t_contains "$t_out" "note  stopped at the first failure, not run: "
t_contains "$t_out" "the workspace's lints; "
t_contains "$t_out" "the workspace's tests"
t_eq "$(grep -cE '^(nextest|clippy|shell)' "$T/ran")" 0

t_case "the whole gate runs every step after a failure, unless told to stop"
fresh && touch "$T/on.fmt"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "ok    the workspace's tests"
t_lacks "$t_out" "stopped at the first failure"
t_run "export TEHAS_VERIFY_STOP=1; $gate"
t_contains "$t_out" "stopped at the first failure"
t_run "export TEHAS_VERIFY_STOP=0; $gate --changed"
t_lacks "$t_out" "stopped at the first failure"

t_case "a failing shell test ends the workspace's tests beside it"
fresh && touch "$T/on.shell" "$T/on.slow"
SECONDS=0
t_run "$gate --changed"
t_eq "$t_rc" 1
t_eq "$([ "$SECONDS" -lt 45 ] && echo early)" early
t_contains "$t_out" "FAIL  shellcheck and the shell tests of the change"
t_contains "$t_out" "not run: the workspace's tests"
# They run after the workspace's tests, in the same job, so they did not run either.
t_contains "$(grep '^note  stopped' <<<"$t_out")" "the documentation tests"

t_case "a change with no shell test to run is a skip, and the tests beside it run to their end"
fresh && touch "$T/on.skip" "$T/on.lag"
t_run "$gate --changed"
t_eq "$t_rc" 0
t_contains "$t_out" "skip  shellcheck and the shell tests (no test file or shell script among the change)"
t_contains "$t_out" "ok    the workspace's tests"

t_case "a failing workspace test ends the shell tests beside it"
fresh && touch "$T/on.bad" "$T/on.slowshell"
SECONDS=0
t_run "$gate --changed"
t_eq "$t_rc" 1
t_eq "$([ "$SECONDS" -lt 45 ] && echo early)" early
t_contains "$t_out" "FAIL  the workspace's tests"
t_contains "$t_out" "not run: shellcheck and the shell tests of the change"
t_eq "$(pgrep -f "^sleep 60$" -u "$(id -u)" -a | while read -r p _; do readlink "/proc/$p/cwd"; done | grep -cF "$tree")" 0

t_case "a child of a failed step that lost its parent is ended too"
fresh && touch "$T/on.shell" "$T/on.orphan"
t_run "$gate --changed"
t_eq "$t_rc" 1
t_eq "$(ps -o stat= -p "$(cat "$T/orphan")" | grep -v '^Z' | sed 's/.*/alive/')" "" # a zombie is dead

t_case "a first job that ends well does not leave its child behind"
fresh && rm -f "$T/cargo-orphan" && touch "$T/on.cargochild"
t_run "$gate --changed"
t_eq "$t_rc" 0
t_eq "$(ps -o stat= -p "$(cat "$T/cargo-orphan")" | grep -v '^Z' | sed 's/.*/alive/')" "" # a zombie is dead

t_case "a failed shell step takes its orphan with it when the workspace's tests passed first"
fresh && touch "$T/on.late" "$T/on.shell" "$T/on.orphan"
t_run "$gate --changed"
t_eq "$t_rc" 1
t_contains "$t_out" "ok    the workspace's tests"
t_contains "$t_out" "FAIL  shellcheck and the shell tests of the change"
t_eq "$(ps -o stat= -p "$(cat "$T/orphan")" | grep -v '^Z' | sed 's/.*/alive/')" "" # a zombie is dead

t_case "a gate killed with its whole process group takes its jobs with it"
fresh && touch "$T/on.slow" "$T/on.slowshell"
running() { pgrep -f "^sleep 60$" -u "$(id -u)" -a | while read -r p _; do readlink "/proc/$p/cwd"; done | grep -cF "$tree"; }
mkdir -p "$T/tmp"
env -i PATH="$T/bin:$T/deny:$PATH" HOME="$T/home" T="$T" TMPDIR="$T/tmp" TEHAS_VERIFY_MEMORY= setsid bash -c "$gate" >"$T/killed.out" 2>&1 &
gpid=$!
for _ in $(seq 150); do [ "$(running)" = 2 ] && break; sleep 0.1; done
t_eq "$(running)" 2
exec 3>&2 2>/dev/null # bash's notice of the killed job
kill -KILL -- "-$gpid"
wait "$gpid"
exec 2>&3 3>&-
for _ in $(seq 50); do [ "$(running)" = 0 ] && break; sleep 0.1; done
t_eq "$(running)" 0

t_case "a gate ended by TERM keeps its log, with what the tests still running wrote"
fresh && touch "$T/on.slow" && rm -rf "$T/logs" "$T/tmp" && mkdir -p "$T/tmp"
env -i PATH="$T/bin:$T/deny:$PATH" HOME="$T/home" T="$T" TMPDIR="$T/tmp" setsid bash -c "$gate" >/dev/null 2>&1 &
for _ in $(seq 150); do grep -rqs "tests::hung" "$T/tmp" && break; sleep 0.1; done
kill -TERM -- "-$!"
for _ in $(seq 300); do grep -qs "tests::hung" "$T"/logs/*.log && break; sleep 0.1; done
t_contains "$(cat "$T"/logs/*.log 2>&1)" "== cargo: so far, ended by a signal"$'\n'"        SLOW [> 60.000s] crate-a tests::hung"

# cat as the two cases below need it: with on.slowcat it waits before it writes,
# so a log emptied for its second writing stays empty for a while; with on.full
# it fails half way once a log is there, as on a full disk.
cat_stub=$(cat <<'EOF'
[ ! -e "$T/on.slowcat" ] || sleep 0.7
[ ! -e "$T/on.full" ] || [ ! -s "$(find "$T/logs" -name '*.log' 2>/dev/null)" ] || { echo half; exit 1; }
exec /usr/bin/cat "$@"
EOF
)
t_stub cat "$cat_stub"
# Ends a gate by TERM while a test hangs, with the files named in place from
# the TERM on; `empty` is set when its log was seen without a byte in it.
end_by_term() {
  local pid
  fresh && touch "$T/on.slow" && rm -rf "$T/logs" "$T/tmp" && mkdir -p "$T/tmp"
  env -i PATH="$T/bin:$T/deny:$PATH" HOME="$T/home" T="$T" TMPDIR="$T/tmp" setsid bash -c "$gate" >/dev/null 2>&1 &
  pid=$!
  for _ in $(seq 150); do grep -rqs "tests::hung" "$T/tmp" && break; sleep 0.1; done
  touch "$@"
  kill -TERM -- "-$pid"
  empty=
  while kill -0 "$pid" 2>/dev/null; do
    [ -z "$(find "$T/logs" -name '*.log' -empty 2>/dev/null)" ] || empty=1
    sleep 0.1
  done
  wait "$pid"
}

t_case "a reader never finds the log of an ended gate empty"
end_by_term "$T/on.slowcat"
t_eq "$empty" ""
t_contains "$(cat "$T"/logs/*.log 2>&1)" "crate-a tests::hung"

t_case "a second writing of the log that fails leaves the first in place"
end_by_term "$T/on.full"
rm -f "$T/on.full"
t_contains "$(cat "$T"/logs/*.log 2>&1)" "crate-a tests::hung"
t_eq "$(find "$T/logs" -type f | wc -l)" 1
rm -f "$T/bin/cat"

t_case "nextest runs the tests, with the count, the slowest, a law not run and the documentation tests"
fresh && touch "$T/on.notrun"
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the workspace's tests (3 passed, 4 ignored, 2 test binaries)"
t_lacks "$t_out" "unbound variable"
t_contains "$t_out" "note  slow test: 7.250 s crate-a tests::slowest"
t_contains "$t_out" "skip  a_law (no manager; no place)"
t_contains "$t_out" "ok    the documentation tests"
t_contains "$(cat "$T/ran")" "--no-fail-fast"

t_case "a failing nextest run prints the words of the failure before its step line"
fresh && touch "$T/on.bad"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "the words of the failure"
t_eq "$([ "$(at "the words of the failure")" -lt "$(at "^FAIL  the workspace")" ] && echo yes)" yes

t_case "a test that failed runs first the next time, and is forgotten once it passes"
fresh && touch "$T/on.bad"
t_run "$gate --changed"
t_eq "$(cat "$T/built/verify-failed-tests")" "tests::bad"
rm -f "$T/ran" "$T/on.bad"
t_run "$gate --changed"
t_eq "$t_rc" 0
t_contains "$(grep '^nextest' "$T/ran" | head -n 1)" "-E test(=tests::bad)"
t_eq "$(grep -c '^nextest' "$T/ran")" 2
t_eq "$(cat "$T/built/verify-failed-tests")" ""

t_case "a nextest run without its summary fails, and so does a documentation test"
fresh && touch "$T/on.empty"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" 'printed no "Summary" line: no test ran'
fresh && touch "$T/on.doc"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the documentation tests"

t_case "crates that are programs alone have no documentation tests to fail"
fresh && touch "$T/on.nolib"
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "skip  the documentation tests (no library among the crates)"

t_case "a step ended from outside fails the gate, in every mode"
for mode in "" --full --changed; do
  fresh && touch "$T/on.kill"
  t_run "$gate $mode"
  t_eq "$t_rc" 1
  t_contains "$t_out" "ended from outside before it was done"
done
# Killed from outside while the workspace's tests ran on: the gate ends them,
# and the note says what happened, not "the first failure".
fresh && touch "$T/on.kill" "$T/on.slow"
t_run "$gate --changed"
t_eq "$t_rc" 1
t_contains "$t_out" "note  ended from outside, not run: "
t_lacks "$t_out" "stopped at the first failure"

t_case "a whole workspace that ran no test fails, and a stop that is no number is refused"
fresh && touch "$T/on.zero"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "the whole workspace was asked for and no test ran"
t_run "export TEHAS_VERIFY_STOP=yes; $gate"
t_eq "$t_rc" 1
t_contains "$t_out" "TEHAS_VERIFY_STOP is 0 or 1"

t_case "without the pinned nextest cargo test runs them and a note says so; CI refuses"
fresh && touch "$T/on.none"
t_run "unset CI; $gate"
t_eq "$t_rc" 0
t_contains "$t_out" "note  cargo-nextest 1.2.3 is not installed"
t_contains "$t_out" "ok    the workspace's tests (1 passed"
rm -f "$T/ran"
t_run "export CI=1; $gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the test runner (cargo-nextest 1.2.3 is not installed)"
# Red already, so the slow fallback does not run to its end first.
t_contains "$t_out" "skip  the workspace's tests (no pinned test runner, failed above)"
t_lacks "$(cat "$T/ran")" "test --locked"

# A folder of the gate's own right under the mount: this file's scratch may lie
# deeper in the folder of the gate that runs it.
in_memory() { grep -qE '^/dev/shm/\.tv\.[^/]+$' "$T/shell-tmp" && echo yes; }
t_case "the shell tests keep their scratch in memory where there is room, and it is gone after"
fresh
if [ "$(stat -f -c %T /dev/shm 2>/dev/null)" = tmpfs ] && ! awk '$2 == "/dev/shm" && $4 ~ /(^|,)noexec(,|$)/ {f = 1} END {exit !f}' /proc/mounts; then
  t_run "export TEHAS_VERIFY_MEMORY_GB=0; $gate"
  t_eq "$t_rc" 0
  t_eq "$(in_memory)" yes
  t_eq "$([ -e "$(cat "$T/shell-tmp")" ] && echo kept)" ""
fi
t_run "export TEHAS_VERIFY_MEMORY_GB=99999999; $gate"
t_eq "$(in_memory)" ""
t_run "export TEHAS_VERIFY_MEMORY=; $gate"
t_eq "$(in_memory)" ""
t_run "export TEHAS_VERIFY_MEMORY_GB=lots; $gate"
t_eq "$(in_memory)" ""
t_contains "$t_out" "note  TEHAS_VERIFY_MEMORY_GB is not a number (lots): the shell tests keep their scratch on disk"


sweep
t_done
