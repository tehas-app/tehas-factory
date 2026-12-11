### Changes

- The adapter host's unit `tehas-ad-<id>.service` is not restarted after the host stops with 78, its exit for a setting or a record it cannot use: `RestartPreventExitStatus=78`. Before, systemd started it again until its start limit, each time meeting the same fault. Fix the cause the journal names, then start the unit (tehas-app/tehas-factory#4421).

### Adopter action

Run `sudo ./bootstrap.sh plugins <user>` again to write the new unit.
