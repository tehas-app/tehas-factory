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
//! same name, said on the log. A name stands whole beside the names of
//! its own component bytes — a new compatibility tag is a new name and
//! lands as the first word of it, and no report of another name ever
//! replaces or removes a name that stands: the rotation of names that
//! would make room for a planted entry is refused at both ends, here
//! and at the door, where a report must name the very bytes of the ask
//! that produced it. The bounds of the record are kept by refusal,
//! never by eviction: the file holds at most [`ENTRIES_MAX`] entries
//! and one component's key at most [`door::ENTRY_NAMES_MAX`] names,
//! one per engine build kept, and a fresh name past either is refused
//! and said on the log — the shape of a flood aimed at the records
//! that stand, answered as the plant is: nothing core holds moves. The
//! same engine and config compile the same bytes to the same entry, so
//! an honest recompile reproduces the recorded sha256; a report of
//! another one is the shape of tampering, and it loses nothing core
//! holds.
//!
//! The record is kept to its bounds by refusal, and kept live by
//! [pruning][align] on facts only core knows, so it cannot fill up for
//! good as a plugin ages. The file is stamped with the operator's build
//! as core reads it from the installed program, and [align] before an
//! ask drops every record when that stamp differs: entries another
//! build wrote are no entries of this one. When the sha256 core took
//! of the component bytes it read at the pin stands under no record of
//! the file, the release those records answer for is gone, and align
//! drops the records of every other sha. No reported word prunes
//! anything: the two facts are core's own reads, the program's bytes
//! and the pin's bytes, and a hostile operator names neither.
//! Write-once holds within one stamp and pin, and a fresh key is
//! trust-on-first-use the way a first record always is.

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

/// The most entries one record file may hold. Past it a fresh name is
/// refused and said on the log: no report evicts a name that stands,
/// and a full record costs the refused bytes a compile, never an ask.
pub const ENTRIES_MAX: usize = 32;

/// The shape of the stamp: the sha256 of the operator program's bytes,
/// or empty for a build core could not read (the door is down whenever
/// the program is not there, and an empty stamp answers to no
/// readable one).
fn stamp_shape(text: &str) -> bool {
    text.is_empty() || door::sha_shape(text)
}

/// The file as it is written: the stamp of the operator's build as
/// core read it, and one record per entry name, the name its own key.
/// The name is the sha256 of the component bytes and the engine's
/// compatibility tag, so a rebuilt engine's entry stands beside the
/// old one's, and no report of another name can move it.
pub fn format(operator: &str, entries: &BTreeMap<String, CacheEntry>) -> String {
    let body = entries
        .iter()
        .map(|(name, e)| {
            (
                name.clone(),
                serde_json::json!({ "name": e.name, "sha256": e.sha256 }),
            )
        })
        .collect::<serde_json::Map<String, Value>>();
    let file = serde_json::json!({ "api": 1, "operator": operator, "entries": body });
    serde_json::to_string(&file).unwrap_or_default()
}

/// The file's text, read back: the stamp it carries, every key the
/// shape of an entry name, every entry an entry name and a sha256 of
/// the shape the door allows, and the name the key itself — the record
/// says nothing of a name that the file does not keep whole. A file of
/// another shape, or a single line of it, reads as no record at all:
/// the ask carries nothing, the operator recompiles, and nothing is
/// lost. A file with no stamp, or a stamp of another shape, is that
/// kind of file: a record predating the stamp, or of a hand that read
/// the build wrong, keeps no standing.
pub fn parse(text: &str) -> Option<(String, BTreeMap<String, CacheEntry>)> {
    let v: Value = serde_json::from_str(text).ok()?;
    if v.get("api")? != 1 {
        return None;
    }
    let operator = v.get("operator")?.as_str()?;
    if !stamp_shape(operator) {
        return None;
    }
    let entries = v.get("entries")?.as_object()?;
    if entries.is_empty() || entries.len() > ENTRIES_MAX {
        return None;
    }
    let mut out = BTreeMap::new();
    for (name, e) in entries {
        if !door::entry_shape(name) {
            return None;
        }
        let held = e.get("name")?.as_str()?;
        let sha256 = e.get("sha256")?.as_str()?;
        if held != name || !door::sha_shape(sha256) {
            return None;
        }
        out.insert(
            name.clone(),
            CacheEntry {
                name: name.clone(),
                sha256: sha256.to_string(),
            },
        );
    }
    Some((operator.to_string(), out))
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

/// The records the asker carries for one plugin's component bytes:
/// every entry the operator kept for them, when the record file says
/// there is one. Every name standing under the component's hash
/// answers, in the record's own order, at most the set's bound: the
/// door vouches only for the names it expects, and the operator
/// deserializes only the one whose compatibility tag is its engine's
/// — no name matching is no record, and a carried name the door does
/// not know costs that ask a compile, never a deserialization. After
/// an engine rebuild the old tag's name stands beside the new one's,
/// and every one of them rides so the engine finds its own among them
/// (H4). An empty set for a plugin that never stored, a record that
/// cannot be read, and every shape the reader refuses.
pub fn records(home: &Path, plugin: &str, code_sha256: &str) -> Vec<CacheEntry> {
    if !plugin_shape(plugin) || !door::sha_shape(code_sha256) {
        return Vec::new();
    }
    let Some(text) = read_text(&record_path(home, plugin)) else {
        return Vec::new();
    };
    let child = format!("{code_sha256}-");
    parse(&text)
        .unwrap_or_default()
        .1
        .into_values()
        .filter(|e| e.name.starts_with(&child))
        .take(door::ENTRY_NAMES_MAX)
        .collect()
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

/// The operator program's name, in the home's `libexec`: the one file
/// the instance's operator unit ExecStarts as the door
/// (`host/plugins/tehas-op.service`).
pub const OPERATOR_PROGRAM: &str = "tehas-operator";

/// The operator's build as core sees it: the sha256 of the bytes of
/// [`OPERATOR_PROGRAM`] in the home's `libexec`, streamed through
/// [`crate::sum::sha256_hex_read`]. Core reads the installed program
/// itself, and never the door's own word for a version: the operator
/// answers asks, and any version it said of itself it could lie
/// about. It cannot lie about these bytes — its unit runs its user
/// with `ProtectSystem=strict` and the program's directory bound
/// read-only, so no code the operator runs can replace the file the
/// stamp is taken of, and only the account that installed it writes
/// there. None when the file is not there or does not read: the door
/// is down whenever the program is not, and a build core cannot read
/// stamps nothing.
pub fn operator_stamp(home: &Path) -> Option<String> {
    let mut file = fs::File::open(home.join("libexec").join(OPERATOR_PROGRAM)).ok()?;
    crate::sum::sha256_hex_read(&mut file)
}

/// Bring the record file to what core knows of its own, before the ask
/// of these bytes goes out. Two facts prune it, and core holds both
/// itself: the [`operator_stamp`] of the installed program, and the
/// sha256 core took of the component bytes it read at the pin — never
/// a sha or a version an operator's report carried, which prune
/// nothing.
///
/// The stamp decides first: a file stamped by another build is no
/// record of this one, and every record goes with it — entries another
/// build's engine wrote answer to that build's words, and the file
/// would fill up for good otherwise. Then the pin: when these bytes'
/// sha256 stands under no record of the file, the plugin's component
/// has moved past everything the file keeps, and the records of every
/// other sha go with the release they answer for. A fresh key lands on
/// first use the way a first record always does, and write-once holds
/// within one stamp and one pin: this call drops whole keys by core's
/// own facts and never moves a standing name's sha256, which no report
/// can do either.
pub fn align(home: &Path, plugin: &str, code_sha256: &str, operator: &str) {
    if !plugin_shape(plugin) || !door::sha_shape(code_sha256) || !stamp_shape(operator) {
        return;
    }
    let path = record_path(home, plugin);
    let Some(text) = read_text(&path) else {
        return;
    };
    let (stamp, entries) = match parse(&text) {
        Some(got) => got,
        None => {
            // A file no reader wrote answers no ask already; it goes
            // before the ask is sent, so the next note starts clean.
            let _ = fs::remove_file(&path);
            return;
        }
    };
    // An empty stamp is a build core could not read, not a build
    // known to differ: it drops nothing on the stamp rule. The pin
    // rule below still holds — it is core's own read either way.
    if !operator.is_empty() && stamp != operator {
        let _ = fs::remove_file(&path);
        return;
    }
    let child = format!("{code_sha256}-");
    if entries.keys().any(|k| k.starts_with(&child)) {
        return;
    }
    let _ = fs::remove_file(&path);
}

/// Note the entry the operator reported for one plugin's component
/// bytes, so the next ask of them carries its record: read the file,
/// stamp it with `operator` (the [`operator_stamp`] core read of the
/// installed program — a file standing under another stamp is no
/// record of this build and starts empty, the same dropping [align]
/// does), set this entry unless a record of this name already stands
/// with another sha256 within this stamp (then the note is refused,
/// kept as it is, and said on the log — H5's write-once), let a name
/// that does not stand yet land only while the file holds fewer than
/// [`ENTRIES_MAX`] entries and this key fewer than
/// [`door::ENTRY_NAMES_MAX`] names (past either the fresh name is
/// refused and said on the log: the bounds hold by refusal, and no
/// report evicts a name that stands), and rename the new file into
/// place. The record is a cache of a cache: a write that cannot happen
/// is a missed record, never a failed ask, so this answers whether the
/// file stands with the report it was given, and the caller needs no
/// answer of it.
pub fn note(
    home: &Path,
    plugin: &str,
    code_sha256: &str,
    operator: &str,
    entry: &CacheEntry,
) -> bool {
    if !plugin_shape(plugin)
        || !door::sha_shape(code_sha256)
        || !stamp_shape(operator)
        || !door::entry_shape(&entry.name)
        || !door::sha_shape(&entry.sha256)
        || !entry.name.starts_with(&format!("{code_sha256}-"))
    {
        return false;
    }
    let path = record_path(home, plugin);
    let (stamp, mut entries) = read_text(&path)
        .and_then(|text| parse(&text))
        .unwrap_or_default();
    if stamp != operator {
        // Another build wrote these, or no build did: none of them
        // stands for this one, and this entry is the first word of it.
        entries = BTreeMap::new();
    }
    match decide(entries.get(&entry.name), entry) {
        Note::Refused => {
            eprintln!(
                "tehas: a report named {} with another sha256 than the one core keeps; the record stands as it was",
                entry.name
            );
            return false;
        }
        Note::Stored => {
            // A name core has never been told. It lands whole beside
            // the names that stand, or it does not land at all: a
            // flood of fresh names is the shape of a hand aiming at
            // the records that stand — before the caps stood, it grew
            // the file past its bound, eviction took the honest record
            // as the smallest, and the plant rode in under the name.
            let child = format!("{code_sha256}-");
            if entries.keys().filter(|k| k.starts_with(&child)).count() >= door::ENTRY_NAMES_MAX {
                eprintln!(
                    "tehas: a report named {} under a key that holds its whole set of names; the fresh name is refused, and nothing core holds moves",
                    entry.name
                );
                return false;
            }
            if entries.len() >= ENTRIES_MAX {
                eprintln!(
                    "tehas: a report named {} and the record holds its whole bound of entries; the fresh name is refused, and nothing core holds moves",
                    entry.name
                );
                return false;
            }
        }
        // What already stands with these very bytes' sha256 repeats
        // itself: the note lands as it is, growing nothing.
        Note::Kept => {}
    }
    entries.insert(entry.name.clone(), entry.clone());
    let dir = path.parent().expect("the path names a file");
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let temp = dir.join(format!(".{RECORD_FILE}.new-{}", std::process::id()));
    let mut file = match fs::File::create(&temp) {
        Ok(f) => f,
        Err(_) => return false,
    };
    let text = format(operator, &entries);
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

    /// One build's stamp, as core would read it off the installed
    /// program; `other_stamp` is the next build's.
    fn stamp() -> String {
        crate::sum::sha256_hex(b"operator build one")
    }

    fn other_stamp() -> String {
        crate::sum::sha256_hex(b"operator build two")
    }

    /// The round trip: what is written reads back stamp and entry for
    /// entry; an empty map writes the empty set, which reads as no
    /// record rather than a file of a shape no reader would have
    /// written.
    #[test]
    fn a_record_reads_back_as_it_was_written() {
        let key = code_sha();
        let good = entry_for(&key);
        let mut entries = BTreeMap::new();
        entries.insert(good.name.clone(), good);
        let text = format(&stamp(), &entries);
        assert_eq!(parse(&text), Some((stamp(), entries)));
    }

    /// Every shape the reader refuses is no record at all: not a file,
    /// an api of another world, no stamp or a stamp of another shape,
    /// a key that is no entry's name, a name that is not its own key,
    /// a sha of another form, and an entry named for another
    /// component's hash kept under this one's name — the lie a hostile
    /// writer would tell to make the operator read another bytes'
    /// entry.
    #[test]
    fn a_file_of_another_shape_is_no_record() {
        let key = code_sha();
        let good = entry_for(&key);
        let head = format!(
            r#"{{"api":1,"operator":"{stamp}","entries":{{"#,
            stamp = stamp()
        );
        for bad in [
            String::new(),
            "{}".to_string(),
            r#"{"api":2,"entries":{}}"#.to_string(),
            // A record predating the stamp, and a stamp that is none.
            format!(
                r#"{{"api":1,"entries":{{"{good_name}":{{"name":"{good_name}","sha256":"{good_sha}"}}}}}}"#,
                good_name = good.name,
                good_sha = good.sha256,
            ),
            format!(
                r#"{{"api":1,"operator":"nope","entries":{{"{good_name}":{{"name":"{good_name}","sha256":"{good_sha}"}}}}}}"#,
                good_name = good.name,
                good_sha = good.sha256,
            ),
            format!(
                r#"{{"api":1,"operator":"{good_sha}","entries":{{"nope":{{"name":"{good_name}","sha256":"{good_sha}"}}}}}}"#,
                good_name = good.name,
                good_sha = good.sha256,
            ),
            format!(
                r#"{head}"{good_name}":{{"name":"rubbish","sha256":"{good_sha}"}}}}}}"#,
                good_name = good.name,
                good_sha = good.sha256,
            ),
            format!(
                r#"{head}"{good_name}":{{"name":"{good_name}","sha256":"deadbeef"}}}}}}"#,
                good_name = good.name,
            ),
            // The entry of another key's bytes under this one's name:
            // the record keeps each name whole, key and entry one.
            {
                let other = format!(
                    "{}-0123456789abcdef.cwasm",
                    crate::sum::sha256_hex(b"another component")
                );
                format!(
                    r#"{head}"{good_name}":{{"name":"{other}","sha256":"{good_sha}"}}}}}}"#,
                    good_name = good.name,
                    good_sha = good.sha256,
                )
            },
            // More entries than the record may hold.
            format!(
                "{head}{}",
                (0..ENTRIES_MAX + 1)
                    .map(|i| {
                        let name = format!(
                            "{}-0123456789abcdef.cwasm",
                            crate::sum::sha256_hex(i.to_string().as_bytes())
                        );
                        format!(
                            r#""{name}":{{"name":"{name}","sha256":"{sha}"}}"#,
                            sha = good.sha256
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            ) + "}}",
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
        let mut text = format(&stamp(), &{
            let mut entries = BTreeMap::new();
            entries.insert(key.clone(), entry_for(&key));
            entries
        });
        while text.len() <= RECORD_MAX {
            text.push(' ');
        }
        fs::write(record_path(&home, "a"), text).expect("the grown file");
        assert!(
            records(&home, "a", &key).is_empty(),
            "the grown file was read"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// The note and the look, over the disk: a plugin with no file has
    /// no record; a note of a reported entry is carried by the look of
    /// the same bytes; the note of a lie of a shape never lands.
    #[test]
    fn a_note_lands_and_the_next_ask_carries_it() {
        let home = fresh_home("note");
        let key = code_sha();
        assert!(
            records(&home, "a", &key).is_empty(),
            "a fresh home has records"
        );
        let good = entry_for(&key);
        assert!(
            note(&home, "a", &key, &stamp(), &good),
            "the note did not land"
        );
        assert_eq!(records(&home, "a", &key), vec![good.clone()]);
        // The note of the same report again repeats what stands: the
        // record is unchanged and the note says it landed.
        assert!(
            note(&home, "a", &key, &stamp(), &good),
            "the repeat note failed"
        );
        assert_eq!(records(&home, "a", &key), vec![good.clone()]);
        // Lies of every shape are refused before the file is touched.
        assert!(
            !note(&home, "a", "nope", &stamp(), &good),
            "a key lie landed"
        );
        assert!(
            !note(&home, "a", &key, "nope", &good),
            "a stamp of no shape landed"
        );
        assert!(
            !note(
                &home,
                "a",
                &key,
                &stamp(),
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
                &stamp(),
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
            !note(&home, "../escape", &key, &stamp(), &good),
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
    /// compatibility tag, is not that shape: it stands whole beside
    /// the names already held, and removes nothing.
    #[test]
    fn a_second_report_of_another_sha256_for_the_same_name_changes_nothing() {
        let home = fresh_home("write-once");
        let key = code_sha();
        let good = entry_for(&key);
        assert!(note(&home, "a", &key, &stamp(), &good));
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
        assert!(
            !note(&home, "a", &key, &stamp(), &lie),
            "the lying report landed"
        );
        assert_eq!(
            records(&home, "a", &key),
            vec![good.clone()],
            "the lying report overwrote the record"
        );
        // Another entry of the same key: a new compatibility tag, a
        // different name, no record of which stands yet. Not the
        // refused shape; it lands beside the first, whole.
        let other = CacheEntry {
            name: format!("{key}-fedcba9876543210.cwasm"),
            sha256: "e".repeat(64),
        };
        assert_eq!(
            decide(None, &other),
            Note::Stored,
            "a fresh entry read as the refused shape"
        );
        assert!(
            note(&home, "a", &key, &stamp(), &other),
            "the fresh entry note failed"
        );
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        let entries = parse(&text).expect("the record reads").1;
        assert_eq!(
            entries.get(&good.name),
            Some(&good),
            "the new name moved the first record"
        );
        assert_eq!(entries.get(&other.name), Some(&other));
        // The ask carries every name the key holds, the record's own
        // order: the honest first name and the fresh tag beside it.
        assert_eq!(records(&home, "a", &key), vec![good.clone(), other]);
        let _ = fs::remove_dir_all(&home);
    }

    /// The rotation the re-read names is refused at both ends: a
    /// report naming another component's hash is refused outright, and
    /// the two-step rotation — a fake name under this key first, then
    /// the real name with a planted sha256 — leaves the genuine record
    /// whole. The fake name can no more replace the honest record than
    /// a planted sha can re-write it: one name, one sha256, kept from
    /// the first word core was told of it.
    #[test]
    fn the_rotation_of_names_leaves_the_genuine_record_whole() {
        let home = fresh_home("rotate");
        let key = code_sha();
        let good = entry_for(&key);
        assert!(
            note(&home, "a", &key, &stamp(), &good),
            "the honest record went"
        );
        // A report naming another component's hash: no child of this
        // key, and it lands nowhere.
        assert!(
            !note(
                &home,
                "a",
                &key,
                &stamp(),
                &CacheEntry {
                    name: format!(
                        "{}-0123456789abcdef.cwasm",
                        crate::sum::sha256_hex(b"another component")
                    ),
                    sha256: "f".repeat(64),
                }
            ),
            "a name under another key landed"
        );
        // Step one of the rotation: a fake tag under this key, with a
        // sha of the attacker's naming. A name core had never been
        // told: it lands, as the first word of that name — and moves
        // nothing that stands.
        let fake = CacheEntry {
            name: format!("{key}-0000000000000000.cwasm"),
            sha256: "d".repeat(64),
        };
        assert!(
            note(&home, "a", &key, &stamp(), &fake),
            "the first word of a new name did not land"
        );
        // Step two: the honest name with a planted sha. The name's
        // write-once sha stands: the plant is refused, said on the log.
        let plant = CacheEntry {
            sha256: "e".repeat(64),
            ..good.clone()
        };
        assert_eq!(
            decide(Some(&good), &plant),
            Note::Refused,
            "the planted sha read as a fresh entry"
        );
        assert!(
            !note(&home, "a", &key, &stamp(), &plant),
            "the planted sha landed"
        );
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        let entries = parse(&text).expect("the record reads").1;
        assert_eq!(
            entries.get(&good.name),
            Some(&good),
            "the rotation moved the genuine record"
        );
        assert_eq!(entries.get(&fake.name), Some(&fake));
        assert_eq!(entries.len(), 2, "the rotation added or lost records");
        let _ = fs::remove_dir_all(&home);
    }

    /// The record holds to its entry bound by refusal: the
    /// thirty-third fresh name is refused and said on the log, and
    /// every name that stands, the smallest key with them, stands on.
    #[test]
    fn the_record_refuses_a_new_name_past_its_bound() {
        let home = fresh_home("bound-entries");
        for i in 0..ENTRIES_MAX {
            let key = crate::sum::sha256_hex(i.to_string().as_bytes());
            assert!(
                note(&home, "a", &key, &stamp(), &entry_for(&key)),
                "{i} did not land"
            );
        }
        let last = crate::sum::sha256_hex(ENTRIES_MAX.to_string().as_bytes());
        assert!(
            !note(&home, "a", &last, &stamp(), &entry_for(&last)),
            "a fresh name landed past the whole bound"
        );
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        let entries = parse(&text).expect("the record reads").1;
        assert_eq!(entries.len(), ENTRIES_MAX, "the bound did not hold");
        // The note that found the file full took nothing with it: the
        // smallest key of the set stands as it did, and the refused
        // name never landed.
        let smallest = (0..ENTRIES_MAX)
            .map(|i| crate::sum::sha256_hex(i.to_string().as_bytes()))
            .min()
            .expect("a smallest key");
        assert!(
            !records(&home, "a", &smallest).is_empty(),
            "a full record evicted the smallest key"
        );
        assert!(
            records(&home, "a", &last).is_empty(),
            "the refused name landed"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// The flood the re-read names is refused at the record: thirty
    /// fresh tags under the honest key, then the honest name with a
    /// planted sha. No report evicts a name that stands: the honest
    /// record keeps its sha and the other key's record keeps itself,
    /// and the fresh names land only to the cap of one key's set —
    /// past it they are refused and said on the log. Before the caps
    /// stood, the flood grew the file past its bound until eviction
    /// took the honest record as the smallest, and the plant rode in
    /// under the name.
    #[test]
    fn a_flood_of_names_under_one_key_moves_no_standing_record() {
        let home = fresh_home("flood");
        let key = code_sha();
        let good = entry_for(&key);
        assert!(
            note(&home, "a", &key, &stamp(), &good),
            "the honest record went"
        );
        let other_key = crate::sum::sha256_hex(b"another component's bytes");
        let other = entry_for(&other_key);
        assert!(
            note(&home, "a", &other_key, &stamp(), &other),
            "the other key's record went"
        );
        // Forty fresh tags under the honest key, each sorting after
        // the honest one, each with a sha of the flood's naming.
        for i in 0..40u32 {
            let fake = CacheEntry {
                name: format!("{key}-ffff{i:012x}.cwasm"),
                sha256: crate::sum::sha256_hex(i.to_string().as_bytes()),
            };
            let landed = note(&home, "a", &key, &stamp(), &fake);
            if i < door::ENTRY_NAMES_MAX as u32 - 1 {
                assert!(
                    landed,
                    "a fresh name within the cap of its key was refused: {i}"
                );
            } else {
                assert!(!landed, "a fresh name landed past the cap of one key: {i}");
            }
        }
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        let entries = parse(&text).expect("the record reads").1;
        assert_eq!(
            entries.get(&good.name),
            Some(&good),
            "the flood moved the honest record"
        );
        assert_eq!(
            entries.get(&other.name),
            Some(&other),
            "the flood took another key's record with it"
        );
        let under_key = entries
            .keys()
            .filter(|k| k.starts_with(&format!("{key}-")))
            .count();
        assert_eq!(
            under_key,
            door::ENTRY_NAMES_MAX,
            "one key holds more names than its cap, or fewer than it may"
        );
        // The plant the flood was for: the honest name with a planted
        // sha. The name's write-once sha stands, flood or no flood.
        let plant = CacheEntry {
            sha256: "e".repeat(64),
            ..good.clone()
        };
        assert!(
            !note(&home, "a", &key, &stamp(), &plant),
            "the planted sha landed after the flood"
        );
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        assert_eq!(
            parse(&text).expect("the record reads").1.get(&good.name),
            Some(&good),
            "the plant rewrote the honest record"
        );
        let carried = records(&home, "a", &key);
        assert!(
            carried.contains(&good),
            "the ask does not carry the honest record"
        );
        assert_eq!(
            carried.len(),
            door::ENTRY_NAMES_MAX,
            "the ask carries another key's names, or fewer than the key holds"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// The ask carries every record the file holds under the
    /// component's hash (H4), so an engine rebuilt beside its old
    /// names still finds its own tag among them: two compatibility
    /// tags for one key land, and the ask carries both, the record's
    /// own order, never one picked from among them by the reader.
    /// Before the set rode, the ask carried the smallest name alone —
    /// the old tag's — and every ask of these bytes compiled again.
    #[test]
    fn the_ask_carries_every_name_the_key_holds() {
        let home = fresh_home("carry");
        let key = code_sha();
        let old = CacheEntry {
            name: format!("{key}-0123456789abcdef.cwasm"),
            sha256: crate::sum::sha256_hex(b"the old engine's compile"),
        };
        let fresh = CacheEntry {
            name: format!("{key}-fedcba9876543210.cwasm"),
            sha256: crate::sum::sha256_hex(b"this engine's compile"),
        };
        assert!(
            note(&home, "a", &key, &stamp(), &old),
            "the old tag did not land"
        );
        assert!(
            note(&home, "a", &key, &stamp(), &fresh),
            "the new tag did not land"
        );
        assert_eq!(
            records(&home, "a", &key),
            vec![old, fresh],
            "the ask does not carry every name the key holds"
        );
        // Nothing of another key rides with them.
        assert!(
            records(&home, "a", &crate::sum::sha256_hex(b"another component")).is_empty(),
            "another key's names rode the ask"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// A fresh pin drops the records of the other shas (J1): every
    /// release makes new component bytes, and a record file that holds
    /// none of them answers to a release the plugin no longer pins.
    /// Align before the ask of the new bytes — whose sha256 is core's
    /// own read of the pin — drops the records of every other sha, so
    /// the file cannot fill up for good through a plugin's releases
    /// and the fresh key lands on first use. The same align on a pin
    /// the file still answers for moves nothing.
    #[test]
    fn a_fresh_pin_drops_the_records_of_the_other_shas() {
        let home = fresh_home("prune-pin");
        let v = stamp();
        let one = crate::sum::sha256_hex(b"release one's bytes");
        let two = crate::sum::sha256_hex(b"release two's bytes");
        assert!(
            note(&home, "a", &one, &v, &entry_for(&one)),
            "one did not land"
        );
        assert!(
            note(&home, "a", &two, &v, &entry_for(&two)),
            "two did not land"
        );
        // The pin moved to bytes the file keeps nothing of: core's own
        // sha, read at the pin. The records of the other shas go.
        let three = crate::sum::sha256_hex(b"release three's bytes");
        align(&home, "a", &three, &v);
        assert!(
            records(&home, "a", &one).is_empty() && records(&home, "a", &two).is_empty(),
            "the stale keys stood under a pin the file keeps nothing of"
        );
        // The fresh key lands on first use, and the next ask carries it.
        assert!(
            note(&home, "a", &three, &v, &entry_for(&three)),
            "the fresh pin's record did not land"
        );
        assert_eq!(records(&home, "a", &three), vec![entry_for(&three)]);
        // Align with a pin the file does answer for drops nothing:
        // the standing records, and the other key's beside them, stay.
        assert!(
            note(&home, "a", &two, &v, &entry_for(&two)),
            "two did not land again"
        );
        align(&home, "a", &three, &v);
        assert_eq!(
            records(&home, "a", &three),
            vec![entry_for(&three)],
            "align moved a record of the pin it asked for"
        );
        assert_eq!(
            records(&home, "a", &two),
            vec![entry_for(&two)],
            "a pin ask moved another standing key"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// An operator version change drops every record (J1): entries
    /// another build wrote answer to that build's words, not this
    /// one's. Align stamps-first: even a pin the file answers for
    /// finds nothing standing once the stamp differs, and the next
    /// note lands the file afresh under the new stamp. A build core
    /// could not read (an empty stamp, the door being down anyway)
    /// drops nothing: an unknown build is no known-different one.
    #[test]
    fn an_operator_version_change_drops_every_record() {
        let home = fresh_home("prune-stamp");
        let (v1, v2) = (stamp(), other_stamp());
        let key = code_sha();
        let other_key = crate::sum::sha256_hex(b"another component's bytes");
        assert!(
            note(&home, "a", &key, &v1, &entry_for(&key)),
            "one did not land"
        );
        assert!(
            note(&home, "a", &other_key, &v1, &entry_for(&other_key)),
            "the other key did not land"
        );
        // The stamp decides before the pin: even asking a sha the file
        // keeps under the old stamp, the whole file goes with it.
        align(&home, "a", &key, &v2);
        assert!(
            records(&home, "a", &key).is_empty() && records(&home, "a", &other_key).is_empty(),
            "another build's records stood under this build's stamp"
        );
        // The build lands afresh from the next word.
        assert!(
            note(&home, "a", &key, &v2, &entry_for(&key)),
            "the new build's record did not land"
        );
        assert_eq!(records(&home, "a", &key), vec![entry_for(&key)]);
        // A build core cannot read is no known-different build: align
        // keeps what stands. (The door is down whenever the program is
        // not there, so no ask of this moment carries anything anyway.)
        align(&home, "a", &key, "");
        assert_eq!(
            records(&home, "a", &key),
            vec![entry_for(&key)],
            "an unread build was taken for a different one"
        );
        // The note's own half of the same rule: a note of another
        // build starts the file fresh with its word, and the records
        // of the other stamp do not stand beside it.
        assert!(
            note(&home, "a", &other_key, &v1, &entry_for(&other_key)),
            "the other build's note did not land"
        );
        assert!(
            records(&home, "a", &key).is_empty(),
            "a note of another build left its records standing"
        );
        assert_eq!(records(&home, "a", &other_key), vec![entry_for(&other_key)]);
        let _ = fs::remove_dir_all(&home);
    }

    /// A forged report evicts no standing record within one version
    /// and pin (J1, holding H1 closed under the new pruning): align
    /// prunes only on the two facts core reads itself, and a flood of
    /// fresh names and a planted sha leave it all unmoved. The flood
    /// lands its names to the cap of its key, the plant is refused by
    /// write-once, align on the honest pin drops nothing — and after
    /// the flood the honest record still answers the ask beside the
    /// names that landed.
    #[test]
    fn a_forged_report_moves_no_standing_record_within_one_stamp_and_pin() {
        let home = fresh_home("prune-flood");
        let v = stamp();
        let key = code_sha();
        let good = entry_for(&key);
        assert!(note(&home, "a", &key, &v, &good), "the honest record went");
        // Thirty fresh tags under the honest key, then a planted sha
        // for the honest name: the bounds of refusal hold, and the
        // standing name keeps its sha (the shape of the flood law).
        for i in 0..30u32 {
            let fake = CacheEntry {
                name: format!("{key}-eeee{i:012x}.cwasm"),
                sha256: crate::sum::sha256_hex(i.to_string().as_bytes()),
            };
            let landed = note(&home, "a", &key, &v, &fake);
            if i < door::ENTRY_NAMES_MAX as u32 - 1 {
                assert!(landed, "a fresh name within the cap was refused: {i}");
            } else {
                assert!(!landed, "a fresh name landed past the cap: {i}");
            }
        }
        let plant = CacheEntry {
            sha256: "e".repeat(64),
            ..good.clone()
        };
        assert!(
            !note(&home, "a", &key, &v, &plant),
            "the planted sha landed"
        );
        // The align of the honest pin's own ask: nothing core knows has
        // moved, so nothing core holds does.
        align(&home, "a", &key, &v);
        let carried = records(&home, "a", &key);
        assert!(
            carried.contains(&good),
            "the flood moved the honest record from the ask"
        );
        assert_eq!(
            carried.len(),
            door::ENTRY_NAMES_MAX,
            "align pruned within one stamp and pin, or the cap did not hold"
        );
        // And the plant stays refused after the align: write-once holds
        // within one stamp and pin.
        assert!(
            !note(&home, "a", &key, &v, &plant),
            "the planted sha landed after the align"
        );
        let text = read_text(&record_path(&home, "a")).expect("the record stands");
        assert_eq!(
            parse(&text).expect("the record reads").1.get(&good.name),
            Some(&good),
            "the plant rewrote the honest record after the align"
        );
        let _ = fs::remove_dir_all(&home);
    }

    /// The stamp of the installed program is what core reads: the file
    /// in the home's `libexec`, byte for byte — the bytes the operator
    /// runs are the bytes the stamp answers to, and a replaced program
    /// stamps differently. The stamp is never the door's word: the
    /// operator that answers asks could say any version of itself.
    #[test]
    fn the_operator_stamp_is_core_read_of_the_installed_program() {
        let home = fresh_home("stamp");
        // No program: no stamp, and the door is down anyway.
        assert_eq!(operator_stamp(&home), None);
        let dir = home.join("libexec");
        fs::create_dir_all(&dir).expect("the libexec of the test's home");
        let program = dir.join(OPERATOR_PROGRAM);
        fs::write(&program, b"the first build").expect("the program stands");
        let first = operator_stamp(&home).expect("the stamp of the standing program");
        assert_eq!(first, crate::sum::sha256_hex(b"the first build"));
        // The same bytes answer the same stamp; a replaced build does
        // not — and it is the bytes, not the door's word, that decide.
        assert_eq!(operator_stamp(&home), Some(first.clone()));
        fs::write(&program, b"the second build").expect("the build is replaced");
        assert_ne!(
            operator_stamp(&home),
            Some(first),
            "a replaced build stamped the same as the old"
        );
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
