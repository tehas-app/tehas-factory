#!/usr/bin/env bash
# Tests for what scripts/verify.sh says about a step that ended 0 without
# checking everything it names: the name lint without its list, and the shell
# step whose runner reported a check it did not run. Each case runs the gate in
# a scratch repository whose steps are stubs.
# shellcheck disable=SC2016  # the snippets below are expanded when they run
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

tree=$T/tree
g() { git -C "$tree" -c user.name=t -c user.email=t@example.invalid "$@"; }
fresh() {
  rm -rf "$tree"
  mkdir -p "$tree/scripts" && echo 'print("## Architecture test")' >"$tree/scripts/architecture.py"
  cp "$T_ROOT/scripts/verify.sh" "$T_ROOT/scripts/target-ref.sh" "$tree/scripts/"
  cp "$T_ROOT/scripts/check-generic.sh" "$tree/scripts/"
  for s in check-bash-lines check-test-lines; do printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/$s.sh"; done
  printf '%s\n' '#!/usr/bin/env bash' 'echo "test test/a_test.sh"' >"$tree/scripts/select-tests.sh"
  # The shell suite answers what $T/suite_out holds, so a case can make the
  # runner report checks it did not run.
  cat >"$tree/scripts/test.sh" <<'EOF'
#!/usr/bin/env bash
cat "$T/suite_out" 2>/dev/null
exit 0
EOF
  # The list is gitignored, as it is in the platform checkout, so the gate's
  # tree cannot see it and only its own hash can.
  printf '%s\n' '/scripts/check-generic.names' >"$tree/.gitignore"
  chmod +x "$tree/scripts/"*.sh
  echo one >"$tree/a.txt"
  g init -q -b main
  g add -A
  g commit -q -m base
  g update-ref refs/remotes/origin/main HEAD
}
gate="cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh"
names="cd '$tree' && printf '%s\\n' one-two-three >scripts/check-generic.names"
# shellcheck disable=SC2016  # the stub body is expanded when it runs
t_stub cargo '[ "$1" != test ] || echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"; exit 0'
t_stub node 'exit 0'

t_case "without the list the name lint is a skip line, not ok"
fresh
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "skip  the names in platform files (no names list)"
t_lacks "$t_out" "ok    the names in platform files"

t_case "with the list the name lint is ok"
fresh
t_run "$names"
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    the names in platform files"
t_lacks "$t_out" "skip  the names in platform files"

t_case "a hit in the list still fails the step"
fresh
t_run "$names && printf '%s\n' 'the name one-two-three is here' >'$tree/a.txt'"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  the names in platform files"
t_contains "$t_out" "a.txt:1:"

t_case "a runner that skipped a check makes the shell step a skip line"
fresh
printf '%s\n' "test.sh: failed checks (0), not run (1)" "SKIPPED: shellcheck is not installed" >"$T/suite_out"
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "skip  shellcheck and the shell tests (shellcheck is not installed)"
t_lacks "$t_out" "ok    shellcheck and the shell tests"

t_case "two skipped checks are named in one line"
fresh
printf '%s\n' "SKIPPED: shellcheck is not installed" "SKIPPED: something else" >"$T/suite_out"
t_run "$gate"
t_contains "$t_out" "skip  shellcheck and the shell tests (shellcheck is not installed, something else)"

t_case "a run that ran every check is ok"
fresh
printf '%s\n' "test.sh: 3 cases, 0 failed" >"$T/suite_out"
t_run "$gate"
t_eq "$t_rc" 0
t_contains "$t_out" "ok    shellcheck and the shell tests"
t_lacks "$t_out" "skip  shellcheck"

t_case "a failing shell step is still a failure, not a skip"
fresh
cat >"$tree/scripts/test.sh" <<'EOF'
#!/usr/bin/env bash
echo "test.sh: failed checks (1), not run (1)"
echo "SKIPPED: shellcheck is not installed"
echo "FAILED: test/a_test.sh: a case that did not pass"
exit 1
EOF
chmod +x "$tree/scripts/test.sh"
t_run "$gate"
t_eq "$t_rc" 1
t_contains "$t_out" "FAIL  shellcheck and the shell tests"

# The order the two test jobs ran in, from stubs that write it down. With
# $T/side, the workspace's job ends only once the shell job has written, or
# after 20 seconds: side by side, the shell line comes before cargo-end.
order() {
  t_stub cargo '[ "$1" = test ] || exit 0; echo cargo >>"$T/order"
for _ in $(seq 200); do [ -e "$T/side" ] && ! grep -qx shell "$T/order" || break; sleep 0.1; done
echo "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out"; echo cargo-end >>"$T/order"; exit '"${1:-0}"
  fresh
  printf '%s\n' '#!/usr/bin/env bash' 'echo shell >>"$T/order"' >"$tree/scripts/test.sh"
  rm -f "$T/order" "$T/side"
}

t_case "under 4 processors the shell tests start after the workspace's"
order
t_run "TEHAS_VERIFY_CPUS=2 && export TEHAS_VERIFY_CPUS && $gate"
t_eq "$t_rc" 0
t_eq "$(tr '\n' ' ' <"$T/order")" "cargo cargo-end shell "

t_case "from 4 processors the two run side by side"
order
touch "$T/side"
t_run "TEHAS_VERIFY_CPUS=4 && export TEHAS_VERIFY_CPUS && $gate"
t_eq "$t_rc" 0
t_eq "$(grep -cx shell "$T/order")" 1
t_eq "$(tail -n 1 "$T/order")" cargo-end

t_case "a cgroup quota of this run's own cgroup counts, not only the host's CPUs"
order
group=$(sed -n 's/^0:://p' /proc/self/cgroup)
mkdir -p "$T/cg$group" && echo "150000 100000" >"$T/cg$group/cpu.max"
t_run "TEHAS_VERIFY_CGROUP='$T/cg' && export TEHAS_VERIFY_CGROUP && $gate"
t_eq "$t_rc" 0
t_eq "$(tr '\n' ' ' <"$T/order")" "cargo cargo-end shell "

t_case "a count that is not a number is a note, and the processors are counted"
order
t_run "TEHAS_VERIFY_CPUS=two && export TEHAS_VERIFY_CPUS && $gate"
t_eq "$t_rc" 0
t_contains "$t_out" "TEHAS_VERIFY_CPUS is not a number (two)"

t_case "under 4 processors a run that stops leaves the shell tests out after a failure"
order 1
t_run "TEHAS_VERIFY_CPUS=2 TEHAS_VERIFY_STOP=1 && export TEHAS_VERIFY_CPUS TEHAS_VERIFY_STOP && $gate"
t_eq "$t_rc" 1
t_eq "$(tr '\n' ' ' <"$T/order")" "cargo cargo-end "
t_contains "$t_out" "not run: shellcheck and the shell tests"

t_done
