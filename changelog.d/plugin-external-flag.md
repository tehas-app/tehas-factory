### Changes

- A vetted list can carry a plugin package built outside tehas: its entry
  names the modules by hash under `external` instead of rebuilt ones, and
  the source they were built from. `tehas plugin list` and the plugin
  status say `external` beside such a plugin, and `tehas plugin review`
  asks you by name, saying it is built outside tehas, not rebuilt. A host
  that does not know the field refuses a list that carries it, so nothing
  runs unhashed.
