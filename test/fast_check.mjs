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

// The raw module stays private to this file. What a test file holds is the
// frozen view below: fast-check's own runners, its global settings and its
// global plugin hook are refused there, so a property of a test file runs
// only through check(). The view is a frozen spread copy of the module, not
// a Proxy: the module defines each member as a non configurable accessor,
// and a proxy must hand out the target's own getter, so on a proxy over the
// module the descriptors still reach the raw runners: the get of "assert",
// __lookupGetter__ of "check" and Object.getOwnPropertyDescriptors all give
// the module's own function, and no trap can fix that. Spreading reads each
// member once into a plain data property, so no accessor is left to read,
// and every passed member stays identical to the module's own
// (fc.integer === rawFc.integer). The refused members are assert, check,
// configureGlobal, resetConfigureGlobal, readConfigureGlobal and
// installGlobalPlugin. They throw in every mode, not only at the larger
// number, so the pull request's tests hold it too. The refusal is an early
// message, not the guard: readConfigureGlobal hands out the module's live
// settings object, so a hand on the raw module can still cut a run short or
// install a plugin that skips the predicate. The guard is check() itself:
// it names every field the raw runner reads from the globals, so none of
// them reaches a run, and it counts the run back and refuses one that ran
// less than asked. A property run beside check() escapes the larger number
// and the line the gate counts. The view hands the rest through unchanged:
// the arbitraries, property, asyncProperty, sample, statistics and the
// model runners. sample and statistics run arbitraries, not properties, and
// no test of this repository uses them. A person could still loop a
// predicate over fc.sample by hand and so run cases outside check(); no law
// catches that, and none is asked for.
const { default: rawFc } = await import(new URL("fast-check/lib/fast-check.js", VENDOR).href);

function refused(key) {
  const why =
    key === "assert" || key === "check"
      ? `run the property through check() of test/fast_check.mjs, so the release gate's larger number reaches every property`
      : key === "installGlobalPlugin"
        ? `check() of test/fast_check.mjs runs every property with noGlobalPlugins, so a global plugin would not reach a run`
        : `a property's settings belong to check() of test/fast_check.mjs, which passes the seed and the number of cases`;
  return () => {
    throw new Error(`fc.${key} is refused: ${why}`);
  };
}

// The spread runs each accessor once, so every member of the copy is the
// module's own value as a data property; the six refused names are
// overwritten after it.
export default Object.freeze({
  ...rawFc,
  assert: refused("assert"),
  check: refused("check"),
  configureGlobal: refused("configureGlobal"),
  resetConfigureGlobal: refused("resetConfigureGlobal"),
  readConfigureGlobal: refused("readConfigureGlobal"),
  installGlobalPlugin: refused("installGlobalPlugin"),
});

// A pull request runs this many cases of each property, from this seed, so a
// run is the same on every machine. A failure prints the seed and the shrunk
// input, as fast-check does by default.
export const SEED = 1207;
export const PULL_REQUEST_RUNS = 100;

// The basename of the test file that called check(): the first stack frame
// that is not this file. The release gate's properties job looks for one
// larger-number line per property test file, so a file that ran none is
// noticed. check() takes it once, at entry: on the async path the count
// proof runs in a promise continuation, where the stack no longer holds the
// caller and this function would answer "unknown".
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
// pull request's. The run is proved by this file, not by the view: see the
// settings below and the requireRun pair.
export function check(property, larger) {
  assert.ok(Number.isSafeInteger(larger) && larger > PULL_REQUEST_RUNS, "the larger number of cases");
  // Taken once, here, while the stack still holds the caller, and passed
  // to the count proof, so the async path names the file too.
  const file = callerFile();
  const requested = process.env.TEHAS_PROPERTY_RUNS;
  let numRuns = PULL_REQUEST_RUNS;
  if (requested === "larger") {
    numRuns = larger;
    process.stderr.write(`tehas property tests: ${file} at the larger number ${larger}\n`);
  } else if (requested !== undefined && requested !== "") {
    throw new Error(`TEHAS_PROPERTY_RUNS holds ${JSON.stringify(requested)}: it is "larger" or unset or empty`);
  }
  // The raw runner reads {...readConfigureGlobal(), ...settings} (the
  // vendored fast-check.js, the check of src/check/runner/Runner.ts), so a
  // key here beats the globals even when its value is undefined: the
  // QualifiedParameters constructor (about line 1466 of the vendored file)
  // asks `p.<field> !== void 0` for each, and undefined then means its own
  // default, never a global. The fields not named here are no field of
  // that constructor, so the constructor never reads them. Two fields hold
  // a value that is not the constructor's own default: noGlobalPlugins is
  // true (the default is false), because the global plugin list is module
  // private and survives every handle the view refuses; markInterruptAsFailure
  // is true (the default is false), so a run cut short by an interrupt
  // fails with fast-check's own interrupt report; the count would refuse
  // it anyway, this only names the cause. All
  // the other named fields hold the constructor's own default, and seed and
  // numRuns hold this run's own values: the fixed seed and the asked
  // number, which are the run, not a setting to defend.
  const settings = {
    seed: SEED,
    numRuns,
    noGlobalPlugins: true,
    randomType: undefined, // readRandomType: xorshift128plus
    verbose: undefined, // readVerbose: 0, as an absent verbose means today
    maxSkipsPerRun: 100, // the constructor's default
    timeout: undefined, // safeTimeout: none
    skipAllAfterTimeLimit: undefined, // safeTimeout: none
    interruptAfterTimeLimit: undefined, // safeTimeout: none
    markInterruptAsFailure: true, // an interrupt is never a pass
    skipEqualValues: false,
    ignoreEqualValues: false,
    logger: undefined, // the default logs, and check() reports nothing
    path: "", // the constructor's default
    unbiased: false,
    examples: [], // the constructor's default
    endOnFailure: false,
    reporter: undefined, // no reporter, so a failed run throws (requireRun)
    asyncReporter: undefined,
    includeErrorInReport: false, // buildError's path: the error stays the cause
    noDefaultPlugins: false,
    plugins: [],
  };
  // The raw check, not assert: the RunDetails come back here and the
  // requireRun pair throws with them, so a run passes only on its own
  // count. An async property is handled as assert handled it: the run
  // comes back as a promise, and the proof follows its details.
  const out = rawFc.check(property, settings);
  if (property.isAsync()) return out.then((details) => requireRunAsync(details, numRuns, file));
  requireRun(out, numRuns, file);
}

// A failed run throws what assert would have thrown, on both paths: the
// sync one with the module's own defaultReportMessage, as its
// throwIfFailed does, and the async one with the awaited
// asyncDefaultReportMessage, as its asyncThrowIfFailed does, so a
// counterexample that is or holds a Promise, or carries
// fc.asyncToStringMethod, prints as it prints under assert (as
// Promise.resolve(50), not as a Promise of unknown state). Both build the error as the module's
// buildError does when includeErrorInReport is false: an Error with the
// message and the run's error as the cause. The message is fast-check's
// own, so it holds the seed and the shrunk counterexample. The failed
// check comes first: a run that failed on its last case reports the asked
// number and interrupted false, and is still a failed run. A run that did
// not fail still has to prove it ran: interrupted must be false, and the
// numRuns of a passing run is its count of successes (the vendored
// toRunDetails, about line 2139), which must be the asked number. A
// skipped case of fc.pre adds a predicate call to that, counted in
// numSkips, and no property of this repository uses fc.pre; a time limit
// could interrupt, and none is set. Anything else is a run this file will
// not report as a pass.
function requireRun(details, numRuns, file) {
  if (details.failed) throw new Error(rawFc.defaultReportMessage(details), { cause: details.errorInstance });
  requireCount(details, numRuns, file);
}

// The async arm, as the vendored asyncThrowIfFailed has it: the report
// message is awaited before the error is built, so the async stringifier
// sees the settled Promise values.
async function requireRunAsync(details, numRuns, file) {
  if (details.failed) throw new Error(await rawFc.asyncDefaultReportMessage(details), { cause: details.errorInstance });
  requireCount(details, numRuns, file);
}

function requireCount(details, numRuns, file) {
  if (details.interrupted || details.numRuns !== numRuns) {
    throw new Error(
      `check() of test/fast_check.mjs: ${file} asked ${numRuns} cases and the run did not prove them: numRuns ${details.numRuns}, numSkips ${details.numSkips}, interrupted ${details.interrupted}`,
    );
  }
}
