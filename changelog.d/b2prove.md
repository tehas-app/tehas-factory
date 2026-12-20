### Changes

- `bootstrap.sh plugins` no longer ends with `runs with NoNewPrivs 0` while the
  adapter host is still being started. It looks again for about 5 seconds, and
  still stops when the value stays 0 or cannot be read.
- `tehas update` and `./install.sh` name root's step when the installed unit of
  the adapter host is not the one of the version they installed. It is a
  `later:` line; the update goes on and ends as before. Nothing is said for a
  drop in of root's, for a unit that cannot be read, or after a way back to an
  older version.
- The manual says why a drain before a shutdown is the safe way.
