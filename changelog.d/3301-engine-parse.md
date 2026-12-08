### Changes

- The plugin engine now answers the parse the vetting of a `dist/` asks
  for: the engine component exports `tehas:engine/parse`, which reads one
  file's JavaScript and answers the imports its source names, or names the
  dynamic `import` it cannot name with its position, or answers its syntax
  error with its position, running none of the source. A parse refuses
  once any script has been loaded on the engine, so the operator
  instantiates a fresh engine per vetting. The engine is built for the
  `engine` world of `api/engine/`, which keeps what the plugin world gives
  a plugin and adds this parse; a plugin cannot call it. `cargo xtask
  engine-check` requires the export and its shape, so an engine whose
  parse is missing or built differently is never published (#3301).
