### Changes

- Pause is the host flag alone: `tehas pause` and `tehas resume`. The control issue is gone and `tehas:pause` pauses nothing: `TEHAS_CONTROL_ISSUE` is no longer read, a line of it loads with a warning and is dropped, `tehas setup` makes no control issue, and the old control issue is an ordinary issue.

### Adopter action

The operator of an instance takes the `TEHAS_CONTROL_ISSUE` line out of `instance.env` themselves after the update: tehas does not take it out, and until the line is gone every command warns that it is no longer read. A `tehas:pause` left on the old control issue no longer pauses: `tehas update` carries it to the host flag once and says so, and `tehas resume` lifts it. Close the old control issue and delete the `tehas:pause` label on GitHub if you like. A program that read `paused.label` from `tehas status --json` reads `paused.local`.
