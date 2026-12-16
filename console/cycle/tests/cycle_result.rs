//! A merge, the result the cycle reads, the pull requests of the branch, and
//! the workspace it removes or keeps.

mod common;

use common::{has, lacks, twin, World, PRS_ASKED};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

/// The mark tehas work leaves on the directory of its workspaces.
fn mark(w: &World) {
    let work = w.home.join("work");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join(".tehas-workspaces"), "").unwrap();
}

/// The copy of the workspace an earlier stopped cycle left.
fn before_retry(w: &World) -> PathBuf {
    let mut p = w.workdir().into_os_string();
    p.push(".before-retry");
    PathBuf::from(p)
}

fn there(p: &Path) -> bool {
    p.symlink_metadata().is_ok()
}

/// A state file of the shape pi-rukas wrote once, under `dir`.
fn work_state(dir: &Path) {
    let d = dir.join(".pi/work-state");
    fs::create_dir_all(&d).unwrap();
    fs::write(
        d.join("7.json"),
        r#"{"pipelineState":{"status":"merged","currentStep":"done","branchName":"feature/x"}}"#,
    )
    .unwrap();
}

fn pr9(w: &World) {
    w.fx("pr.txt", "https://github.com/acme/widget/pull/9\n");
}

/// The marks the report took off or put on, in their order.
fn marks(said: &str) -> String {
    said.lines()
        .filter(|l| l.starts_with("mark ") || l.starts_with("unmark "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn kept(w: &World) -> String {
    format!("The workspace is kept at `{}`", w.kept_here())
}

#[test]
fn a_merged_cycle_only_loses_its_running_label() {
    let (_, _, said) = twin("res-merged", |w| {
        w.ended("merged", "done", "feature/x", "");
        w.merged_pr();
    });
    assert_eq!(marks(&said), "unmark State(Running)");
    has(
        &said,
        "The change was merged: https://github.com/acme/widget/pull/9",
    );
}

#[test]
fn a_merged_state_whose_branch_has_only_an_open_pull_request_is_parked_and_the_comment_names_it() {
    let (_, _, said) = twin("res-open", |w| {
        w.ended("merged", "done", "feature/x", "");
        pr9(w);
    });
    has(&said, "mark State(NeedsPerson)");
    has(
        &said,
        "Its branch has an open pull request: https://github.com/acme/widget/pull/9",
    );
    lacks(&said, "State(AwaitingMerge)");
}

#[test]
fn a_merged_pull_request_of_another_issue_does_not_make_a_merge() {
    let (_, _, said) = twin("res-other-merged", |w| {
        w.ended("merged", "done", "feature/issue-9-other", "");
        w.merged_pr();
        w.fx("pr-body", "Fixes #9\n");
    });
    has(&said, "mark State(NeedsPerson)");
    has(
        &said,
        "has a pull request of the bot that does not name this issue",
    );
    lacks(&said, "The change was merged");
}

#[test]
fn a_handoff_whose_branch_is_another_issues_pull_request_is_parked_and_nothing_is_posted_on_it() {
    let (_, _, said) = twin("res-other-handoff", |w| {
        w.ended("handoff", "commit-pr", "feature/issue-9-other", "");
        pr9(w);
        w.fx("pr-body", "Fixes #9 and mentions #7\n");
    });
    lacks(&said, "State(AwaitingMerge)");
    lacks(&said, "change 9 comment");
    has(&said, "mark State(NeedsPerson)");
    has(&said, "The branch `feature/issue-9-other` has a pull request of the bot that does not name this issue");
    lacks(&said, "Its branch has an open pull request");
}

#[test]
fn a_pull_request_whose_head_is_the_issues_branch_names_it_whatever_its_body_says() {
    let (_, _, said) = twin("res-head", |w| {
        w.ended("handoff", "commit-pr", "feature/issue-7-the-change", "");
        pr9(w);
        w.fx("pr-body", "No keyword here.\n");
    });
    has(&said, "unmark State(Running)\nmark State(AwaitingMerge)");
}

#[test]
fn a_body_that_closes_a_longer_number_does_not_name_this_issue() {
    let w = World::new("res-longer");
    w.ended("handoff", "commit-pr", "feature/x", "");
    pr9(&w);
    w.fx("pr-body", "Closes #70\n");
    w.run7();
    lacks(&w.gh(), "tehas:awaiting-merge");
}

#[test]
fn a_state_file_the_cycle_left_in_its_workspace_is_not_read_only_the_runners_result_is() {
    let (w, _, said) = twin("res-workstate", |w| {
        work_state(&w.workdir());
        w.merged_pr();
    });
    has(&said, "status `unknown`");
    lacks(&w.gh(), PRS_ASKED);
}

#[test]
fn a_result_of_another_schema_or_of_another_issue_is_no_result() {
    let changes: [fn(&mut Value); 2] = [
        |r| r["schemaVersion"] = json!(3),
        |r| r["issues"][0]["issue"] = json!(8),
    ];
    for change in changes {
        let w = World::new("res-schema");
        w.ended("merged", "done", "feature/x", "");
        w.result(change);
        w.merged_pr();
        has(&w.report_said(), "status `unknown`");
    }
}

#[test]
fn an_open_pull_request_beside_a_closed_one_is_the_cycles() {
    let w = World::new("res-beside");
    w.ended("handoff", "commit-pr", "feature/x", "");
    let out = std::process::Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .unwrap();
    let at = String::from_utf8(out.stdout).unwrap().trim().to_string();
    w.fx(
        "pr.json",
        &serde_json::from_str::<Value>(
            &include_str!("fixtures/templates/two-prs.json")
                .trim_end()
                .replace("@AT@", &at),
        )
        .unwrap()
        .to_string(),
    );
    let said = common::said(&w.report_writes(&common::site()));
    has(&said, "unmark State(Running)\nmark State(AwaitingMerge)");
    has(
        &said,
        "Pull request waiting for a human: https://github.com/acme/widget/pull/9",
    );
}

#[test]
fn a_state_file_in_the_product_checkout_is_not_the_cycles_the_container_never_writes_there() {
    let (_, _, said) = twin("res-checkout", |w| work_state(&w.home.join("repos/widget")));
    has(&said, "unmark State(Running)\nmark State(NeedsPerson)");
}

#[test]
fn the_workspace_of_a_cycle_that_stopped_is_kept_for_a_person_to_read() {
    let w = World::new("res-keep");
    w.ended("aborted", "develop", "feature/x", "");
    mark(&w);
    w.run7();
    assert!(there(&w.workdir()));
}

#[test]
fn and_so_is_the_one_kept_from_the_cycle_before_it() {
    let w = World::new("res-keep-before");
    w.ended("aborted", "develop", "feature/x", "");
    mark(&w);
    fs::create_dir_all(before_retry(&w)).unwrap();
    w.run7();
    assert!(there(&w.workdir()) && there(&before_retry(&w)));
}

#[test]
fn and_so_is_the_one_kept_from_an_earlier_stopped_cycle_of_an_interrupted_merge() {
    let (w, _, said) = twin("res-interrupted-before", |w| {
        w.ended("running", "review", "feature/x", "");
        w.merged_pr();
        mark(w);
        fs::create_dir_all(before_retry(w)).unwrap();
        w.work("exit 2");
    });
    assert!(there(&w.workdir()) && there(&before_retry(&w)));
    has(&said, &kept(&w));
}

#[test]
fn a_cycle_the_dispatcher_stopped_for_a_closed_issue_names_the_workspace_it_kept() {
    let (w, _, said) = twin("res-closed-issue", |w| {
        w.ended("running", "adversarial", "feature/x", "");
        mark(w);
        w.work(r#"mkdir -p "$T_CYCLES"; echo closed >"$T_CYCLES/7.done"; exit 2"#);
    });
    assert!(there(&w.workdir()));
    has(&said, "this issue was closed while it ran");
    has(&said, &kept(&w));
}

// A run that never cloned a workspace has no directory for its comment to name.
#[test]
fn a_cycle_that_made_no_workspace_is_not_said_to_have_kept_one() {
    let (w, _, said) = twin("res-noworkspace", |w| {
        w.ended("interrupted", "review", "feature/x", "");
        fs::remove_dir_all(w.workdir()).unwrap();
    });
    assert!(!there(&w.workdir()));
    has(&said, "Tehas cycle stopped without a pull request");
    has(&said, "This cycle left no workspace on this host");
    lacks(&said, &kept(&w));
}

// A run that moved an earlier attempt aside and then failed before it cloned
// leaves only that copy.
#[test]
fn a_cycle_that_cloned_no_workspace_names_the_copy_an_earlier_attempt_left() {
    let (w, _, said) = twin("res-copy", |w| {
        w.ended("interrupted", "review", "feature/x", "");
        fs::remove_dir_all(w.workdir()).unwrap();
        fs::create_dir_all(before_retry(w)).unwrap();
    });
    assert!(!there(&w.workdir()));
    has(&said, "Tehas cycle stopped without a pull request");
    has(
        &said,
        &format!("The workspace is kept at `{}.before-retry`", w.kept_here()),
    );
    lacks(&said, "This cycle left no workspace on this host");
}

#[test]
fn another_issues_workspace_is_left_alone() {
    let w = World::new("res-other-ws");
    w.ended("merged", "done", "feature/x", "");
    w.merged_pr();
    mark(&w);
    let other = w.home.join("work/widget-9");
    fs::create_dir_all(&other).unwrap();
    w.run7();
    assert!(there(&other));
}
