### Changes

- The pinned Pi npm tree no longer ships minimatch 11.0.3 or ws
  8.22.2 with their advisories: it now fixes minimatch 11.0.8 (three,
  worst 8.7: GHSA-cf2h-pxjq-68xw, GHSA-c859-jr93-m5j4,
  GHSA-hqmv-qgp3-jx75), ws 8.23.1 (one: GHSA-37g9-w4hg-h9qr), and
  minimatch 11.0.8 pulls @isaacs/nonrecursive-glob-match 1.0.3 ->
  1.1.0 with it. Pi declares minimatch at an exact pin, so the tree
  pins it with an npm override, as it does cross-spawn. No ignore
  entry in osv-scanner.toml.

### Adopter action

- After updating, run `bootstrap.sh user`: the pin of the pi lockfile
  in `host/versions.env` moved with it, and until the run
  `bootstrap.sh check` says the pi tree is not the pinned tree.
