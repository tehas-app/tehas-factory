// host/fun/kit/plugin-view.js: the <tehas-plugin-view> element that frames a
// plugin's view in a sandbox with scripts and nothing else, gives each load
// of the frame a port of its own and shows the loading, failed and off
// states. A stub document stands for the page; the ports are node's own.
//
//   node --test test/kit_plugin_view_test.mjs
import { test, mock } from "node:test";
import assert from "node:assert/strict";

function node(tag) {
  return {
    tag, kids: [], attrs: {}, listeners: {}, style: {}, parent: null, hidden: false, textContent: "",
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, f) { (this.listeners[type] ||= []).push(f); },
    remove() { if (this.parent) this.parent.kids = this.parent.kids.filter((k) => k !== this); this.parent = null; },
  };
}

class Base {
  constructor() {
    this.attrs = {};
    this.kids = [];
    this.style = {};
    this.isConnected = false;
    this.fired = [];
  }
  setAttribute(k, v) {
    const before = this.getAttribute(k);
    this.attrs[k] = String(v);
    this.changed(k, before);
  }
  removeAttribute(k) {
    const before = this.getAttribute(k);
    delete this.attrs[k];
    this.changed(k, before);
  }
  changed(k, before) {
    if (this.constructor.observedAttributes.includes(k)) this.attributeChangedCallback(k, before, this.getAttribute(k));
  }
  getAttribute(k) { return this.attrs[k] ?? null; }
  hasAttribute(k) { return k in this.attrs; }
  append(...kids) { for (const k of kids) { k.parent = this; this.kids.push(k); } }
  dispatchEvent(e) { this.fired.push(e); return true; }
  connect() { this.isConnected = true; this.connectedCallback(); }
  disconnect() { this.isConnected = false; this.disconnectedCallback(); }
}

const made = [];
const defined = new Map();
globalThis.HTMLElement = Base;
globalThis.customElements = { define: (n, c) => defined.set(n, c), get: (n) => defined.get(n) };
globalThis.CustomEvent = class { constructor(type, init) { this.type = type; this.bubbles = init.bubbles; this.detail = init.detail; } };
globalThis.location = { origin: "https://example.org" };
globalThis.document = { createElement(tag) { const n = node(tag); made.push(n); return n; } };

const { address, isReady, SANDBOX, READY_MS } = await import("../host/fun/kit/plugin-view.js");
const View = defined.get("tehas-plugin-view");

const SRC = "https://plugin-hoststats.example.org/host/";
const tick = () => new Promise((r) => setImmediate(r));
// Resolves when the other end of `port` is closed. Node lets the process end
// under a port that is not held, so it is held here until then.
function closing(port) {
  const p = new Promise((r) => port.addEventListener("close", r));
  port.ref();
  port.start();
  return p;
}

// A frame's window that keeps what the element posts to it.
function windowOf(frame) {
  const posted = [];
  frame.contentWindow = { postMessage: (data, target, transfer) => posted.push({ data, target, transfer }) };
  return posted;
}

function load(frame) {
  for (const f of frame.listeners.load) f();
}

function view(attrs = { name: "hoststats", src: SRC }) {
  const el = new View();
  for (const [k, v] of Object.entries(attrs)) el.attrs[k] = v;
  el.connect();
  return el;
}

const frames = (el) => el.kids.filter((k) => k.tag === "iframe");
const note = (el) => el.kids.find((k) => k.tag === "p");
const state = (el) => el.getAttribute("data-tehas-state");

test("an address is http or https, carries no credentials and is on another origin", () => {
  const o = "https://example.org";
  assert.equal(address(SRC, o), SRC);
  assert.equal(address("http://plugin-a.example.org:8080/x", o), "http://plugin-a.example.org:8080/x");
  for (const raw of [
    "https://example.org/fun/x.html",
    "javascript:alert(1)",
    "data:text/html,<p>x</p>",
    "blob:https://example.org/1",
    "https://u:p@plugin-a.example.org/",
    "https://u@plugin-a.example.org/",
    "https://:p@plugin-a.example.org/",
    "/relative",
    `https://plugin-a.example.org/${"a".repeat(600)}`,
    null,
    42,
  ]) {
    assert.equal(address(raw, o), null, String(raw));
  }
});

test("only a ready of version 1, with no other field, is a ready", () => {
  assert.equal(isReady({ type: "ready", v: 1 }), true);
  for (const m of [{ type: "ready", v: 2 }, { type: "ready" }, { type: "ready", v: 1, x: 1 }, { type: "press", v: 1 }, "ready", null, [1]]) {
    assert.equal(isReady(m), false, JSON.stringify(m));
  }
});

test("the frame is sandboxed with scripts alone, sends no referrer and is loading until the view says ready", () => {
  const el = view();
  const [frame] = frames(el);
  assert.equal(SANDBOX, "allow-scripts");
  assert.equal(READY_MS, 10000);
  assert.equal(frame.attrs.sandbox, "allow-scripts");
  assert.equal(frame.attrs.referrerpolicy, "no-referrer");
  assert.equal(frame.src, SRC);
  assert.equal(frame.attrs.title, "hoststats");
  assert.equal(state(el), "loading");
  assert.equal(note(el).textContent, "Loading the view of hoststats.");
  assert.deepEqual(el.fired.map((e) => [e.type, e.bubbles, e.detail]), [["tehas-plugin-view:state", true, { state: "loading" }]]);
  el.disconnect();
});

test("each load gets one port of its own, and a ready on it shows the view", async () => {
  const el = view();
  const [frame] = frames(el);
  const posted = windowOf(frame);
  load(frame);
  assert.equal(posted.length, 1);
  assert.deepEqual(posted[0].data, { type: "port", v: 1 });
  assert.equal(posted[0].target, "*");
  assert.equal(posted[0].transfer.length, 1);
  assert.ok(posted[0].transfer[0] instanceof MessagePort);
  posted[0].transfer[0].postMessage({ type: "ready", v: 1 });
  await tick();
  assert.equal(state(el), "ready");
  assert.equal(note(el).hidden, true);
  el.disconnect();
});

test("a new load revokes the old port: a ready on it is dropped, and the view waits for the new one", async () => {
  const el = view();
  const [frame] = frames(el);
  const posted = windowOf(frame);
  load(frame);
  const old = posted[0].transfer[0];
  const closed = closing(old);
  old.postMessage({ type: "ready", v: 1 });
  await tick();
  assert.equal(state(el), "ready");
  load(frame);
  await closed;
  assert.equal(state(el), "loading");
  assert.equal(posted.length, 2);
  const fresh = posted[1].transfer[0];
  assert.notEqual(fresh, old);
  old.postMessage({ type: "ready", v: 1 });
  await tick();
  assert.equal(state(el), "loading");
  fresh.postMessage({ type: "press", v: 1, action: "refresh" });
  await tick();
  assert.equal(state(el), "loading");
  fresh.postMessage({ type: "ready", v: 1 });
  await tick();
  assert.equal(state(el), "ready");
  // A ready sent on the old port just before the next load is dropped too.
  fresh.postMessage({ type: "ready", v: 1 });
  load(frame);
  await tick();
  assert.equal(state(el), "loading");
  el.disconnect();
});

test("a load while loading tells nothing new: one event for each change of state", async () => {
  const el = view();
  const [frame] = frames(el);
  const posted = windowOf(frame);
  load(frame);
  load(frame);
  posted[1].transfer[0].postMessage({ type: "ready", v: 1 });
  await tick();
  assert.deepEqual(el.fired.map((e) => e.detail.state), ["loading", "ready"]);
  el.disconnect();
});

test("a ready view stays ready past the wait", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const el = view();
    const [frame] = frames(el);
    const posted = windowOf(frame);
    load(frame);
    posted[0].transfer[0].postMessage({ type: "ready", v: 1 });
    await tick();
    mock.timers.tick(READY_MS);
    assert.equal(state(el), "ready");
    assert.equal(frames(el).length, 1);
    el.disconnect();
  } finally {
    mock.timers.reset();
  }
});

test("an attribute set to the value it has, or set before the element is on a page, loads nothing", () => {
  const el = view();
  const [frame] = frames(el);
  el.setAttribute("src", SRC);
  assert.deepEqual(frames(el), [frame]);
  el.disconnect();
  const before = made.filter((n) => n.tag === "iframe").length;
  const later = new View();
  later.setAttribute("name", "hoststats");
  later.setAttribute("src", SRC);
  assert.equal(made.filter((n) => n.tag === "iframe").length, before);
  later.connect();
  assert.equal(frames(later).length, 1);
  later.disconnect();
});

test("an element upgraded on a page with its attributes in place makes one frame and tells one state", () => {
  // The order a browser follows when the module runs after the parser: one
  // attribute change for each attribute present, with the element already on
  // the page, and then connected.
  const before = made.filter((n) => n.tag === "iframe").length;
  const el = new View();
  el.attrs.name = "hoststats";
  el.attrs.src = SRC;
  el.isConnected = true;
  el.attributeChangedCallback("name", null, "hoststats");
  el.attributeChangedCallback("src", null, SRC);
  el.connectedCallback();
  assert.equal(made.filter((n) => n.tag === "iframe").length, before + 1);
  assert.equal(frames(el).length, 1);
  assert.deepEqual(el.fired.map((e) => e.detail.state), ["loading"]);
  el.setAttribute("src", "https://plugin-hoststats.example.org/other/");
  assert.equal(made.filter((n) => n.tag === "iframe").length, before + 2);
  el.disconnect();
  el.setAttribute("src", SRC);
  assert.equal(made.filter((n) => n.tag === "iframe").length, before + 2);
});

test("a view that does not say ready in time has failed, and its frame and port go", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const el = view();
    const [frame] = frames(el);
    const posted = windowOf(frame);
    load(frame);
    const closed = closing(posted[0].transfer[0]);
    mock.timers.tick(READY_MS - 1);
    assert.equal(state(el), "loading");
    mock.timers.tick(1);
    assert.equal(state(el), "failed");
    assert.equal(frames(el).length, 0);
    assert.equal(note(el).textContent, "The view of hoststats did not load.");
    assert.equal(note(el).hidden, false);
    await closed;
    el.disconnect();
  } finally {
    mock.timers.reset();
  }
});

test("off takes the frame away, and the view comes back when off goes", () => {
  const el = view();
  el.setAttribute("off", "");
  assert.equal(state(el), "off");
  assert.equal(frames(el).length, 0);
  assert.equal(note(el).textContent, "hoststats is off.");
  el.removeAttribute("off");
  assert.equal(state(el), "loading");
  assert.equal(frames(el).length, 1);
  el.disconnect();
});

test("a new address loads a new frame in place of the old", () => {
  const el = view();
  const [first] = frames(el);
  el.setAttribute("src", "https://plugin-hoststats.example.org/other/");
  const now = frames(el);
  assert.equal(now.length, 1);
  assert.notEqual(now[0], first);
  assert.equal(now[0].src, "https://plugin-hoststats.example.org/other/");
  el.disconnect();
});

test("leaving the page takes the frame, the port and the wait away", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const el = view();
    const [frame] = frames(el);
    const posted = windowOf(frame);
    load(frame);
    const closed = closing(posted[0].transfer[0]);
    el.disconnect();
    await closed;
    assert.equal(frames(el).length, 0);
    const fired = el.fired.length;
    mock.timers.tick(READY_MS);
    assert.equal(el.fired.length, fired);
    load(frame);
    assert.equal(posted.length, 1);
  } finally {
    mock.timers.reset();
  }
});

test("a name is a letter and then letters or digits, twelve at most", () => {
  for (const name of ["h", "h0", "abcdefghijkl"]) {
    const el = view({ name, src: SRC });
    assert.equal(state(el), "loading", name);
    assert.equal(frames(el).length, 1, name);
    el.disconnect();
  }
});

test("a bad name or address loads nothing and has failed", () => {
  for (const attrs of [
    { name: "hoststats", src: "https://example.org/fun/x.html" },
    { name: "hoststats" },
    { name: "Host Stats", src: SRC },
    { name: "abcdefghijklm", src: SRC },
    { name: "1hoststats", src: SRC },
    { src: SRC },
  ]) {
    const before = made.filter((n) => n.tag === "iframe").length;
    const el = view(attrs);
    assert.equal(state(el), "failed", JSON.stringify(attrs));
    assert.equal(frames(el).length, 0);
    assert.equal(made.filter((n) => n.tag === "iframe").length, before);
    assert.equal(note(el).textContent, "This view has no address it may load.");
    el.disconnect();
  }
});
