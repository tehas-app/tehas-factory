//! `tehas:ready` taken off an issue ends an approval that came from its epic
//! or from a comment, on real polls: the label put on again by the millwright
//! or by the factory starts nothing on it. A hold comment newer than such an
//! approval ends it too.

mod common;
#[path = "taken_off/epic.rs"]
mod epic;
#[path = "taken_off/finish.rs"]
mod finish;
#[path = "taken_off/gone.rs"]
mod gone;
#[path = "taken_off/held.rs"]
mod held;
#[path = "taken_off/held_epic.rs"]
mod held_epic;
#[path = "taken_off/ids.rs"]
mod ids;
#[path = "taken_off/ids_doubt.rs"]
mod ids_doubt;
#[path = "taken_off/ids_edit.rs"]
mod ids_edit;
#[path = "taken_off/ids_newer.rs"]
mod ids_newer;
#[path = "taken_off/ids_no_room.rs"]
mod ids_no_room;
#[path = "taken_off/outage_text.rs"]
mod outage_text;
#[path = "taken_off/refused.rs"]
mod refused;
#[path = "taken_off/refused_ids.rs"]
mod refused_ids;
#[path = "taken_off/split_tracker.rs"]
mod split_tracker;

use common::*;
use tehas_core::home::{Home, State as Kept};
use tehas_dispatch::text::plan_sum_of;
use tehas_ports::{Act, At, Happened, Mark, State};

const FACTORY: &str = "tehas-bot[bot]";
const MILL: &str = "mill[bot]";
const BLOCKED_PIN: &str = "LA_act_block";

/// Where alice's approval of issue 7 came from, 600 seconds ago.
#[derive(Clone, Copy, Debug, PartialEq)]
enum From {
    /// Her `tehas:ready` on epic 5.
    Epic,
    /// Her comment that names the sum of the text.
    Comment,
}

/// One change of `tehas:ready` on issue 7: who, how many seconds ago, and
/// whether it went on.
type Turn = (&'static str, i64, bool);

/// The seconds of a turn that the site gives no time for.
const NO_TIME: i64 = 0;

type Fake = tehas_ports::fake::World;

/// Two polls over issue 7 after `turns`, with alice's approvals `ago`
/// seconds back. What started, what the first poll said, what the second
/// said, and the notes on the issue after both.
fn polled(from: From, approved: &[i64], turns: &[Turn]) -> (String, String, String, Vec<String>) {
    let world = site(from, approved, turns);
    let (w, _served) = host(&world, from);
    let first = w.poll().out;
    let second = w.poll().out;
    (w.started(), first, second, said_of(&world, 7))
}

/// The site of [`polled`], issue 7 carrying `tehas:ready`.
fn site(from: From, approved: &[i64], turns: &[Turn]) -> Fake {
    site_with(&[Mark::Act(Act::Approve)], from, approved, turns)
}

/// An issue that does not carry the label its last turn put on is one that the
/// factory took it off, as a start does: that turn. None where the last took it
/// off, and where nothing says which was the last.
fn taken_since(turns: &[Turn]) -> Option<Turn> {
    let &(_, ago, on) = turns.iter().filter(|t| t.1 > 0).min_by_key(|t| t.1)?;
    let alone = turns.iter().filter(|t| t.1 == ago).count() == 1;
    (on && alone).then_some((FACTORY, ago - 1, false))
}

/// The same with the marks of `carried` on issue 7.
fn site_with(carried: &[Mark], from: From, approved: &[i64], turns: &[Turn]) -> Fake {
    let now = tehas_core::time::now();
    let clock = tehas_ports::fake::Clock::new(At::new(now - 1000));
    let site = default_world().on_clock(clock.clone());
    let ready = Mark::Act(Act::Approve);
    site.board_id(&ready, READY_PIN);
    site.board_id(&Mark::Act(Act::Block), BLOCKED_PIN);
    let turn = |&(who, ago, on): &Turn| {
        let mut e = credited_mark(&site, ready.clone(), who, now - ago, READY_PIN);
        if who.is_empty() {
            e.by = None;
        }
        if !on {
            e.what = Happened::Unmarked(ready.clone());
            e.event_id = Some(tehas_ports::EventId::new(format!("E-off-{who}-{ago}")));
        }
        if ago == NO_TIME {
            e.at = None;
        }
        e
    };
    let taken = taken_since(turns).filter(|_| !carried.contains(&ready));
    let events: Vec<_> = turns.iter().chain(&taken).map(turn).collect();
    let on_epic: Vec<_> = approved
        .iter()
        .map(|ago| {
            let mut e = turn(&("alice", *ago, true));
            e.event_id = Some(tehas_ports::EventId::new(format!("E-epic-{ago}")));
            e
        })
        .collect();
    let alice = credited(&site, "alice");
    let mut world = site.ticket(7, |t| {
        let t = t.title("Seven").text("Words.").author("alice");
        let t = carried.iter().fold(t, |t, m| t.mark(m.clone()));
        events.into_iter().fold(t, |t, e| t.seeded(e))
    });
    match from {
        From::Epic => {
            let part = world.key(7);
            world = world.ticket(5, |t| {
                let t = t.title("Five").text("The epic.").part(part);
                on_epic.into_iter().fold(t, |t, e| t.seeded(e))
            });
        }
        From::Comment => {
            let sum = plan_sum_of("Seven", "Words.");
            for ago in approved {
                clock.set(At::new(now - ago));
                let line = format!("Start #7 on {sum}");
                let by = alice.clone();
                world = world.blueprint(7, |b| b.comment_as(by, &line));
            }
        }
    }
    clock.set(At::new(now));
    world
}

/// A host of one slot over `world`, with the setting `from` needs and a
/// second app as the millwright.
fn host(world: &Fake, from: From) -> (World, tehas_adapter_api::serve::Served) {
    host_of(world, &[from])
}

/// The same with the settings of every one of `from`.
fn host_of(world: &Fake, from: &[From]) -> (World, tehas_adapter_api::serve::Served) {
    let fake = tehas_ports::fake::FakeSite::new(world);
    let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(fake)));
    host_on(site, world, from)
}

/// The same over `site`, a site of `world`.
fn host_on(
    site: std::sync::Arc<dyn tehas_ports::Site>,
    world: &Fake,
    from: &[From],
) -> (World, tehas_adapter_api::serve::Served) {
    carried_as_on_record(world);
    let (w, served) = served_over(site, world, "taken-off", 1);
    set_up(&w, world, from, 1);
    pin_ready(&w);
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let mut kept = std::fs::read_to_string(&ids).unwrap();
    kept.push_str(&format!("{MILL} {}\n", uid(MILL)));
    std::fs::write(&ids, kept).unwrap();
    (w, served)
}

/// The title of an epic 5 that does not carry what its history has on.
const BARE: &str = "Five, bare";

/// Marks epic 5 with the label that its history has on, as the site shows it,
/// but for a [`BARE`] one.
fn carried_as_on_record(world: &Fake) {
    use tehas_ports::{Actor, Caller, Scope, Site as _, TicketKey, Window, ALL_MAX};
    let site = tehas_ports::fake::FakeSite::new(world);
    let by = Actor::Ours(Scope::Full);
    let mut tickets = site.tickets(&by, Caller::new("test")).unwrap();
    let five = TicketKey::Number(std::num::NonZeroU64::new(5).unwrap());
    let depth = tehas_ports::Depth::Cut { notes: 0 };
    let epic = tickets.ticket(&five, depth, None);
    if epic.is_ok_and(|t| t.digest.title == BARE) {
        return;
    }
    let Ok(took) = tickets.history(&five, Window::Whole(ALL_MAX), None) else {
        return;
    };
    let ready = Mark::Act(Act::Approve);
    let mut turns: Vec<_> = (took.items.iter())
        .filter(|e| {
            e.what == Happened::Marked(ready.clone()) || e.what == Happened::Unmarked(ready.clone())
        })
        .collect();
    turns.sort_by_key(|e| e.at.map(|at| at.secs()));
    if turns
        .last()
        .is_some_and(|e| e.what == Happened::Marked(ready.clone()))
    {
        let _ = world.clone().ticket(5, |t| t.mark(ready));
    }
}

/// How many the demand says wait beside the epic 5 itself, which counts where
/// it carries the label.
fn waiting(w: &World, epic: bool) -> i64 {
    let text = std::fs::read_to_string(w.demand_file()).unwrap();
    let demand: serde_json::Value = serde_json::from_str(&text).unwrap();
    demand["waiting"].as_i64().unwrap() - i64::from(epic)
}

/// The settings of [`host_on`], for a host of `slots`.
fn set_up(w: &World, world: &Fake, from: &[From], slots: u32) {
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mut set = vec![&*repo, &*tree, "TEHAS_MILLWRIGHT_APP=mill[bot]"];
    set.extend(from.iter().map(|from| match from {
        From::Epic => "TEHAS_MILLWRIGHT_EPICS=on",
        From::Comment => "TEHAS_COMMENT_APPROVAL=on",
    }));
    w.slots(slots, &set);
}

/// `world` with alice's approval comment on issue 7, `ago` seconds back.
fn commented(world: Fake, ago: i64) -> Fake {
    let clock = world.clock();
    let now = clock.now();
    clock.set(At::new(tehas_core::time::now() - ago));
    let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
    let by = credited(&world, "alice");
    let world = world.blueprint(7, |b| b.comment_as(by, &line));
    clock.set(now);
    world
}

/// The label as it was put on after the approval, and never taken off.
#[test]
fn an_approval_of_the_epic_or_by_comment_starts_the_issue_while_the_label_stays_on() {
    for (from, by) in [
        (From::Epic, MILL),
        (From::Comment, MILL),
        (From::Comment, FACTORY),
    ] {
        let (started, out, _, _) = polled(from, &[600], &[(by, 500, true)]);
        assert_eq!(started, "7 ", "{from:?} {by}: {out}");
    }
}

#[test]
fn a_part_whose_label_a_person_took_off_starts_nothing_on_its_epic_s_approval() {
    let turns = [(MILL, 500, true), ("alice", 400, false), (MILL, 100, true)];
    let (started, out, _, _) = polled(From::Epic, &[600], &turns);
    assert_eq!(started, "", "{out}");
}

#[test]
fn an_issue_whose_label_a_person_took_off_starts_nothing_on_an_older_comment() {
    for again in [FACTORY, MILL] {
        let turns = [
            (again, 500, true),
            ("alice", 400, false),
            (again, 100, true),
        ];
        let (started, out, _, _) = polled(From::Comment, &[600], &turns);
        assert_eq!(started, "", "{again}: {out}");
    }
}

/// Every account but the factory's own ends it, one the history does not
/// name too, and so does a removal in the second of the approval.
#[test]
fn a_removal_by_any_account_but_the_factory_s_ends_the_approval() {
    for from in [From::Epic, From::Comment] {
        for (who, ago) in [(MILL, 400), ("carol", 400), ("", 400), ("alice", 600)] {
            let turns = [(MILL, 700, true), (who, ago, false), (MILL, 100, true)];
            let (started, out, _, _) = polled(from, &[600], &turns);
            assert_eq!(started, "", "{from:?} {who} {ago}: {out}");
        }
        for (who, ago) in [(FACTORY, 400), ("alice", 601)] {
            let turns = [(MILL, 700, true), (who, ago, false), (MILL, 100, true)];
            let (started, out, _, _) = polled(from, &[600], &turns);
            assert_eq!(started, "7 ", "{from:?} {who} {ago}: {out}");
        }
    }
}

/// Her own label on the issue after the removal, or a newer approval, brings
/// it back; the label of an account that may not approve does not.
#[test]
fn only_a_person_s_later_approval_brings_the_ended_one_back() {
    let off = ("alice", 400, false);
    for from in [From::Epic, From::Comment] {
        let turns = [off, (MILL, 100, true)];
        let (started, out, _, _) = polled(from, &[600, 200], &turns);
        assert_eq!(started, "7 ", "{from:?} approved anew: {out}");
        for (who, want) in [("alice", "7 "), ("carol", ""), (FACTORY, "")] {
            let turns = [
                off,
                (who, 300, true),
                (FACTORY, 200, false),
                (MILL, 100, true),
            ];
            let (started, out, _, _) = polled(from, &[600], &turns);
            assert_eq!(started, want, "{from:?} {who}: {out}");
        }
        let turns = [
            off,
            ("alice", 300, true),
            ("alice", 200, false),
            (MILL, 100, true),
        ];
        let (started, out, _, _) = polled(from, &[600], &turns);
        assert_eq!(started, "", "{from:?} taken off once more: {out}");
    }
}

/// The issue and the log say once that the approval ended and what brings it
/// back; the label comes off, and the next poll says nothing more.
#[test]
fn an_ended_approval_is_said_once_with_what_brings_it_back() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    let ready = tehas_core::label_pins::GRANTING[0];
    for (from, line, anew) in [
        (
            From::Epic,
            "was taken off this issue by alice after that approval, which ended it for this issue",
            "on the epic again approves its sub-issues",
        ),
        (
            From::Comment,
            "its ready label was taken off after its approval comment, which ended that approval",
            "Tehas will not start this issue on its approval comment",
        ),
    ] {
        let (_, first, second, said) = polled(from, &[600], &turns);
        assert_eq!(first.matches(line).count(), 1, "{from:?}: {first}");
        lacks(&second, line);
        let told: Vec<_> = said.iter().filter(|s| s.contains(anew)).collect();
        assert_eq!(told.len(), 1, "{from:?}: {said:?}");
        has(told[0], &format!("applies `{ready}`"));
        assert!(!told[0].contains("new comment"), "{told:?}");
    }
}

/// Once the label is off again a new comment starts nothing, so the issue
/// names the label as the way back, and that one starts it.
#[test]
fn after_a_refusal_the_label_and_not_a_new_comment_brings_the_approval_back() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    let ready = Mark::Act(Act::Approve);
    for anew in [false, true] {
        let world = site(From::Comment, &[600], &turns);
        let (w, _served) = host(&world, From::Comment);
        w.poll();
        let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
        let by = credited(&world, "alice");
        let world = world.blueprint(7, |b| b.comment_as(by, &line));
        if anew {
            let now = world.clock().now().secs() + 1;
            let mark = credited_mark(&world, ready.clone(), "alice", now, READY_PIN);
            world.ticket(7, |t| t.mark(ready.clone()).seeded(mark));
        }
        let out = w.poll().out;
        assert_eq!(w.started(), if anew { "7 " } else { "" }, "{anew}: {out}");
    }
}

/// An issue whose comment ended and whose epic was approved after the removal
/// starts on the epic, and is not told that it will not start.
#[test]
fn an_ended_comment_is_not_said_where_the_epic_starts_the_issue() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    for (epic, started, said) in [(200, "7 ", 0), (500, "", 1)] {
        let world = commented(site(From::Epic, &[epic], &turns), 600);
        let (w, _served) = host_of(&world, &[From::Epic, From::Comment]);
        let out = w.poll().out;
        assert_eq!(w.started(), started, "{epic}: {out}");
        let told = said_of(&world, 7);
        let told = told.iter().filter(|s| s.contains("approval comment"));
        assert_eq!(told.count(), said, "{epic}: {out}");
    }
}

/// An epic starts the first cycle of an issue alone. Where the issue had one,
/// the log names the comment that ended beside the label that comes off.
#[test]
fn an_ended_comment_is_named_where_the_epic_starts_no_second_cycle() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    let world = site(From::Epic, &[200], &turns);
    let clock = world.clock();
    let now = clock.now();
    clock.set(At::new(now.secs() - 600));
    let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
    let by = credited(&world, "alice");
    let world = world.blueprint(7, |b| b.comment_as(by, &line));
    clock.set(now);
    let (w, _served) = host_of(&world, &[From::Epic, From::Comment]);
    w.t_approve(7, "alice", "approved", now.secs() - 900, &[]);
    w.t_started(7, Some(now.secs() - 800), &[]);
    let ended = w.sh(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 --status failed",
    );
    assert_eq!(ended.rc, 0, "{}", ended.out);
    let out = w.poll().out;
    assert_eq!(w.started(), "", "{out}");
    let named = "skip #7: its ready label was taken off after its approval comment";
    assert_eq!(out.matches(named).count(), 1, "{out}");
}

/// A history the site gives without its end shows no removal, and starts
/// nothing.
#[test]
fn a_history_that_was_not_read_whole_starts_nothing() {
    let ready = Mark::Act(Act::Approve);
    for from in [From::Epic, From::Comment] {
        let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
        let world = site(from, &[600], &[(MILL, 100, true)]);
        let from_at = At::new(tehas_core::time::now() - 100_000);
        let world = world.ticket(7, |t| t.events(past, from_at));
        let (w, _served) = host(&world, from);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{from:?}: {out}");
        // Read whole, but with a removal that has no time.
        let mut off = credited_mark(&world, ready.clone(), "alice", 0, READY_PIN);
        off.what = Happened::Unmarked(ready.clone());
        off.at = None;
        let world = site(from, &[600], &[(MILL, 100, true)]).ticket(7, |t| t.seeded(off));
        let (w, _served) = host(&world, from);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{from:?}: {out}");
    }
}

/// With the one slot taken, the issue waits for room while its approval
/// stands, and is not counted once that ended.
#[test]
fn an_issue_whose_approval_ended_is_not_counted_as_one_that_waits_for_room() {
    for from in [From::Epic, From::Comment] {
        for (turns, want) in [
            (vec![(MILL, 100, true)], 1),
            (vec![("alice", 400, false), (MILL, 100, true)], 0),
        ] {
            let world = site(from, &[600], &turns);
            let (w, _served) = host(&world, from);
            w.hold(9);
            let out = w.poll().out;
            assert_eq!(w.started(), "", "{from:?}: {out}");
            let count = waiting(&w, from == From::Epic);
            assert_eq!(count, want, "{from:?} {turns:?}: {out}");
        }
    }
}

/// The millwright's planning label rests on the same approval of the epic.
#[test]
fn a_part_whose_label_a_person_took_off_gets_no_planning_session_on_its_epic() {
    for (turns, want) in [(vec![], true), (vec![("alice", 400, false)], false)] {
        let world = site_with(&[Mark::Act(Act::Plan)], From::Epic, &[600], &turns);
        let plan = plan_mark(&world);
        let now = tehas_core::time::now();
        let asked = credited_mark(&world, plan, MILL, now - 100, PLAN_PIN);
        // The ready label stands among the labels a poll reads by an issue
        // that carries it.
        let ready = Mark::Act(Act::Approve);
        let world = world
            .ticket(7, |t| t.seeded(asked))
            .ticket(8, |t| t.title("Eight").mark(ready));
        let (w, _served) = host(&world, From::Epic);
        let words = tehas_core::label_pins::GRANTING;
        pins_saved(&w, &[(words[0], READY_PIN), (words[1], PLAN_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.plan_calls().contains('7'), want, "{turns:?}: {out}");
        assert_eq!(w.started(), "", "{out}");
    }
}

/// The comment approves a blocked issue whose blocker is closed too, and
/// taking the ready label off ends it there as well.
#[test]
fn a_blocked_issue_whose_ready_label_came_off_after_the_comment_starts_nothing() {
    let words = tehas_core::label_pins::GRANTING;
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    for (turns, want) in [(vec![], "7 "), (vec![("alice", 400, false)], "")] {
        let world = site_with(&[Mark::Act(Act::Block)], From::Comment, &[600], &turns);
        let blocked = Mark::Act(Act::Block);
        let now = tehas_core::time::now();
        let held = credited_mark(&world, blocked, MILL, now - 100, BLOCKED_PIN);
        let ready = Mark::Act(Act::Approve);
        let world = world
            .ticket(7, |t| {
                let marker = format!("<!-- {word} by=12 -->");
                t.seeded(held).note(10, "alice", At::new(now - 90), &marker)
            })
            .ticket(8, |t| t.title("Eight").mark(ready))
            .ticket(12, |t| {
                t.title("Twelve").closed(tehas_ports::CloseReason::Done)
            });
        let (w, _served) = host(&world, From::Comment);
        pins_saved(&w, &[(words[0], READY_PIN), (word, BLOCKED_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.started(), want, "{turns:?}: {out}");
    }
}

/// With the one slot taken, an issue whose comment ended is counted while its
/// epic, approved after the removal, stands over it, and not on an epic
/// approved before the removal.
#[test]
fn an_issue_whose_comment_ended_is_counted_only_where_its_epic_approves_it() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    for (epic, want) in [(200, 1), (500, 0)] {
        let world = commented(site(From::Epic, &[epic], &turns), 600);
        let (w, _served) = host_of(&world, &[From::Epic, From::Comment]);
        w.hold(9);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{epic}: {out}");
        assert_eq!(waiting(&w, true), want, "{epic}: {out}");
    }
}

/// An ended comment is said on an issue no epic stands over, the setting for
/// the epics on or not.
#[test]
fn an_ended_comment_is_said_where_no_epic_stands_over_the_issue() {
    let turns = [("alice", 400, false), (MILL, 100, true)];
    for on in [&[From::Comment][..], &[From::Epic, From::Comment]] {
        let world = site(From::Comment, &[600], &turns);
        let (w, _served) = host_of(&world, on);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{on:?}: {out}");
        let told = said_of(&world, 7);
        let told = told.iter().filter(|s| s.contains("approval comment"));
        assert_eq!(told.count(), 1, "{on:?}: {out}");
    }
}

const HOLD: &str = "<!-- industry:hold by=alice -->";

/// A comment on issue 7 by `who`, `ago` seconds back.
fn comments(world: Fake, who: &str, ago: i64, texts: &[&str]) -> Fake {
    let now = tehas_core::time::now();
    let mut by = credited(&world, who);
    if who.ends_with("[bot]") {
        by.kind = tehas_ports::AccountKind::Bot;
    }
    let clock = world.clock();
    clock.set(At::new(now - ago));
    let world = world.blueprint(7, |b| {
        (texts.iter()).fold(b, |b, text| b.comment_as(by.clone(), text))
    });
    clock.set(At::new(now));
    world
}

/// The first poll over `world` on a host a program manages: what started,
/// and what the poll said.
fn managed(world: &Fake, from: From) -> (String, String) {
    let (w, _served) = host(world, from);
    w.env("TEHAS_MANAGER_NAME", "industry");
    let out = w.poll().out;
    (w.started(), out)
}

/// The same after one comment, the label on the issue all the while.
fn after_comment(from: From, who: &str, ago: i64, text: &str) -> (String, String) {
    let world = site(from, &[600], &[(MILL, 100, true)]);
    managed(&comments(world, who, ago, &[text]), from)
}

#[test]
fn a_hold_comment_ends_an_older_approval_while_the_label_is_still_on() {
    for from in [From::Epic, From::Comment] {
        for (who, ago, want) in [
            ("alice", 400, ""),
            ("alice", 600, ""),
            ("alice", 601, "7 "),
            (FACTORY, 400, ""),
            (MILL, 400, ""),
            ("another[bot]", 400, ""),
        ] {
            let (started, out) = after_comment(from, who, ago, HOLD);
            assert_eq!(started, want, "{from:?} {who} {ago}: {out}");
        }
    }
}

#[test]
fn a_hold_marker_whose_rest_does_not_read_holds_and_another_marker_does_not() {
    for from in [From::Epic, From::Comment] {
        for (text, want) in [
            ("\n > <!-- industry:hold by=", ""),
            ("<!-- industry:hold -->", ""),
            ("<!-- industry:hold-uncounted by=alice -->", "7 "),
        ] {
            let (started, out) = after_comment(from, "alice", 400, text);
            assert_eq!(started, want, "{from:?} {text:?}: {out}");
        }
    }
}

/// Her own label or a newer approval lifts the hold; the millwright's label
/// and the factory's do not.
#[test]
fn only_a_person_s_later_approval_lifts_a_hold() {
    for from in [From::Epic, From::Comment] {
        for (approved, who, want) in [
            (vec![600, 200], MILL, "7 "),
            (vec![600], "alice", "7 "),
            (vec![600], MILL, ""),
            (vec![600], FACTORY, ""),
        ] {
            let turns = [(who, 300, true), (FACTORY, 200, false), (MILL, 100, true)];
            let world = comments(site(from, &approved, &turns), "alice", 400, &[HOLD]);
            let (started, out) = managed(&world, from);
            assert_eq!(started, want, "{from:?} {approved:?} {who}: {out}");
        }
    }
}

#[test]
fn a_hold_under_more_than_a_hundred_newer_comments_is_read() {
    for from in [From::Epic, From::Comment] {
        let world = site(from, &[600], &[(MILL, 100, true)]);
        let world = comments(world, "alice", 500, &[HOLD]);
        let world = comments(world, "carol", 400, &["Words."; 150]);
        let (started, out) = managed(&world, from);
        assert_eq!(started, "", "{from:?}: {out}");
    }
}

/// Comments that could not be read, or are more than one read takes, are a
/// doubt: the issue keeps its label and waits, and the log says why.
#[test]
fn comments_not_read_whole_start_nothing_and_the_log_says_why() {
    let past = tehas_ports::ALL_MAX.get() as usize + 1;
    for from in [From::Epic, From::Comment] {
        for unread in [true, false] {
            let world = site(from, &[600], &[(MILL, 100, true)]);
            let world = if unread {
                world.fail_comments(7);
                world
            } else {
                comments(world, "carol", 400, &vec!["Words."; past])
            };
            let (started, out) = managed(&world, from);
            assert_eq!(started, "", "{from:?} {unread}: {out}");
            has(&out, "#7");
            has(&out, "could not be read");
            assert_eq!(said_of(&world, 7), Vec::<String>::new(), "{out}");
        }
    }
}

/// A host no program manages asks for no hold: a read that would fail holds
/// nothing there.
#[test]
fn a_host_no_program_manages_reads_no_comments_for_a_hold() {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    world.fail_comments(7);
    let (w, _served) = host(&world, From::Epic);
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// The label comes off and the issue says once what brings the approval
/// back. With no room nothing asks an epic's part for a hold, and it counts
/// as waiting; an issue whose comments were read for its approval does not.
#[test]
fn a_held_issue_says_so_once_and_counts_as_waiting_until_it_was_asked() {
    let ready = tehas_core::label_pins::GRANTING[0];
    for (from, line, count) in [
        (From::Epic, "holds this issue since", 1),
        (
            From::Comment,
            "a comment that holds the issue came after it",
            0,
        ),
    ] {
        let world = site(from, &[600], &[(MILL, 100, true)]);
        let world = comments(world, "alice", 400, &[HOLD]);
        let (w, _served) = host(&world, from);
        w.env_always("TEHAS_MANAGER_NAME", "industry");
        w.hold(9);
        let out = w.poll().out;
        assert_eq!(waiting(&w, from == From::Epic), count, "{from:?}: {out}");
        w.release();
        w.poll();
        w.poll();
        let said = said_of(&world, 7);
        let told: Vec<_> = said.iter().filter(|s| s.contains(line)).collect();
        assert_eq!(told.len(), 1, "{from:?}: {said:?}");
        has(told[0], &format!("applies `{ready}`"));
        assert_eq!(w.started(), "", "{from:?}");
    }
}

/// One poll over issue 7, whose cycle started 500 seconds ago on alice's
/// approval and parked: ended as `end` says and parked for `reason`, so the
/// store owes it what a poll starts with no act of a person. `turns` came on
/// the issue, which carries `tehas:ready` no more, and `past` older events.
/// The host, how often the store says it was spent, and what the poll said.
fn after_a_park(from: From, park: (&str, &str), turns: &[Turn], past: u32) -> (World, u64, String) {
    parked_on(from, READY, &[], park, turns, past, true)
}

/// The names of the labels that approve a start.
const READY: &str = tehas_core::label_pins::GRANTING[0];
const BLOCKED: &str = tehas_core::label_pins::GRANTING[4];

/// The factory's own login is gone from this host.
fn login_gone(w: &World) {
    w.env("TEHAS_BOT_LOGIN", "");
    let file = Home::new(&w.home).state(Kept::BotLogin);
    if file.exists() {
        std::fs::remove_file(file).unwrap();
    }
}

/// [`after_a_park`], the approval on record given with the label `root` and
/// `blocked` the turns of `tehas:blocked` on the issue. `known` is whether
/// the factory's own login is.
fn parked_on(
    from: From,
    root: &str,
    blocked: &[Turn],
    (end, reason): (&str, &str),
    turns: &[Turn],
    past: u32,
    known: bool,
) -> (World, u64, String) {
    let (w, _served, _) = parked(from, root, blocked, (end, reason), turns, past);
    if !known {
        login_gone(&w);
    }
    let out = w.poll().out;
    let spent = spent(&w);
    (w, spent, out)
}

/// How often the store says the retry of issue 7's park was spent.
fn spent(w: &World) -> u64 {
    let retries = &w.row(&["park-show", "7"])["park"]["retries"];
    retries.as_u64().unwrap_or(1)
}

/// The host of [`parked_on`] before its poll, and its site.
fn parked(
    from: From,
    root: &str,
    blocked: &[Turn],
    park: (&str, &str),
    turns: &[Turn],
    past: u32,
) -> (World, tehas_adapter_api::serve::Served, Fake) {
    parked_in(from, (root, None), blocked, park, turns, past, |w| w)
}

/// The account and the kind of an approval that `tehas start` gave.
const HOST: &str = "host";

/// [`parked`] in the world that `more` makes of it, the approval on record
/// given with the label event `event` where one is named, or by the host where
/// `root` is [`HOST`].
fn parked_in(
    from: From,
    (root, event): (&str, Option<&str>),
    blocked: &[Turn],
    (end, reason): (&str, &str),
    turns: &[Turn],
    past: u32,
    more: impl FnOnce(Fake) -> Fake,
) -> (World, tehas_adapter_api::serve::Served, Fake) {
    let parked = [State::NeedsPerson, State::Question].map(Mark::State);
    let now = tehas_core::time::now();
    let question = park_body(&[" ", " "]);
    let world = site_with(&parked, from, &[600], turns)
        .ticket(7, |t| {
            t.note(4001, FACTORY, At::new(now - 450), &question)
                .events(past, At::new(now - 100_000))
        })
        // The ready label stands among the labels a poll reads by an issue
        // that carries it.
        .ticket(8, |t| {
            let t = t.title("Eight").mark(Mark::Act(Act::Approve));
            t.mark(Mark::Act(Act::Block))
        });
    let block = Mark::Act(Act::Block);
    let taken = taken_since(blocked);
    let on_seven = blocked.iter().chain(&taken).map(|(who, ago, on)| {
        let mut e = credited_mark(&world, block.clone(), who, now - ago, BLOCKED_PIN);
        e.event_id = Some(tehas_ports::EventId::new(format!("E-b-{who}-{ago}-{on}")));
        if !on {
            e.what = Happened::Unmarked(block.clone());
        }
        e
    });
    let world = world
        .clone()
        .ticket(7, |t| on_seven.fold(t, |t, e| t.seeded(e)));
    let plan = tehas_core::label_pins::GRANTING[1];
    let world = match root == plan {
        true => {
            let e = credited_mark(&world, plan_mark(&world), "alice", now - 600, PLAN_PIN);
            world.ticket(7, |t| t.seeded(e))
        }
        false => world,
    };
    let world = more(world);
    let (w, served) = host(&world, from);
    pins_saved(&w, &[(READY, READY_PIN), (BLOCKED, BLOCKED_PIN)]);
    let brief = w.home.join("lib/refine-brief.md");
    std::fs::create_dir_all(brief.parent().unwrap()).unwrap();
    std::fs::write(&brief, "Refine it.\n").unwrap();
    let at = (now - 600).to_string();
    let sum = wsum();
    let mut row = vec!["approval-record", "7", "--at", &at, "--by", "alice"];
    row.extend(["--how", "approved", "--label", root, "--body-sha", &sum]);
    // The event the approval was given with: a label of alice's on the issue
    // itself where it has one, or hers on the epic.
    let own = format!("E-alice-{at}");
    let event = event.unwrap_or(match from {
        _ if root == plan || turns.contains(&("alice", 600, true)) => &own,
        From::Epic => "E-epic-600",
        From::Comment => "4000",
    });
    row.extend(["--event-id", event, "--label-id", "LA_1"]);
    if let From::Comment = from {
        row.extend(["--proof", "comment"]);
    }
    if root == HOST {
        w.t_approve(7, HOST, HOST, now - 600, &["--body-form", "raw"]);
    } else {
        let r = w.store_at(now - 600, &row);
        assert_eq!(r.rc, 0, "{}", r.out);
    }
    w.t_started(7, Some(now - 500), &[]);
    let ended = w.sh(&format!(
        "flock -w 5 \"$T_CYCLES/7.lock\" \"$T/store-bin\" cycle-end 7 --attempt 1 {end} --parked"
    ));
    assert_eq!(ended.rc, 0, "{}", ended.out);
    w.t_park(7, reason, "4001", &[]);
    (w, served, world)
}

/// The turns after an approval, and whether it still stands.
const TURNS: [(&[Turn], bool); 4] = [
    (&[], true),
    (&[(MILL, 400, true), (FACTORY, 300, false)], true),
    (&[(MILL, 400, true), ("alice", 300, false)], false),
    (&[(MILL, 400, true), ("carol", 300, false)], false),
];

const OUTAGE: (&str, &str) = (
    "--status handoff --cap step-failed:adversarial --provider",
    "provider-outage",
);

/// A removal that counts spends the retry with one line that says why.
#[test]
fn a_retry_after_an_outage_starts_nothing_once_a_person_took_the_label_off() {
    for from in [From::Epic, From::Comment] {
        for (turns, stands) in TURNS {
            let (w, spent, out) = after_a_park(from, OUTAGE, turns, 0);
            let want = if stands { "7 " } else { "" };
            assert_eq!(w.started(), want, "{from:?} {turns:?}: {out}");
            assert_eq!(spent, 1, "{from:?} {turns:?}: {out}");
            let said = out.matches("was taken off by").count();
            assert_eq!(said, usize::from(!stands), "{from:?} {turns:?}: {out}");
        }
    }
}

/// A removal with no time, or a history that was not read whole, leaves the
/// retry owed.
#[test]
fn a_retry_after_an_outage_waits_while_a_removal_could_not_be_read() {
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let no_time = [("alice", NO_TIME, false)];
    let waits = "skip #7: its retry after a provider outage waits: whether";
    for from in [From::Epic, From::Comment] {
        for (turns, past, line) in [(&no_time[..], 0, waits), (&[], past, "skip #7: ")] {
            let (w, spent, out) = after_a_park(from, OUTAGE, turns, past);
            assert_eq!(w.started(), "", "{from:?}: {out}");
            assert_eq!(spent, 0, "{from:?}: {out}");
            has(&out, line);
        }
    }
}

const VAGUE: (&str, &str) = (
    "--status parked --cap intent-park --park-reason underspecified",
    "intent-park",
);

/// What an approval rests on, for both of the starts that follow a park with
/// no act of a person: whether each goes, is spent, and what is said.
#[track_caller]
fn goes(root: &str, blocked: &[Turn], turns: &[Turn], said: Option<&str>, spent: u64) {
    for park in [OUTAGE, VAGUE] {
        let (w, n, out) = parked_on(From::Epic, root, blocked, park, turns, 0, true);
        let ran = w.started() == "7 " || w.plan_calls().contains('7');
        assert_eq!(
            ran,
            said.is_none(),
            "{} {blocked:?} {turns:?}: {out}",
            park.1
        );
        assert_eq!(n, spent, "{} {blocked:?} {turns:?}: {out}", park.1);
        if let Some(said) = said {
            has(&out, said);
        }
    }
}

/// What the log says of `label` that alice took off.
fn gone(label: &str) -> String {
    format!("{label} was taken off by 'alice'")
}

/// A person who swaps ready for blocked approves by blocked, in whichever
/// order and second the site has the two. What the factory takes off at the
/// start is no removal. A ready label that came back after the park and was
/// taken off by a person ends the approval, and so does blocked taken off.
#[test]
fn an_approval_by_blocked_outlasts_the_swap_and_ends_at_a_removal_after_the_start() {
    let given = [("alice", 600, true), (FACTORY, 499, false)];
    for ago in [601, 600, 599] {
        let swap = [("alice", 700, true), ("alice", ago, false)];
        goes(BLOCKED, &given, &swap, None, 1);
        let back = [&swap[..], &[(MILL, 400, true), ("alice", 300, false)]].concat();
        goes(BLOCKED, &given, &back, Some(&gone(READY)), 1);
        let ours = [&swap[..], &[(MILL, 400, true), (FACTORY, 300, false)]].concat();
        goes(BLOCKED, &given, &ours, None, 1);
    }
    let off = [&given[..], &[(MILL, 400, true), ("alice", 300, false)]].concat();
    goes(BLOCKED, &off, &[], Some(&gone(BLOCKED)), 1);
}

/// The workshop's presses: Release puts both labels on, Hold takes both off,
/// in one second or one after the other. A Hold ends the approval, whichever
/// label it was given with, and a Release after it approves anew. In one and
/// the same second no read says which came last, and the start waits.
#[test]
fn a_release_approves_a_hold_ends_it_and_a_release_after_it_approves_anew() {
    for root in [READY, BLOCKED] {
        for step in [0, 1] {
            // Both on by the Release that approved, and taken off at the start.
            let on = |ago| ("alice", ago, true);
            let off = |ago| ("alice", ago, false);
            let ready = vec![on(600), (FACTORY, 499, false)];
            let blocked = vec![on(600 - step), (FACTORY, 499, false)];
            goes(root, &blocked, &ready, None, 1);
            // Released again while parked, then held.
            let ready = [ready, vec![on(400), off(300)]].concat();
            let blocked = [blocked, vec![on(400 - step), off(300 - step)]].concat();
            goes(root, &blocked, &ready, Some(" was taken off by 'alice'"), 1);
            // Released after the Hold.
            let last = |mut t: Vec<Turn>, ago| {
                t.push(on(ago));
                t
            };
            let anew = last(ready.clone(), 298);
            goes(root, &last(blocked.clone(), 298 - step), &anew, None, 1);
            let same = last(ready, 300);
            let doubt = Some("two events of the label share its newest second");
            goes(root, &last(blocked, 300 - step), &same, doubt, 0);
        }
    }
}

/// An approval given with `tehas:plan` ends at a removal of ready as any
/// other does.
#[test]
fn an_approval_by_a_plan_ends_once_a_person_took_ready_off() {
    let plan = tehas_core::label_pins::GRANTING[1];
    for (turns, stands) in TURNS {
        let said = format!("{READY} was taken off by '");
        goes(plan, &[], turns, (!stands).then_some(&*said), 1);
    }
}

/// The factory takes the label off itself as it starts an issue. A poll that
/// does not know its own login could not tell that from a person's removal:
/// it ends before it starts, spends or says anything.
#[test]
fn a_poll_that_does_not_know_its_own_login_ends_no_approval() {
    let error = "ERROR: the bot's own login could not be read";
    let ours = [(MILL, 400, true), (FACTORY, 300, false)];
    for from in [From::Epic, From::Comment] {
        for park in [OUTAGE, VAGUE] {
            let (w, spent, out) = parked_on(from, READY, &[], park, &ours, 0, false);
            assert_eq!(w.started(), "", "{from:?} {}: {out}", park.1);
            assert_eq!(w.plan_calls(), "", "{from:?} {}: {out}", park.1);
            assert_eq!(spent, 0, "{from:?} {}: {out}", park.1);
            has(&out, error);
        }
        let turns = [&ours[..], &[(MILL, 200, true)]].concat();
        let world = site(from, &[600], &turns);
        let (w, _served) = host(&world, from);
        login_gone(&w);
        let r = w.poll();
        assert_eq!(r.rc, 1, "{from:?}: {}", r.out);
        has(&r.out, error);
        assert_eq!(w.started(), "", "{from:?}: {}", r.out);
        assert!(!w.off(7, Mark::Act(Act::Approve)), "{from:?}: {}", r.out);
        assert_eq!(
            said_of(&world, 7),
            Vec::<String>::new(),
            "{from:?}: {}",
            r.out
        );
    }
}

/// The one planning session that a cycle parked as underspecified is owed.
#[test]
fn a_refine_of_a_park_starts_nothing_once_a_person_took_the_label_off() {
    for from in [From::Epic, From::Comment] {
        for (turns, stands) in TURNS {
            let (w, spent, out) = after_a_park(from, VAGUE, turns, 0);
            let planned = w.plan_calls().contains('7');
            assert_eq!(planned, stands, "{from:?} {turns:?}: {out}");
            assert_eq!(spent, 1, "{from:?} {turns:?}: {out}");
            let said = out.matches("was taken off by").count();
            assert_eq!(said, usize::from(!stands), "{from:?} {turns:?}: {out}");
            assert_eq!(w.started(), "", "{from:?} {turns:?}: {out}");
        }
    }
}

/// A removal with no time, or a history that was not read whole, leaves the
/// refine owed.
#[test]
fn a_refine_of_a_park_waits_while_a_removal_could_not_be_read() {
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let no_time = [("alice", NO_TIME, false)];
    let waits = "skip #7: its refine waits: whether";
    for from in [From::Epic, From::Comment] {
        for (turns, past, line) in [(&no_time[..], 0, waits), (&[], past, "skip #7: ")] {
            let (w, spent, out) = after_a_park(from, VAGUE, turns, past);
            assert_eq!(w.plan_calls(), "", "{from:?}: {out}");
            assert_eq!(spent, 0, "{from:?}: {out}");
            has(&out, line);
        }
    }
}

/// A planning session of issue 7, opened 500 seconds ago on alice's word and
/// waiting on its question, with the reply of `by` after it and `turns` of
/// the ready label on the issue. The turns it ran, the notes on the issue and
/// what two polls said.
fn replied(by: &str, turns: &[Turn]) -> (String, Vec<String>, String) {
    let (w, _served, world) = asking(by, turns);
    let out = w.poll().out + &w.poll().out;
    (w.plan_calls(), said_of(&world, 7), out)
}

/// The host of [`replied`] before its polls, and its site.
fn asking(by: &str, turns: &[Turn]) -> (World, tehas_adapter_api::serve::Served, Fake) {
    asking_in(by, turns, |w| w)
}

/// [`asking`] in the world that `more` makes of it.
fn asking_in(
    by: &str,
    turns: &[Turn],
    more: impl FnOnce(Fake) -> Fake,
) -> (World, tehas_adapter_api::serve::Served, Fake) {
    let now = tehas_core::time::now();
    let asks = [State::NeedsPerson, State::Question].map(Mark::State);
    let question = plan_body(" ", " ", " ", 1, "");
    // An app's login as a comment gives it.
    let author = by.trim_end_matches("[bot]");
    let reply = match by {
        MILL => format!("{}\nAdopt all.", tehas_dispatch::questions::answer_mark(7)),
        _ => "Adopt all.".to_string(),
    };
    let world = site_with(&asks, From::Epic, &[600], turns)
        .ticket(7, |t| {
            t.note(4001, "tehas-bot", At::new(now - 450), &question)
                .note(4002, author, At::new(now - 50), &reply)
        })
        .ticket(8, |t| {
            let ready = Mark::Act(Act::Approve);
            let t = t.mark(ready).mark(Mark::Act(Act::Plan));
            t.closed(tehas_ports::CloseReason::NotPlanned)
        });
    let world = more(world);
    let (w, served) = host(&world, From::Epic);
    bot_by_login(&w);
    pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
    let brief = w.home.join("brief.md");
    std::fs::write(&brief, "Seven\n").unwrap();
    let brief = brief.to_str().unwrap();
    let plan = tehas_core::label_pins::GRANTING[1];
    let begin = ["plan-begin", "7", "--by", "alice", "--label", plan];
    let end = ["plan-end", "7", "--turn", "1", "--outcome", "finished"];
    let options = ["--option", "Adopt all", "--option", "Change some"];
    for args in [
        [&begin[..], &["--brief-file", brief]].concat(),
        [&end[..], &["--rc", "0", "--session", "abc-123"], &options].concat(),
        vec!["question-asked", "7", "--id", "4001", "--kind", "plan"],
        vec!["plan-end", "7", "--posted"],
    ] {
        let r = w.store_at(now - 500, &args);
        assert_eq!(r.rc, 0, "{args:?}: {}", r.out);
    }
    (w, served, world)
}

/// The millwright's reply to a planning question is not taken once the label
/// was taken off since the session was opened, and the issue is told so once.
/// A person's reply is, and the millwright's after a person's label.
#[test]
fn the_millwright_s_reply_runs_no_turn_once_a_person_took_the_label_off() {
    let refused = "Tehas did not take the millwright's reply as an answer";
    let before = [("alice", 550, false)];
    let anew = [("alice", 300, false), ("alice", 200, true)];
    let more: [(&[Turn], bool); 2] = [(&before, true), (&anew, true)];
    for (turns, runs) in TURNS.into_iter().chain(more) {
        let (ran, said, out) = replied(MILL, turns);
        assert_eq!(ran.contains('7'), runs, "{turns:?}: {out}");
        let told = said.iter().filter(|s| s.contains(refused)).count();
        assert_eq!(told, usize::from(!runs), "{turns:?}: {said:?}");
        let (ran, _, out) = replied("alice", turns);
        assert!(ran.contains('7'), "alice {turns:?}: {out}");
    }
}

/// While a removal could not be read the reply waits and nothing is said on
/// the issue.
#[test]
fn the_millwright_s_reply_waits_while_a_removal_could_not_be_read() {
    let (ran, said, out) = replied(MILL, &[("alice", NO_TIME, false)]);
    assert_eq!(ran, "", "{out}");
    has(&out, "skip #7: the millwright's answer waits: whether");
    assert!(!said.iter().any(|s| s.contains("did not take")), "{said:?}");
}

/// An approval of the host's that waited while a person took the label off
/// starts nothing, is not counted as one that waits for room, and starts the
/// issue once an allowed account approves it anew. What the factory took off
/// at an earlier start, and a label that approved nothing, change nothing.
#[test]
fn an_approval_of_the_host_starts_nothing_once_a_person_took_the_label_off() {
    let line = "skip #7: the host approved it at ";
    let went: [(&[Turn], bool); 6] = [
        (&[], true),
        (&[("alice", 400, true), (FACTORY, 300, false)], true),
        (&[("carol", 400, true), ("carol", 300, false)], true),
        (&[("alice", 400, true), ("alice", 300, false)], false),
        (&[(MILL, 400, true), ("", 300, false)], false),
        (&[("alice", NO_TIME, false)], false),
    ];
    for (turns, starts) in went {
        let world = site_with(&[], From::Epic, &[600], turns)
            .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)));
        let (w, _served) = host(&world, From::Epic);
        let now = tehas_core::time::now();
        w.t_approve(7, "host", "host", now - 350, &["--body-form", "raw"]);
        let out = w.poll().out;
        assert_eq!(
            w.started(),
            if starts { "7 " } else { "" },
            "{turns:?}: {out}"
        );
        assert_eq!(out.contains(line), !starts, "{turns:?}: {out}");
        let clear = "and `tehas start 7 --clear` takes the host's back";
        assert_eq!(out.contains(clear), !starts, "{turns:?}: {out}");
        if starts || turns[0].1 == NO_TIME {
            continue;
        }
        assert_eq!(waiting(&w, true), 0, "{turns:?}: {out}");
        let ready = Mark::Act(Act::Approve);
        let anew = credited_mark(&world, ready.clone(), "alice", now - 1, READY_PIN);
        world.ticket(7, |t| t.mark(ready).seeded(anew));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{turns:?}: {out}");
    }
}
