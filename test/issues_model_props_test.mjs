// Property tests of the issues model (host/fun/factory/tehas-factory-issues.model.js):
// chips(), emptyText() and issuesModel(), each property checked on generated
// files of live/status.json. The read only model shares chips() and the row
// cap MAX (test/readonly_model_props_test.mjs). Examples are in
// test/dashboard_host_test.mjs.
//
//   node --test test/issues_model_props_test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import fc, { check } from "./fast_check.mjs";
import { MAX, chips, emptyText, issuesModel } from "../host/fun/factory/tehas-factory-issues.model.js";
import { ago, webHref } from "../host/fun/page-data.js";

const LISTS = ["queued", "awaiting", "stopped", "completed"];
const WHEN = { queued: "updatedAt", awaiting: "updatedAt", stopped: "updatedAt", completed: "closedAt" };
const TITLES = { queued: "In line", awaiting: "Waiting for your review", stopped: "Stopped, needs attention", completed: "Completed" };
const EMPTY = {
  queued: "Nothing is waiting. Run tehas start <issue>.",
  awaiting: "No pull request is waiting.",
  stopped: "Nothing is stopped.",
  completed: "Nothing completed yet.",
};

const nowMs = fc.integer({ min: 0, max: 4102444800000 });
const stamp = fc.oneof(
  fc.date({ min: new Date(0), max: new Date(4102444800000), noInvalidDate: true }).map((d) => d.toISOString()),
  fc.string(),
  fc.constant(undefined),
);
// Addresses no link may take, and paths that only look like a host page's,
// are drawn often enough to meet at 100 cases.
const notWeb = fc.constantFrom("javascript:alert(1)", "data:text/html,x", "ftp://example.com/");
const link = fc.oneof(
  fc.constant(null),
  fc.constant(""),
  fc.webUrl(),
  fc.string().map((s) => "/host/" + s),
  fc.constantFrom("/host", "/hostX", "/hosts/a"),
  notWeb,
  fc.string(),
);
const note = fc.record({ text: fc.oneof(fc.string(), fc.integer()), link }, { requiredKeys: ["text"] });
const notes = fc.array(note, { maxLength: 5 });
const issue = fc.record(
  {
    number: fc.integer({ min: 1, max: 1e6 }),
    title: fc.oneof(fc.string(), fc.constant(null)),
    url: fc.oneof(fc.webUrl(), notWeb, fc.integer(), fc.string()),
    updatedAt: stamp,
    closedAt: stamp,
  },
  { requiredKeys: ["number"] },
);
// An item of a list: an issue, or what a list may hold that is not one.
const item = fc.oneof({ weight: 4, arbitrary: issue }, fc.constant(null), fc.integer(), fc.string(), fc.array(fc.integer(), { maxLength: 2 }));
// size "max": by default fast-check draws at most 10 items, so a list would
// never pass MAX and the row cap would go untested. A list of MAX or MAX + 1
// issues meets the cap's edge.
const list = fc.oneof(
  { weight: 4, arbitrary: fc.array(item, { maxLength: 3 * MAX, size: "max" }) },
  fc.array(issue, { minLength: MAX, maxLength: MAX + 1 }),
  fc.constant(undefined),
  fc.string(),
  fc.constant({}),
);
const status = fc.oneof(
  { weight: 6, arbitrary: fc.record({
    repo: fc.string(),
    links: fc.oneof(fc.record(Object.fromEntries(LISTS.map((l) => [l, fc.oneof(link, fc.integer())])), { requiredKeys: [] }), fc.constant(null)),
    ...Object.fromEntries(LISTS.map((l) => [l, list])),
  }, { requiredKeys: [] }) },
  fc.constant(null),
  fc.constant(undefined),
  fc.array(fc.integer(), { maxLength: 2 }),
  fc.string(),
);
const listName = fc.oneof(fc.constantFrom(...LISTS), fc.constantFrom("__proto__", "toString", "running", ""), fc.string(), fc.constant(undefined));
// A host bridge whose ticket links are a function of the repository and the
// issue's address, and whose notes are a function of the issue number.
const host = fc.oneof(
  fc.constant(undefined),
  fc.tuple(fc.func(fc.oneof(fc.constant(null), fc.constant(""), fc.webUrl())), fc.func(notes))
    .map(([t, f]) => ({ ticket: (repo, url) => t(repo, url), notes: (n) => f(n) })),
);
const objects = (s, name) => {
  const l = s && typeof s === "object" && !Array.isArray(s) ? s[name] : null;
  return Array.isArray(l) ? l.filter((it) => it && typeof it === "object") : [];
};
const deepFreeze = (v) => {
  if (v && typeof v === "object" && !Object.isFrozen(v)) {
    Object.freeze(v);
    for (const k of Object.keys(v)) deepFreeze(v[k]);
  }
  return v;
};

test("chips: one chip per note, its text the note's as a string, a link only where the note has one, away unless the link is a host page", () => {
  check(fc.property(notes, (ns) => {
    const cs = chips(ns);
    assert.equal(cs.length, ns.length);
    ns.forEach((n, i) => {
      assert.equal(cs[i].text, String(n.text));
      assert.equal(cs[i].href, n.link || null);
      assert.equal(cs[i].away, Boolean(n.link) && !n.link.startsWith("/host/"));
      // Round trip: the note's text and link come back from its chip.
      assert.deepEqual({ text: cs[i].text, link: cs[i].href }, { text: String(n.text), link: n.link || null });
    });
  }), 10_000);
});

test("chips: anything other than an array is no chips", () => {
  check(fc.property(fc.oneof(fc.constant(null), fc.constant(undefined), fc.string(), fc.integer(), fc.object()), (v) => {
    assert.deepEqual(chips(v), []);
  }), 10_000);
});

test("emptyText: a list's name gives that list's text, any other name the queue's", () => {
  check(fc.property(listName, (name) => {
    assert.equal(emptyText(name), EMPTY[LISTS.includes(name) ? name : "queued"]);
  }), 10_000);
});

test("issuesModel: never throws, and its rows are the first MAX items of the list, its count all of them and the link to the rest there only past MAX", () => {
  check(fc.property(status, listName, nowMs, host, (s, name, now, h) => {
    const m = issuesModel(deepFreeze(s), { list: name }, now, h);
    const known = LISTS.includes(name) ? name : "queued";
    const items = objects(s, known);
    assert.equal(m.name, known);
    assert.equal(m.title, TITLES[known]);
    assert.equal(m.rows.length, Math.min(MAX, items.length));
    assert.equal(m.n, items.length ? "(" + items.length + ")" : "");
    assert.equal(m.more !== null, items.length > MAX);
    if (m.more) assert.equal(m.more.text, "all " + items.length + " on GitHub");
    m.rows.forEach((r, i) => {
      assert.equal(r.number, items[i].number);
      assert.equal(r.title, String(items[i].title ?? ""));
      assert.equal(typeof r.href, "string");
      assert.equal(typeof r.when, "string");
      assert.deepEqual(r.notes, chips(h ? h.notes(items[i].number) : []));
    });
  }), 10_000);
});

test("issuesModel: a row links where the host bridge says, else to the issue's address as a link may take it, and the link to the rest to the list's address the same way; a row's time is the list's own stamp, else the last update", () => {
  check(fc.property(status, listName, nowMs, host, (s, name, now, h) => {
    const m = issuesModel(deepFreeze(s), { list: name }, now, h);
    const items = objects(s, m.name);
    m.rows.forEach((r, i) => {
      const it = items[i];
      assert.equal(r.href, (h ? h.ticket(s.repo, it.url) : null) || webHref(it.url));
      assert.equal(r.when, ago(it[WHEN[m.name]] || it.updatedAt, now));
    });
    const links = s && typeof s === "object" && s.links && typeof s.links === "object" ? s.links : {};
    if (m.more) assert.equal(m.more.href, webHref(links[m.name]));
  }), 10_000);
});

test("issuesModel: the list it shows is a fixed point, the same file gives the same model, and the file is not changed", () => {
  check(fc.property(status, listName, nowMs, (s, name, now) => {
    const m = issuesModel(deepFreeze(s), { list: name }, now);
    assert.deepEqual(issuesModel(s, { list: m.name }, now), m);
    assert.equal(emptyText(m.name), emptyText(name));
  }), 10_000);
});
