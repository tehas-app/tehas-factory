//! tehas:blocked, the demand and the fault of a sandbox that cannot push,
//! where the poll's process says more than its decision: what the site is
//! asked, the store's record of a start, the files the poll writes, and the
//! console that reads them. The fault of a host that cannot push is told
//! where every production host of 2.2 stands: on the operator's site, served
//! from the ports' fake.

mod common;

use common::*;
use std::fs;
use tehas_core::home::{Home, State};

#[test]
fn tehas_blocked_alone_from_the_millwright_holds_the_issue_but_does_not_start_it() {
    // The block mark of the millwright's tool, applied by the factory's bot,
    // its marker naming #12 as the blocker, and #12 closed on the site: the
    // issue is held, starts nothing, and no poll edits it.
    let site = tehas_ports::fake::World::new();
    let blocked = tehas_ports::Mark::Act(tehas_ports::Act::Block);
    site.board_id(&blocked, "LA_act_blocked");
    let key12 = site.key(12);
    let world = site
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .marked(blocked.clone(), "tehas-bot")
                .note(
                    10,
                    "tehas-bot",
                    tehas_ports::At::new(tehas_core::time::now() - 120),
                    "<!-- tehas:blocked by=12 -->",
                )
                .blocker(tehas_ports::Item::Ticket(key12))
        })
        .ticket(12, |t| {
            t.title("Twelve")
                .text(common::WORDS)
                .closed(tehas_ports::CloseReason::Done)
        });
    let w = World::new("queue-alone-millwright");
    let s = w.serve(world);
    // The board answers the block mark by this id, and the pin spells it,
    // as the ready laws do theirs.
    pins_saved(&w, &[("tehas:blocked", "LA_act_blocked")]);
    w.poll();
    // Nothing ran, and the site took no edit of issue 7: the hold of the
    // mark left the issue as the bot's marker wrote it.
    assert_eq!(w.started(), "");
    no_gh_ran(&w);
    assert!(
        s.writes_on(7)
            .into_iter()
            .all(|wt| !matches!(wt, tehas_ports::Write::EditTicket { .. })),
        "the poll edited issue 7: {:?}",
        s.writes()
    );
}

// The fault of a minute ago is well inside the ten minutes the poll holds
// on; one of an hour ago is past the wait, and frees exactly one start,
// which asks again with its own push check. The record on disk stands while
// the poll decides: the start whose check passes takes it off, and a
// refusal writes it fresh, so the hold begins again from that moment.

/// The record of a sandbox that cannot push, as the cycle's push check
/// writes it: the moment, the bot's login, and the line of the refusal.
fn fault(at: &str) -> String {
    format!(
        r#"{{"at":"{at}","login":"tehas-bot","line":"remote: Permission to acme/widget denied to tehas-bot"}}"#
    )
}

/// Stand the fault of `at` in the home's state, and say what the file holds.
fn seed_fault(w: &World, at: &str) -> String {
    let file = Home::new(&w.home).state(State::PushFault);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = format!("{}\n", fault(at));
    fs::write(&file, &text).unwrap();
    text
}

/// What the fault file holds now.
fn kept_fault(w: &World) -> String {
    fs::read_to_string(Home::new(&w.home).state(State::PushFault)).unwrap()
}

/// The site of the fault's laws: #7 and #8 both ready, each credited to
/// alice, which a poll with room starts both of when nothing holds it.
fn ready_two() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready.clone())
            .seeded(asked.clone())
    })
    .ticket(8, |t| {
        t.title("Eight")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    })
}

/// A fault of a minute ago holds the poll: it says what the sandbox refused,
/// starts nothing, and the record stands untouched.
#[test]
fn a_young_push_fault_starts_nothing() {
    let (w, served) = served_world(&ready_two(), "queue-fault-young", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &tehas_core::time::iso(tehas_core::time::now() - 60));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        "holding: the sandbox cannot push: remote: Permission to acme/widget denied to tehas-bot (tehas-bot)",
    );
    lacks(&r.out, "starting #");
    assert_eq!(kept_fault(&w), text, "the poll touches no file");
}

/// A dry poll on an aged fault names no start and keeps the hold: the
/// release of the freed start is a thing of polls that start, and the
/// record on disk stands as it stood, untouched.
#[test]
fn a_dry_poll_on_an_aged_fault_names_no_start_and_keeps_the_hold() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let (w, served) = served_world(&ready_two(), "queue-fault-dry", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(
        &r.out,
        &format!("starting #7 alone: the sandbox could not push at {at}"),
    );
    lacks(&r.out, "starting #");
    assert_eq!(kept_fault(&w), text, "the dry poll touches no file");
}

/// A fault past its wait frees exactly one start of the poll, and not the
/// second: the rules decide as with no fault, `starts` lets the first
/// through saying so, and the record on disk stands for that start's own
/// check. Take the record off afterwards and the second issue starts at
/// once: it waited on the file alone.
#[test]
fn an_aged_push_fault_lets_one_start_ask_again() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let (w, served) = served_world(&ready_two(), "queue-fault-aged", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    has(
        &r.out,
        &format!(
            "starting #7 alone: the sandbox could not push at {at}, and this start asks again"
        ),
    );
    assert_eq!(
        kept_fault(&w),
        text,
        "the freed start leaves the record to its own check"
    );
    // The start whose check passes takes the file off: nothing else held
    // #8, so it starts now.
    fs::remove_file(Home::new(&w.home).state(State::PushFault)).unwrap();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        w.started(),
        "7 8 ",
        "the other issue waited on the file alone"
    );
}

/// The freed start asks again and is refused: its own check writes the
/// record fresh, and the next poll holds again. The one start spent itself
/// and nothing more, and the issue that never ran stays held while the
/// young file stands.
#[test]
fn a_start_refused_again_renews_the_hold() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let fresh = tehas_core::time::iso(tehas_core::time::now() - 10);
    let (w, served) = served_world(&ready_two(), "queue-fault-renew", 2);
    pin_ready(&w);
    seed_fault(&w, &at);
    // The started cycle's own push check finds the sandbox still cannot
    // push and writes the record fresh, as the cycle's check does on a
    // refusal. The cycle stands on the store while it asks, as on a host.
    fs::create_dir_all(w.cycles_dir()).unwrap();
    w.stub(
        "fake-start",
        &format!(
            "flock -w 5 \"$T_CYCLES/$1.lock\" \"$T/store-bin\" cycle-start \"$1\" >>\"$T/calls/cycle-start\" 2>&1 || exit 0\nprintf '%s\\n' '{}' >\"$T_PUSH_FAULT\"",
            fault(&fresh)
        ),
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    has(
        &r.out,
        &format!(
            "starting #7 alone: the sandbox could not push at {at}, and this start asks again"
        ),
    );
    let renewed = format!("{}\n", fault(&fresh));
    assert_eq!(
        kept_fault(&w),
        renewed,
        "the refusal writes the record fresh"
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    // The renewal holds: the spent start freed no more, and #8, which never
    // ran, waits on the young file.
    assert_eq!(w.started(), "7 ", "the renewed fault starts nothing");
    lacks(&r.out, "starting #");
    has(&r.out, "holding: the sandbox cannot push:");
    assert_eq!(kept_fault(&w), renewed, "no poll touches the file");
    drop(served);
}
