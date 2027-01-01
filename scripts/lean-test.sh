#!/usr/bin/env bash
# Run one test target's file, for pi-rukas's lean driver: the
# verify.test of .pi/work.json. `tehas-lean lean-test` (console/xtask/lean/src/lean.rs).
# Of a shared file, as console/dispatch/tests/it/common/mod.rs, it runs the test
# targets that read it; one that does not compile with it does not count.
#
#   scripts/lean-test.sh <file>
#
# The file is relative to the checkout, as console/dispatch/tests/poll.rs.
#
# Exit: cargo's status; of a shared file 0, or 1 when a target that reads it
# fails; 2 nothing could run: the crates of the lock were not
# fetched, or a program of a killed run not removed; 64 no file, or one that
# no test target of the workspace reads.
set -uo pipefail

# Not --offline: a cycle container starts with an empty cargo registry
# (host/sandbox/Dockerfile), and lean asks this script first.

root=$(cd "$(dirname "$0")/.." && pwd) || exit 1
[ "$#" -eq 1 ] || {
  echo "usage: scripts/lean-test.sh <file>" >&2
  exit 64
}
# The checkout's own folder: see cargo in console/xtask/lean/src/lean.rs.
export CARGO_TARGET_DIR=$root/console/target
exec cargo run --quiet --locked --manifest-path "$root/console/Cargo.toml" -p tehas-lean -- \
  lean-test --root "$root" "$1"
