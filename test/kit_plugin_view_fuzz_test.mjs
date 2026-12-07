// host/fun/kit/plugin-view.js, the fixed malformed corpus (#3352): the
// two decoders of the view channel (`isReady`, which decides whether a
// port message ends the loading state, and `address`, which decides
// whether a src is a foreign http address) read the committed corpus
// under fuzz/corpora/view_decoder_js/ and must answer every input with
// a value of their own type: never a throw, never a polluted object,
// never an address that carries credentials, never an equal-origin
// frame. `decode`, which reads every message of a view on its port
// (#3343), reads the same corpus and answers each value with ready, a
// press or a refusal by a code it knows, never a throw.
//
//   node --test test/kit_plugin_view_fuzz_test.mjs
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";

// The stubs the element's module needs before it can be imported at
// all, in the same shape kit_plugin_view_test.mjs uses.
globalThis.HTMLElement = class {
  static observedAttributes = [];
  constructor() {
    this.attrs = {};
  }
  setAttribute(k, v) {
    this.attrs[k] = String(v);
  }
  getAttribute(k) {
    return this.attrs[k] ?? null;
  }
  append() {}
  addEventListener() {}
};
globalThis.customElements = { define() {}, get: () => undefined };
globalThis.CustomEvent = class {
  constructor(type, init) {
    this.type = type;
    this.detail = init?.detail;
  }
};

const { address, isReady, decode, CODES } = await import("../host/fun/kit/plugin-view.js");

const ORIGIN = "https://good.test";
const corpus = new URL("../fuzz/corpora/view_decoder_js/", import.meta.url);

test("the ready decoder answers every corpus value with a plain boolean", () => {
  const dir = new URL("messages/", corpus);
  const files = readdirSync(dir).filter((f) => f.endsWith(".json"));
  assert.ok(files.length >= 15, "the message corpus ships with the kit");
  for (const file of files) {
    const text = readFileSync(new URL(file, dir), "utf8");
    let value;
    try {
      value = JSON.parse(text);
    } catch {
      // Not JSON: the port never delivers such a value to the decoder,
      // and the decoder must still not be asked to read it.
      continue;
    }
    const answer = isReady(value);
    assert.equal(typeof answer, "boolean", `${file} answered ${answer}`);
    assert.ok(!Object.prototype.polluted, `${file} polluted the prototypes`);
  }
  // Only the one shape is ready.
  assert.equal(isReady({ type: "ready", v: 1 }), true);
  assert.equal(isReady({ type: "ready", v: "1" }), false);
  assert.equal(isReady({ type: "ready", v: 1, junk: 2 }), false);
  assert.equal(isReady(null), false);
  assert.equal(isReady("ready"), false);
  assert.equal(isReady(1), false);
});

test("the message decoder answers every corpus value with ready, a press or a known refusal", () => {
  const dir = new URL("messages/", corpus);
  const files = readdirSync(dir).filter((f) => f.endsWith(".json"));
  /** @type {Record<string, string>} */
  const got = {};
  for (const file of files) {
    const text = readFileSync(new URL(file, dir), "utf8");
    let value;
    try {
      value = JSON.parse(text);
    } catch {
      continue;
    }
    let answer;
    assert.doesNotThrow(() => {
      answer = decode(value);
    }, file);
    if (answer.type === "refused") {
      assert.ok(Object.hasOwn(CODES, answer.code), `${file} refused with ${answer.code}`);
      got[file] = answer.code;
    } else {
      assert.ok(answer.type === "ready" || answer.type === "press", file);
      got[file] = answer.type;
    }
    assert.ok(!Object.prototype.polluted, `${file} polluted the prototypes`);
  }
  // Only the two well formed messages are taken.
  assert.deepEqual(
    Object.keys(got).filter((f) => got[f] === "ready" || got[f] === "press").sort(),
    ["press-v1.json", "ready-v1.json"],
  );
  for (const file of ["press-confirmed.json", "press-nonce-capitals.json", "press-args-array.json", "press-action-long.json", "press-v2.json", "press-proto-args.json", "press-deep-args.json", "proto-ready.json", "ready-v2.json"]) {
    assert.equal(got[file], "malformed", file);
  }
  for (const file of ["output-from-view.json", "module-from-view.json", "later-type.json"]) {
    assert.equal(got[file], "unknown", file);
  }
});

test("the address decoder never frames what it should not", () => {
  const lines = readFileSync(new URL("addresses.txt", corpus), "utf8").split("\n");
  assert.ok(lines.length >= 20, "the address corpus ships with the kit");
  for (const raw of lines) {
    let answer;
    assert.doesNotThrow(() => {
      answer = address(raw, ORIGIN);
    }, `address(${JSON.stringify(raw)}) threw`);
    assert.ok(answer === null || typeof answer === "string", `bad answer for ${raw}`);
    if (answer !== null) {
      const url = new URL(answer);
      assert.ok(url.protocol === "http:" || url.protocol === "https:", `${raw} is not http(s)`);
      assert.equal(url.username, "", `${raw} carries a user`);
      assert.equal(url.password, "", `${raw} carries a password`);
      assert.notEqual(url.origin, ORIGIN, `${raw} frames our own origin`);
    }
  }
  // The laws the corpus is built to prove.
  assert.equal(address(`https://good.test/view.js`, ORIGIN), null, "same origin never frames");
  assert.equal(address("javascript:alert(1)", ORIGIN), null, "no script URLs");
  assert.equal(address("data:text/html,<script>", ORIGIN), null, "no data URLs");
  assert.equal(address("https://user:pw@evil.test/x", ORIGIN), null, "no credentials");
  assert.equal(address("x".repeat(600), ORIGIN), null, "a 600-char word is not an address");
  assert.equal(address(null, ORIGIN), null, "not a string is not an address");
  assert.equal(address("https://evil.test/view.js", ORIGIN).startsWith("https://evil.test/"), true);
});
