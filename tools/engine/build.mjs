// Builds the plugin engine: StarlingMonkey through componentize-js, one
// component for the `engine` world of api/engine (operator spec, part 1).
// The world stands in `plugin`'s place, api/wit: it keeps the plugin's
// imports and the driver export the engine forwards to whichever plugin's
// JavaScript is loaded as text at run time, and adds `tehas:engine/parse`,
// which the engine answers itself: the operator's parse of one file's text
// without running any of it (the vetting of part 3, "Parse"). It is what
// `jco componentize --script-only --wit api/wit --world-name plugin
// --disable stdio http fetch-event --enable random clocks` writes as its
// engine, with six changes: the engine's bootstrap does not import the
// `types` interface, which holds only types (componentize-js makes no
// module for an interface with no functions, so jco's bootstrap, which
// imports every interface of the world, stops at its first line; a script
// gets an empty namespace for `types`, which is all the interface holds at
// run time); jco's parse export, which would forward to the loaded script,
// is replaced by the engine's own; jco's `load` is guarded so that the
// parse refuses once any script has been loaded on the instance, and so
// that a second load is refused, one module per instance (a loaded
// script shares the engine's realm and could change what the parser uses,
// so the parse answers only where none was ever loaded, and the operator
// instantiates one engine per vet); the line `load` compiles a script with
// is replaced, so that the body it compiles is no longer jco's textual
// rewrite of the module but one the engine writes from acorn's tree of the
// module (below), and so that the body is read strictly, the way a module
// is read, which stops a script walking from a function it defines to the
// loader's frame through its caller; the line `load` evaluates that body
// with is replaced, so that the loader itself binds the export pairs the
// body answers; and the ECMAScript parser it parses with, the npm package
// acorn (MIT, its dist/acorn.mjs, the version package-lock.json pins), is
// read from the tree beside this file and bundled into the bootstrap.
// acorn builds a syntax tree from the source and runs none of it;
// StarlingMonkey exposes no primitive that compiles a module without
// evaluating one, so its own loader is no such answer. The parse names
// every import it can and refuses with the unnamed-import error the ones
// it cannot, so an answer is never silently short. In module form it
// refuses too a source that can reach the loader's own bindings, by name,
// by `arguments` outside a function, or by a direct eval: such a source
// could call the host with the loader's import, and no list of its
// imports is an answer. The loader refuses the same reaches. Before it
// compiles the module, the loader takes code generation from strings out
// of the realm (`$sealCodeFromStrings`), so no string the parse read as
// a string becomes code that calls the engine's own import().
//
// One reading. The loader evaluates a module as a function body, in the
// script goal, while the parse reads it in the module goal. So the parse
// and the loader share one reading of the module: acorn's tree of it in
// the module goal. The loader writes the body's prelude from the tree's
// leading import declarations and the export bindings from its one
// trailing export list, each name a plain identifier or a plain string,
// written as a validated identifier or a JSON string, never pasted from
// the source; the code between them is the source's own text. A module of
// any other shape does not load. Both faces refuse a module where the two
// goals could part: an HTML comment between its tokens, `<!--` anywhere
// or `-->` with no token before it on its line, outside a string, a
// template, a regular expression literal or a comment, an import or
// export name that is not plain, and any module whose text acorn reads in
// the script goal, as the loader's body, into other tokens, comments or
// syntax nodes than in the module goal. What that proves rests on acorn
// reading the text as the engine does; the laws below check it in
// StarlingMonkey itself. Both faces read at most a MiB of a source and
// 65536 of its tokens and comments, the end counted as one. Before acorn
// reads a regular expression literal they refuse one that names a group
// twice or more than 64 groups, or holds the flags i and v, and a source
// past 131072 code units of regular expression text or 64 property
// escapes under u or v. They refuse statements nested past 64, classes
// past 32, expressions nested past what StarlingMonkey compiles, a
// number literal past 1024 code units, more than 2048 classes, class
// elements, array pattern elements and spread or rest elements, and a
// hashbang line, and write a
// loader body that grows with the module and no faster. The laws time each face
// on the sources they name, each cap at the full size it admits, within a
// fixed bound; acorn's own reading is not proven linear on every source.
//
// .github/workflows/engine.yml runs it from this directory, after
// `npm ci --ignore-scripts` of the tree beside it, and then removes standard
// input and output with WASI-Virt and checks the imports that are left
// (`xtask engine-check`). Nothing here reaches the network.
//
// Usage: node build.mjs <wit dir> <engine wit> <out dir>
// The wit dir holds the plugin world's package, the engine wit is
// api/engine/engine.wit, and the out dir is written: engine.wasm, and
// engine.wit and engine.js, the world and the bootstrap it was built from,
// and <out dir>/wit, the world's WIT with the plugin package it names
// taken into it as a dependency.
// Exit: 0 built; 1 the build failed, or jco's bootstrap or the bundled
// parser was no longer the one this file changes, or a law of
// tools/engine/laws.mjs failed; 64 usage.
import { createWorld, transpileBytes } from "@bytecodealliance/jco-transpile";
import { componentize } from "@bytecodealliance/componentize-js";
import { _addPreopen, preopens } from "@bytecodealliance/preview2-shim/filesystem";
import { copyFile, mkdir, mkdtemp, readFile, readdir, rm, symlink, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import vm from "node:vm";
import { check, CLOCK_STEP_NS } from "./laws.mjs";

const WORLD = "engine";
const TYPES = /^import \* as (\$import\d+) from "tehas:plugin\/types@[^"]+";$/m;
// The parse export jco generates: a forward to the loaded script. The parse
// must not stand or fall with what the operator loaded, and a plugin must
// not reach it, so the engine answers it itself and this file replaces the
// block. jco names the WIT's kebab-case export in camel case.
const PARSE =
  /^\/\/ tehas:engine\/parse@\d+\.\d+\.\d+\nconst \$export\d+ = \{\n  "parseFile"\(\.\.\.args\) \{\n    return \$lookup\(\["parse", "parseFile"\]\)\(\.\.\.args\);\n  \},\n\};\nexport \{ \$export\d+ as parse \};$/gm;
const PARSE_NATIVE = `// tehas:engine/parse@0.1.0: the engine's own answer, not a forward to
// the loaded script. The operator is the only one who calls it.
const $exportParse = {
  "parseFile"(name, source, form) {
    return $parseFile(name, source, form);
  },
};
export { $exportParse as parse };`;
// jco's `load`: the one way a script enters the engine, and the one thing
// that can reach the builtins the parser stands on. The parse answers only
// on an instance where it was never called, so the guard sets a flag at the
// very first line of load, before the script is compiled or evaluated: a
// load that later failed or unloaded still refuses the parse. The loader
// itself loads one module per instance: a second call of load is refused
// before anything else runs. A script that loaded shares the engine's
// realm and can replace what the loader builds a module's body with
// (`JSON.stringify`, the methods of strings and arrays, and every builtin
// acorn calls through a prototype, which no capture taken at the start can
// cover), so only the first load, which runs before any script did, reads
// a realm no script changed. Matched exactly, and found exactly once, as
// the parse forward is.
const LOAD =
  /^const \$scriptLoader = \{\n  load\(name, source\) \{\n    let evaluate;\n/m;
const LOAD_GUARDED = `let $everLoaded = false;
const $scriptLoader = {
  load(name, source) {
    if ($everLoaded) {
      throw "the engine loads one module per instance, and load was already called on this one: a second script is never compiled here";
    }
    $everLoaded = true;
    $sealCodeFromStrings();
    let evaluate;
`;
// The line `load` compiles a script with. The three names it hands over
// are the loader's own bindings, so the body must be read strictly (the
// law L6 of tools/engine/laws.mjs), and the line itself must be the one
// jco writes: matched exactly, and found exactly once, as the load above
// is.
const NEW_FUNCTION =
  /^ {6}evaluate = new Function\("\$import", "\$exports", "\$exportAll", \$rewrite\(source\)\);$/m;
// The same call over the body the engine writes from acorn's tree of the
// module (the bundle's `$loaderBody`), which begins with the directive, so
// the script is read the way a module is read: `g.caller` of a function
// the script defines then throws instead of naming the loader's function,
// whose first argument is `$import`. jco's `$rewrite` decides nothing the
// loader compiles. The Function constructor is the one the engine took
// when it started: by now the load has taken it away from the realm
// (the bundle's `$sealCodeFromStrings`).
const NEW_FUNCTION_STRICT = `      evaluate = new $Function("$import", "$exports", "$exportAll", $loaderBody(source));`;
// The line `load` evaluates the compiled script with. The body ends in a
// return of [name, getter] pairs, one per entry of the module's export
// list, and the loader binds them on the exports object itself (the
// bundle's `$bindExports`), with intrinsics it took when the engine
// started: no name the module could shadow or replace is called with the
// exports object. Matched exactly, and found exactly once.
const EVALUATE = /^ {6}evaluate\(\$import, exports, \$exportAll\);$/m;
const EVALUATE_BOUND = "      $bindExports(exports, evaluate($import, exports, $exportAll));";
// The parse itself, bundled after the parser. What it reads of the source
// is text: the parser builds a tree from it and runs none of it, which is
// the whole reason the operator asks the engine and not a hand-written
// reader. Specifiers are recorded, not resolved: the import rules of the
// vetting check them later, in the operator.
const PARSE_IMPL = `
// The node types whose \`source\` is a file the source names outright.
const $STATIC = new Set([
  "ImportDeclaration",
  "ExportNamedDeclaration",
  "ExportAllDeclaration",
]);

/** Where \`node\` begins, in acorn's own count of UTF-16 code units. A
 * refusal holds only this offset until the parse answers, which turns the
 * one it answers into a line and a column: no work per refusal grows with
 * the source. */
function $offset(node) {
  return Number.isInteger(node.start) ? node.start : 0;
}

/** The specifier a dynamic import's argument names, or nothing when it
 * names none: a string literal, or a template literal without
 * expressions, whose one text is the specifier. Anything else is an
 * import the parse cannot name. */
function $named(arg) {
  if (arg === null || typeof arg !== "object") {
    return null;
  }
  if (arg.type === "Literal" && typeof arg.value === "string") {
    return arg.value;
  }
  if (
    arg.type === "TemplateLiteral" &&
    Array.isArray(arg.expressions) &&
    arg.expressions.length === 0 &&
    Array.isArray(arg.quasis) &&
    arg.quasis.length === 1 &&
    arg.quasis[0].value &&
    typeof arg.quasis[0].value.cooked === "string"
  ) {
    return arg.quasis[0].value.cooked;
  }
  return null;
}

/** Each import under \`node\` into \`out\`, each once in order, and each
 * dynamic call that names no specifier into \`unnamed\`, with its place.
 * The \`loc\` subtree is skipped: it holds positions, not code. */
function $specifiers(source, node, out, unnamed, seen = new Set()) {
  if (Array.isArray(node)) {
    for (const child of node) {
      $specifiers(source, child, out, unnamed, seen);
    }
    return;
  }
  if (node === null || typeof node !== "object") {
    return;
  }
  if (
    $STATIC.has(node.type) &&
    node.source !== null &&
    typeof node.source === "object" &&
    typeof node.source.value === "string" &&
    !seen.has(node.source.value)
  ) {
    seen.add(node.source.value);
    out.push(node.source.value);
  }
  if (node.type === "ImportExpression") {
    const named = $named(node.source);
    if (named !== null) {
      if (!seen.has(named)) {
        seen.add(named);
        out.push(named);
      }
    } else {
      unnamed.push({
        message:
          "an import() whose argument is no string literal: " +
          ((node.source && node.source.type) || "?"),
        offset: $offset(node),
      });
    }
  }
  for (const key of Object.keys(node)) {
    if (key !== "loc") {
      $specifiers(source, node[key], out, unnamed, seen);
    }
  }
}

// The names the loader hands the source as the parameters of the function
// it evaluates it in, the name of the namespaces the body it writes
// imports, and \`arguments\` of that function: a source that can reach any
// of them can call the host with the loader's own import, or reads a
// binding of the loader where the module reads a global.
const $LOADER_NAMES = new Set(["$import", "$exports", "$exportAll", "$namespaces"]);

/** Under \`node\`, into \`out\`, each place the module's source reaches
 * past its own code: a name of the loader's own bindings, \`arguments\`
 * outside a function, which is the loader function's own arguments whose
 * first entry is the import, and a direct \`eval\`, which evaluates in
 * the loader function's scope. An identifier that only names a property,
 * the tail of a member expression or the key of a property, method or
 * field when neither is computed, reads no binding and is not recorded,
 * and the \`loc\` subtree is skipped. Methods, accessors and constructors
 * are functions here: their \`arguments\` is their own. An arrow function
 * binds no \`arguments\`, so it encloses none. */
function $reaches(source, node, inFunction, out) {
  if (Array.isArray(node)) {
    for (const child of node) {
      $reaches(source, child, inFunction, out);
    }
    return;
  }
  if (node === null || typeof node !== "object") {
    return;
  }
  const type = node.type;
  if (type === "Identifier") {
    if ($LOADER_NAMES.has(node.name)) {
      out.push({
        message: "a reference to the loader's binding " + node.name,
        offset: $offset(node),
      });
    } else if (node.name === "arguments" && !inFunction) {
      out.push({
        message: "the loader's arguments outside a function",
        offset: $offset(node),
      });
    }
    return;
  }
  if (
    type === "CallExpression" &&
    node.callee !== null &&
    typeof node.callee === "object" &&
    node.callee.type === "Identifier" &&
    node.callee.name === "eval"
  ) {
    // The optional call eval?.() is an indirect eval under the language
    // and sees no parameter of the loader, but its callee is the name
    // eval all the same: the parse refuses it too, for caution, and says
    // so.
    out.push({
      message:
        node.optional === true
          ? "an optional call eval?.(), an indirect eval refused for caution"
          : "a direct eval, which sees the loader's bindings",
      offset: $offset(node),
    });
  }
  const nested =
    inFunction ||
    type === "FunctionDeclaration" ||
    type === "FunctionExpression";
  for (const key of Object.keys(node)) {
    if (
      key === "loc" ||
      (key === "property" && type === "MemberExpression" && node.computed !== true) ||
      (key === "key" &&
        node.computed !== true &&
        (type === "Property" ||
          type === "MethodDefinition" ||
          type === "PropertyDefinition"))
    ) {
      continue;
    }
    $reaches(source, node[key], nested, out);
  }
}

// The one reading of a module. The parse vets a module from acorn's tree
// of it in the module goal, and the loader compiles the same module from
// the same tree: its prelude and its export bindings are written from the
// tree's own import and export nodes, each name checked and escaped, and
// the code between them is the source's own text, which the tree read as
// whole statements. The loader evaluates that text as a function body,
// in the script goal, so the module is refused unless the script goal
// reads the text into the same tokens, comments and syntax nodes, at the
// same places, as the module goal did. The intrinsics the loader binds
// the exports with are taken here, when the engine starts, before any
// script ran.
const $defineProperty = Object.defineProperty;
const $isArray = Array.isArray;

// Code from strings. A plugin's code is the module the parse read and
// nothing else, so the first load takes from the realm every way to
// compile a string at run time before it compiles the module: the
// Function constructor and the async, generator and async generator
// function constructors, reached as a global or as the constructor of
// any function, and eval, each replaced by a function that throws, in a
// slot no script can write or redefine. Each slot gets a function of its
// own with the name and the length of the one it replaces; one that
// replaces a constructor holds that constructor's prototype, the realm's
// own, as its \`prototype\`, and inherits from the one that replaces
// Function where the constructor inherits from Function. So
// \`instanceof\` each kind of function, a function's
// \`constructor.name\`, \`Function.prototype\` and its call, apply, bind
// and toString answer what they did. What changes besides: the slots no
// longer take a write, so in strict code an assignment to a function's
// \`constructor\` throws, and toString of a function that throws gives
// its own text. Code compiled from a string could call the
// engine's own import() of a world interface, which no list of the
// source's imports names. StarlingMonkey exposes no switch for code
// generation from strings, and its timers take no string. The loader
// compiles the module with the constructor taken here, when the engine
// started.
const $Function = Function;
const $EvalError = EvalError;
const $getPrototypeOf = Object.getPrototypeOf;
const $setPrototypeOf = Object.setPrototypeOf;
const $CODE_FROM_STRING = "code compiled from a string at run time, which the engine refuses";

/** A function that throws the seal's EvalError, named \`name\`, one
 * long, inheriting from \`parent\`, and with \`prototype\` as its
 * prototype when given. With no \`prototype\` it is no constructor, as
 * eval is none. */
function $refuser(name, prototype, parent) {
  const refuse =
    prototype === null
      ? { eval(code) { throw new $EvalError($CODE_FROM_STRING); } }.eval
      : function (code) { throw new $EvalError($CODE_FROM_STRING); };
  $defineProperty(refuse, "name", { __proto__: null, value: name });
  if (prototype !== null) {
    $defineProperty(refuse, "prototype", { __proto__: null, value: prototype, writable: false, enumerable: false, configurable: false });
  }
  $setPrototypeOf(refuse, parent);
  return refuse;
}

/** Lock \`value\` into the slot \`key\` of \`object\`, for good. */
function $lock(object, key, value) {
  $defineProperty(object, key, { __proto__: null, value, writable: false, enumerable: false, configurable: false });
}

/** Take every way to compile a string from the realm, for good. */
function $sealCodeFromStrings() {
  const functionPrototype = $Function.prototype;
  const refuseFunction = $refuser("Function", functionPrototype, functionPrototype);
  const kinds = [
    ["AsyncFunction", $getPrototypeOf(async function () {})],
    ["GeneratorFunction", $getPrototypeOf(function* () {})],
    ["AsyncGeneratorFunction", $getPrototypeOf(async function* () {})],
  ];
  $lock(functionPrototype, "constructor", refuseFunction);
  for (let i = 0; i < kinds.length; i += 1) {
    $lock(kinds[i][1], "constructor", $refuser(kinds[i][0], kinds[i][1], refuseFunction));
  }
  $lock(globalThis, "Function", refuseFunction);
  $lock(globalThis, "eval", $refuser("eval", null, functionPrototype));
}
// The body the loader compiles begins with this line, so it is read
// strictly, as a module is read.
const $STRICT = '"use strict";\\n';
// A name the loader writes into code: plain ASCII, nothing escaped.
const $PLAIN_NAME = /^[A-Za-z_$][\\w$]*$/;
// What lies between a line and the next in the text the loader writes,
// and in the text the parse compares: kept where a node is blanked.
const $LINE_BREAK = /[\\n\\r\\u2028\\u2029]/;

// The most the parse and the loader read of one source: a source of more
// UTF-16 code units than $MAX_SOURCE is refused before it is read, and
// one of more tokens and comments than $MAX_TOKENS, the end of the source
// counted as one, is refused as soon as the reading passes the count. A
// regular expression literal and a number literal are one token each, and
// statements and classes nest within few tokens, so \`$Reader\` holds the
// caps below on them as acorn reads. The comparison of the two readings
// and the search for HTML comments take one pass each, with the regions
// found by a binary search.
const $MAX_SOURCE = 1048576;
const $MAX_TOKENS = 65536;
// The text the loader or the parse reads in the script goal holds the
// module's tokens and the few the loader writes for each import and each
// export name: at most eleven for each two tokens of the module, and a
// dozen more for the whole body. Its reading is counted against this
// larger cap, which the module's own cap keeps out of reach.
const $MAX_TEXT_TOKENS = 8 * $MAX_TOKENS;
// The most named groups one regular expression literal may hold. acorn
// checks a group name used twice against every earlier group of that
// name, at a cost that grows with the square of their count and of their
// depth, so no name may be used twice; a name is a plain identifier, as
// written, so that two spellings of one name cannot pass for two names.
// 64 is a choice, well above the few groups a pattern for a date, a
// version or a route names. Every \`(?<\` that no \`=\` or \`!\` follows
// counts, inside a class or after an escape too. Alternatives are not
// counted: with no name used twice their cost grows with their count and
// no faster, and a pattern of keywords holds hundreds of them; the cap on
// regular expression text bounds them.
const $MAX_REGEXP_GROUPS = 64;
// The most text of regular expression literals one reading of a source
// holds, in UTF-16 code units: each literal whole, its slashes and flags
// too, every literal, the same one as often as it stands. The token cap
// counts a literal as one token, but reading and compiling it costs with
// its length: in StarlingMonkey up to about a quarter of a millisecond a
// code unit (a named group, then Annex B's \\c atoms), about 32 seconds
// at this cap, which the laws time.
const $MAX_REGEXP_TEXT = 131072;
// The most property escapes, \\p{...} and \\P{...}, one reading holds in
// literals whose flags hold u or v. In V8 one may cost a few
// milliseconds. Every backslash before a p or a P is counted, so the
// count is never short; in a literal with neither flag \\p is the letter
// p and is not counted.
const $MAX_PROPERTY_ESCAPES = 64;
// How deep statements nest, and classes, in one source. acorn reads both
// by recursion: past a few thousand statements V8's stack runs out, and
// StarlingMonkey's reading of nested blocks or of private names through
// classes nested in computed keys grows with the square of the depth.
// Real code nests statements at most 28 deep; the laws time both caps.
// StarlingMonkey's own compile of the loader's body runs out of stack
// past 55 nested classes, and past 40 inside statements 64 deep, so
// classes stop at 32, which it compiles at the full depth of statements.
const $MAX_STATEMENT_DEPTH = 64;
const $MAX_CLASS_DEPTH = 32;
// How deep expressions nest in one source, statements and classes
// around them counted. acorn reads expressions by recursion, and so does
// StarlingMonkey's compile of the loader's body, which runs out of stack
// where acorn does not. So each level acorn reads counts while it is
// read: an assignment expression, a unary one (every operand is one), a
// binary operator other than the one of its left operand (a run of one
// operator StarlingMonkey keeps flat), each link of a chain of members,
// calls and tagged templates, a computed member and an optional link
// twice, each new and each binding pattern one; parentheses, the
// brackets of an array, of a call's arguments, of an import() or of a
// function's parameters, the braces of an object and a template's text
// $BRACKET_WEIGHT more; a function body $FUNCTION_WEIGHT; each statement
// around $STATEMENT_WEIGHT and each class $CLASS_WEIGHT. Measured in
// StarlingMonkey, at the top and in statements 62 deep, every shape its
// load failed on, by any failure (out of stack, a trap, memory past
// 128 MiB, time past 60 seconds), counts at least 342: parentheses,
// arrays, objects, templates, calls, import(), spreads, signs,
// conditionals, arrows, operators, assignments, awaits, yields, member,
// call, optional and tagged chains, new, binding and parameter patterns,
// defaults, class fields, methods and functions. Two kinds are held
// otherwise: arrows nested through the parameters of arrows, which
// failed 18 or more deep, by $MAX_ARROW_DEPTH, and a run of one binary
// operator, which counts nothing and runs the parse and the loader out
// of their own stack first. A source whose memory went past 128 MiB by
// its count of classes, class elements or array pattern elements, not
// by its nesting, is held by $MAX_ELEMENTS. The real files measured
// count at most 194.
const $MAX_EXPRESSION_DEPTH = 256;
const $BRACKET_WEIGHT = 3;
const $FUNCTION_WEIGHT = 5;
const $STATEMENT_WEIGHT = 2;
const $CLASS_WEIGHT = 5;
// How deep arrow functions nest through the parameters of arrow
// functions: an arrow is one deep, and one whose parameters, their
// defaults and patterns among them, hold an arrow n deep is n + 1 deep.
// StarlingMonkey reads an arrow's parameters twice, first as an
// expression, so each level doubles the cost of what it holds: 19 levels
// of \`(a=\` around \`0\` and as many \`)=>0\` trapped the instance, and
// 18 left 114 MiB. At 3, 16300 class expressions in the defaults left
// up to 114 MiB, at 2 up to 80, before $MAX_ELEMENTS refused them. At 2,
// within every cap, the shapes measured highest left up to 125 MiB. Real
// code nests at most 2 deep.
const $MAX_ARROW_DEPTH = 2;
// The longest number literal, in UTF-16 code units, any base, BigInt or
// not: StarlingMonkey makes a BigInt of the digits in time that grows
// with the square of their count.
const $MAX_NUMBER = 1024;
// The most one source holds of what the load's memory grows with, each
// counted as acorn reads the source, before the loader compiles it. In
// StarlingMonkey a module of about a MiB of declared names, or of
// references to them, or of short statements, left more than the 128 MiB
// the operator gives a run after its load, within the caps above; at
// these three caps the laws hold it under. Each sits over the most the
// real files measured hold: 3858 names, 17776 identifier tokens and 5241
// statements, the identifier tokens closest.
// - Declared names: each name acorn declares in a scope (each name a
//   var, let or const binds, a declared function or class, a parameter,
//   a catch parameter, an import), each name of a function or class
//   expression, and each specifier of an export list. A name declared
//   twice counts twice, and a var counts once in each scope acorn enters
//   it in, from its own block out to its function or the module: a var
//   62 blocks deep counts 63, so names times depth is bounded too.
// - Identifier tokens: the tokens acorn's tokenizer gives the parse as a
//   name or a private name, among them the keywords the parse reads as a
//   property name, as in \`.catch\`, \`.default\` or \`.in\`.
// - Statements: every node of acorn's tree that is a statement or a
//   declaration, in every scope, function bodies and blocks among them.
const $MAX_NAMES = 8192;
const $MAX_IDENTIFIERS = 18432;
const $MAX_STATEMENTS = 8192;
// The most one source holds of what costs the load more memory than the
// tokens it takes, which no cap above counts: each class, each element of
// a class (a field, a method, an accessor, a static block), each element
// of an array pattern, a hole among them, and each spread or rest
// element. In StarlingMonkey a class field cost about 5 KiB in the
// defaults of 2 nested arrows, and an element of an array pattern about
// 2.5 KiB in code that is compiled to run: within every other cap, 127
// classes of 256 numeric fields there left 189 MiB, and an array
// pattern of 65517 holes at the top 183 MiB. At this cap the shapes
// measured highest, filled with literals to the cap of tokens, left up
// to 102 MiB. The real files measured hold at most 871.
const $MAX_ELEMENTS = 2048;
// The node types each of which counts one toward $MAX_ELEMENTS where
// acorn finishes it. An array pattern counts its elements, where acorn
// finishes it or turns an array into one.
const $ELEMENT_TYPES = new Set([
  "ClassDeclaration",
  "ClassExpression",
  "MethodDefinition",
  "PropertyDefinition",
  "RestElement",
  "SpreadElement",
  "StaticBlock",
]);
// The longest body the loader writes for a module: this many times the
// module's length, plus $BODY_SLACK. A body past it is refused before
// acorn or the compiler reads it. No source within the caps above reaches
// it: the widest a module widens is an import of names of one character,
// each written as a line of 31 characters for its 2 in the module, about
// 15.5 times; an import of the 54 such names measured 14.5 times.
const $BODY_FACTOR = 32;
const $BODY_SLACK = 64;
// What a reading past a cap throws: no error acorn makes holds it.
const $CAP = Object.freeze({});

/** Where \`offset\` lies in \`source\`, as acorn counts lines and columns. */
function $positionAt(source, offset) {
  const pos = Number.isInteger(offset) && offset >= 0 && offset <= source.length ? offset : 0;
  const at = $acorn.getLineInfo(source, pos);
  return { line: at.line, column: at.column, offset: pos };
}

/** A refusal of the module at \`offset\`: the unnamed-import error, whose
 * line and column the parse adds to the one it answers. */
function $refusal(source, offset, message) {
  return { message, offset: Number.isInteger(offset) ? offset : 0 };
}

/** The cap a reading passed at \`offset\`, thrown. */
function $capped(offset, message) {
  return { cap: $CAP, offset, message };
}

/** Whether \`error\` is a cap a reading passed. */
function $isCap(error) {
  return error !== null && typeof error === "object" && error.cap === $CAP;
}

// What acorn says where its reading runs out of stack, and what the parse
// and the loader say for it.
const $STACK_MESSAGE = "Not enough stack space to parse input";
const $PAST_STACK = "a source nested past the stack the parse and the loader read with";

/** Whether \`error\` is acorn's own guard against running out of stack. */
function $pastStack(error) {
  return error !== null && typeof error === "object" && typeof error.message === "string" && error.message.startsWith($STACK_MESSAGE);
}

/** Refuse a source longer than the parse reads, before it is read. */
function $checkLength(source) {
  if (source.length > $MAX_SOURCE) {
    throw $capped($MAX_SOURCE, "a source of more than " + $MAX_SOURCE + " UTF-16 code units, past what the parse and the loader read");
  }
}

/** acorn's onToken and onComment for a reading that counts its tokens and
 * comments and stops past \`cap\`: each one is then handed to \`token\` or
 * \`comment\`, when given. */
function $counted(cap, token, comment) {
  let count = 0;
  const step = (start) => {
    count += 1;
    if (count > cap) {
      throw $capped(start, "a source of more than " + cap + " tokens and comments, past what the parse and the loader read");
    }
  };
  return {
    onToken(t) {
      step(t.start);
      if (token) {
        token(t);
      }
    },
    onComment(block, value, start, end) {
      step(start);
      if (comment) {
        comment({ type: block ? "Block" : "Line", value, start, end });
      }
    },
  };
}

/** Refuse the pattern of a regular expression literal that begins at
 * \`start\` before acorn reads it: one that names a group twice, names one
 * with anything but a plain identifier, or holds more than
 * \`$MAX_REGEXP_GROUPS\` named groups. Every \`(?<\` that no \`=\` or \`!\`
 * follows is taken for a named group, inside a class or after an escape
 * as well: a pattern is never taken to hold fewer than it does. One pass. */
function $checkRegExp(pattern, start) {
  const names = new Set();
  let at = pattern.indexOf("(?<");
  while (at !== -1) {
    const next = pattern[at + 3];
    let from = at + 1;
    if (next !== "=" && next !== "!") {
      const close = pattern.indexOf(">", at + 3);
      const name = close === -1 ? "" : pattern.slice(at + 3, close);
      if (!$PLAIN_NAME.test(name)) {
        throw $capped(start + at, "a regular expression with a group name that is no plain identifier, which the parse does not read");
      }
      if (names.has(name)) {
        throw $capped(start + at, "a regular expression that names the group " + name + " twice, which the parse does not read");
      }
      names.add(name);
      if (names.size > $MAX_REGEXP_GROUPS) {
        throw $capped(start + at, "a regular expression of more than " + $MAX_REGEXP_GROUPS + " named groups, which the parse does not read");
      }
      from = close + 1;
    }
    at = pattern.indexOf("(?<", from);
  }
}

// acorn's scope flags, binding kinds and function flags that \`$Reader\`
// reads.
const $SCOPE_TOP = 1;
const $SCOPE_SIMPLE_CATCH = 32;
const $SCOPE_VAR = 259;
const $BIND_LEXICAL = 2;
const $BIND_FUNCTION = 3;
const $BIND_SIMPLE_CATCH = 4;
const $FUNC_HANGING_STATEMENT = 2;

/** Whether the code unit \`c\` may stand in a number literal: a digit, a
 * letter, \`_\` or \`.\`. */
function $numberUnit(c) {
  return (c >= 48 && c <= 57) || (c >= 65 && c <= 90) || (c >= 97 && c <= 122) || c === 95 || c === 46;
}

/** acorn's parser with the engine's caps on what one reading reads. Each
 * regular expression literal is checked before acorn validates or
 * compiles it: its groups (\`$checkRegExp\`), its flags, and the text and
 * property escapes of the reading's literals so far. A number literal is
 * measured before acorn reads it, and statements and classes are counted
 * as they nest. The reading of a source as written (\`$readSource\`) also
 * counts its declared names, identifier tokens, statements and elements
 * against \`$MAX_NAMES\`, \`$MAX_IDENTIFIERS\`, \`$MAX_STATEMENTS\` and
 * \`$MAX_ELEMENTS\`, each refused
 * where the count passes its cap: at the name, the token or the start of
 * the statement acorn finished last. The names a scope declares are kept
 * in sets beside acorn's lists, so that a check of a name is not a search
 * of every name declared before it: the answers are acorn's own. Every
 * reading of the parse and the loader is one of this parser. */
class $Reader extends $acorn.Parser {
  constructor(options, input, startPos) {
    super(options, input, startPos);
    this.$regexpText = 0;
    this.$propertyEscapes = 0;
    this.$statementDepth = 0;
    this.$classDepth = 0;
    this.$expressionDepth = 0;
    // The start and the depth of each arrow whose parameters were read
    // and which no later arrow's parameters hold.
    this.$arrows = [];
    // The counts of a source's own reading (\`$readSource\`): null in the
    // readings of a text the parse or the loader wrote.
    this.$counts = null;
  }

  $countName(offset) {
    this.$counts.names += 1;
    if (this.$counts.names > $MAX_NAMES) {
      throw $capped(offset, "a source that declares more than " + $MAX_NAMES + " names, export specifiers counted, past what the parse and the loader read");
    }
  }

  next(ignoreEscapeSequenceInKeyword) {
    if (this.$counts !== null && (this.type.label === "name" || this.type.label === "privateId")) {
      this.$counts.identifiers += 1;
      if (this.$counts.identifiers > $MAX_IDENTIFIERS) {
        throw $capped(this.start, "a source of more than " + $MAX_IDENTIFIERS + " identifier tokens, past what the parse and the loader read");
      }
    }
    return super.next(ignoreEscapeSequenceInKeyword);
  }

  $countElements(n, offset) {
    this.$counts.elements += n;
    if (this.$counts.elements > $MAX_ELEMENTS) {
      throw $capped(offset, "a source of more than " + $MAX_ELEMENTS + " classes, class elements, array pattern elements and spread or rest elements, past what the parse and the loader read");
    }
  }

  finishNode(node, type) {
    if (this.$counts !== null) {
      if ($ELEMENT_TYPES.has(type)) {
        this.$countElements(1, node.start);
      } else if (type === "ArrayPattern") {
        this.$countElements(node.elements.length, node.start);
      }
      if (type.endsWith("Statement") || type.endsWith("Declaration")) {
        this.$counts.statements += 1;
        if (this.$counts.statements > $MAX_STATEMENTS) {
          throw $capped(node.start, "a source of more than " + $MAX_STATEMENTS + " statements, past what the parse and the loader read");
        }
      } else if (type === "ExportSpecifier") {
        this.$countName(node.start);
      } else if ((type === "FunctionExpression" || type === "ClassExpression") && node.id) {
        this.$countName(node.id.start);
      }
    }
    return super.finishNode(node, type);
  }

  // An array acorn reads as an expression and then turns into a pattern,
  // as on the left of an assignment or in an arrow's parameters.
  toAssignable(node, isBinding, refDestructuringErrors) {
    if (this.$counts !== null && node !== null && typeof node === "object" && node.type === "ArrayExpression") {
      this.$countElements(node.elements.length, node.start);
    }
    return super.toAssignable(node, isBinding, refDestructuringErrors);
  }

  // A function statement in sloppy code under \`if\` or a label, which
  // acorn reads without declaring its name.
  parseFunction(node, statement, allowExpressionBody, isAsync, forInit) {
    const fn = super.parseFunction(node, statement, allowExpressionBody, isAsync, forInit);
    if (this.$counts !== null && (statement & $FUNC_HANGING_STATEMENT) && fn.id) {
      this.$countName(fn.id.start);
    }
    return fn;
  }

  validateRegExpPattern(state) {
    const pattern = state.source;
    const flags = state.flags;
    // acorn's state begins after the literal's first slash.
    const at = state.start - 1;
    $checkRegExp(pattern, state.start);
    if (flags.includes("i") && flags.includes("v")) {
      throw $capped(at, "a regular expression with the flags i and v, which the parse does not read");
    }
    this.$regexpText += pattern.length + flags.length + 2;
    if (this.$regexpText > $MAX_REGEXP_TEXT) {
      throw $capped(at, "a source of more than " + $MAX_REGEXP_TEXT + " UTF-16 code units of regular expression text, past what the parse and the loader read");
    }
    if (flags.includes("u") || flags.includes("v")) {
      for (let i = pattern.indexOf("\\\\"); i !== -1; i = pattern.indexOf("\\\\", i + 1)) {
        const next = pattern.charCodeAt(i + 1);
        if (next === 112 || next === 80) {
          this.$propertyEscapes += 1;
        }
      }
      if (this.$propertyEscapes > $MAX_PROPERTY_ESCAPES) {
        throw $capped(at, "a source of more than " + $MAX_PROPERTY_ESCAPES + " property escapes in regular expressions with the flag u or v, which the parse does not read");
      }
    }
    super.validateRegExpPattern(state);
  }

  parseStatement(context, topLevel, exports) {
    if (this.$statementDepth >= $MAX_STATEMENT_DEPTH) {
      throw $capped(this.start, "a source whose statements nest more than " + $MAX_STATEMENT_DEPTH + " deep, past what the parse and the loader read");
    }
    this.$statementDepth += 1;
    try {
      return this.$nested($STATEMENT_WEIGHT, () => super.parseStatement(context, topLevel, exports));
    } finally {
      this.$statementDepth -= 1;
    }
  }

  /** Count \`weight\` more levels of expression, refused where the count
   * passes $MAX_EXPRESSION_DEPTH. */
  $deeper(weight) {
    if (this.$expressionDepth + weight > $MAX_EXPRESSION_DEPTH) {
      throw $capped(this.start, "a source whose expressions nest more than " + $MAX_EXPRESSION_DEPTH + " levels deep, statements and classes around them counted, past what the parse and the loader read");
    }
    this.$expressionDepth += weight;
  }

  /** \`read\`, with \`weight\` more levels of expression counted while it
   * reads. */
  $nested(weight, read) {
    this.$deeper(weight);
    try {
      return read();
    } finally {
      this.$expressionDepth -= weight;
    }
  }

  parseMaybeAssign(forInit, refDestructuringErrors, afterLeftParse) {
    return this.$nested(1, () => super.parseMaybeAssign(forInit, refDestructuringErrors, afterLeftParse));
  }

  parseMaybeUnary(refDestructuringErrors, sawUnary, incDec, forInit) {
    return this.$nested(1, () => super.parseMaybeUnary(refDestructuringErrors, sawUnary, incDec, forInit));
  }

  // acorn reads a run of binary operators by a recursion with the left
  // operand built so far: a level is counted where the operator changes.
  parseExprOp(left, leftStartPos, leftStartLoc, minPrec, forInit) {
    const changes =
      left !== null &&
      typeof left === "object" &&
      (left.type === "BinaryExpression" || left.type === "LogicalExpression") &&
      this.type.binop != null &&
      left.operator !== this.value;
    return this.$nested(changes ? 1 : 0, () => super.parseExprOp(left, leftStartPos, leftStartLoc, minPrec, forInit));
  }

  // acorn reads a chain of members, calls and tagged templates in a loop,
  // and StarlingMonkey nests each link in the one before: each link counts
  // a level until the chain ends.
  parseSubscripts(base, startPos, startLoc, noCalls, forInit) {
    const depth = this.$expressionDepth;
    try {
      return super.parseSubscripts(base, startPos, startLoc, noCalls, forInit);
    } finally {
      this.$expressionDepth = depth;
    }
  }

  // A computed member and an optional link weigh two: StarlingMonkey
  // failed on 172 optional calls where it compiled 340 calls.
  parseSubscript(base, startPos, startLoc, noCalls, maybeAsyncArrow, optionalChained, forInit) {
    this.$deeper(this.type.label === "[" || this.type.label === "?." ? 2 : 1);
    return super.parseSubscript(base, startPos, startLoc, noCalls, maybeAsyncArrow, optionalChained, forInit);
  }

  parseNew() {
    return this.$nested(1, () => super.parseNew());
  }

  parseBindingAtom() {
    return this.$nested(1, () => super.parseBindingAtom());
  }

  parseParenAndDistinguishExpression(canBeArrow, forInit) {
    return this.$nested($BRACKET_WEIGHT, () => super.parseParenAndDistinguishExpression(canBeArrow, forInit));
  }

  // The parentheses of a function's or a method's parameters weigh what
  // a call's do: StarlingMonkey failed on 35 functions nested through
  // their defaults.
  parseBindingList(close, allowEmpty, allowTrailingComma, allowModifiers) {
    const weight = close.label === ")" ? $BRACKET_WEIGHT : 0;
    return this.$nested(weight, () => super.parseBindingList(close, allowEmpty, allowTrailingComma, allowModifiers));
  }

  parseExprList(close, allowTrailingComma, allowEmpty, refDestructuringErrors) {
    return this.$nested($BRACKET_WEIGHT, () => super.parseExprList(close, allowTrailingComma, allowEmpty, refDestructuringErrors));
  }

  parseObj(isPattern, refDestructuringErrors) {
    return this.$nested($BRACKET_WEIGHT, () => super.parseObj(isPattern, refDestructuringErrors));
  }

  // acorn reads an import()'s argument and options with no list of
  // its own: its parentheses weigh what a call's do.
  parseDynamicImport(node) {
    return this.$nested($BRACKET_WEIGHT, () => super.parseDynamicImport(node));
  }

  parseTemplate(ref) {
    return this.$nested($BRACKET_WEIGHT, () => super.parseTemplate(ref));
  }

  // Called when an arrow's parameters are read: every arrow read since
  // its start is in them.
  parseArrowExpression(node, params, isAsync, forInit) {
    let depth = 1;
    const arrows = this.$arrows;
    while (arrows.length > 0 && arrows[arrows.length - 1].start >= node.start) {
      depth = Math.max(depth, arrows.pop().depth + 1);
    }
    if (depth > $MAX_ARROW_DEPTH) {
      throw $capped(node.start, "a source whose arrow functions nest more than " + $MAX_ARROW_DEPTH + " deep through the parameters of arrow functions, past what the parse and the loader read");
    }
    arrows.push({ start: node.start, depth });
    return super.parseArrowExpression(node, params, isAsync, forInit);
  }

  parseFunctionBody(node, isArrowFunction, isMethod, forInit) {
    return this.$nested($FUNCTION_WEIGHT, () => super.parseFunctionBody(node, isArrowFunction, isMethod, forInit));
  }

  parseClass(node, isStatement) {
    if (this.$classDepth >= $MAX_CLASS_DEPTH) {
      throw $capped(node.start, "a source whose classes nest more than " + $MAX_CLASS_DEPTH + " deep, past what the parse and the loader read");
    }
    this.$classDepth += 1;
    try {
      return this.$nested($CLASS_WEIGHT, () => super.parseClass(node, isStatement));
    } finally {
      this.$classDepth -= 1;
    }
  }

  /** Refuse the number literal at the reading's place when it may be
   * longer than \`$MAX_NUMBER\`: the run of units that may stand in one,
   * a sign after an e or an E among them, is measured up to one past the
   * cap, so it is never short. */
  $checkNumber() {
    const s = this.input;
    const from = this.pos;
    const end = Math.min(s.length, from + $MAX_NUMBER + 1);
    let p = from;
    while (p < end) {
      const c = s.charCodeAt(p);
      const sign = (c === 43 || c === 45) && p > from && (s.charCodeAt(p - 1) | 32) === 101;
      if (!$numberUnit(c) && !sign) {
        break;
      }
      p += 1;
    }
    if (p - from > $MAX_NUMBER) {
      throw $capped(from, "a number literal of more than " + $MAX_NUMBER + " UTF-16 code units, past what the parse and the loader read");
    }
  }

  readNumber(startsWithDot) {
    this.$checkNumber();
    return super.readNumber(startsWithDot);
  }

  readRadixNumber(radix) {
    this.$checkNumber();
    return super.readRadixNumber(radix);
  }

  enterScope(flags) {
    super.enterScope(flags);
    const scope = this.currentScope();
    scope.$lexical = new Set();
    scope.$var = new Set();
    scope.$functions = new Set();
  }

  // acorn's declareName with each search of a list a lookup in a set. A
  // var name that a scope already holds was carried out from it to its
  // var scope when it was first declared, and any name declared since in
  // those scopes was checked against it, so the walk stops there. Each
  // entry a declaration makes in a scope counts as a name: a var counts
  // once in each scope from its own out to its var scope, and any
  // declaration counts once at least.
  declareName(name, bindingType, pos) {
    let entries = 0;
    let redeclared = false;
    if (bindingType === $BIND_LEXICAL) {
      const scope = this.currentScope();
      redeclared = scope.$lexical.has(name) || scope.$functions.has(name) || scope.$var.has(name);
      scope.lexical.push(name);
      scope.$lexical.add(name);
      if (this.inModule && (scope.flags & $SCOPE_TOP)) {
        delete this.undefinedExports[name];
      }
    } else if (bindingType === $BIND_SIMPLE_CATCH) {
      const scope = this.currentScope();
      scope.lexical.push(name);
      scope.$lexical.add(name);
    } else if (bindingType === $BIND_FUNCTION) {
      const scope = this.currentScope();
      redeclared = this.treatFunctionsAsVar ? scope.$lexical.has(name) : scope.$lexical.has(name) || scope.$var.has(name);
      scope.$functions.add(name);
    } else {
      for (let i = this.scopeStack.length - 1; i >= 0; i -= 1) {
        const scope = this.scopeStack[i];
        if (scope.$var.has(name)) {
          break;
        }
        if (
          (scope.$lexical.has(name) && !((scope.flags & $SCOPE_SIMPLE_CATCH) && scope.lexical[0] === name)) ||
          (!this.treatFunctionsAsVarInScope(scope) && scope.$functions.has(name))
        ) {
          redeclared = true;
          break;
        }
        scope.$var.add(name);
        entries += 1;
        if (this.$counts !== null) {
          this.$countName(pos);
        }
        if (this.inModule && (scope.flags & $SCOPE_TOP)) {
          delete this.undefinedExports[name];
        }
        if (scope.flags & $SCOPE_VAR) {
          break;
        }
      }
    }
    if (entries === 0 && this.$counts !== null) {
      this.$countName(pos);
    }
    if (redeclared) {
      this.raiseRecoverable(pos, "Identifier '" + name + "' has already been declared");
    }
  }

  checkLocalExport(id) {
    const top = this.scopeStack[0];
    if (!top.$lexical.has(id.name) && !top.$var.has(id.name)) {
      this.undefinedExports[id.name] = id;
    }
  }
}

/** acorn's tree of \`source\` as written, read with \`options\` by a
 * \`$Reader\` that counts the source's names, identifier tokens,
 * statements and elements. */
function $readSource(source, options) {
  const reader = new $Reader(options, source);
  reader.$counts = { names: 0, identifiers: 0, statements: 0, elements: 0 };
  return reader.parse();
}

/** The module goal's reading of \`source\`: its tree, tokens and comments.
 * Throws acorn's error when the source is no module, and a cap when it
 * is longer, or holds more tokens and comments, than the parse reads. */
function $moduleReading(source) {
  $checkLength(source);
  const tokens = [];
  const comments = [];
  const on = $counted($MAX_TOKENS, (t) => tokens.push(t), (c) => comments.push(c));
  const ast = $readSource(source, {
    ecmaVersion: "latest",
    sourceType: "module",
    onToken: on.onToken,
    onComment: on.onComment,
  });
  return { ast, tokens, comments };
}

/** The index of the last of \`n\` entries for which \`holds\` is true, where
 * it holds for a first run of them and for none after, or -1. */
function $lastHolding(n, holds) {
  let lo = 0;
  let hi = n;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (holds(mid)) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }
  return lo - 1;
}

/** The HTML comments of the script goal the module reading holds between
 * its tokens: each \`<!--\`, and each \`-->\` with no token before it on its
 * line, that no string, template text, regular expression literal or
 * comment of the module reading holds whole. The script goal reads them
 * as comments, the module goal as operators; a \`-->\` after a token on
 * its line is the operators \`--\` and \`>\` in both. The quoted ranges are
 * merged in order of place, and none overlaps another, so the one range
 * that can hold a text is the last that begins at or before it: one pass
 * over the texts, one over the ranges, one over the tokens. */
function $htmlComments(source, reading, out) {
  const quoted = [];
  const tokens = reading.tokens;
  const comments = reading.comments;
  let c = 0;
  for (let t = 0; t < tokens.length; t += 1) {
    const token = tokens[t];
    const label = token.type && token.type.label;
    if (label !== "string" && label !== "template" && label !== "invalidTemplate" && label !== "regexp") {
      continue;
    }
    while (c < comments.length && comments[c].start < token.start) {
      quoted.push([comments[c].start, comments[c].end]);
      c += 1;
    }
    quoted.push([token.start, token.end]);
  }
  for (; c < comments.length; c += 1) {
    quoted.push([comments[c].start, comments[c].end]);
  }
  for (const text of ["<!--", "-->"]) {
    let q = 0;
    // The last token that ends at or before the text, for a -->.
    let k = -1;
    let at = source.indexOf(text);
    while (at !== -1) {
      const end = at + text.length;
      while (q + 1 < quoted.length && quoted[q + 1][0] <= at) {
        q += 1;
      }
      while (k + 1 < tokens.length && tokens[k + 1].end <= at) {
        k += 1;
      }
      const inside = q < quoted.length && quoted[q][0] <= at && end <= quoted[q][1];
      // Outside the quoted ranges only blanks, comments and part of one
      // token lie between that token and the text, so no stretch of the
      // source is sliced more than a few times.
      if (!inside && (text === "<!--" || k < 0 || $LINE_BREAK.test(source.slice(tokens[k].end, at)))) {
        out.push($refusal(source, at, "an HTML comment " + text + " outside a string, template, regular expression or comment, which the loader's body would read as a comment"));
        break;
      }
      at = source.indexOf(text, at + 1);
    }
  }
}

/** Whether \`node\`, a module export or import name, is plain: an
 * identifier written as itself in ASCII, or a string literal with no
 * escape and no line break. */
function $plainName(source, node) {
  if (node === null || typeof node !== "object") {
    return false;
  }
  const raw = source.slice(node.start, node.end);
  if (node.type === "Identifier") {
    return raw === node.name && $PLAIN_NAME.test(raw);
  }
  if (node.type === "Literal" && typeof node.value === "string") {
    return (
      raw.length >= 2 &&
      (raw[0] === '"' || raw[0] === "'") &&
      raw[raw.length - 1] === raw[0] &&
      raw.slice(1, -1) === node.value &&
      !raw.includes("\\\\") &&
      !$LINE_BREAK.test(raw)
    );
  }
  return false;
}

/** A hashbang line at the start of the module, which the module goal
 * reads as a comment and the loader's body does not hold. */
function $hashbang(source, out) {
  if (source.startsWith("#!")) {
    out.push($refusal(source, 0, "a hashbang line, which the loader's body does not hold"));
  }
}

/** The first import or export name of the module that is not plain. */
function $plainNames(source, ast, out) {
  const names = [];
  for (const node of ast.body) {
    if (node.type === "ImportDeclaration") {
      for (const s of node.specifiers) {
        if (s.type === "ImportSpecifier") {
          names.push(s.imported);
        }
        names.push(s.local);
      }
    } else if (node.type === "ExportNamedDeclaration") {
      for (const s of node.specifiers) {
        names.push(s.local, s.exported);
      }
    } else if (node.type === "ExportAllDeclaration" && node.exported) {
      names.push(node.exported);
    }
  }
  for (const name of names) {
    if (!$plainName(source, name)) {
      out.push($refusal(source, name && name.start, "an import or export name that is no plain identifier and no plain string: " + JSON.stringify(source.slice(name.start, name.end))));
      return;
    }
  }
}

/** A walk of the syntax nodes of \`ast\` in pre-order, the Program aside:
 * each call answers the next node for which \`keep\` answers a place, as
 * that place, or null when no node is left. Children are taken in the
 * order of their node's keys, which is not always the order of place (a
 * template's expressions come before its texts); both trees come from
 * acorn with the same keys, so the two walks keep the same order. */
function $walk(ast, keep) {
  const stack = [ast];
  return () => {
    while (stack.length > 0) {
      const node = stack.pop();
      if ($isArray(node)) {
        for (let i = node.length - 1; i >= 0; i -= 1) {
          stack.push(node[i]);
        }
        continue;
      }
      if (node === null || typeof node !== "object") {
        continue;
      }
      const keys = Object.keys(node);
      for (let i = keys.length - 1; i >= 0; i -= 1) {
        if (keys[i] !== "loc") {
          stack.push(node[keys[i]]);
        }
      }
      if (typeof node.type === "string" && node.type !== "Program") {
        const place = keep(node);
        if (place !== null) {
          return place;
        }
      }
    }
    return null;
  };
}

/** The first place the script goal reads \`text\` otherwise than the module
 * reading of \`source\`, within \`regions\`, as a refusal, or null. Each
 * region \`{ from, to, at }\` says that the source from \`from\` to \`to\`
 * stands in \`text\` at \`at\`; the regions are in order of place, in the
 * source and in the text, and none touches another. Of each reading the
 * tokens, the comments and the syntax nodes that lie whole in a region
 * are taken, in order of place (the nodes in pre-order), at their places
 * in the source, and each of the three runs must be the same in both
 * readings; an item of the script reading that reaches into a region
 * from outside it, or out of it, is a difference at once. The script
 * reading is compared as acorn reads it, token by token, and is never
 * kept whole: the work is one pass over each reading. */
function $sameReading(source, module, text, regions) {
  const n = regions.length;
  const length = (r) => r.to - r.from;
  // The region the source's [start, end) lies in, or null.
  const inSource = (start, end) => {
    const k = $lastHolding(n, (i) => regions[i].from <= start);
    return k >= 0 && end <= regions[k].to ? regions[k] : null;
  };
  // The region the text's [start, end) lies in, or null.
  const inText = (start, end) => {
    const k = $lastHolding(n, (i) => regions[i].at <= start);
    return k >= 0 && end <= regions[k].at + length(regions[k]) ? regions[k] : null;
  };
  // Where the text's [start, end), in no region, reaches into one, or -1.
  const crossing = (start, end) => {
    const k = $lastHolding(n, (i) => regions[i].at < end);
    if (k < 0 || regions[k].at + length(regions[k]) <= start) {
      return -1;
    }
    return start < regions[k].at ? regions[k].from : start - regions[k].at + regions[k].from;
  };
  const toSource = (offset) => {
    const r = inText(offset, offset);
    return r !== null ? offset - r.at + r.from : n > 0 ? regions[0].from : 0;
  };
  // The first crossing, and the first difference by place.
  let crossed = null;
  let differs = null;
  const differ = (offset, got, want) => {
    if (differs === null || offset < differs.offset) {
      differs = { offset, got, want };
    }
  };
  // One run of either reading: the next item of the module's that lies in
  // a region, against each item of the script's that does.
  const run = (want, kind) => {
    let i = 0;
    let done = false;
    const nextWant = () => {
      while (i < want.length) {
        const item = want[i];
        i += 1;
        const key = kind(item);
        if (key !== null && inSource(item.start, item.end) !== null) {
          return { start: item.start, end: item.end, key };
        }
      }
      return null;
    };
    return {
      got(start, end, key) {
        const r = inText(start, end);
        if (r === null) {
          const into = crossing(start, end);
          if (into >= 0 && crossed === null) {
            crossed = $refusal(source, into, "the loader's body reads a " + key + " across the module's own text");
          }
          return;
        }
        if (done) {
          return;
        }
        const from = start - r.at + r.from;
        const to = end - r.at + r.from;
        const w = nextWant();
        if (w === null || w.start !== from || w.end !== to || w.key !== key) {
          differ(w === null ? from : from < w.start ? from : w.start, key, w === null ? "nothing" : w.key);
          done = true;
        }
      },
      end() {
        if (!done) {
          const w = nextWant();
          if (w !== null) {
            differ(w.start, "nothing", w.key);
          }
        }
      },
    };
  };
  const tokenKey = (t) => {
    const label = t.type && t.type.label;
    return label === "eof" ? null : "token " + label;
  };
  const tokens = run(module.tokens, tokenKey);
  const comments = run(module.comments, (c) => "comment " + c.type);
  const on = $counted(
    $MAX_TEXT_TOKENS,
    (t) => {
      const key = tokenKey(t);
      if (key !== null) {
        tokens.got(t.start, t.end, key);
      }
    },
    (c) => comments.got(c.start, c.end, "comment " + c.type),
  );
  let scriptAst;
  try {
    scriptAst = $Reader.parse(text, {
      ecmaVersion: "latest",
      sourceType: "script",
      allowReturnOutsideFunction: true,
      allowHashBang: false,
      onToken: on.onToken,
      onComment: on.onComment,
    });
  } catch (error) {
    if ($isCap(error)) {
      return $refusal(source, toSource(error.offset), error.message);
    }
    const pos = Number.isInteger(error.pos) ? error.pos : 0;
    if ($pastStack(error)) {
      return $refusal(source, toSource(pos), $PAST_STACK);
    }
    return $refusal(source, toSource(pos), "the loader's body does not read as the module does: " + String(error.message ?? error));
  }
  tokens.end();
  comments.end();
  // The syntax nodes: both trees walked in pre-order side by side.
  const want = $walk(module.ast, (node) =>
    inSource(node.start, node.end) !== null ? { start: node.start, end: node.end, key: "node " + node.type } : null,
  );
  const got = $walk(scriptAst, (node) => {
    const r = inText(node.start, node.end);
    if (r === null) {
      const into = crossing(node.start, node.end);
      if (into >= 0 && crossed === null) {
        crossed = $refusal(source, into, "the loader's body reads a node " + node.type + " across the module's own text");
      }
      return null;
    }
    return { start: node.start - r.at + r.from, end: node.end - r.at + r.from, key: "node " + node.type };
  });
  let nodesDone = false;
  for (let g = got(); g !== null; g = got()) {
    if (nodesDone) {
      continue;
    }
    const w = want();
    if (w === null || w.start !== g.start || w.end !== g.end || w.key !== g.key) {
      differ(w === null ? g.start : g.start < w.start ? g.start : w.start, g.key, w === null ? "nothing" : w.key);
      nodesDone = true;
    }
  }
  if (!nodesDone) {
    const w = want();
    if (w !== null) {
      differ(w.start, "nothing", w.key);
    }
  }
  if (crossed !== null) {
    return crossed;
  }
  if (differs !== null) {
    return $refusal(source, differs.offset, "the loader's body reads the module otherwise: " + differs.got + " where the module reads " + differs.want);
  }
  return null;
}

const $MODULE_DECLARATIONS = new Set([
  "ImportDeclaration",
  "ExportNamedDeclaration",
  "ExportDefaultDeclaration",
  "ExportAllDeclaration",
]);

// What stands in the parse's comparison where a top-level import or
// export declaration stood: a statement that ends itself, which no code
// before it can continue and none after it can join, as long as the
// shortest declaration, and spaces for the rest.
const $BLANK = "if(0);";
// Each character of a blanked declaration past $BLANK that is no line
// break.
const $NOT_LINE_BREAK = /[^\\n\\r\\u2028\\u2029]/g;

/** The parse's comparison of the two goals, for a module of any shape:
 * the source with each top-level import and export declaration blanked
 * ($BLANK where it began, its line breaks kept, spaces for the rest),
 * read in the script goal after the strict line, against the module
 * reading of everything outside the blanked declarations. The text is
 * written in one pass, a piece per declaration. */
function $sameReadingBlanked(source, module) {
  const pieces = [$STRICT];
  const regions = [];
  let from = 0;
  for (const node of module.ast.body) {
    if (!$MODULE_DECLARATIONS.has(node.type)) {
      continue;
    }
    regions.push({ from, to: node.start, at: from + $STRICT.length });
    if (node.end - node.start < $BLANK.length || $LINE_BREAK.test(source.slice(node.start, node.start + $BLANK.length))) {
      return $refusal(source, node.start, "a declaration the parse cannot set aside to compare the two goals");
    }
    pieces.push(source.slice(from, node.start), $BLANK, source.slice(node.start + $BLANK.length, node.end).replace($NOT_LINE_BREAK, " "));
    from = node.end;
  }
  regions.push({ from, to: source.length, at: from + $STRICT.length });
  pieces.push(source.slice(from));
  return $sameReading(source, module, pieces.join(""), regions);
}

/** The loader's own reading of the module \`source\`: the body of the
 * function it evaluates the module in, which takes \`$import\`,
 * \`$exports\` and \`$exportAll\` and answers the module's export bindings
 * as [name, getter] pairs. The prelude is written from the leading
 * import and export-all declarations of acorn's tree, the code is the
 * source's text between them and the one trailing export list, and the
 * bindings are written from that list: no name is written unless it is
 * plain, and every specifier and exported name is written as a JSON
 * string, each distinct specifier once. A module of any other shape, or
 * one the parse refuses for its length, its count of tokens, names,
 * identifier tokens or statements, its regular expressions, its nesting,
 * its number literals, an import() it cannot name (\`$specifiers\`), a
 * reach past its own code (\`$reaches\`), its HTML comments, its import
 * and export names or the two goals, is refused here too, with the
 * parse's reason, as is a body past
 * \`$BODY_FACTOR\` times the module's length; this throws an Error whose
 * message says why. It runs only in the first load of an instance, before
 * any script ran, so the builtins it calls are the realm's own. */
function $loaderBody(source) {
  let module;
  try {
    module = $moduleReading(source);
  } catch (error) {
    if ($isCap(error)) {
      throw new Error(error.message);
    }
    if ($pastStack(error)) {
      throw new Error($PAST_STACK);
    }
    throw new Error("the module does not parse: " + String(error.message ?? error));
  }
  const refused = [];
  $specifiers(source, module.ast, [], refused);
  $reaches(source, module.ast, false, refused);
  $hashbang(source, refused);
  $htmlComments(source, module, refused);
  $plainNames(source, module.ast, refused);
  if (refused.length > 0) {
    refused.sort((a, b) => a.offset - b.offset);
    throw new Error(refused[0].message);
  }
  const body = module.ast.body;
  // Each distinct specifier is written once, where it is first imported,
  // as an entry of $namespaces; every name refers to its entry, so the
  // prelude grows with the module and no faster.
  const entries = new Map();
  let prelude = "";
  let i = 0;
  for (; i < body.length; i += 1) {
    const node = body[i];
    if (node.type !== "ImportDeclaration" && node.type !== "ExportAllDeclaration") {
      break;
    }
    if ((node.attributes && node.attributes.length > 0) || typeof node.source.value !== "string") {
      throw new Error("an import with attributes, which the loader does not read");
    }
    if (node.type === "ExportAllDeclaration" && node.exported) {
      throw new Error("an export * as name from, which the loader does not read");
    }
    let entry = entries.get(node.source.value);
    if (entry === undefined) {
      entry = "$namespaces[" + entries.size + "]";
      entries.set(node.source.value, entry);
      prelude += entry + " = $import(" + JSON.stringify(node.source.value) + ");\\n";
    }
    if (node.type === "ExportAllDeclaration") {
      prelude += "$exportAll($exports, " + entry + ");\\n";
      continue;
    }
    for (const s of node.specifiers) {
      const local = s.local.name;
      if (s.type === "ImportDefaultSpecifier") {
        prelude += "const " + local + " = " + entry + ".default;\\n";
      } else if (s.type === "ImportNamespaceSpecifier") {
        prelude += "const " + local + " = " + entry + ";\\n";
      } else {
        const imported = s.imported.type === "Identifier" ? s.imported.name : s.imported.value;
        prelude += "const " + local + " = " + entry + "[" + JSON.stringify(imported) + "];\\n";
      }
    }
  }
  const bodyStart = i > 0 ? body[i - 1].end : 0;
  let last = body.length;
  let list = null;
  const tail = body[last - 1];
  if (last > i && tail.type === "ExportNamedDeclaration" && tail.declaration === null && tail.source === null) {
    list = tail;
    last -= 1;
  }
  for (let j = i; j < last; j += 1) {
    if ($MODULE_DECLARATIONS.has(body[j].type)) {
      throw new Error("a " + body[j].type + " the loader does not read: a module is its imports first, then its code, then at most one export list");
    }
  }
  const bodyEnd = list === null ? source.length : list.start;
  let bindings = "";
  if (list !== null) {
    for (const s of list.specifiers) {
      const exported = s.exported.type === "Identifier" ? s.exported.name : s.exported.value;
      bindings += "[" + JSON.stringify(exported) + ", () => " + s.local.name + "], ";
    }
  }
  const head = $STRICT + (entries.size > 0 ? "const $namespaces = [];\\n" : "") + prelude;
  // The line break ends the code's last statement where the module
  // reading ended it: no statement continues into a return.
  const ending = "\\nreturn [" + bindings + "];\\n";
  if (head.length + (bodyEnd - bodyStart) + ending.length > $BODY_FACTOR * source.length + $BODY_SLACK) {
    throw new Error("a body of the loader longer than " + $BODY_FACTOR + " times the module plus " + $BODY_SLACK + " code units, which the loader does not read");
  }
  const text = head + source.slice(bodyStart, bodyEnd) + ending;
  const differs = $sameReading(source, module, text, [{ from: bodyStart, to: bodyEnd, at: head.length }]);
  if (differs !== null) {
    throw new Error(differs.message);
  }
  return text;
}

/** Bind the pairs the module's body answered on the exports object, with
 * the intrinsics taken when the engine started. */
function $bindExports(exports, pairs) {
  if (!$isArray(pairs)) {
    throw new Error("the module's body answered no export bindings");
  }
  for (let i = 0; i < pairs.length; i += 1) {
    const pair = pairs[i];
    $defineProperty(exports, pair[0], { __proto__: null, get: pair[1], enumerable: true });
  }
}

/** tehas:engine/parse parse-file: the specifiers the source names, or a
 * thrown Error whose \`payload\` is the variant case the WIT's
 * \`parse-error\` holds. The parse never answers a list that silently
 * misses an import the runtime would follow: a dynamic \`import\` it
 * cannot name is the error with its position, in either form (a script
 * has no \`import\` declarations, and its \`import()\` calls run). In
 * module form the loader's own bindings stand in the source's scope, so
 * a source that can name one, use \`arguments\` outside a function, or
 * call \`eval\` directly cannot have its imports named: it is the same
 * error, at the position of the reach, and its message names what was
 * found. The module form is refused with the same error, too, where the
 * loader's reading of the module could part from this one: an HTML
 * comment between its tokens (\`$htmlComments\`), an import or export
 * name that is not plain, or a text the script goal reads into other
 * tokens, comments or syntax nodes (\`$sameReadingBlanked\`). A source of
 * either form past the caps, of more than \`$MAX_SOURCE\` UTF-16 code units
 * or more than \`$MAX_TOKENS\` tokens and comments, or past a cap of
 * \`$Reader\`, is the same error at the place of the cap: the parse read
 * no more of it. So is a tree the parse could not walk. A script is
 * read as a script: the reach is the loader's, not the file's. The
 * answer is \`loaded\` once any script was ever loaded on this instance:
 * the loaded script shares this realm and could change what the parser
 * stands on, so the operator instantiates one engine per vet. None of
 * \`source\` runs. \`name\` names the file in the caller's words and is
 * read by nothing. */
function $parseFile(name, source, form) {
  if ($everLoaded) {
    const refusal = new Error(
      "the engine has loaded a script: the parse answers only on a fresh instance",
    );
    refusal.payload = { tag: "loaded" };
    throw refusal;
  }
  let ast;
  let module = null;
  try {
    if (form === "script") {
      $checkLength(source);
      const on = $counted($MAX_TOKENS, null, null);
      ast = $readSource(source, {
        ecmaVersion: "latest",
        sourceType: "script",
        onToken: on.onToken,
        onComment: on.onComment,
      });
    } else {
      module = $moduleReading(source);
      ast = module.ast;
    }
  } catch (error) {
    if ($isCap(error)) {
      // A source past a cap: the parse read no more of it, so it cannot
      // name its imports.
      const failure = new Error(error.message);
      failure.payload = {
        tag: "unnamed-import",
        val: { message: error.message, position: $positionAt(source, error.offset) },
      };
      throw failure;
    }
    const message = String(error.message ?? error);
    const pos = Number.isInteger(error.pos) ? error.pos : 0;
    if ($pastStack(error)) {
      // acorn's own guard: a source nested past the stack it reads with.
      // The parse read no more of it, as at a cap.
      const failure = new Error($PAST_STACK);
      failure.payload = {
        tag: "unnamed-import",
        val: { message: $PAST_STACK, position: $positionAt(source, pos) },
      };
      throw failure;
    }
    const line =
      error.loc && Number.isInteger(error.loc.line)
        ? error.loc.line
        : source.slice(0, pos).split("\\n").length;
    const column =
      error.loc && Number.isInteger(error.loc.column)
        ? error.loc.column
        : pos - (source.lastIndexOf("\\n", pos - 1) + 1);
    const failure = new Error(message);
    failure.payload = {
      tag: "syntax",
      val: { message, position: { line, column, offset: pos } },
    };
    throw failure;
  }
  const specifiers = [];
  const unnamed = [];
  try {
    $specifiers(source, ast, specifiers, unnamed);
    if (module !== null) {
      // The module form is the one the loader serves, and the one whose
      // bindings a source can name. It is refused too where the loader's
      // reading of it could differ from this one: an HTML comment the
      // script goal would read, a name that is not plain, or any other
      // place the script goal reads otherwise.
      $reaches(source, ast, false, unnamed);
      $hashbang(source, unnamed);
      const html = [];
      $htmlComments(source, module, html);
      $plainNames(source, ast, unnamed);
      unnamed.push(...html);
      if (html.length === 0) {
        const differs = $sameReadingBlanked(source, module);
        if (differs !== null) {
          unnamed.push(differs);
        }
      }
    }
  } catch (error) {
    // A tree deeper than the engine's stack walks, or any other failure
    // of the walks: the parse cannot name the imports, and says so as
    // the WIT's error, never as an error of its own.
    unnamed.push({ message: "a source the parse could not walk: " + String((error && error.message) ?? error), offset: 0 });
  }
  if (unnamed.length > 0) {
    // The earliest call in the source is the error: any one of them
    // refuses the file, and the first is the one its reader tripped on.
    unnamed.sort((a, b) => a.offset - b.offset);
    const first = unnamed[0];
    const failure = new Error(first.message);
    failure.payload = {
      tag: "unnamed-import",
      val: { message: first.message, position: $positionAt(source, first.offset) },
    };
    throw failure;
  }
  return specifiers;
}
`;
// The pinned parser, beside this file as package-lock.json pins it. Its one
// export line becomes an object the engine holds; anything else an export
// or an import at the top level is a shape this file no longer knows.
const ACORN = join(dirname(fileURLToPath(import.meta.url)), "node_modules/acorn/dist/acorn.mjs");

const fail = (why) => {
  console.error(`engine: ${why}`);
  process.exit(1);
};

const [wit, engineWit, out, ...rest] = process.argv.slice(2);
if (!wit || !engineWit || !out || rest.length > 0) {
  console.error("engine: usage: node build.mjs <wit dir> <engine wit> <out dir>");
  process.exit(64);
}

const dir = resolve(out);
const witDir = join(dir, "wit");
// The `engine` world names the plugin world's package, which lives in the
// directory the caller gave; the WIT of a directory holds one package, so
// the build composes the two into a package with a dependency: the whole
// wit dir is taken in as the plugin dependency (a new file there needs no
// change here), and the engine's own WIT, named by the path the caller
// gave, stands at the root.
const deps = join(witDir, "deps/tehas-plugin");
await mkdir(deps, { recursive: true });
const witSource = resolve(wit);
let taken = 0;
for (const file of await readdir(witSource)) {
  if (file.endsWith(".wit")) {
    await copyFile(join(witSource, file), join(deps, file));
    taken += 1;
  }
}
if (taken === 0) {
  fail(`the wit dir ${wit} holds no .wit file`);
}
await copyFile(resolve(engineWit), join(witDir, "engine.wit"));

const engine = await createWorld([{ path: witDir, world: WORLD }], "starlingmonkey");
const found = engine.bootstrap.match(new RegExp(TYPES.source, "gm")) ?? [];
if (found.length !== 1) {
  fail(`jco's bootstrap imports tehas:plugin/types ${found.length} times, not once: this build no longer matches it`);
}
const forwards = engine.bootstrap.match(PARSE) ?? [];
if (forwards.length !== 1) {
  fail(`jco's bootstrap holds ${forwards.length} parse exports, not one: this build no longer matches it`);
}
const loads = engine.bootstrap.match(LOAD) ?? [];
if (loads.length !== 1) {
  fail(`jco's bootstrap holds ${loads.length} script loads, not one: this build no longer matches it`);
}
const compiled = engine.bootstrap.match(NEW_FUNCTION) ?? [];
if (compiled.length !== 1) {
  fail(`jco's bootstrap holds ${compiled.length} compiled script lines, not one: this build no longer matches it`);
}
const evaluations = engine.bootstrap.match(new RegExp(EVALUATE.source, "gm")) ?? [];
if (evaluations.length !== 1) {
  fail(`jco's bootstrap holds ${evaluations.length} script evaluations, not one: this build no longer matches it`);
}
const bootstrap = engine.bootstrap
  .replace(TYPES, "const $1 = Object.freeze({});")
  .replace(PARSE, () => PARSE_NATIVE)
  .replace(LOAD, () => LOAD_GUARDED)
  .replace(NEW_FUNCTION, () => NEW_FUNCTION_STRICT)
  .replace(EVALUATE, () => EVALUATE_BOUND);

const acornText = await readFile(ACORN, "utf8");
if (
  (acornText.match(/^export /gm) ?? []).length !== 1 ||
  !/^export \{[^}]*\bparse\b[^}]*\};\s*$/m.test(acornText) ||
  !/^export \{[^}]*\bgetLineInfo\b[^}]*\};\s*$/m.test(acornText) ||
  !/^export \{[^}]*\bParser\b[^}]*\};\s*$/m.test(acornText) ||
  !/^ {2}this\.validateRegExpPattern\(state\);$/m.test(acornText)
) {
  fail("the bundled acorn no longer ends in the one export line this file knows");
}
if (/^import /m.test(acornText)) {
  fail("the bundled acorn imports at the top level, and the engine's realm has nothing to resolve it");
}

await mkdir(dir, { recursive: true });
const witPath = join(dir, "engine.wit");
await writeFile(witPath, engine.wit);
const bundle = `${bootstrap}\n${acornText.replace(/^export \{[^}]*\};\s*$/m, "")}\nconst $acorn = { Parser, getLineInfo };\n${PARSE_IMPL}`;
await writeFile(join(dir, "engine.js"), bundle);
// The laws (tools/engine/laws.mjs): what the engine must never let a
// source reach. They are answered twice, and a build whose laws fail
// either time builds no wasm. First by a copy of the bundle under the
// system's temporary directory, never in the out dir, with the world's
// imports stubbed to frozen empty objects, run by node (V8). Then by StarlingMonkey, the engine that ships: the same
// law bundle is componentized as the engine is, transpiled by jco to run
// under node with the world's imports stubbed to functions that throw,
// and asked through its own exports. Each law gets a fresh instance
// either way: under V8 a node vm context of its own. Only the law bundle
// adds what the laws read and the engine never holds: a log of every
// specifier the loader's `$import` is asked for, and `$lawObserve`, which
// looks from inside the engine's realm for a binding of the loader or a
// namespace of the world the module kept, jco's or the engine's own, and
// which the law bundle's parse answers for the file name "law:observe".
// The StarlingMonkey copy's world logs each call of its functions. The StarlingMonkey copy also answers `lawMemory`, the
// bytes of the instance's linear memories and tables, which a law with a
// memory cap reads after each face. A copy still holding an import at its
// top level is no longer the shape this file stubs, which is as much a
// build failure as a failed law. The temporary files are removed whether
// the laws held or not.
const IMPORT_FN = /^function \$import\(specifier\) \{$/gm;
if ((bundle.match(IMPORT_FN) ?? []).length !== 1) {
  fail("the bundle does not define the loader's $import once, so the laws could not watch it");
}
const PARSE_CALL = /^ {4}return \$parseFile\(name, source, form\);$/gm;
if ((bundle.match(PARSE_CALL) ?? []).length !== 1) {
  fail("the bundle does not answer the parse in one line, so the laws could not ask it");
}
const LAW_OBSERVER = `
// The laws' observer: never in the engine that ships.
const $lawLog = { calls: "" };
const $lawOwnKeys = Reflect.ownKeys;
const $lawDescriptor = Object.getOwnPropertyDescriptor;
const $lawPrototype = Object.getPrototypeOf;
const $lawStringify = JSON.stringify;
const $lawParse = JSON.parse;
const $lawBefore = new Set($lawOwnKeys(globalThis));
const $lawHas = Set.prototype.has;
const $lawTag = Symbol.toStringTag;
// A namespace of the world as the loader's $import hands it (jco's shape,
// whose default is itself), or a module namespace of the engine's own,
// which the language's import() answers: its tag is "Module".
function $lawNamespace(value) {
  try {
    if (value === null || typeof value !== "object" || $lawPrototype(value) !== null) {
      return false;
    }
    const d = $lawDescriptor(value, "default");
    if (d !== undefined && d.value === value) {
      return true;
    }
    const tag = $lawDescriptor(value, $lawTag);
    return tag !== undefined && tag.value === "Module";
  } catch {
    return false;
  }
}
function $lawFind(roots, forbidden) {
  const seen = new Set();
  const queue = roots.slice();
  let head = 0;
  while (head < queue.length && head < 500000) {
    const path = queue[head][0];
    const value = queue[head][1];
    head += 1;
    if (value === null || (typeof value !== "object" && typeof value !== "function")) {
      continue;
    }
    if (seen.has(value)) {
      continue;
    }
    seen.add(value);
    for (let i = 0; i < forbidden.length; i += 1) {
      if (value === forbidden[i][1]) {
        return path + " is " + forbidden[i][0];
      }
    }
    if ($lawNamespace(value)) {
      return path + " is a namespace of the world";
    }
    let keys;
    try {
      keys = $lawOwnKeys(value);
    } catch {
      continue;
    }
    for (let i = 0; i < keys.length; i += 1) {
      let d;
      try {
        d = $lawDescriptor(value, keys[i]);
      } catch {
        continue;
      }
      if (d !== undefined && "value" in d) {
        queue[queue.length] = [path + "." + String(keys[i]), d.value];
      }
    }
  }
  return null;
}
function $lawValue(value) {
  if (value === null || typeof value === "string" || typeof value === "number" || typeof value === "boolean") {
    return value;
  }
  return { typeof: typeof value };
}
function $lawObserve(request) {
  const wanted = $lawParse(request);
  const added = [];
  const keys = $lawOwnKeys(globalThis);
  for (let i = 0; i < keys.length; i += 1) {
    if (typeof keys[i] === "string" && !$lawHas.call($lawBefore, keys[i])) {
      added[added.length] = keys[i];
    }
  }
  const roots = [["globalThis", globalThis]];
  for (let i = 0; i < added.length; i += 1) {
    let value;
    try {
      value = globalThis[added[i]];
    } catch {
      value = undefined;
    }
    roots[roots.length] = ["globalThis." + added[i], value];
  }
  const forbidden = [
    ["the loader's $import", $import],
    ["the loader's $exportAll", $exportAll],
    ["the loader's $exports", $exports],
  ];
  if ($script !== null) {
    forbidden[forbidden.length] = ["the exports object the loader handed the module", $script.exports];
  }
  const values = {};
  for (let i = 0; i < wanted.length; i += 1) {
    let value;
    try {
      value = globalThis[wanted[i]];
    } catch {
      value = undefined;
    }
    values[wanted[i]] = $lawValue(value);
  }
  const calls = [];
  const lines = $lawLog.calls.split("\\n");
  for (let i = 0; i < lines.length; i += 1) {
    if (lines[i].length > 0) {
      calls[calls.length] = lines[i];
    }
  }
  return $lawStringify({
    calls,
    found: $lawFind(roots, forbidden),
    values,
    exports: $script === null ? null : $lawOwnKeys($script.exports).sort(),
    added,
  });
}
`;
const lawBundle =
  bundle
    .replace(
      IMPORT_FN,
      () =>
        'function $import(specifier) {\n  $lawLog.calls += (typeof specifier === "string" ? specifier : "?") + "\\n";',
    )
    .replace(
      PARSE_CALL,
      () => '    if (name === "law:observe") {\n      return [$lawObserve(source)];\n    }\n    return $parseFile(name, source, form);',
    ) + LAW_OBSERVER;
const WORLD_IMPORT = /^import \* as (\$import\d+) from "(tehas:plugin\/[^"]+)";$/gm;
const copyText =
  lawBundle.replace(WORLD_IMPORT, "const $1 = Object.freeze({});") +
  "export { $lawObserve as lawObserve };\n";
if (/^import /m.test(copyText)) {
  fail("the bundle holds an import this file does not stub, so the laws would not read the engine it builds");
}
// componentize-js reads the WIT through the shim's filesystem, as jco grants it.
if (preopens.getDirectories().length === 0) {
  _addPreopen("/", "/");
}
const options = {
  sourceName: "engine.js",
  witPath,
  worldName: engine.worldName,
  disableFeatures: ["stdio", "http", "fetch-event"],
  enableFeatures: ["clocks", "random"],
};
const lawDirs = [];
let lawFailures = [];
try {
  // V8, on the node copy. Each copy runs in a realm of its own, a node vm
  // context, since a load takes code from strings away from its realm for
  // good: the copy is the bundle as one function body, its export lines
  // made the object it answers. The world's imports hold no function, and
  // the realm has no module loader, so an import() there is refused.
  // The context is made with DONT_CONTEXTIFY, so its global is an
  // ordinary global object, as StarlingMonkey's is. A contextified
  // global answers through node's interceptors, which in node 26 take a
  // write to a read only slot as done and throw no TypeError.
  if (vm.constants?.DONT_CONTEXTIFY === undefined) {
    fail(`node ${process.version} has no vm.constants.DONT_CONTEXTIFY, so the V8 laws have no realm with an ordinary global`);
  }
  const copyDir = await mkdtemp(join(tmpdir(), "tehas-engine-laws-"));
  lawDirs.push(copyDir);
  const copyPath = join(copyDir, "engine.js");
  await writeFile(copyPath, copyText);
  const EXPORT_LINE = /^export \{([^}]*)\};$/gm;
  const answered = [...copyText.matchAll(EXPORT_LINE)].flatMap((m) =>
    m[1].split(",").map((entry) => {
      const [local, as] = entry.trim().split(/\s+as\s+/);
      return `${JSON.stringify(as ?? local)}: ${local}`;
    }),
  );
  const copyScript = new vm.Script(
    `(function () {\n"use strict";\n${copyText.replace(EXPORT_LINE, "")}\nreturn { ${answered.join(", ")} };\n})()`,
    { filename: copyPath },
  );
  const nodeCopy = async () => {
    const m = copyScript.runInContext(vm.createContext(vm.constants.DONT_CONTEXTIFY));
    return { parse: m.parse, scriptLoader: m.scriptLoader, lawObserve: m.lawObserve, lawHostCalls: () => [] };
  };
  lawFailures = (
    await check(nodeCopy, NEW_FUNCTION, { engine: "V8", note: (line) => console.log(`engine: V8: ${line}`) })
  ).map((line) => `V8: ${line}`);
  if (lawFailures.length === 0) {
    // StarlingMonkey, on the law bundle componentized as the engine is.
    const smDir = await mkdtemp(join(tmpdir(), "tehas-engine-laws-sm-"));
    lawDirs.push(smDir);
    process.chdir(dir);
    const lawBuilt = await componentize(lawBundle, options);
    const world = [...lawBundle.matchAll(WORLD_IMPORT)].map((m) => m[2]);
    const map = {};
    for (const name of world) {
      map[name] = `./law-world/${name.replace(/[^A-Za-z0-9]/g, "-")}.js`;
    }
    // The law face answers `wasi:clocks/monotonic-clock` itself, in place
    // of jco's shim for that one interface (the stub below): a counter
    // that starts at 0 on each fresh instance and advances by
    // CLOCK_STEP_NS on every call, with `resolution` the same. The wall
    // clock and the random stay jco's real shims.
    const CLOCK_STUB = "./law-world/wasi-clocks-monotonic-clock.js";
    for (const name of ["wasi:clocks/monotonic-clock", "wasi:clocks/monotonic-clock@0.2.12"]) {
      map[name] = CLOCK_STUB;
    }
    const { files, imports } = await transpileBytes(lawBuilt.component, { name: "engine", map });
    const jsText = Buffer.from(files["engine.js"]).toString("utf8");
    // The laws' reading of the instance's memory: the bytes of every
    // linear memory and table its core instances export, each once, a
    // table element counted as a pointer of 8 bytes, as the operator's
    // limiter counts a run's memory against its cap. A linear memory never
    // shrinks, so after a face this is the face's peak.
    const coreInstances = [...jsText.matchAll(/^let (exports\d+);$/gm)].map((m) => m[1]);
    if (coreInstances.length === 0) {
      fail("jco's transpiled law engine holds no core instance this file can read the memory of");
    }
    files["engine.js"] = `${jsText}
export function lawMemory() {
  const seen = new Set();
  let bytes = 0;
  for (const instance of [${coreInstances.join(", ")}]) {
    for (const value of Object.values(instance ?? {})) {
      if (seen.has(value)) {
        continue;
      }
      if (value instanceof WebAssembly.Memory) {
        seen.add(value);
        bytes += value.buffer.byteLength;
      } else if (value instanceof WebAssembly.Table) {
        seen.add(value);
        bytes += value.length * 8;
      }
    }
  }
  return bytes;
}
`;
    for (const [file, contents] of Object.entries(files)) {
      await mkdir(dirname(join(smDir, file)), { recursive: true });
      await writeFile(join(smDir, file), contents);
    }
    // Each function of the law world logs its call before it throws, by
    // whatever route the engine reached it, and the laws read the log of
    // the instance they ask (`lawHostCalls`).
    await mkdir(join(smDir, "law-world"), { recursive: true });
    await writeFile(join(smDir, "law-world/calls.js"), "export const hostCalls = [];\n");
    for (const name of world) {
      const at = new RegExp(`^import \\{([^}]*)\\} from "${map[name].replace(/[.]/g, "\\.")}";$`, "m").exec(jsText);
      const names = at === null ? [] : at[1].split(",").map((n) => n.trim().split(/\s+as\s+/)[0]).filter((n) => n.length > 0);
      const stubs = names.map((n) =>
        /^[A-Z]/.test(n)
          ? `export class ${n} {}`
          : `export function ${n}() { hostCalls.push(${JSON.stringify(`${name} ${n}`)}); throw new Error("the law world holds no ${n}"); }`,
      );
      await writeFile(join(smDir, map[name]), `import { hostCalls } from "./calls.js";\n${stubs.join("\n")}\n`);
    }
    // The monotonic clock's law face (the map above): the stepped counter
    // the clock laws stand on, answering the names jco's transpiled engine
    // imports from this interface. `now` and `resolution` come from the
    // counter; every other name delegates to jco's real shim, as do the
    // wall clock and the random throughout. The counter is state of this
    // module, shared by all copies like the call log, which is why
    // `smCopy` resets it before each fresh instance.
    const clockAt = new RegExp(`^import \\{([^}]*)\\} from "${CLOCK_STUB.replace(/[.]/g, "\\.")}";$`, "m").exec(jsText);
    if (clockAt === null) {
      fail(`the transpiled law engine does not import the monotonic clock from ${CLOCK_STUB}, so the clock laws would have no stepped clock`);
    }
    const clockNames = clockAt[1].split(",").map((n) => n.trim().split(/\s+as\s+/)[0]).filter((n) => n.length > 0);
    const clockExports = clockNames.map((n) => {
      if (n === "now") {
        return "export function now() { const at = counter; counter += stepNs; return at; }";
      }
      if (n === "resolution") {
        return "export function resolution() { return stepNs; }";
      }
      if (!/^[A-Za-z_$][\w$]*$/.test(n)) {
        fail(`the transpiled law engine imports the odd name ${n} from the monotonic clock`);
      }
      return `export function ${n}(...args) { return monotonicClock.${n}(...args); }`;
    });
    await writeFile(join(smDir, CLOCK_STUB),
      'import { monotonicClock } from "@bytecodealliance/preview2-shim/clocks";\n' +
      "// The laws' stepped monotonic clock, in place of jco's shim for this\n" +
      `// one interface: ${CLOCK_STEP_NS} ns per call (laws.mjs, CLOCK_STEP_NS, says\n` +
      "// why this step and how the laws hold the face to it).\n" +
      "let counter = 0n;\n" +
      `let stepNs = ${CLOCK_STEP_NS}n;\n` +
      "export function lawClockReset() { counter = 0n; }\n" +
      "export function lawClockStep(step) { stepNs = BigInt(step); counter = 0n; }\n" +
      `${clockExports.join("\n")}\n`);
    const { hostCalls } = await import(pathToFileURL(join(smDir, "law-world/calls.js")).href);
    // The transpiled engine imports jco's WASI shims by package name.
    await symlink(join(dirname(fileURLToPath(import.meta.url)), "node_modules"), join(smDir, "node_modules"), "dir");
    const clockStub = await import(pathToFileURL(join(smDir, CLOCK_STUB)).href);
    const smUrl = pathToFileURL(join(smDir, "engine.js")).href;
    let instances = 0;
    const smCopy = async () => {
      // The clock is one module for all copies, as the call log is: each
      // fresh instance sees its counter from 0.
      clockStub.lawClockReset();
      const m = await import(`${smUrl}?copy=${(instances += 1)}`);
      const callsFrom = hostCalls.length;
      return {
        lawHostCalls: () => hostCalls.slice(callsFrom),
        parse: {
          parseFile(name, source, form) {
            try {
              return m.parse.parseFile(name, source, form);
            } catch (error) {
              // jco's bindings throw the error case itself, or an Error
              // that carries it as its payload.
              const payload =
                error && error.payload !== undefined
                  ? error.payload
                  : error !== null && typeof error === "object" && typeof error.tag === "string"
                    ? error
                    : undefined;
              const refusal = new Error(
                payload && payload.val && typeof payload.val.message === "string"
                  ? payload.val.message
                  : String((payload && payload.tag) ?? error),
              );
              refusal.payload = payload;
              throw refusal;
            }
          },
        },
        scriptLoader: {
          load(name, source) {
            try {
              m.scriptLoader.load(name, source);
            } catch (error) {
              throw error && error.payload !== undefined ? error.payload : error;
            }
          },
          loaded: () => m.scriptLoader.loaded(),
          unload: () => m.scriptLoader.unload(),
        },
        lawMemory: () => m.lawMemory(),
        lawClockStep: (step) => clockStub.lawClockStep(step),
        lawObserve: (request) => {
          try {
            return m.parse.parseFile("law:observe", request, "module")[0];
          } catch (error) {
            // An instance that trapped can never be entered again: the
            // law reads that as no observation.
            return null;
          }
        },
      };
    };
    lawFailures = (
      await check(smCopy, NEW_FUNCTION, {
        engine: "StarlingMonkey",
        memory: true,
        note: (line) => console.log(`engine: StarlingMonkey: ${line}`),
      })
    ).map((line) => `StarlingMonkey: ${line}`);
    if (imports.length === 0) {
      lawFailures.push("StarlingMonkey: the law build imports nothing, so it is not the engine's world");
    }
  }
} finally {
  for (const lawDir of lawDirs) {
    await rm(lawDir, { recursive: true, force: true });
  }
}
// Out of the try, so the temporary files above are gone before the build
// exits.
if (!Array.isArray(lawFailures) || lawFailures.length > 0) {
  fail(`the engine's laws failed:\n  ${(lawFailures ?? ["no answer"]).join("\n  ")}`);
}
// componentize-js takes the working directory as the base of the source's
// path, as jco runs it: the directory that holds engine.js.
process.chdir(dir);
const built = await componentize(bundle, options);
await writeFile(join(dir, "engine.wasm"), built.component);
