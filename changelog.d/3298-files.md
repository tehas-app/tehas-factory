### Changes

- The operator's file opens follow no link: a path with a link at any
  step is refused, never followed, and a device, fifo or socket placed
  in a run's root is refused at once, without a wait. Writes, listings
  and removes go by opened handles under the run's own directories, so
  nothing a name leads to can answer for an entry. Part of #3298.
- Each run now gets its own fresh run directories under the operator's
  var directory, standing at 0700, and they are taken away when the
  invocation returns, on every path it ends by. A run that finds the
  cap full makes no directories at all. Part of #3298.
