feat: A checked division (issue #24)

_Planned in pi-rukas plan session 8969fc72-b89e-47f0-b92e-5aaefefd80f6_

## Spec (pi-spec v1)

```pi-spec v1
{
  "problem": "A checked division (issue #24)",
  "criteria": [
    {
      "id": "AC1",
      "text": "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment",
      "verify": "test"
    },
    {
      "id": "AC2",
      "text": "`checked_div(7, 2)` is `Some(3)`",
      "verify": "test"
    },
    {
      "id": "AC3",
      "text": "`checked_div(1, 0)` is `None`",
      "verify": "test"
    },
    {
      "id": "AC4",
      "text": "`cargo test` passes with one test for each of the two cases",
      "verify": "test"
    }
  ],
  "size": "M"
}
```

## Context & motivation

Descriptor: A checked division (issue #24)
Type: feature

## Prior context inventory

- A function that divides two `u32` and gives nothing where the divisor is 0. [context param]
- This is one part. End the plan with the heading "## Later parts" and under it the one word None. [context param]
- # A checked division [context param]
- --- [context param]
- ## How to plan this: tehas refine [context param]
- This request was labelled `tehas:refine`. Plan it into one issue that a single [context param]
- unattended `/work` cycle finishes. The cycle has these limits: explore 30 [context param]
- minutes, develop 90 minutes, and a review loop of at most a few hours (six [context param]
- review lenses, one fix round, an adversarial re-check). A cycle that cannot [context param]
- finish in that leaves a half-reviewed draft pull request. The request above may [context param]
- be high level; your job is to turn it into precise work grounded in the code. [context param]
- Cut it into parts of one behaviour change each: about one or two code files, [context param]
- one test file, at most one manual page. A type or format change and all its [context param]
- readers are one part. A session files one issue, so plan the first part only, [context param]
- the one the others build on, and list the remaining parts, in order, one line [context param]
- each, under "Later parts" after "Out of scope". Work a cycle may not do goes [context param]
- there too, as work for a person. If the request is one part already, plan it [context param]
- whole. [context param]
- This request is issue #24 itself. The issue you file replaces #24: #24 is not a duplicate of this plan. [context param]
- ## How to write the plan: tehas [context param]
- The plan you draft becomes an issue that an unattended `/work` cycle builds. [context param]
- The operator may make it the text of this very issue, in place of the request [context param]
- above, so it must stand on its own: keep everything the request says that [context param]
- still holds, and leave nothing out that the cycle needs. [context param]
- 1. Ground it in the code first. Use the code index and read the files. Find [context param]
- the functions, scripts, tests and manual pages the request touches. Every [context param]
- claim you write must be one the next agent can confirm at file:line on the [context param]
- default branch today. Never say a file or symbol does not exist, moved or [context param]
- lives elsewhere unless you checked. If the work is already on the default [context param]
- branch, say so with the commit, and plan nothing. [context param]
- 2. Leave out of the plan: anything under `.github/` or `.pi/`, `CODEOWNERS`, [context param]
- `agents.json`, the project's verify command and gate scripts, and [context param]
- `AGENTS.md`. A cycle may not change them. Name them as work for a person. [context param]
- 3. The spec, in this order, under 4000 characters: [context param]
- - One sentence: the outcome. [context param]
- - "Deliverables": a numbered list. Each item says what changes, then [context param]
- `[paths: `a`, `b`]` with exact repository paths in backticks. A new file [context param]
- whose name is decided: its path, then ` (new)`. Never a pattern, never [context param]
- `n/a`, never prose in the path list. [context param]
- - "Acceptance criteria": one testable bullet each, naming the test file and [context param]
- what the case checks. [context param]
- - "Out of scope": the nearby files the cycle must not touch, by path. [context param]
- - "Evidence": up to five lines of `claim - path:line`. [context param]
- Nothing else: no inventory of the request, no notes on how you searched. [context param]
- 4. Write decisions, not options: "Use X, not Y, because Z". The cycle cannot [context param]
- ask. When a decision is the operator's, ask it as a question in this session [context param]
- before you draft. [context param]
- 5. Classify the plan in its title, as a conventional-commit type and a short [context param]
- summary: `feat: ...` for new behaviour, `fix: ...` for a bug, `chore: ...` [context param]
- for housekeeping, or `docs:`, `test:`, `refactor:` when that is all it is. A [context param]
- scope may follow the type, as in `fix(dispatch): ...`. Keep a type the [context param]
- request's title already has. The pull request takes its title from this one. [context param]
- ## Operator answers in this planning session [context param]
- ### Answer 1 [context param]
- The operator answered: [context param]
- The operator replied on the issue: [context param]

## Technical context

- **test-surface**: 2 edge-case, 1 reference; Test-surface sweep complete for the checked-division feature (#24).; **existingTests[]**: `src/lib.rs` — `#[cfg(test)] mod tests` containing only `fn adds` (asserts `add(2, 3) == 5`); this inline module is the crate's entire test surface and the place to extend.; **goldenFixtureCandidates[]**: none — `git ls-files` shows no `tests/` directory, snapsho…

## Acceptance criteria

- `checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment
- `checked_div(7, 2)` is `Some(3)`
- `checked_div(1, 0)` is `None`
- `cargo test` passes with one test for each of the two cases

## References

- src/lib.rs (confirmed via read and git ls-files this run) holds both the sole public function add(a: u32, b: u32) -> u32 and the crate's only test module #[cfg(test)] mod tests with fn adds; no tests/ directory, golden fixtures, or other test files exist in the tracked tree.

## Test surface

- no test-surface items were produced

## Edge cases & pitfalls

- Zero divisor must return None, not panic: bare `a / b` on u32 panics on division by zero in debug builds, so checked_div must guard b == 0 (or delegate to the std u32::checked_div method) before dividing.
- The quotient must be truncated integer division: checked_div(7, 2) == Some(3), not a rounded or floating result; for u32 the only failure mode of division is a zero divisor (no MIN/-1 overflow case as with signed ints).

## Dropped investigation items

- dropped: conflicts with operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" — [test-surface / acceptance-criterion] cargo test (the gate named in .pi/verify-cmd, read this run) passes with two new #[test] functions in src/lib.rs's existing #[cfg(test)] mod tests: one asserting checked_div(7, 2) == Some(3), one ass…
- dropped: conflicts with operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" — [test-surface / acceptance-criterion] src/lib.rs exposes pub fn checked_div(a: u32, b: u32) -> Option<u32> with a doc comment, and a zero divisor yields None rather than a runtime panic. Grounded in the descriptor ("gives nothing where t…
- dropped: conflicts with operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" — [test-surface / test-surface-item] src/lib.rs's #[cfg(test)] mod tests (currently only fn adds, confirmed by read this run) is the crate's entire test surface; extend it in place with the checked_div tests rather than creating a new t…
- dropped: conflicts with operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" — [test-surface / test-surface-item] Missing tests to add in src/lib.rs mod tests: a checked_div quotient case asserting checked_div(7, 2) == Some(3) and a zero-divisor case asserting checked_div(1, 0) == None; no other test file exists…
- dropped: conflicts with operator decision "there too, as work for a person. If the request is one part already, plan it" — [test-surface / out-of-scope] The cycle must not modify .pi/verify-cmd, .pi/verify-cmd-full, .pi/smoke-cmd, .pi/worktree-setup or AGENTS.md; the verify gate already runs cargo test (read from .pi/verify-cmd this run) and any chan…

## Open Questions

- (none)

## Out of scope

- everything not named in the sections above

## Residual gap-gate findings

- [MEDIUM] — the spec has no "Deliverables" section at all (template mandates a numbered list with exact paths in backticks); the change target is only inferable from acceptance-criteria prose → add Deliverables item "Add `pub fn checked_div(a: u32, b: u32) -> Option<u32>` and its two tests to src/lib.rs `[paths: `src/lib.rs`]`"
- [MEDIUM] — the operator-directed closing section is missing: no "## Later parts" heading with the single word None, so the filed issue does not state that this is the whole plan → end the plan with "## Later parts" followed by "None"
- [MEDIUM] — "Out of scope" is the catch-all prose "everything not named in the sections above" instead of nearby files named by path, so the files the cycle must not touch (e.g. `Cargo.toml`, `Cargo.lock`, `README.md`, `.pi/verify-cmd`) are never explicitly bounded → replace the catch-all with an explicit path list of nearby files the cycle must not touch
- [MEDIUM] — the spec presents an implementation either/or ("must guard b == 0 (or delegate to the std u32::checked_div method)") where the plan-writing rule requires decisions, not options; both branches behave identically so nothing builds wrong, but the cycle is handed a choice → commit to one: "Delegate to `a.checked_div(b)`, not a manual `b == 0` guard, because it matches std semantics in one call"
- [MEDIUM] — no "Evidence" section of `claim - path:line` lines; the "References" section asserts `src/lib.rs` holds the sole public function and only test module but cites no line anchors the next agent can confirm → add up to five Evidence lines, e.g. "sole public fn add(a: u32, b: u32) -> u32 - src/lib.rs:2" and "only test module, contains only fn adds - src/lib.rs:6"
- [LOW] — acceptance-criteria bullets do not name the test file as the template requires ("naming the test file and what the case checks"); the location is recoverable from the technical-context text but not from the criteria themselves → name `src/lib.rs`'s `#[cfg(test)] mod tests` in each test-bearing acceptance bullet
- [LOW] — the plan title "A checked division" carries no conventional-commit type, but the template requires the issue title (which becomes the PR title) to be typed; the request title has no type to preserve → title the issue `feat: A checked division`
- [LOW] — internal metadata inconsistency: "## Test surface — no test-surface items were produced" contradicts the Technical context line "test-surface: 2 edge-case, 1 reference"; investigation noise only, acceptance criteria fully specify the two tests → drop the empty Test-surface section or reconcile it with the Phase 2 result


<\!-- pi-rukas:provenance v1 plan-session=8969fc72-b89e-47f0-b92e-5aaefefd80f6 -->
