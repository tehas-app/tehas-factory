// Drives lean endings through pi-rukas's own work-lean verb and prints the
// document each one writes: the fixtures beside this file, read by
// console/cycle/tests/lean.rs. Made at pi-rukas v1.0.0 (a4e3a72b): copy this
// file to its extension/smoke-tests/lib/, run `bun run smoke-tests/lib/ends.ts`
// there, and write `doc` of each ending to <name>.json. The verb's
// `resources` block is dropped below: tehas reads none of it, and it records
// the machine that built the fixtures, not the ending. landed, draft and
// nopr are still the v0.14.53 documents this file's earlier version wrote:
// 1.0 did not change what tehas reads from them. green is the document of a
// real run of v2.2.0 with PI_ENSEMBLE_LEAN_DIRECT_LAND=1, its address changed
// to the tests' own, and protected one of a run whose pull request GitHub
// called BLOCKED with its checks passed. continued is the
// answer of a refresh, `continuePrOutcome` of v2.0.5's
// src/headless/work-lean-continue-pr.ts, given a result that went well.
import { handbackBody, neededFromLog } from "../../src/lean/handback.ts";
import { NO_TEST_RUNNER_RULE } from "../../src/lean/ready-setup.ts";
import { NO_BLOCK_RULE } from "../../src/lean/spec.ts";
import { DIRECT_FELL_EMPTY } from "../../src/lean-direct-step.ts";
import type { Step } from "../../src/lean/state.ts";
import { fakeRun, verbRun } from "./work-lean-verb-fixture.ts";

let t = 1_793_525_000_000;
function s(state: Step["state"], outcome: Step["outcome"]): Step {
  t += 60_000;
  return { key: `7:${state}:0`, state, startedAt: t, endedAt: t + 30_000, outcome };
}
const dev = [{ role: "developer", ms: 10, ok: true, usage: { input: 1200, output: 300, cacheRead: 50, cacheWrite: 0, cost: 0, turns: 6 } }];
const handback = (report: string) => s("handback", { kind: "done", posted: false, channel: "host", report, reason: "handback comment not posted: the host delivers it" } as never);
// The handback a host-channel run writes, from pi-rukas's own renderer.
const handedBack = (steps: Step[]) => [...steps, handback(handbackBody(7, { needed: neededFromLog(steps), branch: "" }))];
// `direct` kept no change: the empty attempt ends the run, there is no other
// route to fall into (machine.ts at 1.0).
const fell = [s("ready", { kind: "ok" }), s("direct", { kind: "fell-through", reason: DIRECT_FELL_EMPTY, dispatches: dev } as never)];

const ends: Record<string, { code: number; state: "landed" | "handed-back" | "not-ready"; steps: Step[] }> = {
  // `ready` refused the spec on a rule: `decline` reports the rules (exit 11).
  declined: { code: 11, state: "not-ready", steps: [s("ready", { kind: "fail", failedRules: ["no acceptance criteria"] } as never), s("decline", { kind: "done", posted: false, channel: "host", reason: "no acceptance criteria" } as never)] },
  // `ready` found no block: at 1.0 `no-spec` goes to `decline` too, which
  // reports it on the issue (exit 11).
  nospec: { code: 11, state: "not-ready", steps: [s("ready", { kind: "no-spec", failedRules: [NO_BLOCK_RULE] } as never), s("decline", { kind: "done", posted: false, channel: "host", reason: NO_BLOCK_RULE } as never)] },
  // `ready` refused the repository: handed-back (exit 10), nothing reported.
  setup: { code: 10, state: "handed-back", steps: [s("ready", { kind: "setup", failedRules: [NO_TEST_RUNNER_RULE] } as never)] },
  // `direct` kept nothing: handed back (exit 10) as `failure.kind`
  // `direct-empty`; neededFromLog has no cause of its own to name here.
  directempty: { code: 10, state: "handed-back", steps: handedBack(fell) },
};
const out: Record<string, unknown> = {};
for (const [name, e] of Object.entries(ends)) {
  const base = fakeRun({ code: e.code, state: e.state, steps: e.steps });
  base.run.branch = "";
  const r = await verbRun(["7"], async () => ({ summary: `work-lean #7: ${e.state} (exit ${e.code})`, result: base }));
  const { resources: _resources, ...doc } = r.doc as Record<string, unknown> & { resources?: unknown };
  out[name] = { code: r.code, doc, violations: r.violations };
}
console.log(JSON.stringify(out, null, 1));
