// The laws of check(): TEHAS_PROPERTY_RUNS is read at call time. Unset or
// empty runs the pull request's number; exactly "larger" runs the test's
// larger number and writes one stderr line naming it; any other value
// throws, so a typo in the release gate's workflow cannot quietly run the
// pull request's number. The seed is fixed at both numbers. check() proves
// its own run: whatever the raw module's global settings and global plugins
// hold, a check() either runs the asked number of cases or throws. A failed
// run throws the message the raw module's own assert builds, on the sync and
// the async path alike. The larger numbers here are small on purpose: this
// file runs in the pull request's tests too.
import test from "node:test";
import assert from "node:assert/strict";
import fc, { check, PULL_REQUEST_RUNS, SEED } from "./fast_check.mjs";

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
// number. Each law sets the tamper, runs at both numbers, and puts the
// globals back in the finally, so a failing law leaves no tamper behind.
// The predicate must then have run exactly the asked number of times, and
// check() must not have thrown: a run that threw was cut short by the
// tamper as much as one that quietly ran less. The tampered limits are 0
// on purpose: a leak then stops the run at once, instead of only when the
// cases happen to be slow. endOnFailure has no row of its own here: it
// only nils the shrink stream of a FAILING run, so on these always-true
// predicates a leak would cut nothing and the count could not see it (the
// combined row holds it only beside settings the count does see); its own
// law is below, on a failing property.
function ranExactly(tamper, envValue, larger, asked) {
  const [property, seen] = counting();
  rawFc.configureGlobal(tamper);
  try {
    withEnv(envValue, () => check(property, larger));
  } finally {
    rawFc.resetConfigureGlobal();
  }
  assert.equal(seen.n, asked, `the predicate ran ${asked} times`);
}

const TAMPERS = [
  ["interruptAfterTimeLimit", { interruptAfterTimeLimit: 0 }],
  ["skipAllAfterTimeLimit", { skipAllAfterTimeLimit: 0 }],
  ["a global numRuns of 1", { numRuns: 1 }],
  [
    "all of them together",
    { interruptAfterTimeLimit: 0, skipAllAfterTimeLimit: 0, endOnFailure: true, numRuns: 1 },
  ],
];

for (const [what, tamper] of TAMPERS) {
  test(`a tampered global setting (${what}) cannot shorten a check() at either number`, () => {
    ranExactly(tamper, undefined, 250, PULL_REQUEST_RUNS);
    ranExactly(tamper, "larger", 250, 250);
  });
}

// A global plugin wraps every run that does not ask for noGlobalPlugins:
// armed, this one answers the runner with null, the shape of a pass, and
// never calls the predicate, so a check() that merged the global plugin
// list would report 100 passes from 0 predicate calls. The module exports
// no way back out of installGlobalPlugin (its plugin arrays are module
// private), so the reset is the flag: disarmed, the plugin only passes the
// call to the run it wrapped. check() runs every property with
// noGlobalPlugins, so the armed plugin below must not reach its predicate
// at either number.
test("a global plugin that skips the predicate cannot shorten a check() at either number", () => {
  let skip = false;
  rawFc.installGlobalPlugin(() => ({
    decorateRun: (run) => (v) => (skip ? null : run(v)),
  }));
  try {
    skip = true;
    ranExactly({}, undefined, 250, PULL_REQUEST_RUNS);
    ranExactly({}, "larger", 250, 250);
  } finally {
    skip = false;
  }
});

// The laws of the failed branch: a failed run must throw the message the
// raw module's own assert builds with the same seed and number, so the
// seed and the shrunk counterexample print as they print under assert. The
// sync path builds it with the module's defaultReportMessage, as
// throwIfFailed does; the async path awaits asyncDefaultReportMessage, as
// asyncThrowIfFailed does, which is what prints a counterexample that is
// or holds a Promise in its settled form. The two error instances must
// hold the thrown error as the cause, as buildError of the module does.

// A property that fails for values above 50, from the fixed seed: the
// first case of fc.integer at seed 1207 is above 50, and shrinking lands
// on 51, the least failing value. Fresh each law that runs it twice.
const ABOVE_50 = new Error("above 50");
function failingProperty() {
  return fc.property(fc.integer({ min: 0, max: 200 }), (n) => {
    if (n > 50) throw ABOVE_50;
    return true;
  });
}

test("a failing sync property throws the message rawFc.assert gives with the same seed and number", () => {
  let fromCheck = null;
  try {
    withEnv(undefined, () => check(failingProperty(), 250));
  } catch (error) {
    fromCheck = error;
  }
  assert.ok(fromCheck !== null, "check() throws on a failing property");
  let fromAssert = null;
  try {
    rawFc.assert(failingProperty(), { seed: SEED, numRuns: PULL_REQUEST_RUNS });
  } catch (error) {
    fromAssert = error;
  }
  assert.ok(fromAssert !== null, "rawFc.assert throws on the same property");
  assert.match(fromCheck.message, new RegExp(`\\{ seed: ${SEED}, `), "the message holds the seed");
  assert.match(fromCheck.message, /Counterexample: \[51\]/, "the message holds the shrunk counterexample");
  assert.equal(fromCheck.message, fromAssert.message);
  assert.equal(fromCheck.cause, ABOVE_50, "the thrown error is the cause");
  assert.equal(fromAssert.cause, ABOVE_50);
});

// The async arm of the same proof: a counterexample that holds a Promise
// must print settled ("Promise.resolve(50)"), as the awaited
// asyncDefaultReportMessage of the module prints it, and not as the sync
// stringifier sees it ("new Promise(() => {/*unknown*/})").
test("a failing async property whose counterexample holds a Promise throws the message rawFc.assert gives", async () => {
  const held = Promise.resolve(50);
  const failingAsync = () =>
    fc.asyncProperty(fc.constant(held), async () => {
      throw ABOVE_50;
    });
  let fromCheck = null;
  try {
    await withEnv(undefined, () => check(failingAsync(), 250));
  } catch (error) {
    fromCheck = error;
  }
  assert.ok(fromCheck !== null, "check() rejects on a failing async property");
  let fromAssert = null;
  try {
    await rawFc.assert(failingAsync(), { seed: SEED, numRuns: PULL_REQUEST_RUNS });
  } catch (error) {
    fromAssert = error;
  }
  assert.ok(fromAssert !== null, "rawFc.assert rejects on the same property");
  assert.match(fromCheck.message, new RegExp(`\\{ seed: ${SEED}, `), "the message holds the seed");
  assert.match(
    fromCheck.message,
    /Counterexample: \[Promise\.resolve\(50\)\]/,
    "the message holds the settled Promise counterexample",
  );
  assert.doesNotMatch(fromCheck.message, /new Promise/, "the Promise is not printed pending");
  assert.equal(fromCheck.message, fromAssert.message);
  assert.equal(fromCheck.cause, ABOVE_50, "the thrown error is the cause");
  assert.equal(fromAssert.cause, ABOVE_50);
});

// The failed check comes before the count: a run that failed on its LAST
// case reports the asked number and interrupted false, so the count alone
// would pass it. Without the failed branch this law does not throw.
test("a property that fails only on its last case still throws", () => {
  let seen = 0;
  const property = fc.property(fc.integer({ min: 0, max: 200 }), () => {
    seen += 1;
    if (seen === PULL_REQUEST_RUNS) throw ABOVE_50;
    return true;
  });
  assert.throws(
    () => withEnv(undefined, () => check(property, 250)),
    /Property failed after 100 tests/,
    "a run that failed on its last case is no pass",
  );
});

// The endOnFailure tamper, as its own law: the count laws cannot see this
// tamper (it nils the shrink stream of a failing run and cuts nothing),
// so this one fails a property under it and reads the counterexample. The
// tamper is first shown through the raw runner: with it reached, the
// counterexample is the first failing value, not the shrunk 51. check()
// must still shrink under the same tamper.
test("a tampered global endOnFailure cannot stop check() shrinking a failing run", () => {
  let tampered = null;
  rawFc.configureGlobal({ endOnFailure: true });
  try {
    rawFc.assert(failingProperty(), { seed: SEED, numRuns: PULL_REQUEST_RUNS });
  } catch (error) {
    tampered = error;
  } finally {
    rawFc.resetConfigureGlobal();
  }
  assert.ok(tampered !== null, "rawFc.assert throws on the failing property");
  assert.match(
    tampered.message,
    /Counterexample: \[(?!51\])\d+\]/,
    "the tamper is visible: without shrinking the counterexample is no 51",
  );

  let fromCheck = null;
  rawFc.configureGlobal({ endOnFailure: true });
  try {
    withEnv(undefined, () => check(failingProperty(), 250));
  } catch (error) {
    fromCheck = error;
  } finally {
    rawFc.resetConfigureGlobal();
  }
  assert.ok(fromCheck !== null, "check() throws on the failing property under the tamper");
  assert.match(
    fromCheck.message,
    /Counterexample: \[51\]/,
    "the counterexample is still shrunk under the tampered global",
  );
});
