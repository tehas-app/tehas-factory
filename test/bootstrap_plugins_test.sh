#!/usr/bin/env bash
# Tests for bootstrap.sh's plugin part: the system users, the directories, the
# units and the rule of each instance (plugin spec 10.5), against stubs that
# keep the accounts, the groups and the owners of files in scratch files.
# shellcheck disable=SC2016,SC2030,SC2031,SC2329  # stub bodies are expanded when the stub runs, and a side runs a function with a $T of its own
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

bootstrap="$T_ROOT/bootstrap.sh"

# The accounts and groups in /etc-shaped files; the owner and mode of a path
# in $db/own, one file a path, "<uid> <gid> <mode>", root's 755 when none.
t_stub id 'case "$*" in -u) cat "$T/db/uid" ;; -un) echo alice ;; *) grep -q "^$1:" "$T/db/passwd" ;; esac'
t_stub getent 'line=$(grep "^$2:" "$T/db/$1") || exit 2; printf "%s\n" "$line"'
t_stub groupadd 'n=$(($(wc -l <"$T/db/group") + 900)); echo "${!#}:x:$n:" >>"$T/db/group"'
t_stub useradd 'n=$(($(wc -l <"$T/db/group") + 900)); c=""; while [ $# -gt 1 ]; do [ "$1" != --comment ] || c=$2; shift; done
echo "$1:x:$n:$n:$c:/nonexistent:/usr/sbin/nologin" >>"$T/db/passwd"; echo "$1:x:$n:" >>"$T/db/group"'
t_stub gpasswd '[ -n "$2" ] && awk -F: -v OFS=: -v c=, -v e= -v u="$2" -v g="$3" "\$1 == g { n = split(\$4, m, c); \$4 = e; for (i = 1; i <= n; i++) if (m[i] != u) \$4 = \$4 (\$4 == e ? e : c) m[i] } 1" "$T/db/group" >"$T/db/g" && mv "$T/db/g" "$T/db/group"'
t_stub usermod 'sed -i -e "/^$2:/{s/:\$/:$3/;t" -e "s/\$/,$3/}" "$T/db/group"'
t_stub runuser '[ "$1" != -l ] || exit 0; u=""; while [ "$1" != -- ]; do [ "$1" != -u ] || u=$2; shift; done; shift; case ${T_HOW:-} in "fail-$u") exit 0 ;; "hang-$u") exec setsid sh -c "sleep 45 & exec sleep 20" ;; esac; case "$*" in *tehas-adapter.conf*) [ "$(readlink /proc/$$/fd/0)" = /dev/null ] || touch "$T/stdin-$u" ;; esac; T_AS=$u exec "$@"' # runuser runs as the user it names, ends at once with no output or hangs in a new session as T_HOW says, and notes a drop in call without /dev/null; timeout keeps bootstrap's own bound and cuts only the hanging user's runuser off at 3s, noting the group's members before that call starts, so a slow host is not taken for a hang.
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
# The system manager keeps the enabled units in $db/enabled, and counts a unit's starts in $db/start, its InvocationID. An enable fails while $T/enable-fails is there; one that names a unit enables all, and that unit does not start, nor does a restart of it, and $db/no is what happens then. A start counts only once a case put the adapter's program there, or gave the unit an end: a condition skips it before.
# A unit named in $db/stale is one it has not read since its file changed, until a daemon-reload. One named in $db/refuse, by a line its drop in must not have, does not start: 226. A case gives a main process in $db/pid,
# says any other property in $db/show, and in $db/after what happens after an ask for a main process, in $db/on/<unit> what a start or a restart of that unit does.
t_stub systemctl 'of() { u=$1 f=$T/db/show/$1 p=0 no=""; [ ! -e "$T/db/pid/$u" ] || p=$(<"$T/db/pid/$u"); [ ! -e "$T/db/refuse/$u" ] || ! grep -qsf "$T/db/refuse/$u" "$T/etc/systemd/system/$u.d/zzzz-tehas.conf" || p=0 no=226; }; of "${2:-}"
fails() { [ ! -s "$T/enable-fails" ] || { [ ! -e "$T/db/no" ] || . "$T/db/no"; echo "Job for $(<"$T/enable-fails") failed because the control process exited with error code." >&2; exit 1; }; }
says() { v="" is=""; [ ! -e "$f.$1" ] || is=1 v=$(<"$f.$1"); [ "$v" != mute ] || return 1; case $is$1 in *MainPID) v=$p ;; *ExecMainStatus) v=${no:-${is:+$v}}; [ -n "$no$is" ] || v=0 ;; 1*) ;; Result) v=success ;; InvocationID) v=0; [ ! -e "$T/db/start/$u" ] || v=$(<"$T/db/start/$u") ;;
  NeedDaemonReload) v=no; ! grep -qsx "$u" "$T/db/stale" || v=yes ;; ActiveState) v=inactive; [ -z "$no" ] && [ ! -e "$f.ExecMainStatus" ] || v=failed; [ "$p" = 0 ] && ! [[ $u == *.socket ]] || v=active ;; *) v=yes ;; esac; }
case $1 in is-enabled) grep -qx "$3" "$T/db/enabled" 2>/dev/null ;; start) [ -z "$no" ] ;; try-restart) fails; shift; mkdir -p "$T/db/start"; for u in "$@"; do of "$u"; [ "$p" = 0 ] || { says InvocationID; echo $((v + 1)) >"$T/db/start/$u"; [ ! -e "$T/db/on/$u" ] || . "$T/db/on/$u"; }; done ;; daemon-reload) rm -f "$T/db/stale"
    [ "${T_HOW:-}" != plant ] || { mkdir -p "$T/bob/.config/systemd/user/tehas-mcp.service.d" && echo usersown >"$T/bob/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf"; } ;;
  show) all="$*" out=""; shift 2; while [ $# -gt 1 ]; do ! says "$2" || printf -v out "%s%s=%s\n" "$out" "$2" "$v"; shift 2; done; [ -n "$out" ] || exit 1; printf %s "$out"; case $all in *MainPID*) [ ! -e "$T/db/after" ] || . "$T/db/after" ;; esac ;;
  enable) [ ! -e "$T/enable-fails" ] || [ -s "$T/enable-fails" ] || exit 1; shift 2; printf "%s\n" "$@" >>"$T/db/enabled"; mkdir -p "$T/db/start"; for u in "$@"; do of "$u"; [ "$p" != 0 ] || { says InvocationID; { [ -z "$no" ] && [ ! -e "$f.ExecMainStatus" ] && [ ! -x "$T/alice/tehas/libexec/tehas-adapter" ]; } || echo $((v + 1)) >"$T/db/start/$u"; [ ! -e "$T/db/on/$u" ] || . "$T/db/on/$u"; }; done; fails ;;
  disable) shift 2; for u in "$@"; do [ -f "$T/db/enabled" ] && { grep -vx "$u" "$T/db/enabled" >"$T/db/e"; mv "$T/db/e" "$T/db/enabled"; }; done ;;
esac'

t_stub systemd-detect-virt 'exit 1' # a plain host, whatever this machine is
fresh() { # a host with alice and bob, no records and nothing of the plugin part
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
changes() { for c in useradd groupadd usermod gpasswd chown chmod visudo; do t_calls "$c"; done; t_calls systemctl | grep -v '^is-enabled \|^show \|^reset-failed '; }
# A run that stops, and says <words>: refused stops before any change.
stops() { t_eq "$t_rc" 1; t_contains "$t_out" "$1"; }
refused() { before=$(state) && rm -f "$T"/calls/* && t_run "$1"; t_eq "$t_rc:$(changes):$(state)" "1::$before"; t_contains "$t_out" "$2"; }

# The paths of the host in $T, the ids of its two instances, and the upstream, whose sources are root's in the stat stub's table unless a case says otherwise.
P1=$(printf 'a%.0s' {1..64}) P2=$(printf 'b%.0s' {1..64})
tree() {
  etc=$T/etc var=$T/var/lib db=$T/db c=$T/up/alice/cert.pem k=$T/up/alice/key.pem
  T_ENV=(BOOTSTRAP_ETC="$etc" BOOTSTRAP_VAR="$var" BOOTSTRAP_PROC="$T/proc" PATH="$T/bin:/usr/bin:/bin")
  a=$(id_of "$T/srv/a") b=$(id_of "$T/srv/a-3p") && ad=tehas-ad-$a.service op=tehas-op-$a.service sock=tehas-op-$a.socket
  up="--upstream https://adapter.example.org:8443 --upstream-spki '$P1 $P2' --upstream-cert $c --upstream-cert-key $k"
}
tree
# side <function> [<argument>]: a part of a case, with a host of its own in $T/side<n> and the stubs as they are now, beside the others: a proof that fails makes 100 looks and more.
sides=0
side() {
  local from=$T to=$T/side$sides
  sides=$((sides + 1)) && mkdir -p "$to/calls" "$to/home" "$to/tmp" && cp -R "$from/bin" "$from/deny" "$to/" || return 1
  (
    T=$to t_failed=0 && sed -i "s|$from/|$T/|g" "$T"/bin/* "$T"/deny/* && tree || exit 1
    "$@"
    t_denied && echo "$t_failed" >"$T/failed"
  ) >"$to.log" 2>&1 &
}
sides_end() { # what each side said, and its failures; one that did not come to its end is one
  wait
  for ((n = 0; n < sides; n++)); do cat "$T/side$n.log"; t_failed=$((t_failed + $(cat "$T/side$n/failed" || echo 1))); done >&2
}
upfresh() { chmod -R u+rwx "$T/up" 2>/dev/null; rm -rf "$T/up" "$T/ud" "$T/uh" "$T/uf"; fresh; mkdir -p "$T/up/alice" && echo c >"$c" && echo k >"$k" && own "$c" "0 0 644" && own "$k" "0 0 600"; }
upl() { grep '^RestartPrevent\|UPSTREAM\|^LoadCredential' "$unit"; }
rc_refused() { before=$(state) && rm -f "$T"/calls/* && t_run "$2"; t_eq "$t_rc:$(changes):$(state)" "$1::$before"; t_contains "$t_out" "$3"; } # <rc> <command> <words>
# What the adapter host's callers were given: "<count of drop ins>:<there>" of the person's socket file, empty when it
# is gone. Both come wherever the adapter host's unit stands, upstream named or none, and go only when it does not.
dropins() { printf '%s:%s' "$(find "$T/$1/.config/systemd/user" -name tehas-adapter.conf 2>/dev/null | wc -l)" "$([ -e "$T/$1/.config/tehas/adapter-sock.env" ] && echo there)"; }

t_case "plugins makes the users, the group, the directories, the units and the rule of an instance"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up"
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
t_eq "$(cd "$etc/systemd/system" && echo *)" "tehas-ad-$a.service tehas-ad-$a.service.d tehas-af-$a.service tehas-af-$a.service.d tehas-af-$a.timer tehas-op-$a.service tehas-op-$a.service.d tehas-op-$a.socket"
unit=$etc/systemd/system/tehas-ad-$a.service
t_contains "$(cat "$unit")" "User=tehas-ad-$a"
t_eq "$(grep '^Restart' "$unit")" $'Restart=on-failure\nRestartPreventExitStatus=78 243'
# Every folder the host binds in, of the five caller sockets and of the server's own, is named writable
# by its unit: with ProtectSystem=strict a bind into a read-only one stops the host (tehas-app/tehas-factory#5606).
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
t_eq "$(grep '^RestartPreventExitStatus=' "$opu")" "RestartPreventExitStatus=77 78"
t_eq "$(grep '^StartLimit' "$opu")" $'StartLimitIntervalSec=300\nStartLimitBurst=5'
# The door reads asks at the instance's cap, so the unit carries it: the default of the setting, rendered in, when the instance names none.
t_eq "$(grep '^Environment=TEHAS_PLUGIN_COMPONENT_MAX=' "$opu")" "Environment=TEHAS_PLUGIN_COMPONENT_MAX=33554432"
t_contains "$(cat "$etc/systemd/system/tehas-af-$a.service")" "ReadOnlyPaths=$var/tehas/$a/fetch"
for u in tehas-dispatch.service tehas-cycle@.service tehas-mcp.service tehas-plugin-gate.service; do t_eq "$(sed "1s/^# Written by bootstrap.sh for the instance $a .*/mark/" "$T/alice/.config/systemd/user/$u.d/tehas-adapter.conf")" "$(printf 'mark\n[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=%s' "$(sed -n 's|^ReadWritePaths=\(.*/sock\)$|\1|p' "$unit")")"; done
t_contains "$t_out" "alice's dispatcher, cycles, MCP server and plugin gate reach the adapter host only once alice's user manager has the group tehas-$a, after a reboot or with no program of alice's left running and a new login, and after a daemon-reload of alice's user manager and a restart of those units"
# The person's file beside the credential file carries the same socket directory, marked the same way:
# host/env.sh exports from it, so alice's own commands reach the adapter host the way her units do.
t_eq "$(sed "1s/^# Written by bootstrap.sh for the instance $a .*/mark/" "$T/alice/.config/tehas/adapter-sock.env")" "$(printf 'mark\nTEHAS_ADAPTER_SOCK_DIR=%s' "$(sed -n 's|^ReadWritePaths=\(.*/sock\)$|\1|p' "$unit")")"
# The adapter host's units carry the login uid: their ProtectHome and InaccessiblePaths hide the instance
# directory the host could otherwise take it from, so the render is where the host learns its callers.
t_eq "$(grep '^Environment=TEHAS_ADAPTER_LOGIN_UID=' "$unit")" "Environment=TEHAS_ADAPTER_LOGIN_UID=1001"
t_eq "$(grep '^Environment=TEHAS_ADAPTER_LOGIN_UID=' "$etc/systemd/system/tehas-af-$a.service")" "Environment=TEHAS_ADAPTER_LOGIN_UID=1001"
# A home outside /home and /root is emptied by a tmpfs of its own, whichever $T is in.
t_eq "$(eval "$(sed -n '/^repo_shaped()/,/^}/p;/^plugin_unit_text()/,/^}/p' "$bootstrap")"; for h in /home/al /root /root/al /srv/al /homes/al /rooted; do plugin_var=/v plugin_unit_text "$T_ROOT/host/plugins/tehas-ad.service" i i al "$h" 1000 a/b | grep '^TemporaryFileSystem=\|@[A-Z]'; done)" "$(printf 'TemporaryFileSystem=%s:ro\n' /srv/al /homes/al /rooted)"
t_lacks "$(cat "$etc"/systemd/system/*.service "$etc"/systemd/system/*.socket "$etc"/systemd/system/*.timer "$etc"/systemd/system/*.service.d/* | grep -vx 'Before=user@1001\.service')" "@"
t_eq "$(grep -v '^#' "$etc/sudoers.d/tehas-$a")" "$(printf '%s\n' "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-ad-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-op-$a.service" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-af-$a.service")"
t_eq "$(t_calls systemctl | grep -v '^show ')" "$(printf '%s\n' "daemon-reload" "reset-failed tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service tehas-af-$a.timer" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service tehas-af-$a.timer")"
t_contains "$t_out" "plugin part done for the instance $a"
t_eq "$(t_calls runuser | grep "^-u " | cut -d' ' -f1-6 | paste -sd,)" "-u alice -- sh -c if,-u alice -- test -O $T/srv/a,-u alice -- sh -c for,-u alice -- sh -c umask,-u alice -- sh -c if" # the pointer, the owner of the instance directory, the drop ins' check and write, the switch: as alice

t_case "plugins run again changes nothing"
before=$(state) && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes):$(state)" "0::$before"
t_eq "$(t_calls systemctl)" "$(for u in ad.service op.socket op.service af.timer af.service; do echo "show tehas-${u/./-$a.} -p NeedDaemonReload"; case $u in ad.* | op.service) echo "show tehas-${u/./-$a.} -p MainPID" ;; esac; done
  for u in ad.service op.socket op.service af.timer; do echo "is-enabled --quiet tehas-${u/./-$a.}"; done; for u in ad.service op.socket op.service af.timer; do echo "show tehas-${u/./-$a.} -p ActiveState"; [ "${u#*.}" != service ] || echo "show tehas-${u/./-$a.} -p MainPID -p ExecMainStatus -p Result -p ActiveState -p InvocationID"; done
  for u in ad op; do printf '%s\n' "show tehas-$u-$a.service -p MainPID -p ExecMainStatus -p Result -p ActiveState -p InvocationID"; done)"
t_eq "$(own "$var/tehas/$a/view" "1001 $(gid "tehas-op-$a") 750"; t_run "$bootstrap plugins alice --repo acme/widget"; mend="$t_rc $(owner "$var/tehas/$a/view")"; own "$var/tehas/$a/view" "1001 $(gid "tehas-op-$a") 6750"; t_run "$bootstrap plugins alice --repo acme/widget"; echo "$mend $t_rc $(owner "$var/tehas/$a/view")")" "0 1001 $(gid "tehas-op-$a") 2750 0 1001 $(gid "tehas-op-$a") 2750" # an intact view left at 750 by an older release, and one with a stray setuid bit, both end at the setgid mode

t_case "a unit left not enabled, by a failed enable or by hand, is enabled on the next run"
fresh && touch "$T/enable-fails"
t_run "$bootstrap plugins alice --repo acme/widget" && stops "could not enable tehas-ad-$a.service of the instance $a: "
rm -f "$T/enable-fails" "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service")"
sed -i "/^tehas-op-$a.service\$/d" "$db/enabled"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service")"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$(changes)" ""

t_case "the door's unit carries --component-max, keeps it on the next run, and refuses one out of its form"
fresh && rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget --component-max 16777216"
t_eq "$(grep '^Environment=TEHAS_PLUGIN_COMPONENT_MAX=' "$etc/systemd/system/tehas-op-$a.service")" "Environment=TEHAS_PLUGIN_COMPONENT_MAX=16777216"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:" # the cap kept from the installed unit: the door reads at the one number
t_run "$bootstrap plugins alice --repo acme/widget --component-max 1048577" && stops "component-max takes 1048577"

t_case "a unit whose text changed is written again and restarted if it runs, and no other is"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
echo "# an older line" >>"$etc/systemd/system/tehas-op-$a.service"
echo "# an older line" >>"$etc/systemd/system/tehas-af-$a.timer"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service" "try-restart tehas-af-$a.timer tehas-op-$a.service")"
t_lacks "$(cat "$etc/systemd/system/tehas-op-$a.service")" "an older line"

t_case "a unit the system manager has not read since its text changed is read and restarted"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
# A daemon-reload that failed after the text was written leaves it so.
echo "tehas-op-$a.service" >"$db/stale"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(changes)" "0:$(printf '%s\n' "daemon-reload" "enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service" "try-restart tehas-op-$a.service")"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$(changes)" ""

t_case "the runner of the instance's units runs only its four verbs, and only on the instance's own units"
fresh && t_run '. <(sed -n "/^plugin_unit_names=/p;/^plugin_units_do()/,/^}/p" "$T_ROOT/bootstrap.sh"); plug_id='"$a"' o=tehas-op-'"$a"'.service
plugin_units_do try-restart tehas-af-'"$a"'.service tehas-af-'"$a"'.timer "$o" tehas-ad-'"$a"'.service && plugin_units_do enable --now "$o" && plugin_units_do is-enabled --quiet "$o" || exit 1
for ask in daemon-reload "enable $o" "stop $o" "disable $o" "is-enabled $o" try-restart "is-enabled --quiet" "disable --now ssh.service" "disable --now tehas-op-'"$b"'.service" "try-restart $o ssh.service" "enable --now tehas-op-'"$b"'.service" "try-restart tehas-op-'"$a"'.path"; do ! plugin_units_do $ask || exit 1; done; for plug_id in "*" "" "'"$a"'*" "x'"$a"'"; do ! plugin_units_do try-restart "tehas-ad-$plug_id.service" || exit 1; done'
t_eq "$t_rc:$(t_calls systemctl)" "0:try-restart tehas-af-$a.service tehas-af-$a.timer tehas-op-$a.service tehas-ad-$a.service
enable --now tehas-op-$a.service
is-enabled --quiet tehas-op-$a.service"

t_case "two instances in either order, each twice, keep a user, group, unit and owner of their own"
for order in "alice bob" "bob alice"; do
  fresh
  for login in $order $order; do
    t_run "$bootstrap plugins $login --repo acme/widget" && t_eq "$t_rc" 0
  done
  first=$(state)
  for login in $order; do t_run "$bootstrap plugins $login --repo acme/widget"; done
  t_eq "$(state)" "$first"
  t_eq "$(cut -d: -f1 "$db/passwd" | sort | uniq -d)" ""
  t_eq "$(cut -d: -f1,3 "$db/group" | sort -t: -k2 | cut -d: -f2 | uniq -d)" ""
  t_eq "$(getent_db group "tehas-$b" 4)" bob
  t_eq "$(owner "$var/tehas/$b/view")" "1002 $(gid "tehas-op-$b") 2750"
  t_eq "$(find "$etc/systemd/system" -type f | wc -l)" 16 # five units and three drop ins, of each instance
  t_eq "$(cat "$etc/tehas/instances/$b"; grep -h '^Before=' "$etc/systemd/system/tehas-ad-$a.service" "$etc/systemd/system/tehas-ad-$b.service")" "$T/srv/a-3p"$'\nBefore=user@1001.service\nBefore=user@1002.service' # each before its own user's manager
done

t_case "a user of a name of the set made otherwise stops the run before any change"
fresh && echo "tehas-op-$a:x:500:500:someone else:/home/x:/bin/bash" >>"$db/passwd"
echo "tehas-op-$a:x:500:" >>"$db/group"
refused "$bootstrap plugins alice --repo acme/widget" "the account tehas-op-$a is there and is not the op user of the instance $a"

t_case "a group of the instance's name made before its record stops the run"
fresh && echo "tehas-$a:x:600:" >>"$db/group"
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "1:"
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
fresh && long=$T/srv/$(printf 'x%.0s' {1..40})
mkdir -p "$long" && own "$long" "1001 1001 700"
# Named with a slash at the end, which the record leaves out.
instance alice "$long/" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc" 0
l=$(id_of "$long")
t_eq "$(grep -c "^tehas-..-$l:" "$db/passwd")" 2
t_eq "${#l}:$(getent_db passwd "tehas-ad-$l" 1 | wc -L)" "8:17"
t_eq "$(cat "$etc/tehas/instances/$l")" "$long"

t_case "a moved directory is refused until --move registers it again, and keeps its id"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
mv "$T/srv/a" "$T/srv/moved" && instance alice "$T/srv/moved" && own "$T/srv/moved" "1001 1001 755" && refused "$bootstrap plugins alice --repo acme/widget" "--move $a $T/srv/moved"
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved" && t_eq "$t_rc:$(cat "$etc/tehas/instances/$a")" "0:$T/srv/moved"
t_eq "$(ls "$etc/tehas/instances")" "$a"
t_contains "$(cat "$etc/systemd/system/tehas-ad-$a.service")" " -$T/srv/moved"
t_eq "$(t_calls useradd)$(t_calls groupadd)" ""

t_case "a --move that a later check stops leaves the record as it was"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
mv "$T/srv/a" "$T/srv/moved" && instance alice "$T/srv/moved" && own "$T/srv/moved" "1001 1001 755" && own "$var/tehas" "0 0 775"
before=$(state)
t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "$var/tehas must be root's"
t_lacks "$t_out" "is at $T/srv/moved now"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"
t_eq "$(state)" "$before"
# A directory that is not the user's, or not its instance, is no move of it.
own "$var/tehas" "0 0 755" && own "$T/srv/moved" "1002 1002 755" && t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "$T/srv/moved is not alice's"
own "$T/srv/moved" "1001 1001 755" && instance alice "$T/srv/a-3p" && t_run "$bootstrap plugins alice --repo acme/widget --move $a $T/srv/moved"
stops "the instance directory of alice is $T/srv/a-3p"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"

t_case "an instance directory the login user does not own gets no record, and no other user's"
fresh && own "$T/srv/a" "1002 1002 755" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "1:"
t_contains "$t_out" "$T/srv/a is not alice's"
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""
# bob's pointer names alice's recorded instance: nothing of it becomes bob's.
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
instance bob "$T/srv/a"
refused "$bootstrap plugins bob --repo acme/widget" "$T/srv/a is not bob's"

t_case "an instance whose directory is gone is taken only by the user its rule or its view names"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
instance bob "$T/srv/a"
for gone in "$T/srv/a" "$var/tehas/$a/view"; do
  rm -rf "$gone"
  refused "$bootstrap plugins bob --repo acme/widget" "$T/srv/a is gone, and neither the rule nor the view of the instance $a is bob's, so it is not the instance of bob. If that instance is gone for good, clear it as host/docs/bootstrap.md gives"
done
# alice keeps it by her rule, then by her view once the rule is gone, and by neither once both are.
for gone in "" "$etc/sudoers.d/tehas-$a" "$var/tehas/$a/view"; do
  [ -z "$gone" ] || rm -rf "$gone"
  t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc" "$([ "$gone" = "$var/tehas/$a/view" ] && echo 1 || echo 0)"
  rm -f "$etc/sudoers.d/tehas-$a"
done

t_case "an instance whose directory and view are gone is not taken by a user who makes the directory again; a user who leaves it cannot stop the move"
for how in "fail-alice:0:bob:bob:1:tehas-cycle@,tehas-dispatch,tehas-mcp,tehas-plugin-gate:0:1:4:0::" "hang-alice:0:bob:bob:1:tehas-cycle@,tehas-dispatch,tehas-mcp,tehas-plugin-gate:0:1:4:0::members:" "plant:1:bob:bob:1:tehas-cycle@,tehas-mcp:1:2:3:1::" ":0:bob:bob:1:tehas-cycle@,tehas-mcp:1:2:4:0::"; do
  upfresh
  t_run "$bootstrap plugins alice --repo acme/widget $up"
  rm -rf "$T/srv/a" "$var/tehas/$a/view" && mkdir "$T/srv/a" && own "$T/srv/a" "1002 1002 755" && instance bob "$T/srv/a"
  refused "$bootstrap plugins bob --repo acme/widget" "remove the rule $etc/sudoers.d/tehas-$a; remove tehas-adapter.conf from tehas-dispatch.service.d tehas-cycle@.service.d tehas-mcp.service.d tehas-plugin-gate.service.d under ~/.config/systemd/user of the user it was made for, as that user, then a daemon-reload of that user's user manager; stop and remove the units tehas-ad-$a.service, tehas-af-$a.service, tehas-af-$a.timer, tehas-op-$a.socket and tehas-op-$a.service, and the folder <unit>.d of each service; remove $var/tehas/$a; take every member out of the group tehas-$a (gpasswd -M '' tehas-$a); remove the users tehas-ad-$a and tehas-op-$a; end every program that holds the group, by loginctl terminate-user and the cron and at jobs of each user that was in it, or reboot, and remove each set group ID file of the group; keep the group tehas-$a, with no members, since a freed group id is handed to the next group made; then remove the record $etc/tehas/instances/$a. With the group kept, $T/srv/a is refused as a new instance: to use it again, rename the group, groupmod -n tehas-$a-gone tehas-$a, which keeps its id taken, then run this again; or make the instance at another path"
  mkdir "$var/tehas/$a/view" && own "$var/tehas/$a/view" "1002 $(gid "tehas-op-$a") 750" && sed -i "/^tehas-$a:/s/\$/,,*/" "$db/group" && sed -i 1d "$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf" && sed -i "1s/instance $a /instance $b /" "$T/alice/.config/systemd/user/tehas-cycle@.service.d/tehas-adapter.conf" # Root gives bob the directory and a view: alice, an empty member and a member named * leave the group; alice's runuser fails or hangs, its new session holding stdout and stderr, and the run with its capture still ends within 25s, or a drop in of bob's comes between plan and write.
  t_start
  t_run "cd $T && T_HOW=${how%%:*} \$(PATH=/usr/bin:/bin command -v timeout) 25 $bootstrap plugins bob --repo acme/widget </dev/zero"
  t_fast 25000
  t_eq "$t_rc:$(getent_db group "tehas-$a" 4):$(grep -v '^#' "$etc/sudoers.d/tehas-$a" | cut -d' ' -f1 | sort -u):$(grep -c "alice is no longer in the group tehas-$a; its programs that run now keep the group tehas-$a until they end, and with it $var/tehas/$a/fetch and $var/tehas/$a/staged; loginctl terminate-user alice ends its user manager, user@1001.service, and its sessions, not its cron or at jobs, which a reboot ends; a set group ID file of tehas-$a that it made keeps the group past both, so root finds and removes those (find / -path /proc -prune -o -type f -group tehas-$a -perm -2000 -user alice -print); bootstrap ends none of them" <<<"$t_out"):$(cd "$T/alice/.config/systemd/user" && printf '%s\n' */* | cut -d. -f1 | paste -sd,):$(grep -c "^bootstrap: left " <<<"$t_out"):$(grep -cF -e "bootstrap: removed the drop ins tehas-adapter.conf and the adapter socket file adapter-sock.env of the instance $a from ~/.config/systemd/user and ~/.config/tehas of alice; a daemon-reload of alice's user manager and a restart of its dispatcher, cycles, MCP server and plugin gate are alice's to do" -e "bootstrap: left $T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf of alice: bootstrap.sh did not write it for the instance $a, or alice cannot remove it" -e "bootstrap: could not clear the drop ins of alice as alice; remove by hand, as alice, each tehas-adapter.conf in tehas-dispatch.service.d tehas-cycle@.service.d tehas-mcp.service.d tehas-plugin-gate.service.d under ~/.config/systemd/user of alice that names $var/tehas/$a/sock, then a daemon-reload of alice's user manager" <<<"$t_out"):$(find "$T/bob/.config/systemd/user" -name tehas-adapter.conf | wc -l):$(grep -l usersown "$T"/bob/.config/systemd/user/*/tehas-adapter.conf | wc -l):$(ls "$T"/stdin-* 2>/dev/null):$(cat "$T/at-hang" 2>/dev/null)" "${how#*:}"
done
# The last run cleared alice's marked files of the instance: the drop ins and the person's socket file.
t_eq "$([ -e "$T/alice/.config/tehas/adapter-sock.env" ] && echo there)" ""

t_case "the pointer is read as the user, trimmed as the settings trim it, and only from a regular file"
fresh && printf ' \t%s\t \nsecond line\n' "$T/srv/a" >"$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(cat "$etc/tehas/instances/$a")" "0:$T/srv/a"
fresh && rm "$T/alice/.config/tehas/instance-dir"
mkfifo "$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "is not a regular file"
fresh && printf '/%.0s' {1..5000} >"$T/alice/.config/tehas/instance-dir"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "is longer than 4096 bytes"
fresh && t_stub timeout 'exit 124'
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)$(ls "$etc")" "1:"
t_contains "$t_out" "could not read $T/alice/.config/tehas/instance-dir as alice"
t_stub timeout 'k=""; [ "$1" != -k ] || { k=$2; shift 2; }; d=$1; shift; case ${T_HOW:-} in "hang-$3") [ "$1 $2" != "runuser -u" ] || { k=1; d=3; sed -n "s/^tehas-[0-9a-f]*:x:[0-9]*:/members:/p" "$T/db/group" >"$T/at-hang"; } ;; esac; exec "$(PATH=/usr/bin:/bin command -v timeout)" ${k:+-k "$k"} "$d" "$@"'

t_case "--move refuses an id with no record, a directory still there, and a path recorded already"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
for args in "00000000 $T/srv/a-3p:no instance 00000000 is recorded" "$a $T/srv/a-3p:is still there" \
  "$a $T/srv/a:is the instance $a already" "nothex $T/srv/a-3p:not an instance id"; do
  before=$(state)
  t_run "$bootstrap plugins alice --repo acme/widget --move ${args%%:*}" && t_eq "$t_rc:$(state)" "1:$before"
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
  t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc" "${bad#*:}"
  [ "${bad#*:}" = 0 ] || t_contains "$t_out" "$p must be root's or alice's"
done
fresh && mkdir -p "$T/alice/tehas"
ln -s /usr/bin "$T/alice/tehas/libexec"
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "1:"

t_case "a link among the view root's parents stops the run"
fresh && mkdir -p "$T/elsewhere"
ln -s "$T/elsewhere" "$var/tehas"
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "1:"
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
fresh && rm -rf "$T/srv/a"
t_run "$bootstrap plugins alice" && t_eq "$t_rc" 0
t_contains "$t_out" "alice has no instance at $T/srv/a yet"
t_eq "$(changes)$(ls "$etc"):$(ls -A "$T/alice/.config")" ":tehas"

t_case "the adapter host's unit carries TEHAS_REPO only for an owner/name; any other value changes nothing"
fresh && t_run "$bootstrap plugins alice --repo A_1.x/widget.js_2"
t_eq "$t_rc:$(grep -rl '^Environment=TEHAS_REPO=' "$etc")" "0:$etc/systemd/system/tehas-ad-$a.service"
t_eq "$(grep '^Environment=TEHAS_REPO=' "$etc/systemd/system/tehas-ad-$a.service")" "Environment=TEHAS_REPO=A_1.x/widget.js_2"
for bad in "acme widget/x" $'acme/wid\nget' "acme/'w'" 'acme/"w"' 'acme/$w' "acme/%w" "acme/w;x" 'acme/w\x' acme/w/x acme /w acme/ "" "ä/b"; do
  refused "LC_ALL=en_US.UTF-8 $bootstrap plugins alice --repo $(printf %q "$bad")" "--repo takes owner/name"
done

t_case "without --repo, a unit of root's that no one else writes gives its repository to the unit written again"
fresh && unit=$etc/systemd/system/tehas-ad-$a.service
t_run "$bootstrap plugins alice --repo acme/widget"
own "$unit" "0 0 644" && echo "# an older line" >>"$unit"
t_run "$bootstrap plugins alice" && t_eq "$t_rc:$(grep -c 'older line' "$unit"):$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:0:Environment=TEHAS_REPO=acme/widget"

t_case "without --repo and with no adapter host unit to read, the run is refused before any change"
fresh && t_run "$bootstrap plugins alice"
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
fresh && t_stub visudo 'exit 1'
t_run "$bootstrap plugins alice --repo acme/widget"
stops "visudo does not accept the rule"
t_eq "$([ -e "$etc/sudoers.d/tehas-$a" ] && echo there)" ""
t_stub visudo "$visudo"

t_case "plugins must run as root, for a plain user that exists, and with the arguments it knows"
fresh
for args in "" "alice extra" "alice --move $a" "'bo ss'" "carol"; do
  t_run "$bootstrap plugins $args" && t_eq "$t_rc:$(changes)" "$([ -z "$args" ] || [ "${args#alice }" != "$args" ] && echo 64 || echo 1):"
done
echo 1000 >"$db/uid"
t_run "$bootstrap plugins alice --repo acme/widget"
stops "must run as root"

t_case "root checks the plugin part before it installs anything, and makes it after the slice"
fresh && t_stub apt-get
t_stub loginctl
t_stub uname 'echo x86_64'
# Docker on cgroup v1: the slice step writes nothing and the run goes on.
t_stub docker 'echo "cgroupfs 1"'
printf 'ID=ubuntu\nVERSION_ID="26.04"\n' >"$T/os-ubuntu"
T_ENV+=(BOOTSTRAP_OS_RELEASE="$T/os-ubuntu")
echo "tehas-ad-$a:x:500:500:someone else:/:/bin/sh" >>"$db/passwd"
t_run "$bootstrap root alice --root-only --repo acme/widget" && t_eq "$t_rc:$(t_calls apt-get)" "1:"
# What changed while the packages went in is checked again before the part is made.
fresh && t_stub apt-get "mkdir -p '$var/tehas' && echo '0 0 775' >'$db/own/$(printf %s "$var/tehas" | tr / %)'"
t_run "$bootstrap root alice --root-only --repo acme/widget" && t_eq "$t_rc" 1
t_contains "$(t_calls apt-get)" "install"
t_contains "$t_out" "$var/tehas must be root's"
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""
t_stub apt-get
fresh && t_run "$bootstrap root alice --root-only --move"
t_eq "$t_rc" 64
t_run "$bootstrap root alice --root-only --repo acme/widget" && t_contains "$t_out" "plugin part done for the instance $a"
t_contains "$(t_calls apt-get)" "install"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:Environment=TEHAS_REPO=acme/widget"
t_case "root says that the services of a user manager from before the group docker cannot use Docker, and only then"
sleep 200 & manager=$!; mkdir -p "$db/pid" && echo "$manager" >"$db/pid/user@1001.service"
for how in "4242:1 --root-only" "4242:1" "$(id -g):0" :0; do
  gid=${how%% *} only=${how#"${how%% *}"}
  sed -i '/^docker:/d' "$db/group" && { [ "$gid" = :0 ] || echo "docker:x:${gid%:*}:alice" >>"$db/group"; }
  t_run "$bootstrap root alice$only"
  t_eq "$t_rc:$(grep -c 'Run sudo systemctl restart user@1001.service .* tehas drain --wait 3600 as alice, .* tehas limit clear' <<<"$t_out")" "0:${gid##*:}"
done
kill "$manager"
t_case "root goes on over a host with an instance, no adapter host unit and no known repository, twice in a row, and names the command that adds them; plugins asked by name and a call naming an upstream still stop"
upfresh && t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$([ -e "$unit" ] && echo there):$(cd "$etc/systemd/system" && echo *.d):$(dropins alice):$(t_calls systemctl | grep ^enable)" "0::tehas-af-$a.service.d tehas-op-$a.service.d:0::$(printf '%s\n' "enable --now docker" "enable --now tehas-op-$a.socket tehas-op-$a.service")"
t_contains "$t_out" "so the adapter host unit and the callers' drop ins were left out and no call of this instance reaches the code host"
t_contains "$t_out" "run sudo ./bootstrap.sh plugins alice --repo <owner/name>"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only"
t_eq "$t_rc:$(t_calls systemctl)" "0:$(printf '%s\n' "enable --now docker" "show tehas-op-$a.socket -p NeedDaemonReload" "show tehas-op-$a.service -p NeedDaemonReload" "show tehas-op-$a.service -p MainPID" "show tehas-af-$a.service -p NeedDaemonReload" "is-enabled --quiet tehas-op-$a.socket" "is-enabled --quiet tehas-op-$a.service" "show tehas-op-$a.socket -p ActiveState" "show tehas-op-$a.service -p ActiveState" "show tehas-op-$a.service -p MainPID -p ExecMainStatus -p Result -p ActiveState -p InvocationID" "is-enabled --quiet tehas-af-$a.timer" "show tehas-op-$a.service -p MainPID -p ExecMainStatus -p Result -p ActiveState -p InvocationID" "show user@1001.service -p MainPID")"
before=$(state) && rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --upstream direct"
t_eq "$t_rc:$(changes):$(state)" "1::$before" && t_contains "$t_out" "there is no adapter host unit $unit to take it from: run sudo ./bootstrap.sh plugins alice --repo <owner/name>"
before=$(state) && rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only --upstream direct"
t_eq "$t_rc:$(changes):$(state):$(t_calls apt-get)" "1::$before:" && t_contains "$t_out" "there is no adapter host unit $unit"

t_case "the upstream options render the upstream, its quoted pins and both credentials on the adapter host's unit alone, beside 243"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(upl):$(grep -rl 'UPSTREAM\|LoadCredential' "$etc"/systemd/system | sort | paste -sd,)" "0:RestartPreventExitStatus=78 243
Environment=TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org:8443
Environment=\"TEHAS_ADAPTER_UPSTREAM_SPKI=$P1 $P2\"
LoadCredential=upstream-cert:$c
LoadCredential=upstream-key:$k:$unit,$etc/systemd/system/tehas-ad-$a.service.d/zzzz-tehas.conf"
t_lacks "$t_out" "$k"
t_case "a run with no upstream option keeps the four lines byte for byte; --upstream direct takes them out"
before=$(cat "$unit")
own "$unit" "0 0 644" && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(cat "$unit"):$(changes)" "0:$before:"
t_run "$bootstrap plugins alice" && t_eq "$t_rc:$(cat "$unit")" "0:$before"
t_run "$bootstrap plugins alice --upstream direct" && t_eq "$t_rc:$(upl):$(t_calls systemctl | grep try-restart)" "0:RestartPreventExitStatus=78 243:try-restart tehas-ad-$a.service"
p4() { printf '%d.%d.%d.%d/%d' "$1" "$2" "$3" "$4" "$5"; }; deny="IPAddressDeny=$(p4 127 0 0 0 8) ::1/128 $(p4 169 254 0 0 16) fe80::/10 $(p4 10 0 0 0 8) $(p4 172 16 0 0 12) $(p4 192 168 0 0 16) $(p4 100 64 0 0 10) $(p4 224 0 0 0 4) ff00::/8 ::ffff:0:0/96 ::ffff:0:0:0/96" # the prefixes from numbers, as the generic lint's rule asks
upfresh; t_run "$bootstrap plugins alice --repo acme/widget --upstream direct"; t_eq "$t_rc:$(upl):$(grep '^IPAddressDeny=' "$unit")" "0:RestartPreventExitStatus=78 243:$deny" # a_direct_unit_denies_the_refused_ranges
before=$(cat "$unit"); t_run "$bootstrap plugins alice --repo acme/widget"; t_eq "$t_rc:$(cat "$unit")" "0:$before"; t_run "$bootstrap plugins alice --repo acme/widget $up"; t_eq "$(grep -c '^IPAddressDeny=' "$unit")" "0"
t_case "the callers' drop ins and the person's socket file come wherever the adapter host's unit stands, upstream named or none, and a run that leaves the unit out takes them out; the fetch-only timer comes only with an upstream, and a run that names none takes it out; the operator that runs plugins is not affected"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(dropins alice):$(grep -c '^ExecStart=.*tehas-operator' "$etc/systemd/system/tehas-op-$a.service"):$(grep -c "tehas-af-$a.timer" "$db/enabled" || :)" "0:4:there:1:0"
t_run "$bootstrap plugins alice --repo acme/widget --upstream direct" && t_eq "$(dropins alice):$(t_calls systemctl | grep -c disable || :)" "4:there:0"
t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(dropins alice):$(grep -c 'bootstrap: removed the drop ins' <<<"$t_out")" "0:4:there:0"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$(dropins alice):$(tail -n 1 "$T/alice/.config/tehas/adapter-sock.env"):$(grep -c "tehas-af-$a.timer" "$db/enabled" || :)" "4:there:TEHAS_ADAPTER_SOCK_DIR=$var/tehas/$a/sock:1"
t_run "$bootstrap plugins alice --upstream direct" && t_eq "$t_rc:$(dropins alice):$(grep -c 'bootstrap: removed the drop ins' <<<"$t_out"):$(t_calls systemctl | grep disable)" "0:4:there:0:disable --now tehas-af-$a.timer"
rm -f "$T"/calls/* && t_run "$bootstrap plugins alice $up"
t_eq "$t_rc:$(dropins alice):$(t_calls systemctl | grep ^enable)" "0:4:there:enable --now tehas-ad-$a.service tehas-op-$a.socket tehas-op-$a.service tehas-af-$a.timer"
t_case "the upgrade of a factory that stood alone since 2.1 gets the drop ins from the repository its installed unit carries, and hears the group word"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
rm -rf "$T/alice/.config/systemd/user" "$T/alice/.config/tehas/adapter-sock.env" && rm -f "$T"/calls/*
t_run "$bootstrap plugins alice" && t_eq "$t_rc:$(dropins alice):$(grep '^Environment=TEHAS_REPO=' "$unit")" "0:4:there:Environment=TEHAS_REPO=acme/widget"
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
t_run "$bootstrap plugins alice --repo acme/widget $up" && t_eq "$t_rc:$(grep '^LoadCredential=upstream-key:' "$unit")" "0:LoadCredential=upstream-key:$k"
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
t_run "$bootstrap plugins alice --repo acme/widget $up" && t_eq "$t_rc:$(upl | tail -n 2)" "0:$(printf '%s\n' "LoadCredential=upstream-cert:$c" "LoadCredential=upstream-key:$k")"
t_case "root takes the upstream options to its plugin part, and refuses a bad source before it installs anything"
upfresh
own "$c" "1001 1001 644"
rc_refused 78 "$bootstrap root alice --root-only --repo acme/widget $up" "$c is not root's"
t_eq "$(t_calls apt-get)" ""
own "$c" "0 0 644"
t_run "$bootstrap root alice --root-only --repo acme/widget $up" && t_eq "$t_rc:$(upl | tail -n 1)" "0:LoadCredential=upstream-key:$k"
rm -f "$T"/calls/* && t_run "$bootstrap root alice --root-only --upstream-spki $P1"
t_eq "$t_rc:$(t_calls apt-get)" "64:"

# A system container image writes a drop in for every service at each start.
# The unit's own drop in beats it, and the proof reads the running process.
drop() { echo "$etc/systemd/system/tehas-${2:-ad}-$1.service.d/zzzz-tehas.conf"; } # <id> [<role>]
# A main process <pid> of the unit, its NoNewPrivs and its network, 1 being process 1's: the systemctl stub gives the pid from $db/pid, the proof reads the kernel's files from $T/proc.
# Its sign that it serves is a socket it holds: the adapter host's in mcp/, or, <mark>, in sock/ alone, none, one another process holds, or one that does not listen (deaf); the operator's on two descriptors, or one. It began just now: field 22 of its stat is the one of the process that reads it.
nnp() { mkdir -p "$T/proc/self" "$T/proc/$2/ns" "$T/proc/$2/fd" "$T/proc/1/ns" "$T/proc/net" "$db/pid" && echo "$2 (a) b) S$(printf ' 0%.0s' {1..18}) 9000000 0" | tee "$T/proc/self/stat" >"$T/proc/$2/stat" && ln -sfn "net:[1]" "$T/proc/1/ns/net" && ln -sfn "net:[${4:-1}]" "$T/proc/$2/ns/net" && printf 'Name:\ttehas-adapter\nNoNewPrivs:\t%s\n' "$3" >"$T/proc/$2/status" && echo "$2" >"$db/pid/$1" && rm -f "$T/proc/$2/fd/"* && ln -s "socket:[7$2]" "$T/proc/$2/fd/0"
  case $1:${5:-} in *op-*:) ln -s "socket:[7$2]" "$T/proc/$2/fd/9" ;; *:none | *:other) rm "$T/proc/$2/fd/0" ;; esac; case $1:${5:-} in *op-*) d=door/op.sock ;; *:sock) d=sock/.b/4 ;; *) d=mcp/.b/a ;; esac; [ "${5:-}" = none ] || echo "0: 00000002 00000000 000$([ "${5:-}" = deaf ] && echo 0 || echo 1)0000 0001 01 7$2 $var/tehas/$a/$d" >>"$T/proc/net/unix"; }

t_case "the_drop_in_sorts_after_the_images"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
t_eq "$t_rc:$(cd "$etc/systemd/system" && echo *.d/*)" "0:tehas-ad-$a.service.d/zzzz-tehas.conf tehas-af-$a.service.d/zzzz-tehas.conf tehas-op-$a.service.d/zzzz-tehas.conf"
t_eq "$(printf '%s\n' zzz-lxc-service.conf zzzz-tehas.conf | sort | paste -sd,)" "zzz-lxc-service.conf,zzzz-tehas.conf"

t_case "a_unit_for_a_container_says_its_credentials_and_fences_twice"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(env T="$T" "${T_ENV[@]}" bash -c "$bootstrap adapter-unit $a $T/srv/a acme/widget $up")" "0:$(cat "$unit")" # what install.sh compares with
t_eq "$(head -n 2 "$(drop "$a")" | sed "1s|^# Written by bootstrap.sh for the instance $a .*|mark|"):$(grep -c '^LoadCredential=upstream-' "$(drop "$a")")" $'mark\n[Service]:2'
# The law of the drop ins: each line of a unit's [Service] that is not one of the names here, which say what runs, as
# whom, from which settings and how much it may take, stands in its drop in, in the unit's order, and nothing else does.
fences() { sed -n '/^\[Service\]$/,/^\[Install\]$/p' -- "$1" | grep '^[A-Za-z]*=' | grep -vE '^(Type|User|Group|SupplementaryGroups|ExecStart|StandardInput|StandardOutput|StandardError|Environment|Restart|RestartPreventExitStatus|TimeoutStartSec|TimeoutStopSec|MemoryMax|CPUQuota)='; }
same() {
  for u in ad op af; do
    t_eq "$(sed '1,/^\[Service\]$/d' "$(drop "$a" "$u")")" "$(fences "$etc/systemd/system/tehas-$u-$a.service")"
    for n in ProtectHome=tmpfs ProtectSystem=strict PrivateTmp=yes PrivateDevices=yes NoNewPrivileges=yes ProtectKernelModules=yes ProtectKernelLogs=yes ProtectProc=invisible "ReadWritePaths=$var/tehas/$a/"; do t_contains "$u $(cat "$(drop "$a" "$u")")" "$n"; done
  done
  t_contains "$(cat "$(drop "$a" af)")" "ReadOnlyPaths=$var/tehas/$a/fetch"
}
same
# No upstream: the drop in takes the two credential lines out with the unit's.
t_run "$bootstrap plugins alice --upstream direct" && same && t_eq "$t_rc:$(grep -c '^PrivateNetwork=yes$' "$(drop "$a" op)")" "0:1"

t_case "a drop in that is not there yet, or has other text, is written and its service restarted once; one of another's stops the run"
fresh && t_run "$bootstrap plugins alice --repo acme/widget"
for how in 'rm -r "$etc/systemd/system/tehas-op-$a.service.d"' 'echo "# older" >>"$(drop "$a" op)"' 'echo "# older" | tee -a "$(drop "$a" op)" "$etc/systemd/system/tehas-op-$a.service"'; do
  eval "$how" >/dev/null && rm -f "$T"/calls/*
  t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes | tail -n 1)" "0:try-restart tehas-op-$a.service" && same
  rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(changes)" "0:"
done
for u in op af; do sed -i 1d "$(drop "$a" "$u")" && refused "$bootstrap plugins alice --repo acme/widget" "$(drop "$a" "$u") is there and was not written for the instance $a" && rm "$(drop "$a" "$u")"; done

t_case "an_agent_with_new_privileges_fails_the_check"
t_stub sleep :
agent() {
  fresh && t_run "$bootstrap plugins alice --repo acme/widget"
  t_eq "$t_rc:$(grep -c 'has no main process, so its fences were not seen' <<<"$t_out"):$(grep -c 'plugin operator' <<<"$t_out")" 0:1:0 # the proof waits for install.sh's programs, and says so; of the operator, which no release carries, only with plugins on
  echo TEHAS_PLUGIN=on >"$T/srv/a/instance.env" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(grep -c 'has no main process' <<<"$t_out"):$(grep -c "no plugin operator yet, so tehas-op-$a.service does not run.*the update that brings it says when" <<<"$t_out")" 0:1:1 && mkdir -p "$T/alice/tehas/libexec" "$db/show" && install -m 755 /dev/null "$T/alice/tehas/libexec/tehas-operator" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(grep -c 'has no main process' <<<"$t_out")" 0:2 && rm "$T/alice/tehas/libexec/tehas-operator"
  # One that failed, with any status, is no unit that only does not run, nor is one whose end is not told: <unit>:<status>:<TEHAS_PLUGIN>:<what the run ends with>. Nothing waits for the operator with plugins off.
  t_stub sleep : && for how in ad:225:on:1 ad:203:off:1 op:227:on:1 op:78:on:1 op:mute:on:1 op::on:1 ad::off:1 op:227:off:0 op:78:off:0 op::off:0; do
    IFS=: read -r u s p rc <<<"$how" && echo "TEHAS_PLUGIN=$p" >"$T/srv/a/instance.env" && echo "$s" | tee "$db/show/tehas-$u-$a.service.ExecMainStatus" >"$db/show/tehas-$u-$a.service.Result" && t_run "$bootstrap plugins alice --repo acme/widget"; t_eq "$how:$t_rc:$(grep -c "tehas-$u-$a.service: it failed with status $s (\|system manager.* how tehas-$u-$a.service ended" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -c "tehas-ad-$a.service is down, and a factory does no work without it\|tehas-op-$a.service is not proven"):$(grep -c "tehas-op-.*; plugins are off, so nothing waits for it" <<<"$t_out")" "$how:$rc:1:$rc:$((1 - rc))"; rm "$db/show/"*; done
  # <what a wait between two looks does>|<changes, status and looks>|<words>: 4321 starts at 0, and 4322 is the next process.
  for how in ':|1:99|its main process 4321 runs with NoNewPrivs 0' 'sed -i "s/0$/1/" "$T/proc/4321/status"|0:2|plugin part done' \
    'rm -rf "$T/proc/4321"|1:99|cannot read the status of its main process 4321' 'rm -rf "$T/proc/4321"; echo 4322 >"$T/db/pid/"*|0:2|plugin part done' \
    'echo 0 >"$T/db/pid/"*|1:99|its main process ended before it was seen to serve' 'sed -i /NoNew/d "$T/proc/4321/status"|1:99|its main process 4321 has no NoNewPrivs line'; do
    nnp "tehas-ad-$a.service" 4322 1 && nnp "tehas-ad-$a.service" 4321 0 && t_stub sleep "${how%%|*}" && rm -f "$T"/calls/*
    t_run "$bootstrap plugins alice --repo acme/widget"
    t_eq "$(changes)$t_rc:$(t_calls sleep | wc -l)" "$(cut -d'|' -f2 <<<"$how")" && t_contains "$t_out" "${how##*|}"; done
  nnp "tehas-ad-$a.service" 4322 0 && nnp "tehas-ad-$a.service" 4321 1 && echo 'echo 4322 >"$T/db/pid/$u"; rm "$T/db/after"' >"$db/after" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc" 1 && t_contains "$t_out" "its main process 4322 runs with NoNewPrivs 0" # one that ended while it was read proves nothing
  # The operator, <NoNewPrivs>:<network>:<status>:<words>, beside an adapter host that holds: its network is read too.
  nnp "tehas-ad-$a.service" 4322 1 && t_stub sleep :
  for how in "1:first:1:cannot read the network of its main process 4323 beside the one of process 1" "1:2:0:plugin part done" "1:1:1:main process 4323 is in the network of process 1" "0:2:1:main process 4323 runs with NoNewPrivs 0" "1::1:cannot read the network of its main process 4323"; do
    IFS=: read -r p n rc words <<<"$how" && nnp "tehas-op-$a.service" 4323 "$p" "$n" && { [ -n "$n" ] || rm "$T/proc/4323/ns/net"; } && { [ "$n" != first ] || rm "$T/proc/1/ns/net"; }; t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc" "$rc" && t_contains "$t_out" "$words"; done
  nnp "tehas-ad-$a.service" 4322 0 && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "$t_rc:$(grep -c 'tehas-[ao][dp]-.*: .*main process 432' <<<"$t_out")" 1:2 # both said, though the first fails
}
side agent

t_case "an operator that took no job for its fences, or a unit the host did not take, ends the run with the cause and both ways out; with plugins off nothing waits for it"
t_stub systemd-detect-virt '[ ! -e "$T/plain" ]' && t_stub wc 'echo 1' && t_stub head 'exec /usr/bin/head "$@"'
ways="A container gives them once it allows nesting (security.nesting=true in LXD and Incus) and is started again; then run this again."
operator() {
  fresh && t_run "$bootstrap plugins alice --repo acme/widget" && mkdir -p "$db/show" && nnp "tehas-ad-$a.service" 4322 1 && echo TEHAS_PLUGIN=on >"$T/alice/.config/tehas/env" # which the load does not take it from
  off=" The other way is to run without plugins, with TEHAS_PLUGIN off" unsure=" Plugins count as on here, as root cannot tell for certain from $T/srv/a/instance.env"
  for s in 77 226; do printf '# a\nA="$HOME/x y"\nTEHAS_PLUGIN=off\n export TEHAS_PLUGIN="on" # b\n' >"$T/srv/a/instance.env" && echo "$s" >"$db/show/$op.ExecMainStatus" && t_run "$bootstrap plugins alice --repo acme/widget"
    t_eq "$t_rc:$(tail -n 1 <<<"$t_out")" "1:bootstrap: no plugin runs on this host, as it does not give $op the fences its unit names (journalctl -u $op has the line). $ways$off" && t_lacks "$t_out" "restart the unit"; touch "$T/plain" && t_run "$bootstrap plugins alice --repo acme/widget"; rm "$T/plain" && t_eq "$t_rc" 1 && t_contains "$(tail -n 1 <<<"$t_out")" "This is no container: journalctl -u $op says" && t_lacks "$t_out" nesting # which helps a container alone
  done
  no="this host does not give $op the fences its unit names, so it does not run; plugins are off, so nothing waits for it. $ways"
  # <status>|<what instance.env says>: 0 where it says for certain that plugins are off, as the settings load would.
  for how in "0|TEHAS_PLUGIN=on\nTEHAS_PLUGIN='off'" "0|# TEHAS_PLUGIN=on" "0|TEHAS_PLUGIN=" "0|" '1|TEHAS_PLUGIN=o\0ff' '1|if true; then TEHAS_PLUGIN=on; fi' '1|. ~/p.env' '1|TEHAS_PLUGIN=$A' '1|TEHAS_PLUGIN=off\r' '1|A="$(b)"' '1|A="\nTEHAS_PLUGIN=off\n"' "1|$(printf '%66000s' '')"; do
    rm -f "$T"/calls/head* && printf '%b\n' "${how#*|}" >"$T/srv/a/instance.env" && t_run "$bootstrap plugins alice --repo acme/widget" && t_eq "${how::40}:$t_rc:$(tail -n 1 <<<"$t_out" | grep -cxF "bootstrap: $no"):$(tail -n 1 <<<"$t_out" | grep -cF "$ways$unsure")" "${how::40}:${how%%|*}:$((1 - ${how%%|*})):${how%%|*}" && t_eq "$(t_calls head | grep -c -- "^-c 65000 -- $T/srv/a/instance.env$")" 1 # never more than that is read
  done
  rm "$T/srv/a/instance.env" && nnp "tehas-ad-$a.service" 4322 0 && t_run "$bootstrap plugins alice --repo acme/widget" && nnp "tehas-ad-$a.service" 4322 1 # the other service fails its proof
  t_eq "$t_rc:$(tail -n 1 <<<"$t_out")" "1:bootstrap: tehas-ad-$a.service is not proven to run with the fences its unit names, as the line on it above says; $no"
  echo 77 >"$db/show/$op.ExecMainStatus"
  for n in PrivateNetwork NoNewPrivileges; do echo no >"$db/show/$op.$n" && t_run "$bootstrap plugins alice --repo acme/widget" && rm "$db/show/$op.$n" && t_eq "$t_rc" 1 && t_contains "$t_out" "no drop in after it says otherwise, and restart the unit" && t_lacks "$t_out" "nesting"; done
  rm "$db/show/$op".* && echo failed >"$db/show/$op.ActiveState" && rm -f "$T"/calls/* && t_run "$bootstrap plugins alice --repo acme/widget" # one that stands failed is started again, so the answer is of the host as it is now
  t_eq "$t_rc:$(t_calls systemctl | grep -c "^reset-failed .*$op\|^enable --now .*$op")" 0:2
}
side operator

t_case "each unit whose container refuses its whole drop in runs with the lines it had in 2.2, each run tries them all again, and the last line says what was seen"
container() {
  upfresh && run="$bootstrap plugins alice --repo acme/widget" && t_run "$run $up" && mkdir "$db/refuse" "$db/show" && nnp "tehas-ad-$a.service" 4322 1 && nnp "$op" 4323 1 2
  for r in ad:af af:ad; do
    svc=tehas-${r%:*}-$a.service && cred="LoadCredential=upstream-cert:$c,LoadCredential=upstream-key:$k," && { [ "$r" = ad:af ] || cred=""; } && echo ProtectSystem= >"$db/refuse/$svc"
    for how in off:0 on:1 on:1; do
      echo "TEHAS_PLUGIN=${how%:*}" >"$T/srv/a/instance.env" && t_run "$run" && last=$(tail -n 1 <<<"$t_out")
      t_eq "$t_rc:$(grep '^[A-Z]' "$(drop "$a" "${r%:*}")" | sort | paste -sd,)" "${how#*:}:${cred}NoNewPrivileges=yes,ProtectControlGroups=yes,ProtectKernelTunables=yes,ProtectProc=invisible"
      t_contains "$last" "bootstrap: $svc runs with part of" && t_contains "$last" "(status 226), and $(drop "$a" "${r%:*}") has the lines it took. $ways" && t_lacks "$last" "TEHAS_PLUGIN" && t_lacks "$last" "tehas-${r#*:}-"
      t_eq "$(fences "$(drop "$a" "${r#*:}")")" "$(fences "$etc/systemd/system/tehas-${r#*:}-$a.service")"
    done
    for how in "0 0 4294967295|false|, as a privileged container without nesting does|this host refused the mounts of|1" "0 0 4294967295|:||systemd could not set up|0" "0 1000000 65536|false||this host refused the mounts of|1"; do IFS='|' read -r map mounts cause words seen <<<"$how" && mkdir -p "$T/proc/self" && echo "$map" >"$T/proc/self/uid_map" && t_stub unshare "$mounts" && echo . >"$db/refuse/$svc" && t_run "$run" && same && last=$(tail -n 1 <<<"$t_out") # nor does it take those; the cause, and the way out of it, are named where it is seen
      t_eq "$how:$t_rc:$(grep -c "^bootstrap: $svc \(is down\|does not run\).*: $words its fences (status 226) .* 2.2 too$cause; journalctl -u $svc has the lines" <<<"$last"):$(grep -oF "$ways" <<<"$last" | grep -c .)" "$how:1:1:$seen" && t_lacks "$last" "runs with"; done
    rm "$db/refuse/$svc" && t_run "$run" && same && t_eq "$t_rc:$(grep -c 'refused' <<<"$t_out")" 0:0 # one that takes all again
  done
  d=$T/alice/.config/systemd/user/tehas-mcp.service.d/tehas-adapter.conf # a stop at the user's own drop ins leaves an adapter host that runs, or is said to be down
  for how in ProtectSystem=:1:0 .:0:1; do
    echo "${how%%:*}" >"$db/refuse/tehas-ad-$a.service" && echo "# older" >>"$d" && : >"$d.new" && chmod 444 "$d.new" && t_run "$run"; rm -f "$d.new"
    t_eq "$t_rc:$(grep -c "$(sed -n 's/^plugin_less="\(.*\)"/\1/p' "$T_ROOT/bootstrap.sh")" "$(drop "$a")"):$(tail -n 1 <<<"$t_out" | grep -c "could not write the drop ins of alice as alice.*tehas-ad-$a.service is down")" "1:${how#*:}"
  done
  af=tehas-af-$a.service && rm -f "$db/refuse/"* "$T"/calls/* && t_run "$run" && t_eq "$t_rc:$(t_calls timeout | grep -c "^10 systemctl start $af$")" 0:1 && echo . >"$db/refuse/$af" && echo mute >"$db/show/$af.ExecMainStatus" && t_run "$run" && rm "$db/show/$af.ExecMainStatus" && t_eq "$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$af is not proven")" 1:1 && same # a fetch that hangs holds no run, and no answer is no proof
  echo ProtectSystem= >"$db/refuse/tehas-ad-$a.service" && rm "$db/refuse/$af" "$db/pid/tehas-ad-$a.service" && t_run "$run" && t_eq "$t_rc:$(grep -c 'runs with part' <<<"$t_out")" 1:0 # nor is no process
  touch "$T/plain" && echo . >"$db/refuse/tehas-ad-$a.service" && rm -f "$T"/calls/* && t_run "$run" && same && t_eq "$t_rc" 1 && t_contains "$(tail -n 1 <<<"$t_out")" "tehas-ad-$a.service is down" && rm "$T/plain" "$db/refuse/"* && t_run "$run --upstream direct" && t_eq "$(t_calls systemctl | grep -c "^start")" 0 # a plain host keeps every line, and the fetch-only run is not tried there, nor with no upstream
}
side container

t_case "a run is done only when what it started serves and stays; it starts what a reset-failed left, reads no end of an earlier start, and names a unit that did not start"
t_stub unshare false
ran() { fresh && run="$bootstrap plugins alice --repo acme/widget" && t_run "$run" && mkdir -p "$db/show" "$db/on" "$T/alice/tehas/libexec" && install -m 755 /dev/null "$T/alice/tehas/libexec/tehas-operator" && install -m 755 /dev/null "$T/alice/tehas/libexec/tehas-adapter"; }
ends() { echo "echo 0 >$db/pid/$1; echo $2 >$db/show/$1.ExecMainStatus; echo ${3:-exit-code} >$db/show/$1.Result"; } # <unit> <status> [<result>]
rest() { echo "echo 0 >$db/pid/$1; echo $2 >$db/show/$1.ExecMainStatus; echo success >$db/show/$1.Result; echo inactive >$db/show/$1.ActiveState"; } # <unit> <status>: ended with no failure
clean() { rm -rf "$db/no" "$T/enable-fails" "$db/show/"* "$db/on/"* "$T"/calls/* && nnp "$ad" 4322 1 && nnp "$op" 4323 1 2; }
long() { sed "s/ 9000000 / $((9000000 - $1 * 100)) /" "$T/proc/self/stat" >"$T/proc/$pid/stat"; } # <seconds> since it began
serves() { # <0|1>: every second row
  ran && n=0
  for how in "$ad||$(ends "$ad" 78)|off|1:100|it failed with status 78 (exit-code) before it was seen to serve|$ad is down, and a factory does no work without it" "$ad||$(ends "$ad" 31 core-dump)|on|1:100|it failed with status 31 (core-dump)|$ad is down, and" \
    "$ad||echo \$\$ >$db/show/$ad.InvocationID|on|1:156|its main process 4322 served and did not stay|$ad is not proven to serve" "$ad|none|:|off|1:155|4322 runs with its fences, but did not open its sockets|$ad is not proven to serve" "$ad|other|:|on|1:155|did not open its sockets|$ad is not proven to serve" "$ad|sock|:|on|0:155|plugin part done|" \
    "$ad|deaf|:|on|1:155|did not open its sockets|$ad is not proven to serve" "$ad||echo deactivating >$db/show/$ad.ActiveState|on|1:155|did not open its sockets|$ad is not proven to serve" "$ad|sock|if [ \$1 = 1 ]; then echo \$\$ >$db/show/$ad.InvocationID; fi|on|1:156|did not open its sockets|$ad is not proven to serve" "$ad|sock|if [ \$1 = 1 ]; then ln -sfn 'socket:[74322]' $T/proc/4322/fd/0; else rm -f $T/proc/4322/fd/0; fi|on|0:156|plugin part done|" "$ad|sock|if [ -e $db/one ]; then rm -f $db/one $T/proc/4322/fd/0; else touch $db/one; ln -sfn 'socket:[74322]' $T/proc/4322/fd/0; fi|on|1:155|did not open its sockets|$ad is not proven to serve" \
    "$op||if [ -e $db/one ]; then $(ends "$op" 78); else touch $db/one; fi|on|1:100|$op: it failed with status 78|$op is not proven" "$op||if [ -e $db/one ]; then $(ends "$op" 78); else touch $db/one; fi|off|0:100|$op: it failed with status 78 .*; plugins are off, so nothing waits for it|" "$op|one|:|on|1:100|4323 runs with its fences, but did not open its sockets|$op is not proven to serve" "$op|one|:|off|0:100|did not open its sockets.*; plugins are off|"; do
    [ $((n++ % 2)) = "$1" ] || continue; IFS='|' read -r u sign body p want line last <<<"$how" && rm -rf "$db/show/"* "$db/start" "$db/one" "$T/proc/net" "$T"/calls/* && nnp "$ad" 4322 1 1 "$([ "$u" = "$op" ] || echo "$sign")" && nnp "$op" 4323 1 2 "$([ "$u" = "$ad" ] || echo "$sign")"
    echo "TEHAS_PLUGIN=$p" >"$T/srv/a/instance.env" && t_stub sleep "$body" && t_run "$run" && t_eq "$u:$sign:$t_rc:$(t_calls sleep | wc -l):$(grep -c -- "$line" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -cF -- "${last:-dispatch.path}")" "$u:$sign:$want:1:1"; done
}
side serves 0 && side serves 1
# Above, <unit>|<its sign>|<what each wait does>|<TEHAS_PLUGIN>|<status>:<waits>|<a line>|<words of the last line on a stop>, beside another service that holds. Here an operator, or <unit>, with an end of <state>:<status>:<result>[:<unit>], what its start does, TEHAS_PLUGIN, the units that fail to start: <status>|<starts>|<a line>|<words of the last line on a stop>.
ended() {
  ran
  up4323="rm $db/show/$op.*; echo 4323 >$db/pid/$op" && t_stub sleep : && nnp "$ad" 4322 1 && nnp "$op" 4323 1 2
  for how in "failed:78:exit-code|$(rest "$op" 15)|on||1|1|$op: this run started it, and it ended with status 15|$op is not proven" "failed:78:exit-code|$(rest "$op" 0)|off||1|1|$op: this run started it, and it ended with status 0|$op is not proven" "failed:78:exit-code:$ad|$(rest "$ad" 15)|off||1|1|$ad: this run started it, and it ended with status 15|$ad is down, and" "failed:78:exit-code:$ad|$(rest "$ad" 0)|on||1|1|$ad: this run started it, and it ended with status 0|$ad is down, and" "inactive:15:signal|$up4323|on||0|1|plugin part done|" "inactive:226:success|$up4323|on||0|1|plugin part done|" "inactive:226:success||on||1|1|$op did not start in this run: its last end, with status 226, is of an earlier start|$op is not proven" "failed:226:exit-code|echo 0 >$db/start/$op|on||1|1|is of an earlier start|$op is not proven" \
    "inactive:15:success||on||0|0|$op is stopped, as by a person, and this run leaves it so: sudo systemctl start $op starts it|" "activating:226:exit-code||on||1|0|no plugin runs on this host, as it does not give $op the fences|(journalctl -u $op has the line)" "failed:0:exit-code||off|$op|0|1|did not start: Job for $op failed because the control process exited|" "failed:0:exit-code||on|$op|1|1|$op: it failed before its program ran (exit-code)|$op is not proven" \
    "active:0:success|$up4323|on|$sock|1|1|did not start: Job for $sock failed|$sock did not start" "active:0:success|$up4323|off|$sock|0|1|$sock did not start; plugins are off|" "failed:0:exit-code||off|$ad|1|1|did not start: Job for $ad failed|$ad is down, and a factory"; do
    IFS='|' read -r end on p fails rc starts line last <<<"$how" && IFS=: read -r s e r u <<<"$end" && rm -rf "$db/show/"* "$db/start" "$db/on/"* "$db/after" "$T/enable-fails" "$T"/calls/* && u=${u:-$op} && { [ "$fails" != "$ad" ] || u=$ad; } && echo 4322 >"$db/pid/$ad" && echo 4323 >"$db/pid/$op" && { [ "$s" = active ] || echo 0 >"$db/pid/$u"; }
    echo "$s" >"$db/show/$u.ActiveState" && echo "$e" >"$db/show/$u.ExecMainStatus" && echo "$r" >"$db/show/$u.Result" && [ -z "$on" ] || echo "$on" >"$db/on/$u"; [ "$fails" != "$sock" ] || echo failed >"$db/show/$sock.ActiveState"; [ -z "$fails" ] || { echo "$fails" >"$T/enable-fails" && sed -i "/^$fails\$/d" "$db/enabled"; }
    [ "$s" != activating ] || echo "case \$all in *\ $op\ *Result*) echo 0 >$db/show/$op.ExecMainStatus; echo success >$db/show/$op.Result ;; esac" >"$db/after" # started anew between two asks
    echo "TEHAS_PLUGIN=$p" >"$T/srv/a/instance.env" && t_run "$run" && t_eq "$end:$p:$fails:$t_rc:$(t_calls systemctl | grep -c '^enable'):$(grep -cF -- "$line" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -cF -- "${last:-dispatch.path}")" "$end:$p:$fails:$rc:$starts:1:1"; done
  clean && t_run "$run" && t_eq "$t_rc:$(changes)" "0:"
  clean && touch -d "-1 hour" "$etc/systemd/system/$ad" "$(drop "$a")" && pid=4322 && long 600 && echo "# older" >>"$(drop "$a" op)" && t_run "$run" && t_eq "$t_rc:$(t_calls systemctl | grep "^try-restart")" "0:try-restart $op" && rm -f "$T"/calls/* && t_run "$run" && t_eq "$t_rc:$(changes)" "0:"; clean && echo "# older" >>"$etc/systemd/system/$sock" && echo "$sock" >"$T/enable-fails" && t_run "$run" && t_eq "$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$sock is up as it was before its unit changed")" 1:1; clean && rm "$etc/systemd/system/$op" && sed "s/ 9000000 / 1 /" "$T/proc/self/stat" >"$T/proc/4323/stat" && t_run "$run" && t_eq "$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$op is not proven to run with the fences")" 1:1 # nor is a socket that did not restart, or a process that ran while its unit was gone; first, one that runs untouched beside a change is not made to look old
  clean && echo "# older" >>"$(drop "$a")" && echo "$(rest "$ad" 15); echo $(cat "$db/start/$ad") >$db/start/$ad" >"$db/on/$ad" && t_run "$run" && t_eq "$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$ad is down, and")" 1:1 && t_lacks "$t_out" "as by a person" # stopped by the restart of this run, and its start skipped
  rm -rf "$T/enable-fails" "$db/show/"* "$T"/calls/* && echo 0 | tee "$db/pid/$ad" >"$db/pid/$op" && echo 15 >"$db/show/$ad.ExecMainStatus" && echo inactive >"$db/show/$ad.ActiveState" && echo 78 >"$db/show/$op.ExecMainStatus" && echo "$up4323" >"$db/on/$op" && t_run "$run" && t_eq "$t_rc:$(t_calls systemctl | grep '^enable'):$(grep -c "$ad is stopped, as by a person" <<<"$t_out")" "0:enable --now $sock $op:1" && rm "$db/on/$op" # a start of another leaves a stopped one so
  clean && . /dev/stdin <<<"$(rest "$op" 15)" && echo 78 >"$db/show/$ad.ExecMainStatus" && echo 0 >"$db/pid/$ad" && echo "echo 4322 >$db/pid/$ad; rm $db/show/$ad.*" >"$db/on/$ad" && t_run "$run" && t_eq "$t_rc:$(t_calls systemctl | grep '^enable'):$(grep -c "$op is stopped, as by a person" <<<"$t_out")" "0:enable --now $ad:1" # with its socket
  clean && . /dev/stdin <<<"$(rest "$op" 15)" && echo failed >"$db/show/$sock.ActiveState" && echo "rm $db/show/$sock.*" >"$db/on/$sock" && t_run "$run" && t_eq "$t_rc:$(t_calls systemctl | grep '^enable'):$(grep -c "$op is stopped, as by a person" <<<"$t_out")" "0:enable --now $ad $sock:1" # but a socket that failed was stopped by nobody
  rm -rf "$T/enable-fails" "$db/show/"* && mkdir -p "$db/refuse" && echo ProtectSystem= >"$db/refuse/$ad" && t_stub systemd-detect-virt : && echo 0 >"$db/pid/$ad" && ends "$ad" 203 >"$db/on/$ad" && t_run "$run" && rm "$db/refuse/$ad" "$db/on/$ad" && t_eq "$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$ad is down, and a factory does no work without it, as the line on it above says")" 1:1 # started with fewer lines, and down for another cause
  clean && nnp "$ad" 4322 1 1 none && echo 0 >"$db/pid/$ad" && echo ProtectSystem= >"$db/refuse/$ad" && echo "echo 4322 >$db/pid/$ad" >"$db/on/$ad" && t_run "$run" && rm "$db/refuse/$ad" && t_eq "$t_rc:$(grep -c "$ad: its main process 4322 runs with part of its fences, but did not open" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -c "$ad is not proven to serve, .*; $ad runs with part of the fences its unit names.*(status 226), and $(drop "$a") has the lines it took")" 1:1:1 && t_lacks "$t_out" "runs with its fences" # or that does not serve with them
}
side ended
# A restart that is refused leaves the process of before, for either service and with plugins on or off: not proven, nor in the next run, which finds only the process older than its files, until one restarts it. With plugins off the unit alone was changed. A time ahead of the clock is one more restart and no more. Then a service that is down, or whose unit changes, starts once where a time is ahead, and the run after it does nothing; and a process that began once its files were written, but before they were read, is found by the time a refusal sets.
stays() { # <ad|op>:<process>:<TEHAS_PLUGIN>
  ran && t_stub sleep :
  how=$1 && IFS=: read -r r pid p <<<"$how" && u=tehas-$r-$a.service && clean && echo "TEHAS_PLUGIN=$p" >"$T/srv/a/instance.env" && file=$(drop "$a" "$r") && unitf=$etc/systemd/system/$u && { [ "$p" = on ] || file=$unitf; } && echo "# older" >>"$file" && echo "$u" >"$T/enable-fails" && t_run "$run" && t_eq "$how:$t_rc:$(grep -c "did not restart: Job for $u failed" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -c "$u is not proven to run with the fences")" "$how:1:1:1"
  sed "s/ 9000000 / 1 /" "$T/proc/self/stat" >"$T/proc/$pid/stat" && t_run "$run" && t_eq "$how:$t_rc:$(tail -n 1 <<<"$t_out" | grep -c "$u is not proven to run with the fences")" "$how:1:1" && echo "cp $T/proc/self/stat $T/proc/$pid/stat" >"$db/on/$u" && rm -rf "$T/enable-fails" "$T"/calls/* && t_run "$run" && t_eq "$how:$t_rc:$(t_calls systemctl | grep -c "^try-restart $u$")" "$how:0:1" && rm -f "$T"/calls/* && t_run "$run" && t_eq "$how:$t_rc:$(changes)" "$how:0:"
  touch -d "+1 day" "$file" && rm -f "$T"/calls/* && t_run "$run" && t_run "$run" && t_eq "$how:$t_rc:$(t_calls systemctl | grep -c "^try-restart $u$")" "$how:0:1"
  for f in "$(drop "$a" "$r")" "$unitf"; do touch -d "-1 hour" "$unitf" "$(drop "$a" "$r")" && touch "$f" && long 600 && rm -f "$T"/calls/* && t_run "$run" && t_eq "$how:$f:$t_rc:$(t_calls systemctl | grep -c "^try-restart $u$")" "$how:$f:0:1"; done # each file's own time
  for state in down changed; do clean && touch -d "+1 day" "$unitf" "$(drop "$a" "$r")" && if [ "$state" = down ]; then echo 78 >"$db/show/$u.ExecMainStatus" && echo 0 >"$db/pid/$u" && echo "echo $pid >$db/pid/$u; rm $db/show/$u.*" >"$db/on/$u"; else echo "# older" >>"$unitf" && touch -d "+1 day" "$unitf"; fi && n=$(cat "$db/start/$u") && t_run "$run" && t_eq "$how:$state:$t_rc:$(($(cat "$db/start/$u") - n)):$(t_calls systemctl | grep -c "^try-restart")" "$how:$state:0:1:$([ "$state" = down ] && echo 0 || echo 1)" && rm -f "$T"/calls/* && t_run "$run" && t_eq "$how:$state:$t_rc:$(changes)" "$how:$state:0:"; done
  clean && echo "# older" >>"$file" && echo "$u" >"$T/enable-fails" && echo "touch -d '-1 hour' $unitf $(drop "$a" "$r")" >"$db/no" && t_run "$run" && rm "$db/no" "$T/enable-fails" "$T"/calls/* && long 600 && echo "cp $T/proc/self/stat $T/proc/$pid/stat" >"$db/on/$u" && t_run "$run" && t_eq "$how:$t_rc:$(t_calls systemctl | grep -c "^try-restart $u$")" "$how:0:1"; [ "$p" = on ] || return 0
  # A name with a line break, or with the bracket that ends one, hides no age. One that cannot be told is not proven, though the process has all else.
  for name in $'a\nb) S 1' 'a) S 1 2 3 4' $'\n) \n'; do clean && long 90000 && printf '%s (%s) %s\n' "$pid" "$name" "$(sed 's/.*) //' "$T/proc/$pid/stat")" >"$T/proc/$pid/name" && mv "$T/proc/$pid/name" "$T/proc/$pid/stat" && echo "cp $T/proc/self/stat $T/proc/$pid/stat" >"$db/on/$u" && t_run "$run" && t_eq "$how:$name:$t_rc:$(t_calls systemctl | grep -c "^try-restart $u$")" "$how:$name:0:1"; done
  for bad in "" "$pid (a) S 1 2 3" "$(sed 's/ 9000000 / 9x /' "$T/proc/self/stat")"; do clean && echo "$bad" >"$T/proc/$pid/stat" && t_run "$run" && t_eq "$how:$bad:$t_rc:$(grep -c "$u: cannot tell from $T/proc/$pid/stat whether its main process $pid began before" <<<"$t_out"):$(tail -n 1 <<<"$t_out" | grep -c "$u is not proven to run with the fences")" "$how:$bad:1:1:1"; done
}
for how in ad:4322:on ad:4322:off op:4323:on op:4323:off; do side stays "$how"; done

t_case "the_first_run_on_a_host_upgraded_from_before_the_drop_in_stops_until_the_upstream_is_named_again"
upfresh && t_run "$bootstrap plugins alice --repo acme/widget $up" && t_eq "$t_rc" 0
# The shape an older release left: the unit carries the four upstream lines, with no drop in beside it. The unit's own
# credential lines are not read, so a run that names no upstream stops before any change and names the run that does.
rm -rf "$etc/systemd/system/tehas-ad-$a.service.d"
rc_refused 1 "$bootstrap plugins alice --repo acme/widget" "$unit and $(drop "$a") do not carry the four upstream lines bootstrap.sh writes, so its upstream is not kept"
t_contains "$t_out" "run sudo ./bootstrap.sh plugins <user> with --upstream and the instance's upstream settings, or --upstream direct; nothing was changed"
t_run "$bootstrap plugins alice --repo acme/widget $up"
t_eq "$t_rc:$(ls "$etc/systemd/system/tehas-ad-$a.service.d")" "0:zzzz-tehas.conf"
t_eq "$(fences "$(drop "$a")")" "$(fences "$unit")"

sides_end
t_done
