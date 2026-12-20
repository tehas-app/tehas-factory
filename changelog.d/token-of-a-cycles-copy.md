### Changes

- A cycle of a factory that stands alone, with no industry named, asks GitHub
  with its token again. A cycle runs from its own copy of the programs, and it
  looked for the end of its token beside that copy instead of in `~/tehas`, so
  it said `the kept token has no end to read, so this call carries no token`
  and stopped.
- A planning turn of such a factory can again file its plan or update its
  issue, and the status run at the end of a cycle no longer leaves the board
  stale until the next poll. Both run from a copy too, and read GitHub with no
  token.
- A command that finds no token kept for it says so in one line and names the
  folder. Before, its calls failed and nothing said why.
