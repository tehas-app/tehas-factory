### Changes

- `tehas setup` makes no control issue: no issue is created on the repository, the app's grant names no such issue, and `--control-issue <n>` changes nothing: it is parsed, warned of once and ignored. The flag goes in 3.0 (#3872, #3911).

### Adopter action

- Keep `TEHAS_CONTROL_ISSUE` in the instance until an update has finished without error, for the update's carry of a live pause reads it once, then remove it. Drop `--control-issue` from any command line that still passes it to setup.
