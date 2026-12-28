//! A refresh rests on the approval of its pull request's cycle and starts
//! with no act of a person: `tehas:ready` taken off the issue since that
//! approval keeps it waiting, and what the factory takes off as it works
//! does not. On real polls, from the start of the cycle on.

use super::demand;
use crate::common::*;
use crate::refresh::*;
use tehas_core::home::{Home, State as Kept};
use tehas_core::label_pins::GRANTING;
use tehas_ports::fake::{Clock, FakeSite, World as Site};
use tehas_ports::{
    AccountId, Act, Actor, At, Caller, ChangeNo, EventId, Happened, Mark, Scope, Site as _, State,
    TicketEvent, TicketKey,
};

/// The account the fake site writes as.
const FACTORY: &str = "factory";
const FACTORY_ID: u64 = tehas_ports::fake::FACTORY_ID;
const MILL: &str = "mill[bot]";
const BLOCKED_PIN: &str = "LA_act_block";
const READY: Mark = Mark::Act(Act::Approve);

/// Where the approval of issue 7 came from.
#[derive(Clone, Copy, Debug)]
enum From {
    /// Alice's own `tehas:ready`.
    Label,
    /// Hers on epic 5; the millwright put the label on the issue.
    Epic,
}

const ROADS: [From; 2] = [From::Label, From::Epic];

fn key(n: u64) -> TicketKey {
    TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
}

/// `tehas:ready` put on by `who` `ago` seconds ago, or taken off.
fn turn(world: &Site, who: &str, ago: i64, on: bool) -> TicketEvent {
    let at = tehas_core::time::now() - ago;
    let mut e = credited_mark(world, READY, who, at, READY_PIN);
    if who.is_empty() {
        e.by = None;
    }
    if who == FACTORY {
        e.by.as_mut().unwrap().id = Some(AccountId::new(FACTORY_ID.to_string()));
    }
    if !on {
        e.what = Happened::Unmarked(READY);
        e.event_id = Some(EventId::new(format!("E-off-{who}-{ago}")));
    }
    e
}

/// The host of `c` with the login and id of the factory's own app, the one
/// the fake site writes as, and the millwright's id on record.
fn known_as(c: Case) -> Case {
    let ids = Home::new(&c.w.home).state(Kept::AccountIds);
    let mut kept = std::fs::read_to_string(&ids).unwrap();
    kept.push_str(&format!(
        "{MILL} {}\n{FACTORY}[bot] {FACTORY_ID}\n",
        uid(MILL)
    ));
    std::fs::write(&ids, kept).unwrap();

    let login = Home::new(&c.w.home).state(Kept::BotLogin);
    std::fs::create_dir_all(login.parent().unwrap()).unwrap();
    std::fs::write(&login, format!("{FACTORY}[bot]\n")).unwrap();
    c.w.env("TEHAS_BOT_LOGIN", "");
    c
}

/// Issue 7 approved as `from` says, started by a poll, which took
/// `tehas:ready` off, and handed off with pull request 50 open. `main` moved
/// since, so the pull request conflicts and its refresh is asked for.
fn asked(from: From) -> Case {
    let now = tehas_core::time::now();
    let clock = Clock::new(At::new(now - 1000));
    let world = default_world().on_clock(clock.clone());
    world.board_id(&READY, READY_PIN);
    let by = match from {
        From::Label => "alice",
        From::Epic => MILL,
    };
    let on = turn(&world, by, 500, true);
    let epic = turn(&world, "alice", 600, true);
    let mut world = world.ticket(7, |t| {
        let t = t.title("Count").text(WORDS).author("alice");
        t.mark(READY).seeded(on)
    });
    let set = match from {
        From::Label => "TEHAS_MILLWRIGHT_EPICS=off",
        From::Epic => {
            let part = world.key(7);
            world = world.ticket(5, |t| {
                let t = t.title("Five").text("The epic.").part(part);
                t.mark(READY).seeded(epic)
            });
            "TEHAS_MILLWRIGHT_EPICS=on"
        }
    };
    clock.set(At::new(now));
    let more = ["TEHAS_MILLWRIGHT_APP=mill[bot]", set];
    let mut c = known_as(host("ended", &world, &more));

    let out = c.w.poll().out;
    assert_eq!(c.w.started(), "7 ", "{from:?}: {out}");
    assert!(c.w.off(7, READY), "{from:?}: {out}");
    let attempt = c.w.attempt(7).to_string();
    let end = ["cycle-end", "7", "--attempt", &attempt];
    locked_store(&c.w, 7, &[&end[..], &["--status", "handoff"]].concat());
    let site = FakeSite::new(&c.world);
    let mut tickets = site
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    tickets
        .unmark(&key(7), &Mark::State(State::Running))
        .unwrap();
    tickets
        .mark(&key(7), &Mark::State(State::AwaitingMerge))
        .unwrap();
    c.world = pr(c.world.clone(), 7, false, |c| c.author(FACTORY));
    c.head = head(&c.world);
    ask(&c.w, 7, &c.head);
    c.w.clear_calls();
    c
}

/// `events` came on issue 7, in their order.
fn came(c: &mut Case, events: Vec<TicketEvent>) {
    c.world = with_turns(c.world.clone(), 7, events);
}

/// `events` on issue `n`, which carries the label where the last puts it on.
fn with_turns(world: Site, n: u64, events: Vec<TicketEvent>) -> Site {
    let on = events
        .last()
        .is_some_and(|e| e.what == Happened::Marked(READY));
    world.ticket(n, |t| {
        let t = if on { t.mark(READY) } else { t };
        events.into_iter().fold(t, |t, e| t.seeded(e))
    })
}

/// The whole of an ordinary run: approved, started, handed off, and the
/// refresh goes, however the approval came and whichever app of the factory's
/// moved the label.
#[test]
fn the_label_the_factory_took_off_at_the_start_never_keeps_the_refresh() {
    for from in ROADS {
        let c = asked(from);
        let r = c.w.poll();
        assert_eq!(c.w.started(), "7 ", "{from:?}: {}", r.out);
        has(&r.out, "start #7 (refresh by alice)");
        lacks(&r.out, "hold refreshes");
    }
}

/// So it is for a label the millwright put on later and the factory took off,
/// in each spelling the site has for the factory's app.
#[test]
fn a_label_an_app_put_on_and_the_factory_took_off_never_keeps_the_refresh() {
    for from in ROADS {
        for factory in [FACTORY, "factory[bot]", "app/factory"] {
            let mut c = asked(from);
            let on = turn(&c.world, MILL, 0, true);
            let mut off = turn(&c.world, factory, 0, false);
            let mut by = credited(&c.world, FACTORY);
            by.login = tehas_ports::Login::new(factory);
            by.id = None;
            off.by = Some(by);
            came(&mut c, vec![on, off]);
            let r = c.w.poll();
            assert_eq!(c.w.started(), "7 ", "{from:?} {factory}: {}", r.out);
        }
    }
}

/// The label taken off by another account ends the approval: the refresh
/// waits with its request, said once and in the demand `tehas status` reads,
/// takes no room, and holds no other. An allowed account's label frees it.
#[test]
fn a_refresh_waits_once_a_person_took_the_label_off_and_goes_on_a_new_one() {
    for from in ROADS {
        for who in ["alice", "carol", ""] {
            let mut c = asked(from);
            let events = vec![turn(&c.world, MILL, 0, true), turn(&c.world, who, 0, false)];
            came(&mut c, events);
            let said = "hold refreshes: the refresh of #7 waits: ";
            for (poll, times) in [(1, 1), (2, 0)] {
                let r = c.w.poll();
                assert_eq!(r.rc, 0, "{}", r.out);
                assert_eq!(c.w.started(), "", "{from:?} {who} {poll}: {}", r.out);
                assert_eq!(r.out.matches(said).count(), times, "{poll}: {}", r.out);
                assert_eq!(requests(&c.w), 1, "{from:?} {who}: {}", r.out);
                let d = demand(&c.w);
                assert_eq!(d["waiting"], 0, "{d}");
                let held = d["refreshHold"].as_str().unwrap_or("");
                has(held, "by an allowed account frees it");
            }
            let anew = turn(&c.world, "alice", -1, true);
            c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(anew));
            let out = c.w.poll().out + &c.w.poll().out;
            assert_eq!(c.w.started(), "7 ", "{from:?} {who}: {out}");
            has(&out, "start #7 (refresh by alice)");
            assert_eq!(requests(&c.w), 0, "{out}");
        }
    }
}

/// The label taken off the epic keeps the refresh of a part that was approved
/// through it, whether the epic is open or closed; put on again it frees it.
/// What the factory takes off, or a closed epic by itself, keeps nothing.
#[test]
fn a_refresh_waits_once_the_label_was_taken_off_the_epic() {
    let on_epic = |c: &mut Case, who: &str, ago, on| {
        let e = turn(&c.world, who, ago, on);
        c.world = with_turns(c.world.clone(), 5, vec![e]);
    };
    for closed in [false, true] {
        for (who, waits) in [("", false), ("factory", false), ("alice", true)] {
            let mut c = asked(From::Epic);
            if !who.is_empty() {
                on_epic(&mut c, who, 0, false);
            }
            if closed {
                let done = tehas_ports::CloseReason::Done;
                c.world = c.world.clone().ticket(5, |t| t.closed(done));
            }
            let r = c.w.poll();
            let case = format!("{closed} {who}: {}", r.out);
            assert_eq!(c.w.started(), if waits { "" } else { "7 " }, "{case}");
            if !waits {
                continue;
            }
            let ready = GRANTING[0];
            let held = format!("the refresh of #7 waits: {ready} was taken off its epic #5 by");
            has(&r.out, &held);
            has(demand(&c.w)["refreshHold"].as_str().unwrap_or(""), &held);
            let r = c.w.poll();
            lacks(&r.out, "hold refreshes");
            assert_eq!(requests(&c.w), 1, "{case}");
            on_epic(&mut c, MILL, -1, true);
            assert_eq!(c.w.poll().rc, 0);
            assert_eq!(c.w.started(), "", "{case}");
            on_epic(&mut c, "alice", -2, true);
            let out = c.w.poll().out;
            assert_eq!(c.w.started(), "7 ", "{case} then {out}");
        }
    }
}

/// So it is where the cycle of the pull request began as the start again after
/// an outage: it rests on the approval of the cycle before it, which came from
/// the epic.
#[test]
fn a_refresh_of_a_cycle_begun_again_after_an_outage_rests_on_the_epic() {
    for off in [false, true] {
        let mut c = asked(From::Epic);
        let first = &c.w.row(&["approval-current", "7"])["current"]["at"];
        let first = first
            .as_i64()
            .or_else(|| tehas_core::time::from_iso(first.as_str()?));
        let first = first.expect("a time").to_string();
        // Two approvals of an issue in one second are one row on record, and
        // the poll below records the refresh's.
        let then = tehas_core::time::now() - 60;
        let (at, sum) = (then.to_string(), wsum());
        let mut row = vec!["approval-record", "7", "--at", &at, "--by", "alice"];
        row.extend(["--how", "outage-retry", "--rests-issue-at", &first]);
        row.extend(["--body-sha", &sum]);
        let r = c.w.store_at(then, &row);
        assert_eq!(r.rc, 0, "{}", r.out);
        c.w.t_started(7, Some(then), &[]);
        let attempt = c.w.attempt(7).to_string();
        assert_eq!(attempt, "2");
        let end = ["cycle-end", "7", "--attempt", &attempt];
        locked_store(&c.w, 7, &[&end[..], &["--status", "handoff"]].concat());
        ask(&c.w, 7, &c.head);
        c.w.clear_calls();
        if off {
            let e = turn(&c.world, "alice", 0, false);
            c.world = with_turns(c.world.clone(), 5, vec![e]);
        }
        let r = c.w.poll();
        assert_eq!(c.w.started(), if off { "" } else { "7 " }, "{}", r.out);
        let ready = GRANTING[0];
        let held = format!("the refresh of #7 waits: {ready} was taken off its epic #5 by");
        assert_eq!(r.out.contains(&held), off, "{}", r.out);
        assert_eq!(requests(&c.w), usize::from(off), "{}", r.out);
    }
}

/// A refresh that waited behind an open session that is not one of
/// `tehas:plan`: the end of the session, in a poll without room or with it,
/// starts none then or later, and its comment says so. One that is asked for
/// after the end goes on as ever, but on an approval by a comment.
#[test]
fn a_refresh_that_waited_is_dropped_by_the_end_of_an_open_session() {
    for (from, by_comment) in [
        (From::Label, false),
        (From::Epic, false),
        (From::Label, true),
    ] {
        for full in [true, false] {
            let case = format!("{from:?}, by a comment {by_comment}, {full}");
            let c = asked(from);
            if by_comment {
                c.w.by_comment(7);
            }
            FakeSite::new(&c.world)
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
                .unwrap()
                .unmark(&key(7), &Mark::State(State::AwaitingMerge))
                .unwrap();
            let label = table_mark_name(&Mark::Act(Act::Refine));
            c.w.t_plan(
                7,
                serde_json::json!({"turns": 1, "options": ["A"], "comment": 4002,
                    "label": label}),
            );
            for poll in 1..=3 {
                let room = u64::from(!full || poll > 1);
                c.w.limit(room, true, "", "no room now");
                let r = c.w.poll();
                assert_eq!(c.w.started(), "", "{case}, poll {poll}: {}", r.out);
                assert_eq!(requests(&c.w), 0, "{case}, poll {poll}: {}", r.out);
            }
            let said = said_of(&c.world, 7).concat();
            let told = said.matches("A refresh of pull request #50 was asked for and waited.");
            assert_eq!(told.count(), 1, "{case}: {said}");
            lacks(&said, "a comment approves no start");
            ask(&c.w, 7, &c.head);
            let r = c.w.poll();
            let goes = if by_comment { "" } else { "7 " };
            assert_eq!(c.w.started(), goes, "{case}: {}", r.out);
        }
    }
}

/// On an issue that was handed off for a person the label drops the request,
/// which the line of the waiting refresh says.
#[test]
fn the_label_drops_the_waiting_refresh_of_an_issue_that_waits_for_a_person() {
    let mut c = asked(From::Label);
    let off = turn(&c.world, "alice", 0, false);
    came(&mut c, vec![off]);
    let needs = Mark::State(State::NeedsPerson);
    c.world = c.world.clone().ticket(7, |t| t.mark(needs));
    let r = c.w.poll();
    has(
        &r.out,
        "by an allowed account frees it; on this issue, which",
    );
    has(&r.out, "it drops the request");
    let anew = turn(&c.world, "alice", -1, true);
    c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(anew));
    let r = c.w.poll();
    assert_eq!(requests(&c.w), 0, "{}", r.out);
    assert_eq!(c.w.started(), "", "{}", r.out);
}

/// An epic approved again covers the pull request's issue as it stood at that
/// approval: one opened again after it waits, and a label on it frees it.
#[test]
fn a_refresh_waits_for_an_issue_changed_after_its_epic_was_approved_again() {
    for (changed, waits) in [(3, false), (0, true)] {
        let mut c = asked(From::Epic);
        let events = [(4, false), (2, true)].map(|(ago, on)| turn(&c.world, "alice", ago, on));
        let mut again = TicketEvent::new(Happened::Reopened);
        again.by = Some(credited(&c.world, "alice"));
        again.at = Some(At::new(tehas_core::time::now() - changed));
        let world = with_turns(c.world.clone(), 5, events.to_vec());
        c.world = world.ticket(7, |t| t.seeded(again));
        let r = c.w.poll();
        let want = if waits { "" } else { "7 " };
        assert_eq!(c.w.started(), want, "{changed}: {}", r.out);
        let said = "its epic #5 was approved again, but it was opened again after that approval";
        assert_eq!(r.out.contains(said), waits, "{changed}: {}", r.out);
        if waits {
            assert_eq!(requests(&c.w), 1, "{}", r.out);
            let anew = turn(&c.world, "alice", -1, true);
            came(&mut c, vec![anew]);
            let out = c.w.poll().out;
            assert_eq!(c.w.started(), "7 ", "{out}");
        }
    }
}

/// While one refresh waits for a person, the lane's room is not kept for it
/// and the ready issues start.
#[test]
fn a_refresh_that_waits_for_a_person_keeps_no_room() {
    let mut c = asked(From::Label);
    let off = turn(&c.world, "alice", 0, false);
    came(&mut c, vec![off]);
    c.world = add_ready(c.world.clone(), &[20, 21, 22, 23]);
    set_slots(&c, 4, &["TEHAS_REFRESH_SLOTS=1"]);
    let r = c.w.poll();
    assert_eq!(c.w.started(), "20 21 22 23 ", "{}", r.out);
}

/// A history that shows no whole answer keeps the request, and starts nothing.
#[test]
fn a_refresh_waits_while_a_removal_could_not_be_read() {
    for from in ROADS {
        let mut c = asked(from);
        let mut off = turn(&c.world, "alice", 0, false);
        off.at = None;
        came(&mut c, vec![off]);
        let r = c.w.poll();
        assert_eq!(c.w.started(), "", "{from:?}: {}", r.out);
        has(
            &r.out,
            "the refresh of #7 waits until a poll can read whether",
        );
        assert_eq!(requests(&c.w), 1);
    }
}

/// Where alice swapped ready for blocked, her blocked label is the approval:
/// the swap keeps no refresh, and a removal of ready after the start does.
#[test]
fn a_refresh_on_an_approval_by_blocked_outlasts_the_swap() {
    let (ready, blocked) = (GRANTING[0], GRANTING[3]);
    for swapped in [601, 600, 599] {
        for off_again in [false, true] {
            let now = tehas_core::time::now();
            let world = default_world().on_clock(Clock::new(At::new(now)));
            world.board_id(&READY, READY_PIN);
            let block = Mark::Act(Act::Block);
            let on = credited_mark(&world, block.clone(), "alice", now - 600, BLOCKED_PIN);
            let mut started = credited_mark(&world, block.clone(), FACTORY, now - 499, BLOCKED_PIN);
            started.what = Happened::Unmarked(block);
            started.by.as_mut().unwrap().id = Some(AccountId::new(FACTORY_ID.to_string()));
            let mut events = vec![
                turn(&world, "alice", 700, true),
                turn(&world, "alice", swapped, false),
                on,
                started,
            ];
            if off_again {
                events.push(turn(&world, MILL, 400, true));
                events.push(turn(&world, "alice", 300, false));
            }
            let world = pr(world, 7, false, |c| c.author(FACTORY)).ticket(7, |t| {
                let t = t.title("Count").text(WORDS);
                let t = t.mark(Mark::State(State::AwaitingMerge));
                events.into_iter().fold(t, |t, e| t.seeded(e))
            });
            let more = ["TEHAS_MILLWRIGHT_APP=mill[bot]"];
            let c = known_as(host("ended-blocked", &world, &more));
            pins_saved(&c.w, &[(ready, READY_PIN), (blocked, BLOCKED_PIN)]);
            let (at, sum) = ((now - 600).to_string(), wsum());
            let mut row = vec!["approval-record", "7", "--at", &at, "--by", "alice"];
            row.extend(["--how", "approved", "--label", blocked, "--body-sha", &sum]);
            row.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
            let r = c.w.store_at(now - 600, &row);
            assert_eq!(r.rc, 0, "{}", r.out);
            c.w.t_started(7, Some(now - 500), &[]);
            let end = ["cycle-end", "7", "--attempt", "1", "--status", "handoff"];
            locked_store(&c.w, 7, &end);
            ask(&c.w, 7, &c.head);
            let r = c.w.poll();
            let want = if off_again { "" } else { "7 " };
            assert_eq!(c.w.started(), want, "{swapped} {off_again}: {}", r.out);
            let line = format!("the refresh of #7 waits: {ready} was taken off by 'alice'");
            assert_eq!(r.out.contains(&line), off_again, "{swapped}: {}", r.out);
        }
    }
}

/// The request goes when its pull request is closed, waiting or not.
#[test]
fn a_waiting_refresh_goes_when_its_pull_request_is_closed() {
    let mut c = asked(From::Label);
    let off = turn(&c.world, "alice", 0, false);
    came(&mut c, vec![off]);
    c.w.poll();
    assert_eq!(requests(&c.w), 1);
    let site = FakeSite::new(&c.world);
    let mut host = site
        .code_host_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    host.close_change(ChangeNo::new(50).unwrap()).unwrap();
    let r = c.w.poll();
    assert_eq!(requests(&c.w), 0, "{}", r.out);
    assert_eq!(c.w.started(), "");
}

/// A request that a poll finds waiting and drops is not told as waiting after
/// that poll, and another that waits still is, whichever of them was told first.
#[test]
fn a_waiting_refresh_that_the_same_poll_drops_is_not_told_as_waiting() {
    let mut c = asked(From::Label);
    let off = turn(&c.world, "alice", 0, false);
    came(&mut c, vec![off]);
    let site = FakeSite::new(&c.world);
    let mut host = site
        .code_host_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    host.close_change(ChangeNo::new(50).unwrap()).unwrap();
    let out = c.w.poll().out;
    has(&out, "hold refreshes: the refresh of #7 waits: ");
    assert_eq!(requests(&c.w), 0, "{out}");
    let d = demand(&c.w);
    assert!(d.get("refreshHold").is_none(), "{d} {out}");

    // Pull request 50 closes issue 7, so the request of the other goes.
    for other in [6, 8] {
        let mut c = asked(From::Label);
        let turns = [(500, true), (0, false)].map(|(ago, on)| turn(&c.world, "alice", ago, on));
        came(&mut c, vec![turns[1].clone()]);
        let world = c.world.clone().ticket(other, |t| {
            let t = t.title("Count").text("Words.");
            t.mark(Mark::State(State::AwaitingMerge))
        });
        c.world = with_turns(world, other, turns.to_vec());
        let now = tehas_core::time::now();
        let (n, at, sum) = (other.to_string(), (now - 500).to_string(), wsum());
        let mut row = vec!["approval-record", &*n, "--at", &at, "--by", "alice"];
        row.extend([
            "--how",
            "approved",
            "--label",
            GRANTING[0],
            "--body-sha",
            &sum,
        ]);
        row.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
        let r = c.w.store_at(now - 500, &row);
        assert_eq!(r.rc, 0, "{}", r.out);
        c.w.t_started(other, Some(now - 400), &[]);
        let end = ["cycle-end", &*n, "--attempt", "1", "--status", "handoff"];
        locked_store(&c.w, other, &end);
        ask(&c.w, other, &c.head);
        let out = c.w.poll().out;
        has(&out, &format!("drop the refresh of #{other}: "));
        let first = other.min(7);
        has(
            &out,
            &format!("hold refreshes: the refresh of #{first} waits: "),
        );
        assert_eq!(requests(&c.w), 1, "{out}");
        let d = demand(&c.w);
        let held = d["refreshHold"].as_str().unwrap_or("");
        assert!(held.starts_with("the refresh of #7 waits: "), "{d} {out}");
        lacks(held, &format!("#{other}"));
    }
}

/// A comment that holds the issue since the approval keeps the refresh as a
/// removal does, whoever's approval it was; one older than it does not. An
/// allowed account's label frees it.
#[test]
fn a_refresh_waits_once_a_comment_holds_the_issue_and_goes_on_a_new_label() {
    for from in ROADS {
        for (ago, held) in [(650, false), (0, true)] {
            let mut c = asked(from);
            c.w.env_always("TEHAS_MANAGER_NAME", "industry");
            let now = tehas_core::time::now();
            let (clock, alice) = (c.world.clock(), credited(&c.world, "alice"));
            clock.set(At::new(now - ago));
            let hold = format!("<!-- {} by=alice -->", tehas_core::issue_hold::HOLD);
            c.world = c.world.clone().blueprint(7, |b| b.comment_as(alice, &hold));
            clock.set(At::new(now + 1));
            let r = c.w.poll();
            let want = if held { "" } else { "7 " };
            assert_eq!(c.w.started(), want, "{from:?} {ago}: {}", r.out);
            if !held {
                continue;
            }
            let why = "the refresh of #7 waits: a comment by 'alice' holds the issue";
            assert_eq!(r.out.matches(why).count(), 1, "{from:?}: {}", r.out);
            assert_eq!(requests(&c.w), 1, "{from:?}: {}", r.out);
            assert_eq!(demand(&c.w)["waiting"], 0, "{from:?}");
            let anew = turn(&c.world, "alice", -2, true);
            c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(anew));
            let out = c.w.poll().out + &c.w.poll().out;
            assert_eq!(c.w.started(), "7 ", "{from:?}: {out}");
        }
    }
}

/// While the comments cannot be read a refresh waits with its request, under
/// the millwright's label too, and an allowed account's own label lets it go.
#[test]
fn a_refresh_whose_comments_cannot_be_read_goes_on_an_allowed_account_s_label() {
    for from in ROADS {
        let mut c = asked(from);
        c.w.env_always("TEHAS_MANAGER_NAME", "industry");
        c.world.fail_comments(7);
        let by_mill = turn(&c.world, MILL, 0, true);
        for label in [None, Some(by_mill)] {
            if let Some(on) = label {
                c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(on));
            }
            let r = c.w.poll();
            assert_eq!(c.w.started(), "", "{from:?}: {}", r.out);
            assert_eq!(requests(&c.w), 1, "{from:?}: {}", r.out);
        }
        let anew = turn(&c.world, "alice", -2, true);
        c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(anew));
        let out = c.w.poll().out + &c.w.poll().out;
        assert_eq!(c.w.started(), "7 ", "{from:?}: {out}");
        has(&out, "start #7 (refresh by alice)");
    }
}

/// A hold comment that was read keeps the refresh while it is newer than the
/// label of an allowed account that stands on the issue, and not once the
/// label is the newer one.
#[test]
fn a_refresh_under_a_standing_label_waits_for_a_newer_hold_that_was_read() {
    for from in ROADS {
        for (label, hold, goes) in [(10, 20, false), (20, 10, true)] {
            let mut c = asked(from);
            c.w.env_always("TEHAS_MANAGER_NAME", "industry");
            let now = tehas_core::time::now();
            let (clock, alice) = (c.world.clock(), credited(&c.world, "alice"));
            // Both came after the start, which took the first label off.
            clock.set(At::new(now + hold));
            let words = format!("<!-- {} by=alice -->", tehas_core::issue_hold::HOLD);
            c.world = c
                .world
                .clone()
                .blueprint(7, |b| b.comment_as(alice, &words));
            clock.set(At::new(now + 30));
            let on = turn(&c.world, "alice", -label, true);
            c.world = c.world.clone().ticket(7, |t| t.mark(READY).seeded(on));
            let out = c.w.poll().out + &c.w.poll().out;
            let want = if goes { "7 " } else { "" };
            assert_eq!(c.w.started(), want, "{from:?} {label} {hold}: {out}");
        }
    }
}

/// A refresh after a refresh rests on what the first one did: the label on
/// the epic, and it waits once that is taken off.
#[test]
fn a_refresh_after_a_refresh_still_rests_on_the_epic() {
    for off in [false, true] {
        let mut c = asked(From::Epic);
        let r = c.w.poll();
        assert_eq!(c.w.started(), "7 ", "{}", r.out);
        let attempt = c.w.attempt(7).to_string();
        let end = ["cycle-end", "7", "--attempt", &attempt];
        locked_store(&c.w, 7, &[&end[..], &["--status", "handoff"]].concat());
        let site = FakeSite::new(&c.world);
        let mut t = site
            .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("test"))
            .unwrap();
        for m in [State::Running, State::Refreshing] {
            let _ = t.unmark(&key(7), &Mark::State(m));
        }
        t.mark(&key(7), &Mark::State(State::AwaitingMerge)).unwrap();
        ask(&c.w, 7, &c.head);
        c.w.clear_calls();
        if off {
            let gone = turn(&c.world, "alice", 0, false);
            c.world = c.world.clone().ticket(5, |t| t.seeded(gone));
        }
        // The first poll takes the old refreshing mark off the pull request.
        let out = c.w.poll().out + &c.w.poll().out;
        assert_eq!(c.w.started(), if off { "" } else { "7 " }, "{out}");
        let held = format!("{} was taken off its epic #5 by", GRANTING[0]);
        assert_eq!(out.contains(&held), off, "{out}");
    }
}

/// A hold on the epic a part's refresh rests on keeps it waiting, and a later
/// label on the epic or the part frees it.
#[test]
fn a_refresh_waits_once_a_comment_holds_the_epic() {
    for on in [5, 7] {
        let mut c = asked(From::Epic);
        c.w.env_always("TEHAS_MANAGER_NAME", "industry");
        let now = tehas_core::time::now();
        let (clock, alice) = (c.world.clock(), credited(&c.world, "alice"));
        clock.set(At::new(now + 10));
        let words = format!("<!-- {} by=alice -->", tehas_core::issue_hold::HOLD);
        let world = c.world.clone();
        c.world = world.blueprint(5, |b| b.comment_as(alice, &words));
        clock.set(At::new(now + 30));
        let out = c.w.poll().out + &c.w.poll().out;
        assert_eq!(c.w.started(), "", "{on}: {out}");
        assert_eq!(requests(&c.w), 1, "{on}: {out}");
        has(&out, "a comment by 'alice' holds its epic #5 since");
        let anew = turn(&c.world, "alice", -20, true);
        c.world = with_turns(c.world.clone(), on, vec![anew]);
        let out = c.w.poll().out + &c.w.poll().out;
        assert_eq!(c.w.started(), "7 ", "{on}: {out}");
    }
}

/// The approval of the cycle is a comment: its pull request is not refreshed,
/// the request is dropped, and the issue is told once what it wants, however
/// often the refresh is asked for.
#[test]
fn a_refresh_of_a_cycle_that_rests_on_a_comment_starts_nothing_and_is_said_once() {
    let c = asked(From::Label);
    c.w.by_comment(7);
    let before = said_of(&c.world, 7).len();
    for n in 0..12 {
        let out = c.w.poll().out;
        assert_eq!(c.w.started(), "", "{n}: {out}");
        let said = said_of(&c.world, 7);
        assert_eq!(said.len(), before + 1, "{n}: {said:?} {out}");
        has(&said[before], "a comment approves no start");
        has(
            &said[before],
            "Tehas does not refresh this issue's pull request",
        );
        ask(&c.w, 7, &c.head);
    }
}
