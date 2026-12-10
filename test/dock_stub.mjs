// A stub document for the dock's tests (host/fun/dock.js): nodes, the
// custom element registry and the page's globals, with the plugins' sample
// as the bridge's answer. Importing it installs the globals.
import { readFileSync } from "node:fs";

export function node(tag) {
  return {
    tag, className: "", textContent: "", hidden: false, kids: [], attrs: {}, listeners: {}, style: {}, parent: null,
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, f) { (this.listeners[type] ||= []).push(f); },
    append(...kids) { for (const k of kids) adopt(this, k); },
    remove() { drop(this); },
    focus() {},
    all() { return this.kids.flatMap((k) => [k, ...(k.all ? k.all() : [])]); },
    querySelectorAll(sel) { return this.all().filter((k) => k.className === sel.slice(1)); },
    querySelector(sel) { return this.querySelectorAll(sel)[0] || null; },
  };
}

// A node put in the page connects, and taken out disconnects, as a custom
// element does in a browser.
function adopt(parent, kid) {
  kid.parent = parent;
  parent.kids.push(kid);
  if (kid.connectedCallback) {
    kid.isConnected = true;
    kid.connectedCallback();
  }
}

function drop(kid) {
  if (kid.parent) kid.parent.kids = kid.parent.kids.filter((k) => k !== kid);
  kid.parent = null;
  if (kid.disconnectedCallback) {
    kid.isConnected = false;
    kid.disconnectedCallback();
  }
}

// The element's base: attributes that call back as a browser's do.
class Base {
  constructor() {
    this.attrs = {};
    this.kids = [];
    this.style = {};
    this.hidden = false;
    this.className = "";
    this.isConnected = false;
    this.parent = null;
  }
  setAttribute(k, v) {
    const before = this.getAttribute(k);
    this.attrs[k] = String(v);
    if (this.constructor.observedAttributes.includes(k)) this.attributeChangedCallback(k, before, this.attrs[k]);
  }
  removeAttribute(k) { delete this.attrs[k]; }
  getAttribute(k) { return this.attrs[k] ?? null; }
  hasAttribute(k) { return k in this.attrs; }
  append(...kids) { for (const k of kids) adopt(this, k); }
  remove() { drop(this); }
  all() { return this.kids.flatMap((k) => [k, ...(k.all ? k.all() : [])]); }
  addEventListener(type, f) { ((this.listeners ||= {})[type] ||= []).push(f); }
  dispatchEvent(e) {
    for (const f of this.listeners?.[e.type] || []) f(e);
    return true;
  }
}

export const nav = node("nav");
export const body = node("body");
export const defined = new Map();
globalThis.HTMLElement = Base;
globalThis.customElements = { define: (n, c) => defined.set(n, c), get: (n) => defined.get(n) };
globalThis.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };
globalThis.document = {
  body,
  createElement(tag) {
    const Made = defined.get(tag);
    if (Made) {
      const n = new Made();
      n.tag = tag;
      return n;
    }
    return node(tag);
  },
  querySelector: (sel) => (sel === ".topbar nav" ? nav : null),
  addEventListener() {},
};
globalThis.location = { origin: "https://factory.example" };
export const sample = JSON.parse(readFileSync(new URL("./fixtures/live/plugins.json", import.meta.url), "utf8"));
globalThis.fetch = async () => ({ ok: true, status: 200, json: async () => sample });
