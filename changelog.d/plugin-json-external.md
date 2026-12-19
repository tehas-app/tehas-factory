### Changes

- `tehas plugin --json` prints a boolean `external` beside `vetted_serial` in every plugin row, the same answer the listing gives when it says `external` beside a plugin's name: true when the vetted list the host accepted has a standing entry of that plugin at the row's commit flagging a package built outside tehas, vetted by its sha256 alone and not rebuilt, and false everywhere else. False is not the same as rebuilt: a plugin no accepted entry covers is false too.

### Adopter action

A script that checks the output of `tehas plugin --json` against `api/plugin.schema.json` and refuses unknown fields must take the new schema: the old one refuses rows with the new field.
