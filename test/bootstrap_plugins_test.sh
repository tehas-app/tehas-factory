#!/usr/bin/env bash
# Tests for bootstrap.sh's plugin part: the system users, the directories, the
# units and the rule of each instance (plugin spec 10.5), against stubs that
# keep the accounts, the groups and the owners of files in scratch files.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

bootstrap="$T_ROOT/bootstrap.sh"
etc=$T/etc
var=$T/var/lib
db=$T/db
T_ENV=(BOOTSTRAP_ETC="$etc" BOOTSTRAP_VAR="$var" BOOTSTRAP_PROC="$T/proc" PATH="$T/bin:/usr/bin:/bin")

# The accounts and groups in /etc-shaped files; the owner and mode of a path
# in $db/own, one file a path, "<uid> <gid> <mode>", root's 755 when none.
t_stub id 'case "$*" in -u) cat "$T/db/uid" ;; -un) echo alice ;; *) grep -q "^$1:" "$T/db/passwd" ;; esac'
t_stub getent 'line=$(grep "^$2:" "$T/db/$1") || exit 2; printf "%s\n" "$line"'
t_stub groupadd 'n=$(($(wc -l <"$T/db/group") + 900)); echo "${!#}:x:$n:" >>"$T/db/group"'
t_stub useradd 'n=$(($(wc -l <"$T/db/group") + 900)); c=""; while [ $# -gt 1 ]; do [ "$1" != --comment ] || c=$2; shift; done
echo "$1:x:$n:$n:$c:/nonexistent:/usr/sbin/nologin" >>"$T/db/passwd"; echo "$1:x:$n:" >>"$T/db/group"'
t_stub gpasswd '[ -n "$2" ] && awk -F: -v OFS=: -v c=, -v e= -v u="$2" -v g="$3" "\$1 == g { n = split(\$4, m, c); \$4 = e; for (i = 1; i <= n; i++) if (m[i] != u) \$4 = \$4 (\$4 == e ? e : c) m[i] } 1" "$T/db/group" >"$T/db/g" && mv "$T/db/g" "$T/db/group"'
t_stub usermod 'sed -i -e "/^$2:/{s/:\$/:$3/;t" -e "s/\$/,$3/}" "$T/db/group"'
t_stub runuser 'u=""; while [ "$1" != -- ]; do [ "$1" != -u ] || u=$2; shift; done; shift; case ${T_HOW:-} in "fail-$u") exit 0 ;; "hang-$u") exec setsid sh -c "sleep 45 & exec sleep 20" ;; esac; case "$*" in *tehas-adapter.conf*) [ "$(readlink /proc/$$/fd/0)" = /dev/null ] || touch "$T/stdin-$u" ;; esac; T_AS=$u exec "$@"' # runuser runs as the user it names, ends at once with no output or hangs in a new session as T_HOW says, and notes a drop in call without /dev/null; timeout keeps bootstrap's own bound and cuts only the hanging user's runuser off at 3s, noting the group's members before that call starts, so a slow host is not taken for a hang.
t_stub test '[ "$1" = -O ] || exit 2; f=$T/db/own/$(printf %s "$2" | tr / %); o=$(cat "$f" 2>/dev/null || echo "0 0 755")
[ "${o%% *}" = "$(getent passwd "$T_AS" | cut -d: -f3)" ]'
t_stub timeout 'k=""; [ "$1" != -k ] || { k=$2; shift 2; }; d=$1; shift; case ${T_HOW:-} in "hang-$3") [ "$1 $2" != "runuser -u" ] || { k=1; d=3; sed -n "s/^tehas-[0-9a-f]*:x:[0-9]*:/members:/p" "$T/db/group" >"$T/at-hang"; } ;; esac; exec "$(PATH=/usr/bin:/bin command -v timeout)" ${k:+-k "$k"} "$d" "$@"'
t_stub stat 'f=$T/db/own/$(printf %s "${!#}" | tr / %); if [ -f "$f" ]; then cat "$f"; else echo "0 0 755"; fi'
t_stub chown 'f=$T/db/own/$(printf %s "$2" | tr / %); o=$(cat "$f" 2>/dev/null || echo "0 0 755")
u=$(getent passwd "${1%%:*}" | cut -d: -f3); g=$(getent group "${1#*:}" | cut -d: -f3)
echo "$u $g ${o##* }" >"$f"'
t_stub chmod 'f=$T/db/own/$(printf %s "$2" | tr / %); o=$(cat "$f" 2>/dev/null || echo "0 0 755"); m=$1; p=${o##* }; case $m in ""|*[!0-7]*) echo "${o% *} $m" >"$f"; exit 0;; esac; case $p in [0-7][0-7][0-7][0-7]) s=${p:0:1};; *) s=0;; esac; if [ "${#m}" -ge 5 ]; then n=${m: -4}; elif [ "${#m}" -ge 4 ]; then n="$(printf %o $(( 8#${m:0:1} | 8#$s & 4 )))${m: -3}"; else n="$(printf %o $(( 8#$s & 6 )))${m: -3}"; fi; echo "${o% *} ${n#0}" >"$f"' # as the real chmod: five digits or more set every bit, a shorter mode keeps the setuid bit it does not name, and three digits keep setgid and clear sticky
# visudo accepts only comments and literal systemctl lines of the three units.
visudo='! grep -v "^#" "$2" | grep -vE "^[a-z_][a-z0-9_-]* ALL=\(root\) NOPASSWD: /usr/bin/systemctl (start|stop|restart) tehas-(ad|op|af)-[0-9a-f]{8}\.service$" >/dev/null'
t_stub visudo "$visudo"
# The system manager keeps the enabled units in $db/enabled; an enable fails
# while $T/enable-fails is there. A unit named in $db/stale is one it has not
# read since its file changed, until a daemon-reload.
t_stub systemctl 'case $1 in
  is-enabled) grep -qx "$3" "$T/db/enabled" 2>/dev/null ;;
  show) if [ "${4:-}" = MainPID ]; then # a running main process, when the case names one in $db/pid
      echo "MainPID=$(cat "$T/db/pid/$2" 2>/dev/null || echo 0)"
    elif grep -qx "$2" "$T/db/stale" 2>/dev/null; then echo NeedDaemonReload=yes
    else echo NeedDaemonReload=no; fi ;;
  daemon-reload) rm -f "$T/db/stale"
    [ "${T_HOW:-}" != plant ] || { mkdir -p "$T/bob/.config/systemd/user/tehas-mcp.service.d" && echo usersown >"$T/bob/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf"; } ;;
  enable) [ ! -e "$T/enable-fails" ] || exit 1; shift 2; printf "%s\n" "$@" >>"$T/db/enabled" ;; disable) shift 2; for u in "$@"; do [ -f "$T/db/enabled" ] && { grep -vx "$u" "$T/db/enabled" >"$T/db/e"; mv "$T/db/e" "$T/db/enabled"; }; done ;;
esac'

# A host with alice and bob, no records and nothing of the plugin part.
fresh() {
  chmod -R u+w "$T/lk" 2>/dev/null; rm -rf "$etc" "$var" "$db" "$T"/calls/* "${T:?}/srv" "$T/alice" "$T/bob" "$T/enable-fails" "$T/lk" "$T"/stdin-* "$T/at-hang" "${T:?}/proc"
  mkdir -p "$db/own" "$etc" "$var" "$T/proc" "$T/srv/a" "$T/srv/a-3p" "$T/alice/.config/tehas" "$T/bob/.config/tehas"
  echo 0 >"$db/uid"
  printf '%s\n' "root:x:0:0:root:/root:/bin/bash" "alice:x:1001:1001::$T/alice:/bin/bash" "bob:x:1002:1002::$T/bob:/bin/bash" >"$db/passwd"
  printf '%s\n' "root:x:0:" "alice:x:1001:" "bob:x:1002:" >"$db/group"
  instance alice "$T/srv/a"
  instance bob "$T/srv/a-3p"
  own "$T/srv/a" "1001 1001 755"
  own "$T/srv/a-3p" "1002 1002 755"
}
instance() { printf '%s\n' "$2" >"$T/$1/.config/tehas/instance-dir"; }
own() { echo "$2" >"$db/own/$(printf %s "$1" | tr / %)"; }
id_of() { printf '%s' "$1" | sha256sum | cut -c1-8; }
owner() { cat "$db/own/$(printf %s "$1" | tr / %)" 2>/dev/null; }
uid() { getent_db passwd "$1" 3; }
gid() { getent_db group "$1" 3; }
getent_db() { grep "^$2:" "$db/$1" | cut -d: -f"$3"; }
state() { cat "$db/passwd" "$db/group"; { grep -r . "$db/own" "$etc" "$T"/*/.config/systemd "$T/lk"; find "$T"/*/.config/systemd "$T/lk" -printf '%p %i %T@\n'; } 2>/dev/null | sort || :; } # What the host holds: every account, group, owner and file of the part, the drop ins' inodes and times too.
# What a run changed; asking about a unit changes nothing.
changes() { for c in useradd groupadd usermod gpasswd chown chmod visudo; do t_calls "$c"; done; t_calls systemctl | grep -v '^is-enabled \|^show '; }
# A run that stops, and says <words>: refused stops before any change.
stops() { t_eq "$t_rc" 1; t_contains "$t_out" "$1"; }
refused() { before=$(state) && rm -f "$T"/calls/* && t_run "$1"; t_eq "$t_rc:$(changes):$(state)" "1::$before"; t_contains "$t_out" "$2"; }

a=$(id_of "$T/srv/a")
b=$(id_of "$T/srv/a-3p")

# The upstream: its sources are root's in the stat stub's table unless a case says otherwise.
c=$T/up/alice/cert.pem k=$T/up/alice/key.pem P1=$(printf 'a%.0s' {1..64}) P2=$(printf 'b%.0s' {1..64})
up="--upstream https://adapter.example.org:8443 --upstream-spki '$P1 $P2' --upstream-cert $c --upstream-cert-key $k"
upfresh() { chmod -R u+rwx "$T/up" 2>/dev/null; rm -rf "$T/up" "$T/ud" "$T/uh" "$T/uf"; fresh; mkdir -p "$T/up/alice" && echo c >"$c" && echo k >"$k" && own "$c" "0 0 644" && own "$k" "0 0 600"; }
upl() { grep '^RestartPrevent\|UPSTREAM\|^LoadCredential' "$unit"; }
rc_refused() { before=$(state) && rm -f "$T"/calls/* && t_run "$2"; t_eq "$t_rc:$(changes):$(state)" "$1::$before"; t_contains "$t_out" "$3"; } # <rc> <command> <words>
# What the adapter host's callers were given: "<count of drop ins>:<there>" of the
# person's socket file, empty when it is gone. Both come wherever the adapter
# host's unit stands, upstream named or none, and go only when it does not.
dropins() { printf '%s:%s' "$(find "$T/$1/.config/systemd/user" -name tehas-adapter.conf 2>/dev/null | wc -l)" "$([ -e "$T/$1/.config/tehas/adapter-sock.env" ] && echo there)"; }

t_case "plugins makes the users, the group, the directories, the units and the rule of an instance"
upfresh
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(cat "$etc/tehas/instances/$a"):$(ls -A "$T/bob/.config")" "0:$T/srv/a:tehas"
t_eq "$(getent_db passwd "tehas-ad-$a" 5)" "tehas ad $a"
t_eq "$(getent_db passwd "tehas-op-$a" 7)" /usr/sbin/nologin
t_eq "$(getent_db group "tehas-$a" 4)" alice
t_eq "$(owner "$var/tehas/$a/view")" "1001 $(gid "tehas-op-$a") 2750"
t_eq "$(owner "$var/tehas/$a/sock")" "$(uid "tehas-ad-$a") $(gid "tehas-$a") 2750"
t_eq "$(owner "$var/tehas/$a/fetch")" "0 $(gid "tehas-$a") 770"
t_eq "$(owner "$var/tehas/$a/staged")" "$(uid "tehas-ad-$a") $(gid "tehas-$a") 750"
t_eq "$(owner "$var/tehas/$a/mcp")" "$(uid "tehas-ad-$a") $(gid "tehas-$a") 2711"
t_eq "$(owner "$var/tehas/$a/op")" "$(uid "tehas-op-$a") $(gid "tehas-op-$a") 700"
t_eq "$(owner "$var/tehas/$a/door")" "0 $(gid "tehas-$a") 751" # root's door, so no plugin user swaps the socket
# The operator's user is in no group that opens the adapter host's sockets.
t_lacks "$(getent_db group "tehas-$a" 4)" "tehas-op-$a"
t_eq "$(ls "$etc/systemd/system")" "$(printf '%s\n' "tehas-ad-$a.service" "tehas-ad-$a.service.d
tehas-af-$a.service" "tehas-af-$a.timer" "tehas-op-$a.service" "tehas-op-$a.socket")"
unit=$etc/systemd/system/tehas-ad-$a.service
t_contains "$(cat "$unit")" "User=tehas-ad-$a"
t_eq "$(grep '^Restart' "$unit")" $'Restart=on-failure\nRestartPreventExitStatus=78 243'
# Every folder the host binds in is named writable by its unit, for the
# unit runs with ProtectSystem=strict and a bind into a read-only folder
# stops the host: the folder of the five caller sockets and the folder of
# the server's own socket. Striking either ReadWritePaths line makes this
# law fall (tehas-app/tehas-factory#5606).
t_eq "$(grep '^ReadWritePaths=' "$unit")" "$(printf '%s\n' "ReadWritePaths=$var/tehas/$a/sock" "ReadWritePaths=$var/tehas/$a/mcp")"
t_eq "$(grep '^ProtectHome=\|^Type=\|^Before=\|^After=\|^Wants=\|^Requires=\|^TimeoutStopSec=' "$unit")" $'Before=user@1001.service\nType=simple\nTimeoutStopSec=5\nProtectHome=tmpfs' # stopped after alice's cycles, and holds no login back
t_contains "$(cat "$unit")" "BindReadOnlyPaths=$T/alice/tehas/libexec"
t_eq "$(grep ^InaccessiblePaths= "$unit")" "InaccessiblePaths=-$T/alice/.config/tehas -$T/alice/tehas/state -$T/srv/a"
t_eq "$(grep -h ^InaccessiblePaths= "$etc"/systemd/system/*.service | tr ' =' '\n' | grep -vc '^-\|^InaccessiblePaths$')" 0
t_eq "$(grep -c '^LimitCORE=0$\|^MemorySwapMax=0$' "$unit")" 2
opu=$etc/systemd/system/tehas-op-$a.service
t_contains "$(cat "$opu")" "PrivateNetwork=yes"
# Part 1.2: the unit starts the door, and systemd holds the restarts with a start limit.
t_eq "$(grep '^ExecStart=' "$opu")" "ExecStart=$T/alice/tehas/libexec/tehas-operator service"
t_eq "$(grep '^Restart=' "$opu")" "Restart=on-failure"
t_eq "$(grep '^RestartPreventExitStatus=' "$opu")" "RestartPreventExitStatus=78"
t_eq "$(grep '^StartLimit' "$opu")" $'StartLimitIntervalSec=300\nStartLimitBurst=5'
# The door reads asks at the instance's cap, so the unit carries it: the default of the setting, rendered in, when the instance names none.
t_eq "$(grep '^Environment=TEHAS_PLUGIN_COMPONENT_MAX=' "$opu")" "Environment=TEHAS_PLUGIN_COMPONENT_MAX=33554432"
t_contains "$(cat "$etc/systemd/system/tehas-af-$a.service")" "ReadOnlyPaths=$var/tehas/$a/fetch"
for u in tehas-dispatch.service tehas-cycle@.service tehas-mcp.service tehas-plugin-gate.service; do t_eq "$(sed "1s/^# Written by bootstrap.sh for the instance $a .*/mark/" "$T/alice/.config/systemd/user/$u.d/tehas-adapter.conf")" "$(printf 'mark\n[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=%s' "$(sed -n 's|^ReadWritePaths=\(.*/sock\)$|\1|p' "$unit")")"; done
t_contains "$t_out" "alice's dispatcher, cycles, MCP server and plugin gate reach the adapter host only once alice's user manager has the group tehas-$a, after a reboot or with no program of alice's left running and a new login, and after a daemon-reload of alice's user manager and a restart of those units"
# The person's file beside the credential file carries the same socket
# directory, marked the same way: host/env.sh exports from it, so alice's
# own commands reach the adapter host the way her units do.
t_eq "$(sed "1s/^# Written by bootstrap.sh for the instance $a .*/mark/" "$T/alice/.config/tehas/adapter-sock.env")" "$(printf 'mark\nTEHAS_ADAPTER_SOCK_DIR=%s' "$(sed -n 's|^ReadWritePaths=\(.*/sock\)$|\1|p' "$unit")")"
# The adapter host's units carry the login uid: their ProtectHome and
# InaccessiblePaths hide the instance directory the host could otherwise
# take it from, so the render is where the host learns its callers.
t_eq "$(grep '^Environment=TEHAS_ADAPTER_LOGIN_UID=' "$unit")" "Environment=TEHAS_ADAPTER_LOGIN_UID=1001"
t_eq "$(grep '^Environment=TEHAS_ADAPTER_LOGIN_UID=' "$etc/systemd/system/tehas-af-$a.service")" "Environment=TEHAS_ADAPTER_LOGIN_UID=1001"
# A home outside /home and /root is emptied by a tmpfs of its own, whichever $T is in.
t_eq "$(eval "$(sed -n '/^repo_shaped()/,/^}/p;/^plugin_unit_text()/,/^}/p' "$bootstrap")"; for h in /home/al /root /root/al /srv/al /homes/al /rooted; do plugin_var=/v plugin_unit_text "$T_ROOT/host/plugins/tehas-ad.service" i i al "$h" 1000 a/b | grep '^TemporaryFileSystem=\|@[A-Z]'; done)" "$(printf 'TemporaryFileSystem=%s:ro\n' /srv/al /homes/al /rooted)"
t_lacks "$(cat "$etc"/systemd/system/*.service "$etc"/systemd/system/*.socket "$etc"/systemd/system/*.timer "$etc"/systemd/system/tehas-ad-*.service.d/* | grep -vx 'Before=user@1001\.service')" "@"
t_eq "$(grep -v '^#' "$etc/sudoers.d/tehas-$a")" "$(printf '%s\n' "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-af-$a.service")"
t_eq "$(t_calls systemctl | grep -v '^show ')" "$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service tehas-af-$a.timer")"
t_contains "$t_out" "plugin part done for the instance $a"
t_eq "$(t_calls runuser | grep "^-u " | cut -d' ' -f1-6 | paste -sd,)" "-u alice -- sh -c if,-u alice -- test -O $T/srv/a,-u alice -- sh -c for,-u alice -- sh -c umask" # the pointer, the owner of the instance directory, the drop ins' check and write: as alice

t_case "plugins run again changes nothing"
before=$(state) && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes):$(state)" "0::$before"
t_eq "$(t_calls systemctl)" "$(printf '%s\n' "show tehas-ad-$a.service -p NeedDaemonReload" "show tehas-op-$a.socket -p NeedDaemonReload" "show tehas-op-$a.service -p NeedDaemonReload" "show tehas-af-$a.timer -p NeedDaemonReload" "is-enabled --quiet tehas-ad-$a.service" "is-enabled --quiet tehas-op-$a.socket" "is-enabled --quiet tehas-op-$a.service" "is-enabled --quiet tehas-af-$a.timer
show tehas-ad-$a.service -p MainPID")"
t_eq "$(own "$var/tehas/$a/view" "1001 $(gid "tehas-op-$a") 750"; t_run "$bootstrap plugins alice --repo acme/widget"; mend="$t_rc $(owner "$var/tehas/$a/view")"; own "$var/tehas/$a/view" "1001 $(gid "tehas-op-$a") 6750"; t_run "$bootstrap plugins alice --repo acme/widget"; echo "$mend $t_rc $(owner "$var/tehas/$a/view")")" "0 1001 $(gid "tehas-op-$a") 2750 0 1001 $(gid "tehas-op-$a") 2750" # an intact view left at 750 by an older release, and one with a stray setuid bit, both end at the setgid mode

t_case "a unit left not enabled, by a failed enable or by hand, is enabled on the next run"
fresh
touch "$T/enable-fails"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "could not enable the units of the instance $a"
rm -f "$T/enable-fails" "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service")"
sed -i "/^tehas-op-$a.service\$/d" "$db/enabled"
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service")"
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$(changes)" ""

t_case "the door's unit carries --component-max, keeps it on the next run, and refuses one out of its form"
fresh && rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget --component-max 16777216"
t_eq "$(grep '^Environment=TEHAS_PLUGIN_COMPONENT_MAX=' "$etc/systemd/system/tehas-op-$a.service")" "Environment=TEHAS_PLUGIN_COMPONENT_MAX=16777216"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:" # the cap kept from the installed unit: the door reads at the one number
t_run "$bootstrap plugins alice --repo acme/widget --component-max 1048577" && stops "component-max takes 1048577"

t_case "a unit whose text changed is written again and restarted if it runs, and no other is"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
echo "# an older line" >>"$etc/systemd/system/tehas-op-$a.service"
echo "# an older line" >>"$etc/systemd/system/tehas-af-$a.timer"
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service" "try-restart tehas-af-$a.timer tehas-op-$a.service")"
t_lacks "$(cat "$etc/systemd/system/tehas-op-$a.service")" "an older line"

t_case "a unit the system manager has not read since its text changed is read and restarted"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
# A daemon-reload that failed after the text was written leaves it so.
echo "tehas-op-$a.service" >"$db/stale"
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service" "try-restart tehas-op-$a.service")"
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$(changes)" ""

t_case "the runner of the instance's units runs only its four verbs, and only on the instance's own units"
fresh
t_run '. <(sed -n "/^plugin_unit_names=/p;/^plugin_units_do()/,/^}/p" "$T_ROOT/bootstrap.sh"); plug_id='"$a"' o=tehas-op-'"$a"'.service
plugin_units_do try-restart tehas-af-'"$a"'.service tehas-af-'"$a"'.timer "$o" tehas-ad-'"$a"'.service && plugin_units_do enable --now "$o" && plugin_units_do is-enabled --quiet "$o" || exit 1
for ask in daemon-reload "enable $o" "stop $o" "disable $o" "is-enabled $o" try-restart "is-enabled --quiet" "disable --now ssh.service" "disable --now tehas-op-'"$b"'.service" "try-restart $o ssh.service" "enable --now tehas-op-'"$b"'.service" "try-restart tehas-op-'"$a"'.path"; do ! plugin_units_do $ask || exit 1; done; for plug_id in "*" "" "'"$a"'*" "x'"$a"'"; do ! plugin_units_do try-restart "tehas-ad-$plug_id.service" || exit 1; done'
t_eq "$t_rc:$(t_calls systemctl)" "0:try-restart tehas-af-$a.service tehas-af-$a.timer tehas-op-$a.service tehas-ad-$a.service
enable --now tehas-op-$a.service
is-enabled --quiet tehas-op-$a.service"

t_case "two instances in either order, each twice, keep a user, group, unit and owner of their own"
for order in "alice bob" "bob alice"; do
  fresh
  for login in $order $order; do
    t_run "$bootstrap plugins $login --repo acme/widget"
    t_eq "$t_rc" 0
  done
  first=$(state)
  for login in $order; do t_run "$bootstrap plugins $login --repo acme/widget"; done
  t_eq "$(state)" "$first"
  t_eq "$(cut -d: -f1 "$db/passwd" | sort | uniq -d)" ""
  t_eq "$(cut -d: -f1,3 "$db/group" | sort -t: -k2 | cut -d: -f2 | uniq -d)" ""
  t_eq "$(getent_db group "tehas-$b" 4)" bob
  t_eq "$(owner "$var/tehas/$b/view")" "1002 $(gid "tehas-op-$b") 2750"
  t_eq "$(find "$etc/systemd/system" -type f | wc -l)" 12 # five units and a drop in, of each instance
  t_eq "$(cat "$etc/tehas/instances/$b"; grep -h '^Before=' "$etc/systemd/system/tehas-ad-$a.service" "$etc/systemd/system/tehas-ad-$b.service")" "$T/srv/a-3p"$'\nBefore=user@1001.service\nBefore=user@1002.service' # each before its own user's manager
done

t_case "a user of a name of the set made otherwise stops the run before any change"
fresh
echo "tehas-op-$a:x:500:500:someone else:/home/x:/bin/bash" >>"$db/passwd"
echo "tehas-op-$a:x:500:" >>"$db/group"
refused "$bootstrap plugins alice --repo acme/widget" "the account tehas-op-$a is there and is not the op user of the instance $a"

t_case "a group of the instance's name made before its record stops the run"
fresh
echo "tehas-$a:x:600:" >>"$db/group"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "1:"
t_contains "$t_out" "the group tehas-$a is there"
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""

t_case "a role group with no account, an account, a unit or a directory not of the instance, or a pointer alice cannot read, each stop the run"
for planted in "group:the group tehas-ad-$a is there without its account" \
  "comment:the account tehas-op-$a is there and is not the op user" \
  "unit:tehas-af-$a.timer is there and was not written for the instance $a" "new:$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf.new is there and is not a regular file" \
  "dir:view is there and is not alice:tehas-op-$a" "dropin:$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf is there and was not written by bootstrap.sh" "L.config:alice cannot write $T/alice/.config/systemd/user/tehas-" "L.config/systemd:alice cannot write $T/alice/.config/systemd/user/tehas-" "L.config/systemd/user:alice cannot write $T/alice/.config/systemd/user/tehas-" "L.config/systemd/user/tehas-cycle@.service.d:alice cannot write $T/alice/.config/systemd/user/tehas-cycle@" "L.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf:tehas-mcp.service.d/tehas-adapter.conf is there and was not written by bootstrap.sh" "pointer:could not read $T/alice/.config/tehas/instance-dir as alice; nothing was changed"; do
  upfresh
  t_run "$bootstrap plugins alice --repo acme/widget $up"
  case ${planted%%:*} in
    group) sed -i "/^tehas-ad-$a:/d" "$db/passwd" && rm -rf "$var/tehas/$a" ;;
    comment) sed -i "s/^\(tehas-op-$a:x:[0-9]*:[0-9]*:\)[^:]*/\1someone/" "$db/passwd" ;;
    unit) sed -i 1d "$etc/systemd/system/tehas-af-$a.timer" ;;
    dir) echo "1002 1002 750" >"$db/own/$(printf %s "$var/tehas/$a/view" | tr / %)" ;;
    dropin) sed -i 1d "$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf" ;;
    new) mkdir "$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf.new" ;;
    pointer) chmod 000 "$T/alice/.config/tehas/instance-dir" ;;
    L*) p=$T/alice/${planted:1} && p=${p%%:*} && cp -R "$p" "$T/lk" && rm -r "$p" && ln -s "$T/lk" "$p" && chmod -R a-w "$T/lk" ;; # a link at each level to a copy alice cannot write: written as alice, nothing goes through it
  esac
  refused "$bootstrap plugins alice --repo acme/widget" "${planted#*:}"
done

t_case "an instance directory named with 40 characters gets 17-character names"
fresh
long=$T/srv/$(printf 'x%.0s' {1..40})
mkdir -p "$long"
own "$long" "1001 1001 700"
# Named with a slash at the end, which the record leaves out.
instance alice "$long/"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc" 0
l=$(id_of "$long")
t_eq "$(grep -c "^tehas-..-$l:" "$db/passwd")" 2
t_eq "${#l}:$(getent_db passwd "tehas-ad-$l" 1 | wc -L)" "8:17"
t_eq "$(cat "$etc/tehas/instances/$l")" "$long"

t_case "a moved directory is refused until --move registers it again, and keeps its id"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
mv "$T/srv/a" "$T/srv/moved"
instance alice "$T/srv/moved"
own "$T/srv/moved" "1001 1001 755"
refused "$bootstrap plugins alice --repo acme/widget" "--move $a $T/srv/moved"
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
t_eq "$t_rc:$(cat "$etc/tehas/instances/$a")" "0:$T/srv/moved"
t_eq "$(ls "$etc/tehas/instances")" "$a"
t_contains "$(cat "$etc/systemd/system/tehas-ad-$a.service")" " -$T/srv/moved"
t_eq "$(t_calls useradd)$(t_calls groupadd)" ""

t_case "a --move that a later check stops leaves the record as it was"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
mv "$T/srv/a" "$T/srv/moved"
instance alice "$T/srv/moved"
own "$T/srv/moved" "1001 1001 755"
own "$var/tehas" "0 0 775"
before=$(state)
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "$var/tehas must be root's"
t_lacks "$t_out" "is at $T/srv/moved now"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"
t_eq "$(state)" "$before"
# A directory that is not the user's, or not its instance, is no move of it.
own "$var/tehas" "0 0 755"
own "$T/srv/moved" "1002 1002 755"
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "$T/srv/moved is not alice's"
own "$T/srv/moved" "1001 1001 755"
instance alice "$T/srv/a-3p"
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "the instance directory of alice is $T/srv/a-3p"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"

t_case "an instance directory the login user does not own gets no record, and no other user's"
fresh
own "$T/srv/a" "1002 1002 755"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "1:"
t_contains "$t_out" "$T/srv/a is not alice's"
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""
# bob's pointer names alice's recorded instance: nothing of it becomes bob's.
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
instance bob "$T/srv/a"
refused "$bootstrap plugins bob --repo acme/widget" "$T/srv/a is not bob's"

t_case "an instance whose directory is gone is taken only by the user its rule or its view names"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
instance bob "$T/srv/a"
for gone in "$T/srv/a" "$var/tehas/$a/view"; do
  rm -rf "$gone"
  refused "$bootstrap plugins bob --repo acme/widget" "$T/srv/a is gone, and neither the rule nor the view of the instance $a is bob's, so it is not the instance of bob. If that instance is gone for good, clear it as host/docs/bootstrap.md gives"
done
# alice keeps it by her rule, then by her view once the rule is gone, and by neither once both are.
for gone in "" "$etc/sudoers.d/tehas-$a" "$var/tehas/$a/view"; do
  [ -z "$gone" ] || rm -rf "$gone"
  t_run "$bootstrap plugins alice --repo acme/widget"
  t_eq "$t_rc" "$([ "$gone" = "$var/tehas/$a/view" ] && echo 1 || echo 0)"
  rm -f "$etc/sudoers.d/tehas-$a"
done

t_case "an instance whose directory and view are gone is not taken by a user who makes the directory again; a user who leaves it cannot stop the move"
for how in "fail-alice:0:bob:bob:1:tehas-cycle@,tehas-dispatch,tehas-mcp,tehas-plugin-gate:0:1:4:0::" "hang-alice:0:bob:bob:1:tehas-cycle@,tehas-dispatch,tehas-mcp,tehas-plugin-gate:0:1:4:0::members:" "plant:1:bob:bob:1:tehas-cycle@,tehas-mcp:1:2:3:1::" ":0:bob:bob:1:tehas-cycle@,tehas-mcp:1:2:4:0::"; do
  upfresh
  t_run "$bootstrap plugins alice --repo acme/widget $up"
  rm -rf "$T/srv/a" "$var/tehas/$a/view" && mkdir "$T/srv/a" && own "$T/srv/a" "1002 1002 755" && instance bob "$T/srv/a"
  refused "$bootstrap plugins bob --repo acme/widget" "remove the rule $etc/sudoers.d/tehas-$a; remove tehas-adapter.conf from tehas-dispatch.service.d tehas-cycle@.service.d tehas-mcp.service.d tehas-plugin-gate.service.d under ~/.config/systemd/user of the user it was made for, as that user, then a daemon-reload of that user's user manager; stop and remove the units tehas-ad-$a.service, tehas-af-$a.service, tehas-af-$a.timer, tehas-op-$a.socket and tehas-op-$a.service; remove $var/tehas/$a; take every member out of the group tehas-$a (gpasswd -M '' tehas-$a); remove the users tehas-ad-$a and tehas-op-$a; end every program that holds the group, by loginctl terminate-user and the cron and at jobs of each user that was in it, or reboot, and remove each set group ID file of the group; keep the group tehas-$a, with no members, since a freed group id is handed to the next group made; then remove the record $etc/tehas/instances/$a. With the group kept, $T/srv/a is refused as a new instance: to use it again, rename the group, groupmod -n tehas-$a-gone tehas-$a, which keeps its id taken, then run this again; or make the instance at another path"
  mkdir "$var/tehas/$a/view" && own "$var/tehas/$a/view" "1002 $(gid "tehas-op-$a") 750" && sed -i "/^tehas-$a:/s/\$/,,*/" "$db/group" && sed -i 1d "$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf" && sed -i "1s/instance $a /instance $b /" "$T/alice/.config/systemd/user/tehas-cycle@.service.d/tehas-adapter.conf" # Root gives bob the directory and a view: alice, an empty member and a member named * leave the group; alice's runuser fails or hangs, its new session holding stdout and stderr, and the run with its capture still ends within 25s, or a drop in of bob's comes between plan and write.
  t_start
  t_run "cd $T && T_HOW=${how%%:*} \$(PATH=/usr/bin:/bin command -v timeout) 25 $bootstrap plugins bob --repo acme/widget </dev/zero"
  t_fast 25000
  t_eq "$t_rc:$(getent_db group "tehas-$a" 4):$(grep -v '^#' "$etc/sudoers.d/tehas-$a" | cut -d' ' -f1 | sort -u):$(grep -c "alice is no longer in the group tehas-$a; its programs that run now keep the group tehas-$a until they end, and with it $var/tehas/$a/fetch and $var/tehas/$a/staged; loginctl terminate-user alice ends its user manager, user@1001.service, and its sessions, not its cron or at jobs, which a reboot ends; a set group ID file of tehas-$a that it made keeps the group past both, so root finds and removes those (find / -path /proc -prune -o -type f -group tehas-$a -perm -2000 -user alice -print); bootstrap ends none of them" <<<"$t_out"):$(cd "$T/alice/.config/systemd/user" && printf '%s\n' */* | cut -d. -f1 | paste -sd,):$(grep -c "^bootstrap: left " <<<"$t_out"):$(grep -cF -e "bootstrap: removed the drop ins tehas-adapter.conf and the adapter socket file adapter-sock.env of the instance $a from ~/.config/systemd/user and ~/.config/tehas of alice; a daemon-reload of alice's user manager and a restart of its dispatcher, cycles, MCP server and plugin gate are alice's to do" -e "bootstrap: left $T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf of alice: bootstrap.sh did not write it for the instance $a, or alice cannot remove it" -e "bootstrap: could not clear the drop ins of alice as alice; remove by hand, as alice, each tehas-adapter.conf in tehas-dispatch.service.d tehas-cycle@.service.d tehas-mcp.service.d tehas-plugin-gate.service.d under ~/.config/systemd/user of alice that names $var/tehas/$a/sock, then a daemon-reload of alice's user manager" <<<"$t_out"):$(find "$T/bob/.config/systemd/user" -name tehas-adapter.conf | wc -l):$(grep -l usersown "$T"/bob/.config/systemd/user/*/tehas-adapter.conf | wc -l):$(ls "$T"/stdin-* 2>/dev/null):$(cat "$T/at-hang" 2>/dev/null)" "${how#*:}"
done
# The last run cleared alice's marked files of the instance: the drop ins
# and the person's socket file went together.
t_eq "$([ -e "$T/alice/.config/tehas/adapter-sock.env" ] && echo there)" ""

t_case "the pointer is read as the user, trimmed as the settings trim it, and only from a regular file"
fresh
printf ' \t%s\t \nsecond line\n' "$T/srv/a" >"$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(cat "$etc/tehas/instances/$a")" "0:$T/srv/a"
fresh
rm "$T/alice/.config/tehas/instance-dir"
mkfifo "$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "is not a regular file"
fresh
printf '/%.0s' {1..5000} >"$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "is longer than 4096 bytes"
fresh
t_stub timeout 'exit 124'
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)$(ls "$etc")" "1:"
t_contains "$t_out" "could not read $T/alice/.config/tehas/instance-dir as alice"
t_stub timeout 'k=""; [ "$1" != -k ] || { k=$2; shift 2; }; d=$1; shift; case ${T_HOW:-} in "hang-$3") [ "$1 $2" != "runuser -u" ] || { k=1; d=3; sed -n "s/^tehas-[0-9a-f]*:x:[0-9]*:/members:/p" "$T/db/group" >"$T/at-hang"; } ;; esac; exec "$(PATH=/usr/bin:/bin command -v timeout)" ${k:+-k "$k"} "$d" "$@"'

t_case "--move refuses an id with no record, a directory still there, and a path recorded already"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
for args in "00000000 $T/srv/a-3p:no instance 00000000 is recorded" "$a $T/srv/a-3p:is still there" \
  "$a $T/srv/a:is the instance $a already" "nothex $T/srv/a-3p:not an instance id"; do
  before=$(state)
  t_run "$bootstrap plugins alice --repo acme/widget --move ${args%%:*}"
  t_eq "$t_rc:$(state)" "1:$before"
  t_contains "$t_out" "${args#*:}"
done

t_case "a path with a newline or sudo rule syntax is refused, and changes nothing"
fresh
for bad in "$T/srv/a ALL=(ALL) NOPASSWD: ALL" "$T/srv/a,b" "$T/srv/%a" "$T/srv/../srv/a" "srv/a"; do
  mkdir -p "$T/srv/a ALL=(ALL) NOPASSWD: ALL" "$T/srv/a,b" "$T/srv/%a"
  instance alice "$bad"
  t_run "$bootstrap plugins alice --repo acme/widget"
  stops "is not a plain path"
done
instance alice "$T/srv/a"
t_run "$bootstrap plugins alice --repo acme/widget"
t_run "$bootstrap plugins alice --repo acme/widget --move $a '$T/srv/a
b'"
stops "not a plain path"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"

t_case "a parent of the view root a plugin user could write stops the run before any change"
for bad in "$var/tehas 0 0 775" "$var/tehas 1001 0 755" "$var 0 0 757" "$T 1002 0 755"; do
  fresh
  read -r p o <<<"$bad"
  mkdir -p "$p"
  echo "$o" >"$db/own/$(printf %s "$p" | tr / %)"
  refused "$bootstrap plugins alice --repo acme/widget" "$p must be root's"
done

t_case "a programs' directory a plugin user could write stops the run; the login user's own is fine"
for bad in "libexec 1001 1001 775:0" "libexec 1001 1001 777:1" "libexec 1002 1002 755:1" "tehas 1001 0 775:0" "tehas 1001 50 775:1"; do
  fresh
  mkdir -p "$T/alice/tehas/libexec"
  read -r p o <<<"${bad%:*}"
  [ "$p" = libexec ] && p=$T/alice/tehas/libexec || p=$T/alice/tehas
  echo "$o" >"$db/own/$(printf %s "$p" | tr / %)"
  t_run "$bootstrap plugins alice --repo acme/widget"
  t_eq "$t_rc" "${bad#*:}"
  [ "${bad#*:}" = 0 ] || t_contains "$t_out" "$p must be root's or alice's"
done
fresh
mkdir -p "$T/alice/tehas"
ln -s /usr/bin "$T/alice/tehas/libexec"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "1:"

t_case "a link among the view root's parents stops the run"
fresh
mkdir -p "$T/elsewhere"
ln -s "$T/elsewhere" "$var/tehas"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "1:"
t_contains "$t_out" "$var/tehas must be root's"

t_case "unit templates, or a directory above them, another account could change stop the run"
for bad in "$T_ROOT/host/plugins/tehas-op.service 0 0 664" "$T_ROOT/host/plugins 1001 1001 755" "$T_ROOT/host 0 0 757"; do
  fresh
  read -r p o <<<"$bad"
  own "$p" "$o"
  t_run "$bootstrap plugins alice --repo acme/widget"
  stops "$p must be root's"
  t_eq "$(changes)$(ls "$etc")" ""
done

t_case "records that clash, are malformed, or name the login user's id stop the run"
for clash in "id:is the instance at $T/srv/other already" "twice:two records name" \
  "junk:is not a record of an instance" "lines:does not hold one plain path" "login:the name tehas-$a is taken twice" \
  "made:the account tehas-ad-$a is there and is not the ad user"; do
  want=${clash#*:}
  clash=${clash%%:*}
  fresh
  mkdir -p "$etc/tehas/instances"
  case $clash in
    id) echo "$T/srv/other" >"$etc/tehas/instances/$a" ;;
    twice) echo "$T/srv/a-3p" >"$etc/tehas/instances/00000001" && echo "$T/srv/a-3p" >"$etc/tehas/instances/00000002" ;;
    junk) echo "$T/srv/a-3p" >"$etc/tehas/instances/notanid" ;;
    lines) printf '%s\n' "$T/srv/a-3p" "$T/srv/other" >"$etc/tehas/instances/00000001" ;;
    login) echo "tehas-$a:x:1003:1003::$T/alice:/bin/bash" >>"$db/passwd" && own "$T/srv/a" "1003 1003 755" ;;
    # Its own comment, made by hand before the instance was recorded.
    made) echo "tehas-ad-$a:x:500:500:tehas ad $a:/nonexistent:/usr/sbin/nologin" >>"$db/passwd" && echo "tehas-ad-$a:x:500:" >>"$db/group" ;;
  esac
  [ "$clash" = login ] || mkdir -p "$T/srv/other"
  login=alice
  [ "$clash" != login ] || login=tehas-$a
  refused "$bootstrap plugins $login --repo acme/widget" "$want"
done

t_case "a user with no instance directory yet gets nothing, and says so"
fresh
rm -rf "$T/srv/a"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 0
t_contains "$t_out" "alice has no instance at $T/srv/a yet"
t_eq "$(changes)$(ls "$etc"):$(ls -A "$T/alice/.config")" ":tehas"

t_case "the adapter host's unit carries TEHAS_REPO only for an owner/name; any other value changes nothing"
fresh
t_run "$bootstrap plugins alice --repo A_1.x/widget.js_2"
t_eq "$t_rc:$(grep -rl '^Environment=TEHAS_REPO=' "$etc")" "0:$etc/systemd/system/tehas-ad-$a.service"
t_eq "$(grep '^Environment=TEHAS_REPO=' "$etc/systemd/system/tehas-ad-$a.service")" "Environment=TEHAS_REPO=A_1.x/widget.js_2"
for bad in "acme widget/x" $'acme/wid\nget' "acme/'w'" 'acme/"w"' 'acme/$w' "acme/%w" "acme/w;x" 'acme/w\x' acme/w/x acme /w acme/ "" "ä/b"; do
  refused "LC_ALL=en_US.UTF-8 $bootstrap plugins alice --repo $(printf %q "$bad")" "--repo takes owner/name"
done

t_case "without --repo, a unit of root's that no one else writes gives its repository to the unit written again"
fresh
unit=$etc/systemd/system/tehas-ad-$a.service
t_run "$bootstrap plugins alice --repo acme/widget"
own "$unit" "0 0 644" && echo "# an older line" >>"$unit"
t_run "$bootstrap plugins alice"
t_eq "$t_rc:$(grep -c 'older line' "$unit"):$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:0:Environment=TEHAS_REPO=acme/widget"

t_case "without --repo and with no adapter host unit to read, the run is refused before any change"
fresh
t_run "$bootstrap plugins alice"
t_eq "$t_rc:$(changes)$(ls "$etc")" "1:"
t_contains "$t_out" "there is no adapter host unit $unit to take it from: run sudo ./bootstrap.sh plugins alice --repo <owner/name>"

t_case "without --repo, a unit not root's, or one its group or others could write, is not read"
for o in "1001 0 644:is not root's" "0 0 664:is writable by its group or others" "0 0 646:is writable by its group or others"; do
  fresh
  t_run "$bootstrap plugins alice --repo acme/widget"
  own "$unit" "${o%%:*}"
  refused "$bootstrap plugins alice" "$unit ${o#*:}: run sudo"
done

t_case "without --repo, a unit with no one TEHAS_REPO line of the shape owner/name gives none"
for bad in "s|=acme/widget|=acme/w%x|:is not owner/name" "s|=acme/widget|=acme/w/x|:is not owner/name" \
  "/TEHAS_REPO=/d:does not carry one" "/TEHAS_REPO=/p:does not carry one"; do
  fresh
  t_run "$bootstrap plugins alice --repo acme/widget"
  sed -i "${bad%%:*}" "$unit"
  refused "$bootstrap plugins alice" "${bad#*:}"
done

t_case "a rule visudo does not accept is not installed"
fresh
t_stub visudo 'exit 1'
t_run "$bootstrap plugins alice --repo acme/widget"
stops "visudo does not accept the rule"
t_eq "$([ -e "$etc/sudoers.d/tehas-$a" ] && echo there)" ""
t_stub visudo "$visudo"

t_case "plugins must run as root, for a plain user that exists, and with the arguments it knows"
fresh
for args in "" "alice extra" "alice --move $a" "'bo ss'" "carol"; do
  t_run "$bootstrap plugins $args"
  t_eq "$t_rc:$(changes)" "$([ -z "$args" ] || [ "${args#alice }" != "$args" ] && echo 64 || echo 1):"
done
echo 1000 >"$db/uid"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "must run as root"

t_case "root checks the plugin part before it installs anything, and makes it after the slice"
fresh
t_stub apt-get
t_stub loginctl
t_stub uname 'echo x86_64'
# Docker on cgroup v1: the slice step writes nothing and the run goes on.
t_stub docker 'echo "cgroupfs 1"'
printf 'ID=ubuntu\nVERSION_ID="26.04"\n' >"$T/os-ubuntu"
T_ENV+=(BOOTSTRAP_OS_RELEASE="$T/os-ubuntu")
echo "tehas-ad-$a:x:500:500:someone else:/:/bin/sh" >>"$db/passwd"
t_run "$bootstrap root alice --root-only --repo acme/widget"
t_eq "$t_rc:$(t_calls apt-get)" "1:"
# What changed while the packages went in is checked again before the part is made.
fresh
t_stub apt-get "mkdir -p '$var/tehas' && echo '0 0 775' >'$db/own/$(printf %s "$var/tehas" | tr / %)'"
t_run "$bootstrap root alice --root-only --repo acme/widget"
t_eq "$t_rc" 1
t_contains "$(t_calls apt-get)" "install"
t_contains "$t_out" "$var/tehas must be root's"
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""
t_stub apt-get
fresh
t_run "$bootstrap root alice --root-only --move"
t_eq "$t_rc" 64
t_run "$bootstrap root alice --root-only --repo acme/widget"
t_contains "$t_out" "plugin part done for the instance $a"
t_contains "$(t_calls apt-get)" "install"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:Environment=TEHAS_REPO=acme/widget"
t_case "root goes on over a host with an instance, no adapter host unit and no known repository, twice in a row, and names the command that adds them; plugins asked by name and a call naming an upstream still stop"
upfresh
t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$([ -e "$unit" ] && echo there):$([ -e "$etc/systemd/system/tehas-ad-$a.service.d" ] && echo there):$(dropins alice):$(t_calls systemctl | grep ^enable)" "0:::0::$(printf '%s\n' "enable --now docker" "enable --now tehas-op-$a.socket tehas-op-$a.service")"
t_contains "$t_out" "so the adapter host unit and the callers' drop ins were left out and no call of this instance reaches the code host"
t_contains "$t_out" "run sudo ./bootstrap.sh plugins alice --repo <owner/name>"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$(t_calls systemctl)" "0:$(printf '%s\n' "enable --now docker" "show tehas-op-$a.socket -p NeedDaemonReload" "show tehas-op-$a.service -p NeedDaemonReload" "is-enabled --quiet tehas-op-$a.socket" "is-enabled --quiet tehas-op-$a.service" "is-enabled --quiet tehas-af-$a.timer")"
before=$(state) && rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --upstream direct"
t_eq "$t_rc:$(changes):$(state)" "1::$before" && t_contains "$t_out" "there is no adapter host unit $unit to take it from: run sudo ./bootstrap.sh plugins alice --repo <owner/name>"
before=$(state) && rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only --upstream direct"
t_eq "$t_rc:$(changes):$(state):$(t_calls apt-get)" "1::$before:" && t_contains "$t_out" "there is no adapter host unit $unit"

t_case "the upstream options render the upstream, its quoted pins and both credentials on the adapter host's unit alone, beside 243"
upfresh
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(upl):$(grep -rl 'UPSTREAM\|LoadCredential' "$etc"/systemd/system | sort | paste -sd,)" "0:RestartPreventExitStatus=78 243
Environment=TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443
Environment=\"TEHAS_ADAPTER_UPSTREAM_SPKI=$P1 $P2\"
LoadCredential=upstream-cert:$c
LoadCredential=upstream-key:$k:$unit,$etc/systemd/system/tehas-ad-$a.service.d/zzzz-tehas.conf"
t_lacks "$t_out" "$k"
t_case "a run with no upstream option keeps the four lines byte for byte; --upstream direct takes them out"
before=$(cat "$unit")
own "$unit" "0 0 644" && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(cat "$unit"):$(changes)" "0:$before:"
t_run "$bootstrap plugins alice"
t_eq "$t_rc:$(cat "$unit")" "0:$before"
t_run "$bootstrap plugins alice --upstream direct"
t_eq "$t_rc:$(upl):$(t_calls systemctl | grep try-restart)" "0:RestartPreventExitStatus=78 243:try-restart tehas-ad-$a.service"
p4() { printf '%d.%d.%d.%d/%d' "$1" "$2" "$3" "$4" "$5"; }; deny="IPAddressDeny=$(p4 127 0 0 0 8) ::1/128 $(p4 169 254 0 0 16) fe80::/10 $(p4 10 0 0 0 8) $(p4 172 16 0 0 12) $(p4 192 168 0 0 16) $(p4 100 64 0 0 10) $(p4 224 0 0 0 4) ff00::/8 ::ffff:0:0/96 ::ffff:0:0:0/96" # the prefixes from numbers, as the generic lint's rule asks
upfresh; t_run "$bootstrap plugins alice --repo acme/widget --upstream direct"; t_eq "$t_rc:$(upl):$(grep '^IPAddressDeny=' "$unit")" "0:RestartPreventExitStatus=78 243:$deny" # a_direct_unit_denies_the_refused_ranges
before=$(cat "$unit"); t_run "$bootstrap plugins alice --repo acme/widget"; t_eq "$t_rc:$(cat "$unit")" "0:$before"; t_run "$bootstrap plugins alice --repo acme/widget $up"; t_eq "$(grep -c '^IPAddressDeny=' "$unit")" "0"
t_case "the callers' drop ins and the person's socket file come wherever the adapter host's unit stands, upstream named or none, and a run that leaves the unit out takes them out; the fetch-only timer comes only with an upstream, and a run that names none takes it out; the operator that runs plugins is not affected"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(dropins alice):$(grep -c '^ExecStart=.*tehas-operator' "$etc/systemd/system/tehas-op-$a.service"):$(grep -c "tehas-af-$a.timer" "$db/enabled" || :)" "0:4:there:1:0"
t_run "$bootstrap plugins alice --repo acme/widget --upstream direct"
t_eq "$(dropins alice):$(t_calls systemctl | grep -c disable || :)" "4:there:0"
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(dropins alice):$(grep -c 'bootstrap: removed the drop ins' <<<"$t_out")" "0:4:there:0"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$(dropins alice):$(tail -n 1 "$T/alice/.config/tehas/adapter-sock.env"):$(grep -c "tehas-af-$a.timer" "$db/enabled" || :)" "4:there:TEHAS_ADAPTER_SOCK_DIR=$var/tehas/$a/sock:1"
t_run "$bootstrap plugins alice --upstream direct"
t_eq "$t_rc:$(dropins alice):$(grep -c 'bootstrap: removed the drop ins' <<<"$t_out"):$(t_calls systemctl | grep disable)" "0:4:there:0:disable --now tehas-af-$a.timer"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice $up"
t_eq "$t_rc:$(dropins alice):$(t_calls systemctl | grep ^enable)" "0:4:there:enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service tehas-af-$a.timer"
t_case "the upgrade of a factory that stood alone since 2.1 gets the drop ins from the repository its installed unit carries, and hears the group word"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
rm -rf "$T/alice/.config/systemd/user" "$T/alice/.config/tehas/adapter-sock.env" && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice"
t_eq "$t_rc:$(dropins alice):$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:4:there:Environment=TEHAS_REPO=acme/widget"
t_contains "$t_out" "only once alice's user manager has the group tehas-$a"
t_case "an upstream option twice, direct with another, an address without the other three, or one of them without --upstream is usage"
upfresh
n="needs --upstream-spki, --upstream-cert and --upstream-cert-key" g="go with --upstream <https address>"
for args in "--upstream direct --upstream direct|usage:" "--upstream direct --upstream-cert $c|takes no other upstream option" "$up --upstream-cert-key $k|usage:" "--upstream-spki $P1|$g" "--upstream-cert $c|$g" "--upstream-cert-key $k|$g" "${up% --upstream-cert-key*}|$n" "${up/--upstream-cert $c /}|$n" "--upstream https://a.org --upstream-cert $c --upstream-cert-key $k|$n"; do
  rc_refused 64 "$bootstrap plugins alice --repo acme/widget ${args%|*}" "${args#*|}"
done
t_case "a value out of its form is usage, with the rule's reason; a path with a newline or %h too"
upargs() { local u=https://a.org s=$P1 cc=$c kk=$k; case $1 in --upstream) u=$2 ;; --upstream-spki) s=$2 ;; --upstream-cert) cc=$2 ;; *) kk=$2 ;; esac; printf -- '--upstream %q --upstream-spki %q --upstream-cert %q --upstream-cert-key %q' "$u" "$s" "$cc" "$kk"; } # <option> <value>: the four, that one replaced
for bad in "--upstream:http://a.org:expected direct" "--upstream:https://A.org" "--upstream:https://192.0.2.1" "--upstream:https://a.0x1f" "--upstream:https://a.org/" "--upstream:https://a.org:0" "--upstream:https://a.org:65536" "--upstream:https://-a.org" "--upstream-spki:${P1^^}:expected one or two different sha256 pins" "--upstream-spki:$P1 $P1" "--upstream-spki:$P1  $P2" "--upstream-spki:$P1 $P2 $P1"; do
  o=${bad%%:*} v=${bad#*:} && v=${v%:expected*} && o=${o#--}
  rc_refused 64 "$bootstrap plugins alice --repo acme/widget $(upargs "--$o" "$v")" "--$o takes "
done
t_contains "$t_out" "expected one or two different sha256 pins of the upstream's server key, 64 lower case hex characters each, separated by one space"
rc_refused 64 "$bootstrap plugins alice --repo acme/widget $(upargs --upstream http://a.org)" "expected direct, or an https address of a lower case host name and an optional port, with nothing after them and no IP address"
for o in --upstream-cert --upstream-cert-key; do
  for p in / //a /a/ "/a b" /a/../b /a..b srv/a $'/a\nb' /srv/%h/c.pem '/srv/$x' ""; do
    rc_refused 64 "$bootstrap plugins alice --repo acme/widget $(upargs "$o" "$p")" "$o takes an absolute path of ASCII letters, digits, dots, dashes and underscores, with no .. and no empty part: expected an absolute path"
  done
  rc_refused 78 "$bootstrap plugins alice --repo acme/widget $(upargs "$o" /srv/tehas/client.pem)" "/srv/tehas/client.pem"
done
t_case "a cert or key source root cannot load, one another account could change, or a key its group or others may use, gives 78 and changes nothing"
for bad in "missing:is not there" "dir:is not a regular file" "unread:root cannot read it" "user:$k is not root's" "parent:$T/up/alice is writable by its group or others" "other:$c is writable by its group or others" "group:$k has mode 640" "others:$k has mode 604" "link:$T/lk is not root's"; do
  upfresh
  case ${bad%%:*} in
    missing) rm "$k" ;; dir) rm "$k" && mkdir "$k" ;; unread) chmod 000 "$k" ;; user) own "$k" "1001 1001 600" ;;
    parent) own "$T/up/alice" "0 0 770" ;; other) own "$c" "0 0 646" ;; link) mkdir -p "$T/lk" && mv "$k" "$T/lk/k" && ln -s "$T/lk/k" "$k" && own "$T/lk" "1001 1001 700" && own "$T/lk/k" "0 0 600" ;;
    group) own "$k" "0 0 640" ;; others) own "$k" "0 0 604" ;;
  esac
  rc_refused 78 "$bootstrap plugins alice --repo acme/widget $up" "${bad#*:}"
done
own "$T/lk" "0 0 700"
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(grep '^LoadCredential=upstream-key:' "$unit")" "0:LoadCredential=upstream-key:$k"
t_case "a source through a link or a directory another account owns or may write, at any hop, gives 78; a chain of root's alone passes"
hops() { mkdir -p "$T/uh" "$T/uf" && mv "$1" "$T/uf/${1##*/}" && own "$T/uf/${1##*/}" "$(owner "$1")" && ln -s "../uf/${1##*/}" "$T/uh/${1##*/}" && ln -s "$T/uh/${1##*/}" "$1"; } # <source>: a link to a relative link in $T/uh to the file in $T/uf
for s in "$c" "$k"; do
  for bad in "mid:$T/uh/${s##*/} is not root's" "dir:$T/uh is not root's" "open:$T/uh is writable by its group or others" "through:$T/ud/${s##*/} is not root's"; do
    upfresh
    hops "$s"
    case ${bad%%:*} in
      mid) own "$T/uh/${s##*/}" "1001 1001 777" ;; dir) own "$T/uh" "1001 1001 755" ;; open) own "$T/uh" "0 0 777" ;;
      through) mv "$T/up/alice" "$T/ud" && ln -s "$T/ud" "$T/up/alice" && own "$T/ud/${k##*/}" "0 0 600" && own "$T/ud/${s##*/}" "1001 1001 777" ;;
    esac
    rc_refused 78 "$bootstrap plugins alice --repo acme/widget $up" "${bad#*:}"
  done
done
upfresh
hops "$c"
hops "$k"
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(upl | tail -n 2)" "0:$(printf '%s\n' "LoadCredential=upstream-cert:$c" "LoadCredential=upstream-key:$k")"
t_case "root takes the upstream options to its plugin part, and refuses a bad source before it installs anything"
upfresh
own "$c" "1001 1001 644"
rc_refused 78 "$bootstrap root alice --root-only --repo acme/widget $up" "$c is not root's"
t_eq "$(t_calls apt-get)" ""
own "$c" "0 0 644"
t_run "$bootstrap root alice --root-only --repo acme/widget $up"
t_eq "$t_rc:$(upl | tail -n 1)" "0:LoadCredential=upstream-key:$k"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only --upstream-spki $P1"
t_eq "$t_rc:$(t_calls apt-get)" "64:"

# A system container image writes a drop in for every service at each start:
# an empty LoadCredential= and opened fences. The unit's own drop in beats it,
# and the proof reads NoNewPrivs of the running process, for a host that only
# got its credentials back starts, answers and looks right without them.
drop() { echo "$etc/systemd/system/tehas-ad-$1.service.d/zzzz-tehas.conf"; }
# A main process <pid> of the unit, and its NoNewPrivs, as the kernel's status
# names it: the systemctl stub gives the pid from $db/pid, the proof reads the
# status from $T/proc.
nnp() { mkdir -p "$T/proc/$2" "$db/pid" && printf 'Name:\ttehas-adapter\nNoNewPrivs:\t%s\n' "$3" >"$T/proc/$2/status" && echo "$2" >"$db/pid/$1"; }

t_case "the_drop_in_sorts_after_the_images"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(ls "$etc/systemd/system/tehas-ad-$a.service.d")" "0:zzzz-tehas.conf"
t_eq "$(printf '%s\n' zzz-lxc-service.conf zzzz-tehas.conf | sort | paste -sd,)" "zzz-lxc-service.conf,zzzz-tehas.conf"

t_case "a_unit_for_a_container_says_its_credentials_and_fences_twice"
upfresh
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(env T="$T" "${T_ENV[@]}" bash -c "$bootstrap adapter-unit $a $T/srv/a acme/widget $up")" "0:$(cat "$unit")" # what install.sh compares with
t_eq "$(sed "1s|^# Written by bootstrap.sh for the instance $a .*|mark|" "$(drop "$a")")" "$(printf 'mark\n[Service]\nLoadCredential=upstream-cert:%s\nLoadCredential=upstream-key:%s\nNoNewPrivileges=yes\nProtectProc=invisible\nProtectKernelTunables=yes\nProtectControlGroups=yes' "$c" "$k")"
fences() { grep -E '^(LoadCredential=upstream-|NoNewPrivileges=|ProtectProc=|ProtectKernelTunables=|ProtectControlGroups=)' -- "$1" | sort; }
t_eq "$(fences "$(drop "$a")")" "$(fences "$unit")"
t_eq "$(fences "$unit" | wc -l)" 6
# No upstream: the drop in takes the two credential lines out with the unit's
# and keeps the four protections: on a plain host it says what the unit says.
t_run "$bootstrap plugins alice --upstream direct"
t_eq "$t_rc:$(grep -c '^LoadCredential=' "$(drop "$a")"):$(grep -c '^LoadCredential=' "$unit"):$(grep -cE '^(NoNewPrivileges=yes|ProtectProc=invisible|ProtectKernelTunables=yes|ProtectControlGroups=yes)$' "$(drop "$a")"):$(grep -cE '^(NoNewPrivileges=yes|ProtectProc=invisible|ProtectKernelTunables=yes|ProtectControlGroups=yes)$' "$unit")" "0:0:0:4:4"

t_case "an_agent_with_new_privileges_fails_the_check"
fresh
t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc" 0 # no main process at all: the proof waits for install.sh's program
# <what a wait between two looks does>|<changes, status and looks>|<words>: 4321 starts at 0, and 4322 is the next process.
for how in ':|1:99|its main process 4321 runs with NoNewPrivs 0' 'sed -i "s/0$/1/" "$T/proc/4321/status"|0:1|plugin part done' \
  'rm -rf "$T/proc/4321"|1:99|cannot read the status of its main process 4321' 'rm -rf "$T/proc/4321"; echo 4322 >"$T/db/pid/"*|0:1|plugin part done' \
  'echo 0 >"$T/db/pid/"*|1:99|its main process ended before NoNewPrivs 1 was seen' 'sed -i /NoNew/d "$T/proc/4321/status"|1:99|its main process 4321 has no NoNewPrivs line'; do
  nnp "tehas-ad-$a.service" 4322 1
  nnp "tehas-ad-$a.service" 4321 0
  t_stub sleep "${how%%|*}"
  rm -f "$T"/calls/*
  t_run "$bootstrap plugins alice --repo acme/widget"
  t_eq "$(changes)$t_rc:$(t_calls sleep | wc -l)" "$(cut -d'|' -f2 <<<"$how")"
  t_contains "$t_out" "${how##*|}"
done

t_case "the_first_run_on_a_host_upgraded_from_before_the_drop_in_stops_until_the_upstream_is_named_again"
upfresh
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc" 0
# The shape the older release left on an upgraded host: the unit carries the
# four upstream lines and there is no drop in beside it. The unit's own
# credential lines are not read, so a run naming no upstream cannot know the
# sources: it stops before any change, and the message names the run that
# names the upstream again and so writes the drop in.
rm -rf "$etc/systemd/system/tehas-ad-$a.service.d"
rc_refused 1 "$bootstrap plugins alice --repo acme/widget" "$unit and $(drop "$a") do not carry the four upstream lines bootstrap.sh writes, so its upstream is not kept"
t_contains "$t_out" "run sudo ./bootstrap.sh plugins <user> with --upstream and the instance's upstream settings, or --upstream direct; nothing was changed"
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(ls "$etc/systemd/system/tehas-ad-$a.service.d")" "0:zzzz-tehas.conf"
t_eq "$(fences "$(drop "$a")")" "$(fences "$unit")"

t_done
