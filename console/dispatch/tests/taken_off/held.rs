//! Whose hold comment counts, what of an issue it keeps from beginning, and
//! which issues a poll asks for one.

use super::*;
use std::sync::Arc;
use tehas_ports::fake::{FakeSite, Fault, Faulty, IdentityOp, Op};
use tehas_ports::{AccountKind, Standing};

/// `text` on issue `n` by `by`, `ago` seconds back.
pub(super) fn said_by(world: &Fake, n: u64, by: tehas_ports::Account, ago: i64, texts: &[&str]) {
    let now = tehas_core::time::now();
    let clock = world.clock();
    clock.set(At::new(now - ago));
    let _ = world.clone().blueprint(n, |b| {
        (texts.iter()).fold(b, |b, text| b.comment_as(by.clone(), text))
    });
    clock.set(At::new(now));
}

/// A hold comment of alice's on issue 7, `ago` seconds back.
fn held_by_alice(world: &Fake, ago: i64) {
    said_by(world, 7, credited(world, "alice"), ago, &[HOLD]);
}

/// Tells the poll that a program manages the host.
pub(super) fn manage(w: &World) {
    w.env_always("TEHAS_MANAGER_NAME", "industry");
}

/// Issue 7 with the hold comment of carol, who is not on the list and whom
/// the site knows by `standing`, or not at all.
fn by_carol(from: From, standing: Option<Standing>) -> Fake {
    let world = site(from, &[600], &[(MILL, 100, true)]);
    if let Some(standing) = standing {
        add_account(&world, "carol", AccountKind::Person, standing);
    }
    let carol = world.account("carol", tehas_ports::Realm::CodeHost);
    said_by(&world, 7, carol, 400, &[HOLD]);
    world
}

/// The author counts, never the name in the marker: triage rights hold, and
/// less or none does not.
#[test]
fn a_hold_comment_of_an_account_off_the_list_counts_by_its_right() {
    for from in [From::Epic, From::Comment] {
        for (standing, want) in [
            (None, "7 "),
            (Some(Standing::None), "7 "),
            (Some(Standing::Read), "7 "),
            (Some(Standing::Triage), ""),
            (Some(Standing::Write), ""),
            (Some(Standing::Admin), ""),
        ] {
            let (started, out) = managed(&by_carol(from, standing), from);
            assert_eq!(started, want, "{from:?} {standing:?}: {out}");
        }
        let named = "<!-- industry:hold by=carol -->";
        let (started, out) = after_comment(from, "alice", 400, named);
        assert_eq!(started, "", "{from:?}: {out}");
    }
}

/// A right that could not be read is a doubt: the issue waits with its label
/// on, the log says for what and who gets past it, and it names no word of
/// the comment. A listed account's own label gets past it.
#[test]
fn a_right_that_could_not_be_read_keeps_the_issue_waiting() {
    for from in [From::Epic, From::Comment] {
        for fault in [Fault::Forbidden, Fault::Timeout] {
            let world = by_carol(from, Some(Standing::Read));
            let site =
                Faulty::new(FakeSite::new(&world)).on(Op::Identity(IdentityOp::Standing), fault);
            let site = Arc::new(CleanIds::new(Arc::new(site)));
            let (w, _served) = host_on(site, &world, &[from]);
            manage(&w);
            let out = w.poll().out;
            assert_eq!(w.started(), "", "{from:?} {fault:?}: {out}");
            assert!(!w.off(7, Mark::Act(Act::Approve)), "{from:?}: {out}");
            has(&out, "whether that account may hold it could not be read");
            has(&out, "by an account of TEHAS_ALLOWED_LABELERS gets past it");
            lacks(&out, "industry:hold");
            assert_eq!(said_of(&world, 7), Vec::<String>::new(), "{out}");
            let now = tehas_core::time::now();
            let ready = Mark::Act(Act::Approve);
            let anew = credited_mark(&world, ready.clone(), "alice", now - 1, READY_PIN);
            world.ticket(7, |t| t.mark(ready).seeded(anew));
            let out = w.poll().out;
            assert_eq!(w.started(), "7 ", "{from:?} {fault:?}: {out}");
        }
    }
}

/// An author the site does not name whole holds, and nobody is asked.
#[test]
fn a_hold_comment_of_an_author_the_site_does_not_name_counts() {
    for from in [From::Epic, From::Comment] {
        for no_id in [true, false] {
            let world = site(from, &[600], &[(MILL, 100, true)]);
            let mut ghost = credited(&world, "ghost");
            if no_id {
                ghost.id = None;
            } else {
                ghost.kind = AccountKind::Unknown;
            }
            said_by(&world, 7, ghost, 400, &[HOLD]);
            let (started, out) = managed(&world, from);
            assert_eq!(started, "", "{from:?} {no_id}: {out}");
        }
    }
}

/// Epic 5 with parts 10 to 30, all labelled by the millwright. With
/// `blocked`, 30 is what the others wait for.
fn wide(blocked: bool) -> Fake {
    let now = tehas_core::time::now();
    let clock = tehas_ports::fake::Clock::new(At::new(now - 1000));
    let mut world = default_world().on_clock(clock.clone());
    let ready = Mark::Act(Act::Approve);
    world.board_id(&ready, READY_PIN);
    let first = world.key(30);
    for n in 10..=30u64 {
        let e = credited_mark(&world, ready.clone(), MILL, now - 100, READY_PIN);
        let on = tehas_ports::Item::Ticket(first.clone());
        world = world.ticket(n, |t| {
            let t = t.title("Part").text("Words.").author("alice");
            let t = t.mark(ready.clone()).seeded(e);
            if blocked && n < 30 {
                t.blocker(on)
            } else {
                t
            }
        });
    }
    let parts: Vec<_> = (10..=30u64).map(|n| world.key(n)).collect();
    let on = credited_mark(&world, ready, "alice", now - 600, READY_PIN);
    world = world.ticket(5, |t| {
        let t = t.title("Five").text("The epic.").seeded(on);
        parts.into_iter().fold(t, |t, p| t.part(p))
    });
    clock.set(At::new(now));
    // An earlier poll took it off: an epic is never started.
    super::epic::on_epic(world, &[(FACTORY, 590, false)])
}

/// Parts that wait for another one spend none of the poll's reads.
#[test]
fn twenty_parts_that_wait_do_not_keep_the_part_they_wait_for() {
    let world = wide(true);
    for n in 10..30 {
        world.fail_comments(n);
    }
    let (w, _served) = host(&world, From::Epic);
    manage(&w);
    let out = w.poll().out;
    assert_eq!(w.started(), "30 ", "{out}");
    lacks(&out, "for a hold");
}

/// Nor do parts that the start order leaves out.
#[test]
fn an_order_that_names_the_twenty_first_part_alone_starts_it() {
    let (w, _served) = host(&wide(false), From::Epic);
    manage(&w);
    w.store_ok(&["order-set", "--issues", "30", "--only"]);
    let out = w.poll().out;
    assert_eq!(w.started(), "30 ", "{out}");
}

/// Twenty parts whose comments cannot be read whole keep the others from no
/// start for good: each poll gives half of its reads to a place of its own.
#[test]
fn a_flood_of_comments_on_twenty_parts_does_not_stop_the_twenty_first() {
    let world = wide(false);
    let carol = credited(&world, "carol");
    let flood = vec!["Words."; tehas_ports::ALL_MAX.get() as usize + 1];
    for n in 10..30 {
        said_by(&world, n, carol.clone(), 400, &flood);
    }
    let (w, _served) = host(&world, From::Epic);
    manage(&w);
    let mut out = String::new();
    for _ in 0..12 {
        out = w.poll().out;
        if !w.started().is_empty() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(1100));
    }
    assert_eq!(w.started(), "30 ", "{out}");
}

/// With no room for a start no comments are read for a hold.
#[test]
fn a_poll_with_no_room_reads_no_comments_for_a_hold() {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    world.fail_comments(7);
    let (w, _served) = host(&world, From::Epic);
    manage(&w);
    w.hold(9);
    let out = w.poll().out;
    assert_eq!(w.started(), "", "{out}");
    lacks(&out, "could not be read for a hold");
}

/// The millwright's plan label on a part of an approved epic opens no
/// planning session while a hold newer than the approval stands.
#[test]
fn a_hold_comment_keeps_the_millwright_s_plan_label_from_a_session() {
    for (ago, held) in [(None, false), (Some(700), false), (Some(400), true)] {
        let world = site_with(&[Mark::Act(Act::Plan)], From::Epic, &[600], &[]);
        let plan = plan_mark(&world);
        let now = tehas_core::time::now();
        let asked = credited_mark(&world, plan, MILL, now - 100, PLAN_PIN);
        let ready = Mark::Act(Act::Approve);
        let world =
            (world.ticket(7, |t| t.seeded(asked))).ticket(8, |t| t.title("Eight").mark(ready));
        if let Some(ago) = ago {
            held_by_alice(&world, ago);
        }
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        let words = tehas_core::label_pins::GRANTING;
        pins_saved(&w, &[(words[0], READY_PIN), (words[1], PLAN_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.plan_calls().contains('7'), !held, "{ago:?}: {out}");
        assert_eq!(out.contains("a comment by 'alice' holds it"), held, "{out}");
    }
}

/// The bot's ready label on a plan with no open points starts the issue on
/// alice's plan label: a hold written since that label keeps it, one older
/// than it does not, and a removal of hers would be no other case.
#[test]
fn a_hold_since_the_plan_label_keeps_a_finished_plan_from_its_start() {
    let plan_word = tehas_core::label_pins::GRANTING[1];
    for (ago, want) in [(None, "7 "), (Some(700), "7 "), (Some(400), "")] {
        let world = site(From::Epic, &[], &[(FACTORY, 100, true)]);
        let now = tehas_core::time::now();
        let plan = plan_mark(&world);
        let asked = credited_mark(&world, plan.clone(), "alice", now - 600, PLAN_PIN);
        let event = asked.event_id.clone().unwrap().as_str().to_string();
        let world = (world.ticket(7, |t| t.seeded(asked))).ticket(8, |t| {
            t.title("Eight")
                .mark(plan)
                .closed(tehas_ports::CloseReason::Done)
        });
        if let Some(ago) = ago {
            held_by_alice(&world, ago);
        }
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        pins_saved(&w, &[(READY, READY_PIN), (plan_word, PLAN_PIN)]);
        let record = Home::new(&w.home).plan_start(7);
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        let sum = plan_sum_of("Seven", "Words.");
        let start = serde_json::json!({"by": "alice", "sum": sum, "event": event});
        std::fs::write(&record, start.to_string()).unwrap();
        let out = w.poll().out;
        assert_eq!(w.started(), want, "{ago:?}: {out}");
        if want.is_empty() {
            has(
                &out,
                "a comment by alice holds it since the plan was asked for",
            );
            assert!(w.off(7, Mark::Act(Act::Approve)), "{out}");
        }
    }
}

/// The retry after an outage and the refine of a park: a hold since the
/// approval spends each with one line, and one that was not read leaves each
/// owed.
#[test]
fn what_a_park_is_owed_starts_nothing_once_a_comment_holds_the_issue() {
    for from in [From::Epic, From::Comment] {
        for park in [OUTAGE, VAGUE] {
            for (ago, goes) in [(Some(700), true), (Some(300), false), (None, false)] {
                let (w, _served, world) = parked(from, READY, &[], park, &[], 0);
                manage(&w);
                match ago {
                    Some(ago) => held_by_alice(&world, ago),
                    None => world.fail_comments(7),
                }
                let out = w.poll().out;
                let ran = w.started() == "7 " || w.plan_calls().contains('7');
                assert_eq!(ran, goes, "{from:?} {} {ago:?}: {out}", park.1);
                let owed = u64::from(ago.is_some());
                assert_eq!(spent(&w), owed, "{from:?} {} {ago:?}: {out}", park.1);
                let said = out.matches("a comment by 'alice' h").count();
                assert_eq!(said, usize::from(ago == Some(300)), "{from:?}: {out}");
            }
        }
    }
}

/// The millwright's reply to a planning question.
#[test]
fn the_millwright_s_reply_runs_no_turn_once_a_comment_holds_the_issue() {
    let refused = "Tehas did not take the millwright's reply as an answer";
    for (by, ago, runs) in [
        (MILL, Some(550), true),
        (MILL, Some(300), false),
        (MILL, None, false),
        ("alice", Some(300), true),
    ] {
        let (w, _served, world) = asking(by, &[]);
        manage(&w);
        add_account(&world, "bob", AccountKind::Person, Standing::Write);
        let bob = world.account("bob", tehas_ports::Realm::CodeHost);
        match ago {
            Some(ago) => said_by(&world, 7, bob, ago, &[HOLD]),
            None => world.fail_comments(7),
        }
        let out = w.poll().out + &w.poll().out;
        assert_eq!(w.plan_calls().contains('7'), runs, "{by} {ago:?}: {out}");
        let said = said_of(&world, 7);
        let told = said.iter().filter(|s| s.contains(refused)).count();
        let once = usize::from(!runs && ago.is_some());
        assert_eq!(told, once, "{by} {ago:?}: {said:?} {out}");
    }
}

/// An approval of the host's waits for the label of an allowed account while
/// any comment holds the issue, older or newer than the approval.
#[test]
fn an_approval_of_the_host_starts_nothing_while_a_comment_holds_the_issue() {
    for ago in [500, 100] {
        let world = site_with(&[], From::Epic, &[600], &[])
            .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)));
        held_by_alice(&world, ago);
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        let now = tehas_core::time::now();
        w.t_approve(7, "host", "host", now - 350, &["--body-form", "raw"]);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{ago}: {out}");
        has(&out, "a comment by 'alice' holds it");
        let ready = Mark::Act(Act::Approve);
        let anew = credited_mark(&world, ready.clone(), "alice", now - 1, READY_PIN);
        world.ticket(7, |t| t.mark(ready).seeded(anew));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{ago}: {out}");
    }
}

/// An approval of the host's counts as waiting until a poll read that a
/// comment holds its issue: a poll with no room reads none. The count is made
/// before the starts of its poll.
#[test]
fn a_held_approval_of_the_host_counts_as_waiting_until_it_was_asked() {
    for (room, held, count) in [(true, true, 0), (false, true, 1), (true, false, 1)] {
        let world = site_with(&[], From::Epic, &[600], &[])
            .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)));
        if held {
            held_by_alice(&world, 500);
        }
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        let now = tehas_core::time::now();
        w.t_approve(7, "host", "host", now - 350, &["--body-form", "raw"]);
        if !room {
            w.hold(9);
        }
        let out = w.poll().out;
        assert_eq!(w.started() == "7 ", room && !held, "{out}");
        assert_eq!(waiting(&w, true), count, "{room} {held}: {out}");
        w.release();
    }
}

/// Past every hold is an allowed account's own label: the host's approval
/// starts on it while the comments cannot be read. Without one it waits, and
/// so it does under the factory's label, the millwright's, a stranger's, one
/// that was taken off again, and one whose history does not read.
#[test]
fn an_approval_of_the_host_asks_for_no_hold_under_an_allowed_account_s_label() {
    let ready = Mark::Act(Act::Approve);
    let cases: [(&[Turn], bool); 7] = [
        (&[], false),
        (&[(FACTORY, 40, true)], false),
        (&[("alice", NO_TIME, true)], false),
        (&[(MILL, 40, true)], false),
        (&[("carol", 40, true)], false),
        (
            &[("alice", 40, true), ("alice", 30, false), (MILL, 20, true)],
            false,
        ),
        (&[("alice", 40, true)], true),
    ];
    for (turns, starts) in cases {
        let carried: &[Mark] = match turns {
            [] => &[],
            _ => std::slice::from_ref(&ready),
        };
        let world = site_with(carried, From::Epic, &[], turns);
        ready_known(&world);
        world.fail_comments(7);
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        let now = tehas_core::time::now();
        w.t_approve(7, "host", "host", now - 50, &["--body-form", "raw"]);
        let out = w.poll().out;
        let want = if starts { "7 " } else { "" };
        assert_eq!(w.started(), want, "{turns:?}: {out}");
        if starts || !turns.is_empty() {
            continue;
        }
        has(&out, "gets past it");
        let anew = credited_mark(&world, ready.clone(), "alice", now - 1, READY_PIN);
        world.ticket(7, |t| t.mark(ready.clone()).seeded(anew));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{out}");
    }
}

/// Issue 30, which the host approved and which carries the millwright's label,
/// starts beside `waiting` labelled issues that a blocker holds, on a host
/// that no program manages. Its comments cannot be read where `unread`.
#[track_caller]
fn starts_beside(waiting: u64, unread: bool) {
    let now = tehas_core::time::now();
    let mut world = default_world().on_clock(tehas_ports::fake::Clock::new(At::new(now)));
    let ready = Mark::Act(Act::Approve);
    world.board_id(&ready, READY_PIN);
    world = world.ticket(40, |t| t.title("Forty").text("Words."));
    let on = tehas_ports::Item::Ticket(world.key(40));
    for n in (10..10 + waiting).chain([30u64]) {
        let who = if n == 30 { MILL } else { "alice" };
        let e = credited_mark(&world, ready.clone(), who, now - 100, READY_PIN);
        let on = on.clone();
        world = world.ticket(n, |t| {
            let t = t.title("Part").text("Words.").author("alice");
            let t = t.mark(ready.clone()).seeded(e);
            if n < 30 {
                t.blocker(on)
            } else {
                t
            }
        });
    }
    if unread {
        world.fail_comments(30);
    }
    let (w, _served) = host(&world, From::Comment);
    w.t_approve(30, "host", "host", now - 50, &["--body-form", "raw"]);
    let out = w.poll().out;
    assert_eq!(w.started(), "30 ", "{waiting} {unread}: {out}");
}

/// The comments the poll did not read for an approval by comment, past its
/// bound, are no doubt about a hold where nothing asks for one.
#[test]
fn comments_past_the_bound_of_the_approvals_keep_no_other_start() {
    starts_beside(19, false);
    starts_beside(20, false);
}

/// Nor is a read of them that failed.
#[test]
fn comments_not_read_for_an_approval_keep_no_other_start() {
    starts_beside(0, true);
}
