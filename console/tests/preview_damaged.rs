//! `tehasbot preview` with a home that stands in a person's repository. git
//! works in the previews' own clone alone, also where that one does not open.
//! Run as a host runs it, on the stubs of console/tests/preview/.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Every file and folder under `dir`, with what the files hold.
fn whole(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            let is_dir = path.is_dir();
            all.insert(path.clone(), (!is_dir).then(|| fs::read(&path).unwrap()));
            if is_dir {
                open.push(path);
            }
        }
    }
    all
}

fn copy(w: &World) -> PathBuf {
    pdir(w).join("repo.git")
}

/// The person's repository around the home.
fn outer(w: &World) -> PathBuf {
    w.t().join(".git")
}

/// A host with a preview of 7, in a repository of a person with an origin, a
/// staged file, and refs of the names the previews use.
fn within(name: &str) -> World {
    let w = served(name);
    let a = s_commit(&w, "feature");
    s_pull(&w, 7, &a);
    s_run(&w, "");
    assert_eq!(state_of(&w, "7"), "serving");
    let t = w.t();
    git_in(t, &["init", "-q", "-b", "main"]);
    git_in(
        t,
        &["remote", "add", "origin", "https://person.example/own"],
    );
    let who = ["-c", "user.name=t", "-c", "user.email=t@example.org"];
    let own = ["commit", "-q", "--allow-empty", "-m", "own"];
    git_in(t, &[&who[..], &own].concat());
    for n in ["7", "9"] {
        git_in(t, &["update-ref", &format!("refs/preview/{n}"), "HEAD"]);
    }
    fs::write(t.join("notes"), "staged\n").unwrap();
    git_in(t, &["add", "notes"]);
    w
}

type Harm = fn(&Path);

fn head_empty(repo: &Path) {
    fs::write(repo.join("HEAD"), "").unwrap();
}

fn head_gone(repo: &Path) {
    fs::remove_file(repo.join("HEAD")).unwrap();
}

fn all_gone(repo: &Path) {
    fs::remove_dir_all(repo).unwrap();
    fs::create_dir(repo).unwrap();
}

/// [`within`] with a damaged copy. git that looks upward from it finds the
/// person's repository, and none of this machine's own.
fn harmed(name: &str, harm: Harm) -> World {
    let w = within(name);
    harm(&copy(&w));
    let found = git_in(&copy(&w), &["rev-parse", "--absolute-git-dir"]);
    assert_eq!(Path::new(&found), outer(&w));
    w
}

/// Nothing is built, git's reason is said, and with the folder gone the next
/// build makes the copy anew.
fn a_build(name: &str, harm: Harm) {
    let w = harmed(name, harm);
    let b = s_commit(&w, "other");
    s_pull(&w, 12, &b);
    let before = whole(&outer(&w));
    let r = s_run(&w, "");
    assert!(whole(&outer(&w)) == before, "{}", r.out);
    has(&r.out, "fatal: not a git repository: ");
    assert_eq!(state_of(&w, "12"), "");
    assert!(!log_of(&w, "12").exists());
    fs::remove_dir_all(copy(&w)).unwrap();
    s_run(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert!(whole(&outer(&w)) == before);
}

fn a_purge(name: &str, harm: Harm) {
    let w = harmed(name, harm);
    s_close(&w, 7);
    let before = whole(&outer(&w));
    let r = s_run(&w, "");
    assert!(whole(&outer(&w)) == before, "{}", r.out);
    has(&r.out, "#7: pull request no longer open, removed");
    assert_eq!(count(&pdir(&w), "7"), 0);
}

/// 9 is a name in the person's repository alone.
fn a_sweep(name: &str, harm: Harm) {
    let w = harmed(name, harm);
    let before = whole(&outer(&w));
    let r = s_run(&w, "--sweep");
    rc(&r, 0);
    lacks(&r.out, "#9");
    assert!(whole(&outer(&w)) == before, "{}", r.out);
}

cases! { a_build {
    a_build_with_an_empty_head_leaves_the_repository_around_alone: "build-empty", head_empty;
    a_build_with_no_head_leaves_the_repository_around_alone: "build-head", head_gone;
    a_build_with_an_empty_folder_leaves_the_repository_around_alone: "build-gone", all_gone;
}}

cases! { a_purge {
    a_purge_with_an_empty_head_leaves_the_repository_around_alone: "purge-empty", head_empty;
    a_purge_with_no_head_leaves_the_repository_around_alone: "purge-head", head_gone;
    a_purge_with_an_empty_folder_leaves_the_repository_around_alone: "purge-gone", all_gone;
}}

cases! { a_sweep {
    a_sweep_with_an_empty_head_takes_no_number_of_the_repository_around: "sweep-empty", head_empty;
    a_sweep_with_no_head_takes_no_number_of_the_repository_around: "sweep-head", head_gone;
    a_sweep_with_an_empty_folder_takes_no_number_of_the_repository_around: "sweep-gone", all_gone;
}}

#[test]
fn a_sound_copy_follows_a_moved_origin_and_is_purged_and_swept_as_before() {
    let w = within("sound");
    let before = whole(&outer(&w));
    let origin = ["config", "--get", "remote.origin.url"];
    let away = w.t().join("moved-away").display().to_string();
    git_in(&copy(&w), &["remote", "set-url", "origin", &away]);
    let b = s_commit(&w, "other");
    s_pull(&w, 12, &b);
    s_run(&w, "");
    let now = git_in(&copy(&w), &origin);
    assert_eq!(now, upstream(&w).display().to_string());
    assert_eq!(container_of(&w, "12"), b);
    let refs = || {
        let format = "--format=%(refname:lstrip=2)";
        git_in(&copy(&w), &["for-each-ref", format, "refs/preview/"])
    };
    s_close(&w, 7);
    s_run(&w, "");
    assert_eq!(refs(), "12");
    // A ref alone, with no folder and no container, is found by the sweep.
    git_in(&copy(&w), &["update-ref", "refs/preview/8", &b]);
    let r = s_run(&w, "--sweep");
    has(&r.out, "#8: swept, ");
    assert_eq!(refs(), "12");
    assert!(whole(&outer(&w)) == before, "{}", r.out);
}
