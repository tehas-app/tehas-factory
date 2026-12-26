### Changes

- The mask of the logs, the console and the MCP server hides the secrets of the factory's own files in `~/.config/tehas` by their value: the client secret of the adapter's app, the secret settings of `env`, `private.env` and `instance.env`, and the keys written out in `models.json`. [What the mask reads](/host#what-the-mask-reads) says what it does not catch. `tehas setup` says when a secret it is given is too short for the mask, and what to do with the one it replaced.
- `tehas export` writes `history.json` through the mask, as every other file of the copy that holds words of a cycle.
