//! The checkout and the code index, edits after the label, pull requests that
//! close the issue, and the branch. The pure rules of edits and renames are
//! the fixtures of tests/fixtures/approval.json.

mod common;

use common::*;
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

#[test]
fn a_dry_run_refreshes_no_index() {
    let w = World::new("co-index-dry");
    w.dispatch(&["--dry-run"]);
    assert_eq!(w.calls("fake-index"), "");
}

#[test]
fn a_checkout_without_origin_head_stops_before_any_label_changes() {
    let w = World::new("co-no-head");
    git(&w.checkout(), &["remote", "set-head", "origin", "-d"]);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "default branch");
    lacks(&w.gh(), "issue edit");
    assert_eq!(w.marks(None), 0);
}

#[test]
fn init_labels_is_tehas_labels_now_here_it_is_an_unknown_argument() {
    let w = World::new("co-init-labels");
    let r = w.dispatch(&["--init-labels"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --init-labels");
    assert_eq!(w.gh(), "");
}
