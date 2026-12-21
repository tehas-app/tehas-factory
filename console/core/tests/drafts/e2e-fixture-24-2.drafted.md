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
- ### Answer 2 [context param]
- The operator reviewed the drafted plan "feat: A checked division (issue #24)" and replied: [context param]
- Write the plan anew, in your own words and for a reader who sees only the issue. Leave out the lines "Descriptor:" and "Type:", the whole section "Prior context inventory", and everything that repeats how a plan is made. Keep the four criteria as they are. End with the heading "## Later parts" and under it the one word None. [context param]
- A checked division [issue #24 (OPEN)]

## Technical context

- **test-surface**: 1 acceptance-criterion, 1 edge-case, 3 reference; The repo is tiny and not indexed in codebase-memory (0 projects), so I verified the full tracked tree via `git ls-files`/`ls -R` and read the known files directly. Findings: only test surface is the inline `#[cfg(test)] mod tests` in `src/lib.rs` (lines 6–14, single test `adds()` at line 11); `add` is at `src/lib.rs:2`; no `tes…

## Acceptance criteria

- `checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment
- `checked_div(7, 2)` is `Some(3)`
- `checked_div(1, 0)` is `None`
- `cargo test` passes with one test for each of the two cases

## Suggested additional criteria

- cargo test passes with exactly one #[test] per behaviour case (non-zero divisor and zero divisor) inside the existing #[cfg(test)] mod tests at src/lib.rs:6-14. Grounded in the operator's Done-when answer for issue #24 and AGENTS.md ("Run cargo test before any change is done").

## References

- src/lib.rs (confirmed by read): pub fn add(a: u32, b: u32) -> u32 at line 2 with /// doc comment at line 1; #[cfg(test)] mod tests spans lines 6-14 containing the single test adds() at lines 11-13 asserting add(2, 3) == 5. This is the pattern checked_div and its tests should follow.
- Cargo.toml (confirmed by read): package e2e_fixture, edition 2021, empty [dependencies] and no dev-dependencies — plain cargo test compiles the inline test module with no extra deps.
- Absence confirmed: git ls-files and a recursive ls returned the entire tracked tree (.gitignore, .pi/smoke-cmd, .pi/verify-cmd, .pi/verify-cmd-full, .pi/worktree-setup, AGENTS.md, Cargo.lock, Cargo.toml, README.md, src/lib.rs) — no tests/ directory, no golden-fixture or snapshot files, and no checked_div symbol exists anywhere in the crate.

## Test surface

- no test-surface items were produced

## Edge cases & pitfalls

- Rust u32 division truncates toward zero, so checked_div(7, 2) yields Some(3), not a rounded or fractional result; the test's expected value Some(3) matches plain / semantics and the implementer must not add rounding.

## Dropped investigation items

- dropped: operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" settles its clash with the investigation line "src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.…" — [test-surface / acceptance-criterion] A test in src/lib.rs asserts assert_eq!(checked_div(1, 0), None): the function returns None for a zero divisor instead of panicking. Grounded in the operator's Done-when answer for issue #24.
- dropped: operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" settles its clash with the investigation line "src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.…" — [test-surface / test-surface-item] Extend the inline #[cfg(test)] mod tests in src/lib.rs (currently one test, adds(), at src/lib.rs:11-13) with two new tests for checked_div: one asserting checked_div(7, 2) == Some(3), one asserting …
- dropped: operator decision "`checked_div(a: u32, b: u32) -> Option<u32>` stands in src/lib.rs with a doc comment" settles its clash with the investigation line "src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.…" — [test-surface / test-surface-item] Missing test file decision: do NOT create tests/*.rs integration tests; git ls-files shows no tests/ directory and the crate's only convention is the #[cfg(test)] mod in src/lib.rs, so new checked_di…
- dropped: conflicts with operator decision "`agents.json`, the project's verify command and gate scripts, and" — [test-surface / out-of-scope] The cycle must not modify .pi/verify-cmd, .pi/verify-cmd-full, .pi/smoke-cmd, .pi/worktree-setup or AGENTS.md (all confirmed present via git ls-files); these are the project's gate scripts and person…
- dropped: conflicts with another investigation line "Zero divisor must return None, not panic: implement via u32::checked_div or an explicit b == 0 guard; a naive a / b would panic in debug builds (the default fo…" that no operator decision settles — [test-surface / acceptance-criterion] src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.rs asserts assert_eq!(checked_div(7, 2),…
- dropped: conflicts with another investigation line "src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.…" that no operator decision settles — [test-surface / edge-case] Zero divisor must return None, not panic: implement via u32::checked_div or an explicit b == 0 guard; a naive a / b would panic in debug builds (the default for cargo test) and silently wrap in relea…

## Open Questions

- **Unresolved investigation conflict: "src/lib.rs defines pub fn checked_div(a: u32, b: u32) -> Option<u32> with a /// doc comment, mirroring the documented add at src/lib.rs:1-4; a test in src/lib.rs asserts assert_eq!(checked_div(7, 2), Some(3)). Grounded in the operator's Done-when answer for issue #24 and the code read at src/lib.rs." vs "Zero divisor must return None, not panic: implement via u32::checked_div or an explicit b == 0 guard; a naive a / b would panic in debug builds (the default for cargo test) and silently wrap in release, so the None case must be handled explicitly."** — decision owner: PM; status: pending

## Out of scope

- everything not named in the sections above


<\!-- pi-rukas:provenance v1 plan-session=8969fc72-b89e-47f0-b92e-5aaefefd80f6 -->
