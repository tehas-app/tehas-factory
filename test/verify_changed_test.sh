#!/usr/bin/env bash
# Tests for the shell step of scripts/verify.sh --changed: a change whose paths
# hold no test file and nothing to lint is a skip line, never an "ok", and the
# change is measured from the branch the work targets. Each case runs the gate
# in a scratch repository whose steps are stubs.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

tree=$T/tree
g() { git -C "$tree" -c user.name=t -c user.email=t@example.invalid "$@"; }
fresh() { # the exit status of the stub test.sh
  rm -rf "$tree" "$T/test-args"
  mkdir -p "$tree/scripts" && echo 'print("## Architecture test")' >"$tree/scripts/architecture.py"
  cp "$T_ROOT/scripts/verify.sh" "$T_ROOT/scripts/target-ref.sh" "$tree/scripts/"
  for s in check-generic check-bash-lines check-test-lines select-tests; do printf '%s\n' '#!/usr/bin/env bash' 'exit 0' >"$tree/scripts/$s.sh"; done
  printf '%s\n' '#!/usr/bin/env bash' "echo \"\$*\" >'$T/test-args'" "exit $1" >"$tree/scripts/test.sh"
  chmod +x "$tree/scripts/"*.sh
  g init -q -b main && g add -A && g commit -q -m base && g update-ref refs/remotes/origin/main HEAD
}
gate="cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh --changed"
t_stub cargo 'exit 0'
t_stub node 'exit 0'

t_case "paths with nothing to test or lint are a skip line, not ok"
fresh 3 && echo note >"$tree/notes.md"
t_run "$gate"; t_eq "$t_rc" 0; t_eq "$(cat "$T/test-args")" "notes.md"
t_contains "$t_out" "skip  shellcheck and the shell tests (no test file or shell script among the change)"; t_lacks "$t_out" "ok    shellcheck"

t_case "a change with no path to give is a skip line and runs no test"
fresh 0; echo gone >"$tree/gone.md" && g add -A && g commit -q -m gone && g update-ref refs/remotes/origin/main HEAD && g rm -q gone.md && g commit -q -m work
t_run "$gate"; t_eq "$t_rc" 0; t_eq "$(test -e "$T/test-args" && echo ran)" ""; t_contains "$t_out" "skip  shellcheck and the shell tests (no test file or shell script among the change)"

t_case "paths that ran a check are ok"
fresh 0 && echo note >"$tree/notes.md"
t_run "$gate"; t_eq "$t_rc" 0
t_contains "$t_out" "ok    shellcheck and the shell tests of the change"; t_lacks "$t_out" "skip  shellcheck"

t_case "a failed check fails the gate"
fresh 1 && echo note >"$tree/notes.md"
t_run "$gate"; t_eq "$t_rc" 1; t_contains "$t_out" "FAIL  shellcheck and the shell tests of the change"

t_case "a branch off a second base measures from that base, or from TEHAS_VERIFY_BASE; with the work in the base already it chooses no test, and is refused where TEHAS_VERIFY_REFUSE_EMPTY=1 asks; a change not yet committed is the change"
fresh 0
echo a >"$tree/a.md" && g add -A && g commit -q -m second && g update-ref refs/remotes/origin/release/x HEAD
echo b >"$tree/b.md" && g add -A && g commit -q -m work
t_run "$gate"; t_eq "$(cat "$T/test-args")" "b.md"; t_contains "$t_out" "on origin/release/x"
t_run "export TEHAS_VERIFY_BASE=origin/main; $gate"; t_eq "$(cat "$T/test-args")" "a.md b.md"
rm "$T/test-args"; t_run "export TEHAS_VERIFY_BASE=HEAD; $gate"; t_eq "$t_rc:$(test -e "$T/test-args" && echo ran)" 0:; t_contains "$t_out" "skip  the tests of the change (nothing differs from the merge base with HEAD;"; t_run "export TEHAS_VERIFY_BASE=HEAD TEHAS_VERIFY_REFUSE_EMPTY=1; $gate"; t_eq "$t_rc:$(test -e "$T/test-args" && echo ran)" 1:; t_contains "$t_out" "FAIL  the change: the work is already in HEAD: nothing differs from the merge base with it, so there is nothing to compare"
g update-ref refs/remotes/origin/release/x HEAD && g checkout -q HEAD~1; t_run "export TEHAS_VERIFY_REFUSE_EMPTY=1; $gate"; t_eq "$t_rc:$(test -e "$T/test-args" && echo ran)" 1:; t_contains "$t_out" "FAIL  the change: the work is already in origin/release/x"
echo note >"$tree/notes.md"; t_run "export TEHAS_VERIFY_BASE=HEAD; $gate"; t_eq "$t_rc:$(cat "$T/test-args")" 0:notes.md

t_case "lean's run at its base, a worktree of the base where nothing differs, is green after a head red for a reason of its own, never refused"
fresh 0; printf '%s\n' '#!/usr/bin/env bash' 'exit 1' >"$tree/scripts/test.sh"; g commit -q -am red; t_run "$gate"; t_eq "$t_rc" 1; t_contains "$t_out" "FAIL  shellcheck and the shell tests of the change"
g worktree add -q --detach "$tree/.worktrees/lean-1-baseline-base" origin/main; t_run "cd '$tree/.worktrees/lean-1-baseline-base' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh --changed"; t_eq "$t_rc" 0; t_lacks "$t_out" "FAIL"

t_case "a file that moved, its name not ASCII, is the change in both places"
fresh 0; mkdir "$tree/a" "$tree/b"; echo x >"$tree/a/ä.rs"; printf '%s\n' '#!/usr/bin/env bash' "echo \"\$*\" >'$T/sel-args'" >"$tree/scripts/select-tests.sh"; g add -A; g commit -q -m a; g update-ref refs/remotes/origin/main HEAD; g mv a/ä.rs b/ä.rs; g commit -q -m moved
t_run "$gate"; t_eq "$t_rc:$(cat "$T/sel-args")" "0:a/ä.rs b/ä.rs"

t_case "nothing to check in a run that is no --changed one still fails"
fresh 3 && t_run "cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh"
t_eq "$t_rc" 1; t_contains "$t_out" "FAIL  shellcheck and the shell tests"

# The real script over a standard of one check, R1's /api/ at 0: no network.
std() { cp "$T_ROOT/scripts/architecture.py" "$tree/scripts/" && mkdir -p "$tree/src" && printf '[standard]\nurl = "https://github.com/tehas-app/tehas-standard"\nversion = "%s"\n' "$1" >"$tree/tehas.toml" && printf '%s\n' 'version = 1' '[[check]]' 'id = "routes"' 'rule = "R1"' 'what = "no route"' "pattern = '/api/'" 'files = ["src/**"]' 'max = 0' >"$tree/architecture.toml" && echo 'fn a() {}' >"$tree/src/a.rs" && g add -A && g commit -q -m std && g update-ref refs/remotes/origin/main HEAD; }
arch() { local m w=FAIL r=$1; [ "$1" = 1 ] || w="ok  "; [ "$1" != s ] || w=skip r=0; for m in --changed ''; do t_run "export ${3:-T_X=}; cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh $m"; [ -z "$m" ] || t_eq "$t_rc" "$r"; t_contains "$t_out" "$w  the architecture test (scripts/architecture.py)"; t_contains "$t_out" "$2"; done; } # rc words [environment]: --changed and the whole run
t_case "the architecture test passes a clean change"; fresh 0 && std v2 && echo note >"$tree/notes.md" && arch 0 "ok    the architecture test"
t_case "a planted breach, untracked yet, fails the architecture test"; fresh 0 && std v2 && echo 'call("/api/x")' >"$tree/src/b.rs" && arch 1 "routes (R1): 1 places, 0 allowed"
t_case "a base that is not here fails the architecture test, never passes it"; fresh 0 && std v2 && arch 1 "no merge base of HEAD with origin/gone here" TEHAS_VERIFY_BASE=origin/gone
t_case "a standard neither fetched nor cached fails the architecture test"; fresh 0 && std std5 && echo note >"$tree/notes.md" && arch 1 "cannot read the line's head" "XDG_CACHE_HOME='$T/c' TEHAS_STANDARD_FROM='$T/none'"
t_case "a tree without the script fails the architecture test"; fresh 0 && rm "$tree/scripts/architecture.py" && arch 1 "can't open file"
t_case "a fetch of the standard that hangs ends at its bound and fails"; fresh 0 && std std5 && echo note >"$tree/notes.md" && arch 1 "did not end within 2 s: the fetch of the standard hangs" "XDG_CACHE_HOME='$T/c2' TEHAS_VERIFY_STANDARD_SECONDS=2 TEHAS_STANDARD_FROM=ssh://h/r GIT_SSH_VARIANT=simple GIT_SSH_COMMAND='sleep 20;:'"
t_case "a run at a cached standard passes, says so on a note line, and is not kept"; fresh 0 && printf '%s\n' 'print("## Architecture test")' 'print("Warning: s could not be reached; the checks ran at the last resolution of v4, cached at c.")' >"$tree/scripts/architecture.py" && arch 0 $'ok    the architecture test (scripts/architecture.py)\nnote  Warning: s could not be reached; the checks ran at the last resolution of v4'
t_run "cd '$tree' && TEHAS_VERIFY_LOGS='$T/logs' scripts/verify.sh --changed && scripts/verify.sh --changed"; t_eq "$t_rc" 0; t_lacks "$t_out" "this tree passed already"
t_case "the architecture test's base is the merge base, not HEAD"; fresh 0 && printf '%s\n' 'import sys' 'print("## Architecture test", sys.argv[1:])' 'sys.exit(1)' >"$tree/scripts/architecture.py" && g commit -q -am ahead && arch 1 "'--base', '$(g rev-parse origin/main)'"
t_case "a tree that names no enforced standard is a skip line, and fails in CI and with --full"; fresh 0 && cp "$T_ROOT/scripts/architecture.py" "$tree/scripts/" && arch s "skip  the architecture test (scripts/architecture.py) (the repository names no standard it enforces)"
for m in "CI=1 scripts/verify.sh --changed" "scripts/verify.sh --full"; do t_run "cd '$tree' && TEHAS_VERIFY_FRESH=1 TEHAS_VERIFY_STOP=0 TEHAS_VERIFY_LOGS='$T/logs' $m"; t_eq "$t_rc" 1; t_contains "$t_out" $'FAIL  the architecture test (scripts/architecture.py)\n'; t_contains "$t_out" "names no standard it enforces: in CI and with --full that fails"; done
t_case "a limit that is no whole number of seconds from 1 to 99999, or empty, fails before the test runs"; for v in 0 infinity --help 1.5 100000 ''; do fresh 0 && arch 1 "TEHAS_VERIFY_STANDARD_SECONDS is a whole number of seconds from 1 to 99999, not '$v'" "TEHAS_VERIFY_STANDARD_SECONDS=$v"; done
t_case "a limit in digits that are not ASCII fails before the test runs, in a UTF-8 locale too"; fresh 0 && arch 1 "seconds from 1 to 99999, not '1١'" "LC_ALL=en_US.UTF-8 TEHAS_VERIFY_STANDARD_SECONDS=1١"
t_case "an emptied script, one that prints nothing, or a heading that is not a whole line fails the architecture test"; for b in '' 'import sys' 'print("## Architecture test, in part")' 'print(" ## Architecture test")'; do fresh 0 && printf '%s' "$b" >"$tree/scripts/architecture.py" && arch 1 "ended 0 without its heading, '## Architecture test'"; done
t_case "a kept pass is replayed only once the architecture test passed again, not at a cached standard, nor once the standard moved"; rm -f "$T/moved" "$T/stale"; fresh 0 && printf '%s\n' 'import os, sys' 'print("## Architecture test")' "os.path.exists('$T/stale') and print('Warning: s could not be reached; the checks ran at the last resolution of v4, cached at c.')" "sys.exit(os.path.exists('$T/moved'))" >"$tree/scripts/architecture.py"
t_run "export TEHAS_VERIFY_LOGS='$T/logs'; cd '$tree' && scripts/verify.sh --changed && touch '$T/stale' && scripts/verify.sh --changed"; t_eq "$t_rc" 0; t_contains "$t_out" "note  Warning: s could not be reached"; t_lacks "$t_out" "this tree passed already"
t_run "export TEHAS_VERIFY_LOGS='$T/logs'; cd '$tree' && rm '$T/stale' && scripts/verify.sh --changed"; t_eq "$t_rc" 0; t_contains "$t_out" "this tree passed already"
t_run "export TEHAS_VERIFY_LOGS='$T/logs'; cd '$tree' && touch '$T/moved' && scripts/verify.sh --changed"; t_eq "$t_rc" 1; t_contains "$t_out" "FAIL  the architecture test"; t_lacks "$t_out" "this tree passed already"

t_done
