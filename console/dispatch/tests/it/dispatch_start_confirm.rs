//! The containers and locks a poll clears, a start that does not come up, the
//! approval record it leaves, the analytics a start records, and the labels a
//! poll cannot change. The pure rules are the fixtures of
//! tests/fixtures/start.json.

use crate::common;

use common::*;
use std::fs;

/// #9 marked running with no cycle, and its container left when `left`.
fn marked_9(w: &World, left: bool) {
    w.fx("marked.json", r#"[{"number":9}]"#);
    if left {
        w.touch("orphan-tehas-work-9");
    }
}

#[test]
fn the_container_of_a_cycle_that_holds_its_lock_is_not_touched() {
    let w = World::new("sc-held");
    w.slots(2, &[]);
    marked_9(&w, true);
    w.hold(9);
    w.poll();
    lacks(&w.calls("docker"), "rm ");
    w.release();
}

// --- The approval and the start on the state store --------------------------

#[test]
fn a_state_store_that_is_not_installed_stops_the_poll_at_78_before_any_call_to_github() {
    let w = World::new("sc-no-store");
    let s = w.serve(default_world());
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
    // Nothing ran and the site was never reached: the guard ends the poll
    // before any port opens.
    no_gh_ran(&w);
    assert!(
        s.asked().is_empty(),
        "the poll called the site before its guard: {:?}",
        s.asked()
    );
    assert_eq!(w.started(), "");
    drop(s);
}
