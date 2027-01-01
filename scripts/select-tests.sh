#!/usr/bin/env bash
# Name the checks a change needs, from the paths it touched: the selection
# behind `scripts/verify.sh --changed`, and with --light the light one behind
# `scripts/verify.sh --light`. `xtask select-tests`, built from this tree's
# workspace; console/xtask/src/select.rs says how paths map and what each line
# means (full, test, node, cargo, crate, omit).
#
#   scripts/select-tests.sh [--light] <path>...
#
# Each path is relative to the root of the checkout.
#
# The task builds offline. When that fails, as on a fresh runner or after a
# change adds a locked crate that cargo's cache lacks, it fetches the locked
# crates once and builds again, as scripts/test.sh does.
#
# Exit: 0 the lines were printed, 64 no path was given; another status when
# cargo cannot fetch or build the task, which verify.sh takes as a call for the
# full gate.
set -uo pipefail

root=$(cd "$(dirname "$0")/.." && pwd) || exit 1
[ "$#" -gt 0 ] || {
  echo "usage: scripts/select-tests.sh <path>..." >&2
  exit 64
}
manifest=$root/console/Cargo.toml
build() { cargo build --quiet --locked --offline --manifest-path "$manifest" -p tehas-xtask; }
build 2>/dev/null || {
  cargo fetch --locked --quiet --manifest-path "$manifest" || {
    echo "select-tests.sh: cargo could not fetch the workspace's locked crates" >&2
    exit 1
  }
  build || exit 1
}
exec cargo run --quiet --locked --offline --manifest-path "$manifest" -p tehas-xtask -- \
  select-tests --root "$root" "$@"
