#!/usr/bin/env bash
# The plugin laws of the adapter host on a packaged GitHub plugin: the laws
# of host::plugin_laws_tests that start the host on the package's component
# and answer its requests from the plugin's recordings. A plugin candidate or
# final is tagged only on a green run on the package it will release.
#
# The package's sum is checked before anything is unpacked from it, and the
# component is held to its own line of the package's index. The run requires
# the laws: a missing component or recordings fails it, and so does any law
# that says it skipped, or a run in which no law that needs the component
# passed. The module's pure laws run too but do not count, since they pass
# on any component. The laws of the pinned world (the_published_*,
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
# hold, or a skipped or absent law; otherwise nextest's own status.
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
# The laws that start the host on the component, and the replay of its
# recordings: the only ones the guard below counts.
needs='([a-z_]+_laws|samples_[a-z_]+|the_replay_answers_every_recorded_exchange)'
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
  echo "a plugin law fell on the component $wasm_sum" >&2
  exit "$rc"
fi
if grep -qE 'skipped:|SKIPPED' "$laws"; then
  echo "a plugin law skipped: a run meant to test may not pass on nothing" >&2
  exit 1
fi
passed=$(grep -cE "PASS .* $module::$needs\$" "$laws")
if [ "$passed" = 0 ]; then
  echo "no plugin law that needs the component passed" >&2
  exit 1
fi
# A test passes over a law that its table lists as not run, so the last line
# counts the laws by their own score.
green=$(grep -cE '^ *score\|[^|]*\|[^|]*\|pass\|' "$laws")
left=$(grep -cE '^ *score\|[^|]*\|[^|]*\|not run\|' "$laws")
echo "$passed plugin tests are green on the component $wasm_sum: $green of their laws and samples passed on it, $left are not run, each with its reason above"
