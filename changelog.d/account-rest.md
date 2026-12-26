### Changes

- The one retry after a provider outage starts by itself only on the text that
  was first approved. When the text is another one now, tehas says so once on
  the issue and waits for `tehas:ready` of a listed account on the issue itself.
- That the issue starts again by itself stands in the comment of its start, so a
  start that waits says nothing.
- The reply to an approval comment that was edited, was used or is of an account
  that may not approve says that the comment starts nothing while `tehas:ready`
  is off.
- A retry with the comments reads the comments on its own issue's pull requests
  alone.
- A change of an issue and a `tehas:blocked` comment that do not count for their
  account are in the log and in `tehas status` also while there is no room for a
  cycle. A finish refused for such a change is in `tehas status`, beside
  another such line of the issue, until it is asked for again, a cycle of the
  issue runs or the issue is closed.
- For an account that came without a user id, the log, `tehas status` and the
  manual name what helps: a new comment, or the label applied by a listed
  person. They no longer say that `tehas update` alone cures it.
