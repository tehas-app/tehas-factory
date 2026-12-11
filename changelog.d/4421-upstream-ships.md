### Changes

- The feature `adapter-upstream` has shipped. Its four settings,
  `TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
  `TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`,
  are public, and each is checked by its rule. In this release no part
  of tehas speaks to an upstream yet: `sudo ./bootstrap.sh plugins
  <user>` writes the four on the adapter host's unit
  (tehas-app/tehas-factory#4677), and the host loads them when it
  starts and stops with 78 when one is missing or malformed. An
  upstream named without its pins stops every command with 78, naming
  both settings. An upstream named without
  its client certificate or that certificate's key stops every command
  with 78, naming the upstream and the missing setting, and a
  certificate without its key, or a key without its certificate, stops
  every command with 78 naming both. In `tehas api --json`,
  `flags.adapter-upstream` is now `true` while `TEHAS_ADAPTER_UPSTREAM`
  is unset, empty, `direct` or a well formed upstream, and
  `adapter-upstream` ends `features`.
- `TEHAS_ADAPTER_EGRESS_DENY` and `TEHAS_PLUGIN_ORIGINS_<NAME>` move to
  the building feature `adapter-egress`. A line of either still stops
  every command with 78, and now names `adapter-egress`. `flags` in
  `tehas api --json` gains `"adapter-egress": false`, and the new
  setting `TEHAS_ADAPTER_EGRESS`, off by default, stops every command
  with 78 when on or 1, as `adapter-egress` is still being built
  (tehas-app/tehas-factory#4421).

### Adopter action

An instance that names an upstream needs its pins in
`TEHAS_ADAPTER_UPSTREAM_SPKI`, its client certificate in
`TEHAS_ADAPTER_UPSTREAM_CERT` and that certificate's key in
`TEHAS_ADAPTER_UPSTREAM_CERT_KEY`, and still `TEHAS_GITHUB_APP_ID`.
