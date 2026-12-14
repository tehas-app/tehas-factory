### Changes

- Every cargo-fuzz target of the fuzz workspace runs every night on a
  GitHub-hosted runner: each seeds itself from its corpus folder and
  fuzzes for 1800 seconds, and a crash is kept as an artifact for a week
  until a pull request moves the repro file into its corpus folder, where
  the gate runs it forever. A new target joins the nightly with its
  `[[bin]]` entry alone (tehas-app/tehas-factory#3352).
- Every pull request now checks the fuzz workspace's lock against the
  manifests it was built from, so a lock left stale by a merge fails the
  gate instead of a campaign (tehas-app/tehas-factory#3352).
