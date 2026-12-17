//! Refreshes of pull requests that conflict: how one starts and what drops
//! it, where the case reads the calls the poll makes or what it records. The
//! decisions alone are cases of tests/fixtures/refresh.json. The code host
//! here is the ports' fake served as the operator's site: where a law read
//! the calls of gh it now reads the outcome, the writes the site took, and
//! that no gh ran at all.
//!
//! One law of the deleted original stands retired:
//! `a_draft_pull_request_is_refreshed_and_it_stays_a_draft`. The pull request
//! it seeds is a draft, and the ports' fake has no answer for that: the
//! change read maps the draft from the site's own record, the poll reads it
//! as the draft state, and `ChangeSpec` has no builder for it. The fake fixes
//! a seeded change's draft to false in `World::change`
//! (`ports/src/fake/world.rs`, `draft: false`), so the law's precondition is
//! inexpressible over the served site. Its decision reads: `read/board.rs`
//! answers `"isDraft": c.draft`, `snapshot.rs` parses `draft` from it, and
//! `decide/retry.rs` asks `pr.draft.is_none()`. The missing builder is a
//! `draft` of `ChangeSpec`.

mod common;
#[allow(dead_code)] // the helpers are shared with the laws of this file
mod refresh;

use common::*;
use refresh::*;
use serde_json::{json, Value};
use std::fs;
use tehas_core::home::{self, Home};
use tehas_ports::fake::{BoardOp, CodeHostOp, Fault, Op, TicketsOp};
use tehas_ports::{ChangeNo, Mark, Mergeable, State, TicketKey, Write};

/// The write of rule 4b that marks a pull request.
fn mark_pr() -> Write {
    Write::MarkChange {
        no: ChangeNo::new(50).unwrap(),
        mark: refreshing_mark(),
    }
}

/// The write that puts `mark` on issue `n`.
fn mark_issue(n: u64, mark: Mark) -> Write {
    Write::Mark {
        ticket: TicketKey::Number(std::num::NonZeroU64::new(n).unwrap()),
        mark,
    }
}

/// What the poll counted as refreshes of #7 in the record it wrote: "none"
/// when it wrote none at all.
fn record_refreshes(w: &World) -> String {
    w.approval(r#".refreshes // "none""#, 7)
}

/// A refresh started nothing, its request is gone, and the pull request
/// carries no mark of it.
#[track_caller]
fn refresh_dropped(c: &Case, r: &Run, why: &str) {
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "");
    assert!(c.world.wrote().is_empty(), "{:?}", c.world.wrote());
    has(&r.out, &format!("drop the refresh of #7: {why}"));
    assert_eq!(requests(&c.w), 0);
    no_pinned_tool_ran(&c.w);
}

/// What the demand file says, as tehas status reads it.
fn demand(w: &World) -> Value {
    serde_json::from_str(&fs::read_to_string(w.demand_file()).unwrap()).unwrap()
}

/// The refresh of the setup, started.
fn started_refresh(name: &str) -> Case {
    let c = refresh_world(name, &[]);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    c
}

#[test]
fn a_refresh_starts_the_pull_request_is_marked_first_then_the_issue_and_the_request_goes() {
    let c = refresh_world("start", &[]);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    has(&r.out, "start #7 (refresh by alice)");
    let wrote = c.world.wrote();
    assert!(wrote.iter().any(|x| x.what == mark_pr()), "{wrote:?}");
    assert!(
        c.w.on(7, Mark::State(State::Running)) && c.w.off(7, Mark::State(State::AwaitingMerge)),
        "{:?}",
        c.w.writes_of(7)
    );
    // The mark of the pull request comes before the mark of the issue.
    let pr_mark = wrote
        .iter()
        .position(|x| x.what == mark_pr())
        .expect("the pull request was marked");
    let issue_mark = wrote
        .iter()
        .position(|x| x.what == mark_issue(7, Mark::State(State::Running)))
        .expect("the issue was marked");
    assert!(pr_mark < issue_mark, "{wrote:?}");
    no_pinned_tool_ran(&c.w);
    assert_eq!(requests(&c.w), 0);
}

#[test]
fn the_start_comment_says_it_is_a_refresh_names_the_pull_request_and_whose_approval_it_rests_on() {
    let c = started_refresh("start-comment");
    let said = said_of(&c.world, 7).join("\n");
    has(&said, "Tehas refresh started on");
    has(&said, "https://fake.test");
    has(&said, "conflicts with `main`");
    has(
        &said,
        "It rests on @alice's approval of 2026-10-01T00:00:00Z.",
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_approval_record_of_a_refresh_by_the_person_rests_on_refreshes_refresh_of_and_a_fixed_retry_context(
) {
    let c = started_refresh("start-record");
    let filter = format!(
        "[.by, .how, .at, .body_sha256 == \"{}\", .rests_on.by, .rests_on.how, .refreshes, \
         .refresh_of.pr, .refresh_of.head_sha == \"{}\", .refresh_of.base_sha == \"{}\", \
         .refresh_of.branch]",
        wsum(),
        c.head,
        RBASE
    );
    assert_eq!(
        c.w.approval(&filter, 7),
        r#"["alice","refresh","2026-10-01T00:00:00Z",true,"alice","approved",1,50,true,true,"main"]"#
    );
    assert_eq!(
        c.w.approval("[.retry_context[] | {source, by}]", 7),
        r#"[{"source":"refresh","by":"tehas"}]"#
    );
    assert_eq!(
        c.w.approval(".retry_context[0].text", 7),
        "This pull request conflicts with `main`. Merge `main` into its branch, resolve the conflicts so the change still does what the issue asks, run the gate in `.pi/verify-cmd`, and push to the same branch. Do no other work."
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_record_was_on_disk_before_the_issue_was_marked_and_after_the_mark() {
    let c = started_refresh("start-at-mark");
    assert_eq!(c.w.approval(".how", 7), "refresh");
    // On record at the time the poll decided it: the time of the approval it
    // rests on is the key of a row that started a cycle already.
    let at = c.w.row(&["approval-current", "7"])["current"]["at"]
        .as_i64()
        .unwrap();
    assert!(at > epoch("2026-10-01T00:00:00Z"));
    assert_eq!(
        c.w.approval("[.refresh_of.pr, .refresh_of.head_sha]", 7),
        format!("[50,\"{}\"]", c.head)
    );
    // The mark of the pull request comes before the mark of the issue, so
    // the record that says refresh is on disk between them.
    let wrote = c.world.wrote();
    let pr_mark = wrote
        .iter()
        .position(|x| matches!(&x.what, Write::MarkChange { .. }))
        .expect("the pull request was marked");
    let issue_mark = wrote
        .iter()
        .position(|x| matches!(&x.what, Write::Mark { .. }))
        .expect("the issue was marked");
    assert!(pr_mark < issue_mark, "{wrote:?}");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_mark_that_fails_starts_nothing_marks_no_issue_and_leaves_no_refresh_in_the_count() {
    let c = refresh_world("mark-fails", &[]);
    let (_served, _site) = serve_faulty(&c.w, &c.world, |f| {
        f.on(Op::CodeHost(CodeHostOp::MarkChange), Fault::Forbidden)
    });
    let r = c.w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(c.w.started(), "");
    assert_eq!(c.w.marks(Some(7)), 0);
    has(&r.out, "could not mark pull request #50 as refreshing");
    assert_eq!(requests(&c.w), 1);
    assert_eq!(record_refreshes(&c.w), "none");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_approval_record_of_the_last_start_is_put_back_so_failed_starts_spend_no_refresh() {
    let c = refresh_world("put-back", &[]);
    refresh_record(&c.w, 1, false, &c.head);
    let (_served, _site) = serve_faulty(&c.w, &c.world, |f| {
        f.on(Op::CodeHost(CodeHostOp::MarkChange), Fault::Forbidden)
            .times(1)
            .on(Op::Tickets(TicketsOp::Mark), Fault::Forbidden)
            .times(1)
    });
    assert_eq!(c.w.poll().rc, 1);
    assert_eq!(record_refreshes(&c.w), "1");
    assert_eq!(c.w.poll().rc, 1);
    assert_eq!(c.w.started(), "");
    assert_eq!(record_refreshes(&c.w), "1");
    // The failed start left its mark on the pull request: the reaper takes
    // it off, and the poll after that starts.
    assert_eq!(c.w.poll().rc, 0);
    assert_eq!(c.w.started(), "");
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ", "{}", r.out);
    assert_eq!(record_refreshes(&c.w), "2");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_first_two_marks_fail_and_the_third_starts_the_refresh_the_failures_counted_for_nothing() {
    let c = refresh_world("marks-fail-twice", &[]);
    let (_served, site) = serve_faulty(&c.w, &c.world, |f| {
        f.on(Op::CodeHost(CodeHostOp::MarkChange), Fault::Forbidden)
            .times(2)
    });
    let r = c.w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(c.w.started(), "");
    has(&r.out, "could not mark pull request #50 as refreshing");
    assert_eq!(record_refreshes(&c.w), "none");
    assert_eq!(c.w.poll().rc, 1);
    assert_eq!(c.w.started(), "");
    assert_eq!(record_refreshes(&c.w), "none");
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    assert_eq!(record_refreshes(&c.w), "1");
    // Three marks of the change were asked for: the two that failed and the
    // one that worked.
    assert_eq!(site.calls(Op::CodeHost(CodeHostOp::MarkChange)), 3);
    assert_eq!(requests(&c.w), 0);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_reaper_clears_a_mark_its_cycle_could_not_take_off() {
    let world = pr(base(), 7, true, |c| c);
    let c = host("reaper-unmark", &world, &[]);
    seed(&c.w, &c.head);
    fs::remove_file(refresh_dir(&c.w).join("7.json")).unwrap();
    refresh_record(&c.w, 1, false, &c.head);
    let (_served, _site) = serve_faulty(&c.w, &c.world, |f| {
        f.on(Op::CodeHost(CodeHostOp::UnmarkChange), Fault::Forbidden)
            .times(1)
    });
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "WARN: label change on pull request #50 failed: --remove-label tehas:refreshing",
    );
    c.w.poll();
    assert!(unmarked_change(&c.w, 50), "{:?}", c.w.writes_of(50));
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_refresh_after_a_refresh_counts_on_from_it() {
    let c = refresh_world("after-refresh", &[]);
    refresh_record(&c.w, 1, false, &c.head);
    c.w.poll();
    assert_eq!(c.w.started(), "7 ");
    assert_eq!(
        c.w.approval("[.refreshes, .rests_on.by]", 7),
        r#"[2,"alice"]"#
    );
}

#[test]
fn a_refresh_of_a_millwright_s_start_rests_on_the_person_s_approval() {
    let c = refresh_world("millwright-start", &[]);
    c.w.past(7, "tehas-bot", "millwright", "2026-10-02T00:00:00Z", &[]);
    c.w.poll();
    assert_eq!(c.w.started(), "7 ");
    assert_eq!(
        c.w.approval("[.by, .how, .rests_on.by, .refreshes]", 7),
        r#"["alice","refresh","alice",1]"#
    );
}

#[test]
fn a_start_whose_pull_request_label_fails_starts_nothing_and_marks_no_issue() {
    let c = refresh_world("label-fails", &[]);
    let (_served, _site) = serve_faulty(&c.w, &c.world, |f| {
        f.on(Op::CodeHost(CodeHostOp::MarkChange), Fault::Forbidden)
    });
    let r = c.w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(c.w.started(), "");
    assert_eq!(c.w.marks(Some(7)), 0);
    has(&r.out, "could not mark pull request #50 as refreshing");
    assert_eq!(requests(&c.w), 1);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_request_tehasbot_refresh_pr_n_wrote_starts_a_refresh() {
    let c = refresh_world("asked-pr", &[]);
    asked_pr(&c.w, 7);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    has(&r.out, "start #7 (refresh by alice)");
    lacks(&r.out, "hold refreshes");
    assert!(
        c.world.wrote().iter().any(|x| x.what == mark_pr()),
        "{:?}",
        c.world.wrote()
    );
    assert_eq!(requests(&c.w), 0);
    no_pinned_tool_ran(&c.w);
}

/// The old control number keeps a refresh like any other issue: the pull
/// request closes it, tehasbot refresh --pr wrote its request, and the poll
/// takes it. Part of #3906.
#[test]
fn a_request_whose_pull_request_closes_the_old_control_number_starts_too() {
    let site = tehas_ports::fake::World::new()
        .ticket(1, |t| {
            t.title("Old")
                .text("Words.")
                .marked(Mark::State(State::AwaitingMerge), "alice")
        })
        .ticket(7, |t| t.title("Seven").text("Words."));
    let world = pr(site, 1, false, |c| c);
    let c = host("asked-control", &world, &[]);
    c.w.past(1, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    ask(&c.w, 1, &c.head);
    asked_pr(&c.w, 1);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "1 ");
    has(&r.out, "start #1 (refresh by alice)");
    assert!(
        c.world.wrote().iter().any(|x| x.what == mark_pr()),
        "{:?}",
        c.world.wrote()
    );
    assert!(
        c.w.on(1, Mark::State(State::Running)) && c.w.off(1, Mark::State(State::AwaitingMerge)),
        "{:?}",
        c.w.writes_of(1)
    );
    assert!(
        !refresh_dir(&c.w).join("1.json").exists(),
        "the request is spent"
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_request_without_asked_as_the_timed_scan_of_before_wrote_it_starts_too() {
    let c = refresh_world("asked-none", &[]);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    lacks(&r.out, "hold refreshes");
    assert_eq!(
        c.w.read_home(Home::new(&c.w.home).state(home::State::RefreshHeld)),
        ""
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_pr_request_counts_in_the_demand_and_nothing_is_held() {
    let world = add_running(pr(base(), 7, false, |c| c), 9);
    let c = host("asked-demand", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    // Every slot is busy, so the request waits.
    set_slots(&c, 1, &[]);
    running_store(&c.w, 9, &c.head);
    let r = c.w.poll();
    c.w.release();
    assert_eq!(c.w.started(), "");
    let d = demand(&c.w);
    assert_eq!(
        json!({"waiting": d["waiting"], "oldest": d["oldest"], "refreshHold": d["refreshHold"]}),
        json!({"waiting": 1, "oldest": "2026-10-17T09:00:00Z", "refreshHold": null})
    );
    assert_eq!(
        c.w.read_home(Home::new(&c.w.home).state(home::State::RefreshHeld)),
        ""
    );
    lacks(&r.out, "hold refreshes");
    assert_eq!(requests(&c.w), 1);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_pr_request_whose_pull_request_no_longer_conflicts_is_dropped() {
    let world = pr(base(), 7, false, |c| c.merge_state(Mergeable::Yes));
    let c = host("asked-merged", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    let r = c.w.poll();
    refresh_dropped(&c, &r, "pull request #50 no longer conflicts");
}

#[test]
fn an_image_without_continue_pr_holds_a_pr_request_which_is_not_counted() {
    let c = refresh_world("asked-no-continue", &[]);
    asked_pr(&c.w, 7);
    caps(&c.w, false);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "");
    let d = demand(&c.w);
    has(
        d["refreshHold"].as_str().unwrap_or(""),
        "does not take --continue-pr",
    );
    assert_eq!(d["waiting"], 0);
    assert_eq!(requests(&c.w), 1);
    no_pinned_tool_ran(&c.w);
}

// The slice of reset holds four containers: a quarter of it is a container's
// ceiling.
#[test]
fn a_pr_request_keeps_the_lane_it_starts_there_and_the_hold_says_so() {
    let world = add_ready(pr(base(), 7, false, |c| c), &[20, 21, 22, 23]);
    let c = host("asked-lane", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    set_slots(&c, 4, &["TEHAS_REFRESH_SLOTS=1"]);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 20 21 22 ");
    has(
        &r.out,
        "holding: 3 of 4 free slots start: tehas.slice has room for 4 more and the refresh lane keeps 1",
    );
    has(&r.out, "start #7 (refresh by alice)");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_running_refresh_fills_the_lane_a_pr_request_waits() {
    let world = add_running(pr(base(), 7, false, |c| c), 8);
    let c = host("asked-lane-full", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    set_slots(&c, 3, &["TEHAS_REFRESH_SLOTS=1"]);
    running_store(&c.w, 8, &c.head);
    let r = c.w.poll();
    c.w.release();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "");
    has(&r.out, "wait #7: the refresh lane is full (1 of 1)");
    assert_eq!(requests(&c.w), 1);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn with_tehas_refresh_slots_0_a_pr_request_takes_a_cycle_slot() {
    let world = add_ready(pr(base(), 7, false, |c| c), &[9]);
    let c = host("asked-no-lane", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    set_slots(&c, 1, &["TEHAS_REFRESH_SLOTS=0"]);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    lacks(&r.out, "refresh lane");
    assert!(c.w.dispatch_state()["refreshRoom"].is_null());
    no_pinned_tool_ran(&c.w);
}

#[test]
fn with_no_request_and_no_refresh_the_lane_keeps_nothing_and_tehas_refreshing_is_not_listed() {
    let world = add_ready(pr(base(), 7, false, |c| c), &[20, 21, 22, 23]);
    let c = host("no-request", &world, &[]);
    seed(&c.w, &c.head);
    set_slots(&c, 4, &[]);
    fs::remove_file(refresh_dir(&c.w).join("7.json")).unwrap();
    let (_served, site) = serve_faulty(&c.w, &c.world, |f| f);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "20 21 22 23 ");
    lacks(&r.out, "refresh lane");
    // The marked pull requests are listed only to clear a mark: with no
    // refresh and no request, the board list is never asked.
    assert_eq!(site.calls(Op::Board(BoardOp::OpenChanges)), 0);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_stale_tehas_refreshing_is_cleared_while_a_pr_request_waits() {
    let world = add_stale(pr(base(), 7, false, |c| c));
    let c = host("asked-stale-mark", &world, &[]);
    seed(&c.w, &c.head);
    asked_pr(&c.w, 7);
    let (_served, site) = serve_faulty(&c.w, &c.world, |f| f);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    // The wiring: the marked list is read, and one clear of the label goes
    // to the change through the code host port.
    assert_eq!(site.calls(Op::Board(BoardOp::OpenChanges)), 1);
    assert!(unmarked_change(&c.w, 60), "{:?}", c.w.writes_of(60));
    assert_eq!(site.calls(Op::CodeHost(CodeHostOp::UnmarkChange)), 1);
    has(
        &r.out,
        "clear pull request #60: tehas:refreshing off, no refresh on this host names it",
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn an_image_without_continue_pr_holds_refreshes_said_once_and_in_tehas_status_s_demand() {
    let c = refresh_world("no-continue", &[]);
    caps(&c.w, false);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "");
    has(&r.out, "hold refreshes: the pi-rukas in the sandbox image");
    let d = demand(&c.w);
    has(
        d["refreshHold"].as_str().unwrap_or(""),
        "does not take --continue-pr",
    );
    assert_eq!(d["waiting"], 0);
    assert_eq!(requests(&c.w), 1);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "hold refreshes");
    has(
        demand(&c.w)["refreshHold"].as_str().unwrap_or(""),
        "does not take --continue-pr",
    );
    assert_eq!(requests(&c.w), 1);
    no_pinned_tool_ran(&c.w);
}

#[test]
fn the_flag_alone_is_not_enough_an_answer_without_features_continue_pr_holds_refreshes() {
    let c = refresh_world("flag-alone", &[]);
    caps(&c.w, true);
    let r = c.w.poll();
    assert_eq!(c.w.started(), "");
    has(&r.out, "hold refreshes: the pi-rukas in the sandbox image");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn an_image_that_cannot_be_asked_holds_refreshes_too() {
    let c = refresh_world("no-caps", &[]);
    c.w.rm_fx("caps.json");
    let r = c.w.poll();
    assert_eq!(c.w.started(), "");
    has(&r.out, "hold refreshes");
    no_pinned_tool_ran(&c.w);
}

/// Issue 7 ended as a handoff, its pull request open, carrying
/// needs-human-attention beside `marks`.
fn handed_off_site(marks: &[Mark]) -> tehas_ports::fake::World {
    let mut t = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Count")
            .text("Words.")
            .marked(Mark::State(State::NeedsPerson), "alice")
    });
    if !marks.is_empty() {
        let extra = marks.to_vec();
        t = t.ticket(7, move |t| {
            let mut t = t;
            for m in extra {
                t = t.mark(m);
            }
            t
        });
    }
    pr(t, 7, false, |c| c)
}

#[test]
fn a_handed_off_issue_s_pull_request_is_refreshed_the_issue_is_marked_running_with_no_label_to_take_off(
) {
    let world = handed_off_site(&[]);
    let c = host("handed-off", &world, &[]);
    seed(&c.w, &c.head);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    let wrote = c.world.wrote();
    assert!(wrote.iter().any(|x| x.what == mark_pr()), "{wrote:?}");
    assert!(
        c.w.on(7, Mark::State(State::Running)),
        "{:?}",
        c.w.writes_of(7)
    );
    // Nothing of the issue's labels is taken off.
    assert!(
        c.w.writes_of(7)
            .iter()
            .all(|x| !matches!(x, Write::Unmark { .. })),
        "{:?}",
        c.w.writes_of(7)
    );
    assert_eq!(c.w.approval(".how", 7), "refresh");
    no_pinned_tool_ran(&c.w);
}

#[test]
fn a_handed_off_issue_that_carries_tehas_question_is_refreshed_and_the_start_takes_it_off() {
    let world = handed_off_site(&[Mark::State(State::Question)]);
    let c = host("handed-off-question", &world, &[]);
    seed(&c.w, &c.head);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    assert!(
        c.w.on(7, Mark::State(State::Running)) && c.w.off(7, Mark::State(State::Question)),
        "{:?}",
        c.w.writes_of(7)
    );
    no_pinned_tool_ran(&c.w);
}

#[test]
fn an_issue_that_carries_tehas_awaiting_merge_and_tehas_question_has_both_taken_off() {
    let world = base().ticket(7, |t| t.mark(Mark::State(State::Question)));
    let world = pr(world, 7, false, |c| c);
    let c = host("awaiting-question", &world, &[]);
    seed(&c.w, &c.head);
    let r = c.w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(c.w.started(), "7 ");
    assert!(
        c.w.off(7, Mark::State(State::AwaitingMerge)) && c.w.off(7, Mark::State(State::Question)),
        "{:?}",
        c.w.writes_of(7)
    );
    no_pinned_tool_ran(&c.w);
}
