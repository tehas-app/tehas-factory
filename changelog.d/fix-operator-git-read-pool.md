### Changes

- A plugin run's `git.*` calls now charge the bytes of their answers to
  the run's read pool, the same pool its `fs.*` reads spend from. An
  answer the pool cannot hold answers `budget` and fails that call, not
  the run: its data is dropped, nothing reaches the plugin, and the run
  goes on and may make further calls. An answer that is refused before
  the port is asked charges nothing.
