// Builds the plugin engine: StarlingMonkey through componentize-js, one
// component for the `plugin` world of api/wit that loads each plugin's
// JavaScript as text at run time (operator spec, part 1). It is what
// `jco componentize --script-only --wit api/wit --world-name plugin
// --disable stdio http fetch-event --enable random clocks` writes as its
// engine, with one change: the engine's bootstrap does not import the
// `types` interface, which holds only types. componentize-js makes no module
// for an interface with no functions, so jco's bootstrap, which imports
// every interface of the world, stops at its first line. A script gets an
// empty namespace for `types`, which is all the interface holds at run time.
//
// .github/workflows/engine.yml runs it from this directory, after
// `npm ci --ignore-scripts` of the tree beside it, and then removes standard
// input and output with WASI-Virt and checks the imports that are left
// (`xtask engine-check`). Nothing here reaches the network.
//
// Usage: node build.mjs <wit dir> <out dir>
// Writes <out dir>/engine.wasm, and engine.wit and engine.js, the world and
// the bootstrap it was built from.
// Exit: 0 built; 1 the build failed or jco's bootstrap was not the one this
// file changes; 64 usage.
import { createWorld } from "@bytecodealliance/jco-transpile";
import { componentize } from "@bytecodealliance/componentize-js";
import { _addPreopen, preopens } from "@bytecodealliance/preview2-shim/filesystem";
import { mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";

const WORLD = "plugin";
const TYPES = /^import \* as (\$import\d+) from "tehas:plugin\/types@[^"]+";$/m;

const [wit, out, ...rest] = process.argv.slice(2);
if (!wit || !out || rest.length > 0) {
  console.error("engine: usage: node build.mjs <wit dir> <out dir>");
  process.exit(64);
}

const engine = await createWorld([{ path: resolve(wit), world: WORLD }], "starlingmonkey");
const found = engine.bootstrap.match(new RegExp(TYPES.source, "gm")) ?? [];
if (found.length !== 1) {
  console.error(`engine: jco's bootstrap imports tehas:plugin/types ${found.length} times, not once: this build no longer matches it`);
  process.exit(1);
}
const bootstrap = engine.bootstrap.replace(TYPES, "const $1 = Object.freeze({});");

const dir = resolve(out);
await mkdir(dir, { recursive: true });
const witPath = join(dir, "engine.wit");
await writeFile(witPath, engine.wit);
await writeFile(join(dir, "engine.js"), bootstrap);
// componentize-js reads the WIT through the shim's filesystem, as jco grants it.
if (preopens.getDirectories().length === 0) {
  _addPreopen("/", "/");
}
// componentize-js takes the working directory as the base of the source's
// path, as jco runs it: the directory that holds engine.js.
process.chdir(dir);
const built = await componentize(bootstrap, {
  sourceName: "engine.js",
  witPath,
  worldName: engine.worldName,
  disableFeatures: ["stdio", "http", "fetch-event"],
  enableFeatures: ["clocks", "random"],
});
await writeFile(join(dir, "engine.wasm"), built.component);
