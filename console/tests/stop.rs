//! `tehas stop` end to end: what a cycle leaves on the host, what a stop
//! removes, keeps and refuses to touch, and the state store that cannot end,
//! clear or read the cycle's record. systemctl and docker are stubs. A stop
//! that gets past its settings and its store asks the site for the ticket
//! writes handle: with no site standing it refuses and fails closed, so the
//! laws that run one stand the ports' fake on the operator's socket and
//! seed the issue's marks there. The reads and the take-off of the running
//! mark are the fake's record; what the code must keep is in
//! console/ops/src/stop.rs.

mod common;

use common::*;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead as _, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tehas_core::testing::copy_exe;
use tehas_ports::{Mark, State, Write};

/// The notes a stop takes away (GO of the shell).
const GO: &[&str] = &[
    "lock",
    "cid",
    "done",
    "stalled",
    "timed",
    "stopped",
    "stopped.new",
    "oom",
    "forks",
    "nostart",
    "nostart.new",
    "progress.json",
    "result.json",
];
/// The notes a stop keeps as the cycle's record.
const KEEP: &[&str] = &["json", "manifest.json", "runner_exit", "status"];
/// What a cycle leaves that a stop takes: the notes of GO, the park on
/// record, and six paths beside them. Stated, not counted from GO, so a note
/// added to GO has to be named here too.
const LEFTOVERS_N: usize = 19;
const BUSY: &str = "store: busy #5: the database is locked";

/// systemctl: the unit's state is $SHOW (active when unset), and a stop ends
/// nothing, as the stop of a unit whose cycle holds its lock elsewhere.
const SYSTEMCTL_LIVE: &str = r#"case "$2" in show) printf "%s\n" "${SHOW:-active}" ;; esac"#;
const SYSTEMCTL_IDLE: &str = r#"case "$2" in show) printf "inactive\n" ;; esac"#;
/// docker: the containers of $CONTAINERS, less those removed.
const DOCKER: &str = r#"case "$1 $2" in
  "ps -a") for c in ${CONTAINERS:-}; do [ -e "$T/gone/$c" ] || printf "%s\n" "$c"; done ;;
  "inspect --type") n=${!#}; i=${n#tehas-*-}; echo "$n"; echo "${OTHER:-$T/home/tehas/work}/widget-${i%%-*}" ;;
  "rm -f") mkdir -p "$T/gone"; : >"$T/gone/$3"; printf "%s\n" "$3" ;;
esac"#;

/// A host as the shell's reset() leaves it.
fn host(name: &str) -> World {
    let w = World::new(&format!("stop-{name}"));
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_IDLE);
    w.stub("docker", DOCKER);
    w
}

fn stop(w: &World, words: &[&str]) -> Run {
    w.tehas("stop", words)
}

fn state(w: &World) -> PathBuf {
    w.at().cycles_dir()
}

fn note(w: &World, n: u32, ext: &str) -> PathBuf {
    w.at().cycle_note(n, ext)
}

fn write(p: impl AsRef<Path>, text: &str) {
    let p = p.as_ref();
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn works(w: &World) -> PathBuf {
    w.home.join("work")
}

fn runs(w: &World) -> PathBuf {
    w.t().join("home/.pi/agent/ensemble-runs")
}

fn whoami() -> String {
    let out = Command::new("id").arg("-un").output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The lock of `n`, held by this process until the value drops: a cycle the
/// stop's systemctl stop does not end.
fn hold(w: &World, n: u32) -> File {
    fs::create_dir_all(state(w)).unwrap();
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(note(w, n, "lock"))
        .unwrap();
    f.lock().unwrap();
    f
}

/// A lock held this way also cuts the stop's ten seconds of naps short.
fn hold_whole(w: &World, n: u32) -> File {
    w.stub("sleep", "command -p sleep 0.05");
    hold(w, n)
}

/// A store verb run under the lock of `n`, as a cycle runs it.
fn locked(w: &World, n: u32, args: &[&str]) {
    let r = w.store_locked(n.into(), args);
    assert_eq!(r.rc, 0, "the store refused {args:?}: {}", r.out);
}

/// t_started: a start on record, by hand.
fn started(w: &World, n: u32) {
    locked(w, n, &["cycle-start", &n.to_string(), "--by-hand"]);
}

/// Every file a cycle of `n` leaves on the host, its workspace, and its last
/// cycle, started by hand, parked with the question 42<n> on record. The
/// shell's started on alice's approval; a stop reads no approval.
fn cycle_files(w: &World, n: u32) {
    let s = state(w);
    fs::create_dir_all(&s).unwrap();
    for ext in GO.iter().chain(KEEP) {
        fs::write(note(w, n, ext), format!("{n} {ext}\n")).unwrap();
    }
    let now = tehas_core::time::now();
    fs::write(note(w, n, "stopped"), format!("{now} {}\n", whoami())).unwrap();
    let issue = n.to_string();
    let a = w.attempt(n.into());
    started(w, n);
    let next = (a + 1).to_string();
    locked(
        w,
        n,
        &[
            "cycle-end",
            &issue,
            "--attempt",
            &next,
            "--status",
            "failed",
            "--parked",
        ],
    );
    w.store_ok(&["park", &issue, "--attempt", &next, "--reason", "failed"]);
    w.store_ok(&[
        "question-asked",
        &issue,
        "--id",
        &format!("42{n}"),
        "--kind",
        "park",
    ]);
    write(w.at().live_console(n.into()), "console line\n");
    let run = runs(w).join(format!("issue-{n}"));
    fs::create_dir_all(&run).unwrap();
    fs::write(run.join("a-1-coder.json"), "transcript\n").unwrap();
    let ws = works(w);
    for d in ["", ".state", ".images"] {
        fs::create_dir_all(ws.join(format!("widget-{n}{d}"))).unwrap();
    }
    fs::write(ws.join(format!("widget-{n}/README.md")), "the work\n").unwrap();
    let own = ws.join(format!("widget-{n}"));
    tehas_core::issue_folders::last_start_has(&note(w, n, "lock"), &own);
    fs::write(ws.join(format!("widget-{n}.before-retry")), "").unwrap();
    fs::write(ws.join(".tehas-workspaces"), "").unwrap();
}

/// What `n` leaves that a stop should take, still on the host.
fn leftovers(w: &World, n: u32) -> Vec<String> {
    let mut out: Vec<String> = GO
        .iter()
        .map(|ext| note(w, n, ext))
        .filter(|p| p.exists())
        .map(|p| p.display().to_string())
        .collect();
    let park = &w.store_ok(&["park-show", &n.to_string()])["park"];
    if !park.is_null() && (!park["question"].is_null() || park["retries"] == 0) {
        out.push(format!("park-of-{n}"));
    }
    let ws = works(w);
    let beside = [
        w.at().live_console(n.into()),
        runs(w).join(format!("issue-{n}")),
        ws.join(format!("widget-{n}")),
        ws.join(format!("widget-{n}.state")),
        ws.join(format!("widget-{n}.images")),
    ];
    out.extend(
        beside
            .iter()
            .filter(|p| p.exists())
            .map(|p| p.display().to_string()),
    );
    out
}

fn removed_containers(w: &World) -> String {
    w.calls("docker")
        .lines()
        .filter_map(|l| l.strip_prefix("rm -f "))
        .map(|c| format!("{c} "))
        .collect()
}

fn unit_stops(w: &World) -> usize {
    count(&w.calls(SYSTEMCTL_BIN), " stop ")
}

fn count(text: &str, want: &str) -> usize {
    text.lines().filter(|l| l.contains(want)).count()
}

#[track_caller]
fn rc(r: &Run, want: i32) {
    assert_eq!(r.rc, want, "exit {} and not {want}:\n{}", r.rc, r.out);
}

#[track_caller]
fn there(p: impl AsRef<Path>) {
    let p = p.as_ref();
    assert!(p.exists(), "{} should be there", p.display());
}

#[test]
fn a_marker_holds_the_time_and_the_account_and_a_cycle_left_whole_keeps_it() {
    // The cycle ran and has not reported: its lock is held by a process the
    // stop's systemctl stop leaves alone, so the run stops the unit, waits for
    // a lock that will not free, and leaves every leftover where it is. The
    // marker it wrote before it asked is the record of that stop.
    let w = host("marker");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    fs::remove_file(note(&w, 5, "stopped")).unwrap();
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_LIVE);
    let lock = hold_whole(&w, 5);
    let began = tehas_core::time::now();
    let r = stop(&w, &["5"]);
    drop(lock);
    rc(&r, 1);
    has(&r.out, "stopped tehas-cycle@5.service");
    has(&r.out, "the cycle for #5 still holds its lock");
    has(&r.out, "nothing was removed");
    // The two fields a cycle reads: the seconds, then the account.
    let marker = fs::read_to_string(note(&w, 5, "stopped")).expect("the stop left no marker");
    let fields: Vec<&str> = marker.split_whitespace().collect();
    assert_eq!(fields.len(), 2, "the marker is not two fields: {marker:?}");
    let at: i64 = fields[0].parse().expect("the marker's time is seconds");
    assert!(fields[0].len() <= 10);
    assert_eq!(fields[1], whoami());
    assert!(
        (-5..=30).contains(&(at - began)),
        "the marker's time {at} is not the stop's, which began at {began}"
    );
    // The marker went before the ask, and the unit was asked once.
    assert_eq!(unit_stops(&w), 1);
    // Every leftover but the name of the write, moved into the marker.
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N - 1);
}

#[test]
fn a_run_that_finds_nothing_at_all_says_so_and_writes_and_removes_no_marker() {
    let w = host("nothing");
    let st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(r.out.lines().last(), Some("nothing to stop for #5"));
    assert!(!note(&w, 5, "stopped").exists());
    // A run that finds nothing asks the site nothing.
    assert!(st.asked().is_empty(), "{:?}", st.asked());
    assert!(st.writes().is_empty(), "{:?}", st.writes());
}

#[test]
fn a_cycle_that_still_holds_its_lock_after_the_stop_is_left_whole_with_no_label_changed() {
    let w = host("whole");
    let st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_LIVE);
    let lock = hold_whole(&w, 5);
    // Its container is on this host, and is not taken while the lock is held.
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    let began = Instant::now();
    let r = stop(&w, &["5"]);
    drop(lock);
    rc(&r, 1);
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N - 1);
    has(&r.out, "still holds its lock");
    assert_eq!(removed_containers(&w), "");
    there(works(&w).join("widget-5"));
    // The wait for the lock is bounded.
    assert!(began.elapsed() < Duration::from_secs(30));
    // Nothing was cleared, so the issue was not touched: the fake was
    // asked nothing and took no write, least of all a mark taken off.
    assert!(st.asked().is_empty(), "{:?}", st.asked());
    assert!(st.writes().is_empty(), "{:?}", st.writes());
}

/// A cycle that a person began has no unit: `tehas-cycle <words>`, which holds
/// the lock of #5 and does `on_term` at a TERM. It is bash under that name, and
/// reads its script from a file named as the first word.
struct ByHand(Child);

impl ByHand {
    fn start(w: &World, words: &[&str], on_term: &str) -> ByHand {
        let dir = w.t().join("by-hand");
        fs::create_dir_all(&dir).unwrap();
        fs::create_dir_all(state(w)).unwrap();
        let program = dir.join("tehas-cycle");
        if !program.exists() {
            copy_exe("/bin/bash", &program).unwrap();
        }
        let lock = note(w, 5, "lock");
        let script = format!(
            "exec 9>>'{}'; flock 9; trap '{on_term}' TERM; echo held; while :; do command sleep 0.05; done",
            lock.display()
        );
        fs::write(dir.join(words[0]), script).unwrap();
        let mut child = Command::new(&program)
            .args(words)
            .current_dir(&dir)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said, "held\n");
        ByHand(child)
    }

    fn lives(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }
}

impl Drop for ByHand {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// No answer is not "none": a container or a unit may be at work, so nothing goes
/// and nothing is said to be gone.
#[test]
fn a_program_that_does_not_answer_is_named_and_nothing_goes() {
    let docker = tehas_core::sandbox::DOCKER;
    for (silent, who, body) in [
        (docker, docker, "exit 1"),
        (SYSTEMCTL_BIN, "systemd", "exit 1"),
        (SYSTEMCTL_BIN, "systemd", "exit 0"),
    ] {
        for left in [true, false] {
            let w = host("silent");
            let st = w.serve_keeping_gh(tehas_ports::fake::World::new());
            if left {
                cycle_files(&w, 5);
            }
            w.stub(silent, body);
            let r = stop(&w, &["5"]);
            rc(&r, 1);
            has(&r.out, &format!("tehas stop: {who} did not answer"));
            has(&r.out, "nothing was stopped or removed");
            lacks(&r.out, "nothing to stop");
            assert_eq!(leftovers(&w, 5).len(), if left { LEFTOVERS_N } else { 0 });
            assert_eq!(unit_stops(&w), 0);
            assert_eq!(removed_containers(&w), "");
            assert!(st.asked().is_empty() && st.writes().is_empty());
        }
    }
}

/// The way that is left while docker hangs, where there is a unit to stop.
#[test]
fn a_silent_docker_leaves_the_unit_to_a_person() {
    let way = "to end the cycle now, stop its unit tehas-cycle@5.service yourself";
    for (unit, says) in [("active", true), ("activating", true), ("inactive", false)] {
        let w = host("silent-way");
        let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
        cycle_files(&w, 5);
        w.stub(tehas_core::sandbox::DOCKER, "exit 1");
        w.stub(SYSTEMCTL_BIN, &format!("echo {unit}"));
        let r = stop(&w, &["5"]);
        rc(&r, 1);
        assert_eq!(r.out.contains(way), says, "{unit}: {}", r.out);
        assert_eq!(unit_stops(&w), 0);
        assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    }
}

#[test]
fn a_cycle_that_a_person_began_is_ended_as_a_stop_of_its_unit_would() {
    for words in [&["work", "5"][..], &["cycle", "5", "--work", "x"]] {
        let (w, st) = served_host("by-hand");
        seeded(&st, 5, &[Mark::State(State::Running)]);
        cycle_files(&w, 5);
        fs::remove_file(note(&w, 5, "stopped")).unwrap();
        // The marker is there before the TERM is: the report of the cycle reads
        // it and takes it away.
        let marker = note(&w, 5, "stopped");
        let seen = w.t().join("seen");
        let on_term = format!("mv {} {}; exit 0", marker.display(), seen.display());
        let mut cycle = ByHand::start(&w, words, &on_term);
        let pid = cycle.0.id();
        let r = stop(&w, &["5"]);
        rc(&r, 0);
        assert!(!cycle.lives());
        has(&r.out, &format!("stopped the cycle of #5, process {pid}"));
        // No unit ran it, so none was stopped and none is said to be.
        lacks(&r.out, "tehas-cycle@5.service");
        assert_eq!(unit_stops(&w), 0);
        there(&seen);
        assert_eq!(leftovers(&w, 5), [""; 0]);
    }
}

#[test]
fn a_cycle_by_hand_that_does_not_end_is_named_with_what_ends_it() {
    let w = host("by-hand-stays");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    w.stub("sleep", "command -p sleep 0.01");
    let mut cycle = ByHand::start(&w, &["work", "5"], "");
    let pid = cycle.0.id();
    let r = stop(&w, &["5"]);
    rc(&r, 1);
    assert!(cycle.lives());
    has(
        &r.out,
        &format!("the cycle of #5, process {pid}, still holds its lock"),
    );
    has(&r.out, "nothing was removed");
    has(&r.out, "Wait until it has ended, and run this again");
    lacks(&r.out, "kill");
    lacks(&r.out, "stopped ");
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N - 1);
}

/// It ends at the TERM, and a program that it started does not: the one that
/// holds the lock then is named, and not the one that was asked.
#[test]
fn what_a_stopped_cycle_leaves_with_its_lock_is_named() {
    let w = host("by-hand-leaves");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    w.stub("sleep", "command -p sleep 0.01");
    let left = w.t().join("left");
    let on_term = format!("command sleep 60 & echo $! >{}; exit 0", left.display());
    let mut cycle = ByHand::start(&w, &["work", "5"], &on_term);
    let asked = cycle.0.id();
    let r = stop(&w, &["5"]);
    let pid = fs::read_to_string(&left).unwrap();
    let _ = Command::new("kill").arg(pid.trim()).status();
    rc(&r, 1);
    assert!(!cycle.lives());
    has(&r.out, &format!("process {} (sleep)", pid.trim()));
    lacks(&r.out, &format!("process {asked}"));
    lacks(&r.out, "stopped ");
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N - 1);
}

/// A cycle hands its lock down to what it starts. Where it is gone and that lives
/// on, there is no cycle to end: what holds the lock is named, and the container
/// of this issue as what a person ends.
#[test]
fn what_outlived_its_cycle_is_named_and_nothing_goes() {
    let docker = tehas_core::sandbox::DOCKER;
    let end = format!("its container tehas-work-5 is still at work. End it with `{docker} rm -f tehas-work-5`, which frees the lock, and run this again. That run removes the workspace too, unless it is given --keep-workspace.");
    for (program, name, says) in [
        (tehas_core::sandbox::DOCKER, "tehas-work-5", true),
        (tehas_core::sandbox::DOCKER, "tehas-work-51", false),
        ("other", "tehas-work-5", false),
    ] {
        let w = host("outlived");
        let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
        cycle_files(&w, 5);
        w.set_env(&["CONTAINERS=tehas-work-5"]);
        // Its client: a shell under that name, with the words of one.
        let dir = w.t().join("client");
        fs::create_dir_all(&dir).unwrap();
        copy_exe("/bin/bash", dir.join(program)).unwrap();
        fs::write(
            dir.join("client.sh"),
            "echo held; while :; do command sleep 0.05; done",
        )
        .unwrap();
        // The cycle holds the lock, starts the client under it and is gone.
        let lock = OpenOptions::new()
            .append(true)
            .open(note(&w, 5, "lock"))
            .unwrap();
        lock.lock().unwrap();
        let mut child = Command::new(dir.join(program))
            .args(["client.sh", "--name", name])
            .current_dir(&dir)
            .stdin(Stdio::from(lock))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        BufReader::new(child.stdout.as_mut().unwrap())
            .read_line(&mut said)
            .unwrap();
        let mut left = ByHand(child);
        let r = stop(&w, &["5"]);
        rc(&r, 1);
        assert!(left.lives());
        has(&r.out, &format!("process {} ({program})", left.0.id()));
        has(&r.out, "nothing was removed");
        assert_eq!(r.out.contains(&end), says, "{program} {name}: {}", r.out);
        lacks(&r.out, "stopped ");
        assert_eq!((removed_containers(&w).as_str(), unit_stops(&w)), ("", 0));
        assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
        // The advice followed: the client ends with its container, and the same
        // command goes through.
        drop(left);
        w.set_env(&["CONTAINERS="]);
        let r = stop(&w, &["5"]);
        lacks(&r.out, "nothing was removed");
        assert_eq!(leftovers(&w, 5), [""; 0], "{}", r.out);
    }
}

/// What holds the lock and is no cycle of this issue gets no signal: this
/// process, and a cycle of another number.
#[test]
fn a_process_that_is_no_cycle_of_the_issue_is_named_and_left_alone() {
    let w = host("no-cycle");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    let lock = hold_whole(&w, 5);
    let r = stop(&w, &["5"]);
    drop(lock);
    rc(&r, 1);
    has(&r.out, &format!("process {}", std::process::id()));
    has(&r.out, "no cycle of #5");
    lacks(&r.out, "stopped ");
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);

    let mut other = ByHand::start(&w, &["work", "51"], "exit 0");
    let r = stop(&w, &["5"]);
    rc(&r, 1);
    assert!(other.lives());
    has(&r.out, &format!("process {}", other.0.id()));
    assert_eq!(unit_stops(&w), 0);
}

/// Where systemd does not say that the unit is not active, the cycle may be the
/// unit's: the unit is asked, and no process gets a signal from here.
#[test]
fn a_unit_whose_state_is_not_known_is_asked_and_no_process_is() {
    for said in ["deactivating", "active"] {
        let w = host("unit-unknown");
        let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
        cycle_files(&w, 5);
        w.stub(
            SYSTEMCTL_BIN,
            &format!(r#"case "$2" in show) echo {said} ;; esac"#),
        );
        w.stub("sleep", "command -p sleep 0.01");
        let mut cycle = ByHand::start(&w, &["work", "5"], "exit 0");
        let pid = cycle.0.id();
        let r = stop(&w, &["5"]);
        rc(&r, 1);
        assert!(cycle.lives(), "{said}");
        assert_eq!(unit_stops(&w), 1, "{said}");
        has(&r.out, "still holds its lock after the stop");
        has(&r.out, &format!("process {pid}"));
    }
}

#[test]
fn a_lock_that_is_no_lock_file_stops_it_and_what_it_points_at_is_not_touched() {
    let w = host("link");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    let target = w.t().join("target");
    fs::write(&target, "a person reads this\n").unwrap();
    fs::remove_file(note(&w, 5, "lock")).unwrap();
    std::os::unix::fs::symlink(&target, note(&w, 5, "lock")).unwrap();
    let r = stop(&w, &["5"]);
    rc(&r, 1);
    has(&r.out, "5.lock is not a lock file");
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "a person reads this\n"
    );
    there(works(&w).join("widget-5"));
}

/// A finish holds the lock of its issue as a cycle does, and is told from one.
#[test]
fn a_finish_at_work_is_named_with_what_ends_it() {
    let w = host("finish-works");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    w.stub(SYSTEMCTL_BIN, "echo inactive");
    cycle_files(&w, 5);
    fs::remove_file(note(&w, 5, "stopped")).unwrap();
    // A program of that name.
    let program = w.t().join("tehas-cycle");
    copy_exe("/bin/sleep", &program).unwrap();
    let mut run = Command::new(&program).arg("60").spawn().unwrap();
    let folder = works(&w).join(tehas_core::finish_folder::name("widget-5", run.id()));
    write(folder.join(tehas_core::finish_folder::LOCK), "");
    let lock = hold_whole(&w, 5);
    let r = stop(&w, &["5"]);
    run.kill().unwrap();
    run.wait().unwrap();
    rc(&r, 1);
    has(
        &r.out,
        &format!("a finish of #5 is at work, process {}", run.id()),
    );
    has(
        &r.out,
        &format!("end it with kill {}, and run this again", run.id()),
    );
    assert_eq!(unit_stops(&w), 0);
    assert!(!note(&w, 5, "stopped").exists());
    there(&folder);
    there(works(&w).join("widget-5"));
    drop(lock);
}

/// The container of a killed finish goes with its folder, and stays with it
/// where the workspace is kept.
#[test]
fn what_a_killed_finish_of_the_issue_left_goes_with_its_container() {
    let (w, st) = served_host("finish");
    seeded(&st, 5, &[]);
    let pid = 4_194_999;
    let folder = works(&w).join(tehas_core::finish_folder::name("widget-5", pid));
    let name = tehas_core::finish_folder::container(5, pid);
    for (words, asked) in [(&["5", "--keep-workspace"][..], ""), (&["5"], &name)] {
        cycle_files(&w, 5);
        write(folder.join(tehas_core::finish_folder::LOCK), "");
        tehas_core::testing::deeper_than_open_files(&folder);
        rc(&stop(&w, words), 0);
        assert_eq!(removed_containers(&w).trim(), asked);
        assert_eq!(folder.exists(), asked.is_empty());
    }
}

/// A container of the issue's name that another factory on this docker has is not ended,
/// and nobody is told to.
#[test]
fn a_container_of_another_factory_is_left_alone() {
    let killed = 4_194_999;
    let finish = tehas_core::finish_folder::container(5, killed);
    for name in ["tehas-work-5", &finish] {
        let w = host("another");
        let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
        cycle_files(&w, 5);
        let folder = works(&w).join(tehas_core::finish_folder::name("widget-5", killed));
        write(folder.join(tehas_core::finish_folder::LOCK), "");
        w.set_env(&[&format!("CONTAINERS={name}"), "OTHER=/other/work"]);
        let r = stop(&w, &["5"]);
        rc(&r, 1);
        has(
            &r.out,
            &format!("{name} is not this factory's, since its folder is /other/work/widget-5"),
        );
        has(&r.out, "So nothing of #5 was removed");
        lacks(&r.out, "rm -f");
        assert_eq!(removed_containers(&w), "");
        there(works(&w).join("widget-5"));
        there(&folder);
    }
}

/// A container may be at work in the workspace until docker says that it is gone.
/// It is asked again under the lock, just before the removals: until then nothing
/// of the issue goes, and the running mark stays, which the poll needs.
#[test]
fn nothing_goes_while_docker_does_not_say_that_the_container_is_gone() {
    const LATER: &str =
        r#"[ "$1" = ps ] && { [ -e "$T/looked" ] || { : >"$T/looked"; exit 0; }; }"#;
    let silent = "did not say whether the container of #5 is gone";
    let finish = "tehas-finish-5-4194999";
    let is_there = |name: &str| format!("still on this host: the container {name}. ");
    let own = tehas_core::testing::docker_shows("$T/home/tehas/work/widget-5");
    for (body, says) in [
        (
            format!(r#"{own}case "$1" in ps) echo tehas-work-5 ;; rm) exit 1 ;; esac"#),
            is_there("tehas-work-5"),
        ),
        (format!("{LATER}\nexit 1"), silent.to_string()),
        (format!("{LATER}\nexec sleep 60"), silent.to_string()),
        // It came after the first look.
        (
            format!("{own}{LATER}\necho tehas-work-5"),
            is_there("tehas-work-5"),
        ),
        // The container of a killed finish has the workspace too.
        (format!("{own}echo {finish}"), is_there(finish)),
    ] {
        for words in [&["5"][..], &["5", "--keep-workspace"]] {
            let w = host("container");
            let st = w.serve_keeping_gh(tehas_ports::fake::World::new());
            cycle_files(&w, 5);
            w.stub(DOCKER_BIN, &body);
            let r = stop(&w, words);
            rc(&r, 1);
            has(&r.out, &says);
            has(&r.out, "nothing of #5 was removed");
            assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N, "{body}: {}", r.out);
            there(works(&w).join("widget-5"));
            // The stop ends on a failure, so it asks the site nothing and the
            // fake takes no mark off.
            assert!(st.asked().is_empty(), "{:?}", st.asked());
            assert!(st.writes().is_empty(), "{:?}", st.writes());
            // It is run again when docker answers, and takes the rest.
            w.stub(DOCKER_BIN, DOCKER);
            stop(&w, &["5"]);
            assert_eq!(leftovers(&w, 5), [""; 0], "{body}");
        }
    }
}

#[test]
fn the_container_of_another_issue_keeps_nothing() {
    let (w, st) = served_host("container-other");
    seeded(&st, 5, &[]);
    cycle_files(&w, 5);
    w.set_env(&["CONTAINERS=tehas-work-51 tehas-finish-51-7 tehas-finish-5-7x"]);
    rc(&stop(&w, &["5"]), 0);
    assert_eq!(leftovers(&w, 5), [""; 0]);
    assert_eq!(removed_containers(&w), "");
}

#[test]
fn an_issue_that_is_not_a_number_is_64_before_anything_is_read() {
    let w = host("words");
    cycle_files(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_LIVE);
    let words: &[&[&str]] = &[&["0"], &["5a"], &["-5"], &["12345678901"], &[], &[""]];
    for given in words {
        let r = stop(&w, given);
        assert_eq!(r.rc, 64, "{given:?}:\n{}", r.out);
        assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    }
    assert_eq!(w.calls(SYSTEMCTL_BIN), "");
    assert_eq!(w.calls("docker"), "");
    let r = stop(&w, &["5", "6"]);
    rc(&r, 64);
    has(&r.out, "one issue number at most");
    let r = stop(&w, &["5", "--keep"]);
    rc(&r, 64);
    has(&r.out, "unknown argument: --keep");
}

#[test]
fn a_second_stop_finds_nothing_to_do_and_asks_the_store_to_end_nothing() {
    let w = host("second");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    // The record of a cycle a stop already ended, and no lock file left.
    started(&w, 5);
    w.store_ok(&["cycle-end", "5", "--attempt", "1", "--stopped"]);
    fs::remove_file(note(&w, 5, "lock")).unwrap();
    w.store_answers("cycle-end", 1, BUSY, 0);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(r.out, "nothing to stop for #5");
    assert_eq!(w.store_answered(), 0);
}

#[test]
fn a_record_that_cannot_be_ended_leaves_the_lock_file_and_the_rest_says_so_and_exits_1() {
    let w = host("end-busy");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    started(&w, 5);
    fs::remove_file(note(&w, 5, "stopped")).unwrap();
    w.store_answers("cycle-end", 1, BUSY, 0);
    let r = stop(&w, &["5"]);
    rc(&r, 1);
    has(
        &r.out,
        &format!(
            "the record of #5 could not be ended as stopped ({BUSY}), so nothing was removed. Run this again."
        ),
    );
    there(note(&w, 5, "lock"));
    there(works(&w).join("widget-5"));
    assert!(w.store_ok(&["cycle-show", "5"])["cycle"]["ended_at"].is_null());
}

#[test]
fn a_park_that_cannot_be_cleared_leaves_the_lock_file_and_the_rest_says_so_and_exits_1() {
    for verb in ["question-answered", "park-retry"] {
        let w = host(&format!("park-{verb}"));
        let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
        cycle_files(&w, 5);
        fs::remove_file(note(&w, 5, "stopped")).unwrap();
        w.store_answers(verb, 1, BUSY, 0);
        let r = stop(&w, &["5"]);
        rc(&r, 1);
        has(&r.out, "could not be");
        has(
            &r.out,
            &format!("({BUSY}), so nothing was removed. Run this again."),
        );
        there(note(&w, 5, "lock"));
        there(works(&w).join("widget-5"));
        assert_eq!(w.store_ok(&["park-show", "5"])["park"]["retries"], 0);
    }
}

#[test]
fn a_park_that_cannot_be_read_changes_nothing_1_when_busy_78_when_the_store_is_unusable() {
    let w = host("park-read");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    w.store_answers("park-show", 1, BUSY, 0);
    let r = stop(&w, &["5"]);
    rc(&r, 1);
    has(
        &r.out,
        "the park of #5 could not be read from the state store: store: busy #5",
    );
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    w.store_answers(
        "park-show",
        78,
        "store: corrupt: the file is not a database",
        0,
    );
    rc(&stop(&w, &["5"]), 78);
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    assert_eq!(unit_stops(&w), 0);
}

#[test]
fn a_record_that_cannot_be_read_changes_nothing_1_when_busy_78_when_there_is_no_store() {
    let w = host("record-read");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    cycle_files(&w, 5);
    w.store_answers("cycle-show", 1, BUSY, 0);
    rc(&stop(&w, &["5"]), 1);
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = stop(&w, &["5"]);
    rc(&r, 78);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    assert_eq!(unit_stops(&w), 0);
}

// --- End to end on the served site: the stops that go on to the issue ------

/// systemctl: the unit is active, and its stop ends the process that holds
/// the issue's lock, as a unit that stopped does.
const SYSTEMCTL_ENDS: &str = r#"case "$2" in
  show) printf "%s\n" "${SHOW:-active}" ;;
  stop) kill "$(cat "$T/holder" 2>/dev/null)" 2>/dev/null; : ;;
esac"#;

/// A host as `host` makes it, with the ports' fake standing on the
/// operator's socket: a stop reads the issue's marks there and takes the
/// running one off there. No gh stands on the PATH at all: a stop calls
/// none, and a host with no site standing refuses its handles.
fn served_host(name: &str) -> (World, Stand) {
    let w = host(name);
    let st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    (w, st)
}

/// The running mark, in the ports' words.
fn running() -> Mark {
    Mark::State(State::Running)
}

/// The mark of an issue that waits for a person.
fn person() -> Mark {
    Mark::State(State::NeedsPerson)
}

/// Issue `n` on the fake: open, titled, carrying these marks. Laws seed it
/// as the old issue fixture answered it; what the stop does to it reads
/// back from the fake's record of writes.
fn seeded(st: &Stand, n: u64, marks: &[Mark]) {
    let marks = marks.to_vec();
    st.world.clone().ticket(n, |t| {
        let mut t = t.title("t");
        for m in marks {
            t = t.mark(m);
        }
        t
    });
}

/// The take-off of the running mark of `n`, as the fake records it.
fn took_running(st: &Stand, n: u64) -> Write {
    Write::Unmark {
        ticket: st.world.key(n),
        mark: running(),
    }
}

/// The word of a running cycle, as host/labels.tsv names it.
fn running_label() -> String {
    label_of("State::Running")
}

/// The process that holds the lock of a cycle: the stub systemctl's stop
/// ends it by the pid in $T/holder. Killed when the value drops.
struct Holder(Child);

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A cycle of `n` that is running: its lock, held by a process the stubbed
/// stop ends, which writes a marker once it has the lock. A holder that has
/// not locked yet is a cycle the stop finds no lock for, so this waits.
fn holder(w: &World, n: u32) -> Holder {
    fs::create_dir_all(state(w)).unwrap();
    let held = note(w, n, "held");
    let child = Command::new("bash")
        .args([
            "-c",
            r#"exec 9>"$1"; flock -n 9 || exit 1; : >"$2"; exec sleep 30"#,
            "holder",
        ])
        .arg(note(w, n, "lock"))
        .arg(&held)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    fs::write(w.t().join("holder"), child.id().to_string()).unwrap();
    let h = Holder(child);
    let until = Instant::now() + Duration::from_secs(10);
    while !held.exists() {
        assert!(
            Instant::now() < until,
            "the holder of #{n} never took its lock"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    h
}

/// The record files of `n` a stop keeps, still on the host.
fn record(w: &World, n: u32) -> Vec<&'static str> {
    KEEP.iter()
        .copied()
        .filter(|e| note(w, n, e).exists())
        .collect()
}

fn marker(w: &World, n: u32) -> bool {
    note(w, n, "stopped").exists()
}

#[test]
fn a_running_cycle_is_stopped_its_leftovers_go_its_label_comes_off_and_the_record_stays() {
    let (w, st) = served_host("running");
    cycle_files(&w, 5);
    let _cycle = holder(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_ENDS);
    w.set_env(&["CONTAINERS=tehas-work-5 tehas-work-51"]);
    let label = running_label();
    seeded(&st, 5, &[running(), person()]);
    let began = Instant::now();
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert!(began.elapsed() < Duration::from_secs(30));
    assert_eq!(leftovers(&w, 5), Vec::<String>::new());
    assert_eq!(record(&w, 5), KEEP);
    assert_eq!(removed_containers(&w), "tehas-work-5 ");
    for line in [
        "stopped tehas-cycle@5.service",
        "removed the container tehas-work-5",
        "removed state/cycles/5.lock",
        "removed state/cycles/5.cid",
        "took the park question of #5 off the record",
        "spent the retry of the park of #5",
        "removed live/console-5.txt",
        "removed ~/.pi/agent/ensemble-runs/issue-5",
        "removed work/widget-5",
        "removed work/widget-5.state",
        "removed work/widget-5.images",
        "what earlier cycles of #5 left stays at work/widget-5.before-retry",
    ] {
        has(&r.out, line);
    }
    assert_eq!(
        w.store_ok(&["question-known", "5", "--id", "425"])["recorded"],
        false
    );
    // A tree that a start set aside goes by its age and by no stop.
    there(works(&w).join("widget-5.before-retry"));
    // The issue's half comes after the host's, and then what is still here.
    let off = format!("removed {label} from #5");
    assert_eq!(r.out.lines().rev().nth(1), Some(off.as_str()));
    assert_eq!(unit_stops(&w), 1);
    // The mark is read once and taken off once: the two calls the stop
    // makes on the site, of #5 alone. No other mark comes off, no note is
    // posted: the fake's record says so.
    let asks = st.asked();
    assert_eq!(asks.len(), 2, "{asks:?}");
    assert_eq!(st.writes(), vec![took_running(&st, 5)]);
    assert_eq!(st.writes_on(51), Vec::<Write>::new());
}

#[test]
fn a_parked_issue_that_still_says_running_gets_the_persons_label_first() {
    // The cycle parked as it stopped and its write of the person's label was
    // lost, so the issue carries the running one alone.
    let (w, st) = served_host("lost-mark");
    cycle_files(&w, 5);
    let _cycle = holder(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_ENDS);
    seeded(&st, 5, &[running()]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    let put = Write::Mark {
        ticket: st.world.key(5),
        mark: person(),
    };
    assert_eq!(st.writes(), vec![put, took_running(&st, 5)]);
    has(
        &r.out,
        &format!("added {} to #5", label_of("State::NeedsPerson")),
    );
    has(&r.out, &format!("removed {} from #5", running_label()));
}

#[test]
fn the_marker_of_a_stop_goes_with_the_leftovers_of_the_cycle_it_ended() {
    // What the stop wrote goes with everything else the cycle left, so a
    // cycle started later on this issue reads none of it as its own.
    let (w, st) = served_host("marker-goes");
    cycle_files(&w, 5);
    let _cycle = holder(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_ENDS);
    seeded(&st, 5, &[running()]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "stopped tehas-cycle@5.service");
    has(&r.out, "removed state/cycles/5.stopped");
    assert!(!marker(&w, 5));
    assert_eq!(leftovers(&w, 5), Vec::<String>::new());
}

/// The trees of `n` that were set aside with a time, and hold the file of its work.
fn set_aside(w: &World, n: u32) -> Vec<PathBuf> {
    let of = format!("widget-{n}.before-retry.");
    let all = fs::read_dir(works(w)).unwrap().map(|e| e.unwrap().path());
    all.filter(|p| p.file_name().unwrap().to_str().unwrap().starts_with(&of))
        .filter(|p| p.join("README.md").exists())
        .collect()
}

/// What a start does first: the workspace is not on record as its own any more.
fn began(w: &World, n: u32) {
    fs::remove_file(note(w, n, "tree")).unwrap();
}

/// A retry has the workspace of the cycle before in its place until its container is
/// about to run: a person who stops the retry has not asked for that work to go, nor
/// has one who types it twice, or three times. A version before this one put nothing on
/// record, and its workspace is kept the same.
#[test]
fn a_stop_keeps_the_work_of_the_cycle_before_and_says_where_it_is() {
    let (w, st) = served_host("of-a-start");
    cycle_files(&w, 5);
    seeded(&st, 5, &[running()]);
    began(&w, 5);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(leftovers(&w, 5), Vec::<String>::new());
    let aside = set_aside(&w, 5);
    assert_eq!(aside.len(), 1, "{}", r.out);
    let name = aside[0].file_name().unwrap().to_str().unwrap();
    let day = tehas_core::time::iso(tehas_core::time::now() + 7 * 86_400);
    let day = day.split('T').next().unwrap();
    let kept = format!("it is kept at work/{name}, and goes by its age, not before {day}");
    has(&r.out, &kept);
    lacks(&r.out, "removed work/widget-5\n");
    for _ in 0..2 {
        rc(&stop(&w, &["5"]), 0);
        assert_eq!(set_aside(&w, 5), aside);
    }
}

/// A retry by hand has begun while the container of the cycle that was killed before it
/// is still there: the workspace is that one's work.
#[test]
fn a_stop_beside_the_container_of_a_dead_cycle_keeps_its_work() {
    let (w, st) = served_host("dead-cycle");
    cycle_files(&w, 5);
    seeded(&st, 5, &[running()]);
    began(&w, 5);
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(removed_containers(&w), "tehas-work-5 ");
    assert_eq!(set_aside(&w, 5).len(), 1, "{}", r.out);
}

/// The first stop meets a start that does not end in time and gives up. The start ends
/// by itself then, and nothing of it is left to show whose the workspace is.
#[test]
fn a_stop_of_the_unit_that_gave_up_and_a_second_one_keep_the_work_of_the_cycle_before() {
    let (w, st) = served_host("gave-up");
    cycle_files(&w, 5);
    seeded(&st, 5, &[running()]);
    began(&w, 5);
    let held = hold_whole(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_LIVE);
    rc(&stop(&w, &["5"]), 1);
    there(works(&w).join("widget-5/README.md"));
    drop(held);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_IDLE);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(set_aside(&w, 5).len(), 1, "{}", r.out);
}

/// Docker answers at first, and not when it is asked again under the lock.
#[test]
fn a_docker_silent_at_the_second_look_and_a_second_stop_keep_the_work_of_the_cycle_before() {
    let (w, st) = served_host("silent-between");
    cycle_files(&w, 5);
    seeded(&st, 5, &[running()]);
    began(&w, 5);
    let once = r#"if [ "$1" = ps ]; then [ ! -e "$T/asked" ] || exit 1; : >"$T/asked"; fi"#;
    w.stub(DOCKER_BIN, &format!("{once}\n{DOCKER}"));
    rc(&stop(&w, &["5"]), 1);
    there(works(&w).join("widget-5/README.md"));
    w.stub(DOCKER_BIN, DOCKER);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(set_aside(&w, 5).len(), 1, "{}", r.out);
}

#[test]
fn a_container_with_no_unit_and_no_lock_behind_it_goes_and_no_marker_is_written() {
    // The marker says a person ended a cycle; a container whose cycle left
    // this host long ago is no cycle.
    let (w, st) = served_host("orphan");
    cycle_files(&w, 5);
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    seeded(&st, 5, &[running()]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "removed the container tehas-work-5");
    assert!(!marker(&w, 5));
    assert_eq!(leftovers(&w, 5), Vec::<String>::new());
}

#[test]
fn a_marker_left_by_an_earlier_stop_is_a_leftover_and_goes() {
    let (w, st) = served_host("old-marker");
    cycle_files(&w, 5);
    seeded(&st, 5, &[]);
    fs::remove_file(note(&w, 5, "stopped.new")).unwrap();
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert!(!marker(&w, 5));
    has(&r.out, "removed state/cycles/5.stopped");
}

#[test]
fn a_run_that_stops_nothing_writes_no_marker_and_takes_one_that_is_there() {
    let (w, st) = served_host("no-stop");
    seeded(&st, 5, &[]);
    write(
        note(&w, 5, "stopped"),
        &format!("{} {}\n", tehas_core::time::now(), whoami()),
    );
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "removed state/cycles/5.stopped");
    assert!(!marker(&w, 5));
    assert_eq!(unit_stops(&w), 0);
}

#[test]
fn a_marker_that_cannot_be_written_is_said_and_the_stop_goes_through_all_the_same() {
    let (w, st) = served_host("unwritable-marker");
    cycle_files(&w, 5);
    fs::remove_file(note(&w, 5, "stopped")).unwrap();
    let _cycle = holder(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_ENDS);
    // The write goes through the name beside the marker and is moved onto a
    // name that is a directory, which no move can replace.
    fs::create_dir(note(&w, 5, "stopped")).unwrap();
    seeded(&st, 5, &[running()]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "cycles/5.stopped could not be written");
    has(&r.out, "stopped tehas-cycle@5.service");
    has(&r.out, &format!("removed {} from #5", running_label()));
    assert_eq!(unit_stops(&w), 1);
    // The name that could not be written is taken, and its sibling too: no
    // part of a write is left for a later cycle.
    assert!(!note(&w, 5, "stopped").exists());
    assert!(!note(&w, 5, "stopped.new").exists());
}

#[test]
fn stopping_5_touches_nothing_of_51_or_55_and_asks_the_port_of_5_alone() {
    let (w, st) = served_host("siblings");
    for n in [5, 51, 55] {
        cycle_files(&w, n);
    }
    w.set_env(&["CONTAINERS=tehas-work-5 tehas-work-51 tehas-work-55"]);
    seeded(&st, 5, &[running(), person()]);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    assert_eq!(leftovers(&w, 5), Vec::<String>::new());
    assert_eq!(leftovers(&w, 51).len(), LEFTOVERS_N);
    assert_eq!(leftovers(&w, 55).len(), LEFTOVERS_N);
    assert_eq!(removed_containers(&w), "tehas-work-5 ");
    // The mark's read and its take-off, of #5 alone: the site is asked for
    // nothing of #51 or #55, and the fake takes no write of theirs.
    assert_eq!(st.writes(), vec![took_running(&st, 5)]);
    assert_eq!(st.writes_on(51), Vec::<Write>::new());
    assert_eq!(st.writes_on(55), Vec::<Write>::new());
    let key5 = st.world.key(5);
    for call in st.asked() {
        if let Some(tehas_ports::Item::Ticket(key)) = call.item {
            assert_eq!(key, key5, "the stop asked the site for {key:?}");
        }
    }
    for other in ["51", "55"] {
        lacks(&r.out, other);
    }
}

#[test]
fn keep_workspace_keeps_the_workspace_and_what_is_beside_it_and_takes_the_rest() {
    let (w, st) = served_host("keep");
    cycle_files(&w, 5);
    seeded(&st, 5, &[]);
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    let r = stop(&w, &["5", "--keep-workspace"]);
    rc(&r, 0);
    let ws = works(&w);
    there(ws.join("widget-5/README.md"));
    let kept: Vec<String> = ["widget-5", "widget-5.state", "widget-5.images"]
        .iter()
        .map(|p| ws.join(p).display().to_string())
        .collect();
    assert_eq!(leftovers(&w, 5), kept);
    has(&r.out, "spent the retry of the park of #5");
    has(&r.out, "removed state/cycles/5.result.json");
    lacks(&r.out, "removed work/widget-5");
}

#[test]
fn the_container_of_a_cycle_that_left_no_note_goes_too() {
    let (w, st) = served_host("bare-container");
    fs::create_dir_all(state(&w)).unwrap();
    seeded(&st, 9, &[]);
    w.set_env(&["CONTAINERS=tehas-work-9"]);
    let r = stop(&w, &["9"]);
    rc(&r, 0);
    has(&r.out, "removed the container tehas-work-9");
}

#[test]
fn a_second_run_finds_nothing_to_do_and_asks_the_port_for_nothing() {
    let (w, st) = served_host("again");
    cycle_files(&w, 5);
    w.set_env(&["CONTAINERS=tehas-work-5"]);
    seeded(&st, 5, &[running()]);
    rc(&stop(&w, &["5"]), 0);
    let seen = st.mark_time();
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    let first = r.out.lines().next();
    assert_eq!(first, Some("nothing to stop for #5"));
    assert_eq!(unit_stops(&w), 0);
    assert_eq!(removed_containers(&w), "tehas-work-5 ");
    // A host with nothing to clear asks the site nothing more: the second
    // run writes nothing and leaves no call on the fake.
    let since = st.since(&seen);
    assert!(since.writes().is_empty(), "{:?}", since.writes());
    assert!(since.asked().is_empty(), "{:?}", since.asked());
}

#[test]
fn no_instance_settings_is_78_with_nothing_removed_and_nothing_called() {
    let (w, st) = served_host("no-instance");
    w.no_instance();
    cycle_files(&w, 5);
    let r = stop(&w, &["5"]);
    rc(&r, 78);
    has(&r.out, "no instance.env");
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    assert_eq!(w.calls(SYSTEMCTL_BIN), "");
    assert!(st.asked().is_empty(), "the site was asked");
}

#[test]
fn help_prints_the_usage_and_does_nothing() {
    let (w, _st) = served_host("help");
    cycle_files(&w, 5);
    w.stub(SYSTEMCTL_BIN, SYSTEMCTL_LIVE);
    for flag in ["-h", "--help"] {
        let r = stop(&w, &[flag]);
        rc(&r, 0);
        has(&r.out, "Usage:");
        has(&r.out, "tehas stop <issue> --keep-workspace");
        lacks(&r.out, "set -uo pipefail");
    }
    let r = w.tehas("help", &["stop"]);
    rc(&r, 0);
    has(&r.out, "tehas stop <issue>");
    assert_eq!(leftovers(&w, 5).len(), LEFTOVERS_N);
    assert_eq!(w.calls(SYSTEMCTL_BIN), "");
}

#[test]
fn help_among_the_arguments_is_help_with_no_settings_to_load() {
    let (w, _st) = served_host("help-args");
    w.no_instance();
    let r = stop(&w, &["5", "--help"]);
    rc(&r, 0);
    has(&r.out, "Usage:");
    lacks(&r.out, "no instance.env");
    let r = stop(&w, &["5", "6", "--help"]);
    rc(&r, 64);
    has(&r.out, "one issue number at most");
}

#[test]
fn it_names_only_the_paths_of_the_issue_it_was_given_never_a_glob() {
    let (w, st) = served_host("glob");
    cycle_files(&w, 5);
    seeded(&st, 5, &[]);
    let ws = works(&w);
    fs::create_dir_all(ws.join("widget-5x")).unwrap();
    fs::create_dir_all(ws.join("other-5")).unwrap();
    write(state(&w).join("5.5.lock"), "x\n");
    rc(&stop(&w, &["5"]), 0);
    there(ws.join("widget-5x"));
    there(state(&w).join("5.5.lock"));
    assert_eq!(record(&w, 5), KEEP);
}

#[test]
fn a_cycle_killed_outright_has_its_record_ended_as_stopped_before_its_lock_file_goes() {
    // Its start is on record and never reported: no unit, no lock held, and
    // the lock file it left.
    let (w, st) = served_host("killed");
    seeded(&st, 5, &[]);
    started(&w, 5);
    let lock = note(&w, 5, "lock");
    write(&lock, "");
    // The cycle-end is seen as it happens: a line with no times left answers
    // nothing, so the real store ends the record, but still counts the call
    // in store-answers.n. That count is a symlink to the lock file, so it is
    // written into the lock file's inode when the lock file is there at the
    // cycle-end. lock-seen is a second name of that inode, kept after the
    // stop removes the lock file.
    w.fx("store-answers", "cycle-end|0|unused|0\n");
    let seen = w.t().join("lock-seen");
    fs::hard_link(&lock, &seen).unwrap();
    std::os::unix::fs::symlink(&lock, w.t().join("store-answers.n")).unwrap();
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "ended the record of the cycle of #5 as stopped");
    let cycle = &w.store_ok(&["cycle-show", "5"])["cycle"];
    assert!(!cycle["ended_at"].is_null());
    assert_eq!(cycle["end_reason"], "stopped");
    // The end came first: the lock file was there at the cycle-end, and is gone.
    assert_eq!(fs::read_to_string(&seen).unwrap().trim(), "1");
    assert!(!lock.exists());
    // Its one line of history says it was stopped (T11.3).
    let rows = w.store_ok(&["history-show", "5"])["rows"].clone();
    let status: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(status, ["stopped"]);
}

#[test]
fn a_stop_spends_the_retry_a_provider_outage_left_owed() {
    let (w, st) = served_host("provider");
    seeded(&st, 5, &[]);
    // Started on an approval, not by hand: a start by hand is owed no retry.
    let sha = "0".repeat(64);
    w.store_ok(&[
        "approval-record",
        "5",
        "--at",
        "1760000000",
        "--by",
        "host",
        "--how",
        "host",
        "--body-sha",
        &sha,
    ]);
    locked(&w, 5, &["cycle-start", "5"]);
    locked(
        &w,
        5,
        &[
            "cycle-end",
            "5",
            "--attempt",
            "1",
            "--status",
            "failed",
            "--provider",
            "--parked",
        ],
    );
    w.store_ok(&["park", "5", "--attempt", "1", "--reason", "provider-outage"]);
    assert_eq!(w.store_ok(&["park-show", "5"])["park"]["automatic"], true);
    let r = stop(&w, &["5"]);
    rc(&r, 0);
    has(&r.out, "spent the retry of the park of #5");
    lacks(&r.out, "park question");
    let park = &w.store_ok(&["park-show", "5"])["park"];
    assert_eq!(
        (&park["automatic"], &park["retries"]),
        (&false.into(), &1.into())
    );
    // The dispatcher starts nothing on its own.
    let auto = w.store_ok(&["park-show", "--automatic"]);
    assert_eq!(auto["parks"].as_array().map(Vec::len), Some(0));
    assert_eq!(stop(&w, &["5"]).out, "nothing to stop for #5");
}
