### Changes

- The release runs the GitHub plugin v2.1.0-beta.1, a beta for tehas 2.3.
- The read of changed pull requests goes on past one that GitHub counts more
  linked issues of than it gives. That one is left out, and the adapter host's
  log names it; the comments on it are still read. It comes again when it
  changes (tehas-app/tehas-plugin-github#399).
- The next two reads ask again for a pull request from a fork whose linked
  issues GitHub does not give at first, for at most three such at a time. One
  that they do not get either is left out
  (tehas-app/tehas-plugin-github#399).
- `readUpTo` of the MCP server's ticket tools no longer passes a pull request
  that changed in the last seconds and is held for a later read
  (tehas-app/tehas-plugin-github#400). It does pass one from a fork whose
  linked issues GitHub does not give at first: that one comes with a later
  read, or is left out.
