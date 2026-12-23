### Changes

- A factory works on a project with about 300 open issues; before, one poll could
  read fewer. How many it can read also depends on how fast the site answers,
  since one read has half a minute.
- When the open issues are too many for one read, the line in
  `~/tehas/logs/dispatch.log` says so, and what to do: close the ones that are
  done with.
- While the polls cannot read the queue, `tehas status` says since when, that
  nothing starts, and the last failure.
