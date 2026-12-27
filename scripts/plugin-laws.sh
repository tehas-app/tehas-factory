#!/usr/bin/env bash
# The plugin laws of the adapter host on a packaged GitHub plugin: the laws
# of host::plugin_laws_tests that start the host on the package's component
# and answer its requests from the plugin's recordings. A plugin candidate or
# final is tagged only on a green run on the package it will release.
#
# The package's sum is checked before anything is unpacked from it, and the
# component is held to its own line of the package's index. The run requires
# the laws: a missing component or recordings fails it, and so does any law
# that says it skipped, or one of the laws named below that did not pass. A
# law that needs the component has to stand in that list: a law of
# console/xtask/src/tag/tests.rs reads the tree and is red for one that does
# not. Each scores the laws of the ports in lines of one form; a group with
# no such line, or a line of another form, fails the run. So does a lost
# line: each law of the ports, as the module's own list prints them
# (law|group|name|pass or not run, then laws|N), needs a score line with that
# verdict, and each group needs as many as its last line counts
# (lines|group|N). A score line of one name twice in a group fails the run
# too. The module's pure
# laws run too and are not named: they pass on any component and run in
# every whole run. The laws of the pinned world (the_published_*,
# the_staged_*) are left out: they need the vetted entry of the pin, and
# scripts/pinworld-laws.sh runs them.
#
# The script sets TEHAS_PLUGIN_ADAPTER_WASM and TEHAS_PLUGIN_ADAPTER_RECORDED
# only. A tree whose laws still read the old TEHAS_PLUGIN_GITHUB_* names,
# before the codemod that renames them, finds no component here: the
# required setting stops the run red, by the missing variable's name.
#
# Usage: scripts/plugin-laws.sh <package.tgz> <package sha256> <plugin tests dir>
#   The tests dir is the plugin source's tests/, holding recorded/ and
#   replay/exchanges.json; the package does not carry them.
# Exit: 0 every law ran green, 1 a refused argument, a sum that does not
# hold, a skipped or absent law, or a score that does not read; otherwise
# nextest's own status.
set -u
usage="usage: scripts/plugin-laws.sh <package.tgz> <package sha256> <plugin tests dir>"
tgz=${1:?$usage}
sum=${2:?$usage}
tests=${3:?$usage}
# Absolute before the cd, since a relative path names nothing after it, and
# nextest runs each test binary in its package's directory, not here.
tgz=$(realpath -e -- "$tgz") || { echo "no package: $1" >&2; exit 1; }
tests=$(realpath -e -- "$tests") || { echo "no tests dir: $3" >&2; exit 1; }
cd "$(dirname "$0")/.." || exit 1
[[ $sum =~ ^[0-9a-f]{64}$ ]] || { echo "not a sha256: $sum" >&2; exit 1; }
echo "$sum  $tgz" | sha256sum -c - || { echo "the package is not the one named" >&2; exit 1; }
[ -f "$tests/replay/exchanges.json" ] && [ -d "$tests/recorded" ] ||
  { echo "$tests holds no replay/exchanges.json and recorded/" >&2; exit 1; }
dir=$(mktemp -d)
laws=$(mktemp)
trap 'rm -rf "$dir" "$laws"' EXIT
index=tehas-package.sha256
component=dist/wasm/adapter.wasm
tar -xzf "$tgz" -C "$dir" --no-same-owner \
  "$index" "$component" dist/routes.json dist/operations.json || exit 1
line=$(grep -E "^[0-9a-f]{64}  dist/wasm/adapter\.wasm\$" "$dir/$index")
[ -n "$line" ] && [ "$(wc -l <<<"$line")" = 1 ] ||
  { echo "$index names $component not once" >&2; exit 1; }
(cd "$dir" && sha256sum -c - <<<"$line") || { echo "the component is not the one its index names" >&2; exit 1; }
wasm_sum=${line%% *}
echo "the component run: $wasm_sum"
module=host::plugin_laws_tests
replay=$module::the_replay_answers_every_recorded_exchange
answers=$module::every_recorded_answer_passes_the_check_of_the_host
filter="test(/^$module::/) - test(/the_published_|the_staged_/)"
env -u TEHAS_PINWORLD_DIR \
  TEHAS_PLUGIN_ADAPTER_WASM="$dir/$component" \
  TEHAS_PLUGIN_ADAPTER_RECORDED="$tests" \
  TEHAS_PLUGIN_ADAPTER_REQUIRED=1 \
  cargo nextest run --locked --manifest-path console/Cargo.toml -p tehas-adapter \
  --no-tests fail --run-ignored all --success-output immediate -E "$filter" >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "a plugin law fell on the component $wasm_sum, or the tree does not build: see above" >&2
  [ -d "$tests/recorded/edits/several" ] ||
    echo "the pinned plugin is older than its recording tests/recorded/edits/several, and the law several_edits_are_each_ones needs it: pin a release that holds it" >&2
  exit "$rc"
fi
if grep -qE 'skipped:|SKIPPED' "$laws"; then
  echo "a plugin law skipped: a run meant to test may not pass on nothing" >&2
  exit 1
fi
# The laws that start the host on the component, and the two that read its
# recordings, each by name.
bad=0 ran=0
form='(pass\|\||not run\|[^|]+\|)asked [0-9]+(;|$)'
for law in \
  "$module::tickets_laws" \
  "$module::writes_laws" \
  "$module::code_host_laws" \
  "$module::lists_laws" \
  "$module::board_laws" \
  "$module::labels_laws" \
  "$module::parts_laws" \
  "$module::runs_laws" \
  "$module::items_laws" \
  "$module::untold_laws" \
  "$module::history_laws" \
  "$module::blueprints_laws" \
  "$module::cites_laws" \
  "$module::named_laws" \
  "$module::marks_laws" \
  "$module::delta_laws" \
  "$module::search_laws" \
  "$module::markers_laws" \
  "$module::scopes_laws" \
  "$module::anonymous_laws" \
  "$module::pin_laws" \
  "$module::identity_laws" \
  "$module::health_laws" \
  "$module::sinks_laws" \
  "$module::ledger_laws" \
  "$module::every_recorded_answer_passes_the_check_of_the_host" \
  "$module::the_replay_answers_every_recorded_exchange"; do
  if ! grep -qE "PASS.*[[:space:]]${law}[[:space:]]*$" "$laws"; then
    echo "the plugin law did not run: $law" >&2
    echo "  put it back; if it was renamed or taken out on purpose, change its name in this list" >&2
    bad=1
    continue
  fi
  ran=$((ran + 1))
  [ "$law" != "$replay" ] && [ "$law" != "$answers" ] || continue
  group=${law#"$module"::}
  group=${group%_laws}
  got=$(grep -cE "^ *score\|$group\|[^|]+\|$form" "$laws")
  if [ "$got" = 0 ]; then
    echo "the plugin law gave no score line that reads: $law" >&2
    echo "  a line is score|group|law|pass||asked N or score|group|law|not run|why|asked N" >&2
    bad=1
  elif ! grep -qE "^ *lines\|$group\|$got\$" "$laws"; then
    echo "$law: $got score lines, and its own count (lines|$group|N) is another or is missing: a line was lost" >&2
    bad=1
  fi
done
# The list of the laws, and a score line of each. A law asked more than once
# has a word after its name.
listed=$(sed -nE 's/^ *law\|([a-z_]+\|[a-z0-9_]+\|(pass|not run))$/\1/p' "$laws")
if [ -z "$listed" ] || ! grep -qE "^ *laws\|$(wc -l <<<"$listed")\$" "$laws"; then
  echo "the list of the laws (law|group|name|verdict) is not as long as its count (laws|N), or is missing: every_law_of_the_ports_has_a_line prints both" >&2
  bad=1
fi
while IFS='|' read -r group name verdict; do
  [ -z "$name" ] || grep -E "^ *score\|$group\|$name( [^|]*)?\|$form" "$laws" | grep -qF "|$verdict|" || {
    echo "a law of the ports with no score line that says $verdict: $group::$name" >&2
    bad=1
  }
done <<<"$listed"
twice=$(grep -oE '^ *score\|[^|]+\|[^|]+\|' "$laws" | sed 's/^ *//' | grep -v '^score|map|' | sort | uniq -d)
if [ -n "$twice" ]; then
  printf 'a law with more than one score line in its group: ask it once, or give each a word after its name\n%s\n' "$twice" >&2
  bad=1
fi
# A line of another form counts nowhere, so none may stand.
other=$(grep -E '^ *score' "$laws" | grep -vE "^ *score\|(map\||[a-z_/-]+\|[^|]+\|$form)")
if [ -n "$other" ]; then
  printf 'a score line of another form: give it the form that this script reads\n%s\n' "$other" >&2
  bad=1
fi
# A test passes over a law that its table lists as not run, so the last line
# counts the laws by their own score.
green=$(grep -cE "^ *score\|[^|]+\|[^|]+\|pass\|" "$laws")
left=$(grep -cE "^ *score\|[^|]+\|[^|]+\|not run\|" "$laws")
if [ "$green" = 0 ]; then
  echo "0 laws passed on the component by the score: a run that shows none tests nothing" >&2
  bad=1
fi
[ "$bad" = 0 ] || exit 1
echo "$ran plugin tests are green on the component $wasm_sum: $green of their laws and samples passed on it, $left are not run, each with its reason above"
