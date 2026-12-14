// host/fun/kit/vendor/solid.js: the two helpers Solid 2's JSX compiler
// writes into a plugin view, which a page of compiled JSX calls on the nodes
// of its template. `addEvent` binds a handler given as a value, as
// `onClick={props.press}` is, and `claimElement` claims every `<a href>` and
// `<form action>`. Here they run on plain nodes against the bundle the kit
// serves, as the kit's other node tests do; the stub of kit_stub.mjs stands
// for the document. That vetting lets a view import both in the shape the
// compiler writes is
// `a_view_takes_the_helpers_the_compiler_writes_for_handlers_and_links` in
// console/core/src/plugin/dist.rs.
//
//   node --test test/kit_compiler_test.mjs
import "./kit_stub.mjs";
import { test } from "node:test";
import assert from "node:assert/strict";
import { addEvent, claimElement } from "../host/fun/kit/vendor/solid.js";

// A node of a template, with only what the two helpers call on it. A
// browser would call a stored listener with the node as its `this`; the
// calls here do the same.
function element(tagName) {
  return {
    tagName,
    textContent: "top",
    listeners: {},
    addEventListener(type, fn) {
      (this.listeners[type] ||= []).push(fn);
    },
  };
}

test("the bundle the kit serves exports both helpers", () => {
  assert.equal(typeof addEvent, "function");
  assert.equal(typeof claimElement, "function");
});

test("addEvent binds a handler given as a value and returns it", () => {
  const node = element("BUTTON");
  const seen = [];
  const press = (e) => seen.push(e.type);
  const listener = addEvent(node, "click", press, false);
  assert.equal(listener, press);
  assert.deepEqual(Object.keys(node.listeners), ["click"]);
  assert.equal(node.listeners.click.length, 1);
  node.listeners.click[0].call(node, { type: "click", target: node });
  assert.deepEqual(seen, ["click"]);
});

test("addEvent keeps two handlers of one event both bound, each undoable", () => {
  const node = element("BUTTON");
  const first = () => {};
  const second = () => {};
  assert.equal(addEvent(node, "click", first, false), first);
  assert.equal(addEvent(node, "click", second, false), second);
  assert.deepEqual(node.listeners.click, [first, second]);
});

test("claimElement returns the claimed anchor and holds a claim already made", () => {
  const anchor = element("A");
  assert.equal(claimElement(anchor), anchor);
  assert.equal(claimElement(anchor), anchor);
});
