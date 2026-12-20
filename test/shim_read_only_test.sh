#!/usr/bin/env bash
# Tests for host/shim/gh: the gh of a host, which runs gh itself with the
# GitHub App's token. The laws here are those of the read-only marker of the
# host (#608): a call known to write is refused before gh runs, the shim says
# what it would have done, and the run ends well so the work goes on; an api
# call the guard cannot account for ends 64; a read runs gh as any other. The
# gh of a container keeps the same rule in the kit of the provider plugin, with
# the plugin's own tests.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

shim="$T_ROOT/host/shim/gh"

# gh is a stub that keeps its calls and answers one line.
cat >"$T/bin/gh" <<'S'
#!/bin/sh
printf '%s\n' "$*" >>"$T/calls/gh"
echo "the answer"
S
chmod +x "$T/bin/gh"
stub_reset() { rm -f "$T/calls/gh" "$T/shim.out" "$T/shim.err"; }
# What the stub was called with, one call per line.
seen() { t_calls gh; }
calls() { seen | grep -c . || true; }
# The shim, run with its two streams sent to files of their own.
run_shim() { # <args...>
  T_ENV=(TEHAS_HOME="$T" TEHAS_GH_TOKEN=dummy TEHAS_READ_ONLY=1)
  t_run "$shim $* >'$T/shim.out' 2>'$T/shim.err'"
  T_ENV=()
}
# Each of the three takes its calls as one line of words apiece. A call known to
# write: no call reaches the recording fake, and the caller is answered 0 with
# the words it would have been.
refused() { # <call...>
  local call one two _
  for call in "$@"; do
    stub_reset
    run_shim "$call"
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
    run_shim "$call"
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
    run_shim "$call"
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
T_ENV=(TEHAS_HOME="$T" TEHAS_GH_TOKEN=dummy TEHAS_READ_ONLY=1)
t_run "printf hi | $shim issue comment 7 --body-file - 2>'$T/shim.err'"
T_ENV=()
t_eq "$t_rc" 0
t_eq "$(seen)" ""
t_eq "$(cat "$T/shim.err")" "read-only: would gh issue comment"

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

t_done
