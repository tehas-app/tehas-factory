### Changes

- When `state/account-ids` is there but cannot be read, a start whose
  approved issue names a plugin's files now stops and says so on the
  issue. Before, the cycle started without the files.
- On a read-only instance, `tehas status` now logs
  `WARN state/read-only cannot be read` when the start records cannot be
  read, and lists no start. Before, it listed none and said nothing.
