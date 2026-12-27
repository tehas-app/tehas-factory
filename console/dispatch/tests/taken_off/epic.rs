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
pub(super) fn on_epic(world: Fake, turns: &[Turn]) -> Fake {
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

pub(super) fn close_epic(world: Fake) -> Fake {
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

/// A cycle that ran as a retry rests on the approval of the first one: the
/// label taken off the epic ends it for the planning session its park is owed.
#[test]
fn a_label_taken_off_the_epic_ends_the_approval_a_retry_rests_on() {
    let gone = format!("{READY} was taken off its epic #5 by 'alice'");
    let (end, reason) = VAGUE;
    let now = tehas_core::time::now();
    for off in [&[][..], &[("alice", 300, false)]] {
        let more = |w: Fake| {
            let question = park_body(&[" ", " "]);
            let asked = At::new(now - 350);
            on_epic(w, off).ticket(7, |t| t.note(4002, FACTORY, asked, &question))
        };
        let root = (READY, None);
        let (w, _served, _) = parked_in(From::Epic, root, &[], VAGUE, &[], 0, more);
        // One more cycle, 400 seconds back: a retry on the same approval that
        // parked the same way.
        let (retried, at) = ((now - 450).to_string(), first_approval(&w));
        let sum = wsum();
        let mut row = vec!["approval-record", "7", "--at", &retried, "--by", "alice"];
        row.extend(["--how", "outage-retry", "--rests-issue-at", &at]);
        row.extend(["--body-sha", &sum]);
        let r = w.store_at(now - 450, &row);
        assert_eq!(r.rc, 0, "{}", r.out);
        w.t_started(7, Some(now - 400), &[]);
        let ended = w.sh(&format!(
            "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 2 {end} --parked"
        ));
        assert_eq!(ended.rc, 0, "{}", ended.out);
        w.t_park(7, reason, "4002", &[]);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{out}");
        assert_eq!(w.plan_calls().contains('7'), off.is_empty(), "{out}");
        assert_eq!(out.matches(&gone).count(), off.len(), "{out}");
    }
}

/// When issue 7 was first approved, as the store has it.
fn first_approval(w: &World) -> String {
    let at = &w.row(&["approval-current", "7"])["current"]["at"];
    let at = at
        .as_i64()
        .or_else(|| tehas_core::time::from_iso(at.as_str()?));
    at.expect("a time").to_string()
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

/// Of the removals on the part and on its epic the newest counts: a label put
/// on the epic between the two and taken off again brings nothing back.
#[test]
fn the_newest_removal_of_the_part_and_its_epic_counts() {
    let gone = format!("{READY} was taken off its epic #5 by 'alice'");
    let epic = [("alice", 200, true), ("alice", 100, false)];
    for closed in [false, true] {
        under(closed, &epic, &[("alice", 300, false)], Some(&gone), 1);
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

/// `world` with issue 7 a part of epic 6 and no longer of 5, each with alice's
/// approval of 700 seconds back.
fn moved(world: Fake) -> Fake {
    let ready = Mark::Act(Act::Approve);
    let now = tehas_core::time::now();
    let on = |id: &str| {
        let mut e = credited_mark(&world, ready.clone(), "alice", now - 700, READY_PIN);
        e.event_id = Some(tehas_ports::EventId::new(id));
        e
    };
    let (old, new) = (on("E-epic-700"), on("E-epic-6"));
    let part = world.key(7);
    let world = world.ticket(5, |t| t.title("Five").text("The epic.").seeded(old));
    world.ticket(6, |t| {
        let t = t.title("Six").text("The other epic.");
        t.seeded(new).part(part)
    })
}

/// A road on which a planning session goes on with no act of a person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Road {
    /// The millwright's reply to its question.
    Reply,
    /// Its own turn, which was refused beside another one and waited.
    Turn,
}

const ROADS: [Road; 2] = [Road::Reply, Road::Turn];

/// What a session of issue 7 was opened on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum On {
    /// The planning label, put on by this account.
    Label(&'static str),
    /// The same, on a site whose clock is behind the host's: the factory took
    /// it off a second before the session was opened.
    Behind(&'static str),
    /// The same, taken off by the factory this many seconds back by the site's
    /// clock, or not at all in the history ([`NO_TIME`]).
    Taken(&'static str, i64),
    /// The same, the label taken off in the second the session was opened.
    Same(&'static str),
    /// The millwright's, put on a minute after the session was opened by the
    /// clock of the host, and one of alice's that an older session used up.
    Slow,
    /// The park of a cycle that began on alice's label on the epic.
    ParkOfEpic,
    /// The park of a cycle that began on hers on the issue.
    ParkOfOwn,
    /// The park of a cycle that began on her comment on the issue.
    ParkOfComment,
    /// No label at all.
    Nothing,
}

/// Whether the session of issue 7 goes on, opened 500 seconds ago, with
/// `epic` the turns of the ready label on epic 5 and `turns` those on the
/// issue, a part of the epic when `part` says so; and what a poll said.
fn session(road: Road, on: On, epic: &[Turn], turns: &[Turn], part: bool) -> (bool, String) {
    session_in(road, on, epic, turns, part, With::default())
}

/// What else is so of a [`session`].
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct With {
    /// The issue alice wrote a hold comment on, and how many seconds back. A
    /// program manages the host then.
    pub hold: Option<(u64, i64)>,
    /// The record names the label event the session was opened on.
    pub named: bool,
    /// Issue 7 is a part of epic 6 now, which alice approved too.
    pub moved: bool,
    /// Epic 5 is closed.
    pub closed: bool,
    /// The turn that waits is the reply of this account, given this many
    /// seconds back.
    pub replied: Option<(&'static str, i64)>,
    /// The host takes an approval by comment.
    pub comments: bool,
    /// Epic 5 does not carry the label that its history has on.
    pub bare: bool,
    /// The host only reads.
    pub read_only: bool,
    /// Issue 7 carries the planning label still.
    pub plan_on: bool,
}

/// [`session`] of a host and a site as `with` says.
pub(super) fn session_in(
    road: Road,
    on: On,
    epic: &[Turn],
    turns: &[Turn],
    part: bool,
    with: With,
) -> (bool, String) {
    let now = tehas_core::time::now();
    let marks = match road {
        Road::Reply => vec![State::NeedsPerson, State::Question],
        Road::Turn => vec![State::Planning],
    };
    let marks = marks.into_iter().map(Mark::State);
    let plan_on = with.plan_on.then_some(Mark::Act(Act::Plan));
    let marks: Vec<_> = marks.chain(plan_on).collect();
    let world = match part && !with.moved {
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
    let mut opened_on = String::new();
    let world = match on {
        On::Label(who) | On::Behind(who) | On::Same(who) | On::Taken(who, _) => {
            let ago = match on {
                On::Label(_) => 499,
                On::Behind(_) => 501,
                On::Taken(_, ago) => ago,
                _ => 500,
            };
            let on_since = if let On::Taken(..) = on { 590 } else { 520 };
            let put_on = credited_mark(&world, plan.clone(), who, now - on_since, PLAN_PIN);
            opened_on = put_on.event_id.clone().unwrap().as_str().to_string();
            let mut off = credited_mark(&world, plan.clone(), FACTORY, now - ago, PLAN_PIN);
            off.what = Happened::Unmarked(plan);
            let world = world.ticket(7, |t| t.seeded(put_on));
            match ago {
                NO_TIME => world,
                _ => world.ticket(7, |t| t.seeded(off)),
            }
        }
        On::Slow => {
            let turns = [("alice", 900, true), (FACTORY, 890, false)];
            let newer = [(MILL, 440, true), (FACTORY, 430, false)];
            let events = turns.into_iter().chain(newer).map(|(who, ago, on)| {
                let mut e = credited_mark(&world, plan.clone(), who, now - ago, PLAN_PIN);
                if !on {
                    e.what = Happened::Unmarked(plan.clone());
                }
                e
            });
            let events: Vec<_> = events.collect();
            world.ticket(7, |t| events.into_iter().fold(t, |t, e| t.seeded(e)))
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
    let world = match with.moved {
        true => moved(world),
        false => world,
    };
    let world = on_epic(world, epic);
    let world = if with.bare {
        world.ticket(5, |t| t.title(BARE))
    } else {
        world
    };
    let world = if with.closed {
        close_epic(world)
    } else {
        world
    };
    if let Some((n, ago)) = with.hold {
        super::held::said_by(&world, n, credited(&world, "alice"), ago, &[HOLD]);
    }
    let from = [From::Epic, From::Comment];
    let from = if with.comments { &from[..] } else { &from[..1] };
    let (w, _served) = host_of(&world, from);
    if with.hold.is_some() {
        super::held::manage(&w);
    }
    if with.read_only {
        // The load takes it from the instance alone.
        let file = w.t().join("instance/instance.env");
        let mut set = std::fs::read_to_string(&file).unwrap();
        set.push_str("TEHAS_READ_ONLY=on\n");
        std::fs::write(&file, set).unwrap();
    }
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
    if let On::ParkOfEpic | On::ParkOfOwn | On::ParkOfComment = on {
        let (at, sum) = ((now - 700).to_string(), wsum());
        let event = match on {
            On::ParkOfEpic => "E-epic-700".to_string(),
            On::ParkOfComment => "4000".to_string(),
            _ => format!("E-alice-{at}"),
        };
        let mut row = vec!["approval-record", "7", "--at", &at, "--by", "alice"];
        row.extend(["--how", "approved", "--label", READY, "--body-sha", &sum]);
        row.extend(["--event-id", &event, "--label-id", "LA_1"]);
        if on == On::ParkOfComment {
            row.extend(["--proof", "comment"]);
        }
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
    if with.named {
        begin.push("--event-id");
        match on {
            On::Label(MILL) | On::Slow | On::ParkOfEpic => {
                begin.extend(["E-epic-700", "--epic", "5"])
            }
            On::ParkOfOwn => begin.push("E-alice-700"),
            _ => begin.push(&opened_on),
        }
    }
    let answered;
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
            if let Some((who, ago)) = with.replied {
                let mut end = vec!["plan-end", "7", "--turn", "1", "--outcome", "finished"];
                end.extend(["--rc", "0", "--session", "abc-123"]);
                answered = (now - ago).to_string();
                let by = who.trim_end_matches("[bot]");
                let reply = ["plan-answer", "7", "--turn", "2", "--by", by, "--at"];
                let posted = vec!["plan-end", "7", "--posted"];
                let mill: &[&str] = if who == MILL { &["--millwright"] } else { &[] };
                verbs.extend([end, posted, [&reply[..], &[&answered], mill].concat()]);
            }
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
        for on in [On::Label("alice"), On::Behind("alice"), On::Same("alice")] {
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

/// A session whose record names the label event it was opened on asks the epic
/// that event is on, open or closed, wherever the issue is a part now: the
/// label taken off that one ends it, and one taken off the new epic does not.
#[test]
fn a_session_ends_with_the_label_of_the_epic_it_began_under() {
    for road in ROADS {
        for on in [On::Label(MILL), On::ParkOfEpic] {
            for closed in [false, true] {
                for (off, goes) in [(&[][..], true), (&[OFF][..], false)] {
                    let with = With {
                        named: true,
                        moved: true,
                        closed,
                        ..With::default()
                    };
                    let (ran, out) = session_in(road, on, off, &[], true, with);
                    assert_eq!(ran, goes, "{road:?} {on:?} {closed}: {out}");
                    let said = format!("{READY} was taken off its epic #5 by 'alice'");
                    assert_eq!(out.contains(&said), !goes, "{road:?} {on:?}: {out}");
                }
            }
        }
    }
}

/// The record says what a session was opened on also where the host's clock was
/// behind the site's by more than the time from the label to the session, and a
/// person's older label on the issue was used up before.
#[test]
fn a_session_on_record_rests_on_its_own_label_whatever_the_host_s_clock_says() {
    for road in ROADS {
        let with = With {
            named: true,
            ..With::default()
        };
        let (ran, out) = session_in(road, On::Slow, &[OFF], &[], true, with);
        assert!(!ran, "{road:?}: {out}");
        has(&out, &format!("{READY} was taken off its epic #5 by"));
    }
}

/// Every time asked of a record that names its label event is the site's. The
/// session of a person's label goes by when the factory took that label off:
/// her swap of ready for it, before that, ends nothing, and a removal after it
/// does, whatever the host's clock said as it opened the session. A history
/// that does not show that moment keeps the session waiting.
#[test]
fn a_session_goes_by_the_times_of_the_site() {
    let ready = ("alice", 700, true);
    for road in ROADS {
        // The host opened it 500 seconds back by its own clock.
        for (taken, off, goes) in [
            (440, 460, true),
            (440, 461, true),
            (440, 440, false),
            (440, 300, false),
            (560, 580, true),
            (560, 530, false),
            (NO_TIME, NO_TIME, false),
        ] {
            let turns = [ready, ("alice", off, false)];
            let turns = if off == NO_TIME { &turns[..1] } else { &turns };
            let with = With {
                named: true,
                ..With::default()
            };
            let on = On::Taken("alice", taken);
            let (ran, out) = session_in(road, on, &[], turns, true, with);
            assert_eq!(ran, goes, "{road:?} {taken} {off}: {out}");
            let unseen = "does not show when the label it was given with was taken up";
            assert_eq!(out.contains(unseen), taken == NO_TIME, "{road:?}: {out}");
        }
    }
}

/// A session that came from the epic goes by the epic's approval.
#[test]
fn a_session_from_an_epic_goes_by_the_time_of_the_epic_s_approval() {
    for road in ROADS {
        for (ago, goes) in [(701, true), (699, false), (510, false), (490, false)] {
            let with = With {
                named: true,
                ..With::default()
            };
            let off = [("alice", ago, false)];
            let (ran, out) = session_in(road, On::Label(MILL), &off, &[], true, with);
            assert_eq!(ran, goes, "{road:?} {ago}: {out}");
        }
    }
}

/// A turn that waited on a person's reply goes by when the site says the reply
/// was given, and not by when the host took it.
#[test]
fn a_turn_that_waited_goes_by_the_time_of_the_reply() {
    for (replied, off, goes) in [(470, 480, true), (470, 470, false), (520, 510, false)] {
        for (named, who) in [(true, MILL), (true, "alice"), (false, "alice")] {
            let with = With {
                named,
                replied: Some(("alice", replied)),
                ..With::default()
            };
            let turns = [(MILL, 690, true), ("alice", off, false)];
            let (ran, out) = session_in(Road::Turn, On::Label(who), &[], &turns, true, with);
            assert_eq!(ran, goes, "{replied} {off} {named} {who}: {out}");
        }
    }
}

/// A host that only reads never takes the label off that opened a session: its
/// waited turn runs while that label is on, and not once it is gone, or ready
/// was taken off or a comment holds the issue since. On any other host a label
/// that nobody took up is a doubt, and the turn waits.
#[test]
fn a_turn_that_waited_on_a_host_that_only_reads_goes_by_the_label_it_leaves_on() {
    let on = On::Taken("alice", NO_TIME);
    for (read_only, plan_on, turns, hold, goes) in [
        (true, true, &[][..], None, true),
        (false, true, &[], None, false),
        (true, false, &[], None, false),
        (true, true, &[OFF], None, false),
        (true, true, &[], Some((7, 300)), false),
    ] {
        let with = With {
            named: true,
            read_only,
            plan_on,
            hold,
            ..With::default()
        };
        let (ran, out) = session_in(Road::Turn, on, &[], turns, true, with);
        let case = format!("{read_only} {plan_on} {turns:?} {hold:?}: {out}");
        assert_eq!(ran, goes, "{case}");
    }
    // The label taken off the epic ends the session that came from it.
    let with = With {
        named: true,
        read_only: true,
        ..With::default()
    };
    let (ran, out) = session_in(Road::Turn, On::Label(MILL), &[OFF], &[], true, with);
    assert!(!ran, "{out}");
}

/// Only a person's reply moves that time: the label taken off before the
/// millwright's reply was given ends the session as before.
#[test]
fn a_turn_that_waited_on_the_millwright_s_reply_goes_by_the_session_s_own_time() {
    for (by, off, goes) in [
        ("alice", Some(480), true),
        (MILL, Some(480), false),
        (MILL, None, true),
    ] {
        for who in [MILL, "alice"] {
            let with = With {
                named: true,
                replied: Some((by, 470)),
                ..With::default()
            };
            let on = (MILL, 690, true);
            let turns: Vec<Turn> = (std::iter::once(on))
                .chain(off.map(|ago| ("alice", ago, false)))
                .collect();
            let (ran, out) = session_in(Road::Turn, On::Label(who), &[], &turns, true, with);
            assert_eq!(ran, goes, "{by} {off:?} {who}: {out}");
        }
    }
}

/// A session opened for a park names no label event where its cycle began on a
/// comment. It goes by when the site says the comment was written, whatever the
/// host's clock said as it opened the session, 500 seconds back by its own, and
/// whether or not the host takes such an approval still.
#[test]
fn a_session_of_a_park_goes_by_the_time_of_the_comment_its_cycle_began_on() {
    for road in ROADS {
        for comments in [true, false] {
            for (off, goes) in [
                (None, true),
                (Some(490), false),
                (Some(510), false),
                (Some(690), false),
                (Some(710), true),
            ] {
                let with = With {
                    comments,
                    ..With::default()
                };
                let on = (MILL, 720, true);
                let turns: Vec<Turn> = (std::iter::once(on))
                    .chain(off.map(|ago| ("alice", ago, false)))
                    .collect();
                let (ran, out) = session_in(road, On::ParkOfComment, &[], &turns, false, with);
                assert_eq!(ran, goes, "{road:?} {comments} {off:?}: {out}");
            }
        }
    }
}

/// Such a session of an epic's part rests on the comment on the part and not on
/// the epic, whether or not the host takes an approval by comment still: what
/// ends or holds the epic ends nothing of it, and the label put on the epic
/// again brings nothing back that was ended or held on the part.
#[test]
fn a_session_of_a_comment_on_a_part_does_not_follow_the_epic() {
    let again = [("alice", 200, true)];
    // The labels of the epic and of the part, the hold, and whether it goes on.
    type Case<'a> = (&'a [Turn], &'a [Turn], Option<(u64, i64)>, bool);
    let went: [Case<'_>; 6] = [
        (&again, &[], Some((7, 300)), false),
        (&[], &[], None, true),
        (&[OFF], &[], None, true),
        (&[], &[], Some((5, 300)), true),
        (&again, &[OFF], None, false),
        (&[], &again, Some((7, 300)), true),
    ];
    for road in ROADS {
        for comments in [true, false] {
            for (epic, turns, hold, goes) in went {
                let with = With {
                    hold,
                    comments,
                    ..With::default()
                };
                let (ran, out) = session_in(road, On::ParkOfComment, epic, turns, true, with);
                let case = format!("{road:?} {comments} {epic:?} {turns:?} {hold:?}: {out}");
                assert_eq!(ran, goes, "{case}");
                lacks(&out, "epic #5");
            }
        }
    }
}

/// The poll writes what a session was opened on: the label event of the epic
/// for the millwright's label, and a person's own on the issue; and with an
/// answer when the site says it was given.
#[test]
fn a_poll_records_what_a_session_was_opened_on_and_when_a_reply_was_given() {
    for (who, epic) in [
        (MILL, serde_json::json!(5)),
        ("alice", serde_json::Value::Null),
    ] {
        let world = site_with(&[Mark::Act(Act::Plan)], From::Epic, &[600], &[]);
        let now = tehas_core::time::now();
        let asked = credited_mark(&world, plan_mark(&world), who, now - 100, PLAN_PIN);
        let own = asked.event_id.clone().unwrap().as_str().to_string();
        let ready = Mark::Act(Act::Approve);
        let world = world.ticket(7, |t| t.seeded(asked));
        let world = world.ticket(8, |t| t.title("Eight").mark(ready));
        let (w, _served) = host(&world, From::Epic);
        pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
        let out = w.poll().out;
        let kept = &w.row(&["plan-show", "7"])["planning"];
        let event = if who == MILL { "E-epic-600" } else { &own };
        assert_eq!(kept["event_id"], event, "{who}: {out}");
        assert_eq!(kept["epic_issue"], epic, "{who}: {out}");
    }
    let (w, _served, world) = asking("alice", &[]);
    let given = tehas_core::time::now();
    let out = w.poll().out;
    let kept = &w.row(&["plan-show", "7"])["planning"]["answers"][0];
    let at = kept["at"].as_i64().unwrap_or_default();
    assert!((given - 60..given - 40).contains(&at), "{kept} {out}");
    drop(world);
}
