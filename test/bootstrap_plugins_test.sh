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
T_ENV=(BOOTSTRAP_ETC="$etc" BOOTSTRAP_VAR="$var" PATH="$T/bin:/usr/bin:/bin")

# The accounts and groups in /etc-shaped files; the owner and mode of a path
# in $db/own, one file a path, "<uid> <gid> <mode>", root's 755 when none.
t_stub id 'case "$*" in -u) cat "$T/db/uid" ;; *) grep -q "^$1:" "$T/db/passwd" ;; esac'
t_stub getent 'line=$(grep "^$2:" "$T/db/$1") || exit 2; printf "%s\n" "$line"'
t_stub groupadd 'n=$(($(wc -l <"$T/db/group") + 900)); echo "${!#}:x:$n:" >>"$T/db/group"'
t_stub useradd 'n=$(($(wc -l <"$T/db/group") + 900)); c=""; while [ $# -gt 1 ]; do [ "$1" != --comment ] || c=$2; shift; done
echo "$1:x:$n:$n:$c:/nonexistent:/usr/sbin/nologin" >>"$T/db/passwd"; echo "$1:x:$n:" >>"$T/db/group"'
t_stub usermod 'sed -i -e "/^$2:/{s/:\$/:$3/;t" -e "s/\$/,$3/}" "$T/db/group"'
t_stub runuser 'while [ "$1" != -- ]; do shift; done; shift; exec "$@"'
t_stub stat 'f=$T/db/own/$(printf %s "${!#}" | tr / %); if [ -f "$f" ]; then cat "$f"; else echo "0 0 755"; fi'
t_stub chown 'f=$T/db/own/$(printf %s "$2" | tr / %); o=$(cat "$f" 2>/dev/null || echo "0 0 755")
u=$(getent passwd "${1%%:*}" | cut -d: -f3); g=$(getent group "${1#*:}" | cut -d: -f3)
echo "$u $g ${o##* }" >"$f"'
t_stub chmod 'f=$T/db/own/$(printf %s "$2" | tr / %); o=$(cat "$f" 2>/dev/null || echo "0 0 755"); echo "${o% *} $1" >"$f"'
t_stub visudo 'grep -v "^#" "$2" | grep -qvE "^[a-z_][a-z0-9_-]* ALL=\(root\) NOPASSWD: /usr/bin/systemctl (start|stop|restart) tehas-(ad|op|af)-[0-9a-f]{8}\.service$" && exit 1; exit 0'
t_stub systemctl

# A host with alice and bob, no records and nothing of the plugin part.
fresh() {
  rm -rf "$etc" "$var" "$db" "$T"/calls/* "$T/srv" "$T/alice" "$T/bob"
  mkdir -p "$db/own" "$etc" "$var" "$T/srv/a" "$T/srv/a-3p" "$T/alice/.config/tehas" "$T/bob/.config/tehas"
  echo 0 >"$db/uid"
  printf '%s\n' "root:x:0:0:root:/root:/bin/bash" "alice:x:1001:1001::$T/alice:/bin/bash" "bob:x:1002:1002::$T/bob:/bin/bash" >"$db/passwd"
  printf '%s\n' "root:x:0:" "alice:x:1001:" "bob:x:1002:" >"$db/group"
  instance alice "$T/srv/a"
  instance bob "$T/srv/a-3p"
}
instance() { printf '%s\n' "$2" >"$T/$1/.config/tehas/instance-dir"; }
id_of() { printf '%s' "$1" | sha256sum | cut -c1-8; }
owner() { cat "$db/own/$(printf %s "$1" | tr / %)" 2>/dev/null; }
uid() { getent_db passwd "$1" 3; }
gid() { getent_db group "$1" 3; }
getent_db() { grep "^$2:" "$db/$1" | cut -d: -f"$3"; }
# What the host holds: every account, group, owner and file of the part.
state() { cat "$db/passwd" "$db/group"; grep -r . "$db/own" "$etc" | sort; }
changes() { for c in useradd groupadd usermod chown chmod visudo systemctl; do t_calls "$c"; done; }

a=$(id_of "$T/srv/a")
b=$(id_of "$T/srv/a-3p")

t_case "plugins makes the users, the group, the directories, the units and the rule of an instance"
fresh
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 0
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"
t_eq "$(getent_db passwd "tehas-ad-$a" 5)" "tehas ad $a"
t_eq "$(getent_db passwd "tehas-op-$a" 7)" /usr/sbin/nologin
t_eq "$(getent_db group "tehas-$a" 4)" alice
t_eq "$(owner "$var/tehas/$a/view")" "1001 $(gid "tehas-op-$a") 750"
t_eq "$(owner "$var/tehas/$a/sock")" "$(uid "tehas-ad-$a") $(gid "tehas-$a") 2750"
t_eq "$(owner "$var/tehas/$a/fetch")" "0 $(gid "tehas-$a") 770"
t_eq "$(owner "$var/tehas/$a/staged")" "$(uid "tehas-ad-$a") $(gid "tehas-$a") 750"
t_eq "$(owner "$var/tehas/$a/op")" "$(uid "tehas-op-$a") $(gid "tehas-op-$a") 700"
# The operator's user is in no group that opens the adapter host's sockets.
t_lacks "$(getent_db group "tehas-$a" 4)" "tehas-op-$a"
t_eq "$(ls "$etc/systemd/system")" "tehas-ad-$a.service
tehas-af-$a.service
tehas-af-$a.timer
tehas-op-$a.service"
unit=$etc/systemd/system/tehas-ad-$a.service
t_contains "$(cat "$unit")" "User=tehas-ad-$a"
t_contains "$(cat "$unit")" "ProtectHome=tmpfs"
t_contains "$(cat "$unit")" "BindReadOnlyPaths=$T/alice/tehas/libexec"
t_eq "$(grep ^InaccessiblePaths= "$unit")" "InaccessiblePaths=-$T/alice/.config/tehas -$T/alice/tehas/state -$T/srv/a"
t_eq "$(grep -h ^InaccessiblePaths= "$etc"/systemd/system/*.service | tr ' =' '\n' | grep -vc '^-\|^InaccessiblePaths$')" 0
t_eq "$(grep -c '^LimitCORE=0$\|^MemorySwapMax=0$' "$unit")" 2
t_contains "$(cat "$etc/systemd/system/tehas-op-$a.service")" "PrivateNetwork=yes"
t_contains "$(cat "$etc/systemd/system/tehas-af-$a.service")" "ReadOnlyPaths=$var/tehas/$a/fetch"
# A home outside /home and /root is emptied by a tmpfs of its own.
t_contains "$(cat "$unit")" "TemporaryFileSystem=$T/alice:ro"
t_lacks "$(cat "$etc"/systemd/system/*)" "@"
t_eq "$(grep -v '^#' "$etc/sudoers.d/tehas-$a")" "alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-ad-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-ad-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-ad-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-op-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl stop tehas-op-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl restart tehas-op-$a.service
alice ALL=(root) NOPASSWD: /usr/bin/systemctl start tehas-af-$a.service"
t_eq "$(t_calls systemctl)" "daemon-reload
enable --now tehas-ad-$a.service tehas-op-$a.service
enable --now tehas-af-$a.timer"
t_contains "$t_out" "plugin part done for the instance $a"

t_case "plugins run again changes nothing"
before=$(state)
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 0
t_eq "$(changes)" ""
t_eq "$(state)" "$before"

t_case "two instances in either order, each twice, keep a user, group, unit and owner of their own"
for order in "alice bob" "bob alice"; do
  fresh
  for login in $order $order; do
    t_run "$bootstrap plugins $login"
    t_eq "$t_rc" 0
  done
  first=$(state)
  for login in $order; do t_run "$bootstrap plugins $login"; done
  t_eq "$(state)" "$first"
  t_eq "$(cut -d: -f1 "$db/passwd" | sort | uniq -d)" ""
  t_eq "$(cut -d: -f1,3 "$db/group" | sort -t: -k2 | cut -d: -f2 | uniq -d)" ""
  t_eq "$(getent_db group "tehas-$b" 4)" bob
  t_eq "$(owner "$var/tehas/$b/view")" "1002 $(gid "tehas-op-$b") 750"
  t_eq "$(find "$etc/systemd/system" -type f | wc -l)" 8
  t_eq "$(cat "$etc/tehas/instances/$b")" "$T/srv/a-3p"
done

t_case "a user of a name of the set made otherwise stops the run before any change"
fresh
echo "tehas-op-$a:x:500:500:someone else:/home/x:/bin/bash" >>"$db/passwd"
echo "tehas-op-$a:x:500:" >>"$db/group"
before=$(state)
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_contains "$t_out" "the account tehas-op-$a is there and is not the op user of the instance $a"
t_eq "$(changes)" ""
t_eq "$(state)" "$before"

t_case "a group of the instance's name made before its record stops the run"
fresh
echo "tehas-$a:x:600:" >>"$db/group"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_contains "$t_out" "the group tehas-$a is there"
t_eq "$(changes)" ""
t_eq "$([ -e "$etc/tehas/instances/$a" ] && echo there)" ""

t_case "a role group with no account, an account, a unit or a directory not of the instance each stop the run"
for planted in "group:the group tehas-ad-$a is there without its account" \
  "comment:the account tehas-op-$a is there and is not the op user" \
  "unit:tehas-af-$a.timer is there and was not written for the instance $a" \
  "dir:view is there and is not alice:tehas-op-$a"; do
  fresh
  t_run "$bootstrap plugins alice"
  case ${planted%%:*} in
    group) sed -i "/^tehas-ad-$a:/d" "$db/passwd" && rm -rf "$var/tehas/$a" ;;
    comment) sed -i "s/^\(tehas-op-$a:x:[0-9]*:[0-9]*:\)[^:]*/\1someone/" "$db/passwd" ;;
    unit) sed -i 1d "$etc/systemd/system/tehas-af-$a.timer" ;;
    dir) echo "1002 1002 750" >"$db/own/$(printf %s "$var/tehas/$a/view" | tr / %)" ;;
  esac
  before=$(state)
  rm -f "$T"/calls/*
  t_run "$bootstrap plugins alice"
  t_eq "$t_rc" 1
  t_contains "$t_out" "${planted#*:}"
  t_eq "$(changes)" ""
  t_eq "$(state)" "$before"
done

t_case "an instance directory named with 40 characters gets 17-character names"
fresh
long=$T/srv/$(printf 'x%.0s' {1..40})
mkdir -p "$long"
# Named with a slash at the end, which the record leaves out.
instance alice "$long/"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 0
l=$(id_of "$long")
t_eq "$(grep -c "^tehas-..-$l:" "$db/passwd")" 2
t_eq "${#l}:$(getent_db passwd "tehas-ad-$l" 1 | wc -L)" "8:17"
t_eq "$(cat "$etc/tehas/instances/$l")" "$long"

t_case "a moved directory is refused until --move registers it again, and keeps its id"
fresh
t_run "$bootstrap plugins alice"
mv "$T/srv/a" "$T/srv/moved"
instance alice "$T/srv/moved"
before=$(state)
rm -f "$T"/calls/*
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_contains "$t_out" "--move $a $T/srv/moved"
t_eq "$(state)" "$before"
t_eq "$(changes)" ""
t_run "$bootstrap plugins alice --move $a $T/srv/moved"
t_eq "$t_rc" 0
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/moved"
t_eq "$(ls "$etc/tehas/instances")" "$a"
t_contains "$(cat "$etc/systemd/system/tehas-ad-$a.service")" " -$T/srv/moved"
t_eq "$(t_calls useradd)$(t_calls groupadd)" ""

t_case "--move refuses an id with no record, a directory still there, and a path recorded already"
fresh
t_run "$bootstrap plugins alice"
for args in "00000000 $T/srv/a-3p:no instance 00000000 is recorded" "$a $T/srv/a-3p:is still there" \
  "$a $T/srv/a:is the instance $a already" "nothex $T/srv/a-3p:not an instance id"; do
  before=$(state)
  t_run "$bootstrap plugins alice --move ${args%%:*}"
  t_eq "$t_rc" 1
  t_contains "$t_out" "${args#*:}"
  t_eq "$(state)" "$before"
done

t_case "a path with a newline or sudo rule syntax is refused, and changes nothing"
fresh
for bad in "$T/srv/a ALL=(ALL) NOPASSWD: ALL" "$T/srv/a,b" "$T/srv/%a" "$T/srv/../srv/a" "srv/a"; do
  mkdir -p "$T/srv/a ALL=(ALL) NOPASSWD: ALL" "$T/srv/a,b" "$T/srv/%a"
  instance alice "$bad"
  t_run "$bootstrap plugins alice"
  t_eq "$t_rc" 1
  t_contains "$t_out" "is not a plain path"
done
instance alice "$T/srv/a"
t_run "$bootstrap plugins alice"
t_run "$bootstrap plugins alice --move $a '$T/srv/a
b'"
t_eq "$t_rc" 1
t_contains "$t_out" "not a plain path"
t_eq "$(cat "$etc/tehas/instances/$a")" "$T/srv/a"

t_case "a parent of the view root a plugin user could write stops the run before any change"
for bad in "$var/tehas 0 0 775" "$var/tehas 1001 0 755" "$var 0 0 757" "$T 1002 0 755"; do
  fresh
  read -r p o <<<"$bad"
  mkdir -p "$p"
  echo "$o" >"$db/own/$(printf %s "$p" | tr / %)"
  before=$(state)
  t_run "$bootstrap plugins alice"
  t_eq "$t_rc" 1
  t_contains "$t_out" "$p must be root's"
  t_eq "$(changes)" ""
  t_eq "$(state)" "$before"
done

t_case "a programs' directory a plugin user could write stops the run; the login user's own is fine"
for bad in "libexec 1001 1001 775:0" "libexec 1001 1001 777:1" "libexec 1002 1002 755:1" "tehas 1001 0 775:0" "tehas 1001 50 775:1"; do
  fresh
  mkdir -p "$T/alice/tehas/libexec"
  read -r p o <<<"${bad%:*}"
  [ "$p" = libexec ] && p=$T/alice/tehas/libexec || p=$T/alice/tehas
  echo "$o" >"$db/own/$(printf %s "$p" | tr / %)"
  t_run "$bootstrap plugins alice"
  t_eq "$t_rc" "${bad#*:}"
  [ "${bad#*:}" = 0 ] || t_contains "$t_out" "$p must be root's or alice's"
done
fresh
mkdir -p "$T/alice/tehas"
ln -s /usr/bin "$T/alice/tehas/libexec"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_eq "$(changes)" ""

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
    login) echo "tehas-$a:x:1003:1003::$T/alice:/bin/bash" >>"$db/passwd" ;;
    # Its own comment, made by hand before the instance was recorded.
    made) echo "tehas-ad-$a:x:500:500:tehas ad $a:/nonexistent:/usr/sbin/nologin" >>"$db/passwd" && echo "tehas-ad-$a:x:500:" >>"$db/group" ;;
  esac
  [ "$clash" = login ] || mkdir -p "$T/srv/other"
  before=$(state)
  login=alice
  [ "$clash" != login ] || login=tehas-$a
  t_run "$bootstrap plugins $login"
  t_eq "$t_rc" 1
  t_contains "$t_out" "$want"
  t_eq "$(changes)" ""
  t_eq "$(state)" "$before"
done

t_case "a user with no instance directory yet gets nothing, and says so"
fresh
rm -rf "$T/srv/a"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 0
t_contains "$t_out" "alice has no instance at $T/srv/a yet"
t_eq "$(changes)$(ls "$etc")" ""

t_case "a rule visudo does not accept is not installed"
fresh
t_stub visudo 'exit 1'
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_contains "$t_out" "visudo does not accept the rule"
t_eq "$([ -e "$etc/sudoers.d/tehas-$a" ] && echo there)" ""
t_stub visudo 'grep -v "^#" "$2" | grep -qvE "^[a-z_][a-z0-9_-]* ALL=\(root\) NOPASSWD: /usr/bin/systemctl (start|stop|restart) tehas-(ad|op|af)-[0-9a-f]{8}\.service$" && exit 1; exit 0'

t_case "plugins must run as root, for a plain user that exists, and with the arguments it knows"
fresh
for args in "" "alice extra" "alice --move $a" "'bo ss'" "carol"; do
  t_run "$bootstrap plugins $args"
  t_eq "$t_rc:$(changes)" "$([ -z "$args" ] || [ "${args#alice }" != "$args" ] && echo 64 || echo 1):"
done
echo 1000 >"$db/uid"
t_run "$bootstrap plugins alice"
t_eq "$t_rc" 1
t_contains "$t_out" "must run as root"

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
t_run "$bootstrap root alice --root-only"
t_eq "$t_rc" 1
t_eq "$(t_calls apt-get)" ""
fresh
t_run "$bootstrap root alice --root-only --move"
t_eq "$t_rc" 64
t_run "$bootstrap root alice --root-only"
t_contains "$t_out" "plugin part done for the instance $a"
t_contains "$(t_calls apt-get)" "install"

t_done
