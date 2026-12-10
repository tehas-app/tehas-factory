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
  [ "$2" = no ] || touch "$dev_etc/systemd/system/tehas-ad-0a1b2c3d.service" "$dev_etc/systemd/system/tehas-op-0a1b2c3d.service"
  [ "$1" = none ] || { echo '#!/bin/sh' >"$th/libexec/$1" && chmod +x "$th/libexec/$1"; }
}

t_case "an installed program's unit is restarted through the rule, and no other"
fresh
instance
plugin_host tehas-adapter yes
t_run "$install"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" "-n /usr/bin/systemctl restart tehas-ad-0a1b2c3d.service"
t_lacks "$(t_calls systemctl)" "tehas-ad-"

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
t_contains "$t_out" "later: sudo <root-owned copy>/bootstrap.sh plugins $(id -un) --repo acme/widget   ("

t_case "a restart the rule refuses is a later line, not a failed install"
fresh
instance
plugin_host tehas-operator yes
t_stub sudo 'exit 1'
t_run "$install"
t_eq "$t_rc" 0
t_contains "$t_out" "later: restart tehas-op-0a1b2c3d.service through the instance's sudo rule"

t_case "a TEHAS_HOME elsewhere restarts nothing and says the units run the programs in ~/tehas/libexec"
fresh
instance
plugin_host none yes
other=$T/other-home
rm -rf "$other"
mkdir -p "$other/libexec"
echo '#!/bin/sh' >"$other/libexec/tehas-adapter"
chmod +x "$other/libexec/tehas-adapter"
t_run "TEHAS_HOME='$other' '$install'"
t_eq "$t_rc" 0
t_eq "$(t_calls sudo)" ""
t_contains "$t_out" "later: the plugin units run the programs in $home/tehas/libexec, not $other/libexec"

t_done
