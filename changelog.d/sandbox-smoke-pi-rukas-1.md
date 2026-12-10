### Changes

- The sandbox build reads the smoke run of an image built from pi-rukas
  1.0. Its `work-classic` writes each event inside a `log` line, so the
  build stopped with `failed its smoke run (silent)`. The smoke run now
  stops at the first `step-started` line in either form, and a cycle's
  log reads the steps, the branch and the progress a 1.0 runner writes
  inside log lines.

### Adopter action

None needed.
