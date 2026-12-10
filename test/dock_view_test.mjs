// Tests the dock with a plugin's view (host/fun/dock.js): a press frames the
// view through <tehas-plugin-view> (host/fun/kit/plugin-view.js), whose frame
// is sandboxed with scripts alone, so the view's origin is opaque, and the
// view gets its port. A view that failed loads again on the next press. A
// view that asks for a page of its own is a plain link to a new tab. A stub
// document stands for the page; the ports are node's own.
//
//   node --test test/dock_view_test.mjs
import assert from "node:assert/strict";
import { mock, test } from "node:test";
import { body, defined, nav, sample } from "./dock_stub.mjs";

// The element is the module the dock loads on its first press; here it is
// loaded first, so the element the dock makes is one already.
const { SANDBOX } = await import("../host/fun/kit/plugin-view.js");
await import("../host/fun/dom.js");
await import("../host/fun/dock.js");
await new Promise((r) => setTimeout(r, 0));
// The element's wait for a ready runs on this clock.
mock.timers.enable({ apis: ["setTimeout"] });

const [map, health] = sample.plugins[0].views;
const link = (label) => nav.querySelectorAll(".dock-link").find((l) => l.textContent === label);
const dock = () => body.querySelector(".dock");
const shown = () => dock().querySelector(".dock-body").kids;
const frameOf = (view) => view.kids.find((k) => k.tag === "iframe");

function press(l) {
  let prevented = false;
  const e = { button: 0, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, preventDefault() { prevented = true; } };
  for (const f of l.listeners.click) f(e);
  return prevented;
}

function load(frame) {
  const posted = [];
  frame.contentWindow = { postMessage: (data, target, transfer) => posted.push({ data, target, transfer }) };
  for (const f of frame.listeners.load) f();
  return posted;
}

test("a plugin's view is framed in <tehas-plugin-view>, sandboxed with scripts alone, and gets its port", () => {
  assert.equal(press(link(map.label)), true);
  assert.equal(dock().hidden, false);
  const kids = shown();
  assert.equal(kids.length, 1);
  const [view] = kids;
  assert.equal(view.tag, "tehas-plugin-view");
  assert.ok(view instanceof defined.get("tehas-plugin-view"));
  assert.equal(view.getAttribute("name"), "floorplan");
  assert.equal(view.getAttribute("src"), map.url);
  const frame = frameOf(view);
  assert.equal(frame.attrs.sandbox, "allow-scripts");
  assert.equal(frame.attrs.sandbox, SANDBOX);
  assert.equal(frame.src, map.url);
  const posted = load(frame);
  assert.equal(posted.length, 1);
  assert.deepEqual(posted[0].data, { type: "port", v: 1 });
  assert.equal(posted[0].transfer.length, 1);
  assert.ok(posted[0].transfer[0] instanceof MessagePort);
  posted[0].transfer[0].close();
  press(link(map.label));
  assert.equal(dock().hidden, true);
});

test("a view that failed to load loads again on the next press, and one still loading is kept", () => {
  press(link(map.label));
  const first = shown()[0];
  assert.equal(first.getAttribute("data-tehas-state"), "loading");
  press(link(map.label));
  press(link(map.label));
  assert.equal(shown()[0], first, "a view still loading is kept while the dock is closed");
  // No ready in time: the element fails and its frame goes.
  mock.timers.tick(10000);
  assert.equal(first.getAttribute("data-tehas-state"), "failed");
  assert.equal(frameOf(first), undefined);
  press(link(map.label));
  const again = shown();
  assert.equal(again.length, 1);
  assert.notEqual(again[0], first);
  assert.equal(again[0].getAttribute("data-tehas-state"), "loading");
  assert.equal(frameOf(again[0]).attrs.sandbox, "allow-scripts");
  press(link(map.label));
});

test("a view that asks for a page of its own is a plain link to a new tab, with no element", () => {
  const l = link(health.label);
  assert.equal(l.href, health.url);
  assert.equal(l.target, "_blank");
  assert.equal(l.rel, "noopener noreferrer");
  assert.equal((l.listeners.click || []).length, 0);
  assert.ok(!shown().some((k) => k.getAttribute("src") === health.url));
});

test("a view that timed out tells the person how to sign in, and the next press builds it again", () => {
  press(link(map.label));
  const first = shown()[0];
  const hint = () => dock().querySelector(".dock-hint");
  assert.equal(hint().hidden, true);
  mock.timers.tick(10000);
  assert.equal(first.getAttribute("data-tehas-state"), "failed");
  assert.equal(hint().hidden, false);
  assert.equal(hint().textContent, "If it asks you to sign in, open it in a new tab, sign in there, then press it again.");
  press(link(map.label));
  const again = shown()[0];
  assert.notEqual(again, first);
  assert.equal(again.getAttribute("data-tehas-state"), "loading");
  assert.equal(frameOf(again).attrs.sandbox, "allow-scripts");
  assert.equal(hint().hidden, true);
  press(link(map.label));
});

test("one press on a failed view that is shown builds it again, and does not close the dock", () => {
  press(link(map.label));
  const first = shown()[0];
  mock.timers.tick(10000);
  assert.equal(first.getAttribute("data-tehas-state"), "failed");
  press(link(map.label));
  assert.equal(dock().hidden, false);
  const again = shown()[0];
  assert.notEqual(again, first);
  assert.equal(again.getAttribute("data-tehas-state"), "loading");
  assert.equal(frameOf(again).attrs.sandbox, "allow-scripts");
  assert.equal(dock().querySelector(".dock-hint").hidden, true);
  press(link(map.label));
});
