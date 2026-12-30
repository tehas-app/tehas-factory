### Changes

- `tehas status` and the health file name a tehas unit that systemd has failed. The question to systemd lacked its command, so systemd refused it, `checks.units` was `null` and a failed unit was never told. The units of single cycles and of single fetches of the MCP server's checkout are left out: how a cycle ended is told on its issue, and an answer from the checkout says how old it is.

### Adopter action

None. A factory with a failed unit shows a warning after the update that it did not show before.
