#!/usr/bin/env bash
# The laws of the rig on the package the pin names, one script for both
# gate workflows: these lines stand once, and the desk can run the very
# step. The staged release is the one argument: the component at
# its root with the route table and the operations in the dist beside it,
# as the release carries them; the entry is the vetted one that stands
# beside the checkout, the same bytes the hold read above. The whole-
# address law of the readers runs first, alone: it takes its component
# from TEHAS_PINWORLD_DIR the way the rig laws do and says SKIPPED by
# its name when none stands, and a law that did not stand green by its
# name falls the step, for a silent skip is a fault (tehas-app/
# tehas-factory#5236). The run then fails when its filters match no test
# at all, and the log must hold a green line of the rig module for each
# of the five laws that end at the answer of a credential call: the
# mint, the App, the group, the sign in and the made App, beside the two
# laws of the App on the upstream row: the direct path and the typed
# client's walk of the row end to end, and beside the round law of the
# standing pair, whose token rides both of its requests. A law absent by
# name is named on the error stream and falls the step
# (tehas-app/tehas-factory#5533, tehas-app/tehas-factory#5243,
# tehas-app/tehas-industry#3100).
set -u
stage=${1:?usage: scripts/pinworld-laws.sh <staged release dir>}
# The script stands among the tools of the head and names its own root,
# so the step runs the same from wherever the desk calls it.
cd "$(dirname "$0")/.." || exit 1
laws=$(mktemp)
trap 'rm -f "$laws"' EXIT
# The whole-address law stands on the staged component alone, so it runs
# alone: no other law's fall may cancel it before it speaks.
TEHAS_PINWORLD_DIR="$stage" cargo nextest run --locked \
  --manifest-path console/Cargo.toml -p tehas-adapter --no-tests fail \
  host::plugin_laws_tests::the_published_component_names_a_whole_address_where_the_readers_look \
  >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "the whole-address law of the readers fell on the staged release" >&2
  exit "$rc"
fi
if ! grep -qE \
  "PASS.*host::plugin_laws_tests::the_published_component_names_a_whole_address_where_the_readers_look[[:space:]]*$" \
  "$laws"; then
  echo "the whole-address law did not run: it skipped, or it is absent" >&2
  exit 1
fi
TEHAS_PINWORLD_DIR="$stage" cargo nextest run --locked \
  --manifest-path console/Cargo.toml -p tehas-adapter --no-tests fail \
  host::pinworld_laws the_published \
  the_direct_path_still_answers_the_app_from_the_component \
  the_typed_client_walks_the_upstream_row_end_to_end >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "a law of the pinned component fell: the component is not of this world" >&2
  exit "$rc"
fi
missing=0
for law in \
  host::pinworld_laws::the_mint_ends_whole_on_the_answer_as_github_gives_it \
  host::pinworld_laws::the_app_ends_on_the_component_s_facts_and_the_host_s_account \
  host::pinworld_laws::the_group_answer_is_the_component_s \
  host::pinworld_laws::the_sign_in_ends_with_the_person_behind_their_token \
  host::pinworld_laws::the_made_app_ends_with_its_key_and_its_client \
  host::pinworld_laws::the_standing_call_goes_whole_under_the_factory_token \
  host::credential_laws::the_direct_path_still_answers_the_app_from_the_component \
  host::credential_laws::the_typed_client_walks_the_upstream_row_end_to_end; do
  if ! grep -qE "PASS.*${law}[[:space:]]*$" "$laws"; then
    echo "the law of the rig is absent from the run: $law" >&2
    missing=1
  fi
done
if [ "$missing" != 0 ]; then
  exit 1
fi
echo "the laws of the rig ran green on the staged release"
