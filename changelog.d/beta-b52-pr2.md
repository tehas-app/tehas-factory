### Changes

- When the poll cannot read something it needs from GitHub, its last
  line says what it was reading instead of quoting the gh command.
- A failed read of one issue has one wording: `the issue #N could not
  be read`, then what the read was for.

### Adopter action

A log alert that matched `gh repo view failed`, `gh issue list
failed` or `gh issue view failed` as the line a poll ended on must
match the new line instead, such as `ERROR: the name of the
repository could not be read`. When a gh call failed, its own line
still comes just before, as `ERROR: gh issue list failed: HTTP 502`.
An alert on `could not be read` catches every such end.
