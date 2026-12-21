#!/usr/bin/env bash
# Tests for install.sh run from a tree unpacked from a release: it has no
# console/ to build from, so the programs the release carries are installed as
# they are, cargo is never asked, and a program the release does not carry
# leaves the installed one alone. The tree is packed by scripts/pack-release.sh
# from this checkout, with stub programs; the store's stub is a program, since
# install.sh runs it. Each is given the ELF header the pack reads from a
# program, which is what lets a stub be packed as one at all.
# shellcheck disable=SC2016  # stub bodies are expanded when the stub runs
# shellcheck source=test/lib.sh
. "$(dirname "$0")/lib.sh" || exit 1
# The pack is the xtask of this checkout, built once.
t_xtask || {
  echo "FAIL: $t_xtask_why"
  exit 1
}
# shellcheck source=test/install_lib.sh
. "$(dirname "$0")/install_lib.sh" || exit 1

build=$T/build
mkdir -p "$build"
# The header pack-release.sh reads, and no more of an ELF than that: the magic,
# 14 bytes of padding, then e_machine at offsets 18 and 19 - 0x3e for x86_64,
# little endian, the architecture this packs for by default and the one read
# from the file rather than from what the pack was told. The bytes of a program
# are the bytes of a release, so what the host installed is compared with the
# fixture by cmp: a command substitution would drop the nulls of the header.
elf_x86_64='\177ELF\000\000\000\000\000\000\000\000\000\000\000\000\000\000\076\000'
# A program of the machine this pack is not for: e_machine b700, which is what a
# refusal names beside the 3e00 the tarball's name promises.
elf_aarch64='\177ELF\000\000\000\000\000\000\000\000\000\000\000\000\000\000\267\000'
# A release's programs, as the pack is given them: the header, then what the
# host does with the file. The three that are only installed carry their text,
# which an assertion quotes back from the host's copy.
for p in console analytics mcp attach; do
  { printf '%b' "$elf_x86_64"; printf '%s of the release\n' "$p"; } >"$build/$p"
  chmod 755 "$build/$p"
done
# The store is the program install.sh runs, so its file has to answer to two
# readers at once: the pack, which asks the two bytes at offset 18 which machine
# the release is for, and the host, which runs the file it finds in libexec/. A
# file that opens with the magic is handed to the kernel first, and the kernel
# reads the whole file as an ELF and answers Exec format error - so a header in
# front of a script is a program no host can start. The two are kept apart the
# way a release keeps them apart in fact: the file the pack is handed is the
# header, and the file the tree and the host hold is the script t_stub writes,
# which records the call the case below reads back and answers as the store
# does. pack_tree puts the script into the tree it unpacks, since the pack
# copies into libexec/ whatever the pack was given.
{
  printf '%b' "$elf_x86_64"
  printf 'the store of the release\n'
} >"$build/store"
chmod 755 "$build/store"
t_stub store '
case $1 in
  init) echo "{\"api\":1,\"verb\":\"init\",\"ok\":true,\"schema\":1,\"created\":true}" ;;
  migrate) echo "{\"api\":1,\"verb\":\"migrate\",\"ok\":true,\"from\":1,\"to\":1,\"backup\":\"$T/tehas-1-0.db\"}" ;;
esac
'
# The script of PATH is the program the host runs. The one word the release's
# own copy of the store carries is put at its head, after the shebang, so the
# file the pack was handed and the file the host runs differ by the header alone
# and an assertion can compare the two with cmp.
{
  head -n 1 "$T/bin/store"
  printf '# store of the release\n'
  tail -n +2 "$T/bin/store"
} >"$T/bin/store.body"
mv "$T/bin/store.body" "$T/bin/store"
chmod 755 "$T/bin/store"
pack_tree() { # [pack arguments]
  rm -rf "$T/dist" "$T/rel"
  # No --arch, so the pack wants x86_64 programs, which the header above makes
  # these stubs. A refused pack writes no tarball, so its status is this one's.
  TEHAS_PACK_ROOT=$T_ROOT "$T_ROOT/scripts/pack-release.sh" v9.9.9 "$T/dist" --console "$build/console" \
    --commit "$T_COMMIT" "$@" >/dev/null || return 1
  mkdir -p "$T/rel"
  tar -xzf "$T/dist/tehas-v9.9.9-linux-x86_64.tar.gz" -C "$T/rel"
  # What the pack copied into the tree is the file it was handed for --store,
  # which is the header it reads and nothing else; the program the host runs is
  # the script of the same name, as a real release's is a program of one name.
  [ ! -e "$tree/libexec/store" ] || cp "$T/bin/store" "$tree/libexec/store"
  adapter_at "$tree"
  kit_at "$tree"
}
tree=$T/rel/tehas-v9.9.9
# The adapter trio, put where the pack puts it: the host, the component, and
# the table and operations beside it, with the pin and the entry that name them.
adapter_at() { # <tree>
  local pin=$1/api/adapter/component.pin entries=$1/api/plugins-default old
  mkdir -p "$1/libexec/adapter/dist"
  echo wasm >"$1/libexec/adapter/adapter.wasm"
  echo routes >"$1/libexec/adapter/dist/routes.json"
  echo ops >"$1/libexec/adapter/dist/operations.json"
  # The release's adapter program is the one the record of ids starts: a
  # child host of the case's world.
  th=$1 plant_home_child "$T/ids-world.json"
  old=$(sed -n 's/^component-sha256=//p' "$pin")
  sed -i "s/$old/$(sha256sum <"$1/libexec/adapter/adapter.wasm" | cut -d' ' -f1)/" "$pin" "$entries"
  sed -i "s/\"routes_sha256\": \"[0-9a-f]*\"/\"routes_sha256\": \"$(sha256sum <"$1/libexec/adapter/dist/routes.json" | cut -d' ' -f1)\"/" "$entries"
}
# The kit beside the trio, and the entry of the carried defaults patched to
# name its kit.json: the shape a release has when the pinned package carries
# a kit. The bits of the fixture files answer to nothing: the install names
# the modes of its own table.
kit_at() { # <tree>
  local tree=$1 hash
  mkdir -p "$tree/libexec/adapter/kit/bin"
  printf '#!/bin/sh\necho forge\n' >"$tree/libexec/adapter/kit/bin/forge"
  hash=$(sha256sum <"$tree/libexec/adapter/kit/bin/forge" | cut -d' ' -f1)
  printf '{"kit":1,"programs":[{"name":"forge","path":"dist/kit/bin/forge","sha256":"%s"}],"env_prefixes":["FORGE_"]}' "$hash" \
    >"$tree/libexec/adapter/kit/kit.json"
  hash=$(sha256sum <"$tree/libexec/adapter/kit/kit.json" | cut -d' ' -f1)
  entry_kit "$tree" "$hash"
}
# What the release's entry names as its kit: the hash of the kit the rig
# made, or none at all. The shipped entry of the checkout names the pinned
# package's kit, so every case says with this one what its release names;
# each shape, the null one and the filled one, is matched.
entry_kit() { # <tree> <hash or empty>
  local tree=$1 hash=$2
  if [ -n "$hash" ]; then
    sed -i -e "s/\"kit_sha256\": null/\"kit_sha256\": \"$hash\"/" \
      -e "s/\"kit_sha256\": \"[0-9a-f]\{64\}\"/\"kit_sha256\": \"$hash\"/" \
      -e "s/\"kit_names\": null/\"kit_names\": [\"forge\"]/" \
      -e "/\"kit_names\": \[/,/]/c\\        \"kit_names\": [\"forge\"]," \
      "$tree/api/plugins-default"
  else
    sed -i -e "s/\"kit_sha256\": \"[0-9a-f]\{64\}\"/\"kit_sha256\": null/" \
      -e "s/\"kit_names\": \[\"forge\"\]/\"kit_names\": null/" \
      -e "/\"kit_names\": \[/,/]/c\\        \"kit_names\": null," \
      "$tree/api/plugins-default"
  fi
}

t_case "a release's programs are installed as they are, and cargo is not asked"
pack_tree --analytics "$build/analytics" --mcp "$build/mcp" --store "$build/store" --attach "$build/attach"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
t_eq "$(cmp -s "$build/console" "$th/libexec/console" && echo same)" same
t_eq "$(cmp -s "$build/analytics" "$th/libexec/analytics" && echo same)" same
t_eq "$(cmp -s "$build/mcp" "$th/libexec/tehas-mcp" && echo same)" same
t_eq "$(cmp -s "$build/attach" "$th/libexec/attach" && echo same)" same
t_eq "$(cmp -s "$T/bin/store" "$th/libexec/store" && echo same)" same
t_eq "$(cmp -s "$tree/libexec/tehas-adapter" "$th/libexec/tehas-adapter" && echo host; cat "$th/libexec/adapter/adapter.wasm" "$th/libexec/adapter/dist/routes.json" "$th/libexec/adapter/dist/operations.json"; stat -c %a "$th/libexec/tehas-adapter" "$th/libexec/adapter/adapter.wasm" "$th/libexec/adapter/dist/routes.json" "$th/libexec/adapter/dist/operations.json")" "host"$'\n'"wasm"$'\n'"routes"$'\n'"ops"$'\n'755$'\n'644$'\n'644$'\n'644
# The store is run with the release's tag and the commit of its COMMIT file.
t_eq "$(t_calls store)" "init --version v9.9.9 --commit $T_COMMIT --instance instance --repo acme/widget --say"$'\n'"project-pin --show" # labels reads the pin of its write handle
t_eq "$(cat "$th/libexec/console.stamp")" "release $(sha256sum <"$build/console" | cut -d' ' -f1)"
t_eq "$(t_calls cargo)" ""
t_eq "$(cat "$th/docs/version.txt")" v9.9.9

t_case "a release whose program is built for the other machine is refused"
# The pack, not install.sh, is what reads the header: a tarball named for one
# architecture and filled with programs of the other is refused before it
# exists, so there is nothing here to unpack, install or run.
{ printf '%b' "$elf_aarch64"; printf 'console of the other machine\n'; } >"$build/wrong"
chmod 755 "$build/wrong"
rm -rf "$T/dist" "$T/rel"
t_run "TEHAS_PACK_ROOT='$T_ROOT' '$T_ROOT/scripts/pack-release.sh' v9.9.9 '$T/dist' \
  --console '$build/wrong' --commit '$T_COMMIT'"
t_eq "$t_rc" 1
t_contains "$t_out" "not a x86_64 program: $build/wrong"
t_contains "$t_out" "e_machine b700, want 3e00"
t_eq "$(find "$T/dist" -maxdepth 1 -type f 2>/dev/null | wc -l)" 0
# The same tree with the console the pack accepts packs, which is what the
# cases after this one run from: pack_tree's own status is the unpack's, so a
# pack that was refused has already been heard from above.
pack_tree --store "$build/store"

t_case "a second run from the same release finds the programs installed"
t_run "'$tree/install.sh' --check"
t_lacks "$t_out" "differs: $th/libexec/console"
t_lacks "$t_out" "missing: $th/libexec/analytics"

t_case "a release without the analytics program keeps the installed one"
pack_tree
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
t_contains "$t_out" "this release carries no libexec/analytics; the one installed stays"
t_eq "$(cmp -s "$build/analytics" "$th/libexec/analytics" && echo same)" same

t_case "a release with no store, on a host with none, installs nothing"
pack_tree
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 1
t_contains "$t_out" "this release has no libexec/store and none is installed; nothing was installed"
t_eq "$(host_files | wc -l)" 0
t_run "'$tree/install.sh' --check"
t_eq "$t_rc" 1
t_contains "$t_out" "Store:        REFUSED (this release has no libexec/store and none is installed; ./install.sh stops before it writes)"
t_lacks "$t_out" "$th/libexec/store"

t_case "a release with no COMMIT installs nothing"
pack_tree --store "$build/store"
rm -f "$tree/COMMIT"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 1
t_contains "$t_out" "the commit of $tree is not known"
t_eq "$(host_files | wc -l)" 0
t_run "'$tree/install.sh' --check"
t_eq "$t_rc" 1
t_contains "$t_out" "Store:        REFUSED (the commit of $tree is not known"

t_case "a release with no console installs nothing"
pack_tree
rm -f "$tree/libexec/console"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 1
t_contains "$t_out" "this release has no libexec/console"
t_eq "$(host_files | wc -l)" 0

t_case "a release tree's own console names the steps, on a host with none"
if [ "$(uname -m)" = x86_64 ]; then
  cp "$T_CONSOLE" "$build/console"
  pack_tree --store "$build/store"
  fresh
  instance
  T_ENV_ALWAYS=(GH_TOKEN=ghs_test)
  t_run "'$tree/install.sh'"
  t_eq "$t_rc" 0
  t_contains "$t_out" "next: units tehas-dispatch.timer"
  t_eq "$(cat "$th/state/update-pending")" "$(next_steps)"
  T_ENV_ALWAYS=(TEHAS_CONSOLE="$T_CONSOLE" GH_TOKEN=ghs_test)
else
  t_skip "the pack here wants an x86_64 console"
fi

t_case "a release that names a kit installs its folder with the modes of the install"
pack_tree --analytics "$build/analytics" --mcp "$build/mcp" --store "$build/store" --attach "$build/attach"
chmod 600 "$tree/libexec/adapter/kit/kit.json"
chmod 700 "$tree/libexec/adapter/kit/bin/forge"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
# The modes are the install's own, whatever bits the release tree carried.
t_eq "$(stat -c %a "$th/libexec/adapter/kit/kit.json"; stat -c %a "$th/libexec/adapter/kit/bin/forge")" \
  $'644\n755'
t_eq "$(cmp -s "$tree/libexec/adapter/kit/bin/forge" "$th/libexec/adapter/kit/bin/forge" && echo same)" same
# The run right after an install owes nothing to copy: no line of the kit is
# in its report, only the build the kit calls for, owed from the install.
t_run "'$tree/install.sh' --check"
t_eq "$t_rc" 1
t_contains "$t_out" "Follow-ups:   NOT DONE"
t_lacks "$t_out" "libexec/adapter/kit"

t_case "the kit build clears when the build is done, and the run after owes nothing"
pack_tree --analytics "$build/analytics" --mcp "$build/mcp" --store "$build/store" --attach "$build/attach"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
# The kit's copy owes the image build; the run's other steps are the other
# laws', so the record here holds what the kit alone owes, as the record laws
# seed it. The host's build answers done through a stub, as the build tests
# stub the docker calls.
rm -f "$th/state/update-pending"
printf 'sandbox\n' >"$th/state/update-pending"
printf '#!/bin/sh\necho build >>"%s/calls/sandbox-build"\nexit 0\n' "$T" >"$th/sandbox/build.sh"
chmod 755 "$th/sandbox/build.sh"
t_run "'$th/libexec/update' --pending"
t_eq "$t_rc" 0
t_contains "$t_out" "sandbox: building the image"
t_eq "$(cat "$th/state/update-pending" 2>/dev/null)" ""
t_eq "$(cat "$T/calls/sandbox-build")" build
# The host's own build script goes back where the stub stood: the check below
# reads the host against the release, and the stub is no part of either.
cp "$tree/host/sandbox/build.sh" "$th/sandbox/build.sh"
chmod 755 "$th/sandbox/build.sh"
# The run after the build owes nothing: no follow-up, no copy line, 0.
t_run "'$tree/install.sh' --check"
t_eq "$t_rc" 0
t_lacks "$t_out" "Follow-ups:"
t_lacks "$t_out" "libexec/adapter/kit"

t_case "a release whose kit.json is not the hash its entry names installs nothing"
pack_tree --store "$build/store"
printf 'x\n' >>"$tree/libexec/adapter/kit/kit.json"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 78
t_contains "$t_out" "kit.json is not the hash the entry names"
t_contains "$t_out" "nothing was installed"
t_eq "$(host_files | wc -l)" 0

t_case "a release that lacks its adapter component installs nothing"
pack_tree --store "$build/store"
rm "$tree/libexec/adapter/adapter.wasm"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 78
t_contains "$t_out" "this release carries no adapter component, libexec/adapter/adapter.wasm; remove this unpacked tree (the running programs are copies and go on), then unpack the release anew from its tarball or let tehas update --to its version download it again"
t_contains "$t_out" "nothing was installed"
t_eq "$(host_files | wc -l)" 0

t_case "a release that names a kit and carries none installs nothing"
pack_tree --store "$build/store"
rm -rf "$tree/libexec/adapter/kit"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 78
t_contains "$t_out" "the release names a kit and the folder holds none"
t_eq "$(host_files | wc -l)" 0

t_case "a release carrying a kit its entry does not name installs nothing"
pack_tree --store "$build/store"
# The case is about a folder the entry does not name: the entry of the
# checkout names the pinned kit, so this release says none.
entry_kit "$tree" ""
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 78
t_contains "$t_out" "the release names no kit and the folder holds one"
t_eq "$(host_files | wc -l)" 0

t_case "a kit folder of the release that is a link is refused before the first write"
pack_tree --store "$build/store"
mv "$tree/libexec/adapter/kit" "$T/kit.real"
ln -s "$T/kit.real" "$tree/libexec/adapter/kit"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 78
t_contains "$t_out" "symbolic link"
t_eq "$(host_files | wc -l)" 0

t_case "a host going back to a release without a kit ends without the folder and owes the build"
pack_tree --store "$build/store"
fresh
instance
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
# The record of the first install is spent here: what the run below owes must
# be what its sweep alone asks for.
rm -f "$th/state/update-pending"
pack_tree --store "$build/store"
# Going back to a release without a kit: this release names none, which is
# what lets the sweep take the standing folder away.
rm -rf "$tree/libexec/adapter/kit"
entry_kit "$tree" ""
t_run "'$tree/install.sh'"
t_eq "$t_rc" 0
t_eq "$([ -e "$th/libexec/adapter/kit" ] && echo there || echo gone)" gone
t_contains "$t_out" "removed: $th/libexec/adapter/kit"
t_contains "$t_out" "next: sandbox"
t_eq "$(cat "$th/state/update-pending")" "sandbox"
# Nothing above or beside the folder went: the component stands.
t_eq "$(cat "$th/libexec/adapter/adapter.wasm")" wasm

t_case "pack-release.sh threads the kit flag to the pack"
# The pack reads the flag; its own law is thin, and this names it: a --kit
# that travels alone is refused by the pack, said by way of this script.
t_run "TEHAS_XTASK='$T_XTASK' TEHAS_PACK_ROOT='$T_ROOT' '$T_ROOT/scripts/pack-release.sh' v9.9.9 \
  '$T/dist-kit' --console '$build/console' --commit '$T_COMMIT' --kit '$T/no-kit'"
t_eq "$t_rc" 64
t_contains "$t_out" "--kit needs --component"

t_done
