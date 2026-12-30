//! A merge, the result the cycle reads, the pull requests of the branch, and
//! the workspace it removes or keeps. The reports draw on the ports' fake;
//! the cycles that ran are launched on the same fake served, with no gh on
//! the PATH.

mod common;

use common::{has, lacks, serve, World};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use tehas_ports::fake::{Clock, CodeHostOp, Op, World as FakeWorld};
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
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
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

/// What an end that removes the workspace says of the copy beside it.
fn left_beside(w: &World) -> String {
    let at = w.kept_here();
    format!("What earlier cycles left is at `{at}.before-retry`.")
}

/// #7 as the site holds it: running, its branch carrying no change of the bot.
fn plain_world() -> FakeWorld {
    FakeWorld::new()
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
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
    let at = At::new(tehas_core::time::now() + 1200);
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

/// Every program a world starts is given the tests' resolver, an address
/// that reads, and git a mail address, so none asks the machine's resolver
/// or reaches the network (tehas-app/tehas-factory#5771).
#[test]
fn every_run_of_a_world_names_the_tests_resolver_and_a_mail_address() {
    let given = tehas_core::testing::given(tehas_adapter_api::names::TEST_RESOLVER);
    let out = World::new("cycle-resolver")
        .command(Path::new("bash"))
        .args(["-c", &given])
        .output()
        .expect("bash runs");
    assert!(out.status.success(), "{out:?}");
    tehas_core::testing::asks_nothing(&String::from_utf8_lossy(&out.stdout));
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
        "The change was merged: https://fake.test/acme/widget/c/9",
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
        "Its branch has an open pull request: https://fake.test/acme/widget/c/9",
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
    has(&said, "mark State(AwaitingMerge)\nunmark State(Running)");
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
    has(&said, "mark State(AwaitingMerge)\nunmark State(Running)");
    has(
        &said,
        "Pull request waiting for a human: https://fake.test/acme/widget/c/9",
    );
}

#[test]
fn a_state_file_in_the_product_checkout_is_not_the_cycles_the_container_never_writes_there() {
    let w = World::new("res-checkout");
    work_state(&w.home.join("repos/widget"));
    let said = w.report_said();
    World::parked(&said);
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
        &format!("This cycle left no workspace on this host, and what earlier cycles left at `{}.before-retry`", w.kept_here()),
    );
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

/// A workspace with files of a cycle in it, and the copy an earlier stopped
/// cycle of the issue left beside it.
fn workspaces(w: &World) {
    for dir in [w.workdir(), before_retry(w)] {
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::write(dir.join("src/lib.rs"), "//\n").unwrap();
    }
}

#[test]
fn the_workspace_of_a_cycle_that_left_a_pull_request_is_removed() {
    let mut w = World::new("res-rm-pr");
    w.ended("handoff", "commit-pr", "feature/x", "");
    mark(&w);
    fs::write(w.workdir().join("README.md"), "#\n").unwrap();
    let world = open_world("feature/x", "Fixes #7");
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&notes(&world), "Pull request waiting for a human");
    assert!(!there(&w.workdir()));
    // Only what is the cycle's goes: the directory and its mark stay.
    assert!(there(&w.home.join("work/.tehas-workspaces")));
    lacks(&r.out, "the workspace");
}

#[test]
fn and_the_one_kept_from_an_earlier_stopped_cycle_of_the_issue_stays() {
    let mut w = World::new("res-rm-before");
    w.ended("handoff", "commit-pr", "feature/x", "");
    mark(&w);
    workspaces(&w);
    let world = open_world("feature/x", "Fixes #7");
    let _served = w.serves(&world);
    w.run7();
    // A tree that a start set aside goes by its age, whatever became of the work.
    assert!(!there(&w.workdir()) && there(&before_retry(&w)));
    has(&notes(&world), &left_beside(&w));
    lacks(&notes(&world), &kept(&w));
}

#[test]
fn so_is_the_workspace_of_a_merged_cycle() {
    let mut w = World::new("res-rm-merged");
    w.ended("merged", "done", "feature/x", "");
    mark(&w);
    workspaces(&w);
    let world = merged_world("feature/x");
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&notes(&world), "The change was merged");
    has(&notes(&world), &left_beside(&w));
    lacks(&notes(&world), &kept(&w));
    // A tree that a start set aside goes by its age, whatever became of the work.
    assert!(!there(&w.workdir()) && there(&before_retry(&w)));
}

#[test]
fn a_directory_tehas_work_did_not_mark_is_never_removed() {
    // Both ends that remove a workspace leave one they cannot know as ours.
    let ends = [
        ("merged", "done", merged_world("feature/x")),
        ("handoff", "commit-pr", open_world("feature/x", "Fixes #7")),
    ];
    for (status, step, world) in ends {
        let mut w = World::new("res-unmarked");
        w.ended(status, step, "feature/x", "");
        workspaces(&w);
        let _served = w.serves(&world);
        let r = w.run7();
        assert_eq!(r.rc, 0, "{status}: {}", r.out);
        for dir in [w.workdir(), before_retry(&w)] {
            assert!(there(&dir.join("src/lib.rs")), "{status}: {dir:?}");
        }
        has(
            &r.out,
            &format!(
                "WARN: {} is not marked by tehas work, leaving the workspace {}",
                w.home.join("work").display(),
                w.workdir().display()
            ),
        );
    }
}

// A removal goes by the name of the workspace: what a link of that name
// points at was never tehas's.
#[test]
fn what_a_link_in_the_place_of_a_workspace_points_at_is_never_removed() {
    let mut w = World::new("res-link-ws");
    w.ended("merged", "done", "feature/x", "");
    mark(&w);
    fs::remove_dir_all(w.workdir()).unwrap();
    let elsewhere = w.t().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(elsewhere.join("kept.txt"), "kept\n").unwrap();
    symlink(&elsewhere, w.workdir()).unwrap();
    symlink(&elsewhere, before_retry(&w)).unwrap();
    let world = merged_world("feature/x");
    let _served = w.serves(&world);
    w.run7();
    has(&notes(&world), "The change was merged");
    assert!(there(&elsewhere.join("kept.txt")));
}

#[test]
fn a_merged_state_with_no_merged_pull_request_is_a_claim_parked_and_nothing_is_removed() {
    let claim = |w: &mut World| {
        w.ended("merged", "done", "feature/x", "");
        mark(w);
        workspaces(w);
    };
    let mut w = World::new("res-claim");
    claim(&mut w);
    // Merged, but on another branch than the one the state names.
    let world = merged_world("feature/y");
    let (_served, site) = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        site.calls(Op::CodeHost(CodeHostOp::Changes)) > 0,
        "the branch's changes were not read"
    );
    let said = notes(&world);
    has(&said, "Tehas cycle stopped: its state says `merged`, but the bot has no merged pull request for this issue on `feature/x`");
    lacks(&said, "The change was merged");
    has(&said, &kept(&w));
    for dir in [w.workdir(), before_retry(&w)] {
        assert!(there(&dir.join("src/lib.rs")), "{dir:?}");
    }
    // The question the report asked is the park's, its id a number as the
    // store keeps it.
    let mut asked = World::new("res-claim-writes");
    claim(&mut asked);
    let said = asked.report_said();
    World::parked(&said);
    has(&said, "Question(kind=Park blueprint=7 turn=1)");
    assert_eq!(asked.park()["question"], 4002);
}

#[test]
fn a_pull_request_closed_without_a_merge_parks_the_issue_without_the_retry_boxes() {
    let mut w = World::new("res-closed");
    w.ended("running", "review", "feature/x", "");
    mark(&w);
    workspaces(&w);
    w.work("exit 2");
    let at = At::new(tehas_core::time::now() + 1200);
    let world = plain_world()
        .named("acme/widget")
        .on_clock(Clock::new(at))
        .change(9, "feature/x", |c| {
            c.body("Fixes #7").state(ChangeState::Closed { at })
        });
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let writes: Vec<Write> = world.wrote().into_iter().map(|x| x.what).collect();
    let said = common::said(&writes);
    assert_eq!(
        marks(&said),
        "mark State(NeedsPerson)\nunmark State(Running)"
    );
    has(&said, "Tehas cycle stopped: its pull request https://fake.test/acme/widget/c/9 was closed without being merged");
    has(&said, &kept(&w));
    let ready = tehas_core::label_pins::GRANTING[0];
    has(&said, &format!("To retry, apply `{ready}`."));
    lacks(&said, "Question(");
    assert!(w.park()["question"].is_null());
    for dir in [w.workdir(), before_retry(&w)] {
        assert!(there(&dir.join("src/lib.rs")), "{dir:?}");
    }
}

/// The client of a container may be gone and the container not. It may be at work
/// in the workspace, whatever its result said before.
#[test]
fn a_workspace_stays_at_the_end_while_its_container_is_not_known_to_be_gone() {
    for (file, text, why) in [
        (
            "docker-silent",
            "",
            "docker did not say whether its container is gone",
        ),
        (
            "containers",
            "tehas-work-7\n",
            "its container tehas-work-7 is still there",
        ),
        ("containers", "tehas-work-71\n", ""),
    ] {
        let mut w = World::new("res-container");
        w.ended("merged", "done", "feature/x", "");
        mark(&w);
        workspaces(&w);
        // It is there once the cycle has run, and was not at its start.
        w.work_more(&format!("printf '%s' '{text}' >\"$T/{file}\""));
        let world = merged_world("feature/x");
        let _served = w.serves(&world);
        let r = w.run7();
        has(&notes(&world), "The change was merged");
        assert_eq!(there(&w.workdir()), !why.is_empty(), "{}", r.out);
        assert!(there(&before_retry(&w)), "{}", r.out);
        if !why.is_empty() {
            let at = w.workdir().display().to_string();
            let said = format!("WARN: {why}, so all that #7 left on this host stays for the poll's sweep: {at} and what is beside it");
            has(&r.out, &said);
        }
    }
}

#[test]
fn a_workspace_that_cannot_be_removed_is_said_so() {
    let mut w = World::new("res-stuck");
    w.ended("merged", "done", "feature/x", "");
    mark(&w);
    let _served = w.serves(&merged_world("feature/x"));
    let work = w.home.join("work");
    fs::set_permissions(&work, fs::Permissions::from_mode(0o555)).unwrap();
    let r = w.run7();
    fs::set_permissions(&work, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(there(&w.workdir()));
    has(
        &r.out,
        &format!(
            "WARN: could not remove the workspace {}",
            w.workdir().display()
        ),
    );
}

#[test]
fn a_progress_older_than_the_cycles_start_is_not_on_record_as_its_own() {
    let w = World::new("res-stale");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.work(r#"touch -d "@$(($(date +%s) - 3600))" "$T_CYCLES/7.progress.json""#);
    let r = w.run7();
    has(&r.out, "WARN: the progress of #7 is not on record: stale");
    lacks(&r.out, "the result of #7 is not on record");
}
