### Changes

- Pause is the host flag alone: `tehas pause` and `tehas resume`. The control issue is gone and `tehas:pause` pauses nothing: `TEHAS_CONTROL_ISSUE` is no longer read, a line of it loads with a warning and is dropped, `tehas setup` makes no control issue, and the old control issue is an ordinary issue.

### Adopter action

The operator of an instance takes the `TEHAS_CONTROL_ISSUE` line out of `instance.env` themselves after the update: tehas does not take it out, and until the line is gone every command warns that it is no longer read. A `tehas:pause` left on the old control issue no longer pauses. The update carries a pause left as the `tehas:pause` label on the control issue to the host flag. To be safe, run `tehas pause` on the host before updating if the label is on, and check `tehas status` after. `tehas resume` lifts the flag. A `tehas:ready`, `tehas:plan` or an answered retry left on the old control issue starts work on it: the issue is an ordinary issue from 2.0. Take any such label off, or close the issue. Delete the `tehas:pause` label on GitHub if you like. `tehas status --json` keeps `paused.label` through 2.x with the value false: `paused.local` is the switch that holds the factory; the name goes in 3.0.
