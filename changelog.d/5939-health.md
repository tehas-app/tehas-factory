### Changes

- The health file says of the read interface whether its server is installed and answers (`checks.read.installed` and `.answers`), and warns when it does not. It warns too when a file with secrets or names of the host changed after the server started, because the server hides in its logs only what it knew then: `systemctl --user restart tehas-read.service` (tehas-app/tehas-factory#5939).

### Adopter action

None.
