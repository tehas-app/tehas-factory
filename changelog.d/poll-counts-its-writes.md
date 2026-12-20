### Changes

- The `poll` line of `tehas status`, and `poll` in `tehas api --json`, count
  the writes of a poll again. They said 0, or left the figure out, whatever
  the poll wrote: they read a log of the `gh` shim that nothing has written
  since the adapter host makes the writes. The poll now counts its own writes
  and the labels its tidy takes off or puts on, and the calls of the tidy are
  in the figure of its calls. A cycle's own writes are no longer in it, nor
  is the label `tehas:shipped` that the status run of a poll puts on.
- The record of served calls and the adapter's meter count the request of a
  download, such as a file of an issue or of a release, once for each
  download. They left it out, since the adapter host sends it itself.
