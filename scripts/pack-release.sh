#!/usr/bin/env bash
# Pack a tag's release packages, from the tree it is given and the arguments.
#
# An adopter downloads one tarball, unpacks it and runs install.sh from it, so
# what is packed is what install.sh reads: the directories, the top-level
# files and the example instance named in lib/release.list, less what its
# [without] section keeps out of both packages, the console
# binary it was given as libexec/console, a VERSION file with the tag, a COMMIT file with the commit
# it was packed from when one is given, and host/versions.env, to which
# the pins are put when they are given. One tree is staged and written twice:
# as tehas-factory-<tag>/, the name a reader of the release outside this
# repository takes as its own, and under the older tehas-<tag>/, so hosts of
# 2.0 and 2.1 keep finding the file they ask for; an older tag than the first
# under the new name keeps the old file alone. Unpacking either leaves its one
# top directory and nothing beside it. The two written files are read back and
# compared member by member before either reaches the out dir, so a release
# never signs two packages that disagree. A name says the architecture of the
# programs inside, which the pack reads from their ELF headers rather than
# from what it was told to believe.
#
# The pins name what this release builds the sandbox from: PI_RUKAS_FOLLOW and
# PI_RUKAS_IMAGE_DIGEST, one line each at the end of versions.env. The release
# workflow pins the commit alone, the one the tag's PI_RUKAS_FOLLOW resolves to,
# so every install of a release gets the same pi-rukas. A pack with no pins
# keeps the checkout's line. The digest no longer picks the base:
# host/sandbox/build.sh builds it from the commit.
#
# The stage is a copy of the packed tree plus the console, in TMPDIR, taken
# down when the script ends.
#
# Usage: scripts/pack-release.sh <tag> <out dir> --console <path>
#                               [--arch x86_64|aarch64]
#                               [--analytics <path>] [--mcp <path>] [--read <path>]
#                               [--store <path>] [--attach <path>]
#                               [--dispatch <path>] [--cycle <path>]
#                               [--plugin-gate <path>] [--forge <path>]
#                               [--adapter <path> --component <path>
#                                --routes <path> --operations <path>
#                                [--kit <dir>]]
#                               [--front <path>]
#                               [--engine <path> --engine-wit <path>]
#                               [--vipune <path> --oo <path>]
#                               [--commit <40 hex>]
#                               [--rukas-commit <40 hex>]
#                               [--rukas-digest sha256:<64 hex>]
#   <tag>        the release tag, vX.Y.Z or a prerelease vX.Y.Z-alpha.N,
#                -beta.N or -rc.N, as tag-release.sh makes them
#   <out dir>    where the packages and their .sha256 go; it is created
#   --arch       the architecture the release is for, x86_64 (the default) or
#                aarch64: it names the tarball and says which e_machine every
#                program given has to have
#   --console    the built console binary, copied to libexec/console; a
#                workflow builds it and gives its path
#   --analytics  the built analytics program, copied to libexec/analytics
#   --mcp        the built MCP server, copied to libexec/tehas-mcp; the two are
#                the other programs install.sh puts in libexec, and a release
#                packed without them installs without them
#   --read       the built server of the read interface, copied to
#                libexec/tehas-read; a host installed from a release packed
#                without it does not start it, tehasbot read serve stops with 1
#   --store      the built state store, copied to libexec/store. install.sh
#                makes and migrates the host's database with it, so a release
#                packed without it installs only on a host that has one
#   --attach     the built attachment checker, copied to libexec/attach. A
#                cycle given an issue's attachments reads their bytes with it,
#                so a host that has none fails a cycle that is given any
#   --dispatch   the built tehas-dispatch, copied to libexec/tehas-dispatch:
#                the poll; a host installed from a release packed without it
#                polls nothing, tehasbot dispatch stops with 78
#   --cycle      the built tehas-cycle, copied to libexec/tehas-cycle: the
#                cycle's start, supervision and report; a host installed from
#                a release packed without it starts no cycle, tehasbot cycle
#                stops with 78
#   --plugin-gate the built tehas-plugin-gate, copied to
#                libexec/tehas-plugin-gate: the gate of the plugins' views.
#                install.sh installs it only while TEHAS_PLUGIN is on
#   --forge      the built tehas-forge, copied to libexec/tehas-forge: the
#                client of forge.sock, which host/sandbox/build.sh puts into
#                the sandbox image; nothing on the host runs it. An image a
#                host builds without it has none, and the build says so
#   --adapter    the built tehas-adapter, copied to libexec/tehas-adapter: the
#                adapter host. install.sh installs it only while the adapter
#                is on. It needs --component, and --component needs it
#   --component  the adapter's component, copied to libexec/adapter/adapter.wasm,
#                where the host reads it. It is never built here: it is the one
#                the github plugin released, and its sha256 has to be the one
#                api/adapter/component.pin in the tree names. It is held to the
#                adapter's world in api/adapter, as xtask adapter-component holds it.
#                It needs --adapter, --routes and --operations, and each of
#                those needs it: a host given the component alone has no
#                route table and refuses every request as off its routes
#   --routes     the adapter's route table, copied beside the component to
#                libexec/adapter/dist/routes.json, where the host reads it.
#                It is the plugin's, from the same released package as the
#                component, and its sha256 has to be the routes_sha256 of
#                the default entry of the pinned component in
#                api/plugins-default
#   --operations the adapter's persisted operations, copied beside the
#                table to libexec/adapter/dist/operations.json, where the
#                host reads them. They are read as the host reads them: a
#                list it refuses, the pack refuses
#   --kit        the kit folder of the plugin package, staged beside the
#                component at libexec/adapter/kit: kit.json with the programs
#                it names under bin/. It needs --component. Its own law is
#                thin: the folder must stand and hold a kit.json. The pack
#                holds it to the kit the default entry of the pinned component
#                names (console/xtask/src/pack.rs), and the install holds the
#                host's folder to it before its first write
#   --vipune, --oo  vipune and oo, built once by base.Dockerfile's stage
#                cargo-tools-out, copied to libexec/tools/. The sandbox base
#                and bootstrap.sh take them from there instead of compiling
#                them
#   --front      the built front of a machine with no factory, copied to
#                libexec/front/tehas-front. install.sh does not install it: a
#                part takes it from the tarball
#   --engine     the plugin engine, copied to libexec/engine/engine.wasm. It is
#                never built here: it is the one api/engine/pin in the tree
#                names, and its sha256 has to be the pin's sha256. It needs
#                --engine-wit, and --engine-wit needs it
#   --engine-wit the engine's WIT listing, copied to
#                libexec/engine/engine.wasm.wit; its sha256 has to be the
#                pin's wit_sha256
#   --commit     the commit of tehas the tree is, 40 hex digits, written to
#                COMMIT. A tree with no git has no other way to say it, and
#                install.sh refuses a tree whose commit it cannot read
#   --rukas-commit   the pi-rukas commit this release's sandbox is built from,
#                    40 hex digits (upper case is accepted and written lower case)
#   --rukas-digest   the base image's digest, as sha256: and 64 hex digits, the
#                    same: upper case is accepted and written lower case
#
# The tree it packs is the working directory, or TEHAS_PACK_ROOT when that
# names one: the release workflow checks a tag out into its own workspace and
# points the script at it. It reads that tree and its arguments and nothing
# else: no network and no git. The work is `xtask pack-release`
# (console/xtask/src/pack.rs), built offline with cargo from the workspace
# beside this script, or the build TEHAS_XTASK names. It builds no console
# and writes nothing into the tree; what it writes is
# <out dir>/tehas-factory-<tag>-linux-<arch>.tar.gz and <out dir>/tehas-<tag>-linux-<arch>.tar.gz,
# each with its .sha256 beside it, each named only by its own name, so
# sha256sum -c checks them from that directory. The pack prints the
# tehas-factory file's path and hash line, as it printed the one file's
# before; an older tag than the first under the new name writes and prints
# the old file alone.
#
# Example:
#   scripts/pack-release.sh v0.7.6 dist --console console/target/release/console
#
# Exit: 0 the packages and their .sha256 are written, the printed file's path
#       and hash line on two lines;
#       64 a bad argument (the tag is not vX.Y.Z or a prerelease, --arch names neither
#       architecture, --console is missing, is not a file or is the tree's own
#       build, --analytics, --mcp, --read, --store, --attach, --dispatch, --cycle, --plugin-gate, --forge or --adapter names no program,
#       --adapter or --component is given without the other, --component names no file,
#       --kit is given without --component or names no standing folder with a kit.json,
#       --front names no program, --engine or --engine-wit is given without the
#       other or names no file,
#       --rukas-digest is given without --rukas-commit, the tree does not answer to TEHAS_PACK_ROOT, or an
#       out dir cannot be made or already holds that tarball); 1 the tree is
#       missing something install.sh reads, one of the programs given is no ELF
#       for the architecture named, a pin's or --commit's value has the wrong
#       shape, the component pin is missing or malformed, the component is not
#       the one it pins or not of the adapter's world, the engine pin is
#       missing or malformed, the engine or its WIT listing is not the one it
#       pins, staging, tar or the hash failed, the two written packages are
#       not the same release, or a member path would not fit a tar header's
#       name field under the tehas-factory top; another status when cargo
#       cannot build the task.
set -uo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd) || exit 1
xtask=(cargo run --quiet --locked --offline --manifest-path "$here/console/Cargo.toml" -p tehas-xtask --)
[ -z "${TEHAS_XTASK:-}" ] || xtask=("$TEHAS_XTASK")
exec "${xtask[@]}" pack-release --script "$here/scripts/pack-release.sh" "$@"
