// Builds the plugin engine: StarlingMonkey through componentize-js, one
// component for the `engine` world of api/engine (operator spec, part 1).
// The world stands in `plugin`'s place, api/wit: it keeps the plugin's
// imports and the driver export the engine forwards to whichever plugin's
// JavaScript is loaded as text at run time, and adds `tehas:engine/parse`,
// which the engine answers itself: the operator's parse of one file's text
// without running any of it (the vetting of part 3, "Parse"). It is what
// `jco componentize --script-only --wit api/wit --world-name plugin
// --disable stdio http fetch-event --enable random clocks` writes as its
// engine, with four changes: the engine's bootstrap does not import the
// `types` interface, which holds only types (componentize-js makes no
// module for an interface with no functions, so jco's bootstrap, which
// imports every interface of the world, stops at its first line; a script
// gets an empty namespace for `types`, which is all the interface holds at
// run time); jco's parse export, which would forward to the loaded script,
// is replaced by the engine's own; jco's `load` is guarded so that the
// parse refuses once any script has been loaded on the instance (a loaded
// script shares the engine's realm and could change what the parser uses,
// so the parse answers only where none was ever loaded, and the operator
// instantiates one engine per vet); and the ECMAScript parser it parses
// with, the npm package acorn (MIT, its dist/acorn.mjs, the version
// package-lock.json pins), is read from the tree beside this file and
// bundled into the bootstrap. acorn builds a syntax tree from the source
// and runs none of it; StarlingMonkey exposes no primitive that compiles a
// module without evaluating one, so its own loader is no such answer. The
// parse names every import it can and refuses with the unnamed-import
// error the ones it cannot, so an answer is never silently short.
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
// parser was no longer the one this file changes; 64 usage.
import { createWorld } from "@bytecodealliance/jco-transpile";
import { componentize } from "@bytecodealliance/componentize-js";
import { _addPreopen, preopens } from "@bytecodealliance/preview2-shim/filesystem";
import { copyFile, mkdir, readFile, readdir, writeFile } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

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
// load that later failed or unloaded still refuses the parse. Matched
// exactly, and found exactly once, as the parse forward is.
const LOAD =
  /^const \$scriptLoader = \{\n  load\(name, source\) \{\n    let evaluate;\n/m;
const LOAD_GUARDED = `let $everLoaded = false;
const $scriptLoader = {
  load(name, source) {
    $everLoaded = true;
    let evaluate;
`;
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

/** Where \`node\` begins, in acorn's own count of UTF-16 code units. */
function $position(source, node) {
  const pos = Number.isInteger(node.start) ? node.start : 0;
  const at = node.loc && node.loc.start;
  return {
    line:
      at && Number.isInteger(at.line)
        ? at.line
        : source.slice(0, pos).split("\\n").length,
    column:
      at && Number.isInteger(at.column)
        ? at.column
        : pos - (source.lastIndexOf("\\n", pos - 1) + 1),
    offset: pos,
  };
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
function $specifiers(source, node, out, unnamed) {
  if (Array.isArray(node)) {
    for (const child of node) {
      $specifiers(source, child, out, unnamed);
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
    !out.includes(node.source.value)
  ) {
    out.push(node.source.value);
  }
  if (node.type === "ImportExpression") {
    const named = $named(node.source);
    if (named !== null) {
      if (!out.includes(named)) {
        out.push(named);
      }
    } else {
      unnamed.push({
        message:
          "an import() whose argument is no string literal: " +
          ((node.source && node.source.type) || "?"),
        position: $position(source, node),
      });
    }
  }
  for (const key of Object.keys(node)) {
    if (key !== "loc") {
      $specifiers(source, node[key], out, unnamed);
    }
  }
}

/** tehas:engine/parse parse-file: the specifiers the source names, or a
 * thrown Error whose \`payload\` is the variant case the WIT's
 * \`parse-error\` holds. The parse never answers a list that silently
 * misses an import the runtime would follow: a dynamic \`import\` it
 * cannot name is the error with its position, in either form (a script
 * has no \`import\` declarations, and its \`import()\` calls run). The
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
  try {
    ast = $acorn.parse(source, {
      ecmaVersion: "latest",
      sourceType: form === "script" ? "script" : "module",
      locations: true,
    });
  } catch (error) {
    const message = String(error.message ?? error);
    const pos = Number.isInteger(error.pos) ? error.pos : 0;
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
  $specifiers(source, ast, specifiers, unnamed);
  if (unnamed.length > 0) {
    // The earliest call in the source is the error: any one of them
    // refuses the file, and the first is the one its reader tripped on.
    unnamed.sort((a, b) => a.position.offset - b.position.offset);
    const failure = new Error(unnamed[0].message);
    failure.payload = { tag: "unnamed-import", val: unnamed[0] };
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
const bootstrap = engine.bootstrap
  .replace(TYPES, "const $1 = Object.freeze({});")
  .replace(PARSE, () => PARSE_NATIVE)
  .replace(LOAD, () => LOAD_GUARDED);

const acornText = await readFile(ACORN, "utf8");
if ((acornText.match(/^export /gm) ?? []).length !== 1 || !/^export \{[^}]*\bparse\b[^}]*\};\s*$/m.test(acornText)) {
  fail("the bundled acorn no longer ends in the one export line this file knows");
}
if (/^import /m.test(acornText)) {
  fail("the bundled acorn imports at the top level, and the engine's realm has nothing to resolve it");
}

await mkdir(dir, { recursive: true });
const witPath = join(dir, "engine.wit");
await writeFile(witPath, engine.wit);
const bundle = `${bootstrap}\n${acornText.replace(/^export \{[^}]*\};\s*$/m, "")}\nconst $acorn = { parse };\n${PARSE_IMPL}`;
await writeFile(join(dir, "engine.js"), bundle);
// componentize-js reads the WIT through the shim's filesystem, as jco grants it.
if (preopens.getDirectories().length === 0) {
  _addPreopen("/", "/");
}
// componentize-js takes the working directory as the base of the source's
// path, as jco runs it: the directory that holds engine.js.
process.chdir(dir);
const built = await componentize(bundle, {
  sourceName: "engine.js",
  witPath,
  worldName: engine.worldName,
  disableFeatures: ["stdio", "http", "fetch-event"],
  enableFeatures: ["clocks", "random"],
});
await writeFile(join(dir, "engine.wasm"), built.component);
