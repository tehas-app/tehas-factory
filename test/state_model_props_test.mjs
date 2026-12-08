// Property tests of the state model (host/fun/factory/tehas-factory-state.model.js):
// stateModel(), each property checked on generated files of live/status.json
// and live/running.json. Examples are in test/dashboard_host_test.mjs.
//
//   node --test test/state_model_props_test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import fc, { check } from "./fast_check.mjs";
import { stateModel } from "../host/fun/factory/tehas-factory-state.model.js";
import { ago, webHref } from "../host/fun/page-data.js";

const nowMs = fc.integer({ min: 0, max: 4102444800000 });
const secs = fc.integer({ min: 0, max: 4102444800 });
const number = fc.integer({ min: 1, max: 12 });
const cycle = fc.record(
  { issue: number, running: fc.boolean(), status: fc.string(), startedAt: secs, updatedAt: secs },
  { requiredKeys: ["issue"] },
);
const junk = fc.oneof(fc.constant(null), fc.integer(), fc.string(), fc.record({ issue: fc.constantFrom(0, -1, 1.5, "3") }));
const running = fc.oneof(
  { weight: 6, arbitrary: fc.record({
    cycles: fc.oneof({ weight: 4, arbitrary: fc.array(fc.oneof({ weight: 4, arbitrary: cycle }, junk), { maxLength: 6 }) }, fc.constant(null)),
    last: fc.oneof(cycle, junk),
  }, { requiredKeys: [] }) },
  cycle,
  fc.constant(null),
  fc.constant(undefined),
  fc.string(),
);
const truthy = fc.oneof(fc.boolean(), fc.constantFrom(0, 1, "", "yes", null), fc.constant(undefined));
const link = fc.oneof(
  fc.webUrl(),
  fc.constantFrom("javascript:alert(1)", "data:text/html,x", "/issues", "issues?q=1", "http://", "ftp://example.com/"),
  fc.string(),
  fc.integer(),
  fc.constant(null),
);
const status = fc.oneof(
  { weight: 6, arbitrary: fc.record({
    paused: truthy,
    noResources: truthy,
    readOnly: fc.oneof(fc.record({ on: truthy }, { requiredKeys: [] }), fc.constant(null), fc.boolean(), fc.string()),
    generatedAt: fc.oneof(fc.date({ min: new Date(0), max: new Date(4102444800000), noInvalidDate: true }).map((d) => d.toISOString()), fc.string(), fc.integer()),
    links: fc.oneof(fc.record({ all: link }, { requiredKeys: [] }), fc.constant(null), fc.array(link, { maxLength: 2 })),
  }, { requiredKeys: [] }) },
  fc.constant(null),
  fc.constant(undefined),
  fc.string(),
  fc.array(fc.integer(), { maxLength: 2 }),
);
const obj = (v) => (v && typeof v === "object" && !Array.isArray(v) ? v : {});
const deepFreeze = (v) => {
  if (v && typeof v === "object" && !Object.isFrozen(v)) {
    Object.freeze(v);
    for (const k of Object.keys(v)) deepFreeze(v[k]);
  }
  return v;
};

test("stateModel: never throws; paused before working, working before out of resources, and idle only when none holds", () => {
  check(fc.property(status, running, nowMs, (s, r, now) => {
    const m = stateModel(s, r, now);
    const st = obj(s);
    const v = globalThis.TEHAS_CONSOLE_TABS.view(r, null);
    const finishing = v.tabs.filter((t) => t.running).map((t) => t.issue);
    assert.ok(["pill pause", "pill run", "pill idle"].includes(m.pill), m.pill);
    if (st.paused) {
      assert.equal(m.pill, "pill pause");
      assert.equal(m.state, finishing.length ? "paused, finishing " + finishing.map((n) => "#" + n).join(", ") : "paused");
    } else if (v.running) {
      assert.equal(m.pill, "pill run");
      assert.equal(m.state, v.running > 1 ? "working on " + v.running : "working");
    } else if (st.noResources) {
      assert.deepEqual([m.pill, m.state], ["pill pause", "no resources"]);
    } else {
      assert.deepEqual([m.pill, m.state], ["pill idle", "idle"]);
    }
  }), 10_000);
});

test("stateModel: the read only mark is a boolean that holds just when the file says so, and the queue's age is the age of its stamp", () => {
  check(fc.property(status, running, nowMs, (s, r, now) => {
    const m = stateModel(s, r, now);
    assert.equal(m.readOnly, Boolean(obj(obj(s).readOnly).on));
    assert.equal(m.fresh, "queue read " + ago(obj(s).generatedAt, now));
  }), 10_000);
});

test("stateModel: the link to all issues is the file's own address when it is http, https or relative to the page, else no link, and reading it again changes nothing", () => {
  check(fc.property(status, running, nowMs, (s, r, now) => {
    const m = stateModel(s, r, now);
    const given = obj(obj(s).links).all;
    assert.equal(typeof m.all, "string");
    if (m.all !== "") {
      assert.equal(m.all, given);
      assert.ok(["http:", "https:"].includes(new URL(m.all, "https://page.invalid/").protocol));
    }
    assert.equal(webHref(m.all), m.all);
  }), 10_000);
});

test("stateModel: the same files give the same model, and the files are not changed", () => {
  check(fc.property(status, running, nowMs, (s, r, now) => {
    const m = stateModel(deepFreeze(s), deepFreeze(r), now);
    assert.deepEqual(stateModel(s, r, now), m);
  }), 10_000);
});
