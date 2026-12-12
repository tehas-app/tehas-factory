// fast-check for the property tests of the page models, from the copy under
// test/vendor (test/vendor/VERSIONS), and check(), which runs a property at
// the pull request's number, or at the test's larger number when the release
// gate asks for it (TEHAS_PROPERTY_RUNS).
//
// The vendored fast-check imports pure-rand by bare name, as
// "pure-rand/generator/mersenne" and the like. node --test takes no import
// map, so a resolve hook gives each such name the vendored file that
// pure-rand's own exports name for an import, lib/esm/<name>.js. The vendored
// files keep the bytes npm published.
import assert from "node:assert/strict";
import { registerHooks } from "node:module";

const VENDOR = new URL("./vendor/", import.meta.url);

registerHooks({
  resolve(specifier, context, next) {
    const m = /^pure-rand\/([a-z]+\/[A-Za-z0-9]+)$/.exec(specifier);
    if (m) return { url: new URL(`pure-rand/lib/esm/${m[1]}.js`, VENDOR).href, format: "module", shortCircuit: true };
    const r = next(specifier, context);
    // No package.json says what the vendored files are: they are modules.
    return r.url.startsWith(VENDOR.href) ? { ...r, format: "module" } : r;
  },
});

const { default: fc } = await import(new URL("fast-check/lib/fast-check.js", VENDOR).href);
export default fc;

// A pull request runs this many cases of each property, from this seed, so a
// run is the same on every machine. A failure prints the seed and the shrunk
// input, as fast-check does by default.
export const SEED = 1207;
export const PULL_REQUEST_RUNS = 100;

// The basename of the test file that called check(): the first stack frame
// that is not this file. The release gate's properties job looks for one
// larger-number line per property test file, so a file that ran none is
// noticed.
function callerFile() {
  for (const frame of String(new Error().stack ?? "").split("\n").slice(1)) {
    const m = /([^/\\/()]+\.mjs)(?::\d+)*\)?$/.exec(frame);
    if (m && m[1] !== "fast_check.mjs") return m[1];
  }
  return "unknown";
}

// Checks a property. `larger` is the number of cases the release gate of a
// release candidate or a final runs instead (std4 §7); each test writes its
// own beside it. TEHAS_PROPERTY_RUNS is read at call time and picks the
// number: unset or empty runs the pull request's number, exactly "larger"
// runs the test's larger number and names it and the file on stderr (the
// release gate's properties job reads that line), and any other value
// throws, so a typo in the workflow cannot quietly run 100. The seed is
// fixed at both numbers, so the first 100 cases of a larger run are the
// pull request's.
export function check(property, larger) {
  assert.ok(Number.isSafeInteger(larger) && larger > PULL_REQUEST_RUNS, "the larger number of cases");
  const requested = process.env.TEHAS_PROPERTY_RUNS;
  let numRuns = PULL_REQUEST_RUNS;
  if (requested === "larger") {
    numRuns = larger;
    process.stderr.write(`tehas property tests: ${callerFile()} at the larger number ${larger}\n`);
  } else if (requested !== undefined && requested !== "") {
    throw new Error(`TEHAS_PROPERTY_RUNS holds ${JSON.stringify(requested)}: it is "larger" or unset or empty`);
  }
  fc.assert(property, { seed: SEED, numRuns });
}
