//! The one lock over the record's word, [`LIVE_CALLS`], for the laws of
//! this binary. Under plain `cargo test` every test is a thread of one
//! process, and the word is the process's: a law that sets it would see
//! the lines of another test's mount or served calls in its record, and
//! two such laws would write into each other's.
//!
//! A law that sets the word holds the lock alone for its whole run
//! ([`set`]); its own thread reads through the mark it carries. Every
//! other reader holds a share of it ([`reading`]): the mount's read of
//! the record, and each law that serves connections, for as long as its
//! connections may start. Shares never wait on shares, only on a law
//! that sets, so a share taken inside another never waits on itself. A
//! poisoned lock is taken as it stands, on both sides.

use std::cell::Cell;
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use tehas_adapter_api::record::LIVE_CALLS;

/// Who holds the lock: a law that sets the word, or this many shares.
struct Held {
    setting: bool,
    shares: usize,
}

static HELD: Mutex<Held> = Mutex::new(Held {
    setting: false,
    shares: 0,
});

/// Told whenever the lock is given back.
static FREED: Condvar = Condvar::new();

thread_local! {
    /// Set on the thread of the law that holds the lock to set the word:
    /// its own reads go through without a share, which would wait on
    /// itself.
    static SETTING: Cell<bool> = const { Cell::new(false) };
}

fn held() -> MutexGuard<'static, Held> {
    HELD.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Wait until `free` holds of the lock, and give the guard back.
fn wait_until(free: impl Fn(&Held) -> bool) -> MutexGuard<'static, Held> {
    let mut now = held();
    while !free(&now) {
        now = FREED.wait(now).unwrap_or_else(PoisonError::into_inner);
    }
    now
}

/// A share of the lock: no law sets the word while it is held.
#[must_use = "the share ends when it is dropped"]
pub(super) struct Reading {
    counted: bool,
}

/// Take a share, waiting out a law that sets the word. On the thread of
/// that law it takes nothing.
pub(super) fn reading() -> Reading {
    if SETTING.with(Cell::get) {
        return Reading { counted: false };
    }
    wait_until(|h| !h.setting).shares += 1;
    Reading { counted: true }
}

impl Drop for Reading {
    fn drop(&mut self) {
        if self.counted {
            held().shares -= 1;
            FREED.notify_all();
        }
    }
}

/// The word set by one law, the lock held alone until it is dropped.
#[must_use = "the word is put back when it is dropped"]
pub(super) struct Setting {
    before: Option<OsString>,
}

/// Hold the lock alone, then set the word to `record`, or take it out
/// for `None`. Dropped, also on a panic, the guard puts the word back as
/// it was and gives the lock back.
pub(super) fn set(record: Option<&Path>) -> Setting {
    wait_until(|h| !h.setting && h.shares == 0).setting = true;
    SETTING.with(|s| s.set(true));
    let before = std::env::var_os(LIVE_CALLS);
    match record {
        Some(path) => std::env::set_var(LIVE_CALLS, path),
        None => std::env::remove_var(LIVE_CALLS),
    }
    Setting { before }
}

impl Drop for Setting {
    fn drop(&mut self) {
        match self.before.take() {
            Some(word) => std::env::set_var(LIVE_CALLS, word),
            None => std::env::remove_var(LIVE_CALLS),
        }
        SETTING.with(|s| s.set(false));
        held().setting = false;
        FREED.notify_all();
    }
}
