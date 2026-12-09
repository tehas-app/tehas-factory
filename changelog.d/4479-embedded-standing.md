### Changes

- The blessing source takes a second feeder, industry's vouched set of an
  annex's embedded plugins, and the host reads an annex package's plugin
  roots on the package path: each root's index is checked against its
  files, a root's prototype is never read, and the package digest is the
  sha256 of the index. A plugin read so stands embedded, blessed with
  every grant its manifest asks, only while the plugin feature is on and
  industry's set names its annex at the same release tag and key with a
  record equal in name, repository id, commit and package digest. A
  vouched set with any fault is refused whole, and a vouch never blesses
  a plugin installed on its own. No command takes the set or a package
  yet (#4479).
