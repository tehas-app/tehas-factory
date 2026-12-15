#!/usr/bin/env bash
# Laws for the plugin unit templates of host/plugins: every key a unit sets is
# a key systemd knows. A key systemd does not know is only warned of and then
# ignored, and an ignored condition lets a unit start before its program is
# installed: it fails at once, restarts on failure, and meets the start limit
# before install.sh puts the program in place. Where systemd-analyze is
# installed the law is its verdict: no unknown key, and its own exit is 0.
# Elsewhere the law is the list below: a key a template sets that the list
# does not hold is refused.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

templates=$T_ROOT/host/plugins
eval "$(sed -n '/^repo_shaped()/,/^}/p;/^plugin_unit_text()/,/^}/p' "$T_ROOT/bootstrap.sh")"

# Every key of a rendered unit, one per line: a line that is no comment, no
# blank, no section header and no placeholder of its own, cut at its first =.
unit_keys() { # <file>
  sed -e 's/^[[:space:]]*//' "$1" | grep -v '^#\|^$\|^\[\|^@' | grep '=' | cut -d= -f1
}

# The keys of systemd these units use, as one name a line. A key on the list
# that no template uses is no harm; a key a template uses that is not on the
# list is the fault this law hunts where systemd-analyze is not installed.
known_keys='AmbientCapabilities
BindReadOnlyPaths
CapabilityBoundingSet
ConditionFileIsExecutable
CPUQuota
Description
Environment
ExecStart
Group
InaccessiblePaths
LimitCORE
LockPersonality
MemoryMax
MemorySwapMax
NoNewPrivileges
OnBootSec
OnUnitActiveSec
PrivateDevices
PrivateNetwork
PrivateTmp
ProtectClock
ProtectControlGroups
ProtectHome
ProtectHostname
ProtectKernelLogs
ProtectKernelModules
ProtectKernelTunables
ProtectProc
ProtectSystem
ReadOnlyPaths
ReadWritePaths
Restart
RestartPreventExitStatus
RestrictAddressFamilies
RestrictNamespaces
RestrictRealtime
RestrictSUIDSGID
StartLimitBurst
StartLimitIntervalSec
SupplementaryGroups
TemporaryFileSystem
SystemCallArchitectures
TimeoutStartSec
Type
UMask
Unit
UnsetEnvironment
User
WantedBy'

# Rendered together in one directory under a scratch home, as bootstrap.sh
# installs them in one place, so the timer's Unit= finds its service when
# systemd-analyze reads it, and with the two programs standing: systemd-analyze
# also checks that an ExecStart= is executable, and the law's verdict is about
# keys. A home outside /home brings the tmpfs line of the template, which the
# law then reads as a key too.
mkdir -p "$T/h/tehas/libexec"
: >"$T/h/tehas/libexec/tehas-adapter"
: >"$T/h/tehas/libexec/tehas-operator"
chmod +x "$T/h/tehas/libexec/tehas-adapter" "$T/h/tehas/libexec/tehas-operator"
for name in tehas-ad.service tehas-op.service tehas-af.service tehas-af.timer; do
  plugin_var=/var/lib plugin_unit_text "$templates/$name" deadbeef /srv/inst tuser "$T/h" 1000 acme/widget >"$T/$name"
done

t_case "every key of the plugin units is a key systemd knows"
for name in tehas-ad.service tehas-op.service tehas-af.service tehas-af.timer; do
  if command -v systemd-analyze >/dev/null 2>&1; then
    out=$(systemd-analyze verify "$T/$name" 2>&1)
    rc=$?
    unknown=$(printf %s "$out" | grep -c 'Unknown key' || true)
    t_eq "$name $rc $unknown" "$name 0 0"
  else
    bad=$(unit_keys "$T/$name" | while read -r k; do printf '%s\n' "$known_keys" | grep -qxF "$k" || echo "$k"; done)
    t_eq "${name}${bad:+ $bad}" "$name"
  fi
done

t_done
