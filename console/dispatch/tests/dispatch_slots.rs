//! Slots, the CPU ceiling, the start order and the cap on unreviewed work,
//! where a poll's process says more than its decision: the index, the
//! store's start order and a start that fails. The issues answer from the
//! ports' fake, served as the operator's site; what the laws once read of
//! the calls to gh they now read of the outcome and of no gh running at
//! all.

mod common;

use common::{
    credited_mark, has, no_pinned_tool_ran, patched_of, pin_ready, ready_mark, slot_lines, World,
    MINIMAL, READY_PIN,
};
use tehas_ports::fake::{BoardOp, Op};
use tehas_ports::{Mark, State};

/// A mark of the journal as the served branch writes it: the typed mark,
/// named here by the variant the table's last column gives it.
fn word_mark(key: &str) -> Mark {
    match key {
        "State::Running" => Mark::State(State::Running),
        "State::NeedsPerson" => Mark::State(State::NeedsPerson),
        _ => panic!("the law names no known mark: {key}"),
    }
}

/// The ready mark of the site and alice's label event for it, which the
/// credit judge reads.
fn ready_credit(site: &tehas_ports::fake::World) -> (tehas_ports::Mark, tehas_ports::TicketEvent) {
    let ready = ready_mark(site);
    let asked = credited_mark(
        site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    (ready, asked)
}

/// A ticket of the site, ready by alice's event.
fn ready_ticket(
    n: u64,
    ready: &tehas_ports::Mark,
    asked: &tehas_ports::TicketEvent,
    t: tehas_ports::fake::TicketSpec,
) -> tehas_ports::fake::TicketSpec {
    t.title(&format!("Issue {n}"))
        .text(common::WORDS)
        .mark(ready.clone())
        .seeded(asked.clone())
}

/// A held cycle's issue on the site: it answers as the running cycle it is.
fn running_ticket(n: u64, t: tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec {
    t.title(&format!("Running {n}"))
        .mark(Mark::State(State::Running))
}

/// The host of a slots law: `world` served on the shared seam to a fresh
/// host of `slots` slots, whose instance names the site's project and
/// checkout. Keep the stand while the case polls.
fn served(world: tehas_ports::fake::World, name: &str, slots: u32) -> (World, common::Stand) {
    let w = World::new(name);
    let s = w.serve(world);
    let lines = slot_lines(&s.world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(slots, &words);
    (w, s)
}

/// The instance words of the served site: a minimal instance without its
/// own repository, the site's project and checkout, and `more` beside them.
fn instance_words(world: &tehas_ports::fake::World, w: &World, more: &[&str]) -> Vec<String> {
    let mut words: Vec<String> = MINIMAL
        .iter()
        .filter(|l| !l.starts_with("TEHAS_REPO="))
        .map(|l| l.to_string())
        .collect();
    words.extend(slot_lines(world, w));
    words.extend(more.iter().map(|l| l.to_string()));
    words
}

#[test]
fn the_index_is_refreshed_once_before_the_first_start() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(7, |t| ready_ticket(7, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &ready, &asked, t));
    let (w, s) = served(world, "slots-index", 2);
    pin_ready(&w);
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ");
    assert_eq!(w.calls("fake-index").trim_end(), "--before-cycle");
    assert!(!w.t().join("calls/index.late").exists());
}

// nproc is stubbed to 8, and reset()'s slice has room for ten.
#[test]
fn the_ceiling_defaults_to_the_stubbed_hosts_cpus_minus_one_seven() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let mut world = site;
    for n in 7..=14 {
        let (ready, asked) = (ready.clone(), asked.clone());
        world = world.ticket(n, move |t| ready_ticket(n, &ready, &asked, t));
    }
    for n in 20..=26 {
        world = world.ticket(n, |t| running_ticket(n, t));
    }
    // No TEHAS_MAX_CYCLES: the ceiling comes from the host, not the slots.
    let (w, s) = served(world, "slots-ceiling", 1);
    pin_ready(&w);
    let words = instance_words(&s.world, &w, &[]);
    w.instance(&words.iter().map(String::as_str).collect::<Vec<_>>());
    for n in 20..=26 {
        w.hold(n);
    }
    let r = w.poll();
    drop(s);
    assert_eq!(w.calls("fake-start"), "");
    has(&r.out, "holding: 7 cycles are running (limit 7)");
}

#[test]
fn the_start_order_on_the_store_puts_an_issue_first() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(3, |t| ready_ticket(3, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &ready, &asked, t));
    let (w, s) = served(world, "slots-order", 2);
    pin_ready(&w);
    w.store_ok(&["order-set", "--issues", "8"]);
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "8 3 ");
}

#[test]
fn with_only_a_ready_issue_outside_the_start_order_on_the_store_waits() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(3, |t| ready_ticket(3, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &ready, &asked, t));
    let (w, s) = served(world, "slots-only", 2);
    pin_ready(&w);
    w.store_ok(&["order-set", "--issues", "8", "--only"]);
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "8 ");
    has(&r.out, "wait #3: not in the start order (--only)");
}

#[test]
fn a_start_order_that_expired_orders_nothing() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(3, |t| ready_ticket(3, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &ready, &asked, t));
    let (w, s) = served(world, "slots-expired", 2);
    pin_ready(&w);
    w.store_ok(&["order-set", "--issues", "8", "--only", "--until", "1000"]);
    let r = w.poll();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "3 8 ");
    has(
        &r.out,
        "order expired at 1970-01-01T00:16:40Z: ready issues start lowest number first",
    );
}

#[test]
fn with_every_slot_taken_nothing_is_started_and_no_ready_issue_is_looked_at() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let mut world = site;
    for n in [7, 8] {
        let (ready, asked) = (ready.clone(), asked.clone());
        world = world.ticket(n, move |t| ready_ticket(n, &ready, &asked, t));
    }
    for n in [9, 10] {
        world = world.ticket(n, |t| running_ticket(n, t));
    }
    let (w, s) = served(world, "slots-full", 2);
    pin_ready(&w);
    w.hold(9);
    w.hold(10);
    let r = w.poll();
    // Nothing runs per issue: no pinned tool runs, and with every slot
    // taken the poll read the open work once and asked nothing per issue:
    // its room reads as unknown, not as a figure read.
    no_pinned_tool_ran(&w);
    assert_eq!(
        w.dispatch_state()["awaitRoom"],
        serde_json::Value::Null,
        "{}",
        w.dispatch_state()
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-start"), "");
    assert_eq!(
        s.calls(Op::Board(BoardOp::OpenWork)),
        1,
        "the full poll did not read the open work just once: {:?}",
        s.asked()
    );
    let d = w.dispatch(&["--dry-run"]);
    drop(s);
    has(&d.out, "holding: 2 cycles are running (limit 2)");
}

// The fixture of this name checks the dry run's decision; this one the
// real poll's.
#[test]
fn at_the_cap_nothing_is_started_whatever_slots_are_free() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let mut world = site;
    for n in [7, 8] {
        let (ready, asked) = (ready.clone(), asked.clone());
        world = world.ticket(n, move |t| ready_ticket(n, &ready, &asked, t));
    }
    // #5 awaits merge; #9 is the held cycle, answering as the running
    // issue it is.
    world = world.ticket(5, |t| {
        t.title("Five").mark(Mark::State(State::AwaitingMerge))
    });
    world = world.ticket(9, |t| running_ticket(9, t));
    let (w, s) = served(world, "slots-cap", 1);
    pin_ready(&w);
    let lines = slot_lines(&s.world, &w);
    let mut more: Vec<&str> = vec!["TEHAS_MAX_AWAITING=2"];
    more.extend(lines.iter().map(String::as_str));
    w.slots(3, &more);
    w.hold(9);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-start"), "");
    let d = w.dispatch(&["--dry-run"]);
    drop(s);
    has(
        &d.out,
        "holding: 1 issues await merge and 1 cycles are running (limit 2)",
    );
}

#[test]
fn the_index_is_not_refreshed_under_a_running_cycle() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(7, |t| ready_ticket(7, &ready, &asked, t))
        .ticket(9, |t| running_ticket(9, t));
    let (w, s) = served(world, "slots-index-held", 2);
    pin_ready(&w);
    w.hold(9);
    let r = w.poll();
    drop(s);
    assert_eq!(w.calls("fake-start").trim_end(), "7");
    assert_eq!(w.calls("fake-index"), "");
    has(&r.out, "the code index stays as it is: a cycle is running");
}

#[test]
fn a_cycle_that_does_not_start_does_not_stop_the_next_one_and_the_poll_ends_with_1() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site
        .ticket(7, |t| ready_ticket(7, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &ready, &asked, t));
    let (w, s) = served(world, "slots-start-fails", 2);
    pin_ready(&w);
    // fake-start fails for issue 7 only.
    w.stub(
        "fake-start",
        r#"[ "$1" != 7 ] || exit 1
flock -w 5 "$T_CYCLES/$1.lock" "$T/store-bin" cycle-start "$1" >/dev/null"#,
    );
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    // The served branch keeps the change in the journal as the typed mark
    // the table names by its word.
    assert!(
        w.off(7, word_mark("State::Running")) && w.on(7, word_mark("State::NeedsPerson")),
        "{:?}",
        w.writes_of(7)
    );
    // Nothing was taken off #8 beyond the ready mark its own start takes:
    // the failed start of #7 wrote nothing back on #8. The served branch
    // has no `issue edit --remove-label` to lack, so the law reads the
    // writes: #8 carries its running mark and asks no person.
    no_pinned_tool_ran(&w);
    assert!(
        w.on(8, word_mark("State::Running")) && !w.off(8, word_mark("State::Running")),
        "{:?}",
        w.writes_of(8)
    );
    assert!(
        !w.on(8, word_mark("State::NeedsPerson")) && patched_of(&s.world, 8).is_empty(),
        "{:?}",
        w.writes_of(8)
    );
    assert_eq!(w.started(), "7 8 ");
    drop(s);
}
