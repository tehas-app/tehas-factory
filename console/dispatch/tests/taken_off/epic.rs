//! `tehas:ready` taken off an epic ends what rests on it: a part that ran
//! already starts nothing more with no act of a person, and a planning session
//! goes on only on what it was opened on.

use super::*;
use tehas_ports::{Actor, Caller, Scope, Site as _};

/// Issue 7 parked as `park` says, its approval given on epic 5 with the label
/// event `event` or alice's there, in the world that `more` makes of it: the
/// host after one poll, how often the retry was spent, and what was said.
fn part(
    event: Option<&str>,
    park: (&str, &str),
    turns: &[Turn],
    more: impl FnOnce(Fake) -> Fake,
) -> (World, u64, String) {
    let (w, _served, _) = parked_in(From::Epic, (READY, event), &[], park, turns, 0, more);
    let out = w.poll().out;
    let spent = spent(&w);
    (w, spent, out)
}

/// `world` with `turns` of `tehas:ready` on epic 5.
fn on_epic(world: Fake, turns: &[Turn]) -> Fake {
    let ready = Mark::Act(Act::Approve);
    let now = tehas_core::time::now();
    let event = |&(who, ago, on): &Turn| {
        let mut e = credited_mark(&world, ready.clone(), who, now - ago, READY_PIN);
        e.event_id = Some(tehas_ports::EventId::new(format!("E-5-{who}-{ago}-{on}")));
        if who.is_empty() {
            e.by = None;
        }
        if !on {
            e.what = Happened::Unmarked(ready.clone());
        }
        if ago == NO_TIME {
            e.at = None;
        }
        e
    };
    let events: Vec<_> = turns.iter().map(event).collect();
    let world = world.clone();
    world.ticket(5, |t| events.into_iter().fold(t, |t, e| t.seeded(e)))
}

fn close_epic(world: Fake) -> Fake {
    world.ticket(5, |t| t.closed(tehas_ports::CloseReason::Done))
}

/// Issue 7 approved through epic 5 and parked, `epic` the turns of the label
/// on the epic since and `turns` those on the issue, for both of the starts
/// that follow a park: whether each goes, is spent, and what is said.
#[track_caller]
fn under(closed: bool, epic: &[Turn], turns: &[Turn], said: Option<&str>, spent: u64) {
    for park in [OUTAGE, VAGUE] {
        let more = |w| {
            let w = on_epic(w, epic);
            if closed {
                close_epic(w)
            } else {
                w
            }
        };
        let (w, n, out) = part(None, park, turns, more);
        let ran = w.started() == "7 " || w.plan_calls().contains('7');
        let case = format!("{} {closed} {epic:?} {turns:?}: {out}", park.1);
        assert_eq!(ran, said.is_none(), "{case}");
        assert_eq!(n, spent, "{case}");
        if let Some(said) = said {
            assert_eq!(out.matches(said).count(), 1, "{case}");
        }
    }
}

/// The label taken off the epic ends the approval of a part that ran already,
/// whether the epic is open or closed. What the factory takes off, a closed
/// epic by itself and a removal before the approval do not.
#[test]
fn a_label_taken_off_the_epic_ends_the_approval_of_a_part_that_ran() {
    for closed in [false, true] {
        for who in ["alice", "carol", MILL] {
            let said = format!("{READY} was taken off its epic #5 by '{who}'");
            under(closed, &[(who, 300, false)], &[], Some(&said), 1);
        }
        under(closed, &[], &[], None, 1);
        under(closed, &[(FACTORY, 300, false)], &[], None, 1);
        under(closed, &[("alice", 700, false)], &[], None, 1);
    }
}

/// A person's later label on the epic or on the part gives the approval anew.
/// The millwright's, the factory's and that of an account that may not
/// approve give nothing.
#[test]
fn only_a_person_s_later_label_on_the_epic_or_the_part_brings_it_back() {
    let off = ("alice", 300, false);
    let gone = format!("{READY} was taken off its epic #5 by 'alice'");
    for closed in [false, true] {
        under(closed, &[off, ("alice", 200, true)], &[], None, 1);
        under(closed, &[off], &[("alice", 200, true)], None, 1);
        for who in [MILL, FACTORY, "carol"] {
            let on = (who, 200, true);
            under(closed, &[off, on], &[], Some(&gone), 1);
            under(closed, &[off], &[on], Some(&gone), 1);
        }
        // Taken off the part, and approved again on the epic.
        under(closed, &[("alice", 200, true)], &[off], None, 1);
        // On again and off once more.
        let again = [off, ("alice", 200, true), ("alice", 100, false)];
        under(closed, &again, &[], Some(&gone), 1);
    }
    // Both in one second: no read says which came last.
    let doubt = "two events of the label share its newest second";
    under(false, &[off, ("alice", 300, true)], &[], Some(doubt), 0);
}

/// A part that a person approved by its own label rests on that one: at its
/// start, or since.
#[test]
fn a_part_with_a_person_s_own_label_does_not_rest_on_its_epic() {
    let off = [("alice", 300, false)];
    let own = ("alice", 600, true);
    under(false, &off, &[own, (FACTORY, 499, false)], None, 1);
    under(false, &off, &[("alice", 400, true)], None, 1);
    let gone = format!("{READY} was taken off by 'alice'");
    let held = [own, (FACTORY, 499, false), ("alice", 200, false)];
    under(false, &off, &held, Some(&gone), 1);
}

/// A person's label that was put on the part since and taken off again gives
/// nothing, and its removal ends the approval: with the label on the epic,
/// off it, and where that epic is not found.
#[test]
fn a_label_put_on_the_part_and_taken_off_again_brings_nothing_back() {
    let turns = [("alice", 200, true), ("alice", 100, false)];
    let gone = format!("{READY} was taken off by 'alice'");
    for closed in [false, true] {
        under(closed, &[], &turns, Some(&gone), 1);
        under(closed, &[("alice", 300, false)], &turns, Some(&gone), 1);
    }
    for park in [OUTAGE, VAGUE] {
        let (w, n, out) = part(Some("E-gone"), park, &turns, |w| w);
        assert_eq!(w.started(), "", "{out}");
        assert!(!w.plan_calls().contains('7'), "{out}");
        assert_eq!((n, out.matches(&gone).count()), (1, 1), "{out}");
    }
}

/// Where the factory or the millwright put the label on the part for its epic,
/// the part ends with the epic; where a person did, it does not.
#[test]
fn a_label_an_app_put_on_the_part_for_its_epic_ends_with_the_epic() {
    let off = [("alice", 300, false)];
    let gone = format!("{READY} was taken off its epic #5 by 'alice'");
    for (who, said) in [
        ("alice", None),
        (FACTORY, Some(&*gone)),
        (MILL, Some(&*gone)),
    ] {
        let turns = [(who, 600, true), (FACTORY, 499, false)];
        for closed in [false, true] {
            under(closed, &off, &turns, said, 1);
        }
    }
}

/// While the epic's history could not be read whole the start waits, the line
/// names the epic, and a person's label on the part frees it.
#[test]
fn a_start_on_an_epic_whose_history_was_not_read_waits_and_names_the_epic() {
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let from = At::new(tehas_core::time::now() - 100_000);
    let own = [("alice", 200, true)];
    for park in [OUTAGE, VAGUE] {
        for (closed, cut) in [(false, true), (false, false), (true, true), (true, false)] {
            for turns in [&[][..], &own] {
                let more = |w: Fake| {
                    let w = match cut {
                        true => w.ticket(5, |t| t.events(past, from)),
                        false => on_epic(w, &[("alice", NO_TIME, false)]),
                    };
                    if closed {
                        close_epic(w)
                    } else {
                        w
                    }
                };
                let (w, n, out) = part(None, park, turns, more);
                let ran = w.started() == "7 " || w.plan_calls().contains('7');
                assert_eq!(ran, !turns.is_empty(), "{closed} {cut} {turns:?}: {out}");
                assert_eq!(n, u64::from(ran), "{closed} {cut} {turns:?}: {out}");
                let line = "still stands could not be read on its epic #5: ";
                assert_eq!(out.contains(line), !ran, "{closed} {cut}: {out}");
            }
        }
    }
}

/// The epic the approval came from is found nowhere: the start waits, says
/// what frees it, and a person's label on the part does.
#[test]
fn a_start_whose_epic_is_not_found_waits_for_a_label_on_the_part() {
    for park in [OUTAGE, VAGUE] {
        for turns in [&[][..], &[("alice", 200, true)]] {
            // Another epic stands over the part than the one that gave it.
            let gone = Some("E-gone");
            let (w, n, out) = part(gone, park, turns, |w| w);
            let ran = w.started() == "7 " || w.plan_calls().contains('7');
            assert_eq!(ran, !turns.is_empty(), "{turns:?}: {out}");
            assert_eq!(n, u64::from(ran), "{turns:?}: {out}");
            let line = format!("nor on an epic of it now; {READY} by an allowed account starts it");
            assert_eq!(out.contains(&line), !ran, "{turns:?}: {out}");
        }
    }
}

/// An epic approved again lets a part that ran go on as it stood at that
/// approval: not once it was changed or opened again after it, by the approver
/// too.
#[test]
fn an_epic_approved_again_covers_a_part_that_ran_as_it_stood_then() {
    let anew = [("alice", 300, false), ("alice", 200, true)];
    let titled = Happened::Retitled {
        from: "Six".into(),
        to: "Seven".into(),
    };
    for (what, said) in [
        (titled, "its title was changed by alice after that approval"),
        (
            Happened::Reopened,
            "it was opened again after that approval",
        ),
    ] {
        for (ago, goes) in [(250, true), (200, false), (100, false)] {
            for park in [OUTAGE, VAGUE] {
                let more = |w: Fake| {
                    let mut e = tehas_ports::TicketEvent::new(what.clone());
                    e.by = Some(credited(&w, "alice"));
                    e.at = Some(At::new(tehas_core::time::now() - ago));
                    on_epic(w, &anew).ticket(7, |t| t.seeded(e))
                };
                let (w, n, out) = part(None, park, &[], more);
                let ran = w.started() == "7 " || w.plan_calls().contains('7');
                assert_eq!(ran, goes, "{} {ago} {what:?}: {out}", park.1);
                assert_eq!(n, 1, "{} {ago}: {out}", park.1);
                let line = format!("its epic #5 was approved again, but {said}");
                assert_eq!(out.contains(&line), !goes, "{} {ago}: {out}", park.1);
            }
        }
    }
}

/// The host with the login and the id that the site writes as for the
/// factory's own app.
fn known_as_the_site_writes(w: &World) {
    let home = Home::new(&w.home);
    let own = "factory[bot]";
    let ids = home.state(Kept::AccountIds);
    let mut kept = std::fs::read_to_string(&ids).unwrap();
    kept.push_str(&format!("{own} {}\n", tehas_ports::fake::FACTORY_ID));
    std::fs::write(&ids, kept).unwrap();
    let login = home.state(Kept::BotLogin);
    std::fs::create_dir_all(login.parent().unwrap()).unwrap();
    std::fs::write(&login, format!("{own}\n")).unwrap();
    w.env("TEHAS_BOT_LOGIN", "");
}

/// Issue 7 carrying the label of `by`, with alice's on epic 5: a poll starts
/// it, its cycle ends as `park` says, and the epic's label comes off then if
/// `off`. Whether the next poll starts something, and what it said.
fn ran_once(by: &'static str, park: (&str, &str), off: bool) -> (bool, String) {
    // The ready label stays among the labels a poll reads by a closed issue.
    let world = site(From::Epic, &[600], &[(by, 500, true)]).ticket(8, |t| {
        let t = t.title("Eight").mark(Mark::Act(Act::Approve));
        t.closed(tehas_ports::CloseReason::NotPlanned)
    });
    let (w, _served) = host(&world, From::Epic);
    known_as_the_site_writes(&w);
    let first = w.poll().out;
    assert_eq!(w.started(), "7 ", "{by}: {first}");
    let brief = w.home.join("lib/refine-brief.md");
    std::fs::create_dir_all(brief.parent().unwrap()).unwrap();
    std::fs::write(&brief, "Refine it.\n").unwrap();
    let (end, reason) = park;
    let attempt = w.attempt(7);
    let ended = w.sh(&format!(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt {attempt} {end} --parked"
    ));
    assert_eq!(ended.rc, 0, "{}", ended.out);
    let now = tehas_core::time::now();
    let question = park_body(&[" ", " "]);
    let world = world.ticket(7, |t| t.note(4001, "factory", At::new(now), &question));
    let site = tehas_ports::fake::FakeSite::new(&world);
    let mut tickets = site
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    let key = world.key(7);
    tickets.unmark(&key, &Mark::State(State::Running)).unwrap();
    for state in [State::NeedsPerson, State::Question] {
        tickets.mark(&key, &Mark::State(state)).unwrap();
    }
    w.t_park(7, reason, "4001", &[]);
    if off {
        on_epic(world, &[("alice", -1, false)]);
    }
    w.clear_calls();
    let out = w.poll().out;
    let ran = w.started() == "7 " || w.plan_calls().contains('7');
    (ran, out)
}

/// Over whole polls, from the start of the cycle on: a part that the
/// millwright labelled for its epic stops with the epic's label, and one that
/// a person labelled goes on.
#[test]
fn a_part_stops_with_the_label_it_was_started_on() {
    let gone = format!("{READY} was taken off its epic #5 by 'alice'");
    for park in [OUTAGE, VAGUE] {
        for (by, off, goes) in [
            (MILL, false, true),
            (MILL, true, false),
            ("alice", true, true),
        ] {
            let (ran, out) = ran_once(by, park, off);
            assert_eq!(ran, goes, "{} {by} {off}: {out}", park.1);
            // It stops for the epic's label and for nothing else.
            let ended = out.matches(&gone).count();
            assert_eq!(ended, usize::from(!goes), "{} {by} {off}: {out}", park.1);
        }
    }
}

const REFINE_PIN: &str = "LA_act_refine";

/// A road on which a planning session goes on with no act of a person.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Road {
    /// The millwright's reply to its question.
    Reply,
    /// Its own turn, which was refused beside another one and waited.
    Turn,
}

const ROADS: [Road; 2] = [Road::Reply, Road::Turn];

/// What a session of issue 7 was opened on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    /// The planning label, put on by this account.
    Label(&'static str),
    /// The same, on a site whose clock is behind the host's: the factory took
    /// it off a second before the session was opened.
    Behind(&'static str),
    /// The park of a cycle that began on alice's label on the epic.
    ParkOfEpic,
    /// The park of a cycle that began on hers on the issue.
    ParkOfOwn,
    /// No label at all.
    Nothing,
}

/// Whether the session of issue 7 goes on, opened 500 seconds ago, with
/// `epic` the turns of the ready label on epic 5 and `turns` those on the
/// issue, a part of the epic when `part` says so; and what a poll said.
fn session(road: Road, on: On, epic: &[Turn], turns: &[Turn], part: bool) -> (bool, String) {
    let now = tehas_core::time::now();
    let marks = match road {
        Road::Reply => vec![State::NeedsPerson, State::Question],
        Road::Turn => vec![State::Planning],
    };
    let marks: Vec<_> = marks.into_iter().map(Mark::State).collect();
    let world = match part {
        true => site_with(&marks, From::Epic, &[700], turns),
        false => site_with(&marks, From::Comment, &[], turns),
    };
    let reply = format!("{}\nAdopt all.", tehas_dispatch::questions::answer_mark(7));
    let question = plan_body(" ", " ", " ", 1, "");
    let world = world
        .ticket(7, |t| match road {
            Road::Reply => t
                .note(4001, "tehas-bot", At::new(now - 450), &question)
                .note(4002, "mill", At::new(now - 50), &reply),
            Road::Turn => t,
        })
        .ticket(8, |t| {
            let t = t.mark(Mark::Act(Act::Approve)).mark(Mark::Act(Act::Plan));
            t.closed(tehas_ports::CloseReason::NotPlanned)
        });
    let plan = plan_mark(&world);
    let world = match on {
        On::Label(who) | On::Behind(who) => {
            let ago = if on == On::Label(who) { 499 } else { 501 };
            let put_on = credited_mark(&world, plan.clone(), who, now - 520, PLAN_PIN);
            let mut off = credited_mark(&world, plan.clone(), FACTORY, now - ago, PLAN_PIN);
            off.what = Happened::Unmarked(plan);
            world.ticket(7, |t| t.seeded(put_on).seeded(off))
        }
        // A label of hers that an older session used up.
        On::ParkOfEpic => {
            let refine = Mark::Act(Act::Refine);
            let put_on = credited_mark(&world, refine.clone(), "alice", now - 900, REFINE_PIN);
            let mut off = credited_mark(&world, refine.clone(), FACTORY, now - 890, REFINE_PIN);
            off.what = Happened::Unmarked(refine.clone());
            let world = world.ticket(8, |t| t.mark(refine));
            world.ticket(7, |t| t.seeded(put_on).seeded(off))
        }
        _ => world,
    };
    let world = on_epic(world, epic);
    let (w, _served) = host(&world, From::Epic);
    bot_by_login(&w);
    let refine = tehas_core::label_pins::GRANTING[2];
    let pins = [
        (READY, READY_PIN),
        (PLAN_MARK, PLAN_PIN),
        (refine, REFINE_PIN),
    ];
    pins_saved(
        &w,
        if on == On::ParkOfEpic {
            &pins
        } else {
            &pins[..2]
        },
    );
    let brief = w.home.join("brief.md");
    std::fs::write(&brief, "Seven\n").unwrap();
    let mut begin = vec!["plan-begin", "7", "--by", "alice", "--label"];
    if let On::ParkOfEpic | On::ParkOfOwn = on {
        let (at, sum) = ((now - 700).to_string(), wsum());
        let event = match on {
            On::ParkOfEpic => "E-epic-700".to_string(),
            _ => format!("E-alice-{at}"),
        };
        let mut row = vec!["approval-record", "7", "--at", &at, "--by", "alice"];
        row.extend(["--how", "approved", "--label", READY, "--body-sha", &sum]);
        row.extend(["--event-id", &event, "--label-id", "LA_1"]);
        let r = w.store_at(now - 700, &row);
        assert_eq!(r.rc, 0, "{}", r.out);
        w.t_started(7, Some(now - 650), &[]);
        let ended = w.sh(&format!(
            "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 {} --parked",
            VAGUE.0
        ));
        assert_eq!(ended.rc, 0, "{}", ended.out);
        begin.extend([refine, "--auto"]);
    } else {
        begin.push(PLAN_MARK);
    }
    begin.extend(["--brief-file", brief.to_str().unwrap()]);
    let mut verbs = vec![begin];
    match road {
        Road::Reply => {
            let mut end = vec!["plan-end", "7", "--turn", "1", "--outcome", "finished"];
            end.extend(["--rc", "0", "--session", "abc-123"]);
            end.extend(["--option", "Adopt all", "--option", "Change some"]);
            let asked = ["question-asked", "7", "--id", "4001", "--kind", "plan"];
            verbs.extend([end, asked.to_vec(), vec!["plan-end", "7", "--posted"]]);
        }
        Road::Turn => {
            let mut left = w.record().into_os_string();
            left.push(".refused");
            let words = ["fake-plan", "7", "--session", "abc-123", "--answer", "/a"];
            std::fs::write(left, words.map(|a| format!("{a}\0")).concat()).unwrap();
        }
    }
    for args in verbs {
        let r = w.store_at(now - 500, &args);
        assert_eq!(r.rc, 0, "{args:?}: {}", r.out);
    }
    let out = w.poll().out;
    (w.plan_calls().contains('7'), out)
}

const OFF: Turn = ("alice", 300, false);

/// The session that the millwright's label opened came from the epic, and
/// ends with the epic's label. A person's later label there or on the part
/// brings it back; what the factory takes off ends nothing.
#[test]
fn a_session_the_millwright_asked_for_ends_with_the_label_of_the_epic() {
    let went: [(&[Turn], &[Turn], bool); 6] = [
        (&[], &[], true),
        (&[OFF], &[], false),
        (&[(FACTORY, 300, false)], &[], true),
        (&[("alice", 600, false)], &[], true),
        (&[OFF, ("alice", 200, true)], &[], true),
        (&[OFF], &[("alice", 200, true)], true),
    ];
    for road in ROADS {
        for (epic, turns, goes) in went {
            let (ran, out) = session(road, On::Label(MILL), epic, turns, true);
            assert_eq!(ran, goes, "{road:?} {epic:?} {turns:?}: {out}");
            let said = out.contains(&format!("{READY} was taken off its epic #5 by 'alice'"));
            assert_eq!(said, !goes, "{road:?} {epic:?} {turns:?}: {out}");
        }
        // An epic whose history cannot say makes it wait, by name.
        let unread = [("alice", NO_TIME, false)];
        let (ran, out) = session(road, On::Label(MILL), &unread, &[], true);
        assert!(!ran, "{road:?}: {out}");
        has(&out, "its epic #5");
        lacks(&out, "ended: ");
    }
}

/// The reply is refused once, on the issue, and by the name of the epic, open
/// or closed, also where no label says who asked for the session.
#[test]
fn the_millwright_s_reply_runs_no_turn_once_the_label_was_taken_off_the_epic() {
    let refused = format!("{READY} was taken off its epic #5 by 'alice' since this session");
    let went: [(&[Turn], bool); 4] = [
        (&[], true),
        (&[OFF], false),
        (&[(FACTORY, 300, false)], true),
        (&[OFF, ("alice", 200, true)], true),
    ];
    let replied = |closed: bool, turns: &[Turn]| {
        let more = |w| match closed {
            true => close_epic(on_epic(w, turns)),
            false => on_epic(w, turns),
        };
        let (w, _served, world) = asking_in(MILL, &[], more);
        let out = w.poll().out + &w.poll().out;
        (w.plan_calls(), said_of(&world, 7), out)
    };
    for closed in [false, true] {
        for (turns, goes) in went {
            let (ran, said, out) = replied(closed, turns);
            assert_eq!(ran.contains('7'), goes, "{closed} {turns:?}: {out}");
            let told = said.iter().filter(|s| s.contains(&refused)).count();
            assert_eq!(told, usize::from(!goes), "{closed} {turns:?}: {said:?}");
        }
    }
    // A history that cannot say makes the reply wait, and the issue is told
    // nothing.
    let (ran, said, out) = replied(false, &[("alice", NO_TIME, false)]);
    assert_eq!(ran, "", "{out}");
    has(
        &out,
        "was taken off its epic #5 or a comment holds it since",
    );
    assert!(!said.iter().any(|s| s.contains("did not take")), "{said:?}");
}

/// A person's own label behind the session is on the part, and the epic's
/// ends nothing of it.
#[test]
fn a_session_a_person_asked_for_goes_on_without_the_epic() {
    for road in ROADS {
        for on in [On::Label("alice"), On::Behind("alice")] {
            let (ran, out) = session(road, on, &[OFF], &[], true);
            assert!(ran, "{road:?} {on:?}: {out}");
            let (ran, out) = session(road, on, &[], &[OFF], true);
            assert!(!ran, "{road:?} {on:?}: {out}");
        }
    }
}

/// The session the factory opened for a park rests on what its cycle rests
/// on: the person's own label on the part, or hers on the epic. An older label
/// of hers that asked for another session changes nothing.
#[test]
fn a_session_of_a_park_rests_on_what_its_cycle_rests_on() {
    let own = ("alice", 700, true);
    let went: [(On, &[Turn], &[Turn], bool); 4] = [
        (On::ParkOfEpic, &[], &[], true),
        (On::ParkOfEpic, &[OFF], &[], false),
        (On::ParkOfOwn, &[OFF], &[own], true),
        (On::ParkOfOwn, &[], &[own, OFF], false),
    ];
    for road in ROADS {
        for (on, epic, turns, goes) in went {
            let (ran, out) = session(road, on, epic, turns, true);
            assert_eq!(ran, goes, "{road:?} {on:?} {epic:?} {turns:?}: {out}");
        }
    }
}

/// A session the millwright's label opened, on an issue that is a part of no
/// epic now, waits: the epic it came from is not known. A person's label on
/// the issue frees it.
#[test]
fn a_session_the_millwright_asked_for_waits_where_no_epic_is_known() {
    for road in ROADS {
        for on in [On::Label(MILL), On::Behind(MILL)] {
            let (ran, out) = session(road, on, &[], &[], false);
            assert!(!ran, "{road:?} {on:?}: {out}");
            has(&out, "nor on an epic of it now");
            lacks(&out, "ended: ");
        }
        let (ran, out) = session(road, On::Label(MILL), &[], &[("alice", 200, true)], false);
        assert!(ran, "{road:?}: {out}");
    }
}

/// An issue that never had an epic never waits for one: not the session a
/// person asked for, not the one opened for a park, and not one with no label
/// behind it.
#[test]
fn a_session_of_an_issue_that_never_had_an_epic_waits_for_none() {
    let own = [("alice", 700, true)];
    for road in ROADS {
        for on in [On::Label("alice"), On::ParkOfOwn, On::Nothing] {
            let (ran, out) = session(road, on, &[], &own, false);
            assert!(ran, "{road:?} {on:?}: {out}");
        }
    }
}
