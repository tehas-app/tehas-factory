//! A stop or a hangup while a cycle runs, and the calls to GitHub it makes
//! again when they are refused.

mod common;

use common::{count_lines, has, lacks, through, Faulted, Run, SiteStand, World};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;
use std::time::{Duration, Instant};
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{
    BlueprintsOp, Clock, CodeHostOp, Fault, Faulty, Gate, Op, TicketsOp, World as FakeWorld,
};
use tehas_ports::{At, ChangeState, Mark, Refusal, State};

const PR9: &str = "https://fake.test/acme/widget/c/9";

fn pr9(w: &World) {
    w.fx("pr.txt", &format!("{PR9}\n"));
}

/// A handoff on feature/x with pull request #9 open.
fn handed_off(w: &mut World) {
    w.ended("handoff", "commit-pr", "feature/x", "");
    pr9(w);
}

/// The fake, refusing every mark taken off the issue.
fn refuse_unmark(f: tehas_ports::fake::FakeSite) -> Faulty<tehas_ports::fake::FakeSite> {
    Faulty::new(f).on(
        Op::Tickets(TicketsOp::Unmark),
        Fault::Refused(Refusal::Invalid),
    )
}

#[test]
fn a_label_change_that_github_refuses_once_is_made_again() {
    let (_, applied, sent) = through("st-label-once", handed_off, |f| refuse_unmark(f).times(1));
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 2);
    has(&applied, "mark State(AwaitingMerge)\nunmark State(Running)");
    lacks(&applied, "could not be changed");
    has(&applied, "Pull request waiting for a human");
}

#[test]
fn after_three_refusals_it_gives_up_says_so_in_the_log_and_still_reports() {
    let (w, applied, sent) = through("st-label-three", handed_off, refuse_unmark);
    assert_eq!(count_lines(&sent, "unmark State(Running)"), 3);
    has(
        &w.report_log(),
        "WARN: label change on #7 failed: off State(Running), on State(AwaitingMerge)",
    );
    // The mark that says what waits is on: the poll takes the other off.
    has(&applied, "mark State(AwaitingMerge)");
    has(&applied, "Pull request waiting for a human");
}

/// The kinds and states of the journal's open actions.
fn journal_open(w: &World) -> Value {
    let open = w.store_ok(&["journal-open"]);
    let rows: Vec<Value> = open["actions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| json!([a["kind"], a["state"]]))
        .collect();
    json!(rows)
}

/// The report's note on the issue, as `said` says it.
const NOTE: &str = "note: ";

/// The fake, its notes on the issue failing as `fault` says, `times` times.
fn notes_fail(
    fault: Fault,
    times: u32,
) -> impl Fn(tehas_ports::fake::FakeSite) -> Faulty<tehas_ports::fake::FakeSite> {
    move |f| {
        let site = Faulty::new(f).on(Op::Tickets(TicketsOp::Note), fault);
        if times > 0 {
            site.times(times)
        } else {
            site
        }
    }
}

#[test]
fn a_comment_github_answered_with_a_5xx_and_did_not_take_is_posted_again_after_the_read() {
    let (w, applied, sent) = through(
        "st-5xx-not-taken",
        handed_off,
        notes_fail(Fault::Server { applied: false }, 1),
    );
    assert_eq!(count_lines(&sent, NOTE), 2);
    assert_eq!(count_lines(&applied, NOTE), 1);
    // The row of the note that did not land is closed as not sent.
    assert_eq!(journal_open(&w), json!([]));
}

#[test]
fn a_comment_github_answered_with_a_5xx_and_took_is_not_posted_again() {
    let (w, applied, sent) = through(
        "st-5xx-taken",
        handed_off,
        notes_fail(Fault::Server { applied: true }, 1),
    );
    assert_eq!(count_lines(&sent, NOTE), 1);
    assert_eq!(count_lines(&applied, NOTE), 1);
    // Read back and settled: no row is left open.
    assert_eq!(journal_open(&w), json!([]));
}

#[test]
fn when_the_label_cannot_be_changed_the_comment_says_so() {
    let (_, applied, _) = through("st-label-said", handed_off, refuse_unmark);
    has(&applied, "Pull request waiting for a human: https://fake.test/acme/widget/c/9 The label of this issue could not be changed");
}

#[test]
fn and_a_comment_after_a_label_change_that_worked_does_not() {
    let w = World::new("st-label-fine");
    w.ended("handoff", "commit-pr", "feature/x", "");
    pr9(&w);
    let said = w.report_said();
    has(&said, "Pull request waiting for a human");
    lacks(&said, "could not be changed");
}

#[test]
fn the_question_label_is_tried_three_times() {
    // The park's own mark goes on; the question's does not.
    let (_, applied, sent) = through(
        "st-question",
        |_| {},
        |f| {
            Faulty::new(f)
                .on(
                    Op::Tickets(TicketsOp::Mark),
                    Fault::Refused(Refusal::Invalid),
                )
                .after(1)
        },
    );
    assert_eq!(count_lines(&sent, "mark State(Question)"), 3);
    has(&applied, "A reply to the choices above does nothing");
}

// --- The launched cycle -------------------------------------------------------
// The cycle on the fake served on its sockets: what its report asked, sent and
// wrote stands in the site's own log.

const CHANGES: Op = Op::CodeHost(CodeHostOp::Changes);
const UNMARK: Op = Op::Tickets(TicketsOp::Unmark);
const TOLD: Op = Op::Tickets(TicketsOp::Note);

/// The marks a park changes, as `said` says them.
const PARKED: &str = "mark State(NeedsPerson)\nunmark State(Running)";

/// The runner notes the cycle's pid (its parent) before what it does.
const PID: &str = r#"echo "$PPID" >"$T/calls/cycle.pid""#;

/// A runner whose trap of TERM is set before it says it is ready.
const TRAPPED: &str = r#"sleep 30 & s=$!
trap "kill \$s; : >\"\$T/calls/work.term\"; exit 2" TERM
: >"$T/calls/work.ready"
wait "$s""#;

/// #7 as the site holds it, running, with no change of the bot.
fn running() -> FakeWorld {
    FakeWorld::new()
        .named("acme/widget")
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
}

/// The same, with the bot's change #9 open on `branch`.
fn changed(branch: &str) -> FakeWorld {
    running().change(9, branch, |c| c.body("Fixes #7"))
}

/// A cycle of #7 that ended as `status` at `step` on feature/x with #9 open
/// there, run on the site as `wrap` faults it.
fn ended_on(
    name: &str,
    (status, step): (&str, &str),
    wrap: impl FnOnce(Faulted) -> Faulted,
) -> (World, SiteStand, Run) {
    let mut w = World::new(name);
    w.ended(status, step, "feature/x", "");
    let s = w.stand_on(&changed("feature/x"), wrap);
    let r = w.run7();
    (w, s, r)
}

/// The handoff of commit-pr, which waits for a merge.
const HANDOFF: (&str, &str) = ("handoff", "commit-pr");

/// Whether #7's last cycle is on record as ended.
fn ended_at(w: &World) -> bool {
    !w.row(&["cycle-show", "7"])["cycle"]["ended_at"].is_null()
}

/// The branch on record for #7's last cycle.
fn branch(w: &World) -> Option<String> {
    let c = w.row(&["cycle-show", "7"]);
    c["cycle"]["branch"].as_str().map(str::to_string)
}

/// A cycle of #7 sent `signal` once `ready` holds, the wait for it bounded so
/// a cycle that never gets there fails the case rather than hang, and `then`
/// once it is sent. The run, and how long the cycle took to end after the
/// signal.
fn signalled(
    w: &World,
    signal: &str,
    ready: impl Fn() -> bool + Send,
    then: impl FnOnce() + Send,
) -> (Run, Duration) {
    let calls = w.t().join("calls");
    std::thread::scope(|s| {
        let sender = s.spawn(move || {
            // Up to 120 s: the calls before the runner starts ask a name
            // server for the adapter's hosts, and a slow one can take 5 s each.
            let mut there = false;
            for _ in 0..2400 {
                there = ready();
                if there {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            let pid = fs::read_to_string(calls.join("cycle.pid")).unwrap_or_default();
            let pid = pid.trim().to_string();
            let comm = fs::read_to_string(format!("/proc/{pid}/comm")).unwrap_or_default();
            let at = Instant::now();
            let sent = there
                && comm.trim() == "tehas-cycle"
                && Command::new("kill")
                    .args([&format!("-{signal}"), &pid])
                    .status()
                    .is_ok_and(|s| s.success());
            then();
            assert!(sent, "ready {there}, the pid {pid:?} is {comm:?}");
            at
        });
        let r = w.run7();
        let at = sender.join().unwrap();
        (r, at.elapsed())
    })
}

/// Whether the runner says it is ready.
fn work_ready(w: &World) -> impl Fn() -> bool + Send {
    let ready = w.t().join("calls/work.ready");
    move || ready.exists()
}

/// A cycle whose runner was stopped by `signal` passed on to it.
fn stopped_by(name: &str, signal: &str) -> (World, SiteStand, Run) {
    let mut w = World::new(name);
    // Past the host's own limit of one call the program sets no deadline, so
    // a slow name server cannot use up the time of a call after the stop.
    w.env("TEHAS_CYCLE_STOP_GH_WAIT", "120");
    w.work(&format!("{PID}\n{TRAPPED}"));
    let s = w.stand_on(&running(), |f| f);
    let (r, _) = signalled(&w, signal, work_ready(&w), || {});
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(w.t().join("calls/work.term").exists());
    (w, s, r)
}

#[test]
fn a_stop_is_passed_on_to_the_runner_and_the_cycle_is_still_reported() {
    let (_w, s, _) = stopped_by("st-term", "TERM");
    has(&s.wrote(), PARKED);
    has(&s.wrote(), "(runner exit 2)");
}

#[test]
fn a_hangup_is_a_stop_too_the_cycle_is_still_reported() {
    let (_w, s, _) = stopped_by("st-hup", "HUP");
    has(&s.wrote(), PARKED);
}

/// The report after a stop reaches the site on the cycle's socket: its exit,
/// the store's end, and the writes the site took.
#[test]
fn the_report_after_a_stop_writes_through_the_adapter() {
    let (w, s, _) = stopped_by("st-wiring", "TERM");
    assert!(!w.history0().is_null(), "the end is on record");
    let wrote = s.wrote();
    let marks: Vec<&str> = wrote.lines().take(2).collect();
    assert_eq!(marks.join("\n"), PARKED);
    // Every write was sent as the report, on the adapter's socket.
    for c in s.site.asked().into_iter().filter(|c| c.write.is_some()) {
        assert_eq!(c.caller, tehas_ports::Caller::new("report"), "{c:?}");
    }
}

#[test]
fn a_stop_that_arrives_while_the_report_is_made_does_not_cut_the_report_short() {
    let mut w = World::new("st-report");
    w.work(PID);
    // The first mark taken off is held until the stop is sent.
    let gate = Gate::new();
    let s = w.stand_on(&running(), |f| f.on(UNMARK, Fault::Held(gate)).times(1));
    let site = s.site.clone();
    let (r, _) = signalled(&w, "TERM", move || site.calls(UNMARK) > 0, || gate.open());
    assert_eq!(r.rc, 0, "{}", r.out);
    // The report went on to its end: the park is on record, and its writes
    // are made.
    assert_eq!(w.park()["reason"], "unknown");
    assert!(!w.history0().is_null());
    let wrote = s.wrote();
    has(&wrote, PARKED);
    has(&wrote, "note: Tehas cycle stopped without a pull request");
    has(&wrote, "Question(kind=Park blueprint=7 turn=1)");
    // The question is kept: its mark went on, or it would be taken off the
    // record. Its id is a number in process alone, which the store takes.
    let twin = World::new("st-report-writes");
    twin.work(PID);
    has(
        &twin.report_said(),
        "Question(kind=Park blueprint=7 turn=1)\nmark State(Question)",
    );
    assert_eq!(twin.park()["question"], 4002);
    let q = twin.row(&["question-known", "7", "--id", "4002"]);
    assert_eq!(json!([q["known"], q["answered"]]), json!([true, false]));
}

#[test]
fn a_stop_while_github_does_not_answer_is_reported_with_one_bounded_try_a_call_and_no_status_refresh(
) {
    let mut w = World::new("st-hangs");
    w.env("TEHAS_CYCLE_STOP_GH_WAIT", "8");
    // Each call asks the names of the adapter's hosts up to eight times, and a
    // slow name server takes the whole time of a call. An upstream given as an
    // address has no name to ask, so no call here waits on the network.
    w.env("TEHAS_ADAPTER_UPSTREAM", "https://192.0.2.1");
    w.ended("running", "develop", "feature/x", "");
    w.work(&format!("{PID}\n{TRAPPED}"));
    // The site answers the two reads of the start, and then no call at all.
    let (read, labels) = (
        Op::Blueprints(BlueprintsOp::Blueprint),
        Op::Tickets(TicketsOp::Ticket),
    );
    let (landed, told) = (
        Op::Tickets(TicketsOp::Several),
        Op::Blueprints(BlueprintsOp::Comments),
    );
    let gate = Gate::new();
    let held = Fault::Held(gate);
    let mark = Op::Tickets(TicketsOp::Mark);
    let s = w.stand_on(&running(), |f| {
        let f = f.on(read, held).after(1).on(labels, held).after(1);
        [CHANGES, UNMARK, mark, TOLD, landed, told]
            .into_iter()
            .fold(f, |f, op| f.on(op, held))
    });
    // A call that no bound cuts is let go past the ceiling below, so it fails
    // the case rather than hang it.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(120));
        gate.open();
    });
    let (r, took) = signalled(&w, "TERM", work_ready(&w), || {});
    assert_eq!(r.rc, 0, "{}", r.out);
    // Each of five calls has the eight seconds, the one begun and two of
    // grace: 55 s. With the setting thrown away its default makes them 115 s.
    // The ceiling is between, and leaves a loaded machine its time.
    assert!(took <= Duration::from_secs(90), "{took:?}");
    assert_eq!(w.calls("fake-status"), "");
    // One try of each call after the stop, in this order, and no other call
    // made: the list of pull requests, the label put on and the read that
    // would tell, the note and the read that would tell. A call's time counts
    // from before its handles are made, so on a loaded machine it can be up
    // before the call leaves. What the site was asked says which left, and for
    // each that did not the output has to say so.
    let ops = s.ops();
    let reached = |op: Op| ops.contains(&op);
    let mut asked = vec![read, labels];
    asked.extend(
        [CHANGES, mark, landed, TOLD, told]
            .into_iter()
            .filter(|op| reached(*op)),
    );
    assert_eq!(ops, asked, "{}", r.out);
    let said = |line: &str| r.out.matches(line).count();
    // The list is unread, whether the site was asked it or not.
    let unread = "WARN: the pull requests of feature/x could not be read";
    assert_eq!(said(unread), 1, "{ops:?}\n{}", r.out);
    // A write cut at its bound is one that the site may have taken and no read
    // could settle: the read that would tell hangs too, or never left. A write
    // that never left is said as one that failed, and only so, and nothing is
    // read for it.
    let label = "WARN: label change on #7 failed: off State(Running), on State(NeedsPerson)";
    let note = "WARN: comment on #7 failed";
    for (write, read_back, failed) in [(mark, landed, label), (TOLD, told, note)] {
        assert_eq!(
            said(failed),
            usize::from(!reached(write)),
            "{write:?}: {ops:?}\n{}",
            r.out
        );
        assert!(reached(write) || !reached(read_back), "{ops:?}\n{}", r.out);
    }
    let writes = [mark, TOLD].into_iter().filter(|op| reached(*op)).count();
    assert_eq!(
        said("WARN: a write on #7 may have been made"),
        writes,
        "{ops:?}\n{}",
        r.out
    );
    assert_eq!(said("no read could tell"), writes, "{ops:?}\n{}", r.out);
}

#[test]
fn a_cycle_that_was_not_stopped_still_refreshes_the_status_and_tries_three_times() {
    let mut w = World::new("st-notstopped");
    let s = w.stand_on(&running(), |f| {
        f.on(UNMARK, Fault::Refused(Refusal::Invalid))
    });
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-status").lines().count(), 1);
    assert_eq!(count_lines(&s.sent(), "unmark State(Running)"), 3);
}

#[test]
fn a_run_that_ended_as_st_is_not_said_to_wait_for_a_merge_though_a_pull_request_is_open() {
    for st in ["failed", "aborted", "unknown", "running"] {
        let (_w, s, r) = ended_on("st-not-merge", (st, "review"), |f| f);
        assert_eq!(r.rc, 0, "{st}");
        let said = s.wrote();
        lacks(&said, "State(AwaitingMerge)");
        has(&said, PARKED);
        has(
            &said,
            "Its branch has an open pull request: https://fake.test/acme/widget/c/9",
        );
        has(
            &said,
            &format!("Tehas cycle stopped with pull request #9 open: status `{st}`"),
        );
        lacks(&said, "without a pull request");
    }
}

#[test]
fn a_stop_at_commit_pr_with_its_draft_pull_request_open_names_it_as_a_draft() {
    use tehas_ports::{Actor, Body, Branch, Caller, Scope, Site};
    let mut w = World::new("st-draft");
    w.ended("running", "commit-pr", "feature/x", "");
    let world = running().change(66, "feature/y", |c| c.body("Fixes #7"));
    world.push("feature/x", "work", "tehas-bot");
    let site = tehas_ports::fake::FakeSite::new(&world);
    let draft = tehas_ports::NewChange {
        head: Branch::new("feature/x").unwrap(),
        base: Branch::new("main").unwrap(),
        title: "A draft".to_string(),
        body: Body::Text("Fixes #7".to_string()),
        draft: true,
        closes: vec![],
    };
    let opened = site
        .code_host_writes(&Actor::Ours(Scope::Full), Caller::new("bot"))
        .unwrap()
        .open_change(&draft)
        .expect("the draft opens");
    assert_eq!(opened.id.get(), 67);
    // Before the bot's draft stand its own change of another branch and
    // another account's of this one: neither is the cycle's.
    let world = world.change(65, "feature/x", |c| c.author("mallory").body("Fixes #7"));
    let s = w.stand_on(&world, |f| f);
    let r = w.run7();
    assert_eq!(r.rc, 0);
    let said = s.wrote();
    has(&said, "Tehas cycle stopped with pull request #67 open (draft): status `running`, last step `commit-pr`");
    has(&said, PARKED);
    lacks(&said, "without a pull request");
    lacks(&said, "c/65");
    lacks(&said, "c/66");

    // The list is asked in every state: one that ended while the cycle ran is
    // found as the open one is.
    let at = At::new(tehas_core::time::now() + 1200);
    let merged = ChangeState::Merged {
        at,
        by: None,
        commit: None,
    };
    for (state, word) in [
        (merged, "was merged while the cycle ran"),
        (
            ChangeState::Closed { at },
            "was closed without being merged",
        ),
    ] {
        let mut w = World::new("st-draft-ended");
        w.ended("running", "commit-pr", "feature/x", "");
        let world = running()
            .on_clock(Clock::new(at))
            .change(67, "feature/x", |c| c.body("Fixes #7").state(state));
        let s = w.stand_on(&world, |f| f);
        assert_eq!(w.run7().rc, 0);
        has(
            &s.wrote(),
            &format!("its pull request https://fake.test/acme/widget/c/67 {word}"),
        );
    }
}

#[test]
fn a_stop_at_commit_pr_with_no_pull_request_says_it_has_none() {
    let mut w = World::new("st-nopr");
    w.ended("running", "commit-pr", "feature/x", "");
    let s = w.stand_on(&running(), |f| f);
    assert_eq!(w.run7().rc, 0);
    let said = s.wrote();
    has(
        &said,
        "Tehas cycle stopped without a pull request: status `running`, last step `commit-pr`",
    );
    lacks(&said, "open pull request");
}

#[test]
fn a_comment_that_github_refuses_once_is_posted_on_the_second_try() {
    let (w, s, r) = ended_on("st-comment-once", HANDOFF, |f| {
        f.on(TOLD, Fault::Refused(Refusal::Invalid)).times(1)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(ended_at(&w));
    assert_eq!(count_lines(&s.sent(), NOTE), 2);
    assert_eq!(count_lines(&s.wrote(), NOTE), 1);
    has(&s.wrote(), "Pull request waiting for a human");
}

#[test]
fn after_three_refusals_the_comment_is_said_once_and_the_cycle_still_ends_its_record() {
    let (w, s, r) = ended_on("st-comment-three", HANDOFF, |f| {
        f.on(TOLD, Fault::Refused(Refusal::Invalid))
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(ended_at(&w));
    assert_eq!(count_lines(&s.sent(), NOTE), 3);
    assert_eq!(count_lines(&s.wrote(), NOTE), 0);
    // Said once, after the three tries.
    assert_eq!(r.out.matches("WARN: comment on #7 failed").count(), 1);
}

#[test]
fn a_comment_github_answered_with_a_5xx_that_no_read_settles_is_not_posted_again() {
    let (w, s, r) = ended_on("st-5xx-unsettled", HANDOFF, |f| {
        f.on(TOLD, Fault::Server { applied: true })
            .on(Op::Blueprints(BlueprintsOp::Comments), Fault::Unreachable)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(ended_at(&w));
    assert_eq!(count_lines(&s.sent(), NOTE), 1);
    assert_eq!(journal_open(&w), json!([["comment-post", "unknown"]]));
    has(&r.out, "may have been made");
}

#[test]
fn a_list_of_pull_requests_that_github_refuses_once_is_asked_for_again() {
    let (_w, s, _) = ended_on("st-list-once", HANDOFF, |f| {
        f.on(CHANGES, Fault::Unreachable).times(1)
    });
    // The list that was refused, the list again, and the cycle's own pull
    // request by its number: each once, and nothing is asked a time more.
    assert_eq!(s.count(CHANGES), 3);
    has(
        &s.wrote(),
        "mark State(AwaitingMerge)\nunmark State(Running)",
    );
}

#[test]
fn after_three_refusals_the_cycle_is_parked_as_one_whose_pull_request_could_not_be_looked_up() {
    let (_w, s, r) = ended_on("st-list-three", HANDOFF, |f| {
        f.on(CHANGES, Fault::Unreachable)
    });
    assert_eq!(s.count(CHANGES), 3);
    has(
        &r.out,
        "WARN: the pull requests of feature/x could not be read",
    );
    let said = s.wrote();
    has(&said, PARKED);
    has(&said, "its pull request could not be looked up: the adapter did not list the pull requests of the branch `feature/x`");
    lacks(&said, "stopped without a pull request");
    lacks(&said, "State(AwaitingMerge)");
}

// The two cases after it go on from where the one above left the host.
#[test]
fn the_branch_whose_pull_request_could_not_be_looked_up_stays_on_record() {
    let (w, _s, _) = ended_on("st-branch-kept", HANDOFF, |f| {
        f.on(CHANGES, Fault::Unreachable)
    });
    assert_eq!(branch(&w).as_deref(), Some("feature/x"));
}

#[test]
fn the_branch_is_on_record_with_every_end_and_an_earlier_cycles_is_not_the_next_ones() {
    let (mut w, _s, _) = ended_on("st-branch-each", HANDOFF, |f| {
        f.on(CHANGES, Fault::Unreachable)
    });
    w.ended("handoff", "commit-pr", "feature/y", "");
    let s = w.stand_on(&changed("feature/y"), |f| f);
    w.run7();
    assert_eq!((w.attempt(), branch(&w).as_deref()), (2, Some("feature/y")));
    has(&s.wrote(), "Pull request waiting for a human");
    fs::remove_file(w.fx.join("result.json")).unwrap();
    w.run7();
    assert_eq!((w.attempt(), branch(&w)), (3, None));
}

#[test]
fn a_branch_name_the_container_wrote_is_reduced_before_it_is_recorded() {
    let mut w = World::new("st-branch-reduced");
    w.ended("handoff", "commit-pr", "feature/x`;@y$z", "");
    let s = w.stand_on(&running(), |f| f.on(CHANGES, Fault::Unreachable));
    w.run7();
    assert_eq!(branch(&w).as_deref(), Some("feature/xyz"));
    has(&s.wrote(), "the branch `feature/xyz`");
}

#[test]
fn a_cycle_that_parks_takes_the_build_output_of_its_kept_workspace_as_it_ends() {
    let mut w = World::new("st-clean");
    w.ended("failed", "develop", "", "");
    let _s = w.stand_on(&running(), |f| f);
    w.run7();
    has(
        &w.calls("fake-console"),
        &format!("clean ended {} target node_modules", w.workdir().display()),
    );
}

#[test]
fn and_a_failure_to_do_so_is_a_warning() {
    let mut w = World::new("st-clean-fails");
    w.ended("failed", "develop", "", "");
    w.stub("fake-console", "exit 1");
    let _s = w.stand_on(&running(), |f| f);
    let r = w.run7();
    has(&r.out, "was not removed");
}

// --- The adapter host gone as a cycle ends -------------------------------------

/// How the adapter host fails a caller once it is gone.
#[derive(Clone, Copy, PartialEq)]
enum Gone {
    /// It is down: every connection ends.
    Down,
    /// It takes what it is sent and answers nothing.
    Silent,
}

/// The cycle's socket in `dir`, passed on to the one in `host` until the file
/// `gone` is there, and from then on as `how` says.
fn host_until(gone: std::path::PathBuf, how: Gone, host: &std::path::Path, dir: &std::path::Path) {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    let name = tehas_adapter_api::sockets::Socket::Cycle.name();
    let (listener, host) = (UnixListener::bind(dir.join(name)).unwrap(), host.join(name));
    std::thread::spawn(move || {
        for mut caller in listener.incoming().flatten() {
            let Ok(mut served) = UnixStream::connect(&host) else {
                return;
            };
            let (mut back, mut answers) =
                (caller.try_clone().unwrap(), served.try_clone().unwrap());
            std::thread::spawn(move || std::io::copy(&mut answers, &mut back));
            let gone = gone.clone();
            std::thread::spawn(move || {
                let mut bytes = [0; 65536];
                while let Ok(n @ 1..) = caller.read(&mut bytes) {
                    match gone.exists().then_some(how) {
                        None if served.write_all(&bytes[..n]).is_ok() => {}
                        Some(Gone::Silent) => {}
                        _ => break,
                    }
                }
                let _ = caller.shutdown(std::net::Shutdown::Both);
                let _ = served.shutdown(std::net::Shutdown::Both);
            });
        }
    });
}

/// A cycle of #7 that ends as `w` says, by `signal` when one is given, the
/// adapter host gone since its runner ran. The site took nothing of its end.
fn untold(w: &mut World, signal: Option<&str>, how: Gone) -> Run {
    let s = w.stand_on(&changed("feature/x"), |f| f);
    // The socket in a short folder whatever TMPDIR names: under a long one
    // the law's own folder leaves no room for its path.
    let (gone, dir) = (w.t().join("calls/gone"), TestDir::short());
    host_until(gone.clone(), how, s.dir(), &dir);
    w.env(
        tehas_adapter_api::operator::SOCK_DIR,
        &dir.to_string_lossy(),
    );
    let rest = if signal.is_some() { TRAPPED } else { "" };
    w.work(&format!(
        "{PID}\necho 4 >\"$T_CYCLES/7.oom\"\n: >'{}'\n{rest}",
        gone.display()
    ));
    let r = match signal {
        Some(signal) => signalled(w, signal, work_ready(w), || {}).0,
        None => w.run7(),
    };
    assert!(
        s.count(Op::Blueprints(BlueprintsOp::Blueprint)) > 0,
        "{}",
        r.out
    );
    assert_eq!(s.wrote(), "", "{}", r.out);
    r
}

/// What the store holds of the end: these words of its line of history.
fn kept(w: &World, keys: &[&str]) -> String {
    let h = w.history0();
    json!(keys.iter().map(|k| &h[*k]).collect::<Vec<_>>()).to_string()
}

/// The one line that says the issue was not told.
fn said_untold(r: &Run) {
    assert_eq!(
        r.out.matches("was not told how its cycle ended").count(),
        1,
        "{}",
        r.out
    );
    lacks(&r.out, "label change on");
    lacks(&r.out, "comment on #7 failed");
}

#[test]
fn a_cycle_whose_adapter_host_is_down_as_it_ends_is_on_record_with_its_true_end() {
    let mut w = World::new("st-down");
    w.ended("failed", "develop", "feature/x", "verify-failed:develop");
    let r = untold(&mut w, None, Gone::Down);
    assert_eq!(r.rc, 0, "{}", r.out);
    said_untold(&r);
    assert_eq!(
        kept(&w, &["status", "step", "rc", "cap", "parked"]),
        json!(["failed", "develop", 30, "verify-failed:develop", true]).to_string()
    );
    assert_eq!(w.park()["reason"], "verify-failed:develop");
    assert!(ended_at(&w));
    assert_eq!(w.row(&["cycle-show", "7"])["cycle"]["oom_kills"], 4);
    assert!(!w.state().join("7.oom").exists(), "the note is kept twice");
}

#[test]
fn a_stopped_cycle_whose_adapter_host_is_down_is_on_record_with_its_true_end() {
    let mut w = World::new("st-down-stop");
    w.ended("interrupted", "review", "feature/x", "-");
    let r = untold(&mut w, Some("TERM"), Gone::Down);
    assert_eq!(r.rc, 0, "{}", r.out);
    said_untold(&r);
    assert_eq!(
        kept(&w, &["status", "step", "rc", "signalled", "parked"]),
        json!(["interrupted", "review", 2, true, true]).to_string()
    );
    assert_eq!(w.park()["reason"], "interrupted");
}

/// The first making of the handles takes longer than a stop leaves it: a host
/// that takes the call and answers nothing.
#[test]
fn a_stopped_cycle_whose_handles_are_not_made_in_time_is_on_record_with_its_true_end() {
    let mut w = World::new("st-slow");
    w.env("TEHAS_CYCLE_STOP_GH_WAIT", "1");
    w.ended("interrupted", "review", "feature/x", "-");
    let r = untold(&mut w, Some("TERM"), Gone::Silent);
    assert_eq!(r.rc, 0, "{}", r.out);
    said_untold(&r);
    assert_eq!(
        kept(&w, &["status", "step", "signalled", "parked"]),
        json!(["interrupted", "review", true, true]).to_string()
    );
    assert_eq!(w.park()["reason"], "interrupted");
}

#[test]
fn a_merged_cycle_whose_adapter_host_is_down_is_on_record_as_merged() {
    let mut w = World::new("st-down-merged");
    w.ended("merged", "", "feature/x", "");
    let r = untold(&mut w, None, Gone::Down);
    assert_eq!(r.rc, 0, "{}", r.out);
    said_untold(&r);
    assert_eq!(
        kept(&w, &["status", "rc"]),
        json!(["merged", 0]).to_string()
    );
    let cycle = w.row(&["cycle-show", "7"])["cycle"].clone();
    assert_eq!(cycle["end_reason"], "merged");
}

/// The notes are the only account of an end the store did not take.
#[test]
fn the_notes_of_an_end_the_store_refused_stay() {
    let mut w = World::new("st-down-store");
    w.ended("failed", "develop", "feature/x", "");
    w.store_answers("cycle-end", 1, "refused cycle-end: not now", 0);
    let r = untold(&mut w, None, Gone::Down);
    assert_eq!(r.rc, 70, "{}", r.out);
    has(&r.out, "the end of #7 is not on record");
    assert!(w.state().join("7.oom").exists());
}
