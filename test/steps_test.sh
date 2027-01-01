#!/usr/bin/env bash
# Tests for the follow-up steps: what the files of host/ and install.sh's own
# table must agree on with the console's. Which sources ask for which step, what
# counts as a step line, their order and the record are the Rust tests of
# console/ops/src/update/steps.rs and console/tests/it/update.rs.
# shellcheck disable=SC2016  # snippets are expanded by the shell under test
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck disable=SC2154  # t_console_why is set by t_console (test/lib.sh)
t_console || t_bad "no console: $t_console_why"
steps_for() { "$T_CONSOLE" update steps for "$@"; }
units() { "$T_CONSOLE" update steps units; }

# Caddy reads its config when the process starts, and a changed file is the only
# thing these two steps are ever asked for: docker compose leaves a running
# container with an unchanged service definition exactly as it was. Both servers
# mount their Caddyfile from the host, so both need the container recreated.
for file in docs router; do
  t_case "the $file container is renewed by recreating it"
  t_contains "$(steps_for edge/$file.Caddyfile)" "--force-recreate"
  t_contains "$(cat "$T_ROOT/host/edge/$file.compose.yaml")" "./$file.Caddyfile:"
done

t_case "the units step names units install.sh actually installs"
missing=""
for unit in $(units); do
  [ -f "$T_ROOT/host/systemd/$unit" ] || missing="$missing $unit"
done
t_eq "$missing" ""

# The other direction: a unit added to install.sh's file table has to be covered
# by the units step too. A oneshot service is not restarted itself - that would
# run its job off schedule - but its timer is, and the reload reaches it. A
# template (tehas-cycle@.service) has no instance of its own to restart, and
# restarting a running cycle would end it: the reload is all it needs.
t_case "a unit file install.sh installs cannot be left out of the units step"
units_installed=$(units | tr '\n' ' ')
missing=""
found=0
while IFS= read -r entry; do
  found=$((found + 1))
  unit=${entry#systemd/}
  case "$unit" in *@.*) continue ;; esac
  case " $units_installed " in
    *" $unit "*) continue ;;
  esac
  stem=${unit%.*}
  covered=0
  for named in $units_installed; do
    if [ "${named%.*}" = "$stem" ]; then covered=1; fi
  done
  if [ "$covered" = 0 ]; then missing="$missing $unit"; fi
done < <(sed -n 's#^  "systemd/\([^"|]*\).*#\1#p' "$T_ROOT/install.sh")
# A feature's unit is installed only while the feature is on, so it is in no
# line of the table: a change to its file asks for its restart instead.
while read -r kind unit; do
  [ "$kind" = unit ] || continue
  found=$((found + 1)); case "$unit" in *@.*) continue ;; esac
  # A service its timer starts is covered by the timer, as above.
  case " $(steps_for "systemd/$unit") " in
    *" $unit "* | *" ${unit%.service}.timer "*) ;;
    *) missing="$missing $unit" ;;
  esac
done < <(TEHAS_PLUGIN=on TEHAS_TEST_FEATURES="plugins" "$T_CONSOLE" update featured "$T_ROOT")
# The gate itself has to see the table: an empty list would pass it vacuously.
t_eq "$found" "$(find "$T_ROOT/host/systemd" -type f | wc -l)"
t_eq "$missing" ""

t_done
