### Changes

- The plugin engine now answers the parse the vetting of a `dist/` asks
  for: the engine component exports `tehas:engine/parse`, which reads one
  file's JavaScript and answers the imports its source names or its
  syntax error with its position, running none of the source. The engine
  is built for the `engine` world of `api/engine/`, which keeps what the
  plugin world gives a plugin and adds this parse; a plugin cannot call
  it. `cargo xtask engine-check` requires the export, so an engine without
  it is never published (#3301).
