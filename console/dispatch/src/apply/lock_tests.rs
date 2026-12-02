//! The product locks of the apply's reap and sweep go back by unlocking, not
//! by the close alone (#3798): a thread that forked a child while the lock
//! was taken would keep it held until that child execs, and the next taker
//! reads a lock that is gone. Each test runs the poll's own action through
//! `apply()` again and again while children are being started, as
//! `core/src/lock.rs` does of a `Held`. The held-lock cases are the ones in
//! `apply_tests.rs`, which shares its world with these tests.

use super::tests::world;
use serde_json::json;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;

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

/// The reap of #5 removes while children start, and gives the lock back so
/// the next taker takes it at once.
#[test]
fn the_reap_gives_the_cycle_lock_back_by_unlocking() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let lock = Home::new(&t.w.home).cycle_note(5, Note::Lock);
    fs::File::create(&lock).unwrap();
    let reap = json!([{"reap": "tehas-work-5", "why": "test", "lock": 5}]);
    let _spawners = Spawners::start();
    let mut refused = 0;
    let mut first = Vec::new();
    for i in 0..200 {
        let a = t.apply(reap.clone());
        if i == 0 {
            first = a.log;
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

/// The sweep of #5 gives the lock back so the next taker takes it at once,
/// while children are started.
#[test]
fn the_sweep_gives_the_cycle_lock_back_by_unlocking() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let lock = Home::new(&t.w.home).cycle_note(5, Note::Lock);
    let sweep = json!([{"sweep": 5, "log": "removed", "reason": {
        "kind": "aged", "issue": 5, "days": 7
    }}]);
    let _spawners = Spawners::start();
    let mut refused = 0;
    let mut first = Vec::new();
    for i in 0..200 {
        let a = t.apply(sweep.clone());
        if i == 0 {
            first = a.log;
        }
        if !took_again(&lock) {
            refused += 1;
        }
    }
    // The sweep ran and was not refused: a refusal would leave the lock
    // never taken, and the takes above would pass without the sweep.
    assert!(
        first.iter().all(|l| !l.starts_with("ERROR")),
        "the sweep was refused: {first:?}"
    );
    assert_eq!(refused, 0, "a dropped sweep lock was still held");
}
