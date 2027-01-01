//! `tehas update`'s carry of a live pause from the old control issue, on
//! the ports' fake: the mark on the issue, who took it off, and an answer
//! which cannot be read decide (AGENTS.md rule 5). The one-shot gate, the
//! flag the carry writes and the words it says are proven end to end in
//! console/tests/it/update_carry.rs. The fake answers over the console's own
//! caller socket, as the console takes its ports from the operator.

use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Socket;
use tehas_core::home::{Home, State};
use tehas_ops::update::carry::{decide, lifters, Why};
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
use tehas_ports::{Act, Actor, At, Caller, Happened, Mark, Site};

fn pause() -> Mark {
    Mark::Act(Act::Pause)
}

/// The control issue, #7, with these events of the pause mark.
fn control(events: &[(Happened, Option<&str>)]) -> World {
    World::new().ticket(7, |mut t| {
        for (i, (what, by)) in events.iter().enumerate() {
            t = t.event(what.clone(), *by, Some(At::new(1_767_312_000 + i as i64)));
        }
        t
    })
}

fn decided(world: &World) -> Option<Why> {
    decided_on(FakeSite::new(world))
}

/// The carry's decision with `site` served on the console's socket.
fn decided_on(site: impl Site + 'static) -> Option<Why> {
    let served = Served::temp(Arc::new(site)).expect("the sockets bind");
    let site = served.site(Socket::Console);
    let mut t = site
        .tickets(&Actor::Operator, Caller::new("update"))
        .unwrap();
    decide(&mut *t, 7, &|who| who.login.as_str() == "alice")
}

#[test]
fn the_mark_on_the_issue_holds_the_host() {
    let on = World::new().ticket(7, |t| t.mark(pause()));
    assert_eq!(decided(&on), Some(Why::On));
}

#[test]
fn the_mark_on_the_issue_holds_the_host_without_reading_events() {
    // With the mark on the issue the answer is already known: the events
    // are never asked for, so even an events read that would fail changes
    // nothing.
    let on = World::new().ticket(7, |t| t.mark(pause()));
    let site = Faulty::new(FakeSite::new(&on)).on(Op::Tickets(TicketsOp::History), Fault::Timeout);
    assert_eq!(decided_on(site), Some(Why::On));
}

#[test]
fn who_took_the_mark_off_decides() {
    let stranger = control(&[(Happened::Unmarked(pause()), Some("mallory"))]);
    assert_eq!(decided(&stranger), Some(Why::RemovedBy("mallory".into())));
    let nobody = control(&[(Happened::Unmarked(pause()), None)]);
    assert_eq!(decided(&nobody), Some(Why::RemovedBy(String::new())));
    let alice = control(&[(Happened::Unmarked(pause()), Some("alice"))]);
    assert_eq!(decided(&alice), None);
    assert_eq!(decided(&control(&[])), None);
}

#[test]
fn an_application_nothing_took_back_holds_the_host_whoever_made_it() {
    for by in ["mallory", "alice"] {
        let applied = control(&[(Happened::Marked(pause()), Some(by))]);
        assert_eq!(decided(&applied), Some(Why::Applied));
    }
}

#[test]
fn of_two_events_in_one_second_the_application_is_read_last() {
    let at = Some(At::new(1_767_312_000));
    let w = World::new().ticket(7, |t| {
        t.event(Happened::Marked(pause()), Some("mallory"), at)
            .event(Happened::Unmarked(pause()), Some("alice"), at)
    });
    assert_eq!(decided(&w), Some(Why::Applied));
}

#[test]
fn an_answer_which_cannot_be_read_fails_closed() {
    // Both reads answer Unreadable, the digest's and the events': the
    // carry has then no word to carry, writes its fail-closed flag and
    // stops the run with 69 without the marker, asking again on the next
    // run, as the e2e file proves.
    let w = control(&[]);
    let labels = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Several), Fault::Timeout);
    assert_eq!(decided_on(labels), Some(Why::Unreadable));
    let events = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::History), Fault::Timeout);
    assert_eq!(decided_on(events), Some(Why::Unreadable));
}

#[test]
fn an_issue_which_is_not_there_holds_no_mark() {
    // The site has no such issue, and a number of no issue names nothing
    // to read: neither can hold a mark, so the carry marks the read and
    // the update goes on (a deleted issue never blocks updates).
    assert_eq!(decided(&World::new()), Some(Why::Missing));
    let w = control(&[]);
    let mut t = FakeSite::new(&w)
        .tickets(&Actor::Operator, Caller::new("update"))
        .unwrap();
    assert_eq!(decide(&mut *t, 0, &|_who| false), Some(Why::Missing));
}

#[test]
fn an_empty_allowed_list_holds_the_host() {
    // The wiring asks the instance's TEHAS_ALLOWED_LABELERS: an empty list
    // lets nobody through, so a removal of the mark by anyone carries.
    let w = control(&[(Happened::Unmarked(pause()), Some("mallory"))]);
    let mut t = FakeSite::new(&w)
        .tickets(&Actor::Operator, Caller::new("update"))
        .unwrap();
    assert_eq!(
        decide(&mut *t, 7, &|_who| false),
        Some(Why::RemovedBy("mallory".into()))
    );
}

/// A listed person lifts the pause as before the update, by the id the install
/// recorded a step earlier. Another account with that login, and one without an
/// id on record, leaves the host paused.
#[test]
fn a_mark_taken_off_by_a_listed_login_lifts_the_pause_by_the_id_on_record() {
    let home = tehas_core::testdir::TestDir::new("carry-ids");
    let ids = Home::new(&*home).state(State::AccountIds);
    std::fs::create_dir_all(ids.parent().unwrap()).unwrap();
    let w = control(&[(Happened::Unmarked(pause()), Some("alice"))]).user_ids(|_| 1001);
    let mut t = FakeSite::new(&w)
        .tickets(&Actor::Operator, Caller::new("update"))
        .unwrap();
    let paused = || Some(Why::RemovedBy("alice".into()));
    for (on_record, want) in [
        ("code-host alice 1001\n", None),
        ("alice 1001\n", None),
        ("code-host alice 1002\n", paused()),
        ("code-host bob 1001\n", paused()),
    ] {
        std::fs::write(&ids, on_record).unwrap();
        assert_eq!(
            decide(&mut *t, 7, &lifters(&home, "alice")),
            want,
            "{on_record}"
        );
    }
    assert_eq!(decide(&mut *t, 7, &lifters(&home, "carol")), paused());
}
