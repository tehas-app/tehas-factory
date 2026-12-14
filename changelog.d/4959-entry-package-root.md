### Changes

- The update's package check admits the two plain files every real
  plugin package carries at its root, the list of digests and the
  plugin's manifest: each stands admitted by its exact name, is held
  to the read bound of its kind, and is read out and hashed never.
  A plugin host updates to the package its entry names instead of
  refusing every published package it was ever given. A link or a
  place standing under either name, and every other member outside
  the dist place, still refuse the whole package
  (tehas-app/tehas-factory#4959).
