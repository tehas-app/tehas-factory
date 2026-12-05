// Tests api/tehas-test.js, the test()/assert prelude a plugin builder bundles
// into dist/test/. In the engine its fake comes from the plugin-test world;
// here a loader hook gives it a stand-in that counts the resets.
//
//   node --test test/plugin_prelude_test.mjs
import assert from "node:assert/strict";
import { register } from "node:module";
import { test } from "node:test";

const hooks = `
export async function resolve(specifier, context, next) {
  if (specifier === "tehas:plugin/fake@2.0.0") {
    return {
      url: "data:text/javascript,export const reset = () => globalThis.TEHAS_FAKE.reset();",
      shortCircuit: true,
    };
  }
  return next(specifier, context);
}`;
register(`data:text/javascript,${encodeURIComponent(hooks)}`);

const fake = { resets: 0, reset() { this.resets += 1; } };
globalThis.TEHAS_FAKE = fake;
const prelude = await import("../api/tehas-test.js");
const { assert: check, tests } = prelude;

// A host function's failure, as componentize-js throws it.
function hostError(tag, val) {
  return Object.assign(new Error(`${tag}`), { payload: { tag, val } });
}

test("the prelude exports test, assert, fake and the tests export", () => {
  assert.deepEqual(Object.keys(prelude).sort(), ["assert", "fake", "test", "tests"]);
  assert.equal(typeof prelude.fake.reset, "function");
  assert.equal(typeof tests.run, "function");
});

test("run answers each case it picks with its failure, resetting the fake before each", () => {
  prelude.test("run: passes", () => check.ok(true));
  prelude.test("run: fails", () => check.equal(1, 2, "one is not two"));
  prelude.test("other: not picked", () => {});
  const before = fake.resets;
  assert.deepEqual(tests.run("run: "), [
    { name: "run: passes", failure: undefined },
    { name: "run: fails", failure: "one is not two: 1 is not 2" },
  ]);
  assert.equal(fake.resets - before, 2);
});

test("no filter runs every case in the order they were registered", () => {
  const names = tests.run(undefined).map((c) => c.name);
  assert.deepEqual(names.slice(0, 3), ["run: passes", "run: fails", "other: not picked"]);
});

test("a host error fails a case with its case and what it says", () => {
  prelude.test("host: not granted", () => {
    throw hostError("not-granted", "/state needs keep");
  });
  prelude.test("host: plain", () => {
    throw "a string";
  });
  assert.deepEqual(
    tests.run("host: ").map((c) => c.failure),
    ["not-granted: /state needs keep", "a string"],
  );
});

test("a body that answers a promise fails: cases are synchronous", () => {
  prelude.test("async: body", async () => {});
  assert.match(tests.run("async: ")[0].failure, /synchronous/);
});

test("test refuses a case with no name, no body or a name it has", () => {
  assert.throws(() => prelude.test("", () => {}), TypeError);
  assert.throws(() => prelude.test("refuse: body", "nope"), TypeError);
  prelude.test("refuse: twice", () => {});
  assert.throws(() => prelude.test("refuse: twice", () => {}), /twice/);
});

test("equal is Object.is and deepEqual compares bytes, arrays and records", () => {
  check.equal(NaN, NaN);
  assert.throws(() => check.equal(0, -0), /0 is not -0/);
  assert.throws(() => check.equal({}, {}), /is not/);
  check.deepEqual({ a: [1, new Uint8Array([2])], b: undefined }, { a: [1, new Uint8Array([2])], b: undefined });
  assert.throws(() => check.deepEqual(new Uint8Array([1]), new Uint8Array([2])), /Uint8Array\[1\]/);
  assert.throws(() => check.deepEqual({ a: 1 }, { a: 1, b: 2 }), /is not/);
  assert.throws(() => check.deepEqual([1], { 0: 1 }), /is not/);
  assert.throws(() => check.ok(0, "zero"), /zero/);
  assert.throws(() => check.fail("on purpose"), /on purpose/);
});

test("throws answers what was thrown and checks a host error's case", () => {
  const e = hostError("missing", "/product/x");
  assert.equal(check.throws(() => { throw e; }), e);
  assert.equal(check.throws(() => { throw e; }, "missing"), e);
  assert.throws(() => check.throws(() => { throw e; }, "refused"), /threw missing, not refused/);
  assert.throws(() => check.throws(() => {}), /did not throw/);
});
