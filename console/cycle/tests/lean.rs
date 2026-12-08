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

const PR: &str = "https://github.com/acme/widget/pull/41";

/// The bot's pull request on lean's branch, as GitHub lists it. The cycle of
/// these cases starts at 1000, so `createdAt` is after it: the report takes
/// only what its own cycle opened (#1747).
fn pr(state: &str, draft: bool) -> Value {
    serde_json::from_str(&templates::render(
        include_str!("fixtures/templates/lean-pr.json"),
        &[
            ("@URL@", &format!("\"{PR}\"")),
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
    let f = Facts::from_json(&facts).expect("the facts read");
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

// --- A lean run the default chose, declined before any model call (#3551) ---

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

const CLASSIC_NEXT: &str = " Tehas runs this issue on classic next: a classic cycle starts on the next poll, once for this approval.";

#[test]
fn a_setup_end_of_the_default_s_lean_start_parks_for_classic_in_fixed_words() {
    let result = with_message("setup", "verify.test is unset HIDDEN-WORDS");
    let r = by_default("default-setup", &result, 10);
    assert_eq!(r.arm, "lean-fallback");
    assert_eq!(park_reason(&r).as_deref(), Some("lean-declined"));
    let p = the_park(&r);
    assert!(!p.asks(), "no question");
    assert_eq!(p.auto, CLASSIC_NEXT);
    let (added, comment) = said(&r);
    assert_eq!(added, [Mark::State(State::NeedsPerson)]);
    assert!(comment.starts_with("Tehas cycle stopped: lean, this host's default driver, stopped before any model call ("), "{comment}");
    assert!(comment.contains("): this repository's `.pi/work.json` cannot run lean (it does not load, sets no `verify.test`, or that command writes no test report lean can read). The issue's text is fine. For lean to take this repository's issues, a person fixes `.pi/work.json`: see [the lean driver's settings](https://github.com/tehas-app/tehas-factory/blob/main/host/docs/new-project.md#the-lean-drivers-settings)."), "{comment}");
    assert!(comment.contains(CLASSIC_NEXT), "{comment}");
    assert!(!comment.contains(&retry_line()), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
    assert_eq!(comment.matches("Tehas ").count(), 2, "{comment}");
    // Not on record, it says it waits for a person instead.
    let off = p.comment(false, false);
    assert!(!off.contains(CLASSIC_NEXT), "{off}");
    assert!(off.contains("waits for a person"), "{off}");
}

#[test]
fn a_no_spec_end_of_the_default_s_lean_start_parks_for_classic_in_fixed_words() {
    let result = with_message("nospec", "no pi-spec v1 block HIDDEN-WORDS");
    let r = by_default("default-nospec", &result, 11);
    assert_eq!(r.arm, "lean-fallback");
    assert_eq!(park_reason(&r).as_deref(), Some("lean-declined"));
    let p = the_park(&r);
    assert!(!p.asks(), "no question");
    assert_eq!(p.auto, CLASSIC_NEXT);
    let (_, comment) = said(&r);
    // At 1.0 a `no-spec` end is reported on the issue, so its handback body
    // comes along under pi-rukas's marker.
    assert!(comment.contains("Tehas cycle stopped: lean, this host's default driver, stopped before any model call ("), "{comment}");
    assert!(comment.contains("): it read no `pi-spec v1` block in this issue's text, though tehas's poll saw one. Either the text changed since, or the block has a shape lean does not read (a fence that does not close, or words after `pi-spec v1`). Classic does not need the block."), "{comment}");
    assert!(comment.contains(CLASSIC_NEXT), "{comment}");
    assert!(!comment.contains(&retry_line()), "{comment}");
    assert!(!comment.contains("HIDDEN-WORDS"), "{comment}");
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

#[test]
fn no_other_end_of_the_default_s_lean_start_parks_for_classic() {
    let provider = with_message("setup", "the endpoint went away")
        .replace("\"kind\":\"setup\"", "\"kind\":\"provider\"");
    assert!(provider.contains("\"kind\":\"provider\""), "{provider}");
    for (case, result, rc) in [
        ("default-directempty", doc("directempty"), 10),
        ("default-draft", doc("draft"), 10),
        ("default-provider", provider, 10),
    ] {
        let r = by_default(case, &result, rc);
        assert_ne!(r.arm, "lean-fallback", "{case}");
        assert_ne!(park_reason(&r).as_deref(), Some("lean-declined"), "{case}");
        if let Some(Action::Park(p)) = r.actions.iter().find(|a| matches!(a, Action::Park(_))) {
            assert!(!p.auto.contains("classic"), "{case}");
        }
    }
}

/// Classic takes a declined run's place only for a first start a label
/// approved. A host start parks for a person, and so does a reply, an answer,
/// a refresh or a retry, which would lose what it carried: a setup or no-spec
/// end of one parks as a label's does, promising no classic run.
#[test]
fn only_a_first_start_of_the_default_s_lean_parks_for_classic() {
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
            let first = how == "approved";
            let (_, comment) = said(&r);
            if first {
                assert_eq!(r.arm, "lean-fallback", "{how} {name}");
                assert_eq!(the_park(&r).auto, CLASSIC_NEXT, "{how} {name}");
            } else {
                assert_eq!(r.arm, "not-ready", "{how} {name}");
                assert_eq!(
                    park_reason(&r).as_deref(),
                    Some("not-ready"),
                    "{how} {name}"
                );
                assert!(the_park(&r).asks(), "{how} {name}");
                assert!(!comment.contains("classic"), "{how} {name}: {comment}");
            }
        }
    }
}
