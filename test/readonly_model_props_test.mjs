// Property tests of the read only model (host/fun/factory/tehas-factory-readonly.model.js):
// readonlyModel(), each property checked on generated files of
// live/status.json. It shares chips() and the row cap MAX with the issues
// model (test/issues_model_props_test.mjs). Examples are in
// test/dashboard_host_test.mjs.
//
//   node --test test/readonly_model_props_test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import fc, { check } from "./fast_check.mjs";
import { readonlyModel } from "../host/fun/factory/tehas-factory-readonly.model.js";
import { MAX, chips } from "../host/fun/factory/tehas-factory-issues.model.js";
import { stateModel } from "../host/fun/factory/tehas-factory-state.model.js";
import { ago } from "../host/fun/page-data.js";

const nowMs = fc.integer({ min: 0, max: 4102444800000 });
const stamp = fc.date({ min: new Date(0), max: new Date(4102444800000), noInvalidDate: true }).map((d) => d.toISOString());
const link = fc.oneof(fc.constant(null), fc.constant(""), fc.webUrl(), fc.string().map((s) => "/host/" + s), fc.string());
const notes = fc.array(fc.record({ text: fc.oneof(fc.string(), fc.integer()), link }, { requiredKeys: ["text"] }), { maxLength: 5 });
// The falsy values a file may hold (0, false, "") are drawn often enough to
// meet at 100 cases.
const falsy = fc.constantFrom(0, false, "");
const change = fc.record(
  {
    title: fc.oneof(fc.string(), fc.integer(), falsy, fc.constant(null), fc.constant(undefined)),
    branch: fc.oneof(fc.string(), fc.constant(""), fc.constant(undefined)),
    body: fc.oneof(fc.string(), fc.integer(), falsy, fc.constant(null), fc.constant(undefined)),
  },
  { requiredKeys: [] },
);
const start = fc.record(
  {
    issue: fc.integer({ min: 1, max: 1e6 }),
    how: fc.constantFrom("cycle", "start"),
    at: fc.oneof(stamp, fc.constant(undefined), fc.constant("")),
    workspace: fc.oneof(fc.string(), fc.constant(undefined)),
    change: fc.oneof({ weight: 3, arbitrary: change }, fc.constant(null), fc.constant(undefined), fc.string()),
  },
  { requiredKeys: ["issue", "how"] },
);
// A start, or what the list may hold that is not one.
const entry = fc.oneof({ weight: 6, arbitrary: start }, fc.constant(null), fc.integer(), fc.string());
const truthy = fc.oneof(fc.boolean(), fc.constantFrom(0, 1, "", "yes", null), fc.constant(undefined));
const status = fc.oneof(
  { weight: 6, arbitrary: fc.record({
    readOnly: fc.oneof(
      { weight: 4, arbitrary: fc.record({
        on: truthy,
        // size "max": by default fast-check draws at most 10 items, so the
        // starts would never pass MAX and the row cap would go untested.
        starts: fc.oneof({ weight: 4, arbitrary: fc.array(entry, { maxLength: 3 * MAX, size: "max" }) }, fc.constant(null), fc.string(), fc.constant({})),
      }, { requiredKeys: [] }) },
      fc.constant(null),
      fc.boolean(),
      fc.array(fc.integer(), { maxLength: 2 }),
    ),
  }, { requiredKeys: [] }) },
  fc.constant(null),
  fc.constant(undefined),
  fc.string(),
  fc.array(fc.integer(), { maxLength: 2 }),
);
// A host bridge whose notes are a function of the issue number.
const host = fc.oneof(
  fc.constant(undefined),
  fc.func(notes).map((f) => ({ ticket: () => null, notes: (n) => f(n) })),
);
const obj = (v) => (v && typeof v === "object" && !Array.isArray(v) ? v : {});
const deepFreeze = (v) => {
  if (v && typeof v === "object" && !Object.isFrozen(v)) {
    Object.freeze(v);
    for (const k of Object.keys(v)) deepFreeze(v[k]);
  }
  return v;
};

test("readonlyModel: never throws; on just when the file says so and as the state row marks it, no rows when off, the first MAX starts as rows and the count all of them", () => {
  check(fc.property(status, nowMs, host, (s, now, h) => {
    const m = readonlyModel(s, now, h);
    const ro = obj(obj(s).readOnly);
    assert.equal(m.on, Boolean(ro.on));
    assert.equal(m.on, stateModel(s, null, now).readOnly);
    const starts = m.on && Array.isArray(ro.starts) ? ro.starts.filter((r) => r && typeof r === "object") : [];
    assert.equal(m.rows.length, Math.min(MAX, starts.length));
    assert.equal(m.n, starts.length ? "(" + starts.length + ")" : "");
    m.rows.forEach((row, i) => {
      assert.equal(row.issue, starts[i].issue);
      assert.deepEqual(row.notes, chips(h ? h.notes(starts[i].issue) : []));
    });
  }), 10_000);
});

test("readonlyModel: a row says the change it would have opened, or that the start opened none, where it worked and when, and the change's body as text", () => {
  check(fc.property(status, nowMs, (s, now) => {
    const m = readonlyModel(s, now);
    const list = obj(obj(s).readOnly).starts;
    const starts = Array.isArray(list) ? list.filter((r) => r && typeof r === "object") : [];
    m.rows.forEach((row, i) => {
      const r = starts[i];
      const ch = r.change && typeof r.change === "object" ? r.change : null;
      for (const k of ["text", "where", "body"]) assert.equal(typeof row[k], "string");
      assert.equal(row.text, ch ? String(ch.title ?? "") : r.how + " started, no pull request yet");
      assert.equal(row.body, ch && ch.body ? String(ch.body) : "");
      if (ch && ch.branch) assert.ok(row.where.startsWith(ch.branch + " in "), row.where);
      if (r.workspace) assert.ok(row.where.includes(r.workspace));
      if (r.at) assert.ok(row.where.endsWith(", " + ago(r.at, now)), row.where);
      else assert.ok(row.where === (ch && ch.branch ? ch.branch + " in " : "") + (r.workspace || ""), row.where);
    });
  }), 10_000);
});

test("readonlyModel: the same file gives the same model, and the file is not changed", () => {
  check(fc.property(status, nowMs, (s, now) => {
    const m = readonlyModel(deepFreeze(s), now);
    assert.deepEqual(readonlyModel(s, now), m);
  }), 10_000);
});
