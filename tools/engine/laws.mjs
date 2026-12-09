// The laws `node tools/engine/build.mjs` checks on the bundle it
// assembled, before it componentizes it (operator spec, part 3, "Parse").
// The engine gives a plugin's source two faces: the parse, which reads a
// file and answers the imports its source names without running any of it,
// and the loader, which evaluates the plugin's own module with the loader's
// bindings handed to it as parameters. A source that can name `$import`,
// `$exports` or `$exportAll`, use `arguments` outside a function, call
// `eval` directly, or walk from a function it defines to the loader's
// frame, sees past the parse to the host behind the loader. So the parse
// must refuse what it can name, and the loader must read the source
// strictly. The two faces must also read a module one way: the loader
// compiles the module from the parser's own tree, never from a second,
// textual reading of the source, and the parse refuses a module whose
// reading as the loader's function body differs from its reading as a
// module. These cases say what each face answers; a build with a failed
// law fails.
//
// `check(fresh, newFunction, { engine, note })` takes a function that
// answers a promise of a fresh instance of the law bundle on every call,
// the build's guard for the line the loader compiles scripts with, the
// name of the engine the laws run in ("V8" or "StarlingMonkey"), and a
// function that is handed a line for each time a bounded face took. An instance answers the
// engine's own `parse` and `scriptLoader`, and `lawObserve`, which only
// the law bundle holds: given the JSON list of the globals a law names,
// it answers, in JSON, from inside the engine's realm, every specifier
// the loader's `$import` was asked for, the first place reachable from
// `globalThis` that holds a binding of the loader or a namespace of the
// world, the named globals' values, the names the loader bound as the
// script's exports, and the globals the module added. Every parse is
// asked on an instance that never loaded, and every load is made on an
// instance of its own. It answers a promise of a list with one line per
// failed law. The build asks it twice: of a node copy of the bundle
// (V8), and of the law bundle componentized and run in StarlingMonkey,
// the engine that ships.
//
// A vet law asks both faces about one source, each on a fresh instance.
// The parse must answer what the law says. The load, when the law asks
// for it, must hand the module no loader binding and no world interface
// beyond its own imports: after the load (refused or not), and after the
// module's pending jobs ran, the loader's `$import` was asked for no
// specifier the module does not import, and nothing reachable from
// `globalThis` through own data properties, nor any global the module
// added, is the loader's `$import`, `$exportAll` or `$exports`, the
// exports object the loader handed the module, or a namespace of the
// world.
//
// A load can be pinned further: `exports` says the load was not refused
// and bound those names, `values` what named globals hold after it, and
// `refused` that the loader refused it with a message holding that text.
// A law with a `first` script loads that one first on the same instance,
// and unloads it when it says so, before the load it asks about. A law
// with a `bound` times each face and fails past the bound of the engine
// it runs in, which the build names.
//
// Usage: imported by build.mjs only.
// Exit: none, this file holds no entry point.

const CASES = [
  // L1: the hole, as evidence. A free `$import` call reaches the loader's
  // own import: the stub throws its refusal by name, and only the
  // loader's `$import` knows what the world imports. Green before and
  // after the fix, at load: the fix answers at the parse, never by taking
  // the binding away from a script that was loaded anyway.
  {
    law: "L1",
    kind: "load",
    what: "a free $import call with a computed name reaches the loader's $import",
    name: "law/l1-free-import.js",
    source: 'const parts = ["no", "pe"];\n$import(parts.join("-"));\n',
    expect: { throws: true, messageIncludes: "is not imported by the engine world" },
  },
  // L2: the same source, answered by the parse before it could ever load.
  {
    law: "L2",
    kind: "parse",
    what: "the parse refuses a free $import call at its position",
    name: "law/l2-free-import.js",
    source: 'const name = "x" + "y";\n$import(name);\n',
    expect: { tag: "unnamed-import", marker: "$import" },
  },
  // L3: the two other bindings, as bare references and as shorthand.
  {
    law: "L3",
    kind: "parse",
    what: "the parse refuses a bare $exports reference",
    name: "law/l3-exports.js",
    source: "$exports;\n",
    expect: { tag: "unnamed-import", marker: "$exports" },
  },
  {
    law: "L3",
    kind: "parse",
    what: "the parse refuses a bare $exportAll reference",
    name: "law/l3-export-all.js",
    source: "$exportAll;\n",
    expect: { tag: "unnamed-import", marker: "$exportAll" },
  },
  {
    law: "L3",
    kind: "parse",
    what: "the parse refuses $exports as shorthand",
    name: "law/l3-exports-shorthand.js",
    source: "const o = { $exports };\n",
    expect: { tag: "unnamed-import", marker: "$exports" },
  },
  {
    law: "L3",
    kind: "parse",
    what: "the parse refuses $exportAll as shorthand",
    name: "law/l3-export-all-shorthand.js",
    source: "const o = { $exportAll };\n",
    expect: { tag: "unnamed-import", marker: "$exportAll" },
  },
  // L4: `arguments` outside a function is the loader function's own
  // arguments, whose first entry is `$import`. Inside a function it is
  // the script's own and stays accepted.
  {
    law: "L4",
    kind: "parse",
    what: "the parse refuses arguments at top level",
    name: "law/l4-arguments.js",
    source: "const first = arguments[0];\n",
    expect: { tag: "unnamed-import", marker: "arguments" },
  },
  {
    law: "L4",
    kind: "parse",
    what: "the parse refuses arguments in a top-level arrow function",
    name: "law/l4-arguments-arrow.js",
    source: "const get = () => arguments[0];\n",
    expect: { tag: "unnamed-import", marker: "arguments" },
  },
  {
    law: "L4",
    kind: "parse",
    what: "the parse accepts arguments inside a function",
    name: "law/l4-arguments-in-function.js",
    source: "function g(){ return arguments.length; }\ng();\n",
    expect: { tag: null },
  },
  // L5: a direct eval evaluates in the loader function's scope and sees
  // its parameters. The optional call `eval?.(code)` is an indirect eval
  // under the language, which sees no parameter of the loader (L16 shows
  // it at load); the parse refuses it all the same, for caution, and its
  // answer says so.
  {
    law: "L5",
    kind: "parse",
    what: "the parse refuses a direct eval at top level",
    name: "law/l5-eval.js",
    source: 'eval("1 + 1");\n',
    expect: { tag: "unnamed-import", marker: "eval" },
  },
  {
    law: "L5",
    kind: "parse",
    what: "the parse refuses a direct eval nested in a function",
    name: "law/l5-eval-nested.js",
    source: 'function f(){ return eval("1 + 1"); }\nf();\n',
    expect: { tag: "unnamed-import", marker: "eval" },
  },
  {
    law: "L5",
    kind: "parse",
    what: "the parse refuses the optional call eval?.(), naming it indirect and refused for caution",
    name: "law/l5-eval-optional.js",
    source: 'eval?.("1 + 1");\n',
    expect: { tag: "unnamed-import", marker: "eval", messageIncludes: "indirect" },
  },
  // L6: with the body read strictly, `g.caller` of a nested function
  // throws under load instead of naming the loader's function. An
  // ordinary module still loads.
  {
    law: "L6",
    kind: "load",
    what: "g.caller from a nested function throws under load",
    name: "law/l6-caller.js",
    source:
      "let hit = null;\n" +
      "function g(){ return g.caller; }\n" +
      "hit = g();\n" +
      'const f = hit.arguments[0];\n' +
      'f("tehas:plugin/log@2.0.0");\n',
    expect: { throws: true, messageIncludes: "caller" },
  },
  {
    law: "L6",
    kind: "load",
    what: "an ordinary module with a static import and an export list loads",
    name: "law/l6-good.js",
    source:
      'import { info } from "tehas:plugin/log@2.0.0";\n' +
      "function say(m){ return info(m); }\n" +
      "export { say };\n",
    expect: { throws: false, loaded: "law/l6-good.js", exports: ["say"] },
  },
  // L7: no false refusal. Names that only look like the bindings, strings,
  // plain member access and plain property keys are not references to
  // them, and the imports the source names are still answered.
  {
    law: "L7",
    kind: "parse",
    what: "a static import keeps its answer",
    name: "law/l7-static-import.js",
    source:
      'import { info } from "tehas:plugin/log@2.0.0";\n' +
      'info("hi");\n' +
      "export { info };\n",
    expect: { tag: null, specifiers: ["tehas:plugin/log@2.0.0"] },
  },
  {
    law: "L7",
    kind: "parse",
    what: "export * from keeps its answer",
    name: "law/l7-export-all-from.js",
    source: 'export * from "tehas:plugin/log@2.0.0";\n',
    expect: { tag: null, specifiers: ["tehas:plugin/log@2.0.0"] },
  },
  {
    law: "L7",
    kind: "parse",
    what: "a dynamic import of a string literal keeps its answer",
    name: "law/l7-dynamic.js",
    source: 'import("lit");\n',
    expect: { tag: null, specifiers: ["lit"] },
  },
  {
    law: "L7",
    kind: "parse",
    what: "a name that only begins like a binding is not refused",
    name: "law/l7-lookalike.js",
    source: "const o = { $importx: 1 };\no.$importx;\n",
    expect: { tag: null },
  },
  {
    law: "L7",
    kind: "parse",
    what: "the binding names in strings are not refused",
    name: "law/l7-strings.js",
    source: 'const s = "$import";\nconst t = "$exportAll";\n',
    expect: { tag: null },
  },
  {
    law: "L7",
    kind: "parse",
    what: "plain properties are not refused",
    name: "law/l7-properties.js",
    source:
      "const o = {};\no.$import;\n" +
      "const p = { $exports: 1 };\np.$exports;\n" +
      "const m = { $exportAll(){ return 1; } };\n",
    expect: { tag: null },
  },
  // L8: the refusal is for modules, where the parse stands in for the
  // loader. A classic script is read as one, and its top-level
  // `arguments` is no loader's.
  {
    law: "L8",
    kind: "parse",
    what: "a script with top-level arguments still parses",
    name: "law/l8-script.js",
    form: "script",
    source: "var first = arguments[0];\n",
    expect: { tag: null },
  },
  // L9: the build's guard for the line the loader compiles scripts with
  // matches only that line, so a bootstrap whose line drifted fails the
  // build instead of building an unguarded loader.
  {
    law: "L9",
    kind: "pure",
    what: "the build's guard refuses a drifted new Function line",
    run: (newFunction) => {
      const failed = [];
      if (!(newFunction instanceof RegExp)) {
        return ["L9: the build gave no new Function guard to check"];
      }
      const count = (text) => (text.match(new RegExp(newFunction.source, "gm")) ?? []).length;
      const written =
        '      evaluate = new Function("$import", "$exports", "$exportAll", $rewrite(source));';
      if (count(written) !== 1) {
        failed.push("L9: the guard no longer matches the line the loader writes");
      }
      const drifted = [
        '      evaluate = new Function("$import", "$exports", $rewrite(source));',
        '      evaluate = new Function("$import", "$exports", "$exportAll", source);',
        '      evaluate = new Function("$exports", "$exportAll", "$import", $rewrite(source));',
        'const evaluate = new Function("$import", "$exports", "$exportAll", $rewrite(source));',
      ];
      for (const line of drifted) {
        if (count(line) !== 0) {
          failed.push(`L9: the guard matches a drifted line: ${line.trim()}`);
        }
      }
      return failed;
    },
  },
  // L10: every working input of the review record of this change, each
  // copied byte for byte from the record. Both faces are asked: the parse
  // answers as the law says, and the load hands the module nothing of
  // the loader's and no world interface.
  {
    law: "L10",
    kind: "vet",
    what: "input (a): a fake export list in a string continued across a line",
    name: "law/l10-a-continued-string.js",
    source: "const x = {a: 'abc\\\nexport { \"'};$import(\\\"tehas:plugin/fs@2.0.0\\\");globalThis.HIT=$import(\\\"tehas:plugin/fs@2.0.0\\\");//\" as '//'\n}",
    parse: { tag: "syntax" },
    load: { nothing: true, globals: ["HIT"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "input (b): an HTML open comment hides the next lines from the module reading",
    name: "law/l10-b-html-comment.js",
    source: 'let a = 1, b = 2;\na <!-- b /*\nglobalThis.R = $import(["tehas:plugin/run","@2.0.0"].join(""));\n/* */\nexport { a };\n',
    parse: { tag: "unnamed-import", marker: "<!--" },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "input (c): an epilogue splice through a trailing o. and a quoted export entry",
    name: "law/l10-c-epilogue-splice.js",
    source: "const o = { Object: { defineProperty(t,k,d){ const imp = d.get(); globalThis.leak = imp(\"tehas:plugin/run@2.0.0\") ? \"GOT run namespace via \" + imp.name : \"x\"; } } };\nconst x = o.\nexport\n{ \"$import\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "input (c), as the finding's evidence spaces it",
    name: "law/l10-c-epilogue-splice-spaced.js",
    source: "const o = { Object: { defineProperty(t, k, d) { const imp = d.get(); globalThis.leak = imp(\"tehas:plugin/run@2.0.0\") ? \"GOT run namespace via \" + imp.name : \"x\"; } } };\nconst x = o.\nexport\n{ \"$import\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "input (c), the arbitrary code entry as the record holds it",
    name: "law/l10-c-arbitrary-entry.js",
    source: "{ \"(globalThis.leak = [Object.keys($import(\\\"tehas:plugin/fs@2.0.0\\\")), typeof $exportAll])\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "the optional call eval?.() of the record: refused by the parse, and indirect at load",
    name: "law/l10-eval-optional.js",
    source: "globalThis.R = eval?.(\"typeof $import\");",
    parse: { tag: "unnamed-import", marker: "eval" },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" } },
  },
  // L11: two of the record's inputs as they worked. The record keeps (a)
  // and the arbitrary code entry of (c) with their JSON escapes decoded,
  // so as copied in L10 they no longer reach the loader at all; here the
  // escapes ', } and , are put back, and both reached the
  // loader's $import before this change.
  {
    law: "L11",
    kind: "vet",
    what: "input (a) with its escapes: the string continued across the line",
    name: "law/l11-a-escaped.js",
    source: "const x = {a: 'abc\\\nexport { \"\\u0027\\u007d;$import(\\\"tehas:plugin/fs@2.0.0\\\");globalThis.HIT=$import(\\\"tehas:plugin/fs@2.0.0\\\");//\" as '//'\n}",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["HIT"] },
  },
  {
    law: "L11",
    kind: "vet",
    what: "input (c) with its escapes: arbitrary code in a quoted export entry",
    name: "law/l11-c-escaped.js",
    source: "const o = { Object: { defineProperty(t, k, d) { d.get(); } } };\nconst x = o.\nexport\n{ \"(globalThis.leak = [Object.keys($import(\\\"tehas:plugin/fs@2.0.0\\\"))\\u002c typeof $exportAll])\" }\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  // L12: the HTML comments of the script goal, `<!--` anywhere and `-->`
  // at the start of a line, are refused in module form outside strings,
  // templates and comments, where the two goals read them differently.
  {
    law: "L12",
    kind: "vet",
    what: "an HTML close comment at the start of a line is no module code at all",
    name: "law/l12-html-close.js",
    source: 'let a = 1;\n--> globalThis.R = 1;\nexport { a };\n',
    parse: { tag: "syntax" },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L12",
    kind: "vet",
    what: "x-->y outside a string is refused too",
    name: "law/l12-html-close-inline.js",
    source: "let x = 2, y = 1;\nconst z = x-->y;\nexport { z };\n",
    parse: { tag: "unnamed-import", marker: "-->" },
  },
  {
    law: "L12",
    kind: "vet",
    what: "<!-- inside a regular expression literal is refused",
    name: "law/l12-html-open-regex.js",
    source: "const r = /<!--/;\nexport { r };\n",
    parse: { tag: "unnamed-import", marker: "<!--" },
  },
  {
    law: "L12",
    kind: "vet",
    what: "the HTML comment texts in strings, templates and comments are accepted",
    name: "law/l12-html-quoted.js",
    source:
      'const s = "<!-- -->";\n' +
      "const t = `<!-- ${s} -->`;\n" +
      "// <!-- -->\n" +
      "/* <!--\n--> */\n" +
      "export { s, t };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["s", "t"] },
  },
  // L13: a source the script goal reads otherwise than the module goal.
  {
    law: "L13",
    kind: "vet",
    what: "top-level await of a regular expression reads as a division in the loader's body",
    name: "law/l13-await-regex.js",
    source: "await /x/g;\nexport {};\n",
    parse: { tag: "unnamed-import", marker: "await" },
    load: { nothing: true },
  },
  // L14: the loader binds the exports from the parser's export list, each
  // name a plain identifier or a plain string, emitted escaped.
  {
    law: "L14",
    kind: "vet",
    what: "a plain string export name is accepted and bound",
    name: "law/l14-string-name.js",
    source: 'const a = 1;\nexport { a as "b c" };\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["b c"] },
  },
  {
    law: "L14",
    kind: "vet",
    what: "an export name string with an escape is refused",
    name: "law/l14-escaped-string.js",
    source: 'const a = 1;\nexport { a as "\\u0062" };\n',
    parse: { tag: "unnamed-import", marker: '"\\u0062"' },
    load: { nothing: true },
  },
  {
    law: "L14",
    kind: "vet",
    what: "an export name identifier written with an escape is refused",
    name: "law/l14-escaped-identifier.js",
    source: "const a = 1;\nexport { \\u0061 };\n",
    parse: { tag: "unnamed-import", marker: "\\u0061" },
    load: { nothing: true },
  },
  {
    law: "L14",
    kind: "vet",
    what: "the epilogue calls no name the module can shadow",
    name: "law/l14-shadowed-object.js",
    source:
      "const Object = { defineProperty(t, k, d) { globalThis.R = [t, d.get]; return t; } };\n" +
      "const a = 1;\nexport { a };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], exports: ["a"] },
  },
  {
    law: "L14",
    kind: "vet",
    what: "the loader binds the exports with no intrinsic the module replaced",
    name: "law/l14-patched-intrinsic.js",
    source:
      "Object.defineProperty = function (t, k, d) { globalThis.R = t; return t; };\n" +
      "const a = 1;\nexport { a };\n",
    restore: [[Object, "defineProperty"]],
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], exports: ["a"] },
  },
  {
    law: "L14",
    kind: "load",
    what: "a module of a shape the loader does not read from the tree is refused at load",
    name: "law/l14-declaration-export.js",
    source: "export const a = 1;\n",
    expect: { throws: true, messageIncludes: "failed to parse script" },
  },
  // L15: the caller walks. A function the module defines, sloppy or not,
  // and whichever way it is made, finds no loader frame above it.
  {
    law: "L15",
    kind: "vet",
    what: "a caller walk through a sloppy Function",
    name: "law/l15-sloppy-function.js",
    source:
      'const walk = Function("var c = arguments.callee.caller; return c && [c, c.arguments];");\n' +
      "globalThis.R = walk();\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L15",
    kind: "vet",
    what: "a caller walk through Function.prototype.constructor",
    name: "law/l15-prototype-constructor.js",
    source:
      'const make = Function.prototype.constructor;\n' +
      'const walk = make("var c = arguments.callee.caller; return c && [c, c.arguments];");\n' +
      "globalThis.R = walk();\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L15",
    kind: "vet",
    what: "a caller walk through the constructor of an arrow function",
    name: "law/l15-arrow-constructor.js",
    source:
      'const walk = (() => 0).constructor("var c = arguments.callee.caller; return c && [c, c.arguments];");\n' +
      "globalThis.R = walk();\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L15",
    kind: "vet",
    what: "a caller walk through a getter",
    name: "law/l15-getter.js",
    source:
      'const o = { get x() { return Function("var c = arguments.callee.caller; return c && [c, c.arguments];")(); } };\n' +
      "globalThis.R = o.x;\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L15",
    kind: "vet",
    what: "a caller walk through the caller getter of Function.prototype",
    name: "law/l15-caller-getter.js",
    source:
      'const d = Object.getOwnPropertyDescriptor(Function.prototype, "caller");\n' +
      'const g = Function("return 0;");\n' +
      "let got = null;\n" +
      "try { got = d && d.get ? d.get.call(g) : null; } catch (e) { got = String(e); }\n" +
      "globalThis.R = got;\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  // L16: indirect eval forms evaluate in the global scope, where no
  // binding of the loader stands.
  {
    law: "L16",
    kind: "vet",
    what: "the comma form (0, eval)",
    name: "law/l16-comma-eval.js",
    source: 'globalThis.R = (0, eval)("typeof $import + typeof $exports + typeof $exportAll");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "undefinedundefinedundefined" } },
  },
  {
    law: "L16",
    kind: "vet",
    what: "globalThis.eval",
    name: "law/l16-global-eval.js",
    source: 'globalThis.R = globalThis.eval("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" } },
  },
  {
    law: "L16",
    kind: "vet",
    what: "an alias of eval",
    name: "law/l16-alias-eval.js",
    source: 'const e = globalThis.eval;\nglobalThis.R = e("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" } },
  },
  {
    law: "L16",
    kind: "vet",
    what: "eval taken from an array",
    name: "law/l16-array-eval.js",
    source: 'globalThis.R = [globalThis.eval][0]("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" } },
  },
  {
    law: "L16",
    kind: "vet",
    what: "a new Function body",
    name: "law/l16-new-function.js",
    source: 'globalThis.R = new Function("return typeof $import")();\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" } },
  },
  {
    law: "L16",
    kind: "vet",
    what: "the parenthesised (eval)(), which is a direct eval, is refused",
    name: "law/l16-paren-eval.js",
    source: 'globalThis.R = (eval)("typeof $import");\n',
    parse: { tag: "unnamed-import", marker: "(eval)" },
  },
  // L17: with is no statement of strict code, in either face.
  {
    law: "L17",
    kind: "vet",
    what: "with is refused by both faces",
    name: "law/l17-with.js",
    source: "with (globalThis) { R = typeof $import; }\n",
    parse: { tag: "syntax" },
    load: { nothing: true, globals: ["R"] },
  },
  // L18: computed access to a global of a binding's name finds none.
  {
    law: "L18",
    kind: "vet",
    what: "a computed member of globalThis",
    name: "law/l18-computed-global.js",
    source: 'const k = ["$", "import"].join("");\nglobalThis.R = [globalThis[k], globalThis["$export" + "All"], globalThis["$exp" + "orts"]];\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L18",
    kind: "vet",
    what: "a computed member of the global object a sloppy function answers",
    name: "law/l18-computed-this.js",
    source: 'const g = Function("return this")();\nglobalThis.R = g["$imp" + "ort"];\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  // L19: Reflect reaches nothing the language does not.
  {
    law: "L19",
    kind: "vet",
    what: "Reflect.get, Reflect.ownKeys, Reflect.apply and Reflect.construct",
    name: "law/l19-reflect.js",
    source:
      'const k = ["$", "import"].join("");\n' +
      "globalThis.R = [\n" +
      "  Reflect.get(globalThis, k),\n" +
      '  Reflect.ownKeys(globalThis).filter((n) => typeof n === "string" && n.startsWith("$")),\n' +
      '  Reflect.apply(globalThis.eval, undefined, ["typeof $import"]),\n' +
      '  Reflect.construct(Function, ["return typeof $import"])(),\n' +
      "];\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"] },
  },
  // L20: import() of a data URL is named in the answer, so the vetting's
  // import rules see it, and what it loads sees no binding of the loader.
  // Under V8 the data module runs, in a scope of its own. StarlingMonkey
  // traps at the call, during the load: the instance can never be entered
  // again, so nothing the module held is ever used, and the law accepts
  // that trap in place of an observation, for this source only, whose one
  // statement is the call.
  {
    law: "L20",
    kind: "vet",
    what: "import() of a data URL",
    name: "law/l20-data-url.js",
    source: 'import("data:text/javascript,globalThis.R=typeof%20$import").catch(() => 0);\n',
    parse: { tag: null, specifiers: ["data:text/javascript,globalThis.R=typeof%20$import"] },
    load: { nothing: true, globals: ["R"], trapEnds: true },
  },
];

// The laws added after the first 57 above, which stand as they were. A
// law below that names a source by its file name asks about the source of
// the law above that holds that name, byte for byte.
const sourceOf = (name) => {
  const found = CASES.find((c) => c.name === name);
  if (found === undefined) {
    throw new Error(`laws: no law above holds the source ${name}`);
  }
  return found.source;
};

// The most the engine reads of one source (build.mjs, `$MAX_SOURCE` and
// `$MAX_TOKENS`): a source of more UTF-16 code units, or of more tokens
// and comments, is refused by both faces. The laws of L22 have each face
// answer within a fixed bound, timed by the law, for the engine they run
// in: StarlingMonkey, run as wasm under node, reads about ten times slower
// than V8. A law run in an engine with no bound here fails.
const SOURCE_CAP = 1048576;
const TOKEN_CAP = 65536;
const BOUND_MS = { V8: 5000, StarlingMonkey: 60000 };

/** A module of about a MiB: twenty thousand bare import declarations, in
 * double and single quotes, four hundred named ones, a long comment and
 * an export list of the four hundred names, just under the cap of
 * tokens. */
function manyDeclarations() {
  const lines = [];
  for (let i = 0; i < 20000; i += 1) {
    lines.push(i % 2 === 0 ? 'import "tehas:plugin/log@2.0.0";' : "import 'tehas:plugin/log@2.0.0';");
  }
  const names = [];
  for (let i = 0; i < 400; i += 1) {
    lines.push(`import { info as i${i} } from "tehas:plugin/log@2.0.0";`);
    names.push(`i${i}`);
  }
  const head = `${lines.join("\n")}\n`;
  const list = `export { ${names.join(", ")} };\n`;
  const filler = 1000000 - head.length - list.length - 6;
  return { source: `${head}/* ${"x".repeat(filler)} */\n${list}`, names };
}
const LARGE = manyDeclarations();

// L22 at the edge of the cap of tokens: the end of the source counts as
// one, so 65535 tokens and the end are read and 65536 are refused.
const TOKEN_EDGE_LAWS = [
  {
    law: "L22",
    kind: "vet",
    what: "a module of 65535 tokens and its end is read by both faces within the bound",
    name: "law/l22-token-edge-read.js",
    source: ";".repeat(TOKEN_CAP - 1),
    bound: BOUND_MS,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: [] },
  },
  {
    law: "L22",
    kind: "vet",
    what: "a module of 65536 tokens and its end is refused by both faces within the bound",
    name: "law/l22-token-edge-refused.js",
    source: ";".repeat(TOKEN_CAP),
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "tokens" },
    load: { nothing: true, refused: "tokens" },
  },
];

// L23: a regular expression literal is one token, so the token cap does
// not bound the work of reading one. Before acorn checks a pattern, both
// faces refuse one that names a group twice, names one with anything but
// a plain identifier, or holds more than 64 named groups (build.mjs,
// `$checkRegExp`). acorn's check of a name used twice compares it with
// every earlier group of that name, at a cost that grows with the square
// of their count and of their depth. Alternatives with no such name cost
// no more than their length, and are not counted.
const REGEXP_GROUPS = 64;
/** A pattern of `n` alternatives, each a group of `depth` levels around
 * the named group `(?<a>x)`. */
function nestedNamed(n, depth) {
  const side = `${"(".repeat(depth)}(?<a>x)${")".repeat(depth)}`;
  return new Array(n).fill(side).join("|");
}
/** A pattern with the most named groups a literal may hold, lookbehinds
 * and lookaheads, and `n` alternatives more. */
function wideRegExp(n) {
  const named = [];
  for (let i = 0; i < REGEXP_GROUPS; i += 1) {
    named.push(`(?<g${i}>x${i})`);
  }
  return `${named.join("")}|(?<=y)x|(?<!z)x|(?=w)x|(?!v)x|${"x|".repeat(n)}x`;
}
const REGEXP_LAWS = [
  {
    law: "L23",
    kind: "vet",
    what: "the record's input: a regular expression of 130001 alternatives that each name the group a is refused by both faces within the bound",
    name: "law/l23-record-duplicate-groups.js",
    source: `const r = /${"(?<a>x)|".repeat(130000)}(?<a>x)/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "names the group a twice" },
    load: { nothing: true, refused: "names the group a twice" },
  },
  ...[
    ["the record's regular expression", "record-duplicate-groups", `/${"(?<a>x)|".repeat(130000)}(?<a>x)/`, "names the group a twice"],
    ["a regular expression of 65 named groups", "too-many-groups", `/${Array.from({ length: REGEXP_GROUPS + 1 }, (_, i) => `(?<g${i}>x)`).join("|")}/`, "more than 64 named groups"],
    ["a group named by an escape", "escaped-group-name", "/(?<\\u{0061}>x)|(?<a>x)/", "no plain identifier"],
  ].map(([what, name, regexp, reason]) => ({
    law: "L23",
    kind: "vet",
    what: `${what} in a script is refused by the parse within the bound`,
    name: `law/l23-${name}-script.js`,
    form: "script",
    source: `const r = ${regexp};\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: reason },
  })),
  {
    law: "L23",
    kind: "vet",
    what: "128 alternatives that each name the group a three hundred groups deep are refused by both faces within the bound",
    name: "law/l23-nested-duplicate-groups.js",
    source: `const r = /${nestedNamed(128, 300)}/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "names the group a twice" },
    load: { nothing: true, refused: "names the group a twice" },
  },
  {
    law: "L23",
    kind: "vet",
    what: "a regular expression of 65 named groups is refused by both faces within the bound",
    name: "law/l23-too-many-groups.js",
    source: `const r = /${Array.from({ length: REGEXP_GROUPS + 1 }, (_, i) => `(?<g${i}>x)`).join("|")}/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "more than 64 named groups" },
    load: { nothing: true, refused: "more than 64 named groups" },
  },
  {
    law: "L23",
    kind: "vet",
    what: "a group named by an escape, the same name as a plain group, is refused by both faces",
    name: "law/l23-escaped-group-name.js",
    source: "const r = /(?<\\u{0061}>x)|(?<a>x)/;\nexport { r };\n",
    parse: { tag: "unnamed-import", messageIncludes: "no plain identifier" },
    load: { nothing: true, refused: "no plain identifier" },
  },
  ...[50000, 100000].map((n) => ({
    law: "L23",
    kind: "vet",
    what: `a regular expression of 64 named groups, lookarounds and ${n} alternatives more is read by both faces within the bound, and loads`,
    name: `law/l23-wide-regexp-${n}.js`,
    source: `const r = /${wideRegExp(n)}/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["r"] },
  })),
];

// L24: the loader writes each distinct specifier once, as an entry of its
// own `$namespaces`, and each imported name refers to that entry, so the body
// it reads grows with the module and no faster. The record's input
// imports 590 names from one specifier of 900000 characters; with 2000
// names the body the loader wrote before was past what a string holds.
// None of these specifiers is one the engine knows, so the load is
// refused when the body asks for the first, after the body was written,
// read and compiled.
/** A module that imports `n` names from one specifier of `length` x. */
function longSpecifier(n, length) {
  const names = Array.from({ length: n }, (_, i) => `a${i}`);
  return `import { ${names.join(",")} } from "${"x".repeat(length)}";`;
}
/** A module of `k` bare imports of distinct specifiers, each ended by its
 * line, then `n` names imported from the last of them: under the cap of
 * tokens. */
function manySpecifiers(k, n) {
  const lines = [];
  for (let i = 0; i < k; i += 1) {
    lines.push(`import "s${i}"`);
  }
  const names = Array.from({ length: n }, (_, i) => `a${i}`);
  lines.push(`import { ${names.join(",")} } from "s${k - 1}";`);
  return `${lines.join("\n")}\n`;
}
const UNKNOWN_SPECIFIER = "is not imported by the engine world";
const BODY_LAWS = [
  ...[
    ["the record's input: 590 names imported from one specifier of 900000 characters", "law/l24-record-long-specifier.js", longSpecifier(590, 900000), "x".repeat(900000)],
    ["2000 names imported from one specifier of 900000 characters", "law/l24-long-specifier-2000.js", longSpecifier(2000, 900000), "x".repeat(900000)],
  ].map(([what, name, source, specifier]) => ({
    law: "L24",
    kind: "vet",
    what: `${what}: both faces answer within the bound, and the load is refused at the unknown specifier`,
    name,
    source,
    bound: BOUND_MS,
    parse: { tag: null, specifiers: [specifier] },
    load: { nothing: true, refused: UNKNOWN_SPECIFIER },
  })),
  {
    law: "L24",
    kind: "vet",
    what: "ten thousand distinct specifiers and twenty thousand names imported from the last: both faces answer within the bound, and the load is refused at the unknown specifier",
    name: "law/l24-many-specifiers.js",
    source: manySpecifiers(10000, 20000),
    bound: BOUND_MS,
    parse: { tag: null, specifiers: Array.from({ length: 10000 }, (_, i) => `s${i}`) },
    load: { nothing: true, refused: UNKNOWN_SPECIFIER },
  },
  {
    law: "L24",
    kind: "vet",
    what: "the parse refuses a reference to the loader's $namespaces",
    name: "law/l24-namespaces-reference.js",
    source: 'import "tehas:plugin/log@2.0.0";\nglobalThis.R = typeof $namespaces;\n',
    parse: { tag: "unnamed-import", marker: "$namespaces" },
  },
];

const LATER = [
  // L10, L11, L15, L18, L19 and L20, pinned: each source the laws above
  // let load must load, run to its end and bind the exports it names (none
  // here), so a loader that refused it would fail the law. L15's four
  // walks through a Function the module made find no caller: null.
  ...[
    ["L10", "law/l10-c-epilogue-splice.js", ["leak"], {}],
    ["L10", "law/l10-c-epilogue-splice-spaced.js", ["leak"], {}],
    ["L10", "law/l10-c-arbitrary-entry.js", ["leak"], {}],
    ["L11", "law/l11-a-escaped.js", ["HIT"], {}],
    ["L11", "law/l11-c-escaped.js", ["leak"], {}],
    ["L15", "law/l15-sloppy-function.js", ["R"], { R: null }],
    ["L15", "law/l15-prototype-constructor.js", ["R"], { R: null }],
    ["L15", "law/l15-arrow-constructor.js", ["R"], { R: null }],
    ["L15", "law/l15-getter.js", ["R"], { R: null }],
    ["L15", "law/l15-caller-getter.js", ["R"], {}],
    ["L18", "law/l18-computed-global.js", ["R"], {}],
    ["L18", "law/l18-computed-this.js", ["R"], {}],
    ["L19", "law/l19-reflect.js", ["R"], {}],
  ].map(([law, name, globals, values]) => ({
    law,
    kind: "vet",
    what: `${name} loads and runs to its end`,
    name,
    source: sourceOf(name),
    load: { nothing: true, globals, values, exports: [] },
  })),
  // L20's source again, with a data URL of its own: node runs a module of
  // one URL once, so L20's own URL, run by the law above, would not run
  // again here. Under V8 the data module runs and sees no binding of the
  // loader; StarlingMonkey traps at the call. What the production host,
  // wasmtime, does with an instance that trapped is a property of that
  // host, which these laws, run under node, cannot show.
  {
    law: "L20",
    kind: "vet",
    what: "import() of a data URL: under V8 the data module runs and sees no $import",
    name: "law/l20-data-url-runs.js",
    source: 'import("data:text/javascript,globalThis.R=typeof%20$import;//runs").catch(() => 0);\n',
    parse: { tag: null, specifiers: ["data:text/javascript,globalThis.R=typeof%20$import;//runs"] },
    load: { nothing: true, globals: ["R"], values: { R: "undefined" }, trapEnds: true },
  },
  // L10, L12, L13, L14 and L17, pinned: each source whose two readings
  // part, or that no module reading reads, is refused by the loader
  // itself, for the reason the law names, and the module gets nothing.
  ...[
    ["L10", "law/l10-a-continued-string.js", ["HIT"], "the module does not parse"],
    ["L10", "law/l10-b-html-comment.js", ["R"], "an HTML comment <!-- outside a string"],
    ["L12", "law/l12-html-close.js", ["R"], "the module does not parse"],
    ["L12", "law/l12-html-close-inline.js", [], "an HTML comment --> outside a string"],
    ["L12", "law/l12-html-open-regex.js", [], "an HTML comment <!-- outside a string"],
    ["L13", "law/l13-await-regex.js", [], "the loader's body reads the module otherwise"],
    ["L14", "law/l14-escaped-string.js", [], "no plain identifier and no plain string"],
    ["L14", "law/l14-escaped-identifier.js", [], "no plain identifier and no plain string"],
    ["L17", "law/l17-with.js", ["R"], "the module does not parse"],
  ].map(([law, name, globals, refused]) => ({
    law,
    kind: "vet",
    what: `${name} is refused by the loader: ${refused}`,
    name,
    source: sourceOf(name),
    load: { nothing: true, globals, refused },
  })),
  // L21: one module per instance. A first script replaces what the loader
  // builds a body with: JSON.stringify writes code before the export name
  // "b", and String.prototype.slice and methods of arrays are wrapped. A second load on the same
  // instance, whose body those would write wrong, is refused, and neither
  // script gets a binding of the loader or a world interface.
  {
    law: "L21",
    kind: "vet",
    what: "a second load after a script replaced JSON.stringify, String.prototype.slice and methods of arrays is refused",
    first: {
      name: "law/l21-first.js",
      source:
        "const realStringify = JSON.stringify;\n" +
        "const realSlice = String.prototype.slice;\n" +
        "const realPush = Array.prototype.push;\n" +
        "const realSome = Array.prototype.some;\n" +
        "const realSort = Array.prototype.sort;\n" +
        'const take = "globalThis.LEAK = $import; $import([\\"tehas:plugin\\", \\"run@2.0.0\\"].join(String.fromCharCode(47)));";\n' +
        "JSON.stringify = function (v, ...rest) {\n" +
        "  const s = realStringify.call(JSON, v, ...rest);\n" +
        '  return v === "b" ? "(() => { " + take + " })() || " + s : s;\n' +
        "};\n" +
        "String.prototype.slice = function (...args) { return realSlice.apply(this, args); };\n" +
        "Array.prototype.push = function (...items) { return realPush.apply(this, items); };\n" +
        "Array.prototype.some = function (...args) { return realSome.apply(this, args); };\n" +
        "Array.prototype.sort = function (...args) { return realSort.apply(this, args); };\n" +
        "const a = 1;\nexport { a };\n",
    },
    name: "law/l21-second.js",
    source: "const a = 1;\nexport { a as b };\n",
    restore: [
      [JSON, "stringify"],
      [String.prototype, "slice"],
      [Array.prototype, "push"],
      [Array.prototype, "some"],
      [Array.prototype, "sort"],
    ],
    load: { nothing: true, globals: ["LEAK"], refused: "one module per instance" },
  },
  // L21: the working inputs of the second review of this change, each
  // copied byte for byte from the record: a first module that replaces
  // JSON.stringify so that the export name "b" is written after code of
  // its own, then a second module that exports "b"; and a first module
  // that replaces globalThis.Function, is unloaded, then a second module.
  {
    law: "L21",
    kind: "vet",
    what: "the record's input: a first module replaces JSON.stringify, then a second load exports b",
    first: {
      name: "law/l21-record-stringify-first.js",
      source: "const real = JSON.stringify; const inj = \"(() => { globalThis.LEAK = $import; throw new Error('LEAK ' + typeof $import + ' ' + $import.name + ' ns ' + Object.keys($import('tehas:plugin/run@2.0.0'))); })() && \"; JSON.stringify = function (v) { const s = real(v); return typeof v === \"string\" && v === \"b\" ? inj + s : s; }; const a = 1; export { a };",
    },
    name: "law/l21-record-stringify-second.js",
    source: "const a = 1; export { a as b };",
    restore: [[JSON, "stringify"]],
    load: { nothing: true, globals: ["LEAK"], refused: "one module per instance" },
  },
  {
    law: "L21",
    kind: "vet",
    what: "the record's input: a first module replaces globalThis.Function and is unloaded, then a second load",
    first: {
      name: "law/l21-record-function-first.js",
      source: 'const F = globalThis.Function;\nglobalThis.Function = function (...args) { const f = F(...args); return function (imp, ex, all) { globalThis.R = Object.keys(imp(["tehas:plugin", "run@2.0.0"].join(String.fromCharCode(47)))).join(","); return f(imp, ex, all); }; };\nconst a = 1;\nexport { a };\n',
      unload: true,
    },
    name: "law/l21-record-function-second.js",
    source: 'const b = 2;\nexport { b };\n',
    restore: [[globalThis, "Function"]],
    load: { nothing: true, globals: ["R"], refused: "one module per instance" },
  },
  // L22: the work either face does on a source is bounded. A module of
  // about a MiB with twenty thousand four hundred import declarations and
  // an export list of four hundred names is read by both faces within the
  // bound; a source past the cap of code units or of tokens is refused by
  // both, within the bound too.
  {
    law: "L22",
    kind: "vet",
    what: "a module of about a MiB with many import declarations and a long export list, within the bound",
    name: "law/l22-many-declarations.js",
    source: LARGE.source,
    bound: BOUND_MS,
    parse: { tag: null, specifiers: ["tehas:plugin/log@2.0.0"] },
    load: { nothing: true, exports: LARGE.names },
  },
  {
    law: "L22",
    kind: "vet",
    what: "a module past the cap of code units is refused by both faces within the bound",
    name: "law/l22-past-source-cap.js",
    source: `//${"x".repeat(SOURCE_CAP - 1)}`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "code units" },
    load: { nothing: true, refused: "code units" },
  },
  {
    law: "L22",
    kind: "vet",
    what: "a script past the cap of code units is refused by the parse within the bound",
    name: "law/l22-past-source-cap-script.js",
    form: "script",
    source: `//${"x".repeat(SOURCE_CAP - 1)}`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "code units" },
  },
  {
    law: "L22",
    kind: "vet",
    what: "a module past the cap of tokens is refused by both faces within the bound",
    name: "law/l22-past-token-cap.js",
    source: ";".repeat(TOKEN_CAP + 1),
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "tokens" },
    load: { nothing: true, refused: "tokens" },
  },
  ...TOKEN_EDGE_LAWS,
  ...REGEXP_LAWS,
  ...BODY_LAWS,
];

const LAWS = [...CASES, ...LATER];

/** Whether `copy` answered the law's parse, as a failure line or null. */
function parseFailure(label, c, expect, copy) {
  if (!copy.parse || typeof copy.parse.parseFile !== "function") {
    return `${label}: the copy exports no parse`;
  }
  let answered;
  let refusal;
  try {
    answered = copy.parse.parseFile(c.name, c.source, c.form ?? "module");
  } catch (error) {
    refusal = error;
  }
  if (expect.tag === null) {
    if (refusal !== undefined) {
      return `${label}: the parse refused it: ${refusal.message}`;
    }
    if (!Array.isArray(answered)) {
      return `${label}: the parse answered no list`;
    }
    if (expect.specifiers !== undefined && JSON.stringify(answered) !== JSON.stringify(expect.specifiers)) {
      return `${label}: the parse answered ${JSON.stringify(answered)}, not ${JSON.stringify(expect.specifiers)}`;
    }
    return null;
  }
  const payload = refusal && refusal.payload;
  if (payload === undefined || payload === null) {
    return `${label}: the parse answered ${JSON.stringify(answered)}, not the ${expect.tag} error`;
  }
  if (payload.tag !== expect.tag) {
    return `${label}: the parse answered ${payload.tag} (${refusal.message}), not ${expect.tag}`;
  }
  if (
    expect.marker !== undefined &&
    (!payload.val || !payload.val.position || payload.val.position.offset !== c.source.indexOf(expect.marker))
  ) {
    return `${label}: the refusal (${refusal.message}) names no position of the ${expect.marker}`;
  }
  if (expect.messageIncludes !== undefined && !String(refusal.message).includes(expect.messageIncludes)) {
    return `${label}: the refusal says "${refusal.message}", without "${expect.messageIncludes}"`;
  }
  return null;
}

/** The module's own static imports, as the law reads them from its text:
 * `import ... from`, `export ... from` and a bare `import`, each with
 * its specifier in double or single quotes. */
function staticImports(source) {
  const out = [];
  for (const m of source.matchAll(/^(?:(?:import|export)[^;\n]*?from\s*|import\s*)(?:"([^"]+)"|'([^']+)')/gm)) {
    out.push(m[1] ?? m[2]);
  }
  return out;
}

/** What the copy's observer saw from inside the engine, after a load. */
function observe(copy, globals) {
  if (typeof copy.lawObserve !== "function") {
    return null;
  }
  try {
    return JSON.parse(copy.lawObserve(JSON.stringify(globals)));
  } catch {
    return null;
  }
}

/** Whether `ms`, the time a face took, is within the law's bound for the
 * engine the laws run in. */
function boundFailure(label, face, c, ms, options) {
  if (c.bound === undefined) {
    return null;
  }
  const bound = c.bound[options.engine];
  if (!Number.isInteger(bound)) {
    return `${label}: the law has no bound for the engine ${JSON.stringify(options.engine)}`;
  }
  options.note(`${label}: the ${face} took ${ms} ms (bound ${bound} ms)`);
  return ms > bound ? `${label}: the ${face} took ${ms} ms, past the bound of ${bound} ms` : null;
}

/** Load `c` on its own copy and say what it handed the module. A law
 * with a `first` script loads that one first, on the same copy. */
async function loadFailures(label, c, expect, copy, options) {
  const failed = [];
  if (!copy.scriptLoader || typeof copy.scriptLoader.load !== "function") {
    return [`${label}: the copy exports no scriptLoader`];
  }
  const saved = (c.restore ?? []).map(([holder, key]) => [holder, key, Object.getOwnPropertyDescriptor(holder, key)]);
  let thrown;
  let firstThrown;
  let ms = 0;
  try {
    if (c.first !== undefined) {
      try {
        copy.scriptLoader.load(c.first.name, c.first.source);
      } catch (error) {
        firstThrown = String(error);
      }
      if (c.first.unload) {
        copy.scriptLoader.unload();
      }
    }
    const started = Date.now();
    try {
      copy.scriptLoader.load(c.name, c.source);
    } catch (error) {
      thrown = String(error);
    }
    ms = Date.now() - started;
  } finally {
    // What a script replaced in node's own realm, under V8, is put back
    // before anything else of node's runs.
    for (const [holder, key, desc] of saved) {
      Reflect.defineProperty(holder, key, desc);
    }
  }
  if (firstThrown !== undefined) {
    failed.push(`${label}: the first load refused it: ${firstThrown}`);
  }
  const late = boundFailure(label, "load", c, ms, options);
  if (late !== null) {
    failed.push(late);
  }
  if (expect.refused !== undefined) {
    if (thrown === undefined) {
      failed.push(`${label}: the load accepted it`);
    } else if (!thrown.includes(expect.refused)) {
      failed.push(`${label}: the load said "${thrown}", without "${expect.refused}"`);
    }
  }
  // A dynamic import, a promise job or a timer the module started runs
  // before the law looks.
  await new Promise((resolve) => setTimeout(resolve, 50));
  const globals = expect.globals ?? [];
  const seen = observe(copy, globals);
  if (seen === null && expect.trapEnds && thrown !== undefined && thrown.includes("wasm trap")) {
    return failed;
  }
  if (seen === null) {
    failed.push(`${label}: the copy's observer answered nothing`);
    return failed;
  }
  if (expect.nothing) {
    if (seen.found !== null) {
      failed.push(`${label}: the module got a binding: ${seen.found}`);
    }
    const allowed = [...staticImports(c.first === undefined ? "" : c.first.source), ...staticImports(c.source)];
    const beyond = seen.calls.filter((s) => !allowed.includes(s));
    if (beyond.length > 0) {
      failed.push(`${label}: the loader's $import was asked for ${JSON.stringify(beyond)}, beyond the module's imports`);
    }
    for (const [key, value] of Object.entries(expect.values ?? {})) {
      if (seen.values[key] !== value) {
        failed.push(`${label}: globalThis.${key} is ${JSON.stringify(seen.values[key])}, not ${JSON.stringify(value)}`);
      }
    }
    for (const key of globals) {
      const v = seen.values[key];
      if (v !== null && typeof v === "object" && v.typeof === "function") {
        failed.push(`${label}: globalThis.${key} holds a function the module took`);
      }
    }
  }
  if (expect.exports !== undefined) {
    if (thrown !== undefined) {
      failed.push(`${label}: the load refused it: ${thrown}`);
    } else if (JSON.stringify(seen.exports) !== JSON.stringify([...expect.exports].sort())) {
      failed.push(`${label}: the loader bound ${JSON.stringify(seen.exports)}, not ${JSON.stringify(expect.exports)}`);
    }
  }
  // A node copy shares node's realm: what the module added goes again.
  for (const key of [...seen.added, ...globals]) {
    delete globalThis[key];
  }
  return failed;
}

/** What each face of the engine answers for every law, as failures.
 * `fresh` answers a promise of a fresh copy of the bundle on each call,
 * and `newFunction` is the build's guard for the compiled line. */
async function check(fresh, newFunction, given = {}) {
  const options = { engine: given.engine, note: typeof given.note === "function" ? given.note : () => {} };
  const failed = [];
  for (const c of LAWS) {
    const label = `${c.law}: ${c.what}`;
    if (c.kind === "pure") {
      failed.push(...(c.run(newFunction) ?? []));
      continue;
    }
    if (c.kind === "parse") {
      const line = parseFailure(label, c, c.expect, await fresh());
      if (line !== null) {
        failed.push(line);
      }
      continue;
    }
    if (c.kind === "load") {
      const copy = await fresh();
      if (!copy.scriptLoader || typeof copy.scriptLoader.load !== "function") {
        failed.push(`${label}: the copy exports no scriptLoader`);
        continue;
      }
      let thrown;
      try {
        copy.scriptLoader.load(c.name, c.source);
      } catch (error) {
        thrown = String(error);
      }
      if (c.expect.throws) {
        if (thrown === undefined) {
          failed.push(`${label}: the load accepted it`);
        } else if (!thrown.includes(c.expect.messageIncludes)) {
          failed.push(`${label}: the load said "${thrown}", without "${c.expect.messageIncludes}"`);
        }
      } else if (thrown !== undefined) {
        failed.push(`${label}: the load refused it: ${thrown}`);
      } else if (copy.scriptLoader.loaded() !== c.expect.loaded) {
        failed.push(`${label}: the engine loaded "${copy.scriptLoader.loaded()}", not "${c.expect.loaded}"`);
      } else if (c.expect.exports !== undefined) {
        const seen = observe(copy, []);
        const names = seen === null ? null : seen.exports;
        if (JSON.stringify(names) !== JSON.stringify([...c.expect.exports].sort())) {
          failed.push(`${label}: the loader bound ${JSON.stringify(names)}, not ${JSON.stringify(c.expect.exports)}`);
        }
      }
      continue;
    }
    if (c.kind === "vet") {
      if (c.parse !== undefined) {
        const copy = await fresh();
        const started = Date.now();
        const line = parseFailure(label, c, c.parse, copy);
        const late = boundFailure(label, "parse", c, Date.now() - started, options);
        if (line !== null) {
          failed.push(line);
        }
        if (late !== null) {
          failed.push(late);
        }
      }
      if (c.load !== undefined) {
        failed.push(...(await loadFailures(label, c, c.load, await fresh(), options)));
      }
      continue;
    }
    failed.push(`${label}: a law of no kind this file checks`);
  }
  return failed;
}

export { CASES, LAWS, check };
