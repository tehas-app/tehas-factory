//! `tehas phase lift <issue>`: the person's lift of a gate hold
//! (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2). A gate
//! holds an issue for want of an answer from the door; a person lifts the
//! hold by marking the issue's entry in the kept gate book lifted: it
//! stands, but names no hold, until the start it carries has gone and the
//! lift is spent. The lift touches that book and nothing else: whether the
//! operator is down or not, the door's socket is never opened, and no
//! other file of the home moves.

use crate::common;

use common::*;
use std::path::Path;
use tehas_core::plugin::gate::{read_book_file, write_book, HeldEntry};

/// Stand the kept book of the gate in the home, holding these issues.
fn book(home: &Path, issues: &[(u64, &str)]) {
    let entries: Vec<HeldEntry> = issues
        .iter()
        .map(|(n, p)| HeldEntry {
            issue: *n,
            plugin: p.to_string(),
            text: format!("plugin {p} unavailable: the plugin operator is not running"),
            lifted: false,
        })
        .collect();
    write_book(home, &entries).expect("the kept book stands");
}

/// The person's lift, with the door down: no listener stands anywhere, and
/// the lift neither asks the door nor waits for it. The issue names no
/// hold any more, and the rest of the book stands.
#[test]
fn the_persons_lift_takes_the_issue_out_of_the_gate_book_with_the_door_down() {
    let w = World::new("phase-lift");
    book(&w.home, &[(40, "guard"), (12, "other")]);
    let ran = w.tehas("phase", &["lift", "40"]);
    assert_eq!(ran.rc, 0, "the lift of a held issue exits 0: {}", ran.out);
    let (held, entries) = read_book_file(&w.home);
    assert_eq!(
        held.issues(),
        &[12],
        "the lifted issue names no hold, the rest stand"
    );
    assert!(
        entries.iter().any(|e| e.issue == 40 && e.lifted),
        "the lifted entry stands in the book, marked, until its start goes"
    );
}

/// A lift of an issue nothing holds changes nothing — the book stands as
/// it stood — and says so.
#[test]
fn a_lift_of_an_issue_nothing_holds_changes_nothing_and_says_so() {
    let w = World::new("phase-lift-none");
    book(&w.home, &[(12, "other")]);
    let ran = w.tehas("phase", &["lift", "40"]);
    assert_eq!(ran.rc, 0, "nothing to lift is no fault: {}", ran.out);
    assert!(
        ran.out.contains("nothing holds #40"),
        "the lift says so: {}",
        ran.out
    );
    let (held, entries) = read_book_file(&w.home);
    assert_eq!(held.issues(), &[12], "the book stands as it stood");
    assert_eq!(
        entries[0].plugin, "other",
        "and says the same thing it said"
    );
}
