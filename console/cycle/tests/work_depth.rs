//! The history of a cycle's workspace, TEHAS_CLONE_DEPTH: the default branch
//! alone at the depth, all of it for 0, and a value that is no depth stopping
//! the start before anything is cloned. A refresh whose pull request started
//! beyond the depth has its workspace deepened to the commit the branch
//! started from, so the conflict check judges the merge and
//! `git merge-base --is-ancestor` answers there as in a full clone.

mod work;

use std::fs;
use work::{absent, git_out, has, World};

/// Twenty commits on main and a branch of the product beside it.
fn twenty(name: &str) -> World {
    let w = World::new(name);
    w.stub_github();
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
