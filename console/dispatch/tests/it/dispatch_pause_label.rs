//! The `tehas:pause` label grants nothing. The control issue is gone and
//! pause is the host flag alone; a `tehas:pause` a person left on an issue
//! holds no start and pauses no factory. The answers are the ports' fake,
//! served as the operator's site: the labels live in the marks, not here.

use crate::common;

use common::{credited_mark, lacks, pin_ready, ready_mark, served_world, READY_PIN};
use tehas_ports::{Mark, MarkName};

fn pause_mark() -> Mark {
    Mark::Project(MarkName::new("tehas:pause").unwrap())
}

#[test]
fn a_pause_label_on_a_ready_issue_starts_it_and_pauses_nothing() {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    // alice applied ready: the event the credit judge credits her for.
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready)
            .marked(pause_mark(), "alice")
            .seeded(asked)
    });
    let (w, served) = served_world(&world, "pl-grants-nothing", 1);
    pin_ready(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 ", "{}", r.out);
    lacks(&r.out, "paused");
}

#[test]
fn a_pause_label_on_its_own_holds_nothing_back() {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .marked(pause_mark(), "alice")
    });
    let (w, served) = served_world(&world, "pl-grants-nothing-alone", 1);
    pin_ready(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(&r.out, "paused");
}
