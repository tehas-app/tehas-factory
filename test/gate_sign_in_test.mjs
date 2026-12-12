// The script of the plugin gate's sign-in page (POLL in
// console/plugin/src/gate/page.rs), run as a browser runs it: at the top
// level it polls the session and reloads once signed in; in a view's opaque
// frame it marks the page framed, so the prompt shows, and fetches nothing.
//
//   node --test test/gate_sign_in_test.mjs
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const rust = readFileSync(new URL("../console/plugin/src/gate/page.rs", import.meta.url), "utf8");
const literal = rust.match(/const POLL: &str = "((?:[^"\\]|\\.)*)";/s);
assert.ok(literal, "page.rs holds POLL");
const POLL = JSON.parse(`"${literal[1]}"`);

// Runs the script in a window of `origin` and says what it asked for.
function run(origin) {
  const fetched = [];
  const timers = [];
  let reloaded = 0;
  const root = { className: "" };
  const window = {
    self: { origin },
    document: { documentElement: root },
    location: { reload: () => { reloaded += 1; } },
    setInterval: (f, ms) => timers.push({ f, ms }),
    fetch: (url, init) => {
      fetched.push({ url, init });
      return Promise.resolve({ ok: true });
    },
  };
  new Function(...Object.keys(window), POLL)(...Object.values(window));
  return { fetched, timers, root, reloaded: () => reloaded };
}

test("in an opaque frame the page is marked framed and nothing is fetched", () => {
  const r = run("null");
  assert.equal(r.root.className, "framed");
  assert.equal(r.timers.length, 0);
  assert.equal(r.fetched.length, 0);
});

test("at the top level the page polls its session and reloads once signed in", async () => {
  const r = run("https://plugin-floorplan.example.org");
  assert.equal(r.root.className, "");
  assert.equal(r.timers.length, 1);
  assert.equal(r.timers[0].ms, 3000);
  r.timers[0].f();
  assert.deepEqual(r.fetched, [{ url: "/_session", init: { credentials: "same-origin" } }]);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(r.reloaded(), 1);
});
