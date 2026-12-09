### Changes

- The engine's parse of a plugin file now answers the `unnamed-import`
  error for a module that can reach the loader's own bindings: one that
  references `$import`, `$exports` or `$exportAll`, uses `arguments`
  outside a function, or calls `eval` directly. Such a source could call
  the host with the loader's import, so its imports are no longer named
  in a list; the answer is the error at the position of the reach. The
  loader also reads a loaded script's body strictly, as a module is read,
  so a function a plugin defines can no longer walk to the loader's
  frame through its caller. The build of the engine checks all of this,
  with the laws of `tools/engine/laws.mjs` answered on the bundle it
  assembled: a failed law builds no wasm (#4481).
