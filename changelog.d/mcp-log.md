### Changes

- The log that Docker keeps of the MCP server's container is bounded at two files of 10 MB, as the egress proxy's is.

### Adopter action

- None on a host whose Docker logs through `json-file`, its default, or `local`. With another log driver the MCP server does not start, as no cycle does there: `docker info --format '{{.LoggingDriver}}'` says which it is.
