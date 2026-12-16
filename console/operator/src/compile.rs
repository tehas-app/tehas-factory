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
//! of those bytes carries it. An entry is deserialized only when its
//! bytes match the record it carries; a mismatch, or an entry standing
//! with no record at all, is deleted and the ask is answered the way
//! it was before the cache: compiled afresh from the audited bytes,
//! which the operator only reads, and rewritten.
//!
//! Entries are written atomically, a temp file renamed into place, and
//! the cache as a whole is held to [`CACHE_MAX`] bytes: the oldest
//! entries go first when the newest would pass it.

use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::SystemTime;

use tehas_core::plugin::door;
use tehas_core::sum::sha256_hex;
use wasmtime::component::Component;
use wasmtime::Engine;

/// The most bytes the cache may hold in all its entries together: a JS
/// component's `.cwasm` is about 43 MB, so this is room for a score of
/// plugin versions before the oldest starts going.
pub const CACHE_MAX: u64 = 1 << 30;

/// The cache of one operator: the directory it stands in under the
/// operator's own data, the tag of the engine's precompile
/// compatibility, and the count of compiles it has done — the number a
/// law reads to see whether an ask deserialized or compiled.
pub(crate) struct Cache {
    dir: PathBuf,
    compat: String,
    bound: u64,
    compiled: AtomicUsize,
    made: AtomicU64,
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
        // engine that says otherwise are no entries of this cache.
        let mut hash = DefaultHasher::new();
        engine.precompile_compatibility_hash().hash(&mut hash);
        Cache {
            dir: op.join("cache"),
            compat: format!("{:016x}", hash.finish()),
            bound,
            compiled: AtomicUsize::new(0),
            made: AtomicU64::new(0),
        }
    }

    /// How many components this cache has compiled, not deserialized.
    /// A law drives one component twice and reads this once between the
    /// asks to see the second one went the fast way.
    pub(crate) fn compiled(&self) -> usize {
        self.compiled.load(Ordering::Relaxed)
    }

    /// The component of these audited bytes: the cached compile when the
    /// cache holds it, its bytes match the record the ask carries, and it
    /// deserializes; a fresh compile otherwise, kept for the next ask of
    /// the same bytes. `bytes` are the ask's component, which the caller
    /// has audited; they are the only bytes ever compiled or deserialized
    /// here. `record` is what core keeps of the entry (H5): no record, a
    /// record of another name, or bytes that do not match it, and the
    /// entry is deleted and the bytes compiled afresh. When this call
    /// stores a new entry it answers with its record, so the ask can
    /// carry it to core: the second half of the pair.
    pub(crate) fn component(
        &self,
        engine: &Engine,
        bytes: &[u8],
        record: Option<&door::CacheEntry>,
    ) -> Result<(Component, Option<door::CacheEntry>), String> {
        let name = self.name(bytes);
        let vouched = record
            .filter(|r| r.name == name && door::entry_shape(&r.name) && door::sha_shape(&r.sha256));
        if let Some(record) = vouched {
            if let Some(component) = self.read(engine, &name, &record.sha256) {
                return Ok((component, None));
            }
        } else {
            // An entry with no record is no entry of this cache, whatever
            // its name says: it goes, and the bytes are compiled afresh
            // (H5). The name is derived from the audited bytes and the
            // engine, so only this module's own store writes it; a file
            // standing under it that core does not vouch for is a plant
            // or an orphan, and is never deserialized.
            self.drop(&name);
        }
        let component = Component::new(engine, bytes)
            .map_err(|e| format!("the plugin's gate component does not compile: {e}"))?;
        self.compiled.fetch_add(1, Ordering::Relaxed);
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

    /// Take an entry away: a file that no record vouches for, or whose
    /// bytes do not match the record, or that does not deserialize. The
    /// fresh compile below the ask rewrites it whole.
    fn drop(&self, name: &str) {
        let _ = fs::remove_file(self.dir.join(name));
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
        let path = self.dir.join(name);
        let Ok(bytes) = fs::read(&path) else {
            return None;
        };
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
            let _ = fs::remove_file(&path);
            return None;
        }
        match unsafe { Component::deserialize(engine, &bytes) } {
            Ok(component) => Some(component),
            Err(_) => {
                let _ = fs::remove_file(&path);
                None
            }
        }
    }

    /// The entry, written atomically: a temp file of this cache's own,
    /// renamed into place, then the whole held to [`CACHE_MAX`]. True
    /// when the entry stands: the ask that stored it may report it.
    fn store(&self, name: &str, cwasm: &[u8]) -> bool {
        if fs::create_dir_all(&self.dir).is_err() {
            return false;
        }
        let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        let temp = self.dir.join(format!(
            ".new-{}-{}",
            std::process::id(),
            self.made.fetch_add(1, Ordering::Relaxed)
        ));
        let Ok(mut file) = fs::File::create(&temp) else {
            return false;
        };
        if file
            .write_all(cwasm)
            .and_then(|()| file.sync_all())
            .is_err()
        {
            drop(file);
            let _ = fs::remove_file(&temp);
            return false;
        }
        drop(file);
        if fs::rename(&temp, self.dir.join(name)).is_err() {
            let _ = fs::remove_file(&temp);
            return false;
        }
        self.evict();
        true
    }

    /// The cache's bound: the whole of it is held to [`CACHE_MAX`]
    /// bytes, the oldest entries going first. An entry the cache cannot
    /// take with the whole still over the bound is not kept; the cache
    /// is an answer of time, never of space.
    fn evict(&self) {
        let mut entries: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total: u64 = 0;
        let Ok(read) = fs::read_dir(&self.dir) else {
            return;
        };
        for entry in read.flatten() {
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let at = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            entries.push((entry.path(), meta.len(), at));
            total = total.saturating_add(meta.len());
        }
        if total <= self.bound {
            return;
        }
        entries.sort_by_key(|(_, _, at)| *at);
        // The oldest entries go first. The last entry standing is the
        // newest, the one just stored: it stays even past the bound,
        // because a cache that evicted the component the running ask
        // needs would hurt the ask it exists to speed. An entry larger
        // than the whole bound therefore stands alone, and the cache
        // shrinks to it.
        let keep = entries.len().saturating_sub(1);
        for (path, len, _) in entries.into_iter().take(keep) {
            if total <= self.bound {
                break;
            }
            if fs::remove_file(&path).is_ok() {
                total = total.saturating_sub(len);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::Operator;

    /// The bytes of a small component, made from its text.
    fn component(text: &str) -> Vec<u8> {
        wat::parse_str(text).expect("a component")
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
            .component(engine, &bytes, None)
            .expect("the first ask compiles");
        assert_eq!(cache.compiled(), 1, "the first ask did not compile");
        let report = report.expect("the storing ask reported its entry");
        drop(
            cache
                .component(engine, &bytes, Some(&report))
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
            .component(engine, &bytes, None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        let path = keep.path().join("cache").join(cache.name(&bytes));
        // Corrupt: rubbish where the compile stood. Its sha no longer
        // matches the record, so it is dropped before deserialization.
        fs::write(&path, b"not a cwasm at all").expect("the rubbish goes in");
        let (_, fresh) = cache
            .component(engine, &bytes, Some(&report))
            .expect("a corrupt entry still answers its ask");
        assert_eq!(cache.compiled(), 2, "the corrupt entry did not fall back");
        let report = fresh.expect("the rewrite was reported afresh");
        // Truncate: half a compile, cut where it stands.
        let whole = fs::read(&path).expect("the rewrite happened");
        fs::write(&path, &whole[..whole.len() / 2]).expect("the cut goes in");
        let (_, fresh) = cache
            .component(engine, &bytes, Some(&report))
            .expect("a cut entry still answers its ask");
        assert_eq!(cache.compiled(), 3, "the cut entry did not fall back");
        let report = fresh.expect("the second rewrite was reported too");
        // Rewritten whole: the ask after the falls back to a
        // deserialization, and no new compile stands behind it.
        drop(
            cache
                .component(engine, &bytes, Some(&report))
                .expect("the ask after"),
        );
        assert_eq!(
            cache.compiled(),
            3,
            "the rewritten entry did not answer by itself"
        );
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
            .component(engine, &bytes, None)
            .expect("the first ask compiles");
        assert!(first.is_some(), "the first ask reported no entry");
        assert_eq!(cache.compiled(), 1);
        // A second cache of the same directory, as an operator restart
        // makes it: the entry stands, and the ask carries no record.
        let cache = Cache::new(engine, keep.path());
        let (_, report2) = cache
            .component(engine, &bytes, None)
            .expect("the ask is answered anyway");
        assert_eq!(
            cache.compiled(),
            1,
            "an entry with no record was deserialized, not compiled"
        );
        assert!(report2.is_some(), "the compile did not re-report its entry");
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
            .component(engine, &bytes, None)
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
            .component(engine, &bytes, Some(&lie))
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
                .component(engine, &bytes, Some(&right))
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
            .component(engine, &bytes, None)
            .expect("the first ask compiles");
        let report = report.expect("the storing ask reported its entry");
        let file = fs::read(keep.path().join("cache").join(&report.name)).expect("the entry");
        assert_eq!(report.sha256, sha256_hex(&file), "the report lied");
        let cache = Cache::new(engine, keep.path());
        drop(
            cache
                .component(engine, &bytes, Some(&report))
                .expect("the ask with its record"),
        );
        assert_eq!(
            cache.compiled(),
            0,
            "a recorded entry compiled instead of deserializing"
        );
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
        let (_, r1) = cache.component(engine, &one, None).expect("the first");
        let (_, r2) = cache.component(engine, &two, None).expect("the second");
        assert_eq!(cache.compiled(), 2, "the two bytes did not each compile");
        assert_eq!(
            entry_names(keep.path()).len(),
            2,
            "the two bytes did not each keep an entry"
        );
        drop(
            cache
                .component(engine, &one, r1.as_ref())
                .expect("one again"),
        );
        drop(
            cache
                .component(engine, &two, r2.as_ref())
                .expect("two again"),
        );
        assert_eq!(cache.compiled(), 2, "an old bytes ask compiled again");
    }

    /// The whole cache is held to its bound: the oldest entries go
    /// first, and the newest, the one the running ask needs, never
    /// goes — an entry past the whole bound therefore stands alone.
    #[test]
    fn the_cache_holds_to_its_bound_and_the_oldest_entries_go_first() {
        let keep = tempfile::tempdir().expect("the operator's place");
        let operator = Operator::new(1).expect("an operator");
        let cache = Cache::bound_to(operator.engine(), keep.path(), 1000);
        let dir = keep.path().join("cache");
        // Three entries of 600 bytes against a bound of 1000: each new
        // store takes the oldest with it, so only the newest stands.
        // The sleeps keep the mtimes apart, which is the order eviction
        // keeps to.
        cache.store("one.cwasm", &vec![7u8; 600]);
        std::thread::sleep(std::time::Duration::from_millis(30));
        cache.store("two.cwasm", &vec![7u8; 600]);
        std::thread::sleep(std::time::Duration::from_millis(30));
        cache.store("three.cwasm", &vec![7u8; 600]);
        assert_eq!(entry_names(keep.path()), vec!["three.cwasm".to_string()]);
        // An entry larger than the whole bound stands on its own: it
        // takes the rest with it and stays, because the cache that
        // evicted the running ask's own component would hurt the ask
        // it exists to speed.
        std::thread::sleep(std::time::Duration::from_millis(30));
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
}
