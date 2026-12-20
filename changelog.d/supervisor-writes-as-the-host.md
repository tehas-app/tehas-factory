### Changes

- A cycle of a factory that stands alone can again change its issue's labels
  and comment on it. Its supervisor asked for the token of the cycle's
  container, which may only read issues, so GitHub refused every one of these
  writes. It now asks for the host's own token, as the dispatcher does. The
  container still gets the narrow one.
