//! The product locks of the apply's reap and sweep go back by unlocking, not
//! by the close alone (#3798): a thread that forked a child while the lock
//! was taken would keep it held until that child execs, and the next taker
//! reads a lock that is gone. The tests take the lock again while children
//! are being started all the while, as `core/src/lock.rs` does of a `Held`.

use super::*;
use crate::apply::start::Host;
use crate::read::run::{gh_process, Calls, RetryPolicy};
use serde_json::json;
use std::fs;
use std::io::BufRead;
use std::path::Path;
use std::process::{Child, ChildStdin, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

/// Children started all the while: each holds a copy of every open
/// descriptor of this process until its exec.
struct Spawners {
    stop: Arc<AtomicBool>,
    handles: Vec<std::thread::JoinHandle<()>>,
}

impl Spawners {
    fn start() -> Spawners {
        let stop = Arc::new(AtomicBool::new(false));
        let handles = (0..4)
            .map(|_| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                })
            })
            .collect();
        Spawners { stop, handles }
    }
}

impl Drop for Spawners {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for h in self.handles.drain(..) {
            let _ = h.join();
        }
    }
}

/// Whether the lock of `path` answers to a taker now. A `Held`, dropped
/// whole: closing the probe's own file could leave the same moment a
/// dropped lock leaves, and the test would fail on itself.
fn took_again(path: &Path) -> bool {
    match tehas_core::lock::Held::try_take(fs::File::create(path).unwrap()) {
        Ok(held) => {
            drop(held);
            true
        }
        Err(_) => false,
    }
}

/// A holder of `path` of a process of its own: it prints `held`, waits for
/// a line, and gives the lock up when its stdin closes.
fn hold_from_a_process(path: &Path) -> (Child, ChildStdin) {
    let mut child = std::process::Command::new("flock")
        .arg("-x")
        .arg(path)
        .arg("-c")
        .arg("echo held; read _")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = String::new();
    std::io::BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut said)
        .unwrap();
    assert_eq!(said.trim(), "held", "the holder never took the lock");
    let stdin = child.stdin.take().unwrap();
    (child, stdin)
}

/// The home with the cycles directory, for the lock of #5.
fn home_with_cycles(dir: &TestDir) -> std::path::PathBuf {
    let home = dir.join("home");
    fs::create_dir_all(Home::new(&home).cycles_dir()).unwrap();
    home
}

/// A writer of `home` that asks no store and no site: the docker stub names
/// every container it removes in `docker-calls` and echoes it back.
fn writer(dir: &TestDir, home: &Path) -> Writer {
    let docker = dir.join("docker-stub");
    write_exe(
        &docker,
        format!(
            "#!/bin/sh\necho \"$3\" >> '{}'\necho \"$3\"\n",
            dir.join("docker-calls").display()
        ),
    )
    .unwrap();
    let s = |n: &str| dir.join(n).to_string_lossy().into_owned();
    Writer {
        repo: "example-owner/example-product".into(),
        home: home.to_path_buf(),
        gh: String::new(),
        docker: docker.to_string_lossy().into_owned(),
        calls: Calls {
            home: None,
            bound: Duration::from_secs(10),
            store_bound: Duration::from_secs(10),
            gh: String::new(),
            store: s("store"),
            gh_count: 0,
            gh_token: None,
            retry: RetryPolicy::default(),
            run_gh: gh_process,
        },
        poll_at: 1000,
        row_not_begun: false,
        before: 990,
        bound: Duration::from_secs(10),
        store_retry: Duration::from_secs(1),
        host: Host {
            name: "tehas-test".into(),
            allowed: Vec::new(),
            millwright: "mill-bot".into(),
            refused_labels: Vec::new(),
            bot: "tehas-bot".into(),
            owner: String::new(),
            systemctl: String::new(),
            start_cmd: None,
            stop_cmd: None,
            start_wait: Duration::from_secs(0),
            status_cmd: s("status"),
            status_args: Vec::new(),
            health_cmd: s("health"),
            health_args: Vec::new(),
            tidy_cmd: s("tidy"),
            tidy_args: Vec::new(),
            analytics: None,
            analytics_wait: Duration::from_secs(0),
            work_dir: dir.join("works/tehas-work").to_string_lossy().into_owned(),
            user_home: dir.join("user").to_string_lossy().into_owned(),
            done_wait: Duration::from_secs(0),
            image: "tehas-sandbox:test".into(),
            plan_cmd: Vec::new(),
            plan_start_cmd: None,
            pin_cmd: None,
            plan_timeout: 0,
            plan_max_turns: 0,
            systemd_run: s("start"),
            checkout: dir.join("checkout").to_string_lossy().into_owned(),
            branch: "main".into(),
            git: String::new(),
            index_cmd: "/opt/index".into(),
            index_args: Vec::new(),
            index_start_cmd: None,
            fetch_wait: Duration::from_secs(0),
            lock_poll: Duration::from_millis(0),
            launch_poll: Duration::from_millis(0),
            read_only: false,
            container_mb: 0,
            push_probe_cmd: None,
            push_probe_wait: Duration::from_secs(0),
            aliases: String::new(),
        },
        ended: None,
        spend: None,
        status_due: false,
        changed: false,
        port_calls: Default::default(),
        unposted: 0,
        starts: 0,
        fetched: false,
        looked: Default::default(),
        say_now: None,
        plans_ended: Vec::new(),
        asked_again: false,
        events: tehas_core::raise::logged(|_| {}).build(),
        ports: None,
        mark_of: |_| None,
        assignee: None,
        credits: None,
        ready_off: Vec::new(),
    }
}

/// The reap under the lock of #5 removes while children start, and gives
/// the lock back so the next taker takes it at once.
#[test]
fn the_reap_gives_the_cycle_lock_back_by_unlocking() {
    let dir = TestDir::new("apply-lock-reap");
    let home = home_with_cycles(&dir);
    let lock = Home::new(&home).cycle_note(5, Note::Lock);
    fs::File::create(&lock).unwrap();
    let mut w = writer(&dir, &home);
    let _spawners = Spawners::start();
    let mut refused = 0;
    let mut first = Vec::new();
    for i in 0..200 {
        let mut log = Vec::new();
        w.reap_free(5, "tehas-work-5", "test", &mut log);
        if i == 0 {
            first = log;
        }
        if !took_again(&lock) {
            refused += 1;
        }
    }
    assert_eq!(refused, 0, "a dropped reap lock was still held");
    assert_eq!(
        first,
        vec!["removed the container tehas-work-5: test"],
        "the reap that found the lock free removed nothing"
    );
}

/// The reap that finds the lock held by a process of its own keeps the
/// container and asks docker nothing: a holder of another thread's lock is
/// still a reason not to remove.
#[test]
fn the_reap_that_finds_the_lock_held_removes_no_container() {
    let dir = TestDir::new("apply-lock-reap-held");
    let home = home_with_cycles(&dir);
    let lock = Home::new(&home).cycle_note(5, Note::Lock);
    fs::File::create(&lock).unwrap();
    let mut w = writer(&dir, &home);
    let (mut holder, stdin) = hold_from_a_process(&lock);
    let mut log = Vec::new();
    w.reap_free(5, "tehas-work-5", "test", &mut log);
    assert_eq!(
        log,
        vec!["skip #5: a cycle holds its lock now, so the container tehas-work-5 was kept"]
    );
    assert!(
        !dir.join("docker-calls").exists(),
        "docker removed a container while the lock was held"
    );
    drop(stdin);
    holder.wait().unwrap();
}

/// The sweep under the lock of #5 gives it back so the next taker takes it
/// at once, while children are started.
#[test]
fn the_sweep_gives_the_cycle_lock_back_by_unlocking() {
    let dir = TestDir::new("apply-lock-sweep");
    let home = home_with_cycles(&dir);
    let lock = Home::new(&home).cycle_note(5, Note::Lock);
    let mut w = writer(&dir, &home);
    let _spawners = Spawners::start();
    let mut refused = 0;
    for _ in 0..200 {
        let mut log = Vec::new();
        w.sweep(5, &json!({}), false, &mut log);
        if !took_again(&lock) {
            refused += 1;
        }
    }
    assert_eq!(refused, 0, "a dropped sweep lock was still held");
}

/// The sweep that cannot take the lock removes nothing and says so: the
/// sweep still asks for the lock before it touches a name.
#[test]
fn the_sweep_that_cannot_take_the_lock_removes_nothing() {
    let dir = TestDir::new("apply-lock-sweep-held");
    let home = home_with_cycles(&dir);
    let lock = Home::new(&home).cycle_note(5, Note::Lock);
    fs::File::create(&lock).unwrap();
    let mut w = writer(&dir, &home);
    let (mut holder, stdin) = hold_from_a_process(&lock);
    let mut log = Vec::new();
    w.sweep(5, &json!({"log": "swept"}), false, &mut log);
    assert_eq!(
        log,
        vec!["WARN: could not take the lock of #5, so nothing of it was removed"]
    );
    drop(stdin);
    holder.wait().unwrap();
}
