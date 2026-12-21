#!/usr/bin/env bash
# Tests for host/release/install, the installer a release carries, and for
# host/release/get, the script that fetches a release and runs it: the key the
# two check with is the repository's, a failed check puts nothing in the user's
# home and runs no installer, and a good tarball, engine and front included, is
# placed as versions/<version> with current at it after bootstrap.sh root ran.
# id, getent and chown are stubs; minisign takes a signature file that begins
# "signed" and answers -Q with its last line; the curl of get's cases copies a
# release from the test's own directory, so no case reaches the network.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

installer=$T_ROOT/host/release/install
rel=$T/release
bob=$T/home/bob

# The asset name the installer of a machine asks for, the same choice the script
# makes. A case names the machine; a case that names none means this host's own.
asset_for() { # [machine]
  printf 'tehas-%s-linux-%s.tar.gz\n' "${VER:-v1.0.0}" "$(arch_of "${1:-$(uname -m)}")" || return 1
}

# The architecture words of host/release/install, the same choice as
# console/ops/src/update/release.rs. The installer is a standalone
# script, so the test names them too rather than sourcing either.
arch_of() { # <machine>
  case "$1" in
    x86_64 | amd64) printf 'x86_64\n' ;;
    *) return 1 ;;
  esac
}

make_release() { # [machine]
  local v=${VER:-v1.0.0}
  local src=$T/src/tehas-$v name
  name=$(asset_for "${1:-$(uname -m)}") || return 1
  rm -rf "$T/src" "$rel"
  mkdir -p "$src/bin" "$src/libexec/engine" "$src/libexec/front" "$rel"
  echo "$v" >"$src/VERSION"
  printf '#!/bin/sh\nprintf "bootstrap %%s\\n" "$*" >>"%s/calls/bootstrap"\nprintf "%%s\\n" "$@" >"%s/calls/bootstrap-args"\n[ -z "${BOOT_SIG:-}" ] || kill -s "$BOOT_SIG" "$PPID"\nexit "${BOOT_RC:-0}"\n' "$T" "$T" >"$src/bootstrap.sh"
  chmod +x "$src/bootstrap.sh"
  for f in bin/tehas libexec/engine/engine.wasm libexec/front/tehas-front; do echo tehas >"$src/$f"; done
  tar -czf "$rel/$name" -C "$T/src" "tehas-$v"
  (cd "$rel" && sha256sum "$name" >"$name.sha256")
  printf 'signed\ntehas %s %s\n' "$v" "$name" >"$rel/$name.minisig"
}

stubs() { # [machine, as uname -m answers it]
  rm -rf "$bob" "$T/calls"/* "$T/stage"
  mkdir -p "$bob" "$T/stage"
  T_ENV=("TEHAS_INSTALL_STAGE=$T/stage")
  t_stub uname "echo ${1:-$(uname -m)}"
  t_stub id 'case "$1" in -u) echo "${UID_IS:-0}" ;; -gn) echo staff ;; esac'
  t_stub getent "echo \"bob:x:1001:1001::$bob:/bin/bash\""
  t_stub chown
  t_stub stat 'b=""
for a in "$@"; do b=$a; done
[ "$1" = -c ] && [ "$2" = "%u %a" ] || exec /usr/bin/stat "$@"
case " ${BASE_BAD:-} " in *" $b "*) echo "1000 755" ;; *) echo "${BASE_STAT:-0 755}" ;; esac'
  t_stub minisign 'x=""; prev=""
for a in "$@"; do [ "$prev" != -x ] || x=$a; prev=$a; done
[ "$(head -n 1 "$x")" = signed ] && case " $* " in *" -Q "*) tail -n 1 "$x" ;; esac'
}

t_case "the key the installer and get check with is host/release/minisign.pub"
key=$(cat "$T_ROOT/host/release/minisign.pub")
for script in "$installer" "$T_ROOT/host/release/get"; do
  embedded=$(sed -n "/^pubkey='/,/'\$/p" "$script" | sed "s/^pubkey='//; s/'\$//")
  t_eq "$embedded" "$key"
done

t_case "the manual's minisign command carries the base64 line of host/release/minisign.pub"
t_eq "$(grep -m1 -o 'RWSK[A-Za-z0-9+/=]*' "$T_ROOT/host/docs/tools-releases.md")" "$(sed -n 2p "$T_ROOT/host/release/minisign.pub")"

t_case "no tracked file outside the changelog and the audits names the loose installer"
# The address is split so the law's own file holds no match for it.
loose='releases/latest/down'"load/install"
t_eq "$(git -C "$T_ROOT" grep -l "$loose" -- ':!CHANGELOG.md' ':!changelog.d' ':!docs/audits' || true)" ""

t_case "a good release is placed in the user's home after bootstrap.sh root"
make_release
stubs
t_run "sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 0
t_eq "$(t_calls bootstrap)" "bootstrap root bob"
t_eq "$(readlink "$bob/tehas/current")" versions/v1.0.0
t_eq "$(cat "$bob/tehas/versions/v1.0.0/VERSION")" v1.0.0
t_eq "$(cat "$bob/tehas/versions/v1.0.0/libexec/"{engine/engine.wasm,front/tehas-front} | tr '\n' ' ')" "tehas tehas "
t_eq "$(cat "$bob/tehas/state/release-history")" v1.0.0
t_contains "$(t_calls chown)" "-h bob:staff $bob/tehas/current"
t_contains "$(t_calls minisign)" "-m "
t_contains "$t_out" "now run, as bob: ~/tehas/current/bin/tehas setup"

t_case "the upstream options reach bootstrap.sh root unchanged, the pins one argument"
P1=$(printf 'a%.0s' {1..64}) P2=$(printf 'b%.0s' {1..64})
stubs
t_run "sh '$installer' --from '$rel' --version v1.0.0 --upstream-cert-key /etc/tehas/upstream/bob/a.key --upstream https://adapter.example.org:8443 --upstream-spki '$P1 $P2' --upstream-cert /etc/tehas/upstream/bob/a.crt bob"
t_eq "$t_rc:$(cat "$T/calls/bootstrap-args")" "0:root
bob
--upstream
https://adapter.example.org:8443
--upstream-spki
$P1 $P2
--upstream-cert
/etc/tehas/upstream/bob/a.crt
--upstream-cert-key
/etc/tehas/upstream/bob/a.key"
stubs
t_run "sh '$installer' --from '$rel' --version v1.0.0 --upstream direct bob"
t_eq "$t_rc:$(t_calls bootstrap)" "0:bootstrap root bob --upstream direct"

t_case "an upstream option out of its form or set, twice, or with --no-bootstrap is usage, before any download"
ok="--upstream https://a.org --upstream-spki $P1 --upstream-cert /e/c.pem --upstream-cert-key /e/k.pem"
upargs() { local u=https://a.org p=$P1 c=/e/c.pem k=/e/k.pem; case $1 in --upstream) u=$2 ;; --upstream-spki) p=$2 ;; --upstream-cert) c=$2 ;; *) k=$2 ;; esac; printf -- '--upstream %q --upstream-spki %q --upstream-cert %q --upstream-cert-key %q' "$u" "$p" "$c" "$k"; } # <option> <value>: the four, that one replaced
for bad in "--upstream:http://a.org" "--upstream:https://A.org" "--upstream:https://192.0.2.1" "--upstream:https://a.0x1f" "--upstream:https://0x1f" "--upstream:https://a.org:" "--upstream:https://a.org:65536" "--upstream:https://a.org/" "--upstream-spki:${P1^^}" "--upstream-spki:$P1 $P1" "--upstream-cert:/e/../c" "--upstream-cert:/e//c" "--upstream-cert-key:/e/%h" "--upstream-cert-key:/e/a
b" "--upstream-cert-key:e/k"; do
  stubs
  t_run "sh '$installer' --from '$rel' --version v1.0.0 $(upargs "${bad%%:*}" "${bad#*:}") bob"
  t_eq "$t_rc:$(t_calls bootstrap)$(t_calls minisign)" "64:"
  t_contains "$t_out" "${bad%%:*} takes "
done
t_contains "$t_out" "expected an absolute path"
n="needs --upstream-spki, --upstream-cert and --upstream-cert-key"
for args in "--upstream direct --upstream direct|--upstream is given twice" "--upstream direct --upstream-cert /e/c.pem|takes no other upstream option" "--upstream-spki $P1|go with --upstream <https address>" "${ok% --upstream-cert-key*}|$n" "${ok/--upstream-spki $P1 /}|$n" "$ok --no-bootstrap|--no-bootstrap leaves out" "--no-bootstrap --upstream direct|--no-bootstrap leaves out"; do
  stubs
  t_run "sh '$installer' --from '$rel' --version v1.0.0 ${args%|*} bob"
  t_eq "$t_rc:$(t_calls bootstrap)$(t_calls minisign)" "64:"
  t_contains "$t_out" "${args#*|}"
done

t_case "--no-bootstrap places the release and runs no bootstrap.sh"
stubs
t_run "sh '$installer' --from '$rel' --version v1.0.0 --no-bootstrap bob"
t_eq "$t_rc" 0
t_eq "$(t_calls bootstrap)" ""
t_eq "$(readlink "$bob/tehas/current")" versions/v1.0.0

t_case "a bad signature puts nothing in the home and runs no bootstrap.sh"
name=$(asset_for)
stubs
echo forged >"$rel/$name.minisig"
t_run "sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "is not signed by the tehas release key"
t_eq "$(t_calls bootstrap)" ""
t_eq "$(ls -A "$bob")" ""

t_case "a tarball that does not match its .sha256 is refused"
make_release
name=$(asset_for)
stubs
echo tampered >>"$rel/$name"
t_run "sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "does not match its .sha256"
t_eq "$(ls -A "$bob")" ""

t_case "a failed bootstrap.sh puts nothing in the home"
make_release
stubs
t_run "BOOT_RC=1 sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "bootstrap.sh root bob failed"
t_eq "$(ls -A "$bob")" ""

t_case "the tree is staged root's to write and the login user's to reach, whatever TMPDIR says"
make_release
stubs
name=$(asset_for)
printf '%s\n' '#!/bin/bash' 'printf "bootstrap %s\n" "$*" >>"'"$T"'/calls/bootstrap"' \
  'd=$(cd "$(dirname "$0")/../.." && pwd)' 'while :; do' \
  '  m=$(stat -c %a "$d")' '  { [ $((8#$m & 8#022)) = 0 ] && [ $((8#$m & 8#001)) = 1 ]; } || { echo "walk: $d mode $m" >&2; exit 1; }' \
  '  [ "$(dirname "$d")" = "$WALK_STOP" ] && break' '  d=$(dirname "$d")' 'done' \
  >"$T/src/tehas-v1.0.0/bootstrap.sh"
chmod +x "$T/src/tehas-v1.0.0/bootstrap.sh"
tar -czf "$rel/$name" -C "$T/src" tehas-v1.0.0
(cd "$rel" && sha256sum "$name" >"$name.sha256")
mkdir -p "$T/loose" && chmod 1777 "$T/loose"
t_run "WALK_STOP='$T' TMPDIR='$T/loose' sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 0
t_eq "$(t_calls bootstrap)" "bootstrap root bob"
t_eq "$(stat -c %a "$T/stage"):$(grep -o 'TEHAS_INSTALL_STAGE:-[^}]*' "$installer" | sed 's/.*:-//')" "755:/var/lib/tehas-install"

t_case "the knob cannot name a base the root part could be written through: the base is checked, it and every parent"
make_release
stubs
t_run "BASE_STAT='1000 755' sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "not root's alone to write"
t_eq "$(t_calls bootstrap)" ""
t_eq "$(ls -A "$T/stage")" ""
t_run "BASE_STAT='0 777' sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "not root's alone to write"
t_eq "$(t_calls bootstrap)" ""
t_eq "$(ls -A "$T/stage")" ""
t_run "BASE_BAD='$T' sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 1
t_contains "$t_out" "not root's alone to write"
t_eq "$(ls -A "$T/stage")" ""
# shellcheck source=/dev/null  # the installer's own lines, cut out at run time
sed -n '/^base_is_root_alone()/,/^}/p' "$installer" >"$T/check.sh" && . "$T/check.sh"
check_it() { base_is_root_alone "$1" && echo root || echo loose; }
t_eq "$(check_it /)" root
t_eq "$(check_it /usr)" root
mkdir -p "$T/own/under"; t_eq "$(check_it "$T/own/under")" loose

t_case "a relative staging base is refused with its reason, before anything is made"
stubs
t_run "cd '$T' && TEHAS_INSTALL_STAGE=rel sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc:$(t_calls bootstrap)$(ls -d "$T/rel" 2>/dev/null)" "1:"
t_contains "$t_out" "the staging base rel is not an absolute path"

t_case "a run ended by SIGINT or SIGTERM removes its staged tree and ends with the signal's status"
for sig in INT:130 TERM:143; do
  stubs
  t_run "BOOT_SIG=${sig%:*} env --default-signal=INT,TERM sh '$installer' --from '$rel' --version v1.0.0 bob"
  t_eq "$t_rc:$(t_calls bootstrap):$(ls -A "$T/stage")$(ls -A "$bob")" "${sig#*:}:bootstrap root bob:"
done

t_case "a prerelease is installed when --version names it"
VER=v1.0.0-beta.1 make_release
stubs
t_run "sh '$installer' --from '$rel' --version v1.0.0-beta.1 bob"
t_eq "$t_rc" 0
t_eq "$(readlink "$bob/tehas/current")" versions/v1.0.0-beta.1
t_run "sh '$installer' --from '$rel' --version v1.0.0-beta bob"
t_eq "$t_rc" 64
make_release

t_case "usage: not root, no user, --from without --version, a bad version"
stubs
t_run "UID_IS=1000 sh '$installer' --from '$rel' --version v1.0.0 bob"
t_eq "$t_rc" 64
t_contains "$t_out" "run this as root"
t_run "sh '$installer'"
t_eq "$t_rc" 64
t_run "sh '$installer' --from '$rel' bob"
t_eq "$t_rc" 64
t_contains "$t_out" "--from needs --version"
t_run "sh '$installer' --version latest bob"
t_eq "$t_rc" 64
t_run "sh '$installer' --from '$rel' --version v1.0.0 root"
t_eq "$t_rc" 64

# The asset of the machine this host is: each case makes the release of that
# machine and hands over the directory holding it, so a run that asked for
# another name would find no file there and say so.
for machine in x86_64 amd64; do
  t_case "on a machine whose uname -m says $machine, the installer takes that asset"
  make_release "$machine"
  stubs "$machine"
  t_run "sh '$installer' --from '$rel' --version v1.0.0 bob"
  t_eq "$t_rc" 0
  t_contains "$t_out" "$(asset_for "$machine") matches its .sha256 and its signature"
  t_eq "$(readlink "$bob/tehas/current")" versions/v1.0.0
done

# Releases are built for x86_64 only, so an arm machine is refused with the
# reason, not with a download that cannot find its asset.
for machine in riscv64 aarch64 arm64; do
  t_case "a machine whose uname -m says $machine has no release and stops before the download"
  make_release
  stubs "$machine"
  t_run "sh '$installer' --from '$rel' --version v1.0.0 bob"
  t_eq "$t_rc" 1
  t_contains "$t_out" "releases are published for x86_64 only, and uname -m says $machine"
  t_lacks "$t_out" "matches its .sha256"
  t_eq "$(t_calls bootstrap)" ""
  t_eq "$(ls -A "$bob")" ""
done

# get. The three files of the release are served by a curl stub that copies
# them from the test's directory, and the tarball holds a stub installer that
# records the arguments get hands it in $T/calls/handed.
get=$T_ROOT/host/release/get

make_get_release() { # the release of get's cases: the tarball carries the stub installer
  local v=${VER:-v1.0.0} name src
  src=$T/src/tehas-$v
  name=$(asset_for) || return 1
  rm -rf "$T/src" "$rel"
  mkdir -p "$src/host/release" "$rel"
  echo "$v" >"$src/VERSION"
  printf '#!/bin/sh\nprintf "%%s\\n" "$*" >>"%s/calls/handed"\nexit "${HANDED_RC:-0}"\n' "$T" >"$src/host/release/install"
  chmod 755 "$src/host/release/install"
  tar -czf "$rel/$name" -C "$T/src" "tehas-$v"
  (cd "$rel" && sha256sum "$name" >"$name.sha256")
  printf 'signed\ntehas %s %s\n' "$v" "$name" >"$rel/$name.minisig"
}

get_stubs() { # curl answers a GET by copying the named file from $T/release
  stubs
  t_stub curl 'o="" prev=""
for a in "$@"; do [ "$prev" != -o ] || o=$a; prev=$a; done
[ -n "$o" ] || exit 2
f=${a##*/}
[ -f "$T/release/$f" ] || exit 22
cp "$T/release/$f" "$o"'
}

t_case "get refuses a tarball that does not match its .sha256, and no installer runs"
make_get_release
get_stubs
name=$(asset_for)
echo tampered >>"$rel/$name"
t_run "sh '$get' --version v1.0.0 boss"
t_eq "$t_rc" 1
t_contains "$t_out" "does not match its .sha256"
t_eq "$(t_calls handed)" ""

t_case "get refuses a .minisig it does not accept, and no installer runs"
make_get_release
get_stubs
name=$(asset_for)
echo forged >"$rel/$name.minisig"
t_run "sh '$get' --version v1.0.0 boss"
t_eq "$t_rc" 1
t_contains "$t_out" "is not signed by the tehas release key"
t_eq "$(t_calls handed)" ""

t_case "get hands the checked release to the tarball's installer, with --from, --version and the passed arguments"
make_get_release
get_stubs
t_run "sh '$get' --version v1.0.0 --no-bootstrap boss"
t_eq "$t_rc" 0
t_contains "$t_out" "matches its .sha256 and its signature"
handed=$(t_calls handed)
t_contains "$handed" "--from $T/tmp/tehas-get."
t_contains "$handed" "--version v1.0.0 --no-bootstrap boss"

# A tar listing is split on spaces, so an owner name with a space shifts its
# fields: what must stand is the extracted path, a regular file and no link,
# even when a later member of the same name replaced the installer with one.
make_get_link_release() { # the release of get's cases, with a link member of the installer's name after the regular one
  local v=${VER:-v1.0.0} name
  name=$(asset_for) || return 1
  make_get_release
  tar -cf "$T/get-link.tar" -C "$T/src" "tehas-$v"
  ln -sf /etc/hostname "$T/src/tehas-$v/host/release/install"
  tar --append --owner='a b' -f "$T/get-link.tar" -C "$T/src" "tehas-$v/host/release/install"
  gzip -c "$T/get-link.tar" >"$rel/$name"
  (cd "$rel" && sha256sum "$name" >"$name.sha256")
}

t_case "a signed tarball whose installer member is followed by a link of the same name is refused, and no installer runs"
make_get_link_release
get_stubs
t_run "sh '$get' --version v1.0.0 boss"
t_eq "$t_rc" 1
t_contains "$t_out" "holds no regular installer"
t_eq "$(t_calls handed)" ""

t_case "get refuses a tarball with no installer member, and no installer runs"
make_get_release
name=$(asset_for)
rm "$T/src/tehas-v1.0.0/host/release/install"
tar -czf "$rel/$name" -C "$T/src" "tehas-v1.0.0"
(cd "$rel" && sha256sum "$name" >"$name.sha256")
get_stubs
t_run "sh '$get' --version v1.0.0 boss"
t_eq "$t_rc" 1
t_contains "$t_out" "could not unpack the installer"
t_eq "$(t_calls handed)" ""

t_case "get refuses a .sha256 that names another file, and no installer runs"
make_get_release
name=$(asset_for)
{ read -r h _; printf '%s  %s\n' "$h" other.tar.gz; } <"$rel/$name.sha256" >"$rel/next"
mv "$rel/next" "$rel/$name.sha256"
get_stubs
t_run "sh '$get' --version v1.0.0 boss"
t_eq "$t_rc" 1
t_contains "$t_out" "does not name $name"
t_eq "$(t_calls handed)" ""

t_case "get refuses --from in any form before any download, and the fake curl records nothing"
for a in --from '--from=/tmp/dir'; do
  get_stubs
  t_run "sh '$get' --version v1.0.0 $a boss"
  t_eq "$t_rc" 64
  t_contains "$t_out" "belongs to the release installer"
  t_eq "$(t_calls curl)" ""
done

t_done
