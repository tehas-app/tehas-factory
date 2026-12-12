// The laws of check(): TEHAS_PROPERTY_RUNS is read at call time. Unset or
// empty runs the pull request's number; exactly "larger" runs the test's
// larger number and writes one stderr line naming it; any other value
// throws, so a typo in the release gate's workflow cannot quietly run the
// pull request's number. The seed is fixed at both numbers. check() proves
// its own run: whatever the raw module's global settings and global plugins
// hold, a check() either runs the asked number of cases or throws. The
// larger numbers here are small on purpose: this file runs in the pull
// request's tests too.
import test from "node:test";
import assert from "node:assert/strict";
import fc, { check, PULL_REQUEST_RUNS } from "./fast_check.mjs";

// The raw vendored module, for the identity proof and for the tamper laws
// below: the guard is check()'s own settings and count, not the view's
// refusals, and the view refuses every handle to the module's global state,
// so a law that tampers with it needs the raw module the way this file
// already does. The law's vendored-import ban therefore skips this file;
// it also skips the helper, and the walk skips the vendor/ folder. The ban
// is a text match on each file, not a parse of its imports.
const { default: rawFc } = await import(
  new URL("vendor/fast-check/lib/fast-check.js", import.meta.url).href
);

function counting() {
  const seen = { n: 0 };
  const property = fc.property(fc.integer({ min: 0, max: 1000 }), () => {
    seen.n += 1;
    return true;
  });
  return [property, seen];
}

// Runs fn with TEHAS_PROPERTY_RUNS set to value (unset when undefined), and
// puts the previous state back.
function withEnv(value, fn) {
  const had = Object.hasOwn(process.env, "TEHAS_PROPERTY_RUNS");
  const saved = process.env.TEHAS_PROPERTY_RUNS;
  if (value === undefined) delete process.env.TEHAS_PROPERTY_RUNS;
  else process.env.TEHAS_PROPERTY_RUNS = value;
  try {
    return fn();
  } finally {
    if (had) process.env.TEHAS_PROPERTY_RUNS = saved;
    else delete process.env.TEHAS_PROPERTY_RUNS;
  }
}

// The stderr text fn wrote, kept from the terminal.
function captureStderr(fn) {
  const lines = [];
  const original = process.stderr.write;
  process.stderr.write = (chunk) => {
    lines.push(String(chunk));
    return true;
  };
  try {
    fn();
  } finally {
    process.stderr.write = original;
  }
  return lines.join("");
}

test("an unset TEHAS_PROPERTY_RUNS runs the pull request's number and writes nothing to stderr", () => {
  const [property, seen] = counting();
  const err = withEnv(undefined, () => captureStderr(() => check(property, 250)));
  assert.equal(seen.n, PULL_REQUEST_RUNS);
  assert.equal(err, "");
});

test("an empty TEHAS_PROPERTY_RUNS runs the pull request's number too", () => {
  const [property, seen] = counting();
  const err = withEnv("", () => captureStderr(() => check(property, 250)));
  assert.equal(seen.n, PULL_REQUEST_RUNS);
  assert.equal(err, "");
});

test('"larger" runs the test\'s larger number exactly', () => {
  const [property, seen] = counting();
  withEnv("larger", () => check(property, 250));
  assert.equal(seen.n, 250);
  const second = counting();
  withEnv("larger", () => check(second[0], 101));
  assert.equal(second[1].n, 101);
});

test('"larger" writes one stderr line naming the file and the number, and writes it nowhere else', () => {
  const [property] = counting();
  const err = withEnv("larger", () => captureStderr(() => check(property, 250)));
  assert.match(err, /^tehas property tests: fast_check_test\.mjs at the larger number 250\n$/);
  const clean = withEnv(undefined, () => captureStderr(() => check(property, 250)));
  assert.equal(clean, "");
});

test("any other value throws, naming the variable", () => {
  const [property] = counting();
  withEnv("yes", () => {
    assert.throws(() => check(property, 250), /TEHAS_PROPERTY_RUNS/);
  });
});

test("a larger number at or below the pull request's is refused at either number", () => {
  const [property] = counting();
  withEnv(undefined, () => {
    assert.throws(() => check(property, PULL_REQUEST_RUNS), /larger number/);
  });
  withEnv("larger", () => {
    assert.throws(() => check(property, 50), /larger number/);
  });
});

test("the view refuses fast-check's own runners, by any name and in either mode", () => {
  const message = /run the property through check\(\) of test\/fast_check\.mjs/;
  const property = fc.property(fc.boolean(), () => true);
  assert.throws(() => fc.assert(property, { numRuns: 2 }), message);
  assert.throws(() => fc["assert"](property, { numRuns: 2 }), message);
  const { assert: run } = fc;
  assert.throws(() => run(property, { numRuns: 2 }), message);
  assert.throws(() => fc.check(property, { numRuns: 2 }), message);
  const { check: runCheck } = fc;
  withEnv("larger", () => {
    assert.throws(() => runCheck(property, { numRuns: 2 }), message);
  });
});

test("the view passes every other member through, identical to the raw module's", () => {
  assert.equal(fc.integer, rawFc.integer);
  assert.equal(fc.property, rawFc.property);
  assert.equal(fc.asyncProperty, rawFc.asyncProperty);
  assert.equal(fc.sample, rawFc.sample);
  assert.equal(fc.statistics, rawFc.statistics);
  assert.equal(fc.__version, rawFc.__version);
});

// The message each refused name throws, matched by the laws below.
const REFUSED = {
  assert: /fc\.assert is refused: run the property through check\(\) of test\/fast_check\.mjs/,
  check: /fc\.check is refused: run the property through check\(\) of test\/fast_check\.mjs/,
  configureGlobal:
    /fc\.configureGlobal is refused: a property's settings belong to check\(\) of test\/fast_check\.mjs/,
  resetConfigureGlobal:
    /fc\.resetConfigureGlobal is refused: a property's settings belong to check\(\) of test\/fast_check\.mjs/,
  readConfigureGlobal:
    /fc\.readConfigureGlobal is refused: a property's settings belong to check\(\) of test\/fast_check\.mjs/,
  installGlobalPlugin:
    /fc\.installGlobalPlugin is refused: check\(\) of test\/fast_check\.mjs runs every property with noGlobalPlugins/,
};

// This law proves the refused members answer with a message when called.
// What makes a run safe is not this: it is the laws on check() below.
test("the view's refused global-state members throw their message when called, by any name and in either mode", () => {
  assert.throws(() => fc.configureGlobal({ interruptAfterTimeLimit: 5 }), REFUSED.configureGlobal);
  assert.throws(() => fc["configureGlobal"]({ interruptAfterTimeLimit: 5 }), REFUSED.configureGlobal);
  assert.throws(() => fc.resetConfigureGlobal(), REFUSED.resetConfigureGlobal);
  assert.throws(() => fc.readConfigureGlobal(), REFUSED.readConfigureGlobal);
  assert.throws(() => fc.installGlobalPlugin(() => ({})), REFUSED.installGlobalPlugin);
  const { configureGlobal: setGlobal, readConfigureGlobal: readGlobal } = fc;
  withEnv("larger", () => {
    assert.throws(() => setGlobal({ interruptAfterTimeLimit: 5 }), REFUSED.configureGlobal);
    assert.throws(() => readGlobal(), REFUSED.readConfigureGlobal);
  });
});

test("the view is frozen, and no descriptor or getter hands out a raw runner", () => {
  assert.ok(Object.isFrozen(fc), "the view is frozen");
  for (const name of [
    "assert",
    "check",
    "configureGlobal",
    "resetConfigureGlobal",
    "readConfigureGlobal",
    "installGlobalPlugin",
  ]) {
    const descriptor = Object.getOwnPropertyDescriptor(fc, name);
    assert.ok(descriptor, `${name} is there to refuse`);
    assert.equal(descriptor.get, undefined, `${name} is no accessor`);
    assert.throws(() => descriptor.value(), REFUSED[name]);
    assert.equal(fc.__lookupGetter__(name), undefined, `${name} answers to no getter`);
  }
  for (const [name, descriptor] of Object.entries(Object.getOwnPropertyDescriptors(fc))) {
    assert.equal(descriptor.get, undefined, `${name} keeps no getter`);
  }
});

test("check() sets no global settings: they are its own", () => {
  const [property] = counting();
  withEnv(undefined, () => check(property, 250));
  withEnv("larger", () => check(property, 250));
  const settings = rawFc.readConfigureGlobal();
  assert.equal(settings?.numRuns, undefined);
  assert.equal(settings?.interruptAfterTimeLimit, undefined);
});

// check() proves its own run whatever the module's globals hold.
// readConfigureGlobal hands out the live settings object, so these are the
// settings a hand on the raw module can put there without any refused
// call. A tampered value that reached the run would cut it below the asked
// number and still report a pass. Each law sets the tamper, runs at both
// numbers, and puts the globals back in the finally, so a failing law
// leaves no tamper behind. check() must then either have run the predicate
// exactly the asked number of times, or thrown. The tampered limits are 0
// on purpose: a leak then stops the run at once, instead of only when the
// cases happen to be slow.
function ranExactlyOrThrew(tamper, envValue, larger, asked) {
  const [property, seen] = counting();
  let error = null;
  rawFc.configureGlobal(tamper);
  try {
    withEnv(envValue, () => check(property, larger));
  } catch (e) {
    error = e;
  } finally {
    rawFc.resetConfigureGlobal();
  }
  if (error === null) assert.equal(seen.n, asked, `the predicate ran ${asked} times`);
}

const TAMPERS = [
  ["interruptAfterTimeLimit", { interruptAfterTimeLimit: 0 }],
  ["skipAllAfterTimeLimit", { skipAllAfterTimeLimit: 0 }],
  ["endOnFailure", { endOnFailure: true }],
  ["a global numRuns of 1", { numRuns: 1 }],
  [
    "all of them together",
    { interruptAfterTimeLimit: 0, skipAllAfterTimeLimit: 0, endOnFailure: true, numRuns: 1 },
  ],
];

for (const [what, tamper] of TAMPERS) {
  test(`a tampered global setting (${what}) cannot shorten a check() at either number`, () => {
    ranExactlyOrThrew(tamper, undefined, 250, PULL_REQUEST_RUNS);
    ranExactlyOrThrew(tamper, "larger", 250, 250);
  });
}

// A global plugin wraps every run that does not ask for noGlobalPlugins:
// armed, this one answers the runner with a pass and never calls the
// predicate, so a check() that merged the global plugin list would report
// 100 passes from 0 predicate calls. The module exports no way back out of
// installGlobalPlugin (its plugin arrays are module private), so the reset
// is the flag: disarmed, the plugin only passes the call to the run it
// wrapped. check() runs every property with noGlobalPlugins, so the armed
// plugin below must not reach its predicate at either number.
test("a global plugin that skips the predicate cannot shorten a check() at either number", () => {
  let skip = false;
  rawFc.installGlobalPlugin(() => ({
    decorateRun: (run) => (v) => (skip ? true : run(v)),
  }));
  try {
    skip = true;
    ranExactlyOrThrew({}, undefined, 250, PULL_REQUEST_RUNS);
    ranExactlyOrThrew({}, "larger", 250, 250);
  } finally {
    skip = false;
  }
});
