### Changes

- When `state/account-ids` is there but cannot be read, a start whose
  approved issue names a plugin's files now stops. The comment on the
  issue names the file and asks for it to be repaired before `tehas:ready`
  is applied again. Before, the cycle started without the files.
- On a read-only instance, the poll's status snapshot (`tehasbot status`)
  now logs `WARN state/read-only cannot be read` in the dispatcher's log
  when the start records cannot be read, and the dashboard lists no
  read-only start. Before, it listed none and said nothing.
