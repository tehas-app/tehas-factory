### Changes

- The sandbox build asks and smokes lean: the base image is checked against
  what `work-lean` answers, and one offline lean work turn runs in each new
  image before the uid tag moves, which must reach its own end with a result
  document. The build no longer asks the runner for a restart, since lean
  1.0.x has none yet.
