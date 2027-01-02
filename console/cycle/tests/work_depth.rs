//! The history of a cycle's workspace, TEHAS_CLONE_DEPTH: the default branch
//! alone at the depth, all of it for 0, and a value that is no depth stopping
//! the start before anything is cloned. A refresh whose pull request started
//! beyond the depth has its workspace deepened to the commit the branch
//! started from, so the conflict check judges the merge and
//! `git merge-base --is-ancestor` answers there as in a full clone.

mod work;

use std::fs;
use std::path::Path;
use work::{absent, git_out, git_rc, has, World};

/// Twenty commits on main and a branch of the product beside it.
fn twenty(name: &str) -> World {
    let w = World::new(name);
    for n in 1..=20 {
        w.commit_upstream(&format!("main {n}"), None);
    }
    git_out(&w.upstream, &["branch", "other", "HEAD~5"]);
    w.fetched();
    w
}

fn count(w: &World) -> String {
    git_out(&w.ws, &["rev-list", "--count", "HEAD"])
}

#[test]
fn a_new_cycles_workspace_holds_the_default_branch_alone_at_the_depth_the_instance_sets() {
    let w = twenty("depth-3");
    w.minimal(&["TEHAS_CLONE_DEPTH=3"]);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        git_out(&w.ws, &["rev-parse", "HEAD"]),
        git_out(&w.upstream, &["rev-parse", "main"])
    );
    assert_eq!(count(&w), "3");
    // The cleaner goes by the host's own record of it.
    let tip = git_out(&w.upstream, &["rev-parse", "main"]);
    let start = tehas_core::started_from::read(&w.home, 7, Path::new(&w.ws));
    assert_eq!(start.unwrap(), [tip]);
    assert_eq!(
        git_out(&w.ws, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(
        git_out(&w.ws, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main\nrefs/remotes/origin/HEAD\nrefs/remotes/origin/main"
    );
    assert_eq!(git_out(&w.ws, &["tag"]), "");
}

#[test]
fn the_default_depth_is_100_commits() {
    let w = twenty("depth-default");
    w.minimal(&[]);
    for n in 21..=110 {
        w.commit_upstream(&format!("main {n}"), None);
    }
    w.fetched();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(count(&w), "100");
}

#[test]
fn tehas_clone_depth_0_gives_the_workspace_full_history() {
    let w = twenty("depth-0");
    for n in 21..=110 {
        w.commit_upstream(&format!("main {n}"), None);
    }
    w.fetched();
    let total = git_out(&w.upstream, &["rev-list", "--count", "main"]);
    w.minimal(&["TEHAS_CLONE_DEPTH=0"]);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(count(&w), total);
    assert_eq!(
        git_out(&w.ws, &["rev-parse", "--is-shallow-repository"]),
        "false"
    );
}

#[test]
fn a_depth_that_is_no_whole_number_stops_the_start_with_78_and_names_it_before_anything_is_cloned()
{
    let w = twenty("depth-bad");
    for bad in ["-1", "full", "01"] {
        w.clear_calls();
        let _ = fs::remove_dir_all(&w.ws);
        w.minimal(&[&format!("TEHAS_CLONE_DEPTH={bad}")]);
        let r = w.work7();
        assert_eq!(r.rc, 78, "{bad}: {}", r.out);
        has(
            &r.out,
            "TEHAS_CLONE_DEPTH is not valid: expected a whole number of 0 or more",
        );
        assert!(absent(&w.ws), "{bad}: the workspace was made");
        assert!(w.cycle_args().is_empty(), "{bad}: a container started");
    }
}

// --- A refresh of a pull request that started beyond the depth -------------

/// A pull request's branch off main of `n` commits, the first writing `file`,
/// then main moved on by 8 commits, the last writing `file` too for a
/// conflict. The branch's first head and its last.
fn old_pr(w: &World, branch: &str, file: &str, n: u32, conflict: bool) -> (String, String) {
    let up = &w.upstream;
    git_out(up, &["checkout", "-q", "-b", branch, "main"]);
    w.commit_upstream("the pull request", Some((file, "the pull request's line")));
    let first = git_out(up, &["rev-parse", "HEAD"]);
    for k in 2..=n {
        w.commit_upstream(&format!("the pull request {k}"), None);
    }
    let last = git_out(up, &["rev-parse", "HEAD"]);
    git_out(up, &["checkout", "-q", "main"]);
    for k in 1..=7 {
        w.commit_upstream(&format!("main moves {k}"), None);
    }
    w.commit_upstream("main moves 8", conflict.then_some((file, "main moved on")));
    w.fetched();
    (first, last)
}

fn refreshed(name: &str) -> World {
    let w = twenty(name);
    w.caps_continue();
    w.minimal(&["TEHAS_CLONE_DEPTH=3"]);
    w
}

#[test]
fn a_conflict_refresh_on_a_branch_that_started_beyond_the_depth_is_judged_and_names_the_file() {
    let w = refreshed("depth-conflict");
    let (_, head) = old_pr(&w, "feature/far", "far.txt", 2, true);
    w.refresh_start(&head);
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(w.cycle_args().is_empty());
    has(
        &r.out,
        "pull request #50 conflicts with origin/main in 1 file(s)",
    );
    assert_eq!(
        w.refresh_conflict(),
        r#"{"branch":"main","more":0,"paths":["far.txt"],"pr":50}"#
    );
    // The clone that it was judged in goes with the start.
    assert!(!w.ws.exists());
}

#[test]
fn a_pull_request_picked_up_again_its_head_reviewed_earlier_beyond_the_depth_is_an_ancestor_of_its_head(
) {
    let w = refreshed("depth-again");
    let (first, head) = old_pr(&w, "feature/long", "long.txt", 12, false);
    w.refresh_start(&head);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(&w.cycle_args().join(" "), "--continue-pr");
    assert_eq!(
        git_rc(&w.ws, &["merge-base", "--is-ancestor", &first, &head]),
        0
    );
    assert_eq!(
        git_out(&w.ws, &["merge-base", "origin/main", &head]),
        git_out(&w.upstream, &["merge-base", "main", &head])
    );
    // And it is still shallow below the start of the branch.
    assert_eq!(
        git_out(&w.ws, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    // The head has files of its own, so it is on record beside the tip.
    let tip = git_out(&w.upstream, &["rev-parse", "main"]);
    let start = tehas_core::started_from::read(&w.home, 7, Path::new(&w.ws));
    assert_eq!(start.unwrap(), [head, tip]);
}

#[test]
fn a_refresh_whose_head_the_checkout_does_not_hold_starts_no_container_78_and_says_why() {
    let w = refreshed("depth-unheld");
    w.refresh_start(&"b".repeat(40));
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(w.cycle_args().is_empty());
    has(
        &r.out,
        "the workspace of the refresh of pull request #50 cannot hold the commit its branch started from",
    );
    assert_eq!(w.refresh_conflict(), "");
    // A commit that the checkout has not would keep the cleaner from every answer.
    let record = tehas_core::home::Home::new(&w.home).cycle_note(7, "started-from");
    assert!(!record.exists());
}
