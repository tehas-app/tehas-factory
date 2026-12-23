#!/usr/bin/env bash
# Tests for .github/workflows/verify.yml: it runs on pull requests into and pushes to
# main, a release/ branch or the v2 branch, and on nothing else (a batch's pull request
# is the batch gate), it bounds what the runner keeps on disk, and it tiers the
# gate: an ordinary pull request gets the changed run on the tehas runners,
# the release batches' branches and a push the full one on the fast runners.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

workflow=$T_ROOT/.github/workflows/verify.yml
# The on: block, from its line to the next top-level key.
triggers=$(awk '/^on:$/ {s = 1; next} s && /^[^ ]/ {exit} s {print}' "$workflow")

t_case "pull requests run the gate only when they are into main, a release/ branch, the v2 branch, a minor's branch or v22_riphub"
t_eq "$(grep -A1 '^  pull_request:' <<<"$triggers")" "  pull_request:
    branches: [main, 'release/**', refactor/coding-standard-v2, 'v[0-9]+.[0-9]+', v22_riphub]"

t_case "pushes run the gate only on main, the release/ branches, the v2 branch, a minor's branch and v22_riphub"
t_eq "$(grep -A1 '^  push:' <<<"$triggers")" "  push:
    branches: [main, 'release/**', refactor/coding-standard-v2, 'v[0-9]+.[0-9]+', v22_riphub]"

t_case "a train is not a release/ branch, so it runs no gate"
t_lacks "$triggers" 'train'

t_case "nothing else starts it"
t_eq "$(grep -c '^  [a-z_]*:' <<<"$triggers")" 2

t_case "the header says when it runs"
t_contains "$(sed -n '1,6p' "$workflow")" 'every pull request into main, a release/ branch,'

t_case "the kept build is pruned past 40 GiB, and only this user's old temp dirs go"
kept=$(sed -n '/- name: the cargo build kept between runs$/,/- name: the type checker/p' "$workflow")
t_contains "$kept" "if [ \"\${size:-0}\" -gt 40 ]; then"
t_contains "$kept" "find /tmp -maxdepth 1 -name 'tmp.*' -user \"\$(id -un)\" -mmin +180 -exec rm -rf {} +"

# The gate's own choice, read as this file reads the workflow: the body of the
# scripts/verify.sh step runs against a stub that prints ran and its arguments,
# and the route comes from the runs-on line, whose startsWith prefixes are read
# as data. An empty answer from the stub means the body called nothing.
step_block=$(sed -n '/^      - name: scripts\/verify.sh$/,/^  names:/p' "$workflow")
run_body=$(awk '/^        run: \|$/ { s = 1; next } s && !/^          / { exit } s { sub(/^          /, ""); print }' <<<"$step_block")
verify_job=$(awk '/^  verify:$/ { s = 1 } s && /^  names:$/ { exit } s' "$workflow")
runs_line=$(grep '^    runs-on: ' <<<"$verify_job")
gate=$T/gate
mkdir -p "$gate/scripts"
cat >"$gate/scripts/verify.sh" <<'STUB'
#!/usr/bin/env bash
if [ -n "${TEHAS_VERIFY_STOP:-}" ]; then printf 'stop=%s\n' "$TEHAS_VERIFY_STOP" >&2; fi
printf '%s\n' ran "$@"
STUB
chmod 755 "$gate/scripts/verify.sh"

gate_call() { # EVENT HEAD_REF: what the step's body calls the gate with
  (cd "$gate" && EVENT="$1" HEAD_REF="$2" bash -c "$run_body")
}

gate_runners() { # HEAD_REF: the runner group the runs-on line routes to
  local ref=$1 prefix
  while IFS= read -r prefix; do
    case "$ref" in "$prefix"*) echo speedlane; return ;; esac
  done < <(grep -o "startsWith(github\.head_ref, '[^']*')" <<<"$runs_line" |
    sed "s/.*'\([^']*\)'.*/\1/")
  echo tehas
}

t_case "the check keeps the name verify, and the step keeps its name"
t_eq "$(grep -m1 '^name: ' "$workflow")" "name: verify"
t_contains "$step_block" "- name: scripts/verify.sh"

t_case "the step reads the event, the head branch and the base from the environment"
t_contains "$step_block" "EVENT: \${{ github.event_name }}"
t_contains "$step_block" "HEAD_REF: \${{ github.head_ref }}"
t_contains "$step_block" "TEHAS_VERIFY_BASE: origin/\${{ github.base_ref }}"

t_case "the route is the head branch, never the pull request title"
t_eq "$runs_line" "    runs-on: \${{ (startsWith(github.head_ref, 'choo-choore-') || startsWith(github.head_ref, 'epic-express-')) && fromJSON('[\"self-hosted\", \"speedlane\"]') || fromJSON('[\"self-hosted\", \"forge\"]') }}"
t_lacks "$verify_job" 'pull_request.title'

t_case "an ordinary pull request gets the changed run on the tehas runners"
t_eq "$(gate_call pull_request fix/anything)" "$(printf 'ran\n--changed')"
t_eq "$(gate_runners fix/anything)" "tehas"

t_case "a choo-choore- batch branch gets the full run on the speedlane runners"
t_eq "$(gate_call pull_request choo-choore-4836-4844)" "ran"
t_eq "$(gate_runners choo-choore-4836-4844)" "speedlane"

t_case "an epic-express- batch branch gets the full run on the speedlane runners"
t_eq "$(gate_call pull_request epic-express-4839-4834)" "ran"
t_eq "$(gate_runners epic-express-4839-4834)" "speedlane"

t_case "a train pull request gets the changed run that goes on past a red, on the tehas runners"
t_eq "$(gate_call pull_request train/alpha-13)" "$(printf 'ran\n--changed')"
t_contains "$step_block" "TEHAS_VERIFY_STOP=0 scripts/verify.sh --changed"
t_eq "$(gate_runners train/alpha-13)" "tehas"

t_case "a push gets the full run on the tehas runners"
t_eq "$(gate_call push '')" "ran"
t_eq "$(gate_runners '')" "tehas"

# A push first asks the seen job whether its tree passed the whole gate as a
# batch's pull request; the seen step's body runs against a stub of the script.
seen_job=$(awk '/^  seen:$/ { s = 1; next } s && /^  [a-z]/ { exit } s' "$workflow")
seen_body=$(awk '/^        run: \|$/ { s = 1; next } s && !/^          / { exit } s { sub(/^          /, ""); print }' <<<"$seen_job")
seen_out() { # what the stub prints, then its status: what the step hands the verify job
  printf '#!/usr/bin/env bash\n%s\nexit %s\n' "$1" "$2" >"$gate/scripts/seen-tree.sh"
  chmod 755 "$gate/scripts/seen-tree.sh"
  : >"$T/out"
  (cd "$gate" && RUNNER_TEMP=$T GITHUB_OUTPUT=$T/out bash -eo pipefail -c "$seen_body") >/dev/null 2>&1
  cat "$T/out"
}

t_case "only a push asks, with read access to the runs and the pull requests and nothing more"
t_contains "$seen_job" "if: github.event_name == 'push'"
t_contains "$seen_job" "continue-on-error: true"
t_eq "$(sed -n '/^    permissions:$/,/^    outputs:$/p' <<<"$seen_job")" "    permissions:
      contents: read
      actions: read
      pull-requests: read
    outputs:"
t_contains "$verify_job" "needs: seen"
t_contains "$verify_job" "if: \${{ !cancelled() && needs.seen.outputs.passed != 'true' && (github.event_name == 'push' || github.event.pull_request.head.repo.full_name == github.repository) }}"

t_case "only a printed yes skips the gate: a no, no answer or a failed script runs it"
t_eq "$(seen_out 'echo passed=true; echo why' 0)" "passed=true"
t_eq "$(seen_out 'echo passed=false; echo why' 0)" "passed=false"
t_eq "$(seen_out 'echo nothing' 0)" "passed=false"
t_eq "$(seen_out 'echo passed=true' 1)" "passed=false"
t_eq "$(seen_out '' 2)" "passed=false"

t_done
