#!/usr/bin/env bash
# Whether a commit pushed to a gated branch is the squash of a release batch
# whose own pull request passed the whole gate on the same tree, so that the
# push need not run the gate a second time (tehas-app/tehas-factory#5147).
#
#   scripts/seen-tree.sh <owner/repo> <commit> <branch>
#
# It reads GitHub's API at GITHUB_API_URL, as Actions sets it, with GH_TOKEN
# (TEHAS_ADAPTER_API names another root, for the tests). The commit counts as
# seen when all of these hold:
#
#   - it is the merge commit of a merged pull request into <branch> whose head
#     branch is a release batch's (choo-choore- or epic-express-) in this
#     repository, which verify.yml runs with the whole gate;
#   - it has one parent, and that parent is an ancestor of the batch's head, so
#     the pull request's run tested the head's own tree and no other merge;
#   - its tree is the tree of the batch's head;
#   - a pull_request run of .github/workflows/verify.yml on that head, made
#     from a batch branch, ended in success, with its verify job a success on
#     the speedlane runners (where verify.yml runs the whole gate).
#
# Known limits, both needing write access and a deliberate act: a run is found
# by its head, so a batch that passed against another base and was retargeted
# to this branch without a new run counts; and a pass on the speedlane runners
# stands for the tehas runners, where a test that flakes on one pool alone was
# caught by the second run before.
#
# An equal tree is the same verify.yml and the same scripts/verify.sh, so the
# run that passed is the gate this commit would run. Anything missing, or any
# answer the API does not give, is not seen, and the gate runs.
#
# Prints passed=true or passed=false, then one line that says why.
# Exit: 0 either way; 64 for a wrong call.
set -uo pipefail

[ "$#" = 3 ] || {
  echo "usage: scripts/seen-tree.sh <owner/repo> <commit> <branch>" >&2
  exit 64
}
repo=$1 sha=$2 branch=$3
api=${TEHAS_ADAPTER_API:-${GITHUB_API_URL:-}}
[ -n "$api" ] || {
  echo "passed=false"
  echo "the gate runs: no API root (GITHUB_API_URL) to ask"
  exit 0
}
api=$api/repos/$repo
get() {
  # The token rides the header stream, never the arguments: the read-only
  # job token must not stand in a process table line (AGENTS.md rule 10).
  printf 'Authorization: Bearer %s\n' "${GH_TOKEN:-}" |
    curl -fsS --retry 3 --max-time 30 -H @- \
      -H "Accept: application/vnd.github+json" "$api/$1"
}
not() {
  echo "passed=false"
  echo "the gate runs: $*"
  exit 0
}

pulls=$(get "commits/$sha/pulls") || not "the pull requests of $sha could not be read"
read -r number head < <(jq -r --arg sha "$sha" --arg branch "$branch" --arg repo "$repo" '
  [.[] | select(.merged_at != null and .merge_commit_sha == $sha and .base.ref == $branch
    and .head.repo.full_name == $repo
    and (.head.ref | startswith("choo-choore-") or startswith("epic-express-")))]
  | if length == 1 then "\(.[0].number) \(.[0].head.sha)" else empty end' <<<"$pulls") ||
  not "$sha is not the squash of one release batch into $branch"
[ -n "${head:-}" ] || not "$sha is not the squash of one release batch into $branch"

commit=$(get "commits/$sha") || not "$sha could not be read"
read -r tree parents parent < <(jq -r '"\(.commit.tree.sha) \(.parents | length) \(.parents[0].sha)"' <<<"$commit") ||
  not "$sha could not be read"
[ "$parents" = 1 ] || not "$sha has $parents parents"
head_tree=$(get "git/commits/$head" | jq -er .tree.sha) || not "the head $head of #$number could not be read"
[ "$tree" = "$head_tree" ] || not "the tree of $sha is not the tree of the head $head of #$number"
behind=$(get "compare/$parent...$head" | jq -er .behind_by) || not "$parent and $head could not be compared"
[ "$behind" = 0 ] || not "the head $head of #$number lacks $behind commits of $branch"

runs=$(get "actions/workflows/verify.yml/runs?head_sha=$head&event=pull_request&per_page=20") ||
  not "the verify runs of $head could not be read"
# The branch is the one the run had, not the pull request's now (a branch
# renamed after its run keeps the changed run it had), and its verify job ran
# on the speedlane runners, which verify.yml picks for the whole gate alone.
for run in $(jq -r --arg repo "$repo" '.workflow_runs[]
  | select(.path == ".github/workflows/verify.yml" and .conclusion == "success"
    and .head_repository.full_name == $repo
    and (.head_branch | startswith("choo-choore-") or startswith("epic-express-"))) | .id' <<<"$runs"); do
  ok=$(get "actions/runs/$run/jobs" | jq -r '[.jobs[] | select(.name == "verify")]
    | if length == 1 and .[0].conclusion == "success" and (.[0].labels | index("speedlane"))
      then "yes" else "no" end') || continue
  if [ "$ok" = yes ]; then
    echo "passed=true"
    echo "the tree $tree passed the whole gate in run $run, on the head $head of #$number"
    exit 0
  fi
done
not "no verify run of the head $head of #$number passed"
