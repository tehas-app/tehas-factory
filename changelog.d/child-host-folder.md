### Changes

- Two commands that each start a small helper of their own to ask GitHub, as `tehas update` and the status run do to read the releases, no longer get in each other's way. Each helper has a folder of its own now. The command that ended first could remove the folder the other's helper had just made, and the other then said that the site could not be reached.
