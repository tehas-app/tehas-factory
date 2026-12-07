### Changes

- From 2.1 the repository follows tehas-standard std4, the line, not a
  pinned stamp. The architecture test takes the check library from the
  line's latest stamp at each run: it fetches the public standard once
  per run and keeps the last resolution in a cache, where the pinned run
  needed no network. `.tehas/checks/rust.toml` and the stamp pin are
  gone, and every count holds where it stood. What std4 adds that is not
  met yet is written as a departure in `docs/architecture.md`, each with
  the issue that meets it: property tests for the page models (#4356),
  the property tests at their larger number in the release gate of a
  release candidate (#4357), the proofs run last and no option of the
  tag task skips them (#4358), and Kani proofs for the decisions with
  weight (#4359). The review questions take std4's two new ones.

### Adopter action

None.
