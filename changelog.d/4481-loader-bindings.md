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
  body could read otherwise: an HTML comment between tokens, `<!--`
  anywhere or `-->` with no token before it on its line, an import or
  export name that is not plain, or a text whose tokens, comments or
  syntax differ between the two readings; the parse answers the
  `unnamed-import` error at the place. `<!--` or `-->` inside a string,
  a template, a regular expression literal or a comment is text, and
  `b-->0` is `b-- > 0`: these are read. A module that is not its
  imports, then its code, then at most one export list does not load.
  The loader reads the module's body strictly, as a module is read.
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
  checks its pattern, in the same way; every `(?<` that no `=` or `!`
  follows counts as a named group, inside a class or after an escape
  too, so a pattern can be refused for a group it does not name.
  JavaScript lets two alternatives of one expression name the same
  group; the engine refuses that too, so such a plugin is refused, never
  read. The comparison of the two readings and the search for HTML
  comments now take one pass each.
- A plugin file is refused, in the same way, when it holds:
  - a regular expression literal with both the flags `i` and `v` (`i`
    with `u` is read);
  - more than 131072 UTF-16 code units of regular expression literal
    text in all, each literal counted whole with its slashes and flags,
    every literal, the same one as often as it stands;
  - more than 64 property escapes, `\p{...}` or `\P{...}`, in the
    regular expression literals with the flag `u` or `v`;
  - statements nested more than 64 deep, nested blocks and labels among
    them, or classes nested more than 32 deep, through computed keys too;
  - a number literal of more than 1024 UTF-16 code units, in any base, a
    BigInt or not.
  The largest regular expression text measured in real plugin and
  library code is about 84000 code units in one file. A source nested
  past the engine's stack is the `unnamed-import` error, never an error
  of the engine's own. The loader also refuses a body it writes longer
  than 32 times the module, with "a body of the loader longer than 32
  times the module", which no source within these caps reaches: the
  widest a module grows is an import of names of one character, about
  15.5 times. A `let` of many names no longer takes the parser a time
  that grows with the square of the names.
- A plugin file is also refused, in the same way, when it holds more
  than 8192 declared names, more than 18432 identifier tokens or more
  than 8192 statements. Declared names are every name a scope declares,
  each name of a function or class expression and each specifier of an
  export list, in every scope. Identifier tokens are the tokens the
  parser reads as a name or a private name, keywords used as property
  names, as in `.catch` or `.default`, among them. Statements are every
  statement and declaration, in every scope. Without these caps the load
  of a module of about a MiB of declared names, or of uses of them, went
  past the 128 MiB the operator gives a run. The largest admitted real
  files measured hold 3658 names, 17776 identifier tokens and 5241
  statements, so the cap on identifier tokens sits close over the
  largest real file. A refused file, a vendored library among them, is
  the `unnamed-import` error whose message names the cap it passed. A
  raise of a cap goes with tehas-app/tehas-factory#4537.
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
  bound a module of about a MiB with 8191 import declarations, a regular
  expression of 130001 alternatives that each name one group, refused,
  one of 64 named groups and fifty thousand alternatives, read, the same
  with a hundred thousand, past the cap of regular expression text,
  refused, and a module that imports two thousand names from one
  specifier of 900000 characters. Each cap above is timed at the full
  size it admits and one past it, and so is one module that holds both
  the regular expression text at its cap and a `let` of names to the cap
  of names. In StarlingMonkey the laws hold the engine's memory after
  each face to the 128 MiB the operator gives a run, and load the three
  modules of names and their uses measured highest three times each,
  each time on an engine of its own; the highest measured is about 107
  MiB. In StarlingMonkey the loader refuses every property escape today,
  where the parse reads them. A failed law no longer leaves its
  temporary copy of the engine behind (#4481).
