#!/usr/bin/env bash
# Run every test target of the workspace in a checkout and write a JUnit
# report of each test, for pi-rukas's lean driver: the verify.roster of
# .pi/work.json. Lean runs it at a run's head and at its base and compares
# the two. `tehas-lean lean-roster` (console/xtask/lean/src/lean.rs).
#
#   scripts/lean-roster.sh <checkout> <report>
#
# Exit: 0 every test passed, 1 a test failed or a target did not build, 2 a
# built target failed with no failing test, or nothing could run (the crates of
# the lock were not fetched, a program of a killed lean-test not removed,
# another lean command at work), or the report could not be written, 64 usage.
# Cargo's own status and no report when it cannot build the runner, as with an
# empty registry and no network.
set -uo pipefail

# Not --offline: a cycle container starts with an empty cargo registry
# (host/sandbox/Dockerfile), and lean asks this script first.

[ "$#" -eq 2 ] || {
  echo "usage: scripts/lean-roster.sh <checkout> <report>" >&2
  exit 64
}
root=$(cd "$1" && pwd) || exit 2
# The checkout's own folder: see cargo in console/xtask/lean/src/lean.rs.
export CARGO_TARGET_DIR=$root/console/target
exec cargo run --quiet --locked --manifest-path "$root/console/Cargo.toml" -p tehas-lean -- \
  lean-roster --root "$root" --report "$2"
