### Changes

- The five commands of `tehas plugin` and the two `tehas setup` flags that keep the GitHub App's client id and secret have frozen in 2.1: they are lines of the public surface list now, kept for all of 2.x, and a later release adds to them and renames none. `tehas plugin check <dir> --json` answers under `api/plugin-check.schema.json`, the shape of its answer from now on (#4528).
