### Changes

- The operator's file opens follow no link: a path with a link at any
  step is refused, never followed, and a device, fifo or socket placed
  in a run's root is refused at once, without a wait. Writes, listings
  and removes go by opened handles under the run's own directories, so
  nothing a name leads to can answer for an entry. Part of #3298.
- Each asked run now gets its own fresh run directories under the
  operator's own directory, standing at 0700, and they are taken away
  when the invocation returns, on every path it ends by, except that a
  mount found under a run is left standing with the run's set and the
  cleaning reports it. A run refused a full cap makes no directories at
  all. A plugin's kept files stand in its own directory beside the
  runs, kept between its runs and standing apart from every other
  plugin's. Part of #3298.
- The door has no asker yet: no host program asks it, and the plugin
  switch still refuses to turn on. Part of #3298.
