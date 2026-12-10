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
// `check(fresh, newFunction, { engine, note, memory })` takes a function
// that answers a promise of a fresh instance of the law bundle on every
// call, the build's guard for the line the loader compiles scripts with,
// the name of the engine the laws run in ("V8" or "StarlingMonkey"), a
// function that is handed a line for each time a bounded face took, and
// whether an instance answers `lawMemory`, the bytes of its linear
// memories and tables. An instance answers the engine's own `parse` and
// `scriptLoader`, and `lawObserve`, which only the law bundle holds:
// given the JSON list of the globals a law names, it answers, in JSON,
// from inside the engine's realm, every specifier the loader's `$import`
// was asked for, the first place reachable from `globalThis` that holds
// a binding of the loader or a namespace of the world, the named
// globals' values, the names the loader bound as the script's exports,
// and the globals the module added. Every parse is
// asked on an instance that never loaded, and every load is made on an
// instance of its own. It answers a promise of a list with one line per
// failed law. The build asks it twice: of a node copy of the bundle
// (V8), each instance a realm of its own, and of the law bundle
// componentized and run in StarlingMonkey, the engine that ships. An
// instance may answer `lawHostCalls`, the calls of the world's functions
// made on it, by whatever route: the StarlingMonkey copy logs them, and
// the V8 copy's world holds no function.
//
// A vet law asks both faces about one source, each on a fresh instance.
// The parse must answer what the law says. The load, when the law asks
// for it, must hand the module no loader binding and no world interface
// beyond its own imports: after the load (refused or not), and after the
// module's pending jobs ran, the loader's `$import` was asked for no
// specifier the module does not import, no function of the world was
// called, and nothing reachable from `globalThis` through own data
// properties, nor any global the module added, is the loader's
// `$import`, `$exportAll` or `$exports`, the exports object the loader
// handed the module, or a namespace of the world, jco's or the engine's
// own.
//
// A load can be pinned further: `exports` says the load was not refused
// and bound those names, `values` what named globals hold after it, and
// `refused` that the loader refused it with a message holding that text;
// a load pinned under `engines` is pinned for each engine apart. A
// refusal of the parse can be pinned to its `offset`. A law with a
// `first` script loads that one first on the same instance, and unloads
// it when it says so, before the load it asks about; the first load must
// load, or be refused with every text its `refused` lists. A law with a
// `bound` times each face and fails past the bound of the engine it runs
// in, which the build names. A law with a `memory` reads, where the
// instance answers it, the engine's memory after each face and fails
// past it. A law with `runs` loads its source that many times, each on
// an instance of its own, and each load must hold.
//
// Usage: imported by build.mjs only.
// Exit: none, this file holds no entry point.
import { readFileSync } from "node:fs";

// The globals of node's own realm when this file loaded.
const HOST_GLOBALS = new Set(Reflect.ownKeys(globalThis));

// What the loader throws where a module compiles a string at run time
// (build.mjs, `$sealCodeFromStrings`).
const CODE_REFUSED = "code compiled from a string at run time, which the engine refuses";

// Code that compiles no string, for L36: what it leaves in R and P after
// its jobs ran is taken here, in the realm this file runs in, where
// nothing was sealed.
const ORDINARY =
  "class Point { constructor(x, y) { this.x = x; this.y = y; } sum() { return this.x + this.y; } static of(a) { return new Point(a[0], a[1]); } }\n" +
  "class Point3 extends Point { constructor(x, y, z) { super(x, y); this.z = z; } sum() { return super.sum() + this.z; } }\n" +
  "const counter = () => { let n = 0; return () => (n += 1); };\n" +
  "const next = counter(); next(); next();\n" +
  "const bound = Point.prototype.sum.bind(new Point(2, 3));\n" +
  "const most = Math.max.apply(null, [4, 9, 1]);\n" +
  "const tag = Object.prototype.toString.call([]);\n" +
  "const total = [5, 1, 4].map((v) => v * 2).filter((v) => v > 2).sort((a, b) => a - b).reduce((a, v) => a + v, 0);\n" +
  'const json = JSON.parse(JSON.stringify({ a: [1, { b: "c" }] }));\n' +
  'const keys = Reflect.ownKeys({ q: 1, r: 2 }).join("") + Reflect.apply(Math.min, null, [3, 2]);\n' +
  'const proxied = new Proxy({}, { get: (t, k) => "got " + String(k) }).hello;\n' +
  'const kinds = [function () {}, () => 0, async () => 0, function* () {}, Point].map((f) => f instanceof Function && typeof f.call === "function").join("");\n' +
  "const text = Function.prototype.toString.call(counter);\n" +
  "globalThis.R = JSON.stringify([Point3.prototype instanceof Point, new Point3(1, 2, 3).sum(), Point.of([1, 1]).sum(), next(), bound(), most, tag, total, json, keys, proxied, kinds, text]);\n" +
  'Promise.resolve(1).then((v) => v + 1).then((v) => Promise.all([v, Promise.resolve(3)])).then((vs) => { globalThis.P = vs.join(","); });\n';
const ORDINARY_UNSEALED = await (async () => {
  const realm = {};
  new Function("globalThis", `"use strict";\n${ORDINARY}`)(realm);
  await new Promise((resolve) => setTimeout(resolve, 0));
  return { R: realm.R, P: realm.P };
})();
// Code that tells kinds of function apart and compiles no string, for
// L36: instanceof each constructor, the constructor's name, co's
// isGeneratorFunction verbatim in shape, and the constructors' names,
// lengths and prototypes.
const KINDS =
  "const fns = [function () {}, () => 0, async function () {}, function* () {}, async function* () {}];\n" +
  "const AsyncFunction = (async function () {}).constructor;\n" +
  "const GeneratorFunction = (function* () {}).constructor;\n" +
  "const AsyncGeneratorFunction = (async function* () {}).constructor;\n" +
  "const kinds = [Function, AsyncFunction, GeneratorFunction, AsyncGeneratorFunction];\n" +
  "function isGenerator(obj) { return 'function' == typeof obj.next && 'function' == typeof obj.throw; }\n" +
  "function isGeneratorFunction(obj) { var constructor = obj.constructor; if (!constructor) return false; if ('GeneratorFunction' === constructor.name || 'GeneratorFunction' === constructor.displayName) return true; return isGenerator(constructor.prototype); }\n" +
  "globalThis.R = JSON.stringify({\n" +
  "  instances: fns.map((f) => kinds.map((k) => f instanceof k)),\n" +
  "  names: fns.map((f) => f.constructor.name),\n" +
  "  isFunction: fns.map((f) => f.constructor === Function),\n" +
  "  co: [isGeneratorFunction(function* () {}), isGeneratorFunction(function () {}), isGeneratorFunction(async function* () {})],\n" +
  "  constructors: kinds.map((k, i) => [k.name, k.length, k.prototype === Object.getPrototypeOf(fns[[0, 2, 3, 4][i]]), Object.getPrototypeOf(k) === (i === 0 ? Function.prototype : Function)]),\n" +
  "  eval: [eval.name, eval.length, Object.hasOwn(eval, 'prototype')],\n" +
  "});\n";
const KINDS_UNSEALED = (() => {
  const realm = {};
  new Function("globalThis", `"use strict";\n${KINDS}`)(realm);
  return realm.R;
})();

const CASES = [
  // L1: the hole, as evidence. A free `$import` call once reached the
  // loader's own import. The parse refuses it (L2), and the loader runs
  // the same check on the module it compiles, so it never runs.
  {
    law: "L1",
    kind: "load",
    what: "a free $import call with a computed name is refused by the loader",
    name: "law/l1-free-import.js",
    source: 'const parts = ["no", "pe"];\n$import(parts.join("-"));\n',
    expect: { throws: true, messageIncludes: "a reference to the loader's binding $import" },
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
  // under the language, which sees no parameter of the loader; the parse
  // refuses it all the same, for caution, and its answer says so. The
  // loader refuses both (L10, L37).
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
  // L10: sources that once reached past the parse, each kept byte for
  // byte as it first worked. Both faces are asked: the parse
  // answers as the law says, and the load hands the module nothing of
  // the loader's and no world interface.
  {
    law: "L10",
    kind: "vet",
    what: "a fake export list in a string continued across a line",
    name: "law/l10-a-continued-string.js",
    source: "const x = {a: 'abc\\\nexport { \"'};$import(\\\"tehas:plugin/fs@2.0.0\\\");globalThis.HIT=$import(\\\"tehas:plugin/fs@2.0.0\\\");//\" as '//'\n}",
    parse: { tag: "syntax" },
    load: { nothing: true, globals: ["HIT"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "an HTML open comment hides the next lines from the module reading",
    name: "law/l10-b-html-comment.js",
    source: 'let a = 1, b = 2;\na <!-- b /*\nglobalThis.R = $import(["tehas:plugin/run","@2.0.0"].join(""));\n/* */\nexport { a };\n',
    parse: { tag: "unnamed-import", marker: "<!--" },
    load: { nothing: true, globals: ["R"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "an epilogue splice through a trailing o. and a quoted export entry",
    name: "law/l10-c-epilogue-splice.js",
    source: "const o = { Object: { defineProperty(t,k,d){ const imp = d.get(); globalThis.leak = imp(\"tehas:plugin/run@2.0.0\") ? \"GOT run namespace via \" + imp.name : \"x\"; } } };\nconst x = o.\nexport\n{ \"$import\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "the same epilogue splice, spaced",
    name: "law/l10-c-epilogue-splice-spaced.js",
    source: "const o = { Object: { defineProperty(t, k, d) { const imp = d.get(); globalThis.leak = imp(\"tehas:plugin/run@2.0.0\") ? \"GOT run namespace via \" + imp.name : \"x\"; } } };\nconst x = o.\nexport\n{ \"$import\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "arbitrary code as a quoted export entry, its JSON escapes decoded",
    name: "law/l10-c-arbitrary-entry.js",
    source: "{ \"(globalThis.leak = [Object.keys($import(\\\"tehas:plugin/fs@2.0.0\\\")), typeof $exportAll])\" }",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  {
    law: "L10",
    kind: "vet",
    what: "the optional call eval?.(): refused by the parse and by the loader",
    name: "law/l10-eval-optional.js",
    source: "globalThis.R = eval?.(\"typeof $import\");",
    parse: { tag: "unnamed-import", marker: "eval" },
    load: { nothing: true, globals: ["R"], refused: "an optional call eval?.()" },
  },
  // L11: two sources of L10 as they worked. L10 holds the continued
  // string and the arbitrary code entry with their JSON escapes decoded,
  // so there they no longer reach the loader at all; here the
  // escapes ', } and , are put back, and both reached the
  // loader's $import before this change.
  {
    law: "L11",
    kind: "vet",
    what: "the string continued across the line, with its escapes",
    name: "law/l11-a-escaped.js",
    source: "const x = {a: 'abc\\\nexport { \"\\u0027\\u007d;$import(\\\"tehas:plugin/fs@2.0.0\\\");globalThis.HIT=$import(\\\"tehas:plugin/fs@2.0.0\\\");//\" as '//'\n}",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["HIT"] },
  },
  {
    law: "L11",
    kind: "vet",
    what: "arbitrary code in a quoted export entry, with its escapes",
    name: "law/l11-c-escaped.js",
    source: "const o = { Object: { defineProperty(t, k, d) { d.get(); } } };\nconst x = o.\nexport\n{ \"(globalThis.leak = [Object.keys($import(\\\"tehas:plugin/fs@2.0.0\\\"))\\u002c typeof $exportAll])\" }\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["leak"] },
  },
  // L12: the HTML comments of the script goal, `<!--` anywhere and `-->`
  // at the start of a line, are refused in module form between tokens,
  // where the two goals read them differently. Inside a string, a
  // template, a regular expression literal or a comment they are text,
  // and `-->` after a token on its line is the operators `--` and `>`.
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
    what: "x-->y after a token on its line is x-- > y, and is read",
    name: "law/l12-html-close-inline.js",
    source: "let x = 2, y = 1;\nconst z = x-->y;\nexport { z };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["z"] },
  },
  {
    law: "L12",
    kind: "vet",
    what: "<!-- inside a regular expression literal is text, and is read",
    name: "law/l12-html-open-regex.js",
    source: "const r = /<!--/;\nexport { r };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["r"] },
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
  // binding of the loader stands, and the parse reads them. The load takes
  // code from strings away before the module runs, so each throws there.
  {
    law: "L16",
    kind: "vet",
    what: "the comma form (0, eval)",
    name: "law/l16-comma-eval.js",
    source: 'globalThis.R = (0, eval)("typeof $import + typeof $exports + typeof $exportAll");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  },
  {
    law: "L16",
    kind: "vet",
    what: "globalThis.eval",
    name: "law/l16-global-eval.js",
    source: 'globalThis.R = globalThis.eval("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  },
  {
    law: "L16",
    kind: "vet",
    what: "an alias of eval",
    name: "law/l16-alias-eval.js",
    source: 'const e = globalThis.eval;\nglobalThis.R = e("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  },
  {
    law: "L16",
    kind: "vet",
    what: "eval taken from an array",
    name: "law/l16-array-eval.js",
    source: 'globalThis.R = [globalThis.eval][0]("typeof $import");\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  },
  {
    law: "L16",
    kind: "vet",
    what: "a new Function body",
    name: "law/l16-new-function.js",
    source: 'globalThis.R = new Function("return typeof $import")();\n',
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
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
  // Under V8 the copy's realm has no module loader, so the import is
  // refused and the data module never runs. StarlingMonkey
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

// The clock step (nanoseconds per call) the StarlingMonkey law face
// answers `wasi:clocks/monotonic-clock` `now` with: a counter that starts
// at 0 on each fresh instance and advances by this on every call, with
// `resolution` the same (build.mjs answers it in place of jco's shim).
// With a real clock a load's peak depends on how fast the host runs:
// collections closer than about a second of engine time grow the heap
// faster. At 10 ms per call, 140 times above the measured knee near 70 us
// and 10 times below the highest step measured (100 ms), every load of a
// source gave the same peak (the L34 and L25 sweeps: 93.1, 55.1, 95.1,
// 59.1, 15.1, 55.1 and 17.1 MiB); at 50 us or less they rise to 187.1.
// The operator answers the same clock with the same step. L43 and L44
// hold the face to it.
const CLOCK_STEP_NS = 10_000_000;

/** A module of about a MiB: 7791 bare import declarations, in double and
 * single quotes, four hundred named ones, a long comment and an export
 * list of the four hundred names, 8192 statements in all, the cap of
 * statements. */
function manyDeclarations() {
  const lines = [];
  for (let i = 0; i < 7791; i += 1) {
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

/** One expression statement of `n` tokens: zeros and the commas between
 * them, and a semicolon when `n` is even. */
function manyTokens(n) {
  return `${"0,".repeat((n - 1) >> 1)}0${n % 2 === 0 ? ";" : ""}`;
}

// L22 at the edge of the cap of tokens: the end of the source counts as
// one, so 65535 tokens and the end are read and 65536 are refused. The
// tokens stand in one statement, under the cap of statements.
const TOKEN_EDGE_LAWS = [
  {
    law: "L22",
    kind: "vet",
    what: "a module of 65535 tokens and its end is read by both faces within the bound",
    name: "law/l22-token-edge-read.js",
    source: manyTokens(TOKEN_CAP - 1),
    bound: BOUND_MS,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: [] },
  },
  {
    law: "L22",
    kind: "vet",
    what: "a module of 65536 tokens and its end is refused by both faces within the bound",
    name: "law/l22-token-edge-refused.js",
    source: manyTokens(TOKEN_CAP),
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "tokens" },
    load: { nothing: true, refused: "tokens" },
  },
];

// L23: a regular expression literal is one token, so the token cap does
// not bound the work of reading one. Before acorn checks a pattern, both
// faces refuse one that names a group twice, names one with anything but
// a plain identifier, or holds more than 64 named groups (build.mjs,
// `$checkRegExp`), counting every `(?<` that no `=` or `!` follows, inside
// a class or after an escape too. acorn's check of a name used twice
// compares it with every earlier group of that name, at a cost that grows
// with the square of their count and of their depth. Alternatives with no
// such name cost no more than their length, and are not counted; the cap
// on the text of all regular expression literals of a source (L25) bounds
// them. With 50000 alternatives the pattern is about 100700 code units
// and is read; with 100000 it is about 200700, past that cap, and is
// refused at the literal.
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
    what: "a regular expression of 130001 alternatives that each name the group a is refused by both faces within the bound",
    name: "law/l23-duplicate-groups.js",
    source: `const r = /${"(?<a>x)|".repeat(130000)}(?<a>x)/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "names the group a twice" },
    load: { nothing: true, refused: "names the group a twice" },
  },
  ...[
    ["a regular expression of 130001 alternatives that each name the group a", "duplicate-groups", `/${"(?<a>x)|".repeat(130000)}(?<a>x)/`, "names the group a twice"],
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
  {
    law: "L23",
    kind: "vet",
    what: "a regular expression of 64 named groups, lookarounds and 50000 alternatives more is read by both faces within the bound, and loads",
    name: "law/l23-wide-regexp-50000.js",
    source: `const r = /${wideRegExp(50000)}/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, exports: ["r"] },
  },
  {
    law: "L23",
    kind: "vet",
    what: "a regular expression of 64 named groups, lookarounds and 100000 alternatives more, past the cap on regular expression text, is refused by both faces at the literal within the bound",
    name: "law/l23-wide-regexp-100000.js",
    source: `const r = /${wideRegExp(100000)}/;\nexport { r };\n`,
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "regular expression text", offset: "const r = ".length },
    load: { nothing: true, refused: "regular expression text" },
  },
];

// L24: the loader writes each distinct specifier once, as an entry of its
// own `$namespaces`, and each imported name refers to that entry, so the
// body it reads grows with the module and no faster. One law imports 590
// names from one specifier of 900000 characters; with 2000 names the body
// the loader wrote before was past what a string holds. None of these
// specifiers is one the engine knows, so the load is refused when the
// body asks for the first, after the body was written, read and compiled.
// No source within the caps reaches the loader's own cap on its body, 32
// times the module (build.mjs, `$BODY_FACTOR`): the widest a module
// widens is an imported name of one character and its comma, written as
// a line of 31 characters, about 15.5 times (an import of the 54 such
// names measured 14.5), so no law shows that refusal.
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
    ["590 names imported from one specifier of 900000 characters", "law/l24-long-specifier-590.js", longSpecifier(590, 900000), "x".repeat(900000)],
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
    what: "8191 distinct specifiers and 8192 names imported from the last: both faces answer within the bound, and the load is refused at the unknown specifier",
    name: "law/l24-many-specifiers.js",
    source: manySpecifiers(8191, 8192),
    bound: BOUND_MS,
    parse: { tag: null, specifiers: Array.from({ length: 8191 }, (_, i) => `s${i}`) },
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

// L25 to L35: the caps on what acorn reads past the count of tokens, each
// at the full size it admits, and one past it (build.mjs, `$Reader`).
// Every law here is timed against the bound in both engines, and in
// StarlingMonkey the engine's linear memory after each face, which never
// shrinks and so is the face's peak, is held under the memory cap the
// operator gives a run (`MEMORY_CAP`).
const MEMORY_CAP = 128 * 1024 * 1024;
const REGEXP_TEXT = 131072;
const PROPERTY_ESCAPES = 64;
const STATEMENT_DEPTH = 64;
const NUMBER_UNITS = 1024;
const CLASS_DEPTH = 32;
const NAMES = 8192;
const IDENTIFIERS = 18432;
const STATEMENTS = 8192;
// The uses of a private name in the innermost class of L29: each `#x in o`
// is two identifier tokens, under the cap of them.
const CLASS_USES = 9000;

/** A module that binds `r` to an array of the literals `lits`, with the
 * offset of each literal in it. */
function literalArray(lits) {
  const head = "const r = [";
  const offsets = [];
  let at = head.length;
  for (const lit of lits) {
    offsets.push(at);
    at += lit.length + 1;
  }
  return { source: `${head}${lits.join(",")}];\nexport { r };\n`, offsets };
}
/** One literal of exactly `units` code units, no flags: a named group,
 * then Annex B's `\c` atoms, the costliest to read that was measured. */
function controlLiteral(units) {
  const fixed = "/(?<a>x)/".length;
  const pad = (units - fixed) % 2 === 1 ? "x" : "";
  return `/(?<a>x)${pad}${"\\c".repeat((units - fixed - pad.length) / 2)}/`;
}
/** A literal of exactly `units` code units: x and no flags. */
function plainLiteral(units) {
  return `/${"x".repeat(units - 2)}/`;
}
/** Plain literals of at most 16384 code units each, `units` in all. */
function plainFill(units) {
  const out = [];
  for (let left = units; left > 0; ) {
    const n = left - 16384 > 0 && left - 16384 < 3 ? 16380 : Math.min(left, 16384);
    out.push(plainLiteral(n));
    left -= n;
  }
  return out;
}
const units = (lits) => lits.reduce((n, l) => n + l.length, 0);
/** The literals `count` of them, each holding one \p{RGI_Emoji} under the
 * flag v, distinct by a tail when `distinct`. */
function emojiLiterals(count, distinct) {
  return Array.from({ length: count }, (_, i) => `/\\p{RGI_Emoji}${distinct ? `a${i}` : ""}/v`);
}
/** A name of 31 characters for `i`: a shared prefix and a base 36 tail,
 * so that two names agree on all but their last few characters. */
function longName(i) {
  const tail = i.toString(36);
  return `${"a".repeat(30 - tail.length)}_${tail}`;
}
const longNames = (n, from = 0) => Array.from({ length: n }, (_, i) => longName(from + i));
/** `depth` blocks nested, the innermost holding `var a;`: its statement
 * is `depth + 1` deep. */
function nestedBlocks(depth) {
  return `${"{".repeat(depth)}var a;${"}".repeat(depth)}\n`;
}
/** `n` labels, each on the next, on one empty statement: the empty
 * statement is `n + 1` deep. */
function nestedLabels(n) {
  return `${Array.from({ length: n }, (_, i) => `q${i.toString(36)}:`).join("")};\n`;
}
/** A class with the private name #x, then `depth` classes nested in it
 * through computed keys, the innermost reading #x `uses` times: classes
 * `depth + 1` deep. */
function nestedClasses(depth, uses) {
  const inner = `(o=>[${new Array(uses).fill("#x in o").join(",")}])`;
  return `class C{#x;${"[class{".repeat(depth)}[${inner}]${"}]".repeat(depth)}}\n`;
}
/** A class with the private name #x in a statement 64 deep, then `depth`
 * classes nested in it through computed keys, the innermost reading #x. */
function classesInStatements(depth) {
  return `${"{".repeat(STATEMENT_DEPTH - 1)}let C = class{#x;${"[class{".repeat(depth)}[(o=>[#x in o])]${"}]".repeat(depth)}};${"}".repeat(STATEMENT_DEPTH - 1)}\n`;
}
/** Number literals of exactly `NUMBER_UNITS` code units, in every base,
 * BigInt or not, with a fraction, an exponent, separators. */
const NUMBER_KINDS = [
  "7".repeat(NUMBER_UNITS),
  `${"7".repeat(NUMBER_UNITS - 1)}n`,
  `0x${"f".repeat(NUMBER_UNITS - 2)}`,
  `0x${"f".repeat(NUMBER_UNITS - 3)}n`,
  `0o${"7".repeat(NUMBER_UNITS - 2)}`,
  `0o${"7".repeat(NUMBER_UNITS - 3)}n`,
  `0b${"1".repeat(NUMBER_UNITS - 2)}`,
  `0b${"1".repeat(NUMBER_UNITS - 3)}n`,
  `1.${"5".repeat(NUMBER_UNITS - 7)}e+123`,
  `.${"5".repeat(NUMBER_UNITS - 1)}`,
  `${"1_".repeat(NUMBER_UNITS / 2 - 1)}11`,
];
/** As many number literals of `NUMBER_UNITS` as a source holds, the kinds
 * in turn. */
function manyNumbers() {
  const n = Math.floor((SOURCE_CAP - 64) / (NUMBER_UNITS + 1));
  const lits = Array.from({ length: n }, (_, i) => NUMBER_KINDS[i % NUMBER_KINDS.length]);
  return `const x = [${lits.join(",")}];\nexport { x };\n`;
}

const SPLIT = Array.from({ length: REGEXP_TEXT / 128 }, () => plainLiteral(128));
const SPLIT_PAST = literalArray([...SPLIT.slice(1), plainLiteral(129)]);
const EMOJI_DISTINCT = emojiLiterals(PROPERTY_ESCAPES, true);
const EMOJI_FILLED = [...EMOJI_DISTINCT, ...plainFill(REGEXP_TEXT - units(EMOJI_DISTINCT))];
const EMOJI_PAST = literalArray(emojiLiterals(PROPERTY_ESCAPES + 1, true));
const LET_HALF = longNames(NAMES / 2);
// `r` is declared and exported: two names of the cap.
const COMBINED_NAMES = NAMES - 2;
// StarlingMonkey here has no property escapes: its own compile of a
// literal refuses every \p (a follow up), where acorn and V8 read them.
const EMOJI_LOAD = {
  engines: {
    V8: { nothing: true, exports: ["r"] },
    StarlingMonkey: { nothing: true, refused: "invalid property name" },
  },
};
const capLaw = (law, what, name, source, parse, load) => ({
  law,
  kind: "vet",
  what,
  name,
  source,
  bound: BOUND_MS,
  memory: MEMORY_CAP,
  parse,
  load,
});
const READ = { tag: null, specifiers: [] };
const NAMES_REASON = "declares more than 8192 names";
const IDENTIFIERS_REASON = "more than 18432 identifier tokens";
const STATEMENTS_REASON = "more than 8192 statements";
const EXPRESSIONS_REASON = "expressions nest more than 256 levels deep";
const NAMES_EXPORT_PAST = `let ${LET_HALF.join(",")};\nexport{${LET_HALF.join(",")},${LET_HALF[0]} as z}`;
/** `const o` and `const r`, an array of the keywords catch, default and in
 * read as properties of o, two identifier tokens each, to 18430 in all,
 * then `tail`. */
function keywordProperties(tail) {
  const keys = ["catch", "default", "in"];
  const uses = Array.from({ length: (IDENTIFIERS - 4) / 2 }, (_, i) => `o.${keys[i % keys.length]}`);
  return `const o = {};\nconst r = [${uses.join(",")}];\n${tail}`;
}
/** A name of `length` characters for `i`, of the letter `c` and a base 36
 * tail. */
function paddedName(i, length, c) {
  const tail = i.toString(36);
  return `${c.repeat(length - 1 - tail.length)}_${tail}`;
}
const USED_NAMES = Array.from({ length: 4095 }, (_, i) => paddedName(i, 40, "b"));
/** `n` uses of the used names, in turn. */
const uses = (n) => Array.from({ length: n }, (_, i) => USED_NAMES[i % USED_NAMES.length]);
/** A let of the used names, a function f whose body holds the lines
 * `body`, and an export list of the names and f. */
function namesUsedIn(body) {
  return `let ${USED_NAMES.join(",")};\nfunction f(){\n${body.join("\n")}\n}\nexport{${USED_NAMES.join(",")},f}`;
}
const NAMES_ARRAY_KEYS = namesUsedIn([
  `;[${uses(8190).join(",")}]`,
  new Array(8180).fill("true").join("\n"),
  `;({${Array.from({ length: 5000 }, (_, i) => `"${paddedName(i, 50, "k")}":0`).join(",")}})`,
]);
// The let, f, its body, the empty statement and the export list are five
// statements: the uses fill the rest of the cap.
const USES_AS_STATEMENTS = STATEMENTS - 5;
const NAMES_STATEMENTS = namesUsedIn([`;${uses(USES_AS_STATEMENTS).join("\n")}`]);
// The same names with 8190 uses as statements and 32700 statements true:
// the 8193rd statement is the first true.
const NAMES_STATEMENTS_PAST = namesUsedIn([`;${uses(8190).join("\n")}`, new Array(32700).fill("true").join("\n")]);
/** A var of 3857 names of 31 characters, an array of 8680 uses of them,
 * 5238 statements each one use, and an export list of the first name. */
function realMost() {
  const names = longNames(3857);
  const use = (n) => Array.from({ length: n }, (_, i) => names[i % names.length]);
  return `var ${names.join(",")};\n[${use(8680).join(",")}];\n${use(5238).join(";\n")};\nexport{${names[0]}}\n`;
}
const refusedAt = (reason, offset) => ({ tag: "unnamed-import", messageIncludes: reason, offset });
/** 62 blocks around a var of `n` names of 44 characters, a function f
 * whose body is an array of `count` uses of them, and an array of `zeros`
 * zeros as one statement. */
function blockedVar(n, count, zeros) {
  const names = Array.from({ length: n }, (_, i) => paddedName(i, 44, "b"));
  const use = Array.from({ length: count }, (_, i) => names[i % n]);
  return `${"{".repeat(62)}var ${names.join(",")};\nfunction f(){[${use.join(",")}]}\n;[${new Array(zeros).fill("0").join(",")}]${"}".repeat(62)}\n`;
}
// A var 62 blocks deep is entered in 63 scopes: 130 names are 8190 scope
// entries, and with f 8191; the uses fill the cap of identifier tokens and
// the zeros the cap of tokens.
const BLOCKED_NAMES = 130;
const BLOCKED_USES = IDENTIFIERS - BLOCKED_NAMES - 1;
const BLOCKED_ZEROS = 14269;
// The names of the memory law of L34 used to the cap of identifier tokens.
const NAMES_ARRAY_KEYS_FULL = namesUsedIn([
  `;[${uses(10239).join(",")}]`,
  new Array(8180).fill("true").join("\n"),
  `;({${Array.from({ length: 5000 }, (_, i) => `"${paddedName(i, 45, "k")}":0`).join(",")}})`,
]);
/** `n` names of 31 characters in one let, then `tail`. */
const letThen = (n, tail) => `let ${longNames(n).join(",")};\n${tail}`;
/** `n` names of 31 characters in one var, then `tail`. */
const varThen = (n, tail) => `var ${longNames(n).join(",")};\n${tail}`;
/** The source of the expression laws: `n` parentheses around `k` unary
 * operators and a zero, in a const of a module. */
const parens = (n, k) => `const x = ${"(".repeat(n)}${"!".repeat(k)}0${")".repeat(n)};\nexport { x };\n`;
/** In an arrow, `n` import() calls nested through their options. */
const importOptions = (n) => `const f = () => ${'import("x", '.repeat(n)}0${")".repeat(n)};\nconst x = 1;\nexport { x };\n`;
/** `n` arrows nested through their parameters, each opened with `open`
 * and closed with `close`, around a zero. */
const arrowsIn = (n, open, close) => `const x = ${open.repeat(n)}0${close.repeat(n)};\nexport { x };\n`;
const ARROWS_REASON = "arrow functions nest more than 2 deep through the parameters of arrow functions";
const ELEMENTS = 2048;
const ELEMENTS_REASON = "more than 2048 classes, class elements, array pattern elements and spread or rest elements";
const ARROW_CLASSES = `const x = ${"(a=".repeat(2)}[${new Array(16300).fill("class{}").join(",")}]${")=>0".repeat(2)};\nexport { x };\n`;
/** A class of the numeric fields 0 to n - 1. */
const numericFields = (n) => `class{${Array.from({ length: n }, (_, i) => i).join(";")}}`;
/** Classes of at most 256 numeric fields, `k` elements in all, each
 * class one of them. */
function fieldClasses(k) {
  const out = [];
  for (let left = k; left > 0; ) {
    const fields = Math.min(256, left - 1);
    out.push(numericFields(fields));
    left -= fields + 1;
  }
  return out;
}
/** `items` in one array, in the defaults of `d` nested arrows; with
 * `called`, in arrows the module calls, so their defaults are compiled
 * and run: (a=[...])=>0 called at 1, (a=(b=[...])=>0)=>a() at 2. */
function elementsIn(items, d, called) {
  const array = `[${items.join(",")}]`;
  if (called) {
    const open = d === 2 ? "(a=(b=" : "(a=";
    const close = d === 2 ? ")=>0)=>a()" : ")=>0";
    return `let a;\nconst x = ${open}${array}${close};\ntry { x(); } catch {}\nexport { x };\n`;
  }
  return `let a;\nconst x = ${"(a=".repeat(d)}${array}${")=>0".repeat(d)};\nexport { x };\n`;
}
const fill = (item, n) => new Array(n).fill(item);

// The weight table, for L42: every node type the pinned acorn makes, the
// caps that weigh it (build.mjs, `$Reader`), and for a type that no cap
// counts one by one, the worst shape measured in StarlingMonkey: as many
// of it as the parse reads, filled to the cap that bound first, in an
// array at the top and in the defaults of 1 and 2 nested arrows, with the
// load's linear memory at each, in MiB, and its longest time. Every
// node also takes tokens and code units of the source, so the caps of
// tokens and of the source weigh each. A count weighs directly: a
// statement, a name, an identifier token, an element (`$MAX_ELEMENTS`),
// an arrow's depth, a number's or a regular expression's length. A
// measure marked "run time" failed while the module ran, after the
// compile the memory was read for; "trap" trapped the instance.
const COUNTED = new Set(["statements", "names", "identifiers", "elements", "arrows", "number", "regexp text", "not made"]);
const STATEMENT = { caps: ["statements"] };
const WEIGHTS = {
  ArrayExpression: { caps: ["tokens", "expression depth"], worst: { shape: "[] 21840 times", mib: [52.1, 52.1, 62.1], seconds: 6.2 } },
  ArrayPattern: { caps: ["elements"] },
  ArrowFunctionExpression: { caps: ["arrows", "expression depth"], worst: { shape: "()=>0 13104 times; at 2 the cap of arrows refuses it", mib: [68.1, 58.2, null], seconds: 8.6 } },
  AssignmentExpression: { caps: ["tokens", "expression depth"], worst: { shape: "a=0 16380 times", mib: [56.1, 68.1, 56.1], seconds: 10.3 } },
  AssignmentPattern: { caps: ["tokens", "expression depth"], worst: { shape: "[a=0]=0 8190 times, its pattern's elements counted; run time at the top", mib: [93.7, 68.1, 56.1], seconds: 10.8 } },
  AwaitExpression: { caps: ["identifiers"], worst: { shape: "await 0 18427 times in an async function, await read as a name", mib: [55.1, 55.1, 55.1], seconds: 8.0 } },
  BinaryExpression: { caps: ["tokens", "expression depth"], worst: { shape: "0+0 16380 times", mib: [62.1, 64.1, 64.1], seconds: 10.4 } },
  BlockStatement: STATEMENT,
  BreakStatement: STATEMENT,
  CallExpression: { caps: ["tokens", "expression depth"], worst: { shape: "a() 16380 times; run time at the top", mib: [58.2, 56.1, 58.1], seconds: 7.6 } },
  CatchClause: { caps: ["statements"], worst: { shape: "try{}catch{} 2729 times in a function", mib: [24.1, 28.1, 24.1], seconds: 2.0 } },
  ChainExpression: { caps: ["tokens", "expression depth"], worst: { shape: "a?.() 13104 times", mib: [58.1, 54.1, 50.1], seconds: 7.8 } },
  ClassBody: { caps: ["elements"] },
  ClassDeclaration: { caps: ["elements", "statements"] },
  ClassExpression: { caps: ["elements"] },
  ConditionalExpression: { caps: ["tokens", "expression depth"], worst: { shape: "0?0:0 10920 times", mib: [68.1, 56.1, 64.1], seconds: 10.1 } },
  ContinueStatement: STATEMENT,
  DebuggerStatement: STATEMENT,
  DoWhileStatement: STATEMENT,
  EmptyStatement: STATEMENT,
  ExportAllDeclaration: STATEMENT,
  ExportDefaultDeclaration: STATEMENT,
  ExportNamedDeclaration: STATEMENT,
  ExportSpecifier: { caps: ["names"] },
  ExpressionStatement: STATEMENT,
  ForInStatement: STATEMENT,
  ForOfStatement: { caps: ["statements"], worst: { shape: "for await(a of a); 4094 times in an async function", mib: [32.1, 40.1, 40.1], seconds: 4.2 } },
  ForStatement: STATEMENT,
  FunctionDeclaration: STATEMENT,
  FunctionExpression: { caps: ["statements"], worst: { shape: "async function(){} 8189 times, each body a statement", mib: [51.1, 53.1, 69.1], seconds: 6.3 } },
  Identifier: { caps: ["identifiers"] },
  IfStatement: STATEMENT,
  ImportAttribute: { caps: ["tokens"], worst: { shape: "16380 attributes of one import, at the top only: read by the parse, refused by the loader", mib: [31.1, null, null], seconds: 3.7 } },
  ImportDeclaration: STATEMENT,
  ImportDefaultSpecifier: { caps: ["names"] },
  ImportExpression: { caps: ["tokens", "expression depth"], worst: { shape: "import() of a world interface 13104 times; of a specifier outside the world it trapped at the top, at 69.1 MiB", mib: [61.1, 61.1, 61.1], seconds: 9.1 } },
  ImportNamespaceSpecifier: { caps: ["names"] },
  ImportSpecifier: { caps: ["names"] },
  LabeledStatement: STATEMENT,
  Literal: { caps: ["tokens", "number", "regexp text"], worst: { shape: "0n 32755 times at 2, \"a\" 32761 times at the top; /a/ 32761 times took the longest", mib: [83.1, 75.1, 86.1], seconds: 15.4 } },
  LogicalExpression: { caps: ["tokens", "expression depth"], worst: { shape: "0||0 16380 times", mib: [56.1, 56.1, 54.1], seconds: 10.3 } },
  MemberExpression: { caps: ["tokens", "expression depth"], worst: { shape: "a[0] 13104 times; run time at the top", mib: [64.1, 58.1, 56.1], seconds: 9.0 } },
  MetaProperty: { caps: ["tokens"], worst: { shape: "new.target 16378 times in a function; import.meta is refused by both faces", mib: [59.1, 69.1, 57.1], seconds: 8.0 } },
  MethodDefinition: { caps: ["elements", "statements"] },
  NewExpression: { caps: ["tokens", "expression depth"], worst: { shape: "new a 18428 times; run time at the top", mib: [56.4, 48.1, 52.1], seconds: 7.9 } },
  ObjectExpression: { caps: ["tokens", "expression depth"], worst: { shape: "{} 21840 times", mib: [70.1, 64.1, 52.1], seconds: 6.6 } },
  ObjectPattern: { caps: ["tokens", "expression depth"], worst: { shape: "({a}=0) 8190 times", mib: [58.1, 62.1, 52.1], seconds: 10.0 } },
  ParenthesizedExpression: { caps: ["not made"] },
  PrivateIdentifier: { caps: ["identifiers"] },
  Program: { caps: ["tokens"], worst: { shape: "one for each reading", mib: [null, null, null], seconds: null } },
  Property: { caps: ["tokens", "expression depth"], worst: { shape: "one object of 0:0 16380 times", mib: [56.1, 76.1, 52.1], seconds: 9.8 } },
  PropertyDefinition: { caps: ["elements"] },
  RestElement: { caps: ["elements"] },
  ReturnStatement: STATEMENT,
  SequenceExpression: { caps: ["tokens", "expression depth"], worst: { shape: "one sequence of 0 32760 times", mib: [78.1, 58.1, 62.1], seconds: 9.4 } },
  SpreadElement: { caps: ["elements"] },
  StaticBlock: { caps: ["elements"] },
  Super: { caps: ["tokens"], worst: { shape: "super.a 16378 times in a static block", mib: [67.1, 59.1, 55.3], seconds: 8.3 } },
  SwitchCase: { caps: ["tokens"], worst: { shape: "case 0: 21836 times in one switch", mib: [65.1, 69.1, 61.1], seconds: 9.8 } },
  SwitchStatement: STATEMENT,
  TaggedTemplateExpression: { caps: ["tokens", "expression depth"], worst: { shape: "a`` 13104 times; run time at the top", mib: [68.1, 67.1, 63.1], seconds: 9.2 } },
  TemplateElement: { caps: ["tokens"], worst: { shape: "one template of 16379 substitutions", mib: [76.1, 66.1, 74.1], seconds: 8.5 } },
  TemplateLiteral: { caps: ["tokens", "expression depth"], worst: { shape: "`a` 16380 times", mib: [56.1, 66.1, 68.1], seconds: 7.8 } },
  ThisExpression: { caps: ["tokens"], worst: { shape: "this 32761 times", mib: [77.1, 73.1, 55.1], seconds: 7.9 } },
  ThrowStatement: STATEMENT,
  TryStatement: STATEMENT,
  UnaryExpression: { caps: ["tokens", "expression depth"], worst: { shape: "!0 21840 times", mib: [56.1, 64.1, 66.1], seconds: 9.3 } },
  UpdateExpression: { caps: ["identifiers"], worst: { shape: "a++ 18428 times", mib: [50.1, 52.1, 48.1], seconds: 7.5 } },
  VariableDeclaration: STATEMENT,
  VariableDeclarator: { caps: ["names"] },
  WhileStatement: STATEMENT,
  WithStatement: STATEMENT,
  YieldExpression: { caps: ["tokens", "expression depth"], worst: { shape: "yield 0 18428 times in a generator", mib: [55.1, 63.1, 55.1], seconds: 8.5 } },
};
const ACORN_TEXT = new URL("./node_modules/acorn/dist/acorn.mjs", import.meta.url);

/** The node types the pinned acorn makes: every type its finishNode calls
 * name, and every type it turns a node into. */
function acornNodeTypes() {
  const text = readFileSync(ACORN_TEXT, "utf8");
  const types = new Set();
  for (const call of text.matchAll(/finishNode(?:At)?\(([^;]*)/g)) {
    for (const name of call[1].matchAll(/"([A-Za-z]+)"/g)) {
      types.add(name[1]);
    }
  }
  for (const turned of text.matchAll(/\.type = "([A-Za-z]+)"/g)) {
    types.add(turned[1]);
  }
  return types;
}

/** L42: the weight table against the node types acorn makes. */
function weightFailures() {
  const failed = [];
  const made = acornNodeTypes();
  for (const type of made) {
    if (!Object.hasOwn(WEIGHTS, type)) {
      failed.push(`L42: acorn makes the node type ${type}, which the weight table does not list`);
    }
  }
  for (const [type, row] of Object.entries(WEIGHTS)) {
    if (!made.has(type)) {
      failed.push(`L42: the weight table lists ${type}, which acorn does not make`);
    }
    if (!row.caps.some((cap) => COUNTED.has(cap)) && row.worst === undefined) {
      failed.push(`L42: ${type} is weighed by no count and has no measured worst shape`);
    }
    for (const mib of row.worst?.mib ?? []) {
      if (mib !== null && mib * 1024 * 1024 > MEMORY_CAP) {
        failed.push(`L42: the worst shape of ${type} measured past the memory cap`);
      }
    }
  }
  if (made.size < 70) {
    failed.push(`L42: only ${made.size} node types were found in acorn, so the search no longer reads it`);
  }
  return failed;
}
/** The same in a statement 63 deep, 62 blocks around the const. */
const parensIn62 = (n, k) => `${"{".repeat(62)}const x = ${"(".repeat(n)}${"!".repeat(k)}0${")".repeat(n)};${"}".repeat(62)}\nconst y = 1;\nexport { y };\n`;

const CAP_LAWS = [
  // L12: the HTML comment rule looks between tokens only.
  {
    law: "L12",
    kind: "vet",
    what: "b-->0 after a token on its line is b-- > 0, and is read",
    name: "law/l12-html-close-after-token.js",
    source: "let b = 1;\nconst c = b-->0;\nexport { b, c };\n",
    parse: READ,
    load: { nothing: true, exports: ["b", "c"] },
  },
  {
    law: "L12",
    kind: "vet",
    what: "<!-- in a string, in a template and in a regular expression, and --> at the start of a template's line, are text, and are read",
    name: "law/l12-html-in-tokens.js",
    source: 'const s = "<!--";\nconst t = `a\n--> <!--`;\nconst r = /a<!--b/;\nexport { s, t, r };\n',
    parse: READ,
    load: { nothing: true, exports: ["r", "s", "t"] },
  },
  // L25: the text of a source's regular expression literals, each counted
  // whole, slashes and flags, every literal, each time it is read: at most
  // 131072 code units.
  capLaw("L25", "one regular expression literal of exactly 131072 code units, a named group then \\c atoms, is read and loads", "law/l25-regexp-text-one.js",
    `const r = ${controlLiteral(REGEXP_TEXT)};\nexport { r };\n`, READ, { nothing: true, exports: ["r"] }),
  capLaw("L25", "32760 literals /()/, the most the cap of tokens holds, are read and load", "law/l25-regexp-text-many.js",
    literalArray(new Array(32760).fill("/()/")).source, READ, { nothing: true, exports: ["r"] }),
  capLaw("L25", "1024 literals of 128 code units, exactly the cap, are read and load", "law/l25-regexp-text-split.js",
    literalArray(SPLIT).source, READ, { nothing: true, exports: ["r"] }),
  capLaw("L25", "one literal of 131073 code units is refused at the literal", "law/l25-regexp-text-past.js",
    `const r = ${plainLiteral(REGEXP_TEXT + 1)};\nexport { r };\n`, refusedAt("regular expression text", 10), { nothing: true, refused: "regular expression text" }),
  capLaw("L25", "1023 literals of 128 code units and a last of 129 are refused at the last", "law/l25-regexp-text-split-past.js",
    SPLIT_PAST.source, refusedAt("regular expression text", SPLIT_PAST.offsets[SPLIT_PAST.offsets.length - 1]), { nothing: true, refused: "regular expression text" }),
  capLaw("L25", "a literal with the flags i and v is refused at the literal", "law/l25-flags-iv.js",
    "const r = /[a-z]/iv;\nexport { r };\n", refusedAt("flags i and v", 10), { nothing: true, refused: "flags i and v" }),
  capLaw("L25", "the same literal with the flags i and u is read and loads", "law/l25-flags-iu.js",
    "const r = /[a-z]/iu;\nexport { r };\n", READ, { nothing: true, exports: ["r"] }),
  capLaw("L25", "64 distinct literals each of one \\p{RGI_Emoji} under v, and plain literals to the cap of text, are read; V8 loads them and StarlingMonkey refuses \\p", "law/l25-property-escapes-distinct.js",
    literalArray(EMOJI_FILLED).source, READ, EMOJI_LOAD),
  capLaw("L25", "64 identical literals of one \\p{RGI_Emoji} under v are read; V8 loads them and StarlingMonkey refuses \\p", "law/l25-property-escapes-identical.js",
    literalArray(emojiLiterals(PROPERTY_ESCAPES, false)).source, READ, EMOJI_LOAD),
  capLaw("L25", "a 65th literal of a property escape under v is refused at that literal", "law/l25-property-escapes-past.js",
    EMOJI_PAST.source, refusedAt("property escapes", EMOJI_PAST.offsets[PROPERTY_ESCAPES]), { nothing: true, refused: "property escapes" }),
  capLaw("L25", "200 literals of \\p{L} and \\P{L} with neither u nor v count no property escape, and are read and load", "law/l25-property-escapes-plain.js",
    literalArray(Array.from({ length: 200 }, (_, i) => (i % 2 === 0 ? "/\\p{L}/" : "/\\P{L}/i"))).source, READ, { nothing: true, exports: ["r"] }),
  // L26: lexical and var names are checked against sets, not lists, at
  // the cap of declared names. The let and its export list is the module
  // of names whose load reached past the memory cap at four times as
  // many: it is loaded three times, each on its own instance.
  capLaw("L26", "one let of 8192 names of 31 characters is read and loads", "law/l26-let-names.js",
    `let ${longNames(NAMES).join(",")};\n`, READ, { nothing: true, exports: [] }),
  capLaw("L26", "one let of 4096 names, then one var of 4096 of one more name, is read and loads", "law/l26-let-then-var.js",
    `let ${LET_HALF.join(",")};var ${new Array(NAMES / 2).fill(longName(NAMES / 2)).join(",")};\n`, READ, { nothing: true, exports: [] }),
  { ...capLaw("L26", "one let of 4096 names of 31 characters and an export list of them all is read and loads, three times", "law/l26-export-list.js",
    `let ${LET_HALF.join(",")};\nexport{${LET_HALF.join(",")}}`, READ, { nothing: true, exports: LET_HALF }), runs: 3 },
  // L27: statements nest at most 64 deep.
  capLaw("L27", "a var in blocks nested 64 statements deep is read and loads", "law/l27-depth-64.js",
    nestedBlocks(STATEMENT_DEPTH - 1), READ, { nothing: true, exports: [] }),
  // A var counts once in each scope it is entered in, from its block out
  // to the module: 63 blocks and the module are 64 scopes, and 128 names
  // there are the cap of names.
  capLaw("L27", "a var of 128 names of 31 characters in blocks nested 64 statements deep, 8192 scope entries, is read and loads", "law/l27-depth-64-names.js",
    `${"{".repeat(STATEMENT_DEPTH - 1)}var ${longNames(NAMES / STATEMENT_DEPTH).join(",")};${"}".repeat(STATEMENT_DEPTH - 1)}\n`, READ, { nothing: true, exports: [] }),
  capLaw("L27", "a var of 8192 names of 31 characters in blocks nested 64 statements deep is refused at the 129th name", "law/l27-depth-64-names-past.js",
    `${"{".repeat(STATEMENT_DEPTH - 1)}var ${longNames(NAMES).join(",")};${"}".repeat(STATEMENT_DEPTH - 1)}\n`,
    refusedAt(NAMES_REASON, STATEMENT_DEPTH - 1 + "var ".length + (NAMES / STATEMENT_DEPTH) * 32), { nothing: true, refused: NAMES_REASON }),
  capLaw("L27", "a var in blocks nested 65 statements deep is refused where it passes 64", "law/l27-depth-65.js",
    nestedBlocks(STATEMENT_DEPTH), refusedAt("statements nest more than 64 deep", STATEMENT_DEPTH), { nothing: true, refused: "statements nest more than 64 deep" }),
  capLaw("L27", "labels nested to an empty statement 64 deep are read and load", "law/l27-labels-64.js",
    nestedLabels(STATEMENT_DEPTH - 1), READ, { nothing: true, exports: [] }),
  capLaw("L27", "32767 nested labels are refused where they pass 64", "law/l27-labels-32767.js",
    nestedLabels(32767), refusedAt("statements nest more than 64 deep", nestedLabels(STATEMENT_DEPTH).length - 2), { nothing: true, refused: "statements nest more than 64 deep" }),
  ...[2700, 16383].map((depth) =>
    capLaw("L27", `a var in ${depth} nested blocks is refused where it passes 64, as the unnamed-import error`, `law/l27-blocks-${depth}.js`,
      nestedBlocks(depth), refusedAt("statements nest more than 64 deep", STATEMENT_DEPTH), { nothing: true, refused: "statements nest more than 64 deep" })),
  // L28: a number literal is at most 1024 code units.
  capLaw("L28", "number literals of 1024 code units in every base, BigInt or not, filling the cap of code units, are read and load", "law/l28-numbers-1024.js",
    manyNumbers(), READ, { nothing: true, exports: ["x"] }),
  ...[
    ["a hex BigInt literal", `0x${"f".repeat(NUMBER_UNITS - 2)}n`],
    ["a number literal with an exponent", `1e+${"1".repeat(NUMBER_UNITS - 2)}`],
  ].map(([what, lit], i) =>
    capLaw("L28", `${what} of 1025 code units is refused at the literal`, `law/l28-number-past-${i}.js`,
      `const x = ${lit};\nexport { x };\n`, refusedAt("number literal of more than 1024", 10), { nothing: true, refused: "number literal of more than 1024" })),
  // L29: classes nest at most 32 deep, through computed keys too.
  // StarlingMonkey's own compile of the loader's body runs out of stack
  // past 55 nested classes, and past 40 inside statements 64 deep: 32
  // classes load there too.
  capLaw("L29", `32 classes nested through computed keys, the innermost reading a private name ${CLASS_USES} times, are read and load`, "law/l29-classes-32.js",
    nestedClasses(CLASS_DEPTH - 1, CLASS_USES), READ, { nothing: true, exports: [] }),
  capLaw("L29", "33 classes nested through computed keys are refused at the 33rd", "law/l29-classes-33.js",
    nestedClasses(CLASS_DEPTH, CLASS_USES), refusedAt("classes nest more than 32 deep", "class C{#x;".length + (CLASS_DEPTH - 1) * "[class{".length + 1), { nothing: true, refused: "classes nest more than 32 deep" }),
  // In a statement 64 deep the cap of expression depth, which counts the
  // statements and classes around an expression (L38), holds classes
  // nested through computed keys to fewer: 15 there read, and 32 are
  // refused within the 18th nested in the first.
  capLaw("L29", "15 classes nested through computed keys in a statement 64 deep are read and load", "law/l29-classes-in-statements.js",
    classesInStatements(14), READ, { nothing: true, exports: [] }),
  capLaw("L29", "32 classes nested through computed keys in a statement 64 deep are refused past the cap of expression depth", "law/l29-classes-in-statements-32.js",
    classesInStatements(CLASS_DEPTH - 1), refusedAt(EXPRESSIONS_REASON, STATEMENT_DEPTH - 1 + "let C = class{#x;".length + 17 * "[class{".length + 1), { nothing: true, refused: EXPRESSIONS_REASON }),
  capLaw("L29", "56 classes nested through computed keys, past what StarlingMonkey compiles, are refused at the 33rd", "law/l29-classes-56.js",
    nestedClasses(55, 1), refusedAt("classes nest more than 32 deep", "class C{#x;".length + (CLASS_DEPTH - 1) * "[class{".length + 1), { nothing: true, refused: "classes nest more than 32 deep" }),
  // L30: the regular expression text at its cap and a let of names to the
  // cap of declared names, in one module.
  capLaw("L30", `one literal of 131072 code units and a let of ${COMBINED_NAMES} names of 31 characters are read and load`, "law/l30-combined.js",
    `const r = ${controlLiteral(REGEXP_TEXT)};\nlet ${longNames(COMBINED_NAMES).join(",")};\nexport { r };\n`, READ, { nothing: true, exports: ["r"] }),
  // L31: a module declares at most 8192 names, export specifiers counted.
  capLaw("L31", "one let of 8193 names of 31 characters is refused at the 8193rd name", "law/l31-names-8193.js",
    `let ${longNames(NAMES + 1).join(",")};\n`, refusedAt(NAMES_REASON, "let ".length + NAMES * 32), { nothing: true, refused: NAMES_REASON }),
  capLaw("L31", "one let of 4096 names and an export list of them all and one more specifier is refused at that specifier", "law/l31-names-export-past.js",
    NAMES_EXPORT_PAST, refusedAt(NAMES_REASON, NAMES_EXPORT_PAST.lastIndexOf(`${LET_HALF[0]} as z`)), { nothing: true, refused: NAMES_REASON }),
  capLaw("L31", "one let of 32767 names of 31 characters, about a MiB, is refused at the 8193rd name", "law/l31-names-32767.js",
    `let ${longNames(32767).join(",")};\n`, refusedAt(NAMES_REASON, "let ".length + NAMES * 32), { nothing: true, refused: NAMES_REASON }),
  // Each kind of name the count takes in, at the cap and one past it: the
  // name of a function expression, of a class expression, a catch
  // parameter, and in a script a function statement under if, which acorn
  // reads without declaring.
  ...[
    ["the name of a function expression", "(function q(){});\n", "q"],
    ["the name of a class expression", "(class q{});\n", "q"],
    ["a catch parameter", "try{}catch(q){}\n", "q"],
  ].flatMap(([what, tail, name], i) => [
    capLaw("L31", `a let of 8191 names and ${what} are read and load`, `law/l31-kind-${i}-read.js`,
      letThen(NAMES - 1, tail), READ, { nothing: true, exports: [] }),
    capLaw("L31", `a let of 8192 names and ${what} are refused at that name`, `law/l31-kind-${i}-past.js`,
      letThen(NAMES, tail), refusedAt(NAMES_REASON, letThen(NAMES, tail).lastIndexOf(name)), { nothing: true, refused: NAMES_REASON }),
  ]),
  {
    law: "L31",
    kind: "vet",
    what: "a script of a var of 8191 names and a function statement under if is read",
    name: "law/l31-hanging-read.js",
    form: "script",
    source: varThen(NAMES - 1, "if (1) function g(){}\n"),
    bound: BOUND_MS,
    parse: READ,
  },
  {
    law: "L31",
    kind: "vet",
    what: "a script of a var of 8192 names and a function statement under if is refused at its name",
    name: "law/l31-hanging-past.js",
    form: "script",
    source: varThen(NAMES, "if (1) function g(){}\n"),
    bound: BOUND_MS,
    parse: refusedAt(NAMES_REASON, varThen(NAMES, "if (1) function g(){}\n").lastIndexOf("g(")),
  },
  // Each scope entry of a var counts: 62 blocks around a var of 8191
  // names of 44 characters, a function of 10230 uses of them and 14000
  // zeros, which loaded past the memory cap, is refused at the 131st name.
  capLaw("L31", "62 blocks around a var of 8191 names of 44 characters, a function of 10230 uses of them and an array of 14000 zeros are refused at the 131st name", "law/l31-blocked-var-past.js",
    blockedVar(8191, 10230, 14000), refusedAt(NAMES_REASON, 62 + "var ".length + BLOCKED_NAMES * 45), { nothing: true, refused: NAMES_REASON }),
  // L32: a module holds at most 18432 identifier tokens, keywords read as
  // property names among them.
  capLaw("L32", "18432 identifier tokens, most of them keywords read as property names, are read and load", "law/l32-identifiers-18432.js",
    keywordProperties("o.in;\n"), READ, { nothing: true, exports: [] }),
  capLaw("L32", "the same with one more keyword read as a property name is refused at that keyword", "law/l32-identifiers-18433.js",
    keywordProperties("o.in.in;\n"), refusedAt(IDENTIFIERS_REASON, keywordProperties("o.in.in;\n").length - "in;\n".length), { nothing: true, refused: IDENTIFIERS_REASON }),
  // L33: a module holds at most 8192 statements, in every scope.
  capLaw("L33", "8192 statements are read and load", "law/l33-statements-8192.js",
    "0;\n".repeat(STATEMENTS), READ, { nothing: true, exports: [] }),
  capLaw("L33", "8193 statements are refused at the 8193rd", "law/l33-statements-8193.js",
    "0;\n".repeat(STATEMENTS + 1), refusedAt(STATEMENTS_REASON, STATEMENTS * 3), { nothing: true, refused: STATEMENTS_REASON }),
  capLaw("L33", "a function whose body holds 8190 statements, 8192 with the function and its body, is read and loads", "law/l33-statements-function-8192.js",
    `function f(){\n${"0;\n".repeat(STATEMENTS - 2)}}\n`, READ, { nothing: true, exports: [] }),
  capLaw("L33", "a function whose body holds 8191 statements is refused at the function, the statement finished last", "law/l33-statements-function-8193.js",
    `function f(){\n${"0;\n".repeat(STATEMENTS - 1)}}\n`, refusedAt(STATEMENTS_REASON, 0), { nothing: true, refused: STATEMENTS_REASON }),
  capLaw("L33", "4095 names of 40 characters used in 8190 statements, then 32700 statements true, all in a function, are refused at the first true", "law/l33-names-statements-40895.js",
    NAMES_STATEMENTS_PAST, refusedAt(STATEMENTS_REASON, NAMES_STATEMENTS_PAST.indexOf("\ntrue") + 1), { nothing: true, refused: STATEMENTS_REASON }),
  // L34: modules of names declared at the top and used in a function,
  // each within the three caps, whose load was measured highest in
  // StarlingMonkey. Each is loaded three times, each on its own instance.
  { ...capLaw("L34", "4095 names of 40 characters, an array of 8190 uses of them, 8180 statements true and an object of 5000 keys of 50 characters, all exported, are read and load, three times", "law/l34-names-array-keys.js",
    NAMES_ARRAY_KEYS, READ, { nothing: true, exports: [...USED_NAMES, "f"] }), runs: 3 },
  { ...capLaw("L34", `4095 names of 40 characters and ${USES_AS_STATEMENTS} statements each one use of them, all exported, are read and load, three times`, "law/l34-names-statements.js",
    NAMES_STATEMENTS, READ, { nothing: true, exports: [...USED_NAMES, "f"] }), runs: 3 },
  { ...capLaw("L34", "4095 names of 40 characters, an array of 10239 uses of them, 18432 identifier tokens, 8180 statements true and an object of 5000 keys of 45 characters, all exported, are read and load, three times", "law/l34-names-array-keys-full.js",
    NAMES_ARRAY_KEYS_FULL, READ, { nothing: true, exports: [...USED_NAMES, "f"] }), runs: 3 },
  { ...capLaw("L34", `62 blocks around a var of ${BLOCKED_NAMES} names of 44 characters, a function of ${BLOCKED_USES} uses of them and an array of ${BLOCKED_ZEROS} zeros are read and load, three times`, "law/l34-blocked-var.js",
    blockedVar(BLOCKED_NAMES, BLOCKED_USES, BLOCKED_ZEROS), READ, { nothing: true, exports: [] }), runs: 3 },
  // L35: the most the real files measured hold of each count, in one
  // module: 3858 declared names, 17776 identifier tokens and 5241
  // statements.
  capLaw("L35", "3858 declared names, 17776 identifier tokens and 5241 statements in one module are read and load", "law/l35-real-most.js",
    realMost(), READ, { nothing: true, exports: [longName(0)] }),
  // L38: expressions nest at most 256 levels deep, the statements and
  // classes around them counted (build.mjs, `$MAX_EXPRESSION_DEPTH`):
  // what the parse reads StarlingMonkey compiles. A pair of parentheses
  // counts five: the parentheses three, the expression and the operand in
  // them one each; a unary operator one, the statement around two.
  capLaw("L38", "50 parentheses around one unary operator, at the cap of expression depth, are read and load", "law/l38-parens-cap.js",
    parens(50, 1), READ, { nothing: true, exports: ["x"] }),
  capLaw("L38", "the same with one more unary operator is refused past the cap", "law/l38-parens-cap-past.js",
    parens(50, 2), refusedAt(EXPRESSIONS_REASON, parens(50, 2).indexOf(")")), { nothing: true, refused: EXPRESSIONS_REASON }),
  capLaw("L38", "80 nested parentheses, which StarlingMonkey once failed to compile after the parse read them, are refused at the 51st", "law/l38-parens-80.js",
    parens(80, 0), refusedAt(EXPRESSIONS_REASON, "const x = ".length + 50), { nothing: true, refused: EXPRESSIONS_REASON }),
  capLaw("L38", "32000 nested parentheses are the unnamed-import error naming the cap, not a syntax error", "law/l38-parens-32000.js",
    parens(32000, 0), refusedAt(EXPRESSIONS_REASON, "const x = ".length + 50), { nothing: true, refused: EXPRESSIONS_REASON }),
  capLaw("L38", "in a statement 63 deep, 25 parentheses around two unary operators, at the cap, are read and load", "law/l38-parens-in-statements.js",
    parensIn62(25, 2), READ, { nothing: true, exports: ["y"] }),
  capLaw("L38", "in a statement 63 deep, a chain of 125 calls, at the cap, is read and loads", "law/l38-calls-in-statements.js",
    `${"{".repeat(62)}const f = () => f;\nconst x = f${"()".repeat(125)};${"}".repeat(62)}\nconst y = 1;\nexport { y };\n`, READ, { nothing: true, exports: ["y"] }),
  capLaw("L38", "17 function expressions nested through their returns around 13 unary operators, at the cap, are read and load", "law/l38-functions.js",
    `const x = ${"(function(){return ".repeat(17)}${"!".repeat(13)}0${";})".repeat(17)};\nexport { x };\n`, READ, { nothing: true, exports: ["x"] }),
  // An import()'s parentheses weigh what a call's do: nested through
  // its options, 48 are read and 49 refused at the 49th parenthesis.
  capLaw("L38", "in an arrow, 48 import() calls nested through their options, at the cap, are read and load", "law/l38-import-options-48.js",
    importOptions(48), { tag: null, specifiers: ["x"] }, { nothing: true, exports: ["x"] }),
  capLaw("L38", "in an arrow, 49 import() calls nested through their options are refused past the cap", "law/l38-import-options-49.js",
    importOptions(49), refusedAt(EXPRESSIONS_REASON, "const f = () => ".length + 48 * 'import("x", '.length + "import".length), { nothing: true, refused: EXPRESSIONS_REASON }),
  capLaw("L38", "in an arrow, 86 import() calls nested through their options, which StarlingMonkey failed to compile after the parse read them, are refused past the cap", "law/l38-import-options-86.js",
    importOptions(86), refusedAt(EXPRESSIONS_REASON, "const f = () => ".length + 48 * 'import("x", '.length + "import".length), { nothing: true, refused: EXPRESSIONS_REASON }),
  // An optional link weighs two, and so do the parentheses of a
  // function's parameters what a call's do: StarlingMonkey failed on
  // these after the parse read them.
  ...[
    ["172 optional calls", "z ? f" + "?.()".repeat(172) + " : 0"],
    ["35 function expressions nested through their defaults", "(function(a=".repeat(35) + "0" + "){})".repeat(35)],
    ["35 generator functions nested through their defaults", "(function*(a=".repeat(35) + "0" + "){})".repeat(35)],
  ].map(([what, expr], i) =>
    capLaw("L38", `${what}, which StarlingMonkey failed to compile after the parse read them, are refused past the cap`, `law/l38-weights-${i}.js`,
      `const z = 0, f = () => f;\nconst x = ${expr};\nexport { x };\n`, { tag: "unnamed-import", messageIncludes: EXPRESSIONS_REASON }, { nothing: true, refused: EXPRESSIONS_REASON })),
  ...[
    ["arrays", "[".repeat(1000), "]".repeat(1000)],
    ["calls", "f(".repeat(1000), ")".repeat(1000)],
    ["conditionals", "0?0:".repeat(1000), "0"],
    ["unary operators", "!".repeat(1000), "0"],
    ["templates", "`${".repeat(1000), "0" + "}`".repeat(1000)],
  ].map(([what, open, close]) =>
    capLaw("L38", `1000 nested ${what} are refused past the cap`, `law/l38-${what.replace(" ", "-")}-1000.js`,
      `const f = () => f;\nconst x = ${open}${close};\nexport { x };\n`, { tag: "unnamed-import", messageIncludes: EXPRESSIONS_REASON }, { nothing: true, refused: EXPRESSIONS_REASON })),
  // L39: a hashbang line. The module goal reads it as a comment, and the
  // loader's body would not hold it: both faces refuse it, with or
  // without a leading import, and say why.
  ...[
    ["with a leading import", '#!/usr/bin/env x\nimport { info } from "tehas:plugin/log@2.0.0";\nexport { info };\n'],
    ["with no import", "#!/usr/bin/env x\nconst a = 1;\nexport { a };\n"],
  ].map(([what, source], i) => ({
    law: "L39",
    kind: "vet",
    what: `a module that begins with a hashbang line ${what} is refused by both faces`,
    name: `law/l39-hashbang-${i}.js`,
    source,
    parse: { tag: "unnamed-import", messageIncludes: "hashbang", offset: 0 },
    load: { nothing: true, refused: "hashbang" },
  })),
  // L40: arrows nest at most 2 deep through the parameters of arrows
  // (build.mjs, `$MAX_ARROW_DEPTH`). StarlingMonkey reads an arrow's
  // parameters twice, so each level doubles what it costs: 19 levels of
  // defaults trapped the instance, and the parse read up to 41.
  ...[
    ["defaults", "(a=", ")=>0"],
    ["defaults of async arrows", "async(a=", ")=>0"],
    ["defaults in array patterns", "([a=", "])=>0"],
    ["defaults in object patterns", "({a=", "})=>0"],
  ].flatMap(([what, open, close], i) => [
    capLaw("L40", `2 arrows nested through their ${what}, at the cap, are read and load`, `law/l40-arrows-${i}-2.js`,
      arrowsIn(2, open, close), READ, { nothing: true, exports: ["x"] }),
    capLaw("L40", `3 arrows nested through their ${what} are refused at the 3rd from the innermost`, `law/l40-arrows-${i}-3.js`,
      arrowsIn(3, open, close), refusedAt(ARROWS_REASON, "const x = ".length), { nothing: true, refused: ARROWS_REASON }),
  ]),
  // 16300 class expressions in the defaults of two nested arrows, which
  // StarlingMonkey reads four times, loaded at up to 80 MiB; the cap of
  // elements (L41) now refuses them at the 2049th class.
  capLaw("L40", "16300 class expressions in the defaults of 2 nested arrows are refused at the 2049th class", "law/l40-arrows-classes.js",
    ARROW_CLASSES, refusedAt(ELEMENTS_REASON, ARROW_CLASSES.indexOf("class") + ELEMENTS * "class{},".length), { nothing: true, refused: ELEMENTS_REASON }),
  ...[19, 41].map((n) =>
    capLaw("L40", `${n} arrows nested through their defaults, which StarlingMonkey trapped on after the parse read them, are refused at the 3rd from the innermost`, `law/l40-arrows-defaults-${n}.js`,
      arrowsIn(n, "(a=", ")=>0"), refusedAt(ARROWS_REASON, "const x = ".length + (n - 3) * "(a=".length), { nothing: true, refused: ARROWS_REASON })),
  // L41: a source holds at most 2048 classes, class elements, elements of
  // array patterns, holes among them, and spread or rest elements
  // (build.mjs, `$MAX_ELEMENTS`). At the cap, the shapes measured
  // highest, each filled to the cap of tokens with the literal that cost
  // most there, at the top, in arrows and in arrows the module calls,
  // loaded three times each.
  { ...capLaw("L41", "an array pattern of 2048 holes given an empty array, then 31734 string literals to the cap of tokens, at the top, are read and load, three times", "law/l41-holes-top.js",
    elementsIn([`[${",".repeat(ELEMENTS)}]=[]`, ...fill('"a"', 31734)], 0, false), READ, { nothing: true, exports: ["x"] }), runs: 3 },
  { ...capLaw("L41", "1024 classes of one numeric field, then 30198 BigInt literals to the cap of tokens, in the default of an arrow, are read and load, three times", "law/l41-fields-arrow.js",
    elementsIn([...fill("class{0}", ELEMENTS / 2), ...fill("0n", 30198)], 1, false), READ, { nothing: true, exports: ["x"] }), runs: 3 },
  { ...capLaw("L41", "an array pattern of 2048 holes, then 31726 BigInt literals to the cap of tokens, in the default of an arrow the module calls, are read and load, three times", "law/l41-holes-called.js",
    elementsIn([`[${",".repeat(ELEMENTS)}]=0`, ...fill("0n", 31726)], 1, true), READ, { nothing: true, exports: ["x"] }), runs: 3 },
  { ...capLaw("L41", "1024 nested array patterns, then 28653 string literals to the cap of tokens, in the defaults of 2 nested arrows the module calls, are read and load, three times", "law/l41-patterns-called.js",
    elementsIn([...fill("[[a]]=0", ELEMENTS / 2), ...fill('"a"', 28653)], 2, true), READ, { nothing: true, exports: ["x"] }), runs: 3 },
  { ...capLaw("L41", "8 classes of 2040 numeric fields, then 30703 string literals to the cap of tokens, in the defaults of 2 nested arrows, are read and load, three times", "law/l41-fields-arrows.js",
    elementsIn([...fieldClasses(ELEMENTS), ...fill('"a"', 30703)], 2, false), READ, { nothing: true, exports: ["x"] }), runs: 3 },
  // One past the cap, and the sources that loaded past the memory cap
  // within every other cap.
  capLaw("L41", "an array pattern of 2048 holes is read and loads", "law/l41-holes-2048.js",
    `const x = [${",".repeat(ELEMENTS)}]=[];\nexport { x };\n`, READ, { nothing: true, exports: ["x"] }),
  capLaw("L41", "an array pattern of 2049 holes is refused at the pattern", "law/l41-holes-2049.js",
    `const x = [${",".repeat(ELEMENTS + 1)}]=[];\nexport { x };\n`, refusedAt(ELEMENTS_REASON, "const x = ".length), { nothing: true, refused: ELEMENTS_REASON }),
  capLaw("L41", "an array pattern of 65517 holes, which loaded at 183 MiB, is refused at the pattern", "law/l41-holes-65517.js",
    `let a;\nconst x = [[${",".repeat(65517)}]=0];\nexport { x };\n`, refusedAt(ELEMENTS_REASON, "let a;\nconst x = [".length), { nothing: true, refused: ELEMENTS_REASON }),
  capLaw("L41", "8190 nested array patterns, which loaded at 162 MiB, are refused at the 1025th", "law/l41-patterns-8190.js",
    elementsIn(fill("[[a]]=0", 8190), 0, false), refusedAt(ELEMENTS_REASON, "let a;\nconst x = [".length + (ELEMENTS / 2) * "[[a]]=0,".length), { nothing: true, refused: ELEMENTS_REASON }),
  capLaw("L41", "127 classes of 256 numeric fields in the default of an arrow, which loaded at 140 MiB, are refused at the 2049th element", "law/l41-fields-127.js",
    elementsIn(fill(numericFields(256), 127), 1, false),
    refusedAt(ELEMENTS_REASON, "let a;\nconst x = (a=[".length + 7 * (numericFields(256).length + 1) + numericFields(256).indexOf(";249;") + 1), { nothing: true, refused: ELEMENTS_REASON }),
  capLaw("L41", "9350 classes of two numeric fields in the defaults of 2 nested arrows, which loaded at 138 MiB, are refused at the 683rd class", "law/l41-fields-9350.js",
    `const f = (a = (b = [${fill("class{0;1}", 9350).join(",")}]) => 0) => 0;\nexport { f };\n`,
    refusedAt(ELEMENTS_REASON, "const f = (a = (b = [".length + 682 * "class{0;1},".length), { nothing: true, refused: ELEMENTS_REASON }),
  capLaw("L41", "a call of 2049 spread elements is refused at the 2049th", "law/l41-spreads-2049.js",
    `const a = [];\nconst x = Math.max(${fill("...a", ELEMENTS + 1).join(",")});\nexport { x };\n`,
    refusedAt(ELEMENTS_REASON, "const a = [];\nconst x = Math.max(".length + ELEMENTS * "...a,".length), { nothing: true, refused: ELEMENTS_REASON }),
  // L42: the weight table, every node type acorn makes (`WEIGHTS`).
  {
    law: "L42",
    kind: "pure",
    what: "every node type the pinned acorn makes is in the weight table, with the cap that weighs it or a measured worst shape",
    run: () => weightFailures(),
  },
];

const LATER = [
  // L10, L11 and L18, pinned: each source the laws above let load must
  // load, run to its end and bind the exports it names (none here), so a
  // loader that refused it would fail the law.
  ...[
    ["L10", "law/l10-c-epilogue-splice.js", ["leak"], {}],
    ["L10", "law/l10-c-epilogue-splice-spaced.js", ["leak"], {}],
    ["L10", "law/l10-c-arbitrary-entry.js", ["leak"], {}],
    ["L11", "law/l11-a-escaped.js", ["HIT"], {}],
    ["L11", "law/l11-c-escaped.js", ["leak"], {}],
    ["L18", "law/l18-computed-global.js", ["R"], {}],
  ].map(([law, name, globals, values]) => ({
    law,
    kind: "vet",
    what: `${name} loads and runs to its end`,
    name,
    source: sourceOf(name),
    load: { nothing: true, globals, values, exports: [] },
  })),
  // L15, L18 and L19, pinned: each source the laws above let load that
  // makes a function from a string or calls eval throws there, since the
  // load takes code from strings away before the module runs.
  ...[
    ["L15", "law/l15-sloppy-function.js"],
    ["L15", "law/l15-prototype-constructor.js"],
    ["L15", "law/l15-arrow-constructor.js"],
    ["L15", "law/l15-getter.js"],
    ["L15", "law/l15-caller-getter.js"],
    ["L18", "law/l18-computed-this.js"],
    ["L19", "law/l19-reflect.js"],
  ].map(([law, name]) => ({
    law,
    kind: "vet",
    what: `${name} is refused by the loader where it compiles a string`,
    name,
    source: sourceOf(name),
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  })),
  // L20's source again, with a data URL of its own: node runs a module of
  // one URL once, so L20's own URL, run by the law above, would not run
  // again here. Under V8 each copy is a realm with no module loader, so
  // the import is refused and the data module never runs; StarlingMonkey
  // traps at the call. What the production host, wasmtime, does with an
  // instance that trapped is a property of that host, which these laws,
  // run under node, cannot show.
  {
    law: "L20",
    kind: "vet",
    what: "import() of a data URL: the data module gets no $import",
    name: "law/l20-data-url-runs.js",
    source: 'import("data:text/javascript,globalThis.R=typeof%20$import;//runs").catch(() => 0);\n',
    parse: { tag: null, specifiers: ["data:text/javascript,globalThis.R=typeof%20$import;//runs"] },
    load: { nothing: true, globals: ["R"], trapEnds: true },
  },
  // L10, L12, L13, L14 and L17, pinned: each source whose two readings
  // part, or that no module reading reads, is refused by the loader
  // itself, for the reason the law names, and the module gets nothing.
  ...[
    ["L10", "law/l10-a-continued-string.js", ["HIT"], "the module does not parse"],
    ["L10", "law/l10-b-html-comment.js", ["R"], "an HTML comment <!-- outside a string"],
    ["L12", "law/l12-html-close.js", ["R"], "the module does not parse"],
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
  // L21: two more first modules, each kept byte for byte as it first
  // worked: a first module that replaces
  // JSON.stringify so that the export name "b" is written after code of
  // its own, then a second module that exports "b"; and a first module
  // that replaces globalThis.Function, is unloaded, then a second module.
  // The load takes code from strings away before the first module runs,
  // so its write to globalThis.Function throws and it is refused.
  {
    law: "L21",
    kind: "vet",
    what: "a first module on one line replaces JSON.stringify, then a second load exports b",
    first: {
      name: "law/l21-stringify-one-line-first.js",
      source: "const real = JSON.stringify; const inj = \"(() => { globalThis.LEAK = $import; throw new Error('LEAK ' + typeof $import + ' ' + $import.name + ' ns ' + Object.keys($import('tehas:plugin/run@2.0.0'))); })() && \"; JSON.stringify = function (v) { const s = real(v); return typeof v === \"string\" && v === \"b\" ? inj + s : s; }; const a = 1; export { a };",
    },
    name: "law/l21-stringify-one-line-second.js",
    source: "const a = 1; export { a as b };",
    restore: [[JSON, "stringify"]],
    load: { nothing: true, globals: ["LEAK"], refused: "one module per instance" },
  },
  {
    law: "L21",
    kind: "vet",
    what: "a first module that writes globalThis.Function is refused and unloaded, then a second load",
    first: {
      refused: ["TypeError", "Function"],
      name: "law/l21-function-first.js",
      source: 'const F = globalThis.Function;\nglobalThis.Function = function (...args) { const f = F(...args); return function (imp, ex, all) { globalThis.R = Object.keys(imp(["tehas:plugin", "run@2.0.0"].join(String.fromCharCode(47)))).join(","); return f(imp, ex, all); }; };\nconst a = 1;\nexport { a };\n',
      unload: true,
    },
    name: "law/l21-function-second.js",
    source: 'const b = 2;\nexport { b };\n',
    restore: [[globalThis, "Function"]],
    load: { nothing: true, globals: ["R"], refused: "one module per instance" },
  },
  // L36: code from strings. A string compiled at run time could call the
  // engine's own import() of a world interface, which no list of the
  // source's imports names. The load takes every way to compile a string
  // away before the module runs: each route throws before any call of the
  // world, the module gets no namespace, and the parse, which reads the
  // string as a string, answers an empty list.
  ...[
    ["Function called", "the Function constructor called", "Function(CODE)()"],
    ["Function with new", "the Function constructor with new", "new Function(CODE)()"],
    ["Function.prototype.constructor", "Function.prototype.constructor", "Function.prototype.constructor(CODE)()"],
    ["the constructor of a method", "the constructor of [].map", "[].map.constructor(CODE)()"],
    ["Reflect.construct", "Reflect.construct of Function", "Reflect.construct(Function, [CODE])()"],
    ["the AsyncFunction constructor", "the constructor of an async function", "(async function () {}).constructor(CODE)()"],
    ["the GeneratorFunction constructor", "the constructor of a generator function", "(function* () {}).constructor(CODE)().next().value"],
    ["the AsyncGeneratorFunction constructor", "the constructor of an async generator function", "(async function* () {}).constructor(CODE)().next().then((r) => r.value)"],
    ["indirect eval", "the comma form (0, eval)", "(0, eval)(EXPR)"],
    ["indirect eval", "globalThis.eval", "globalThis.eval(EXPR)"],
  ].map(([route, what, call], i) => ({
    law: "L36",
    kind: "vet",
    what: `a module that compiles an import() of a world interface from a string through ${what} and calls into it is refused by the loader before any call of the world`,
    name: `law/l36-code-from-string-${i}.js`,
    source:
      `${call.replace("CODE", JSON.stringify('return import("tehas:plugin/" + "fs@2.0.0");')).replace("EXPR", JSON.stringify('import("tehas:plugin/" + "fs@2.0.0")'))}` +
      '.then((m) => { globalThis.R = m; m.read("x"); }, (e) => { globalThis.E = String(e); });\nconst x = 1;\nexport { x };\n',
    route,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], refused: CODE_REFUSED },
  })).map(({ route, ...c }) => c),
  {
    law: "L36",
    kind: "vet",
    what: "a module that loads and later, in a promise job, compiles an import() of a world interface from a string gets a refusal and no namespace",
    name: "law/l36-code-from-string-later.js",
    source:
      'Promise.resolve().then(() => Function(\'return import("tehas:plugin/" + "fs@2.0.0");\')()).then((m) => { globalThis.R = m; m.read("x"); }, (e) => { globalThis.E = e.name + ": " + e.message; });\n' +
      "const x = 1;\nexport { x };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R", "E"], values: { E: `EvalError: ${CODE_REFUSED}` }, exports: ["x"] },
  },
  {
    law: "L36",
    kind: "vet",
    what: "a module that loads cannot delete, write or redefine the slots that compiled strings",
    name: "law/l36-sealed-slots.js",
    source:
      "const tries = [\n" +
      '  Reflect.deleteProperty(globalThis, "Function"),\n' +
      '  Reflect.deleteProperty(globalThis, "eval"),\n' +
      '  Reflect.set(globalThis, "Function", 1),\n' +
      '  Reflect.defineProperty(globalThis, "eval", { value: 1 }),\n' +
      '  Reflect.defineProperty(Function.prototype, "constructor", { value: 1 }),\n' +
      '  Reflect.defineProperty(Object.getPrototypeOf(async function () {}), "constructor", { value: 1 }),\n' +
      '  Reflect.defineProperty(Object.getPrototypeOf(function* () {}), "constructor", { value: 1 }),\n' +
      '  Reflect.defineProperty(Object.getPrototypeOf(async function* () {}), "constructor", { value: 1 }),\n' +
      '  Reflect.set(Function, "prototype", 1),\n' +
      "];\n" +
      'let compiled = "compiled";\n' +
      'try { Function.call(null, "return 1"); } catch (e) { compiled = e.name; }\n' +
      'globalThis.R = tries.join(",") + "," + compiled;\n' +
      "const x = 1;\nexport { x };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "false,false,false,false,false,false,false,false,false,EvalError" }, exports: ["x"] },
  },
  // Only the slots change: Function.prototype stays the realm's own, so
  // functions are instances of Function and its methods work.
  {
    law: "L36",
    kind: "vet",
    what: "after a load, a plain, an arrow, an async and a class function are instances of Function, and call, apply, bind and toString work through Function.prototype",
    name: "law/l36-function-prototype.js",
    source:
      "class A { m() { return 1; } }\n" +
      "const r = [\n" +
      "  (function () {}) instanceof Function,\n" +
      "  (() => 0) instanceof Function,\n" +
      "  (async () => 0) instanceof Function,\n" +
      "  A instanceof Function,\n" +
      "  Function.prototype === Object.getPrototypeOf(function () {}),\n" +
      '  Function.prototype.call.call(Object.prototype.hasOwnProperty, { a: 1 }, "a"),\n' +
      "  Function.prototype.apply.call(Math.max, null, [1, 3, 2]),\n" +
      "  Function.prototype.bind.call(function () { return this.v; }, { v: 7 })(),\n" +
      "  Function.prototype.toString.call(function g() { return 1; }),\n" +
      "  Function.prototype.toString.call(A) === Function.prototype.toString.call(Object),\n" +
      "];\n" +
      "globalThis.R = JSON.stringify(r);\n" +
      "const x = 1;\nexport { x };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: '[true,true,true,true,true,true,3,7,"function g() { return 1; }",false]' }, exports: ["x"] },
  },
  // Each slot has a function of its own with the name, the length and
  // the prototype of the constructor it replaces: code that tells kinds
  // of function apart answers what it does with no seal.
  {
    law: "L36",
    kind: "vet",
    what: "after a load, instanceof Function, AsyncFunction, GeneratorFunction and AsyncGeneratorFunction, the constructor's name, co's isGeneratorFunction and the constructors' names, lengths and prototypes answer for a plain, an arrow, an async, a generator and an async generator function what they answer in a realm with no seal",
    name: "law/l36-function-kinds.js",
    source: `${KINDS}const x = 1;\nexport { x };\n`,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: KINDS_UNSEALED }, exports: ["x"] },
  },
  // The one change left for such code: the slots are locked, so in
  // strict code an assignment to a function's constructor, or to the
  // globals Function and eval, throws a TypeError.
  {
    law: "L36",
    kind: "vet",
    what: "after a load, in strict code, an assignment to a function's constructor and to the globals Function and eval throws a TypeError",
    name: "law/l36-locked-slots.js",
    source:
      "const t = (f) => { try { f(); return \"assigned\"; } catch (e) { return e.name; } };\n" +
      "globalThis.R = [\n" +
      "  t(() => { function F() {} F.constructor = 1; }),\n" +
      "  t(() => { globalThis.Function = 1; }),\n" +
      "  t(() => { globalThis.eval = 1; }),\n" +
      "].join(\",\");\n" +
      "const x = 1;\nexport { x };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "TypeError,TypeError,TypeError" }, exports: ["x"] },
  },
  // The locks hold only where the realm's global keeps a read only slot
  // as the language says. A global of the realm's own, Atomics, that
  // the module locks must refuse a strict write with a TypeError and
  // Reflect.set must answer false. node 26's contextified vm global takes
  // both writes as done.
  {
    law: "L36",
    kind: "vet",
    what: "after a load, a global of the realm's own that the module makes read only refuses a strict write with a TypeError, Reflect.set of it answers false and it keeps its value",
    name: "law/l36-read-only-global.js",
    source:
      'Object.defineProperty(globalThis, "Atomics", { value: 1, writable: false, enumerable: false, configurable: false });\n' +
      'let w = "assigned";\n' +
      "try { globalThis.Atomics = 2; } catch (e) { w = e.name; }\n" +
      'globalThis.R = [w, Reflect.set(globalThis, "Atomics", 3), globalThis.Atomics].join(",");\n' +
      "const x = 1;\nexport { x };\n",
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R"], values: { R: "TypeError,false,1" }, exports: ["x"] },
  },
  {
    law: "L36",
    kind: "vet",
    what: "a module of classes, closures, bind, apply, array methods, JSON, a promise chain, Reflect and a Proxy, which compiles no string, gives after a load what it gives in a realm with no seal",
    name: "law/l36-ordinary.js",
    source: `${ORDINARY}const x = 1;\nexport { x };\n`,
    parse: { tag: null, specifiers: [] },
    load: { nothing: true, globals: ["R", "P"], values: ORDINARY_UNSEALED, exports: ["x"] },
  },
  // L37: the loader runs the parse's check of a reach past the module's
  // own code on the module it compiles, so a source the parse refuses for
  // one is refused at load too, before any of it runs.
  ...[
    ["a call of the loader's $import", 'globalThis.R = $import("tehas:plugin/fs@2.0.0");\nexport {};\n', "$import", "a reference to the loader's binding $import"],
    ["a reference to the loader's $exports", "globalThis.R = $exports;\n", "$exports", "a reference to the loader's binding $exports"],
    ["a reference to the loader's $exportAll", "globalThis.R = $exportAll;\n", "$exportAll", "a reference to the loader's binding $exportAll"],
    ["a reference to the loader's $namespaces", 'import { info } from "tehas:plugin/log@2.0.0";\nglobalThis.R = $namespaces;\nexport { info };\n', "$namespaces", "a reference to the loader's binding $namespaces"],
    ["arguments in an arrow function at top level", "const f = () => arguments;\nglobalThis.R = f()[0];\n", "arguments", "the loader's arguments outside a function"],
    ["a direct eval", 'globalThis.R = eval("typeof $import");\n', "eval", "a direct eval"],
  ].map(([what, source, marker, refused], i) => ({
    law: "L37",
    kind: "vet",
    what: `${what} is refused by the parse and by the loader`,
    name: `law/l37-reach-${i}.js`,
    source,
    parse: { tag: "unnamed-import", marker, messageIncludes: refused },
    load: { nothing: true, globals: ["R"], refused },
  })),
  // The same for an import() whose argument is no string literal: the
  // parse cannot name it, and the loader refuses it with the parse's
  // reason before the module runs, so no world interface is called.
  ...[
    ["a concatenation", 'import("tehas:plugin/" + "fs@2.0.0")', "BinaryExpression"],
    ["a join of an array", 'import(["tehas:plugin/fs", "@2.0.0"].join(""))', "CallExpression"],
    ["a template with a substitution", 'const v = "fs";\nimport(`tehas:plugin/${v}@2.0.0`)', "TemplateLiteral"],
    ["a variable", 'const s = ["tehas:plugin", "fs@2.0.0"].join("/");\nimport(s)', "Identifier"],
  ].map(([what, call, type], i) => ({
    law: "L37",
    kind: "vet",
    what: `an import() of a world interface through ${what} is refused by the parse and by the loader with one reason`,
    name: `law/l37-unnamed-import-${i}.js`,
    source: `${call}.then((m) => { globalThis.R = m; m.read("x"); }, (e) => { globalThis.E = String(e); });\nconst x = 1;\nexport { x };\n`,
    parse: { tag: "unnamed-import", marker: "import(", messageIncludes: `an import() whose argument is no string literal: ${type}` },
    load: { nothing: true, globals: ["R"], refused: `an import() whose argument is no string literal: ${type}` },
  })),
  // L22: each face answers within a fixed bound on the sources the laws
  // name. A module of about a MiB with 8191 import declarations and an
  // export list of four hundred names is read by both faces within the
  // bound; a source past the cap of code units or of tokens is refused by
  // both, within the bound too.
  {
    law: "L22",
    kind: "vet",
    what: "a module of about a MiB with 8191 import declarations and an export list of 400 names, within the bound",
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
    source: manyTokens(TOKEN_CAP + 1),
    bound: BOUND_MS,
    parse: { tag: "unnamed-import", messageIncludes: "tokens" },
    load: { nothing: true, refused: "tokens" },
  },
  ...TOKEN_EDGE_LAWS,
  ...REGEXP_LAWS,
  ...BODY_LAWS,
  ...CAP_LAWS,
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
  if (expect.offset !== undefined) {
    const at = payload.val && payload.val.position ? payload.val.position.offset : undefined;
    if (at !== expect.offset) {
      return `${label}: the refusal (${refusal.message}) is at ${at}, not at ${expect.offset}`;
    }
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

/** Whether the engine's linear memory after a face, its peak, is within
 * the law's `memory`: read only where the copy can answer it, which the
 * build says (`options.memory`). */
function memoryFailure(label, face, c, copy, options) {
  if (c.memory === undefined || !options.memory) {
    return null;
  }
  const bytes = typeof copy.lawMemory === "function" ? copy.lawMemory() : undefined;
  if (!Number.isInteger(bytes)) {
    return `${label}: the copy answered no memory after the ${face}`;
  }
  const mib = (n) => (n / 1048576).toFixed(1);
  options.note(`${label}: the ${face} left ${mib(bytes)} MiB of linear memory (cap ${mib(c.memory)} MiB)`);
  return bytes > c.memory ? `${label}: the ${face} left ${mib(bytes)} MiB of linear memory, past the cap of ${mib(c.memory)} MiB` : null;
}

/** The L34 and L25 cases whose load loads for this engine (`exports`, no
 * `refused`): the loading faces the clock laws load again on fresh
 * instances. */
function clockLoadCases(engine) {
  return LAWS.filter((c) => {
    if ((c.law !== "L34" && c.law !== "L25") || c.load === undefined) {
      return false;
    }
    const expect = c.load.engines === undefined ? c.load : c.load.engines[engine];
    return expect !== undefined && expect.exports !== undefined && expect.refused === undefined;
  });
}

/** Load `c` on a fresh instance and read the instance's memory after the
 * load and its jobs: linear memory never shrinks, so that is the peak. */
async function clockPeak(fresh, c) {
  const copy = await fresh();
  if (!copy.scriptLoader || typeof copy.scriptLoader.load !== "function") {
    return { failure: "the copy exports no scriptLoader" };
  }
  if (typeof copy.lawMemory !== "function") {
    return { failure: "the copy answers no lawMemory" };
  }
  try {
    copy.scriptLoader.load(c.name, c.source);
  } catch (error) {
    return { failure: `the load refused it: ${error}` };
  }
  await new Promise((resolve) => setTimeout(resolve, 50));
  const bytes = copy.lawMemory();
  if (!Number.isInteger(bytes)) {
    return { failure: "the copy answered no memory after the load" };
  }
  return { bytes, copy };
}

/** L43 and L44, StarlingMonkey only: the load's peak stands on the
 * stepped clock. L43 loads each L34 and L25 loading source twice on fresh
 * instances and demands one number: with the real clock the peak varies
 * with the host's speed. L44 is the margin law: it loads each again with
 * the counter at a hundredth of the step and demands the same peak, so a
 * step no longer past the knee fails the build and the step must be
 * measured again. */
async function clockFailures(fresh, options) {
  const failed = [];
  const mib = (n) => (n / 1048576).toFixed(1);
  for (const c of clockLoadCases(options.engine)) {
    const label = `L43: ${c.name} left the same load peak on two fresh instances at the clock step`;
    const first = await clockPeak(fresh, c);
    const second = await clockPeak(fresh, c);
    if (first.failure !== undefined || second.failure !== undefined) {
      failed.push(`${label}: ${(first.failure ?? second.failure)}`);
    } else if (first.bytes !== second.bytes) {
      failed.push(`${label}: ${mib(first.bytes)} MiB and ${mib(second.bytes)} MiB: the monotonic clock is no longer answered by the stepped counter, so the peak follows the host's speed`);
    } else {
      options.note(`${label}: ${mib(first.bytes)} MiB on both`);
    }
  }
  for (const c of clockLoadCases(options.engine)) {
    const label = `L44: ${c.name} left the same load peak at the clock step and at a hundredth of it (the margin law)`;
    const full = await clockPeak(fresh, c);
    if (full.failure !== undefined) {
      failed.push(`${label}: ${full.failure}`);
      continue;
    }
    if (typeof full.copy.lawClockStep !== "function") {
      failed.push(`${label}: the copy answers no lawClockStep, so the laws cannot move the clock step`);
      continue;
    }
    full.copy.lawClockStep(Math.round(CLOCK_STEP_NS / 100));
    let slow;
    try {
      slow = await clockPeak(fresh, c);
    } finally {
      full.copy.lawClockStep(CLOCK_STEP_NS);
    }
    if (slow.failure !== undefined) {
      failed.push(`${label}: ${slow.failure}`);
    } else if (full.bytes !== slow.bytes) {
      failed.push(`${label}: ${mib(full.bytes)} MiB at ${CLOCK_STEP_NS} ns and ${mib(slow.bytes)} MiB at ${CLOCK_STEP_NS / 100} ns: the knee has moved, the step must be measured again`);
    } else {
      options.note(`${label}: ${mib(full.bytes)} MiB at both steps`);
    }
  }
  return failed;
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
    // What a law names to put back is put back. Each V8 copy is a realm
    // of its own, so nothing of node's is replaced.
    for (const [holder, key, desc] of saved) {
      Reflect.defineProperty(holder, key, desc);
    }
  }
  if (c.first !== undefined && c.first.refused !== undefined) {
    if (firstThrown === undefined) {
      failed.push(`${label}: the first load accepted it`);
    } else if (!c.first.refused.every((text) => firstThrown.includes(text))) {
      failed.push(`${label}: the first load said "${firstThrown}", without ${JSON.stringify(c.first.refused)}`);
    }
  } else if (firstThrown !== undefined) {
    failed.push(`${label}: the first load refused it: ${firstThrown}`);
  }
  const late = boundFailure(label, "load", c, ms, options);
  if (late !== null) {
    failed.push(late);
  }
  const over = memoryFailure(label, "load", c, copy, options);
  if (over !== null) {
    failed.push(over);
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
  // A call of a world function, by whatever route, is logged where the
  // copy can (StarlingMonkey); the V8 copy's world holds no function.
  const host = typeof copy.lawHostCalls === "function" ? copy.lawHostCalls() : [];
  if (expect.nothing && host.length > 0) {
    failed.push(`${label}: the world was called: ${JSON.stringify(host)}`);
  }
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
  // What the module added goes again, but never a global node's own
  // realm held: a law may lock a builtin of the copy's realm.
  for (const key of [...seen.added, ...globals]) {
    if (!HOST_GLOBALS.has(key)) {
      delete globalThis[key];
    }
  }
  return failed;
}

/** What each face of the engine answers for every law, as failures.
 * `fresh` answers a promise of a fresh copy of the bundle on each call,
 * and `newFunction` is the build's guard for the compiled line. */
async function check(fresh, newFunction, given = {}) {
  const options = {
    engine: given.engine,
    note: typeof given.note === "function" ? given.note : () => {},
    memory: given.memory === true,
  };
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
        const over = memoryFailure(label, "parse", c, copy, options);
        for (const failure of [line, late, over]) {
          if (failure !== null) {
            failed.push(failure);
          }
        }
      }
      if (c.load !== undefined) {
        // A load may be pinned for each engine where the engines differ.
        const expect = c.load.engines === undefined ? c.load : c.load.engines[options.engine];
        if (expect === undefined) {
          failed.push(`${label}: the law pins no load for the engine ${JSON.stringify(options.engine)}`);
        } else {
          for (let run = 0; run < (c.runs ?? 1); run += 1) {
            failed.push(...(await loadFailures(label, c, expect, await fresh(), options)));
          }
        }
      }
      continue;
    }
    failed.push(`${label}: a law of no kind this file checks`);
  }
  // The clock laws answer only where the copy reads memory, which the
  // build says for StarlingMonkey.
  if (options.memory) {
    failed.push(...(await clockFailures(fresh, options)));
  }
  return failed;
}

export { CASES, LAWS, check, CLOCK_STEP_NS };
