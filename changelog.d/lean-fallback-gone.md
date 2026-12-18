### Changes

- The classic start that followed a lean run which lean declined is gone,
  and the store's schema is 35 again, as in 2.1. Only 2.3.0-alpha.2 had
  them. An issue that lean declines before any model call waits for a
  person, whoever chose lean. Classic stays the default driver.

### Adopter action

Only for a host that ran 2.3.0-alpha.2: its store has schema 36, which
this release refuses as newer. Put back the copy the update to that alpha
made, `~/tehas/state/backup/tehas-35-<time>.db`, before you update; what
the host recorded since then is lost with it.
