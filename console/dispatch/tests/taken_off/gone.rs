//! An epic that no longer carries `tehas:ready`, whether or not its history
//! says who took it off, as after the label was deleted in the repository: the
//! parts under it wait until a person puts it on again.

use super::epic::{close_epic, on_epic, session_in, On, Road, With};
use super::held::manage;
use super::*;

/// `world` with an epic 5 that does not carry the label, `told` whether its
/// history has the removal, 300 seconds back.
fn bare(world: Fake, told: bool) -> Fake {
    let world = world.ticket(5, |t| t.title(BARE));
    match told {
        true => on_epic(world, &[("alice", 300, false)]),
        false => world,
    }
}

/// alice puts the label on issue `n` again, `ago` seconds back.
fn again(world: &Fake, n: u64, ago: i64) {
    let ready = Mark::Act(Act::Approve);
    let now = tehas_core::time::now();
    let on = credited_mark(world, ready.clone(), "alice", now - ago, READY_PIN);
    world.clone().ticket(n, |t| t.mark(ready).seeded(on));
}

/// A part gets no first start, and keeps the millwright's label where nothing
/// says who took the epic's off. The label put on the epic or the part again
/// starts it.
#[test]
fn a_part_of_an_epic_without_its_label_waits_for_a_person() {
    for told in [false, true] {
        for on in [5, 7] {
            let world = bare(site(From::Epic, &[600], &[(MILL, 100, true)]), told);
            let (w, _served) = host(&world, From::Epic);
            let out = w.poll().out;
            assert_eq!(w.started(), "", "{told}: {out}");
            assert_eq!(w.off(7, Mark::Act(Act::Approve)), told, "{out}");
            if !told {
                has(&out, &format!("#5 does not carry `{READY}`"));
                has(
                    &out,
                    "put on #5 or #7 again by an allowed account starts it",
                );
                again(&world, on, 50);
                let out = w.poll().out;
                assert_eq!(w.started(), "7 ", "{on}: {out}");
            }
        }
    }
}

/// What a park is owed waits for the same, unspent where nobody is named: the
/// epic open or closed, on a host that a program manages and on one that none
/// does.
#[test]
fn what_a_park_is_owed_waits_while_its_epic_is_without_its_label() {
    for closed in [false, true] {
        for managed in [false, true] {
            for park in [OUTAGE, VAGUE] {
                // A label on the part itself is a start of its own, which an
                // unchanged text holds after a park for its text.
                for (told, back) in [
                    (false, None),
                    (true, None),
                    (false, Some(5)),
                    (false, Some(7)),
                ] {
                    if back == Some(7) && park == VAGUE {
                        continue;
                    }
                    let more = |w| {
                        let w = bare(w, told);
                        let w = if closed { close_epic(w) } else { w };
                        if let Some(on) = back {
                            again(&w, on, 200);
                        }
                        w
                    };
                    let (w, _served, _) =
                        parked_in(From::Epic, (READY, None), &[], park, &[], 0, more);
                    if managed {
                        manage(&w);
                    }
                    let out = w.poll().out;
                    let case = format!("{closed} {managed} {} {told} {back:?}: {out}", park.1);
                    let ran = w.started() == "7 " || w.plan_calls().contains('7');
                    assert_eq!(ran, back.is_some(), "{case}");
                    assert_eq!(spent(&w), u64::from(told || back.is_some()), "{case}");
                    let doubt = "its epic #5: it does not carry the label";
                    assert_eq!(out.contains(doubt), !told && !ran, "{case}");
                }
            }
        }
    }
}

/// A closed epic that carries the label holds nothing back, one whose labels
/// were not read does, and one a person's own label is past is not asked.
#[test]
fn the_labels_of_a_closed_epic_are_asked_for_what_would_begin() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    for (own, down, goes) in [
        (false, false, true),
        (false, true, false),
        (true, true, true),
    ] {
        let turns: &[Turn] = if own { &[("alice", 200, true)] } else { &[] };
        let (w, _served, world) =
            parked_in(From::Epic, (READY, None), &[], OUTAGE, turns, 0, close_epic);
        let mut site = Faulty::new(FakeSite::new(&world));
        if down {
            site = site.on(Op::Tickets(TicketsOp::Ticket), Fault::Unreachable);
        }
        let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(site)));
        let other = tehas_adapter_api::serve::Served::temp(site).unwrap();
        let (sock, dir) = other.env();
        w.env(sock, &dir.to_string_lossy());
        let out = w.poll().out;
        assert_eq!(w.started() == "7 ", goes, "{own} {down}: {out}");
        let said = out.contains("its labels could not be read");
        assert_eq!(said, !goes, "{own} {down}: {out}");
    }
}

/// A session that came from the epic waits too, and one that a person asked
/// for goes on.
#[test]
fn a_session_waits_while_its_epic_is_without_its_label() {
    for road in [Road::Reply, Road::Turn] {
        for (on, goes) in [(On::Label(MILL), false), (On::Label("alice"), true)] {
            let with = With {
                bare: true,
                ..With::default()
            };
            let (ran, out) = session_in(road, on, &[], &[], true, with);
            assert_eq!(ran, goes, "{road:?} {on:?}: {out}");
        }
    }
}

/// What the factory takes off the epic itself is on record and says nothing.
#[test]
fn a_label_the_factory_took_off_the_epic_leaves_its_approval() {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    let world = on_epic(world.ticket(5, |t| t.title(BARE)), &[(FACTORY, 300, false)]);
    let (ran, out) = managed(&world, From::Epic);
    assert_eq!(ran, "7 ", "{out}");
}

/// A part whose own label is gone with nothing said waits as well.
#[test]
fn a_part_without_the_label_its_history_has_on_waits() {
    let own = |w: Fake| {
        let now = tehas_core::time::now();
        let ready = Mark::Act(Act::Approve);
        let on = credited_mark(&w, ready, "alice", now - 200, READY_PIN);
        w.ticket(7, |t| t.seeded(on))
    };
    let (w, _served, world) = parked_in(From::Epic, (READY, None), &[], OUTAGE, &[], 0, own);
    let out = w.poll().out;
    assert_eq!(w.started(), "", "{out}");
    has(&out, "it does not carry the label");
    world.ticket(7, |t| t.mark(Mark::Act(Act::Approve)));
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// The millwright's planning label on such a part stays on and waits, and
/// alice's own label on the part starts it.
#[test]
fn the_millwright_s_planning_label_waits_on_a_part_without_its_own_label() {
    let world = site_with(&[Mark::Act(Act::Plan)], From::Epic, &[600], &[]);
    let now = tehas_core::time::now();
    let ready = Mark::Act(Act::Approve);
    let own = credited_mark(&world, ready.clone(), "alice", now - 800, READY_PIN);
    let asked = credited_mark(&world, plan_mark(&world), MILL, now - 100, PLAN_PIN);
    let world = world.ticket(7, |t| t.seeded(own).seeded(asked));
    let world = world.ticket(8, |t| t.title("Eight").mark(ready));
    let (w, _served) = host(&world, From::Epic);
    pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
    let out = w.poll().out;
    assert!(!w.plan_calls().contains('7'), "{out}");
    assert!(!w.off(7, Mark::Act(Act::Plan)), "{out}");
    has(
        &out,
        &format!("skip #7: {PLAN_MARK} from the millwright waits: "),
    );
    has(&out, "it does not carry the label");
    has(&out, &format!("{READY} by an allowed account"));
    again(&world, 7, 50);
    let out = w.poll().out;
    let ran = w.started() == "7 " || w.plan_calls().contains('7');
    assert!(ran, "{out}");
}

/// The millwright's `tehas:ready` on a part whose own history leaves it in
/// doubt stays on and waits as well: nothing was refused, and alice's label
/// on the part starts it.
#[test]
fn the_millwright_s_ready_label_waits_on_a_part_in_doubt() {
    // Taken off and put on in one second: no read says which came last.
    let turns = [
        ("alice", 300, false),
        ("alice", 300, true),
        (MILL, 100, true),
    ];
    let world = site(From::Epic, &[600], &turns);
    let (w, _served) = host(&world, From::Epic);
    let out = w.poll().out;
    assert_eq!(w.started(), "", "{out}");
    assert!(!w.off(7, Mark::Act(Act::Approve)), "{out}");
    has(
        &out,
        &format!("skip #7: {READY} from the millwright waits: "),
    );
    lacks(&out, "starts nothing");
    again(&world, 7, 50);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}
