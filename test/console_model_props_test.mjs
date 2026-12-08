// Property tests of the console model (host/fun/factory/tehas-factory-console.model.js):
// duration() and consoleModel(), each property checked on generated files of
// live/running.json and live/status.json. Examples are in
// test/dashboard_host_test.mjs, and the tabs' own in test/console_tabs_test.mjs.
//
//   node --test test/console_model_props_test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import fc, { check } from "./fast_check.mjs";
import { consoleModel, duration } from "../host/fun/factory/tehas-factory-console.model.js";

const LISTS = ["running", "queued", "stopped", "awaiting", "completed"];
const SAFE_NAME = /^[\w-][\w.-]*$/;

const nowMs = fc.integer({ min: 0, max: 4102444800000 });
const secs = fc.integer({ min: 0, max: 4102444800 });
// Times within a few hours, and the edges of a minute and of the first two
// hours, which a draw up to the year 2100 almost never meets.
const short = fc.oneof(
  fc.integer({ min: 0, max: 3 * 3600 }),
  fc.constantFrom(59, 60, 3599, 3600, 3659, 7199, 7200),
  fc.double({ min: 3540, max: 7260, noNaN: true }),
);
// Few issue numbers, so tabs repeat, a selection meets a tab and a status
// issue meets a cycle.
const number = fc.integer({ min: 1, max: 12 });
const cycle = fc.record(
  {
    issue: number,
    running: fc.boolean(),
    status: fc.oneof(fc.constantFrom("running", "merged", "handoff", "failed", "stopped"), fc.string()),
    step: fc.oneof(fc.constantFrom("develop", "review"), fc.string(), fc.nat(9)),
    statusText: fc.oneof(fc.constant(""), fc.string()),
    startedAt: secs,
    updatedAt: secs,
    console: fc.oneof(number.map((n) => `console-${n}.txt`), fc.constantFrom("../etc/passwd", ".hidden", "a/b"), fc.string()),
  },
  { requiredKeys: ["issue", "startedAt", "updatedAt"] },
);
// What a list of cycles may hold that is not one.
const junk = fc.oneof(fc.constant(null), fc.integer(), fc.string(), fc.array(fc.integer(), { maxLength: 2 }), fc.record({ issue: fc.oneof(fc.constant(0), fc.constant(-1), fc.constant(1.5), fc.constant("3")) }));
const running = fc.oneof(
  { weight: 6, arbitrary: fc.record({
    cycles: fc.oneof({ weight: 4, arbitrary: fc.array(fc.oneof({ weight: 4, arbitrary: cycle }, junk), { maxLength: 6 }) }, fc.constant(null), fc.string()),
    last: fc.oneof({ weight: 3, arbitrary: cycle }, junk),
  }, { requiredKeys: [] }) },
  // The one object an earlier version wrote.
  { weight: 2, arbitrary: cycle },
  fc.constant(null),
  fc.constant(undefined),
  fc.string(),
  fc.array(fc.integer(), { maxLength: 2 }),
);
const issue = fc.record({ number, title: fc.string() });
const item = fc.oneof({ weight: 4, arbitrary: issue }, fc.constant(null), fc.integer(), fc.string());
// The lists from list k on hold every issue number, each with a title of
// its own, and those before it are empty, so the shown issue is in more than
// one list and the order the lists are read in decides its title.
const full = fc.tuple(
  fc.nat(LISTS.length - 1),
  fc.array(fc.array(fc.string(), { minLength: 12, maxLength: 12 }), { minLength: LISTS.length, maxLength: LISTS.length }),
).map(([k, ts]) => Object.fromEntries(LISTS.map((l, j) => [l, j < k ? [] : ts[j].map((title, i) => ({ number: i + 1, title }))])));
const status = fc.oneof(
  { weight: 6, arbitrary: fc.record(
    Object.fromEntries(LISTS.map((l) => [l, fc.oneof({ weight: 4, arbitrary: fc.array(item, { maxLength: 4 }) }, fc.constant(undefined), fc.string())])),
    { requiredKeys: [] },
  ) },
  { weight: 4, arbitrary: full },
  fc.constant(null),
  fc.constant(undefined),
  fc.string(),
);
const selected = fc.oneof(fc.constant(null), number, fc.string());
const deepFreeze = (v) => {
  if (v && typeof v === "object" && !Object.isFrozen(v)) {
    Object.freeze(v);
    for (const k of Object.keys(v)) deepFreeze(v[k]);
  }
  return v;
};

test("duration: whole minutes under an hour, else hours and the minutes past them, and reading it back gives the time to the minute below", () => {
  check(fc.property(fc.oneof(secs, fc.double({ min: 0, max: 4102444800, noNaN: true }), { weight: 2, arbitrary: short }), (t) => {
    const d = duration(t);
    const m = /^(?:(\d+) h )?(\d+) min$/.exec(d);
    assert.ok(m, d);
    const h = m[1] === undefined ? 0 : Number(m[1]);
    const min = Number(m[2]);
    if (m[1] !== undefined) assert.ok(h > 0);
    assert.ok(min < 60, d);
    const back = h * 3600 + min * 60;
    assert.ok(back <= t && t < back + 60, d + " for " + t);
  }), 10_000);
});

test("consoleModel: never throws, and shows nothing exactly when the file has no cycle to show", () => {
  check(fc.property(running, status, selected, nowMs, (r, s, sel, now) => {
    const m = consoleModel(r, s, sel, now);
    if (!m.shown) return assert.deepEqual(m, { shown: false, tabs: [], title: "", step: "", file: null, live: false });
    assert.ok(m.tabs.length > 0);
    for (const k of ["title", "step"]) assert.equal(typeof m[k], "string");
    assert.equal(typeof m.live, "boolean");
  }), 10_000);
});

test("consoleModel: one tab per cycle and issue, each labelled with its number, ended unless running, and exactly one on: the one chosen, or the first", () => {
  check(fc.property(running, status, selected, nowMs, (r, s, sel, now) => {
    const m = consoleModel(r, s, sel, now);
    if (!m.shown) return;
    const issues = m.tabs.map((t) => t.issue);
    assert.equal(new Set(issues).size, issues.length);
    m.tabs.forEach((t) => {
      assert.ok(Number.isSafeInteger(t.issue) && t.issue > 0);
      assert.match(t.label, new RegExp("^#" + t.issue + "( ended)?$"));
    });
    const on = m.tabs.filter((t) => t.on);
    assert.equal(on.length, 1);
    assert.equal(on[0].issue, issues.includes(sel) ? sel : issues[0]);
    // An ended tab comes only after the running ones, and there is at most one.
    const ended = m.tabs.filter((t) => t.label.endsWith(" ended"));
    assert.ok(ended.length <= 1);
    if (ended.length) assert.equal(m.tabs.at(-1), ended[0]);
    assert.equal(m.live, !on[0].label.endsWith(" ended"));
  }), 10_000);
});

test("consoleModel: the title names the shown cycle's issue and the title the status gives it, the step its state and time, the file only a safe name", () => {
  check(fc.property(running, status, selected, nowMs, (r, s, sel, now) => {
    const m = consoleModel(r, s, sel, now);
    if (!m.shown) return;
    const c = globalThis.TEHAS_CONSOLE_TABS.view(r, sel).shown.cycle;
    const n = m.tabs.find((t) => t.on).issue;
    assert.equal(c.issue, n);
    const found = s && typeof s === "object"
      ? LISTS.flatMap((l) => (Array.isArray(s[l]) ? s[l] : [])).find((i) => i && i.number === n) : undefined;
    assert.equal(m.title, (m.live ? "Working on #" : "Last cycle: #") + n + (found ? "  " + found.title : ""));
    // The time a step reads is the time since the start: until now while it
    // runs, until its last write once it ended. Read back to the minute.
    const elapsed = (m.live ? now / 1000 : c.updatedAt) - c.startedAt;
    const t = m.live
      ? new RegExp("^(.*)   \\((.+) so far\\)$", "s").exec(m.step)
      : new RegExp("^ended as (.*) at step (.*) after (.+)$", "s").exec(m.step);
    assert.ok(t, m.step);
    if (m.live) assert.equal(t[1], c.statusText || "step " + c.step);
    else assert.deepEqual([t[1], t[2]], [String(c.status), String(c.step)]);
    const d = /^(?:(\d+) h )?(-?\d+) min$/.exec(m.live ? t[2] : t[3]);
    assert.ok(d, m.step);
    const back = Number(d[1] ?? 0) * 3600 + Number(d[2]) * 60;
    assert.ok(back <= elapsed && elapsed < back + 60, m.step + " for " + elapsed);
    assert.ok(m.file === null || SAFE_NAME.test(m.file), String(m.file));
    assert.equal(m.file, typeof c.console === "string" && SAFE_NAME.test(c.console) ? c.console : null);
  }), 10_000);
});

test("consoleModel: choosing the tab that is on gives the same model, the same files give the same model, and the files are not changed", () => {
  check(fc.property(running, status, selected, nowMs, (r, s, sel, now) => {
    const m = consoleModel(deepFreeze(r), deepFreeze(s), sel, now);
    assert.deepEqual(consoleModel(r, s, sel, now), m);
    if (m.shown) assert.deepEqual(consoleModel(r, s, m.tabs.find((t) => t.on).issue, now), m);
  }), 10_000);
});
