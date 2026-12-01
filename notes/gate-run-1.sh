#!/bin/bash
cd /mnt/bulk/work/wt/tehas-pub-git-argv || exit 1
echo "head $(git rev-parse HEAD)"
export CARGO_TARGET_DIR=/mnt/bulk/work/cargo-targets/tehas-w3-gitargv
export CARGO_BUILD_JOBS=8 RUST_TEST_THREADS=8
/mnt/bulk/work/wt/csv2-lanes/w3-slot.sh; echo "slot-exit=$?"
(cd console && cargo test -q --no-run); echo "no-run-exit=$?"
/mnt/bulk/work/wt/csv2-lanes/w3-slot.sh; echo "slot-2-exit=$?"
(scripts/verify.sh); echo "verify-exit=$?"
python3 -I scripts/architecture.py --force --base origin/refactor/coding-standard-v2; echo "arch-exit=$?"
