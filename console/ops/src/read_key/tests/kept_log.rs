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

        assert!(!settle_here(&home), "{how}: the port stays shut");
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
/// an old list would open them. It is said until every key is out.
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
    remove(&f, T, None).unwrap();
    assert_eq!(health(&home), Health::default());
    fs::remove_file(f.path(ReadFile::Keys)).unwrap();
    assert_eq!(health(&home), Health::default(), "every key is out");
}

/// A log that cannot be put aside: no key goes, and the words say so.
#[test]
fn a_log_that_cannot_be_put_aside_leaves_the_keys_and_says_so() {
    let d = TestDir::new("key-fixed");
    let f = folder(&d);
    let one = made(&f, T, "north", 90);
    let mode = |p: &std::path::Path, m| {
        fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    };
    mode(&at_log(&f), 0o644);
    mode(f.log_dir(), 0o500);
    let gone = remove(&f, T, None);
    mode(f.log_dir(), 0o700);
    let Stop(rc, why) = gone.unwrap_err();
    assert!(
        rc == 1 && why.contains("no key is taken out and each opens"),
        "{why}"
    );
    assert_eq!(ask(&f, &one, T), Ok(()));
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
