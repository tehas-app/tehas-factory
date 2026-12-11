### Changes

- The feature `adapter-upstream` has shipped. Its four settings,
  `TEHAS_ADAPTER_UPSTREAM`, `TEHAS_ADAPTER_UPSTREAM_SPKI`,
  `TEHAS_ADAPTER_UPSTREAM_CERT` and `TEHAS_ADAPTER_UPSTREAM_CERT_KEY`,
  are public, and each is checked by its rule. In this release the
  lines are checked by their rules and do nothing else: no part of tehas
  speaks to an upstream yet. An upstream named without its pins stops
  every command with 78, naming both settings. `tehas api --json` lists
  `adapter-upstream` at the end of `features`.
- `TEHAS_ADAPTER_EGRESS_DENY` and `TEHAS_PLUGIN_ORIGINS_<NAME>` move to
  the building feature `adapter-egress`. A line of either still stops
  every command with 78, and now names `adapter-egress`
  (tehas-app/tehas-factory#4421).

### Adopter action

An instance that names an upstream still needs `TEHAS_GITHUB_APP_ID`
and one or two pins in `TEHAS_ADAPTER_UPSTREAM_SPKI`.
