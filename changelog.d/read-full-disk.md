### Changes

- The read server starts on a full disk again, as in v2.4.0-alpha.3. In v2.4.0-alpha.5 it ended with 1 when it could not write `state/read-masked.json`, the note by which the health file sees that a secret was added after the start. The mask does not hang on that note. Where there is no room for it, the server says so in its journal and takes the older note away, and once there is room the health file warns until the unit is started again. Any other failure to write it still ends the start with 1.
