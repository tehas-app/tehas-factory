### Changes

- `tehas plugin --json` now shows the vetted serial of the adapter: the adapter's row carries the `list_serial` of the release's default entry that names its repository and commit, or the serial of the signed vetted list once the host has accepted one, and null while neither covers it (#3345).
