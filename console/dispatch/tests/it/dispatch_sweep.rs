//! The workspaces, transcripts and console file a cycle leaves that are
//! removed, and cycles that have gone quiet.
//!
//! Each issue a case leaves something of is open on the site, unless the
//! case closes it: what a closed issue left goes at once. The issues answer
//! from the ports' fake, served as the operator's site.

use crate::common;

use common::*;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tehas_core::home::Home;
use tehas_core::testing::DOCKER_BIN;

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

/// Issue `n`, open on the site: the poll's own read of its number answers
/// it open, as the list of open issues had it.
fn open_issue(world: tehas_ports::fake::World, n: u64) -> tehas_ports::fake::World {
    world.ticket(n, |t| t.title(&format!("Issue {n}")).text(common::WORDS))
}

/// Issue `n`, closed on the site: its own read answers it closed, so what
/// it left goes at once.
fn closed_issue(world: tehas_ports::fake::World, n: u64) -> tehas_ports::fake::World {
    world.ticket(n, |t| {
        t.title(&format!("Issue {n}"))
            .text(common::WORDS)
            .closed(tehas_ports::CloseReason::Done)
    })
}

/// Issue `n`'s workspace and those named beside it, in a marked directory of
/// workspaces, with its lock, all of `age`.
fn kept(w: &World, n: u64, age: &str, beside: &[&str]) {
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

/// The workspace of `n` is the one of its last start.
fn on_record(w: &World, n: u64) {
    let lock = w.cycles_dir().join(format!("{n}.lock"));
    let ws = works(w).join(format!("widget-{n}"));
    tehas_core::issue_folders::last_start_has(&lock, &ws);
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
    let world = open_issue(default_world(), 5);
    let w = World::new("sweep-held");
    rm_works(&w);
    let s = w.serve(world);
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
    // Nothing ran, and the site took no write: the held cycle kept what it
    // left on the host and the issue on the site stands as it was.
    no_gh_ran(&w);
    assert_eq!(
        s.writes(),
        [],
        "the poll wrote to the site: {:?}",
        s.asked()
    );
}

#[test]
fn a_closed_issue_whose_lock_is_held_keeps_what_it_left() {
    let world = closed_issue(default_world(), 5);
    let w = World::new("sweep-closed-held");
    rm_works(&w);
    let s = w.serve(world);
    kept(&w, 5, "1 hour ago", &[]);
    w.hold(5);
    w.poll();
    w.release();
    assert_eq!(left(&w), "widget-5 ");
    // Nothing ran, and the site took no write: the held lock held the
    // sweep even over the read that said closed.
    no_gh_ran(&w);
    assert_eq!(
        s.writes(),
        [],
        "the poll wrote to the site: {:?}",
        s.asked()
    );
}

const DAY: u64 = 86_400;

/// One poll of a host with issue 5, whose folders are `trees`, each with the days it
/// has by its times and by the count. What is left of them.
fn polled(name: &str, closed: bool, trees: &[(&str, u64, u64)], then: impl Fn(&World)) -> String {
    let issue = if closed { closed_issue } else { open_issue };
    let w = World::new(name);
    rm_works(&w);
    let _s = w.serve(issue(default_world(), 5));
    fs::create_dir_all(w.cycles_dir()).unwrap();
    fs::create_dir_all(works(&w)).unwrap();
    fs::write(works(&w).join(".tehas-workspaces"), "").unwrap();
    let mut counts = serde_json::Map::new();
    for (tree, by_time, by_count) in trees {
        let dir = works(&w).join(tree);
        fs::create_dir_all(dir.join("in")).unwrap();
        touch_d(&format!("{by_time} days ago"), std::slice::from_ref(&dir));
        tehas_core::tree_ages::stood_for(&w.home, &works(&w), by_count * DAY);
        let all: serde_json::Value = serde_json::from_slice(&fs::read(ages(&w)).unwrap()).unwrap();
        counts.insert(tree.to_string(), all["trees"][tree].clone());
    }
    let mut all: serde_json::Value = serde_json::from_slice(&fs::read(ages(&w)).unwrap()).unwrap();
    all["trees"] = counts.into();
    fs::write(ages(&w), all.to_string()).unwrap();
    then(&w);
    w.poll();
    left(&w).trim_end().to_string()
}

fn ages(w: &World) -> PathBuf {
    Home::new(&w.home).state(tehas_core::home::State::TreeAges)
}

fn aside(days_ago: i64) -> String {
    let at = tehas_core::time::now() - days_ago * DAY as i64;
    format!("widget-5.before-retry.{at}")
}

/// A tree set aside goes by its age alone, and its age is time that the polls have
/// seen go by: no closed issue, no clock and no gap between two polls takes it.
#[test]
fn a_tree_set_aside_goes_by_its_counted_age_alone() {
    let (old, new, ahead) = (aside(8), aside(1), aside(-400));
    let (old, new, ahead) = (old.as_str(), new.as_str(), ahead.as_str());
    let as_is = |_: &World| {};
    let ws = "widget-5";
    let both = |a: &str, b: &str| format!("{a} {b}");
    // The workspace is in use, the tree beside it is old.
    let got = polled("aside-old", false, &[(ws, 0, 0), (old, 8, 8)], as_is);
    assert_eq!(got, ws);
    // Eight days by the wall clock, and nobody saw them go by.
    let got = polled("aside-clock", false, &[(ws, 8, 0), (old, 8, 0)], as_is);
    assert_eq!(got, both(ws, old));
    let got = polled("aside-new", false, &[(ws, 0, 0), (new, 1, 8)], as_is);
    assert_eq!(got, both(ws, new));
    let got = polled("aside-ahead", false, &[(ws, 0, 0), (ahead, 8, 8)], as_is);
    assert_eq!(got, both(ws, ahead));
    // A closed issue takes the workspace of its last start, and never a tree set aside.
    let own = |w: &World| on_record(w, 5);
    let got = polled("aside-closed", true, &[(ws, 0, 0), (new, 1, 1)], own);
    assert_eq!(got, new);
    let got = polled("aside-closed-old", true, &[(ws, 0, 0), (old, 8, 8)], own);
    assert_eq!(got, "");
    // One that is not on record, as an older version leaves it, is earlier work.
    let got = polled("aside-closed-older", true, &[(ws, 0, 0)], as_is);
    assert!(got.starts_with("widget-5.before-retry.1"), "{got}");
    // By its age it goes whosever it is.
    let got = polled("aside-own-old", false, &[(ws, 8, 8)], as_is);
    assert_eq!(got, "");
    // The older version's have no time in their names.
    let older = ["widget-5.before-retry", "widget-5.before-retry.old"];
    let trees = [(ws, 0, 0), (older[0], 8, 8), (older[1], 8, 1)];
    let got = polled("aside-older", false, &trees, as_is);
    assert_eq!(got, both(ws, older[1]));
    // The clone of a start that was cut off holds no work.
    let clone = "widget-5.starting.1767100000";
    let got = polled("aside-clone", false, &[(ws, 0, 0), (clone, 0, 0)], as_is);
    assert_eq!(got, ws);
    let silent = |w: &World| w.stub(DOCKER_BIN, "exit 1");
    let got = polled("aside-silent", false, &[(old, 8, 8)], silent);
    assert_eq!(got, old);
}

/// The first poll after a long time without one, in the same boot, adds two intervals
/// at the most, so it takes nothing that nobody has been told of.
#[test]
fn one_poll_after_a_long_gap_makes_no_tree_old() {
    let old = aside(30);
    let gap = |w: &World| {
        let mut all: serde_json::Value =
            serde_json::from_slice(&fs::read(ages(w)).unwrap()).unwrap();
        all["uptime"] = 0.into();
        fs::write(ages(w), all.to_string()).unwrap();
    };
    let trees = [("widget-5", 30, 6), (old.as_str(), 30, 6)];
    let got = polled("aside-gap", false, &trees, gap);
    assert_eq!(got, format!("widget-5 {old}"));
}

/// Issues that are closed and keep trees aside have nothing due, so they do not take
/// the three turns of a poll from the one that has.
#[test]
fn issues_that_keep_trees_aside_hold_up_no_other() {
    let w = World::new("aside-turns");
    rm_works(&w);
    let world = (1..=4).fold(default_world(), closed_issue);
    let _s = w.serve(world);
    fs::create_dir_all(w.cycles_dir()).unwrap();
    let at = tehas_core::time::now();
    for n in 1..=4 {
        fs::create_dir_all(works(&w).join(format!("widget-{n}.before-retry.{at}"))).unwrap();
    }
    fs::create_dir_all(works(&w).join("widget-4")).unwrap();
    fs::write(works(&w).join(".tehas-workspaces"), "").unwrap();
    on_record(&w, 4);
    let r = w.poll();
    assert!(!works(&w).join("widget-4").exists(), "{}", r.out);
    assert_eq!(left(&w).split_whitespace().count(), 4, "{}", left(&w));
}

/// Nothing of an issue goes while a container of it is there: of a cycle, of a helper of a
/// start, whose clone it is, or of another factory with the same number. It is said once.
#[test]
fn nothing_of_an_issue_is_swept_while_a_container_of_its_number_is_there() {
    let clone = "widget-5.starting.1767100000";
    for (name, folder) in [
        ("tehas-work-5", "widget-5"),
        ("tehas-prepare-5-41", clone),
        ("tehas-work-5", "/other/work/widget-5"),
    ] {
        let w = World::new("sweep-container");
        rm_works(&w);
        let _s = w.serve(closed_issue(default_world(), 5));
        kept(&w, 5, "8 days ago", &[clone]);
        on_record(&w, 5);
        docker_with(&w, &[(name, folder)]);
        fs::write(w.t().join("stays"), "").unwrap();
        let first = w.poll().out;
        let second = w.poll().out;
        assert_eq!(left(&w), format!("widget-5 {clone} "), "{folder}: {first}");
        let says = |out: &str| out.lines().filter(|l| l.contains(name)).count();
        assert_eq!((says(&first), says(&second)), (1, 0), "{first}\n{second}");
        assert_eq!(swept(&first), "", "{first}");
        fs::write(w.t().join("left"), "").unwrap();
        let r = w.poll();
        assert_eq!(left(&w), "", "{folder}: {}", r.out);
    }
}

/// Docker is silent when the poll begins, and names a helper later: its clone stays.
#[test]
fn a_clone_stays_beside_its_helper_after_a_docker_that_was_silent() {
    let clone = "widget-5.starting.1767100000";
    let w = World::new("sweep-late");
    rm_works(&w);
    let _s = w.serve(open_issue(default_world(), 5));
    kept(&w, 5, "1 hour ago", &[clone]);
    let once = "[ \"$1\" != ps ] || { [ -e \"$T/looked\" ] || { : >\"$T/looked\"; exit 1; }; echo tehas-prepare-5-41; }";
    w.stub(DOCKER_BIN, once);
    for _ in 0..2 {
        let r = w.poll();
        assert_eq!(left(&w), format!("widget-5 {clone} "), "{}", r.out);
    }
}
