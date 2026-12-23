//! The operator's compile cache for component asks (spec part 1, the
//! start-up caches and H5): Cranelift compiles each component ahead of
//! time, and the operator keeps the result, so the second ask of one
//! component deserializes in milliseconds instead of compiling for
//! seconds again. An entry stands under the key of its bytes' sha256
//! and the engine's precompile compatibility hash, in the operator's own
//! directory, which no plugin path reaches and no plugin can write.
//!
//! H5, the reason this is the one place `Component::deserialize` may
//! stand: deserializing precompiled bytes can run arbitrary code, so
//! what is deserialized here is only ever a file this module itself
//! wrote, from bytes that passed the door's audit, with this operator's
//! own engine — and only when the ask's record vouches for it. A
//! `.cwasm` from a plugin is never read: a dist module is refused at
//! vetting (part 3), and the cache's directory is the operator's own,
//! standing at 0700 under its data. The directory alone is not the
//! check: the operator's unit gives its user write there and keeps the
//! program read-only, so a hand with code execution as the operator's
//! user can plant a file in the cache without touching the program.
//! The record is the check: when this module stores an entry its ask
//! answers with the entry's name and its bytes' sha256, core keeps the
//! record where the operator's user cannot write, and every later ask
//! of those bytes carries the records it holds for them — every name
//! under their hash. This module deserializes only the one whose name
//! carries its own engine's compatibility tag; an entry is deserialized
//! only when its bytes match the record it carries; a mismatch, no
//! name of this engine among those carried, or an entry standing with
//! no record at all, is deleted and the ask is answered the way
//! it was before the cache: compiled afresh from the audited bytes,
//! which the operator only reads, and rewritten. One name of no record
//! is kept (J2): the entry of a compile that outlived its ask, still
//! on this module's own list of entries stored and not yet reported.
//! The ask that takes its word deletes nothing and compiles nothing;
//! it is answered busy, and the entry stands for the ask that comes
//! with the record.
//!
//! The caps on compiles in flight ([`COMPILES_PER_SHA_MAX`],
//! [`COMPILES_PER_PLUGIN_MAX`], [`COMPILES_ALL_MAX`]) keep one plugin
//! from holding the cache: at most one compile of one component's
//! bytes, one of one plugin's, and two in all. A component that
//! `Component::new` refuses is remembered by the sha256 of its bytes
//! with the words of the refusal ([`FAILED_MAX`], [`FAILED_WORDS_MAX`]):
//! the next ask of those bytes answers the same failure at once, takes
//! no place and compiles nothing, so two plugins of failing components
//! cannot keep every other plugin waiting on busy places. A busy
//! answer, a timeout past the door's patience and a cache that could
//! not store are no failures: only a compile that ran and was refused
//! stands in the memory, and a compile that failed after its ask had
//! timed out stands there the same.
//!
//! Entries are written atomically, a temp file renamed into place, and
//! the cache as a whole is held to [`CACHE_MAX`] bytes: the oldest
//! entries go first when the newest would pass it. One entry is read
//! only within [`ENTRY_READ_MAX`], a bound tied to the largest
//! component the setting admits rather than to the whole cache: a
//! planted file of a wilder claim is refused at the size it claims
//! before a byte of it is laid out.
//!
//! Every open of this module is made by handle from the cache
//! directory's own descriptor, the way the `fs` port and the run
//! directories do (`files.rs`, `rundirs.rs`): the directory is opened
//! with `O_NOFOLLOW` and judged, on its own fd, to be the operator's
//! own — its user's, at exactly 0700 — before one byte of it is read or
//! written; a directory standing otherwise is refused outright, never
//! repaired, and its asks are answered by a compile with the refusal
//! logged once. Entries are opened with `O_NOFOLLOW` and judged regular
//! files on the handle that was opened, so a link planted in the cache
//! is never followed, and a temp file is made with `O_CREAT` and
//! `O_EXCL`, so no planted name is ever written through.

use std::collections::BTreeMap;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
#[cfg(any(test, feature = "testing"))]
use std::sync::{Arc, Condvar};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use rustix::fs::{self as rfs, AtFlags, Dir, FileType, Mode, OFlags};
use rustix::process::geteuid;
use tehas_core::plugin::door;
use tehas_core::sum::sha256_hex;
use wasmtime::component::Component;
use wasmtime::Engine;

/// The most bytes the cache may hold in all its entries together: a JS
/// component's `.cwasm` is about 43 MB, so this is room for a score of
/// plugin versions before the oldest starts going.
pub const CACHE_MAX: u64 = 1 << 30;

/// The most bytes one entry file may claim to be before it is read:
/// the whole cache's [`CACHE_MAX`] is no bound to read a single file
/// by, and an ask's deserialize road takes no place, so concurrent
/// asks of planted files used to be able to lay out a gigabyte each
/// in an operator capped at `MemoryMax=2G` by its unit. The bound is
/// tied to what an honest entry can be: a component is at most
/// [`door::COMPONENT_MAX_MAX`] bytes (the greatest
/// `TEHAS_PLUGIN_COMPONENT_MAX` the setting admits, 64 MiB), and a
/// precompile of one is a small multiple of its size — four times is
/// the headroom, said plainly so a wider claim is rubbish and is
/// judged at the size it claims before a byte of it is read.
pub const ENTRY_READ_MAX: u64 = 4 * (door::COMPONENT_MAX_MAX as u64);

/// The most compiles this cache may have in flight for one component's
/// bytes. A compile outliving its ask cannot be interrupted (wasmtime
/// gives no way), and an ask that started another on the same bytes
/// every poll would stack Cranelift's working sets one per poll, to
/// the operator's memory and every plugin's runs with it. So an ask
/// whose bytes are already compiling starts no second compile: it is
/// answered busy at once, as a run whose place is taken, the gate
/// holds, and the poll asks again next time.
pub(crate) const COMPILES_PER_SHA_MAX: usize = 1;

/// The most compiles this cache may have in flight in all, across
/// components: room for two plugins to come up at once, and the bound
/// on what any number of slow components can hold in the operator's
/// memory at one moment. Past it a fresh compile is refused the same
/// busy way, and the operator that is compiling keeps its runs.
pub(crate) const COMPILES_ALL_MAX: usize = 2;

/// The most compiles this cache may have in flight for one plugin
/// name: one. A plugin whose component is still compiling — an ask that
/// timed out at the door leaves its compile running, and the next poll
/// asks of the same plugin — starts no second compile of other bytes
/// while the first stands: the ask is answered busy the same way, and
/// the plugin's compiles never hold more than one of the
/// [`COMPILES_ALL_MAX`] places. Otherwise two plugins of crafted slow
/// components could hold every other plugin off the cache with asks of
/// their own, one after the other.
pub(crate) const COMPILES_PER_PLUGIN_MAX: usize = 1;

/// The most late entries this cache may remember as stored and not yet
/// reported: one per abandoned compile, and a bound on what the
/// operator remembers of its own entries when core never asks of those
/// bytes again.
const LATE_MAX: usize = 32;

/// The most failed compiles this cache may remember, keyed by the
/// sha256 of the component bytes, with the words of the refusal. A
/// component `Component::new` refuses for what its own bytes hold will
/// refuse again: without the memory the next ask of those bytes
/// compiles them again, every poll, and two such plugins can keep
/// every other plugin waiting on busy places. Only such refusals stand
/// here ([`belongs_to_the_bytes`]). The bound is [`LATE_MAX`]'s shape:
/// the memory holds one word per refused component, and a bound on
/// what the operator remembers when core keeps asking of the same
/// bytes; a full one loses the entry remembered first.
const FAILED_MAX: usize = 32;

/// The most bytes of the refusal this cache keeps for one failed
/// compile, and the same bound the rows of `crate::module` keep for
/// one refused module of a run: wasmtime's words over a planted
/// component can be long, and what the answer carries is the head of
/// them. A word past the bound is cut at a character boundary, never
/// inside a character.
pub(crate) const FAILED_WORDS_MAX: usize = 4096;

/// The head of `why` within [`FAILED_WORDS_MAX`], cut at a character
/// boundary: the words a refusal memory keeps.
pub(crate) fn cut_words(why: &str) -> String {
    let mut cut = why.len().min(FAILED_WORDS_MAX);
    while !why.is_char_boundary(cut) {
        cut -= 1;
    }
    why[..cut].to_string()
}

/// The cache of one operator: the directory it stands in under the
/// operator's own data and the tag of the engine's precompile
/// compatibility. What a law reads or sets of it stands in
/// [`CacheLawCounters`], which only the laws build: the counts of
/// compiles, the slow-compile wait and the hold on them.
pub(crate) struct Cache {
    dir: PathBuf,
    compat: String,
    bound: u64,
    made: AtomicU64,
    /// The counters of the laws, one cell of each: the cache writes the
    /// two counts and reads nothing, and the wait is the laws' stand-in
    /// for a slow machine. With the feature off the cells are gone and
    /// the notes below are nothing.
    #[cfg(any(test, feature = "testing"))]
    laws: CacheLawCounters,
    /// Compiles now in flight, counted by the sha256 of the component
    /// bytes and by the plugin name of the ask that started them. One
    /// per sha, one per plugin, at most [`COMPILES_ALL_MAX`] in all: an
    /// ask whose bytes are already compiling, or whose plugin already
    /// has a compile standing, is answered busy and starts nothing.
    compiling: Mutex<Compiling>,
    /// Compiles `Component::new` refused, where the refusal belonged
    /// to the bytes: component sha256 → the words the ask answers with
    /// and the number that says when they were remembered. The next
    /// ask of those bytes answers the same failure at once, takes no
    /// place and compiles nothing. Busy answers, timeouts, a cache
    /// that could not store and a shortage of the host are no
    /// failures: only a compile that ran and was refused by its own
    /// bytes stands here.
    failed: Mutex<BTreeMap<String, (String, u64)>>,
    /// The count `note_failed` marks its entries with, so a full
    /// memory can lose the first remembered and not the first hash.
    failed_seq: AtomicU64,
    /// Entries a compile stored after its ask was answered, not yet
    /// reported: component sha256 → the entry. The next ask of those
    /// bytes reports its entry with the door's word, as the compile
    /// would have done had its asker still been reading, and core
    /// binds it to that ask's bytes as it binds every report (G2).
    late: Mutex<BTreeMap<String, door::CacheEntry>>,
}

/// What the laws read of one cache: the compiles it has run and the
/// compiles it has begun, refused ones among them, and the whole
/// nanoseconds it waits before each fresh compile (the stand-in for a
/// slow machine), and the hold that keeps every fresh compile waiting
/// until a law lets it go. No door of an instance sets the wait, holds a
/// compile or reads a count; the laws of the cold compile and of the
/// failure memory do.
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
struct CacheLawCounters {
    compiled: AtomicUsize,
    tried: AtomicUsize,
    delay: AtomicU64,
    hold: Arc<Hold>,
}

/// The longest a compile waits under a hold, so that a law that hangs
/// leaves no thread waiting for ever.
#[cfg(any(test, feature = "testing"))]
const HOLD_MAX: Duration = Duration::from_secs(30);

/// The hold on the fresh compiles of one cache.
#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
struct Hold {
    state: Mutex<HoldState>,
    changed: Condvar,
}

#[cfg(any(test, feature = "testing"))]
#[derive(Default)]
struct HoldState {
    /// Whether the compiles are held now.
    held: bool,
    /// Whether one waited [`HOLD_MAX`] out under this hold and went on.
    ran_out: bool,
}

/// The law's hold on every fresh compile of one door's cache: they wait
/// until it is dropped. No door of an instance has one.
#[cfg(any(test, feature = "testing"))]
pub struct CompileHold(Arc<Hold>);

#[cfg(any(test, feature = "testing"))]
impl CompileHold {
    /// Whether no compile has gone on under this hold. A law asserts it
    /// after what it read, or it may have read a door whose compile had
    /// ended.
    pub fn stands(&self) -> bool {
        !self
            .0
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ran_out
    }
}

#[cfg(any(test, feature = "testing"))]
impl Drop for CompileHold {
    fn drop(&mut self) {
        self.0
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .held = false;
        self.0.changed.notify_all();
    }
}

impl Cache {
    /// The cache of one operator, beside its directory `op`, for the
    /// engine components are compiled with. The directory is made on the
    /// first store, not here: an operator that runs no component ask
    /// writes nothing.
    pub(crate) fn new(engine: &Engine, op: &Path) -> Cache {
        Cache::bound_to(engine, op, CACHE_MAX)
    }

    /// The cache with its whole byte bound named, for the law that
    /// stands a small one and watches the oldest entries go.
    fn bound_to(engine: &Engine, op: &Path, bound: u64) -> Cache {
        // The engine's own words on what it can deserialize: its
        // version, its config and the host's cpu. Bytes compiled by an
        // engine that says otherwise are no entries of this cache. The
        // tag is sixteen hex of a sha256 over those words: the hash the
        // standard library happens to ship today is no key to keep, and
        // a name the operator's user can never make to match another
        // engine's entry is the point of it.
        let mut words = Vec::new();
        engine
            .precompile_compatibility_hash()
            .hash(&mut HashWriter(&mut words));
        Cache {
            dir: op.join("cache"),
            compat: sha256_hex(&words)[..16].to_string(),
            bound,
            made: AtomicU64::new(0),
            #[cfg(any(test, feature = "testing"))]
            laws: CacheLawCounters::default(),
            compiling: Mutex::new(Compiling::default()),
            failed: Mutex::new(BTreeMap::new()),
            failed_seq: AtomicU64::new(0),
            late: Mutex::new(BTreeMap::new()),
        }
    }

    /// The law's slow-compile stand-in: every fresh compile of this
    /// cache waits `at` first. The door of an instance never sets it.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn set_delay(&self, at: Duration) {
        self.laws
            .delay
            .store(at.as_nanos() as u64, Ordering::Relaxed);
    }

    /// Holds every fresh compile of this cache until the returned
    /// [`CompileHold`] is dropped. One hold stands at a time.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn hold(&self) -> CompileHold {
        let hold = self.laws.hold.clone();
        let mut state = hold.state.lock().unwrap_or_else(PoisonError::into_inner);
        assert!(!state.held, "a second hold on the compiles of one door");
        *state = HoldState {
            held: true,
            ran_out: false,
        };
        drop(state);
        CompileHold(hold)
    }

    /// A fresh compile of these bytes has run well: the count a law
    /// reads to see whether an ask deserialized or compiled.
    fn note_compiled(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.compiled.fetch_add(1, Ordering::Relaxed);
    }

    /// A fresh compile has been asked of `Component::new`, refused
    /// ones among them.
    fn note_tried(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.laws.tried.fetch_add(1, Ordering::Relaxed);
    }

    /// The law's stand-in for a slow machine, before the compile
    /// proper: a door of an instance carries no delay, and sleeps
    /// nothing — with the feature off, nothing to wait on either.
    fn stand_in(&self) {
        #[cfg(any(test, feature = "testing"))]
        {
            let wait = self.laws.delay.load(Ordering::Relaxed);
            if wait > 0 {
                std::thread::sleep(Duration::from_nanos(wait));
            }
            let hold = &self.laws.hold;
            let state = hold.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (mut state, waited) = hold
                .changed
                .wait_timeout_while(state, HOLD_MAX, |s| s.held)
                .unwrap_or_else(PoisonError::into_inner);
            if waited.timed_out() {
                state.ran_out = true;
            }
        }
    }

    /// How many components this cache has compiled, not deserialized.
    /// A law drives one component twice and reads this once between the
    /// asks to see the second one went the fast way.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn compiled(&self) -> usize {
        self.laws.compiled.load(Ordering::Relaxed)
    }

    /// How many compiles stand in flight now, held or abandoned: the
    /// number the laws of the compile caps read.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn compiling(&self) -> usize {
        self.compiling
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .by_sha
            .values()
            .sum()
    }

    /// How many compiles this cache has begun: every call of
    /// `Component::new`, refused ones among them. A law drives one
    /// component twice and reads this between the asks to see a failed
    /// component compiled once and its memory answered the second ask.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn tried(&self) -> usize {
        self.laws.tried.load(Ordering::Relaxed)
    }

    /// How many failed compiles this cache remembers: the number the
    /// law of the failure memory's bound reads.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn failed_len(&self) -> usize {
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// The bytes of refusal words this cache keeps, all entries
    /// together: the number the law of the words' bound reads.
    #[cfg(test)]
    pub(crate) fn failed_held(&self) -> usize {
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(|(words, _)| words.len())
            .sum()
    }

    /// Take the place of one compile of these bytes for this plugin:
    /// None when a compile of them already stands in flight, the
    /// plugin already has a compile standing, or the whole set is full
    /// (the caps of [`COMPILES_PER_SHA_MAX`],
    /// [`COMPILES_PER_PLUGIN_MAX`] and [`COMPILES_ALL_MAX`]). The place
    /// frees with the [`Place`], so with the compile that holds it,
    /// whichever way it ended.
    fn take_compile(&self, plugin: &str, bytes: &[u8]) -> Option<Place<'_>> {
        let key = sha256_hex(bytes);
        let mut compiling = self
            .compiling
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if compiling.by_sha.get(&key).copied().unwrap_or(0) >= COMPILES_PER_SHA_MAX
            || (!compiling.by_sha.contains_key(&key) && compiling.by_sha.len() >= COMPILES_ALL_MAX)
            || compiling.by_plugin.get(plugin).copied().unwrap_or(0) >= COMPILES_PER_PLUGIN_MAX
        {
            return None;
        }
        *compiling.by_sha.entry(key.clone()).or_insert(0) += 1;
        *compiling.by_plugin.entry(plugin.to_string()).or_insert(0) += 1;
        Some(Place {
            cache: self,
            key,
            plugin: plugin.to_string(),
        })
    }

    /// The remembered refusal of these bytes, if a compile of them
    /// failed and the word stands: the ask answers it at once, takes no
    /// place and compiles nothing.
    fn failed_word(&self, bytes: &[u8]) -> Option<String> {
        self.failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&sha256_hex(bytes))
            .map(|(words, _)| words.clone())
    }

    /// Remember that `Component::new` refused these bytes, with the
    /// words the ask answers with. Only a refusal that belongs to the
    /// bytes stands here (the caller judges with
    /// [`belongs_to_the_bytes`]), and only the caller's road reaches
    /// this: Busy, a timeout and a cache that could not store are no
    /// failures. When the memory is full the entry remembered first
    /// goes, whatever its sha256: a map keyed by sha256 pops its first
    /// entry as its smallest hash, and the bytes with that hash would
    /// lose their word every time while stale ones stood. What an
    /// evicted refusal costs is one more compile of those bytes, which
    /// must still win a place under the caps and answers the same
    /// failure, so no hand can drive the fault back cheaply by
    /// crowding the memory out.
    fn note_failed(&self, bytes: &[u8], why: &str) {
        let key = sha256_hex(bytes);
        let at = self.failed_seq.fetch_add(1, Ordering::Relaxed);
        let mut failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        if failed.len() >= FAILED_MAX && !failed.contains_key(&key) {
            let oldest = failed
                .iter()
                .min_by_key(|(_, (_, then))| *then)
                .map(|(key, _)| key.clone());
            if let Some(oldest) = oldest {
                failed.remove(&oldest);
            }
        }
        failed.insert(key, (cut_words(why), at));
    }

    /// Remember the entry of a compile that stored after its ask was
    /// answered, for the next ask of those bytes to report. The list
    /// is the operator's own memory of its own entries: a full one
    /// loses the entry whose sha256 sorts first, never a record core
    /// holds. (The order of a sha256 means nothing; what goes is no
    /// one's word of price, and every entry here is the operator's
    /// own note of a file it still keeps.)
    pub(crate) fn note_late(&self, bytes: &[u8], entry: &door::CacheEntry) {
        let key = sha256_hex(bytes);
        let mut late = self.late.lock().unwrap_or_else(PoisonError::into_inner);
        if late.len() >= LATE_MAX && !late.contains_key(&key) {
            late.pop_first();
        }
        late.insert(key, entry.clone());
    }

    /// The entry a late compile stored for these bytes, if one stands
    /// unreported: taken out of the list, for the asker to be told.
    pub(crate) fn take_late(&self, bytes: &[u8]) -> Option<door::CacheEntry> {
        self.late
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&sha256_hex(bytes))
    }

    /// How many entries stand stored and not yet reported: the number
    /// the law of the late list reads to see a word has landed before
    /// the ask that is to carry it is sent.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn late_len(&self) -> usize {
        self.late
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// The component of these audited bytes: the cached compile when the
    /// cache holds it, its bytes match a record the ask carries, and it
    /// deserializes; a fresh compile otherwise, kept for the next ask of
    /// the same bytes. `bytes` are the ask's component, which the caller
    /// has audited; they are the only bytes ever compiled or deserialized
    /// here. `records` is what core keeps of the entry (H5): every name
    /// the record holds for these bytes. Only the record whose name is
    /// this engine's own — the compatibility tag is part of the name —
    /// can vouch here, and none matching, or bytes that do not match it,
    /// and the entry is deleted and the bytes compiled afresh. `late` is
    /// the entry of an abandoned compile of these very bytes that this
    /// operator stored and has not yet reported (its take from the late
    /// list, given to the asker as the door's word): when no carried
    /// record vouches and the late entry names this engine's own file,
    /// the entry is neither deleted nor compiled again — the ask is
    /// answered [`Compile::Busy`] and the entry stands for the ask that
    /// comes with the record (J2). When this call stores a new entry it
    /// answers with its record, so the ask can carry it to core: the
    /// second half of the pair. A compile answers [`Compile::Busy`]
    /// when these bytes are already compiling, this plugin already has
    /// a compile standing, or the whole set of compiles is full (H2):
    /// the ask is answered as one whose place is taken, and the poll
    /// asks again next time. A compile of these bytes that
    /// `Component::new` refused before, for what the bytes themselves
    /// hold, answers [`Compile::Failed`] with the same words at once,
    /// taking no place and compiling nothing; a failure of a host
    /// shortage or of no named kind is not remembered, and its bytes
    /// compile again.
    /// `plugin` is the ask's plugin name, the key of the one-compile
    /// per plugin cap; it holds nothing but a name.
    pub(crate) fn component(
        &self,
        engine: &Engine,
        plugin: &str,
        bytes: &[u8],
        records: &[door::CacheEntry],
        late: Option<&door::CacheEntry>,
    ) -> Result<(Component, Option<door::CacheEntry>), Compile> {
        let name = self.name(bytes);
        // Every carried name is judged, and only this engine's own tag
        // answers (H4): after a rebuild the old tag's record stands
        // beside the new one's in core's file, and a stale name is no
        // record of this entry — the ask compiles, as it would with no
        // record at all.
        let vouched = records
            .iter()
            .find(|r| r.name == name && door::entry_shape(&r.name) && door::sha_shape(&r.sha256));
        if let Some(record) = vouched {
            if let Some(component) = self.read(engine, &name, &record.sha256) {
                return Ok((component, None));
            }
        } else if late.is_some_and(|l| {
            l.name == name && door::entry_shape(&l.name) && door::sha_shape(&l.sha256)
        }) {
            // The entry of a compile that outlived its ask, stored here
            // and not yet reported: core has not heard of it yet, so
            // this ask carries no record of it, and the road below
            // would delete it and start a second over-bound compile of
            // bytes whose compile its asker is already being told
            // about. It goes neither way (J2): the word naming it has
            // just gone to this asker, core keeps the record from that
            // word, and this ask is answered busy the way a taken place
            // is — the gate holds, fails closed, asks again next poll,
            // and the ask after carries the record and deserializes.
            // No place is taken, nothing is deleted, and the entry
            // stands for that ask.
            return Err(Compile::Busy);
        } else {
            // An entry with no record is no entry of this cache, whatever
            // its name says: it goes, and the bytes are compiled afresh
            // (H5). The name is derived from the audited bytes and the
            // engine, so only this module's own store writes it; a file
            // standing under it that core does not vouch for is a plant
            // or an orphan, and is never deserialized.
            self.drop(&name);
        }
        // A compile of these bytes that `Component::new` refused
        // before, for what the bytes themselves hold, answers the
        // same failure at once: no place is taken, nothing is
        // compiled, and no Cranelift working set is ever laid out for
        // bytes that refuse. The word stands in this process only: a
        // new operator starts empty, and a new pin carries new bytes.
        if let Some(why) = self.failed_word(bytes) {
            return Err(Compile::Failed(why));
        }
        // The compile's place in the caps (H2): the deserializing road
        // above needs none and never waits on a compile of its own
        // bytes; the compile road takes its place here and frees it
        // when it ends, however far past its ask's bound it runs.
        let _place = self.take_compile(plugin, bytes).ok_or(Compile::Busy)?;
        self.stand_in();
        self.note_tried();
        let component = Component::new(engine, bytes).map_err(|e| {
            let why = format!("the plugin's gate component does not compile: {e}");
            // Remembered where the compile ran, not where its ask
            // still stands: a compile that failed after its ask timed
            // out is remembered too, and the next ask of these bytes
            // is answered from the word without a place or a compile.
            // Only a refusal of the bytes stands: a shortage of the
            // host passes, and the next ask must compile again; a
            // refusal of no named kind is unclear, and unclear goes
            // unremembered too.
            if belongs_to_the_bytes(&e) {
                self.note_failed(bytes, &why);
            }
            Compile::Failed(why)
        })?;
        self.note_compiled();
        // The cache never stops an ask: what cannot be kept is simply
        // not kept, and the next ask of these bytes compiles again.
        if let Ok(cwasm) = component.serialize() {
            let entry = door::CacheEntry {
                name: name.clone(),
                sha256: sha256_hex(&cwasm),
            };
            if self.store(&name, &cwasm) {
                return Ok((component, Some(entry)));
            }
        }
        Ok((component, None))
    }

    /// The cache's own directory, opened by handle and judged before
    /// it is used at all (H5): the open refuses a link at the last
    /// part, and the fd itself must say the operator's own user's
    /// directory at exactly 0700, so no other hand writes in it and no
    /// account other than the operator's planted what stands in it. A
    /// standing directory of another mode or owner is refused, never
    /// repaired: its asks are answered by a compile and nothing is
    /// kept. A directory made here is made 0700 by this call itself.
    /// With `make`, a directory not on the disk yet is made whole
    /// first, the operator's own tree under a path the operator chose.
    fn open_dir(&self, make: bool) -> Option<OwnedFd> {
        const DIR_FLAGS: OFlags = OFlags::empty()
            .union(OFlags::RDONLY)
            .union(OFlags::DIRECTORY)
            .union(OFlags::NOFOLLOW)
            .union(OFlags::NONBLOCK)
            .union(OFlags::CLOEXEC);
        let dir = match rfs::openat(rfs::CWD, &self.dir, DIR_FLAGS, Mode::empty()) {
            Ok(dir) => dir,
            Err(rustix::io::Errno::NOENT) if make => {
                if fs::create_dir_all(&self.dir).is_err() {
                    return None;
                }
                let dir = rfs::openat(rfs::CWD, &self.dir, DIR_FLAGS, Mode::empty()).ok()?;
                // The open's own mode, whatever the umask: a directory
                // made here is 0700 from its first moment.
                rfs::fchmod(&dir, Mode::from_bits_retain(0o700)).ok()?;
                dir
            }
            Err(_) => return None,
        };
        let stat = rfs::fstat(&dir).ok()?;
        if stat.st_uid != geteuid().as_raw() || stat.st_mode & 0o7777 != 0o700 {
            refuse_once(&format!(
                "the cache directory at {:?} is not the operator's own directory of mode 0700",
                self.dir
            ));
            return None;
        }
        Some(dir)
    }

    /// Take an entry away: a file that no record vouches for, or whose
    /// bytes do not match the record, or that does not deserialize. The
    /// fresh compile below the ask rewrites it whole. Taken by handle
    /// from the opened directory, so a swapped-in link at the name
    /// goes with the name and not with what it points at.
    fn drop(&self, name: &str) {
        if let Some(dir) = self.open_dir(false) {
            let _ = rfs::unlinkat(&dir, name, AtFlags::empty());
        }
    }

    /// The entry's name: the sha256 of the audited bytes and the
    /// engine's compatibility tag, so different bytes, a different
    /// wasmtime, or a differently configured engine each miss the cache
    /// and compile their own entry.
    fn name(&self, bytes: &[u8]) -> String {
        format!("{}-{}.cwasm", sha256_hex(bytes), self.compat)
    }

    /// The entry, deserialized; None when it is not there, does not
    /// read, does not match `expect`, or does not deserialize. A file
    /// that fails is taken away, so the caller's fresh compile rewrites
    /// it clean.
    fn read(&self, engine: &Engine, name: &str, expect: &str) -> Option<Component> {
        let dir = self.open_dir(false)?;
        // Opened by handle from the judged directory, the link never
        // followed, and judged a regular file on the handle itself: a
        // link, a fifo or a directory planted under the entry's name
        // answers no entry, and the read never leaves the cache.
        let open = OFlags::RDONLY
            .union(OFlags::NOFOLLOW)
            .union(OFlags::NONBLOCK)
            .union(OFlags::NOCTTY)
            .union(OFlags::CLOEXEC);
        let handle = rfs::openat(&dir, name, open, Mode::empty()).ok()?;
        let stat = rfs::fstat(&handle).ok()?;
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            return None;
        }
        // A file is judged at the size it claims before a byte of it is
        // read, at the entry's own bound ([`ENTRY_READ_MAX`], tied to
        // the largest component the setting admits): no honest entry
        // of a cache this operator keeps is wider, and nothing
        // standing here is trusted. A sparse plant or a file that
        // swells after this moment costs the reader the bound at most,
        // never the claim, and concurrent asks of planted files cannot
        // stack past a multiple of it; either way the sha check falls
        // on it and it goes.
        if stat.st_size as u64 > ENTRY_READ_MAX {
            let _ = rfs::unlinkat(&dir, name, AtFlags::empty());
            return None;
        }
        let mut bytes = Vec::new();
        if fs::File::from(handle)
            .take(ENTRY_READ_MAX + 1)
            .read_to_end(&mut bytes)
            .is_err()
            || bytes.len() as u64 > ENTRY_READ_MAX
        {
            let _ = rfs::unlinkat(&dir, name, AtFlags::empty());
            return None;
        }
        // The check before the one unsafe of deserialization (H5): these
        // bytes are only ever deserialized when they are the bytes core
        // recorded under this entry's name, when this cache stored it.
        // The record stands where the operator's user cannot write and
        // is handed back read-only with each ask, so a hand that can
        // write this directory cannot answer for a file it plants: it
        // fails here, is deleted, and the audited bytes are compiled
        // afresh. wasmtime's own header and ELF checks catch what
        // corruption leaves past a match, but a match is what lets the
        // bytes reach it at all.
        if sha256_hex(&bytes) != expect {
            let _ = rfs::unlinkat(&dir, name, AtFlags::empty());
            return None;
        }
        match unsafe { Component::deserialize(engine, &bytes) } {
            Ok(component) => Some(component),
            Err(_) => {
                let _ = rfs::unlinkat(&dir, name, AtFlags::empty());
                None
            }
        }
    }

    /// The entry, written atomically: a temp file of this cache's own,
    /// renamed into place, then the whole held to [`CACHE_MAX`]. True
    /// when the entry stands: the ask that stored it may report it.
    fn store(&self, name: &str, cwasm: &[u8]) -> bool {
        let Some(dir) = self.open_dir(true) else {
            return false;
        };
        let temp = format!(
            ".new-{}-{}",
            std::process::id(),
            self.made.fetch_add(1, Ordering::Relaxed)
        );
        // Made new by handle under the judged directory, never through
        // a planted name: `O_EXCL` refuses what stands there already
        // and `O_NOFOLLOW` refuses a link, so this open writes only
        // bytes of a file it made itself, at the mode it gave.
        let create = OFlags::WRONLY
            .union(OFlags::CREATE)
            .union(OFlags::EXCL)
            .union(OFlags::NOFOLLOW)
            .union(OFlags::NONBLOCK)
            .union(OFlags::NOCTTY)
            .union(OFlags::CLOEXEC);
        let opened = match rfs::openat(&dir, &temp, create, Mode::from_bits_retain(0o600)) {
            Ok(opened) => opened,
            Err(_) => return false,
        };
        let mut file = fs::File::from(opened);
        if file
            .write_all(cwasm)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = rfs::unlinkat(&dir, &temp, AtFlags::empty());
            return false;
        }
        drop(file);
        if rfs::renameat(&dir, temp.as_str(), &dir, name).is_err() {
            let _ = rfs::unlinkat(&dir, &temp, AtFlags::empty());
            return false;
        }
        self.evict(&dir, name);
        true
    }

    /// The cache's bound: the whole of it is held to [`CACHE_MAX`]
    /// bytes, the oldest entries going first. An entry the cache cannot
    /// take with the whole still over the bound is not kept; the cache
    /// is an answer of time, never of space.
    ///
    /// Two names never go: `keep`, the entry this store just wrote —
    /// protection by name, not by mtime, so a clock step or a concurrent
    /// writer that finished later cannot make some other file the
    /// "newest" and take the running ask's own entry with it — and the
    /// `.new-*` temp of another writer still in flight. A temp older
    /// than [`TEMP_MAX_AGE`] can only be an orphan of a store that died
    /// mid-write, and goes on sight, bound or no.
    fn evict(&self, dir: &OwnedFd, keep: &str) {
        let mut entries: Vec<(Vec<u8>, u64, Duration)> = Vec::new();
        let mut total: u64 = 0;
        let now = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        let Ok(read) = Dir::read_from(dir) else {
            return;
        };
        for child in read.flatten() {
            // The kind and the size by the parent's handle, the link
            // not followed: eviction takes away entries of the cache,
            // never a name that leads out of it.
            let Ok(stat) = rfs::statat(dir, child.file_name(), AtFlags::SYMLINK_NOFOLLOW) else {
                continue;
            };
            if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
                continue;
            }
            let at = Duration::new(stat.st_mtime as u64, stat.st_mtime_nsec as u32);
            let len = stat.st_size as u64;
            let name = child.file_name().to_bytes().to_vec();
            if name.starts_with(b".new-") {
                // Another writer's in-flight temp is no entry to evict;
                // an old one is an orphan, and no live store keeps a
                // temp this stale open.
                if now.saturating_sub(at) >= TEMP_MAX_AGE {
                    let _ = rfs::unlinkat(dir, &name[..], AtFlags::empty());
                }
                total = total.saturating_add(len);
                continue;
            }
            entries.push((name, len, at));
            total = total.saturating_add(len);
        }
        if total <= self.bound {
            return;
        }
        entries.retain(|(name, _, _)| name != keep.as_bytes());
        entries.sort_by_key(|(_, _, at)| *at);
        // The oldest entries go first, the one just stored excepted: a
        // cache that evicted the component the running ask needs would
        // hurt the ask it exists to speed. An entry larger than the
        // whole bound therefore stands alone, and the cache shrinks to
        // it.
        for (name, len, _) in entries {
            if total <= self.bound {
                break;
            }
            if rfs::unlinkat(dir, &name[..], AtFlags::empty()).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }
}

/// Whether a compile's refusal belongs to the bytes: worth remembering,
/// because the same bytes will refuse again. The one reader of the
/// bytes says what a bytes' own failure says: wasmparser's reader and
/// validator, whose `BinaryReaderError` stands in the chain when the
/// bytes do not parse or do not validate. (This operator's wasmtime
/// carries no text format, so every refusal of these bytes is read by
/// that reader.) A shortage reports itself otherwise — a failed `mmap`
/// or thread spawn as a `std::io::Error`, an `mmap` of the runtime's
/// rustix calls as a `rustix::io::Errno`, a failed allocation as
/// wasmtime's typed `OutOfMemory` — and none of those belongs to the
/// bytes: the host that was short grows back, and a healthy plugin
/// must compile then. A refusal of no named kind is unclear, and the
/// safe side of unclear is not to remember: the next ask compiles
/// again, under the caps, which costs time and never a gate held shut
/// on a guess.
pub(crate) fn belongs_to_the_bytes(why: &wasmtime::Error) -> bool {
    why.chain()
        .any(|e| e.downcast_ref::<wasmparser::BinaryReaderError>().is_some())
}

/// Why a compile did not answer with a component: its place in the
/// caps was taken, or the compile itself refused the bytes. The first
/// is an ordinary moment the gate answers busy; the second is the
/// ask's own failure, said in the ask's words.
#[derive(Debug)]
pub(crate) enum Compile {
    /// These bytes are already compiling, or the whole set of compiles
    /// is full: the ask is answered as one whose place is taken, and
    /// the poll asks again on its next look.
    Busy,
    /// The compile refused these bytes, in the words the ask's failure
    /// answer carries.
    Failed(String),
}

/// The cache's in-flight set, counted by component sha256 and by the
/// plugin name of the ask that started the compile: one lock, so the
/// three caps of [`COMPILES_PER_SHA_MAX`], [`COMPILES_PER_PLUGIN_MAX`]
/// and [`COMPILES_ALL_MAX`] are judged together and a place is taken
/// under all three or none.
#[derive(Default)]
struct Compiling {
    by_sha: BTreeMap<String, usize>,
    by_plugin: BTreeMap<String, usize>,
}

/// A compile's place in the caps of [`COMPILES_PER_SHA_MAX`],
/// [`COMPILES_PER_PLUGIN_MAX`] and [`COMPILES_ALL_MAX`]: one entry of
/// the cache's in-flight set, freed when the compile ends, however it
/// ended. A compile that runs past its ask's bound holds its place the
/// whole way; an abandoned ask never lets a second compile of the same
/// bytes, or a second compile of the same plugin, start under it.
struct Place<'a> {
    cache: &'a Cache,
    key: String,
    plugin: String,
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        let mut compiling = self
            .cache
            .compiling
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(n) = compiling.by_sha.get_mut(&self.key) {
            *n -= 1;
            if *n == 0 {
                compiling.by_sha.remove(&self.key);
            }
        }
        if let Some(n) = compiling.by_plugin.get_mut(&self.plugin) {
            *n -= 1;
            if *n == 0 {
                compiling.by_plugin.remove(&self.plugin);
            }
        }
    }
}

/// How stale a `.new-*` temp must stand before eviction sweeps it as an
/// orphan: far over any store's own write, so a temp this old belongs
/// to no writer still running.
const TEMP_MAX_AGE: Duration = Duration::from_secs(180);

/// The bytes a `Hash` writes, kept whole: the engine's compatibility
/// words pass through `Hash` into these bytes, and the sha256 tags
/// them. `finish` answers nothing, because the bytes, not a 64-bit
/// fold of them, are what the tag is taken of.
struct HashWriter<'a>(&'a mut Vec<u8>);

impl Hasher for HashWriter<'_> {
    fn write(&mut self, bytes: &[u8]) {
        self.0.extend_from_slice(bytes);
    }

    fn finish(&self) -> u64 {
        0
    }
}

/// The cache's one report of a directory it would not stand to use:
/// the asks go on answering by compile, and the reason is said once,
/// not on every ask.
fn refuse_once(why: &str) {
    static REFUSED: AtomicBool = AtomicBool::new(false);
    if !REFUSED.swap(true, Ordering::Relaxed) {
        eprintln!("tehas-operator: the compile cache is not used: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Operator;
    use std::os::unix::fs::PermissionsExt;
    use std::thread;

    /// The bytes of a small component, made from its text.
    fn component(text: &str) -> Vec<u8> {
        wat::parse_str(text).expect("a component")
    }

    /// Bytes `Component::new` refuses in the reader's own words: the
    /// component header and a body cut short, so wasmparser's reader
    /// answers with its `BinaryReaderError` in every build. Text
    /// bytes are no law's fixture: they are refused by the text
    /// reader where it stands, and that reader is no part of the
    /// operator anyone ships.
    fn refused_bytes(tag: u8) -> Vec<u8> {
        let mut v = b"\0asm\x0d\0\x01\0".to_vec();
        v.extend_from_slice(&[tag, 0x40, tag]);
        v
    }

    /// The refused bytes of one round, distinct per round: the laws
    /// that fill the failure memory need one refused component each,
    /// not one text claim each.
    fn refused_round(round: usize) -> Vec<u8> {
        let mut v = b"\0asm\x0d\0\x01\0".to_vec();
        v.extend_from_slice(&round.to_le_bytes());
        v.push(0x40);
        v
    }

    fn entry_names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir.join("cache"))
            .expect("the cache's directory")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// The engine's compatibility tag is sixteen hex of a sha256 over
    /// the engine's own words, not a fold of whatever hash the standard
    /// library ships: two caches of one engine tag alike, the tag is
    /// sixteen lowercase hex deep, and they are the sha256's own first
    /// sixteen over what the engine says it can deserialize.
    #[test]
    fn the_compat_tag_is_sixteen_hex_of_a_sha256_over_the_engines_words() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let mut words = Vec::new();
        engine
            .precompile_compatibility_hash()
            .hash(&mut HashWriter(&mut words));
        assert!(!words.is_empty(), "the engine said no words to tag");
        let whole = sha256_hex(&words);
        assert_eq!(
            cache.compat,
            &whole[..16],
            "the tag is not the sha256's first sixteen over the engine's words"
        );
        assert_eq!(cache.compat.len(), 16, "the tag is not sixteen deep");
        assert!(
            cache
                .compat
                .bytes()
                .all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()),
            "the tag is not lowercase hex: {}",
            cache.compat
        );
        let again = Cache::new(engine, &keep.path().join("other"));
        assert_eq!(
            cache.compat, again.compat,
            "two caches of one engine tagged differently"
        );
    }

    /// The second ask of one component deserializes when it carries the
    /// record the first ask reported: the compile counter stands at one
    /// after both asks, and the entry that answered the second stands
    /// under the key of their sha256.
    #[test]
    fn the_second_ask_of_one_component_deserializes_and_does_not_compile() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        assert_eq!(cache.compiled(), 1, "the first ask did not compile");
        let report = report.expect("the storing ask reported its entry");
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the second ask"),
        );
        assert_eq!(cache.compiled(), 1, "the second ask compiled again");
        let name = format!("{}-{}.cwasm", sha256_hex(&bytes), cache.compat);
        assert_eq!(report.name, name, "the report named another entry");
        assert_eq!(
            entry_names(keep.path()),
            vec![name],
            "the entry does not stand under the key of its bytes"
        );
    }

    /// A cache file that has been cut or filled with rubbish never
    /// answers: the record check falls on it first, its ask is compiled
    /// afresh from the audited bytes, and the entry is rewritten whole
    /// for the asks after it.
    #[test]
    fn a_cut_or_corrupt_entry_falls_back_to_a_compile_and_is_rewritten() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        let path = keep.path().join("cache").join(cache.name(&bytes));
        // Corrupt: rubbish where the compile stood. Its sha no longer
        // matches the record, so it is dropped before deserialization.
        fs::write(&path, b"not a cwasm at all").expect("the rubbish goes in");
        let (_, fresh) = cache
            .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
            .expect("a corrupt entry still answers its ask");
        assert_eq!(cache.compiled(), 2, "the corrupt entry did not fall back");
        let report = fresh.expect("the rewrite was reported afresh");
        // Truncate: half a compile, cut where it stands.
        let whole = fs::read(&path).expect("the rewrite happened");
        fs::write(&path, &whole[..whole.len() / 2]).expect("the cut goes in");
        let (_, fresh) = cache
            .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
            .expect("a cut entry still answers its ask");
        assert_eq!(cache.compiled(), 3, "the cut entry did not fall back");
        let report = fresh.expect("the second rewrite was reported too");
        // Rewritten whole: the ask after the falls back to a
        // deserialization, and no new compile stands behind it.
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the ask after"),
        );
        assert_eq!(
            cache.compiled(),
            3,
            "the rewritten entry did not answer by itself"
        );
    }

    /// A file wider than an entry may be is refused at the size it
    /// claims, before a byte of it is read — at the entry's own bound,
    /// not the cache's whole. The bound is tied to the largest
    /// component the setting admits (four times the greatest
    /// `TEHAS_PLUGIN_COMPONENT_MAX`, so a precompile of an honest
    /// component never meets it) and stands well under the whole
    /// cache's bound: a claim the cache's own bound would let stand is
    /// still refused at the entry bound and taken away as the rubbish
    /// is, and the ask compiles afresh and rewrites the entry. A
    /// sparse plant costs the reader the bound at most, never the
    /// claim; that cost is what the whole-cache bound let a hand with
    /// the directory's write ask the reader to pay, and it is not
    /// observable from a test without timing — the law pins the
    /// contract, as the first bound's law did.
    #[test]
    fn a_file_wider_than_an_entry_is_refused_at_the_size_it_claims() {
        // The bound is tied to the setting's own admitted greatest,
        // read through the setting's own parser, and it is not the
        // whole cache's bound.
        let admits = door::component_max_of(&door::COMPONENT_MAX_MAX.to_string())
            .expect("the setting admits its own greatest");
        assert_eq!(
            ENTRY_READ_MAX,
            4 * admits as u64,
            "the entry's read bound is not four times the largest admitted component"
        );
        assert!(
            ENTRY_READ_MAX <= CACHE_MAX - admits as u64,
            "the entry's read bound is no bound beside the whole cache"
        );
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let mut report = report.expect("the storing ask reported its entry");
        let path = keep.path().join("cache").join(cache.name(&bytes));
        // Past the entry's bound and under the whole cache's, then
        // past both: a seed byte and a size the file has never touched.
        for (round, claim) in [ENTRY_READ_MAX + 1, CACHE_MAX + 1].into_iter().enumerate() {
            fs::write(&path, b"x").expect("the seed goes in");
            fs::File::options()
                .write(true)
                .open(&path)
                .expect("the plant opens")
                .set_len(claim)
                .expect("the claim goes in");
            let (_, fresh) = cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the wide claim still answers its ask");
            assert_eq!(
                cache.compiled(),
                round + 2,
                "a claim of {claim} was not refused"
            );
            report = fresh.expect("the ask past the wide claim stored nothing");
        }
    }

    /// An entry standing under the right name with no record is never
    /// deserialized (H5): the file is the whole compile a prior ask
    /// kept, but an ask that carries no record deletes it and compiles
    /// from the audited bytes. A plant of a hostile hand and an orphan
    /// of a half-recorded core meet the same door.
    #[test]
    fn an_entry_with_no_record_is_never_deserialized() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, first) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        assert!(first.is_some(), "the first ask reported no entry");
        assert_eq!(cache.compiled(), 1);
        // A second cache of the same directory, as an operator restart
        // makes it: the entry stands, and the ask carries no record.
        let cache = Cache::new(engine, keep.path());
        let (_, report2) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the ask is answered anyway");
        assert_eq!(
            cache.compiled(),
            1,
            "an entry with no record was deserialized, not compiled"
        );
        assert!(report2.is_some(), "the compile did not re-report its entry");
    }

    /// The entry of a compile that outlived its ask is not deleted and
    /// not compiled again by the ask that reports it (J2): the entry
    /// stands in the cache and on the list of entries stored and not
    /// yet reported, and the ask that takes the word carries no record
    /// of it — core has not heard of it yet. It deletes nothing and
    /// compiles nothing: it is answered busy as a taken place is, the
    /// entry stands under its name, and the ask that comes with the
    /// record deserializes without a compile. Before, that very ask
    /// deleted the entry and started a second over-bound compile of
    /// the same bytes.
    #[test]
    fn the_late_entry_is_answered_busy_and_neither_dropped_nor_compiled_again() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles and stores");
        let report = report.expect("the storing ask reported its entry");
        // The entry lands on the list the way an overrun compile puts
        // it there, and the ask that is told of it carries no record.
        cache.note_late(&bytes, &report);
        let late = cache.take_late(&bytes).expect("the word stands");
        assert_eq!(late, report, "the list carried another entry");
        let made = cache.component(engine, "law", &bytes, &[], Some(&late));
        assert!(
            matches!(made, Err(Compile::Busy)),
            "the ask of its own unreported entry did not answer busy: {made:?}"
        );
        assert_eq!(
            cache.compiled(),
            1,
            "the ask that reported the late entry compiled again"
        );
        assert_eq!(
            cache.compiling(),
            0,
            "the busy answer of the late entry took a compile place"
        );
        assert!(
            keep.path().join("cache").join(&report.name).is_file(),
            "the ask deleted the entry it was there to report"
        );
        // The ask after, carrying the record core kept from the word,
        // deserializes: still one compile in all.
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the recorded ask"),
        );
        assert_eq!(
            cache.compiled(),
            1,
            "the carried record compiled afresh beside the late entry"
        );
    }

    /// A record whose sha256 does not match the entry's bytes drops the
    /// entry and recompiles: the file on disk is a valid compile, of
    /// these very bytes, but it is not the compile the record knows.
    #[test]
    fn a_record_that_does_not_match_the_entry_drops_it_and_recompiles() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        // The record of another bytes: right name, another sha256 — what
        // a plant under the popular key, or a cache file replaced by a
        // hostile writer, meets.
        let lie = door::CacheEntry {
            name: report.name.clone(),
            sha256: sha256_hex(b"another compile entirely"),
        };
        let path = keep.path().join("cache").join(&report.name);
        assert!(path.is_file(), "the entry stood before the ask");
        let (_, fresh) = cache
            .component(engine, "law", &bytes, std::slice::from_ref(&lie), None)
            .expect("the ask is answered by a compile");
        assert_eq!(
            cache.compiled(),
            2,
            "a mismatching record fell through to a deserialization"
        );
        assert!(fresh.is_some(), "the recompile did not re-report");
        // The rewritten entry matches its own new record again.
        let right = fresh.expect("the report");
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&right), None)
                .expect("the ask after"),
        );
        assert_eq!(cache.compiled(), 2, "the rewrite did not answer by itself");
    }

    /// A record that matches its entry is what lets the bytes reach
    /// deserialization at all: the second ask of the same bytes with
    /// its record compiles nothing, and the report of a storing ask
    /// names the entry's bytes truly.
    #[test]
    fn a_matching_record_deserializes_and_the_report_tells_the_truth() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        let file = fs::read(keep.path().join("cache").join(&report.name)).expect("the entry");
        assert_eq!(report.sha256, sha256_hex(&file), "the report lied");
        let cache = Cache::new(engine, keep.path());
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the ask with its record"),
        );
        assert_eq!(
            cache.compiled(),
            0,
            "a recorded entry compiled instead of deserializing"
        );
    }

    /// The ask carries every record core holds for its bytes (H4),
    /// and only the one of this engine's own tag answers: a set with
    /// a stale name from before an engine rebuild and this engine's
    /// own name among them deserializes, in either order, while a set
    /// of stale names only is no record and compiles. Before the set
    /// rode, the ask carried the smallest name alone — the old tag's
    /// on half of rebuilds — and every ask of these bytes compiled
    /// again, forever.
    #[test]
    fn the_set_of_records_answers_with_this_engines_tag_alone() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        // The record of a build this engine is not: the key whole, the
        // tag another's. Before the engine was rebuilt, this was the
        // name of the day.
        let stale = door::CacheEntry {
            name: format!("{}-0000000000000000.cwasm", sha256_hex(&bytes)),
            sha256: report.sha256.clone(),
        };
        let cache = Cache::new(engine, keep.path());
        drop(
            cache
                .component(
                    engine,
                    "law",
                    &bytes,
                    &[stale.clone(), report.clone()],
                    None,
                )
                .expect("the set asked"),
        );
        assert_eq!(
            cache.compiled(),
            0,
            "the set of records did not answer with its own tag"
        );
        drop(
            cache
                .component(
                    engine,
                    "law",
                    &bytes,
                    &[report.clone(), stale.clone()],
                    None,
                )
                .expect("the set asked, other order"),
        );
        assert_eq!(
            cache.compiled(),
            0,
            "the order of the set cost a deserialization"
        );
        // Names of other builds alone: no record of this entry stands
        // among them, and the bytes compile.
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&stale), None)
                .expect("the stale set asked"),
        );
        assert_eq!(cache.compiled(), 1, "another engine's record deserialized");
    }

    /// Different bytes are different entries: neither reads the other's
    /// compile, and each is kept for its own next ask.
    #[test]
    fn different_bytes_get_different_entries() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let one = component("(component)");
        let two = component("(component (type (instance)))");
        let (_, r1) = cache
            .component(engine, "law", &one, &[], None)
            .expect("the first");
        let (_, r2) = cache
            .component(engine, "law", &two, &[], None)
            .expect("the second");
        assert_eq!(cache.compiled(), 2, "the two bytes did not each compile");
        assert_eq!(
            entry_names(keep.path()).len(),
            2,
            "the two bytes did not each keep an entry"
        );
        drop(
            cache
                .component(engine, "law", &one, r1.as_slice(), None)
                .expect("one again"),
        );
        drop(
            cache
                .component(engine, "law", &two, r2.as_slice(), None)
                .expect("two again"),
        );
        assert_eq!(cache.compiled(), 2, "an old bytes ask compiled again");
    }

    /// A link planted where an entry stands is never read (H5): the
    /// name holds the whole compile, so following it would answer by
    /// the bytes of a hand that can write the cache. The read follows
    /// no link, the entry answers nothing, and the ask compiles from
    /// the audited bytes.
    #[test]
    fn a_link_where_an_entry_stands_is_never_read() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        // The true entry moves outside the cache, and its name becomes
        // a link that leads to it: read through the link, the bytes
        // match the record, and only the no-follow open knows.
        let path = keep.path().join("cache").join(&report.name);
        let outside = keep.path().join("outside.cwasm");
        fs::rename(&path, &outside).expect("the entry moves");
        std::os::unix::fs::symlink(&outside, &path).expect("the link stands in its place");
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the ask with the link is answered"),
        );
        assert_eq!(
            cache.compiled(),
            2,
            "a link under the entry's name answered the cache"
        );
        assert_eq!(
            fs::read(&outside).expect("the outside file stands"),
            fs::read(keep.path().join("cache").join(&report.name)).expect("the rewrite"),
            "the ask did not rewrite the entry whole"
        );
    }

    /// A temp name planted as a link is not written through: the store
    /// makes its temp by handle with `O_EXCL` and `O_NOFOLLOW`, so a
    /// name standing there already is refused and what it points at is
    /// left whole. The ask is answered anyway, with nothing kept.
    #[test]
    fn a_temp_name_planted_as_a_link_is_not_written_through() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let witness = keep.path().join("witness");
        fs::write(&witness, b"witness").expect("the witness");
        // The name of this cache's first temp, planted before the ask:
        // a plain create would follow it and overwrite the witness.
        let temp = format!(".new-{}-0", std::process::id());
        fs::create_dir_all(keep.path().join("cache")).expect("the cache's directory");
        fs::set_permissions(keep.path().join("cache"), fs::Permissions::from_mode(0o700))
            .expect("the directory of its own");
        std::os::unix::fs::symlink(&witness, keep.path().join("cache").join(&temp))
            .expect("the planted name");
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the ask is answered");
        assert_eq!(cache.compiled(), 1);
        assert!(report.is_none(), "a store through the planted name claimed");
        assert_eq!(
            fs::read(&witness).expect("the witness stands"),
            b"witness",
            "the store wrote through the planted link"
        );
    }

    /// A cache directory that is not the operator's own 0700 directory
    /// is not used, and not repaired: a standing directory opened to
    /// the group is refused outright, its asks answer by compile, and
    /// nothing is read from it or written into it. The refusal is the
    /// ask's slower road, never the cache's.
    #[test]
    fn a_cache_directory_of_another_mode_is_not_used() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = component("(component)");
        let (_, report) = cache
            .component(engine, "law", &bytes, &[], None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        let dir = keep.path().join("cache");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o775)).expect("opened to the group");
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the ask with the opened directory is answered"),
        );
        assert_eq!(
            cache.compiled(),
            2,
            "an ask read a cache directory the operator does not keep alone"
        );
        let mode = fs::metadata(&dir)
            .expect("the directory")
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o7777,
            0o775,
            "the refused directory was repaired instead of refused"
        );
        // Swapped for a link, the same refusal: the open at the last
        // part refuses it, and no name under the directory is read.
        let elsewhere = keep.path().join("elsewhere");
        fs::rename(&dir, &elsewhere).expect("the directory moves");
        std::os::unix::fs::symlink(&elsewhere, &dir).expect("the link stands in its place");
        drop(
            cache
                .component(engine, "law", &bytes, std::slice::from_ref(&report), None)
                .expect("the ask behind the swapped directory is answered"),
        );
        assert_eq!(
            cache.compiled(),
            3,
            "an ask followed the cache directory's link"
        );
    }

    /// The whole cache is held to its bound: the oldest entries go
    /// first, and the entry the running ask just stored never goes —
    /// an entry past the whole bound therefore stands alone. The
    /// mtimes are set by name, never waited on: a sleep says only that
    /// the clock moved, not which file is the older.
    #[test]
    fn the_cache_holds_to_its_bound_and_the_oldest_entries_go_first() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let cache = Cache::bound_to(operator.engine(), keep.path(), 1000);
        let dir = keep.path().join("cache");
        let base = now_secs();
        // Three entries of 600 bytes against a bound of 1000: each new
        // store takes the older with it, so only the newest stands.
        cache.store("one.cwasm", &vec![7u8; 600]);
        set_mtime(&dir.join("one.cwasm"), base);
        cache.store("two.cwasm", &vec![7u8; 600]);
        set_mtime(&dir.join("two.cwasm"), base + 10);
        cache.store("three.cwasm", &vec![7u8; 600]);
        assert_eq!(entry_names(keep.path()), vec!["three.cwasm".to_string()]);
        // An entry larger than the whole bound stands on its own: it
        // takes the rest with it and stays, because the cache that
        // evicted the running ask's own component would hurt the ask
        // it exists to speed.
        cache.store("big.cwasm", &vec![9u8; 5000]);
        assert_eq!(entry_names(keep.path()), vec!["big.cwasm".to_string()]);
        // The directory is the operator's own, and no other hand writes
        // in it: 0700, as the operator's data is.
        let mode = fs::metadata(&dir)
            .expect("the cache's directory")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700, "the cache's directory is not 0700");
    }

    /// The entry the running ask just stored is kept by name, not by
    /// mtime: a file whose mtime runs ahead of the clock — a concurrent
    /// store that finished writing later, or a step of the clock — must
    /// never be the "newest" in eviction's eyes while the ask's own
    /// entry stands behind it.
    #[test]
    fn the_entry_just_stored_never_goes_however_newer_the_others_look() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let cache = Cache::bound_to(operator.engine(), keep.path(), 1000);
        let dir = keep.path().join("cache");
        fs::create_dir_all(&dir).expect("the cache's directory");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("its own");
        fs::write(dir.join("other.cwasm"), vec![7u8; 600]).expect("the older file");
        set_mtime(&dir.join("other.cwasm"), now_secs() + 3600);
        assert!(
            cache.store("mine.cwasm", &vec![9u8; 600]),
            "the store failed"
        );
        assert_eq!(
            entry_names(keep.path()),
            vec!["mine.cwasm".to_string()],
            "eviction took the entry the running ask stored"
        );
    }

    /// The temp of another writer still in flight is no entry to evict:
    /// it is counted against the bound, and the oldest entries are the
    /// ones taken, so another store's rename lands. A temp old enough
    /// to be an orphan of a died store goes on sight, bound or no.
    #[test]
    fn another_writers_temp_is_never_evicted_and_an_old_orphan_goes() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let cache = Cache::bound_to(operator.engine(), keep.path(), 1000);
        let dir = keep.path().join("cache");
        fs::create_dir_all(&dir).expect("the cache's directory");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("its own");
        // One writer's temp, in flight since a minute; one orphan of a
        // died store, standing seven minutes; one older entry; and the
        // store this call makes.
        fs::write(dir.join(".new-9-0"), vec![7u8; 600]).expect("the in-flight temp");
        set_mtime(&dir.join(".new-9-0"), now_secs() - 60);
        fs::write(dir.join(".new-8-0"), vec![7u8; 600]).expect("the orphan");
        set_mtime(&dir.join(".new-8-0"), now_secs() - 420);
        fs::write(dir.join("old.cwasm"), vec![7u8; 600]).expect("the older entry");
        set_mtime(&dir.join("old.cwasm"), now_secs() - 30);
        assert!(
            cache.store("new.cwasm", &vec![9u8; 600]),
            "the store failed"
        );
        let names = entry_names(keep.path());
        assert!(
            names.contains(&".new-9-0".to_string()),
            "eviction took another writer's in-flight temp: {names:?}"
        );
        assert!(
            !names.contains(&".new-8-0".to_string()),
            "the orphan of a died store still stood: {names:?}"
        );
        assert!(
            names.contains(&"new.cwasm".to_string()),
            "the stored entry went: {names:?}"
        );
    }

    /// A component `Component::new` refuses is remembered by the sha256
    /// of its bytes with the words of the refusal: the next ask of those
    /// bytes answers the same failure at once, takes no place and
    /// compiles nothing. The rules of one sha stand for the bytes of two
    /// plugins alike: the second plugin's ask of the same refused bytes
    /// is answered from the memory too, with no second compile.
    #[test]
    fn a_refused_component_answers_from_the_failure_memory_and_compiles_nothing() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        let bytes = refused_bytes(7);
        let first = cache.component(engine, "law", &bytes, &[], None);
        assert!(
            matches!(first, Err(Compile::Failed(_))),
            "bytes of no component did not fail the compile: {first:?}"
        );
        assert_eq!(cache.tried(), 1, "the first ask did not compile");
        assert_eq!(cache.failed_len(), 1, "the refusal was not remembered");
        let second = cache.component(engine, "law", &bytes, &[], None);
        match second {
            Err(Compile::Failed(why)) => assert!(
                why.contains("does not compile"),
                "the remembered failure lost the words: {why}"
            ),
            other => panic!("the refused bytes answered {other:?}"),
        }
        assert_eq!(
            cache.tried(),
            1,
            "an ask of refused bytes compiled them again"
        );
        assert_eq!(
            cache.compiling(),
            0,
            "the answered failure took a compile place"
        );
        // The same bytes from another plugin: the memory keys on the
        // sha256 alone, and the rules of one sha stand as they do.
        let third = cache.component(engine, "another", &bytes, &[], None);
        assert!(
            matches!(third, Err(Compile::Failed(_))),
            "another plugin's ask of refused bytes compiled them: {third:?}"
        );
        assert_eq!(cache.tried(), 1, "the refused bytes compiled again");
    }

    /// The failure memory is bounded by count, the way the late list
    /// is, and by the bytes it keeps of the words: a full one loses
    /// the entry remembered first (the law above holds that rule to
    /// its order), and a word past the bound is cut at a character
    /// boundary. What an evicted refusal costs is one more compile
    /// under the caps and the same words, never the fault back cheaply.
    #[test]
    fn the_failure_memory_holds_to_its_count_and_its_words() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        for round in 0..FAILED_MAX + 8 {
            let bytes = refused_round(round);
            assert!(
                matches!(
                    cache.component(engine, "law", &bytes, &[], None),
                    Err(Compile::Failed(_))
                ),
                "round {round} did not fail the compile"
            );
        }
        assert_eq!(
            cache.failed_len(),
            FAILED_MAX,
            "the failure memory stood past its bound"
        );
        // The last bytes stand: answered from the memory, no compile.
        let last = refused_round(FAILED_MAX + 7);
        let before = cache.tried();
        assert!(matches!(
            cache.component(engine, "law", &last, &[], None),
            Err(Compile::Failed(_))
        ));
        assert_eq!(
            cache.tried(),
            before,
            "an ask of refused bytes compiled them again"
        );
        // A word past the bytes' bound is kept cut, at a character
        // boundary: the whole memory costs no more than the bound times
        // the count, and no cut falls inside a character.
        let wild = "字".repeat(FAILED_WORDS_MAX); // three bytes a character
        cache.note_failed(b"wild", &wild);
        let kept = cache.failed_word(b"wild").expect("the word stands");
        assert!(
            kept.len() <= FAILED_WORDS_MAX,
            "the kept word is past its bound"
        );
        assert!(
            wild.starts_with(&kept),
            "the kept word is no head of the whole"
        );
        assert_eq!(
            cache.failed_held(),
            cache
                .failed
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .values()
                .map(|(words, _)| words.len())
                .sum::<usize>(),
            "the held count reads otherwise"
        );
        assert!(
            cache.failed_held() <= FAILED_MAX * FAILED_WORDS_MAX,
            "the failure memory holds past its whole bound: {}",
            cache.failed_held()
        );
    }

    /// One plugin holds one compile place: while its first component
    /// compiles, an ask of the same plugin for other bytes is answered
    /// busy and starts nothing, and another plugin takes the second of
    /// the [`COMPILES_ALL_MAX`] places. Before the cap stood, each ask
    /// of one plugin stacked its own compile beside the first, to the
    /// operator's memory and every other plugin's patience with it.
    #[test]
    fn one_plugin_holds_one_compile_place_and_another_plugin_gets_the_second() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        cache.set_delay(Duration::from_millis(400));
        let one = component("(component)");
        let two = component("(component (type (instance)))");
        let three = component("(component (type (instance (export \"x\" (func)))))");
        thread::scope(|scope| {
            let first = scope.spawn(|| cache.component(engine, "held", &one, &[], None));
            // The place stands once the compile begins its delay; a law
            // never sleeps as proof, it reads the counter.
            let start = std::time::Instant::now();
            while cache.compiling() == 0 {
                assert!(
                    start.elapsed() < Duration::from_secs(30),
                    "no compile began"
                );
                std::thread::yield_now();
            }
            // The same plugin, other bytes: busy at once, and the set
            // holds one compile, not two.
            let busy = cache.component(engine, "held", &two, &[], None);
            assert!(
                matches!(busy, Err(Compile::Busy)),
                "a plugin with a compile standing started a second: {busy:?}"
            );
            assert_eq!(
                cache.compiling(),
                1,
                "the second component of one plugin took a place"
            );
            // Another plugin: the second place is its, and it compiles.
            let other = cache.component(engine, "free", &three, &[], None);
            assert!(
                other.is_ok(),
                "another plugin's compile was refused: {other:?}"
            );
            first
                .join()
                .expect("the first compile ends")
                .expect("the first component compiles");
        });
        assert_eq!(cache.compiling(), 0, "a place stood past its compile");
        assert_eq!(cache.tried(), 2, "the busy ask of one plugin compiled");
    }

    /// A full failure memory loses the entry remembered first, the
    /// oldest word, whatever the order of the sha256s: a map keyed by
    /// sha256 who pops its first entry pops the smallest hash, which
    /// would take the same component down every time and leave the
    /// words that are actually stale standing. The bytes here are
    /// named in the reverse of their sha256 order, so the two rules
    /// part: on the smallest-sha rule the first-remembered entry would
    /// stand and a late one would go.
    #[test]
    fn the_failure_memory_loses_the_oldest_entry_when_full() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        let cache = Cache::new(engine, keep.path());
        // The round names in the reverse of their hashes' order, so the
        // first remembered has the greatest sha256 of the set.
        let mut rounds: Vec<usize> = (0..FAILED_MAX + 1).collect();
        rounds.sort_by_key(|a| std::cmp::Reverse(sha256_hex(&refused_round(*a))));
        assert_ne!(
            rounds.first().copied().expect("a first round"),
            0,
            "the rounds do not stand in the reverse of their hashes' order"
        );
        for round in &rounds {
            let bytes = refused_round(*round);
            assert!(
                matches!(
                    cache.component(engine, "law", &bytes, &[], None),
                    Err(Compile::Failed(_))
                ),
                "round {round} did not fail the compile"
            );
        }
        assert_eq!(
            cache.failed_len(),
            FAILED_MAX,
            "the failure memory stood past its bound"
        );
        // The first remembered went; every later one stands,
        // whatever their sha256.
        let first = refused_round(rounds[0]);
        assert!(
            cache.failed_word(&first).is_none(),
            "a full failure memory did not lose the first remembered"
        );
        for round in &rounds[1..] {
            let bytes = refused_round(*round);
            assert!(
                cache.failed_word(&bytes).is_some(),
                "round {round} went before the oldest"
            );
        }
    }

    /// The failure memory holds only refusals that belong to the
    /// bytes: a real component the compile refuses is remembered, a
    /// shortage is not, and a failure of no named kind is not either.
    /// A remembered shortage would hold a healthy plugin's gate shut
    /// long after the host grew the memory, threads or descriptors
    /// back; a remembered mystery can say the same. The real road is
    /// driven whole: the refused component answers the next ask from
    /// the memory with no second compile, and the made errors answer
    /// the judgement over the error alone.
    #[test]
    fn only_a_refusal_of_the_bytes_is_remembered() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let engine = operator.engine();
        // A real component the compile refuses, in the reader's own
        // words: bytes that are no component, and a component cut
        // short. Both stand as wasmparser's `BinaryReaderError` in the
        // chain, in every build.
        let bytes = refused_bytes(7);
        let why = Component::new(engine, &bytes).expect_err("bytes of no component");
        assert!(
            belongs_to_the_bytes(&why),
            "a refused component's words are not of the bytes: {why}"
        );
        let cut = b"\0asm\x0d\0\x01\0garbagegarbage".to_vec();
        let why = Component::new(engine, &cut).expect_err("a cut component");
        assert!(
            belongs_to_the_bytes(&why),
            "a cut component's words are not of the bytes: {why}"
        );
        // The shortages, each kind as wasmtime reports it: a failed
        // mmap or thread spawn stands as a `std::io::Error` of the
        // chain, an `mmap` of the runtime's rustix calls as a
        // `rustix::io::Errno`, and a failed allocation of the typed
        // out-of-memory error. None belongs to the bytes.
        for why in [
            wasmtime::Error::new(std::io::Error::from_raw_os_error(12)),
            wasmtime::Error::new(std::io::Error::from_raw_os_error(24)),
            wasmtime::Error::new(std::io::Error::other("no thread")),
            wasmtime::Error::new(rustix::io::Errno::NOMEM),
            wasmtime::Error::new(rustix::io::Errno::MFILE),
            wasmtime::Error::new(wasmtime::OutOfMemory::new(1 << 30)),
            // A failure of no named kind at all: unclear, so unkept.
            wasmtime::format_err!("the compiler gave up"),
        ] {
            assert!(
                !belongs_to_the_bytes(&why),
                "a shortage or a mystery is of the bytes: {why}"
            );
        }
        // The real road: refused bytes are remembered, and the next
        // ask of them answers from the memory with no second compile.
        let cache = Cache::new(engine, keep.path());
        assert!(matches!(
            cache.component(engine, "law", &bytes, &[], None),
            Err(Compile::Failed(_))
        ));
        assert_eq!(cache.failed_len(), 1, "the refusal was not remembered");
        drop(cache.component(engine, "law", &bytes, &[], None));
        assert_eq!(
            cache.failed_len(),
            1,
            "the answered ask wrote the memory again"
        );
        assert_eq!(cache.tried(), 1, "refused bytes compiled again");
    }

    /// Whole seconds are enough to set an mtime apart; the helper is
    /// the law's clock, never a sleep.
    fn set_mtime(path: &Path, secs: u64) {
        let file = fs::File::open(path).expect("the entry to time");
        let stamp = rustix::time::Timespec {
            tv_sec: secs as i64,
            tv_nsec: 0,
        };
        let times = rustix::fs::Timestamps {
            last_access: stamp,
            last_modification: stamp,
        };
        rustix::fs::futimens(&file, &times).expect("the time set");
    }

    fn now_secs() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .expect("a clock")
            .as_secs()
    }
}
