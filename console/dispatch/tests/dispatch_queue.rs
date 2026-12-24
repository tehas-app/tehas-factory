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
                .text("Words.")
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
                .text("Words.")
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
// on; one of an hour ago is past the wait, and the poll starts a push probe,
// which belongs to no issue. The record on disk stands until the probe takes it
// off or writes it fresh (console/cycle/tests/push_probe.rs).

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
            .text("Words.")
            .mark(ready.clone())
            .seeded(asked.clone())
    })
    .ticket(8, |t| {
        t.title("Eight").text("Words.").mark(ready).seeded(asked)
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
    lacks(&r.out, "start #");
    lacks(&r.out, "push probe");
    assert_eq!(w.calls("systemd-run"), "");
    assert_eq!(kept_fault(&w), text, "the poll touches no file");
}

/// What the unit of a push probe is started with.
const PROBE: &str = "--unit tehas-push-probe";

/// A push probe of an earlier poll ended with this status.
fn probe_ended(w: &World, rc: &str) {
    fs::write(Home::new(&w.home).state(State::PushProbeRc), rc).unwrap();
}

#[test]
fn a_dry_poll_on_an_aged_fault_starts_no_probe_and_keeps_the_hold() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let (w, served) = served_world(&ready_two(), "queue-fault-dry", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    probe_ended(&w, "78\n");
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(&r.out, "start #");
    lacks(&r.out, "push probe");
    assert_eq!(w.calls("systemd-run"), "");
    assert!(Home::new(&w.home).state(State::PushProbeRc).exists());
    assert_eq!(kept_fault(&w), text, "the dry poll touches no file");
}

/// Past its wait a fault costs no issue a start: the poll starts a check that
/// belongs to none, writes nothing on the site however often it comes, and asks
/// for no cycle token. The issues go on by themselves once the record is off.
#[test]
fn an_aged_push_fault_starts_a_probe_and_no_issue() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let world = ready_two();
    let (w, served) = served_world(&world, "queue-fault-aged", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    for polls in 1..=3 {
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.started(), "", "{}", r.out);
        has(
            &r.out,
            "push probe: asking the sandbox whether it can push, as tehas-push-probe.service",
        );
        has(&r.out, "holding: the sandbox cannot push:");
        assert_eq!(w.calls("systemd-run").matches(PROBE).count(), polls);
    }
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
    lacks(&w.calls("tehasbot"), "--cycle");
    let unit = w.calls("systemd-run");
    has(&unit, "/bin/tehasbot push-probe");
    has(&unit, "/bin/tehasbot\" push-probe --clean");
    has(&unit, "-p RuntimeMaxSec=");
    lacks(&unit, "ghs_");
    assert_eq!(kept_fault(&w), text, "the poll touches no file");
    fs::remove_file(Home::new(&w.home).state(State::PushFault)).unwrap();
    probe_ended(&w, "0\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "push probe: the sandbox can push");
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
}

/// The unit's own script: the probe's status is kept, and only a push that
/// works asks for a poll at once. A host that cannot ask would poll without end.
#[test]
fn a_probe_that_ends_asks_for_a_poll_only_when_the_push_works() {
    for (rc, again) in [(0, true), (3, false), (78, false)] {
        let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
        let (w, served) = served_world(&ready_two(), &format!("queue-probe-{rc}"), 2);
        pin_ready(&w);
        seed_fault(&w, &at);
        // The unit, run to its end, with a probe that ends so.
        tehas_core::testing::write_exe(
            w.t().join("probe"),
            format!("#!/bin/sh\necho said $1\nexit {rc}\n"),
        )
        .unwrap();
        w.stub(
            "systemd-run",
            r#"while [ "$1" != env-sh ]; do shift; done; shift
"${@:1:7}" "$T/probe" "${@:9}""#,
        );
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{}", r.out);
        let home = Home::new(&w.home);
        let kept = fs::read_to_string(home.state(State::PushProbeRc)).unwrap();
        assert_eq!(kept.trim(), rc.to_string());
        assert_eq!(home.state(State::DispatchAgain).exists(), again, "{rc}");
        let log = fs::read_to_string(w.home.join("logs/dispatch-push-probe.log")).unwrap();
        assert_eq!(log, "said push-probe\n");
    }
}

/// A probe that was refused wrote the record fresh, so the poll waits again. One
/// that could not ask left it, so the poll says so and asks again.
#[test]
fn a_refused_probe_renews_the_wait_and_one_that_could_not_ask_is_asked_again() {
    let (w, served) = served_world(&ready_two(), "queue-probe-ends", 2);
    pin_ready(&w);
    let now = tehas_core::time::now();
    seed_fault(&w, &tehas_core::time::iso(now - 10));
    probe_ended(&w, "3\n");
    let r = w.poll();
    has(&r.out, "push probe: the sandbox cannot push, see ");
    lacks(&r.out, "asking the sandbox");
    assert_eq!(w.calls("systemd-run"), "");
    // Said once.
    lacks(&w.poll().out, "push probe");
    seed_fault(&w, &tehas_core::time::iso(now - 3600));
    probe_ended(&w, "78\n");
    let r = w.poll();
    drop(served);
    has(
        &r.out,
        "WARN: the sandbox could not be asked whether it can push, see ",
    );
    has(&r.out, "asking the sandbox");
    assert_eq!(w.calls("systemd-run").matches(PROBE).count(), 1);
    assert_eq!(w.started(), "");
}

/// A start whose push check was refused left `needs-human-attention` on its
/// issue. A person's fresh `tehas:ready` starts it again, and the start's
/// record says it answers that label: the cycle takes it off on that word
/// (console/cycle/tests/push_refused.rs).
#[test]
fn a_fresh_tehas_ready_answers_the_attention_label_of_a_refused_start() {
    let needs = tehas_ports::Mark::State(tehas_ports::State::NeedsPerson);
    let site = ready_two().ticket(7, |t| t.mark(needs));
    let (w, served) = served_world(&site, "queue-refused-again", 2);
    pin_ready(&w);
    w.past(
        7,
        "alice",
        "approved",
        "2026-10-01T00:00:00Z",
        &["--status", "push-fault"],
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(a["current"]["how"], "approved", "{a}");
    assert_eq!(a["current"]["input"]["attention"], true, "{a}");
}
