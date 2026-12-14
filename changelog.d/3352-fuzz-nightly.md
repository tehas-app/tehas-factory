### Changes

- Every cargo-fuzz target of the fuzz workspace runs every night on a
  GitHub-hosted runner: each seeds itself from its corpus folder and
  fuzzes for 1800 seconds, and a crash is kept as an artifact for a week
  until a pull request moves the repro file into `corpora/`, where the
  gate runs it forever. A new target joins the nightly with its `[[bin]]`
  entry alone (tehas-app/tehas-factory#3352).
- The fuzz workspace's lock names the core beside the plugin api, so the
  nightly workspace stays a current locked build
  (tehas-app/tehas-factory#3352).
