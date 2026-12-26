//! A hold comment on an epic holds what rests on the epic's approval: the
//! start of a part, and what tehas does once more of one with no act of a
//! person.

use super::epic::{close_epic, on_epic, session_in, On, Road, With};
use super::held::{manage, said_by};
use super::*;
use std::sync::Arc;
use tehas_ports::fake::{BlueprintsOp, FakeSite, Faulty, Op};
use tehas_ports::{AccountKind, Choice, Standing};

/// alice's hold comment on epic 5, `ago` seconds back.
fn held(world: Fake, ago: i64) -> Fake {
    said_by(&world, 5, credited(&world, "alice"), ago, &[HOLD]);
    world
}

/// What a managed host starts of issue 7, which the millwright labelled as a
/// part of epic 5, `approved` that many seconds back and held `ago`.
fn started(approved: &[i64], turns: &[Turn], ago: Option<i64>) -> (String, String) {
    let world = site(From::Epic, approved, turns);
    let world = match ago {
        Some(ago) => held(world, ago),
        None => world,
    };
    managed(&world, From::Epic)
}

/// A hold in the second of the epic's approval or later keeps a part from its
/// first start. The epic approved again, or an allowed account's own label on
/// the part, lifts it.
#[test]
fn a_hold_on_the_epic_keeps_a_part_from_its_first_start() {
    let mill = (MILL, 100, true);
    let own = [mill, ("alice", 50, true)];
    for (approved, turns, ago, starts) in [
        (&[600][..], &[mill][..], None, true),
        (&[600], &[mill], Some(700), true),
        (&[600], &[mill], Some(600), false),
        (&[600], &[mill], Some(400), false),
        (&[600], &[mill], Some(50), false),
        (&[600, 200], &[mill], Some(400), true),
        (&[600, 400], &[mill], Some(200), false),
        (&[600], &own, Some(400), true),
    ] {
        let (ran, out) = started(approved, turns, ago);
        let want = if starts { "7 " } else { "" };
        assert_eq!(ran, want, "{approved:?} {turns:?} {ago:?}: {out}");
        let said = "a comment by alice holds its epic #5 since";
        assert_eq!(out.contains(said), !starts, "{ago:?}: {out}");
    }
}

/// The hold and the driver are asked of one start: a part with `tehas:lean`
/// on it starts lean by its label under an epic nobody holds, and one whose
/// epic is held starts nothing and records no driver.
#[test]
fn a_hold_on_the_epic_keeps_a_part_labelled_lean_from_a_lean_start() {
    const LEAN_PIN: &str = "LA_choice_lean";
    for (ago, starts) in [(None, true), (Some(700), true), (Some(400), false)] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        let lean = Mark::Choice(Choice::Lean);
        world.board_id(&lean, LEAN_PIN);
        let at = tehas_core::time::now() - 90;
        let chosen = credited_mark(&world, lean.clone(), "alice", at, LEAN_PIN);
        let world = world.ticket(7, |t| t.mark(lean).seeded(chosen));
        let world = match ago {
            Some(ago) => held(world, ago),
            None => world,
        };
        let (w, _served) = host(&world, From::Epic);
        pins_saved(
            &w,
            &[
                (READY_MARK, READY_PIN),
                (tehas_core::driver::Driver::Lean.label(), LEAN_PIN),
            ],
        );
        w.env("TEHAS_MANAGER_NAME", "industry");
        let out = w.poll().out;
        let ran = (
            w.started(),
            w.approval("[.driver, .driver_by] | tostring", 7),
        );
        let want = if starts {
            ("7 ", r#"["lean",null]"#)
        } else {
            ("", "none")
        };
        assert_eq!((ran.0.as_str(), ran.1.as_str()), want, "{ago:?}: {out}");
        let said = "a comment by alice holds its epic #5 since";
        assert_eq!(out.contains(said), !starts, "{ago:?}: {out}");
    }
}

/// The author counts there as on an issue: a reader of the repository holds
/// no epic.
#[test]
fn a_hold_on_the_epic_counts_by_the_right_of_its_author() {
    for (standing, starts) in [(Standing::Read, true), (Standing::Triage, false)] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        add_account(&world, "carol", AccountKind::Person, standing);
        let carol = world.account("carol", tehas_ports::Realm::CodeHost);
        said_by(&world, 5, carol, 400, &[HOLD]);
        let (ran, out) = managed(&world, From::Epic);
        assert_eq!(ran == "7 ", starts, "{standing:?}: {out}");
    }
}

/// An epic whose comments were not read whole keeps its part waiting with
/// the label on. The log names the epic and what frees the part, and that
/// does.
#[test]
fn a_part_waits_while_the_comments_of_its_epic_are_not_read() {
    let past = tehas_ports::ALL_MAX.get() as usize + 1;
    for unread in [true, false] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        if unread {
            world.fail_comments(5);
        } else {
            let carol = credited(&world, "carol");
            said_by(&world, 5, carol, 400, &vec!["Words."; past]);
        }
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{unread}: {out}");
        assert!(!w.off(7, Mark::Act(Act::Approve)), "{out}");
        has(
            &out,
            "#7 waits for its epic #5: its comments could not be read",
        );
        has(&out, "on #7 by an account of TEHAS_ALLOWED_LABELERS");
        let ready = Mark::Act(Act::Approve);
        let now = tehas_core::time::now();
        let anew = credited_mark(&world, ready.clone(), "alice", now - 1, READY_PIN);
        world.ticket(7, |t| t.mark(ready).seeded(anew));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{unread}: {out}");
    }
}

/// A host no program manages reads no comments of an epic.
#[test]
fn a_host_no_program_manages_reads_no_comments_of_an_epic() {
    let world = held(site(From::Epic, &[600], &[(MILL, 100, true)]), 400);
    world.fail_comments(5);
    let (w, _served) = host(&world, From::Epic);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// Epic 5 with the parts 7 and 9, both labelled by the millwright, and `ago`
/// a hold on the epic: the reads of comments one poll makes.
fn two_parts(ago: Option<i64>) -> (String, u32, String) {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    let now = tehas_core::time::now();
    let ready = Mark::Act(Act::Approve);
    let on = credited_mark(&world, ready.clone(), MILL, now - 100, READY_PIN);
    // Written before the epic was approved.
    world.clock().set(At::new(now - 1000));
    let world = world.ticket(9, |t| {
        let t = t.title("Nine").text(WORDS).author("alice");
        t.mark(ready).seeded(on)
    });
    world.clock().set(At::new(now));
    let part = world.key(9);
    let mut world = world.ticket(5, |t| t.part(part));
    if let Some(ago) = ago {
        world = held(world, ago);
    }
    let site = Arc::new(Faulty::new(FakeSite::new(&world)));
    let (w, _served) = host_on(Arc::new(CleanIds::new(site.clone())), &world, &[From::Epic]);
    set_up(&w, &world, &[From::Epic], 2);
    manage(&w);
    let out = w.poll().out;
    let reads = site.calls(Op::Blueprints(BlueprintsOp::Comments));
    (w.started(), reads, out)
}

/// One read of the epic answers for all its parts, and a part of a held epic
/// is not read.
#[test]
fn an_epic_is_read_once_for_all_its_parts() {
    let (ran, reads, out) = two_parts(None);
    assert_eq!((&*ran, reads), ("7 9 ", 3), "{out}");
    let (ran, reads, out) = two_parts(Some(400));
    assert_eq!((&*ran, reads), ("", 1), "{out}");
    for n in [7, 9] {
        has(&out, &format!("skip #{n}: {READY} from the millwright"));
    }
}

/// Twenty epics whose comments cannot be read whole keep the part of the
/// twenty-first from no start for good.
#[test]
fn twenty_epics_that_cannot_be_read_keep_no_other_part_from_its_start() {
    let now = tehas_core::time::now();
    let clock = tehas_ports::fake::Clock::new(At::new(now - 1000));
    let mut world = default_world().on_clock(clock.clone());
    let ready = Mark::Act(Act::Approve);
    world.board_id(&ready, READY_PIN);
    for n in 10..=30u64 {
        let on = |who, ago| credited_mark(&world, ready.clone(), who, now - ago, READY_PIN);
        let (by_mill, by_alice) = (on(MILL, 100), on("alice", 600));
        // An earlier poll took it off: an epic is never started.
        let mut taken = on(FACTORY, 590);
        taken.what = Happened::Unmarked(ready.clone());
        world = world.ticket(n, |t| {
            let t = t.title("Part").text(WORDS).author("alice");
            t.mark(ready.clone()).seeded(by_mill)
        });
        let part = world.key(n);
        world = world.ticket(n + 100, |t| {
            let t = t.title("Epic").text("The epic.");
            t.seeded(by_alice).seeded(taken).part(part)
        });
    }
    clock.set(At::new(now));
    for n in 110..130 {
        world.fail_comments(n);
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

/// The millwright's plan label on a part opens no session.
#[test]
fn a_hold_on_the_epic_keeps_the_millwright_s_plan_label_from_a_session() {
    for (ago, opens) in [(700, true), (400, false)] {
        let world = site_with(&[Mark::Act(Act::Plan)], From::Epic, &[600], &[]);
        let now = tehas_core::time::now();
        let asked = credited_mark(&world, plan_mark(&world), MILL, now - 100, PLAN_PIN);
        let ready = Mark::Act(Act::Approve);
        let world = world.ticket(7, |t| t.seeded(asked));
        let world = held(world.ticket(8, |t| t.title("Eight").mark(ready)), ago);
        let (w, _served) = host(&world, From::Epic);
        manage(&w);
        pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.plan_calls().contains('7'), opens, "{ago}: {out}");
        let said = "a comment by 'alice' holds its epic #5";
        assert_eq!(out.contains(said), !opens, "{ago}: {out}");
    }
}

/// Issue 7 parked on the approval of epic 5 given 600 seconds back, in the
/// world that `more` makes of it: whether what the park is owed went, how
/// often it was spent, and what one poll of a managed host said.
fn owed(park: (&str, &str), more: impl FnOnce(Fake) -> Fake) -> (bool, u64, String) {
    let (w, _served, _) = parked_in(From::Epic, (READY, None), &[], park, &[], 0, more);
    manage(&w);
    let out = w.poll().out;
    let ran = w.started() == "7 " || w.plan_calls().contains('7');
    (ran, spent(&w), out)
}

/// The retry after an outage and the refine of a park, the epic open or
/// closed: a hold since the approval spends each, one that was not read
/// leaves each owed.
#[test]
fn a_hold_on_the_epic_keeps_what_a_park_is_owed() {
    for closed in [false, true] {
        for park in [OUTAGE, VAGUE] {
            for (ago, goes) in [(Some(700), true), (Some(300), false), (None, false)] {
                let (ran, n, out) = owed(park, |w| {
                    let w = if closed { close_epic(w) } else { w };
                    match ago {
                        Some(ago) => held(w, ago),
                        None => {
                            w.fail_comments(5);
                            w
                        }
                    }
                });
                let case = format!("{closed} {} {ago:?}: {out}", park.1);
                assert_eq!(ran, goes, "{case}");
                assert_eq!(n, u64::from(ago.is_some()), "{case}");
                let said = out.matches("a comment by 'alice' h").count();
                assert_eq!(said, usize::from(ago == Some(300)), "{case}");
                assert_eq!(out.contains("its epic #5"), !goes, "{case}");
            }
        }
    }
}

/// An epic approved again after the hold covers the part as it stood then,
/// the hold on the epic or on the part.
#[test]
fn an_epic_approved_again_after_a_hold_covers_a_part_as_it_stood_then() {
    for on in [5, 7] {
        for (changed, goes) in [(250, true), (100, false)] {
            for park in [OUTAGE, VAGUE] {
                let (ran, n, out) = owed(park, |w| {
                    said_by(&w, on, credited(&w, "alice"), 300, &[HOLD]);
                    let mut e = tehas_ports::TicketEvent::new(Happened::Reopened);
                    e.by = Some(credited(&w, "alice"));
                    e.at = Some(At::new(tehas_core::time::now() - changed));
                    on_epic(w, &[("alice", 200, true)]).ticket(7, |t| t.seeded(e))
                });
                let case = format!("{on} {changed} {}: {out}", park.1);
                assert_eq!(ran, goes, "{case}");
                assert_eq!(n, 1, "{case}");
                let said = "its epic #5 was approved again, but it was opened again";
                assert_eq!(out.contains(said), !goes, "{case}");
            }
        }
    }
}

/// A session that came from the epic goes on by the millwright's reply or as
/// the turn that waited only while no hold on the epic is newer than it. One
/// that a person's label opened asks no epic.
#[test]
fn a_hold_on_the_epic_ends_a_session_that_came_from_it() {
    for road in [Road::Reply, Road::Turn] {
        for (on, ago, goes) in [
            (On::Label(MILL), 550, true),
            (On::Label(MILL), 300, false),
            (On::ParkOfEpic, 300, false),
            (On::Label("alice"), 300, true),
            (On::ParkOfOwn, 300, true),
        ] {
            let own: &[Turn] = match on {
                On::ParkOfOwn => &[("alice", 700, true)],
                _ => &[],
            };
            let with = With {
                hold: Some((5, ago)),
                ..With::default()
            };
            let (ran, out) = session_in(road, on, &[], own, true, with);
            assert_eq!(ran, goes, "{road:?} {on:?} {ago}: {out}");
        }
    }
}
