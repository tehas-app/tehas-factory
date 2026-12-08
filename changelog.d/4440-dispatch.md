### Changes

- The dispatcher can read its ports from the operator's adapter: with
  TEHAS_ADAPTER on (the adapter is still being built, and a release refuses
  the setting), the poll takes its handles, its board and its mark word map
  over its own caller socket instead of building a GitHub site of its own,
  and an adapter that is down or broken stops the poll with 78 before its
  lock and before any write (#4440).
