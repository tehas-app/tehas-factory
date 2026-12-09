### Changes

- The engine's parse of a plugin file now answers the `unnamed-import`
  error for a module that can reach the loader's own bindings: one that
  references `$import`, `$exports` or `$exportAll`, uses `arguments`
  outside a function, or calls `eval` directly. Such a source could call
  the host with the loader's import, so its imports are no longer named
  in a list; the answer is the error at the position of the reach. The
  optional call `eval?.()` is refused too, and the answer says it is an
  indirect eval refused for caution.
- The parse and the loader now read a plugin module one way. The loader
  writes the code that imports the module's interfaces and binds its
  exports from the parser's own tree of the module, with every name
  checked as a plain identifier or a plain string and written escaped,
  never from a textual rewrite of the source, and binds the exports
  itself. Both refuse a module the loader's reading of it as a function
  body could read otherwise: an HTML comment outside a string, template
  or comment, an import or export name that is not plain, or a text whose
  tokens, comments or syntax differ between the two readings; the parse
  answers the `unnamed-import` error at the place. A module that is not
  its imports, then its code, then at most one export list does not load.
  The loader reads the module's body strictly, as a module is read.
- The build of the engine answers the laws of `tools/engine/laws.mjs` in
  V8 and in StarlingMonkey, the engine that ships, and a failed law
  builds no wasm. For each of the sources below, loaded on an engine of
  its own, the module gets no binding of the loader and no interface of
  the world beyond its own imports. The sources are the inputs that reached the loader's import before this
  change, and walks to a caller, indirect eval forms, `with`, computed
  access to the global object, `Reflect` and `import()` of a data URL:
  the sources named, not every source there is. A failed law no longer
  leaves its temporary copy of the engine behind (#4481).
