### Changes

- `tehas update` on a host with `TEHAS_PLUGIN=on` takes the GitHub plugin's
  package again. The release's default entry named the hash of the package's
  index in place of the hash of its `dist/`, so every update with plugins on
  ended with exit 1, `the entry package ... is refused: its sha256 ... does
  not match the entry's ...`, before anything on the host changed. The release
  gate now makes the same check of the published package.

### Adopter action

Only for a host that runs v2.1.0-beta.7 to v2.1.0-rc.3 with `TEHAS_PLUGIN=on`:
the release it runs makes the check, so it refuses this update too. Set
`TEHAS_PLUGIN=off` in `instance.env`, run `tehas update`, set it to `on` again
and run `tehas update` once more. Setting it in the environment alone does
nothing. Any other host has nothing to do.
