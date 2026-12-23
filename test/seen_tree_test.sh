#!/usr/bin/env bash
# Tests for scripts/seen-tree.sh: a push skips the gate only when it is the
# squash of a release batch whose pull request passed the whole gate on the
# same tree. GitHub's API is a curl stub that answers from files under $T/api.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

t_stub curl "$(cat <<'EOF'
cat >/dev/null; url=${!#}; p=${url#*/repos/o/r/}; f="$T/api/$(printf %s "$p" | tr "/?&=." "_____")"; [ -e "$f" ] || exit 22; cat "$f"
EOF
)"
answer() { mkdir -p "$T/api" && printf '%s\n' "$2" >"$T/api/$1"; }
runs=actions_workflows_verify_yml_runs_head_sha_HD_event_pull_request_per_page_20
world() { # a batch squashed on the tip, its head's run green
  rm -rf "$T/api"
  answer commits_SQ_pulls '[{"number": 7, "merged_at": "2026-12-16T05:00:00Z", "merge_commit_sha": "SQ",
    "base": {"ref": "v22_riphub"}, "head": {"ref": "epic-express-7", "sha": "HD", "repo": {"full_name": "o/r"}}}]'
  answer commits_SQ '{"commit": {"tree": {"sha": "TR"}}, "parents": [{"sha": "PA"}]}'
  answer git_commits_HD '{"tree": {"sha": "TR"}}'
  answer compare_PA___HD '{"behind_by": 0}'
  answer "$runs" '{"workflow_runs": [{"id": 9, "path": ".github/workflows/verify.yml", "conclusion": "success",
    "head_branch": "epic-express-7", "head_repository": {"full_name": "o/r"}}]}'
  answer actions_runs_9_jobs '{"jobs": [{"name": "names", "conclusion": "success", "labels": ["ubuntu-24.04"]},
    {"name": "verify", "conclusion": "success", "labels": ["self-hosted", "speedlane"]}]}'
}
seen="TEHAS_ADAPTER_API=https://api.test '$T_ROOT/scripts/seen-tree.sh' o/r SQ v22_riphub"

t_case "a batch's squash on the same tree as its green head is seen"
world
t_run "$seen"
t_eq "$t_rc" 0
t_eq "$t_out" "passed=true
the tree TR passed the whole gate in run 9, on the head HD of #7"

t_case "an ordinary pull request ran the changed gate, so its squash is not seen"
world && answer commits_SQ_pulls "$(sed 's/epic-express-7/fix-a-thing/' "$T/api/commits_SQ_pulls")"
t_run "$seen"
t_contains "$t_out" "passed=false"
t_contains "$t_out" "SQ is not the squash of one release batch into v22_riphub"

t_case "a squash into another branch is not seen"
world
t_run "TEHAS_ADAPTER_API=https://api.test '$T_ROOT/scripts/seen-tree.sh' o/r SQ main"
t_contains "$t_out" "passed=false"

t_case "a tree other than the head's is not seen"
world && answer git_commits_HD '{"tree": {"sha": "OTHER"}}'
t_run "$seen"
t_contains "$t_out" "passed=false"
t_contains "$t_out" "the tree of SQ is not the tree of the head HD of #7"

t_case "a head that lacks commits of the branch was tested on another merge"
world && answer compare_PA___HD '{"behind_by": 2}'
t_run "$seen"
t_contains "$t_out" "the head HD of #7 lacks 2 commits of v22_riphub"

t_case "a merge commit with two parents is not seen"
world && answer commits_SQ '{"commit": {"tree": {"sha": "TR"}}, "parents": [{"sha": "PA"}, {"sha": "PB"}]}'
t_run "$seen"
t_contains "$t_out" "SQ has 2 parents"

t_case "a red run, a run from a fork and a skipped verify job vouch for nothing"
world && answer "$runs" '{"workflow_runs": [{"id": 9, "path": ".github/workflows/verify.yml", "conclusion": "failure",
  "head_branch": "epic-express-7", "head_repository": {"full_name": "o/r"}}, {"id": 8, "path": ".github/workflows/verify.yml", "conclusion": "success",
  "head_branch": "epic-express-7", "head_repository": {"full_name": "fork/r"}}, {"id": 6, "path": ".github/workflows/verify.yml", "conclusion": "success",
  "head_branch": "epic-express-7", "head_repository": {"full_name": "o/r"}}]}'
answer actions_runs_6_jobs '{"jobs": [{"name": "verify", "conclusion": "skipped", "labels": ["self-hosted", "speedlane"]}]}'
t_run "$seen"
t_contains "$t_out" "passed=false"
t_contains "$t_out" "no verify run of the head HD of #7 passed"

t_case "a run from before the branch was renamed to a batch's ran the changed gate, so it vouches for nothing"
world && answer "$runs" "$(sed 's/"head_branch": "epic-express-7"/"head_branch": "fix-a-thing"/' "$T/api/$runs")"
t_run "$seen"
t_contains "$t_out" "no verify run of the head HD of #7 passed"

t_case "a verify job that ran on the tehas runners ran the changed gate"
world && answer actions_runs_9_jobs '{"jobs": [{"name": "verify", "conclusion": "success", "labels": ["self-hosted", "tehas"]}]}'
t_run "$seen"
t_contains "$t_out" "no verify run of the head HD of #7 passed"

t_case "without an API root nothing is asked"
world
t_run "'$T_ROOT/scripts/seen-tree.sh' o/r SQ v22_riphub"
t_eq "$t_out" "passed=false
the gate runs: no API root (GITHUB_API_URL) to ask"

t_case "an answer the API does not give runs the gate"
world && rm "$T/api/compare_PA___HD"
t_run "$seen"
t_contains "$t_out" "passed=false"
t_contains "$t_out" "PA and HD could not be compared"

t_case "a wrong call is refused"
t_run "'$T_ROOT/scripts/seen-tree.sh' o/r SQ"
t_eq "$t_rc" 64

t_case "no argument of curl carries the token"
world
t_run "GH_TOKEN=tok-sentinel-4f3d $seen"
t_eq "$t_rc" 0
calls=$(t_calls curl)
t_lacks "$calls" "tok-sentinel-4f3d"
t_lacks "$calls" "Bearer"

t_done
