//! A finish that no person asked for, the poll's own and the millwright's
//! `tehas:finish`, begins only while the approval its cycle rests on stands:
//! `tehas:ready` still on the issue or its epic since, and no hold comment.

use super::epic::{close_epic, on_epic};
use super::held::{manage, said_by};
use super::*;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::{Actor, Caller, FinishResult, Marker, Scope, Site as _, Write};

/// A park that is owed nothing.
const STOPPED: (&str, &str) = ("--status handoff --cap step-failed:adversarial", "failed");
const FINISH_PIN: &str = "LA_act_finish";

/// Who begins the finish.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Poll,
    Asked(&'static str),
}

/// What came after the approval, 600 seconds back.
#[derive(Clone, Copy, Debug)]
enum Since {
    Nothing,
    /// The label off the epic.
    Epic(&'static str),
    /// The same with alice's on the epic again.
    Anew,
    /// The label off issue 7.
    Part(&'static str),
    /// alice's hold on that issue.
    Hold(u64),
    /// The comments of that issue are not read.
    Comments(u64),
    /// A removal on the epic at no known time.
    Unread,
    /// The epic does not carry the label that its history has on.
    Bare,
    /// alice took the label off issue 7 this many seconds back.
    PartAt(i64),
    /// Her hold on it, this many seconds back.
    HoldAt(i64),
}

impl Since {
    fn world(self, w: Fake) -> Fake {
        match self {
            Since::Nothing | Since::Part(_) | Since::PartAt(_) => w,
            Since::Epic(who) => on_epic(w, &[(who, 300, false)]),
            Since::Anew => on_epic(w, &[("alice", 300, false), ("alice", 200, true)]),
            Since::Hold(n) => {
                said_by(&w, n, credited(&w, "alice"), 300, &[HOLD]);
                w
            }
            Since::HoldAt(ago) => {
                said_by(&w, 7, credited(&w, "alice"), ago, &[HOLD]);
                w
            }
            Since::Comments(n) => {
                w.fail_comments(n);
                // An earlier poll took it off: an epic is never started.
                on_epic(w, &[(FACTORY, 590, false)])
            }
            Since::Unread => on_epic(w, &[("alice", NO_TIME, false)]),
            Since::Bare => w.ticket(5, |t| t.title(BARE)),
        }
    }
}

/// Issue 7 parked on the approval of epic 5, a finish of it due `by` that one:
/// the host before its poll, and its site.
fn due(by: By, since: Since, closed: bool) -> (World, Served, Fake) {
    due_on(READY, by, since, closed)
}

/// The same with the approval that `root` names: the epic's label, or the
/// host's own.
fn due_on(root: &str, by: By, since: Since, closed: bool) -> (World, Served, Fake) {
    let now = tehas_core::time::now();
    let finish = Mark::Act(Act::Finish);
    let more = |w: Fake| {
        let w = since.world(w);
        let w = if closed { close_epic(w) } else { w };
        w.board_id(&finish, FINISH_PIN);
        let By::Asked(who) = by else {
            return w;
        };
        let ask = common::words::marker("Millwright", &[("issue", "7"), ("action", "finish")]);
        let note = format!("{ask}\nThe site was down.");
        let on = credited_mark(&w, finish.clone(), who, now - 60, FINISH_PIN);
        w.ticket(7, |t| {
            let t = t.note(4100, who, At::new(now - 90), &note);
            t.mark(finish.clone()).seeded(on)
        })
    };
    let off = match since {
        Since::Part(who) => vec![(who, 300, false)],
        Since::PartAt(ago) => vec![("alice", ago, false)],
        _ => vec![],
    };
    let root = (root, None);
    let (w, served, world) = parked_in(From::Epic, root, &[], STOPPED, &off, 0, more);
    manage(&w);
    pins_saved(
        &w,
        &[
            (READY, READY_PIN),
            (tehas_dispatch::finish::LABEL, FINISH_PIN),
        ],
    );
    w.stub("fake-finish", "echo https://github.com/acme/widget/pull/90");
    w.env("TEHAS_FINISH_CMD", "fake-finish");
    if by == By::Poll {
        failed(&w, 7);
    }
    (w, served, world)
}

/// The record of a push of issue `n` that failed a minute ago.
fn failed(w: &World, n: u64) {
    let at = tehas_core::time::now() - 60;
    let failed = serde_json::json!({"issue": n, "attempt": 1, "step": "push", "adapter": true,
        "host": true, "why": "the site failed", "at": at, "tries": [], "stopped": "",
        "said": false});
    let file = w.cycles_dir().join(format!("{n}.end-failed.json"));
    std::fs::write(file, format!("{failed}\n")).unwrap();
}

/// Issue `n` beside 7, parked on the approval that the label event `event`
/// gave, a finish of it due `by` that one.
fn beside(w: &World, world: &Fake, n: u64, by: By, event: &str) {
    let now = tehas_core::time::now();
    let finish = Mark::Act(Act::Finish);
    world.clock().set(At::new(now - 1000));
    let made = world.clone().ticket(n, |t| {
        let t = t.title("Beside").text(WORDS).author("alice");
        t.mark(Mark::State(State::NeedsPerson))
    });
    world.clock().set(At::new(now));
    let part = made.key(n);
    let made = made.ticket(5, |t| t.part(part));
    if let By::Asked(who) = by {
        let words = [("issue", &*n.to_string()), ("action", "finish")];
        let ask = common::words::marker("Millwright", &words);
        let on = credited_mark(world, finish.clone(), who, now - 60, FINISH_PIN);
        let _ = made.ticket(n, |t| {
            let note = format!("{ask}\nThe site was down.");
            let t = t.note(4200 + n, who, At::new(now - 90), &note);
            t.mark(finish).seeded(on)
        });
    }
    let (at, sum, ns) = ((now - 600).to_string(), wsum(), n.to_string());
    let mut row = vec!["approval-record", &*ns, "--at", &at, "--by", "alice"];
    row.extend(["--how", "approved", "--label", READY, "--body-sha", &sum]);
    row.extend(["--event-id", event, "--label-id", "LA_1"]);
    let r = w.store_at(now - 600, &row);
    assert_eq!(r.rc, 0, "{}", r.out);
    w.t_started(n, Some(now - 500), &[]);
    let ended = w.sh(&format!(
        "flock -w 5 \"$T_CYCLES/{n}.lock\" \"$T/store-bin\" cycle-end {n} --attempt 1 {} --parked",
        STOPPED.0
    ));
    assert_eq!(ended.rc, 0, "{}", ended.out);
    if by == By::Poll {
        failed(w, n);
    }
}

/// The issues the host's finish ran for, in order.
fn ran(w: &World) -> Vec<u64> {
    let calls = w.calls("fake-finish");
    let of = |l: &str| l.split(' ').nth(1)?.parse().ok();
    calls.lines().filter_map(of).collect()
}

/// Polls until `done`, and what the last one said. The place of an ask goes by
/// the second of the poll.
fn polls_until(w: &World, done: impl Fn(&World) -> bool) -> String {
    let mut out = String::new();
    for _ in 0..25 {
        out = w.poll().out;
        if done(w) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1100));
    }
    out
}

fn record(w: &World) -> std::path::PathBuf {
    w.cycles_dir().join("7.end-failed.json")
}

/// The results the poll told issue 7.
fn told(w: &World) -> Vec<FinishResult> {
    let writes = w.writes_of(7).into_iter();
    let marks = writes.filter_map(|write| match write {
        Write::TicketNote { markers, .. } => markers.into_iter().next(),
        _ => None,
    });
    marks
        .filter_map(|m| match m {
            Marker::Finish(m) => Some(m.result),
            _ => None,
        })
        .collect()
}

/// An approval that ended begins no finish: the poll's own stops, told once,
/// and the millwright's ask is refused. One that was not read waits, and
/// nothing is told, spent or taken off.
#[test]
fn a_finish_no_person_asked_for_begins_only_while_its_approval_stands() {
    for closed in [false, true] {
        for (since, line) in [
            (Since::Nothing, None),
            (Since::Epic(FACTORY), None),
            (Since::Anew, None),
            (
                Since::Epic("alice"),
                Some("was taken off its epic #5 by 'alice'"),
            ),
            (Since::Part("carol"), Some("was taken off by 'carol'")),
            (Since::Hold(7), Some("a comment by 'alice' holds it since")),
            (
                Since::Hold(5),
                Some("a comment by 'alice' holds its epic #5 since"),
            ),
        ] {
            for by in [By::Poll, By::Asked(MILL)] {
                let (w, _served, _) = due(by, since, closed);
                let out = w.poll().out;
                let case = format!("{by:?} {since:?} {closed}: {out}");
                let ran = w.calls("fake-finish").lines().count();
                assert_eq!(ran, usize::from(line.is_none()), "{case}");
                let result = match (line, by) {
                    (None, _) => FinishResult::Opened,
                    (Some(_), By::Poll) => FinishResult::Stopped,
                    (Some(_), By::Asked(_)) => FinishResult::Refused,
                };
                assert_eq!(told(&w), [result], "{case}");
                if let Some(line) = line {
                    has(&out, line);
                }
                // Said once.
                let _ = w.poll();
                assert_eq!(told(&w).len(), 1, "{case}");
                assert_eq!(w.calls("fake-finish").lines().count(), ran, "{case}");
            }
        }
    }
}

/// The approval of the cycle is a comment, so the poll's own finish stops and
/// the millwright's ask is refused, each told once and with that reason. The
/// ask of a person rests on that person, and runs.
#[test]
fn a_finish_of_a_cycle_that_rests_on_a_comment_begins_by_a_person_alone() {
    for (by, want) in [
        (By::Poll, FinishResult::Stopped),
        (By::Asked(MILL), FinishResult::Refused),
        (By::Asked("alice"), FinishResult::Opened),
    ] {
        let (w, _served, world) = due(by, Since::Nothing, false);
        w.by_comment(7);
        let out = w.poll().out;
        let ran = w.calls("fake-finish").lines().count();
        assert_eq!(
            ran,
            usize::from(want == FinishResult::Opened),
            "{by:?}: {out}"
        );
        assert_eq!(told(&w), [want], "{by:?}: {out}");
        if want != FinishResult::Opened {
            has(
                &said_of(&world, 7).concat(),
                "the approval its cycle rests on is a comment, which lets nothing new begin",
            );
        }
        for _ in 0..12 {
            let _ = w.poll();
            assert_eq!(told(&w).len(), 1, "{by:?}: {out}");
            assert_eq!(w.calls("fake-finish").lines().count(), ran, "{by:?}: {out}");
        }
    }
}

/// The poll's own finish of a push that failed a minute ago, on an issue with an
/// open session that is not one of `tehas:plan`: the end of the session puts the
/// mark on that the finish waits for, and none is made then or later. The
/// comment says so. A person's ask after the end is taken as ever.
#[test]
fn a_finish_that_waited_is_given_up_by_the_end_of_an_open_session() {
    let (w, _served, world) = due(By::Poll, Since::Nothing, false);
    tehas_ports::fake::FakeSite::new(&world)
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap()
        .unmark(&world.key(7), &Mark::State(State::NeedsPerson))
        .unwrap();
    let label = table_mark_name(&Mark::Act(Act::Refine));
    w.t_plan(
        7,
        serde_json::json!({"turns": 1, "options": ["A"], "comment": 4002, "label": label}),
    );
    for poll in 1..=3 {
        let out = w.poll().out;
        assert_eq!(ran(&w), Vec::<u64>::new(), "poll {poll}: {out}");
    }
    assert_eq!(told(&w), Vec::<FinishResult>::new());
    let said = said_of(&world, 7).concat();
    let given_up = said.matches("Tehas does not finish that cycle by itself.");
    assert_eq!(given_up.count(), 1, "{said}");

    let finish = Mark::Act(Act::Finish);
    let now = tehas_core::time::now();
    let on = credited_mark(&world, finish.clone(), "alice", now, FINISH_PIN);
    let ask = common::words::marker("Millwright", &[("issue", "7"), ("action", "finish")]);
    let _ = world.clone().ticket(7, |t| {
        let note = format!("{ask}\nFinish it now.");
        let t = t.note(4300, "alice", At::new(now - 1), &note);
        t.mark(finish).seeded(on)
    });
    let out = polls_until(&w, |w| !ran(w).is_empty());
    assert_eq!(ran(&w), [7], "{out}");
}

/// The approval of `tehas start` has the host's own time, and a removal or a
/// hold has the site's: one after that time stops the finish, and one that the
/// site has before it does not, as on a host whose clock is that far ahead.
/// The epic is not asked.
#[test]
fn a_finish_of_a_cycle_the_host_approved_goes_by_the_host_s_time() {
    for (since, stopped) in [
        (Since::PartAt(590), Some("was taken off by 'alice'")),
        (
            Since::HoldAt(590),
            Some("a comment by 'alice' holds it since"),
        ),
        (Since::PartAt(660), None),
        (Since::HoldAt(660), None),
        (Since::Epic("alice"), None),
    ] {
        for by in [By::Poll, By::Asked(MILL)] {
            let (w, _served, _) = due_on(HOST, by, since, false);
            let out = w.poll().out;
            let case = format!("{by:?} {since:?}: {out}");
            assert_eq!(ran(&w).is_empty(), stopped.is_some(), "{case}");
            if let Some(line) = stopped {
                has(&out, line);
            }
        }
    }
}

/// What was not read leaves the finish as it was, for the next poll.
#[test]
fn a_finish_waits_while_its_approval_was_not_read() {
    for closed in [false, true] {
        for since in [
            Since::Comments(5),
            Since::Comments(7),
            Since::Unread,
            // Of a closed epic this is asked last, after the comments.
            Since::Bare,
        ] {
            for by in [By::Poll, By::Asked(MILL)] {
                let (w, _served, _) = due(by, since, closed);
                let before = std::fs::read(record(&w)).ok();
                let out = w.poll().out;
                let case = format!("{by:?} {since:?} {closed}: {out}");
                assert_eq!(w.calls("fake-finish"), "", "{case}");
                assert!(told(&w).is_empty(), "{case}");
                // The record says what it waits for, with no try counted.
                let left = std::fs::read(record(&w)).ok();
                let read = |b: Option<Vec<u8>>| -> Option<serde_json::Value> {
                    let mut v: serde_json::Value = serde_json::from_slice(&b?).unwrap();
                    v.as_object_mut().unwrap().remove("waits");
                    Some(v)
                };
                assert_eq!(read(left), read(before.clone()), "{case}");
                assert!(!w.off(7, Mark::Act(Act::Finish)), "{case}");
                // An issue whose comments fail is left out of the poll whole.
                let left = out.contains("nothing of it is started, stopped, removed, finished");
                assert!(out.contains("waits: ") || left, "{case}");
            }
        }
    }
}

/// A person who asks for the finish acts now, so an ended approval does not
/// stop it.
#[test]
fn a_finish_a_person_asked_for_asks_no_epic_and_no_hold() {
    for since in [
        Since::Epic("alice"),
        Since::Hold(5),
        Since::Hold(7),
        Since::Unread,
    ] {
        let (w, _served, _) = due(By::Asked("alice"), since, false);
        let out = w.poll().out;
        assert_eq!(
            w.calls("fake-finish").lines().count(),
            1,
            "{since:?}: {out}"
        );
    }
}

/// Asks of the millwright that wait for an epic keep a person's from no poll,
/// and run once the epic can be read again.
#[test]
fn a_person_s_finish_goes_before_the_asks_that_wait() {
    // Among many the round alone would seldom take the person's.
    for many in [3, 20, 20] {
        let (w, _served, world) = due(By::Asked("alice"), Since::Comments(5), false);
        ready_known(&world);
        for n in 10..10 + many {
            beside(&w, &world, n, By::Asked(MILL), "E-epic-600");
        }
        beside(&w, &world, 90, By::Asked("alice"), "E-epic-600");
        let out = w.poll().out;
        assert_eq!(ran(&w), [7, 90], "{many}: {out}");
        if many > 3 {
            continue;
        }
        world.clear_broken_comments();
        let out = polls_until(&w, |w| ran(w).len() == 5);
        let mut all = ran(&w);
        all.sort_unstable();
        assert_eq!(all, [7, 10, 11, 12, 90], "{out}");
    }
}

/// Four finishes that wait keep the fifth from its turn for some polls at most,
/// whether the millwright asked for them or a poll is due to try them.
#[test]
fn finishes_that_wait_keep_no_other_from_its_turn_for_good() {
    for by in [By::Asked(MILL), By::Poll] {
        // An earlier poll took it off: an epic is never started.
        let (w, _served, world) = due(by, Since::Epic(FACTORY), false);
        ready_known(&world);
        for n in [1, 2, 3, 4] {
            beside(&w, &world, n, by, "E-of-an-epic-it-left");
        }
        let out = polls_until(&w, |w| !ran(w).is_empty());
        assert_eq!(ran(&w), [7], "{by:?}: {out}");
    }
}

/// On a host that no program manages the label history of a closed epic is
/// read for a finish that no person asked for, and for no other.
#[test]
fn a_closed_epic_is_read_for_no_ask_of_a_person_or_a_stranger() {
    use tehas_ports::fake::{FakeSite, Faulty, Op, TicketsOp};
    let reads = |by| {
        let (w, _served, world) = due(by, Since::Nothing, true);
        w.env_always("TEHAS_MANAGER_NAME", "");
        let site = Arc::new(Faulty::new(FakeSite::new(&world)));
        let other = Served::temp(Arc::new(CleanIds::new(site.clone()))).unwrap();
        let (sock, dir) = other.env();
        w.env(sock, &dir.to_string_lossy());
        let out = w.poll().out;
        let ran = !ran(&w).is_empty();
        assert_eq!(ran, by != By::Asked("carol"), "{by:?}: {out}");
        site.calls(Op::Tickets(TicketsOp::History))
    };
    let none = reads(By::Asked("carol"));
    assert_eq!(reads(By::Asked("alice")), none);
    assert_eq!(reads(By::Asked(MILL)), none + 1);
    assert_eq!(reads(By::Poll), none + 1);
}

/// A reason edited by an account the site cannot name is nobody's word: the ask
/// waits with its label on, and nothing is told on the issue.
#[test]
fn a_reason_edited_by_an_account_that_is_gone_waits_with_the_label_on() {
    let (w, _served, world) = due(By::Asked("alice"), Since::Nothing, false);
    let note = super::ids_doubt::newest(&world);
    let now = tehas_core::time::now();
    world.set_now(At::new(now - 80));
    world.edit_comment_as(&note.id, note.raw.as_deref().unwrap(), super::ids::gone());
    world.set_now(At::new(now));
    let out = w.poll().out;
    has(&out, "waits: who edited its comment could not be read");
    assert_eq!(ran(&w), Vec::<u64>::new(), "{out}");
    assert!(!w.off(7, Mark::Act(Act::Finish)), "{out}");
    assert!(told(&w).is_empty(), "{out}");
}

/// alice asks for the finish of issue 7 herself, after all that is there.
fn asked_by_alice(world: &Fake) {
    let now = tehas_core::time::now().max(world.clock().now().secs()) + 2;
    world.clock().set(At::new(now));
    let finish = Mark::Act(Act::Finish);
    let ask = common::words::marker("Millwright", &[("issue", "7"), ("action", "finish")]);
    let on = credited_mark(world, finish.clone(), "alice", now, FINISH_PIN);
    let _ = world.clone().ticket(7, |t| {
        let note = format!("{ask}\nIt is her own change.");
        let t = t.note(4300, "alice", At::new(now - 1), &note);
        t.mark(finish.clone()).seeded(on)
    });
}

/// A finish refused for a change that does not count is in the report from the
/// poll that refused it on, though its label came off then: until it is asked
/// for again or the issue is closed.
#[test]
fn a_finish_refused_for_an_account_is_in_the_report_until_it_is_asked_for_again() {
    use super::ids::{author, Id};
    for closed in [false, true] {
        let (w, _served, world) = due(By::Asked(MILL), Since::Nothing, false);
        let by = author(&world, "alice", Id::Another);
        super::ids_edit::edited(&world, by, 300, "Other words.");
        let line = "WARN: #7: an edit of alice is there and does not count";
        for poll in 0..3 {
            let out = w.poll().out;
            assert_eq!(w.calls("fake-finish"), "", "{poll}: {out}");
            assert!(w.off(7, Mark::Act(Act::Finish)), "{poll}: {out}");
            assert_eq!(out.contains(line), poll == 0, "{poll}: {out}");
            let held = super::ids_doubt::held_for_accounts(&w);
            assert_eq!(held.len(), 1, "{poll}: {held:?} {out}");
            has(&held[0].0, "an edit of alice is there and does not count");
            has(&held[0].1, "once that is done, ask for the finish again");
        }
        if closed {
            let _ = world
                .clone()
                .ticket(7, |t| t.closed(tehas_ports::CloseReason::Done));
        } else {
            asked_by_alice(&world);
        }
        let out = w.poll().out;
        assert_eq!(w.calls("fake-finish").is_empty(), closed, "{out}");
        let held = super::ids_doubt::held_for_accounts(&w);
        assert_eq!(held, Vec::new(), "{closed}: {out}");
    }
}

/// Issue 7 with a finish of the millwright's that was refused for an edit that
/// does not count.
fn refused_for_an_edit() -> (World, Served, Fake) {
    use super::ids::{author, Id};
    let (w, served, world) = due(By::Asked(MILL), Since::Nothing, false);
    let by = author(&world, "alice", Id::Another);
    super::ids_edit::edited(&world, by, 300, "Other words.");
    w.poll();
    assert_eq!(super::ids_doubt::held_for_accounts(&w).len(), 1);
    (w, served, world)
}

/// What else does not count on the issue stands before the refused finish in
/// the report, and does not take its place.
#[test]
fn a_refused_finish_stays_in_the_report_beside_another_doubt_of_the_issue() {
    use super::ids::{author, Id};
    let (w, _served, world) = refused_for_an_edit();
    let ready = Mark::Act(Act::Approve);
    let now = tehas_core::time::now();
    let on = credited_mark(&world, ready.clone(), "alice", now - 20, READY_PIN);
    let _ = world.clone().ticket(7, |t| t.mark(ready).seeded(on));
    let by = author(&world, "alice", Id::Another);
    super::ids_edit::edited(&world, by, 10, "More words.");
    for poll in 0..2 {
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{poll}: {out}");
        let held = super::ids_doubt::held_for_accounts(&w);
        assert_eq!(held.len(), 2, "{poll}: {held:?} {out}");
        has(&held[0].1, "apply the label again");
        has(&held[1].1, "once that is done, ask for the finish again");
    }
}

/// A cycle that runs on the issue ends what the report says of a refused
/// finish.
#[test]
fn a_refused_finish_leaves_the_report_once_a_cycle_runs() {
    let (w, _served, world) = refused_for_an_edit();
    let _ = world
        .clone()
        .ticket(7, |t| t.mark(Mark::State(State::Running)));
    let out = w.poll().out;
    let held = super::ids_doubt::held_for_accounts(&w);
    assert_eq!(held, Vec::new(), "{out}");
}
