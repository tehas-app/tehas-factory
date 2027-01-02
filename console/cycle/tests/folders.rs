//! Every tree in which a cycle may have worked still stands under some name, and a
//! person is told which, whatever cut a start off, whatever docker says and whoever
//! comes next: the start, the end, tehas stop and the cleaner. A tree set aside goes
//! by age alone. The workspace itself goes by the runner's own result that says that
//! the work was merged or has its pull request, by a person's tehas stop, by a closed
//! issue, or by age.
//!
//! The rows are the product of what stood before, what docker does, and who comes
//! next, twice. The programs are the real ones; docker, systemd and the site are
//! stand-ins. The poll's part is in the tests of tehas-dispatch.

mod work;

use std::collections::BTreeMap;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use tehas_core::home::Home;
use tehas_core::lock::Probe;
use tehas_ports::State as Is;
use work::{epoch, World};

/// What the last cycles, and starts that were cut off, left.
#[derive(Clone, Copy, Debug)]
enum Before {
    Work,
    /// The workspace, and both folders that an older version has beside it.
    WorkAndOlder,
    /// Cut off with the work moved aside and no clone made.
    CutMoved,
    /// Cut off with a clone in the place of the work.
    CutCloned,
    /// An older version cut off between its two renames.
    CutBetween,
}

const BEFORE: [Before; 5] = [
    Before::Work,
    Before::WorkAndOlder,
    Before::CutMoved,
    Before::CutCloned,
    Before::CutBetween,
];

/// What docker does with the containers of the issue.
#[derive(Clone, Copy, Debug)]
enum Docker {
    Runs,
    /// It fails to start the container, after this many seconds.
    NotStarted(u32),
    /// One is left, and rm -f takes it away.
    Left,
    /// One is left, and nothing takes it away.
    Stays,
    Silent,
}

const DOCKER: [Docker; 6] = [
    Docker::Runs,
    Docker::NotStarted(0),
    Docker::NotStarted(4),
    Docker::Left,
    Docker::Stays,
    Docker::Silent,
];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Next {
    /// A start with its cycle, its end and the cleaner after it.
    Cycle,
    /// The same, refused before its container runs.
    Refused,
    /// The start killed outright in its push check, and the end after it.
    Killed,
    StopKeep,
    Stop,
    /// A person's tehas stop while the start asks its image, with no clone made.
    StopEarly,
    /// The same in the push check, with the clone beside the workspace.
    StopStart,
    /// The same when docker has the container no more and its cycle is still at work.
    StopEnd,
}

const NEXT: [Next; 8] = [
    Next::Cycle,
    Next::Refused,
    Next::Killed,
    Next::StopKeep,
    Next::Stop,
    Next::StopEarly,
    Next::StopStart,
    Next::StopEnd,
];

fn beside(w: &World, end: &str) -> PathBuf {
    let mut p = w.ws.clone().into_os_string();
    p.push(end);
    p.into()
}

fn tree(w: &World, end: &str, file: &str) {
    fs::create_dir_all(beside(w, end)).unwrap();
    fs::write(beside(w, end).join(file), "work\n").unwrap();
}

fn world(name: &str, before: Before) -> World {
    let w = World::new(name);
    w.caps_continue();
    w.issue_is("Words.", "", "");
    w.writes_to_site();
    fs::create_dir_all(Home::new(&w.home).cycles_dir()).unwrap();
    fs::create_dir_all(w.ws.parent().unwrap()).unwrap();
    fs::write(w.home.join("work/.tehas-workspaces"), "").unwrap();
    w.env_always("TEHAS_WATCH_TICK", "1");
    w.stub(
        tehas_core::testing::SYSTEMCTL_BIN,
        "case \"$*\" in *tehas-cycle@7*) echo inactive ;; *) cat \"$T/slice.show\" ;; esac",
    );
    match before {
        Before::Work => tree(&w, "", "work.txt"),
        Before::WorkAndOlder => {
            tree(&w, "", "work.txt");
            tree(&w, ".before-retry", "older.txt");
            tree(&w, ".before-retry.old", "oldest.txt");
        }
        Before::CutMoved => tree(&w, ".before-retry", "work.txt"),
        Before::CutCloned => {
            tree(&w, "", "a-clone");
            tree(&w, ".before-retry", "work.txt");
        }
        Before::CutBetween => {
            tree(&w, "", "work.txt");
            tree(&w, ".before-retry.old", "older.txt");
        }
    }
    w
}

fn docker(w: &World, how: Docker) {
    for f in ["not-started", "containers", "rm-fails", "docker-silent"] {
        let _ = fs::remove_file(w.path(f));
    }
    match how {
        Docker::Runs => {}
        Docker::NotStarted(after) => fs::write(w.path("not-started"), after.to_string()).unwrap(),
        Docker::Left => fs::write(w.path("containers"), "tehas-work-7\n").unwrap(),
        Docker::Stays => {
            fs::write(w.path("containers"), "tehas-work-7\n").unwrap();
            w.touch("rm-fails");
        }
        Docker::Silent => w.touch("docker-silent"),
    }
}

/// The files of the works that stand, each with the folder that holds it.
fn standing(w: &World) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    for e in fs::read_dir(w.home.join("work"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let folder = e.file_name().into_string().unwrap();
        for f in fs::read_dir(e.path()).into_iter().flatten().flatten() {
            let file = f.file_name().into_string().unwrap();
            if file.ends_with(".txt") {
                found.insert(file, folder.clone());
            }
        }
    }
    found
}

/// Runs `next`; what a person is told: the comments it wrote on the issue with the
/// lines of tehas status, or what tehas stop printed. A log alone tells nobody.
fn runs(w: &World, next: Next, at: usize) -> String {
    let stop = |keep: &str| {
        w.sh(&format!(
            "'{}' run '{}' \"$(id -u)\" \"$BASH\" tehas stop 7 {keep}",
            w.console_path().display(),
            w.tree.join("libexec").display()
        ))
        .out
    };
    let cycle_with = |push: &str, last: &str| {
        w.env_always("PUSH_RC", push);
        w.container(&format!(
            "echo work >'{}'; progress cycle; {last}says blocked; exit 10",
            w.ws.join(format!("made-{at}.txt")).display()
        ));
        w.answered();
        w.marked(&[Is::Running]);
        let day = format!("2026-10-0{}T00:00:00Z", at + 1);
        w.approve(7, "alice", "approved", epoch(&day), &[]);
        w.cycle7_cleaned().out
    };
    let cycle = |push: &str| cycle_with(push, "");
    // A cycle with a person's tehas stop in it, at the step that `held` names or, with
    // `last`, at the end of its container.
    let stopped = |held: &str, last: &str| {
        // The docker client of a start that was killed holds the lock until it sees that
        // it may go on.
        let lock = Home::new(&w.home).cycle_note(7, "lock");
        for _ in 0..100 {
            if !matches!(tehas_core::lock::probe(&lock), Probe::Held) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        for f in ["slow-began", "slow-goes-on", "over", "stop.out", "stop.rc"] {
            let _ = fs::remove_file(w.path(f));
        }
        if !held.is_empty() {
            w.touch(held);
        }
        let stopper = w.sh_spawn(&format!(
            "nap() {{ \"$(command -pv sleep)\" 0.1; }}
for _ in $(seq 300); do [ -e \"$T/slow-began\" ] && break; [ -e \"$T/over\" ] && exit; nap; done
[ -e \"$T/slow-began\" ] || exit
(for _ in $(seq 100); do {{ [ -e '{}' ] || [ -s \"$T/stop.rc\" ]; }} && break; nap; done; nap; nap; : >\"$T/slow-goes-on\") &
'{}' run '{}' \"$(id -u)\" \"$BASH\" tehas stop 7 >\"$T/stop.out\" 2>&1; echo $? >\"$T/stop.rc\"; wait",
            Home::new(&w.home).cycle_note(7, "stopped").display(),
            w.console_path().display(),
            w.tree.join("libexec").display()
        ));
        let said = cycle_with("0", last);
        w.touch("over");
        let _ = stopper.wait_with_output();
        if !held.is_empty() {
            let _ = fs::remove_file(w.path(held));
        }
        said
    };
    let before = w.notes();
    let _ = match next {
        Next::Cycle => cycle("0"),
        Next::Refused => cycle("1"),
        Next::Killed => {
            let _ = fs::remove_file(w.path("slow-began"));
            let _ = fs::remove_file(w.path("slow-goes-on"));
            w.touch("push-slow");
            // Of this world alone: its folder is in the environment of what it starts.
            let killer = w.sh_spawn(
                "for _ in $(seq 100); do [ -e \"$T/slow-began\" ] && break; \"$(command -pv sleep)\" 0.1; done
for p in /proc/[0-9]*; do
  tr '\\0' ' ' <\"$p/cmdline\" 2>/dev/null | grep -qE 'tehas-cycle[^ ]* work ' || continue
  grep -qzxF \"T=$T\" \"$p/environ\" 2>/dev/null && kill -KILL \"${p#/proc/}\"
done; : >\"$T/slow-goes-on\"",
            );
            let said = cycle("0");
            let _ = killer.wait_with_output();
            let _ = fs::remove_file(w.path("push-slow"));
            said
        }
        Next::StopEarly => stopped("caps-slow", ""),
        Next::StopStart => stopped("push-slow", ""),
        Next::StopEnd => stopped("", "slow; "),
        Next::StopKeep => return stop("--keep-workspace"),
        Next::Stop => return stop(""),
    };
    let notes = w.notes();
    let new = notes.strip_prefix(&before).unwrap_or(&notes);
    // The comment on a push fault names them by itself.
    if next == Next::Refused && new.contains("cannot push to the repository") {
        return new.to_string();
    }
    let status = format!("'{}' tehas status", w.console_path().display());
    let trees = w.sh(&status).out;
    let trees = trees.lines().filter(|l| l.starts_with("trees "));
    trees.fold(new.to_string(), |all, line| format!("{all}\n{line}"))
}

/// The rule, after each step of one row. Why it does not hold, if it does not.
fn row(name: &str, before: Before, how: Docker, next: [Next; 2]) -> Result<(), String> {
    let w = world(name, before);
    let mut works = standing(&w);
    docker(&w, how);
    // Whether the workspace is the tree of the last start: that one's container ran.
    // What stands at first is of a version that put nothing on record.
    let mut own = false;
    for (at, step) in next.into_iter().enumerate() {
        let said = runs(&w, step, at);
        // A person's tehas stop is a ground for the workspace, and for no tree aside,
        // where docker says that nothing is at work.
        let ground = step == Next::Stop && own && !matches!(how, Docker::Stays | Docker::Silent);
        let may_go = |file: &str| ground && w.ws.ends_with(&works[file]);
        let now = standing(&w);
        // With a docker that runs what it is given, the stop came where it was to come.
        let at_place = works.values().any(|folder| w.ws.ends_with(folder));
        let wants = match step {
            Next::StopEarly | Next::StopStart if at_place => "it is kept at",
            Next::StopEnd => "removed work/widget-7\n",
            _ => "",
        };
        let stopped = w.read("stop.out");
        if matches!(how, Docker::Runs) && !wants.is_empty() && !stopped.contains(wants) {
            return Err(format!("not `{wants}` by {step:?} ({at}): {stopped}"));
        }
        let ran = !matches!(how, Docker::Stays | Docker::Silent);
        own = matches!(step, Next::Cycle | Next::StopEnd) && ran || own && step == Next::StopKeep;
        for file in works.keys().filter(|file| !may_go(file)) {
            let Some(folder) = now.get(file) else {
                return Err(format!("{file} is gone after {step:?} ({at})"));
            };
            let named = said.split(|c: char| c.is_whitespace() || "`,;:()'\"".contains(c));
            let named = named.map(|word| word.trim_end_matches('.'));
            let tells = step != Next::Stop || !w.ws.ends_with(folder);
            if tells && !named.clone().any(|word| Path::new(word).ends_with(folder)) {
                return Err(format!(
                    "no line says that {file} is in {folder} after {step:?} ({at})"
                ));
            }
        }
        works = now;
    }
    Ok(())
}

#[test]
fn no_tree_that_may_hold_work_goes_without_a_ground() {
    let mut rows = Vec::new();
    for (i, before) in BEFORE.into_iter().enumerate() {
        for (j, how) in DOCKER.into_iter().enumerate() {
            for (k, first) in NEXT.into_iter().enumerate() {
                // Each pair of columns stands in some row; TEHAS_ALL_ROWS runs them all.
                for (l, then) in NEXT.into_iter().enumerate() {
                    if std::env::var_os("TEHAS_ALL_ROWS").is_some() || l == (i + j + k) % NEXT.len()
                    {
                        rows.push((format!("folders-{i}{j}{k}{l}"), before, how, [first, then]));
                    }
                }
            }
        }
    }
    // Plain numbers: a column that falls out is seen.
    assert!([240, 1920].contains(&rows.len()), "{} rows", rows.len());
    // TEHAS_ALL_ROWS=2/4 is the second quarter of them, for a host with less time.
    let part = std::env::var("TEHAS_ALL_ROWS").unwrap_or_default();
    if let Some((nth, of)) = part.split_once('/') {
        let (nth, of): (usize, usize) = (nth.parse().unwrap(), of.parse().unwrap());
        assert!((1..=of).contains(&nth), "{part}");
        let mut at = 0..;
        rows.retain(|_| at.next().unwrap() % of == nth - 1);
    }
    eprintln!("{} rows run", rows.len());
    let next = std::sync::Mutex::new(rows.iter());
    let broken = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| loop {
                let Some((name, before, how, steps)) = next.lock().unwrap().next() else {
                    return;
                };
                let ran = catch_unwind(AssertUnwindSafe(|| row(name, *before, *how, *steps)));
                let why = match ran {
                    Ok(Ok(())) => continue,
                    Ok(Err(why)) => why,
                    Err(_) => "the row did not run".to_string(),
                };
                let line = format!("{before:?}, docker {how:?}, {steps:?}: {why}");
                broken.lock().unwrap().push(line);
            });
        }
    });
    let mut broken = broken.into_inner().unwrap();
    broken.sort();
    assert!(
        broken.is_empty(),
        "{} of {} rows:\n{}",
        broken.len(),
        rows.len(),
        broken.join("\n")
    );
}

/// A person's stop meets a start that does not end in time: it gives up, removes nothing
/// and says to run it again. The start ends meanwhile and takes its clone along. The
/// work of the cycle before stands after the second stop and the third.
#[test]
fn stops_after_one_that_gave_up_keep_the_work_of_the_cycle_before() {
    for held in ["caps-slow", "push-slow", "install-slow"] {
        let w = world(&format!("folders-gave-up-{held}"), Before::Work);
        docker(&w, Docker::Runs);
        w.lockfile();
        w.touch(held);
        // The waits of the stop, and of nothing else: the steps have the real one.
        w.stub("sleep", "command -p sleep 0.02");
        let stop = format!(
            "'{}' run '{}' \"$(id -u)\" \"$BASH\" tehas stop 7",
            w.console_path().display(),
            w.tree.join("libexec").display()
        );
        let stopper = w.sh_spawn(&format!(
            "for _ in $(seq 300); do [ -e \"$T/slow-began\" ] && break; command -p sleep 0.1; done
{stop} >\"$T/first.out\" 2>&1; echo $? >\"$T/first.rc\"; : >\"$T/slow-goes-on\""
        ));
        w.answered();
        w.marked(&[Is::Running]);
        w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
        let ran = w.cycle7_cleaned();
        let _ = stopper.wait_with_output();
        assert!(w.path("slow-began").exists(), "{held}: {}", ran.out);
        assert_eq!(
            w.read("first.rc").trim(),
            "1",
            "{held}: {}",
            w.read("first.out")
        );
        for again in ["second", "third"] {
            let said = w.sh(&stop).out;
            let now = standing(&w);
            let folder = now.get("work.txt");
            let folder = folder.unwrap_or_else(|| panic!("{held}, {again}: gone: {said}"));
            assert!(said.contains(folder.as_str()), "{held}, {again}: {said}");
        }
    }
}

/// Both kinds of a start clear the record of the last workspace first: tehas work, that a
/// person runs, and tehasbot cycle, which can refuse before it runs that. A stop behind
/// either keeps the work, though it was on record as the last cycle's own.
#[test]
fn a_stop_after_a_start_that_was_refused_early_keeps_the_work_of_the_cycle_before() {
    for by_hand in [true, false] {
        let w = world(&format!("folders-refused-{by_hand}"), Before::Work);
        docker(&w, Docker::Runs);
        let lock = Home::new(&w.home).cycle_note(7, "lock");
        tehas_core::issue_folders::last_start_has(&lock, &w.ws);
        w.answered();
        w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
        let ran = if by_hand {
            w.marked(&[Is::Running]);
            w.env_always("PUSH_RC", "1");
            w.work7()
        } else {
            // A person's mark that the start was not decided with.
            w.marked(&[Is::Running, Is::NeedsPerson]);
            w.cycle7_cleaned()
        };
        assert_ne!(ran.rc, 0, "{}", ran.out);
        assert!(by_hand || ran.out.contains("refuse #7"), "{}", ran.out);
        let stop = w.sh(&format!(
            "'{}' run '{}' \"$(id -u)\" \"$BASH\" tehas stop 7",
            w.console_path().display(),
            w.tree.join("libexec").display()
        ));
        let now = standing(&w);
        assert!(
            now.contains_key("work.txt"),
            "{by_hand}: {}{}",
            ran.out,
            stop.out
        );
        assert!(
            stop.out.contains("it is kept at"),
            "{by_hand}: {}",
            stop.out
        );
    }
}

/// The push check of a start that was killed may still write in its clone. The next start
/// ends it before it removes the clone, and touches nothing where docker does not.
#[test]
fn the_clone_of_a_killed_start_stays_while_its_helper_does() {
    let w = world("folders-helper-stays", Before::Work);
    docker(&w, Docker::Runs);
    fs::write(w.path("containers"), "tehas-prepare-7-41\n").unwrap();
    w.touch("rm-fails");
    let clone = beside(&w, ".starting.5");
    fs::create_dir_all(clone.join("in")).unwrap();
    // Its /tmp, which no start empties beside it.
    let tmp = w.path("scratch/widget-7");
    fs::create_dir_all(tmp.join("in")).unwrap();
    w.minimal(&[&format!(
        "TEHAS_SCRATCH_DIR={}",
        w.path("scratch").display()
    )]);
    w.answered();
    w.marked(&[Is::Running]);
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    let r = w.work7();
    assert_ne!(r.rc, 0, "{}", r.out);
    assert!(clone.join("in").exists(), "{}", r.out);
    assert!(tmp.join("in").exists(), "{}", r.out);
    assert!(
        r.out.contains("tehas-prepare-7-41 is still there"),
        "{}",
        r.out
    );
    let _ = fs::remove_file(w.path("rm-fails"));
    let r = w.work7();
    assert!(!clone.exists(), "{}", r.out);
    assert_eq!(standing(&w).len(), 1, "{}", r.out);
}

/// The start by hand and by the poll leave a container of another factory alone, and
/// touch nothing.
#[test]
fn a_start_beside_a_container_of_another_factory_ends_nothing_and_touches_nothing() {
    let w = world("folders-another", Before::Work);
    docker(&w, Docker::Left);
    fs::write(w.path("other"), "/other/work/widget-7\n").unwrap();
    let before = standing(&w);
    w.answered();
    w.marked(&[Is::Running]);
    w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(r.out.contains("is not this factory's"), "{}", r.out);
    assert_eq!(standing(&w), before);
    assert_eq!(
        fs::read_to_string(w.path("containers")).unwrap(),
        "tehas-work-7\n"
    );
}

/// A scratch that would be the workspace, or a folder on the way to all of them, or to the
/// home alone, whose workspaces are on another disk, is refused, and the last work stands.
#[test]
fn a_scratch_that_would_take_the_workspace_with_it_is_refused() {
    for layout in ["the workspaces", "above", "above the home alone"] {
        let w = world("folders-scratch", Before::Work);
        docker(&w, Docker::Runs);
        let above = w.path("above");
        fs::create_dir_all(&above).unwrap();
        std::os::unix::fs::symlink(w.path("home"), above.join("widget-7")).unwrap();
        let dir = match layout {
            "the workspaces" => w.home.join("work"),
            _ => above,
        };
        if layout == "above the home alone" {
            fs::rename(w.home.join("work"), w.path("disk")).unwrap();
            std::os::unix::fs::symlink(w.path("disk"), w.home.join("work")).unwrap();
        }
        w.minimal(&[&format!("TEHAS_SCRATCH_DIR={}", dir.display())]);
        let before = standing(&w);
        w.answered();
        w.marked(&[Is::Running]);
        w.approve(7, "alice", "approved", epoch("2026-10-01T00:00:00Z"), &[]);
        let r = w.work7();
        assert_eq!(r.rc, 78, "{layout}: {}", r.out);
        assert!(r.out.contains("a folder of its own"), "{layout}: {}", r.out);
        assert_eq!(standing(&w), before, "{layout}");
    }
}
