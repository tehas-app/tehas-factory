### Changes

- `tehas update`, with plugins on, reads the annex folders industry
  pushes beside `vouched.json`, `annexes/<annex>/` with the release's
  `key.pub` and each embedded plugin root, and says each vouched
  plugin's standing. It reads only the folders the set names and never
  follows a link, judging owner, group, mode, type and link count on
  the handle it reads. A folder or file of another owner or another
  group or writable by group or others, a link, a hard linked file, a
  device, fifo or socket, a name holding a control or hidden character,
  anything the layout does not name, a root with no record, a
  missing key, over 1024 files or 64 MiB, an index that differs from
  the files, and a key, repository id, commit or package digest that
  differs from the set each leave the plugin or its annex standing
  `none`, said as a line of the update with its reason; the exit of
  `tehas update` does not change (#4479).
- `tehas plugin` lists each plugin of industry's vouched set after those
  of `TEHAS_PLUGINS`, with its `annex`, no `url`, and its standing:
  `ready` and `embedded`, or `refused` and `none` with the reason. The
  schema of `tehas plugin --json` gains `annex` and a `url` that may be
  null (#4479).
- `tehas update` refuses `vouched.json` when its group may write it,
  whatever the group, and when it is hard linked, so no other account
  can write the vouched set.
- A refusal of `vouched.json` or of an annex package shows the text it
  copies from the file quoted, with every character that does not print
  escaped, as the manifest reader does.
- An annex package is refused when a path in it holds a control or
  hidden character, or when two of its paths are equal once case folded.
