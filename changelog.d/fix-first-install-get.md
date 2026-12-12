### Changes

- A first install now runs a short checked script instead of a loose installer:
  `curl -fsSL https://raw.githubusercontent.com/tehas-app/tehas-factory/main/host/release/get | sudo sh -s -- <user>`.
  `host/release/get` downloads the release, checks the tarball against its
  `.sha256` and its minisign signature with the key held in the script (the
  same key as `host/release/minisign.pub`, kept equal by
  `test/release_install_test.sh`), and only then extracts the release's own
  installer from the checked tarball and runs it with `--from`. Releases from
  v2.1.0-beta.3 publish only the tarball, its `.sha256` and its `.minisig`,
  so the old address `releases/latest/download/install` no longer serves.
- A host that will not pipe a script can check a release by hand: take the
  three files with `gh release download <tag> -R tehas-app/tehas-factory
  --pattern 'tehas-*'` or with curl, run `sha256sum -c` and `minisign -Vm`
  with the key of `host/release/minisign.pub` (id `FE1F47199BDF1A8A`),
  extract the one member `host/release/install` from the checked tarball and
  run `sudo sh install --from . --version <tag> <user>`. The commands to
  copy are in the manual, at Releases, "The installer".
