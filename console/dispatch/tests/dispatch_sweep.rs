//! The workspaces, transcripts and console file a cycle leaves that are
//! removed, and cycles that have gone quiet.
//!
//! Each issue a case leaves something of is open on GitHub, unless the case
//! closes it: what a closed issue left goes at once.

mod common;

use common::*;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tehas_core::home::Home;

fn works(w: &World) -> PathBuf {
    w.home.join("work")
}

/// The agents' transcripts of the cycles and planning sessions.
fn runs(w: &World) -> PathBuf {
    w.t().join("home/.pi/agent/ensemble-runs")
}

fn live(w: &World) -> PathBuf {
    Home::new(&w.home).live_dir()
}

fn touch_d(age: &str, paths: &[PathBuf]) {
    let ok = Command::new("touch")
        .args(["-d", age])
        .args(paths)
        .status()
        .unwrap();
    assert!(ok.success(), "touch -d {age} {paths:?}");
}

fn open_issue(w: &World, n: u64) {
    w.fx(
        &format!("work-{n}.json"),
        &format!("{{\"number\":{n},\"state\":\"open\"}}\n"),
    );
}

fn closed_issue(w: &World, n: u64) {
    w.fx(
        &format!("work-{n}.json"),
        &format!("{{\"number\":{n},\"state\":\"closed\"}}\n"),
    );
}

/// Issue `n`'s workspace and those named beside it, in a marked directory of
/// workspaces, with its lock, all of `age`.
fn kept(w: &World, n: u64, age: &str, beside: &[&str]) {
    open_issue(w, n);
    fs::create_dir_all(w.cycles_dir()).unwrap();
    fs::create_dir_all(works(w)).unwrap();
    fs::write(works(w).join(".tehas-workspaces"), "").unwrap();
    let mut paths = vec![works(w).join(format!("widget-{n}"))];
    paths.extend(beside.iter().map(|b| works(w).join(b)));
    for p in &paths {
        fs::create_dir_all(p).unwrap();
    }
    let lock = w.cycles_dir().join(format!("{n}.lock"));
    fs::write(&lock, "").unwrap();
    paths.push(lock);
    touch_d(age, &paths);
}

/// Issue `n`'s workspace and all three beside it, eight days old.
fn old(w: &World, n: u64) {
    kept(
        w,
        n,
        "8 days ago",
        &[
            &format!("widget-{n}.before-retry"),
            &format!("widget-{n}.images"),
            &format!("widget-{n}.state"),
        ],
    );
}

/// What is left in the directory of workspaces, each followed by a space.
fn left(w: &World) -> String {
    w.files(&works(w))
        .into_iter()
        .filter(|f| f != ".tehas-workspaces")
        .map(|f| f + " ")
        .collect()
}

/// What the poll said it took, one issue each.
fn swept(out: &str) -> String {
    let re = regex::Regex::new(r"what #[0-9]* left on this host").unwrap();
    re.find_iter(out)
        .map(|m| format!("{} ", m.as_str()))
        .collect()
}

/// The three a cycle leaves outside its workspace: the transcripts of the
/// cycle and of its planning session, and the console the cycle wrote.
fn three(w: &World, n: u64) -> [PathBuf; 3] {
    [
        runs(w).join(format!("issue-{n}")),
        runs(w).join(format!("plan-{n}")),
        live(w).join(format!("console-{n}.txt")),
    ]
}

/// Issue `n` left those three, of `age`.
fn said(w: &World, n: u64, age: &str) {
    open_issue(w, n);
    let [issue, plan, console] = three(w, n);
    for d in [&issue, &plan] {
        fs::create_dir_all(d).unwrap();
    }
    fs::create_dir_all(live(w)).unwrap();
    fs::write(issue.join("a-1-coder.json"), "transcript\n").unwrap();
    fs::write(plan.join("p-1-planner.json"), "transcript\n").unwrap();
    fs::write(&console, "console line\n").unwrap();
    touch_d(age, &[issue, plan, console]);
}

/// What issue `n` still has of the three, by path.
fn left_said(w: &World, n: u64) -> String {
    three(w, n)
        .iter()
        .filter(|p| p.exists())
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

/// All three of issue `n`, as left_said gives them.
fn all_said(w: &World, n: u64) -> String {
    three(w, n)
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(" ")
}

fn rm_works(w: &World) {
    let _ = fs::remove_dir_all(works(w));
}

#[test]
fn a_workspace_whose_issue_s_lock_is_held_is_kept_however_old_and_so_are_its_transcripts_and_its_console(
) {
    let w = World::new("sweep-held");
    rm_works(&w);
    old(&w, 5);
    said(&w, 5, "8 days ago");
    w.hold(5);
    touch_d(
        "8 days ago",
        &[works(&w).join("widget-5"), w.cycles_dir().join("5.lock")],
    );
    let r = w.poll();
    w.release();
    assert_eq!(
        left(&w),
        "widget-5 widget-5.before-retry widget-5.images widget-5.state "
    );
    assert_eq!(left_said(&w, 5), all_said(&w, 5));
    assert_eq!(swept(&r.out), "");
}

#[test]
fn a_closed_issue_whose_lock_is_held_keeps_what_it_left() {
    let w = World::new("sweep-closed-held");
    rm_works(&w);
    kept(&w, 5, "1 hour ago", &[]);
    closed_issue(&w, 5);
    w.hold(5);
    w.poll();
    w.release();
    assert_eq!(left(&w), "widget-5 ");
}

#[test]
fn a_workspace_moved_aside_recently_keeps_the_issue_s_workspaces() {
    let w = World::new("sweep-moved-aside");
    rm_works(&w);
    old(&w, 5);
    touch_d("now", &[works(&w).join("widget-5.before-retry")]);
    w.poll();
    assert_eq!(
        left(&w),
        "widget-5 widget-5.before-retry widget-5.images widget-5.state "
    );
}
