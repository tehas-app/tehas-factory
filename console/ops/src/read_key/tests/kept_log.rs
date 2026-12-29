//! That a key taken out never works again: the kept log against the list.

use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};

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
        assert!(said.reason.unwrap().contains("calls it taken out"));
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

const LOSSES: [(&str, Loss); 11] = [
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
    ("a link", |p, _| {
        let away = p.with_file_name("away");
        fs::rename(p, &away).unwrap();
        symlink(away, p).unwrap();
    }),
    ("too large", |p, _| {
        let log = fs::OpenOptions::new().write(true).open(p).unwrap();
        log.set_len((64 << 20) + 1).unwrap();
    }),
    ("open to others", |p, _| {
        fs::set_permissions(p, fs::Permissions::from_mode(0o644)).unwrap();
    }),
];

/// What a person is told of a log that cannot be read; None of one that reads
/// and has lost lines.
fn told_of(how: &str) -> Option<&'static str> {
    match how {
        "open to others" => Some("mode 0600 (chmod 600)"),
        "a folder" | "a link" => Some("Move that away"),
        "too large" => Some("larger than 64 MiB"),
        _ => None,
    }
}

fn lines_that_read(f: &ReadFolder) -> Vec<Line> {
    let text = f.read_log(LogFile::Keys).unwrap();
    text.lines()
        .filter_map(|l| serde_json::from_str(l).ok())
        .collect()
}

/// The names beside keys.log that a command put there.
fn asides(f: &ReadFolder) -> Vec<std::path::PathBuf> {
    let names = fs::read_dir(f.log_dir()).unwrap();
    let paths = names.map(|e| e.unwrap().path());
    paths
        .filter(|p| p.to_str().unwrap().contains("keys.log.aside-"))
        .collect()
}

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

        assert_eq!(
            settle_here(&home),
            Trust::Lost,
            "{how}: the port stays shut"
        );
        let said = health(&home);
        assert_eq!(said.closed, Some(CLOSED), "{how}");
        let why = said.reason.unwrap();
        assert!(why.contains("tehas read-key remove --all"), "{why}");
        assert!(why.contains(told_of(how).unwrap_or("lost lines")), "{why}");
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

        if fs::remove_dir(at_log(&f)).is_err() {
            let _ = fs::remove_file(at_log(&f));
        }
        fs::write(at_log(&f), &log).unwrap();
        fs::set_permissions(at_log(&f), fs::Permissions::from_mode(0o600)).unwrap();
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &other, T), Ok(()), "{how}: the whole log is back");
    }
}

/// A person does what `list` says and nothing more: every key goes, a new one
/// works, no list of before opens anything and no id is used again. A log that
/// could not be read is kept as it was.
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
        let found = fs::symlink_metadata(at_log(&f)).map(|m| (m.len(), m.permissions().mode()));

        let step = list(&f, &at(T)).unwrap().closed.unwrap().step;
        assert_eq!(step, "tehas read-key remove --all");
        remove(&f, T, None).unwrap();

        let aside = asides(&f);
        assert_eq!(aside.len(), usize::from(told_of(how).is_some()), "{how}");
        for path in aside {
            let kept = fs::symlink_metadata(&path).unwrap();
            assert_eq!(
                (kept.len(), kept.permissions().mode()),
                *found.as_ref().unwrap()
            );
            assert!(
                lines(&f)[0].empty.is_some(),
                "{how}: how the new log begins"
            );
        }
        let gone: Vec<Line> = lines_that_read(&f);
        for key in [&before, &other] {
            let of = |l: &Line| l.id.as_ref() == Some(&key.id) && l.removed.is_some();
            assert!(gone.iter().any(of), "{how}: the log knows each id");
        }
        assert!(list(&f, &at(T)).unwrap().closed.is_none(), "{how}");
        assert_eq!(health(&Home::new(d.path())), Health::default());

        // The ids of both keys come up again before a free one.
        let mut ids = [&before.id, &other.id].map(|id| u32::from_str_radix(id, 16).unwrap());
        ids.sort_unstable();
        let mut turns = ids.into_iter().chain(1..);
        let mut random = |b: &mut [u8]| {
            let next = turns.next().unwrap().to_be_bytes();
            b.copy_from_slice(&next.repeat(8)[..b.len()]);
            Ok(())
        };
        let mut bytes = |b: &mut [u8]| {
            if b.len() == 4 {
                random(b)
            } else {
                system_random(b)
            }
        };
        let new = make(&f, &at(T), &mut bytes, ("north", ALL, 90)).unwrap();
        assert_eq!(new.id, "00000001", "{how}");
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &new, T), Ok(()), "{how}");
        put(&f, &old);
        settle(&f, &at(T)).unwrap();
        for key in [&before, &other] {
            assert!(ask(&f, key, T).is_err(), "{how}: an old key opens");
        }
    }
}

/// With a log that cannot be read a key that goes by its id leaves the list
/// closed, and each place goes on saying so when it was the last one.
#[test]
fn a_log_that_cannot_be_read_keeps_the_list_closed_when_the_last_key_goes() {
    for (how, lose) in LOSSES {
        let Some(told) = told_of(how) else { continue };
        let d = TestDir::new("key-last");
        let (f, home) = (folder(&d), Home::new(d.path()));
        let one = made(&f, T, "north", 90);
        lose(&at_log(&f), &["", "", ""]);
        for _ in 0..2 {
            let Stop(rc, why) = remove(&f, T, Some(&one.id)).unwrap_err();
            assert!(rc == 1 && why.contains(told), "{how}: {why}");
            assert!(list(&f, &at(T)).unwrap().closed.is_some(), "{how}");
            let said = health(&home);
            assert!(said.closed.is_some() && said.reason.unwrap().contains(told));
        }
        remove(&f, T, None).unwrap();
        made(&f, T, "north", 90);
    }
}

/// The line that a removal could not write is written by whatever looks next.
#[test]
fn an_owed_line_is_written_by_the_next_look() {
    for by in ["list", "health", "make", "remove"] {
        let d = TestDir::new("key-owed");
        let f = folder(&d);
        let (lost, other) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
        let old = stored(&f);
        let mode = |m| fs::set_permissions(at_log(&f), fs::Permissions::from_mode(m)).unwrap();
        mode(0o644);
        remove(&f, T, Some(&lost.id)).unwrap_err();
        mode(0o600);
        look(&f, by);
        put(&f, &old);
        settle(&f, &at(T)).unwrap();
        assert_eq!(ask(&f, &lost, T), Err(Refusal::NoKey), "{by}");
        assert_eq!(ask(&f, &other, T), Ok(()), "{by}");
    }
}

/// An old list knows less of what was taken out. The look that finds it teaches
/// it, so that a log cut after that is still noticed.
#[test]
fn an_old_list_learns_what_was_taken_out() {
    let d = TestDir::new("key-learns");
    let f = folder(&d);
    let (lost, other) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
    let old = stored(&f);
    let made_lines = fs::read_to_string(at_log(&f)).unwrap();
    remove(&f, T, Some(&lost.id)).unwrap();
    put(&f, &old);
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &other, T), Ok(()));
    fs::write(at_log(&f), made_lines).unwrap();
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &other, T), Err(Refusal::NoSource));
}

/// No list and a log with keys that nobody took out: a removal was cut off, and
/// an old list would open them. It is said while there is no list. What is said
/// once there is one again is the next test's.
#[test]
fn a_list_that_is_gone_is_said_while_the_log_has_keys() {
    let d = TestDir::new("key-gone");
    let (f, home) = (folder(&d), Home::new(d.path()));
    assert_eq!(health(&home), Health::default(), "a new home");
    made(&f, T, "north", 90);
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    let said = health(&home).reason.unwrap();
    assert!(
        said.contains("1 key that no line calls taken out"),
        "{said}"
    );
    assert!(said.contains("tehas read-key remove --all"), "{said}");
    // No key is good, so the port stays shut.
    assert_eq!(settle_here(&home), Trust::Lost);
    remove(&f, T, None).unwrap();
    assert_eq!(health(&home), Health::default());
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    assert_eq!(health(&home), Health::default(), "every key is out");
}

/// What `list` says of keys that the log alone has.
fn unlisted(f: &ReadFolder) -> Option<Sign> {
    list(f, &at(T)).unwrap().unlisted.map(|u| u.sign)
}

/// The harm: the list is gone, a new key is made in place of the second
/// `remove --all`, and nobody is told any more that an old list opens the old
/// key. It is said until that key is out, and to take it out alone is enough.
#[test]
fn a_key_that_the_log_alone_has_is_said_until_it_is_out() {
    let d = TestDir::new("key-short-list");
    let (f, home) = (folder(&d), Home::new(d.path()));
    let lost = made(&f, T, "north", 90);
    let old = stored(&f);
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    let new = made(&f, T, "north", 90);
    let now = stored(&f);
    put(&f, &old);
    assert_eq!(ask(&f, &lost, T), Ok(()), "the harm is there");
    put(&f, &now);

    for _ in 0..2 {
        let said = health(&home);
        assert_eq!(said.closed, None);
        let why = said.reason.expect("the health run says it");
        for part in ["1 key", "tehas read-key remove <id>", &lost.id] {
            assert!(why.contains(part), "{part}: {why}");
        }
        assert!(!why.contains(&new.id), "{why}");
        // To take every key out is for one case alone, and is said last.
        let (first, _) = why.split_once("If a removal had ended with 1").unwrap();
        assert!(
            first.contains(&lost.id) && !first.contains("--all"),
            "{why}"
        );
        assert_eq!(unlisted(&f), Some(LIST_SHORT));
        assert_eq!(settle_here(&home), Trust::Good, "the other keys go on");
        assert_eq!(ask(&f, &new, T), Ok(()));
    }

    let gone = remove(&f, T, Some(&lost.id)).unwrap();
    assert_eq!(gone.removed.len(), 1, "it is told as taken out");
    assert_eq!(health(&home), Health::default());
    assert_eq!(unlisted(&f), None);
    assert_eq!(ask(&f, &new, T), Ok(()));
    put(&f, &old);
    settle(&f, &at(T)).unwrap();
    assert_eq!(ask(&f, &lost, T), Err(Refusal::NoKey));
}

/// Many such keys fill no screen: some are named, the others counted.
#[test]
fn of_many_keys_that_the_log_alone_has_some_are_named() {
    let d = TestDir::new("key-short-many");
    let (f, home) = (folder(&d), Home::new(d.path()));
    let lost: Vec<Made> = (0..11).map(|_| made(&f, T, "north", 90)).collect();
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    made(&f, T, "north", 90);
    let why = health(&home).reason.unwrap();
    let named = lost.iter().filter(|k| why.contains(&k.id)).count();
    assert_eq!(named, 8, "{why}");
    assert!(why.contains("and 3 more"), "{why}");
    // A program is given the same ones.
    let ids = list(&f, &at(T)).unwrap().unlisted.unwrap().ids;
    assert_eq!(ids.len(), 8);
    assert!(ids.iter().all(|id| why.contains(id)), "{ids:?}: {why}");
}

/// What is ordinary is no such key: a false word here would have a person take
/// keys out, or pass over the true one.
#[test]
fn what_is_ordinary_is_not_said_as_a_key_that_the_log_alone_has() {
    let quiet = |f: &ReadFolder, d: &TestDir, how: &str| {
        // Twice: `list` writes down what it finds.
        for _ in 0..2 {
            assert_eq!(health(&Home::new(d.path())), Health::default(), "{how}");
            assert_eq!(unlisted(f), None, "{how}");
        }
    };
    let d = TestDir::new("key-quiet");
    let f = folder(&d);
    quiet(&f, &d, "a new home");
    let one = made(&f, T - 100 * DAY, "north", 30);
    let two = made(&f, T, "south", 90);
    quiet(&f, &d, "one has ended and stands in the list");
    alive(&f, T);
    let three = made(&f, T, "east", 90);
    assert_eq!(load_all(&f).len(), 2, "make took the ended one out");
    quiet(&f, &d, "make took out a key that ended long ago");
    remove(&f, T, Some(&two.id)).unwrap();
    quiet(&f, &d, "a key was removed");
    remove(&f, T, Some("00000000")).unwrap();
    quiet(&f, &d, "an id that was never there");

    // What the rule for a shorter log keeps: the removals and the listed keys.
    let log = fs::read_to_string(at_log(&f)).unwrap();
    let is_kept = |l: &&str| l.contains("\"removed\"") || l.contains(&three.id);
    let kept: Vec<&str> = log.lines().filter(is_kept).collect();
    assert_eq!((log.lines().count(), kept.len()), (5, 3));
    fs::write(at_log(&f), kept.join("\n") + "\n").unwrap();
    quiet(&f, &d, "the log was shortened by the rule");
    assert!(!lines(&f).iter().all(|l| l.id.as_ref() != Some(&one.id)));

    // The list knows of this one: whatever looks next writes its line.
    let mode = |m| fs::set_permissions(at_log(&f), fs::Permissions::from_mode(m)).unwrap();
    mode(0o400);
    remove(&f, T, Some(&three.id)).unwrap_err();
    quiet(&f, &d, "its line is owed");
    mode(0o600);
    quiet(&f, &d, "its line is written");

    made(&f, T, "north", 90);
    remove(&f, T, None).unwrap();
    quiet(&f, &d, "every key is out");
    fs::remove_file(at_log(&f)).unwrap();
    quiet(&f, &d, "the log is gone too, and no key is left");
}

/// While no key is good one thing is said, whose step takes out every key.
#[test]
fn a_closed_list_is_not_called_short_too() {
    let d = TestDir::new("key-short-closed");
    let f = folder(&d);
    made(&f, T, "north", 90);
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    made(&f, T, "south", 90);
    let whole = fs::read_to_string(at_log(&f)).unwrap();
    fs::write(at_log(&f), format!("{whole}{{\"id\":")).unwrap();
    let listed = serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
    assert_eq!(listed["closed"]["word"], "log-lost");
    assert!(listed["unlisted"].is_null());
    let why = health(&Home::new(d.path())).reason.unwrap();
    assert!(why.starts_with("no key opens anything"), "{why}");
}

/// `make` holds the lock, has written the line of its key, and the list has not
/// got it yet. The first key has no list at all.
fn half_made<'a>(f: &'a ReadFolder, first: bool) -> (tehas_core::read_folder::Locked<'a>, Store) {
    if !first {
        made(f, T, "north", 90);
    }
    let locked = f.lock(Duration::ZERO).unwrap();
    let mut store = read_keys::load(f).unwrap().unwrap_or_default();
    let (item, _) = read_keys::make([9; 4], [9; 32], "south", ALL, (T, T + DAY)).unwrap();
    locked.append_log(&[Line::of(&item)]).unwrap();
    store.items.push(item);
    (locked, store)
}

/// The harm: `list` or the health run looks in that moment and tells a person
/// to take out the key that is being made.
#[test]
fn a_key_that_is_being_made_is_not_called_lost() {
    for first in [true, false] {
        let d = TestDir::new("key-half");
        let (f, home) = (folder(&d), Home::new(d.path()));
        let (locked, mut store) = half_made(&f, first);
        std::thread::scope(|s| {
            let listed = s.spawn(|| unlisted(&f));
            let said = s.spawn(|| health(&home));
            // Both have looked once by then. Were they late the test would see
            // less, and never fail for it.
            std::thread::sleep(Duration::from_millis(700));
            read_keys::save(&locked, &mut store).unwrap();
            drop(locked);
            assert_eq!(listed.join().unwrap(), None, "first: {first}");
            assert_eq!(said.join().unwrap(), Health::default(), "first: {first}");
        });
    }
}

/// While another command holds the lock to the end of the wait nothing is
/// known, so nothing is said of it. The look after it finds what is left.
#[test]
fn while_another_command_works_no_key_is_called_lost() {
    let d = TestDir::new("key-half-held");
    let (f, home) = (folder(&d), Home::new(d.path()));
    let (locked, _) = half_made(&f, true);
    std::thread::scope(|s| {
        let listed = s.spawn(|| unlisted(&f));
        let said = s.spawn(|| health(&home));
        assert_eq!(listed.join().unwrap(), None);
        assert_eq!(said.join().unwrap(), Health::default());
    });
    drop(locked);
    assert_eq!(unlisted(&f), Some(LIST_LOST), "that make was cut off");
    assert!(health(&home).reason.is_some());
}

/// The samples of api/ of a list that is gone and of one that lacks a key.
#[test]
fn the_samples_of_unlisted_keys_are_what_is_printed() {
    let sample = |text: &str| -> serde_json::Value { serde_json::from_str(text).unwrap() };
    let d = TestDir::new("key-unlisted-samples");
    let f = folder(&d);
    let print = || serde_json::to_value(list(&f, &at(T)).unwrap()).unwrap();
    let make_of = |n: u8| {
        let mut bytes = |b: &mut [u8]| {
            b.fill(n);
            Ok(())
        };
        let of = ("industry-1", &[Right::Status, Right::Events][..], 90);
        make(&f, &at(T), &mut bytes, of).unwrap();
    };
    make_of(0x5f);
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    let lost = include_str!("../../../../../api/read-key-list.lost.json");
    assert_eq!(print(), sample(lost));
    make_of(0x4e);
    let short = include_str!("../../../../../api/read-key-list.short.json");
    assert_eq!(print(), sample(short));
}

/// Past the bound of the list no key is made and none goes alone, and
/// `remove --all` still shuts every key.
#[test]
fn with_no_room_for_one_more_id_remove_all_still_shuts_every_key() {
    let d = TestDir::new("key-bound");
    let f = folder(&d);
    let keys = [made(&f, T, "north", 90), made(&f, T, "south", 90)];
    let ids: Vec<String> = (0..65_800).map(|n| format!("{n:08x}")).collect();
    let old = fs::read_to_string(at_log(&f)).unwrap();
    let gone = |id: &String| format!("{{\"id\":\"{id}\",\"removed\":\"{}\"}}\n", iso(T));
    fs::write(at_log(&f), old + &ids.iter().map(gone).collect::<String>()).unwrap();
    let mut list: serde_json::Value = serde_json::from_str(&stored(&f)).unwrap();
    list["removed"] = serde_json::to_value(&ids).unwrap();
    put(&f, &list.to_string());
    let opens = || [0, 1].map(|n| ask(&f, &keys[n], T).is_ok());
    assert_eq!(opens(), [true, true]);

    let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
    assert_eq!(stop.map(|m| m.id).unwrap_err().0, exit::FAILED);
    let Stop(rc, why) = remove(&f, T, Some(&keys[0].id)).unwrap_err();
    assert!(rc == 1 && why.contains("the key still opens"), "{why}");
    assert_eq!(opens(), [true, true], "as it says");
    // Again and again: the list is away, and the log has every line.
    for _ in 0..3 {
        let Stop(rc, why) = remove(&f, T, None).unwrap_err();
        assert!(rc == 1 && why.contains("every key is shut now"), "{why}");
        assert!(why.contains("the list of keys is too long"), "{why}");
        assert!(!why.contains("run the command again"), "{why}");
        assert_eq!(opens(), [false, false]);
        assert!(!f.path(ReadFile::Keys).exists());
    }
    let stop = make(&f, &at(T), &mut system_random, ("a", ALL, 1));
    assert_eq!(stop.map(|m| m.id).unwrap_err().0, exit::FAILED);
}

/// The harm: a stolen key opened, for `remove --all` stopped before it came to
/// the list. Whatever is wrong with the folders, the words say what a request
/// finds, and every key is shut where the list can be taken away at all.
#[test]
fn whatever_stops_a_removal_its_words_say_what_the_keys_do() {
    use std::os::unix::fs::symlink;
    let mode = |p: &std::path::Path, m| {
        fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    };
    let cases = [
        "no log folder, no room",
        "a log folder that others can open",
        "a link for the log folder",
        "a file for the log folder",
        "a folder for the lock",
        "a log that cannot be put aside",
        "a folder for the list",
        "a list folder that others can open",
        "nothing can be written",
    ];
    for how in cases {
        for all in [true, false] {
            let d = TestDir::new("key-stop");
            let f = folder(&d);
            let one = made(&f, T, "north", 90);
            let away = d.join("away");
            match how {
                "no log folder, no room" | "nothing can be written" => {
                    fs::remove_dir_all(f.log_dir()).unwrap();
                    if how == "nothing can be written" {
                        mode(f.dir(), 0o500);
                    }
                    mode(f.dir().parent().unwrap(), 0o500);
                }
                "a log folder that others can open" => mode(f.log_dir(), 0o755),
                "a link for the log folder" => {
                    fs::rename(f.log_dir(), &away).unwrap();
                    symlink(&away, f.log_dir()).unwrap();
                }
                "a file for the log folder" => {
                    fs::remove_dir_all(f.log_dir()).unwrap();
                    fs::write(f.log_dir(), "").unwrap();
                }
                "a folder for the lock" => {
                    fs::remove_file(f.log_dir().join("lock")).unwrap();
                    fs::create_dir(f.log_dir().join("lock")).unwrap();
                }
                "a log that cannot be put aside" => {
                    mode(&at_log(&f), 0o644);
                    mode(f.log_dir(), 0o500);
                }
                "a folder for the list" => {
                    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
                    fs::create_dir(f.path(ReadFile::Keys)).unwrap();
                }
                _ => mode(f.dir(), 0o755),
            }
            let how = format!("{how}, all {all}");
            let id = (!all).then_some(&*one.id);
            let stop = remove(&f, T, id).map(|gone| gone.removed);
            let opens = ask(&f, &one, T).is_ok();
            let Stop(rc, why) = stop.expect_err(&how);
            assert_eq!(rc, exit::FAILED, "{how}: {why}");
            assert_eq!(
                why.contains("still opens what it did"),
                opens,
                "{how}: {why}"
            );
            let is_stuck = how.starts_with("nothing");
            // It stops where the list could not be taken away for good.
            if all && how.starts_with("a folder for the list,") {
                assert!(why.contains("keys.json could not be taken away: "), "{why}");
            }
            if all {
                assert_eq!(opens, is_stuck, "{how}: {why}");
                let is_kept = is_stuck || how.starts_with("a folder for the list,");
                assert_eq!(
                    why.contains("every key is shut now"),
                    !is_kept,
                    "{how}: {why}"
                );
            } else if opens {
                assert!(why.contains("read-key remove --all"), "{how}: {why}");
            }
            mode(f.dir().parent().unwrap(), 0o700);
            if f.dir().is_dir() {
                mode(f.dir(), 0o700);
            }
            if f.log_dir().is_dir() {
                mode(f.log_dir(), 0o700);
            }
            // The harm: the list was left, and the mend that the words ask for
            // opened the key again.
            if at_log(&f).exists() {
                mode(&at_log(&f), 0o600);
            }
            let _ = settle(&f, &at(T));
            if all && !is_stuck {
                assert!(ask(&f, &one, T).is_err(), "{how}: once it is mended");
            }
        }
    }
}

/// The harm: a command that is stuck with the lock keeps a stolen key open for
/// as long as it lives, and nobody is told.
#[test]
fn a_stuck_command_with_the_lock_keeps_no_key_open() {
    let d = TestDir::new("key-stuck-lock");
    let f = folder(&d);
    let one = made(&f, T, "north", 90);
    let locked = f.lock(Duration::ZERO).unwrap();
    let mut read = read_keys::load(&f).unwrap().unwrap();
    let Stop(rc, why) = remove(&f, T, Some(&one.id)).unwrap_err();
    assert_eq!(ask(&f, &one, T), Ok(()), "a removal by id waits its turn");
    assert_eq!(rc, exit::read::BUSY);
    for part in ["still opens what it did", "read-key remove --all"] {
        assert!(why.contains(part), "{part}: {why}");
    }
    let Stop(rc, why) = remove(&f, T, None).unwrap_err();
    assert_eq!(rc, exit::read::BUSY);
    for part in ["every key is shut now", "end that command"] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert_eq!(ask(&f, &one, T), Err(Refusal::NoKey));
    // It goes on, and what it had read comes back no more.
    assert!(read_keys::save(&locked, &mut read).is_err());
    assert_eq!(ask(&f, &one, T), Err(Refusal::NoKey));
}

/// The harm: the list was lost, and an old one came back while a removal was at
/// work. It said that every key is shut, as there had been no list, and the key
/// opened.
#[test]
fn a_list_that_comes_back_meanwhile_is_in_the_words_of_a_removal() {
    for all in [true, false] {
        let is_met = (0..50).any(|_| {
            let d = TestDir::new("key-meanwhile");
            let f = folder(&d);
            let one = made(&f, T, "north", 90);
            let (list, kept) = (f.path(ReadFile::Keys), f.dir().join("kept"));
            fs::rename(&list, &kept).unwrap();
            // It comes once, while the removal writes its own list.
            let back = std::thread::spawn({
                let dir = f.dir().to_path_buf();
                let until = std::time::Instant::now() + Duration::from_secs(20);
                let is_new = |e: io::Result<fs::DirEntry>| {
                    e.is_ok_and(|e| e.file_name().to_string_lossy().ends_with(".new"))
                };
                move || {
                    while !fs::read_dir(&dir).unwrap().any(is_new)
                        && std::time::Instant::now() < until
                    {}
                    fs::rename(&kept, &list).unwrap();
                }
            });
            let done = remove(&f, T, (!all).then_some(&*one.id));
            back.join().unwrap();
            let opens = ask(&f, &one, T).is_ok();
            let Err(Stop(rc, why)) = done else {
                // Every key: the list that came is taken away too.
                return all && !opens;
            };
            assert_eq!((rc, opens), (exit::FAILED, !all), "{why}");
            assert_eq!(why.contains("still opens what it did"), opens, "{why}");
            assert_eq!(why.contains("every key is shut now"), !opens, "{why}");
            true
        });
        assert!(is_met, "all {all}: the list came too late each time");
    }
}

/// The harm: a command with an old lock had its new list ready, a removal found
/// nothing to do and ended 0, and the rename then opened the key again.
#[test]
fn a_removal_with_nothing_to_do_leaves_no_list_that_was_made_ready() {
    for (how, all) in [("no list", true), ("no key", true), ("no key", false)] {
        let d = TestDir::new("key-ready");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        let (list, ready) = (f.path(ReadFile::Keys), f.dir().join("keys.json.5.new"));
        let old = fs::read_to_string(&list).unwrap();
        if how == "no list" {
            fs::remove_file(&list).unwrap();
            fs::remove_dir_all(f.log_dir()).unwrap();
        } else {
            remove(&f, T, Some(&one.id)).unwrap();
        }
        fs::write(&ready, old).unwrap();
        fs::set_permissions(&ready, fs::Permissions::from_mode(0o600)).unwrap();
        let gone = remove(&f, T, (!all).then_some(&*one.id)).unwrap();
        assert!(gone.removed.is_empty(), "{how}, all {all}");
        assert!(fs::rename(&ready, &list).is_err(), "{how}, all {all}");
        assert!(ask(&f, &one, T).is_err(), "{how}, all {all}");
        assert_eq!(list.exists(), how == "no key", "{how}, all {all}");
    }
}

/// The harm: beside another `remove --all`, whose list without a key stood there
/// by then, a person was told that keys open again. Here the folder keeps that
/// list from being taken away, and it has no key all the same.
#[test]
fn a_list_without_a_key_is_not_said_to_open_one_again() {
    let d = TestDir::new("key-emptied");
    let f = folder(&d);
    made(&f, T, "north", 90);
    remove(&f, T, None).unwrap();
    let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    let Stop(rc, why) = remove(&f, T, None).unwrap_err();
    mode(0o700);
    assert_eq!(rc, exit::FAILED);
    assert!(f.path(ReadFile::Keys).exists());
    assert!(why.contains("every key is shut now"), "{why}");
    assert!(!why.contains("opens again"), "{why}");
}

/// The harm: with no list there, a removal ended 0 though it could not take away
/// the one that another command had ready, whose rename then opened the key.
#[test]
fn a_list_made_ready_that_cannot_be_taken_away_is_an_error() {
    let d = TestDir::new("key-ready-stays");
    let f = folder(&d);
    made(&f, T, "north", 90);
    fs::rename(f.path(ReadFile::Keys), f.dir().join("keys.json.5.new")).unwrap();
    fs::remove_dir_all(f.log_dir()).unwrap();
    let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
    mode(0o500);
    let stop = remove(&f, T, None).map(|gone| gone.removed);
    mode(0o700);
    let Stop(rc, why) = stop.unwrap_err();
    assert_eq!(rc, exit::FAILED);
    assert!(why.contains("is about to write one"), "{why}");
}

/// The harm: a list that was gone was said to be there still, for a folder that
/// can be changed and not listed.
#[test]
fn a_list_that_is_gone_is_not_said_to_be_there() {
    let d = TestDir::new("key-unlistable");
    let f = folder(&d);
    let one = made(&f, T, "north", 90);
    let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
    mode(0o300);
    let Stop(rc, why) = remove(&f, T, None).unwrap_err();
    mode(0o700);
    assert_eq!(rc, exit::FAILED);
    let gone = "every key is shut now: there is no list";
    assert!(why.contains(gone), "{why}");
    assert!(!why.contains("could not be taken away, or"), "{why}");
    assert!(!f.path(ReadFile::Keys).exists());
    assert!(ask(&f, &one, T).is_err());
}

/// While the list cannot be replaced, `list` and the health run call no key
/// refused that a request would still be answered for.
#[test]
fn what_still_opens_is_not_called_removed_or_closed() {
    for lost_log in [false, true] {
        let d = TestDir::new("key-stuck");
        let f = folder(&d);
        let one = made(&f, T, "north", 90);
        let mode = |m| fs::set_permissions(f.dir(), fs::Permissions::from_mode(m)).unwrap();
        mode(0o500);
        if lost_log {
            fs::remove_file(at_log(&f)).unwrap();
        } else {
            remove(&f, T, Some(&one.id)).unwrap_err();
        }
        let listed = list(&f, &at(T)).unwrap();
        let said = health(&Home::new(d.path()));
        mode(0o700);
        assert_eq!(ask(&f, &one, T), Ok(()));
        assert_eq!(listed.keys[0].state, "good");
        assert!(listed.closed.is_none() && said.closed.is_none());
        for why in [listed.still_open, said.reason] {
            assert!(why.unwrap().contains("still opens"));
        }
        assert!(list(&f, &at(T)).unwrap().still_open.is_none());
        assert!(ask(&f, &one, T).is_err());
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

/// The harm: what a key read is deleted while the key is still here, or because
/// the log of the keys is lost.
#[test]
fn the_log_of_the_reads_hears_who_is_here_and_who_left_when() {
    let d = TestDir::new("key-stay");
    let f = folder(&d);
    let home = Home::new(d.path());
    assert_eq!(stay(&home), Some(Stay::default()));
    let (here, left) = (made(&f, T, "north", 90), made(&f, T, "south", 90));
    remove(&f, T + 9, Some(&left.id)).unwrap();
    let id = |key: &Made| KeyId::of(&key.id).unwrap();
    let want = Stay {
        here: [id(&here)].into(),
        left: [(id(&left), T + 9)].into(),
    };
    assert_eq!(stay(&home), Some(want));
    fs::write(at_log(&f), "x\n").unwrap();
    assert_eq!(stay(&home), None);
    fs::remove_file(at_log(&f)).unwrap();
    assert_eq!(stay(&home), None);
}
