#!/usr/bin/env bash
# Tests for install.sh: the plugin units root installs with bootstrap.sh are
# restarted through the instance's sudo rule, and their absence is no failure.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# shellcheck source=test/install_lib.sh
. "$(dirname "$0")/install_lib.sh" || exit 1

t_stub sudo
# The record and the units bootstrap.sh plugins leaves for the instance.
plugin_host() { # <program to put in libexec, or none> <units: yes or no>
  rm -rf "$dev_etc/tehas/instances" "$dev_etc/systemd"
  mkdir -p "$dev_etc/tehas/instances" "$dev_etc/systemd/system" "$th/libexec"
  printf '%s\n' "${TEHAS_INSTANCE_DIR%/}" >"$dev_etc/tehas/instances/0a1b2c3d"
  echo "/elsewhere" >"$dev_etc/tehas/instances/99999999"
  # The helper's door unit carries the cap line bootstrap.sh renders, as a real one does: the default when the instance names none.
  [ "$2" = no ] || { touch "$dev_etc/systemd/system/tehas-ad-0a1b2c3d.service"; printf '%s\n' "Environment=TEHAS_PLUGIN_COMPONENT_MAX=${TEHAS_PLUGIN_COMPONENT_MAX:-33554432}" >"$dev_etc/systemd/system/tehas-op-0a1b2c3d.service"; for role in ad op; do mkdir "$dev_etc/systemd/system/tehas-$role-0a1b2c3d.service.d" && touch "$dev_etc/systemd/system/tehas-$role-0a1b2c3d.service.d/zzzz-tehas.conf"; done; }
  # The adapter program fresh planted answers the record of ids as a child
  # host, and stands for the installed one; another program is a stand-in.
  [ "$1" = none ] || [ "$1" = tehas-adapter ] || { echo '#!/bin/sh' >"$th/libexec/$1" && chmod +x "$th/libexec/$1"; }
}
# A sudo and a console that say whether the dispatcher's lock is held at the restart and the wait, which ends with WAIT_RC.
at='flock -n "$HOME/tehas/state/dispatch.lock" true && at=free || at=held; echo "${0##*/} $at" >>"$T/calls/order"'
t_stub waiting '[ "$1 $2" = "update adapter" ] || exec "'"$T_CONSOLE"'" "$@"
'"$at"'
[ "$WAIT_RC" = 0 ] || echo "the socket is silent" >&2; exit "$WAIT_RC"'
waiting="TEHAS_SETTINGS_CMD='$T/bin/waiting'"

t_case "an installed program's unit is restarted through the rule, and no other"
fresh
instance
plugin_host tehas-adapter yes
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" "-n /usr/bin/systemctl restart tehas-ad-0a1b2c3d.service"
t_lacks "$(t_calls systemctl)" "tehas-ad-"
# The wait is the console's own here, and no restart brings the missing drop ins.
t_lacks "$t_out" "later: restart"

t_case "a factory of 2.1 with the units and no drop ins is told root's step once, and no restart, on both ways out"
fresh
instance
plugin_host tehas-adapter yes
plugin_host tehas-operator yes
for out in "next: " "tehas is up to date"; do
  rm -f "$T/calls/sudo"
  t_run "$install"
  t_eq "$t_rc:$(t_calls sudo | grep -c 'restart tehas-[ao][dp]-0a1b2c3d.service$')" "0:2"
  t_contains "$t_out" "$out"
  t_step "$(grep -A4 "^later: the adapter host's unit, .* starts nothing (nothing names the adapter host's socket directory to this account; these are missing: tehas-dispatch, tehas-cycle@, tehas-mcp, tehas-plugin-gate, adapter-sock.env). Root's step:" <<<"$t_out")" "plugins $(id -un) --repo acme/widget"$'\n  then reboot, or '
  t_eq "$(grep -c "Root's step:" <<<"$t_out")" 1
  t_lacks "$t_out" "later: restart"
done

t_case "the restart and the wait for the adapter host come under the dispatcher's lock, on both ways out"
fresh
instance
plugin_host tehas-adapter yes
t_stub sudo "$at"
t_run "$waiting WAIT_RC=0 '$install'"
t_eq "$t_rc:$(t_calls order)" $'0:sudo held\nwaiting held'
t_contains "$(t_calls waiting)" "update adapter wait $th 30"
t_eq "$(grep -o "^later: restart\|[^ ]* is not the one of this version\|Root's step:" <<<"$t_out")" "$dev_etc/systemd/system/tehas-ad-0a1b2c3d.service is not the one of this version"$'\n'"Root's step:"
t_step "$(grep -A4 "Root's step:" <<<"$t_out")" "plugins $(id -un) --repo acme/widget"
"$fixture/bootstrap.sh" adapter-unit 0a1b2c3d "${TEHAS_INSTANCE_DIR%/}" acme/widget >"$dev_etc/systemd/system/tehas-ad-0a1b2c3d.service"
rm "$T/calls/order"
# The second run finds nothing to change, and its host stays silent: a later line with the reason, not a failed install.
t_run "$waiting WAIT_RC=1 '$install'"
t_contains "$t_out" "tehas is up to date"
t_eq "$t_rc:$(t_calls order)" $'0:sudo held\nwaiting held'
t_contains "$t_out" "later: restart tehas-ad-0a1b2c3d.service through the instance's sudo rule   (the socket is silent)"
rm -r "$dev_etc/systemd/system/tehas-op-0a1b2c3d.service.d" && t_run "$waiting WAIT_RC=0 '$install'"
t_step "$(grep -A4 "^later: the adapter host's unit, .*; $dev_etc/systemd/system/tehas-op-0a1b2c3d.service.d/zzzz-tehas.conf is not there: .*Root's step:" <<<"$t_out")" "plugins $(id -un) --repo acme/widget" && mkdir "$dev_etc/systemd/system/tehas-op-0a1b2c3d.service.d" && touch "$dev_etc/systemd/system/tehas-op-0a1b2c3d.service.d/zzzz-tehas.conf"
# A session older than its group: the wait says the cure, and it is no restart.
t_run "$waiting WAIT_RC=77 '$install'"
t_contains "$t_out" "later: the socket is silent"
t_eq "$(grep "^later: restart\|Root's step:" <<<"$t_out")" ""
t_stub sudo

t_case "with no program installed, nothing is restarted and nothing is said"
fresh
instance
plugin_host none no
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" ""
t_lacks "$t_out" "plugin units"

t_case "an instance without its units goes on and names the root command"
fresh
instance
plugin_host tehas-operator no
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" ""
t_step "$(grep -A4 "^later: the adapter host's unit, .*Root's step:" <<<"$t_out")" "plugins $(id -un) --repo acme/widget"$'\n  then reboot, or '

t_case "a restart that fails is a later line, not a failed install, and what else is missing is said with it"
fresh
instance
plugin_host tehas-adapter yes
t_stub sudo 'printf "sudo: unable to resolve host x\nA dependency job for x failed.\n" >&2; exit 1'
t_run "$waiting WAIT_RC=78 '$install'"
t_contains "$t_rc:$(grep "^later: restart" <<<"$t_out")" "0:later: restart tehas-ad-0a1b2c3d.service through the instance's sudo rule   (the restart failed: A dependency job for x failed.)"
t_contains "$(t_calls waiting)" "update adapter wait $th 0"
t_contains "$t_out" "starts nothing (the socket is silent). Root's step:"
t_stub sudo 'printf "sudo: unable to resolve host x\nsudo: a password is required\n" >&2; exit 1'
t_run "$waiting WAIT_RC=1 '$install'"
t_contains "$t_rc:$(grep "Root's step:" <<<"$t_out")" "0:later: the adapter host's unit, the callers' drop ins and the person's socket file are what a plugins run writes for this account; $dev_etc/systemd/system/tehas-ad-0a1b2c3d.service is not the one of this version, and the adapter host stays on it until that run goes; sudo did not let this account restart tehas-ad-0a1b2c3d.service (sudo: a password is required): the rule for it comes with that run"
t_lacks "$t_out" "later: restart"

t_case "a TEHAS_HOME elsewhere restarts nothing and says the units run the programs in ~/tehas/libexec"
fresh
instance
plugin_host none yes
other=$T/other-home
rm -rf "$other"
mkdir -p "$other/libexec"
th=$other plant_home_child "$T/ids-world.json"
t_run "TEHAS_HOME='$other' '$install'"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" ""
t_contains "$t_out" "later: the plugin units run the programs in $home/tehas/libexec, not $other/libexec"

# The adapter host's upstream, in instance.env and on the unit bootstrap.sh wrote.
u=https://adapter.example.org:8443 p=$(printf 'a%.0s' {1..64}) uc=/etc/tehas/upstream/alice/cert.pem uk=/etc/tehas/upstream/alice/key.pem
up=("TEHAS_ADAPTER_UPSTREAM=$u" "TEHAS_ADAPTER_UPSTREAM_SPKI=$p" "TEHAS_ADAPTER_UPSTREAM_CERT=$uc" "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=$uk")
fix="plugins $(id -un) --repo acme/widget --upstream $u --upstream-spki \"$p\" --upstream-cert $uc --upstream-cert-key $uk"
none="78::" # refused: the home holds only the adapter program the case planted
up_unit() { printf '%s\n' "Environment=TEHAS_ADAPTER_UPSTREAM=$1" "Environment=\"TEHAS_ADAPTER_UPSTREAM_SPKI=$2\"" "LoadCredential=upstream-cert:$3" "LoadCredential=upstream-key:$4" >"$dev_etc/systemd/system/tehas-ad-0a1b2c3d.service"; }
t_case "a unit that carries the instance's upstream, or none for direct, is restarted"
fresh
instance "${up[@]}"
plugin_host tehas-adapter yes
up_unit "$u" "$p" "$uc" "$uk"
t_run "$install"
t_eq "$t_rc:$(t_calls sudo)" "0:-n /usr/bin/systemctl restart tehas-ad-0a1b2c3d.service"
fresh
instance TEHAS_ADAPTER_UPSTREAM=direct
plugin_host tehas-adapter yes
t_run "$install"
t_eq "$t_rc:$(t_calls sudo)" "0:-n /usr/bin/systemctl restart tehas-ad-0a1b2c3d.service"

t_case "a unit that differs from instance.env on one upstream line stops the run with 78 before any change"
for n in 0 1 2 3; do
  v=("$u" "$p" "$uc" "$uk")
  v[n]=${v[n]/a/b}
  fresh
  instance "${up[@]}"
  plugin_host tehas-adapter yes
  up_unit "${v[@]}"
  t_run "$install"
  t_eq "$t_rc:$(t_calls sudo):$(installed_files)" "$none"
  t_step "$(grep -FA3 "${up[n]%%=*} is ${v[n]} on $dev_etc/systemd/system/tehas-ad-0a1b2c3d.service and ${up[n]#*=} in instance.env; nothing was installed" <<<"$t_out")" "$fix"
done

t_case "an upstream in instance.env and none on the unit, or the reverse, stops the run with 78 before any change"
fresh
instance "${up[@]}"
plugin_host tehas-adapter yes
t_run "$install"
t_eq "$t_rc:$(t_calls sudo):$(installed_files)" "$none"
t_contains "$t_out" "TEHAS_ADAPTER_UPSTREAM is none on"
fresh
instance
plugin_host tehas-adapter yes
up_unit "$u" "$p" "$uc" "$uk"
t_run "$install"
t_eq "$t_rc:$(t_calls sudo):$(installed_files)" "$none"
t_step "$(grep -A3 "and none in instance.env; nothing was installed" <<<"$t_out")" "plugins $(id -un) --repo acme/widget --upstream direct"

t_case "the door's unit must carry the instance's component cap, or the run stops with 78"
fresh && instance TEHAS_PLUGIN_COMPONENT_MAX=16777216 && TEHAS_PLUGIN_COMPONENT_MAX=33554432 plugin_host tehas-operator yes # the unit left at the default
t_run "$install"
t_eq "$t_rc:$(t_calls sudo):$(installed_files)" "78::./tehas/libexec/tehas-operator"
t_contains "$t_out" "TEHAS_PLUGIN_COMPONENT_MAX is 33554432 on $dev_etc/systemd/system/tehas-op-0a1b2c3d.service and 16777216 in instance.env: run sudo <root-owned copy>/bootstrap.sh plugins $(id -un) --component-max 16777216; nothing was installed"
fresh && instance TEHAS_PLUGIN_COMPONENT_MAX=16777216 && TEHAS_PLUGIN_COMPONENT_MAX=16777216 plugin_host tehas-operator yes # the unit lifted as the instance lifted it
t_run "$install"
t_eq "$t_rc" 0

no_cap_unit() { # a door unit from before the cap line: it carries no Environment= of it
  printf '%s\n' '[Unit]' '[Service]' >"$dev_etc/systemd/system/tehas-op-0a1b2c3d.service"
}

t_case "a door unit from before the cap line runs on the default, so the check compares the default"
fresh
instance
plugin_host tehas-operator yes
no_cap_unit
t_run "$install"
t_eq "$t_rc" 0
fresh
instance TEHAS_PLUGIN_COMPONENT_MAX=33554432
plugin_host tehas-operator yes
no_cap_unit
t_run "$install"
t_eq "$t_rc" 0

t_case "a door unit from before the cap line, with the instance's cap elsewhere, stops the run with 78"
fresh
instance TEHAS_PLUGIN_COMPONENT_MAX=16777216
plugin_host tehas-operator yes
no_cap_unit
t_run "$install"
t_eq "$t_rc:$(t_calls sudo):$(installed_files)" "78::./tehas/libexec/tehas-operator"
t_contains "$t_out" "TEHAS_PLUGIN_COMPONENT_MAX is 33554432 on $dev_etc/systemd/system/tehas-op-0a1b2c3d.service and 16777216 in instance.env: run sudo <root-owned copy>/bootstrap.sh plugins $(id -un) --component-max 16777216; nothing was installed"

t_case "with no plugin unit or no record there is no upstream check, and the later line carries the upstream"
fresh
instance "${up[@]}"
plugin_host tehas-adapter no
t_run "$install"
t_eq "$t_rc" 0
t_step "$(grep -A4 "^later: .*Root's step:" <<<"$t_out")" "$fix"
fresh
plugin_host tehas-adapter yes
rm "$dev_etc/tehas/instances/0a1b2c3d"
t_run "$install"
t_eq "$t_rc" 0

t_case "a stand-in that is not written whole ends the test with its own words"; mkdir -p "$T/full/libexec" && ln -s /dev/full "$T/full/libexec/tehas-adapter"; t_contains "$(th=$T/full; plant_home_child "$T/ids-world.json" 2>&1; echo went on)" "was not written whole"; t_lacks "$(th=$T/full; plant_home_child "$T/ids-world.json" 2>&1; echo went on)" "went on"
t_done
