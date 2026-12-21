//! What the tests of the poll share, as test/dispatch_lib.sh and
//! test/dispatch_procs_lib.sh once did: `tehasbot dispatch` through the console,
//! with tehas-dispatch beside it, against a stub gh, the real store and a
//! scratch checkout of acme/widget whose default branch is main.
//!
//! The world starts as reset() made it: #7 labelled tehas:ready by alice, one
//! slot, a slice of 20 GiB with nothing in it and 40 GB of disk. Fixtures are
//! files in `fx/`, named as the stubs read them (the comments of GH and PAGE
//! say which); every stub records its calls in `calls/<name>`.

#![allow(dead_code)] // each test file uses a part of this module

pub mod replies;
pub mod words;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::fs::{self, File};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Once;
use tehas_core::home::{Home, Live, State, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, link_exe, write_exe};

/// The answers of the stub gh, run by the wrapper in `gh_stub`. `$T/fx/...`
/// are the fixtures; a call reads the words past `$2` through `rest_verb`
/// and `rest_path`.
const GH: &str = r####"# rest_verb, rest_path: the verb and the path of a call of the form
# gh api -X <verb> <path> ... The words of the call reach this body only
# through a name given here: the plain positional parameters of the body are
# filled in when t_stub writes the stub, so only $1, $2 and $* can be read
# directly.
rest_verb=$3
rest_path=$4
# edit_fails <the change as gh issue edit would say it>: GitHub refuses a
# label change of the tickets port as $fx/edit-fails and $fx/edit-fails-on
# refuse the same change made with gh issue edit, so a case names it once.
edit_fails() {
  local on
  if [ -e "$T/fx/edit-fails" ]; then refuse; fi
  [ -s "$T/fx/edit-fails-on" ] || return 0
  on=$(<"$T/fx/edit-fails-on")
  case "$1" in *"$on"*) refuse ;; esac
}
# refuse: GitHub answers that this account may not make the change.
refuse() {
  echo "gh: Forbidden (HTTP 403)" >&2
  exit 1
}
# fails <fixture> [<fixture of a countdown>]: exit 1 when the first names an
# outage, or while the second holds a count above 0, which it lowers.
fails() {
  local left
  if [ -s "$T/fx/${2:-none}" ]; then
    left=$(<"$T/fx/$2")
    [ "$left" -gt 0 ] || return 0
    echo $((left - 1)) >"$T/fx/$2"
    refuse
  fi
  [ ! -e "$T/fx/$1" ] || refuse
}
# The write log of the host shim (host/shim/gh), when a case keeps one: a line for
# each write, in the format of the shim.
if [ -e "$T_GITHUB_WRITES" ]; then
  case "$1 $2" in
    "issue edit" | "issue comment" | "api -X") printf "%s\t%s %s\tacme/widget\t-\t0\t-\n" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$1" "$2" >>"$T_GITHUB_WRITES" ;;
  esac
fi
# rest_comments <n>: the comments of #n as GitHub's REST pages list them.
# A case's answer stands in either shape it wrote: the GraphQL comment
# answer (the nodes of the read) or its REST list; either way the page
# holds the ids, links, users and times GitHub's pages hold.
rest_comments() {
  local n="$1"
  if [ -r "$T/fx/comments-$n.json" ]; then
    jq -c --arg n "$n" '[.data.repository.issue.comments.nodes // []
        | to_entries[] | .value as $c | (.key + 4001) as $fallback
      | ($c.databaseId // $fallback) as $id
      | ($c.createdAt // "2000-01-01T00:00:00Z") as $cr
      | {id: $id, node_id: ("IC_" + ($id | tostring)),
         html_url: ("https://github.com/acme/widget/issues/\($n)#issuecomment-" + ($id | tostring)),
         user: ({login: ($c.author.login // "nobody")}
                + (if ($c.author | has("databaseId")) then {id: $c.author.databaseId} else {} end)),
         body: ($c.body // ""),
         created_at: $cr,
         updated_at: ($c.lastEditedAt // $cr)}] | sort_by(.id)' \
      "$T/fx/comments-$n.json"
  elif [ -r "$T/fx/icomments-$n.json" ]; then
    jq -c --arg n "$n" '[.[] | .id as $id
      | (.created_at // "2000-01-01T00:00:00Z") as $cr | (.user // {}) as $u
      | {id: $id, node_id: (.node_id // ("IC_" + ($id | tostring))),
         html_url: (.html_url // ("https://github.com/acme/widget/issues/\($n)#issuecomment-" + ($id | tostring))),
         user: ($u + {login: ($u.login // "nobody")}),
         body: (.body // ""),
         created_at: $cr,
         updated_at: (.updated_at // $cr)}] | sort_by(.id)' \
      "$T/fx/icomments-$n.json"
  else
    echo '[]'
  fi
}
# all_comment_answers: every comment any case wrote, each with the issue it
# stands on and its editor and history as far as the case named them: the
# source of a nodes(ids:) answer.
all_comment_answers() {
  { for f in "$T"/fx/comments-*.json; do
      [ -r "$f" ] || continue
      n=$(basename "$f" .json); n=${n#comments-}
      jq -c --arg n "$n" '.data.repository.issue.comments.nodes // []
        | .[] | . + {issue: ($n | tonumber)}' "$f"
    done
    for f in "$T"/fx/icomments-*.json; do
      [ -r "$f" ] || continue
      n=$(basename "$f" .json); n=${n#icomments-}
      jq -c --arg n "$n" '.[] | {databaseId: .id, issue: ($n | tonumber),
          author: {login: (((.user // {}).login) // "nobody"),
                   databaseId: (((.user // {}).id) // null)},
          body: .body,
          createdAt: .created_at,
          lastEditedAt: (if .updated_at != null and .updated_at != .created_at then .updated_at else null end),
          editor: (if .updated_at != null and .updated_at != .created_at
                   then {login: (((.user // {}).login) // "nobody"), databaseId: (((.user // {}).id) // null)}
                   else null end)}' "$f"
    done; } | jq -s '.'
}
# not_found: say what GitHub says for a path it does not have, and fail.
not_found() { echo "message: Not Found" >&2; exit 1; }
case "$1 $2" in
  "repo view") if [ -e "$T/fx/gh-stderr-fails" ]; then
      cat "$T/fx/gh-stderr" >&2 2>/dev/null; exit 1; fi
    cat "$T/fx/repo.json" || exit 1 ;;
  # The state of an issue, which the poll reads before it posts a planning
  # turn, and the plain read of an issue for every other caller; both reach
  # this arm. The state read asks GitHub for the one field state and is told
  # from the plain read by the position of that word, not a substring test: the
  # page read of the poll is also a gh call whose query text holds the word
  # states, so a substring match would answer that GraphQL read here. Only a
  # call that names state beside --json is the state read. Its answer and the
  # plain read are said below.
  "issue view")
    asks_state=""
    prev=""
    for a in "$@"; do
      if [ "$prev" = --json ] && [ "$a" = state ]; then asks_state=1; fi
      prev=$a
    done
    if [ -n "$asks_state" ]; then
      # The state of an issue, which the poll reads before it posts a planning
      # turn. A case that means a closed issue writes fx/state-<n>.json and that
      # file answers the read; an issue no case closed is open, as an issue of
      # GitHub that no one closed is. The quotes are escaped with a backslash,
      # as the body loses a single quote and a bare backslash on the way here,
      # and no bare $ appears, which the test shell would expand.
      if [ -f "$T/fx/state-$3.json" ]; then
        cat "$T/fx/state-$3.json" || exit 1
      else
        jq -cn "{state: \"OPEN\"}"
      fi
    elif [ -f "$T/fx/issue-$3.json" ]; then
      cat "$T/fx/issue-$3.json" || exit 1
    else
      # No answer: a whole read of an issue no case wrote is a read that
      # fails. The control issue's whole read was the only one that came
      # here without a fixture, and it has left the poll.
      echo "issue view $3: no fixture" >&2
      exit 1
    fi ;;
  "issue list")
    # The closed issues console tidy run searches for, when a case names some.
    case "$*" in *"--state closed"*) [ ! -e "$T/fx/closed.json" ] || exec cat "$T/fx/closed.json" ;; esac
    case "$*" in
      *awaiting-merge*) cat "$T/fx/awaiting.json" || exit 1 ;;
      *tehas:ready*) cat "$T/fx/ready.json" || exit 1 ;;
      *tehas:blocked*) cat "$T/fx/blocked.json" 2>/dev/null || echo "[]" ;;
      *tehas:running*) cat "$T/fx/marked.json" || exit 1 ;;
      *tehas:question*) cat "$T/fx/asking.json" || exit 1 ;;
      *tehas:plan*) cat "$T/fx/plans.json" || exit 1 ;;
      *tehas:refine*) cat "$T/fx/refines.json" 2>/dev/null || echo "[]" ;;
      *) echo "[]" ;;
    esac ;;
  "api user") cat "$T/fx/user.json" || exit 1 ;;
  # The repository itself: the poll asks its name, which a rename changes
  # while the id stands.
  "api repos/acme/widget") cat "$T/fx/repo.json" 2>/dev/null || exit 1 ;;
  # An account by its login, and by its id: a person, carol unless a case
  # names another for the id. The tail gives each login its id.
  "api users/"*) [ ! -e "$T/fx/users-fails" ] || refuse
    case " $* " in *" --jq "*) ;; *) printf '{"login":"%s","type":"User"}\n' "${2#users/}" ;; esac ;;
  "api user/"*) id=${2#user/}
    printf '{"login":"%s","type":"User","id":%s}\n' "$(cat "$T/fx/user-$id" 2>/dev/null || echo carol)" "$id" ;;
  # The label of a pull request, through the REST issues endpoint: a mark adds
  # it, an unmark takes it off. A mark fails while $fx/mark-fails-times counts
  # down, or at once when the file is there but holds nothing, so a case can
  # say the first two marks fail and the third works. An unmark fails on
  # $fx/unmark-fails. $fx/label-missing makes either answer 404, as GitHub
  # does for a label the repository has not got.
  # A call of gh api -X. The path of a label call is the fourth argument and
  # the verb the third, both read through the names assigned above: $1 and $2
  # of the case hold only "api" and "-X", and a pattern may not name them.
  # A mark adds tehas:refreshing to a pull request and an unmark takes it off,
  # both through the REST issues endpoint. A mark fails while
  # $fx/mark-fails-times counts down, or at once when that file is there but
  # holds nothing, so a case can say the first two marks fail and the third
  # works. An unmark fails on $fx/unmark-fails. $fx/label-missing makes either
  # answer 404, as GitHub does for a label the repository has not got.
  "api -X")
    case "$rest_verb ${rest_path%%:*}" in
      "POST repos/acme/widget/issues/"*/assignees)
        n=${rest_path#repos/acme/widget/issues/}
        who=$(jq -r '.assignees[0] // empty' <<<"$input" 2>/dev/null)
        edit_fails "issue edit ${n%%/*} --repo acme/widget --add-assignee $who"
        jq -cn --argjson n "${n%%/*}" --arg who "$who" \
          '{number: $n, html_url: "https://github.com/acme/widget/issues/\($n)", assignees: [{login: $who, type: "User"}]}' ;;
      "POST repos/acme/widget/issues/"*/labels)
        [ ! -e "$T/fx/label-missing" ] || not_found
        n=${rest_path#repos/acme/widget/issues/}
        # The approval on record as the claim's mark goes on, as for gh
        # issue edit below.
        case "${6#*=}" in *:running) TEHAS_HOME=$T/home/tehas "$T/store-bin" approval-current "${n%%/*}" >"$T/calls/approved.at-mark" 2>/dev/null ;; esac
        # The planning record as the issue is marked as planning.
        case "${6#*=}" in tehas:planning) TEHAS_HOME=$T/home/tehas "$T/store-bin" plan-show "${n%%/*}" >"$T/calls/record.at-mark" 2>/dev/null ;; esac
        edit_fails "issue edit ${n%%/*} --repo acme/widget --add-label ${6#*=}"
        fails mark-fails mark-fails-times ;;
      "DELETE repos/acme/widget/issues/"*/labels/*)
        [ ! -e "$T/fx/label-missing" ] || not_found
        n=${rest_path#repos/acme/widget/issues/}
        label=${rest_path##*/}
        edit_fails "issue edit ${n%%/*} --repo acme/widget --remove-label $(printf '%b' "${label//%/\\x}")"
        [ ! -e "$T/fx/unmark-fails" ] || refuse ;;
      # A comment as the Rust poll posts it, with its method said. Its id
      # is 4002, or what $fx/post-id-<n> holds for issue n: alone when the
      # poll asks for the id alone, else as the comment GitHub made.
      # $fx/post-fails: GitHub refuses it, so it was not made.
      "POST repos/acme/widget/issues/"*/comments)
        [ ! -e "$T/fx/post-fails" ] || { echo "gh: Validation Failed (HTTP 422)" >&2; exit 1; }
        n=${rest_path#repos/acme/widget/issues/}
        n=${n%%/*}
        # What was said, kept apart for `World::said`.
        printf '%s\0' "$body" >>"$T/calls/said-$n"
        id=$(cat "$T/fx/post-id-$n" 2>/dev/null || echo 4002)
        case " $* " in *" .id "*) echo "$id" ;;
          *) printf '{"id":%s,"html_url":"https://github.com/acme/widget/issues/%s#issuecomment-%s"}\n' "$id" "$n" "$id" ;;
        esac ;;
      # A comment's edit as the code host's adapter sends it, after its read
      # below: the text sent is kept for `World::edited`, and the answer is
      # $fx/rcomment-<id>.json with that text. $fx/patch-fails fails it.
      "PATCH repos/acme/widget/issues/comments/"*)
        fails patch-fails
        printf '%s\0' "$body" >>"$T/calls/edited-${rest_path##*/}"
        jq -c --arg b "$body" '.body = $b' "$T/fx/rcomment-${rest_path##*/}.json" || exit 1 ;;
      # An edit of an issue's own text or state, as the tickets port sends
      # it: kept in calls/patched-<n> for `World::patched`, answered as the
      # issue it made. $fx/patch-fails refuses it.
      "PATCH repos/acme/widget/issues/"[0-9]*)
        n=${rest_path#repos/acme/widget/issues/}
        case "$n" in */*) fails patch-fails ;; *)
          fails patch-fails
          # The edit in gh's words, so edit_fails names it as a case does.
          if [ "$(jq -r '.state // empty' <<<"$input")" = closed ]; then
            edit_fails "issue close $n --repo acme/widget"
          else
            edit_fails "issue edit $n --repo acme/widget $(jq -r '[if .title then "--title \(.title)" else empty end,
              if .body then "--body \(.body)" else empty end] | join(" ")' <<<"$input")"
          fi
          printf '%s\0' "$input" >>"$T/calls/patched-$n"
          jq -c --argjson n "$n" '{number: $n, html_url: "https://github.com/acme/widget/issues/\($n)",
            title: "an issue", body: "", state: "open"} + .' <<<"$input" ;;
        esac ;;
      # A part linked under its parent. $fx/part-fails refuses it.
      "POST repos/acme/widget/issues/"*/sub_issues)
        fails part-fails
        n=${rest_path#repos/acme/widget/issues/}
        printf '%s\n' "$input" >>"$T/calls/parts-${n%%/*}"
        echo "{}" ;;
      *) fails patch-fails ;;
    esac ;;
  # The parent of an issue: none, unless a case writes $fx/parent-<n>.json.
  "api repos/acme/widget/issues/"*/parent)
    n=${2#repos/acme/widget/issues/}
    cat "$T/fx/parent-${n%%/*}.json" 2>/dev/null || not_found ;;
  # The reviews and inline comments of a pull request, as REST lists them,
  # page by page as the code host's adapter asks.
  "api repos/acme/widget/pulls/"*"/reviews?per_page=100"* | "api repos/acme/widget/pulls/"*"/comments?per_page=100"*)
    n=${2#repos/acme/widget/pulls/}
    case "$2" in */reviews*) f=reviews ;; *) f=inline ;; esac
    cat "$T/fx/$f-${n%%/*}.json" 2>/dev/null || echo "[]" ;;
  # A pull request as a case wrote it, open with its address when the case
  # did not say, and with the labels $fx/refreshing.json lists for it when
  # the case named none of its own.
  "api repos/acme/widget/pulls/"*) n=${2##*/}
    rf=$(cat "$T/fx/refreshing.json" 2>/dev/null || echo '[]')
    pr=$(cat "$T/fx/pull-$n.json" 2>/dev/null || echo '{}')
    jq -c --argjson n "$n" --argjson rf "$rf" 'if type == "object" then
        . + {number: (.number // $n), state: (.state // "open"),
          html_url: (.html_url // "https://github.com/acme/widget/pull/\($n)"),
          labels: (.labels // [$rf[]? | select(.number == $n) | .labels[]?])}
      else . end' <<<"$pr" 2>/dev/null || printf '%s\n' "$pr" ;;
  # Who may write: everyone, unless a case writes $fx/perm-<login>.json.
  "api repos/acme/widget/collaborators/"*"/permission")
    n=${2#repos/acme/widget/collaborators/}
    cat "$T/fx/perm-${n%%/*}.json" 2>/dev/null || echo "{\"permission\":\"write\",\"role_name\":\"write\"}" ;;
  "api repos/acme/widget/issues/"*"/comments") [ ! -e "$T/fx/post-fails" ] || exit 1; echo 4002 ;;
  "api repos/acme/widget/issues/"*"/comments?per_page=100&page="*)
    # The adapter's pages of a ticket's notes: the case's answer stands in
    # either shape it wrote, and the page holds what GitHub's pages hold.
    # $fx/icomments-fails makes this read fail as it fails the plain one.
    [ ! -e "$T/fx/icomments-fails" ] || exit 1
    n=${2#repos/acme/widget/issues/}
    n=${n%%/*}
    n=${n%%\?*}
    a=$(rest_comments "$n"); printf '%s\n' "$a" ;;
  "api repos/acme/widget/issues/"*"/comments?per_page=100"*)
    # The start's own list of the issue's comments, gh's paginated read. It
    # is answered, as ever, by the REST list the case wrote alone.
    n=${2#repos/acme/widget/issues/}
    n=${n%%/*}
    n=${n%%\?*}
    # None written is none at all; $fx/icomments-fails makes the read fail.
    [ ! -e "$T/fx/icomments-fails" ] || exit 1
    cat "$T/fx/icomments-$n.json" 2>/dev/null || echo "[]" ;;
  # One comment, as the code host's adapter reads it before its edit: what
  # `World::comments_of` wrote, else not there.
  "api repos/acme/widget/issues/comments/"*)
    cat "$T/fx/rcomment-${2##*/}.json" 2>/dev/null || not_found ;;
  "api repos/acme/widget/issues/"*)
    n=${2#repos/acme/widget/issues/}
    case "$n" in
      # A label event carries the ids and the stamp the page's timeline
      # gives it (page-stub.sh), unless the case wrote them (a null too).
      */*) f="$T/fx/events-${n%/events*}.json"
        jq -c --argjson n "${n%%/*}" 'def two($x): ($x | tostring) as $t | if ($t | length) < 2 then "0" + $t else $t end;
          if type != "array" then error("not a list") else to_entries | map(.key as $k | .value
          | if type == "object" and (.event == "labeled" or .event == "unlabeled") then
            . + {created_at: (if has("created_at") then .created_at else ("2020-01-01T" + two($k / 3600 | floor) + ":"
                  + two($k % 3600 / 60 | floor) + ":" + two($k % 60) + "Z") end),
                 node_id: (.node_id // "LE_\($n)_\($k)")}
            + (if (.label | type) == "object" then {label: ({node_id: (if .label | has("id") then .label.id
                  else "LA_" + (.label.name // "" | tostring | ltrimstr("tehas:")) end)} + .label)} else {} end)
            else . end) end' "$f" 2>/dev/null || cat "$f" || exit 1 ;;
      # What the number is: an open issue, unless a case writes the fixture.
      # It carries tehas:running when the list of marked issues names it.
      *)
        [ ! -e "$T/fx/work-fails" ] || exit 1
        # One number alone, for a poll that cannot read that issue.
        [ ! -e "$T/fx/work-$n-fails" ] || exit 1
        url="https://github.com/acme/widget/issues/$n"
        # The issue's own count of its comments: the pages of them are
        # read by that count.
        cnt=$(rest_comments "$n" | jq length)
        # A case's issue, with the address and text a write's read of it
        # needs when the case wrote none.
        # The fields of an issue every read of the tickets port needs, where
        # the case wrote none: its title, times and id (1000 past its number).
        # The keys a whole ticket read parses are required, not optional:
        # the body, the close time and the assignees of the issue are named
        # even when the case wrote none.
        if [ "$n" = 1 ] && [ -e "$T/fx/issue-1.json" ]; then
          base=$(jq -c --arg url "$url" --argjson cnt 0 '{number: 1, body: "", title: "an issue", id: 1001,
            created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z", comments: $cnt} +
            . + {html_url: (.html_url // $url), state: ((.state // "OPEN") | ascii_upcase),
            closed_at: (.closed_at // null), assignees: (.assignees // [])}' \
            "$T/fx/issue-1.json")
        elif [ -e "$T/fx/work-$n.json" ]; then
          base=$(jq -c --arg url "$url" --argjson n "$n" --argjson cnt "$cnt" 'if type == "object" then {number: $n, state: "open", title: "an issue",
            created_at: "2026-01-01T00:00:00Z", updated_at: "2026-01-01T00:00:00Z", labels: [], id: (1000 + $n), comments: $cnt}
            + . + {html_url: (.html_url // $url), body: (.body // ""), closed_at: (.closed_at // null),
            assignees: (.assignees // [])} else . end' \
            "$T/fx/work-$n.json" 2>/dev/null || cat "$T/fx/work-$n.json")
        else
          # The state of a case that means a closed issue, read from the
          # same fixture that answers `gh issue view`, lowercased to the rest
          # shape the port reads. A closed issue that names no close time is
          # left without one, as GitHub's read is when it has none.
          st=$(jq -r '(.state // "open") | ascii_downcase' "$T/fx/state-$n.json" 2>/dev/null || echo open)
          cs=$(jq -r '.closed_at // empty' "$T/fx/state-$n.json" 2>/dev/null)
          # A case that means the marks of the issue on the ticket read
          # writes $fx/labels-<n>.json; else the read carries the running
          # mark when the list of marked issues names it, as before.
          if [ -e "$T/fx/labels-$n.json" ]; then
            lab=$(cat "$T/fx/labels-$n.json")
          else
            lab=$(jq -c 'if any(.[]?; type == "object" and .number == '"$n"') then [{name: "tehas:running"}] else [] end' "$T/fx/marked.json" 2>/dev/null || echo "[]")
          fi
          base=$(jq -c --argjson n "$n" --arg url "$url" --argjson cnt "$cnt" --arg st "$st" --arg cs "$cs" --argjson lab "$lab" "{number: \$n, state: \$st, html_url: \$url, body: \"\", title: \"an issue\", id: (1000 + \$n),
            created_at: \"2026-01-01T00:00:00Z\", updated_at: \"2026-01-01T00:00:00Z\", comments: \$cnt, closed_at: (if \$cs == \"\" then null else \$cs end), assignees: [],
            labels: \$lab}" "$T/fx/marked.json" 2>/dev/null || echo "{\"number\":$n,\"state\":\"$st\",\"html_url\":\"$url\",\"body\":\"\",\"title\":\"an issue\",\"id\":$((1000 + n)),\"created_at\":\"2026-01-01T00:00:00Z\",\"updated_at\":\"2026-01-01T00:00:00Z\",\"closed_at\":null,\"assignees\":[],\"labels\":$lab,\"comments\":$cnt}")
        fi
        # The whole ticket and the plain view of it are read from this one
        # answer, so the text a case wrote as the issue's view answers the
        # read too. Its text answers the read; its state and labels do not:
        # the list fixtures keep what the lists say. An answer that is no
        # object is given as written, so the read fails, as it failed the
        # view it was made for.
        if [ ! "$n" = 1 ] && [ -e "$T/fx/issue-$n.json" ]; then
          if jq -e 'type == "object"' "$T/fx/issue-$n.json" >/dev/null 2>&1; then
            base=$(jq -c --argjson base "$base" '$base + {body: (.body // $base.body), title: (.title // $base.title)}' "$T/fx/issue-$n.json")
          else
            base=$(cat "$T/fx/issue-$n.json")
          fi
        fi
        printf '%s\n' "$base" ;;
    esac ;;
  # The check runs of a name on the head commit of the branch, and the
  # commit's statuses, as the code host adapter reads them.
  # The workflow runs of the head commit, as the code host adapter folds the
  # check runs by workflow (#3251): none, so each suite keeps its own key.
  "api repos/acme/widget/actions/runs?"*)
    [ ! -e "$T/fx/runs-refused" ] || { cat "$T/fx/runs-refused" >&2; exit 1; }
    cat "$T/fx/runs.json" 2>/dev/null || echo "{\"total_count\":0,\"workflow_runs\":[]}" ;;
  "api repos/acme/widget/commits/"*)
    case "$2" in
      */status\?*) cat "$T/fx/statuses.json" 2>/dev/null || echo "{\"total_count\":0,\"statuses\":[]}" ;;
      *)
        [ ! -e "$T/fx/checks-fails" ] || exit 1
        [ ! -e "$T/fx/checks-refused" ] || { cat "$T/fx/checks-refused" >&2; exit 1; }
        [ ! -e "$T/fx/checks-hangs" ] || exec sleep 20
        cat "$T/fx/checks.json" 2>/dev/null || echo "{\"total_count\":0,\"check_runs\":[]}" ;;
    esac ;;
  "api graphql")
    n=$(printf "%s\n" "$@" | sed -n "s/^number=//p")
    case "$*" in
      # The head commit of a branch and the checks of a name on it, in the
      # one question the code host adapter asks: checks-question.json, else
      # no checks (tests/synthetic/branch-checks/). A refused read answers
      # GitHub's FORBIDDEN, and the adapter asks the long way, the REST
      # reads below.
      *"checkSuites"*)
        [ ! -e "$T/fx/checks-fails" ] || exit 1
        [ ! -e "$T/fx/checks-hangs" ] || exec sleep 20
        if [ -e "$T/fx/checks-refused" ] || [ -e "$T/fx/runs-refused" ]; then
          echo "{\"data\":null,\"errors\":[{\"type\":\"FORBIDDEN\"}]}"
          cat "$T/fx/checks-refused" "$T/fx/runs-refused" >&2 2>/dev/null; exit 1
        fi
        cat "$T/fx/checks-question.json" 2>/dev/null || cat "$T/branch-checks-none.json" ;;
      # The head commit of a branch, as the code host adapter asks it.
      *"qualifiedName"*) b=$(printf "%s\n" "$@" | sed -n "s|^ref=refs/heads/||p")
        cat "$T/fx/branch.json" 2>/dev/null ||
          echo "{\"data\":{\"repository\":{\"ref\":{\"name\":\"$b\",\"prefix\":\"refs/heads/\",\"target\":{\"__typename\":\"Commit\",\"oid\":\"0123456789abcdef0123456789abcdef01234567\"}}}}}" ;;
      # The open work, as the console's board adapter asks for it: the open
      # issues, 25 a page, each node holding what its work item holds.
      *"first: 25, after"*) if [ -e "$T/fx/gh-stderr-fails" ]; then
          cat "$T/fx/gh-stderr" >&2 2>/dev/null; exit 1; fi
        "$T/page-stub" || exit 1 ;;
      # The closed issues that still carry the running mark, as the tickets
      # port's list of them asks: closedRunning of the queue.
      *"filterBy:"*) "$T/closed-stub" || exit 1 ;;
      # The open pull requests of the repository, with their bodies, as the
      # code host's list of changes asks: what the hold of rule 6 reads.
      # $fx/pulls-fails makes the retry's list of them unreadable: it fails
      # only the code host's read of the bot's changes, the question that
      # names all three states, and not the queue's open list.
      *"pullRequests(first: 100"*) case "$*" in *"-f states[]=OPEN -f states[]=MERGED -f states[]=CLOSED "*) [ ! -e "$T/fx/pulls-fails" ] || exit 1 ;; esac; "$T/pulls-stub" || exit 1 ;;
      # The repository's marks with their node ids.
      *"labels(first: 100, after"* ) if [ -r "$T/fx/labels.json" ]; then
          jq -c . "$T/fx/labels.json" | page_of labels
        else
          echo '[]' | page_of labels
        fi ;;
      # The owner's issue types.
      *"issueTypes(first: 100"*) if [ -r "$T/fx/issue-types.json" ]; then
          jq -c . "$T/fx/issue-types.json" | page_of issueTypes
        else
          echo '[]' | page_of issueTypes
        fi ;;
      # The comment pages and the editors and histories behind them come
      # from the REST reads above: the poll reads a comment nowhere here.
      # The editors and histories of comments, by their node ids: each
      # asked id answered as GitHub answers it, in the order asked, from
      # the comment the case wrote for it. comment-edits.json, when a case
      # wrote it, answers whole as it stands. It is asked before the body
      # histories of the issues below, whose query holds the same words.
      *"nodes(ids:"*) [ ! -e "$T/fx/comment-edits-fail" ] || exit 1
        if [ -e "$T/fx/comment-edits.json" ]; then
          cat "$T/fx/comment-edits.json"
        else
          ids=$(printf '%s\n' "$@" | sed -n 's/^ids\[\]=//p')
          all=$(all_comment_answers)
          acc='[]'
          for id in $ids; do
            d=${id#IC_}
            one=$(jq -c --arg d "$d" --argjson all "$all" '
              def acct(a): {__typename: (if ((a.login // "") | test("bot")) then "Bot" else "User" end),
                            login: (a.login // "nobody"),
                            databaseId: (a.databaseId // ((a.login // "nobody") | sub("\\[bot\\]$";"") | explode | add))};
              ($all | map(select(.databaseId == ($d | tonumber)))) as $m
              | (if ($m | length) == 0 then null else $m[0] end) as $c
              | if $c == null then null else
                  ($c.createdAt // "2000-01-01T00:00:00Z") as $cr
                | ($c.lastEditedAt // $cr) as $le
                | ($c.author // {login: "nobody"}) as $au
                | ($c.editor // $au) as $ed
                | ((($c.userContentEdits // {}).nodes) // [$ed]) as $h
                | {__typename: "IssueComment",
                   id: ("IC_" + $d),
                   databaseId: ($d | tonumber),
                   url: ("https://github.com/acme/widget/issues/" + ($c.issue | tostring) + "#issuecomment-" + $d),
                   createdAt: $cr,
                   lastEditedAt: $c.lastEditedAt,
                   editor: (if $c.lastEditedAt then acct($ed) else null end),
                   userContentEdits: {totalCount: (($h | length) + 1),
                     nodes: ((($h // []) | map({editedAt: (.editedAt // $le),
                                                deletedAt: null,
                                                diff: ($c.body // ""),
                                                editor: acct(.editor // $ed)}))
                            + [{editedAt: $cr, deletedAt: null, diff: ($c.body // ""), editor: acct($au)}])}}
                end' <<<"$all")
            acc=$(jq -c --argjson one "$one" '. + [$one]' <<<"$acc")
          done
          printf '{"data":{"nodes":%s}}' "$acc"
        fi ;;
      # The body edit histories of a chunk of issues, as the GitHub adapter
      # asks them, one slot s<k> an issue: edits-<n>.json when a case wrote
      # it, else the last edit of edit-<n>.json (or edit.json) alone, each
      # with the text as created, oldest and last. edits-errors.json, when a
      # case wrote it, is GitHub's errors beside the data, and gh exits 1.
      *"userContentEdits(first"*) [ ! -e "$T/fx/edits-fail" ] || exit 1
        acc="{}"
        for kn in $(for a in "$@"; do case "$a" in use*=true) k=${a#use}; k=${k%=true}; for b in "$@"; do case "$b" in "n$k="*) echo "$k:${b#n"$k"=}" ;; esac; done ;; esac; done); do
          s=${kn%%:*}; k=${kn#*:}
          f="$T/fx/edit-$k.json"
          [ -r "$f" ] || f="$T/fx/edit.json"
          one=$(jq -c --argjson k "$k" --slurpfile e <(cat "$T/fx/edits-$k.json" 2>/dev/null || echo null) ".data.repository.issue | (.createdAt // \"2000-01-01T00:00:00Z\") as \$c | {number: \$k, createdAt: \$c, lastEditedAt, userContentEdits: (\$e[0] // if .lastEditedAt then {totalCount: 2, nodes: [{editedAt: .lastEditedAt, editor, diff: \"\"}, {editedAt: \$c, editor: .author, diff: \"\"}]} else {totalCount: 0, nodes: []} end)}" "$f") || exit 1
          acc=$(jq -c --arg k "s$s" --argjson one "$one" ". + {(\$k): \$one}" <<<"$acc") || exit 1
        done
        if [ -r "$T/fx/edits-errors.json" ]; then
          jq -c --slurpfile e "$T/fx/edits-errors.json" "{data: {repository: .}, errors: \$e[0]}" <<<"$acc"
          exit 1
        fi
        echo "{\"data\":{\"repository\":$acc}}" ;;
      # The states of the issues a tehas:blocked comment names.
      # Pull requests by number, a slot s<k> each, as the code host
      # reads a few changes: each node as pulls.json's list gives it, or
      # null for a number it does not hold.
      *": pullRequest(number: "*) all=$("$T/pulls-stub") || exit 1
        acc='{"databaseId":111}'
        for kn in $(for a in "$@"; do case "$a" in use*=true) k=${a#use}; k=${k%=true}; for b in "$@"; do case "$b" in "n$k="*) echo "$k:${b#n"$k"=}" ;; esac; done ;; esac; done); do
          s=${kn%%:*}; k=${kn#*:}
          acc=$(jq -c --argjson all "$all" --arg s "$s" --arg k "$k" '. + {("s" + $s): ([$all.data.repository.pullRequests.nodes[] | select(.number == ($k | tonumber))] | first)}' <<<"$acc") || exit 1
        done
        echo "{\"data\":{\"repository\":$acc}}" ;;
      # One pull request, as a refresh reads it at the start.
      *"pullRequest(number"*) cat "$T/fx/pull-$n.json" || exit 1 ;;
      *issueOrPullRequest*) [ ! -e "$T/fx/blockers-fail" ] || exit 1
        cat "$T/fx/blockers.json" || exit 1 ;;
      # The pull requests that close the issue: none, unless a case writes them.
      *closedByPullRequestsReferences*)
        [ ! -e "$T/fx/prs-fails" ] || exit 1
        cat "$T/fx/prs-$n.json" 2>/dev/null || cat "$T/fx/prs.json" || exit 1 ;;
      # The ticket read whole, and a history read apart: what stands beside
      # an issue, and its events of the kinds asked, answered from the same
      # fixtures the page's timeline reads.
      *"events: timelineItems"*) "$T/issue-stub" "$n" || exit 1 ;;
      
      # The ticket each issue is a part of, as the GitHub adapter asks it
      # beside the issues' REST reads, one slot s<k> an issue: none.
      *") { number parent { number repository"*) acc=""
        for kn in $(for a in "$@"; do case "$a" in use*=true) k=${a#use}; k=${k%=true}; for b in "$@"; do case "$b" in "n$k="*) echo "$k:${b#n"$k"=}" ;; esac; done ;; esac; done); do
          s=${kn%%:*}; k=${kn#*:}
          acc="$acc,\"s$s\":{\"number\":$k,\"parent\":null}"
        done
        echo "{\"data\":{\"repository\":{${acc#,}}}}" ;;
      *) cat "$T/fx/edit-$n.json" 2>/dev/null || cat "$T/fx/edit.json" || exit 1 ;;
    esac ;;
  "issue edit")
    # What the host had on record at the moment an issue was marked as planning:
    # the session as the store gives it.
    case "$*" in *"--add-label tehas:planning"*) TEHAS_HOME=$T/home/tehas "$T/store-bin" plan-show "$3" >"$T/calls/record.at-mark" 2>/dev/null ;; esac
    # And the approval on record at the moment an issue was marked as running,
    # as approval-view shapes it: .approval the one waiting, .current the
    # one of the last start.
    case "$*" in *"--add-label tehas:running"*) TEHAS_HOME=$T/home/tehas "$T/store-bin" approval-current "$3" >"$T/calls/approved.at-mark" 2>/dev/null ;; esac
    [ ! -e "$T/fx/edit-fails" ] || exit 1
    # An edit whose arguments contain the text in edit-fails-on fails.
    if [ -s "$T/fx/edit-fails-on" ]; then
      case "$*" in *"$(<"$T/fx/edit-fails-on")"*) cat "$T/fx/gh-stderr" >&2 2>/dev/null; exit 1 ;; esac
    fi ;;
  "pr list") [ ! -e "$T/fx/pr-fails" ] || exit 1
    # The pull requests marked tehas:refreshing.
    case "$*" in *tehas:refreshing*) cat "$T/fx/refreshing.json" 2>/dev/null || echo "[]"; exit 0 ;; esac
    # gh filters by --author before it prints, and what --json lists names no
    # author at all. A fixture that does name one stands for a pull request
    # GitHub left out: one of another account, or one with no account behind
    # it (a deleted one), which --author matches no name of.
    if [ -e "$T/fx/prlist.json" ]; then
      au=$(printf "%s\n" "$@" | sed -n "/^--author$/{n;p;}")
      jq -c --arg au "$au" "[.[] | select((has(\"author\") | not)
        or ((.author.login // \"\") == \$au))]" "$T/fx/prlist.json"
    else echo "[]"; fi ;;
esac"####;

/// The open work, as the console's board adapter asks for one page of it,
/// made from the fixtures: the lists name the issues and their labels,
/// events-<n>.json their label events, work-<n>.json and edit-<n>.json (or
/// edit.json) their text, parts and blockers, prs-<n>.json (or prs.json) the
/// pull requests that close them, and issue-<n>.json with a state their
/// state and labels. A cycle that holds its lock is marked running by the
/// bot, and a label a list gives an issue stands labelled by the bot when
/// the case wrote no event of it: on GitHub the two agree, and the adapter
/// refuses an item whose carried marks its timeline does not vouch for.
const PAGE: &str = include_str!("../fixtures/page-stub.sh");

/// The closed issues that still carry the running mark, as the tickets
/// port's list of them asks: closedRunning of the queue. Every closed entry
/// of a list carries it here, as on GitHub a list entry carries its label.
const CLOSED: &str = include_str!("../fixtures/closed-stub.sh");

/// The open pull requests of the repository, as the code host's list of
/// changes asks with its bodies: what the hold of rule 6 reads. A case
/// writes them in `fx/pulls.json`, each as GitHub's own shape gives it.
const PULLS: &str = include_str!("../fixtures/pulls-stub.sh");

/// One issue as the ticket read whole and a history read apart ask it:
/// what stands beside the issue, and its events of the kinds asked, from
/// the same fixtures the page's timeline reads. A read the page cut short
/// comes here.
const ISSUE: &str = include_str!("../fixtures/issue-stub.sh");

/// The other stubs, by name: what each does after it records its call.
/// @TIMEOUT@ is the real timeout.
const STUBS: &[(&str, &str)] = &[
    // systemctl --user start tehas-cycle@<n>.service: starts the record on the
    // real store under the lock, as a cycle does; start-fails, start-silent and
    // start-refused say otherwise.
    (
        "fake-start",
        r####"[ ! -e "$T/fx/start-fails" ] || exit 1
[ ! -e "/proc/$$/fd/8" ] || : >"$T/calls/start.fd8"
[ ! -e "$T/fx/start-silent" ] || exit 0
flock -w 5 "$T_CYCLES/$1.lock" "$T/store-bin" cycle-start "$1" >>"$T/calls/cycle-start" 2>&1 || exit 0
[ ! -e "$T/fx/start-refused" ] ||
  flock -w 5 "$T_CYCLES/$1.lock" "$T/store-bin" cycle-end "$1" --attempt "$(TEHAS_HOME=$TEHAS_HOME "$T/store-bin" cycle-show "$1" | jq .cycle.attempt)" --refused >/dev/null 2>&1"####,
    ),
    ("fake-status", ""),
    (
        "fake-tidy",
        r####"[ ! -e "$T/calls/fake-start" ] || : >"$T/calls/tidy.after-start""####,
    ),
    // tehasbot health, which no case reads: real_health() names the real one.
    ("fake-health", ""),
    // The wait for a planning turn returns at once; every other sleep is real.
    (
        "sleep",
        r####"[ "$1" = 10 ] || PATH=/usr/bin:/bin exec sleep "$@""####,
    ),
    // A bound around a stub guards nothing: only the names that can hang, and
    // those in fx/timeout-hangs, go through the real timeout.
    (
        "timeout",
        r####"name=${2##*/}
[ "$1" = -k ] && name=${4##*/}
hang=""
[ ! -s "$T/fx/timeout-hangs" ] || hang=$(<"$T/fx/timeout-hangs")
case " df docker systemctl gh git curl sleep gate-run analytics attach  $hang " in
  *" $name "*) exec @TIMEOUT@ "$@" ;;
esac
[ "$1" != -k ] || shift 2
shift
exec "$@""####,
    ),
    // A planning turn: writes the outcome plan-result.json, or fails with
    // plan-fails.
    (
        "fake-plan",
        r####"TEHAS_HOME=$T/home/tehas "$T/store-bin" plan-show "$1" >"$T/calls/record.at-turn" 2>/dev/null
[ ! -e "$T/fx/image.during" ] || mv "$T/fx/image.during" "$T/fx/image.label"
[ ! -e "/proc/$$/fd/8" ] || : >"$T/calls/plan.fd8"
out=""
keep=""
while [ "$#" -gt 0 ]; do
  [ "$1" = --out ] && out=${2-}
  [ "$1" = --keep ] && keep=${2-}
  shift
done
if [ -e "$T/fx/plan-fails" ]; then
  [ ! -s "$T/fx/plan-fails" ] || cp "$T/fx/plan-fails" "$out"
  exit 2
fi
cp "$T/fx/plan-result.json" "$out"
# As `console plan` does: the outcome that names an update is made from the
# draft the turn kept beside the session, in a directory of workspaces the turn
# made. A result with no update keeps none.
if [ -n "$keep" ] && grep -q update "$T/fx/plan-result.json"; then
  works=${keep%/*}
  mkdir -p "$works" && : >"$works/.tehas-workspaces"
  mkdir -p "$keep"
  jq -c "{title: .update.title, spec: .update.body}" "$T/fx/plan-result.json" >"$keep/draft.json"
fi"####,
    ),
    (
        "fake-plan-start",
        r####"n=$1; shift
[ ! -e "$T/fx/plan-runs" ] || exit 0
"$@""####,
    ),
    (
        "fake-index",
        r####"git -C "$T/home/tehas/repos/widget" rev-parse HEAD >"$T/calls/index.head"
[ ! -e "/proc/$$/fd/8" ] || : >"$T/calls/index.fd8"
[ ! -e "$T/calls/fake-start" ] || : >"$T/calls/index.late"
[ ! -e "$T/fx/index-fails" ] || exit 1"####,
    ),
    (
        "fake-index-start",
        r####"[ ! -e "$T/fx/index-runs" ] || exit 0
"$@""####,
    ),
    (
        "systemctl",
        r####"case "$1 $2" in
  "show tehas.slice")
    [ ! -e "$T/fx/slice-hangs" ] || exec sleep 20
    [ ! -e "$T/fx/slice-slow" ] || sleep 20
    cat "$T/fx/slice.show" ;;
  "--user show")
    if [ -e "$T/fx/plan-runs" ] && [ "${6:-}" = "tehas-plan-$(<"$T/fx/plan-runs").service" ]; then echo active; else echo inactive; fi ;;
esac"####,
    ),
    (
        "docker",
        r####"case "$1" in
  info) case "$*" in
      # The two questions the host asks Docker, both answered from
      # $T/fx/docker.info: the slice probe wants the cgroup driver and version,
      # the first line, and the disk hold wants the directory of the images,
      # the second line when a case wrote one. With $T/fx/docker-down the
      # question is not answered at all, which is a host without Docker: df is
      # then pointed at the default, /var/lib/docker, and a figure is still
      # read or not read from there.
      *DockerRootDir*)
        [ ! -e "$T/fx/docker-down" ] || exit 1
        [ -e "$T/fx/docker-dir" ] || sed -n 2p <"$T/fx/docker.info" 2>/dev/null ;;
      *) cat "$T/fx/docker.info" ;;
    esac ;;
  image) [ -e "$T/fx/image.label" ] || exit 1; cat "$T/fx/image.label" ;;
  rm) [ ! -e "$T/fx/orphan-$3" ] || echo "$3" ;;
  run) case "$*" in
      # The poll's question whether the image carries the credential helper
      # of a container's git: it does, as every image built with this host,
      # unless the case takes it away with $T/fx/image.old. Every other
      # run is the capability probe, answered from fx/caps.json.
      *"-x /usr/local/bin/tehas-git-credential"*) [ ! -e "$T/fx/image.old" ] || exit 1 ;;
      *) [ -e "$T/fx/caps.json" ] || exit 1; cat "$T/fx/caps.json" ;;
    esac ;;
esac"####,
    ),
    // df of the file system its second argument names: fx/free, or
    // fx/free-docker for Docker's own directory; 40 GB without either.
    (
        "df",
        r####"[ ! -e "$T/fx/df-fails" ] || exit 1
[ ! -e "$T/fx/df-fails-of" ] || [ "${2%/}" = "$(<"$T/fx/df-fails-of")" ] || exit 1
docker_dir=$(sed -n 2p <"$T/fx/docker.info" 2>/dev/null)
if [ -e "$T/fx/docker-dir" ]; then docker_dir=""; fi
if [ -e "$T/fx/free" ]; then answer=$(<"$T/fx/free"); else answer=41943040; fi
if [ -n "$docker_dir" ] && [ "${2%/}" = "$docker_dir" ]; then
  answer=$(<"$T/fx/free-docker")
fi
[[ $answer =~ ^(0|[1-9][0-9]{0,17})$ ]] || exit 1
echo "Filesystem 1024-blocks Used Available Capacity Mounted on"
echo "/dev/x 60000000 1 $answer 1% /""####,
    ),
    ("nproc", "echo 8"),
];

/// The stub curl of mesh_curl(): what it was given goes to calls/curl-config
/// and calls/curl-body; the endpoint answers mesh.json, and a request with an
/// image is answered when reads-images is there.
const CURL: &str = r####"conf=""
case " $* " in *" -K - "*) conf=$(cat) ;; esac
for a; do case "$a" in /dev/fd/*) cat "$a" >>"$T/calls/curl-config" ;; esac; done
if [ -n "$conf" ]; then
  printf "%s\n" "$conf" | grep -v "^data = " >>"$T/calls/curl-config"
  body=$(printf "%s\n" "$conf" | sed -n "s/^data = //p")
  [ -z "$body" ] || jq -r . <<<"$body" >"$T/calls/curl-body"
fi
heard() { [ -n "$conf" ] || cat >"$T/calls/curl-body"; }
case "$*" in
  *"/chat/completions") heard; [ -e "$T/fx/reads-images" ] ;;
  *) cat "$T/fx/mesh.json" 2>/dev/null ;;
esac"####;

/// The values of a minimal valid instance (T_MINIMAL).
pub const MINIMAL: &[&str] = &[
    "TEHAS_ADAPTER_APP_ID=1",
    "TEHAS_REPO=acme/widget",
    "TEHAS_ALLOWED_LABELERS=alice",
    "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
];

/// The logins whose user ids install.sh records, as the shell tests list them.
const LOGINS: &[&str] = &[
    "tehas-bot[bot]",
    "alice",
    "bob",
    "bob-2",
    "carol",
    "boss",
    "tehas-millwright",
    "tehas-mill",
    "millbot",
    "mill-bot",
    "acme-millwright",
    "acme-app-millwright",
];

/// The programs of the host a poll reaches for, which procs_reset() shims.
const PROC_NAMES: &[&str] = &[
    "awk", "basename", "cat", "chmod", "cmp", "cp", "cut", "date", "dirname", "du", "find", "grep",
    "head", "jq", "ln", "mkdir", "mktemp", "mv", "rm", "sed", "sleep", "sort", "stat", "tail",
    "timeout", "tr", "uname", "wc", "whoami",
];

/// Where an old record was kept: `state/` or `state/cycles/`.
#[derive(Clone, Copy)]
enum Under {
    State,
    Cycles,
}

impl Under {
    fn dir(self, home: &Home) -> PathBuf {
        match self {
            Under::State => home.state_dir(),
            Under::Cycles => home.cycles_dir(),
        }
    }
}

/// Files of records that live on the store now, as (directory, start, end):
/// no poll leaves one. A start of "1" is any digit 1 to 9.
const OLD_STATE: &[(Under, &str, &str)] = &[
    (Under::Cycles, "", ".taken"),
    (Under::Cycles, "", ".by"),
    (Under::Cycles, "", ".requeued"),
    (Under::Cycles, "", ".rukas"),
    (Under::Cycles, "", ".image"),
    (Under::Cycles, "", ".settings"),
    (Under::Cycles, "", ".branch"),
    (Under::Cycles, "", ".approved.json"),
    (Under::Cycles, "", ".approved.json.new"),
    (Under::Cycles, "1", ".history.jsonl"),
    (Under::Cycles, "", ".park"),
    (Under::Cycles, "", ".park.new"),
    (Under::State, "park-", ".id"),
    (Under::State, "park-", ".json"),
    (Under::Cycles, "", ".quiet"),
    (Under::State, "plan-", ".json"),
    (Under::State, "plan-", ".json.new"),
    (Under::State, "plan-", ".json.brief"),
    (Under::State, "plan-", ".json.answer"),
    (Under::State, "plan-", ".json.answer.new"),
    (Under::State, "plan-", ".json.keep"),
    (Under::State, "plan-", ".turn"),
    (Under::Cycles, "plan-", ".history.jsonl"),
    (Under::State, "plan-", ".history.jsonl"),
];

/// The fixtures reset() takes away, by exact name or, ending in `*`, by start.
const RESET_FX: &[&str] = &[
    "pulls.json",
    "pull-*",
    "edit-*",
    "edits-*",
    "start-*",
    "events-*",
    "comments-*",
    "icomments-*",
    "perm-*",
    "reviews-*",
    "inline-*",
    "prs.json",
    "prlist.json",
    "pr-fails",
    "pulls-fails",
    "issue-*",
    "work-*",
    "post-fails",
    "patch-fails",
    "plan-fails",
    "plan-runs",
    "image.during",
    "slice-*",
    "orphan-*",
    "prs-*",
    "blockers*",
    "blocked.json",
    "checks*",
    "mark-fails",
    "mark-fails-times",
    "unmark-fails",
    "label-missing",
    "gh-stderr",
    "gh-stderr-fails",
    "closed.json",
    "labels.json",
    "issue-types.json",
];

/// The paths under the home reset() takes away, `*` in the last name as in
/// RESET_FX.
fn reset_home(root: &Path) -> Vec<PathBuf> {
    let home = Home::new(root);
    vec![
        root.join("libexec"),
        home.state(State::LabelPins),
        home.cycles_dir(),
        home.state_dir().join("plan-*"),
        home.live_dir(),
        home.state(State::Pause),
        home.state(State::Limit),
        home.state(State::BranchCheck),
        home.state(State::GithubFailures),
        home.state(State::PushFault),
        root.join("work/widget-plan-*"),
        root.join("tmp/plan-*"),
    ]
}

pub const GIB: u64 = 1_073_741_824;

/// The checkout of this source: lib/ and bin/ come from it.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The programs of the workspace a poll runs besides tehas-dispatch.
struct Programs {
    store: PathBuf,
    console: PathBuf,
    attach: PathBuf,
}

/// The store, the console and the attachment checker of this build: above the
/// harness when the workspace built them, built once here otherwise.
fn programs() -> Programs {
    fn above(name: &str) -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }
    fn found() -> Option<Programs> {
        Some(Programs {
            store: above("store")?,
            console: above("console")?,
            attach: above("attach")?,
        })
    }
    if let Some(p) = found() {
        return p;
    }
    static BUILT: Once = Once::new();
    BUILT.call_once(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target"));
        let out = Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--offline",
                "--quiet",
                "--manifest-path",
            ])
            .arg(&manifest)
            .arg("--target-dir")
            .arg(&target)
            .args(["-p", "store", "-p", "console", "-p", "attach"])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .expect("cargo");
        assert!(
            out.status.success(),
            "the programs did not build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    found().expect("the programs of this build are above the test binary")
}

/// A program on the PATH of the tests, by its path.
fn which(name: &str) -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/bin/{name}"))
}

/// A built program, as the process's one shared copy.
fn place(from: &Path, to: &Path) {
    link_exe(from, to).unwrap();
}

/// A hard link of a program the world already holds, or a copy.
fn relink(from: &Path, to: &Path) {
    let _ = fs::remove_file(to);
    if fs::hard_link(from, to).is_err() {
        copy_exe(from, to).unwrap();
    }
}

/// The end of one run: its exit status and what it printed, both streams.
#[derive(Debug)]
pub struct Run {
    pub rc: i32,
    pub out: String,
}

/// A mark's label as `host/labels.tsv` names it, by the mark's key there:
/// the table owns the word.
pub fn label_of_mark(key: &str) -> String {
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/labels.tsv"
    ))
    .lines()
    .find(|l| l.split('\t').next_back() == Some(key))
    .and_then(|l| l.split('\t').next())
    .expect("the table names the mark")
    .to_string()
}

/// A mark's word as `host/labels.tsv` names it, the file that owns the
/// label words: `""` for a mark the file gives no word, as an unknown one
/// and a retired one are. A project's own mark carries its name.
pub fn table_mark_name(mark: &tehas_ports::Mark) -> String {
    use tehas_ports::Mark;
    let key = match mark {
        Mark::Project(name) => return name.as_str().to_string(),
        Mark::Act(a) => format!("Act::{a:?}"),
        Mark::State(s) => format!("State::{s:?}"),
        Mark::Choice(c) => format!("Choice::{c:?}"),
        Mark::Epic => "Mark::Epic".to_string(),
        _ => return String::new(),
    };
    include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/labels.tsv"
    ))
    .lines()
    .find(|l| l.split('\t').next_back() == Some(key.as_str()))
    .and_then(|l| l.split('\t').next())
    .unwrap_or_default()
    .to_string()
}

/// A marker's text as `host/markers.tsv` writes it: the row's open text
/// with each field's value in its slot, an optional field with no value
/// left out with the space before it, and a block closed by the row's
/// close line. None for a marker the file holds no row for, as a
/// project's own marker and an unwritable one.
pub fn table_marker_text(m: &tehas_ports::Marker) -> Option<String> {
    use tehas_ports::{Marker, QuestionKind, Ref, TicketKey};
    type Filled = (
        &'static str,
        Vec<(&'static str, Option<String>)>,
        Option<String>,
    );
    let yes = |b: bool| if b { "1" } else { "0" }.to_string();
    let (kind, fields, note): Filled = match m {
        Marker::Question {
            kind,
            blueprint,
            turn,
        } => {
            let kind = match kind {
                QuestionKind::Plan => "plan",
                QuestionKind::Park => "park",
                _ => return None,
            };
            (
                "Question",
                vec![
                    ("kind", Some(kind.into())),
                    ("issue", Some(blueprint.get().to_string())),
                    ("turn", Some(turn.get().to_string())),
                ],
                None,
            )
        }
        Marker::Blocked { by } => {
            let numbers: Option<Vec<String>> = by
                .iter()
                .map(|t| match t {
                    Ref::Here(TicketKey::Number(n)) => Some(n.get().to_string()),
                    _ => None,
                })
                .collect();
            ("Blocked", vec![("by", Some(numbers?.join(",")))], None)
        }
        Marker::HoldCleared => ("HoldCleared", vec![], None),
        Marker::Park(p) => (
            "Park",
            vec![
                ("issue", Some(p.blueprint.get().to_string())),
                ("step", Some(p.step.as_str().into())),
                ("kind", Some(p.kind.as_str().into())),
                ("provider", Some(yes(p.provider))),
                ("sig", Some(p.sig.as_str().into())),
            ],
            None,
        ),
        Marker::Finish(f) => {
            let result = match f.result {
                tehas_ports::FinishResult::Opened => "opened",
                tehas_ports::FinishResult::Refused => "refused",
                tehas_ports::FinishResult::Stopped => "stopped",
            };
            (
                "Finish",
                vec![
                    ("issue", Some(f.blueprint.get().to_string())),
                    ("result", Some(result.into())),
                    ("by", f.by_poll.then(|| "poll".into())),
                ],
                None,
            )
        }
        Marker::LastAttempt(l) => (
            "LastAttempt",
            vec![("base", Some(l.base.as_str().into()))],
            Some(l.note.as_str().to_string()),
        ),
        Marker::Millwright(w) => {
            let action = match w.action {
                tehas_ports::MillwrightAction::Retry => "retry",
                tehas_ports::MillwrightAction::Change => "change",
                tehas_ports::MillwrightAction::Answer => "answer",
                tehas_ports::MillwrightAction::Finish => "finish",
                tehas_ports::MillwrightAction::Person => "person",
                tehas_ports::MillwrightAction::Ask => "ask",
            };
            (
                "Millwright",
                vec![
                    ("issue", Some(w.blueprint.get().to_string())),
                    ("action", Some(action.into())),
                ],
                None,
            )
        }
        Marker::TicketOf(Ref::Here(key)) => {
            let key = match key {
                TicketKey::Number(n) => n.get().to_string(),
                TicketKey::Key(k) => k.as_str().to_string(),
            };
            ("TicketOf", vec![("ticket", Some(key))], None)
        }
        Marker::Link { blueprint, remove } => (
            "Link",
            vec![
                ("blueprint", Some(blueprint.get().to_string())),
                ("remove", remove.then(|| "1".into())),
            ],
            None,
        ),
        Marker::Declined { question } => (
            "Declined",
            vec![("question", Some(question.as_str().to_string()))],
            None,
        ),
        _ => return None,
    };
    let row = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/markers.tsv"
    ))
    .lines()
    .filter(|l| !l.starts_with('#'))
    .map(|l| l.split('\t').collect::<Vec<_>>())
    .find(|cols| cols.first() == Some(&kind) && cols.len() >= 3)?;
    let mut text = row[1].to_string();
    for (name, value) in fields {
        let slot = format!("{{{name}}}");
        text = match value {
            Some(v) => text.replace(&slot, &v),
            None => text.replace(&format!(" {name}={slot}"), ""),
        };
    }
    Some(match note {
        Some(note) => format!("{text}\n{note}\n{}", row[2]),
        None => text,
    })
}

/// The ready mark's word, so the harness names it once.
pub const READY_MARK: &str = "tehas:ready";
pub const PLAN_MARK: &str = "tehas:plan";

/// gh's own words for a server failure, for a stub answer that is retried.
pub const BAD_GATEWAY: &str = "HTTP 502: Bad Gateway";

/// One host, as reset() leaves it.
pub struct World {
    t: TestDir,
    /// `~/tehas` of the host.
    pub home: PathBuf,
    /// The fixtures.
    pub fx: PathBuf,
    bash: String,
    console: PathBuf,
    env: RefCell<Vec<(String, String)>>,
    always: RefCell<Vec<(String, String)>>,
    /// Variables of every later run whose name or value holds bytes that
    /// are no text, past what a String can carry. A case that reads the
    /// environment whole, as the poll's mask does, puts a pair in itself.
    pub odd: RefCell<Vec<(std::ffi::OsString, std::ffi::OsString)>>,
    held: RefCell<Vec<File>>,
}

/// A synthetic answer under tests/synthetic/ (its README names the
/// recording each is made from).
pub fn synthetic(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/synthetic")
        .join(path)
}

impl World {
    pub fn new(name: &str) -> World {
        let t = TestDir::new(&format!("dispatch-{name}"));
        let home = t.join("home/tehas");
        for d in [
            "bin",
            "calls",
            "deny",
            "fx",
            "tmp",
            "front/bin",
            "front/libexec",
            "dispatch/libexec",
        ] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        fs::create_dir_all(&home).unwrap();
        let p = programs();
        link_exe(&p.store, t.join("store-bin")).unwrap();
        link_exe(&p.attach, t.join("attach-bin")).unwrap();
        let lib = root().join("lib");
        for tree in ["front", "dispatch"] {
            std::os::unix::fs::symlink(&lib, t.join(tree).join("lib")).unwrap();
        }
        for verb in ["tehas", "tehasbot"] {
            tehas_core::testing::copy_exe(
                root().join("bin").join(verb),
                t.join("front/bin").join(verb),
            )
            .unwrap();
        }
        place(&p.console, &t.join("front/libexec/console"));
        place(
            Path::new(env!("CARGO_BIN_EXE_tehas-dispatch")),
            &t.join("dispatch/libexec/tehas-dispatch"),
        );
        let w = World {
            fx: t.join("fx"),
            home,
            bash: which("bash"),
            console: t.join("front/libexec/console"),
            t,
            env: RefCell::new(vec![]),
            always: RefCell::new(vec![]),
            odd: RefCell::new(vec![]),
            held: RefCell::new(vec![]),
        };
        for name in tehas_core::testing::DENIED {
            write_exe(
                w.t.join("deny").join(name),
                format!(
                    "#!{}\necho \"{name} $*\" >>\"$T/denied\"\necho \"no stub stands in for {name}\" >&2\nexit 97\n",
                    w.bash
                ),
            )
            .unwrap();
        }
        w.gh_stub(GH);
        let timeout = which("timeout");
        for (name, body) in STUBS {
            w.stub(name, &body.replace("@TIMEOUT@", &timeout));
        }
        write_exe(w.t.join("page-stub"), PAGE).unwrap();
        write_exe(w.t.join("closed-stub"), CLOSED).unwrap();
        write_exe(w.t.join("pulls-stub"), PULLS).unwrap();
        write_exe(w.t.join("issue-stub"), ISSUE).unwrap();
        fs::copy(
            synthetic("branch-checks/none.json"),
            w.t.join("branch-checks-none.json"),
        )
        .unwrap();
        w.fs("gh-n.lock", "");
        let upstream = w.upstream();
        fs::create_dir_all(&upstream).unwrap();
        git(&["init", "-q", "-b", "main"], &upstream);
        git(
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "first",
            ],
            &upstream,
        );
        let out = Command::new("git")
            .args(["clone", "-q"])
            .arg(&upstream)
            .arg(w.checkout())
            .output()
            .unwrap();
        assert!(out.status.success(), "git clone: {out:?}");
        w.reset();
        w
    }

    /// The world of the shell's reset(): the fixtures and the home of a case
    /// before it says anything, a fresh store, and the settings and the stubs
    /// the poll is given.
    pub fn reset(&self) {
        self.clear_calls();
        for name in RESET_FX {
            remove_like(&self.fx, name);
        }
        for path in reset_home(&self.home) {
            let name = path.file_name().unwrap().to_str().unwrap();
            remove_like(path.parent().unwrap(), name);
        }
        self.store_home();
        self.slice_show(&(20 * GIB).to_string(), "");
        self.df_reset();
        self.slice_state("0.00", "");
        self.fx("asking.json", "[]");
        self.fx("plans.json", "[]");
        self.fx("refines.json", "[]");
        self.fx("user.json", r#"{"login":"tehas-bot"}"#);
        self.fx(
            "edit.json",
            r#"{"data":{"repository":{"issue":{"lastEditedAt":null,"editor":null}}}}"#,
        );
        self.fx(
            "prs.json",
            r#"{"data":{"repository":{"issue":{"closedByPullRequestsReferences":{"nodes":[]}}}}}"#,
        );
        self.fx("repo.json", r#"{"full_name":"acme/widget"}"#);
        self.fx(
            "plan-result.json",
            r#"{"session":"abc-123","text":"Two ways.","question":{"question":"Adopt?","options":[{"label":"Adopt all","description":"Apply all five"},{"label":"Change some","description":""}]}}"#,
        );
        self.fx("awaiting.json", "[]");
        self.fx("marked.json", "[]");
        // The repository's granting labels, each with the id `tehas labels`
        // pins it to, and the pins it keeps: the marks a poll reads twice
        // and judges credit on.
        let pins: tehas_core::label_pins::Pins = tehas_core::label_pins::GRANTING
            .iter()
            .map(|l| {
                (
                    l.to_string(),
                    format!("LA_{}", l.trim_start_matches("tehas:")),
                )
            })
            .collect();
        self.fx_json(
            "labels.json",
            &json!(pins
                .iter()
                .map(|(name, id)| json!({"id": id, "name": name}))
                .collect::<Vec<_>>()),
        );
        tehas_core::label_pins::save(&self.home, &pins).unwrap();
        self.fx_json(
            "ready.json",
            &json!([{"number": 7,
            "labels": [{"name": READY_MARK}]}]),
        );
        self.fx_json(
            "events-7.json",
            &json!([{"event": "labeled",
            "label": {"name": READY_MARK}, "actor": {"login": "alice"}}]),
        );
        let cgroup = self.t.join("cgroup").to_string_lossy().into_owned();
        *self.env.borrow_mut() = [
            ("TEHAS_CYCLE_START_CMD", "fake-start"),
            ("TEHAS_CYCLE_START_WAIT", "2"),
            ("TEHAS_STATUS_CMD", "fake-status"),
            ("TEHAS_TIDY_CMD", "fake-tidy"),
            ("TEHAS_INDEX_CMD", "fake-index"),
            ("TEHAS_INDEX_START_CMD", "fake-index-start"),
            ("TEHAS_PLAN_CMD", "fake-plan"),
            ("TEHAS_PLAN_START_CMD", "fake-plan-start"),
            ("TEHAS_CGROUP_ROOT", &cgroup),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let poll = self.t.join("dispatch/libexec/tehas-dispatch");
        *self.always.borrow_mut() = vec![
            (
                "TEHAS_DISPATCH_CMD".into(),
                poll.to_string_lossy().into_owned(),
            ),
            ("TEHAS_HEALTH_CMD".into(), "fake-health".into()),
        ];
        self.slots(1, &[]);
    }

    /// The real store in the home, a fresh database, the attachment checker
    /// beside it and the account ids (t_store_home).
    fn store_home(&self) {
        let libexec = self.home.join("libexec");
        fs::create_dir_all(&libexec).unwrap();
        for f in ["store-answers", "store-answers.n", "calls/store"] {
            let _ = fs::remove_file(self.t.join(f));
        }
        relink(&self.t.join("store-bin"), &libexec.join("store"));
        relink(&self.t.join("attach-bin"), &libexec.join("attach"));
        let db = Home::new(&self.home).state(State::StoreDb);
        for end in ["", "-wal", "-shm"] {
            let mut f = db.clone().into_os_string();
            f.push(end);
            let _ = fs::remove_file(f);
        }
        // A new store: its rows are all read.
        let _ = fs::remove_file(self.t.join("journal-from"));
        self.store_ok(&[
            "init",
            "--version",
            "v0.0.0",
            "--commit",
            "0123456789abcdef0123456789abcdef01234567",
            "--instance",
            "instance",
            "--repo",
            "acme/widget",
        ]);
        let ids: String = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        fs::write(Home::new(&self.home).state(State::AccountIds), ids).unwrap();
    }

    /// The scratch root, `$T` of the stubs.
    pub fn t(&self) -> &Path {
        &self.t
    }

    /// The product's repository, which the checkout cloned.
    pub fn upstream(&self) -> PathBuf {
        self.t.join("git/acme/widget")
    }

    /// The instance's checkout of the product.
    pub fn checkout(&self) -> PathBuf {
        self.home.join("repos/widget")
    }

    /// What every poll writes for tehas status.
    pub fn dispatch_json(&self) -> PathBuf {
        Home::new(&self.home).live(Live::Dispatch)
    }

    /// The demand, written on every poll.
    pub fn demand_file(&self) -> PathBuf {
        Home::new(&self.home).live(Live::Demand)
    }

    /// The limit tehas limit writes.
    pub fn limit_file(&self) -> PathBuf {
        Home::new(&self.home).state(State::Limit)
    }

    /// Where a cycle's files are kept.
    pub fn cycles_dir(&self) -> PathBuf {
        Home::new(&self.home).cycles_dir()
    }

    /// The files of #7's planning turn are named after this.
    pub fn record(&self) -> PathBuf {
        Home::new(&self.home).plan_file(7, "")
    }

    /// What #7's session carries from one turn to the next.
    pub fn keep(&self) -> PathBuf {
        self.home.join("work/widget-plan-7.keep")
    }

    /// The tree of bin/tehas, bin/tehasbot and the console, as on a host.
    pub fn front(&self) -> PathBuf {
        self.t.join("front")
    }

    /// tehas-dispatch, in a libexec with lib/ beside it.
    pub fn dispatcher(&self) -> PathBuf {
        self.t.join("dispatch/libexec/tehas-dispatch")
    }

    /// The console of this build.
    pub fn console(&self) -> &Path {
        &self.console
    }

    /// A stub program on the PATH of a run that records its arguments, then
    /// runs `body`. A body that starts with `#!` is the whole program.
    pub fn stub(&self, name: &str, body: &str) {
        let text = if body.starts_with("#!") {
            body.to_string()
        } else {
            format!(
                "#!{}\nprintf '%s\\n' \"$*\" >>\"$T/calls/{name}\"\n{body}\n",
                self.bash
            )
        };
        write_exe(self.t.join("bin").join(name), text).unwrap();
    }

    /// The stub gh with these answers in place of GH, as `t_stub gh` writes
    /// one: each call is numbered, recorded with a body read from standard
    /// input written out, answered by gh_fail() when it names it, and every
    /// login in its answer is given the test's user id.
    pub fn gh_stub(&self, answers: &str) {
        let text = format!(
            "#!{}\n{GH_HEAD}\nt_answer() {{\n:\n{answers}\n}}\n{GH_TAIL}",
            self.bash
        );
        write_exe(self.t.join("bin/gh"), text).unwrap();
    }

    /// The `n`-th gh call of the case prints `message` on stderr and ends
    /// with `rc`. Several calls may be named.
    pub fn gh_fail(&self, n: u32, rc: u8, message: &str) {
        assert!(n > 0 && rc > 0 && !message.contains(['\t', '\n']));
        let path = self.t.join("gh-fails");
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            !text
                .lines()
                .any(|l| l.split('\t').next() == Some(&n.to_string())),
            "call {n} is already named"
        );
        text.push_str(&format!("{n}\t{rc}\t{message}\n"));
        fs::write(path, text).unwrap();
    }

    /// The stub curl of the model endpoint.
    pub fn mesh_curl(&self) {
        self.stub("curl", CURL);
    }

    /// The model endpoint, as models.json names it for the provider, and its
    /// answer to curl when one is given.
    pub fn mesh(&self, answer: Option<&str>) {
        let agent = self.t.join("home/.pi/agent");
        fs::create_dir_all(&agent).unwrap();
        fs::write(
            agent.join("models.json"),
            r#"{"providers":{"test-provider":{"baseUrl":"http://mesh.test/v1"}}}"#,
        )
        .unwrap();
        self.rm_fx("mesh.json");
        if let Some(a) = answer {
            self.fx("mesh.json", &format!("{a}\n"));
        }
    }

    /// instance.env, as given, and the app's tokens unless they are there
    /// (t_instance).
    pub fn instance(&self, lines: &[&str]) {
        let dir = self.t.join("instance");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        fs::write(dir.join("instance.env"), text).unwrap();
        if !Home::new(&self.home).state(State::BotLogin).exists() {
            self.app_world("tehas-bot");
        }
    }

    /// The factory as the one GitHub App `slug` is: its login and tokens with
    /// hours left (t_app_world).
    pub fn app_world(&self, slug: &str) {
        let until = tehas_core::time::now() + 86400;
        let home = Home::new(&self.home);
        for (dir, token) in [
            (TokenDir::App, "app"),
            (TokenDir::Cycle, "cycle"),
            (TokenDir::Session, "session"),
        ] {
            let d = home.token_dir(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("user"), "tehas-bot[bot]\n").unwrap();
            fs::write(d.join("token"), format!("ghs_{token}\n")).unwrap();
            fs::write(d.join("token.expires"), format!("{until}\n")).unwrap();
        }
        fs::write(home.state(State::BotLogin), format!("{slug}[bot]\n")).unwrap();
    }

    /// An instance that works on at most `n` issues side by side, with more
    /// settings.
    pub fn slots(&self, n: u32, more: &[&str]) {
        let max = format!("TEHAS_MAX_CYCLES={n}");
        let mut lines: Vec<&str> = MINIMAL.to_vec();
        lines.push(&max);
        lines.extend_from_slice(more);
        self.instance(&lines);
    }

    /// A variable of every later run, until reset() (T_ENV+=).
    pub fn env(&self, k: &str, v: &str) {
        self.env.borrow_mut().push((k.into(), v.into()));
    }

    /// A variable of every later run, reset() or not (T_ENV_ALWAYS+=).
    pub fn env_always(&self, k: &str, v: &str) {
        self.always.borrow_mut().push((k.into(), v.into()));
    }

    /// tehasbot health as a host runs it, for a case that reads what it does.
    pub fn real_health(&self) {
        let tree = self.t.join("health-tree");
        fs::create_dir_all(tree.join("libexec")).unwrap();
        fs::create_dir_all(tree.join("bin")).unwrap();
        let _ = std::os::unix::fs::symlink(root().join("lib"), tree.join("lib"));
        tehas_core::testing::copy_exe(root().join("bin/tehasbot"), tree.join("bin/tehasbot"))
            .unwrap();
        place(&self.console, &tree.join("libexec/console"));
        let health = tree.join("libexec/health");
        write_exe(
            &health,
            "#!/usr/bin/env bash\nexec \"$(dirname \"$0\")/../bin/tehasbot\" health\n",
        )
        .unwrap();
        self.env_always("TEHAS_HEALTH_CMD", &health.to_string_lossy());
    }

    /// A fixture file, with these bytes.
    pub fn fx(&self, name: &str, text: &str) {
        fs::write(self.fx.join(name), text).unwrap();
    }

    /// A fixture file, with this JSON.
    pub fn fx_json(&self, name: &str, v: &Value) {
        self.fx(name, &v.to_string());
    }

    /// A fixture file that is there, empty.
    pub fn touch(&self, name: &str) {
        self.fx(name, "");
    }

    /// A fixture file is gone.
    pub fn rm_fx(&self, name: &str) {
        let _ = fs::remove_file(self.fx.join(name));
    }

    /// A file under `$T`, with these bytes.
    pub fn fs(&self, rel: &str, text: &str) {
        let p = self.t.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    /// A file under the home, with these bytes. `rel` is relative to the home,
    /// or a path Home gave.
    pub fn home_file(&self, rel: impl AsRef<Path>, text: &str) {
        let p = self.home.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    /// What a file under the home holds, "" when there is none.
    pub fn read_home(&self, rel: impl AsRef<Path>) -> String {
        fs::read_to_string(self.home.join(rel)).unwrap_or_default()
    }

    /// A JSON file under the home, Null when there is none.
    pub fn json_home(&self, rel: impl AsRef<Path>) -> Value {
        serde_json::from_str(&self.read_home(rel)).unwrap_or(Value::Null)
    }

    /// live/dispatch.json.
    pub fn dispatch_state(&self) -> Value {
        self.json_home(Home::new(&self.home).live(Live::Dispatch))
    }

    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        let path = format!(
            "{}:{}:{}",
            self.t.join("bin").display(),
            self.t.join("deny").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        c.env_clear()
            .env("PATH", path)
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", &self.home)
            .env("T_CYCLES", Home::new(&self.home).cycles_dir())
            .env(
                "T_GITHUB_WRITES",
                Home::new(&self.home).state(State::GithubWrites),
            )
            .env(
                "T_PUSH_FAULT",
                Home::new(&self.home).state(State::PushFault),
            )
            .env("T", self.t.path())
            .env("T_ROOT", root())
            .env("CARGO_TARGET_DIR", self.t.join("target"))
            .env("TEHAS_SETTINGS_CMD", &self.console)
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .env("TEHAS_TEST_GH_STUB", "1")
            .env("TMPDIR", self.t.join("tmp"))
            .env("TEHAS_INSTANCE_DIR", self.t.join("instance"))
            // The slice check of every run waits long enough for a slow
            // machine; the bound's own laws name short waits of their own.
            .env("TEHAS_SLICE_WAIT", "120")
            .envs(self.env.borrow().iter().map(|(k, v)| (k, v)))
            .envs(self.always.borrow().iter().map(|(k, v)| (k, v)))
            .envs(self.odd.borrow().iter().map(|(k, v)| (k, v)));
        c
    }

    /// `tehasbot dispatch <words>`, through the console as on a host.
    pub fn dispatch(&self, words: &[&str]) -> Run {
        let mut c = self.command(&self.t.join("front/bin/tehasbot").to_string_lossy());
        c.arg("dispatch").args(words);
        run(c)
    }

    /// One poll started and left to the law, what it says in `poll.out`.
    pub fn poll_begun(&self) -> std::process::Child {
        let out = File::create(self.t.join("poll.out")).unwrap();
        self.command(&self.t.join("front/bin/tehasbot").to_string_lossy())
            .arg("dispatch")
            .stdin(Stdio::null())
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .spawn()
            .unwrap()
    }

    /// One poll: `tehasbot dispatch`.
    pub fn poll(&self) -> Run {
        self.dispatch(&[])
    }

    /// A bash snippet in the environment of a run (t_run).
    pub fn sh(&self, snippet: &str) -> Run {
        let mut c = self.command(&self.bash);
        c.args(["-c", snippet]);
        run(c)
    }

    /// What a stub was called with, one call per line.
    pub fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.t.join("calls").join(name)).unwrap_or_default()
    }

    /// The gh calls.
    pub fn gh(&self) -> String {
        self.calls("gh")
    }

    /// The issues a cycle was started for, each followed by a space.
    pub fn started(&self) -> String {
        self.calls("fake-start")
            .lines()
            .map(|l| format!("{l} "))
            .collect()
    }

    /// The planning turns run.
    pub fn plan_calls(&self) -> String {
        self.calls("fake-plan")
    }

    /// The calls are forgotten.
    pub fn clear_calls(&self) {
        let d = self.t.join("calls");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        // The journal keeps its rows: the writes read after this are the
        // ones after its last row now.
        let last = self
            .journal()
            .query_row("SELECT coalesce(max(id), 0) FROM actions", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_or(0);
        fs::write(self.t.join("journal-from"), last.to_string()).unwrap();
    }

    /// The store's database, as the store keeps it, read only: one not made
    /// yet is opened as an empty one in memory, never made here.
    fn journal(&self) -> rusqlite::Connection {
        let db = tehas_core::home::Home::new(&self.home)
            .state_dir()
            .join("tehas.db");
        if !db.exists() {
            return rusqlite::Connection::open_in_memory().unwrap();
        }
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .unwrap()
    }

    /// The sum on record of the question comment `id` asked, and its form, as
    /// the store keeps them; None when no such question is kept.
    pub fn question_sum(&self, id: u64) -> Option<(Option<String>, Option<String>)> {
        use rusqlite::OptionalExtension;
        self.journal()
            .query_row(
                "SELECT body_sha256, body_form FROM questions WHERE comment_id = ?1
                 ORDER BY id DESC LIMIT 1",
                [i64::try_from(id).unwrap()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .unwrap()
    }

    /// The row of the journal the writes are read after: the last one when
    /// the calls were last cleared.
    fn journal_from(&self) -> i64 {
        fs::read_to_string(self.t.join("journal-from"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    fn store_cmd(&self, args: &[&str], now: Option<i64>, lock: Option<&str>) -> Run {
        let mut c = match lock {
            Some(n) => {
                fs::create_dir_all(self.cycles_dir()).unwrap();
                let mut c = Command::new("flock");
                c.args(["-w", "5"])
                    .arg(self.cycles_dir().join(format!("{n}.lock")))
                    .arg(self.t.join("store-bin"));
                c
            }
            None => Command::new(self.t.join("store-bin")),
        };
        c.env("TEHAS_HOME", &self.home).args(args);
        if let Some(t) = now {
            c.env("TEHAS_STORE_TEST_NOW", t.to_string());
        }
        let out = c.stdin(Stdio::null()).output().unwrap();
        Run {
            rc: out.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&out.stdout).trim_end().to_string(),
        }
    }

    /// A verb of the real store against this home.
    pub fn store(&self, args: &[&str]) -> Run {
        self.store_cmd(args, None, None)
    }

    /// A verb of the store with its clock at `epoch` (t_at).
    pub fn store_at(&self, epoch: i64, args: &[&str]) -> Run {
        self.store_cmd(args, Some(epoch), None)
    }

    /// A verb of the real store; its answer, or a panic.
    pub fn store_ok(&self, args: &[&str]) -> Value {
        let out = self.store(args);
        assert_eq!(out.rc, 0, "store {args:?}: {}", out.out);
        serde_json::from_str(&out.out).unwrap_or(Value::Null)
    }

    /// The writes of the ports the journal holds for issue `n`, oldest
    /// first, each with its row's state: what the poll decided to write, in
    /// tehas's words, read from the store as the store keeps them (bodies
    /// by their sum, `tehas_core::journal::kept`). A call of gh's own rows is
    /// not one.
    pub fn sent(&self, n: u64) -> Vec<(tehas_ports::Write, String)> {
        let c = self.journal();
        let Ok(mut q) = c.prepare(
            "SELECT args_json, state FROM actions WHERE issue = ?1 AND id > ?2 ORDER BY id",
        ) else {
            return Vec::new();
        };
        q.query_map([n as i64, self.journal_from()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })
        .unwrap()
        .filter_map(|r| {
            let (args, state) = r.unwrap();
            let args: Value = serde_json::from_str(&args).ok()?;
            Some((
                serde_json::from_value(args.get("write")?.clone()).ok()?,
                state,
            ))
        })
        .collect()
    }

    /// The notes the poll wrote on any issue.
    pub fn notes_any(&self) -> usize {
        self.comments_where("?2 = ?2", 0)
    }

    /// The texts of the comments posted on issue `n`, in their order, as the
    /// site was given them.
    pub fn said(&self, n: u64) -> Vec<String> {
        fs::read_to_string(self.t.join(format!("calls/said-{n}")))
            .unwrap_or_default()
            .split('\0')
            .filter(|b| !b.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// Whether a comment posted on issue `n` begins with `text`.
    pub fn said_on(&self, n: u64, text: &str) -> bool {
        self.said(n).iter().any(|b| b.starts_with(text))
    }

    /// Whether the poll put `mark` on issue `n`, as a write of the ports.
    pub fn on(&self, n: u64, mark: tehas_ports::Mark) -> bool {
        self.writes_of(n).contains(&tehas_ports::Write::Mark {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            mark,
        })
    }

    /// Whether the poll took `mark` off issue `n`, as a write of the ports.
    pub fn off(&self, n: u64, mark: tehas_ports::Mark) -> bool {
        self.writes_of(n).contains(&tehas_ports::Write::Unmark {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            mark,
        })
    }

    /// Whether the poll made each change of `parts` on issue `n`, a write
    /// of the ports a part.
    pub fn changes(&self, n: u64, parts: &[Part]) -> bool {
        parts.iter().all(|p| match p {
            Part::On(m) => self.on(n, m.clone()),
            Part::Off(m) => self.off(n, m.clone()),
        })
    }

    /// The edits of issue `n`'s own text or state the site was sent.
    pub fn patched(&self, n: u64) -> Vec<Patched> {
        fs::read_to_string(self.t.join(format!("calls/patched-{n}")))
            .unwrap_or_default()
            .split('\0')
            .filter_map(|b| serde_json::from_str::<Value>(b).ok())
            .map(|v| {
                let field = |k: &str| v[k].as_str().map(str::to_string);
                Patched {
                    title: field("title"),
                    body: field("body"),
                }
            })
            .collect()
    }

    /// Whether issue `n`'s text was written starting with `text`.
    pub fn body_of(&self, n: u64, text: &str) -> bool {
        self.patched(n)
            .iter()
            .any(|p| p.body.as_deref().is_some_and(|b| b.starts_with(text)))
    }

    /// Whether the poll changed no issue: no mark, no edit of a text.
    pub fn untouched(&self) -> bool {
        let edited = fs::read_dir(self.t.join("calls")).is_ok_and(|d| {
            d.flatten()
                .any(|e| e.file_name().to_string_lossy().starts_with("patched-"))
        });
        self.marks(None) == 0 && !edited
    }

    /// Whether issue `n` was written with `title` and a text that starts
    /// with `text`.
    pub fn wrote(&self, n: u64, title: Option<&str>, text: &str) -> bool {
        self.patched(n).iter().any(|p| {
            p.title.as_deref() == title && p.body.as_deref().is_some_and(|b| b.starts_with(text))
        })
    }

    /// Whether the poll closed issue `n` as not planned.
    pub fn closed(&self, n: u64) -> bool {
        self.writes_of(n).contains(&tehas_ports::Write::Close {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            reason: tehas_ports::CloseReason::NotPlanned,
        })
    }

    /// Whether the poll linked issue `child` as a part of `parent`.
    pub fn parted(&self, parent: u64, child: u64) -> bool {
        let key = |n| tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap());
        self.writes_of(parent)
            .contains(&tehas_ports::Write::AddPart {
                parent: key(parent),
                child: key(child),
            })
    }

    /// How often the poll took `mark` off issue `n`.
    pub fn offs(&self, n: u64, mark: tehas_ports::Mark) -> usize {
        let off = tehas_ports::Write::Unmark {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            mark,
        };
        self.writes_of(n).iter().filter(|w| **w == off).count()
    }

    /// Whether the poll assigned issue `n` to anyone, as a write of the
    /// ports.
    pub fn assigned(&self, n: u64) -> bool {
        self.writes_of(n)
            .iter()
            .any(|w| matches!(w, tehas_ports::Write::Assign { .. }))
    }

    /// The marks the poll put on or took off issue `n`, or any issue with
    /// None, as writes of the ports.
    pub fn marks(&self, n: Option<u64>) -> usize {
        self.writes_like(n, "Mark") + self.writes_like(n, "Unmark")
    }

    fn writes_like(&self, n: Option<u64>, kind: &str) -> usize {
        let q = format!(
            "SELECT count(*) FROM actions WHERE id > ?1 AND (?2 = 0 OR issue = ?2) AND \
             args_json LIKE '%\"write\":{{\"type\":\"{kind}\"%'"
        );
        self.journal()
            .query_row(&q, [self.journal_from(), n.unwrap_or(0) as i64], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap_or(0) as usize
    }

    /// The writes of the ports for issue `n`, without their states.
    pub fn writes_of(&self, n: u64) -> Vec<tehas_ports::Write> {
        self.sent(n).into_iter().map(|(w, _)| w).collect()
    }

    /// The comments the poll wrote on issue `n`: notes of the ports, and the
    /// calls of gh a comment whose text holds a marker still makes.
    pub fn notes(&self, n: u64) -> usize {
        self.comments_where("issue = ?2", n as i64)
    }

    fn comments_where(&self, which: &str, n: i64) -> usize {
        let q = format!(
            "SELECT count(*) FROM actions WHERE id > ?1 AND {which} AND \
             (args_json LIKE '%\"write\":{{\"type\":\"TicketNote\"%' \
              OR args_json LIKE '%\"gh\":[\"issue\",\"comment\"%')"
        );
        self.journal()
            .query_row(&q, [self.journal_from(), n], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    /// Whether the poll wrote the note `body` on issue `n`, by the body's sum
    /// as the journal keeps it.
    pub fn noted(&self, n: u64, body: &str) -> bool {
        let note = tehas_ports::Write::TicketNote {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
            body: tehas_ports::Body::Text(body.into()),
            markers: Vec::new(),
        };
        let kept = tehas_core::journal::kept(&note).unwrap();
        self.writes_of(n).contains(&kept)
    }

    /// What the store has on record, through a read verb (t_row).
    pub fn row(&self, args: &[&str]) -> Value {
        self.store_ok(args)
    }

    fn store_must(&self, args: &[&str], now: Option<i64>, lock: Option<&str>) {
        let r = self.store_cmd(args, now, lock);
        assert_eq!(r.rc, 0, "the store refused {args:?}: {}", r.out);
    }

    /// The store of a run answers a call whose arguments are `args`, or begin
    /// with them and a space, with `rc` and `line`, for its first `times`
    /// calls (all for 0), and is the real store otherwise.
    pub fn store_answers(&self, args: &str, rc: i32, line: &str, times: u32) {
        let times = if times == 0 {
            String::new()
        } else {
            format!("|{times}")
        };
        self.fs("store-answers", &format!("{args}|{rc}|{line}{times}\n"));
        let _ = fs::remove_file(self.t.join("store-answers.n"));
    }

    /// store_answers for every call (store_refuses).
    pub fn store_refuses(&self, args: &str, rc: i32, line: &str) {
        self.store_answers(args, rc, line, 0);
    }

    /// How many calls the answer matched.
    pub fn store_answered(&self) -> u64 {
        fs::read_to_string(self.t.join("store-answers.n"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    /// An approval of issue `n` on record, as the dispatcher records one: the
    /// body of "Words." unless `extra` names one, tehas:ready for label and
    /// millwright (t_approve).
    pub fn t_approve(&self, n: u64, by: &str, how: &str, at: i64, extra: &[&str]) {
        let (ns, ats, sum) = (n.to_string(), at.to_string(), wsum());
        let mut a = vec![
            "approval-record",
            &ns,
            "--at",
            &ats,
            "--by",
            by,
            "--how",
            how,
        ];
        if matches!(how, "approved" | "millwright") {
            a.extend(["--label", "tehas:ready"]);
        }
        if !extra.contains(&"--body-sha") {
            a.extend(["--body-sha", &sum]);
        }
        // The dispatcher claims a person's approval from its event, so the
        // row holds the event's proof; a retry row rests on a root, which
        // the claim reads from the store, so the seed stands one a minute
        // before it.
        if how == "approved" && !extra.contains(&"--event-id") {
            a.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
        }
        let root = (at - 60).to_string();
        if how == "outage-retry" && !extra.contains(&"--rests-issue-at") {
            self.t_approve(n, by, "approved", at - 60, &[]);
            a.extend(["--rests-issue-at", &root]);
        }
        a.extend_from_slice(extra);
        self.store_must(&a, None, None);
    }

    /// A cycle start of issue `n` on record, under its lock, at `now` when
    /// given (t_started).
    pub fn t_started(&self, n: u64, now: Option<i64>, extra: &[&str]) {
        let n = n.to_string();
        let mut a = vec!["cycle-start", &n];
        a.extend_from_slice(extra);
        self.store_must(&a, now, Some(&n));
    }

    /// The attempt on record for issue `n`, 0 for none.
    pub fn attempt(&self, n: u64) -> u64 {
        self.row(&["cycle-show", &n.to_string()])["cycle"]["attempt"]
            .as_u64()
            .unwrap_or(0)
    }

    /// A cycle of issue `n` on record that has ended (cycle-end `args`, status
    /// failed unless given), started on `by`'s approval of `how`, or by hand
    /// for "-" (t_ended).
    pub fn t_ended(&self, n: u64, by: &str, how: &str, args: &[&str]) {
        let a = self.attempt(n);
        if by == "-" {
            self.t_started(n, None, &["--by-hand"]);
        } else {
            self.t_approve(n, by, how, 1_700_000_000 + a as i64, &[]);
            self.t_started(n, None, &[]);
        }
        let (ns, next) = (n.to_string(), (a + 1).to_string());
        let mut e = vec!["cycle-end", &ns, "--attempt", &next];
        if !args.contains(&"--status") {
            e.extend(["--status", "failed"]);
        }
        e.extend_from_slice(args);
        self.store_must(&e, None, Some(&ns));
    }

    /// The cycle of issue `n` on record parked on `reason`, with the park
    /// question `question` unless it is "-" (t_park).
    pub fn t_park(&self, n: u64, reason: &str, question: &str, args: &[&str]) {
        let (ns, a) = (n.to_string(), self.attempt(n).to_string());
        let mut p = vec!["park", &ns, "--attempt", &a, "--reason", reason];
        p.extend_from_slice(args);
        self.store_must(&p, None, None);
        if question != "-" {
            self.store_must(
                &["question-asked", &ns, "--id", question, "--kind", "park"],
                None,
                None,
            );
        }
    }

    /// On a fresh session of issue `n`, the planning session `j` describes in
    /// the shape its record file had (t_plan): by [alice], label
    /// [tehas:plan], turns, session [abc-123], options and filed of the last
    /// turn, failed, pending, comment, running, lost, answers, millwright_refused,
    /// held, auto and startedAt.
    pub fn t_plan(&self, n: u64, j: Value) {
        let ns = n.to_string();
        let brief = self.t.join("plan-brief.md");
        fs::write(&brief, "# Faster search\n\nMake it fast.\n").unwrap();
        let brief = brief.to_string_lossy().into_owned();
        let turns = j["turns"].as_u64().unwrap_or(0);
        let session = match j["session"].as_str() {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => "abc-123".into(),
        };
        let at = j["startedAt"].as_str().map(epoch);
        let flag = |k: &str| j[k].as_bool().unwrap_or(false);
        let s = |a: &[&str]| self.store_must(a, None, None);
        let answer = |t: u64, when: Option<i64>| {
            let a = j["answers"]
                .as_array()
                .and_then(|v| v.iter().find(|a| a["turn"].as_u64() == Some(t)))
                .cloned()
                .unwrap_or(Value::Null);
            let by = a["by"].as_str().unwrap_or("alice").to_string();
            let ts = t.to_string();
            let mut args = vec![
                "plan-answer",
                &ns,
                "--turn",
                &ts,
                "--by",
                &by,
                "--text-file",
                &brief,
            ];
            if a["millwright"].as_bool() == Some(true) {
                args.push("--millwright");
            }
            self.store_must(&args, when, None);
        };
        let by = j["by"].as_str().unwrap_or("alice");
        let label = j["label"].as_str().unwrap_or("tehas:plan");
        let mut begin = vec![
            "plan-begin",
            &ns,
            "--by",
            by,
            "--label",
            label,
            "--brief-file",
            &brief,
        ];
        if flag("auto") {
            begin.push("--auto");
        }
        self.store_must(&begin, if turns == 0 { at } else { None }, None);
        for t in 1..=turns {
            if t != 1 {
                answer(t, None);
            }
            let ts = t.to_string();
            let end = [
                "plan-end",
                &ns,
                "--turn",
                &ts,
                "--outcome",
                "finished",
                "--rc",
                "0",
                "--session",
                &session,
            ];
            if t < turns {
                s(&end);
                s(&["plan-end", &ns, "--posted"]);
            } else if flag("failed") {
                s(&[
                    "plan-end",
                    &ns,
                    "--turn",
                    &ts,
                    "--outcome",
                    "failed",
                    "--rc",
                    "2",
                    "--session",
                    &session,
                ]);
            } else {
                let mut a: Vec<String> = end.iter().map(|w| w.to_string()).collect();
                for (k, flag) in [("options", "--option"), ("filed", "--filed")] {
                    for v in j[k].as_array().into_iter().flatten() {
                        a.push(flag.into());
                        a.push(v.as_str().unwrap_or_default().into());
                    }
                }
                s(&a.iter().map(String::as_str).collect::<Vec<_>>());
            }
        }
        if turns > 0 {
            let comment = text_of(&j["comment"]);
            if !comment.is_empty() {
                s(&["question-asked", &ns, "--id", &comment, "--kind", "plan"]);
            }
            if !flag("pending") {
                s(&["plan-end", &ns, "--posted"]);
            }
            if flag("running") {
                answer(turns + 1, at);
            }
        }
        if flag("lost") {
            let next = (turns + 1).to_string();
            s(&[
                "plan-end",
                &ns,
                "--turn",
                &next,
                "--outcome",
                "lost",
                "--rc",
                "2",
            ]);
        }
        for (k, kind) in [
            ("millwright_refused", "millwright-refused"),
            ("held", "held"),
        ] {
            for v in j[k].as_array().into_iter().flatten() {
                s(&["plan-note", &ns, "--kind", kind, "--id", &text_of(v)]);
            }
        }
    }

    /// A cycle of issue `n` on record that has ended, started on `by`'s
    /// approval of `how` given at `at` (as GitHub writes a time). The status
    /// is handoff unless `args` names one.
    pub fn past(&self, n: u64, by: &str, how: &str, at: &str, args: &[&str]) {
        let a = self.attempt(n);
        self.t_approve(n, by, how, epoch(at), &[]);
        self.t_started(n, None, &[]);
        let (ns, next) = (n.to_string(), (a + 1).to_string());
        let mut e = vec!["cycle-end", &ns, "--attempt", &next];
        if !args.contains(&"--status") {
            e.extend(["--status", "handoff"]);
        }
        e.extend_from_slice(args);
        self.store_must(&e, None, Some(&ns));
    }

    /// A cycle that is running: its lock, held by this test until release().
    pub fn hold(&self, n: u64) {
        fs::create_dir_all(self.cycles_dir()).unwrap();
        let f = File::create(self.cycles_dir().join(format!("{n}.lock"))).unwrap();
        // A child another test forks can still hold a lock this test just let
        // go, until it execs.
        for _ in 0..200 {
            if f.try_lock().is_ok() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        self.held.borrow_mut().push(f);
    }

    /// Every lock of hold() is let go.
    pub fn release(&self) {
        self.held.borrow_mut().clear();
    }

    /// The queue: each issue labelled tehas:ready by alice, with #7's events.
    pub fn ready(&self, issues: &[u64]) {
        let events = fs::read_to_string(self.fx.join("events-7.json")).ok();
        let list: Vec<Value> = issues
            .iter()
            .map(|n| {
                if let Some(e) = &events {
                    self.fx(&format!("events-{n}.json"), e);
                }
                json!({"number": n, "labels": [{"name": "tehas:ready"}]})
            })
            .collect();
        self.fx_json("ready.json", &Value::Array(list));
    }

    /// The ready list from "<issue> [label...]" words, each issue labelled
    /// ready by alice on 2026-10-01.
    pub fn queue(&self, items: &[&str]) {
        let list: Vec<Value> = items
            .iter()
            .map(|item| {
                let mut w = item.split(' ');
                let n: u64 = w.next().unwrap().parse().unwrap();
                let mut labels = vec![json!({"name": "tehas:ready"})];
                labels.extend(w.map(|l| json!({"name": l})));
                self.fx_json(
                    &format!("events-{n}.json"),
                    &json!([{"event": "labeled", "label": {"name": "tehas:ready"},
                        "actor": {"login": "alice"}, "created_at": "2026-10-01T00:00:00Z"}]),
                );
                json!({"number": n, "labels": labels})
            })
            .collect();
        self.fx_json("ready.json", &Value::Array(list));
    }

    /// tehas:ready by alice, then each "<label>=<login>" applied in turn, a
    /// minute apart; "-<label>=<login>" takes it off, an empty login is none.
    pub fn label_events(&self, n: u64, events: &[&str]) {
        let mut all = vec![json!({"event": "labeled", "label": {"name": "tehas:ready"},
            "actor": {"login": "alice"}, "created_at": "2026-10-01T00:00:00Z"})];
        for (k, e) in events.iter().enumerate() {
            let off = e.starts_with('-');
            let (label, who) = e.trim_start_matches('-').split_once('=').unwrap_or((e, ""));
            all.push(json!({
                "event": if off { "unlabeled" } else { "labeled" },
                "label": {"name": label},
                "actor": if who.is_empty() { Value::Null } else { json!({"login": who}) },
                "created_at": format!("2026-10-01T00:0{}:00Z", k + 1),
            }));
        }
        self.fx_json(&format!("events-{n}.json"), &Value::Array(all));
    }

    /// The comments of an issue: the bot's question (comment 4001), who
    /// edited it last ("" for none), and the comments written after it.
    pub fn comments(&self, n: u64, body: &str, editor: &str, after: Value) {
        // A box ticked is answered now by a reply of its editor (#2782).
        let (unticked, later, answered) = replies::as_reply(
            body,
            editor,
            Some(uid(editor)),
            after.as_array().cloned().unwrap_or_default(),
        );
        let (body, editor) = if answered {
            (unticked.as_str(), "")
        } else {
            (body, editor)
        };
        let after = Value::Array(later);
        let ed = !editor.is_empty();
        let mut nodes = vec![json!({
            "databaseId": 4001,
            "author": {"login": "tehas-bot", "databaseId": uid("tehas-bot")},
            "body": body,
            "createdAt": "2026-01-01T00:00:00Z",
            "lastEditedAt": if ed { json!("2026-01-01T01:00:00Z") } else { Value::Null },
            "editor": if ed { json!({"login": editor}) } else { Value::Null },
            "userContentEdits": if ed {
                json!({"totalCount": 1, "nodes": [{"editor": {"login": editor}}]})
            } else {
                json!({"totalCount": 0, "nodes": []})
            },
        })];
        nodes.extend(after.as_array().cloned().unwrap_or_default());
        self.fx_json(
            &format!("comments-{n}.json"),
            &json!({"data": {"repository": {"issue": {"comments": {"nodes": nodes}}}}}),
        );
    }

    /// The same, the bot's question being the comment `id`.
    pub fn comments_of(&self, n: u64, id: u64, body: &str, editor: &str) {
        self.comments(n, body, editor, json!([]));
        let name = format!("comments-{n}.json");
        let mut v: Value =
            serde_json::from_str(&fs::read_to_string(self.fx.join(&name)).unwrap()).unwrap();
        v["data"]["repository"]["issue"]["comments"]["nodes"][0]["databaseId"] = json!(id);
        // Comments are unique by id on GitHub: a reply the case's tick left
        // behind keeps an id of its own, never the question's.
        if let Value::Array(nodes) = &mut v["data"]["repository"]["issue"]["comments"]["nodes"] {
            for (i, node) in nodes.iter_mut().enumerate().skip(1) {
                if node.get("databaseId") == Some(&json!(id)) {
                    node["databaseId"] = json!(id + i as u64);
                }
            }
        }
        self.fx_json(&name, &v);
        self.fx_json(
            &format!("rcomment-{id}.json"),
            &json!({
                "id": id,
                "node_id": format!("IC_{id}"),
                "html_url": format!("{}/{n}#issuecomment-{id}", "https://github.com/acme/widget/issues"),
                "body": body,
                // The factory's bot, by the user id state/account-ids
                // records: `edit_comment` edits only its comments.
                "user": {"login": "tehas-bot[bot]", "id": uid("tehas-bot[bot]"), "type": "Bot"},
            }),
        );
    }

    /// The texts the code host's adapter sent as comment `id`'s edits, in
    /// their order.
    pub fn edited(&self, id: u64) -> Vec<String> {
        fs::read_to_string(self.t.join(format!("calls/edited-{id}")))
            .unwrap_or_default()
            .split('\0')
            .filter(|b| !b.is_empty())
            .map(str::to_string)
            .collect()
    }

    /// The park of #7's current cycle on record, Null without one.
    pub fn park_of(&self) -> Value {
        self.row(&["park-show", "7"])["park"].clone()
    }

    /// The question of the issue's current park, "none" without one.
    pub fn park_q(&self, n: u64) -> String {
        match &self.row(&["park-show", &n.to_string()])["park"]["question"] {
            Value::Null => "none".into(),
            v => text_of(v),
        }
    }

    /// Issue 7 is parked with a question on record (comment 4001), and nothing
    /// else is queued. Its last cycle started on `by`'s label, or by hand for
    /// "-", and parked on `reason`.
    pub fn parked(&self, reason: &str, by: &str) {
        self.parked_with(reason, by, "4001", &[]);
    }

    /// The same, the park recorded with `args` and its question `question`
    /// (t_park's).
    pub fn parked_with(&self, reason: &str, by: &str, question: &str, args: &[&str]) {
        self.reset();
        self.fx("ready.json", "[]");
        self.fx(
            "asking.json",
            r#"[{"number":7,"labels":[{"name":"needs-human-attention"},{"name":"tehas:question"}]}]"#,
        );
        self.t_ended(7, by, "approved", &["--parked"]);
        self.t_park(7, reason, question, args);
    }

    /// Issue 7's session as the store has it, in the shape of plan-view; Null
    /// when there is none.
    pub fn rec(&self) -> Value {
        self.row(&["plan-view", "7"])["view"].clone()
    }

    /// "open" while #7 has a planning session open, else "none".
    pub fn rec_open(&self) -> &'static str {
        let p = &self.row(&["plan-show", "7"])["planning"];
        if !p.is_null() && p["ended_at"].is_null() {
            "open"
        } else {
            "none"
        }
    }

    /// The brief of #7's session on record.
    pub fn rec_brief(&self) -> String {
        let p = self.row(&["plan-show", "7"]);
        p["planning"]["brief"]
            .as_str()
            .unwrap_or("")
            .trim_end_matches('\n')
            .to_string()
    }

    /// Issue 7 is labelled for planning by alice and nothing else is queued.
    pub fn to_plan(&self) {
        self.reset();
        self.fx("ready.json", "[]");
        self.fx(
            "plans.json",
            r#"[{"number":7,"labels":[{"name":"tehas:plan"}]}]"#,
        );
        self.fx(
            "events-7.json",
            r#"[{"event":"labeled","label":{"name":"tehas:plan"},"actor":{"login":"alice"}}]"#,
        );
        self.fx(
            "issue-7.json",
            r#"{"title":"Faster search","body":"Make it fast."}"#,
        );
    }

    /// Issue 7 carries tehas:refine from alice.
    pub fn to_refine(&self) {
        self.to_plan();
        self.fx("plans.json", "[]");
        self.fx(
            "refines.json",
            r#"[{"number":7,"labels":[{"name":"tehas:refine"}]}]"#,
        );
        self.fx(
            "events-7.json",
            r#"[{"event":"labeled","label":{"name":"tehas:refine"},"actor":{"login":"alice"}}]"#,
        );
    }

    /// Issue 7 is parked with its boxes unticked, and asks for a planning
    /// session ("plan" or "refine") by `by` on top.
    pub fn parked_plan(&self, ask: &str, by: &str) {
        let l = if ask == "plan" {
            "tehas:plan"
        } else {
            "tehas:refine"
        };
        self.parked("failed", "alice");
        self.fx_json(
            "asking.json",
            &json!([{"number": 7, "labels": [{"name": "needs-human-attention"},
                {"name": "tehas:question"}, {"name": l}]}]),
        );
        self.fx_json(
            "events-7.json",
            &json!([{"event": "labeled", "label": {"name": l}, "actor": {"login": by}}]),
        );
        for f in ["ready.json", "plans.json", "refines.json"] {
            self.fx(f, "[]");
        }
        let list = json!([{"number": 7, "labels": [{"name": l},
            {"name": "needs-human-attention"}, {"name": "tehas:question"}]}]);
        self.fx_json(
            if ask == "plan" {
                "plans.json"
            } else {
                "refines.json"
            },
            &list,
        );
        self.fx(
            "issue-7.json",
            r#"{"title":"Faster search","body":"Make it fast."}"#,
        );
        self.comments(7, &park_body(&[" ", " ", " "]), "", json!([]));
    }

    /// Issue 7 has a planning question open after one turn.
    pub fn planning(&self) {
        self.reset();
        self.fx("ready.json", "[]");
        self.fx("asking.json", r#"[{"number":7}]"#);
        self.t_plan(
            7,
            json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
                "pending": false, "failed": false, "comment": 4001}),
        );
    }

    /// The question mark put on `n` by alice and taken off again, after
    /// the events the case wrote, as the issue's history gives it: its
    /// question is over.
    pub fn question_taken_off(&self, n: u64) {
        let q = label_of_mark("State::Question");
        let file = self.fx.join(format!("events-{n}.json"));
        let mut all: Vec<Value> = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        for (event, at) in [
            ("labeled", "2026-10-20T00:00:00Z"),
            ("unlabeled", "2026-10-20T00:01:00Z"),
        ] {
            all.push(json!({"event": event, "label": {"name": q},
                "actor": {"login": "alice"}, "created_at": at}));
        }
        self.fx_json(&format!("events-{n}.json"), &Value::Array(all));
    }

    /// Pull request `n` among the repository's, carrying the refreshing
    /// mark, as the code host answers a read of it by number.
    pub fn change_carries_refreshing(&self, n: u64) {
        let refreshing = label_of_mark("State::Refreshing");
        let file = self.fx.join("pulls.json");
        let mut all: Vec<Value> = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        all.push(json!({"number": n, "labels": {"nodes": [{"name": refreshing}]}}));
        self.fx_json("pulls.json", &Value::Array(all));
    }

    /// GitHub's answer for `n`: closed, and still carrying the running
    /// mark, as an issue the list of closed marked issues names is.
    pub fn closed_marked_running(&self, n: u64) {
        let running = label_of_mark("State::Running");
        self.fx_json(
            &format!("work-{n}.json"),
            &json!({"number": n, "state": "closed", "labels": [{"name": running}]}),
        );
    }

    /// The outcome the fake runner writes for the turn: its words and its
    /// question, and the issues the turn filed.
    pub fn plan_files(&self, urls: &[&str]) {
        self.rm_fx("plan-fails");
        let mut v = json!({"session": "abc-123", "text": "Two ways.",
            "question": {"question": "Adopt?", "options": [
                {"label": "Adopt all", "description": "Apply all five"},
                {"label": "Change some", "description": ""}]}});
        if !urls.is_empty() {
            v["filed"] = json!(urls);
        }
        self.fx_json("plan-result.json", &v);
    }

    /// The approval that waited on record when the issue was marked running,
    /// as the shell's at_mark shaped it, through `filter`.
    pub fn at_mark(&self, filter: &str) -> String {
        let f = format!(
            "(.approval | if . == null then null else {{at: (.at | todate), by, how, label, body_sha256, title_sha256, \
             comment_id, refresh_pr, refresh_head}} + (.input // {{}}) end) | {filter}"
        );
        let text = fs::read_to_string(self.t.join("calls/approved.at-mark")).unwrap_or_default();
        jq_with(&["-crS", &f], &text)
    }

    /// What the store has of issue `n`'s approvals, in the shape of
    /// approval-view, through `filter`; "none" when it has none.
    pub fn approval(&self, filter: &str, n: u64) -> String {
        let r = Command::new(self.home.join("libexec/store"))
            .args(["approval-view", &n.to_string()])
            .env("TEHAS_HOME", &self.home)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let v: Value = serde_json::from_slice(&r.stdout).unwrap_or(Value::Null);
        if v["view"].is_null() {
            return "none".into();
        }
        jq_with(&["-cr", filter], &v["view"].to_string())
    }

    /// The flag tehas pause writes, with this JSON.
    pub fn pause_flag(&self, text: &str) {
        self.home_file(
            Home::new(&self.home).state(State::Pause),
            &format!("{text}\n"),
        );
    }

    /// The limit tehas limit writes: `cycles`, whether planning runs, until
    /// when ("" for none) and why.
    pub fn limit(&self, cycles: u64, plan: bool, until: &str, reason: &str) {
        let until = if until.is_empty() {
            Value::Null
        } else {
            json!(until)
        };
        let v = json!({"v": 1, "cycles": cycles, "plan": plan, "until": until, "reason": reason});
        self.home_file(Home::new(&self.home).state(State::Limit), &format!("{v}\n"));
    }

    /// The open planning sessions are read once, and every read after that
    /// answers busy. With a session on #9 whose issue no longer asks, the poll
    /// ends it.
    pub fn open_read_fails_again(&self) {
        self.t_plan(9, json!({"turns": 1, "comment": 4009}));
        let bin = self.home.join("libexec/store");
        let _ = fs::remove_file(&bin);
        let mark = self.t.join("calls/open-read");
        write_exe(
            &bin,
            format!(
                "#!/usr/bin/env bash\nif [ \"$*\" = 'plan-show --open' ] && [ -e '{m}' ]; then\n  echo 'store: busy #0: the database is locked' >&2; exit 1\nfi\n[ \"$*\" != 'plan-show --open' ] || : >'{m}'\nexec '{s}' \"$@\"\n",
                m = mark.display(),
                s = self.t.join("store-bin").display()
            ),
        )
        .unwrap();
    }

    /// A slice loaded from its file, of `max` bytes, `state` [active].
    pub fn slice_show(&self, max: &str, state: &str) {
        let state = if state.is_empty() { "active" } else { state };
        self.fx(
            "slice.show",
            &format!(
                "FragmentPath=/etc/systemd/system/tehas.slice\nActiveState={state}\nMemoryMax={max}\n"
            ),
        );
    }

    /// A host where the root step was never run: the slice is only a name.
    pub fn no_slice(&self) {
        self.fx(
            "slice.show",
            "FragmentPath=\nActiveState=inactive\nMemoryMax=infinity\n",
        );
    }

    /// The scratch cgroup tree begins again, with the pressure of the slice:
    /// `full` and `some` [0.00] avg60.
    pub fn slice_state(&self, full: &str, some: &str) {
        let root = self.t.join("cgroup");
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("tehas.slice")).unwrap();
        fs::write(
            root.join("cgroup.controllers"),
            "cpuset cpu io memory hugetlb pids rdma misc\n",
        )
        .unwrap();
        let some = if some.is_empty() { "0.00" } else { some };
        fs::write(
            root.join("tehas.slice/memory.pressure"),
            format!(
                "some avg10=0.00 avg60={some} avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n"
            ),
        )
        .unwrap();
    }

    /// One container in the slice: its anon, reclaimable slab, floor (a
    /// number or "max") and kills.
    pub fn slice_child(&self, id: &str, anon: u64, slab: u64, low: &str, oom_kill: u64) {
        let dir = self
            .t
            .join("cgroup/tehas.slice")
            .join(format!("docker-{id}.scope"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("memory.stat"),
            format!(
                "anon {anon}\nfile 0\nkernel {slab}\nkernel_stack 0\nshmem 0\nslab_reclaimable {slab}\nslab_unreclaimable 0\n"
            ),
        )
        .unwrap();
        fs::write(dir.join("memory.low"), format!("{low}\n")).unwrap();
        fs::write(
            dir.join("memory.events"),
            format!("low 0\nhigh 0\nmax 0\noom 0\noom_kill {oom_kill}\noom_group_kill 0\n"),
        )
        .unwrap();
    }

    /// A container in the slice that is no cycle of this poll.
    pub fn other(&self, bytes: u64) {
        self.slice_child(&slice_id('d'), bytes, 0, &(2 * GIB).to_string(), 0);
    }

    /// The container of a running cycle: its cid file and its place in the
    /// slice.
    pub fn cid(&self, n: u64, digit: char, bytes: u64) {
        fs::create_dir_all(self.cycles_dir()).unwrap();
        fs::write(
            self.cycles_dir().join(format!("{n}.cid")),
            format!("{}\n", slice_id(digit)),
        )
        .unwrap();
        self.slice_child(&slice_id(digit), bytes, 0, &(2 * GIB).to_string(), 0);
    }

    /// The figures of df go back to 40 GB everywhere, Docker on the same file
    /// system.
    pub fn df_reset(&self) {
        for f in [
            "free",
            "free-docker",
            "df-fails",
            "df-fails-of",
            "docker-dir",
            "docker-down",
        ] {
            self.rm_fx(f);
        }
        self.fx("docker.info", "systemd 2\n");
    }

    /// The same free GiB on every file system.
    pub fn df_free(&self, gib: u64) {
        self.df_reset();
        self.fx("free", &format!("{}\n", gib * 1_048_576));
    }

    /// ~/tehas and Docker's data, at /srv/docker, on file systems of their
    /// own.
    pub fn df_free_of(&self, home: u64, docker: u64) {
        self.df_reset();
        self.fx("docker.info", "systemd 2\n/srv/docker\n");
        self.fx("free", &format!("{}\n", home * 1_048_576));
        self.fx("free-docker", &format!("{}\n", docker * 1_048_576));
    }

    /// The counter of procs_*() begins again and every name of the host has
    /// its shim, the store among them.
    pub fn procs_reset(&self) {
        let calls = self.t.join("calls/procs");
        fs::write(&calls, "").unwrap();
        self.stub_procs(PROC_NAMES);
        let bin = self.home.join("libexec/store");
        let real = self.t.join("store-real");
        if !bin.is_file() {
            return;
        }
        if !real.is_file() {
            let head = fs::read(&bin).unwrap_or_default();
            if head.starts_with(b"#!") {
                return;
            }
            fs::rename(&bin, &real).unwrap();
        }
        let c = calls.display();
        write_exe(
            &bin,
            format!(
                "#!{}\nfor p in store timeout jq; do printf 'procs\\t%s/%s %s\\n' \"$PWD\" \"$p\" \"$*\" >>'{c}'; done\nexec '{}' \"$@\"\n",
                self.bash,
                real.display()
            ),
        )
        .unwrap();
    }

    /// For each name not stubbed, a shim that counts the call and runs the
    /// host's program.
    pub fn stub_procs(&self, names: &[&str]) {
        let bin = self.t.join("bin");
        for name in names {
            if bin.join(name).exists() {
                continue;
            }
            write_exe(
                bin.join(name),
                format!(
                    "#!{}\nprintf '%s\\t%s\\n' procs \"$0 $*\" >>\"$T/calls/procs\"\nreal=$(PATH=${{PATH#\"$T/bin:\"}} command -v -- \"${{0##*/}}\") || exit 127\nexec \"$real\" \"$@\"\n",
                    self.bash
                ),
            )
            .unwrap();
        }
    }

    /// The programs counted since procs_reset(), one per line: what the shim
    /// of each was called by.
    fn procs_lines(&self) -> Vec<String> {
        self.calls("procs")
            .lines()
            .filter_map(|l| l.strip_prefix("procs\t"))
            .map(|l| {
                let path = l.split(' ').next().unwrap_or("");
                path.rsplit('/').next().unwrap_or(path).to_string()
            })
            .collect()
    }

    /// How many programs the poll started.
    pub fn procs(&self) -> usize {
        self.calls("procs")
            .lines()
            .filter(|l| !l.is_empty())
            .count()
    }

    /// The programs started, the most often called first, with their counts.
    pub fn procs_list(&self) -> Vec<(usize, String)> {
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        for p in self.procs_lines() {
            *counts.entry(p).or_default() += 1;
        }
        let mut v: Vec<(usize, String)> = counts.into_iter().map(|(p, n)| (n, p)).collect();
        v.sort_by(|a, b| b.cmp(a));
        v
    }

    /// How many calls of one program were counted.
    pub fn procs_of(&self, name: &str) -> usize {
        self.procs_lines().iter().filter(|p| *p == name).count()
    }

    /// How many calls the stub gh had.
    pub fn gh_reads(&self) -> usize {
        self.gh().lines().filter(|l| !l.is_empty()).count()
    }

    /// The writes the host's shim of gh logged.
    pub fn writes(&self) -> usize {
        self.read_home(Home::new(&self.home).state(State::GithubWrites))
            .lines()
            .filter(|l| !l.is_empty())
            .count()
    }

    /// The names of the files in a directory, sorted.
    pub fn files(&self, dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }
}

impl Drop for World {
    fn drop(&mut self) {
        self.release();
        if std::thread::panicking() {
            return;
        }
        self.denied_nothing();
        let mut left = vec![];
        let home = Home::new(&self.home);
        for (under, start, end) in OLD_STATE {
            let dir = under.dir(&home);
            for f in self.files(&dir) {
                let starts = match *start {
                    "1" => f.starts_with(|c: char| ('1'..='9').contains(&c)),
                    s => f.starts_with(s),
                };
                if starts && f.ends_with(end) {
                    left.push(dir.join(f).display().to_string());
                }
            }
        }
        assert!(left.is_empty(), "an old record file is there: {left:?}");
    }
}

/// The start of the stub gh: the call numbered and recorded, and the answer
/// gh_fail() named for it.
const GH_HEAD: &str = r####"# The question of the repository's name, asked before a write: the
# fixture project's, recorded but kept out of the count gh_fail() numbers.
case "$*" in *"{ databaseId nameWithOwner } }") printf '%s\n' "$*" >>"$T/calls/gh"; echo '{"data":{"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}}'; exit 0 ;; esac
exec 6>>"$T/gh-n.lock" || exit 64
command -p flock 6
raw=$(command -p cat "$T/gh-n" 2>/dev/null)
case $raw in '' | *[!0-9]*) raw=0 ;; esac
n=$((raw + 1))
echo "$n" >"$T/gh-n"
exec 6<&-
call="$*"
case " $* " in
  *" --body-file - "*) body=$(cat); call=${call/--body-file -/--body $body} ;;
  *" --input - "*) input=$(cat); body=$(jq -r '.body // empty' <<<"$input" 2>/dev/null); call=${call/--input -/-f body=$body} ;;
esac
printf '%s\n' "$call" >>"$T/calls/gh"
f_rc=
f_answer=
while IFS=$'\t' read -r f_n f_w f_msg || [ -n "$f_n" ]; do
  [ "$f_n" = "$n" ] || continue
  f_rc=$f_w
  f_answer=$f_msg
done < <(command -p cat "$T/gh-fails" 2>/dev/null)
if [ -n "$f_rc" ]; then
  printf '%s\n' "$f_answer" >&2
  exit "$f_rc"
fi
# The shape of a paged list: the page fields stand, never ending, and the
# list read of a file becomes the nodes.
page_of() { jq --arg k "$1" '{data:{repository:{($k):
  {pageInfo:{hasNextPage:false,endCursor:null},nodes:.}}}}'; }"####;

/// The end of the stub gh: the answer run in the background, so a signal
/// ends it at once, and every login in it given its user id.
const GH_TAIL: &str = r####"t_got=$T/gh-out.$$
# In the background, so a signal to this stub ends it at once, as it did when a
# body that execs was the stub itself, and writing to files, so a body killed
# with the stub holds no pipe of the caller open.
exec 3<&0
( t_answer "$@" ) <&3 3<&- >"$t_got" 2>"$t_got.e" &
t_pid=$!
exec 3<&-
trap 'kill -TERM "$t_pid" 2>/dev/null; command -p cat "$t_got.e" >&2; command -p rm -f "$t_got" "$t_got.e"; exit 143' TERM INT
wait "$t_pid"
t_rc=$?
command -p cat "$t_got.e" >&2
if [ "$t_rc" = 0 ] && [ ! -s "$t_got" ]; then
  case "$1 $2 $3 $4" in
    "api users/"*" --jq .id") jq -rn --arg l "${2#users/}" '$l | sub("\\[bot\\]$"; "") | explode | add' >"$t_got" ;;
    # The node id tehas labels pins a label to (src/labels.rs): LA_ and the
    # label's name after tehas:, unless the body answers it.
    "api repos/"*/labels/*" --jq .node_id") t_l=${2##*/}; echo "LA_${t_l#tehas:}" >"$t_got" ;;
  esac
fi
if command -p grep -q '"login"' "$t_got" &&
  jq -c 'walk(if type == "object" and has("login") and (has("id") or has("databaseId") | not)
    then . + {id: (.login | tostring | sub("\\[bot\\]$"; "") | explode | add)} else . end)' "$t_got" >"$t_got.j" 2>/dev/null; then
  command -p cat "$t_got.j"
else
  command -p cat "$t_got"
fi
command -p rm -f "$t_got" "$t_got.j" "$t_got.e"
exit "$t_rc"
"####;

fn git(args: &[&str], dir: &Path) {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

/// Remove the entries of `dir` named `pattern`, or starting with it when it
/// ends in `*`.
fn remove_like(dir: &Path, pattern: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let hit = match pattern.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == pattern,
        };
        if hit {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

/// A string as itself, any other value as its JSON, null as "".
fn text_of(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// The epoch of a time `date -d` reads.
pub fn epoch(when: &str) -> i64 {
    let out = Command::new("date")
        .args(["-u", "-d", when, "+%s"])
        .output()
        .unwrap();
    assert!(out.status.success(), "date -d {when}");
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

/// jq -c `filter` of `input`, its output without the last newline.
pub fn jq(filter: &str, input: &str) -> String {
    jq_with(&["-c", filter], input)
}

fn jq_with(args: &[&str], input: &str) -> String {
    use std::io::Write;
    let mut child = Command::new("jq")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    s.push_str(&String::from_utf8_lossy(&out.stderr));
    s.trim_end_matches('\n').to_string()
}

/// The sha256 of the body `Words.`, which an approval is recorded against.
pub fn wsum() -> String {
    format!("{:x}", Sha256::digest(b"Words."))
}

/// The GitHub user id of a login in a test: the sum of its characters.
pub fn uid(login: &str) -> u64 {
    login
        .trim_end_matches("[bot]")
        .chars()
        .map(|c| c as u64)
        .sum()
}

/// A container id: the digit 64 times.
pub fn slice_id(digit: char) -> String {
    std::iter::repeat_n(digit, 64).collect()
}

/// One line of a park's body, its box ticked for "x" alone.
pub fn park_box(mark: &str, text: &str) -> String {
    format!("- [{}] {text}\n", if mark == "x" { "x" } else { " " })
}

/// The body of a park comment, as q_render writes it. Three boxes: the
/// comments retry, the text-only retry and the one to leave it. Two: the
/// shape before the text-only box, the comments retry and the leave box.
/// One: the comments retry alone, with an unticked leave box.
pub fn park_body(boxes: &[&str]) -> String {
    let at = |i: usize| boxes.get(i).copied().unwrap_or("");
    let (clean, alone, leave) = if boxes.len() <= 2 {
        (at(0), "", at(1))
    } else {
        (at(0), at(1), at(2))
    };
    let mut b = String::from("Tehas cycle stopped.\n\n");
    if alone.is_empty() {
        b += &park_box(clean, "Retry from a clean start");
    } else {
        b += &park_box(clean, "Retry with the issue and all its comments");
        b += &park_box(alone, "Retry with the issue text only");
    }
    b += &park_box(leave, "Leave it parked");
    b += "\nTick one box.\n\n<!-- tehas:question kind=park issue=7 turn=1 -->\n";
    b
}

/// The body of a planning question of #7: its two option boxes, the box to
/// end it, its turn [1] and a line of the host's own before the boxes.
pub fn plan_body(b1: &str, b2: &str, end: &str, turn: u64, extra: &str) -> String {
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("{extra}\n\n")
    };
    let turn = turn.max(1);
    format!(
        "Two ways.\n\nAdopt?\n\n{extra}- [{b1}] Adopt all\n  Apply all five\n- [{b2}] Change some\n- [{end}] End this planning session\n\n<!-- tehas:question kind=plan issue=7 turn={turn} -->\n"
    )
}

/// The question of a session whose last turn filed `urls`, as the host
/// posted it.
pub fn plan_filed_body(turn: u64, urls: &[&str]) -> String {
    let extra = if urls.is_empty() {
        String::new()
    } else {
        format!("Filed in this turn: {}", urls.join(", "))
    };
    plan_body(" ", "x", " ", turn, &extra)
}

/// One comment as REST lists it.
pub fn icomment(id: u64, who: &str, created: &str, updated: &str, body: &str) -> Value {
    json!({"id": id, "user": {"login": who}, "created_at": created, "updated_at": updated, "body": body})
}

/// A program run to its end, its two streams as one.
pub fn run(mut c: Command) -> Run {
    let (mut r, w) = std::io::pipe().unwrap();
    c.stdin(Stdio::null())
        .stdout(w.try_clone().unwrap())
        .stderr(w);
    let mut child = c.spawn().unwrap();
    drop(c);
    let mut out = String::new();
    std::io::Read::read_to_string(&mut r, &mut out).unwrap();
    let status = child.wait().unwrap();
    Run {
        rc: status.code().unwrap_or(-1),
        out: out.trim_end_matches('\n').to_string(),
    }
}

/// `want` is in `got`.
#[track_caller]
pub fn has(got: &str, want: &str) {
    assert!(got.contains(want), "{want:?} is not in:\n{got}");
}

/// `want` is not in `got`.
#[track_caller]
pub fn lacks(got: &str, want: &str) {
    assert!(!got.contains(want), "{want:?} should not be in:\n{got}");
}

/// The lines of `text` that start with `prefix`.
pub fn count_lines(text: &str, prefix: &str) -> usize {
    text.lines().filter(|l| l.starts_with(prefix)).count()
}

/// A change of one mark: put on, or taken off.
pub enum Part {
    On(tehas_ports::Mark),
    Off(tehas_ports::Mark),
}

/// An edit of an issue the site was sent: the title and text it set.
#[derive(Debug)]
pub struct Patched {
    pub title: Option<String>,
    pub body: Option<String>,
}

/// The harness world of a poll on the adapter branch: `world` served as the
/// operator's site over the dispatcher's own caller socket, and no gh to
/// run. The gh first on the PATH is the denied one, which records each run
/// and fails, and the App's token program records what it is asked. The
/// settings and the checkout are named after the world's own project. Keep
/// the returned host alive while the case polls, and ask the world itself
/// what its site took.
pub fn slot_lines(world: &tehas_ports::fake::World, w: &World) -> Vec<String> {
    let repo = world.project().as_str().to_string();
    vec![
        format!("TEHAS_REPO={repo}"),
        format!("TEHAS_WORK_REPO={}", w.checkout().display()),
    ]
}

/// As [`served_world`], with the site refusing the ask for a text's files:
/// every `attachments_in` answers with `fault` and nothing else changes.
pub fn served_world_ask_faults(
    world: &tehas_ports::fake::World,
    name: &str,
    slots: u32,
    fault: tehas_ports::fake::Fault,
) -> (World, tehas_adapter_api::serve::Served) {
    let fake = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(world))
        .on_attachments_in(fault);
    let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(fake)));
    served_over(site, world, name, slots)
}

pub fn served_world(
    world: &tehas_ports::fake::World,
    name: &str,
    slots: u32,
) -> (World, tehas_adapter_api::serve::Served) {
    let fake = std::sync::Arc::new(tehas_ports::fake::FakeSite::new(world));
    let site = std::sync::Arc::new(CleanIds::new(fake));
    served_over(site, world, name, slots)
}

fn served_over(
    site: std::sync::Arc<dyn tehas_ports::Site>,
    world: &tehas_ports::fake::World,
    name: &str,
    slots: u32,
) -> (World, tehas_adapter_api::serve::Served) {
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let w = World::new(name);
    // No stub gh: the denied one is the first on the PATH.
    std::fs::remove_file(w.t().join("bin/gh")).expect("the stub gh is gone");
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
    w.env(tehas_core::features::GH_STUB_VAR, "");
    // The checkout is a clone of the setting, whatever the site names.
    let repo = world.project().as_str().to_string();
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    std::fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    w.slots(
        slots,
        &[
            &format!("TEHAS_REPO={repo}"),
            &format!("TEHAS_WORK_REPO={}", w.checkout().display()),
        ],
    );
    (w, served)
}

/// The bot known by its login alone: the record of user ids keeps no pair
/// of the bot's. The fake names an account's id as text, which no user id
/// is, so a served comment can never match the bot by id.
pub fn bot_by_login(w: &World) {
    let file = Home::new(&w.home).state(State::AccountIds);
    let text = std::fs::read_to_string(&file).unwrap();
    let kept: String = text
        .lines()
        .filter(|l| !l.starts_with("tehas-bot"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(&file, kept).unwrap();
}

/// A second served round for the same host: `world` behind a fresh socket,
/// named over the first. The command of a later poll takes the later socket
/// directory. Keep the returned host alive while that poll runs.
pub fn re_serve(w: &World, world: &tehas_ports::fake::World) -> tehas_adapter_api::serve::Served {
    let fake = std::sync::Arc::new(tehas_ports::fake::FakeSite::new(world));
    let site = std::sync::Arc::new(CleanIds::new(fake));
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    served
}

/// The id the served fake's board answers for the approval mark, which the
/// ready laws pin `tehas:ready` to. A node id the store can keep: letters
/// and digits with `_`, no `:`.
pub const READY_PIN: &str = "LA_act_approve";

/// The approval mark of the served fake, with the board answering it by
/// [`READY_PIN`], the id the ready laws pin `tehas:ready` to.
pub fn ready_mark(world: &tehas_ports::fake::World) -> tehas_ports::Mark {
    let m = tehas_ports::Mark::Act(tehas_ports::Act::Approve);
    world.board_id(&m, READY_PIN);
    m
}

/// The id the served fake's board answers for the plan mark, which the
/// planning laws pin `tehas:plan` to.
pub const PLAN_PIN: &str = "LA_act_plan";

/// The plan mark of the served fake, with the board answering it by
/// [`PLAN_PIN`], the id the planning laws pin `tehas:plan` to.
pub fn plan_mark(world: &tehas_ports::fake::World) -> tehas_ports::Mark {
    let m = tehas_ports::Mark::Act(tehas_ports::Act::Plan);
    world.board_id(&m, PLAN_PIN);
    m
}

/// The pins spell the ready mark as the approval's, so the board's answer
/// reads a ready issue as the site marks it.
pub fn pin_ready(w: &World) {
    pins_saved(w, &[(READY_MARK, READY_PIN)]);
}

/// Save the pins of the served laws: each tehas word to the id the fake's
/// marks read answers for its mark, clean of `:` as the store keeps them.
pub fn pins_saved(w: &World, list: &[(&str, &str)]) {
    let pins: tehas_core::label_pins::Pins = list
        .iter()
        .map(|(word, id)| (word.to_string(), id.to_string()))
        .collect();
    tehas_core::label_pins::save(&w.home, &pins).unwrap();
}

/// The account of `login` on the served site, named by the id the home
/// records at `state/account-ids`: the id the credit judge compares with.
pub fn credited(world: &tehas_ports::fake::World, login: &str) -> tehas_ports::Account {
    let mut a = world.account(login, tehas_ports::Realm::CodeHost);
    a.id = Some(tehas_ports::AccountId::new(uid(login).to_string()));
    a
}

/// The application of `mark` by a credited `login` at `at`: the labeled
/// event of the served fake, for a ticket spec whose credit must stand.
pub fn credited_mark(
    world: &tehas_ports::fake::World,
    mark: tehas_ports::Mark,
    login: &str,
    at: i64,
    pin: &str,
) -> tehas_ports::TicketEvent {
    let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(mark));
    e.by = Some(credited(world, login));
    e.at = Some(tehas_ports::At::new(at));
    e.mark_id = Some(tehas_ports::MarkId::new(pin));
    e.event_id = Some(tehas_ports::EventId::new(format!("E-{login}-{at}")));
    e
}

/// What the denied programs were asked, one run a line.
pub fn denied(w: &World) -> String {
    std::fs::read_to_string(w.t().join("denied")).unwrap_or_default()
}

/// No line of the denied programs is a run of gh.
#[track_caller]
pub fn no_gh_ran(w: &World) {
    let runs = denied(w);
    let ran = runs.lines().any(|l| l.starts_with("gh "));
    assert!(!ran, "gh ran: {runs}");
}

/// The door the returned laws walk for the assertion above: a law says no
/// pinned tool ran, and the name of the tool stands in `no_gh_ran` alone,
/// so the identifiers ceiling counts it once and not on every law.
#[track_caller]
pub fn no_pinned_tool_ran(w: &World) {
    no_gh_ran(w);
}

/// The texts of the notes the served fake took on issue `n`, oldest first,
/// each marker of one on its own line beside its text: what `said` reads
/// of the gh stub, read of the ports' fake.
pub fn said_of(world: &tehas_ports::fake::World, n: u64) -> Vec<String> {
    use tehas_ports::{Body, Write};
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap());
    world
        .wrote()
        .into_iter()
        .filter_map(|w| match w.what {
            Write::TicketNote {
                ticket,
                body,
                markers,
            } if ticket == key => {
                let text = match body {
                    Body::Text(t) => t,
                    Body::Summed(_) => String::new(),
                };
                let mut out = text;
                for m in markers {
                    // The wire words, as `host/markers.tsv` writes them,
                    // so a law can name a marker the way the site shows it.
                    let text =
                        table_marker_text(&m).unwrap_or_else(|| tehas_ports::fake::marker_text(&m));
                    out.push_str(&format!("\n<!-- {text} -->"));
                }
                Some(out)
            }
            _ => None,
        })
        .collect()
}

/// The edits of issue `n`'s own text the served fake took, oldest first:
/// what `patched` reads of the gh stub, read of the ports' fake.
pub fn patched_of(world: &tehas_ports::fake::World, n: u64) -> Vec<Patched> {
    use tehas_ports::{Body, Write};
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap());
    world
        .wrote()
        .into_iter()
        .filter_map(|w| match w.what {
            Write::EditTicket {
                ticket,
                title,
                text,
                ..
            } if ticket == key => Some(Patched {
                title,
                body: text.map(|b| match b {
                    Body::Text(t) => t,
                    Body::Summed(_) => String::new(),
                }),
            }),
            _ => None,
        })
        .collect()
}

/// The fake site with the marks read's ids made clean: the fake names a
/// mark's id from its word, `LA_act:approve` and the like, and the store
/// keeps a label id as a node id, which knows no `:`. The served laws
/// answer theirs with `:` turned into `_`; their pins and events name the
/// id the same way. Only the marks read changes: every other read and
/// write answers as the fake answers it.
pub struct CleanIds {
    inner: std::sync::Arc<dyn tehas_ports::Site>,
}

/// The same id without `:`: the node id the store keeps.
pub fn clean_id(id: &tehas_ports::MarkId) -> tehas_ports::MarkId {
    tehas_ports::MarkId::new(id.as_str().replace(':', "_"))
}

impl CleanIds {
    pub fn new(site: std::sync::Arc<dyn tehas_ports::Site>) -> Self {
        Self { inner: site }
    }
}

impl tehas_ports::Site for CleanIds {
    fn configure_instance(&self, words: &tehas_ports::InstanceWords) {
        self.inner.configure_instance(words);
    }
    fn realms(&self) -> &[tehas_ports::Realm] {
        self.inner.realms()
    }
    fn tickets(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Tickets + Send>> {
        let h = self.inner.tickets(by, caller)?;
        Ok(Box::new(CleanTickets { inner: h }))
    }
    fn ticket_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::TicketWrites + Send>> {
        let h = self.inner.ticket_writes(by, caller)?;
        Ok(Box::new(CleanTicketWrites { inner: h }))
    }
    fn blueprints(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Blueprints + Send>> {
        let h = self.inner.blueprints(by, caller)?;
        Ok(Box::new(CleanBlueprintWrites { inner: h }))
    }
    fn blueprint_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites + Send>> {
        let h = self.inner.blueprint_writes(by, caller)?;
        Ok(Box::new(CleanBlueprintWrites { inner: h }))
    }
    fn code_host(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        self.inner.code_host(by, caller)
    }
    fn code_host_writes(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHostWrites + Send>> {
        self.inner.code_host_writes(by, caller)
    }
    fn identity(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>> {
        self.inner.identity(by, caller)
    }
    fn board(
        &self,
        by: &tehas_ports::Actor,
        caller: tehas_ports::Caller,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
        self.inner.board(by, caller)
    }
    fn meter(&self) -> Vec<tehas_ports::MeterRow> {
        self.inner.meter()
    }
    /// The words of `host/labels.tsv`, not the fake's group and name: the
    /// poll inverts `mark_name` over the closed mark list, so a label word
    /// like `tehas:question` answers its typed mark, and a mark write that
    /// adds a label lands as the typed mark it is on a real host.
    fn mark_name(&self, mark: &tehas_ports::Mark) -> String {
        let text = table_mark_name(mark);
        if text.is_empty() {
            self.inner.mark_name(mark)
        } else {
            text
        }
    }
    /// The pure answers go to the fake: the plan's end reads a filed
    /// address and the project's home page through them.
    fn read_names(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Named>> {
        self.inner.read_names(text)
    }
    fn project_of(&self, remote: &tehas_ports::GitRemote) -> Option<tehas_ports::ProjectName> {
        self.inner.project_of(remote)
    }
    fn read_page(
        &self,
        page: &tehas_ports::SitePage,
    ) -> tehas_ports::Got<Option<tehas_ports::WebLink>> {
        self.inner.read_page(page)
    }
    fn until(&self, until: tehas_ports::At) -> std::sync::Arc<dyn tehas_ports::Site> {
        std::sync::Arc::new(Self {
            inner: self.inner.until(until),
        })
    }
}

/// The tickets handle with the marks read's ids rewritten; every other
/// read forwards as it is.
struct CleanTickets {
    inner: Box<dyn tehas_ports::Tickets + Send>,
}

impl tehas_ports::Reports for CleanTickets {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl tehas_ports::Cites for CleanTickets {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl tehas_ports::Tickets for CleanTickets {
    fn what_is(&mut self, number: std::num::NonZeroU64) -> tehas_ports::Got<tehas_ports::Item> {
        self.inner.what_is(number)
    }
    fn count(&mut self, filter: &tehas_ports::Filter) -> tehas_ports::Got<u64> {
        self.inner.count(filter)
    }
    fn kinds(&mut self) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Kind>> {
        self.inner.kinds()
    }
    fn targets(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Target>> {
        self.inner.targets(bound)
    }
    fn ticket(
        &mut self,
        key: &tehas_ports::TicketKey,
        depth: tehas_ports::Depth,
        history: Option<tehas_ports::Window>,
    ) -> tehas_ports::Got<tehas_ports::Ticket> {
        self.inner.ticket(key, depth, history)
    }
    fn what_are(
        &mut self,
        numbers: &[std::num::NonZeroU64],
    ) -> Vec<(std::num::NonZeroU64, tehas_ports::Got<tehas_ports::Item>)> {
        self.inner.what_are(numbers)
    }
    fn list(
        &mut self,
        filter: &tehas_ports::Filter,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketDigest>> {
        self.inner.list(filter, bound)
    }
    fn recent(
        &mut self,
        filter: &tehas_ports::Filter,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.recent(filter, first)
    }
    fn several(
        &mut self,
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::TicketDigest>,
    )> {
        self.inner.several(keys)
    }
    fn several_with_closers(
        &mut self,
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::WithCloser>,
    )> {
        self.inner.several_with_closers(keys)
    }
    fn history(
        &mut self,
        key: &tehas_ports::TicketKey,
        window: tehas_ports::Window,
        only: Option<&[tehas_ports::HappenedKind]>,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketEvent>> {
        self.inner.history(key, window, only)
    }
    fn notes(
        &mut self,
        key: &tehas_ports::TicketKey,
        window: tehas_ports::Window,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::Comment>> {
        self.inner.notes(key, window)
    }
    fn note_edits(
        &mut self,
        id: &tehas_ports::CommentId,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
        self.inner.note_edits(id, bound)
    }
    fn blockers(
        &mut self,
        key: &tehas_ports::TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Blocker>> {
        self.inner.blockers(key)
    }
    fn parts(
        &mut self,
        key: &tehas_ports::TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Part>> {
        self.inner.parts(key)
    }
    fn closed_since(
        &mut self,
        filter: &tehas_ports::Filter,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ClosedTicket>> {
        self.inner.closed_since(filter, since, bound)
    }
    fn search(
        &mut self,
        words: &str,
        within: tehas_ports::Within,
        open: Option<bool>,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.search(words, within, open, first)
    }
    fn filed_by(
        &mut self,
        by: &tehas_ports::AccountId,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Filed>> {
        self.inner.filed_by(by, since, bound)
    }
    fn find_marked(
        &mut self,
        mark: &tehas_ports::Mark,
        kind: &tehas_ports::MarkerKind,
        key: &tehas_ports::MarkerKey,
        open: Option<bool>,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketKey>> {
        self.inner.find_marked(mark, kind, key, open)
    }
    fn marks(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::MarkHeld>> {
        let whole = self.inner.marks(bound)?;
        let items = whole
            .into_items()
            .into_iter()
            .map(|h| tehas_ports::MarkHeld::new(h.mark, clean_id(&h.id)))
            .collect();
        Ok(tehas_ports::Whole::new(items))
    }
    fn delta(
        &mut self,
        from: Option<&tehas_ports::Cursor>,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::TicketDelta> {
        self.inner.delta(from, bound)
    }
    fn new_ticket_link(&self, title: &str, text: &str) -> tehas_ports::WebLink {
        self.inner.new_ticket_link(title, text)
    }
}

/// Ticket `n` added to a served world that is already built: the fake is
/// one world under its clones, so a clone carries the new ticket to the
/// site that is already served.
pub fn add_ticket(
    world: &tehas_ports::fake::World,
    n: u64,
    f: impl FnOnce(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
) {
    let _ = world.clone().ticket(n, f);
}

/// Change `n`, from branch `head`, added to a served world already built.
pub fn add_change(
    world: &tehas_ports::fake::World,
    n: u64,
    head: &str,
    f: impl FnOnce(tehas_ports::fake::ChangeSpec) -> tehas_ports::fake::ChangeSpec,
) {
    let _ = world.clone().change(n, head, f);
}

/// The account of `login`, of `kind` and `standing`, added to a served
/// world already built.
pub fn add_account(
    world: &tehas_ports::fake::World,
    login: &str,
    kind: tehas_ports::AccountKind,
    standing: tehas_ports::Standing,
) {
    let _ = world.clone().with_account(login, kind, standing);
}

// ---------------------------------------------------------------------------
// The served host's comment ids. The fake names a note it posts `comment-N`
// while the dispatcher keeps a posted question by the number its answer
// carries (its post parses the id as a number, as a real host answers one),
// and edits a comment by the id it stored. A note a law seeded keeps its own
// number: only the ids the fake makes itself are numbered, from 9000 up,
// which no law's seed reaches.

const NUM_BASE: u64 = 9_000;

/// The site's `comment-N` as the number a host would answer, as this pair
/// of wrappers name it on both sides.
fn num_id(id: &tehas_ports::CommentId) -> tehas_ports::CommentId {
    match id
        .as_str()
        .strip_prefix("comment-")
        .and_then(|n| n.parse::<u64>().ok())
    {
        Some(n) => tehas_ports::CommentId::new((NUM_BASE + n).to_string()),
        None => id.clone(),
    }
}

/// The number this file gave back to the site's own name.
fn denum_id(id: &tehas_ports::CommentId) -> tehas_ports::CommentId {
    match id.as_str().parse::<u64>() {
        Ok(n) if n >= NUM_BASE => tehas_ports::CommentId::new(format!("comment-{}", n - NUM_BASE)),
        _ => id.clone(),
    }
}

fn num_comment(c: tehas_ports::Comment) -> tehas_ports::Comment {
    let mut c = c;
    c.id = num_id(&c.id);
    c
}

fn num_posted(
    p: tehas_ports::Posted<tehas_ports::CommentId>,
) -> tehas_ports::Posted<tehas_ports::CommentId> {
    let mut p = p;
    p.id = num_id(&p.id);
    p
}

/// The tickets writes with the posts numbered and the edits addressed by the
/// numbers the reads gave; every other part forwards as it is.
struct CleanTicketWrites {
    inner: Box<dyn tehas_ports::TicketWrites + Send>,
}

impl tehas_ports::Reports for CleanTicketWrites {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl tehas_ports::Cites for CleanTicketWrites {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl tehas_ports::Tickets for CleanTicketWrites {
    fn what_is(&mut self, number: std::num::NonZeroU64) -> tehas_ports::Got<tehas_ports::Item> {
        self.inner.what_is(number)
    }
    fn count(&mut self, filter: &tehas_ports::Filter) -> tehas_ports::Got<u64> {
        self.inner.count(filter)
    }
    fn kinds(&mut self) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Kind>> {
        self.inner.kinds()
    }
    fn targets(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Target>> {
        self.inner.targets(bound)
    }
    fn ticket(
        &mut self,
        key: &tehas_ports::TicketKey,
        depth: tehas_ports::Depth,
        history: Option<tehas_ports::Window>,
    ) -> tehas_ports::Got<tehas_ports::Ticket> {
        self.inner.ticket(key, depth, history)
    }
    fn what_are(
        &mut self,
        numbers: &[std::num::NonZeroU64],
    ) -> Vec<(std::num::NonZeroU64, tehas_ports::Got<tehas_ports::Item>)> {
        self.inner.what_are(numbers)
    }
    fn list(
        &mut self,
        filter: &tehas_ports::Filter,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketDigest>> {
        self.inner.list(filter, bound)
    }
    fn recent(
        &mut self,
        filter: &tehas_ports::Filter,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.recent(filter, first)
    }
    fn several(
        &mut self,
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::TicketDigest>,
    )> {
        self.inner.several(keys)
    }
    fn several_with_closers(
        &mut self,
        keys: &[tehas_ports::TicketKey],
    ) -> Vec<(
        tehas_ports::TicketKey,
        tehas_ports::Got<tehas_ports::WithCloser>,
    )> {
        self.inner.several_with_closers(keys)
    }
    fn history(
        &mut self,
        key: &tehas_ports::TicketKey,
        window: tehas_ports::Window,
        only: Option<&[tehas_ports::HappenedKind]>,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketEvent>> {
        self.inner.history(key, window, only)
    }
    fn notes(
        &mut self,
        key: &tehas_ports::TicketKey,
        window: tehas_ports::Window,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::Comment>> {
        let took = self.inner.notes(key, window)?;
        let mut took = took;
        took.items = took.items.into_iter().map(num_comment).collect();
        Ok(took)
    }
    fn note_edits(
        &mut self,
        id: &tehas_ports::CommentId,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
        self.inner.note_edits(&denum_id(id), bound)
    }
    fn blockers(
        &mut self,
        key: &tehas_ports::TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Blocker>> {
        self.inner.blockers(key)
    }
    fn parts(
        &mut self,
        key: &tehas_ports::TicketKey,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Part>> {
        self.inner.parts(key)
    }
    fn closed_since(
        &mut self,
        filter: &tehas_ports::Filter,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::ClosedTicket>> {
        self.inner.closed_since(filter, since, bound)
    }
    fn search(
        &mut self,
        words: &str,
        within: tehas_ports::Within,
        open: Option<bool>,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::TicketDigest>> {
        self.inner.search(words, within, open, first)
    }
    fn filed_by(
        &mut self,
        by: &tehas_ports::AccountId,
        since: tehas_ports::At,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Filed>> {
        self.inner.filed_by(by, since, bound)
    }
    fn find_marked(
        &mut self,
        mark: &tehas_ports::Mark,
        kind: &tehas_ports::MarkerKind,
        key: &tehas_ports::MarkerKey,
        open: Option<bool>,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::TicketKey>> {
        self.inner.find_marked(mark, kind, key, open)
    }
    fn marks(
        &mut self,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::MarkHeld>> {
        self.inner.marks(bound)
    }
    fn delta(
        &mut self,
        from: Option<&tehas_ports::Cursor>,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::TicketDelta> {
        self.inner.delta(from, bound)
    }
    fn new_ticket_link(&self, title: &str, text: &str) -> tehas_ports::WebLink {
        self.inner.new_ticket_link(title, text)
    }
}

impl tehas_ports::TicketWrites for CleanTicketWrites {
    fn apply(
        &mut self,
        key: &tehas_ports::TicketKey,
        step: &tehas_ports::Step,
    ) -> (
        tehas_ports::Applied<tehas_ports::StepPart>,
        Option<tehas_ports::Posted<tehas_ports::CommentId>>,
    ) {
        let (applied, posted) = self.inner.apply(key, step);
        (applied, posted.map(num_posted))
    }
    fn prepare(&mut self) -> Result<(), tehas_ports::Unprepared> {
        self.inner.prepare()
    }
    fn prepare_one(&mut self, mark: &tehas_ports::Mark) -> tehas_ports::Did {
        self.inner.prepare_one(mark)
    }
    fn ensure_mark(&mut self, spec: &tehas_ports::MarkSpec) -> tehas_ports::Did {
        self.inner.ensure_mark(spec)
    }
    fn mark(&mut self, key: &tehas_ports::TicketKey, mark: &tehas_ports::Mark) -> tehas_ports::Did {
        self.inner.mark(key, mark)
    }
    fn unmark(
        &mut self,
        key: &tehas_ports::TicketKey,
        mark: &tehas_ports::Mark,
    ) -> tehas_ports::Did {
        self.inner.unmark(key, mark)
    }
    fn close(
        &mut self,
        key: &tehas_ports::TicketKey,
        reason: &tehas_ports::CloseReason,
    ) -> tehas_ports::Did {
        self.inner.close(key, reason)
    }
    fn note(
        &mut self,
        key: &tehas_ports::TicketKey,
        body: &str,
        markers: &[tehas_ports::Marker],
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> {
        self.inner.note(key, body, markers).map(num_posted)
    }
    fn file(
        &mut self,
        new: &tehas_ports::NewTicket,
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::TicketKey>> {
        self.inner.file(new)
    }
    fn edit(
        &mut self,
        key: &tehas_ports::TicketKey,
        title: Option<&str>,
        text: Option<&str>,
        markers: &tehas_ports::MarkerEdit,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        self.inner.edit(key, title, text, markers, since)
    }
    fn set_kind(
        &mut self,
        key: &tehas_ports::TicketKey,
        kind: Option<&tehas_ports::Kind>,
    ) -> tehas_ports::Did {
        self.inner.set_kind(key, kind)
    }
    fn wait_on(
        &mut self,
        key: &tehas_ports::TicketKey,
        on: &tehas_ports::Item,
    ) -> tehas_ports::Did {
        self.inner.wait_on(key, on)
    }
    fn stop_waiting(
        &mut self,
        key: &tehas_ports::TicketKey,
        on: &tehas_ports::Item,
    ) -> tehas_ports::Did {
        self.inner.stop_waiting(key, on)
    }
    fn assign(
        &mut self,
        key: &tehas_ports::TicketKey,
        who: &tehas_ports::AccountId,
    ) -> tehas_ports::Did {
        self.inner.assign(key, who)
    }
    fn add_part(
        &mut self,
        parent: &tehas_ports::TicketKey,
        child: &tehas_ports::TicketKey,
    ) -> tehas_ports::Did {
        self.inner.add_part(parent, child)
    }
    fn new_target(
        &mut self,
        title: &str,
        due: Option<tehas_ports::At>,
    ) -> tehas_ports::Got<tehas_ports::TargetId> {
        self.inner.new_target(title, due)
    }
    fn edit_target(
        &mut self,
        id: &tehas_ports::TargetId,
        edit: &tehas_ports::TargetEdit,
    ) -> tehas_ports::Did {
        self.inner.edit_target(id, edit)
    }
    fn set_target(
        &mut self,
        key: &tehas_ports::TicketKey,
        target: Option<&tehas_ports::TargetId>,
    ) -> tehas_ports::Did {
        self.inner.set_target(key, target)
    }
}

/// The blueprint writes with the comment edits addressed and timed as a
/// host would: the dispatcher keeps a question's comment by the number its
/// post answered and edits it at the revision it summed from the text it
/// read. The fake names notes it posts itself and counts revisions apart
/// from the text, so a comment whose text still sums as it was read is
/// passed on at the revision the fake holds, and one whose text moved keeps
/// the `since` it was sent with, which the fake answers as changed. The
/// read handle is wrapped too, so a read names a comment as the post did.
struct CleanBlueprintWrites<B: ?Sized = dyn tehas_ports::BlueprintWrites + Send> {
    inner: Box<B>,
}

impl<B: tehas_ports::Blueprints + ?Sized> tehas_ports::Reports for CleanBlueprintWrites<B> {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl<B: tehas_ports::Blueprints + ?Sized> tehas_ports::Cites for CleanBlueprintWrites<B> {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl<B: tehas_ports::Blueprints + ?Sized> tehas_ports::Blueprints for CleanBlueprintWrites<B> {
    fn blueprint(
        &mut self,
        no: tehas_ports::BlueprintNo,
        depth: tehas_ports::Depth,
    ) -> tehas_ports::Got<tehas_ports::Blueprint> {
        self.inner.blueprint(no, depth)
    }
    fn several(
        &mut self,
        nos: &[tehas_ports::BlueprintNo],
        depth: tehas_ports::Depth,
    ) -> Vec<(
        tehas_ports::BlueprintNo,
        tehas_ports::Got<tehas_ports::Blueprint>,
    )> {
        self.inner.several(nos, depth)
    }
    fn comments(
        &mut self,
        no: tehas_ports::BlueprintNo,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Comment>> {
        let whole = self.inner.comments(no, bound)?;
        let items = whole.into_items().into_iter().map(num_comment).collect();
        Ok(tehas_ports::Whole::new(items))
    }
    fn comments_by_id(
        &mut self,
        ids: &[tehas_ports::CommentId],
    ) -> Vec<(
        tehas_ports::CommentId,
        tehas_ports::Got<tehas_ports::Comment>,
    )> {
        let ask: Vec<tehas_ports::CommentId> = ids.iter().map(denum_id).collect();
        let read = self.inner.comments_by_id(&ask);
        read.into_iter()
            .map(|(id, got)| {
                let shown = num_id(&id);
                (shown, got.map(num_comment))
            })
            .collect()
    }
    fn body_edits(
        &mut self,
        no: tehas_ports::BlueprintNo,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
        self.inner.body_edits(no, bound)
    }
    fn search(
        &mut self,
        words: &str,
        within: tehas_ports::Within,
        open: Option<bool>,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::BlueprintHit>> {
        self.inner.search(words, within, open, first)
    }
    fn attachments(
        &mut self,
        no: tehas_ports::BlueprintNo,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Attachment>> {
        self.inner.attachments(no)
    }
    fn attachments_in(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Attachment>> {
        self.inner.attachments_in(text)
    }
    fn fetch(
        &mut self,
        a: &tehas_ports::AttachmentId,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> tehas_ports::Did {
        self.inner.fetch(a, limit, into)
    }
    fn delta(
        &mut self,
        from: Option<&tehas_ports::Cursor>,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::BlueprintDelta> {
        self.inner.delta(from, bound)
    }
}

impl tehas_ports::BlueprintWrites for CleanBlueprintWrites {
    fn open(
        &mut self,
        new: &tehas_ports::NewBlueprint,
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::BlueprintNo>> {
        self.inner.open(new)
    }
    fn edit(
        &mut self,
        no: tehas_ports::BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
        markers: &tehas_ports::MarkerEdit,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        self.inner.edit(no, title, body, markers, since)
    }
    fn comment(
        &mut self,
        no: tehas_ports::BlueprintNo,
        body: &str,
        markers: &[tehas_ports::Marker],
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> {
        self.inner.comment(no, body, markers).map(num_posted)
    }
    fn edit_comment(
        &mut self,
        id: &tehas_ports::CommentId,
        body: &str,
        markers: &tehas_ports::MarkerEdit,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        let asked = denum_id(id);
        let since = match self
            .inner
            .comments_by_id(std::slice::from_ref(&asked))
            .pop()
        {
            Some((_, Ok(c))) if tehas_core::approval::body_sum(&c.body) == since.as_str() => {
                c.revision.clone()
            }
            _ => since.clone(),
        };
        self.inner.edit_comment(&asked, body, markers, &since)
    }
}

// --- The served seam: the ports' fake as the operator's site ---------------

/// The harness's default fake world: the fixture project, the clock of this
/// host, the accounts of the ids file, the factory's account as the bot.
/// A case seeds on top of it and hands it to `World::serve`.
pub fn default_world() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new()
        .named("acme/widget")
        .on_clock(tehas_ports::fake::Clock::new(tehas_ports::At::new(
            tehas_core::time::now(),
        )));
    for login in LOGINS {
        world.account(login, tehas_ports::Realm::CodeHost);
    }
    world
}

impl World {
    /// Serve `site` to every program this host runs from here on, with no
    /// faults. A second call takes the place of the first: the same fake
    /// world may be given again with other faults.
    pub fn serve(&self, site: tehas_ports::fake::World) -> Stand {
        self.serve_with(site, |f| f)
    }

    /// `serve`, the site wrapped in `Faulty` as `faults` arms it. What the
    /// case that serves by hand does: the sockets of `Served::temp` onto
    /// the child's command through the variable `Served::env` names, the
    /// adapter feature turned on and the stub's setting emptied, an empty
    /// adapter sentinel in the home's libexec, the feature check alone
    /// (not a program),
    /// and the stub gh taken from the bin so the denied recorder is the
    /// first gh on the PATH. The checkout is made a clone of the setting,
    /// whatever the site names, and the poll runs on one slot.
    pub fn serve_with(
        &self,
        site: tehas_ports::fake::World,
        faults: impl FnOnce(
            tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
        ) -> tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
    ) -> Stand {
        let faulty = std::sync::Arc::new(faults(tehas_ports::fake::Faulty::new(
            tehas_ports::fake::FakeSite::new(&site),
        )));
        // The marks read's ids are made clean, as every served path does:
        // the store keeps a label id as a node id, which knows no `:`.
        let clean = std::sync::Arc::new(CleanIds::new(
            std::sync::Arc::clone(&faulty) as std::sync::Arc<dyn tehas_ports::Site>
        ));
        let served = tehas_adapter_api::serve::Served::temp(clean).expect("the sockets bind");
        // No stub gh: the denied recorder is the first gh on the PATH.
        let _ = fs::remove_file(self.t.join("bin/gh"));
        assert!(!self.t.join("bin/gh").exists(), "no stub gh stands");
        self.home_file("libexec/tehas-adapter", "");
        let token = self.home.join("bin/tehasbot");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        write_exe(
            &token,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
        )
        .unwrap();
        let (sock, dir) = served.env();
        self.env(sock, &dir.to_string_lossy());
        self.env(tehas_core::features::TEST_VAR, "adapter");
        self.env(tehas_core::features::GH_STUB_VAR, "");
        // The checkout is a clone of the setting, whatever the site names.
        let repo = site.project().as_str().to_string();
        let origin = format!("https://example.test/{repo}.git");
        let config = self.checkout().join(".git/config");
        let text = fs::read_to_string(&config).unwrap();
        let upstream = self.upstream().display().to_string();
        assert!(text.contains(&upstream), "{text}");
        fs::write(&config, text.replace(&upstream, &origin)).unwrap();
        self.slots(
            1,
            &[
                &format!("TEHAS_REPO={repo}"),
                &format!("TEHAS_WORK_REPO={}", self.checkout().display()),
            ],
        );
        Stand {
            world: site,
            site: faulty,
            _served: served,
        }
    }

    /// No program asked for a denied tool: the denied recorder holds no
    /// line. The `Drop` of the world says it for every case that ends, so
    /// no test can forget to.
    pub fn denied_nothing(&self) {
        let denied = fs::read_to_string(self.t.join("denied")).unwrap_or_default();
        assert!(denied.is_empty(), "no stub stands in for:\n{denied}");
    }
}

/// A world served to this host's programs, and what it was asked. Keep it
/// alive while the case polls; it holds the served sockets.
pub struct Stand {
    /// The fake world the served site answers from.
    pub world: tehas_ports::fake::World,
    /// The served site and its armed faults.
    pub site: std::sync::Arc<tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>>,
    /// The served sockets keeper.
    _served: tehas_adapter_api::serve::Served,
}

impl Stand {
    /// What the world was written: the writes alone, oldest first.
    pub fn writes(&self) -> Vec<tehas_ports::Write> {
        self.world.wrote().into_iter().map(|w| w.what).collect()
    }

    /// The writes that name ticket, blueprint or change `n`.
    pub fn writes_on(&self, n: u64) -> Vec<tehas_ports::Write> {
        self.writes().into_iter().filter(|w| names(w, n)).collect()
    }

    /// The marks issue `n` carries now, read off the world.
    pub fn marks_of(&self, n: u64) -> Vec<tehas_ports::Mark> {
        let site = tehas_ports::fake::FakeSite::new(&self.world);
        let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
        let mut t = tehas_ports::Site::tickets(&site, &by, tehas_ports::Caller::new("harness"))
            .expect("the fake answers its own reads");
        t.ticket(&self.world.key(n), tehas_ports::Depth::All, None)
            .map(|tk| tk.digest.marks)
            .unwrap_or_default()
    }

    /// The texts of the notes the world took on issue `n`, oldest first.
    pub fn notes_on(&self, n: u64) -> Vec<String> {
        let key = self.world.key(n);
        self.world
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                tehas_ports::Write::TicketNote { ticket, body, .. } if ticket == key => {
                    Some(match body {
                        tehas_ports::Body::Text(t) => t,
                        tehas_ports::Body::Summed(_) => String::new(),
                    })
                }
                _ => None,
            })
            .collect()
    }

    /// How many calls of one port method the site took.
    pub fn calls(&self, op: tehas_ports::fake::Op) -> u32 {
        self.site.calls(op)
    }

    /// Every call the site took, in the order they came in.
    pub fn asked(&self) -> Vec<tehas_ports::fake::Call> {
        self.site.asked()
    }
}

/// Whether the write names ticket, blueprint or change `n`.
fn names(w: &tehas_ports::Write, n: u64) -> bool {
    use tehas_ports::Write as W;
    let key = std::num::NonZeroU64::new(n).map(tehas_ports::TicketKey::Number);
    let key = key.as_ref();
    match w {
        W::Mark { ticket, .. }
        | W::Unmark { ticket, .. }
        | W::Close { ticket, .. }
        | W::TicketNote { ticket, .. }
        | W::EditTicket { ticket, .. }
        | W::SetKind { ticket, .. }
        | W::WaitOn { ticket, .. }
        | W::StopWaiting { ticket, .. }
        | W::Assign { ticket, .. }
        | W::SetTarget { ticket, .. } => Some(ticket) == key,
        W::AddPart { parent, child } => Some(parent) == key || Some(child) == key,
        W::EditBlueprint { no, .. } | W::Comment { on: no, .. } => no.get() == n,
        W::EditChange { no, .. }
        | W::MarkChange { no, .. }
        | W::UnmarkChange { no, .. }
        | W::CommentChange { no, .. }
        | W::CloseChange { no }
        | W::Merge { no, .. } => no.get() == n,
        _ => false,
    }
}

// The laws of the seam itself: what a served stand answers, records and
// reads back. They ride every target, as the shared harness does.

/// The served path answers: a poll reads its ready issue from the seeded
/// world and the clear of the mark comes back as the world's own write.
#[test]
fn a_poll_of_the_served_world_marks_the_ticket() {
    let w = World::new("stand-serve");
    let world = default_world().with_account(
        "alice",
        tehas_ports::AccountKind::Person,
        tehas_ports::Standing::Write,
    );
    let ready = ready_mark(&world);
    let asked = credited_mark(
        &world,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = world.ticket(7, |t| {
        t.title("Go")
            .text("Body.")
            .mark(ready.clone())
            .seeded(asked.clone())
    });
    let s = w.serve(world);
    pin_ready(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    let key = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    assert!(
        s.writes_on(7).contains(&tehas_ports::Write::Unmark {
            ticket: key,
            mark: ready,
        }),
        "the clear of the mark is not on the world: {:?}",
        s.writes()
    );
    w.denied_nothing();
}

/// The denied recorder stays silent on a served call: the poll reached the
/// site, and no program asked for a denied tool.
#[test]
fn a_served_poll_leaves_the_denied_recorder_empty() {
    let w = World::new("stand-silent");
    let s = w.serve(default_world().ticket(7, |t| t.title("Seven").text("Words.")));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        s.asked().iter().any(|c| c.sent),
        "the poll never called the site: {:?}",
        s.asked()
    );
    assert_eq!(denied(&w), "");
    w.denied_nothing();
}

/// What the law above holds against: a program that runs the denied one
/// leaves its line, and then `denied_nothing` fails the test.
#[test]
fn denied_nothing_fails_when_a_program_runs_the_denied_one() {
    let w = World::new("stand-denied");
    // The stand takes the stub gh away, so the denied recorder answers for it.
    let _s = w.serve(default_world());
    let r = w.sh("gh --version");
    assert_eq!(r.rc, 97, "{}", r.out);
    assert!(
        denied(&w).starts_with("gh "),
        "the recorder held nothing: {:?}",
        denied(&w)
    );
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.denied_nothing()));
    assert!(
        failed.is_err(),
        "denied_nothing passed with a line in the record"
    );
    // The record belongs to this law, not to the world that ends it.
    fs::write(w.t().join("denied"), "").unwrap();
}

/// The asked log holds one call in order, across the handles of two
/// connections of one served site.
#[test]
fn the_asked_log_holds_one_call_in_order() {
    let w = World::new("stand-asked");
    let s = w.serve(default_world().ticket(7, |t| t.title("Seven").text("Words.")));
    let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
    let mut one =
        tehas_ports::Site::ticket_writes(&s.site, &by, tehas_ports::Caller::new("case-one"))
            .expect("the fake answers");
    let mut two =
        tehas_ports::Site::ticket_writes(&s.site, &by, tehas_ports::Caller::new("case-two"))
            .expect("the fake answers");
    let key = s.world.key(7);
    one.what_is(std::num::NonZeroU64::new(7).unwrap()).unwrap();
    two.close(&key, &tehas_ports::CloseReason::NotPlanned)
        .unwrap();
    two.note(&key, "A word.", &[]).unwrap();
    let ops: Vec<tehas_ports::fake::Op> = s.asked().iter().map(|c| c.op).collect();
    assert_eq!(
        ops,
        [
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::WhatIs),
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Close),
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Note),
        ],
        "{:?}",
        s.asked()
    );
    assert_eq!(
        s.asked().iter().filter(|c| c.write.is_some()).count(),
        2,
        "{:?}",
        s.asked()
    );
}

/// A held call arrives at its gate and the test opens it: the call waits
/// until let go, then answers.
#[test]
fn a_held_call_arrives_and_the_gate_opens_it() {
    let w = World::new("stand-held");
    let gate = tehas_ports::fake::Gate::new();
    let op = tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::WhatIs);
    let s = w.serve_with(
        default_world().ticket(7, |t| t.title("Seven").text("Words.")),
        |f| f.on(op, tehas_ports::fake::Fault::Held(gate)),
    );
    let site = std::sync::Arc::clone(&s.site);
    let held = std::thread::spawn(move || {
        let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
        let mut t = tehas_ports::Site::tickets(&site, &by, tehas_ports::Caller::new("held"))
            .expect("the fake answers");
        t.what_is(std::num::NonZeroU64::new(7).unwrap())
            .expect("the held call answers when let go");
    });
    gate.arrived();
    assert!(
        !held.is_finished(),
        "the held call answered before its gate"
    );
    gate.open();
    held.join().expect("the held call ended");
    assert_eq!(s.calls(op), 1);
    assert_eq!(s.asked().len(), 1);
}

/// The writes read back holds the writes: what the site took is what the
/// stand shows, whole, and what it names is what it names.
#[test]
fn the_writes_read_back_hold_the_writes() {
    let w = World::new("stand-writes");
    let s = w.serve(default_world().ticket(7, |t| t.title("Seven").text("Words.")));
    let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
    let mut t = tehas_ports::Site::ticket_writes(&s.site, &by, tehas_ports::Caller::new("reads"))
        .expect("the fake answers");
    let key = s.world.key(7);
    t.close(&key, &tehas_ports::CloseReason::NotPlanned)
        .unwrap();
    t.note(&key, "The note the law reads.", &[]).unwrap();
    let writes = s.writes();
    assert_eq!(writes.len(), 2, "{writes:?}");
    assert_eq!(s.writes_on(7), writes, "{writes:?}");
    assert!(s.writes_on(8).is_empty(), "{writes:?}");
    assert_eq!(
        s.notes_on(7),
        ["The note the law reads.".to_string()],
        "{writes:?}"
    );
}

/// The reads read back holds the marks, the notes and the counts: the
/// state read off the world, and one count per port method.
#[test]
fn the_reads_read_back_hold_the_marks_notes_and_calls() {
    let w = World::new("stand-reads");
    let world = default_world().ticket(7, |t| {
        t.title("Seven")
            .text("Words.")
            .mark(tehas_ports::Mark::State(tehas_ports::State::NeedsPerson))
    });
    let s = w.serve(world);
    assert_eq!(
        s.marks_of(7),
        [tehas_ports::Mark::State(tehas_ports::State::NeedsPerson)],
        "{:?}",
        s.writes()
    );
    let by = tehas_ports::Actor::Ours(tehas_ports::Scope::Full);
    let mut t = tehas_ports::Site::ticket_writes(&s.site, &by, tehas_ports::Caller::new("marks"))
        .expect("the fake answers");
    let key = s.world.key(7);
    t.unmark(
        &key,
        &tehas_ports::Mark::State(tehas_ports::State::NeedsPerson),
    )
    .unwrap();
    assert!(s.marks_of(7).is_empty(), "{:?}", s.writes());
    let op = tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Unmark);
    assert_eq!(s.calls(op), 1);
    let asked = s.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        asked[0].write,
        Some(tehas_ports::Write::Unmark {
            ticket: key,
            mark: tehas_ports::Mark::State(tehas_ports::State::NeedsPerson),
        })
    );
}
