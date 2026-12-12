// Tests the dock's load of <tehas-plugin-view> (host/fun/dock.js): the
// element's module loads on the first press of a plugin's view, and a load
// that fails marks the view failed, so the next press makes it again and
// asks for the module again. The dock runs from a copy in a folder of its
// own, where the module is missing until the test puts it there. That an
// element made before its module loaded is upgraded is checked in a browser
// (test/browser/plugin-view-check.mjs).
//
//   node --test test/dock_view_import_test.mjs
import assert from "node:assert/strict";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";

import { body, defined, nav, sample } from "./dock_stub.mjs";

const fun = new URL("../host/fun/", import.meta.url).pathname;
const dir = mkdtempSync(join(tmpdir(), "dock-import-"));
after(() => rmSync(dir, { recursive: true, force: true }));
copyFileSync(join(fun, "dock.js"), join(dir, "dock.js"));
await import("../host/fun/dom.js");
await import(join(dir, "dock.js"));
await new Promise((r) => setTimeout(r, 0));

const [map] = sample.plugins[0].views;
const link = nav.querySelectorAll(".dock-link").find((l) => l.textContent === map.label);
const shown = () => body.querySelector(".dock").querySelector(".dock-body").kids;
const press = () => {
  const e = { button: 0, metaKey: false, ctrlKey: false, shiftKey: false, altKey: false, preventDefault() {} };
  for (const f of link.listeners.click) f(e);
};
const settle = () => new Promise((r) => setTimeout(r, 50));

test("a module that does not load marks the view failed, and the next press loads it again", async () => {
  press();
  const first = shown()[0];
  assert.equal(first.tag, "tehas-plugin-view");
  await settle();
  assert.equal(defined.get("tehas-plugin-view"), undefined);
  assert.equal(first.getAttribute("data-tehas-state"), "failed");
  assert.equal(first.textContent, "The view could not be loaded.");
  // The module is there now: a press after closing makes the view again,
  // and its load defines the element.
  mkdirSync(join(dir, "kit"));
  copyFileSync(join(fun, "kit/plugin-view.js"), join(dir, "kit/plugin-view.js"));
  press();
  press();
  const again = shown();
  assert.equal(again.length, 1);
  assert.notEqual(again[0], first);
  await settle();
  assert.ok(defined.get("tehas-plugin-view"));
  assert.notEqual(again[0].getAttribute("data-tehas-state"), "failed");
});
