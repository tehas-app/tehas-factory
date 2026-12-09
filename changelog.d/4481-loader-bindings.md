### Changes

- The engine's parse of a plugin file now answers the `unnamed-import`
  error for a module that can reach the loader's own bindings: one that
  references `$import`, `$exports`, `$exportAll` or `$namespaces`, uses
  `arguments` outside a function, or calls `eval` directly. Such a
  source could call the host with the loader's import, or read a binding
  of the loader where it reads a global, so its imports are no longer
  named in a list; the answer is the error at the position of the reach.
  The optional call `eval?.()` is refused too, and the answer says it is
  an indirect eval refused for caution.
- The parse and the loader now read a plugin module one way. The loader
  writes the code that imports the module's interfaces and binds its
  exports from the parser's own tree of the module, with every name
  checked as a plain identifier or a plain string and written escaped,
  never from a textual rewrite of the source, and binds the exports
  itself. Both refuse a module the loader's reading of it as a function
  body could read otherwise: an HTML comment outside a string, template
  or comment, an import or export name that is not plain, or a text
  whose tokens, comments or syntax differ between the two readings; the
  parse answers the `unnamed-import` error at the place. A module that
  is not its imports, then its code, then at most one export list does
  not load. The loader reads the module's body strictly, as a module is
  read.
- The loader loads one module per instance: a second call of `load`,
  even after an `unload`, is refused before anything runs, so a script
  that replaced the builtins the loader writes a body with can never
  change how a second module is compiled.
- Both faces read at most 1048576 UTF-16 code units of a source and
  65536 of its tokens and comments, the end of the source counted as
  one; a source past either cap is refused, by the parse with the
  `unnamed-import` error. Both faces refuse a regular expression literal
  that names a group twice, names one with anything but a plain
  identifier, or holds more than 64 named groups, before the parser
  checks its pattern, in the same way. JavaScript lets two alternatives
  of one expression name the same group; the engine refuses that
  too, so such a plugin is refused, never read. The comparison of the two
  readings and the search for HTML comments now take one pass each.
- The loader writes each distinct specifier of a module once, as an
  entry of `$namespaces`, and each imported name as a reference to that
  entry, no longer as the whole specifier again for each name.
- The build of the engine answers the laws of `tools/engine/laws.mjs` in
  V8 and in StarlingMonkey, the engine that ships, and a failed law
  builds no wasm. For each source the laws name, loaded on an engine of
  its own, or after the one first module a law of a second load loads on
  that engine, the module gets no binding of the loader and no interface
  of the world beyond its own imports. The sources are the inputs that
  reached the loader's import before this change, and walks to a caller,
  indirect eval forms, `with`, computed access to the global object,
  `Reflect` and `import()` of a data URL: the sources named, not every
  source there is. Each of them that should load is pinned to load and
  run to its end, and each whose two readings part is pinned to be
  refused by the loader, for its reason. A second load after a script
  replaced `JSON.stringify`, `Function` or methods of strings and arrays
  is refused with nothing reached. Both faces answer within a fixed
  bound a module of about a MiB with twenty thousand import
  declarations, a regular expression of 130001 alternatives that each
  name one group, refused, one of 64 named groups and a hundred thousand
  alternatives, read, and a module that imports two thousand names from
  one specifier of 900000 characters. A failed law no longer leaves its
  temporary copy of the engine behind (#4481).
