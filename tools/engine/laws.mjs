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
// strictly. These cases say what each face answers; a build with a failed
// law fails.
//
// `check(parse, scriptLoader, newFunction)` takes the `parse` and the
// `scriptLoader` of a node copy of the bundle, with the world's imports
// stubbed to frozen empty objects, and the build's guard for the line the
// loader compiles scripts with. It returns a list with one line per failed
// law. The load laws set the engine's loaded flag, so every parse law is
// asked before the first load.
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
  // its parameters. An optional call `eval?.(code)` counts too: when the
  // callee is the name `eval` and nothing shadows it, it is a direct eval.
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
    what: "the parse refuses the optional call eval?.()",
    name: "law/l5-eval-optional.js",
    source: 'eval?.("1 + 1");\n',
    expect: { tag: "unnamed-import", marker: "eval" },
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
    expect: { throws: false, loaded: "law/l6-good.js" },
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
];

/** What each face of the engine answers for every law, as failures.
 * `parse` is the bundle's `parse` export, `scriptLoader` its
 * `scriptLoader` export, and `newFunction` the build's guard for the
 * compiled line. */
function check(parse, scriptLoader, newFunction) {
  const failed = [];
  for (const c of CASES) {
    if (c.kind === "pure") {
      failed.push(...(c.run(newFunction) ?? []));
    }
  }
  for (const c of CASES) {
    if (c.kind !== "parse") {
      continue;
    }
    if (!parse || typeof parse.parseFile !== "function") {
      failed.push(`${c.law}: the copy exports no parse: ${c.what}`);
      continue;
    }
    let answered;
    let refusal;
    try {
      answered = parse.parseFile(c.name, c.source, c.form ?? "module");
    } catch (error) {
      refusal = error;
    }
    const label = `${c.law}: ${c.what}`;
    if (c.expect.tag === null) {
      if (refusal !== undefined) {
        failed.push(`${label}: the parse refused it: ${refusal.message}`);
      } else if (!Array.isArray(answered)) {
        failed.push(`${label}: the parse answered no list`);
      } else if (
        c.expect.specifiers !== undefined &&
        JSON.stringify(answered) !== JSON.stringify(c.expect.specifiers)
      ) {
        failed.push(`${label}: the parse answered ${JSON.stringify(answered)}, not ${JSON.stringify(c.expect.specifiers)}`);
      }
      continue;
    }
    const payload = refusal && refusal.payload;
    if (payload === undefined || payload === null) {
      failed.push(`${label}: the parse answered ${JSON.stringify(answered)}, not the ${c.expect.tag} error`);
    } else if (payload.tag !== c.expect.tag) {
      failed.push(`${label}: the parse answered ${payload.tag}, not ${c.expect.tag}`);
    } else if (
      c.expect.marker !== undefined &&
      (!payload.val || !payload.val.position || payload.val.position.offset !== c.source.indexOf(c.expect.marker))
    ) {
      failed.push(`${label}: the refusal names no position of the ${c.expect.marker}`);
    }
  }
  for (const c of CASES) {
    if (c.kind !== "load") {
      continue;
    }
    if (!scriptLoader || typeof scriptLoader.load !== "function") {
      failed.push(`${c.law}: the copy exports no scriptLoader: ${c.what}`);
      continue;
    }
    let thrown;
    try {
      scriptLoader.load(c.name, c.source);
    } catch (error) {
      thrown = String(error);
    }
    const label = `${c.law}: ${c.what}`;
    if (c.expect.throws) {
      if (thrown === undefined) {
        failed.push(`${label}: the load accepted it`);
      } else if (!thrown.includes(c.expect.messageIncludes)) {
        failed.push(`${label}: the load said "${thrown}", without "${c.expect.messageIncludes}"`);
      }
    } else if (thrown !== undefined) {
      failed.push(`${label}: the load refused it: ${thrown}`);
    } else if (scriptLoader.loaded() !== c.expect.loaded) {
      failed.push(`${label}: the engine loaded "${scriptLoader.loaded()}", not "${c.expect.loaded}"`);
    }
  }
  return failed;
}

export { CASES, check };
