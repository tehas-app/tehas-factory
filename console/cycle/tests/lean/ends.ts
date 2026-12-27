// Drives lean endings through pi-rukas's own work-lean verb and prints the
// document each one writes: the fixtures beside this file, read by
// console/cycle/tests/lean.rs. Made at pi-rukas v0.16.0 (ec611fa0): copy this
// file to its extension/smoke-tests/lib/, run `bun run smoke-tests/lib/ends.ts`
// there, and write `.<name>.doc` of each ending to <name>.json. landed, green,
// draft and nopr are still the v0.14.53 documents this file's earlier version
// wrote: at v0.16.0 its fake review step no longer counts as a complete review.
import { handbackBody, neededFromLog } from "../../src/lean/handback.ts";
import { NO_TEST_RUNNER_RULE } from "../../src/lean/ready-setup.ts";
import { NO_BLOCK_RULE } from "../../src/lean/spec.ts";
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
const handedBack = (steps: Step[]) => [...steps, handback(handbackBody(7, { needed: neededFromLog(steps), frozen: [], branch: "" }))];
const gapRules = ["criterion AC2 has no red test"];
const gap = [s("ready", { kind: "ok" }), s("specify", { kind: "red-test-gap", failedRules: gapRules, reason: `${gapRules.join("; ")}; tests/ac2.test.ts exited 1 on base for a reason that is not the criterion`, dispatches: dev } as never)];

const ends: Record<string, { code: number; state: "landed" | "handed-back" | "not-ready"; steps: Step[] }> = {
  // `ready` refused the spec on a rule: `decline` reports the rules (exit 11).
  declined: { code: 11, state: "not-ready", steps: [s("ready", { kind: "fail", failedRules: ["no acceptance criteria"] } as never), s("decline", { kind: "done", posted: false, channel: "host", reason: "no acceptance criteria" } as never)] },
  // `ready` found no block: not-ready (exit 11), nothing reported.
  nospec: { code: 11, state: "not-ready", steps: [s("ready", { kind: "no-spec", failedRules: [NO_BLOCK_RULE] } as never)] },
  // `ready` refused the repository: handed-back (exit 10), nothing reported.
  setup: { code: 10, state: "handed-back", steps: [s("ready", { kind: "setup", failedRules: [NO_TEST_RUNNER_RULE] } as never)] },
  // `specify`'s child proved no criterion red: handed back (exit 10).
  redgap: { code: 10, state: "handed-back", steps: handedBack(gap) },
};
const out: Record<string, unknown> = {};
for (const [name, e] of Object.entries(ends)) {
  const base = fakeRun({ code: e.code, state: e.state, steps: e.steps });
  base.run.branch = "";
  const r = await verbRun(["7"], async () => ({ summary: `work-lean #7: ${e.state} (exit ${e.code})`, result: base }));
  out[name] = { code: r.code, doc: r.doc, violations: r.violations };
}
console.log(JSON.stringify(out, null, 1));
