### Changes

- `tehas update --to` a 2.1 version now names the step root owes on the way
  back, as commands that run as they stand: root's copy brought to that
  version, its `plugins` part run, and a new login. Without it every poll of the
  older version ended with 78 and `the adapter host serves no realm`, and a
  restart did not help. "Backups and restore" in the manual has the step in its
  place.
