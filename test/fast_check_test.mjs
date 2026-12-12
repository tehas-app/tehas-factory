// The laws of check(): TEHAS_PROPERTY_RUNS is read at call time. Unset or
// empty runs the pull request's number; exactly "larger" runs the test's
// larger number and writes one stderr line naming it; any other value
// throws, so a typo in the release gate's workflow cannot quietly run the
// pull request's number. The seed is fixed at both numbers. The larger
// numbers here are small on purpose: this file runs in the pull request's
// tests too.
import test from "node:test";
import assert from "node:assert/strict";
import fc, { check, PULL_REQUEST_RUNS } from "./fast_check.mjs";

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
