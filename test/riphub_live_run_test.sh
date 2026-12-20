#!/usr/bin/env bash
# The laws of the live-run record: scripts/riphub-live-run-laws.sh drives
# scripts/riphub-live-run.sh end to end with a stub tehas and systemctl.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

t_case "the laws of the live-run record stand"
t_run "'$T_ROOT/scripts/riphub-live-run-laws.sh'"
t_eq "$t_rc" 0
t_contains "$t_out" "the laws of the live-run record stand"

t_done
