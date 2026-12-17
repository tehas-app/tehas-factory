//! What core keeps of the operator's compile cache (spec part 1, H5):
//! the record of each `.cwasm` entry, held in
//! `~/tehas/plugins/<name>/cache.json`, in the instance's home, where
//! the operator's user has no write. The operator answers an ask that
//! stored a new entry with the entry's name and its bytes' sha256; the
//! asker notes the record here, and every later ask of the same
//! component bytes carries it to the door, where the entry is
//! deserialized only when its bytes match it. The record is core's
//! knowledge of the cache; the cache directory itself is the
//! operator's, and no reader here ever opens it.
//!
//! The record is write-once per entry name: core keeps the first
//! sha256 it was told for a name and refuses a different one for the
//! same name, said on the log. The same engine and config compile the
//! same bytes to the same entry, so an honest recompile reproduces the
//! recorded sha256; a report of another one is the shape of tampering,
//! and it loses nothing core holds.

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::door::{self, CacheEntry};

/// The file's name, in the plugin's own directory under the home.
pub const RECORD_FILE: &str = "cache.json";

/// The most bytes of the record file ever read: a record is a score of
/// short lines, and a file grown past this by any hand reads as no
/// record at all rather than being read whole.
pub const RECORD_MAX: usize = 64 << 10;

/// The most entries one record file may hold. A plugin recompiles the
/// entry of the oldest key when its thirty-third arrives; the cache is
/// an answer of time, never of space, and a missed record costs a
/// compile, not an ask.
pub const ENTRIES_MAX: usize = 32;

/// The file as it is written: one entry per component bytes, under the
/// sha256 of those bytes, which is the only word the asker and the
/// operator agree on without the engine.
pub fn format(entries: &BTreeMap<String, CacheEntry>) -> String {
    let body = entries
        .iter()
        .map(|(k, e)| {
            (
                k.clone(),
                serde_json::json!({ "name": e.name, "sha256": e.sha256 }),
            )
        })
        .collect::<serde_json::Map<String, Value>>();
    let file = serde_json::json!({ "api": 1, "entries": body });
    serde_json::to_string(&file).unwrap_or_default()
}

/// The file's text, read back: every key the sha256 of a component,
/// every entry an entry name and a sha256 of the shape the door
/// allows, and the name the child of its own key. A file of another
/// shape, or a single line of it, reads as no record at all: the ask
/// carries nothing, the operator recompiles, and nothing is lost.
pub fn parse(text: &str) -> Option<BTreeMap<String, CacheEntry>> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("api")? != 1 {
        return None;
    }
    let entries = v.get("entries")?.as_object()?;
    if entries.is_empty() || entries.len() > ENTRIES_MAX {
        return None;
    }
    let mut out = BTreeMap::new();
    for (key, e) in entries {
        if !door::sha_shape(key) {
            return None;
        }
        let name = e.get("name")?.as_str()?;
        let sha256 = e.get("sha256")?.as_str()?;
        if !door::entry_shape(name) || !door::sha_shape(sha256) {
            return None;
        }
        if !name.starts_with(&format!("{key}-")) {
            return None;
        }
        out.insert(
            key.clone(),
            CacheEntry {
                name: name.to_string(),
                sha256: sha256.to_string(),
            },
        );
    }
    Some(out)
}

/// A plugin's name as a directory of the home: short, and nothing of a
/// path. The pins validate their names; this is the second door, in
/// front of the one place a record path is made.
fn plugin_shape(plugin: &str) -> bool {
    !plugin.is_empty()
        && plugin.len() <= 64
        && !plugin.contains('/')
        && !plugin.contains('\0')
        && plugin != "."
        && plugin != ".."
}

/// The record file of one plugin, in the plugin's own directory under
/// the home: the instance's home, which the operator's unit keeps
/// unreadable and unwritable to its user.
pub fn record_path(home: &Path, plugin: &str) -> PathBuf {
    home.join("plugins").join(plugin).join(RECORD_FILE)
}

/// The bytes of the record file, read to the bound: None when it is not
/// there, is not readable, is grown past the bound, or is not text.
fn read_text(path: &Path) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let mut buf = Vec::new();
    std::io::Read::by_ref(&mut file)
        .take((RECORD_MAX + 1) as u64)
        .read_to_end(&mut buf)
        .ok()?;
    if buf.len() > RECORD_MAX {
        return None;
    }
    String::from_utf8(buf).ok()
}

/// The record the asker carries for one plugin's component bytes: the
/// entry the operator kept for them last, when the record file says
/// there is one. None for a plugin that never stored, a record that
/// cannot be read, and every shape the reader refuses.
pub fn look(home: &Path, plugin: &str, code_sha256: &str) -> Option<CacheEntry> {
    if !plugin_shape(plugin) || !door::sha_shape(code_sha256) {
        return None;
    }
    let text = read_text(&record_path(home, plugin))?;
    parse(&text)?.remove(code_sha256)
}

/// What one note of a reported entry does to a record the file already
/// holds for that entry name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Note {
    /// The entry stands under this name with these very bytes' sha256
    /// already: the note repeats what is held.
    Kept,
    /// No record of this name stands yet (or the entry itself is a
    /// different one, a new compatibility tag): the note is the first
    /// word core was told of it.
    Stored,
    /// A record of this name stands with another sha256. Core keeps
    /// the first it was told: the report is refused, nothing core
    /// holds is lost, and the note does not land.
    Refused,
}

/// The one reading of a held record against a reported entry that says
/// what a note may do: the write-once rule of H5, kept the first sha256
/// core was told for an entry name. Cranelift answers the same engine
/// and config with the same bytes, so a recompile of a lost entry
/// reproduces the recorded sha256; a `Stored` report of another sha256
/// for a name already recorded is the shape of tampering, not of a
/// fresh compile, and it changes nothing.
pub fn decide(held: Option<&CacheEntry>, entry: &CacheEntry) -> Note {
    match held {
        Some(held) if held.name == entry.name && held.sha256 != entry.sha256 => Note::Refused,
        Some(held) if held == entry => Note::Kept,
        _ => Note::Stored,
    }
}

/// Note the entry the operator reported for one plugin's component
/// bytes, so the next ask of them carries its record: read the file,
/// set this entry unless a record of this name already stands with
/// another sha256 (then the note is refused, kept as it is, and said
/// on the log — H5's write-once), hold the whole to [`ENTRIES_MAX`]
/// (the oldest key going first, the smallest key of the set), and
/// rename the new file into place. The record is a cache of a cache: a
/// write that cannot happen is a missed record, never a failed ask, so
/// this answers whether the file stands with the report it was given,
/// and the caller needs no answer of it.
pub fn note(home: &Path, plugin: &str, code_sha256: &str, entry: &CacheEntry) -> bool {
    if !plugin_shape(plugin)
        || !door::sha_shape(code_sha256)
        || !door::entry_shape(&entry.name)
        || !door::sha_shape(&entry.sha256)
        || !entry.name.starts_with(&format!("{code_sha256}-"))
    {
        return false;
    }
    let path = record_path(home, plugin);
    let mut entries = read_text(&path)
        .and_then(|text| parse(&text))
        .unwrap_or_default();
    if decide(entries.get(code_sha256), entry) == Note::Refused {
        eprintln!(
            "tehas: a report named {} with another sha256 than the one core keeps; the record stands as it was",
            entry.name
        );
        return false;
    }
    entries.insert(code_sha256.to_string(), entry.clone());
    while entries.len() > ENTRIES_MAX {
        let oldest = match entries.first_key_value() {
            Some((key, _)) => key.clone(),
            None => break,
        };
        entries.remove(&oldest);
    }
    let dir = path.parent().expect("the path names a file");
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let temp = dir.join(format!(".{RECORD_FILE}.new-{}", std::process::id()));
    let mut file = match fs::File::create(&temp) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let text = format(&entries);
    if file
        .write_all(text.as_bytes())
        .and_then(|()| file.sync_all())
        .is_err()
    {
        drop(file);
        let _ = fs::remove_file(&temp);
        return false;
    }
    drop(file);
    if fs::set_permissions(&temp, std::os::unix::fs::PermissionsExt::from_mode(0o600)).is_err() {
        let _ = fs::remove_file(&temp);
        return false;
    }
    if fs::rename(&temp, &path).is_err() {
        let _ = fs::remove_file(&temp);
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code_sha() -> String {
        crate::sum::sha256_hex(b"the audited component bytes")
    }

    fn entry_for(key: &str) -> CacheEntry {
        CacheEntry {
            name: format!("{key}-0123456789abcdef.cwasm"),
            sha256: crate::sum::sha256_hex(b"the kept compile"),
        }
    }

    /// The round trip: what is written reads back entry for entry; an
    /// empty map writes the empty set, which reads as no record rather
    /// than a file of a shape no reader would have written.
    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let key = code_sha();
        let mut entries = BTreeMap::new();
        entries.insert(key.clone(), entry_for(&key));
        let text = format(&entries);
        assert_eq!(parse(&text), Some(entries));
    }

    /// Every shape the reader refuses is no record at all: not a file,
    /// an api of another world, a key that is no sha256, an entry name
    /// of another form, a sha of another form, and a name that is not
    /// the child of its own key — the lie a hostile writer would tell
    /// to make the operator read another bytes' entry.
    #[test]
    fn a_file_of_another_shape_is_no_record() {
        let key = code_sha();
        let good = entry_for(&key);
        for bad in [
            String::new(),
            "{}".to_string(),
            r#"{"api":2,"entries":{}}"#.to_string(),
            r#"{"api":1,"entries":[]}"#.to_string(),
            format!(
                r#"{{"api":1,"entries":{{"nope":{{"name":"{good_name}","sha256":"{good_sha}"}}}}}}"#,
                good_name = good.name,
                good_sha = good.sha256,
            ),
            format!(
                r#"{{"api":1,"entries":{{"{key}":{{"name":"rubbish","sha256":"{good_sha}"}}}}}}"#,
                good_sha = good.sha256,
            ),
            format!(
                r#"{{"api":1,"entries":{{"{key}":{{"name":"{good_name}","sha256":"deadbeef"}}}}}}"#,
                good_name = good.name,
            ),
            // The name of another key's entry under this one.
            format!(
                r#"{{"api":1,"entries":{{"{key}":{{"name":"{}-0123456789abcdef.cwasm","sha256":"{good_sha}"}}}}}}"#,
                crate::sum::sha256_hex(b"another component"),
                good_sha = good.sha256,
            ),
            // More entries than the record may hold.
            format!(
                r#"{{"api":1,"entries":{{{}}}}}"#,
                (0..ENTRIES_MAX + 1)
                    .map(|i| format!(
                        r#""{}":{{"name":"{}-0123456789abcdef.cwasm","sha256":"{}"}}"#,
                        crate::sum::sha256_hex(i.to_string().as_bytes()),
                        crate::sum::sha256_hex(i.to_string().as_bytes()),
                        good.sha256,
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            ),
        ] {
            assert_eq!(parse(&bad), None, "{bad}");
        }
    }

    /// The whole file over the bound is no record: it is never read
    /// whole into memory.
    #[test]
    fn a_record_past_its_bound_is_no_record() {
        let home = fresh_home("bound");
        let key = code_sha();
        let dir = record_path(&home, "a").parent().unwrap().to_path_buf();
        fs::create_dir_all(&dir).expect("the plugin's directory");
        let mut text = format(&{
            let mut entries = BTreeMap::new();
            entries.insert(key.clone(), entry_for(&key));
            entries
        });
        while text.len() <= RECORD_MAX {
            text.push(' ');
        }
        fs::write(record_path(&home, "a"), text).expect("the grown file");
        assert_eq!(look(&home, "a", &key), None, "the grown file was read");
        let _ = fs::remove_dir_all(&home);
    }

    /// The note and the look, over the disk: a plugin with no file has
    /// no record; a note of a reported entry is carried by the look of
    /// the same bytes; the note of a lie of a shape never lands.
    #[test]
    fn a_note_lands_and_the_next_ask_carries_it() {
        let home = fresh_home("note");
        let key = code_sha();
        assert_eq!(look(&home, "a", &key), None, "a fresh home has records");
        let good = entry_for(&key);
        assert!(note(&home, "a", &key, &good), "the note did not land");
        assert_eq!(look(&home, "a", &key), Some(good.clone()));
        // The note of the same report again repeats what stands: the
        // record is unchanged and the note says it landed.
        assert!(note(&home, "a", &key, &good), "the repeat note failed");
        assert_eq!(look(&home, "a", &key), Some(good.clone()));
        // Lies of every shape are refused before the file is touched.
        assert!(!note(&home, "a", "nope", &good), "a key lie landed");
        assert!(
            !note(
                &home,
                "a",
                &key,
                &CacheEntry {
                    name: "../escape.cwasm".to_string(),
                    ..good.clone()
                }
            ),
            "a name lie landed"
        );
        assert!(
            !note(
                &home,
                "a",
                &key,
                &CacheEntry {
                    name: format!(
                        "{}-0123456789abcdef.cwasm",
                        crate::sum::sha256_hex(b"other")
                    ),
                    ..good.clone()
                }
            ),
            "a borrowed name landed"
        );
        assert!(
            !note(&home, "../escape", &key, &good),
            "a plugin name of a path landed"
        );
        // The file is the plugin's own to core: 0600.
        let mode = {
            use std::os::unix::fs::PermissionsExt;
            fs::metadata(record_path(&home, "a"))
                .expect("the record stands")
                .permissions()
                .mode()
        };
        assert_eq!(mode & 0o777, 0o600, "the record is not 0600");
        let _ = fs::remove_dir_all(&home);
    }

    /// The record is write-once per entry name (H5): a second report
    /// that names an already-recorded entry with another sha256 is the
    /// shape of tampering, not of a fresh compile — the same engine
    /// and config reproduce the recorded sha256. It lands nowhere:
    /// the note says it did not, the reading that refuses it is
    /// `decide`'s `Refused` (the one condition the refusal is said
    /// under), and the first sha256 core was told stands unchanged. A
    /// report of a different entry of the same key, a new
    /// compatibility tag, is not that shape and stands in its place.
    #[test]
    fn a_second_report_of_another_sha256_for_the_same_name_changes_nothing() {
        let home = fresh_home("write-once");
        let key = code_sha();
        let good = entry_for(&key);
        assert!(note(&home, "a", &key, &good));
        let lie = CacheEntry {
            sha256: "f".repeat(64),
            ..good.clone()
        };
        assert_eq!(
            decide(Some(&good), &lie),
            Note::Refused,
            "the lying report read as a fresh entry"
        );
        assert_eq!(
            decide(Some(&good), &good),
            Note::Kept,
            "a repeat read as new"
        );
        assert!(!note(&home, "a", &key, &lie), "the lying report landed");
        assert_eq!(
            look(&home, "a", &key),
            Some(good.clone()),
            "the lying report overwrote the record"
        );
        // Another entry of the same key: a new compatibility tag, a
        // different file. Not the refused shape; it stands.
        let other = CacheEntry {
            name: format!("{key}-fedcba9876543210.cwasm"),
            sha256: "e".repeat(64),
        };
        assert_eq!(
            decide(Some(&good), &other),
            Note::Stored,
            "a fresh entry read as the refused shape"
        );
        assert!(
            note(&home, "a", &key, &other),
            "the fresh entry note failed"
        );
        assert_eq!(look(&home, "a", &key), Some(other));
        let _ = fs::remove_dir_all(&home);
    }

    /// The record holds to its entry bound: the thirty-third note takes
    /// the smallest key with it, and nothing else went.
    #[test]
    fn the_record_holds_to_its_entry_bound() {
        let home = fresh_home("bound-entries");
        for i in 0..ENTRIES_MAX + 1 {
            let key = crate::sum::sha256_hex(i.to_string().as_bytes());
            assert!(note(&home, "a", &key, &entry_for(&key)), "{i} did not land");
        }
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        let entries = parse(&text).expect("the record reads");
        assert_eq!(entries.len(), ENTRIES_MAX, "the bound did not hold");
        // Each note that fills the file takes the smallest key of the
        // set with it, so of the 33 keys the smallest is the one gone.
        let smallest = (0..=ENTRIES_MAX)
            .map(|i| crate::sum::sha256_hex(i.to_string().as_bytes()))
            .min()
            .expect("a smallest key");
        assert_eq!(look(&home, "a", &smallest), None, "the oldest key stood");
        let last = crate::sum::sha256_hex(ENTRIES_MAX.to_string().as_bytes());
        assert!(look(&home, "a", &last).is_some(), "the newest went");
        let _ = fs::remove_dir_all(&home);
    }

    /// A home of its own for one test, named by a counter and the
    /// process, so the tests of one run never meet in one directory.
    fn fresh_home(what: &str) -> PathBuf {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static MADE: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tehas-cache-{what}-{}-{}",
            std::process::id(),
            MADE.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the test's home");
        dir
    }
}
