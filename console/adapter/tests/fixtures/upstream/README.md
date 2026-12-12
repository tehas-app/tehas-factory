# Test keys and certificates for the upstream client's laws

Every key and certificate here is for tests only. They are made by `make.sh`, are public on purpose, and are never trusted by any installation: nothing outside the tests reads them, and no pin in any setting names them.

They do not expire in normal use. The upstream certificates and the `long` and `other` client certificates are valid for 1000 years, the `short` ones for 100 years, all from the day `make.sh` ran. The laws that need an expired certificate do not wait for one: they read the time from a pinned clock set to the year 2200, after the `short` certificates end and before the others do.

To make them again, run `sh make.sh` in this directory, then update the pins the laws name from the new `.spki` files.
