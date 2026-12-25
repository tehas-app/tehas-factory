//! The two files of a release: what older hosts read, what a host that went
//! back and came forward holds, and what the check before the signing
//! refuses.

use super::super::{External, Needs, Origin, Vendor, Wasm, WORLD_PLUGIN};
use super::*;
use serde::Serialize;

/// The fields of the released readers, by tag and struct.
const RELEASED: &str = include_str!("released-fields.txt");

/// The fields the reader of `tag` knows of the struct `of`.
fn released(tag: &str, of: &str) -> Vec<&'static str> {
    let line = format!("{tag} {of}: ");
    RELEASED
        .lines()
        .find_map(|l| l.strip_prefix(&line))
        .unwrap_or_else(|| panic!("no {line}"))
        .split(' ')
        .collect()
}

/// The names of the fields `of` writes, in order.
fn fields(of: &impl Serialize) -> Vec<String> {
    let value = serde_json::to_value(of).expect("it writes");
    let mut names: Vec<String> = value.as_object().expect("fields").keys().cloned().collect();
    names.sort_unstable();
    names
}

fn commit(c: char) -> String {
    c.to_string().repeat(40)
}

/// An entry in the form of 2.1.
fn entry(at: char) -> Entry {
    let text = format!(
        r#"{{"repo": "acme/board", "commit": "{}", "version": "1.0.0",
        "dist_sha256": "{}", "manifest_sha256": "{}", "vendor": {{}}, "wasm": {{}},
        "grants": ["view"], "policy": "{WORLD_PLUGIN}@2.0.0", "tests": "passed",
        "blessed": false, "state": "vetted", "at": "2026-12-02T00:00:00Z",
        "by": "vet.yml"}}"#,
        commit(at),
        "a".repeat(64),
        "b".repeat(64),
    );
    serde_json::from_str(&text).expect("the entry reads")
}

/// The same with a field only 2.3 reads.
fn external(at: char) -> Entry {
    let source = format!("acme/board@{}", commit(at));
    let wasm = Default::default();
    Entry {
        external: Some(External { wasm, source }),
        ..entry(at)
    }
}

/// A row of `board` in `state`, its entry in the same state.
fn board(state: Word, vetted: Option<Entry>) -> Plugin {
    Plugin {
        name: "board".to_string(),
        about: None,
        repo: None,
        asks: vec!["view".to_string()],
        model: false,
        needs: Needs {
            tehas: "2.1".to_string(),
        },
        state,
        vetted: vetted.map(|e| Entry { state, ..e }),
    }
}

fn of(serial: Serial, rows: Rows) -> VettedList {
    VettedList {
        api: 1,
        about: None,
        serial,
        expires: "2030-01-01T00:00:00Z".to_string(),
        plugins: rows.to_vec(),
    }
}

/// The file of `rows` as the signing job writes it: no null in an entry.
fn list(serial: Serial, rows: Rows) -> Vec<u8> {
    let mut list = serde_json::to_value(of(serial, rows)).expect("the list writes");
    for p in list["plugins"].as_array_mut().expect("rows") {
        if let Some(e) = p["vetted"].as_object_mut() {
            e.retain(|_, v| !v.is_null());
        }
    }
    list.to_string().into_bytes()
}

type Rows<'a> = &'a [Plugin];

/// The check of the rows of both files at serial 2, over a last release at
/// serial 1.
fn checked(new: Rows, old: Rows, last: (Rows, Rows)) -> Result<Serial, String> {
    let (a, b, c, d) = (list(2, new), list(2, old), list(1, last.0), list(1, last.1));
    let files = Files {
        list: &a,
        older: &b,
    };
    let last = Files {
        list: &c,
        older: &d,
    };
    check_release(files, Some(last)).map_err(|w| w.join("; "))
}

fn refused(new: Rows, old: Rows, last: (Rows, Rows), why: &str) {
    let got = checked(new, old, last).expect_err(why);
    assert!(got.contains(why), "{why}: {got}");
}

/// [`FIELDS_OF_2_1`] is the entry of the tags of 2.1, 2.2 reads all of it,
/// and the fields 2.1 does not know are the rest of today's entry. The other
/// objects of the list have the same fields in every released reader, so the
/// check of the older file asks after the entry alone.
#[test]
fn the_older_form_is_the_one_the_released_readers_know() {
    for tag in ["v2.1.0", "v2.1.7"] {
        assert_eq!(released(tag, "Entry"), FIELDS_OF_2_1, "{tag}");
    }
    for tag in ["v2.2.0", "v2.2.1"] {
        let knows = released(tag, "Entry");
        assert!(FIELDS_OF_2_1.iter().all(|f| knows.contains(f)), "{tag}");
        // The reason for the second file.
        for new in ["external", "settle_seconds"] {
            assert!(!knows.contains(&new), "{tag} reads {new}");
        }
    }
    // Today's entry has the fields of 2.2 and these two, no more.
    let today = Entry {
        settle_seconds: Some(60),
        ..external('1')
    };
    let mut knows = released("v2.2.1", "Entry");
    knows.extend(["external", "settle_seconds"]);
    knows.sort_unstable();
    assert_eq!(fields(&today), knows);
    let read = of(1, &[board(Word::Vetted, Some(entry('1')))]);
    let text = String::new;
    let vendor = Vendor {
        version: text(),
        upstream: text(),
        matches: true,
    };
    let wasm = Wasm {
        sha256: text(),
        rebuilt: true,
    };
    let origin = Origin {
        id: text(),
        host: text(),
        credential: true,
    };
    for (name, fields) in [
        ("VettedList", fields(&read)),
        ("Plugin", fields(&read.plugins[0])),
        ("Needs", fields(&read.plugins[0].needs)),
        ("Vendor", fields(&vendor)),
        ("Wasm", fields(&wasm)),
        ("Origin", fields(&origin)),
    ] {
        for tag in ["v2.1.0", "v2.1.7", "v2.2.0", "v2.2.1"] {
            let mut was = released(tag, name);
            was.sort_unstable();
            assert_eq!(was, fields, "{tag} {name}");
        }
    }
}

/// What `plugins.json` may carry: an entry of the form of 2.1 passes, and
/// one key more is refused by its name, for the file would be refused whole.
/// A null key counts, as those readers refuse the key and not its value.
#[test]
fn the_older_file_holds_no_key_an_older_reader_refuses() {
    let good = list(2, &[board(Word::Vetted, Some(entry('1')))]);
    let check = |older: &[u8]| check_release(Files { list: &good, older }, None);
    assert_eq!(check(&good), Ok(2));
    for key in ["external", "settle_seconds", "label"] {
        let text = String::from_utf8(good.clone()).expect("text");
        let bad = text.replace(r#""blessed""#, &format!(r#""{key}":null,"blessed""#));
        let whys = check(bad.as_bytes()).expect_err(key);
        let why = format!("the entry of board has `{key}`");
        assert!(whys.len() == 1 && whys[0].contains(&why), "{whys:?}");
    }
    let new = [board(Word::Vetted, Some(external('1')))];
    refused(&new, &new, (&[], &[]), "the entry of board has `external`");
}

/// A plugin older hosts cannot read an entry of stands in their file by its
/// name, or at an earlier commit, and never as if it were the new one.
#[test]
fn a_plugin_of_the_new_form_is_named_in_the_older_file() {
    let new = [board(Word::Vetted, Some(external('2')))];
    let named = [board(Word::Building, None)];
    let earlier = [board(Word::Vetted, Some(entry('1')))];
    assert_eq!(checked(&new, &named, (&[], &[])), Ok(2));
    assert_eq!(checked(&new, &earlier, (&earlier, &earlier)), Ok(2));
    let same = [board(Word::Vetted, Some(entry('2')))];
    refused(&new, &same, (&[], &[]), "cannot hold its external");
    refused(&earlier, &named, (&[], &[]), "differs between the files");
}

/// What one file takes off or blocks the other does too, both ways.
#[test]
fn what_one_file_withdraws_the_other_does_too() {
    let was = [board(Word::Vetted, Some(entry('1')))];
    let new = [board(Word::Vetted, Some(external('2')))];
    let named = [board(Word::Building, None)];
    let revoked = [board(Word::Revoked, Some(entry('1')))];
    let last: (Rows, Rows) = (&was, &was);
    assert_eq!(checked(&[], &[], last), Ok(2));
    assert_eq!(checked(&revoked, &revoked, last), Ok(2));
    refused(
        &[],
        &was,
        last,
        "in plugins.json and not in plugins-v2.json",
    );
    refused(
        &was,
        &[],
        last,
        "in plugins-v2.json and not in plugins.json",
    );
    refused(
        &new,
        &[],
        last,
        "in plugins-v2.json and not in plugins.json",
    );
    refused(&revoked, &was, last, "blocked in plugins-v2.json and not");
    refused(&was, &revoked, last, "blocked in plugins.json and not");
    refused(&new, &revoked, last, "blocked in plugins.json and not");
    // A new entry blocked: the older file blocks the plugin with no entry.
    let gone = [board(Word::Revoked, Some(external('2')))];
    assert_eq!(
        checked(&gone, &[board(Word::Refused, None)], (&new, &named)),
        Ok(2)
    );
    refused(
        &gone,
        &named,
        (&new, &named),
        "blocked in plugins-v2.json and not",
    );
    // A commit withdrawn once comes back in neither.
    let last: (Rows, Rows) = (&revoked, &revoked);
    refused(&was, &was, last, "plugins.json: board is vetted at 1111");
    refused(&new, &was, last, "plugins.json: board is vetted at 1111");
    // Nor is a withdrawal said by the word that also means "not for you".
    refused(&named, &named, (&new, &named), "goes back to building");
}

#[test]
fn the_two_files_have_one_serial_above_the_last() {
    let check = |new: u64, old: u64, last: Option<(u64, u64)>| {
        let (a, b) = (list(new, &[]), list(old, &[]));
        let last = last.map(|(n, o)| (list(n, &[]), list(o, &[])));
        let last = last.as_ref().map(|(list, older)| Files { list, older });
        check_release(
            Files {
                list: &a,
                older: &b,
            },
            last,
        )
        .map_err(|w| w.join("; "))
    };
    assert_eq!(check(1, 1, None), Ok(1));
    assert_eq!(check(6, 6, Some((5, 5))), Ok(6));
    assert!(check(6, 7, Some((5, 5))).unwrap_err().contains("differ"));
    for last in [(6, 6), (7, 5), (5, 7)] {
        let why = check(6, 6, Some(last)).unwrap_err();
        assert!(why.contains("the serial 6 is not above"), "{why}");
    }
    let bad = Files {
        list: b"{",
        older: b"{",
    };
    assert_eq!(check_release(bad, None).unwrap_err().len(), 2);
}

/// The rows of [`in_force`] over a stored list at serial 5.
fn forced(new: Rows, older: u64, old: Rows) -> Vec<Plugin> {
    let got = in_force(of(5, new), Some(&of(older, old)));
    assert_eq!(got.serial, 5);
    got.plugins
}

/// A host that took a newer older file on 2.2 and came forward: what that
/// one blocks or no longer names is held. That it has no entry for a plugin
/// it names is no removal where its form cannot hold the entry.
#[test]
fn a_newer_older_list_takes_away_and_adds_nothing() {
    let new = [board(Word::Vetted, Some(external('2')))];
    let plain = [board(Word::Vetted, Some(entry('1')))];
    let named = [board(Word::Building, None)];
    let refused = [board(Word::Refused, None)];
    let revoked = [board(Word::Revoked, Some(entry('1')))];
    for held in [&new, &plain] {
        assert_eq!(forced(held, 6, &[]), vec![], "a plugin no longer named");
        assert_eq!(forced(held, 6, &refused), refused);
        assert_eq!(forced(held, 6, &revoked), revoked);
        // Up to its own serial the list stands alone.
        for serial in [4, 5] {
            assert_eq!(forced(held, serial, &[]), *held);
            assert_eq!(forced(held, serial, &revoked), *held);
        }
    }
    assert_eq!(forced(&new, 6, &named), new);
    assert_eq!(forced(&new, 6, &plain), new);
    // The newer word on an entry both forms hold is the older file's.
    let moved = [board(Word::Vetted, Some(entry('3')))];
    assert_eq!(forced(&plain, 6, &moved), moved);
    assert_eq!(forced(&plain, 6, &named), named);
    // A commit revoked under another name.
    let other = Plugin {
        name: "card".to_string(),
        ..board(Word::Revoked, Some(entry('2')))
    };
    assert_eq!(forced(&new, 6, &[named[0].clone(), other]), vec![]);
    // The list's own blocks, and what it does not name, stay so too.
    assert_eq!(forced(&revoked, 6, &plain), revoked);
    assert_eq!(forced(&revoked, 6, &[]), revoked);
    assert_eq!(forced(&[], 6, &plain), vec![]);
    let alone = of(5, &new);
    assert_eq!(in_force(alone.clone(), None), alone);
}
