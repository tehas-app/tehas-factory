#!/usr/bin/env bash
# The gate of this repository: what must pass before a change is proposed.
#
#   scripts/verify.sh          the lint for the names of particular
#                              installations and private addresses, the
#                              ceilings on bash lines and on the shell
#                              of test/, the architecture test of the
#                              standard, the workspace's format (rustfmt),
#                              the fuzz workspace's lock against its
#                              manifests (metadata only), the lints (clippy),
#                              the build of tehas-core without the parsers
#                              feature, then shellcheck, every shell test
#                              and the tests of the cargo workspace
#                              and, where node is installed,
#                              the tests of the front page and a plugin's
#                              view in headless Chromium, a skip line
#                              where no Chromium is found
#   scripts/verify.sh --full   the above, and the front page's tests even
#                              where node is missing, and a missing rustfmt
#                              or clippy a failure rather than a skip
#   scripts/verify.sh --changed  only what the change since the merge base with
#                              the branch the work targets can affect,
#                              uncommitted and untracked
#                              files included: the name lint, the ceilings,
#                              the architecture test, format and lints, then the checks
#                              scripts/select-tests.sh names, the tests of
#                              only the crates the change can affect among
#                              them. It stops at the first step that fails.
#                              The gate a developer runs while working. When
#                              the selection
#                              needs everything, or there is no merge base, it
#                              runs the steps of scripts/verify.sh, and still
#                              stops at the first that fails.
#   scripts/verify.sh --light  --changed with the light selection of
#                              scripts/select-tests.sh --light: the tests of
#                              only the crates a file changed in, the shell
#                              tests only that the change names (a front page
#                              file's directory as --changed), and a path no
#                              test names no test at all, the other steps
#                              alone; the gate's own files still the full gate.
#                              The lean driver runs it as verify.full
#                              (.pi/work.json) on a cycle's work when the
#                              builder finishes, before the pull request; the
#                              builder never runs verify.sh. The pull
#                              request's checks, the batches and the runs
#                              after the merge run the rest.
#
# The steps run by cost, the cheapest first. A run that stops at a failure
# says on a "note" line which steps it left out; the other modes run every
# step, so that one run names every fault. TEHAS_VERIFY_STOP=1 makes any mode
# stop at the first failure, TEHAS_VERIFY_STOP=0 makes none.
#
# The branch the work targets is what scripts/target-ref.sh says:
# TEHAS_VERIFY_BASE when it is set, else one of the local refs of origin.
# A file that moved is the change in both places. When nothing differs from
# the merge base with that branch and nothing is untracked, --changed chooses
# no test, says so on a skip line, and runs the other steps. With
# TEHAS_VERIFY_REFUSE_EMPTY=1 it refuses such a run, and fails: the work is in
# the base already, as when the base is HEAD, holds HEAD, or took a pull
# request's head by a fast forward, so a pass would check nothing. CI sets it
# for a pull request (.github/workflows/verify.yml), and a person may. Lean
# must not: where its full tier (--light) goes red at the head, it runs that
# tier again at its base, where nothing differs, and takes a red there for a
# red the head did not make, whatever failed (trail-openers/pi-rukas#3263);
# its roster runs at the base too. A change not yet committed is the change.
# Every mode runs the architecture test (scripts/architecture.py) with --base
# the merge base with that branch, on the files git would commit now, untracked
# ones included. No merge base fails that step, and so does a standard the
# script can neither fetch nor find in its cache: a check that could not look
# is never a pass. Nor does a fetch that hangs pass: the step ends at
# TEHAS_VERIFY_STANDARD_SECONDS (120 when unset) and fails, and a limit that is
# no whole number from 1 to 99999 in ASCII digits, empty included, fails the
# step before it runs. A pass wants the script's own heading, `## Architecture
# test`, as a whole line: an emptied script, or one that prints nothing, fails.
# A tree that names no standard it enforces is a skip line, and a failure in CI
# and with --full. A run at the cache's last resolution, the standard unreachable, passes with the script's
# warning on a note line under the step, and such a pass is not kept. A kept
# pass is replayed only once the architecture test passed again: the standard
# can move while the tree stands still.
#
# Needs bash, git, jq, ps, shellcheck and cargo; --full also needs node. Without
# cargo the gate fails, fast or full: the dispatcher's rules are Rust tests. A
# missing node is a "skip" line in the fast gate and a failure in the full one;
# rustfmt and clippy, which not every toolchain holds, are "skip" lines
# except in CI and with --full, where they fail. A step that checked less
# than it names is a "skip" line too: the name lint without
# scripts/check-generic.names, and the shell step whose runner reported a
# check it did not run. The line of the name lint says what it did not check
# by its own name, `the names in platform files`. No
# network, no sandbox image, no product checkout: except that cargo fetches the
# workspace's crates the first time it builds it, and the architecture test
# fetches the public standard's line once per run (python3 runs it). The workspace's tests run at
# the same time as the shell tests; each step's output is printed in the order
# below. They run with cargo nextest, every test of every program in one pool,
# where its version is the NEXTEST_VERSION of host/versions.env, and their
# documentation tests, which nextest does not run, in a step of their own.
# With another nextest or none, cargo test runs them, one program after the
# other, and a "note" line says so; in CI that fails. RUST_TEST_THREADS bounds
# the pool as it bounds cargo test. nextest ends a test that hangs
# (console/.config/nextest.toml), later by TEHAS_TEST_SPEED when it is above
# 1. In a run that stops, the tests that failed in the last run on this build
# directory run first. Every test over 30 s is named, slowest first: the 20
# slowest, then a count of the rest.
# The shell tests keep their scratch in memory where /dev/shm has the room.
# Prints one line per step. The workspace's tests get an empty TMPDIR
# of their own, and anything they leave in it fails the gate: a test makes
# its directories with tehas_core::testdir::TestDir, which removes them.
# Their line counts the tests that passed, and a run of them that ran no test
# fails. A law this host cannot run, which says SKIPPED <law>: <reason> and
# whose words console/.config/nextest.toml lets through, has a "skip" line of
# its own after it. TEHAS_USER_UNITS_REQUIRED=1 makes the laws that need this
# user's service manager fail there instead.
# The last step holds that git sees the same changed and untracked files in the
# checkout as when the run began, and names each that is new or gone. It cannot
# know who made one: a person at work in the same checkout reads the same there.
#
# Every run keeps the whole output of its steps in a log of its own,
# $TEHAS_VERIFY_LOGS/<mode>-<UTC time>-<pid>.log (default
# ${TMPDIR:-/tmp}/tehas-verify; the newest 20 are kept), and a run that failed
# names it on its last line, "log: <path>": a failure's lines show the tail of
# a step, and a failing run of the workspace's tests its per-test blocks and
# failures list as well, capped at 200 lines. A run ended by INT, TERM or HUP
# keeps its log too, with what the steps still running wrote so far.
#
# It needs bash 5.1 or newer: the side by side steps are waited for with
# wait -n -p. The runners and the hosts have 5.2 or 5.3.
#
# Exit: 0 everything passed, 1 a step failed, 64 a word it does not take; no
# step has run then.
set -uo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root" || exit 1
failed=0
full=0
changed=0
light=0
stop=0
case "$#:${1:-}" in
  0: | 1:) ;;
  1:--full) full=1 ;;
  1:--changed) changed=1 stop=1 ;;
  1:--light) changed=1 light=1 stop=1 ;;
  *)
    echo "verify.sh: takes one of --full, --changed and --light, or no word, not: $*" >&2
    exit 64
    ;;
esac
stop=${TEHAS_VERIFY_STOP:-$stop}
# The strict modes, CI and --full, fail what the others skip.
strict=$full
[ -n "${CI:-}" ] && strict=1
[[ $stop == [01] ]] || {
  echo "verify.sh: TEHAS_VERIFY_STOP is 0 or 1, not $stop" >&2
  exit 1
}

tmp=$(mktemp -d) || exit 1
# The tests' scratch: on the file system of the cargo build when /tmp is
# another (a tmpfs runner), so the tests link the built programs and never
# copy them: under $HOME, or beside the build, whichever is on its file
# system with a path short enough for the 108 bytes of a socket's path.
# The whole candidate must fit, not the base alone: the shell tests append
# their tail, the socks join and the door socket, so a candidate over 48
# gives its room back and the next base is tried. The bound holds on every
# road: a temporary directory over it, a long TMPDIR on the build's file
# system among them, is left for /tmp, then $HOME, then beside the build,
# on any file system, and when none of them fits the gate stops here and
# names the length rather than let the socket laws fail one by one.
work=$tmp
built=${CARGO_TARGET_DIR:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)/console/target}
pick() { # same-file-system-only base...: work is the first candidate that fits
  local same=$1 base cand
  shift
  for base; do
    [ -n "$base" ] && [ "${#base}" -le 40 ] && [ -w "$base" ] || continue
    [ "$same" = 0 ] || [ "$(stat -c %d "$base")" = "$(stat -c %d "$built")" ] || continue
    cand=$(mktemp -d "$base/.tv.XXXXXX") || continue
    if [ "${#cand}" -le 48 ]; then work=$cand; return 0; fi
    rmdir "$cand"
  done
  return 1
}
if mkdir -p "$built" 2>/dev/null && [ "$(stat -c %d "$tmp")" != "$(stat -c %d "$built")" ]; then
  pick 1 "${HOME:-}" "$(dirname "$built")"
fi
[ "${#work}" -le 48 ] || pick 0 /tmp "${HOME:-}" "$(dirname "$built")" || {
  echo "verify.sh: the tests' scratch $tmp is ${#tmp} characters, over the 48 a socket's path leaves it, and neither /tmp, HOME nor the build's directory gives a shorter one: set a shorter TMPDIR" >&2
  rm -rf "$tmp"
  exit 1
}
# The two long steps run side by side, each in a process group of its own, so
# that one that failed can end the other, and an interrupt ends both.
# The jobs not yet waited for are the roots of the walk below; a job's group
# is kept until it is empty.
groups=() roots=()
ended_here=0
# A job's processes, down to the last child: a test under timeout or nextest
# has a process group of its own, which a signal to the job's never reaches.
# The roots are the jobs', or the ones named.
job_pids() {
  ps -eo pid=,ppid= | awk -v roots="${*:-${roots[*]}}" '
    {kids[$2] = kids[$2] " " $1}
    function walk(p, n, k, i) {print p; n = split(kids[p], k, " "); for (i = 1; i <= n; i++) walk(k[i])}
    END {n = split(roots, r, " "); for (i = 1; i <= n; i++) walk(r[i])}'
}
signal_jobs() { # signal: the groups too, for a child whose parent is gone
  local g
  mapfile -t -O "${#pids[@]}" pids < <(job_pids)
  for g in "${groups[@]}"; do kill "-$1" -- "-$g" 2>/dev/null; done
  [ "${#pids[@]}" = 0 ] || kill "-$1" "${pids[@]}" 2>/dev/null
}
jobs_live() { # whether one of the pids or of their groups still runs
  ps -eo pid=,pgid=,stat= | awk -v pids="${pids[*]}" -v groups="${groups[*]}" '
    BEGIN {n = split(pids, p, " "); for (i = 1; i <= n; i++) a[p[i]]; n = split(groups, g, " "); for (i = 1; i <= n; i++) b[g[i]]}
    $3 !~ /^Z/ && ($1 in a || $2 in b) {live = 1}
    END {exit !live}'
}
end_groups() {
  local pids=() until=$((SECONDS + 20))
  # A second signal must not cut the cleanup short.
  trap '' INT TERM HUP
  ended_here=1
  [ "${#groups[@]}" -gt 0 ] || return 0
  signal_jobs TERM
  # nextest gives its tests ten seconds after a TERM before it kills them.
  while jobs_live; do
    if [ "$SECONDS" -ge "$until" ]; then
      signal_jobs KILL
      break
    fi
    sleep 0.2
  done
  trap 'signalled=1 keep_log; end_groups; wait; signalled=1 keep_log; exit 130' INT TERM HUP
}
# A job waited for: its id may be another process's from here on, so the walk
# no longer starts from it, and its group goes once nothing is left in it (an
# id stays taken while a group of that number has a process).
reaped() {
  local x keep=()
  for x in "${roots[@]}"; do [ "$x" = "$1" ] || keep+=("$x"); done
  roots=("${keep[@]}")
  ps -eo pgid= | awk -v g="$1" '$1 == g {f = 1} END {exit !f}' && return 0
  keep=()
  for x in "${groups[@]}"; do [ "$x" = "$1" ] || keep+=("$x"); done
  groups=("${keep[@]}")
}
# The log of the run, kept before the exit removes $tmp. On a signal, what
# the steps still running wrote so far goes after it, named so; it is kept
# before they are ended too, since that can take longer than a cancelled CI
# job waits before it kills.
keep_log() {
  local f again=${log:+1} whole=1
  logs=${TEHAS_VERIFY_LOGS:-${TMPDIR:-/tmp}/tehas-verify}
  log=${log:-$logs/${mode:-plain}-$(date -u +%Y%m%dT%H%M%SZ)-$$.log}
  mkdir -p "$logs" || return
  {
    [ ! -e "$tmp/log" ] || cat "$tmp/log" || whole=
    [ -z "${signalled:-}" ] || for f in shell cargo doc; do
      [ ! -e "$tmp/$f" ] || { echo "== $f: so far, ended by a signal" && cat "$tmp/$f"; } || whole=
    done
  } >"$log.new" || return
  # Moved into place whole, so a reader never finds the log empty between two
  # writings. One cut short, by a full disk say, takes no earlier log's place.
  # Nor does one with nothing in it.
  if { [ -z "$whole" ] || [ ! -s "$log.new" ]; } && [ -s "$log" ]; then
    rm -f "$log.new"
    echo "the second writing of the log failed; the first stays: $log" >&2
    return 1
  elif [ -z "$whole" ] && [ ! -s "$log.new" ]; then
    rm -f "$log.new"
    echo "the log could not be written, none is kept: $log" >&2
    return 1
  fi
  mv -f "$log.new" "$log" || return
  find "$logs" -maxdepth 1 \( -name '*.log' -o -name '*.log.new' \) -printf '%T@ %p\n' | sort -rn | tail -n +21 | cut -d' ' -f2- | xargs -r rm -f
  [ -n "$again" ] || [ "$failed${signalled:-}" = 0 ] || echo "log: $log"
}
memory='' log=''
# Only the gate itself cleans up. A signal to the whole group can find a child
# between its fork and the moment bash takes this trap from it, and the child
# then runs it while the gate still needs $tmp for its log. Ask with (( )):
# in such a child bash 5.3 said yes to [ "$BASHPID" = "$$" ] too.
trap 'if ((BASHPID == $$)); then rm -rf "$tmp" ${memory:+"$memory"}; [ "$work" = "$tmp" ] || rm -rf "$work"; fi' EXIT
trap 'signalled=1 keep_log; end_groups; wait; signalled=1 keep_log; exit 130' INT TERM HUP
mode=${1:-}
mode=${mode#--}
mode=${mode:-plain}

base_ref=$(scripts/target-ref.sh)
# --changed: the paths the change touched, before a kept pass can answer for
# them. -z, for git quotes a name that is not ASCII; --no-renames, for a moved
# file changed the place it left too.
touched=()
base=$(git merge-base HEAD "$base_ref" 2>/dev/null)
if [ "$changed" = 1 ] && [ -n "$base" ]; then
  mapfile -t -d '' touched < <({ git diff --name-only --no-renames -z "$base" && git ls-files -z --others --exclude-standard; } | sort -zu)
  if [ "${#touched[@]}" = 0 ] && [ "${TEHAS_VERIFY_REFUSE_EMPTY:-}" = 1 ]; then
    echo "FAIL  the change: the work is already in $base_ref: nothing differs from the merge base with it, so there is nothing to compare"
    exit 1
  fi
fi

# A tree that passed is not checked again: the same files, tracked or not, in
# the same mode, from the same merge base, with the same tools; all but the
# architecture test, which runs again before a kept pass is replayed.
# git add -A does not see the names list, which .gitignore keeps out of the
# tree, nor CI, so both are hashed here: a pass made without the list is not
# replayed once it is there, nor a plain one under CI or where
# TEHAS_USER_UNITS_REQUIRED asks for the laws that pass did not run. rustfmt, clippy and
# the tsc of the kit's type check are hashed with the rest of the tools: a pass
# made on a toolchain without them says nothing about a run that needs them.
# The pass is kept in the repository's git directory, so its worktrees share
# it and hosts do not. A failure is never kept, nor a pass of a tree that
# changed during the run, nor a pass at a cached standard. The standard's
# head is no file, so the key cannot hold it and a kept pass says nothing of
# the standard now: the architecture test runs at every replay, and one that
# fails or runs at a cached standard runs the whole gate. TEHAS_VERIFY_FRESH=1
# runs every step.
# A copy of the index at <file>, every change and untracked file added to it:
# the files git would commit now, the checkout's own index untouched.
index_now() { # file
  # -p: git rechecks a file not older than the index, so the copy keeps its time.
  cp -p "$(git rev-parse --git-path index 2>/dev/null)" "$1" 2>/dev/null || return 1
  GIT_INDEX_FILE=$1 git add -A 2>/dev/null
}
# The warning of a run at the cache's last resolution, the standard unreachable.
stale='Warning: .* could not be reached; the checks ran at the last resolution'
tree_key() {
  local idx=$tmp/index t
  index_now "$idx" || return 1
  {
    echo "${1:-plain}"
    GIT_INDEX_FILE=$idx git write-tree
    echo "base $base_ref" && git merge-base HEAD "$base_ref" 2>/dev/null
    # The list itself, which git add -A cannot see, and CI, which is no file.
    # A file and its contents cannot print the same line: a list whose first
    # line is '42' hashes to an object id, which is no 'names 42'.
    echo "names ${CI-} ${TEHAS_USER_UNITS_REQUIRED+=$TEHAS_USER_UNITS_REQUIRED}"
    [ -f scripts/check-generic.names ] && git hash-object scripts/check-generic.names
    for t in bash jq shellcheck cargo rustc node "${TEHAS_TSC:-tsc}"; do
      ! command -v "$t" >/dev/null || "$t" --version 2>&1 | head -n 1
    done
    for t in fmt clippy; do
      ! command -v cargo >/dev/null || cargo "$t" --version 2>&1 | head -n 1
    done
    ! command -v cargo-nextest >/dev/null || cargo-nextest nextest --version 2>&1 | head -n 1
  } | git hash-object --stdin
}
# The architecture test: the standard's checks over the files git would commit
# now, read through a copy of the index, so an untracked file counts and the
# checkout is untouched. The script fetches the standard with no timeout of its
# own, and it is the standard's, the same in every repository, so the bound is
# here: TEHAS_VERIFY_STANDARD_SECONDS, a whole number from 1 to 99999 in ASCII
# digits (120 when unset; set and empty is no number), or the step fails before
# it runs: in a UTF-8 locale [0-9] also takes digits of other scripts, which
# timeout refuses. A fetch that hangs ends there, a failure. timeout signals
# the whole group, git's children too. A pass wants the script's own heading,
# `## Architecture test`, a whole line, which it prints on every run that
# checked or skipped: an emptied script, one that prints nothing, or a word
# timeout takes as its own (--help) ends 0 without it, and fails. A tree that
# names no standard it enforces is a skip line, and fails in CI and with --full.
architecture() {
  local idx=$tmp/architecture-index secs=${TEHAS_VERIFY_STANDARD_SECONDS-120} rc=0
  [[ $secs =~ ^[123456789][0123456789]{0,4}$ ]] || {
    echo "TEHAS_VERIFY_STANDARD_SECONDS is a whole number of seconds from 1 to 99999, not '$secs': a test with no bound is never run"
    return 1
  }
  [ -n "$base" ] || {
    echo "no merge base of HEAD with $base_ref here: fetch it, or name a base that is here in TEHAS_VERIFY_BASE"
    return 1
  }
  index_now "$idx" || {
    echo "git could not copy the index and add the changes to it, so there is nothing to check"
    return 1
  }
  GIT_INDEX_FILE=$idx timeout -k 5 "$secs" python3 -I scripts/architecture.py --base "$base" >"$tmp/architecture" 2>&1 || rc=$?
  cat "$tmp/architecture"
  case $rc in
    0)
      if ! grep -qx '## Architecture test' "$tmp/architecture"; then
        echo "scripts/architecture.py ended 0 without its heading, '## Architecture test': it is not the standard's script, or it did not run; a check that could not look is never a pass"
        rc=1
      elif [ "$strict" = 1 ] && grep -q '^Skipped: ' "$tmp/architecture"; then
        echo "the repository names no standard it enforces: in CI and with --full that fails, for a check that looked at nothing is never a pass"
        rc=1
      fi
      ;;
    124 | 137) echo "the architecture test did not end within $secs s: the fetch of the standard hangs, or the script does; a check that could not look is never a pass" ;;
  esac
  return "$rc"
}
if [ -z "${TEHAS_VERIFY_FRESH:-}" ] && key=$(tree_key "${1:-}") && [ -n "$key" ] &&
  common=$(git rev-parse --path-format=absolute --git-common-dir 2>/dev/null); then
  kept=$common/tehas-verify
  if [ -f "$kept/$key" ] && architecture >"$tmp/out" 2>&1 && ! grep -q "^$stale" "$tmp/out"; then
    echo "note  this tree passed already; the lines of that run, the architecture test passed again now:"
    cat "$kept/$key"
    exit 0
  fi
  TEHAS_VERIFY_FRESH=1 "$root/scripts/verify.sh" "$@" | tee "$tmp/lines"
  rc=${PIPESTATUS[0]}
  if [ "$rc" = 0 ] && ! grep -q "^note  $stale" "$tmp/lines" &&
    [ "$(tree_key "${1:-}")" = "$key" ] && mkdir -p "$kept"; then
    find "$kept" -type f -mtime +7 -delete 2>/dev/null
    cp "$tmp/lines" "$kept/.$key" && mv "$kept/.$key" "$kept/$key"
  fi
  exit "$rc"
fi

# What git would call changed or untracked here. Outside a repository there
# is nothing to compare, and the step at the end says so. Where a .git stands,
# here or in a folder above, a git that cannot answer fails that step: a broken
# checkout is no reason to pass over it. A worktree's .git is a file.
tree_state() { git --no-optional-locks status --porcelain --untracked-files=all; }
has_git() {
  local d=$root
  until [ -e "$d/.git" ] || [ -L "$d/.git" ]; do
    [ -n "$d" ] || return 1
    d=${d%/*}
    # Git does not look in these either.
    case ":${GIT_CEILING_DIRECTORIES:-}:" in *":${d:-/}:"*) return 1 ;; esac
  done
}
compared=1
tree_state >"$tmp/tree" 2>"$tmp/tree.err" || { rm -f "$tmp/tree" && has_git; } || compared=0
same_tree() {
  if [ ! -e "$tmp/tree" ]; then
    cat "$tmp/tree.err"
    echo "git could not read this checkout when the run began, so there is nothing to compare it with."
    return 1
  fi
  tree_state >"$tmp/tree.now" || return 1
  ! cmp -s "$tmp/tree" "$tmp/tree.now" || return 0
  LC_ALL=C comm -13 <(LC_ALL=C sort "$tmp/tree") <(LC_ALL=C sort "$tmp/tree.now") | sed 's/^/new   /'
  LC_ALL=C comm -23 <(LC_ALL=C sort "$tmp/tree") <(LC_ALL=C sort "$tmp/tree.now") | sed 's/^/gone  /'
  echo "git sees other changed or untracked files than when this run began. A step or somebody else may have done it: this does not say who."
  return 1
}

# Why a step that ended 0 did not check everything it names, or empty when it
# checked it all. Only the steps that can under-check ask: the name
# lint, which checks addresses alone without its list, the architecture test
# where no standard is enforced, and the shell step and
# the browser step, whose runners say SKIPPED: <reason> in column 1 for a
# check they did not run. The
# step's own words stay in the log; the line gives the short reason.
report_skip() { # kind output-file
  case $1 in
    names)
      grep -q '^check-generic: no names list' "$2" && echo "no names list"
      ;;
    architecture)
      grep -q '^Skipped: ' "$2" && echo "the repository names no standard it enforces"
      ;;
    shell)
      local reasons
      reasons=$(grep '^SKIPPED: ' "$2" | sed 's/^SKIPPED: //' | paste -sd ',' -)
      [ -n "$reasons" ] && echo "${reasons//,/, }"
      ;;
  esac
  return 0
}

# A failing front page run names its tests on the ✖ lines and repeats them
# under the ✖ failing tests: section (the spec reporter a non-tty node
# prints), or on the not ok lines (the tap reporter). On a big file the tail
# alone cuts the names off, which is how a front page failure crossed two
# majors without ever getting a name (#2532). A failing node step therefore
# prints its name lines and its failing section before report's tail, as the
# workspace's tests already do; 40 plus 160 lines is the same 200-line cap
# the cargo step prints under.
node_blocks() { # output-file
  grep -E '^(✖ |not ok |ℹ (tests|suites|pass|fail|cancelled|skipped|todo) |# (tests|suites|pass|fail|cancelled|skipped|todo) )' \
    "$1" | head -n 40 | sed 's/^/      /'
  sed -n '/failing tests:/,$p' "$1" | head -n 160 | sed 's/^/      /'
}

report() { # name rc output-file [why]
  { echo "== $1: exit $2" && cat "$3" && echo; } >>"$tmp/log" 2>/dev/null
  if [ "$2" != 0 ]; then
    echo "FAIL  $1"
    case $1 in
      "the front page's tests"*) node_blocks "$3" ;;
    esac
    tail -n 40 "$3" | sed 's/^/      /'
    failed=1
    return
  fi
  if [ -n "${4:-}" ]; then
    echo "skip  $1 ($4)"
  else
    echo "ok    $1"
  fi
}

# Whether the step still runs: after a failure, in a run that stops at the
# first, it is only written down as left out.
left=()
runs() { # name
  [ "$stop" = 1 ] && [ "$failed" = 1 ] || return 0
  left+=("$1")
  return 1
}

step() { # name command...
  local name=$1 rc=0 why note=
  shift
  runs "$name" || return 0
  "$@" >"$tmp/out" 2>&1 || rc=$?
  case $name in
    "the names in platform files") why=$(report_skip names "$tmp/out") ;;
    "the architecture test"*)
      why=$(report_skip architecture "$tmp/out")
      note=$(grep -m 1 "^$stale" "$tmp/out")
      ;;
    "shellcheck"* | "a plugin's view in a browser") why=$(report_skip shell "$tmp/out") ;;
    *) why= ;;
  esac
  report "$name" "$rc" "$tmp/out" "$why"
  [ "$rc" != 0 ] || [ -z "$note" ] || echo "note  $note"
}
has() { command -v "$1" >/dev/null 2>&1; }

# --changed and --light: the paths the change touched and what
# scripts/select-tests.sh makes of them, with --light for the light selection.
# A selection that needs everything turns into the plain gate.
cargo_wanted=1 tests=() nodes=() paths=() omitted=() crates=()
if [ "$changed" = 1 ]; then
  sel=
  if [ -z "$base" ]; then
    sel="full there is no merge base with $base_ref"
  else
    for p in "${touched[@]}"; do
      [ -e "$p" ] && paths+=("$p")
    done
    words=()
    [ "$light" = 0 ] || words=(--light)
    [ "${#touched[@]}" = 0 ] || sel=$(scripts/select-tests.sh "${words[@]}" "${touched[@]}") || sel="full the selection failed"
  fi
  if [[ $sel == full\ * ]]; then
    echo "note  the full gate: ${sel#full }"
    changed=0
  else
    cargo_wanted=0 whole=0
    while read -r kind f; do
      case "$kind" in
        cargo) cargo_wanted=1 whole=1 ;;
        crate) cargo_wanted=1 crates+=("$f") ;;
        test) tests+=("$f") ;;
        node) nodes+=("$f") ;;
        omit) omitted+=("${f#test/}") ;;
      esac
    done <<<"$sel"
    [ "$whole" = 0 ] || crates=()
    what=
    [ "$cargo_wanted" = 0 ] || what=", the workspace"
    [ "${#crates[@]}" = 0 ] || what=", the crates ${crates[*]}"
    echo "note  ${#touched[@]} changed paths since ${base:0:12} on $base_ref: ${#tests[@]} test files, ${#nodes[@]} front page files$what"
    [ "${#omitted[@]}" = 0 ] || echo "note  left to the full gate: ${omitted[*]}"
    [ "${#touched[@]}" != 0 ] || echo "skip  the tests of the change (nothing differs from the merge base with $base_ref; TEHAS_VERIFY_REFUSE_EMPTY=1 refuses such a run)"
  fi
fi

# The workspace's root manifest is console/Cargo.toml.
workspace=(--manifest-path console/Cargo.toml --workspace)
tested=("${workspace[@]}")
cargo_step="the workspace's tests"
if [ "${#crates[@]}" -gt 0 ]; then
  tested=(--manifest-path console/Cargo.toml)
  for f in "${crates[@]}"; do tested+=(-p "$f"); done
  cargo_step="the tests of ${crates[*]}"
fi
step "the names in platform files" scripts/check-generic.sh
step "the bash under its ceiling (scripts/bash-lines.max)" scripts/check-bash-lines.sh
step "the shell of test/ under its ceiling (scripts/test-lines.max)" scripts/check-test-lines.sh
# The fuzz workspace is its own workspace and nothing else builds it, so its
# lock is checked against its manifests here, metadata only and no build, and
# a lock left stale by a merge fails the gate instead of a campaign.
# shellcheck disable=SC2329  # step below runs the name it is handed: that call is the use
fuzz_lock() {
  cargo metadata --locked --manifest-path fuzz/Cargo.toml --format-version 1 >/dev/null
}
step "the architecture test (scripts/architecture.py)" architecture
# Format and lints run on every gate, not only --full: tehas setup's product
# check runs --full, so a change that passed a shorter gate stopped setup on
# every factory that builds tehas (#1468, #1473, and again on 2026-11-04). In CI or
# with --full a missing rustfmt or clippy fails rather than skips (strict, above).
if has cargo && cargo fmt --version >/dev/null 2>&1; then
  step "the workspace's format" cargo fmt --check --manifest-path console/Cargo.toml --all
elif [ "$strict" = 1 ]; then
  echo "FAIL  the workspace's format (rustfmt is not installed)"
  failed=1
else
  echo "skip  the workspace's format (rustfmt is not installed)"
fi
if has cargo; then
  step "the fuzz workspace lock is current" fuzz_lock
elif [ "$strict" = 1 ]; then
  echo "FAIL  the fuzz workspace lock is current (cargo is not installed)"
  failed=1
else
  echo "skip  the fuzz workspace lock is current (cargo is not installed)"
fi
if has cargo && cargo clippy --version >/dev/null 2>&1; then
  step "the workspace's lints" cargo clippy --locked --quiet --all-targets "${workspace[@]}" -- -D warnings
elif [ "$strict" = 1 ]; then
  echo "FAIL  the workspace's lints (clippy is not installed)"
  failed=1
else
  echo "skip  the workspace's lints (clippy is not installed)"
fi
if has cargo; then
  step "the build of tehas-core without the parsers" cargo check --locked --quiet -p tehas-core --no-default-features --manifest-path console/Cargo.toml
  step "the build of the adapter's caller half alone" cargo check --locked --quiet -p tehas-adapter-api --no-default-features --lib --manifest-path console/Cargo.toml
elif [ "$strict" = 1 ]; then
  echo "FAIL  the build of tehas-core without the parsers (cargo is not installed)"
  failed=1
else
  echo "skip  the build of tehas-core without the parsers (cargo is not installed)"
fi
# The pinned nextest, or cargo test. Only CI refuses the second: a host's
# product check runs this gate too, and no host installs nextest.
nextest=0 no_runner=0 pinned=$(sed -n 's/^NEXTEST_VERSION=//p' host/versions.env 2>/dev/null)
if [ -n "$pinned" ] && [ "$cargo_wanted" = 1 ] && has cargo; then
  if [ "$(cargo nextest --version 2>/dev/null | awk 'NR == 1 {print $2}')" = "$pinned" ]; then
    nextest=1
  elif [ -n "${CI:-}" ]; then
    # Red already: the fallback's whole run would only make it red later.
    echo "FAIL  the test runner (cargo-nextest $pinned is not installed)"
    failed=1
    no_runner=1
  else
    echo "note  cargo-nextest $pinned is not installed: cargo test runs the test programs one after the other"
  fi
fi
keep_on=(--no-fail-fast)
[ "$stop" = 0 ] || keep_on=()

# nextest over the same packages cargo test would take, output to $tmp/cargo.
# Which tests failed is kept beside the build, by name; they run first the
# next time, so a fix that does not hold shows before the whole run.
nextest_run() {
  local rc=0 last=$built/verify-failed-tests again
  local run=(cargo nextest run --locked --cargo-quiet "${tested[@]}" --no-tests pass
    --show-progress none --status-level pass --final-status-level fail --failure-output final)
  [ -z "${RUST_TEST_THREADS:-}" ] || export NEXTEST_TEST_THREADS=${NEXTEST_TEST_THREADS:-$RUST_TEST_THREADS}
  # A slower machine (TEHAS_TEST_SPEED, scripts/test.sh) gives a test as many
  # times the period of console/.config/nextest.toml before it is ended.
  local period
  period=$(awk -v s="${TEHAS_TEST_SPEED:-}" 'BEGIN {if (s ~ /^[0-9]+(\.[0-9]+)?$/ && s > 1) printf "%d", 30 * s + 0.999}')
  if [ -n "$period" ]; then
    sed "s/period = \"30s\"/period = \"${period}s\"/" console/.config/nextest.toml >"$tmp/nextest.toml"
    run+=(--config-file "$tmp/nextest.toml")
  fi
  again=$(grep -E '^[A-Za-z0-9_:]+$' "$last" 2>/dev/null | head -n 50 | sed 's/.*/test(=&)/' | paste -sd '+' -)
  if [ -n "$again" ] && [ "$stop" = 1 ]; then
    "${run[@]}" "${keep_on[@]}" -E "$again" >"$tmp/cargo" 2>&1
    # 100: a test failed. Anything else is for the whole run to judge.
    [ "$?" != 100 ] || return 100
  fi
  "${run[@]}" "${keep_on[@]}" >"$tmp/cargo" 2>&1 || rc=$?
  # A run that did not come to its summary says nothing of them.
  if grep -q '^ *Summary \[' "$tmp/cargo"; then
    sed -n '/^ *Summary \[/,$p' "$tmp/cargo" |
      awk '/^ +[A-Z]+[A-Z0-9 -]* \[ *[0-9.]+s\] / && !/^ *Summary/ {print $NF}' | sort -u >"$last.$$" &&
      mv -f "$last.$$" "$last"
  fi
  return "$rc"
}
# Each long step writes its status to a file when it ends, so a step ended
# from outside is one without the file. It is moved there whole: a step ended
# while it writes leaves none either.
status() { echo "$2" >"$tmp/$1.new" && mv "$tmp/$1.new" "$tmp/$1.rc"; }
tests_job() {
  local rc=0
  watch_gate
  export TMPDIR=$cargo_tmp
  [ -z "$cargo_most" ] || export NEXTEST_TEST_THREADS=$cargo_most RUST_TEST_THREADS=$cargo_most
  if [ "$nextest" = 0 ]; then
    cargo test --locked --quiet "${keep_on[@]}" "${tested[@]}" >"$tmp/cargo" 2>&1 || rc=$?
    status cargo "$rc"
    return "$rc"
  fi
  nextest_run || rc=$?
  status cargo "$rc"
  [ "$rc" = 0 ] || [ "$stop" = 0 ] || return "$rc"
  local doc=0
  cargo test --doc --locked --quiet "${keep_on[@]}" "${tested[@]}" >"$tmp/doc" 2>&1 || doc=$?
  # Crates that are programs alone have no documentation tests to run.
  if grep -q '^error: no library targets found' "$tmp/doc"; then
    doc=0
    touch "$tmp/doc.none"
  fi
  status doc "$doc"
  [ "$rc" = 0 ] && [ "$doc" = 0 ]
}
# The shell tests' scratch in memory, where the machine has the room: they
# write and sync many small files, and a busy disk made an installer test of
# 18 seconds take 200. The room is asked of the mount, of the host and of the
# cgroup, since what lies there counts against a container's own ceiling.
# TEHAS_VERIFY_MEMORY names another mount, or none when it is empty.
memory_scratch() {
  local dir=${TEHAS_VERIFY_MEMORY-/dev/shm} need=${TEHAS_VERIFY_MEMORY_GB:-24} max group
  [[ $need =~ ^[0-9]+$ ]] || {
    echo "note  TEHAS_VERIFY_MEMORY_GB is not a number ($need): the shell tests keep their scratch on disk" >&2
    return 1
  }
  [ -n "$dir" ] && [ -w "$dir" ] && [ "$(stat -f -c %T "$dir" 2>/dev/null)" = tmpfs ] || return 1
  # What a run killed outright left there holds memory until it is removed.
  find "$dir" -maxdepth 1 -name '.tv.*' -user "$(id -un)" -mmin +180 -exec rm -rf {} + 2>/dev/null
  [ "$(df --output=avail -k "$dir" | tail -n 1)" -ge $((need * 1048576)) ] || return 1
  [ "$(awk '/^MemAvailable:/ {print $2}' /proc/meminfo)" -ge $((need * 1048576)) ] || return 1
  # Each cgroup from this one up to the root may hold a ceiling.
  group=$(sed -n 's/^0:://p' /proc/self/cgroup 2>/dev/null)
  while :; do
    max=$(cat "/sys/fs/cgroup$group/memory.max" 2>/dev/null)
    [[ ! $max =~ ^[0-9]+$ ]] || [ "$max" -ge $((need * 1073741824)) ] || return 1
    [ -n "${group%/}" ] || break
    group=${group%/*}
  done
  # A mount that runs no program is of no use to them.
  dir=$(mktemp -d "$dir/.tv.XXXXXX") || return 1
  printf '#!/bin/sh\n' >"$dir/runs" && chmod +x "$dir/runs" && "$dir/runs" 2>/dev/null && rm "$dir/runs" && echo "$dir" && return 0
  rm -rf "$dir"
  return 1
}
memory=$(memory_scratch) || memory=
shell_tmp=${memory:-$work}
shell_step="shellcheck and the shell tests"
[ "$changed" = 0 ] || shell_step="shellcheck and the shell tests of the change"
shell_job() {
  local rc=0
  watch_gate
  export TMPDIR=$shell_tmp TEHAS_TEST_KEEP=0 # the scratch goes with this run
  [ -z "$shell_most" ] || export TEHAS_TEST_JOBS=$shell_most
  if [ "$changed" = 0 ]; then
    scripts/test.sh >"$tmp/shell" 2>&1 || rc=$?
  else
    scripts/test.sh "${tests[@]}" "${paths[@]}" >"$tmp/shell" 2>&1 || rc=$?
  fi
  status shell "$rc"
  # 3 of a change: its paths hold no test file and nothing to lint.
  [ "$rc" = 0 ] || { [ "$changed" = 1 ] && [ "$rc" = 3 ]; }
}

# A gate killed with its whole process group (a SIGKILL from a timeout or a
# driver) would leave the jobs running, as each has a group of its own. So
# each job starts a watcher that reads a pipe only this script writes to: the
# read ends when this script is gone, however it ended, and the watcher then
# ends the job's processes and its group. A job that ends first takes its
# watcher with it.
mkfifo "$tmp/alive"
exec {alive_rw}<>"$tmp/alive"
exec {alive_r}<"$tmp/alive"
exec {alive_w}>"$tmp/alive"
exec {alive_rw}>&-
rm -f "$tmp/alive"
watch_gate() { # a job's first step
  local root=$BASHPID
  (
    exec {alive_w}>&-
    read -r -u "$alive_r" _
    # Itself last, with the group: a kill of its own id would end the list.
    me=$BASHPID
    mapfile -t pids < <(job_pids "$root" | grep -vx "$me")
    [ "${#pids[@]}" = 0 ] || kill -KILL "${pids[@]}"
    kill -KILL 0
  ) </dev/null >/dev/null 2>&1 &
  watcher=$!
  exec {alive_w}>&- {alive_r}<&-
  # Not a local: the trap reads it when the job exits, after this returns.
  trap 'kill "$watcher" 2>/dev/null' EXIT
}

# The workspace's tests run with a TMPDIR of their own, which must be empty
# after them.
cargo_pid="" shell_pid="" cargo_tmp=$work/cargo-tmp
cargo_runs=0 shell_runs=0
! has cargo || [ "$cargo_wanted" = 0 ] || [ "$no_runner" = 1 ] || ! runs "$cargo_step" || cargo_runs=1
[ "$changed" = 1 ] && [ "${#tests[@]}" = 0 ] && [ "${#paths[@]}" = 0 ] || ! runs "$shell_step" || shell_runs=1
# No more tests at once than their scratch has room for. In a cycle's
# container /tmp is in memory, half of the container's, and the two steps
# filled it: a test that finds no room is red for no fault of the change
# (tehas-app/tehas-factory#6151). Where both write to one file system each has
# half of it. The figure of one test is in MiB, a part more than was measured
# in memory with 4 at once: 1,292 of the workspace's tests, 1,552 of the shell's.
unasked() { # [memory]: what a runner takes that is told no number: the CPUs of its cgroup, and of the shell tests two a GiB of its memory
  local n quota period group=${TEHAS_VERIFY_CGROUP:-/sys/fs/cgroup} bytes # another folder for its test
  n=$(nproc)
  read -r quota period 2>/dev/null <"$group/cpu.max" && [[ $quota =~ ^[0-9]+$ ]] && quota=$(((quota + period - 1) / period)) && [ "$quota" -lt "$n" ] && n=$quota
  [ -n "${1:-}" ] && read -r bytes 2>/dev/null <"$group/memory.max" && [[ $bytes =~ ^[0-9]+$ ]] && bytes=$((bytes / 536870912)) && [ "$bytes" -lt "$n" ] && n=$bytes
  echo "$((n > 0 ? n : 1))"
}
asked() { # number [memory]
  if [[ $1 =~ ^[1-9][0-9]*$ ]]; then echo "$1"; else unasked "${2:-}"; fi
}
most() { # MiB-of-one scratch asked: a lower number, or none where the room is enough
  local asked=$3 free n
  free=$(df --output=avail -k "$2" 2>/dev/null | tail -n 1)
  [[ $free =~ ^[0-9]+$ ]] || return 0
  n=$((free / 1024 / share / $1))
  [ "$n" -ge "$asked" ] || echo "$((n > 0 ? n : 1))"
}
share=1 cargo_most="" shell_most=""
[ "$cargo_runs$shell_runs" != 11 ] || [ "$(stat -c %d "$work")" != "$(stat -c %d "$shell_tmp")" ] || share=2
[ "$cargo_runs" = 0 ] || cargo_most=$(most 350 "$work" "$(asked "${NEXTEST_TEST_THREADS:-${RUST_TEST_THREADS:-}}")")
[ "$shell_runs" = 0 ] || shell_most=$(most 450 "$shell_tmp" "$(asked "${TEHAS_TEST_JOBS:-}" memory)")
[ -z "$cargo_most" ] || echo "note  $work has room for the scratch of $cargo_most of the workspace's tests at once"
[ -z "$shell_most" ] || echo "note  $shell_tmp has room for the scratch of $shell_most shell tests at once"
# A process group for each job: bash's job control gives it one.
set -m
if [ "$cargo_runs" = 1 ]; then
  mkdir -p "$cargo_tmp"
  tests_job </dev/null &
  cargo_pid=$!
  groups+=("$cargo_pid") roots+=("$cargo_pid")
fi
if [ "$shell_runs" = 1 ]; then
  shell_job </dev/null &
  shell_pid=$!
  groups+=("$shell_pid") roots+=("$shell_pid")
fi
set +m
if [ "$stop" = 1 ] && [ "${#groups[@]}" = 2 ]; then
  first="" rc=0
  wait -n -p first "${groups[@]}" || rc=$?
  [ -z "$first" ] || reaped "$first"
  [ "$rc" = 0 ] || end_groups
fi

# A job without its status file was ended from outside. This script does that
# to the job beside a failed one; anything else that does it is a failure.
unfinished() { # name status output-file
  if [ "$ended_here" = 1 ]; then
    left+=("$1")
  else
    touch "$3"
    echo "the step was ended from outside before it was done (status $2)" >>"$3"
    report "$1" 1 "$3"
  fi
}

if [ -n "$shell_pid" ]; then
  rc=0
  wait "$shell_pid" || rc=$?
  reaped "$shell_pid"
  if [ ! -e "$tmp/shell.rc" ]; then
    unfinished "$shell_step" "$rc" "$tmp/shell"
  else
    rc=$(cat "$tmp/shell.rc")
    if [ "$changed" = 1 ] && [ "$rc" = 3 ]; then
      echo "skip  shellcheck and the shell tests (no test file or shell script among the change)"
    else
      report "$shell_step" "$rc" "$tmp/shell" "$(report_skip shell "$tmp/shell")"
      # The run's own line, its last: a test may print one like it before.
      [ "$rc" != 0 ] || sed -n 's/^test\.sh: passed: /note  the shell tests that passed, with their cases: /p' "$tmp/shell" | tail -n 1
    fi
  fi
elif [ "$changed" = 1 ] && [ "${#tests[@]}" = 0 ] && [ "${#paths[@]}" = 0 ]; then
  echo "skip  shellcheck and the shell tests (no test file or shell script among the change)"
fi
if [ "$cargo_wanted" = 0 ]; then
  echo "skip  the workspace's tests (the change touches nothing under console/)"
elif [ "$no_runner" = 1 ]; then
  echo "skip  $cargo_step (no pinned test runner, failed above)"
elif [ -n "$cargo_pid" ]; then
  ended=0
  wait "$cargo_pid" || ended=$?
  reaped "$cargo_pid"
  if [ ! -e "$tmp/cargo.rc" ]; then
    unfinished "$cargo_step" "$ended" "$tmp/cargo"
  else
    rc=$(cat "$tmp/cargo.rc")
    # A pass says how many tests ran, and one that names no count ran none,
    # so it fails: nextest sums the run up on one line, cargo test prints a
    # "test result:" line per test program.
    if [ "$nextest" = 1 ]; then
      none='cargo nextest exited 0 and printed no "Summary" line: no test ran'
      tally=$(awk '/^ *Starting [0-9]+ tests? across/ {b = $5}
        /^ *Summary \[/ {s = 1; for (i = 2; i <= NF; i++) {if ($i ~ /^passed/) p = $(i - 1); if ($i ~ /^skipped/) k = $(i - 1)}}
        END {if (s) printf "%d passed, %d ignored, %d test binaries", p, k, b}' "$tmp/cargo")
    else
      none='cargo test exited 0 and printed no "test result:" line: no test ran'
      tally=$(awk '/^test result: /{n++; p+=$4; i+=$8} END{if(n) printf "%d passed, %d ignored, %d test binaries", p, i, n}' "$tmp/cargo")
    fi
    if [ "$rc" = 0 ] && [ -z "$tally" ]; then
      echo "$none" >>"$tmp/cargo"
      rc=1
    elif [ "$rc" = 0 ] && [ "${#crates[@]}" = 0 ] && [[ $tally == "0 passed"* ]]; then
      echo "the whole workspace was asked for and no test ran" >>"$tmp/cargo"
      rc=1
    fi
    # A failing run prints the per-test blocks and the failures list before
    # the step line: report's tail alone cuts them off.
    if [ "$rc" != 0 ] && [ "$nextest" = 1 ]; then
      sed -n '/^ *Summary \[/,$p' "$tmp/cargo" | head -n 200 | sed 's/^/      /'
    elif [ "$rc" != 0 ]; then
      sed -n '/^---- /,/^test result:/p' "$tmp/cargo" | head -n 200 | sed 's/^/      /'
    fi
    report "$cargo_step${tally:+ ($tally)}" "$rc" "$tmp/cargo"
    # The tally counts a law this host cannot run as passed: it is named here.
    sed -nE 's/^ *SKIPPED ([A-Za-z0-9_:]+): (.*)$/skip  \1 (\2)/p' "$tmp/cargo" | sort -u
    [ "$nextest" = 0 ] || sed -nE 's/^ *(PASS|FAIL) \[ *([0-9.]+)s\] (.*)$/\2 \3/p' "$tmp/cargo" |
      awk '!seen[$0]++ && $1 > 30' | sort -rn |
      awk 'NR <= 20 {print "note  slow test: " $1 " s " substr($0, length($1) + 2); next} {n++}
        END {if (n) print "note  slow tests: " n " more over 30 s"}'
    tests_rc=$rc
    if [ "$nextest" = 1 ]; then
      if [ -e "$tmp/doc.rc" ]; then
        rc=$(cat "$tmp/doc.rc")
        why=
        [ ! -e "$tmp/doc.none" ] || why="no library among the crates"
        report "the documentation tests" "$rc" "$tmp/doc" "$why"
        [ "$rc" = 0 ] || tests_rc=$rc
      elif [ "$tests_rc" != 0 ] && [ "$stop" = 1 ]; then
        left+=("the documentation tests")
      else
        unfinished "the documentation tests" "$ended" "$tmp/doc"
        tests_rc=1
      fi
    fi
    find "$cargo_tmp" -mindepth 1 -maxdepth 1 >"$tmp/left.top" 2>&1
    cp "$tmp/left.top" "$tmp/left"
    rc=0 why=
    if [ -s "$tmp/left.top" ]; then
      # The TestDir names under a leftover root name the test that left it
      # (issue 3682). Dump the tree so the log says who made the root.
      while IFS= read -r dir; do
        find "$dir" -maxdepth 3 >>"$tmp/left" 2>&1
      done <"$tmp/left.top"
      # After a passing run a leftover is a leak. After a failing one a test
      # that panicked or was killed left it, and the failure is already named.
      if [ "$tests_rc" = 0 ]; then
        rc=1
      else
        why="the tests failed, so a test that died may have left it; the log names it"
      fi
    fi
    report "nothing left in the TMPDIR of cargo test" "$rc" "$tmp/left" "$why"
    # Its space back now, not at the exit: on a runner whose /tmp is memory the
    # steps after this one build in what the leftovers held.
    rm -rf "$cargo_tmp"
  fi
elif ! has cargo; then
  echo "FAIL  $cargo_step (cargo is not installed)"
  failed=1
fi
# Both are reaped, but a child that lost its parent keeps its job's group,
# whichever job finished first: the stop above ends the groups only when the
# first one failed. Every group that still holds a process is ended here,
# before it is forgotten, so no step leaves a process behind the gate.
for g in "${groups[@]}"; do reaped "$g"; done
[ "${#groups[@]}" = 0 ] || end_groups
# Both are done: their ids may be another process's from here on, and no
# job is left to watch this script.
groups=() roots=()
exec {alive_w}>&- {alive_r}<&-
if [ "$changed" = 1 ] && [ "${#nodes[@]}" = 0 ]; then
  echo "skip  the front page's tests (no test of the change)"
elif [ "$changed" = 1 ] && has node; then
  step "the front page's tests of the change" node --test "${nodes[@]}"
elif has node; then
  step "the front page's tests" node --test test/*_test.mjs
elif [ "$full" = 1 ]; then
  echo "FAIL  the front page's tests (node is not installed)"
  failed=1
else
  echo "skip  the front page's tests (node is not installed; --full needs it)"
fi
# The view's opaque frame, its module and its refused fetches, in headless
# Chromium: it says SKIPPED where it finds none. The gate of a change leaves
# it to the whole gate, as it does every check no test file of the change
# names.
if [ "$changed" = 1 ]; then
  echo "skip  a plugin's view in a browser (the whole gate runs it)"
elif has node; then
  step "a plugin's view in a browser" node test/browser/plugin-view-check.mjs
else
  echo "skip  a plugin's view in a browser (node is not installed)"
fi
tree_step="the checkout is as it was when the run began"
if [ "$compared" = 1 ]; then
  if runs "$tree_step"; then
    rc=0
    same_tree >"$tmp/out" 2>&1 || rc=$?
    report "$tree_step" "$rc" "$tmp/out"
  fi
else
  echo "skip  $tree_step (git reads no checkout here)"
fi
if [ "${#left[@]}" -gt 0 ]; then
  # The documentation tests run after the Rust tests, in the same job: left
  # out with them, they did not run either.
  if [ "$nextest" = 1 ] && grep -qxF -- "$cargo_step" <(printf '%s\n' "${left[@]}") &&
    ! grep -qxF "the documentation tests" <(printf '%s\n' "${left[@]}"); then
    left+=("the documentation tests")
  fi
  # Nothing is left out but after a failure. Without one, a step was ended
  # from outside, and what did not run never reads as a pass.
  stopped="stopped at the first failure"
  if [ "$failed" = 0 ]; then
    echo "FAIL  a step was ended from outside before it was done"
    failed=1
    stopped="ended from outside"
  fi
  printf -v why '%s; ' "${left[@]}"
  echo "note  $stopped, not run: ${why%; }"
fi
if [ "$failed" = 1 ] && grep -qsF 'No space left on device' "$tmp/cargo" "$tmp/doc" "$tmp/shell"; then
  echo "note  a test found no space left on the device, so a red above may be of that and not of the change: the tests' scratch is $work${memory:+ and $memory}"
fi
keep_log
exit "$failed"
