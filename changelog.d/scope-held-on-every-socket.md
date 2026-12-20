### Changes

- The adapter host holds each caller to the scope that it names, on every
  socket: what the scope does not allow ends as refused before the request
  reaches the adapter. The factory's own programs work as before.
