// host/fun/kit/plugin-view.js, the view's channel: the messages of
// api/plugin-view-*.schema.json on each load's port, the limits on a view's
// messages, the single use nonces, the answer to the pressing load alone,
// and the confirms the element draws in its own page. A stub document stands
// for the page; the ports are node's own.
//
//   node --test test/kit_view_channel_test.mjs
import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

function node(tag) {
  return {
    tag, kids: [], attrs: {}, listeners: {}, style: {}, parent: null, hidden: false, textContent: "", className: "",
    rect: { x: 0, y: 0, width: 0, height: 0 },
    getBoundingClientRect() { return { ...this.rect }; },
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, f) { (this.listeners[type] ||= []).push(f); },
    append(...kids) { for (const k of kids) { k.parent = this; this.kids.push(k); } },
    remove() { if (this.parent) this.parent.kids = this.parent.kids.filter((k) => k !== this); this.parent = null; },
  };
}

class Base {
  constructor() {
    this.attrs = {};
    this.kids = [];
    this.style = {};
    this.fired = [];
  }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k] ?? null; }
  hasAttribute(k) { return k in this.attrs; }
  append(...kids) { for (const k of kids) { k.parent = this; this.kids.push(k); } }
  dispatchEvent(e) { this.fired.push(e); return true; }
  connect() { this.connectedCallback(); }
  disconnect() { this.disconnectedCallback(); }
}

// Every type the element ever listened to on the window, and the listeners it
// holds there now. A message listener would hear a sibling frame's messages.
const windowListeners = [];
let onWindow = [];
globalThis.addEventListener = (type, f) => {
  windowListeners.push(type);
  onWindow.push({ type, f });
};
globalThis.removeEventListener = (type, f) => {
  onWindow = onWindow.filter((l) => l.type !== type || l.f !== f);
};
// An event in the window, heard in its capture phase.
function inWindow(type, isTrusted = true) {
  for (const l of onWindow.filter((x) => x.type === type)) l.f({ type, isTrusted });
}
// The page's draws: a callback waits for the next draw().
let drawn = new Map();
let drawId = 0;
globalThis.requestAnimationFrame = (f) => {
  drawn.set(++drawId, f);
  return drawId;
};
globalThis.cancelAnimationFrame = (id) => drawn.delete(id);
function draw() {
  const now = drawn;
  drawn = new Map();
  for (const f of now.values()) f();
}
const defined = new Map();
globalThis.HTMLElement = Base;
globalThis.customElements = { define: (n, c) => defined.set(n, c), get: (n) => defined.get(n) };
globalThis.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };
globalThis.location = { origin: "https://example.org" };
globalThis.document = { createElement: (tag) => node(tag) };

const kit = await import("../host/fun/kit/plugin-view.js");
const { decode, measure, VERSION, MESSAGE_MAX, RATE, LOAD_MAX, HOST_MAX, DEPTH_MAX, CONFIRM_MS, CODES, RELAY_MAX, RELAY_CALLS, RELAY_STREAMS, LEFT_OUT_MAX, LEFT_OUT_BYTES } = kit;
const View = defined.get("tehas-plugin-view");
const SRC = "https://plugin-hoststats.example.org/host/";
const api = (name) => JSON.parse(readFileSync(new URL(`../api/${name}`, import.meta.url), "utf8"));

// Node delivers a port's messages on later turns of its loop.
async function settle() {
  for (let i = 0; i < 8; i++) await new Promise((r) => setImmediate(r));
}

const frames = (el) => el.kids.filter((k) => k.tag === "iframe");
const confirmBox = (el) => el.kids.find((k) => k.className === "tehas-plugin-view-confirm");
const buttons = (box) => box.kids.filter((k) => k.tag === "button");
// A person's click goes down, up and clicks in the window before the button
// hears it; a script's click is a click alone.
function click(button, isTrusted = true) {
  if (isTrusted) {
    inWindow("pointerdown");
    inWindow("pointerup");
  }
  inWindow("click", isTrusted);
  for (const f of button.listeners.click) f({ type: "click", isTrusted });
}

function driver(over = {}) {
  const calls = { press: [], file: [] };
  return {
    calls,
    actions: [
      { id: "refresh", label: "Refresh" },
      { id: "star", label: "Star the repository", person: true },
    ],
    press: async (p) => {
      calls.press.push(p);
      return { result: { hosts: 3 } };
    },
    file: async (d) => {
      calls.file.push(d);
    },
    ...over,
  };
}

// One element with a frame, its first load taken and the view's end of the
// port listened to.
function view(d = driver()) {
  const el = new View();
  el.attrs.name = "hoststats";
  el.attrs.src = SRC;
  el.driver = d;
  el.connect();
  return { el, d, ...next(el) };
}

// A load of the element's frame: the view's port and what comes on it.
function next(el) {
  const [frame] = frames(el);
  const posted = [];
  frame.contentWindow = { postMessage: (data, target, transfer) => posted.push({ data, transfer }) };
  for (const f of frame.listeners.load) f();
  const port = posted[0].transfer[0];
  const got = [];
  port.onmessage = (e) => got.push(e.data);
  return { frame, port, got };
}

async function ready(v) {
  v.port.postMessage({ type: "ready", v: 1 });
  await settle();
  return v.got.at(-1).next;
}

function done(v) {
  v.el.disconnect();
  v.port.close();
}

test("the limits are the host's numbers of the spec", () => {
  assert.equal(VERSION, 1);
  assert.equal(MESSAGE_MAX, 64 * 1024);
  assert.equal(RATE, 20);
  assert.equal(LOAD_MAX, 2000);
  assert.equal(HOST_MAX, 1024 * 1024);
  assert.equal(DEPTH_MAX, 32);
  assert.equal(CONFIRM_MS, 500);
  assert.equal(RELAY_MAX, 16 * 1024 * 1024);
  assert.equal(RELAY_CALLS, 8);
  assert.equal(RELAY_STREAMS, 4);
  assert.equal(LEFT_OUT_MAX, 200);
  assert.equal(LEFT_OUT_BYTES, 256 * 1024);
  assert.deepEqual(Object.keys(CODES), ["malformed", "unknown", "too-large", "too-many", "busy", "nonce", "action", "refused", "failed"]);
  for (const text of Object.values(CODES)) assert.ok(text.length >= 1 && text.length <= 140);
});

test("the samples of a view's messages are what the element takes", () => {
  assert.deepEqual(decode(api("plugin-view-ready.sample.json")), { type: "ready" });
  const press = api("plugin-view-press.sample.json");
  assert.deepEqual(decode(press), { type: "press", action: press.action, nonce: press.nonce, args: press.args });
});

test("the element's messages have the fields of their samples, and its nonces their pattern", async () => {
  const v = view();
  const first = await ready(v);
  assert.deepEqual(Object.keys(v.got[0]).sort(), Object.keys(api("plugin-view-context.sample.json")).sort());
  // The context comes first on each ready; the rest of this law is the press's.
  v.got.shift();
  const out = v.got[0];
  assert.deepEqual(Object.keys(out).sort(), Object.keys(api("plugin-view-output.empty.json")).sort());
  assert.deepEqual({ ...out, next: "" }, { ...api("plugin-view-output.empty.json"), next: "" });
  assert.match(first, /^[0-9a-f]{32}$/);
  v.el.output({ run: { id: "20261207T101500Z-3", at: "2026-12-07T10:15:04Z" }, files: { "a.txt": "x" } });
  await settle();
  assert.deepEqual(Object.keys(v.got[1]).sort(), Object.keys(api("plugin-view-output.sample.json")).sort());
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: v.got[1].next, args: {} });
  await settle();
  assert.deepEqual(Object.keys(v.got[2]).sort(), Object.keys(api("plugin-view-answer.result.json")).sort());
  v.port.postMessage({ type: "press", v: 1, action: "nothing", nonce: v.got[2].next, args: {} });
  await settle();
  assert.deepEqual(Object.keys(v.got[3]).sort(), Object.keys(api("plugin-view-answer.refused.json")).sort());
  v.port.postMessage({ type: "ready" });
  await settle();
  assert.deepEqual(Object.keys(v.got[4]).sort(), Object.keys(api("plugin-view-error.sample.json")).sort());
  for (const m of v.got) {
    assert.equal(m.v, 1);
    if (m.next) assert.match(m.next, /^[0-9a-f]{32}$/);
  }
  assert.equal(new Set(v.got.filter((m) => m.next).map((m) => m.next)).size, 4);
  done(v);
});

test("a malformed message is refused by name, whatever its shape", () => {
  const nonce = "5f0c2a9e4b7d13c86a2e9f01d4b3c7a8";
  const press = { type: "press", v: 1, action: "refresh", nonce, args: {} };
  const deep = (n) => (n === 0 ? 1 : [deep(n - 1)]);
  const hole = [1, , 2]; // eslint-disable-line no-sparse-arrays
  for (const [m, why] of [
    [null, "null"],
    [undefined, "undefined"],
    ["ready", "a string"],
    [1, "a number"],
    [[{ type: "ready", v: 1 }], "an array"],
    [{ v: 1 }, "no type"],
    [{ type: "ready" }, "no version"],
    [{ type: "ready", v: 2 }, "a later version"],
    [{ type: "ready", v: "1" }, "a version as text"],
    [{ type: "ready", v: 1, x: 1 }, "a field of its own"],
    [{ ...press, confirmed: true }, "a press that says it is confirmed"],
    [{ ...press, confirm: { label: "Refresh" } }, "a press that draws its own confirm"],
    [{ ...press, action: "Refresh" }, "an action not of the manifest's grammar"],
    [{ ...press, action: "a".repeat(17) }, "an action too long"],
    [{ ...press, nonce: nonce.toUpperCase() }, "a nonce in capitals"],
    [{ ...press, nonce: 7 }, "a nonce not text"],
    [{ ...press, args: [] }, "args an array"],
    [{ ...press, args: null }, "args null"],
    [{ ...press, args: { at: new Date(0) } }, "args holding a date"],
    [{ ...press, args: { n: NaN } }, "args holding NaN"],
    [{ ...press, args: { n: Infinity } }, "args holding an infinity"],
    [{ ...press, args: { n: 1n } }, "args holding a big integer"],
    [{ ...press, args: { a: hole } }, "args holding a hole"],
    [{ ...press, args: { a: new Map() } }, "args holding a map"],
    [{ ...press, args: { a: new Uint8Array(2) } }, "args holding bytes"],
    [{ ...press, args: { a: deep(DEPTH_MAX) } }, "args nested past the depth"],
    [Object.assign(Object.create({ type: "ready", v: 1 })), "fields on the prototype"],
  ]) {
    assert.deepEqual(decode(m), { type: "refused", code: "malformed" }, why);
  }
  assert.deepEqual(decode({ ...press, args: { a: deep(DEPTH_MAX - 3) } }).type, "press", "nested within the depth");
  assert.deepEqual(decode({ type: "ready", v: 1 }, [{}]), { type: "refused", code: "malformed" }, "a transferred port");
  const proto = JSON.parse('{"type":"ready","v":1,"__proto__":{"x":1}}');
  assert.deepEqual(decode(proto), { type: "refused", code: "malformed" }, "a __proto__ field");
  const args = JSON.parse('{"type":"press","v":1,"action":"refresh","nonce":"5f0c2a9e4b7d13c86a2e9f01d4b3c7a8","args":{"__proto__":{"x":1}}}');
  assert.deepEqual(decode(args), { type: "refused", code: "malformed" }, "a __proto__ argument");
  assert.equal(Object.prototype.x, undefined);
});

test("a type the element does not take from a view is unknown, not a crash", () => {
  for (const type of ["port", "output", "answer", "error", "module", "later", ""]) {
    assert.deepEqual(decode({ type, v: 1 }), { type: "refused", code: "unknown" }, type);
  }
});

test("a message of 65536 bytes is taken and one byte more is too large, counted in bytes not characters", () => {
  const press = (fill) => ({ type: "press", v: 1, action: "refresh", nonce: "5f0c2a9e4b7d13c86a2e9f01d4b3c7a8", args: { p: fill } });
  const base = new TextEncoder().encode(JSON.stringify(press(""))).length;
  const at = press("x".repeat(MESSAGE_MAX - base));
  assert.equal(measure(at, MESSAGE_MAX), MESSAGE_MAX);
  assert.equal(decode(at).type, "press");
  assert.deepEqual(decode(press("x".repeat(MESSAGE_MAX - base + 1))), { type: "refused", code: "too-large" });
  // Two bytes a character: half as many characters fill it.
  const even = MESSAGE_MAX - base;
  assert.equal(decode(press("é".repeat(even / 2))).type, "press");
  assert.deepEqual(decode(press("é".repeat(even / 2) + "x")), { type: "refused", code: "too-large" });
  // A message far past the limit is refused before it is written out.
  assert.equal(measure({ a: "x".repeat(10 * MESSAGE_MAX) }, MESSAGE_MAX), MESSAGE_MAX + 1);
  assert.equal(measure(Array(10 * MESSAGE_MAX).fill(0), MESSAGE_MAX), MESSAGE_MAX + 1);
});

test("an oversized message on the port is dropped with too-large, and the view keeps its nonce", async () => {
  const v = view();
  const nonce = await ready(v);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: { p: "x".repeat(MESSAGE_MAX) } });
  await settle();
  assert.deepEqual(v.got.at(-1), { type: "error", v: 1, code: "too-large", text: CODES["too-large"] });
  assert.equal(v.d.calls.press.length, 0);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
  await settle();
  assert.equal(v.got.at(-1).type, "answer");
  done(v);
});

test("twenty messages a second are taken and the twenty first is too many; the next second takes more", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    for (let i = 0; i < RATE; i++) v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    // Each ready is answered with the context and the output.
    assert.equal(v.got.length, 2 * RATE);
    assert.ok(v.got.every((m) => m.type === "output" || m.type === "context"));
    v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.deepEqual(v.got.at(-1), { type: "error", v: 1, code: "too-many", text: CODES["too-many"] });
    mock.timers.tick(999);
    v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(v.got.at(-1).code, "too-many", "a dropped message counts in its second");
    mock.timers.tick(1000);
    v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(v.got.at(-1).type, "output");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("two thousand messages a load are taken and the next is too many, until a new load", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    // A second's worth at a time, each heard before the clock moves on.
    for (let i = 0; i < LOAD_MAX / RATE; i++) {
      mock.timers.tick(1000);
      for (let j = 0; j < RATE; j++) v.port.postMessage({ type: "ready", v: 1 });
      await settle();
    }
    await settle();
    assert.equal(v.got.length, 2 * LOAD_MAX);
    assert.ok(v.got.every((m) => m.type === "output" || m.type === "context"));
    mock.timers.tick(1000);
    v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(v.got.at(-1).code, "too-many");
    const fresh = next(v.el);
    fresh.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(fresh.got.at(-1).type, "output");
    done(v);
    fresh.port.close();
  } finally {
    mock.timers.reset();
  }
});

test("one press is in flight at a time: a second is busy and keeps nothing of the first", async () => {
  let release;
  const d = driver({ press: (p) => { d.calls.press.push(p); return new Promise((r) => { release = r; }); } });
  const v = view(d);
  const nonce = await ready(v);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
  await settle();
  v.el.output({ run: null, files: { "a.txt": "new" } });
  await settle();
  const pushed = v.got.at(-1).next;
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: pushed, args: {} });
  await settle();
  assert.deepEqual(v.got.at(-1), { type: "error", v: 1, code: "busy", text: CODES.busy });
  assert.equal(d.calls.press.length, 1);
  release({ result: 1 });
  await settle();
  const answer = v.got.at(-1);
  assert.equal(answer.type, "answer");
  assert.equal(answer.nonce, nonce);
  assert.equal(answer.result, 1);
  // The answer's nonce revokes the output's.
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: pushed, args: {} });
  await settle();
  assert.equal(v.got.at(-1).code, "nonce");
  done(v);
});

test("one press is in flight across loads: a view that loads again mid run cannot press until the run ends", async () => {
  let release;
  const d = driver({ press: (p) => { d.calls.press.push(p); return new Promise((r) => { release = r; }); } });
  const v = view(d);
  const nonce = await ready(v);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
  await settle();
  const fresh = next(v.el);
  const pushed = await ready(fresh);
  fresh.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: pushed, args: {} });
  await settle();
  assert.deepEqual(fresh.got.at(-1), { type: "error", v: 1, code: "busy", text: CODES.busy });
  const again = next(v.el);
  const third = await ready(again);
  again.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: third, args: {} });
  await settle();
  assert.equal(again.got.at(-1).code, "busy");
  assert.equal(d.calls.press.length, 1, "exactly one run in flight");
  release({ result: 1 });
  await settle();
  again.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: third, args: {} });
  await settle();
  assert.equal(d.calls.press.length, 2, "the busy press kept its nonce, and the run is over");
  release({ result: 2 });
  await settle();
  assert.equal(again.got.at(-1).type, "answer");
  assert.equal(again.got.at(-1).result, 2);
  done(v);
  fresh.port.close();
  again.port.close();
});

test("an element given another plugin keeps nothing of the one before: no output, no driver", async () => {
  const a = driver();
  const v = view(a);
  await ready(v);
  v.el.output({ run: { id: "a-1", at: "2026-12-07T10:15:04Z" }, files: { "secret.txt": "plugin A only" } });
  await settle();
  for (const [attr, value] of [["src", "https://plugin-other.example.org/view/"], ["name", "other"]]) {
    const before = v.el.getAttribute(attr);
    v.el.setAttribute(attr, value);
    v.el.attributeChangedCallback(attr, before, value);
  }
  assert.equal(v.el.driver, null);
  const b = next(v.el);
  const nonce = await ready(b);
  assert.deepEqual({ ...b.got.at(-1), next: "" }, { type: "output", v: 1, run: null, files: {}, next: "" });
  b.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
  await settle();
  assert.deepEqual(b.got.at(-1).error, { code: "action", text: CODES.action }, "B's nonce presses nothing of A's");
  assert.equal(a.calls.press.length, 0);
  // A name changed alone resets too, and the page's own driver for B is kept.
  const own = driver();
  v.el.driver = own;
  v.el.setAttribute("name", "third");
  v.el.attributeChangedCallback("name", "other", "third");
  assert.equal(v.el.driver, null);
  v.el.driver = own;
  const c = next(v.el);
  const cn = await ready(c);
  c.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: cn, args: {} });
  await settle();
  assert.equal(c.got.at(-1).result.hosts, 3);
  assert.equal(own.calls.press.length, 1);
  done(v);
  b.port.close();
  c.port.close();
});

test("a nonce is single use: a replay, a guess, a stale one and a press before ready are refused", async () => {
  const v = view();
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: "0".repeat(32), args: {} });
  await settle();
  assert.equal(v.got.at(-1).code, "nonce", "before ready no nonce is issued");
  const first = await ready(v);
  const second = await ready(v);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: first, args: {} });
  await settle();
  assert.equal(v.got.at(-1).code, "nonce", "a nonce revoked by a later one");
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: second, args: { n: 1 } });
  await settle();
  assert.equal(v.got.at(-1).type, "answer");
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: second, args: { n: 2 } });
  await settle();
  assert.deepEqual(v.got.at(-1), { type: "error", v: 1, code: "nonce", text: CODES.nonce }, "a replay");
  assert.deepEqual(v.d.calls.press.map((p) => p.args), [{ n: 1 }]);
  done(v);
});

test("a revoked port: the old load's messages and nonces do nothing on the new load, and nothing answers them", async () => {
  const v = view();
  const old = await ready(v);
  const fresh = next(v.el);
  await settle();
  const before = v.got.length;
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: old, args: {} });
  v.port.postMessage({ type: "ready", v: 1 });
  await settle();
  assert.equal(v.got.length, before, "a revoked port is answered no more");
  assert.equal(v.d.calls.press.length, 0);
  fresh.port.postMessage({ type: "ready", v: 1 });
  await settle();
  fresh.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: old, args: {} });
  await settle();
  assert.equal(fresh.got.at(-1).code, "nonce", "a nonce of another load");
  assert.equal(v.d.calls.press.length, 0);
  done(v);
  fresh.port.close();
});

test("a press's answer goes only to the load that pressed: a new load before it ends gets nothing of it", async () => {
  let release;
  const d = driver({ press: (p) => { d.calls.press.push(p); return new Promise((r) => { release = r; }); } });
  const v = view(d);
  const nonce = await ready(v);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
  await settle();
  const fresh = next(v.el);
  fresh.port.postMessage({ type: "ready", v: 1 });
  await settle();
  const count = fresh.got.length;
  release({ result: "for the old load" });
  await settle();
  assert.equal(fresh.got.length, count);
  assert.ok(!v.got.some((m) => m.type === "answer"));
  done(v);
  fresh.port.close();
});

test("a sibling frame cannot speak on the channel: the element hears no window message and one element's nonce is nothing to another", async () => {
  const a = view();
  const b = view();
  const nonceA = await ready(a);
  await ready(b);
  assert.ok(!windowListeners.includes("message"));
  b.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: nonceA, args: {} });
  await settle();
  assert.equal(b.got.at(-1).code, "nonce");
  assert.equal(b.d.calls.press.length, 0);
  assert.equal(a.d.calls.press.length, 0);
  done(a);
  done(b);
});

test("a press of an action that acts as the person runs only after the element's confirm, clicked by a person", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const box = confirmBox(v.el);
    assert.ok(box, "the element draws a confirm");
    assert.equal(box.attrs.role, "alertdialog");
    assert.equal(box.kids[0].textContent, "hoststats asks to act as you: Star the repository.");
    assert.equal(v.frame.hidden, true, "the frame is hidden under the confirm");
    assert.equal(v.d.calls.press.length, 0);
    const [run] = buttons(box);
    assert.equal(run.textContent, "Run");
    mock.timers.tick(CONFIRM_MS);
    click(run, false);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click a script made confirms nothing");
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 1);
    assert.equal(confirmBox(v.el), undefined);
    assert.equal(v.frame.hidden, false);
    assert.equal(v.got.at(-1).type, "answer");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a confirm takes no click in its first half second, a click too soon holds it off again, and cancel refuses the press", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const [run, cancel] = buttons(confirmBox(v.el));
    mock.timers.tick(CONFIRM_MS - 1);
    click(run);
    await settle();
    assert.ok(confirmBox(v.el), "a click too soon is not taken");
    mock.timers.tick(1);
    click(cancel);
    await settle();
    assert.ok(confirmBox(v.el), "nor one right after it");
    mock.timers.tick(CONFIRM_MS);
    click(cancel);
    await settle();
    assert.equal(v.d.calls.press.length, 0);
    const answer = v.got.at(-1);
    assert.deepEqual(answer.error, { code: "refused", text: CODES.refused });
    assert.equal(answer.nonce, nonce);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a click stream at the yes button's spot every 100 ms never runs the action; it runs only after a quiet half second", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const [run] = buttons(confirmBox(v.el));
    assert.deepEqual(onWindow.map((l) => l.type).sort(), ["blur", "click", "focus", "pointerdown", "pointerup", "scroll"], "the confirm hears these in the window");
    for (let i = 0; i < 50; i++) {
      mock.timers.tick(100);
      click(run);
      await settle();
    }
    assert.ok(confirmBox(v.el), "five seconds of clicks confirm nothing");
    assert.equal(v.d.calls.press.length, 0);
    // A pointer event in the page, outside the button, holds it off as well.
    mock.timers.tick(CONFIRM_MS - 1);
    inWindow("pointerup");
    mock.timers.tick(CONFIRM_MS - 1);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click under half a second after any pointer event");
    mock.timers.tick(CONFIRM_MS);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 1, "taken after a quiet half second");
    assert.equal(confirmBox(v.el), undefined);
    assert.equal(onWindow.length, 0, "the window is not listened to once the confirm is gone");
    assert.equal(drawn.size, 0, "nor the draws");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a cancel holds off the next confirm: a press right after it is refused and draws none", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    let nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(v.el))[1]);
    await settle();
    nonce = v.got.at(-1).next;
    mock.timers.tick(CONFIRM_MS - 1);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    assert.equal(confirmBox(v.el), undefined, "no fresh confirm right after a cancel");
    assert.deepEqual(v.got.at(-1).error, { code: "refused", text: CODES.refused });
    nonce = v.got.at(-1).next;
    mock.timers.tick(1);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const [run] = buttons(confirmBox(v.el));
    mock.timers.tick(CONFIRM_MS);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 1);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

// A press inside another frame is heard only in that frame's document. What
// reaches the page is focus moving into and out of the frame, and the page
// changing under the pointer: a frame hides, and the confirm moves.
test("a click stream the window does not hear, then the Run button arriving under the pointer, never runs the action; only a quiet half second after the last of it does", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const box = confirmBox(v.el);
    const [run] = buttons(box);
    mock.timers.tick(CONFIRM_MS);
    for (let i = 0; i < 20; i++) {
      mock.timers.tick(100);
      inWindow("blur");
      inWindow("focus");
    }
    mock.timers.tick(100);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click 100 ms after focus moved");
    mock.timers.tick(CONFIRM_MS);
    box.rect = { x: 0, y: 120, width: 300, height: 80 };
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click on a box that moved under the pointer since it was last seen");
    mock.timers.tick(CONFIRM_MS);
    inWindow("blur");
    mock.timers.tick(CONFIRM_MS - 1);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click under half a second after the last blur");
    mock.timers.tick(CONFIRM_MS);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 1, "taken after a quiet half second");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a page scroll or a move of the confirm's box between draws during the delay arms it again", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const box = confirmBox(v.el);
    const [run] = buttons(box);
    mock.timers.tick(CONFIRM_MS - 100);
    inWindow("scroll");
    mock.timers.tick(CONFIRM_MS - 1);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click under half a second after a scroll");
    mock.timers.tick(CONFIRM_MS);
    draw();
    mock.timers.tick(100);
    box.rect = { x: 0, y: -150, width: 300, height: 80 };
    draw();
    mock.timers.tick(CONFIRM_MS - 1);
    draw();
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0, "a click under half a second after the box moved between draws");
    mock.timers.tick(CONFIRM_MS);
    draw();
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 1, "taken after a quiet half second with the box still");
    assert.equal(drawn.size, 0, "no draw is watched once the confirm is gone");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("every other view's frame is hidden while a confirm shows, and shown again when it settles: yes, no, or taken away", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  const covered = (f) => f.style.visibility === "hidden" && f.style.pointerEvents === "none";
  try {
    const a = view();
    const b = view();
    const c = view();
    let nonce = await ready(a);
    await ready(b);
    await ready(c);
    const confirm = async () => {
      a.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
      await settle();
      assert.ok(confirmBox(a.el));
      assert.equal(a.frame.hidden, true, "its own frame is hidden");
      assert.ok(!covered(a.frame), "its own frame is not covered as another's");
      assert.ok(covered(b.frame) && covered(c.frame), "every other view's frame is hidden and takes no pointer");
    };
    const shown = (why) => {
      assert.equal(confirmBox(a.el), undefined);
      for (const f of [b.frame, c.frame]) {
        assert.equal(f.style.visibility, "", why);
        assert.equal(f.style.pointerEvents, "", why);
      }
    };
    await confirm();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(a.el))[0]);
    await settle();
    assert.equal(a.d.calls.press.length, 1);
    shown("after yes");
    nonce = a.got.at(-1).next;
    await confirm();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(a.el))[1]);
    await settle();
    shown("after no");
    nonce = a.got.at(-1).next;
    mock.timers.tick(CONFIRM_MS);
    await confirm();
    const d = view();
    assert.ok(covered(d.frame), "a view that loads while a confirm shows starts hidden");
    const fresh = next(a.el);
    await settle();
    shown("after a new load took it away");
    assert.ok(!covered(d.frame));
    nonce = await ready({ ...a, ...fresh });
    a.port = fresh.port;
    a.got = fresh.got;
    await confirm();
    a.el.disconnect();
    shown("after the element went");
    assert.ok(!covered(d.frame));
    a.port.close();
    done(b);
    done(c);
    done(d);
  } finally {
    mock.timers.reset();
  }
});

test("a discard holds off the next confirm: a draft right after it draws none and is not filed", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const draft = { title: "T", body: "B" };
    const d = driver({ press: async (p) => { d.calls.press.push(p); return { result: 1, draft }; } });
    const v = view(d);
    let nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(v.el))[1]);
    await settle();
    nonce = v.got.at(-1).next;
    mock.timers.tick(1);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    assert.equal(confirmBox(v.el), undefined, "no fresh draft confirm 1 ms after a discard");
    nonce = v.got.at(-1).next;
    mock.timers.tick(CONFIRM_MS - 2);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    assert.equal(confirmBox(v.el), undefined, "nor a person confirm");
    assert.deepEqual(v.got.at(-1).error, { code: "refused", text: CODES.refused });
    nonce = v.got.at(-1).next;
    mock.timers.tick(1);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    const box = confirmBox(v.el);
    assert.ok(box, "a draft confirm again once the half second is over");
    mock.timers.tick(CONFIRM_MS);
    click(buttons(box)[0]);
    await settle();
    assert.deepEqual(d.calls.file, [draft]);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a new load while a confirm shows takes the confirm away, and nothing runs", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const v = view();
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    const [run] = buttons(confirmBox(v.el));
    const fresh = next(v.el);
    await settle();
    assert.equal(confirmBox(v.el), undefined);
    mock.timers.tick(CONFIRM_MS);
    click(run);
    await settle();
    assert.equal(v.d.calls.press.length, 0);
    assert.ok(!v.got.some((m) => m.type === "answer"));
    done(v);
    fresh.port.close();
  } finally {
    mock.timers.reset();
  }
});

test("a draft is filed only after the element's confirm shows its exact title and body after the run", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const draft = { title: "Disk <b>full</b> on forge", body: "<script>alert(1)</script>\nThe disk is 97% full." };
    const d = driver({ press: async (p) => { d.calls.press.push(p); return { result: "drafted", draft }; } });
    const v = view(d);
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    assert.equal(v.got.at(-1).result, "drafted", "the answer comes before the confirm");
    const box = confirmBox(v.el);
    assert.equal(box.kids[0].textContent, "hoststats would file this issue under your name.");
    assert.equal(box.kids[1].textContent, draft.title);
    assert.equal(box.kids[2].tag, "pre");
    assert.equal(box.kids[2].textContent, draft.body);
    assert.equal(d.calls.file.length, 0);
    mock.timers.tick(CONFIRM_MS);
    click(buttons(box)[0]);
    await settle();
    assert.deepEqual(d.calls.file, [draft]);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a draft from a press with no confirm after the run is not filed: discarded, or its load gone", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const draft = { title: "T", body: "B" };
    const d = driver({ press: async () => ({ result: 1, draft }) });
    const v = view(d);
    let nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(v.el))[1]);
    await settle();
    assert.equal(d.calls.file.length, 0, "discarded");
    nonce = v.got.at(-1).next;
    mock.timers.tick(CONFIRM_MS);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    const [file] = buttons(confirmBox(v.el));
    v.el.setAttribute("off", "");
    v.el.attributeChangedCallback("off", null, "");
    mock.timers.tick(CONFIRM_MS);
    click(file);
    await settle();
    assert.equal(d.calls.file.length, 0, "the view went off");
    assert.equal(confirmBox(v.el), undefined);
    v.port.close();
    v.el.disconnect();
  } finally {
    mock.timers.reset();
  }
});

test("a draft from a run no person pressed is refused: an output carries none, and draws no confirm", async () => {
  const v = view();
  await ready(v);
  const count = v.got.length;
  for (const out of [
    { run: { id: "clock-1", at: "2026-12-07T10:15:04Z" }, files: {}, draft: { title: "T", body: "B" } },
    { run: { id: "once-1", at: "2026-12-07T10:15:04Z", trigger: "clock" }, files: {} },
  ]) {
    assert.equal(v.el.output(out), false);
  }
  await settle();
  assert.equal(v.got.length, count);
  assert.equal(confirmBox(v.el), undefined);
  assert.equal(v.d.calls.file.length, 0);
  done(v);
});

test("an output past 1 MiB that names no run is refused, and an answer past it is a failure", async () => {
  const d = driver({ press: async () => ({ result: "x".repeat(HOST_MAX) }) });
  const v = view(d);
  const nonce = await ready(v);
  const empty = new TextEncoder().encode(JSON.stringify({ type: "output", v: 1, run: null, files: { a: "" }, next: "0".repeat(32) })).length;
  assert.equal(v.el.output({ run: null, files: { a: "x".repeat(HOST_MAX - empty) } }), true);
  assert.equal(v.el.output({ run: null, files: { a: "x".repeat(HOST_MAX - empty + 1) } }), false);
  await settle();
  assert.equal(v.got.at(-1).files.a.length, HOST_MAX - empty);
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: v.got.at(-1).next, args: {} });
  await settle();
  assert.deepEqual(v.got.at(-1).error, { code: "failed", text: CODES.failed });
  assert.ok(nonce);
  done(v);
});

test("what cannot be measured is no output and no answer: a key __proto__, and a result at the depth limit, both past 1 MiB", async () => {
  let deep = "x".repeat(HOST_MAX + 1);
  for (let i = 0; i < DEPTH_MAX; i++) deep = [deep];
  const d = driver({ press: async () => ({ result: deep }) });
  const v = view(d);
  await ready(v);
  const count = v.got.length;
  const files = JSON.parse(`{"__proto__": "", "a": ""}`);
  files.a = "x".repeat(HOST_MAX + 1);
  assert.ok(Object.hasOwn(files, "__proto__"));
  assert.equal(measure(files, HOST_MAX), -1, "it is not measured");
  assert.equal(v.el.output({ run: null, files }), false);
  await settle();
  assert.equal(v.got.length, count, "nothing reaches the view");
  v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce: v.got.at(-1).next, args: {} });
  await settle();
  assert.deepEqual(v.got.at(-1).error, { code: "failed", text: CODES.failed });
  assert.equal(v.got.at(-1).result, undefined);
  done(v);
});

const jsonBytes = (data) => new TextEncoder().encode(JSON.stringify(data)).length;
const RUN_A = { id: "a-1", at: "2026-12-07T10:15:04Z" };
const RUN_B = { id: "b-2", at: "2026-12-08T10:15:04Z" };

test("an output past 1 MiB reaches the view as its run and what was left out, on the first run and on a later one", async () => {
  const v = view();
  await ready(v);
  const files = { "small.txt": "xy", "big.json": "x".repeat(HOST_MAX), "sub/mid.txt": "\u00e4".repeat(5) };
  const too_large = {
    of: 3,
    files: [{ name: "big.json", bytes: HOST_MAX }, { name: "sub/mid.txt", bytes: 10 }, { name: "small.txt", bytes: 2 }],
  };
  for (const run of [RUN_A, RUN_B]) {
    assert.equal(v.el.output({ run, files }), true, "the view is told");
    await settle();
    const told = { type: "output", v: 1, run, files: {}, too_large, next: "" };
    assert.deepEqual({ ...v.got.at(-1), next: "" }, told);
    await ready(v);
    assert.deepEqual({ ...v.got.at(-1), next: "" }, told, "on the next ready too");
  }
  done(v);
});

test("a view that knows no too_large reads the run and no files", async () => {
  const v = view();
  await ready(v);
  v.el.output({ run: RUN_A, files: { a: "x".repeat(HOST_MAX) } });
  await settle();
  const { type, v: version, run, files, next } = v.got.at(-1);
  assert.deepEqual({ type, version, run, files }, { type: "output", version: 1, run: RUN_A, files: {} });
  assert.match(next, /^[0-9a-f]{32}$/);
  done(v);
});

test("an output of exactly 1 MiB is sent whole, one byte more is left out, and a small one after it has no too_large", async () => {
  const v = view();
  await ready(v);
  const empty = jsonBytes({ type: "output", v: 1, run: RUN_A, files: { a: "" }, next: "0".repeat(32) });
  const fits = { a: "x".repeat(HOST_MAX - empty) };
  v.el.output({ run: RUN_A, files: fits });
  await settle();
  assert.equal(jsonBytes(v.got.at(-1)), HOST_MAX);
  assert.deepEqual({ ...v.got.at(-1), next: "" }, { type: "output", v: 1, run: RUN_A, files: fits, next: "" });
  v.el.output({ run: RUN_A, files: { a: `${fits.a}x` } });
  await settle();
  assert.deepEqual(v.got.at(-1).files, {});
  assert.deepEqual(v.got.at(-1).too_large, { of: 1, files: [{ name: "a", bytes: fits.a.length + 1 }] });
  v.el.output({ run: RUN_B, files: { a: "x" } });
  await settle();
  assert.deepEqual({ ...v.got.at(-1), next: "" }, { type: "output", v: 1, run: RUN_B, files: { a: "x" }, next: "" });
  done(v);
});

test("the list of what was left out holds the 200 largest, and of counts all", async () => {
  const v = view();
  await ready(v);
  const files = { big: "x".repeat(HOST_MAX) };
  for (let i = 1; i <= 200; i++) files[`f${i}`] = "x".repeat(i);
  v.el.output({ run: RUN_A, files });
  await settle();
  const { of, files: left } = v.got.at(-1).too_large;
  assert.equal(of, 201);
  assert.equal(left.length, LEFT_OUT_MAX);
  assert.deepEqual(left.map((f) => f.bytes), [HOST_MAX, ...Array.from({ length: 199 }, (_, i) => 200 - i)]);
  done(v);
});

test("the list is held to LEFT_OUT_BYTES for any names: whole entries go from the small end, no name is cut", async () => {
  // A name's letters as JSON text: one byte, three, four, and six for a
  // control character and a lone surrogate.
  for (const letter of ["a", "\u20ac", "\u{1f600}", "\u0001", "\ud800"]) {
    const v = view();
    await ready(v);
    const files = {};
    const names = [];
    for (let i = 0; i < 201; i++) {
      names.push(`${i}-${letter.repeat(4096)}`);
      files[names[i]] = "x".repeat(HOST_MAX / 128 - i);
    }
    assert.equal(v.el.output({ run: RUN_A, files }), true);
    await settle();
    const { too_large } = v.got.at(-1);
    const kept = too_large.files.map((f) => f.name);
    assert.equal(too_large.of, 201);
    assert.ok(kept.length > 0 && kept.length < LEFT_OUT_MAX);
    assert.deepEqual(kept, names.slice(0, kept.length));
    assert.ok(jsonBytes(too_large.files) <= LEFT_OUT_BYTES);
    const more = [...too_large.files, { name: names[kept.length], bytes: HOST_MAX / 128 - kept.length }];
    assert.ok(jsonBytes(more) > LEFT_OUT_BYTES, "the next one did not fit");
    assert.ok(jsonBytes(v.got.at(-1)) <= HOST_MAX);
    done(v);
  }
  // One name past the budget: no entry, and still the run and the count.
  const v = view();
  await ready(v);
  v.el.output({ run: RUN_A, files: { ["n".repeat(HOST_MAX)]: "x", b: "" } });
  await settle();
  assert.deepEqual(v.got.at(-1).too_large, { of: 2, files: [] });
  done(v);
});

test("the sample of an output past the limit has the fields the element sends", async () => {
  const v = view();
  await ready(v);
  const sample = api("plugin-view-output.too-large.json");
  v.el.output({ run: sample.run, files: { "report.json": "x".repeat(1310720), "sub/notes.txt": "x".repeat(2048) } });
  await settle();
  assert.deepEqual({ ...v.got.at(-1), next: "" }, { ...sample, next: "" });
  done(v);
});

test("an output that is no plain data is refused", async () => {
  const v = view();
  await ready(v);
  const count = v.got.length;
  const run = { id: "a-1", at: "2026-12-07T10:15:04Z" };
  assert.equal(v.el.output({ run, files: JSON.parse('{"a.txt":"x","__proto__":"y"}') }), false);
  assert.equal(v.el.output({ run, files: JSON.parse(`{"a.txt":"${"x".repeat(HOST_MAX)}","__proto__":"y"}`) }), false);
  await settle();
  assert.equal(v.got.length, count);
  done(v);
});

test("an output's files keys reach the view unchanged, a nested name among them", async () => {
  const v = view();
  await ready(v);
  const nested = api("plugin-view-output.nested.json");
  v.el.output({ run: nested.run, files: nested.files });
  await settle();
  assert.deepEqual(v.got.at(-1).files, nested.files, "the keys reach the view as they are");
  assert.ok("sub/a.json" in v.got.at(-1).files, "the nested key is among them");
  done(v);
});

test("a press the page cannot run is refused by code, and the view gets a new nonce", async () => {
  for (const [d, code] of [
    [null, "action"],
    [driver({ press: async () => { throw new Error("down"); } }), "failed"],
    [driver({ press: async () => ({ error: "sneaky words of the run" }) }), "failed"],
    [driver({ press: async () => ({ error: "busy" }) }), "busy"],
    [driver({ press: async () => "not an outcome" }), "failed"],
    [driver({ press: async () => ({ result: () => 1 }) }), "failed"],
  ]) {
    const v = view(d);
    const nonce = await ready(v);
    v.port.postMessage({ type: "press", v: 1, action: "refresh", nonce, args: {} });
    await settle();
    const answer = v.got.at(-1);
    assert.equal(answer.type, "answer", code);
    assert.deepEqual(answer.error, { code, text: CODES[code] });
    assert.match(answer.next, /^[0-9a-f]{32}$/);
    done(v);
  }
});

test("the element's words to the view are its own, never the view's", async () => {
  const v = view();
  await ready(v);
  v.port.postMessage({ type: "<img src=x onerror=alert(1)>", v: 1 });
  v.port.postMessage({ type: "ready", v: 1, text: "<b>hi</b>" });
  await settle();
  for (const m of v.got.filter((x) => x.type === "error")) {
    assert.equal(m.text, CODES[m.code]);
  }
  assert.ok(!JSON.stringify(v.el.kids.map((k) => k.textContent)).includes("<"));
  done(v);
});

// The ready context and the annex relay (#4620, #4621): the page tells the
// element what it cannot know itself in attributes, and hands each relayed
// call to the page's `relay`. The element itself never reaches the network.

const ANNEX = "https://annex-obeya.example.org/_v/1.4.0/room/";

// A relay that records each call and stream, answers each call with `answer`
// and keeps each stream's sink for the test to drive.
function relayOf(answer = async () => ({ status: 200, body: { ok: true } })) {
  const calls = [];
  const streams = [];
  return {
    calls,
    streams,
    request: (call) => {
      calls.push(call);
      return answer(call);
    },
    subscribe: (call, sink) => {
      const s = { call, sink, stopped: 0 };
      streams.push(s);
      return () => {
        s.stopped += 1;
      };
    },
  };
}

// A view of an annex's embedded plugin, its relay set by the page.
function annexView(relay = relayOf(), attrs = {}) {
  const el = new View();
  Object.assign(el.attrs, { name: "obeya", src: ANNEX, ...attrs });
  el.relay = relay;
  el.connect();
  return { el, d: null, relay, ...next(el) };
}

test("the ready answer is the host's context: exactly the six fields, before the output, and nothing personal", async () => {
  const v = annexView(relayOf(), { part: "acme", view: "room", theme: "dark", locale: "fi-FI" });
  v.el.driver = driver();
  await ready(v);
  const [context, output] = v.got;
  assert.deepEqual(context, { type: "context", v: 1, part: "acme", view: "room", theme: "dark", locale: "fi-FI", protocol: VERSION, framed: "1.4.0" });
  assert.deepEqual(Object.keys(context).sort(), Object.keys(api("plugin-view-context.sample.json")).sort());
  assert.equal(output.type, "output");
  const text = JSON.stringify(v.got);
  for (const word of ["person", "user", "token", "key", "session", "cookie", "credential"]) {
    assert.ok(!text.includes(word), `the answer to ready names no ${word}`);
  }
  // Each ready gets the context again, as the page has it now.
  v.el.setAttribute("theme", "light");
  await ready(v);
  assert.equal(v.got.at(-2).type, "context");
  assert.equal(v.got.at(-2).theme, "light");
  done(v);
  // Industry shows the view: no part. A frame of no versioned path: no framed
  // version. What the page gave in no word of its grammar is not sent.
  const w = annexView(relayOf(), { src: "https://annex-obeya.example.org/room/", view: "room", theme: "<b>", locale: "fi FI" });
  await ready(w);
  assert.deepEqual(w.got[0], { type: "context", v: 1, part: null, view: "room", theme: null, locale: null, protocol: VERSION, framed: null });
  done(w);
});

test("a request goes to the page's relay with the framed version, and its response reaches the view", async () => {
  const relay = relayOf(async (call) => ({ status: 201, body: { echo: call.body ?? null } }));
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage(api("plugin-view-request.upload.json"));
  v.port.postMessage(api("plugin-view-request.sample.json"));
  await settle();
  const upload = api("plugin-view-request.upload.json");
  assert.deepEqual(relay.calls, [
    { method: "POST", path: "f/1/drafts", body: upload.body, framed: "1.4.0" },
    { method: "GET", path: "f/1/t/2", framed: "1.4.0" },
  ]);
  const responses = v.got.filter((m) => m.type === "response");
  assert.deepEqual(responses, [
    { type: "response", v: 1, id: "c2", status: 201, body: { echo: upload.body } },
    { type: "response", v: 1, id: "c1", status: 201, body: { echo: null } },
  ]);
  assert.deepEqual(Object.keys(responses[0]).sort(), Object.keys(api("plugin-view-response.sample.json")).sort());
  done(v);
});

test("a subscribe streams events and then one end, and nothing after the end", async () => {
  const relay = relayOf();
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  assert.equal(relay.streams.length, 1);
  assert.deepEqual(relay.streams[0].call, { path: "f/1/live", framed: "1.4.0" });
  const { sink } = relay.streams[0];
  sink.event("board.updated", '{"title":"Weekly board"}');
  sink.event("board.updated", "second");
  sink.end("lost");
  sink.event("board.updated", "after the end");
  sink.end("lost");
  await settle();
  const stream = v.got.filter((m) => m.id === "s1");
  assert.deepEqual(stream, [
    api("plugin-view-event.sample.json"),
    { type: "event", v: 1, id: "s1", name: "board.updated", data: "second" },
    { type: "end", v: 1, id: "s1", why: "lost" },
  ]);
  // The id is free again once its stream ended.
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  assert.equal(relay.streams.length, 2);
  done(v);
  assert.equal(relay.streams[1].stopped, 1, "leaving the page stops an open stream");
  assert.equal(relay.streams[0].stopped, 0, "an ended stream is not stopped again");
});

test("a refused read ends its stream with why refused", async () => {
  const relay = relayOf();
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  relay.streams[0].sink.end("refused");
  await settle();
  assert.deepEqual(v.got.at(-1), api("plugin-view-end.refused.json"));
  done(v);
});

test("with no relay set, a request and a subscribe end by name, no-relay, and nothing is called", async () => {
  const v = annexView(null);
  await ready(v);
  v.port.postMessage(api("plugin-view-request.sample.json"));
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  assert.deepEqual(v.got.slice(-2), [
    { type: "end", v: 1, id: "c1", why: "no-relay" },
    { type: "end", v: 1, id: "s1", why: "no-relay" },
  ]);
  done(v);
});

test("a relay that fails or answers out of shape ends the call failed", async () => {
  for (const answer of [
    async () => { throw new Error("down"); },
    async () => "not an answer",
    async () => ({ status: 700, body: null }),
    async () => ({ status: 200 }),
    async () => ({ status: 200, body: () => 1 }),
    async () => ({ status: 200, body: "x".repeat(HOST_MAX) }),
    async () => ({ why: "Not A Word" }),
  ]) {
    const v = annexView(relayOf(answer));
    await ready(v);
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    assert.deepEqual(v.got.at(-1), { type: "end", v: 1, id: "c1", why: "failed" }, String(answer));
    done(v);
  }
});

test("a reload answer shows the host's reload note outside the frame, and pressing it rebuilds the frame", async () => {
  mock.timers.enable({ apis: ["Date"], now: 3_000_000 });
  try {
  const relay = relayOf(async () => ({ why: "reload" }));
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage(api("plugin-view-request.sample.json"));
  await settle();
  assert.deepEqual(v.got.at(-1), { type: "end", v: 1, id: "c1", why: "reload" });
  const note = v.el.kids.find((k) => k.className === "tehas-plugin-view-reload");
  assert.ok(note, "the element draws its own note in the page");
  assert.equal(note.kids[0].textContent, "A newer version is ready.");
  const [press] = buttons(note);
  assert.equal(press.textContent, "Reload");
  assert.equal(frames(v.el).length, 1);
  const old = frames(v.el)[0];
  // A stream ended by reload draws the same note, once.
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  relay.streams[0].sink.end("reload");
  await settle();
  assert.equal(v.el.kids.filter((k) => k.className === "tehas-plugin-view-reload").length, 1);
  mock.timers.tick(CONFIRM_MS);
  click(press);
  assert.ok(v.el.fired.some((e) => e.type === "tehas-plugin-view:reload"));
  assert.equal(frames(v.el).length, 1);
  assert.notEqual(frames(v.el)[0], old, "a new frame");
  assert.equal(frames(v.el)[0].src, ANNEX);
  assert.equal(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"), undefined, "the note goes");
  assert.equal(v.el.getAttribute("data-tehas-state"), "loading");
  const fresh = next(v.el);
  await ready(fresh);
  assert.equal(fresh.got.at(-2).framed, "1.4.0");
  done(v);
  fresh.port.close();
  } finally {
    mock.timers.reset();
  }
});

test("a relayed call over 64 KiB within the relay's cap passes, and one over the cap is too large", () => {
  assert.equal(RELAY_MAX, 16 * 1024 * 1024);
  const call = (fill) => ({ type: "request", v: 1, id: "c1", method: "POST", path: "f/1/drafts", body: { p: fill } });
  const base = new TextEncoder().encode(JSON.stringify(call(""))).length;
  assert.equal(decode(call("x".repeat(MESSAGE_MAX))).type, "request", "past the old 64 KiB");
  assert.equal(decode(call("x".repeat(RELAY_MAX - base))).type, "request", "at the cap");
  assert.deepEqual(decode(call("x".repeat(RELAY_MAX - base + 1))), { type: "refused", code: "too-large" });
  // Every other message keeps MESSAGE_MAX.
  const press = { type: "press", v: 1, action: "refresh", nonce: "5f0c2a9e4b7d13c86a2e9f01d4b3c7a8", args: { p: "x".repeat(MESSAGE_MAX) } };
  assert.deepEqual(decode(press), { type: "refused", code: "too-large" });
});

test("the samples of the view's relay calls are what the element takes, and a call out of the schema is malformed", () => {
  const req = api("plugin-view-request.sample.json");
  assert.deepEqual(decode(req), { type: "request", id: "c1", method: "GET", path: "f/1/t/2" });
  const up = api("plugin-view-request.upload.json");
  assert.deepEqual(decode(up), { type: "request", id: "c2", method: "POST", path: "f/1/drafts", body: up.body });
  assert.deepEqual(decode(api("plugin-view-subscribe.sample.json")), { type: "subscribe", id: "s1", path: "f/1/live" });
  for (const path of ["/api/x", "//evil.example/x", "https://evil.example/x", "../x", "a/../b", "./a", "a/./b", "a\\b", "a b", "a#f", "a\u0001b", "", `f/${"x".repeat(2047)}`]) {
    assert.deepEqual(decode({ ...req, path }), { type: "refused", code: "malformed" }, path);
    assert.deepEqual(decode({ type: "subscribe", v: 1, id: "s1", path }), { type: "refused", code: "malformed" }, `subscribe ${path}`);
  }
  for (const bad of [{ ...req, method: "get" }, { ...req, id: "a.b" }, { ...req, id: "a".repeat(33) }, { ...req, credential: "x" }, { type: "subscribe", v: 1, id: "s1", path: "a", method: "GET" }]) {
    assert.deepEqual(decode(bad), { type: "refused", code: "malformed" }, JSON.stringify(bad).slice(0, 80));
  }
});

test("events do not count against the view's rate or load; a call counts toward the rate but not the load", async () => {
  mock.timers.enable({ apis: ["Date"], now: 1_000_000 });
  try {
    const relay = relayOf();
    const v = annexView(relay);
    v.port.postMessage(api("plugin-view-subscribe.sample.json"));
    await settle();
    // Many more events than a view may send in a second or a load.
    for (let i = 0; i < 2 * LOAD_MAX; i++) relay.streams[0].sink.event("tick", String(i));
    await settle();
    assert.equal(v.got.filter((m) => m.type === "event").length, 2 * LOAD_MAX);
    for (let i = 0; i < RATE - 1; i++) v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.ok(!v.got.some((m) => m.type === "error"), "events used none of the view's rate");
    v.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(v.got.at(-1).code, "too-many", "the subscribe counted toward the rate");
    done(v);
    // A load spent on readies still relays calls.
    const w = annexView(relayOf());
    for (let i = 0; i < LOAD_MAX / RATE; i++) {
      mock.timers.tick(1000);
      for (let j = 0; j < RATE; j++) w.port.postMessage({ type: "ready", v: 1 });
      await settle();
    }
    mock.timers.tick(1000);
    w.port.postMessage({ type: "ready", v: 1 });
    await settle();
    assert.equal(w.got.at(-1).code, "too-many");
    w.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    assert.equal(w.got.at(-1).type, "response", "a call is past the load limit");
    done(w);
  } finally {
    mock.timers.reset();
  }
});

test("a load holds at most 8 calls in flight and 4 open streams; one more is busy, and an open id is not taken twice", async () => {
  assert.equal(RELAY_CALLS, 8);
  assert.equal(RELAY_STREAMS, 4);
  const waiting = [];
  const relay = relayOf(() => new Promise((r) => waiting.push(r)));
  const v = annexView(relay);
  await ready(v);
  for (let i = 0; i < RELAY_CALLS + 1; i++) v.port.postMessage({ type: "request", v: 1, id: `c${i}`, method: "GET", path: "f" });
  for (let i = 0; i < RELAY_STREAMS + 1; i++) v.port.postMessage({ type: "subscribe", v: 1, id: `s${i}`, path: "f" });
  await settle();
  assert.equal(relay.calls.length, RELAY_CALLS);
  assert.equal(relay.streams.length, RELAY_STREAMS);
  assert.deepEqual(v.got.filter((m) => m.type === "error").map((m) => m.code), ["busy", "busy"]);
  assert.equal(CODES.busy, "A press is in flight, or 8 calls or 4 streams are open.");
  v.port.postMessage({ type: "request", v: 1, id: "s0", method: "GET", path: "f" });
  await settle();
  assert.equal(v.got.at(-1).code, "malformed", "an id open as a stream");
  waiting[0]({ status: 200, body: null });
  await settle();
  v.port.postMessage({ type: "request", v: 1, id: "c0", method: "GET", path: "f" });
  await settle();
  assert.equal(relay.calls.length, RELAY_CALLS + 1, "an answered call frees its place and its id");
  done(v);
});

test("a new load stops the old load's streams, and the old load's late answers reach no one", async () => {
  let release;
  const relay = relayOf(() => new Promise((r) => { release = r; }));
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage(api("plugin-view-request.sample.json"));
  v.port.postMessage(api("plugin-view-subscribe.sample.json"));
  await settle();
  const fresh = next(v.el);
  await ready(fresh);
  assert.equal(relay.streams[0].stopped, 1);
  const count = fresh.got.length;
  release({ status: 200, body: "late" });
  relay.streams[0].sink.event("tick", "late");
  relay.streams[0].sink.end("lost");
  await settle();
  assert.equal(fresh.got.length, count);
  assert.ok(!v.got.some((m) => m.type === "response" || m.type === "event" || m.type === "end"));
  done(v);
  fresh.port.close();
});

test("an element given another plugin keeps no relay of the one before", () => {
  const v = annexView(relayOf());
  v.el.setAttribute("src", "https://plugin-other.example.org/view/");
  v.el.attributeChangedCallback("src", ANNEX, "https://plugin-other.example.org/view/");
  assert.equal(v.el.relay, null);
  done(v);
});

test("the element makes no network call: it relays through the page alone", async () => {
  const reached = [];
  const saved = {};
  for (const name of ["fetch", "XMLHttpRequest", "WebSocket", "EventSource", "navigator"]) saved[name] = globalThis[name];
  globalThis.fetch = (...a) => reached.push(["fetch", a]);
  globalThis.XMLHttpRequest = class { constructor() { reached.push(["xhr"]); } };
  globalThis.WebSocket = class { constructor() { reached.push(["ws"]); } };
  globalThis.EventSource = class { constructor() { reached.push(["sse"]); } };
  Object.defineProperty(globalThis, "navigator", { value: { sendBeacon: () => reached.push(["beacon"]) }, configurable: true, writable: true });
  try {
    for (const relay of [relayOf(), null]) {
      const v = annexView(relay);
      await ready(v);
      v.port.postMessage(api("plugin-view-request.upload.json"));
      v.port.postMessage(api("plugin-view-subscribe.sample.json"));
      await settle();
      relay?.streams[0].sink.event("tick", "1");
      relay?.streams[0].sink.end("reload");
      await settle();
      done(v);
    }
    assert.deepEqual(reached, []);
  } finally {
    for (const [name, value] of Object.entries(saved)) {
      Object.defineProperty(globalThis, name, { value, configurable: true, writable: true });
    }
  }
  const source = readFileSync(new URL("../host/fun/kit/plugin-view.js", import.meta.url), "utf8");
  for (const word of ["fetch(", "XMLHttpRequest", "WebSocket", "EventSource", "sendBeacon", "import("]) {
    assert.ok(!source.includes(word), `the element names no ${word}`);
  }
});

// The stops, the reload, the call cap, sizes, the part, the reload press and paths.

test("a stream its relay ends out of shape before subscribe returns is stopped at once, and a stop that throws never throws into the relay", async () => {
  let stopped = 0;
  const relay = {
    request: async () => ({ status: 200, body: null }),
    subscribe: (watch, sink) => {
      sink.event("bad name!", "x");
      return () => { stopped += 1; };
    },
  };
  const v = annexView(relay);
  await ready(v);
  v.port.postMessage({ type: "subscribe", v: 1, id: "s1", path: "f/live" });
  await settle();
  assert.deepEqual(v.got.at(-1), { type: "end", v: 1, id: "s1", why: "failed" });
  assert.equal(stopped, 1, "the relay's own stop, called as soon as it is known");
  done(v);
  assert.equal(stopped, 1, "and only once");
  let sink;
  const throwing = { request: relay.request, subscribe: (w, s) => { sink = s; return () => { throw new Error("stop"); }; } };
  const w = annexView(throwing);
  await ready(w);
  w.port.postMessage({ type: "subscribe", v: 1, id: "s1", path: "f" });
  await settle();
  assert.doesNotThrow(() => sink.event("bad name!", "x"));
  assert.doesNotThrow(() => done(w));
});

test("the reload flow keeps the relay: the page sets the new version's src on reload, and the next call reaches the relay", async () => {
  mock.timers.enable({ apis: ["Date"], now: 4_000_000 });
  try {
    const NEWER = "https://annex-obeya.example.org/_v/1.5.0/room/";
    let reload = true;
    const relay = relayOf(async () => (reload ? { why: "reload" } : { status: 200, body: "fresh" }));
    const d = driver();
    const v = annexView(relay);
    v.el.driver = d;
    await ready(v);
    v.el.dispatchEvent = (e) => {
      v.el.fired.push(e);
      if (e.type === "tehas-plugin-view:reload") {
        const before = v.el.getAttribute("src");
        v.el.setAttribute("src", NEWER);
        v.el.attributeChangedCallback("src", before, NEWER);
      }
      return true;
    };
    v.port.postMessage({ type: "request", v: 1, id: "c1", method: "GET", path: "f" });
    await settle();
    const note = v.el.kids.find((k) => k.className === "tehas-plugin-view-reload");
    mock.timers.tick(CONFIRM_MS);
    click(buttons(note)[0]);
    assert.equal(v.el.relay, relay, "the same plugin keeps its relay");
    assert.equal(v.el.driver, d, "and its driver");
    assert.equal(frames(v.el).length, 1);
    assert.equal(frames(v.el)[0].src, NEWER);
    reload = false;
    const fresh = next(v.el);
    await ready(fresh);
    assert.equal(fresh.got.at(-2).framed, "1.5.0");
    fresh.port.postMessage({ type: "request", v: 1, id: "c2", method: "GET", path: "f" });
    await settle();
    assert.deepEqual(fresh.got.at(-1), { type: "response", v: 1, id: "c2", status: 200, body: "fresh" });
    assert.equal(relay.calls.at(-1).framed, "1.5.0");
    // A src change that is no reload is another plugin, as before.
    v.el.setAttribute("src", ANNEX);
    v.el.attributeChangedCallback("src", NEWER, ANNEX);
    assert.equal(v.el.relay, null);
    done(v);
    fresh.port.close();
  } finally {
    mock.timers.reset();
  }
});

test("the element holds at most 8 relayed calls in flight across its loads: a view that loads again cannot pile up more", async () => {
  const waiting = [];
  const relay = relayOf(() => new Promise((r) => waiting.push(r)));
  const v = annexView(relay);
  await ready(v);
  for (let i = 0; i < RELAY_CALLS; i++) v.port.postMessage({ type: "request", v: 1, id: `c${i}`, method: "GET", path: "f" });
  await settle();
  const fresh = next(v.el);
  await ready(fresh);
  fresh.port.postMessage({ type: "request", v: 1, id: "n1", method: "GET", path: "f" });
  await settle();
  assert.equal(relay.calls.length, RELAY_CALLS, "the old load's calls still count");
  assert.equal(fresh.got.at(-1).code, "busy");
  waiting[0]({ status: 200, body: null });
  await settle();
  fresh.port.postMessage({ type: "request", v: 1, id: "n1", method: "GET", path: "f" });
  await settle();
  assert.equal(relay.calls.length, RELAY_CALLS + 1, "a settled call frees its place");
  done(v);
  fresh.port.close();
});

test("only a well formed call gets the relay's cap and leaves LOAD_MAX: a malformed one is held to MESSAGE_MAX and counts toward the load", async () => {
  const junk = { type: "request", v: 1, id: "c1", method: "GET", path: "f", junk: "x".repeat(MESSAGE_MAX) };
  assert.deepEqual(decode(junk), { type: "refused", code: "too-large" });
  assert.deepEqual(decode({ ...junk, junk: "x" }), { type: "refused", code: "malformed" });
  mock.timers.enable({ apis: ["Date"], now: 5_000_000 });
  try {
    const w = annexView(relayOf());
    for (let i = 0; i < LOAD_MAX / RATE; i++) {
      mock.timers.tick(1000);
      for (let j = 0; j < RATE; j++) w.port.postMessage({ type: "ready", v: 1 });
      await settle();
    }
    mock.timers.tick(1000);
    w.port.postMessage({ type: "request", v: 99, junk: true });
    await settle();
    assert.equal(w.got.at(-1).code, "too-many");
    done(w);
  } finally {
    mock.timers.reset();
  }
});

test("a new name, a new src and off each stop the old relay's streams", async () => {
  for (const change of [
    (el) => { el.setAttribute("name", "other"); el.attributeChangedCallback("name", "obeya", "other"); },
    (el) => { el.setAttribute("src", "https://plugin-other.example.org/view/"); el.attributeChangedCallback("src", ANNEX, "https://plugin-other.example.org/view/"); },
    (el) => { el.setAttribute("off", ""); el.attributeChangedCallback("off", null, ""); },
  ]) {
    const relay = relayOf();
    const v = annexView(relay);
    await ready(v);
    v.port.postMessage(api("plugin-view-subscribe.sample.json"));
    await settle();
    change(v.el);
    assert.equal(relay.streams[0].stopped, 1, String(change));
    done(v);
    assert.equal(relay.streams[0].stopped, 1, "once");
  }
});

test("a part outside its grammar fails closed: no frame, no context, never a null that widens the scope", async () => {
  const el = new View();
  Object.assign(el.attrs, { name: "obeya", src: ANNEX, part: "<img src=x>" });
  el.relay = relayOf();
  el.connect();
  assert.equal(frames(el).length, 0);
  assert.equal(el.getAttribute("data-tehas-state"), "failed");
  assert.equal(el.kids.find((k) => k.className === "tehas-plugin-view-note").textContent, "This view has no factory it may show.");
  // Mending the part loads the view.
  el.setAttribute("part", "acme");
  el.attributeChangedCallback("part", "<img src=x>", "acme");
  assert.equal(frames(el).length, 1);
  const v = { el, ...next(el) };
  await ready(v);
  assert.equal(v.got.at(-2).part, "acme");
  done(v);
});

test("the reload press takes only a person's click after a quiet half second, as a confirm does", async () => {
  mock.timers.enable({ apis: ["Date"], now: 6_000_000 });
  try {
    const v = annexView(relayOf(async () => ({ why: "reload" })));
    await ready(v);
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    const old = frames(v.el)[0];
    const [press] = buttons(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"));
    mock.timers.tick(CONFIRM_MS);
    click(press, false);
    assert.equal(frames(v.el)[0], old, "a script's click");
    mock.timers.tick(CONFIRM_MS);
    inWindow("scroll");
    mock.timers.tick(CONFIRM_MS - 1);
    click(press);
    assert.equal(frames(v.el)[0], old, "a click within half a second of a scroll");
    mock.timers.tick(CONFIRM_MS);
    click(press);
    assert.notEqual(frames(v.el)[0], old, "a person's click after a quiet half second");
    assert.ok(!onWindow.length, "the note listens to the window no more once it goes");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("the element refuses a path the page's relay could read as another: //, a percent-encoded dot, slash or backslash, a fullwidth dot, a byte order mark", () => {
  for (const path of ["a//b", "a/%2e%2e/b", "%2E%2E/x", "a/%2fb", "a%5Cb", "a/．．/b", "a/\uFEFF../b", "a/b%2E"]) {
    assert.deepEqual(decode({ type: "request", v: 1, id: "c", method: "GET", path }), { type: "refused", code: "malformed" }, path);
    assert.deepEqual(decode({ type: "subscribe", v: 1, id: "s", path }), { type: "refused", code: "malformed" }, `subscribe ${path}`);
  }
  for (const path of ["f/1/t/2", "f/1/live?since=3", "a/b.c", "a/%20b", "a?x=1.2"]) {
    assert.equal(decode({ type: "request", v: 1, id: "c", method: "GET", path }).type, "request", path);
  }
});

// A confirm beside the reload note, the call budget, the part scope, the reload hand-over and the path rule.

test("a confirm and the reload note each take a person's click after a quiet half second while the other shows", async () => {
  mock.timers.enable({ apis: ["Date"], now: 7_000_000 });
  try {
    // The note first, then a confirm: the confirm still takes its Run.
    const d = driver();
    const v = annexView(relayOf(async () => ({ why: "reload" })));
    v.el.driver = d;
    const nonce = await ready(v);
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    const note = v.el.kids.find((k) => k.className === "tehas-plugin-view-reload");
    assert.ok(note);
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce, args: {} });
    await settle();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(confirmBox(v.el))[0]);
    await settle();
    assert.equal(d.calls.press.length, 1, "the confirm took a person's click with the note showing");
    // A confirm first, then the note: the note still takes its Reload.
    const nonce2 = v.got.filter((m) => m.type === "answer").at(-1).next;
    const old = frames(v.el)[0];
    v.port.postMessage({ type: "press", v: 1, action: "star", nonce: nonce2, args: {} });
    await settle();
    assert.ok(confirmBox(v.el));
    mock.timers.tick(CONFIRM_MS);
    click(buttons(note)[0]);
    assert.notEqual(frames(v.el)[0], old, "the note took a person's click with a confirm showing");
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("the call budget is the relay's: another plugin with a fresh relay is not busy, no relay is no-relay, and the same relay stays capped", async () => {
  const held = relayOf(() => new Promise(() => {}));
  const v = annexView(held);
  await ready(v);
  for (let i = 0; i < RELAY_CALLS; i++) v.port.postMessage({ type: "request", v: 1, id: `c${i}`, method: "GET", path: "f" });
  await settle();
  // The same relay, on a new load: still capped.
  const again = next(v.el);
  await ready(again);
  again.port.postMessage({ type: "request", v: 1, id: "x", method: "GET", path: "f" });
  await settle();
  assert.equal(again.got.at(-1).code, "busy");
  // Another plugin, no relay yet: no-relay, not busy.
  v.el.setAttribute("name", "other");
  v.el.attributeChangedCallback("name", "obeya", "other");
  const bare = next(v.el);
  await ready(bare);
  bare.port.postMessage({ type: "request", v: 1, id: "y", method: "GET", path: "f" });
  await settle();
  assert.deepEqual(bare.got.at(-1), { type: "end", v: 1, id: "y", why: "no-relay" });
  // Its own fresh relay: the call reaches it.
  const fresh = relayOf();
  v.el.relay = fresh;
  bare.port.postMessage({ type: "request", v: 1, id: "z", method: "GET", path: "f" });
  await settle();
  assert.equal(bare.got.at(-1).type, "response");
  assert.equal(fresh.calls.length, 1);
  done(v);
  again.port.close();
  bare.port.close();
});

test("a part set where there was none is another factory: relay, driver and output go, and the next context names it", async () => {
  const v = annexView(relayOf());
  v.el.driver = driver();
  v.el.output({ run: { id: "a-1", at: "2026-12-07T10:15:04Z" }, files: { "industry.txt": "industry only" } });
  await ready(v);
  assert.equal(v.got.at(-2).part, null);
  v.el.setAttribute("part", "acme");
  v.el.attributeChangedCallback("part", null, "acme");
  assert.equal(v.el.relay, null);
  assert.equal(v.el.driver, null);
  const fresh = next(v.el);
  await ready(fresh);
  assert.equal(fresh.got.at(-2).type, "context");
  assert.equal(fresh.got.at(-2).part, "acme");
  assert.deepEqual(fresh.got.at(-1).files, {});
  done(v);
  fresh.port.close();
});

test("the context schema says a part outside its grammar fails closed, never null", () => {
  const schema = api("plugin-view-context.schema.json");
  assert.match(schema.properties.part.description, /fails closed/);
  assert.match(schema.description, /a part outside its grammar fails closed/);
  assert.doesNotMatch(schema.description, /one it leaves out, or gives outside its grammar, is null/);
});

test("a page that takes the reload over sets the new src later and keeps the relay; the element does not rebuild at the refused src", async () => {
  mock.timers.enable({ apis: ["Date"], now: 8_000_000 });
  try {
    const NEWER = "https://annex-obeya.example.org/_v/1.5.0/room/";
    const relay = relayOf(async () => ({ why: "reload" }));
    const v = annexView(relay);
    await ready(v);
    v.el.dispatchEvent = (e) => {
      v.el.fired.push(e);
      return e.type !== "tehas-plugin-view:reload"; // the page calls preventDefault
    };
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    const old = frames(v.el)[0];
    mock.timers.tick(CONFIRM_MS);
    click(buttons(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"))[0]);
    assert.equal(frames(v.el)[0], old, "no rebuild at the refused src while the page takes it over");
    // Later, after the page's own await.
    await settle();
    v.el.setAttribute("src", NEWER);
    v.el.attributeChangedCallback("src", ANNEX, NEWER);
    assert.equal(v.el.relay, relay);
    assert.equal(frames(v.el)[0].src, NEWER);
    // The allowance is spent: the next src change is another plugin's.
    v.el.setAttribute("src", ANNEX);
    v.el.attributeChangedCallback("src", NEWER, ANNEX);
    assert.equal(v.el.relay, null);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("a src of another origin set during a reload is another plugin: the relay goes", async () => {
  mock.timers.enable({ apis: ["Date"], now: 9_000_000 });
  try {
    const v = annexView(relayOf(async () => ({ why: "reload" })));
    await ready(v);
    v.el.dispatchEvent = (e) => {
      v.el.fired.push(e);
      if (e.type === "tehas-plugin-view:reload") {
        v.el.setAttribute("src", "https://plugin-other.example.org/_v/1.5.0/room/");
        v.el.attributeChangedCallback("src", ANNEX, "https://plugin-other.example.org/_v/1.5.0/room/");
      }
      return true;
    };
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    mock.timers.tick(CONFIRM_MS);
    click(buttons(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"))[0]);
    assert.equal(v.el.relay, null);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("the element refuses encoded and look-alike dots and slashes in the path, but takes an encoded slash in the query", () => {
  const bad = ["a/%252e%252e/b", "a/%EF%BC%8E%EF%BC%8E/b", "a/%ef%bc%8f", "a/／b", "a/∕b", "a/＼b", "a/․․/b", "a/﹒﹒/b", "a/%c0%ae%c0%ae/b", "a/..;x/b", "a/.;x/b", "a/%e2%88%95b", "a/%ef%bb%bf"];
  for (const path of bad) {
    assert.deepEqual(decode({ type: "request", v: 1, id: "c", method: "GET", path }), { type: "refused", code: "malformed" }, path);
  }
  for (const path of ["a?q=a%2Fb", "a?q=%2e%2e", "a?q=caf%C3%A9", "a/b;c"]) {
    assert.equal(decode({ type: "request", v: 1, id: "c", method: "GET", path }).type, "request", path);
  }
});

test("the schemas' path rule and the element's agree, path by path", () => {
  for (const name of ["plugin-view-request.schema.json", "plugin-view-subscribe.schema.json"]) {
    const rule = api(name).properties.path;
    const fits = (p) => p.length >= 1 && p.length <= 2048 && new RegExp(rule.pattern, "u").test(p) && !rule.not.anyOf.some((n) => new RegExp(n.pattern, "u").test(p));
    for (const path of ["f/1/t/2", "f/1/live?since=3", "a?q=a%2Fb", "a/b;c", "a//b", "a/%2e%2e/b", "a/%252e/b", "a/..;x", "a/．．/b", "a/․/b", "a/%EF%BC%8E/b", "a/%c0%ae", "a/../b", "/x", "a?..", "a?q=%2e%2e"]) {
      const element = decode({ type: "subscribe", v: 1, id: "s", path }).type === "subscribe";
      assert.equal(fits(path), element, `${name} ${path}`);
    }
  }
});

test("a part changed while the element is away is another factory when it comes back: no relay, no output, and the old relay gets no call", async () => {
  const acme = relayOf();
  const v = annexView(acme, { part: "acme" });
  v.el.output({ run: { id: "a-1", at: "2026-12-07T10:15:04Z" }, files: { "acme.txt": "acme only" } });
  await ready(v);
  v.el.disconnect();
  v.port.close();
  v.el.setAttribute("part", "other");
  v.el.attributeChangedCallback("part", "acme", "other");
  v.el.connect();
  assert.equal(v.el.relay, null);
  const back = next(v.el);
  await ready(back);
  assert.equal(back.got.at(-2).part, "other");
  assert.deepEqual(back.got.at(-1).files, {});
  back.port.postMessage(api("plugin-view-request.sample.json"));
  await settle();
  assert.deepEqual(back.got.at(-1), { type: "end", v: 1, id: "c1", why: "no-relay" });
  assert.equal(acme.calls.length, 0);
  v.el.disconnect();
  back.port.close();
});

test("a part set where there was none, while connected, still drops the relay", async () => {
  const v = annexView(relayOf());
  await ready(v);
  v.el.setAttribute("part", "acme");
  v.el.attributeChangedCallback("part", null, "acme");
  assert.equal(v.el.relay, null);
  done(v);
});

test("the path rule refuses the two dot leader, the small reverse solidus and an encoded ; or ? after a dot segment, and the schemas hold the same", () => {
  const bad = ["a/‥/b", "a/%E2%80%A5/b", "a/%e2%80%a5/b", "a﹨b", "a/%EF%B9%A8b", "a/%ef%b9%a8b", "a/..%3Bx/b", "a/..%3bx/b", "a/.%3Fx", "a/..%3f", "..%3Bx"];
  for (const path of bad) {
    assert.deepEqual(decode({ type: "request", v: 1, id: "c", method: "GET", path }), { type: "refused", code: "malformed" }, path);
  }
  for (const path of ["a/b%3Bc", "a/x.%3Bc", "a?q=..%3B"]) {
    assert.equal(decode({ type: "request", v: 1, id: "c", method: "GET", path }).type, "request", path);
  }
  for (const name of ["plugin-view-request.schema.json", "plugin-view-subscribe.schema.json"]) {
    const rule = api(name).properties.path;
    const fits = (p) => new RegExp(rule.pattern, "u").test(p) && !rule.not.anyOf.some((n) => new RegExp(n.pattern, "u").test(p));
    for (const path of bad) assert.equal(fits(path), false, `${name} ${path}`);
    for (const path of ["a/b%3Bc", "a/x.%3Bc", "a?q=..%3B"]) assert.equal(fits(path), true, `${name} ${path}`);
  }
});

test("a page that took the reload over and sets the same src ends the hand-over and rebuilds the frame", async () => {
  mock.timers.enable({ apis: ["Date"], now: 10_000_000 });
  try {
    const relay = relayOf(async () => ({ why: "reload" }));
    const v = annexView(relay);
    await ready(v);
    v.el.dispatchEvent = (e) => {
      v.el.fired.push(e);
      return e.type !== "tehas-plugin-view:reload";
    };
    v.port.postMessage(api("plugin-view-request.sample.json"));
    await settle();
    const old = frames(v.el)[0];
    mock.timers.tick(CONFIRM_MS);
    click(buttons(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"))[0]);
    assert.equal(frames(v.el)[0], old);
    v.el.attributeChangedCallback("src", ANNEX, ANNEX);
    assert.notEqual(frames(v.el)[0], old, "the same src builds the frame again");
    assert.equal(v.el.relay, relay);
    // The hand-over is over: a later src is another plugin's.
    v.el.setAttribute("src", "https://annex-obeya.example.org/_v/1.6.0/room/");
    v.el.attributeChangedCallback("src", ANNEX, "https://annex-obeya.example.org/_v/1.6.0/room/");
    assert.equal(v.el.relay, null);
    done(v);
  } finally {
    mock.timers.reset();
  }
});

test("every scope path: another part or name, while on the page or away, drops relay, driver and output; leaving and coming back as the same plugin keeps them", async () => {
  // A part to another, while connected.
  const a = annexView(relayOf(), { part: "acme" });
  a.el.driver = driver();
  await ready(a);
  a.el.setAttribute("part", "other");
  a.el.attributeChangedCallback("part", "acme", "other");
  assert.equal(a.el.relay, null);
  assert.equal(a.el.driver, null);
  done(a);
  // A name changed while away.
  const b = annexView(relayOf());
  b.el.driver = driver();
  await ready(b);
  b.el.disconnect();
  b.port.close();
  b.el.setAttribute("name", "other");
  b.el.attributeChangedCallback("name", "obeya", "other");
  b.el.connect();
  assert.equal(b.el.relay, null);
  assert.equal(b.el.driver, null);
  b.el.disconnect();
  // The same plugin, away and back: its relay, driver and output stay.
  const relay = relayOf();
  const d = driver();
  const c = annexView(relay, { part: "acme" });
  c.el.driver = d;
  c.el.output({ run: { id: "a-1", at: "2026-12-07T10:15:04Z" }, files: { "acme.txt": "acme" } });
  await ready(c);
  c.el.disconnect();
  c.port.close();
  c.el.connect();
  assert.equal(c.el.relay, relay);
  assert.equal(c.el.driver, d);
  const back = next(c.el);
  await ready(back);
  assert.deepEqual(back.got.at(-1).files, { "acme.txt": "acme" });
  back.port.postMessage(api("plugin-view-request.sample.json"));
  await settle();
  assert.equal(back.got.at(-1).type, "response");
  c.el.disconnect();
  back.port.close();
});

test("a pending reload hand-over ends with another name, with leaving the page, and keeps no relay across another origin", async () => {
  mock.timers.enable({ apis: ["Date"], now: 11_000_000 });
  try {
    const NEWER = "https://annex-obeya.example.org/_v/1.5.0/room/";
    // Press Reload on a view whose page takes the reload over.
    const pending = async () => {
      const relay = relayOf(async () => ({ why: "reload" }));
      const v = annexView(relay);
      await ready(v);
      v.el.dispatchEvent = (e) => {
        v.el.fired.push(e);
        return e.type !== "tehas-plugin-view:reload";
      };
      v.port.postMessage(api("plugin-view-request.sample.json"));
      await settle();
      mock.timers.tick(CONFIRM_MS);
      click(buttons(v.el.kids.find((k) => k.className === "tehas-plugin-view-reload"))[0]);
      return { v, relay };
    };
    // Another name first: the later src is not the old plugin's.
    const one = await pending();
    one.v.el.setAttribute("name", "other");
    one.v.el.attributeChangedCallback("name", "obeya", "other");
    one.v.el.relay = one.relay;
    one.v.el.setAttribute("src", NEWER);
    one.v.el.attributeChangedCallback("src", ANNEX, NEWER);
    assert.equal(one.v.el.relay, null, "a name change ends the hand-over");
    done(one.v);
    // Leaving the page ends it too.
    const two = await pending();
    two.v.el.disconnect();
    two.v.el.connect();
    two.v.el.setAttribute("src", NEWER);
    two.v.el.attributeChangedCallback("src", ANNEX, NEWER);
    assert.equal(two.v.el.relay, null, "leaving the page ends the hand-over");
    done(two.v);
    // A later src on another origin is another plugin's.
    const three = await pending();
    three.v.el.setAttribute("src", "https://plugin-other.example.org/_v/1.5.0/room/");
    three.v.el.attributeChangedCallback("src", ANNEX, "https://plugin-other.example.org/_v/1.5.0/room/");
    assert.equal(three.v.el.relay, null, "another origin is another plugin");
    done(three.v);
  } finally {
    mock.timers.reset();
  }
});
