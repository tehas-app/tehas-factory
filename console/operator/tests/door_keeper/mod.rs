//! The keeper the door's laws stand on: a law's place, its operator's
//! directory, and the door that writes there, kept as one.
//!
//! A law's ask can end while a thread of the door still has writing to
//! do under the place: the run of an ask its asker abandoned starts its
//! directories after the asker is gone, a finished run's cleaning walks
//! them after the slot frees, and a compile that ran past the door's
//! bound stores its entry after its ask was answered. Taking the place
//! away under a writing door fails in silence, and the standing tree
//! turns a green run of the gate red. The keeper ends that: on drop it
//! waits, bounded, for the door to answer its own numbers quiet — no
//! run held, no compile in flight, no connection served — and only then
//! removes the tree. A wait that runs out fails the law with the three
//! numbers it read, and so does a tree that will not go away; either
//! way the tree goes first, so a failing law leaves as little standing
//! as it can. Unless the law is failing already. The `serve` loop's
//! own thread never ends, so the keeper waits on the door's numbers and
//! not on that thread, and hangs on nothing.

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use tehas_operator::service::Service;

pub(crate) struct Keeper {
    service: Arc<Service>,
    keep: Option<tempfile::TempDir>,
}

impl Keeper {
    /// Keep a door's place: the door is the one asked for its numbers
    /// when the place is about to go.
    pub(crate) fn new(service: Arc<Service>, keep: tempfile::TempDir) -> Keeper {
        Keeper {
            service,
            keep: Some(keep),
        }
    }

    /// Where the place stands: the operator's directories are under it.
    pub(crate) fn path(&self) -> &Path {
        self.keep
            .as_ref()
            .expect("the keeper holds its place until the law ends")
            .path()
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        let Some(keep) = self.keep.take() else {
            return;
        };
        // The door's own words that it writes no more, read while it
        // serves: the accept loop counts each connection it accepts,
        // before it hands it to a thread, so the count stands over the
        // whole of a connection, the compile's thread, the run, its
        // directories and their cleaning, until the answer has gone
        // out.
        let read = || {
            (
                self.service.running(),
                self.service.compiling(),
                self.service.served(),
            )
        };
        let quiet =
            |numbers: &(usize, usize, usize)| numbers.0 == 0 && numbers.1 == 0 && numbers.2 == 0;
        // Bounded as the laws' `wait_until`, and spaced by a sleep
        // rather than a spin: the proof is the numbers, the sleep only
        // spaces the reads. A law that abandoned a held run without
        // releasing it fails here with a word, as it must.
        let start = Instant::now();
        let mut numbers = read();
        while !quiet(&numbers) && start.elapsed() < Duration::from_secs(30) {
            thread::sleep(Duration::from_millis(1));
            numbers = read();
        }
        let path = keep.path().to_path_buf();
        // The tree goes first, whatever the wait read: a law that
        // fails here leaves as little standing as it can.
        let removal = keep.close();
        if std::thread::panicking() {
            return;
        }
        if !quiet(&numbers) {
            panic!(
                "the door did not go quiet at {path:?} within its bound: running {}, compiling {}, served {}; left standing: {:?}",
                numbers.0,
                numbers.1,
                numbers.2,
                standing(&path)
            );
        }
        if let Err(e) = removal {
            panic!(
                "the door's place at {path:?} did not go away: {e}; left standing: {:?}",
                standing(&path)
            );
        }
    }
}

/// The entries standing under `path`, to a bound, for the keeper's
/// failure word.
fn standing(path: &Path) -> Vec<String> {
    let mut left = Vec::new();
    let mut dirs = vec![path.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let at = entry.path();
            if at.is_dir() {
                dirs.push(at.clone());
            }
            left.push(
                at.strip_prefix(path)
                    .unwrap_or(at.as_path())
                    .display()
                    .to_string(),
            );
            if left.len() >= 50 {
                return left;
            }
        }
    }
    left
}
