### Changes

- A `tehas:lean` or `tehas:classic` label still chooses the driver after a
  start. Before, the issue waited on every later start, retry tick or outage
  retry with "a start used the application up" until someone applied the
  driver label again. A driver label applied by an account off the list still
  chooses nothing.
