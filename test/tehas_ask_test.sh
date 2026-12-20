#!/usr/bin/env bash
# Tests for host/sandbox/tehas-ask: the neutral client that asks the host
# for one blueprint write. TEHAS_RELAY_DIR points at a scratch and
# TEHAS_RELAY_WAIT is the wait seam: cases that never reach the wait set it
# to zero, and cases that answer a request run with a host standing in,
# which answers the first request it finds and keeps it at $T/asked. The
# host's own laws, what a request may hold and what a read-only instance
# answers, are Rust laws (console/cycle/src/relay.rs); this file is for the
# client: its arguments, the request directory it writes, and the answer it
# prints and passes back.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

ask="$T_ROOT/host/sandbox/tehas-ask"
relay=$T/relay

ask_reset() {
  rm -rf "$relay" "$T/asked" "$T/ask.out" "$T/ask.err"
  mkdir -p "$relay"
  printf 'a body\n' >"$T/x.md"
}
# The bytes of a file, compared with the bytes of a text: a run of tehas-ask
# that holds no more than the words leaves no newline of its own behind.
same_bytes() { # <file> <text>
  t_eq "$(od -An -c "$1" | tr -s ' ')" "$(printf %s "$2" | od -An -c | tr -s ' ')"
}
# The host, standing in: it answers the first request whose ready stands,
# keeping the whole request at $T/asked, out and err as given and the status
# given. It gives up after some seconds, leaving the ask to its own wait.
host_answer() { # <rc> <out> <err>
  local rc=$1 out=$2 err=$3
  (
    for _ in $(seq 200); do
      for r in "$relay"/req.*/ready; do
        [ -e "$r" ] || continue
        d=${r%/ready}
        pid=${d##*/req.}
        cp -R "$d" "$T/asked"
        rm -rf "$d"
        mkdir "$relay/res.$pid"
        printf '%s' "$out" >"$relay/res.$pid/out"
        printf '%s' "$err" >"$relay/res.$pid/err"
        printf '%s\n' "$rc" >"$relay/res.$pid/rc"
        : >"$relay/res.$pid/done"
        exit 0
      done
      sleep 0.05
    done
  ) &
}
# tehas-ask, run with a host standing in: the wait seam is wide enough for
# that host to find the request.
ask_answered() { # <args...>
  T_ENV=(TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=10)
  t_run "$ask $* >'$T/ask.out' 2>'$T/ask.err'"
  T_ENV=()
  wait
}
# tehas-ask with no host and no wait: a case about its arguments reaches
# its exit before the wait matters.
ask_ask() { # <args...>
  T_ENV=(TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=0)
  t_run "$ask $* >'$T/ask.out' 2>'$T/ask.err'"
  T_ENV=()
}

t_case "the ask is executable and shellcheck -s sh reads it"
t_run "[ -x '$ask' ] && shellcheck -s sh '$ask'"
t_eq "$t_rc" 0
t_eq "$t_out" ""

t_case "open writes its request: op, title and body, ready made last and empty"
ask_reset
printf 'The body.\nTwo lines.\n' >"$T/body.md"
host_answer 0 posted said
ask_answered "open --title 'A bug' --body-file '$T/body.md'"
t_eq "$t_rc" 0
t_eq "$(cat "$T/ask.out")" "posted"
t_eq "$(cat "$T/ask.err")" "said"
same_bytes "$T/asked/op" "open"
same_bytes "$T/asked/title" "A bug"
same_bytes "$T/asked/body" "The body.
Two lines.
"
t_eq "$(wc -c <"$T/asked/ready")" 0
# Every field stands beside a ready that was made last: the host read the
# directory only when ready did, so none of these was written after it.
t_eq "$(find "$T/asked" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')" "body op ready title "
# The ask's own answer directory goes with it.
t_eq "$(ls -A "$relay")" ""

t_case "edit writes number, title, body and project"
ask_reset
printf 'New text.\n' >"$T/body.md"
host_answer 0 https://fake.test/7 ""
ask_answered "edit 7 --title 'New name' --body-file '$T/body.md' --project acme/widget"
t_eq "$t_rc" 0
same_bytes "$T/asked/op" "edit"
same_bytes "$T/asked/no" "7"
same_bytes "$T/asked/title" "New name"
same_bytes "$T/asked/body" "New text.
"
same_bytes "$T/asked/project" "acme/widget"

t_case "edit with a title only writes no body file"
ask_reset
host_answer 0 posted ""
ask_answered "edit 12 --title New"
t_eq "$t_rc" 0
t_eq "$(find "$T/asked" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')" "no op ready title "

t_case "comment takes its body from standard input"
ask_reset
host_answer 0 posted ""
T_ENV=(TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=10)
t_run "printf 'from stdin' | $ask comment 3 --body-file - >'$T/ask.out' 2>'$T/ask.err'"
T_ENV=()
wait
t_eq "$t_rc" 0
same_bytes "$T/asked/op" "comment"
same_bytes "$T/asked/no" "3"
same_bytes "$T/asked/body" "from stdin"
t_eq "$(find "$T/asked" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')" "body no op ready "

t_case "open carries no number; an extra one is refused by name"
ask_reset
ask_ask "open 7 --title T --body-file '$T/x.md'"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "7"

t_case "a number outside 1 to 20 digits is refused by name"
ask_reset
for bad in "abc" "3x" "#3" "$(printf '9%.0s' $(seq 21))"; do
  ask_ask "edit '$bad' --title T"
  t_eq "$t_rc" 64
  t_contains "$(cat "$T/ask.err")" "$bad"
done
ask_reset
ask_ask "comment --body-file x"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "comment takes one number"

t_case "an unknown argument is refused by name"
ask_reset
ask_ask "edit 3 --label tehas:ready"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--label"
ask_ask "comment 3 --body-file x --assignee alice"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--assignee"

t_case "a missing required argument is refused, and a usage error exits 64"
ask_reset
ask_ask "vipune 3"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "vipune"
ask_ask "open --body-file x"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--title"
ask_ask "open --title T"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--body-file"
ask_ask "comment 3"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--body-file"
ask_ask "edit 3 --title"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--title"
ask_ask "edit 3 --title T --title T2"
t_eq "$t_rc" 64
t_contains "$(cat "$T/ask.err")" "--title"

t_case "with no relay directory the container writes no blueprint: exit 69"
rm -rf "$relay"
T_ENV=(TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=0)
t_run "$ask comment 3 --body-file x >'$T/ask.out' 2>'$T/ask.err'"
T_ENV=()
t_eq "$t_rc" 69
t_eq "$(cat "$T/ask.err")" "tehas-ask: this container writes no blueprint"
t_eq "$(cat "$T/ask.out")" ""

t_case "no answer within the wait ends 1, names it, and leaves the request"
ask_reset
ask_ask "comment 3 --body-file '$T/x.md'"
t_eq "$t_rc" 1
t_eq "$(cat "$T/ask.err")" "tehas-ask: the host did not answer the relay: whether it wrote is not known, read the issues before you ask again"
t_eq "$(ls -A "$relay")" ""

t_case "the answer path: out and err print and the status passes through"
ask_reset
host_answer 7 "the note" "it said no"
ask_answered "comment 3 --body-file '$T/x.md'"
t_eq "$t_rc" 7
t_eq "$(cat "$T/ask.out")" "the note"
t_eq "$(cat "$T/ask.err")" "it said no"
t_eq "$(ls -A "$relay")" ""

t_case "the read-only answer passes through: empty out, the line, status 0"
ask_reset
host_answer 0 "" "tehas: the relay read-only: nothing was written"
ask_answered "open --title T --body-file '$T/x.md'"
t_eq "$t_rc" 0
t_eq "$(cat "$T/ask.out")" ""
t_eq "$(cat "$T/ask.err")" "tehas: the relay read-only: nothing was written"

t_done
