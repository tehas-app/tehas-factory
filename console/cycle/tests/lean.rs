//! How a cycle on the lean driver ends. Each result in tests/lean/ is the
//! document pi-rukas's `work-lean` verb wrote for one ending (tests/lean/ends.ts
//! says how they were made); the report reads it with the GitHub that ending
//! leaves and gives the issue its labels and exactly one comment.

use serde_json::{json, Value};
use std::fs;
use tehas_core::testdir::TestDir;
use tehas_cycle::report::{report, Action, Given};
use tehas_cycle::{progress, Facts, Report};
use tehas_ports::{Mark, State};

const READY: &str = tehas_core::label_pins::GRANTING[0];

fn retry_line() -> String {
    format!("To retry, apply `{READY}`")
}

mod templates;

const PR: &str = "https://fake.test/acme/widget/c/41";
/// GitHub's name for the answer that lean quotes when a merge is held.
const MERGE_STATE: &str = "mergeStateStatus";

/// The bot's pull request on lean's branch, as GitHub lists it. The cycle of
/// these cases starts at 1000, so `createdAt` is after it: the report takes
/// only what its own cycle opened (#1747).
fn pr(state: &str, draft: bool) -> Value {
    serde_json::from_str(&templates::render(
        include_str!("fixtures/templates/lean-pr.json"),
        &[
            ("@URL@", &format!("\"{PR}\"")),
            ("@NUMBER@", "41"),
            ("@STATE@", &format!("\"{state}\"")),
            ("@DRAFT@", &draft.to_string()),
        ],
    ))
    .unwrap()
}

/// The result of the ending `name`.
fn doc(name: &str) -> String {
    fs::read_to_string(format!(
        "{}/tests/lean/{name}.json",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

/// The report of the ending `name`, with `prs` on GitHub and the driver
/// `driver` on the approval this start used.
fn ended(name: &str, rc: i64, prs: Value, driver: &str) -> Report {
    read(name, &doc(name), rc, prs, driver)
}

/// The driver the approval this start used names, its `driver_by`, and the
/// how of the start.
struct Chose<'a> {
    driver: &'a str,
    by: Option<&'a str>,
    how: &'a str,
}

impl<'a> From<&'a str> for Chose<'a> {
    fn from(driver: &'a str) -> Self {
        Chose {
            driver,
            by: None,
            how: "approved",
        }
    }
}

/// The report of the result `result`, in a directory of its own named `case`.
fn read<'a>(case: &str, result: &str, rc: i64, prs: Value, driver: impl Into<Chose<'a>>) -> Report {
    let chose = driver.into();
    let mut input = json!({"links": [], "driver": chose.driver});
    if let Some(by) = chose.by {
        input["driver_by"] = json!(by);
    }
    if chose.how == "refresh" {
        input["refresh_of"] = json!({"pr": 41});
    }
    let dir = TestDir::new(&format!("lean-{case}"));
    fs::write(dir.join("result.json"), result).unwrap();
    fs::write(dir.join("stream.jsonl"), "").unwrap();
    let progress = progress::summary(
        &dir.join("stream.jsonl"),
        Some((&dir.join("result.json"), 7)),
    );
    let facts = json!({
        "issue": 7,
        "repo": "acme/widget",
        "home": "/home/tehas",
        "hostname": "tehas-test",
        "workdir": "/home/tehas/work/widget-7",
        "rc": rc,
        "signalled": false,
        "started": 1000,
        "now": 1600,
        "start": {"attempt": 2, "by": "alice", "how": chose.how},
        "files": {"result.json": result, "progress.json": progress, "runner_exit": format!("{rc}\n")},
        "record": {"cycle": {"attempt": 2}},
        "approval": {"current": {"used_by": 2, "how": chose.how, "input": input}},
        "github": {"prs": prs, "attention": false},
    });
    let mut f = Facts::from_json(&facts).expect("the facts read");
    // The report reads its addresses back on a site of the fixture's project.
    f.site = tehas_cycle::facts::ReportSite(Some(std::sync::Arc::new(
        tehas_ports::fake::FakeSite::new(&tehas_ports::fake::World::new().named("acme/widget")),
    )));
    report(&f, &mut Given(facts["github"].clone()))
}

/// The marks the report puts on, and the one thing it says on the issue: the
/// comment, or the text of its park.
fn said(r: &Report) -> (Vec<Mark>, String) {
    let mut added = vec![];
    let mut on_issue = vec![];
    for a in &r.actions {
        match a {
            Action::Relabel { add, .. } => added.extend(add.clone()),
            Action::Comment { ok, .. } => on_issue.push(ok.clone()),
            Action::Park(p) => {
                added.push(Mark::State(State::NeedsPerson));
                on_issue.push(p.comment(false, true));
            }
            _ => {}
        }
    }
    assert_eq!(on_issue.len(), 1, "one comment on the issue: {on_issue:?}");
    (added, on_issue.remove(0))
}

fn end_arg(r: &Report, flag: &str) -> Option<String> {
    let w = r.end.as_ref()?.args();
    let i = w.iter().position(|a| a == flag)?;
    w.get(i + 1).cloned()
}

#[test]
fn a_lean_run_that_landed_takes_the_cycle_labels_off() {
    let r = ended("landed", 0, pr("MERGED", false), "lean");
    assert_eq!(r.arm, "merged");
    let (added, comment) = said(&r);
    assert!(added.is_empty(), "{added:?}");
    assert!(
        comment.contains(&format!("The change was merged: {PR}")),
        "{comment}"
    );
    assert!(comment.contains("driver `lean`"), "{comment}");
    assert_eq!(end_arg(&r, "--branch").as_deref(), Some("lean/issue-7"));
}

#[test]
fn a_green_ready_lean_pull_request_waits_for_a_merge() {
    let r = ended("green", 10, pr("OPEN", false), "lean");
    assert_eq!(r.arm, "awaiting-merge");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::AwaitingMerge)]);
    assert!(
        comment.contains(&format!("Pull request waiting for a human: {PR}")),
        "{comment}"
    );
    assert!(comment.contains("driver `lean`"), "{comment}");
}

#[test]
fn a_lean_pull_request_github_shows_as_a_draft_never_waits_for_a_merge() {
    let r = ended("green", 10, pr("OPEN", true), "lean");
    assert_eq!(r.arm, "handoff-parked");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(
        comment.contains("Lean left its pull request a draft"),
        "{comment}"
    );
}

/// The report of a refresh that lean finished, its pull request open.
fn continued(case: &str, how: &str, draft: bool) -> Report {
    let chose = Chose {
        driver: "lean",
        by: None,
        how,
    };
    read(case, &doc("continued"), 0, pr("OPEN", draft), chose)
}

#[test]
fn a_refresh_lean_finished_waits_for_a_merge_and_says_it_was_not_reviewed_again() {
    let r = continued("continued", "refresh", false);
    assert_eq!(r.arm, "awaiting-merge");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::AwaitingMerge)]);
    assert!(comment.contains(PR), "{comment}");
    assert!(comment.contains("did not review it again"), "{comment}");
    assert!(
        r.actions
            .iter()
            .any(|a| matches!(a, Action::RefreshOff { pr } if pr == "41")),
        "{:?}",
        r.actions
    );
}

#[test]
fn a_refresh_lean_finished_on_a_draft_waits_for_a_person() {
    let r = continued("continued-draft", "refresh", true);
    assert_eq!(r.arm, "handoff-parked");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(comment.contains("a draft"), "{comment}");
    assert!(!comment.contains("names no cap"), "{comment}");
}

/// The answer of a refresh counts only where a refresh was approved.
#[test]
fn a_refresh_s_answer_to_a_start_that_is_none_waits_for_a_person() {
    let r = continued("continued-none", "approved", false);
    assert_ne!(r.arm, "awaiting-merge");
    assert_eq!(said(&r).0, [Mark::State(State::NeedsPerson)]);
}

#[test]
fn a_red_lean_draft_parks_and_says_why() {
    let r = ended("draft", 10, pr("OPEN", true), "lean");
    assert_eq!(r.arm, "handoff-parked");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(
        comment.contains("Lean left its pull request a draft"),
        "{comment}"
    );
    assert!(comment.contains("kind `verify`"), "{comment}");
    assert!(
        comment.contains("acceptance test test-ac2 is red"),
        "{comment}"
    );
    assert!(comment.contains("driver `lean`"), "{comment}");
    // Lean handed its report to the host, which posts it once.
    assert_eq!(
        comment.matches("The draft pull request").count(),
        1,
        "{comment}"
    );
}

/// A protected branch: GitHub answers BLOCKED until a person approves, and
/// lean 2.2 calls that a red check and the pull request a draft.
#[test]
fn a_lean_pull_request_that_lacks_only_an_approval_waits_for_a_merge() {
    let r = ended("protected", 10, pr("OPEN", false), "lean");
    assert_eq!(r.arm, "awaiting-merge");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::AwaitingMerge)]);
    assert!(
        comment.contains("a person's approval or a required check that has not reported"),
        "{comment}"
    );
    assert!(
        comment.contains("before its last run of the full gate"),
        "{comment}"
    );

    // GitHub's own word that it is a draft, and any other reason, still park.
    let r = ended("protected", 10, pr("OPEN", true), "lean");
    assert_eq!(r.arm, "handoff-parked");
    for reason in ["is DIRTY", "is unreadable", "a check is BLOCKED"] {
        let other = doc("protected").replace("is BLOCKED", reason);
        let r = read("other", &other, 10, pr("OPEN", false), "lean");
        assert_eq!(r.arm, "handoff-parked", "{reason}");
        let (_, comment) = said(&r);
        assert!(
            comment.contains("GitHub does not show its pull request as a draft"),
            "{comment}"
        );
    }
}

/// The report of a protected branch whose reason goes on with `more`.
fn blocked(more: &str) -> Report {
    let message = format!("{MERGE_STATE} is BLOCKED{more}");
    let result = with_message("protected", &message);
    read("blocked", &result, 10, pr("OPEN", false), "lean")
}

/// Without a bracket the comment is the one it was.
#[test]
fn a_protected_branch_with_no_more_said_keeps_its_comment() {
    let r = blocked("");
    let (_, comment) = said(&r);
    assert!(
        comment.ends_with(&format!(
            "Pull request waiting for a human: {PR} The checks that reported passed, and GitHub holds it until it has what the branch's protection asks for, such as a person's approval or a required check that has not reported. Lean stopped there, before its last run of the full gate."
        )),
        "{comment}"
    );
    assert!(r.log.is_empty(), "{:?}", r.log);
}

/// From 2.2.1 on pi-rukas looks for the checks the branch requires and says
/// in a bracket which never reported: the comment and the log name them.
#[test]
fn a_required_check_that_never_reported_is_named() {
    // A name shortened to 80 characters, its bracket lost with its end.
    let short = format!("a (b), y ({}…", "z ".repeat(38));
    // A message shortened to 500 characters, in the middle of a name.
    let cut = format!("{}build (ub", "build (ubuntu, 20), ".repeat(22));
    for (names, end, shown) in [
        ("lint", ")", "`lint`."),
        (
            "lint, build (ubuntu, 20)",
            ")",
            "`lint, build (ubuntu, 20)`.",
        ),
        (
            short.as_str(),
            ")",
            "y (z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z z`.",
        ),
        (
            cut.as_str(),
            "",
            "build (ubuntu, 20), build (ub`, where the list was cut.",
        ),
        // The reason keeps plain characters only: nobody is called, and no
        // name ends the quotation.
        ("a \\| b, @alice `x`", ")", "`a  b, alice x`."),
    ] {
        let r = blocked(&format!(" (required checks not reported: {names}{end}"));
        assert_eq!(r.arm, "awaiting-merge", "{names}");
        let (added, comment) = said(&r);
        assert_eq!(added, [Mark::State(State::AwaitingMerge)], "{names}");
        for text in [&comment, &r.log.join("\n")] {
            assert!(
                text.contains("the branch requires checks that have not reported"),
                "{text}"
            );
            assert!(text.contains(shown), "{shown}: {text}");
        }
        assert!(
            comment.contains("a person's approval alone does not release it"),
            "{comment}"
        );
    }

    // Nothing is left of the name: no empty quotation.
    let (_, comment) = said(&blocked(" (required checks not reported: \u{2713})"));
    assert!(
        comment.contains("alone does not release it. Lean stopped there"),
        "{comment}"
    );

    // A name is masked as any other word of pi-rukas's.
    let secret = format!("ghp_{}", "a1B2".repeat(9));
    let r = blocked(&format!(" (required checks not reported: {secret})"));
    assert_eq!(r.arm, "awaiting-merge");
    let (_, comment) = said(&r);
    assert!(!comment.contains(&secret), "{comment}");
    assert!(!r.log.join("\n").contains(&secret), "{:?}", r.log);
}

#[test]
fn required_checks_that_could_not_be_read_are_said() {
    for (inside, words) in [
        (
            "the checks main requires could not be read",
            "could not read which checks",
        ),
        (
            "the checks main requires could not be read: the command did not run",
            "could not read which checks",
        ),
        (
            "the checks rel(1 requires could not be read: the reply was not JSON",
            "could not read which checks",
        ),
        (
            "the forge named no target branch, so its required checks are not known",
            "could not read which checks",
        ),
        (
            "the rule code_scanning may want a verdict no row shows",
            "has the rule `code_scanning`",
        ),
        // Words a later pi-rukas may write are not guessed at.
        ("something new", "such as a person's approval"),
    ] {
        let r = blocked(&format!(" ({inside})"));
        assert_eq!(r.arm, "awaiting-merge", "{inside}");
        let (added, comment) = said(&r);
        assert_eq!(added, [Mark::State(State::AwaitingMerge)], "{inside}");
        assert!(comment.contains(words), "{comment}");
        assert!(
            comment.contains("before its last run of the full gate"),
            "{comment}"
        );
        assert_eq!(
            r.log.join("\n").contains(words),
            inside != "something new",
            "{:?}",
            r.log
        );
    }
    // The run whose reads the container's own `gh` refused ends as the one
    // of a pi-rukas that does not ask for them.
    let asked = blocked(" (the checks main requires could not be read: the command did not run)");
    let before = blocked("");
    let end = |r: &Report| {
        (
            r.arm,
            said(r).0,
            r.after.parked,
            r.end.as_ref().map(|e| e.args()),
        )
    };
    assert_eq!(end(&asked), end(&before));
    // GitHub's own word that it is a draft still wins.
    let result = with_message(
        "protected",
        &format!("{MERGE_STATE} is BLOCKED (required checks not reported: lint)"),
    );
    let r = read("blocked-draft", &result, 10, pr("OPEN", true), "lean");
    assert_eq!(r.arm, "handoff-parked");
}

#[test]
fn a_reason_that_only_looks_like_a_protected_branch_parks() {
    for more in [
        " by a rule",
        "(required checks not reported: lint)",
        " (something new",
        " (the checks main requires could not be read",
        " (the checks main requires could not be read) and more",
        " (required checks not reported: lint) and more",
        " (required checks not reported: lint) (and more)",
        " because (required checks not reported: lint)",
    ] {
        assert_eq!(blocked(more).arm, "handoff-parked", "{more}");
    }
    for reason in [
        "a check is BLOCKED (required checks not reported: lint)".to_string(),
        format!("{MERGE_STATE} is DIRTY (required checks not reported: lint)"),
    ] {
        let result = with_message("protected", &reason);
        let r = read("other-bracket", &result, 10, pr("OPEN", false), "lean");
        assert_eq!(r.arm, "handoff-parked", "{reason}");
    }
}

/// From 2.2.1 on pi-rukas finds every required check among those that passed,
/// so only something like an approval is missing: it runs its last gate, leaves the
/// merge to a person and calls the pull request ready.
#[test]
fn a_ready_pull_request_that_lacks_an_approval_waits_for_a_merge() {
    let result = with_message(
        "green",
        &format!("land refused: every check of PR #41 passed, and the forge still asks for something before a merge, such as an approval ({MERGE_STATE} is BLOCKED); merge permission: nothing states that this run may merge"),
    );
    let r = read("approval", &result, 10, pr("OPEN", false), "lean");
    assert_eq!(r.arm, "awaiting-merge");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::AwaitingMerge)]);
    for other in ["Lean stopped there", "not reported", "could not read"] {
        assert!(!comment.contains(other), "{comment}");
    }
}

#[test]
fn a_ready_claim_over_a_draft_state_is_not_taken() {
    let claim = doc("green").replace("\"prState\": \"ready\"", "\"prState\": \"draft\"");
    assert!(claim.contains("\"prState\": \"draft\""));
    let r = read("claim", &claim, 10, pr("OPEN", false), "lean");
    assert_eq!(r.arm, "handoff-parked");
    let (_, comment) = said(&r);
    assert!(comment.contains("is `draft`, not `ready`"), "{comment}");
}

#[test]
fn a_lean_run_with_no_pull_request_parks_with_its_reason() {
    let r = ended("nopr", 10, json!([]), "lean");
    assert_eq!(r.arm, "parked");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(
        comment.contains("stopped without a pull request"),
        "{comment}"
    );
    assert!(
        comment.contains("the developer produced no change"),
        "{comment}"
    );
    assert!(
        comment.contains("The build produced no change"),
        "{comment}"
    );
}

/// The `step` and the `sig` of the park marker of a stop without a pull
/// request, its steps and its checks as given.
fn park_of(steps: &[&str], kind: &str, checks: &str) -> (String, String) {
    let checks: Value = serde_json::from_str(checks).unwrap();
    let mut d: Value = serde_json::from_str(&doc("nopr")).unwrap();
    let entry = &mut d["issues"][0];
    entry["steps"] = steps.iter().map(|s| json!({"step": s})).collect();
    entry["failure"]["kind"] = json!(kind);
    entry["gates"] = json!({"verify": checks});
    let r = read("park-of", &d.to_string(), 10, json!([]), "lean");
    let (_, comment) = said(&r);
    let field = |name: &str| {
        let word = comment.split(' ').find_map(|w| w.strip_prefix(name));
        word.unwrap_or_else(|| panic!("no {name}: {comment}"))
            .to_owned()
    };
    (field("step="), field("sig="))
}

/// Stops of different steps, or on different checks, are different parks; the
/// same stop is the same one.
#[test]
fn lean_stops_that_differ_have_different_signatures() {
    let red = |tier: &str, criteria: &str| {
        format!(r#"[{{"state":"ci","kind":"red","tiers":["{tier}"],"criteria":{criteria}}}]"#)
    };
    let full = red("full", "null");
    let ci = ["ready", "direct", "publish", "review", "ci", "handback"];
    let seen = [
        park_of(&ci, "verify", &full),
        park_of(&ci, "verify", &red("fast", "null")),
        park_of(&ci, "verify", &red("full", r#"["AC2"]"#)),
        park_of(&["ready", "direct", "handback"], "process", "[]"),
        park_of(&["ready", "direct", "publish", "handback"], "process", "[]"),
    ];
    assert_eq!(
        seen.iter().map(|(step, _)| &**step).collect::<Vec<_>>(),
        ["ci", "ci", "ci", "direct", "publish"]
    );
    for (i, (_, sig)) in seen.iter().enumerate() {
        assert!(seen[..i].iter().all(|(_, s)| s != sig), "{i}: {seen:?}");
    }
    assert_eq!(park_of(&ci, "verify", &full), seen[0]);
}

/// The park record's reason.
fn park_reason(r: &Report) -> Option<String> {
    let words = r.actions.iter().find_map(|a| match a {
        Action::Park(p) => Some(p.record_words()),
        _ => None,
    })?;
    let i = words.iter().position(|w| w == "--reason")?;
    words.get(i + 1).cloned()
}

/// The result `name` with its failure's message replaced by `message`.
fn with_message(name: &str, message: &str) -> String {
    let mut d: Value = serde_json::from_str(&doc(name)).unwrap();
    d["issues"][0]["failure"]["message"] = json!(message);
    d.to_string()
}

#[test]
fn a_lean_run_that_declined_the_spec_lists_the_rules_it_failed() {
    let r = ended("declined", 11, json!([]), "lean");
    assert_eq!(r.arm, "not-ready");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(comment.contains("not ready to build from"), "{comment}");
    assert!(comment.contains("The rules it failed follow"), "{comment}");
    assert!(!comment.contains("The issue's text is fine"), "{comment}");
    assert_eq!(
        comment.matches("no acceptance criteria").count(),
        1,
        "{comment}"
    );
    assert_eq!(park_reason(&r).as_deref(), Some("not-ready"));
}

#[test]
fn lean_s_own_comment_on_the_issue_is_not_repeated() {
    let forge = doc("draft").replace("\"channel\": \"host\"", "\"channel\": \"forge\"");
    assert!(forge.contains("\"channel\": \"forge\""));
    let r = read("forge", &forge, 10, pr("OPEN", true), "lean");
    let (_, comment) = said(&r);
    assert!(!comment.contains("The draft pull request"), "{comment}");
    assert!(
        comment.contains("Lean posted its report on this issue itself"),
        "{comment}"
    );
}

#[test]
fn a_not_ready_report_lean_posted_itself_still_asks_for_a_pi_spec_block() {
    let forge = doc("declined").replace("\"channel\": \"host\"", "\"channel\": \"forge\"");
    assert!(forge.contains("\"channel\": \"forge\""));
    let r = read("declined-forge", &forge, 11, json!([]), "lean");
    assert_eq!(r.arm, "not-ready");
    let (_, comment) = said(&r);
    assert!(comment.contains("needs a `pi-spec v1` block"), "{comment}");
    assert!(
        comment.contains("Lean's own comment on this issue lists the rules it failed"),
        "{comment}"
    );
    assert!(!comment.contains("The rules it failed follow"), "{comment}");
    assert!(!comment.contains("no acceptance criteria"), "{comment}");
}

#[test]
fn a_lean_run_that_read_no_spec_block_says_so_in_tehas_s_words() {
    let r = read(
        "nospec",
        &with_message("nospec", "no pi-spec v1 block HIDDEN-WORDS"),
        11,
        json!([]),
        "lean",
    );
    assert_eq!(r.arm, "not-ready");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    // Its own opening words, the key of its row in the troubleshooting table.
    assert!(
        comment.contains(
            "Tehas cycle stopped: lean read no `pi-spec v1` block in this issue's text ("
        ),
        "{comment}"
    );
    assert!(!comment.contains("not ready to build from"), "{comment}");
    assert_eq!(
        comment.matches("pi-spec v1` block in this").count(),
        1,
        "{comment}"
    );
    assert!(comment.contains("lean did not read"), "{comment}");
    assert!(!comment.contains("Lean's own comment"), "{comment}");
    assert!(!comment.contains("fix the block"), "{comment}");
    assert!(!comment.contains("rules it failed"), "{comment}");
    assert!(!comment.contains("It failed"), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    assert!(comment.contains(&retry_line()), "{comment}");
    assert_eq!(park_reason(&r).as_deref(), Some("not-ready"));
}

#[test]
fn a_lean_run_stopped_on_the_repository_s_setup_says_the_issue_is_fine() {
    let r = read(
        "setup",
        &with_message("setup", "verify.test is unset HIDDEN-WORDS"),
        10,
        json!([]),
        "lean",
    );
    assert_eq!(r.arm, "not-ready");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(comment.contains("The issue's text is fine"), "{comment}");
    assert!(comment.contains("`.pi/work.json`"), "{comment}");
    assert!(comment.contains(&retry_line()), "{comment}");
    assert!(comment.contains("`verify.test`"), "{comment}");
    assert!(
        comment.contains("host/docs/new-project.md#the-lean-drivers-settings"),
        "{comment}"
    );
    assert!(!comment.contains("without a pull request"), "{comment}");
    assert!(!comment.contains("pi-spec"), "{comment}");
    assert!(!comment.contains("It failed"), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    assert_eq!(park_reason(&r).as_deref(), Some("not-ready"));
}

#[test]
fn the_setup_park_is_keyed_on_the_failure_kind() {
    // The rule text of the setup refusal, on a run of another kind: neither
    // the body nor the exit status makes it a setup park.
    let old_rule = "no test runner configured (.pi/work.json verify.test)";
    let process =
        with_message("setup", old_rule).replace("\"kind\":\"setup\"", "\"kind\":\"process\"");
    assert!(process.contains("\"kind\":\"process\""), "{process}");
    let declined = with_message("declined", old_rule);
    for (case, result, rc) in [
        ("setup-process", process, 10),
        ("setup-declined", declined, 11),
    ] {
        let r = read(case, &result, rc, json!([]), "lean");
        let (_, comment) = said(&r);
        assert!(
            !comment.contains("The issue's text is fine"),
            "{case}: {comment}"
        );
        assert!(!comment.contains("repository's setup"), "{case}: {comment}");
    }
}

#[test]
fn a_lean_run_whose_direct_attempt_kept_nothing_says_it_built_nothing() {
    let r = read(
        "directempty",
        &with_message(
            "directempty",
            "the direct attempt kept no source change HIDDEN-WORDS",
        ),
        10,
        json!([]),
        "lean",
    );
    assert_eq!(r.arm, "parked");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(
        comment.contains("Lean's direct attempt kept no change, so it built nothing"),
        "{comment}"
    );
    assert!(comment.contains("restate the issue"), "{comment}");
    assert!(comment.contains("close it"), "{comment}");
    assert!(!comment.contains("It failed"), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    // The words of the empty attempt come once, in lean's handback.
    assert_eq!(
        comment.matches("this is still needed").count(),
        1,
        "{comment}"
    );
}

#[test]
fn a_classic_cycle_names_no_driver() {
    let r = ended("green", 10, pr("OPEN", false), "classic");
    let (_, comment) = said(&r);
    assert!(!comment.contains("driver"), "{comment}");
}

#[test]
fn a_lean_runner_that_died_is_looked_up_on_lean_s_branch() {
    let r = read("died", "", 137, pr("OPEN", false), "lean");
    assert!(
        r.asked.contains(&"prs lean/issue-7".to_string()),
        "{:?}",
        r.asked
    );
    let (_, comment) = said(&r);
    assert!(comment.contains("with pull request #41 open"), "{comment}");
}

// --- A lean run the default chose that stopped before any model call -------

/// The report of the result `result` of a lean start the host's default
/// chose.
fn by_default(case: &str, result: &str, rc: i64) -> Report {
    read(
        case,
        result,
        rc,
        json!([]),
        Chose {
            driver: "lean",
            by: Some("default"),
            how: "approved",
        },
    )
}

/// The park of a report.
fn the_park(r: &Report) -> &tehas_cycle::report::Park {
    r.actions
        .iter()
        .find_map(|a| match a {
            Action::Park(p) => Some(p.as_ref()),
            _ => None,
        })
        .expect("a park")
}

/// The park of a report, None when it holds none.
fn maybe_park(r: &Report) -> Option<&tehas_cycle::report::Park> {
    r.actions.iter().find_map(|a| match a {
        Action::Park(p) => Some(p.as_ref()),
        _ => None,
    })
}

/// A setup or no-spec end of a lean start the host's default chose parks
/// with its own typed reason, in the fixed words tehas holds for the kind,
/// and waits for a person. Nothing runs in lean's place, so the park reads
/// as a label's does: a Retry line, no promise of another driver.
#[test]
fn a_refusal_of_the_default_s_lean_start_parks_with_its_own_reason() {
    let setup = with_message("setup", "verify.test is unset HIDDEN-WORDS");
    let r = by_default("default-setup", &setup, 10);
    assert_eq!(r.arm, "not-ready");
    assert_eq!(park_reason(&r).as_deref(), Some("not-ready"));
    assert!(the_park(&r).asks(), "a question of its own");
    assert_eq!(the_park(&r).auto, "");
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(
        comment.contains(
            "Tehas cycle stopped: lean stopped on the repository's setup, not on this issue"
        ),
        "{comment}"
    );
    assert!(
        comment.contains("The repository's `.pi/work.json` cannot run lean"),
        "{comment}"
    );
    assert!(comment.contains(&retry_line()), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    assert!(!comment.contains("classic"), "{comment}");

    let nospec = with_message("nospec", "no pi-spec v1 block HIDDEN-WORDS");
    let r = by_default("default-nospec", &nospec, 11);
    assert_eq!(r.arm, "not-ready");
    assert_eq!(park_reason(&r).as_deref(), Some("not-ready"));
    assert!(the_park(&r).asks());
    assert_eq!(the_park(&r).auto, "");
    let (_, comment) = said(&r);
    assert!(
        comment
            .contains("Tehas cycle stopped: lean read no `pi-spec v1` block in this issue's text"),
        "{comment}"
    );
    assert!(comment.contains(&retry_line()), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    assert!(!comment.contains("classic"), "{comment}");
}

#[test]
fn a_setup_or_no_spec_end_a_label_chose_parks_as_before() {
    for (name, rc) in [("setup", 10), ("nospec", 11)] {
        let r = read(name, &doc(name), rc, json!([]), "lean");
        assert_eq!(r.arm, "not-ready", "{name}");
        assert_eq!(park_reason(&r).as_deref(), Some("not-ready"), "{name}");
        assert!(the_park(&r).asks(), "{name}");
        assert_eq!(the_park(&r).auto, "", "{name}");
        let (_, comment) = said(&r);
        assert!(comment.contains(&retry_line()), "{name}: {comment}");
        assert!(!comment.contains("classic"), "{name}: {comment}");
    }
}

/// The host's default chose no exception: every end of a lean start it
/// chose parks as the same end of a start a label chose does.
#[test]
fn every_other_end_of_the_default_s_lean_start_parks_as_a_label_s() {
    let provider = with_message("setup", "the endpoint went away")
        .replace("\"kind\":\"setup\"", "\"kind\":\"provider\"");
    assert!(provider.contains("\"kind\":\"provider\""), "{provider}");
    for (case, result, rc) in [
        ("directempty", doc("directempty"), 10),
        ("draft", doc("draft"), 10),
        ("provider", provider.clone(), 10),
    ] {
        let d = by_default(&format!("default-{case}"), &result, rc);
        let l = read(case, &result, rc, json!([]), "lean");
        assert_eq!(d.arm, l.arm, "{case}");
        assert_eq!(
            park_reason(&d).as_deref(),
            park_reason(&l).as_deref(),
            "{case}"
        );
        assert_eq!(
            maybe_park(&d).map(|p| p.auto.clone()),
            maybe_park(&l).map(|p| p.auto.clone()),
            "{case}"
        );
        assert!(
            maybe_park(&d).is_none_or(|p| !p.auto.contains("classic")),
            "{case}"
        );
    }
}

/// No end of a start the default chose promises another driver, whatever it
/// was authorised as: a retry, a refresh or a host start keeps what it
/// carried, and the first start is no exception.
#[test]
fn no_refusal_of_the_default_s_lean_promises_another_driver() {
    for how in [
        "approved",
        "host",
        "reply",
        "answer",
        "refresh",
        "outage-retry",
    ] {
        for (name, rc) in [("setup", 10), ("nospec", 11)] {
            let r = read(
                &format!("first-{how}-{name}"),
                &doc(name),
                rc,
                json!([]),
                Chose {
                    driver: "lean",
                    by: Some("default"),
                    how,
                },
            );
            assert_eq!(r.arm, "not-ready", "{how} {name}");
            assert_eq!(
                park_reason(&r).as_deref(),
                Some("not-ready"),
                "{how} {name}"
            );
            assert!(the_park(&r).asks(), "{how} {name}");
            assert_eq!(the_park(&r).auto, "", "{how} {name}");
            let (_, comment) = said(&r);
            assert!(!comment.contains("classic"), "{how} {name}: {comment}");
        }
    }
}
