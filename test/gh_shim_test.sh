#!/usr/bin/env bash
# Tests for host/sandbox/gh-shim: the gh of a cycle's container, which reads the
# GitHub App's token and tries a rate-limited call once more. The real gh is a
# stub named by TEHAS_GH_BIN, and TEHAS_GH_RETRY_WAIT=0 keeps a case from
# waiting. The stub keeps no state but a counter file: a case writes the answer
# of each of its calls to a file of its own, and the stub runs the file of its
# own call number, which prints what the case gave and ends with that status.
#
# t_run folds the stdout and the stderr of a run together, so a case cannot read
# the two streams of the shim apart from it. It runs the shim with its stdout and
# its stderr sent to files of their own, so one reading answers what gh gave and
# the other what the shim itself said, and t_run still gives the status.
# shellcheck disable=SC2016  # the bodies written here run in the stub, not here
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

shim="$T_ROOT/host/sandbox/gh-shim"
token=/run/tehas/github/token

# The answer of the nth call, as a script the stub reads: what gh printed on
# stdout, what it printed on stderr, and the status it ended with. The text of an
# answer is printed by printf of the stub, held between double quotes, so a $ of
# a value is left as it stands until the case that wants it filled in says so,
# and \n of an answer stands for the newline that puts a 403's rate limit on a
# line of its own, as GitHub does.
answer() { # <call> <out> <err> <rc>
  local out=${2//\//\\}
  out=${out//\$}
  local err=${3//\//\\}
  err=${err//\$}
  {
    printf '%s\n' "printf %s \"$out\""
    printf '%s\n' "printf %s \"$err\" >&2"
    printf '%s\n' "exit $4"
  } >"$T/answers/$1.sh"
}
# A case starts here: no answer of the case before, and the counter at nought.
stub_reset() {
  rm -rf "$T"/calls/* "$T/answers" "$T/n" "$T/shim.out" "$T/shim.err"
  mkdir -p "$T/answers"
  : >"$T/n"
  cat >"$T/bin/gh" <<'S'
#!/usr/bin/env bash
n=$(($(cat "$T/n") + 1)); echo "$n" >"$T/n"
for a in "$@"; do printf "%s " "$a" >>"$T/calls/gh"; done
printf "\n" >>"$T/calls/gh"
# The answer is a script of the case, read here, so an answer may print itself
# with a command that fills a $ of a value in.
. "$T/answers/$n.sh"
S
  chmod +x "$T/bin/gh"
}
# How many times the stub was called: its own count, which no answer moves.
calls() { cat "$T/n" 2>/dev/null || echo 0; }
# What the stub was called with, one call per line.
seen() { cat "$T/calls/gh" 2>/dev/null || true; }
# The shim, run with its two streams sent to files of their own.
run_shim() { # <args...>
  T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0)
  t_run "$shim $* >'$T/shim.out' 2>'$T/shim.err'"
  T_ENV=()
}
retry="gh-shim: rate limited, trying once more in 0 s"

t_case "a call that succeeds is made once, and its output and status come back"
stub_reset
answer 1 "the issue" "" 0
run_shim "pr view 7"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the issue"
t_eq "$(cat "$T/shim.err")" ""
t_eq "$(calls)" 1

t_case "HTTP 429 then success is called twice and answers the second call"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
run_shim "pr comment 7 --body hi"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the issue"
t_eq "$(cat "$T/shim.err")" "$retry"
t_eq "$(calls)" 2
t_eq "$(seen)" "pr comment 7 --body hi 
pr comment 7 --body hi "

t_case "HTTP 429 every time is called twice and answers the second call's status"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "" "HTTP 429: Too Many Requests" 1
run_shim "pr view 7"
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.out")" ""
t_eq "$(cat "$T/shim.err")" "$retry
HTTP 429: Too Many Requests"
t_eq "$(calls)" 2

t_case "a 403 whose rate limit sits on the next line is retried"
stub_reset
answer 1 "" "HTTP 403: Forbidden\nAPI rate limit exceeded for 203.0.113.5." 1
answer 2 "the issue" "" 0
run_shim "api repos/acme/widget"
t_eq "$t_rc" 0
t_contains "$(cat "$T/shim.err")" "$retry"
t_eq "$(calls)" 2

t_case "a failure that is no rate limit is made once and answered as it was"
stub_reset
answer 1 "" "HTTP 404: Not Found" 1
run_shim "pr view 7"
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.out")" ""
t_eq "$(cat "$T/shim.err")" "HTTP 404: Not Found"
t_eq "$(calls)" 1

t_case "the words of the rate limit are read across lines and in any case"
stub_reset
answer 1 "" "HTTP 429 RATE limit\nexceeded" 1
answer 2 "the issue" "" 0
run_shim "pr view 7"
t_eq "$t_rc" 0
t_eq "$(calls)" 2

t_case "a call that reads standard input is not retried"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0)
t_run "printf hi | $shim pr comment 7 --body-file - >'$T/shim.out' 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.out")" ""
t_eq "$(cat "$T/shim.err")" "HTTP 429: Too Many Requests"
t_eq "$(calls)" 1
t_lacks "$(cat "$T/shim.err")" "trying once more"

t_case "a call whose argument ends in =- is not retried"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0)
t_run "printf hi | $shim pr comment 7 --body-file=- >'$T/shim.out' 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.out")" ""
t_eq "$(cat "$T/shim.err")" "HTTP 429: Too Many Requests"
t_eq "$(calls)" 1
t_lacks "$(cat "$T/shim.err")" "trying once more"

t_case "an argument ending in =- that is no stdin read is still retried"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
run_shim "pr comment 7 --body=hi"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the issue"
t_eq "$(cat "$T/shim.err")" "$retry"
t_eq "$(calls)" 2

t_case "an argument ending in @- is not retried"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0)
t_run "printf hi | $shim api repos/acme/widget/issues/7/comments -F body=@- >'$T/shim.out' 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.out")" ""
t_eq "$(cat "$T/shim.err")" "HTTP 429: Too Many Requests"
t_eq "$(calls)" 1
t_lacks "$(cat "$T/shim.err")" "trying once more"

# In a TMPDIR of the case's own: the $T/tmp that t_run gives holds what the
# file's other runs left there.
t_case "the shim leaves no temporary file of its own"
stub_reset
answer 1 "" "HTTP 429: Too Many Requests" 1
answer 2 "the issue" "" 0
mkdir -p "$T/shim-tmp"
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0 TMPDIR="$T/shim-tmp")
t_run "$shim pr view 7 >/dev/null 2>&1; echo rc=\$?"
T_ENV=()
t_eq "$t_out" "rc=0"
t_eq "$(calls)" 2
t_eq "$(ls -A "$T/shim-tmp")" ""

t_case "gh is called with the token the container holds"
if [ ! -r "$token" ]; then
  t_skip "no token readable at $token: the container's case cannot be made here"
else
  stub_reset
  # The one answer whose text is named as a $ of a value rather than written
  # out: the printf of the stub fills it in, so gh is seen with the token of the
  # container, which is what a real gh holds.
  printf '%s\n' 'printf %s "token=[$GH_TOKEN]"' >"$T/answers/1.sh"
  printf '%s\n' 'printf %s "" >&2' >>"$T/answers/1.sh"
  printf '%s\n' 'exit 0' >>"$T/answers/1.sh"
  run_shim "pr view 7"
  t_eq "$(cat "$T/shim.out")" "token=[$(cat "$token")]"
fi

t_case "gh's own status comes back from a call that is not a rate limit"
stub_reset
answer 1 "" "a refusal" 7
run_shim "pr view 7"
t_eq "$t_rc" 7

t_case "shellcheck -s sh reads the shim"
# scripts/test.sh lints this shim and host/shim/gh with shellcheck -x, which
# takes the shell from the shebang. Here the shell is named by hand: the shim is
# written in sh, and a bash-only construct is what -s sh says something about.
t_run "shellcheck -s sh '$shim'"
t_eq "$t_rc" 0
t_eq "$t_out" ""

# A read-only instance (#608): the shim of a container given TEHAS_READ_ONLY=1.
# The host shim (host/shim/gh) keeps the same rule, so every call runs that one
# first, over the same stub, and the two must answer alike.
ro_said() { echo "$t_rc:$(seen)"; cat "$T/shim.out" "$T/shim.err"; }
ro_shim() { # <args...>
  local host
  T_ENV=(TEHAS_HOME="$T" TEHAS_GH_TOKEN=dummy TEHAS_READ_ONLY=1)
  t_run "$T_ROOT/host/shim/gh $* >'$T/shim.out' 2>'$T/shim.err'"
  host=$(ro_said) && rm -f "$T/calls/gh" && : >"$T/n"
  T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0 TEHAS_READ_ONLY=1 PI_ENSEMBLE_WORKSPACE_ROOT="$T/ws")
  t_run "$shim $* >'$T/shim.out' 2>'$T/shim.err'"
  T_ENV=()
  t_eq "$host" "$(ro_said)"
}
# Each of the three takes its calls as one line of words apiece. A call known to
# write: no call reaches the recording fake, and the caller is answered 0 with
# the words it would have been.
refused() { # <call...>
  local call one two _
  for call in "$@"; do
    stub_reset
    ro_shim "$call"
    t_eq "$t_rc" 0
    t_eq "$(seen)" ""
    t_eq "$(cat "$T/shim.out")" ""
    read -r one two _ <<<"$call"
    t_eq "$(cat "$T/shim.err")" "read-only: would gh $one $two"
  done
}
# An api call the guard cannot account for: no call reaches gh, and the status is
# no success, with a line that says why, so that empty output is never taken for
# an answer.
unread() { # <call...>
  local call
  for call in "$@"; do
    stub_reset
    ro_shim "$call"
    t_eq "$t_rc" 64
    t_eq "$(seen)" ""
    t_eq "$(cat "$T/shim.out")" ""
    t_contains "$(cat "$T/shim.err")" "read-only: would gh api "
    t_contains "$(cat "$T/shim.err")" "not run, "
  done
}
# A read: gh runs once and its answer comes back.
reads() { # <call...>
  local call
  for call in "$@"; do
    stub_reset
    answer 1 "the answer" "" 0
    ro_shim "$call"
    t_eq "$t_rc" 0
    t_eq "$(cat "$T/shim.out")" "the answer"
    t_eq "$(calls)" 1
  done
}

t_case "read-only: the reads a cycle makes still reach gh"
reads "issue view 7 --json body" "pr list --head feature/issue-7" "pr view 12" "api repos/acme/widget/issues/7/comments" \
  "api -X GET repos/acme/widget/pulls -f state=open" "api graphql -f query='query { viewer { login } }'" "auth git-credential" \
  "repo clone acme/widget" "auth setup-git"

t_case "read-only: a call that may write is not run, and the shim says what it would have done"
refused "issue comment 7 --body hi" "issue edit 7 --add-label x" "pr create --title t --body b" "pr merge 12" "label create x" \
  "api -X POST repos/acme/widget/issues/7/labels" "api repos/acme/widget/issues/7/comments -f body=hi" \
  "api --method=PATCH repos/acme/widget/issues/7" "api graphql -f query='mutation { addComment }'" "release upload v1 a.tgz" "repo edit" \
  "api -H Accept:x -f body=hi repos/acme/widget" "api --header Accept:x -X POST repos/acme/widget" \
  "api --hostname ghe.example.com -f body=hi repos/acme/widget" "api --header=Accept:x --method=POST repos/acme/widget" \
  "api --hostname=ghe.example.com --method=DELETE repos/acme/widget"

t_case "read-only: a write that reads standard input is refused before it reads it"
stub_reset
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_READ_ONLY=1)
t_run "printf hi | $shim issue comment 7 --body-file - 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 0
t_eq "$(seen)" ""
t_eq "$(cat "$T/shim.err")" "read-only: would gh issue comment"

t_case "read-only: a refused pr create leaves the pull request's text in the workspace's git directory"
stub_reset
rm -rf "$T/ws"
git init -q "$T/ws"
printf 'The body.\nTwo lines.\n' >"$T/body.md"
ro_shim "pr create --title 'Fix the thing' --head feature/issue-7 --body-file '$T/body.md'"
t_eq "$t_rc" 0
t_eq "$(seen)" ""
t_eq "$(cat "$T/ws/.git/tehas-read-only-pr.md")" "# Fix the thing

Branch: feature/issue-7

The body.
Two lines."
t_eq "$(git -C "$T/ws" status --porcelain)" ""

# A field or a method written joined to its flag is still a field or a method:
# each case below runs the shim under the read-only environment against a fake
# gh that records its calls, and a refused call must leave the record empty.
t_case "read-only: an api ask with a field joined to --field= or --raw-field= is refused"
refused "api --field=body=hi repos/acme/widget/issues" "api --raw-field=body=hi repos/acme/widget/issues"

t_case "read-only: an api ask with an input joined to --input= is refused"
printf 'body=hi\n' >"$T/parts.json"
refused "api --input=@$T/parts.json repos/acme/widget/issues"

t_case "read-only: an api ask with a field joined to -f or -F, alone or inside a short cluster, is refused"
refused "api -fbody=hi repos/acme/widget/issues" "api -Fkey=value repos/acme/widget/issues" \
  "api -ifbody=hi repos/acme/widget/issues" "api -iFkey=value repos/acme/widget/issues"

t_case "read-only: an api ask with a method joined inside a short cluster is refused"
refused "api -iXPOST repos/acme/widget/issues"

# The method of a word stands at its flag position and nowhere else, and a GET
# beside a graphql ask or a mutation word is held back as a write.

t_case "read-only: an api ask with a cluster of a field flag and X gives no method to the next word"
refused "api -fX GET repos/acme/widget/issues"

t_case "read-only: an api ask whose field value ends in X gives no method to the next word"
refused "api -Fname=X GET repos/acme/widget/issues"

t_case "read-only: an api ask with a field first in a cluster ending in X gives no method to the next word"
refused "api -fiX GET repos/acme/widget/issues"

t_case "read-only: a graphql ask carries a mutation beside a plain GET"
refused "api graphql -X GET -f a mutation query"

t_case "read-only: an api ask with a method joined after a field flag is still a field"
refused "api -fX=GET repos/acme/widget/issues"

t_case "read-only: an api ask whose field value holds an X, its flag short or long, is no method word"
refused "api -Fbody=XGET repos/acme/widget/issues" "api --field=aX=GET repos/acme/widget/issues"

t_case "read-only: an api ask whose input name holds an X is no method word"
refused "api --input=bodyXGET repos/acme/widget/issues" "api --input=@bodyXGET repos/acme/widget/issues"

t_case "read-only: a graphql ask carries a mutation beside a joined GET"
refused "api graphql -XGET -f 'query=mutation{x}'" "api graphql -f 'query=mutation{x}'" \
  "api graphql -X GET -f 'query=mutation{x}' --jq .x"

# Told apart from a call known to write. An abbreviation of a listed word stays unknown.

t_case "read-only: a long flag the rule cannot read is held back and says so"
unread "api --frobnicate=x repos/acme/widget/issues" "api --frobnicate repos/acme/widget/issues" \
  "api --meth=POST repos/acme/widget/issues" "api --inp=file repos/acme/widget/issues" \
  "api --raw-fi=field=a repos/acme/widget/issues" "api --heade Accept:x repos/acme/widget/issues" \
  "api --head Accept:x repos/acme/widget/issues" "api --hostnam ghe.example.com repos/acme/widget/issues"

t_case "read-only: the long flags a read may carry keep answering"
reads "api --jq repos/acme/widget/issues" "api --template repos/acme/widget/issues" \
  "api --cache repos/acme/widget/issues" "api --paginate repos/acme/widget/issues" \
  "api --include repos/acme/widget/issues" "api --silent repos/acme/widget/issues" \
  "api --jq .id repos/acme/widget/issues" "api --cache 30 repos/acme/widget/issues" \
  "api --jq=.id repos/acme/widget/issues" "api --template=t repos/acme/widget/issues" \
  "api --cache=@30 repos/acme/widget/issues" "api -i repos/acme/widget/issues" \
  "api --paginate -X GET repos/acme/widget/issues" "api --jq=@-.id repos/acme/widget/issues" \
  "api -H Accept:x repos/acme/widget/issues" "api -HAccept:x repos/acme/widget/issues" \
  "api -H Accept:application/vnd.github+json repos/acme/widget/issues" \
  "api --header Accept:x repos/acme/widget/issues" "api --header=Accept:x repos/acme/widget/issues" \
  "api --hostname ghe.example.com repos/acme/widget/issues" "api --hostname=ghe.example.com repos/acme/widget/issues" \
  "api --hostname ghe.example.com -X GET repos/acme/widget/issues"
for flag in --paginate --include --silent; do
  for word in 1 0 t f T F true false TRUE FALSE True False; do reads "api $flag=$word repos/acme/widget/issues"; done
done

t_case "read-only: a boolean flag with a word no boolean parser takes is held back and says so"
unread "api --paginate=@- repos/acme/widget/issues" "api --include=x repos/acme/widget/issues" \
  "api --silent=yes repos/acme/widget/issues"

t_case "read-only: a header beside a plain endpoint read is a read"
reads "api -H=Accept:x repos/acme/widget/issues" "api -iH Accept:x repos/acme/widget/issues" \
  "api repos/acme/widget/pulls/7 -H Accept:application/vnd.github.diff" \
  "api repos/acme/widget/pulls/7 -HAccept:application/vnd.github.diff" \
  "api -H Accept:x -H X-GitHub-Api-Version:2022-11-28 repos/acme/widget/issues" \
  "api -X GET -H Accept:mutation/x -f state=open repos/acme/widget/issues" \
  "api graphql --header GraphQL-Features:sub_issues -f query=query { viewer { login } }"

t_case "read-only: a header speaks for no field and no method beside it"
refused "api -H Accept:x -f body=hi repos/acme/widget/issues" "api --header Accept:x -X POST repos/acme/widget/issues" \
  "api --header=Accept:x --method=DELETE repos/acme/widget/issues/7" "api -HAccept:x -XPATCH repos/acme/widget/issues/7" \
  "api graphql -H Accept:x -f 'query=mutation{x}'"
unread "api -X GET graphql -H Accept:x -f 'query=query{x}'"

t_case "read-only: a flag that is not on the read list is held back and says so"
unread "api repos/acme/widget/issues --verbose" "api repos/acme/widget/issues --slurp" \
  "api repos/acme/widget/issues -X GET -h" "api repos/acme/widget/issues -i=x" "api repos/acme/widget/issues --" \
  "api repos/acme/widget/issues --method" "api repos/acme/widget/issues --jq" "api -X HEAD repos/acme/widget/issues"

t_case "read-only: a call known to write is told as before, whatever else it carries"
refused "api repos/acme/widget/issues -f body=hi --verbose" "api -X POST repos/acme/widget/issues --slurp" \
  "api --hostname ghe.example.com repos/acme/widget/issues -f body=hi" \
  "api --hostname=ghe.example.com --method=DELETE repos/acme/widget" \
  "api graphql --hostname ghe.example.com -f 'query=mutation{x}'" "api graphql --jq .mutation -f 'query=mutation{x}'"

t_case "read-only: a read that names its preview is a read"
reads "api -X GET repos/acme/widget/issues -p corsair" "api -X GET repos/acme/widget/issues -pcorsair" \
  "api repos/acme/widget/issues --preview corsair,nebula" "api repos/acme/widget/issues --preview=corsair" \
  "api -X GET repos/acme/widget/issues -i=true" "api repos/acme/widget/issues -i=0"

t_case "read-only: a filter in every spelling, whatever letters it holds, leaves a read a read"
reads "api repos/acme/widget/issues -q.files" "api repos/acme/widget/issues -q=.full_name" \
  "api repos/acme/widget/issues -iq .X" "api repos/acme/widget/issues -tXf" \
  "api repos/acme/widget/issues --jq= -X GET" "api repos/acme/widget/issues -iiX GET -f state=open" \
  "api repos/acme/widget/issues -X=GET -f state=open" \
  "api -X GET search/code -f q=x --jq .mutation" "api repos/acme/widget/issues -X GET -q.mutation" \
  "api repos/acme/widget/issues -X GET --template=mutation" "api repos/acme/widget/issues -X GET --cache mutation" \
  "api graphql -f query=query{x} -q .data.__schema.mutationType" "api graphql --field 'query=query{a:repository(x:1){id}}'"

t_case "read-only: a header that carries a login, or that cannot be read, is held back and says so"
for call in "-H graphql" "--header graphql" "-H Accept" "-H= " "--header=" "-H :x" "-H @headers.txt" "-H" "--header" \
  "-H Authorization:x" "-Hauthorization:x" "--header=AUTHORIZATION:x" "-X GET --header Cookie:a=b" \
  "-H=cookie:a=b" "-H Proxy-Authorization:x" "-X POST -H Authorization:x"; do
  unread "api repos/acme/widget/issues $call"
done
t_contains "$(cat "$T/shim.err")" "login"
# The line never prints what a header carries.
unread "api -HAuthorization:not-a-secret repos/acme/widget"
t_lacks "$(cat "$T/shim.err")" "not-a-secret"

t_case "read-only: a field cluster beside a new read flag is still a write"
refused "api --paginate -f body=hi repos/acme/widget/issues"

t_case "read-only: a graphql word a flag carries as its value says nothing of its own"
# The word after a flag that takes its value from the next word is that
# flag's value: a filter, a template or an age asked for the word graphql
# is a shaped read, not a graphql ask. It wakes no graphql rule, and the
# field and method words around it decide the call.
refused "api --jq graphql -f body=x repos/acme/widget/issues" "api --template graphql -f body=x repos/acme/widget/issues" \
  "api --cache graphql -f body=x repos/acme/widget/issues" "api -q graphql -f body=x repos/acme/widget/issues" \
  "api -t graphql -f body=x repos/acme/widget/issues" "api -iq graphql -f body=x repos/acme/widget/issues" \
  "api --jq graphql --method POST repos/acme/widget/issues"

t_case "read-only: a graphql word that is a flag's value keeps the read a read"
reads "api --jq graphql repos/acme/widget/issues" "api --template graphql repos/acme/widget/issues" \
  "api --cache graphql repos/acme/widget/issues" "api -q graphql repos/acme/widget/issues" \
  "api --jq graphql -X GET repos/acme/widget/issues" "api -q graphql -X GET repos/acme/widget/issues" \
  "api -X GET repos/acme/widget/issues --header Accept:mutation/x" "api -X GET repos/acme/widget/issues --jq .mutation"

t_case "read-only: a graphql query from a file or standard input is held back and says so"
# The query text decides a graphql ask only where the check can read it. An
# input flag, or a field carrying the at-file form or a bare dash, carries
# the query where the check cannot see it, so such an ask is held back. A GET
# does not speak for a query the check cannot read, and a plain query beside an
# input flag does not make the file speak.
unread "api graphql --input q.json" "api graphql --input=q.json" "api graphql --input -" \
  "api graphql -f query=@evil.graphql" "api graphql -F query=@evil.graphql" "api graphql --field query=@evil.graphql" \
  "api graphql --field=query=@evil.graphql" "api graphql --raw-field query=@-" "api graphql -f query=-" \
  "api graphql -if query=@evil.graphql" "api graphql --input q.json -f 'query=query { viewer { login } }'" \
  "api graphql -f query=@evil.graphql -X GET repos/acme/widget"
# The variable flag carries no query: what stands after it names a variable,
# so the ask holds no document the check can read.
unread "api graphql -F 'query=query { viewer { login } }'" "api graphql -Fquery='query=query { viewer { login } }'"
# The last assignment is what gh sends: a query the check can read that a
# later assignment takes the at sign or the bare dash in is held back, in
# every form a field arrives, the variable flag included.
unread "api graphql -f 'query=query { viewer { login } }' -f query=@evil.graphql" \
  "api graphql -f 'query=query { viewer { login } }' -f query=-" \
  "api graphql -f 'query=query { viewer { login } }' --field=query=@evil.graphql" \
  "api graphql -f 'query=query { viewer { login } }' -F query=@evil.graphql" \
  "api graphql -f 'query=query { viewer { login } }' -Fquery=@evil.graphql"
# A long word the check cannot read blocks the read grant as well: no call
# carries a word the check cannot account for, GET or graphql. An
# abbreviation of the host flag is such a word, the whole flag is not.
unread "api graphql -f 'query=query { viewer { login } }' --hostnam evil.example" \
  "api graphql -f 'query=query { viewer { login } }' --fi=query=@evil.graphql"

t_case "read-only: a graphql query given plain still answers as a read"
reads "api graphql -f query=query { viewer { login } }" \
  "api graphql --field query=query { viewer { login } }" \
  "api graphql --raw-field=query=query { viewer { login } }" \
  "api graphql -f query=query { viewer { login } } --paginate" \
  "api graphql -f query=@evil.graphql -f query=query { viewer { login } }"

t_case "read-only: a project, a branch, a check or a search is read whatever its name"
reads "api graphql -F owner=acme -F name=mutation-lab -F number=7 -f 'query=query{x}'" \
  "api graphql --raw-field=name=Mutation --field head=fix-mutation -f 'query=query{x}'" \
  "api graphql -iiFname=mutation-lab -f=head=mutation=x -f 'query=query{x}'" \
  "api graphql -F name=@mutation.txt -F 'head={branch}-mutation' -f 'query=query{x}'" \
  "api graphql -f operationName=mutationTypes -f 'query=query{x}'" \
  "api -X GET repos/acme/widget/pulls -f head=acme:fix-mutation" "api -X GET search/issues -f q=mutation" \
  "api -X GET repos/acme/widget/commits/x/check-runs -f check_name=mutation-tests"
refused "api graphql -F name=mutation-lab -f 'query=mutation{x}'" "api graphql -F name=mutation-lab -F 'query=mutation{x}'" \
  "api repos/acme/widget/issues -f title=mutation-lab"

t_case "read-only: a field or a file the guard cannot account for is held back and says so, whatever its name"
unread "api graphql -f 'names[]=mutation-lab' -f 'query=query{x}'" "api graphql -f 'a[query]=mutation-lab' -f 'query=query{x}'" \
  "api graphql -f =name=mutation-lab -f 'query=query{x}'" "api graphql -f mutation-lab -f 'query=query{x}'" \
  "api graphql -f mutation-lab=x -f 'query=query{x}'" "api graphql -f query=@mutation.graphql" \
  "api graphql --input mutation.json" "api graphql -F name=mutation-lab -f query=@q.graphql" \
  "api graphql -F name=mutation-lab -f 'query=query{x}' --verbose" "api -X GET repos/acme/widget/pulls -f 'heads[]=mutation-lab'" \
  "api -X GET repos/acme/widget/pulls -f query=mutation-lab"

t_case "read-only: a path is read with a GET whatever its name, and the word graphql keeps its meaning"
reads "api -X GET repos/acme/mutation-lab/pulls" "api repos/acme/widget/branches/fix-mutation -iXGET" \
  "api --method=GET 'search/issues?q=mutation'" "api -X POST -X GET repos/acme/graphql-mutation-lab"
refused "api -X GET -X POST repos/acme/mutation-lab/pulls" "api repos/acme/mutation-lab/issues -f title=x" \
  "api -fX=GET repos/acme/mutation-lab/issues"
unread "api -X GET mutation" "api -X GET '/graphql?query=mutation{x}'" \
  "api -X GET 'https://api.github.com/graphql?query=mutation{x}'" "api -X GET graphql repos/acme/mutation-lab" \
  "api graphql repos/acme/mutation-lab -f 'query=query{x}'" \
  "api -X GET repos/acme/mutation-lab -f 'query=mutation{x}'" "api -X GET repos/acme/mutation-lab --verbose" \
  "api -X GET repos/acme/widget --input mutation/x.json"

t_case "read-only: a graphql query with the word in its text is held and says what to do, a mutation is refused"
for query in '{repository(name:"mutation-lab",owner:"acme"){id}}' '{__schema{mutationType{name}}}' \
  'query{a(b:"} mutation {"){id}} query B{x}' 'query{x} # mutation{x}' 'query{a(b:"\""){id}} mutation{x}'; do
  unread "api graphql -f 'query=$query'"
  t_contains "$(cat "$T/shim.err")" "holds the word mutation: give such a name as a field, -F name=..."
done
for query in 'query A{x} mutation B{y}' 'fragment F on T{a{b}} ,mutation{y}' '# a note
 mutation{x}' \
  '{a(b:"""{ " {"""){id}} mutation{y}'; do refused "api graphql -f 'query=$query'"; done

t_case "read-only: a POST beside graphql says what no method says"
reads "api graphql -X POST -f 'query=query{x}'" "api graphql -f 'query=query{x}' --method POST" \
  "api -XPOST graphql -f 'query=query{x}'" "api graphql -X PUT -iX=post -f 'query=query{x}'"
refused "api graphql -X POST -f 'query=mutation{x}'" "api graphql -X POST -X PUT -f 'query=query{x}'" \
  "api graphql -X DELETE -f 'query=query{x}'" "api -X POST /graphql -f 'query=query{x}'"
unread "api graphql -X POST -f 'query=query{mutationType}'" "api graphql -X POST -f query=@q.graphql" \
  "api graphql -X POST --input q.json" "api graphql -X POSTS -f 'query=query{x}'" "api graphql -X GET -f 'query=query{x}mutation{y}'" \
  "api graphql -X POST -X GET -f 'query=query{x}'" "api graphql -f 'query=mutation{x}' -f 'query=query{x}'"

t_case "without read-only a write goes to gh as before"
stub_reset
answer 1 "done" "" 0
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_READ_ONLY=0 TEHAS_RELAY_DIR="$T/no-relay")
t_run "$shim issue comment 7 --body hi"
T_ENV=()
t_eq "$(calls)" 1

# The relay (host/sandbox/gh-shim): a cycle's issue writes go through the host:
# the shim asks tehas-ask of the sandbox directory, first on the PATH of this
# section. The fake host keeps the whole first ready request at $T/asked and
# answers into res.<pid>, as the host of test/tehas_ask_test.sh answers tehas-ask.
export PATH="$T_ROOT/host/sandbox:$PATH"
relay=$T/relay
same_bytes() { # <file> <text>
  t_eq "$(od -An -c "$1" | tr -s ' ')" "$(printf %s "$2" | od -An -c | tr -s ' ')"
}
relay_reset() {
  stub_reset
  rm -rf "$relay" "$T/asked" && mkdir -p "$relay" && printf 'The body.\nTwo lines.\n' >"$T/body.md"
}
relay_host() { # <rc> <out> <err>
  relay_reset
  (
    for _ in $(seq 100); do
      for r in "$relay"/req.*/ready; do
        [ -e "$r" ] || continue
        d=$(dirname "$r")
        pid=$(basename "$d" | cut -d. -f2)
        cp -R "$d" "$T/asked"
        rm -rf "$d"
        mkdir "$relay/res.$pid"
        printf '%s' "$2" >"$relay/res.$pid/out"
        printf '%s' "$3" >"$relay/res.$pid/err"
        printf '%s\n' "$1" >"$relay/res.$pid/rc"
        : >"$relay/res.$pid/done"
        exit 0
      done
      sleep 0.1
    done
  ) &
}
relay_shim() { # <args...>
  T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0 TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT="${wait:-5}")
  t_run "$shim $* >'$T/shim.out' 2>'$T/shim.err'"
  T_ENV=(); wait
}
# The write the host answered: the status of the shim, the names of the request
# in order, the bytes of each field, no call of the gh stub, and the relay drained.
asked_is() { # <rc> <names> [<field> <bytes>]...
  t_eq "$t_rc" "$1"
  t_eq "$(find "$T/asked" -mindepth 1 -maxdepth 1 -printf '%f\n' | sort | tr '\n' ' ')" "$2 "
  shift 2
  while [ $# -gt 0 ]; do
    same_bytes "$T/asked/$1" "$2"
    shift 2
  done
  t_eq "$(seen)" ""
  t_eq "$(ls -A "$relay")" ""
}
# A refused call: exit 64, one line on standard error, nothing asked, no gh.
relay_refused() { # <args...>
  relay_reset; relay_shim "$@"
  t_eq "$t_rc" 64
  t_eq "$(wc -l <"$T/shim.err")" 1
  t_eq "$(seen)" ""
  t_eq "$(ls -A "$relay")" ""
}

t_case "relay: an issue write carries the fields gh named, and the host answers for it"
relay_host 3 posted said
relay_shim "issue create -t T -b B"
t_eq "$(cat "$T/shim.out")" "posted"
t_eq "$(cat "$T/shim.err")" "said"
asked_is 3 "body op ready title" op open title T body B
relay_host 0 posted ""
relay_shim "issue create --title T --body-file '$T/body.md'"
asked_is 0 "body op ready title" body "The body.
Two lines.
"
relay_host 0 posted ""
relay_shim "issue create --title=T --body-file=$T/body.md"
asked_is 0 "body op ready title" title T
relay_host 0 posted ""
relay_shim "issue comment 3 -F '$T/body.md'"
asked_is 0 "body no op ready" op comment no 3 body "The body.
Two lines.
"
for flags in "-F -" "--body-file=-"; do
  relay_host 0 posted ""
  T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=5)
  t_run "printf 'from stdin' | $shim issue comment 3 $flags >'$T/shim.out' 2>'$T/shim.err'"
  T_ENV=(); wait
  t_eq "$t_rc" 0
  same_bytes "$T/asked/body" "from stdin"
  t_eq "$(seen)" ""
done
relay_host 0 posted ""
relay_shim "issue edit 3 --title X --body Y"
asked_is 0 "body no op ready title" op edit no 3 title X body Y
relay_host 0 posted ""
relay_shim "issue edit '#7' -R acme/widget -b t"
asked_is 0 "body no op project ready" no 7 project acme/widget body t
relay_host 0 posted ""
relay_shim "issue edit https://github.com/acme/widget/issues/8 --title New"
asked_is 0 "no op project ready title" no 8 project acme/widget title New
relay_host 0 posted ""
relay_shim "issue edit 9 --body=hello"
asked_is 0 "body no op ready" op edit body hello
# A body or a title ending in the at sign and a dash, or an equals sign and
# a dash, is text: it rides its field whole and never takes the standard-input
# road, which stands beside the relay path and is not crossed by these words.
relay_host 0 posted ""
relay_shim "issue create -t 'x=-' -b 'fix@-'"
asked_is 0 "body op ready title" op open title "x=-" body "fix@-"
# A body that begins with a dash is the value of its flag, carried as text.
relay_host 0 posted ""
relay_shim "issue edit 5 -b '-dash'"
asked_is 0 "body no op ready" op edit no 5 body "-dash"
# The body file read from standard input keeps every line of it, whole.
relay_host 0 posted ""
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=5)
t_run "printf 'line one.\nline two.\n' | $shim issue comment 4 --body-file=- >'$T/shim.out' 2>'$T/shim.err'"
T_ENV=(); wait
t_eq "$t_rc" 0
same_bytes "$T/asked/body" "line one.
line two.
"
t_eq "$(seen)" ""
# The project may stand after the verb too, in every spelling: the host is
# told which project a write names, whichever side of the verb it stood on.
relay_host 0 posted ""
relay_shim "issue create -t T -b B -R other/repo"
asked_is 0 "body op project ready title" op open title T body B project other/repo
relay_host 0 posted ""
relay_shim "issue edit 3 --repo other/repo -b t"
asked_is 0 "body no op project ready" op edit no 3 project other/repo body t
relay_host 0 posted ""
relay_shim "issue edit 3 --repo=other/repo -b t"
asked_is 0 "body no op project ready" op edit no 3 project other/repo body t
# And the same before the issue word and between it and the verb: gh reads
# the flag from anywhere, so the shim carries it from anywhere.
relay_host 0 posted ""
relay_shim "-R other/repo issue comment 7 -b t"
asked_is 0 "body no op project ready" op comment no 7 project other/repo body t
relay_host 0 posted ""
relay_shim "issue -R other/repo comment 7 -b t"
asked_is 0 "body no op project ready" op comment no 7 project other/repo body t
# new files the issue as create does.
relay_host 0 posted ""
relay_shim "issue new -t T -b B"
asked_is 0 "body op ready title" op open title T body B
# An empty title is handed on as written: the field stands empty and the
# host decides what an empty title means.
relay_host 0 posted ""
relay_shim "issue create --title= -b B"
asked_is 0 "body op ready title" op open title '' body B
# A title or a body ending in a line feed rides its field whole.
relay_host 0 posted ""
relay_shim "issue edit 6 -t 'T
' -b 'B
'"
asked_is 0 "body no op ready title" op edit no 6 title "T
" body "B
"

t_case "relay: a word the host cannot carry, or a write missing its text, is refused in one line"
for call in "issue comment 3 --assignee bob" "issue comment 3 --label x" "issue create 7 --title T --body B" "issue edit abc" "issue edit '#x'" \
  "issue edit https://github.com/acme/widget/8 --title T" "issue edit https://github.com/acme/widget/issues/9 -R other/thing --title T" \
  "issue edit 3 -t A --title B" "issue edit 3 -t" "issue create --title T" "issue create --body B" "issue comment 3" \
  "issue edit 3 --label tehas:ready" "issue comment 3 -b x -" "issue edit 3 -b one -b two" "issue edit 3 -F x -F y" \
  "issue edit 3 4" "issue edit https://github.com/acme/widget/issues/9/comments" "issue edit 123456789012345678901" \
  "issue --json title create -t T" "--paginate issue create -t T" "-R a/b issue -R c/d create -t T" \
  "issue edit https://github.com/acme/widget/issues/9 --repo other/thing -t T" \
  "issue create -t T -b B -R other/repo -R more/repo"; do
  relay_refused "$call"
  t_contains "$(cat "$T/shim.err")" "tehas-ask"
done

t_case "relay: a read is not relayed, and without the relay directory a write goes to gh"
relay_reset
answer 1 "the issue" "" 0
relay_shim "issue view 3"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the issue"
t_eq "$(calls)" 1
t_eq "$(ls -A "$relay")" ""
stub_reset
answer 1 "the issue" "" 0
relay_shim "issue -R acme/widget view 3"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the issue"
t_eq "$(calls)" 1
t_eq "$(ls -A "$relay")" ""
# A command that is none of the three writes keeps every word gh had, even
# one carrying the project flag twice: the counting of projects speaks only
# once the verb is known to be a cycle write.
stub_reset
answer 1 "the prs" "" 0
relay_shim "-R a/b -R c/d pr list"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the prs"
t_eq "$(seen)" "-R a/b -R c/d pr list "
t_eq "$(calls)" 1
t_eq "$(ls -A "$relay")" ""
stub_reset
answer 1 "the prs" "" 0
relay_shim "pr list -R a/b -R c/d"
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" "the prs"
t_eq "$(seen)" "pr list -R a/b -R c/d "
t_eq "$(calls)" 1
t_eq "$(ls -A "$relay")" ""
stub_reset
answer 1 "done" "" 0
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_RELAY_DIR="$T/no-relay")
t_run "$shim issue comment 7 --body hi"
T_ENV=()
t_eq "$(calls)" 1

t_case "relay: with the read-only flag nothing is asked of the host"
relay_reset
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_GH_RETRY_WAIT=0 TEHAS_RELAY_DIR="$relay" TEHAS_READ_ONLY=1)
t_run "$shim issue create -t T -b B >'$T/shim.out' 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 0
t_eq "$(cat "$T/shim.out")" ""
t_contains "$(cat "$T/shim.err")" "read-only"
t_eq "$(seen)" ""
t_eq "$(ls -A "$relay")" ""

t_case "relay: no answer within TEHAS_RELAY_WAIT is exit 1 naming tehas-ask and the relay"
relay_reset
wait=1 relay_shim "issue comment 3 --body hi"
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.err")" "tehas-ask: the host did not answer the relay"
t_eq "$(seen)" ""
relay_reset
T_ENV=(TEHAS_GH_BIN="$T/bin/gh" TEHAS_RELAY_DIR="$relay" TEHAS_RELAY_WAIT=1)
t_run "sh -c 'mkdir \"\$1/res.\$\$\" && echo 0 >\"\$1/res.\$\$/rc\" && : >\"\$1/res.\$\$/done\" && exec \"\$2\" issue comment 3 -F \"\$3\"' sh '$relay' '$shim' '$T/body.md' 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 1
t_eq "$(cat "$T/shim.err")" "tehas-ask: the host did not answer the relay"
t_eq "$(ls -A "$relay")" ""

t_done
