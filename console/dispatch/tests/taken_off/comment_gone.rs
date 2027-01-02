//! A comment approves no start. An issue whose start waited on one as this
//! host was updated starts nothing and is told once that it wants
//! `tehas:ready`; so is one whose parked cycle rests on a comment. A label of
//! an account of the list starts either as it starts any issue, and a cycle
//! that runs goes on.

use super::ids::{author, says, Id};
use super::ids_edit::{edited, renamed};
use super::*;

/// What every such notice says.
const WANTS: &str = "a comment approves no start";

/// Records on `w` when the update found the setting on, `ago` seconds back,
/// with the line still in the instance.
fn updated(w: &World, ago: i64) {
    let at = tehas_core::time::now() - ago;
    std::fs::write(
        Home::new(&w.home).state(Kept::CommentsEnded),
        format!("{at}\n"),
    )
    .unwrap();
    let file = w.t().join("instance/instance.env");
    let mut set = std::fs::read_to_string(&file).unwrap();
    set.push_str("TEHAS_COMMENT_APPROVAL=on\n");
    std::fs::write(&file, set).unwrap();
}

/// Alice's comment `Start #7 on <sum>`, 600 seconds back.
fn approved(world: &Fake) {
    let sum = tehas_dispatch::text::plan_sum_of("Seven", WORDS);
    says(
        world,
        ("alice", Id::Recorded),
        600,
        &format!("Start #7 on {sum}"),
    );
}

fn told(world: &Fake) -> usize {
    let said = said_of(world, 7);
    said.iter().filter(|s| s.contains(WANTS)).count()
}

/// `who` puts `act` on issue 7 or takes it off, at `at`.
fn turned(world: &Fake, at: i64, act: Act, pin: &str, who: &str, on: bool) {
    let mark = Mark::Act(act);
    let mut e = credited_mark(world, mark.clone(), who, at, pin);
    e.event_id = Some(tehas_ports::EventId::new(format!(
        "E-{pin}-{on}-{}",
        said_of(world, 7).len() * 1000 + world.clock().now().secs() as usize
    )));
    if !on {
        e.what = Happened::Unmarked(mark.clone());
    }
    let _ = world.clone().ticket(7, |t| match on {
        true => t.mark(mark).seeded(e),
        false => t.seeded(e),
    });
}

/// What strangers do before the poll `n`: a comment, a copy of alice's
/// line, another text and title, and the labels that ask for a start. A
/// label goes on or off at the time of that poll, after every poll before.
fn disturbs(w: &World, world: &Fake, n: usize) {
    let carol = |id| author(world, "carol", id);
    let at = w.now();
    match n % 6 {
        0 => says(world, ("carol", Id::Recorded), 1, "Any news?"),
        1 => {
            let sum = tehas_dispatch::text::plan_sum_of("Seven", WORDS);
            let line = format!("Start #7 on {sum}");
            says(world, ("carol", Id::Recorded), 1, &line);
            says(world, ("alice", Id::Recorded), 1, &line);
        }
        2 => {
            let text = with_spec(&format!("Words {n}."));
            edited(world, carol(Id::Recorded), 1, &text);
        }
        3 => renamed(world, carol(Id::Recorded), 1),
        4 => turned(world, at, Act::Approve, READY_PIN, "carol", true),
        _ => {
            turned(world, at, Act::Approve, READY_PIN, "carol", false);
            turned(world, at, Act::Approve, READY_PIN, MILL, true);
        }
    }
}

/// Twelve polls and more, a stranger's change before each: nothing starts and
/// no session opens, and the issue has the one notice, `say`, and no other
/// comment of the factory's.
#[track_caller]
fn told_once(case: &str, w: &World, world: &Fake, say: &str, before: usize) {
    let mut out = String::new();
    for n in 0..14 {
        if n > 0 {
            disturbs(w, world, n);
        }
        out += &w.poll().out;
        assert_eq!(w.started(), "", "{case} {n}: {out}");
        assert_eq!(w.plan_calls(), "", "{case} {n}: {out}");
        let said = said_of(world, 7);
        assert_eq!(told(world), 1, "{case} {n}: {said:?} {out}");
        assert_eq!(said.len(), before + 1, "{case} {n}: {said:?} {out}");
    }
    let said = said_of(world, 7);
    let notice = said.iter().find(|s| s.contains(WANTS)).unwrap();
    has(notice, say);
    has(notice, &format!("applies `{READY}`"));
}

/// Alice's own label starts issue 7 as it starts any other. She puts it on at
/// the time of the next poll, after what every poll before it took off.
#[track_caller]
fn starts_by_label(case: &str, w: &World, world: &Fake) {
    turned(world, w.now(), Act::Approve, READY_PIN, "alice", true);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{case}: {out}");
}

/// Issue 7 with alice's comment and the label of `who` under it, on a host with
/// room and on one with none.
#[track_caller]
fn waits_and_is_told_once(who: &'static str) {
    for room in [true, false] {
        let case = format!("{who} {room}");
        let world = site(From::Label, &[], &[(who, 700, true)]);
        approved(&world);
        let (w, _served) = host(&world, From::Label);
        updated(&w, 300);
        if !room {
            w.limit(0, true, "", "industry: nothing waiting");
        }
        told_once(&case, &w, &world, "Tehas starts nothing on this issue", 0);
        if !room {
            std::fs::remove_file(w.limit_file()).unwrap();
        }
        starts_by_label(&case, &w, &world);
    }
}

// One test for each account: every case polls some fifteen times.
#[test]
fn an_issue_the_millwright_labelled_is_told_once_what_it_wants() {
    waits_and_is_told_once(MILL);
}

#[test]
fn an_issue_a_stranger_labelled_is_told_once_what_it_wants() {
    waits_and_is_told_once("carol");
}

#[test]
fn an_issue_the_factory_labelled_is_told_once_what_it_wants() {
    waits_and_is_told_once(FACTORY);
}

/// So is one that carries `tehas:blocked`, its blocker closed.
#[test]
fn a_blocked_issue_that_waits_on_a_comment_is_told_once_what_it_wants() {
    let world = site_with(&[Mark::Act(Act::Block)], From::Label, &[], &[]);
    let now = tehas_core::time::now();
    let held = credited_mark(&world, Mark::Act(Act::Block), MILL, now - 700, BLOCKED_PIN);
    let marker = format!("<!-- {BLOCKED} by=12 -->");
    let world = world
        .ticket(7, |t| t.seeded(held))
        .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)))
        .ticket(12, |t| {
            t.title("Twelve").closed(tehas_ports::CloseReason::Done)
        });
    says(&world, ("alice", Id::Recorded), 650, &marker);
    approved(&world);
    let (w, _served) = host(&world, From::Label);
    pins_saved(&w, &[(READY, READY_PIN), (BLOCKED, BLOCKED_PIN)]);
    updated(&w, 300);
    told_once("blocked", &w, &world, "Tehas starts nothing", 0);
}

/// A label put on after the update, and one on a host whose record names no
/// time or that has none, is answered as a stranger's label is on any host,
/// with no word of a comment.
#[test]
fn an_issue_that_waits_on_no_comment_is_told_of_none() {
    for (record, ago) in [(Some("none\n"), 700), (None, 700), (Some("time"), 100)] {
        let world = site(From::Label, &[], &[("carol", ago, true)]);
        approved(&world);
        let (w, _served) = host(&world, From::Label);
        let file = Home::new(&w.home).state(Kept::CommentsEnded);
        match record {
            Some("time") => updated(&w, 300),
            Some(text) => std::fs::write(&file, text).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        let out = w.poll().out + &w.poll().out;
        assert_eq!(w.started(), "", "{record:?} {ago}: {out}");
        assert_eq!(told(&world), 0, "{record:?} {ago}: {out}");
        let said = said_of(&world, 7);
        assert_eq!(said.len(), 1, "{record:?} {ago}: {said:?} {out}");
        has(&said[0], &format!("Tehas took `{READY}` off this issue"));
        starts_by_label(&format!("{record:?} {ago}"), &w, &world);
    }
}

/// An issue under a label of the list, and a part of an epic that alice
/// approved, start on a host that was updated as on any other: nobody is told
/// anything of a comment.
#[test]
fn a_label_or_an_epic_starts_an_issue_on_an_updated_host() {
    for (from, epic, who) in [
        (From::Label, &[][..], "alice"),
        (From::Epic, &[600][..], MILL),
    ] {
        let world = site(from, epic, &[(who, 500, true)]);
        approved(&world);
        let (w, _served) = host(&world, from);
        updated(&w, 300);
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{from:?}: {out}");
        assert_eq!(told(&world), 0, "{from:?}: {out}");
    }
}

/// The notice names a hold comment that stands on the issue, for the label it
/// asks for lifts it, and says none where there is none. Where the comments
/// could not be read it says that there may be one.
#[test]
fn the_notice_names_a_hold_comment_that_the_label_would_lift() {
    let holds = "A hold comment on this issue holds it as well, and the same label lifts that hold: read the comment first.";
    let may = "If a hold comment holds this issue too, the same label lifts that hold: look for one first.";
    for (held, unread, want) in [(true, false, holds), (false, false, ""), (true, true, may)] {
        for room in [true, false] {
            let world = site(From::Label, &[], &[(MILL, 700, true)]);
            approved(&world);
            if held {
                says(&world, ("alice", Id::Recorded), 400, HOLD);
            }
            if unread {
                world.fail_comments(7);
            }
            let (w, _served) = host(&world, From::Label);
            updated(&w, 300);
            if !room {
                w.limit(0, true, "", "industry: nothing waiting");
            }
            let out = w.poll().out + &w.poll().out;
            let case = format!("{held} {unread} {room}: {out}");
            assert_eq!(w.started(), "", "{case}");
            assert_eq!(told(&world), 1, "{case}");
            let said = said_of(&world, 7);
            let notice = said.iter().find(|s| s.contains(WANTS)).unwrap();
            for words in [holds, may] {
                assert_eq!(notice.contains(words), words == want, "{case} {notice}");
            }
        }
    }
}

/// The stranger's label comes off with no word at the poll after the notice.
/// Where alice does what the notice says while that poll runs, after it read the
/// label's history, hers stays, and the next poll starts the issue by it.
#[test]
fn a_label_put_on_while_the_poll_runs_does_not_come_off_with_the_old_one() {
    use std::sync::Arc;
    use tehas_ports::fake::{FakeSite, Faulty, Op, TicketsOp};
    let marks = Op::Tickets(TicketsOp::Marks);
    let ready = Mark::Act(Act::Approve);
    let polled = |at: Option<u32>| {
        let world = site(From::Label, &[], &[("carol", 700, true)]);
        approved(&world);
        let mut site = Faulty::new(FakeSite::new(&world));
        if let Some(at) = at {
            site = site.when(marks, at, |w| {
                let now = tehas_core::time::now();
                turned(w, now, Act::Approve, READY_PIN, "alice", true)
            });
        }
        let site = Arc::new(site);
        let (w, served) = host_on(
            Arc::new(CleanIds::new(site.clone())),
            &world,
            &[From::Label],
        );
        updated(&w, 300);
        let first = w.poll().out;
        assert_eq!(told(&world), 1, "{first}");
        assert!(!w.off(7, ready.clone()), "{first}");
        let second = w.poll().out;
        assert_eq!(w.started(), "", "{second}");
        (w, served, site.calls(marks), second)
    };
    // The last read of the marks comes after the histories.
    let (w, _served, last, out) = polled(None);
    assert!(w.off(7, ready.clone()), "{out}");
    let (w, _served, _, out) = polled(Some(last));
    assert!(!w.off(7, ready), "{out}");
    has(&out, "is not the one this poll decided on, so it stays");
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// `tehas start` starts one that was told, with the stranger's label on it.
#[test]
fn tehas_start_starts_an_issue_that_was_told() {
    let world = site(From::Label, &[], &[("carol", 700, true)]);
    approved(&world);
    let (w, _served) = host(&world, From::Label);
    updated(&w, 300);
    let out = w.poll().out;
    assert_eq!(told(&world), 1, "{out}");
    assert_eq!(w.started(), "", "{out}");
    let now = tehas_core::time::now();
    w.t_approve(7, "host", "host", now, &["--body-form", "raw"]);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// The cycle parked by an outage whose approval is a comment: the retry it is
/// owed is spent, nothing starts, and the issue is told once.
#[test]
fn what_a_park_is_owed_on_a_comment_is_spent_and_said_once() {
    let (w, _served, world) = parked(From::Label, READY, &[], OUTAGE, &[], 0);
    w.by_comment(7);
    updated(&w, 300);
    let before = said_of(&world, 7).len();
    let say = "did not start this issue again after the provider";
    told_once("outage", &w, &world, say, before);
    assert_eq!(spent(&w), 1);
    starts_by_label("outage", &w, &world);
}

/// An issue that waits on a comment and carries `tehas:refine` is told once
/// what that label does, and once what it wants when a person took it off.
/// Neither is said again and neither takes the place of the other.
#[test]
fn an_issue_under_tehas_refine_is_told_of_the_label_and_then_of_the_comment() {
    use tehas_ports::{Actor, Caller, Scope, Site as _};
    let refine = Mark::Act(Act::Refine);
    let world = site(From::Label, &[], &[(MILL, 700, true)]);
    let world = world.ticket(7, |t| t.mark(refine.clone()));
    approved(&world);
    let (w, _served) = host(&world, From::Label);
    updated(&w, 300);
    let of_label = "`tehas:refine` starts nothing.";
    let mut out = String::new();
    for n in 0..4 {
        out += &w.poll().out;
        assert_eq!(w.started(), "", "{n}: {out}");
        let said = said_of(&world, 7);
        assert_eq!(said.len(), 1, "{n}: {said:?} {out}");
        has(&said[0], of_label);
    }
    tehas_ports::fake::FakeSite::new(&world)
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap()
        .unmark(&world.key(7), &refine)
        .unwrap();
    told_once(
        "refine",
        &w,
        &world,
        "Tehas starts nothing on this issue",
        1,
    );
    let said = said_of(&world, 7);
    let of_label = said.iter().filter(|s| s.contains(of_label)).count();
    assert_eq!(of_label, 1, "{said:?}");
}

/// A start on record whose unit ran nothing: `tehas:running` on, the label
/// that asked for it off, the approval unused and no attempt. An earlier cycle
/// of the issue may have ended. No poll starts it. The first one hands it to a
/// person, says once what it wants and leaves no `tehas:running` on it.
#[test]
fn a_start_on_a_comment_whose_unit_ran_nothing_is_handed_over_and_said_once() {
    for earlier in [false, true] {
        let running = [Mark::State(State::Running)];
        let turns = [(MILL, 700, true), (FACTORY, 550, false)];
        let world = site_with(&running, From::Label, &[], &turns);
        approved(&world);
        let (w, _served) = host(&world, From::Label);
        if earlier {
            w.t_ended(7, "alice", "approved", &[]);
        }
        let attempt = w.attempt(7);
        let at = tehas_core::time::now() - 600;
        w.t_approve(
            7,
            "alice",
            "approved",
            at,
            &["--event-id", "LE_2", "--label-id", "LA_1"],
        );
        w.by_comment(7);
        updated(&w, 300);
        let case = format!("earlier {earlier}");
        told_once(&case, &w, &world, "Tehas did not start this issue", 0);
        assert_eq!(w.attempt(7), attempt, "{case}");
        assert!(w.off(7, Mark::State(State::Running)), "{case}");
        assert!(w.on(7, Mark::State(State::NeedsPerson)), "{case}");
        starts_by_label(&case, &w, &world);
    }
}

/// A cycle that runs on a comment goes on: no poll ends it or says a word.
#[test]
fn a_cycle_that_runs_on_a_comment_goes_on() {
    let running = [Mark::State(State::Running)];
    let world = site_with(&running, From::Label, &[], &[(MILL, 700, true)]);
    approved(&world);
    let (w, _served) = host(&world, From::Label);
    let now = tehas_core::time::now();
    w.t_approve(7, "alice", "approved", now - 600, &[]);
    w.t_started(7, Some(now - 500), &[]);
    w.by_comment(7);
    updated(&w, 300);
    w.hold(7);
    let attempt = w.attempt(7);
    for n in 0..12 {
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{n}: {out}");
        assert_eq!(w.attempt(7), attempt, "{n}: {out}");
        assert_eq!(said_of(&world, 7), Vec::<String>::new(), "{n}: {out}");
    }
    w.release();
    let ended = w.sh(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status handoff",
    );
    assert_eq!(ended.rc, 0, "{}", ended.out);
}

/// No program manages this host. A hold comment newer than the epic's approval
/// keeps its part where the update found the setting on, and is no question on
/// another host. Alice's own label asks for none.
#[test]
fn a_hold_comment_counts_on_a_host_that_was_updated_with_the_setting_on() {
    for (on, started) in [(true, ""), (false, "7 ")] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        says(&world, ("alice", Id::Recorded), 400, HOLD);
        let (w, _served) = host(&world, From::Epic);
        if on {
            updated(&w, 50);
        }
        let out = w.poll().out;
        assert_eq!(w.started(), started, "{on}: {out}");
        assert_eq!(told(&world), 0, "{on}: {out}");
        if on {
            starts_by_label("held", &w, &world);
        }
    }
}

/// Where the record is not there, or says neither a time nor `none`, a hold
/// comment counts, and the log says why. With `none` it does not.
#[test]
fn a_hold_comment_counts_where_the_record_does_not_read() {
    for (record, started) in [
        (None, ""),
        (Some(""), ""),
        (Some("17930x\n"), ""),
        (Some("none\n"), "7 "),
    ] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        says(&world, ("alice", Id::Recorded), 400, HOLD);
        let (w, _served) = host(&world, From::Epic);
        let file = Home::new(&w.home).state(Kept::CommentsEnded);
        match record {
            Some(text) => std::fs::write(&file, text).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        let out = w.poll().out;
        assert_eq!(w.started(), started, "{record:?}: {out}");
        let warned = out.contains("holds neither a time nor `none`");
        assert_eq!(warned, started.is_empty(), "{record:?}: {out}");
        if warned {
            starts_by_label(&format!("{record:?}"), &w, &world);
        }
    }
}

/// The notice goes only once its record is made: where that cannot be written
/// no poll says it, and the first that can says it once.
#[test]
fn a_notice_whose_record_cannot_be_written_is_not_said() {
    let world = site(From::Label, &[], &[(MILL, 700, true)]);
    approved(&world);
    let (w, _served) = host(&world, From::Label);
    updated(&w, 300);
    let dir = Home::new(&w.home).state(Kept::Approval);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::write(&dir, "").unwrap();
    for n in 0..3 {
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{n}: {out}");
        assert_eq!(told(&world), 0, "{n}: {out}");
        has(&out, "WARN: could not write");
    }
    std::fs::remove_file(&dir).unwrap();
    told_once(
        "written",
        &w,
        &world,
        "Tehas starts nothing on this issue",
        0,
    );
}

/// A notice that did not go is not on record as told: the next poll says it.
#[test]
fn a_notice_that_did_not_go_is_said_by_the_next_poll() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let world = site(From::Label, &[], &[(MILL, 700, true)]);
    approved(&world);
    let refused = Fault::Refused(tehas_ports::Refusal::Unsupported);
    let site = Faulty::new(FakeSite::new(&world))
        .on(Op::Tickets(TicketsOp::Note), refused)
        .times(1);
    let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(site)));
    let (w, _served) = host_on(site, &world, &[From::Label]);
    updated(&w, 300);
    let out = w.poll().out;
    has(&out, "WARN: comment on #7 failed");
    assert_eq!(told(&world), 0, "{out}");
    told_once("next", &w, &world, "Tehas starts nothing on this issue", 0);
}

/// The same of an approval by `tehas start`.
#[test]
fn a_hold_comment_counts_there_for_a_start_of_the_host_too() {
    for (on, started) in [(true, ""), (false, "7 ")] {
        let world = site(From::Epic, &[], &[(MILL, 700, true)]);
        says(&world, ("alice", Id::Recorded), 400, HOLD);
        let (w, _served) = host(&world, From::Epic);
        if on {
            updated(&w, 50);
        }
        let at = tehas_core::time::now() - 600;
        w.t_approve(7, "host", "host", at, &["--body-form", "raw"]);
        let out = w.poll().out;
        assert_eq!(w.started(), started, "{on}: {out}");
    }
}
