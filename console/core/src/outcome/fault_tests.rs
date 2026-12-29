//! Whose fault an end was: each row of the table, the ends with no word, and
//! the caps.

use super::*;
use FaultClass::{Limit, Model, Platform, Provider, Unknown};

const FAILED: Line = Line {
    outcome: Some("aborted"),
    status: Some(20),
    change: false,
    parked: true,
    failure_kind: None,
};

fn kind(k: &'static str) -> Line<'static> {
    Line {
        failure_kind: Some(k),
        ..FAILED
    }
}

fn class(line: Line, cap: Option<&str>, provider: bool, by: Option<EndedBy>) -> Option<FaultClass> {
    fault(&line, cap, provider, by).map(|f| f.class)
}

#[test]
fn each_row_of_the_fault_table_decides_its_word() {
    use EndedBy::{Bound, Command};
    let platform = Some(EndedBy::Platform);
    let unsaid = Some(EndedBy::Unknown);
    let turns = Some("turns");
    let verify = kind("verify-failed");
    // Each case matches its row and no row above it.
    let cases = [
        (1, FAILED, None, true, None, Provider),
        (1, kind("provider"), None, false, None, Provider),
        (1, verify, turns, true, platform, Provider),
        (2, FAILED, None, false, platform, Platform),
        (2, verify, turns, false, platform, Platform),
        (3, FAILED, None, false, Some(Bound), Limit),
        (3, verify, None, false, Some(Bound), Limit),
        (3, FAILED, turns, false, None, Limit),
        (3, verify, turns, false, Some(Command), Limit),
        (3, kind("timeout"), None, false, None, Limit),
        (3, kind("timeout"), None, false, unsaid, Limit),
        (
            3,
            kind("timeout"),
            Some("step-failed:develop"),
            false,
            None,
            Limit,
        ),
        (4, verify, None, false, None, Model),
        (4, verify, None, false, Some(Command), Model),
        (4, verify, Some("step-failed:develop"), false, None, Model),
        (4, kind("tooling"), None, false, None, Model),
        (4, kind("setup"), None, false, None, Model),
        (5, FAILED, None, false, None, Unknown),
        (5, FAILED, None, false, Some(Command), Unknown),
        (5, verify, None, false, unsaid, Unknown),
        (5, kind("cap"), None, false, None, Unknown),
        (5, kind(""), None, false, None, Unknown),
        (5, FAILED, Some("step-failed:develop"), false, None, Unknown),
        (
            5,
            FAILED,
            Some("runner-never-started"),
            false,
            None,
            Unknown,
        ),
    ];
    for (n, line, cap, provider, by, want) in cases {
        assert_eq!(
            class(line, cap, provider, by),
            Some(want),
            "row {n}: {line:?} {cap:?} {by:?}"
        );
    }
}

#[test]
fn a_retry_may_help_after_a_provider_and_a_platform_fault_alone() {
    let seen = [
        fault(&FAILED, None, true, None),
        fault(&FAILED, None, false, Some(EndedBy::Platform)),
        fault(&kind("verify-failed"), None, false, None),
        fault(&FAILED, Some("turns"), false, None),
        fault(&FAILED, None, false, None),
    ];
    assert_eq!(
        seen.map(|f| f.map(|f| (f.class, f.retry))),
        [
            Some((Provider, true)),
            Some((Platform, true)),
            Some((Model, false)),
            Some((Limit, false)),
            Some((Unknown, false)),
        ]
    );
}

#[test]
fn only_a_failed_end_has_every_word_and_a_handoff_or_a_park_only_provider() {
    let end_as = |outcome, parked| Line {
        outcome: Some(outcome),
        status: Some(10),
        change: false,
        parked,
        failure_kind: None,
    };
    let offered = Line {
        change: true,
        ..end_as("handoff", false)
    };
    let cases = [
        ("offered", offered, None),
        ("merged", end_as("merged", false), None),
        ("stopped", end_as("stopped", false), None),
        ("refused", end_as("refused", false), None),
        ("handoff", end_as("handoff", true), Some(Provider)),
        ("parked", end_as("parked", true), Some(Provider)),
    ];
    for (word, line, out) in cases {
        assert_eq!(end(&line), word);
        assert_eq!(class(line, None, true, None), out, "{word}, an outage");
        for by in [None, Some(EndedBy::Platform), Some(EndedBy::Bound)] {
            assert_eq!(class(line, Some("turns"), false, by), None, "{word} {by:?}");
        }
    }
}

/// tehas parks a cycle it stopped for the disk, so its end has no word, and is
/// a limit only where the runner had named a failure before.
#[test]
fn a_disk_stop_is_a_limit_only_when_the_runner_had_failed() {
    let stop = |failure_kind| Line {
        outcome: Some("stopped"),
        status: Some(137),
        change: false,
        parked: true,
        failure_kind,
    };
    assert_eq!(end(&stop(None)), "parked");
    assert_eq!(class(stop(None), Some("disk"), false, None), None);
    let failed = stop(Some("process"));
    assert_eq!(class(failed, Some("disk"), false, None), Some(Limit));
}

#[test]
fn a_cap_is_a_limit_only_when_it_is_one_the_cycle_was_given() {
    for cap in LIMIT_CAPS {
        assert_eq!(class(FAILED, Some(cap), false, None), Some(Limit), "{cap}");
        let step = format!("{cap}:develop");
        let got = class(FAILED, Some(&step), false, None);
        assert_eq!(got, Some(Limit), "{step}");
    }
    let none = NO_LIMIT.iter().flat_map(|(_, caps)| caps.iter().copied());
    for cap in none.chain(["turnstile", "x:turns", ""]) {
        let got = class(FAILED, Some(cap), false, None);
        assert_eq!(got, Some(Unknown), "{cap}");
    }
}

/// The caps that are no limit the cycle was given, as the runner publishes
/// them, a template with `:` at its end, by the reason.
const NO_LIMIT: [(&str, &[&str]); 9] = [
    (
        "tehas did not cause the kill or the signal and cannot say who did",
        &["container-killed", "signal"],
    ),
    (
        "nothing ran, or the driver, a child or the setup under it broke",
        &[
            "runner-never-started",
            "adversarial-infra-failure",
            "claims-lock-unavailable",
            "develop-child-crash",
            "driver-crash:",
            "toolchain-unsound",
            "verify-env:",
            "workstream-results-unreadable",
            "worktree-listing-unreadable",
        ],
    ),
    (
        "the model's supplier was out, which row 1 reads from its own facts",
        &["provider-unavailable"],
    ),
    (
        "a step or the product's gate failed",
        &[
            "integration-verify-failed",
            "step-failed:",
            "verify-baseline-red:",
            "verify-failed:",
        ],
    ),
    (
        "the work kept having faults, or went round without getting on",
        &[
            "adversarial-loop",
            "ci-retry",
            "fix-pass-park",
            "loop-detected",
            "repeat-finding-seam",
            "repeat-park",
            "round-cap",
        ],
    ),
    (
        "the work or its review came out incomplete or outside its bounds",
        &[
            "adversarial-diff-unreadable",
            "commit-pr-incomplete-consolidation",
            "consolidated-verify-conflict",
            "consolidated-verify-consolidation-created",
            "consolidation-incomplete",
            "cross-group-conflict",
            "deferred-creation:develop",
            "develop-incomplete-deliverables",
            "fence-violation:develop",
            "integration-worktree-violation",
            "lens-diff-unreadable",
            "lens-fix-not-integrated",
            "lens-fix-reposition",
            "lens-fix-scope",
            "no-review-outcome",
            "repo-root-residue",
            "review-incomplete",
        ],
    ),
    (
        "the issue or its plan needs a person's word",
        &[
            "explore-already-complete",
            "explore-bodies-empty",
            "explore-needs-clarification",
            "intent-park",
            "issue-closed:",
            "plan-spec-mismatch",
            "step-back-revise-spec",
        ],
    ),
    (
        "the branch or the pull request is not as the cycle needs it",
        &[
            "awaiting-human-merge",
            "branch-ahead:",
            "continue-pr-ambiguous",
            "continue-pr-fork",
            "continue-pr-head-moved",
            "continue-pr-not-found",
            "continue-pr-unresolved",
            "continue-pr-unsafe-head",
            "draft-rearm-failed",
            "existing-pr-detected",
            "ops-merge-base-mismatch",
            "pr-not-open:",
            "push-refused:",
            "stale-remote-branch",
        ],
    ),
    (
        "another issue or group of the run holds it back, and no clock ran out",
        &["dependency-cycle", "dependency-parked", "queue-stranded"],
    ),
];

/// The caps tehas names itself, which no answer of the runner has: the words
/// `tehas-cycle` sets for an end of its own or the container's
/// (`console/cycle/src/report/stop.rs`). `turns` is the specification's word
/// for a runner's cap; the answer of 3.0.0 no longer has it.
const NAMED_HERE: [&str; 8] = [
    "wall-clock",
    "stall",
    "disk",
    "process-limit",
    "container-killed",
    "signal",
    "runner-never-started",
    "turns",
];

/// The runner's `--capabilities` answer at pi-rukas 3.0.0.
const ANSWER: &str = include_str!("../../../../test/fixtures/headless-3.0.0/capabilities.json");

/// The caps of an answer: the fixed ones as they are, a template as its name
/// with the `:` before its step or its count.
fn published(answer: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(answer).unwrap();
    let caps = &v["contracts"]["resultSchema"]["caps"];
    let words = |list: &str, key: Option<&str>| -> Vec<String> {
        let items = caps[list].as_array().unwrap();
        let word = |i: &serde_json::Value| key.map_or(i, |k| &i[k]).as_str().unwrap().to_string();
        items.iter().map(word).collect()
    };
    let mut all = words("fixed", None);
    all.extend(words("templates", Some("prefix")));
    all
}

/// The failure kinds of the runner that say no limit ended the cycle: of them
/// `provider` is row 1's, `cap` says that nothing failed, and any other is
/// row 4's.
const NO_LIMIT_KINDS: [&str; 16] = [
    "provider",
    "guard",
    "process",
    "crashed",
    "verify",
    "environment",
    "forge-refused",
    "driver",
    "setup",
    "no-spec",
    "needs-decision",
    "direct-empty",
    "no-open-pr-for-issue",
    "branch-gone",
    "base-conflict",
    "cap",
];

/// The failure kinds of an answer that nobody has judged, and the judged ones
/// it does not name.
fn wrong_kinds(answer: &str) -> Vec<String> {
    let v: serde_json::Value = serde_json::from_str(answer).unwrap();
    let kinds = &v["contracts"]["resultSchema"]["failureKinds"];
    let named: Vec<&str> = kinds
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k.as_str().unwrap())
        .collect();
    let judged = [&NO_LIMIT_KINDS[..], &[LIMIT_KIND]].concat();
    let new = named.iter().filter(|k| !judged.contains(k));
    let gone = judged.iter().filter(|k| !named.contains(k));
    new.map(|k| format!("{k}: nobody has judged it"))
        .chain(gone.map(|k| format!("{k}: nobody names it")))
        .collect()
}

/// A new failure kind of the runner is judged by a person, as a cap is.
#[test]
fn every_failure_kind_the_runner_names_is_judged() {
    assert_eq!(wrong_kinds(ANSWER), Vec::<String>::new());
    let new = ANSWER.replace(r#""guard""#, r#""made-up-kind""#);
    assert_eq!(
        wrong_kinds(&new),
        [
            "made-up-kind: nobody has judged it",
            "guard: nobody names it"
        ]
    );
    for k in NO_LIMIT_KINDS {
        let want = match k {
            "provider" => Provider,
            "cap" => Unknown,
            _ => Model,
        };
        assert_eq!(class(kind(k), None, false, None), Some(want), "{k}");
    }
}

/// What is wrong between the caps of an answer and the two lists: a cap
/// nobody has judged, one on both, and one on a list that neither the runner
/// nor tehas names any more.
fn wrong(answer: &str) -> Vec<String> {
    let mut named = published(answer);
    named.extend(NAMED_HERE.map(str::to_string));
    let none: Vec<&str> = NO_LIMIT
        .iter()
        .flat_map(|(_, caps)| *caps)
        .copied()
        .collect();
    let mut out = Vec::new();
    for cap in &named {
        match (limit_cap(cap), none.contains(&cap.as_str())) {
            (false, false) => out.push(format!("{cap}: nobody has judged it")),
            (true, true) => out.push(format!("{cap}: on both lists")),
            _ => {}
        }
    }
    let base = |cap: &str| cap.split(':').next().unwrap_or(cap).to_string();
    for cap in LIMIT_CAPS {
        if !named.iter().any(|n| base(n) == cap) {
            out.push(format!("{cap}: a limit nobody names"));
        }
    }
    for cap in none {
        if !named.iter().any(|n| n == cap) {
            out.push(format!("{cap}: no limit, and nobody names it"));
        }
    }
    out
}

/// A new cap of the runner is judged by a person: put it in `LIMIT_CAPS`
/// where a limit the cycle was given ended it, else in `NO_LIMIT` with the
/// reason, and say the same in docs/specs/2026-12-27-fault-class.md.
#[test]
fn every_cap_the_runner_or_tehas_names_is_judged() {
    assert!(published(ANSWER).len() > 60, "the answer holds the caps");
    assert_eq!(wrong(ANSWER), Vec::<String>::new());
}

#[test]
fn a_cap_nobody_judged_and_one_nobody_names_are_told() {
    let new = ANSWER.replace(r#""round-cap""#, r#""round-cap", "made-up-cap""#);
    assert_eq!(wrong(&new), ["made-up-cap: nobody has judged it"]);
    let new = ANSWER.replace(r#""step-failed:""#, r#""made-up:""#);
    assert_eq!(
        wrong(&new),
        [
            "made-up:: nobody has judged it",
            "step-failed:: no limit, and nobody names it"
        ]
    );
    let gone = ANSWER.replace(r#""token-budget""#, r#""round-cap""#);
    assert_eq!(wrong(&gone), ["token-budget: a limit nobody names"]);
}
