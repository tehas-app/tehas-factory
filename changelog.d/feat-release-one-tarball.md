### Changes

- From v2.1.0-beta.3 a release publishes one signed tarball per architecture with its `.sha256` and its `.minisig`, and nothing else beside it. The installer, the front, the plugin lists and the plugin engine are inside the tarball, under its one signature. Nothing installs or loads the engine yet.

### Adopter action

`tehas update` and the installer need nothing. A script or tool that downloaded `install`, `tehas-front-<tag>-linux-x86_64`, `plugins-default`, `plugins-blessed` or the plugin engine as release assets takes them, from v2.1.0-beta.3, from the signed tarball instead, after checking its signature: `host/release/install`, `libexec/front/tehas-front`, `api/plugins-default`, `api/plugins-blessed` and `libexec/engine/engine.wasm` with `engine.wasm.wit`, each under `tehas-<tag>/`. A check of `install.minisig` or of the front's `.minisig` becomes the minisign check of the tarball, whose trusted comment is `tehas <tag> tehas-<tag>-linux-x86_64.tar.gz`.
