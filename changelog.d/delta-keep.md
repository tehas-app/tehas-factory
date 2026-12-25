### Changes

- The issues, the plans and the pull requests that `factory_ticket` and `factory_tickets` of the MCP server answer from are read on their own: one that cannot be read no longer stops the other two. `readUpTo` never says more than all three have read. When one fails in two runs in a row or more, `tehas status` says that the two tools answer from older copies, which of the three it is, since when and why.
