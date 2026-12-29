#!/usr/bin/env bash
# Builds the programs a release ships, the one build of release.yml and of
# the release gate, so the gate cannot pass a tree the release cannot build.
# The host's programs first, then the MCP server, the read server, the front and tehas-forge
# static for x86_64-unknown-linux-musl; each is copied into the output directory and
# must be an x86_64 ELF.
#
# The static MCP server reaches wasmtime, whose build compiles C, so the musl
# build needs a musl C compiler: CC_x86_64_unknown_linux_musl, musl-gcc when
# unset (the package musl-tools on Debian and Ubuntu). It is checked before
# cargo runs.
#
# A release is never a lab build (console/core/src/features.rs), nor built
# with debug assertions, whatever the environment says: no rustflags or
# release profile settings from it, as in install.sh.
#
# Usage: scripts/build-programs.sh <target dir> <output dir>
# Exit: 0 built; 1 no musl C compiler, a build failed, or a program is not
#       an x86_64 ELF; 64 a bad argument
set -euo pipefail

[ "$#" = 2 ] || { echo "usage: scripts/build-programs.sh <target dir> <output dir>" >&2; exit 64; }
target=$1 out=$2
musl=x86_64-unknown-linux-musl
host_programs=(console analytics store attach tehas-dispatch tehas-cycle tehas-plugin-gate tehas-adapter)
musl_programs=(tehas-mcp tehas-read tehas-front tehas-forge)
root=$(cd "$(dirname "$0")/.." && pwd)

export CC_x86_64_unknown_linux_musl=${CC_x86_64_unknown_linux_musl:-musl-gcc}
command -v "$CC_x86_64_unknown_linux_musl" >/dev/null || {
  echo "build-programs: no $CC_x86_64_unknown_linux_musl, the C compiler the static MCP server's build needs: install musl-tools" >&2
  exit 1
}

unset TEHAS_LAB_BUILD
while IFS= read -r name; do unset "$name"; done < <(compgen -e | grep -E 'RUSTFLAGS$|^CARGO_PROFILE_RELEASE_' || true)
export CARGO_ENCODED_RUSTFLAGS=

cargo --version
rustup target add "$musl"
build=(cargo build --release --locked --manifest-path "$root/console/Cargo.toml" --target-dir "$target")
"${build[@]}" "${host_programs[@]/#/--package=}"
# tehas-read is the second program of the package tehas-mcp, built with it.
packages=("${musl_programs[@]/#tehas-read/tehas-mcp}")
"${build[@]}" --target "$musl" "${packages[@]/#/--package=}"

mkdir -p "$out"
for p in "${host_programs[@]}"; do cp "$target/release/$p" "$out/"; done
for p in "${musl_programs[@]}"; do cp "$target/$musl/release/$p" "$out/"; done
# An ELF for x86_64 (e_machine 0x3e), whatever the runner's defaults.
for p in "${host_programs[@]}" "${musl_programs[@]}"; do
  [ "$(od -An -tx1 -j18 -N2 "$out/$p" | tr -d ' ')" = 3e00 ] || { echo "build-programs: $out/$p is not an x86_64 program" >&2; exit 1; }
done
