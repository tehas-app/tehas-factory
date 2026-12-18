//! A merge, the result the cycle reads, the pull requests of the branch, and
//! the workspace it removes or keeps. The reports draw on the ports' fake;
//! the cycles that ran are launched on the same fake served, with no gh on
//! the PATH.

mod common;

use common::{has, lacks, World};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, ChangeState, Mark, State, Write};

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

/// The cycles that ran: launched with the served fake answering their calls,
/// the recorder of a denial standing where the gh on the PATH would be.
fn serve(w: &mut World, world: &FakeWorld) -> Served {
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(site).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    served
}

/// #7 as the site holds it: running, its branch carrying no change of the bot.
fn plain_world() -> FakeWorld {
    FakeWorld::new()
        .on_clock(Clock::new(At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
}

/// #7 with a change of the bot on `branch`, open, its body naming `issue`.
fn open_world(branch: &str, body: &str) -> FakeWorld {
    plain_world().change(9, branch, |c| c.body(body))
}

/// #7 with a merged change of the bot on `branch`. The site's clock reads
/// ahead of the host's, so the end counts as an end while the cycle ran.
fn merged_world(branch: &str) -> FakeWorld {
    let at = At::new(tehas_core::time::now() + 120);
    plain_world()
        .on_clock(Clock::new(at))
        .change(9, branch, |c| {
            c.body("Fixes #7").state(ChangeState::Merged {
                at,
                by: None,
                commit: None,
            })
        })
}

/// The bodies of the notes the site took on issue 7, oldest first.
fn notes(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .filter_map(|x| match x.what {
            Write::TicketNote {
                ticket: tehas_ports::TicketKey::Number(n),
                body: tehas_ports::Body::Text(t),
                ..
            } if n.get() == 7 => Some(t),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_merged_cycle_only_loses_its_running_label() {
    let w = World::new("res-merged");
    w.ended("merged", "done", "feature/x", "");
    w.merged_pr();
    let said = w.report_said();
    assert_eq!(marks(&said), "unmark State(Running)");
    has(
        &said,
        "The change was merged: https://github.com/acme/widget/pull/9",
    );
}

#[test]
fn a_merged_state_whose_branch_has_only_an_open_pull_request_is_parked_and_the_comment_names_it() {
    let w = World::new("res-open");
    w.ended("merged", "done", "feature/x", "");
    pr9(&w);
    let said = w.report_said();
    has(&said, "mark State(NeedsPerson)");
    has(
        &said,
        "Its branch has an open pull request: https://github.com/acme/widget/pull/9",
    );
    lacks(&said, "State(AwaitingMerge)");
}

#[test]
fn a_merged_pull_request_of_another_issue_does_not_make_a_merge() {
    let w = World::new("res-other-merged");
    w.ended("merged", "done", "feature/issue-9-other", "");
    w.merged_pr();
    w.fx("pr-body", "Fixes #9\n");
    let said = w.report_said();
    has(&said, "mark State(NeedsPerson)");
    has(
        &said,
        "has a pull request of the bot that does not name this issue",
    );
    lacks(&said, "The change was merged");
}

#[test]
fn a_handoff_whose_branch_is_another_issues_pull_request_is_parked_and_nothing_is_posted_on_it() {
    let w = World::new("res-other-handoff");
    w.ended("handoff", "commit-pr", "feature/issue-9-other", "");
    pr9(&w);
    w.fx("pr-body", "Fixes #9 and mentions #7\n");
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    lacks(&said, "change 9 comment");
    has(&said, "mark State(NeedsPerson)");
    has(&said, "The branch `feature/issue-9-other` has a pull request of the bot that does not name this issue");
    lacks(&said, "Its branch has an open pull request");
}

#[test]
fn a_pull_request_whose_head_is_the_issues_branch_names_it_whatever_its_body_says() {
    let w = World::new("res-head");
    w.ended("handoff", "commit-pr", "feature/issue-7-the-change", "");
    pr9(&w);
    w.fx("pr-body", "No keyword here.\n");
    let said = w.report_said();
    has(&said, "unmark State(Running)\nmark State(AwaitingMerge)");
}

#[test]
fn a_body_that_closes_a_longer_number_does_not_name_this_issue() {
    let mut w = World::new("res-longer");
    w.ended("handoff", "commit-pr", "feature/x", "");
    // The branch's change names #70, not this issue: no waiting merge.
    let world = open_world("feature/x", "Closes #70");
    let _served = serve(&mut w, &world);
    w.run7();
    let awaiting = world.wrote().into_iter().any(|x| {
        matches!(
            x.what,
            Write::Mark {
                mark: Mark::State(State::AwaitingMerge),
                ..
            }
        )
    });
    assert!(!awaiting, "the waiting-merge mark was put on");
    let posted = world
        .wrote()
        .into_iter()
        .map(|x| format!("{:?}", x.what))
        .collect::<Vec<_>>()
        .join("\n");
    lacks(&posted, "tehas:awaiting-merge");
}

#[test]
fn a_state_file_the_cycle_left_in_its_workspace_is_not_read_only_the_runners_result_is() {
    let mut w = World::new("res-workstate");
    work_state(&w.workdir());
    // A merged change of the bot on the state file's branch: a cycle that
    // read the state file would call this run a merge, and a code host that
    // was asked for the branch's changes would be a second sign of it.
    let world = merged_world("feature/x");
    let _served = serve(&mut w, &world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let said = notes(&world);
    has(&said, "status `unknown`");
    lacks(&said, "was merged");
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
    let w = World::new("res-checkout");
    work_state(&w.home.join("repos/widget"));
    let said = w.report_said();
    has(&said, "unmark State(Running)\nmark State(NeedsPerson)");
}

#[test]
fn the_workspace_of_a_cycle_that_stopped_is_kept_for_a_person_to_read() {
    let mut w = World::new("res-keep");
    w.ended("aborted", "develop", "feature/x", "");
    mark(&w);
    let _served = serve(&mut w, &plain_world());
    w.run7();
    assert!(there(&w.workdir()));
}

#[test]
fn and_so_is_the_one_kept_from_the_cycle_before_it() {
    let mut w = World::new("res-keep-before");
    w.ended("aborted", "develop", "feature/x", "");
    mark(&w);
    fs::create_dir_all(before_retry(&w)).unwrap();
    let _served = serve(&mut w, &plain_world());
    w.run7();
    assert!(there(&w.workdir()) && there(&before_retry(&w)));
}

#[test]
fn and_so_is_the_one_kept_from_an_earlier_stopped_cycle_of_an_interrupted_merge() {
    let mut w = World::new("res-interrupted-before");
    w.ended("running", "review", "feature/x", "");
    mark(&w);
    fs::create_dir_all(before_retry(&w)).unwrap();
    w.work("exit 2");
    let world = merged_world("feature/x");
    let _served = serve(&mut w, &world);
    w.run7();
    assert!(there(&w.workdir()) && there(&before_retry(&w)));
    has(&notes(&world), &kept(&w));
}

#[test]
fn a_cycle_the_dispatcher_stopped_for_a_closed_issue_names_the_workspace_it_kept() {
    let mut w = World::new("res-closed-issue");
    w.ended("running", "adversarial", "feature/x", "");
    mark(&w);
    w.work(r#"mkdir -p "$T_CYCLES"; echo closed >"$T_CYCLES/7.done"; exit 2"#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    assert!(there(&w.workdir()));
    let said = notes(&world);
    has(&said, "this issue was closed while it ran");
    has(&said, &kept(&w));
}

// A run that never cloned a workspace has no directory for its comment to name.
#[test]
fn a_cycle_that_made_no_workspace_is_not_said_to_have_kept_one() {
    let mut w = World::new("res-noworkspace");
    w.ended("interrupted", "review", "feature/x", "");
    fs::remove_dir_all(w.workdir()).unwrap();
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    assert!(!there(&w.workdir()));
    let said = notes(&world);
    has(&said, "Tehas cycle stopped without a pull request");
    has(&said, "This cycle left no workspace on this host");
    lacks(&said, &kept(&w));
}

// A run that moved an earlier attempt aside and then failed before it cloned
// leaves only that copy.
#[test]
fn a_cycle_that_cloned_no_workspace_names_the_copy_an_earlier_attempt_left() {
    let mut w = World::new("res-copy");
    w.ended("interrupted", "review", "feature/x", "");
    fs::remove_dir_all(w.workdir()).unwrap();
    fs::create_dir_all(before_retry(&w)).unwrap();
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    assert!(!there(&w.workdir()));
    let said = notes(&world);
    has(&said, "Tehas cycle stopped without a pull request");
    has(
        &said,
        &format!("The workspace is kept at `{}.before-retry`", w.kept_here()),
    );
    lacks(&said, "This cycle left no workspace on this host");
}

#[test]
fn another_issues_workspace_is_left_alone() {
    let mut w = World::new("res-other-ws");
    w.ended("merged", "done", "feature/x", "");
    mark(&w);
    let other = w.home.join("work/widget-9");
    fs::create_dir_all(&other).unwrap();
    let _served = serve(&mut w, &merged_world("feature/x"));
    w.run7();
    assert!(there(&other));
}
