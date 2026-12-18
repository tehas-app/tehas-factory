//! The checkout and the code index, edits after the label, pull requests
//! that close the issue, and the branch. The pure rules of edits and
//! renames are the fixtures of tests/fixtures/approval.json. The site
//! answers from the ports' fake, served as the operator's site: a poll of
//! these laws runs no gh.

mod common;

use common::{has, no_pinned_tool_ran, served_world};

fn git(dir: &std::path::Path, args: &[&str]) -> String {
    let out = std::process::Command::new("git")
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
    let site = tehas_ports::fake::World::new();
    let (w, served) = served_world(&site, "co-index-dry", 1);
    w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(w.calls("fake-index"), "");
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
