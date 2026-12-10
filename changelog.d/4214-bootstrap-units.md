### Changes

- `sudo ./bootstrap.sh plugins <user>` refuses a recorded instance whose view under `/var/lib/tehas/<id>` is gone when its sudo rule does not name that user, even when the user has made the instance directory again: such a directory is no proof the instance is theirs. It says so and names the record to remove, `/etc/tehas/instances/<id>`, with the instance's users, group, units and rule, when that instance is gone for good. When an instance moves to another login user, the user it was made for before leaves its group `tehas-<id>`, so only the new user's programs can open the adapter host's sockets. Bootstrap asks the system manager about, enables and restarts only the instance's own units, and refuses any other unit before `systemctl` runs (tehas-app/tehas-factory#4214).

### Adopter action

None, unless bootstrap refuses an instance whose view is gone: if that instance is gone for good, remove its record and its users, group, units and rule as the message says, then run bootstrap again.
