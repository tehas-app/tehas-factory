//! What a poll with no room for a cycle says of a change and of a
//! `tehas:blocked` comment that does not count for its account.

use super::ids::{author, says, Id};
use super::ids_doubt::held_for_accounts;
use super::ids_edit::{approved, edited, renamed};
use super::*;

const NO_COUNT: &str = "is there and does not count: it has another user id";

/// Two polls of a host with no room: each logs `what` once and has it in its
/// report. Nothing starts, and the issue is told nothing.
#[track_caller]
fn said(case: &str, w: &World, world: &Fake, what: &str) {
    for _ in 0..2 {
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{case}: {out}");
        let line = format!("WARN: #7: {what} of alice {NO_COUNT}");
        assert_eq!(out.matches(&line).count(), 1, "{case}: {out}");
        let held = held_for_accounts(w);
        assert_eq!(held.len(), 1, "{case}: {held:?} {out}");
        assert!(held[0].0.contains(what), "{case}: {held:?}");
        assert!(held[0].1.contains("--accept-id alice"), "{case}: {held:?}");
        assert_eq!(said_of(world, 7), Vec::<String>::new(), "{case}: {out}");
    }
}

/// With comment approval and without it, by the text and by the title, of an
/// issue's own approval and of its epic's.
#[test]
fn a_change_that_does_not_count_is_said_with_no_room() {
    type Change = fn(&Fake, tehas_ports::Account, i64);
    let changes: [(&str, Change); 2] = [
        ("edit", |w, by, ago| edited(w, by, ago, "Other words.")),
        ("title", renamed),
    ];
    for (case, change) in changes {
        for (from, ago) in [(From::Comment, 300), (From::Epic, 300), (From::Epic, 800)] {
            let world = match ago {
                300 => site(from, &[], &[("alice", 600, true)]),
                _ => site(from, &[600], &[(MILL, 100, true)]),
            };
            change(&world, author(&world, "alice", Id::Another), ago);
            let (w, _served) = host(&world, from);
            w.limit(0, true, "", "industry: nothing waiting");
            said(&format!("{case} {from:?} {ago}"), &w, &world, "an edit");
        }
    }
}

#[test]
fn a_blocked_comment_that_does_not_count_is_said_with_no_room() {
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    let world = site_with(&[Mark::Act(Act::Block)], From::Comment, &[600], &[]);
    let now = tehas_core::time::now();
    let on = credited_mark(
        &world,
        Mark::Act(Act::Block),
        "alice",
        now - 100,
        BLOCKED_PIN,
    );
    let world = world
        .ticket(7, |t| t.seeded(on))
        .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)))
        .ticket(12, |t| {
            t.title("Twelve").closed(tehas_ports::CloseReason::Done)
        });
    let marker = format!("<!-- {word} by=12 -->");
    says(&world, ("alice", Id::Another), 90, &marker);
    let (w, _served) = host(&world, From::Comment);
    pins_saved(&w, &[(READY, READY_PIN), (word, BLOCKED_PIN)]);
    w.limit(0, true, "", "industry: nothing waiting");
    said("blocked", &w, &world, &format!("a `{word}` comment"));
}

/// A person's choice of the driver, taken off by another account with their
/// login.
#[test]
fn a_driver_label_whose_removal_does_not_count_is_said_with_no_room() {
    const LEAN_PIN: &str = "LA_choice_lean";
    let word = tehas_core::credit::GrantLabel::Lean.name();
    let world = approved();
    let lean = Mark::Choice(tehas_ports::Choice::Lean);
    let now = tehas_core::time::now();
    let on = credited_mark(&world, lean.clone(), "alice", now - 700, LEAN_PIN);
    let mut off = credited_mark(&world, lean.clone(), "alice", now - 650, LEAN_PIN);
    off.what = Happened::Unmarked(lean.clone());
    off.by = Some(author(&world, "alice", Id::Another));
    // A closed issue carries it, so the poll reads the label's id.
    let world = world
        .ticket(7, |t| t.seeded(on).seeded(off))
        .ticket(901, |t| {
            t.title("Old")
                .mark(lean)
                .closed(tehas_ports::CloseReason::Done)
        });
    let (w, _served) = host(&world, From::Comment);
    pins_saved(&w, &[(READY, READY_PIN), (word, LEAN_PIN)]);
    w.limit(0, true, "", "industry: nothing waiting");
    said("driver", &w, &world, &format!("a removal of {word}"));
}

/// A change by the account on record is no doubt, and a drained factory says
/// nothing.
#[test]
fn a_change_that_counts_or_a_drained_factory_says_nothing_with_no_room() {
    for (id, drained) in [(Id::Recorded, false), (Id::Another, true)] {
        let world = site(From::Comment, &[], &[("alice", 600, true)]);
        edited(&world, author(&world, "alice", id), 300, "Other words.");
        let (w, _served) = host(&world, From::Comment);
        match drained {
            true => w.limit(0, false, "", "draining"),
            false => w.limit(0, true, "", "industry: nothing waiting"),
        };
        let out = w.poll().out;
        assert!(!out.contains("does not count"), "{id:?}: {out}");
        assert_eq!(held_for_accounts(&w), Vec::new(), "{id:?}: {out}");
    }
}
