### Changes

- The lines of the dispatcher's log are not on the host alone: `factory_events` of the MCP server and `GET /v1/events` of the read server give them, through the mask, to everybody whose key or right allows it. So a value that a line of that log said by mistake can have reached them too. If a search of the logs finds a secret there, make it anew, even if few people have an account on the host.
