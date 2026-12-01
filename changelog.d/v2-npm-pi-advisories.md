### Changes

- The pinned Pi npm tree no longer ships minimatch 11.0.3, which
  carries three published advisories (worst 8.7: GHSA-cf2h-pxjq-68xw,
  GHSA-c859-jr93-m5j4, GHSA-hqmv-qgp3-jx75, fixed upstream in 11.0.8),
  or ws 8.22.2, which carries one (GHSA-37g9-w4hg-h9qr, fixed upstream
  in 8.23.0). Its lockfile now fixes minimatch 11.0.8 and ws 8.23.1.
  Pi's packages declare minimatch with an exact pin at 11.0.3, so a
  plain npm update cannot move it: the tree pins it with an npm
  override, as it already does for cross-spawn. No ignore entry in
  osv-scanner.toml, and no other package of the tree changed.

### Adopter action

- After updating, run `bootstrap.sh user`: the pin of the pi lockfile
  in `host/versions.env` moved with it, and until the run
  `bootstrap.sh check` says the pi tree is not the pinned tree.
