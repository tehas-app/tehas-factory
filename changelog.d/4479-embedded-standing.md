### Changes

- The blessing source takes a second feeder, industry's vouched set of an
  annex's embedded plugins, and the host can read an annex package's
  plugin roots on the package path: each root's index is checked against
  its files, a root's prototype is never read, and the package digest is
  the sha256 of the index. A plugin read so stands embedded, blessed with
  every grant its manifest asks, only while the plugin feature is on and
  industry's set names its annex at the same release tag and key with a
  record equal in name, repository id, commit and package digest. A
  vouched set with any fault is refused whole, and a vouch never blesses
  a plugin installed on its own. No annex package reaches a factory yet,
  so every plugin stands `none` (#4479).
- `tehas update`, with plugins on, reads industry's vouched set from
  `vouched.json` in the instance folder, which industry pushes as the
  factory's account. A file of another owner, one writable by everyone or
  by a group other than the account's own, a link in its place, or a set
  off the format is refused with its reason as a finding, leaves no
  plugin standing embedded, and does not change the update's exit.
  `tehas plugin --json` gains `standing` and `standing_why` for each
  plugin; a plugin of `TEHAS_PLUGINS` stands `none`, installed on its own
  (#4479).
