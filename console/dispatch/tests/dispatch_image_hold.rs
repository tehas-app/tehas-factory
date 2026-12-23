//! The poll's question of the image before its first start: an image older
//! than the host carries no credential helper for a container's git, and a
//! start that signed with it would take the missing file for a refused push.
//! The poll asks once, starts nothing and says one line with the cure; with
//! the image built, the same lane starts (tehas-app/tehas-factory#5087).

mod common;

use common::{credited_mark, has, lacks, pin_ready, ready_mark, served_world, READY_PIN};
use tehas_core::time;

/// The ready mark of the site and alice's label event for it, which the
/// credit judge reads.
fn ready_credit(site: &tehas_ports::fake::World) -> (tehas_ports::Mark, tehas_ports::TicketEvent) {
    let ready = ready_mark(site);
    let asked = credited_mark(site, ready.clone(), "alice", time::now() - 60, READY_PIN);
    (ready, asked)
}

/// Two ready issues on the served site, with the host able to start both.
fn two_ready(name: &str) -> (common::World, tehas_adapter_api::serve::Served) {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let ticket = |n: u64, t: tehas_ports::fake::TicketSpec| {
        t.title(&format!("Issue {n}"))
            .text(common::WORDS)
            .mark(ready.clone())
            .seeded(asked.clone())
    };
    let world = site.ticket(7, |t| ticket(7, t)).ticket(8, |t| ticket(8, t));
    let (w, served) = served_world(&world, name, 2);
    pin_ready(&w);
    (w, served)
}

/// An old image: the poll asks it once, before its first start, and starts
/// nothing, moves no label and spends no approval; one line says the cure,
/// and the host's own build command is named in it.
#[test]
fn an_old_image_holds_every_start_of_the_poll_and_says_the_cure_once() {
    let (w, served) = two_ready("hold-old-image");
    w.env("PI_ENSEMBLE_IMAGE", "tehas-sandbox:test");
    w.fs("fx/image.old", "");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        w.started(),
        "",
        "no start with an image that lacks the helper"
    );
    assert_eq!(w.marks(Some(7)), 0, "no label moved: {}", r.out);
    assert_eq!(w.marks(Some(8)), 0, "no label moved: {}", r.out);
    assert_eq!(
        r.out
            .matches("carries no /usr/local/bin/tehas-git-credential")
            .count(),
        1,
        "one line each poll: {}",
        r.out
    );
    has(&r.out, "sandbox/build.sh");
    has(&r.out, "the starts wait for the next poll");
}

/// The same two issues and the same poll with the image built: both start,
/// and the hold is said no more.
#[test]
fn the_same_poll_with_the_image_built_starts_both_ready_issues() {
    let (w, served) = two_ready("hold-built-image");
    w.env("PI_ENSEMBLE_IMAGE", "tehas-sandbox:test");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    lacks(&r.out, "carries no /usr/local/bin/tehas-git-credential");
}
