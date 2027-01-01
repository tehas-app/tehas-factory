//! A cycle parked as underspecified or too-large waits for a person: no poll
//! opens a session for it or starts it again. The questions of the site answer
//! from the ports' fake, served as the operator's site; the cycle's record is
//! the store's.

use crate::common;

use common::*;
use sha2::{Digest, Sha256};
use tehas_ports::fake::{BlueprintsOp, Op, TicketsOp};
use tehas_ports::{Act, Actor, At, Caller, Mark, Scope, Site, State};

/// #7 needs a person, carries the question mark, and holds the bot's park
/// comment 4001 with its boxes unticked. Its cycle ended parked at intent-park
/// on alice's approved start.
#[test]
fn a_cycle_parked_for_its_issue_waits_for_a_person_over_later_polls() {
    let body = "Make it good.";
    for reason in ["underspecified", "too-large"] {
        let world = default_world().ticket(7, |t| {
            t.title("Faster search")
                .text(body)
                .mark(Mark::State(State::NeedsPerson))
                .mark(Mark::State(State::Question))
                .note(
                    4001,
                    "tehas-bot",
                    At::new(tehas_core::time::now() - 60),
                    &park_body(&[" ", " "]),
                )
        });
        let w = World::new("refine");
        let s = w.serve(world);
        let sum = format!("{:x}", Sha256::digest(body.as_bytes()));
        w.t_approve(7, "alice", "approved", 1_700_000_001, &["--body-sha", &sum]);
        w.t_started(7, None, &[]);
        let ended = w.sh(&format!(
            "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status parked \
             --cap intent-park --park-reason {reason} --parked"
        ));
        assert_eq!(ended.rc, 0, "the store refused the end: {}", ended.out);
        w.t_park(7, "intent-park", "4001", &[]);
        let park = w.row(&["park-show", "7"]);
        for poll in 1..=3 {
            let r = w.poll();
            assert_eq!(r.rc, 0, "{reason}, poll {poll}: {}", r.out);
            assert_eq!(w.plan_calls(), "", "{reason}, poll {poll}: {}", r.out);
            assert_eq!(w.started(), "", "{reason}, poll {poll}: {}", r.out);
            // It is owed nothing: no poll weighs a start or a session of it.
            assert!(!r.out.contains("#7"), "{reason}, poll {poll}: {}", r.out);
        }
        assert_eq!(w.row(&["park-show", "7"]), park, "{reason}");
        // The polls read the issue and its question, and wrote nothing.
        no_gh_ran(&w);
        for op in [
            Op::Tickets(TicketsOp::History),
            Op::Blueprints(BlueprintsOp::Comments),
        ] {
            assert!(
                s.calls(op) >= 1,
                "{reason}: {op:?} not read: {:?}",
                s.asked()
            );
        }
        assert_eq!(s.writes(), [], "{reason}: {:?}", s.asked());
    }
}

/// What approves issue 7 beside `tehas:refine`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    Ready,
    Blocked,
    Host,
}

/// An approved issue that carries `tehas:refine`: no poll starts it, it is
/// told once why and what to do, also after a person wrote on it and put the
/// label on again, and its label and approval stay. It starts at the first
/// poll after a person took the label off.
#[test]
fn an_approved_issue_with_tehas_refine_is_told_once_and_starts_once_the_label_is_off() {
    for by in [By::Ready, By::Blocked, By::Host] {
        let site = default_world();
        let refine = Mark::Act(Act::Refine);
        let (act, pin) = match by {
            By::Blocked => (Act::Block, "LA_act_block"),
            _ => (Act::Approve, READY_PIN),
        };
        let approval = Mark::Act(act);
        site.board_id(&approval, pin);
        let now = tehas_core::time::now();
        let approved = credited_mark(&site, approval.clone(), "alice", now - 600, pin);
        let asked = credited_mark(&site, refine.clone(), "alice", now - 700, "LA_act_refine");
        let blocker = format!("{}12 -->", tehas_core::label_pins::BLOCKED_BY);
        let site = site
            .ticket(7, |t| {
                let t = t.title("Seven").text(WORDS).seeded(asked);
                let t = t.mark(refine.clone());
                match by {
                    By::Ready => t.mark(approval.clone()).seeded(approved),
                    By::Blocked => (t.mark(approval.clone()).seeded(approved)).note(
                        70,
                        "alice",
                        At::new(now - 590),
                        &blocker,
                    ),
                    By::Host => t,
                }
            })
            // The label stands among those a poll reads by an issue with it.
            .ticket(12, |t| {
                t.title("Twelve")
                    .mark(approval.clone())
                    .closed(tehas_ports::CloseReason::Done)
            });
        let (w, _served) = served_world(&site, "refine-held", 1);
        pins_saved(
            &w,
            &[(READY_MARK, READY_PIN), ("tehas:blocked", "LA_act_block")],
        );
        if by == By::Host {
            w.t_approve(7, "host", "host", now - 500, &["--body-form", "raw"]);
        }
        let told = || {
            let said = said_of(&site, 7);
            let line = "`tehas:refine` starts nothing. To plan this issue, an account named in `TEHAS_ALLOWED_LABELERS` applies `tehas:plan`. If it is too large for one cycle, split it into smaller issues.";
            said.iter().filter(|b| b.contains(line)).count()
        };
        for poll in 1..=3 {
            let r = w.poll();
            assert_eq!(r.rc, 0, "{by:?}, poll {poll}: {}", r.out);
            assert_eq!(w.started(), "", "{by:?}, poll {poll}: {}", r.out);
            assert_eq!(w.plan_calls(), "", "{by:?}, poll {poll}: {}", r.out);
            has(&r.out, "skip #7: it carries tehas:refine, so until a person takes the label off no cycle starts on it by tehas:ready, tehas:blocked or tehas start, or again after an outage");
            assert_eq!(told(), 1, "{by:?}, poll {poll}: {}", r.out);
            let again = credited_mark(
                &site,
                refine.clone(),
                "alice",
                now - 90 + poll,
                "LA_act_refine",
            );
            let words = format!("Still there, {poll}.");
            site.clone().ticket(7, |t| {
                (t.seeded(again)).note(80 + poll as u64, "alice", At::new(now - 80 + poll), &words)
            });
        }
        assert!(!w.off(7, refine.clone()), "{by:?}");
        assert!(!w.off(7, approval.clone()), "{by:?}");
        tehas_ports::fake::FakeSite::new(&site)
            .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap()
            .unmark(&site.key(7), &refine)
            .unwrap();
        let r = w.poll();
        assert_eq!(w.started(), "7 ", "{by:?}: {}", r.out);
        assert_eq!(told(), 1, "{by:?}: {}", r.out);
    }
}

/// The two labels that nothing sets: an open and a closed issue with them keep
/// them, and a poll says and starts nothing there.
#[test]
fn tehas_refined_and_tehas_replaced_stay_on_an_issue_and_start_nothing() {
    let marks = [Mark::State(State::Refined), Mark::State(State::Replaced)];
    let site = default_world()
        .ticket(7, |t| {
            marks
                .iter()
                .fold(t.title("Seven").text("Words."), |t, m| t.mark(m.clone()))
        })
        .ticket(8, |t| {
            let t = t
                .title("Eight")
                .closed(tehas_ports::CloseReason::NotPlanned);
            marks.iter().fold(t, |t, m| t.mark(m.clone()))
        });
    let (w, _served) = served_world(&site, "refine-old", 1);
    for poll in 1..=2 {
        let r = w.poll();
        assert_eq!(r.rc, 0, "poll {poll}: {}", r.out);
        assert_eq!(
            (w.started(), w.plan_calls()),
            (String::new(), String::new())
        );
        for n in [7, 8] {
            assert_eq!(w.writes_of(n), [], "poll {poll}: {}", r.out);
        }
    }
}

/// An answer given on the host whose turn failed is in the comment that ends
/// the session, whether the failure is on the issue already or not. One that a
/// finished turn used is not.
#[test]
fn an_answer_whose_turn_failed_is_in_the_end_of_the_session() {
    for (failed, pending) in [(true, true), (true, false), (false, false)] {
        let site = default_world().ticket(7, |t| {
            let t = t.title("Seven").text("Words.");
            t.mark(Mark::State(State::Question))
        });
        let (w, _served) = served_world(&site, "refine-answer", 1);
        let mut row = serde_json::json!({"turns": 2, "failed": failed, "pending": pending,
            "options": [], "label": "tehas:refine"});
        if !pending {
            row["comment"] = serde_json::json!(4002);
        }
        w.t_plan(7, row);
        let r = w.poll();
        let said = said_of(&site, 7).concat();
        let times = said.matches("Make it fast.").count();
        assert_eq!(times, usize::from(failed), "{pending}: {}{said}", r.out);
    }
}
