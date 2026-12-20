### Changes

- An open issue with a sub-issue in another repository no longer stops the
  poll. The issue itself starts once its sub-issues are closed, as before. The
  adapter host drops the
  title of the foreign sub-issue, keeps its number, state, link and repository,
  and passes the rest of the answer on. Until now it held the whole answer back.
- The adapter host's log line for such a cut now reads `<n> references to
  another repository cut to their coordinates`, for closing pull requests too.
