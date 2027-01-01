#!/usr/bin/env bash
# The branch the work in the checkout of the working folder targets: the base
# of `scripts/verify.sh --changed` and of `scripts/lean-roster.sh`.
#
# It is TEHAS_VERIFY_BASE when that is set. Otherwise it is the branch that
# origin/HEAD names, where that is there and is not main: a cycle's clone
# names the project's branch so, and no other is looked at, for one that
# already holds part of the work would leave that part out. Else it is the
# one of origin/main, origin/refactor/* and origin/release/* whose merge base
# with HEAD is the newest, the current branch's own remote branch left out,
# and origin/main when none is newer. It reads only local refs.
#
#   scripts/target-ref.sh
#
# Exit: 0, the branch on standard output.
set -uo pipefail

if [ -n "${TEHAS_VERIFY_BASE:-}" ]; then
  echo "$TEHAS_VERIFY_BASE"
  exit 0
fi
own=origin/$(git symbolic-ref -q --short HEAD)
best=origin/main
best_mb=$(git merge-base HEAD origin/main 2>/dev/null)
# origin/HEAD comes first, and not at all where its branch is gone.
while read -r r to; do
  if [ "$r" = origin/HEAD ]; then
    [ "${to:-origin/main}" = origin/main ] && continue
    echo "$to"
    exit 0
  fi
  [ "$r" = "$own" ] && continue
  mb=$(git merge-base HEAD "$r" 2>/dev/null) || continue
  # Newer: the merge base so far is an ancestor of this one.
  if [ -z "$best_mb" ] || { [ "$mb" != "$best_mb" ] && git merge-base --is-ancestor "$best_mb" "$mb"; }; then
    best=$r best_mb=$mb
  fi
done < <(git for-each-ref --format='%(refname:lstrip=2) %(symref:lstrip=2)' refs/remotes/origin/HEAD refs/remotes/origin/refactor/ refs/remotes/origin/release/ 2>/dev/null)
echo "$best"
