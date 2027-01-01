//! The checkout and the code index, edits after the label, pull requests
//! that close the issue, and the branch. The pure rules of edits and
//! renames are the fixtures of tests/fixtures/approval.json. The site
//! answers from the ports' fake, served as the operator's site: a poll of
//! these laws runs no gh.

use crate::common;

use common::{has, no_pinned_tool_ran, served_world};

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = tehas_core::testing::git()
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

#[test]
fn a_dry_run_refreshes_no_index_and_says_the_status_it_does_not_run() {
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "co-index-dry", 1);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(w.calls("fake-index") + &w.calls("fake-status"), "");
    has(
        &r.out,
        "would run the status, which gives the shipped label to ",
    );
}

/// A cycle that runs leaves the index as it is, so there is nothing to say of it.
#[test]
fn the_index_has_a_line_only_while_no_cycle_runs() {
    let gate = |running: &[u64]| {
        let running = running.to_vec();
        tehas_dispatch::Action::IndexGate { running }.would().len()
    };
    assert_eq!((gate(&[]), gate(&[7])), (1, 0));
}

#[test]
fn a_checkout_without_origin_head_stops_before_any_label_changes() {
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "co-no-head", 1);
    git(&w.checkout(), &["remote", "set-head", "origin", "-d"]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "default branch");
    // Nothing reached the site before the stop: no write of the ports, and
    // the rules touched no mark.
    assert!(site.wrote().is_empty(), "{:?}", site.wrote());
    assert_eq!(w.marks(None), 0);
}

#[test]
fn init_labels_is_tehas_labels_now_here_it_is_an_unknown_argument() {
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "co-init-labels", 1);
    let r = w.dispatch(&["--init-labels"]);
    drop(served);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "tehas dispatch: unknown argument: --init-labels");
    no_pinned_tool_ran(&w);
}
