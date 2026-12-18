#!/usr/bin/env bash
# Tests for host/sandbox/kit-install: the code that puts a plugin's kit into
# the sandbox image at its build. KIT_ROOT and KIT_BIN are its seam, and the run
# is driven with a PATH of the case's own, so what answers to command -v is what
# the case placed there: the tools answer from a jailed folder of symlinks and
# curl is a stub handing out the archive the case made. Every file stands under
# $T. The laws of kit.json itself are Rust laws (console/core/src/plugin/kit.rs)
# and their tests; this file is for the installer: its refusals, its places.
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1

install_sh="$T_ROOT/host/sandbox/kit-install"

fsha() { sha256sum "$1" | cut -d" " -f1; } # <file>
# The case's world: the tools kit-install reaches for, jailed so the host's PATH
# never answers; the curl stub handing the archive below to the -o target,
# forge-1/bin/forge with a second member no kit may take (link makes the named
# member a link); and the kit of the names given (empty for none), whose
# program file marks $T/RAN if anything ever runs it.
prep() { # <prog|''> <tool|''> [member] [tool-sha] [plain|link]
  rm -rf "${T:?}/usrbin" "${T:?}/bin" "${T:?}/calls" "${T:?}/src" "${T:?}/kit"
  mkdir -p "$T/usrbin" "$T/bin" "$T/calls" "$T/src/forge-1/bin" "$T/kit/bin"
  local c prog=${1:-} tool=${2:-} member=${3:-forge-1/bin/forge} tsha=${4:-} psha=
  for c in cat chmod cp cut grep gzip head install ln mkdir mktemp rm sha256sum sh sort tar uniq jq; do
    ln -s "$(command -v "$c")" "$T/usrbin/$c"
  done
  # The stub of the fetch is written from a quoted page and takes its archive
  # by the exported path of the case, so no variable of the stub reads expands
  # when the stub is written and the checker sees the body as it is.
  local curl_body
  curl_body=$(cat <<'STUB'
prev=""; for a in "$@"; do [ "$prev" = -o ] && cp "${TEHAS_TOOL:?the case offers no archive}" "$a"; prev=$a; done
STUB
)
  t_stub curl "$curl_body"
  printf '#!/bin/sh\necho tool >%s\n' "'$T/RAN2'" >"$T/src/forge-1/bin/forge"
  printf 'a member no kit names\n' >"$T/src/forge-1/README"
  if [ "${5:-plain}" = link ]; then
    rm -f "$T/src/forge-1/bin/forge"
    ln -s ../README "$T/src/forge-1/bin/forge"
  fi
  tar -czf "$T/tool.tgz" -C "$T/src" forge-1
  if [ -n "$prog" ]; then
    printf '#!/bin/sh\necho ran >%s\n' "'$T/RAN'" >"$T/kit/bin/$prog"
    psha=$(fsha "$T/kit/bin/$prog")
  fi
  [ -n "$tool" ] && [ -z "$tsha" ] && tsha=$(fsha "$T/tool.tgz")
  jq -n --arg prog "$prog" --arg psha "$psha" --arg tool "$tool" --arg tsha "$tsha" \
    --arg member "$member" \
    '{kit: 1,
      programs: (if $prog == "" then [] else
        [{name: $prog, path: ("dist/kit/bin/" + $prog), sha256: $psha}] end),
      tools: (if $tool == "" then [] else
        [{name: $tool, url: ("https://tool.example/" + $tool + ".tgz"),
          sha256: $tsha, member: $member}] end),
      env_prefixes: ["FORGE_"]}' >"$T/kit/kit.json"
  :
}
# The installer, driven: folders cleared, PATH jailed in the snippet, hash given or the kit's.
run_install() { # [hash]
  local root=$T/root bin=$T/binhash hash=${1-$(fsha "$T/kit/kit.json")}
  rm -rf "$root" "$bin" "$T/RAN" "$T/RAN2"
  mkdir -p "$bin"
  t_run "export PATH='$T/bin:$T/usrbin' KIT_ROOT='$root' KIT_BIN='$bin' TEHAS_TOOL='$T/tool.tgz'
sh '$install_sh' '$T/kit' '$hash'"
}
untouched() {
  t_eq "$([ -d "$T/root" ] && find "$T/root" -type f | wc -l || echo 0)" "0"
  t_eq "$(find "$T/binhash" -mindepth 1 | wc -l)" "0"
}

t_case "a kit.json that answers another hash is refused and nothing is written"
prep kitprog kittool
run_install "0000000000000000000000000000000000000000000000000000000000000000"
t_eq "$t_rc" 1
t_contains "$t_out" "kit.json is not the hash the build was given"
untouched
t_eq "$(t_calls curl)" ""

t_case "a program that answers no record hash, or stands not at all, is refused"
prep kitprog ""
printf 'a byte more\n' >>"$T/kit/bin/kitprog"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "kitprog is not the hash its record names"
untouched
prep kitprog ""
rm -f "$T/kit/bin/kitprog"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "holds no bin/kitprog"
untouched

t_case "a name that already answers on PATH is refused: a kit replaces no program of the image"
prep kitprog ""
printf '#!/bin/sh\nexit 0\n' >"$T/bin/kitprog"
chmod 755 "$T/bin/kitprog"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "kitprog already answers in the image"
untouched

t_case "a member that is a link, leaves its folder, or is absent, or an http address, is refused"
prep "" kittool "" "" link
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "member that is a link"
untouched
prep "" kittool "../evil"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "leaves its folder"
untouched
prep "" kittool "forge-1/bin/nothere"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "the archive does not hold"
untouched
prep "" kittool
sed -i 's|https://tool.example/|http://tool.example/|' "$T/kit/kit.json"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "no https address"
untouched
t_eq "$(t_calls curl)" ""

t_case "an archive that answers no record hash is refused, and no half kit is left"
prep kitprog kittool "forge-1/bin/forge" "0000000000000000000000000000000000000000000000000000000000000000"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "kittool is not the archive its record names"
t_eq "$(t_calls curl | wc -l)" "1"
untouched

t_case "the whole kit goes into one folder, the program linked onto the path, and nothing runs"
prep kitprog kittool
run_install
t_eq "$t_rc" 0
t_eq "$(cd "$T/root" && find . | LC_ALL=C sort | tr '\n' ' ')" ". ./bin ./bin/kitprog ./kittool "
t_eq "$(stat -c %a "$T/root") $(stat -c %a "$T/root/kittool") $(stat -c %a "$T/root/bin/kitprog")" "755 755 755"
t_eq "$(readlink "$T/binhash/kitprog")" "$T/root/bin/kitprog"
# The tool is the named member alone, curl ran once under the Dockerfile's
# own bounds, and nothing ran: no marker file stands.
t_eq "$(cat "$T/root/kittool")" "$(cat "$T/src/forge-1/bin/forge")"
t_eq "$([ -e "$T/root/README" ] && echo there)" ""
t_contains "$(t_calls curl)" "--connect-timeout 20"
t_eq "$([ -e "$T/RAN" ] || [ -e "$T/RAN2" ] && echo ran)" ""

t_case "a kit of the image's own gh leaves the image's gh out"
prep gh ""
printf '#!/bin/sh\nexit 0\n' >"$T/bin/gh"
chmod 755 "$T/bin/gh"
rm -rf "${T:?}/root"
# KIT_BIN stands where the image's gh does, so its copies go before the name.
t_run "export PATH='$T/bin:$T/usrbin' KIT_ROOT='$T/root' KIT_BIN='$T/bin'
sh '$install_sh' '$T/kit' '$(fsha "$T/kit/kit.json")'"
t_eq "$t_rc" 0
t_eq "$(cat "$T/root/bin/gh")" "$(cat "$T/kit/bin/gh")"
t_eq "$(readlink "$T/bin/gh")" "$T/root/bin/gh"

t_case "a kit.json with the lists absent, or none at all, installs nothing and ends 0"
prep "" ""
run_install
t_eq "$t_rc" 0
untouched
t_eq "$(t_calls curl)" ""
rm -f "$T/kit/kit.json"
run_install ""
t_eq "$t_rc" 0
t_contains "$t_out" "no kit named, nothing to install"
untouched

t_case "the empty hash the Dockerfile hands a release of no kit installs nothing and ends 0"
prep "" ""
rm -rf "$T/kit"
mkdir -p "$T/kit"
run_install ""
t_eq "$t_rc" 0
t_contains "$t_out" "no kit named, nothing to install"
untouched

t_case "a kit.json in the folder with no hash named is refused"
prep kitprog kittool
run_install ""
t_eq "$t_rc" 1
t_contains "$t_out" "kit.json is not the hash"
untouched

t_case "a hash named and no kit.json in the folder is refused: the named kit is not there"
prep kitprog kittool
hash=$(fsha "$T/kit/kit.json")
rm -f "$T/kit/kit.json"
run_install "$hash"
t_eq "$t_rc" 1
t_contains "$t_out" "holds no kit.json"
untouched

t_case "a program or tool name that is not one plain word is refused before its row is read"
prep kitprog ""
sed -i 's|kitprog|evil/prog|g' "$T/kit/kit.json"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "is not one plain word"
untouched
t_eq "$(t_calls curl)" ""
prep "" kittool
sed -i 's|kittool|evil..tool|g' "$T/kit/kit.json"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "is not one plain word"
untouched
t_eq "$(t_calls curl)" ""

t_case "a kit that names one name twice is refused"
prep kitprog kittool
j=$(jq '.tools += [{name: "kitprog", url: "https://tool.example/twice.tgz",
  sha256: "0000000000000000000000000000000000000000000000000000000000000000",
  member: "forge-1/bin/forge"}]' "$T/kit/kit.json")
printf '%s\n' "$j" >"$T/kit/kit.json"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "names one name twice"
untouched

t_case "a member that begins with a dash is refused before anything is fetched"
prep "" kittool "-forge"
run_install
t_eq "$t_rc" 1
t_contains "$t_out" "names a member no plain path"
t_eq "$(t_calls curl)" ""
untouched

t_case "the image's own gh leaves only after every name has passed its check"
prep gh ""
printf '#!/bin/sh\nexit 0\n' >"$T/kit/bin/thatprog"
psha=$(fsha "$T/kit/bin/thatprog")
j=$(jq --arg p "$psha" '.programs += [{name: "thatprog",
  path: "dist/kit/bin/thatprog", sha256: $p}]' "$T/kit/kit.json")
printf '%s\n' "$j" >"$T/kit/kit.json"
printf '#!/bin/sh\nexit 0\n' >"$T/bin/thatprog"
chmod 755 "$T/bin/thatprog"
printf '#!/bin/sh\nexit 0\n' >"$T/bin/gh"
chmod 755 "$T/bin/gh"
t_run "export PATH='$T/bin:$T/usrbin' KIT_ROOT='$T/root' KIT_BIN='$T/bin'
sh '$install_sh' '$T/kit' '$(fsha "$T/kit/kit.json")'"
t_eq "$t_rc" 1
t_contains "$t_out" "thatprog already answers in the image"
t_eq "$([ -e "$T/bin/gh" ] && echo there)" "there"
t_eq "$([ -d "$T/root" ] && find "$T/root" -type f | wc -l || echo 0)" "0"

t_case "shellcheck -s sh reads the installer"
t_run "shellcheck -s sh '$install_sh'"
t_eq "$t_rc" 0

t_done
