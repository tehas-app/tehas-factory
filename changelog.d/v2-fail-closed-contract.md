### Changes

- When `state/account-ids` is there but cannot be read, a start with an
  approval now stops with exit 78 before GitHub is asked. One line in the
  start's log says what cannot be read and how to repair the file, and the
  factory's line says `state/account-ids cannot be read`. `tehas work`
  posts no comment of its own for it. Before, a start whose issue names a plugin's files went on
  without them.
- On a read-only instance, the poll's status snapshot (`tehasbot status`)
  now logs `WARN state/read-only cannot be read` in the dispatcher's log
  when the start records cannot be read, and the dashboard lists no
  read-only start. Before, it listed none and said nothing.
