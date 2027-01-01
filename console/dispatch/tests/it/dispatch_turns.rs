//! Labels on parked and planning issues, planning turns run as units, and a
//! bot account in the allowed list.

use crate::common;

use common::*;
use serde_json::json;
use std::fs::{self};
use std::path::PathBuf;

fn beside(w: &World, ext: &str) -> PathBuf {
    let mut p = w.record().into_os_string();
    p.push(ext);
    p.into()
}

/// A later turn of #7 that a restart cut off.
fn cut_off_later_turn(w: &World) {
    w.planning();
    w.fx("asking.json", "[]");
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "running": true}),
    );
}

#[test]
fn a_first_turn_cut_off_by_a_restart_says_nothing_while_its_label_change_fails() {
    let w = World::new("turns");
    w.planning();
    w.fx("asking.json", "[]");
    w.t_plan(7, json!({"turns": 0, "running": true}));
    w.touch("edit-fails");
    let rows = |w: &World| w.row(&["history-show", "7", "--kind", "plan"])["rows"].clone();
    let lines = rows(&w).as_array().map(Vec::len);
    w.poll();
    assert_eq!(w.notes_any(), 0);
    assert_eq!(w.rec()["running"], json!(true));
    // No end is on record: the next poll finds the same turn.
    assert_eq!(rows(&w).as_array().map(Vec::len), lines);
}

#[test]
fn a_record_of_a_turn_in_flight_or_waiting_to_be_posted_is_not_cleaned_up() {
    let w = World::new("turns");
    cut_off_later_turn(&w);
    w.dispatch(&["--dry-run"]);
    assert_eq!(w.rec_open(), "open");
    w.planning();
    w.fx("asking.json", "[]");
    w.t_plan(
        7,
        json!({"turns": 1, "options": ["Adopt all", "Change some"], "pending": true}),
    );
    fs::copy(w.fx.join("plan-result.json"), beside(&w, ".out")).unwrap();
    w.touch("post-fails");
    w.poll();
    assert_eq!(w.rec_open(), "open");
    assert_eq!(w.rec()["pending"], json!(true));
}

#[test]
fn a_session_whose_record_is_gone_is_not_announced_while_its_labels_cannot_be_removed() {
    let w = World::new("turns");
    w.planning();
    w.store_ok(&["plan-end", "7", "--close"]);
    w.comments(7, &plan_body("x", " ", " ", 1, ""), "alice", json!([]));
    w.touch("edit-fails");
    w.poll();
    assert_eq!(w.notes_any(), 0);
}

#[test]
fn the_bot_s_login_is_the_one_the_app_kept_and_get_user_is_not_asked() {
    let w = World::new("turns");
    let s = w.serve(default_world());
    let r = w.poll();
    lacks(&r.out, "the bot's own login could not be read");
    // Nothing ran, and no call of the identity port stands in the asked
    // record: the login the app kept is the one the poll used.
    no_gh_ran(&w);
    assert!(
        s.asked()
            .iter()
            .all(|c| !matches!(c.op, tehas_ports::fake::Op::Identity(_))),
        "the poll asked an account of the site: {:?}",
        s.asked()
    );
    drop(s);
}
