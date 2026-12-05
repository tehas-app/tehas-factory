//! The give-back of the lock sweep-locks removes, tested where the lock
//! is owned: `remove_held` stays private to `upkeep`.

use super::remove_held;
use crate::verbs_tests::{home, NOW};
use std::fs::{self, File};
use std::path::Path;
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use tehas_core::home::Home;

const DAY: i64 = 86_400;

fn aged(p: &Path, at: i64) {
    use std::time::{Duration, UNIX_EPOCH};
    let f = File::options().write(true).open(p).unwrap();
    f.set_modified(UNIX_EPOCH + Duration::from_secs(at as u64))
        .unwrap();
}

/// A lock that sweep-locks removes gives the flock back by unlocking, not
/// by the close alone: a child another thread forked while the lock was
/// taken holds its copy of the fd until its exec, and close-only code
/// leaves that gone lock held until then. The removal holds the lock for
/// microseconds and one fork of this process costs a millisecond, so a
/// round catches a fork inside that window about one time in twelve.
/// The rounds are many so a run on the code before the `Held` misses
/// them all at no realistic probability: runs measure two to three
/// hundred refusals of the 3000 rounds. The spawners start children
/// without waiting for them, so forks come as thick as this process can
/// fork them.
#[test]
fn a_removed_lock_gives_the_flock_back_by_unlocking() {
    let home = home("sweep-unlock");
    let locks = Home::new(home.path()).cycles_dir();
    fs::create_dir_all(&locks).unwrap();
    let lock = Home::new(home.path()).cycle_note(9, "lock");
    let stop = Arc::new(AtomicBool::new(false));
    let spawners: Vec<_> = (0..16)
        .map(|_| {
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                // spawn, not status: no waiting, so forks come thick. The
                // list keeps the zombies bounded, waiting an old one that
                // has long since run its `true`, and the children left on
                // it at stop are waited too: dropping a `Child` leaves the
                // zombie until the test binary exits.
                let mut kids: Vec<Child> = Vec::new();
                while !stop.load(Ordering::Relaxed) {
                    if let Ok(kid) = std::process::Command::new("true").spawn() {
                        kids.push(kid);
                        if kids.len() > 64 {
                            let _ = kids.remove(0).wait();
                        }
                    }
                }
                for mut kid in kids {
                    let _ = kid.wait();
                }
            })
        })
        .collect();
    let mut refused = 0;
    for _ in 0..3000 {
        // An aged lock of no cycle on record is one sweep-locks removes.
        File::create(&lock).unwrap();
        aged(&lock, NOW - 40 * DAY);
        // One fd to this inode, opened before the removal: after the unlink
        // it is the only view left of the lock, and of a child's inherited
        // copy of it. A take of the name alone could not see it: the fresh
        // file under the name is another inode, never locked.
        let before = File::options().write(true).open(&lock).unwrap();
        assert!(remove_held(&lock).unwrap(), "the aged free lock was kept");
        // The gone lock holds nothing first: the fd of its inode, opened
        // before the removal, finds it unlocked. A child forked while the
        // lock was taken still holds it on the close-only code, and one
        // execs too late to reach this probe first. Probed before the
        // fresh take of the name below: the create and the lock of that
        // take let a racing child reach its exec in the meantime.
        match before.try_lock() {
            Ok(()) => {
                let _ = before.unlock();
            }
            Err(_) => refused += 1,
        }
        // And the name is free again for its next taker.
        match tehas_core::lock::Held::try_take(File::create(&lock).unwrap()) {
            Ok(held) => drop(held),
            Err(_) => refused += 1,
        }
    }
    stop.store(true, Ordering::Relaxed);
    for s in spawners {
        s.join().unwrap();
    }
    assert_eq!(refused, 0, "a dropped sweep-locks lock was still held");
}
