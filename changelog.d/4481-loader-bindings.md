### Changes

- The engine's parse of a plugin file now answers the `unnamed-import`
  error for a module that can reach the loader's own bindings: one that
  references `$import`, `$exports`, `$exportAll` or `$namespaces`, uses
  `arguments` outside a function, or calls `eval` directly. Such a
  source could call the host with the loader's import, or read a binding
  of the loader where it reads a global, so its imports are no longer
  named in a list; the answer is the error at the position of the reach.
  The optional call `eval?.()` is refused too, and the answer says it is
  an indirect eval refused for caution. The loader refuses each of these
  reaches as well, in the module it compiles, with the parse's reason,
  and so it does a dynamic `import()` whose argument names no
  specifier, anything but a string literal or a template literal with no
  substitution, which the parse already refused: before, such a module
  loaded and could call an interface of the world its list did not name.
- The loader now takes code compiled from strings away before a plugin's
  module runs: the `Function` constructor, the async, generator and async
  generator function constructors, reached as globals or as the
  `constructor` of any function, and `eval` each throw "code compiled
  from a string at run time, which the engine refuses", and a plugin
  cannot put them back. Each is replaced by a function of its own with
  the name and the length of the one it replaces, and the prototype of
  the constructor it replaces, so `instanceof` each kind of function, a
  function's `constructor.name`, and `Function.prototype` with its
  `call`, `apply`, `bind` and `toString` answer as before. Two things
  change for code that compiles no string: the slots take no write, so
  in strict code an assignment to a function's `constructor`, or to
  `Function` or `eval`, throws a `TypeError`; and `toString` of those
  constructors and of `eval` gives the text of the function that throws.
  Before, a plugin could build a string that the
  engine's own `import()` compiled into a reach of any interface of the
  world, which the parse's list did not name. The host's check of each
  call against the plugin's grants stood behind it then and still does.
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
  - expressions nested more than 256 levels deep, the statements and
    classes around them counted: parentheses, brackets, braces and
    templates, calls, `import()` and the parameters of functions, chains
    of members, optional links and calls, conditionals, unary and binary
    operators, arrows, functions and binding patterns each count,
    weighted by what each costs the compile in StarlingMonkey, which
    failed on 80 nested parentheses after the parse read them. Every
    nesting the load in StarlingMonkey was measured to fail on, by
    running out of stack, a trap, memory or time, counts at least 342,
    over the cap of 256, save arrows nested in the parameters of arrows,
    which the next cap holds, and a run of one operator, which the parse
    refuses where it runs out of its own stack;
  - arrow functions nested more than 2 deep through the parameters of
    arrow functions, their defaults and patterns among them.
    StarlingMonkey reads an arrow's parameters twice, so each level
    doubled what the load cost: 19 levels of `(a=`, 160 bytes, trapped
    the instance, and 18 left 114 MiB of the 128 MiB a run is given; at
    2 levels, within every cap, the shapes measured highest left up to
    125 MiB;
  - a number literal of more than 1024 UTF-16 code units, in any base, a
    BigInt or not;
  - in module form, a hashbang line at its start, which the loader's
    body does not hold.
  The largest regular expression text measured in real plugin and
  library code is about 84000 code units in one file, the deepest real
  expression counts 194, and real arrows nest at most 2 deep through the
  parameters of arrows. A source nested past the cap of expression
  depth, or one that runs the parser out of stack all the same, is the
  `unnamed-import` error, never the `syntax` error. The loader also
  refuses a body it writes longer than 32 times the module plus 64 code
  units, with "a body of the loader longer than 32 times the module plus
  64 code units", which no source within these caps reaches: the widest
  a module grows is an import of names of one character, about 15.5
  times. A `let` of many names no longer takes the parser a time that
  grows with the square of the names.
- A plugin file is also refused, in the same way, when it holds more
  than 8192 declared names, more than 18432 identifier tokens, more
  than 8192 statements or more than 2048 elements. Declared names are
  every name a scope declares,
  each name of a function or class expression and each specifier of an
  export list, in every scope; a `var` counts once in each scope from its
  block out to its function or the module, so names times depth is
  bounded too. Identifier tokens are the tokens the
  parser reads as a name or a private name, keywords used as property
  names, as in `.catch` or `.default`, among them. Statements are every
  statement and declaration, in every scope. Elements are each class,
  each element of a class (a field, a method, an accessor, a static
  block), each element of an array pattern, holes among them, and each
  spread or rest element. Without these caps the load
  of a module of about a MiB of declared names, or of uses of them, went
  past the 128 MiB the operator gives a run, and so did a `var` of 8191
  names 62 blocks deep, 127 classes of 256 numeric fields in the default
  of one arrow (140 MiB) and an array pattern of 65517 holes (183 MiB).
  The largest admitted real files measured hold 3858 names, 17776
  identifier tokens, 5241 statements and 871 elements, so the cap on
  identifier tokens sits close over the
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
  run to its end, each that compiles a string is pinned to be refused by
  the loader there, and each whose two readings part is pinned to be
  refused by the loader, for its reason. A module that compiles an
  `import()` of a world interface from a string, by each constructor and
  indirect eval, and calls into it is refused before any call of the
  world: in StarlingMonkey the laws log every call of the world's
  functions, by any route, and know the engine's own module namespaces.
  A second load after a script replaced `JSON.stringify` or methods of
  strings and arrays is refused with nothing reached, and a script that
  writes `Function` is refused. After a load, functions are instances
  of `Function` and the methods of `Function.prototype` work, a
  module that compiles no string leaves what it leaves where nothing is
  sealed, `instanceof` each of the four function constructors, the
  constructor's name and co's `isGeneratorFunction` answer for each kind
  of function as where nothing is sealed, and in strict code an
  assignment to a function's `constructor` throws a `TypeError`. An
  `import()` of a world interface through a concatenation, a join, a
  template with a substitution or a variable is refused by both faces
  with one reason, before any call of the world. Both
  faces answer within a fixed
  bound a module of about a MiB with 8191 import declarations, a regular
  expression of 130001 alternatives that each name one group, refused,
  one of 64 named groups and fifty thousand alternatives, read, the same
  with a hundred thousand, past the cap of regular expression text,
  refused, and a module that imports two thousand names from one
  specifier of 900000 characters. Each cap above is timed at the full
  size it admits and one past it, and so is one module that holds both
  the regular expression text at its cap and a `let` of names to the cap
  of names. In StarlingMonkey the laws hold the engine's memory after
  each face to the 128 MiB the operator gives a run, and load the five
  modules of names and their uses measured highest, one of them filled
  to the cap of identifier tokens and one a `var` 62 blocks deep at the
  caps, and five modules at the cap of elements, filled with literals
  to the cap of tokens, at the top, in arrows and in arrows the module
  calls, three times each,
  each time on an engine of its own; the highest a law measured is
  113 MiB, and the highest any measured source within the caps left is
  125 MiB, under the limit of 128 MiB. 16300 class expressions in the
  defaults of two nested arrows are now refused at the 2049th class.
  The build holds a table of every node type the pinned parser makes,
  with the cap that counts it or the most memory measured for as many
  of it as the caps admit, and fails where the parser makes a type the
  table does not list. In StarlingMonkey the loader refuses every
  property escape today, where the parse reads them. A failed law no
  longer leaves its temporary copy of the engine behind (#4481).

### Adopter action

A plugin file past one of the caps is refused when it is vetted, a
vendored library among them, and the refusal names the cap. Split the
file, or trim what it bundles, until it fits; a raise of a cap goes with
tehas-app/tehas-factory#4537. A plugin that builds code from a string
at run time, with `Function`, `eval` or the like, now fails where it
does so: ship that code as written in the module instead. A plugin
whose module calls `import()` with anything but a string literal or a
template literal with no substitution, which the vetting already
refused, now fails to load too: write each specifier as a string
literal. Code that never compiles a string runs as before, with two
changes: in strict code an assignment to a function's `constructor`,
or to `Function` or `eval`, now throws a `TypeError`, because those
slots are locked; and `toString` of the function constructors and of
`eval` gives the text of the function that throws.
