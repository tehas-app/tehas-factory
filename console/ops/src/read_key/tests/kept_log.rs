//! That a key taken out never works again: the kept log against the list.

use super::*;
use std::os::unix::fs::PermissionsExt;

/// What looks at the list while nobody asks for a key of it.
fn look(f: &ReadFolder, by: &str) {
    match by {
        "list" => drop(list(f, &at(T)).unwrap()),
        "health" => drop(settle(f, &at(T)).unwrap()),
        "make" => drop(made(f, T, "east", 1)),
        _ => drop(remove(f, T, Some("00000000")).unwrap()),
    }
}

fn put(f: &ReadFolder, list: &str) {
    fs::write(f.path(ReadFile::Keys), list).unwrap();
}

fn at_log(f: &ReadFolder) -> std::path::PathBuf {
    f.log_dir().join(LogFile::Keys.name())
}

fn state(f: &ReadFolder, key: &Made) -> &'static str {
    let listed = list(f, &at(T)).unwrap().keys;
    let of = |k: &Shown| k.id.as_ref() == Some(&key.id);
    listed
        .into_iter()
        .find(of)
        .map_or("not listed", |k| k.state)
}

/// The harm: a stolen key that was taken out opens again, because the list of
/// an older day was put back alone. The key beside it goes on.
#[test]
fn an_old_list_put_back_alone_brings_no_key_back() {
    for by in ["list", "health", "make", "remove"] {
        let d = TestDir::new("key-old");
        let f = folder(&d);
        let (lost, other) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
        let old = stored(&f);
        remove(&f, T, Some(&lost.id)).unwrap();
        put(&f, &old);
        let said = health(&Home::new(d.path()));
        assert_eq!(said.closed, None);
        assert!(said.reason.unwrap().contains("calls taken out"));
        look(&f, by);
        assert_eq!(ask(&f, &lost, T), Err(Refusal::NoKey), "{by}");
        assert_eq!(ask(&f, &other, T), Ok(()), "{by}");
        assert_eq!(health(&Home::new(d.path())), Health::default());
    }
}

/// `list` calls it what it is in the run that finds it.
#[test]
fn a_key_that_came_back_is_listed_as_removed_once() {
    let d = TestDir::new("key-word");
    let f = folder(&d);
    let lost = made(&f, T, "north", 90);
    let old = stored(&f);
    remove(&f, T, Some(&lost.id)).unwrap();
    put(&f, &old);
    assert_eq!(state(&f, &lost), "removed");
    assert_eq!(state(&f, &lost), "not listed");
}

/// The samples of api/ of a closed list are what `list` prints: one with a key
/// that came back, one that the log cannot vouch for and one that has ended,
/// and one whose last key was taken out by its id.
#[test]
fn the_samples_of_a_closed_list_are_what_is_printed() {
    let sample = |text: &str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
    let d = TestDir::new("key-closed-samples");
    let f = folder(&d);
    let two = &[Right::Status, Right::Events][..];
    for (id, name, rights, now) in [
        ([0x0a, 0x1b, 0x2c, 0x3d], "industry-1", two, T),
        ([0x4e; 4], "industry-1", two, T),
        ([0x5f; 4], "dashboard", &two[..1], T - 100 * DAY),
    ] {
        let mut bytes = |b: &mut [u8]| {
            b.copy_from_slice(&id.repeat(8)[..b.len()]);
            Ok(())
        };
        make(&f, &at(now), &mut bytes, (name, rights, 90)).unwrap();
    }
    let old = stored(&f);
    remove(&f, T, Some("0a1b2c3d")).unwrap();
    put(&f, &old);
    let text = fs::read_to_string(at_log(&f)).unwrap();
    fs::write(at_log(&f), text + "{\"id\":").unwrap();
    let print = || serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
    assert_eq!(
        print(),
        sample(include_str!("../../../../../api/read-key-list.closed.json"))
    );
    for id in ["4e4e4e4e", "5f5f5f5f"] {
        remove(&f, T, Some(id)).unwrap();
    }
    assert_eq!(
        print(),
        sample(include_str!(
            "../../../../../api/read-key-list.emptied.json"
        ))
    );
}

/// One way in which the log is lost, its lines as they were given.
type Loss = fn(&std::path::Path, &[&str]);

const LOSSES: [(&str, Loss); 9] = [
    ("missing", |p, _| fs::remove_file(p).unwrap()),
    ("empty", |p, _| fs::write(p, "").unwrap()),
    ("cut in a line", |p, l| {
        fs::write(p, format!("{}\n{}\n{}", l[0], l[1], &l[2][..20])).unwrap();
    }),
    // Nothing else says so: what it said is not known.
    ("a line more that does not read", |p, l| {
        fs::write(p, format!("{}\n{{\"id\":", l.join("\n"))).unwrap();
    }),
    // Only that a key was taken out is gone, and every line reads.
    ("cut between two lines", |p, l| {
        fs::write(p, format!("{}\n{}\n", l[0], l[1])).unwrap();
    }),
    ("without the line of a key", |p, l| {
        fs::write(p, format!("{}\n{}\n", l[0], l[2])).unwrap();
    }),
    ("no text", |p, _| fs::write(p, [0xff, 0, b'\n']).unwrap()),
    ("a folder", |p, _| {
        fs::remove_file(p).unwrap();
        fs::create_dir(p).unwrap();
    }),
    ("open to others", |p, _| {
        fs::set_permissions(p, fs::Permissions::from_mode(0o644)).unwrap();
    }),
];

/// While the log cannot say which keys were taken out none is good, and every
/// place says so with the command to use. The whole log put back opens them.
#[test]
fn with_a_log_that_has_lost_lines_no_key_is_good() {
    for (how, lose) in LOSSES {
        let d = TestDir::new("key-lost");
        let (f, home) = (folder(&d), Home::new(d.path()));
        let (lost, other) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
        remove(&f, T, Some(&lost.id)).unwrap();
        let log = fs::read_to_string(at_log(&f)).unwrap();
        lose(&at_log(&f), &log.lines().collect::<Vec<_>>());

        let said = health(&home);
        assert_eq!(said.closed, Some(CLOSED), "{how}");
        let why = said.reason.unwrap();
        assert!(why.contains("tehas read-key remove --all"), "{why}");
        assert!(!settle_here(&home), "{how}: the port stays shut");
        assert_eq!(ask(&f, &other, T), Err(Refusal::NoSource), "{how}");
        let listed = serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
        assert_eq!(listed["closed"]["word"], "log-lost", "{how}");
        assert_eq!(listed["closed"]["step"], "tehas read-key remove --all");
        assert_eq!(listed["keys"][0]["state"], "closed", "{how}");
        let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
        let Stop(rc, why) = stop.map(|m| m.id).unwrap_err();
        assert_eq!(
            (rc, why.contains("remove --all")),
            (1, true),
            "{how}: {why}"
        );

        let _ = fs::remove_dir(at_log(&f));
        fs::write(at_log(&f), &log).unwrap();
        fs::set_permissions(at_log(&f), fs::Permissions::from_mode(0o600)).unwrap();
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &other, T), Ok(()), "{how}: the whole log is back");
    }
}

/// A person has looked: every key goes, a new one works, and no list of
/// before opens anything.
#[test]
fn after_remove_all_a_new_key_works_and_no_list_of_before_does() {
    for (how, lose) in LOSSES {
        let d = TestDir::new("key-looked");
        let f = folder(&d);
        let before = made(&f, T, "north", 90);
        let other = made(&f, T, "south", 90);
        let old = stored(&f);
        remove(&f, T, Some(&before.id)).unwrap();
        let log = fs::read_to_string(at_log(&f)).unwrap();
        lose(&at_log(&f), &log.lines().collect::<Vec<_>>());
        settle(&f, &at(T)).unwrap();
        // One key less does not open the rest, however many go one by one.
        if remove(&f, T, Some(&other.id)).is_ok() {
            let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
            assert_eq!(stop.map(|m| m.id).unwrap_err().0, 1, "{how}");
        }
        if remove(&f, T, None).is_err() {
            // What stands in the log's place has to go first.
            let _ = fs::remove_dir(at_log(&f));
            let _ = fs::remove_file(at_log(&f));
            remove(&f, T, None).unwrap();
        }
        let new = made(&f, T, "north", 90);
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &new, T), Ok(()), "{how}");
        put(&f, &old);
        settle(&f, &at(T)).unwrap();
        for key in [&before, &other] {
            assert!(ask(&f, key, T).is_err(), "{how}: an old key opens");
        }
    }
}

/// Keys taken out while the list is closed do not make up for the lines that
/// the log has lost.
#[test]
fn removals_after_a_loss_do_not_open_the_list() {
    let d = TestDir::new("key-count");
    let f = folder(&d);
    let keys: Vec<Made> = (0..4).map(|_| made(&f, T, "north", 90)).collect();
    let made_lines = fs::read_to_string(at_log(&f)).unwrap();
    remove(&f, T, Some(&keys[0].id)).unwrap();
    fs::write(at_log(&f), made_lines).unwrap();
    for gone in &keys[1..3] {
        remove(&f, T, Some(&gone.id)).unwrap();
        assert_eq!(ask(&f, &keys[3], T), Err(Refusal::NoSource));
    }
}

/// The line of a removal is on the disk before the list changes: a cut between
/// the two leaves a key that the next look takes out.
#[test]
fn the_line_of_a_removal_comes_before_the_list_changes() {
    let d = TestDir::new("key-order");
    let f = folder(&d);
    let one = made(&f, T, "north", 90);
    let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
    // The folder takes no new file, so the list cannot change.
    mode(0o500);
    let Stop(rc, why) = remove(&f, T, Some(&one.id)).unwrap_err();
    mode(0o700);
    assert_eq!(rc, exit::FAILED);
    assert!(why.starts_with("the key still opens"), "{why}");
    assert_eq!(lines(&f).last().unwrap().removed, Some(iso(T)));
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &one, T), Err(Refusal::NoKey));
}

/// A first key has no list yet, and its log may be new, left over from a run
/// that was cut off, or damaged. None of it shuts a new home.
#[test]
fn a_first_key_works_whatever_log_it_finds() {
    let cut = Line {
        id: Some("0a1b2c3d".into()),
        ..Line::default()
    };
    let cut = serde_json::to_string(&cut).unwrap() + "\n";
    for (log, empties) in [
        (None, 0),
        (Some(cut.as_str()), 0),
        (Some("{\"id\":\"0a"), 1),
    ] {
        let d = TestDir::new("key-first");
        let f = folder(&d);
        drop(f.lock(Duration::ZERO).unwrap());
        if let Some(log) = log {
            fs::write(at_log(&f), log).unwrap();
            fs::set_permissions(at_log(&f), fs::Permissions::from_mode(0o600)).unwrap();
        }
        let first = made(&f, T, "north", 90);
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &first, T), Ok(()), "{log:?}");
        let text = fs::read_to_string(at_log(&f)).unwrap();
        assert_eq!(text.matches("\"empty\"").count(), empties, "{log:?}");
    }
}

/// A list with no key in it and a log that was lost: the next key works, and a
/// list of before does not.
#[test]
fn a_key_made_after_the_log_was_lost_with_an_empty_list_works() {
    let d = TestDir::new("key-refill");
    let f = folder(&d);
    let lost = made(&f, T, "north", 90);
    let old = stored(&f);
    let made_line = fs::read_to_string(at_log(&f)).unwrap();
    remove(&f, T, Some(&lost.id)).unwrap();
    fs::write(at_log(&f), made_line).unwrap();
    let new = made(&f, T, "north", 90);
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &new, T), Ok(()));
    put(&f, &old);
    settle(&f, &at(T)).unwrap();
    assert!(ask(&f, &lost, T).is_err());
}

/// The rule for whatever shortens the log one day: the removals and the lines
/// of the keys that are listed are enough.
#[test]
fn a_log_with_the_removals_and_the_listed_keys_alone_is_whole() {
    let d = TestDir::new("key-short");
    let f = folder(&d);
    let (lost, other) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
    let old = stored(&f);
    remove(&f, T, Some(&lost.id)).unwrap();
    let log = fs::read_to_string(at_log(&f)).unwrap();
    let kept: Vec<&str> = log.lines().skip(1).collect();
    fs::write(at_log(&f), kept.join("\n") + "\n").unwrap();
    assert_eq!(health(&Home::new(d.path())), Health::default());
    put(&f, &old);
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &lost, T), Err(Refusal::NoKey));
    assert_eq!(ask(&f, &other, T), Ok(()));
}

/// Only the id is used up. A renewal is a second key of the same name.
#[test]
fn the_name_of_a_removed_key_stays_free() {
    let d = TestDir::new("key-name");
    let f = folder(&d);
    let one = made(&f, T, "north", 90);
    remove(&f, T, Some(&one.id)).unwrap();
    let two = made(&f, T, "north", 90);
    assert_ne!(one.id, two.id);
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &two, T), Ok(()));
}
