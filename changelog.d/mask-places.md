### Changes

- The mask of logs, comments and pages counts the places of a text once for all
  its passes.
- The installer puts the MCP server in before the console.

### Adopter action

- The MCP server and the console must be of the same release. If
  `tehas-mcp.service` stops with 78 after the update and its journal names
  `TEHAS_MCP_MASK`, run `./install.sh` again, then
  `systemctl --user restart tehas-mcp.service`. It worked when
  `systemctl --user is-active tehas-mcp.service` says `active`.
