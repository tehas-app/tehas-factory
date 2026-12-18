#!/usr/bin/env bash
# The laws of the rig on the package the pin names, one script for both
# gate workflows: these lines stand once, and the desk can run the very
# step. The staged release is the one argument: the component at
# its root with the route table and the operations in the dist beside it,
# as the release carries them; the entry is the vetted one that stands
# beside the checkout, the same bytes the hold read above. The run fails
# when its filters match no test at all, and the log must then hold a
# green line of the rig module for each of the five laws that end at the
# answer of a credential call: the mint, the App, the group, the sign in
# and the made App. A law absent by name is named on the error stream and
# falls the step (tehas-app/tehas-factory#5533).
set -u
stage=${1:?usage: scripts/pinworld-laws.sh <staged release dir>}
# The script stands among the tools of the head and names its own root,
# so the step runs the same from wherever the desk calls it.
cd "$(dirname "$0")/.." || exit 1
laws=$(mktemp)
trap 'rm -f "$laws"' EXIT
TEHAS_PINWORLD_DIR="$stage" cargo nextest run --locked \
  --manifest-path console/Cargo.toml -p tehas-adapter --no-tests fail \
  host::pinworld_laws the_published >"$laws" 2>&1
rc=$?
cat "$laws"
if [ "$rc" != 0 ]; then
  echo "a law of the pinned component fell: the component is not of this world" >&2
  exit "$rc"
fi
missing=0
for law in \
  the_mint_ends_whole_on_the_answer_as_github_gives_it \
  the_app_ends_on_the_component_s_facts_and_the_host_s_account \
  the_group_answer_is_the_component_s \
  the_sign_in_ends_with_the_person_behind_their_token \
  the_made_app_ends_with_its_key_and_its_client; do
  if ! grep -qE "PASS.*host::pinworld_laws::${law}[[:space:]]*$" "$laws"; then
    echo "the law of the rig is absent from the run: $law" >&2
    missing=1
  fi
done
if [ "$missing" != 0 ]; then
  exit 1
fi
echo "the five laws of the rig ran green on the staged release"
