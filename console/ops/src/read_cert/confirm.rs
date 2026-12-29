//! `tehas read confirm`: a person says that this machine was only stopped, so
//! the state of the read interface is not an old one
//! (docs/specs/2026-12-24-read-interface.md, "An old state is noticed").
//!
//!   console tehas read confirm
//!
//! It writes the time and nothing else. A machine that was only off and one
//! that was restored look the same, so it says what is confirmed, and says it
//! before it writes: from the time on the port can open. It refuses where the
//! files show that a step after a restore is not done.
//!
//! Exit: 0 written, or nothing was there to confirm; 1 refused or failed; 64
//! usage; 75 another command holds the folder; 78 no home is named.

use super::{files, lock, no_use, Fail, Slot};
use crate::read_key;
use tehas_core::home::Home;
use tehas_core::read_folder::{alive_text, ReadFile, ReadFolder, Standing, Written};
use tehas_core::{clock, exit, read_keys, time};

const USAGE: &str = "usage: tehas read confirm";
const STEPS: &str = "After a restore, a copy or a return from 2.3 every key goes and a new certificate is made first: tehas help read-cert has the steps";

pub fn main(given: &[String]) -> u8 {
    if given != ["confirm"] {
        eprintln!("{USAGE}");
        return exit::USAGE;
    }
    let Some(home) = Home::of_host() else {
        eprintln!("tehas read confirm: neither TEHAS_HOME nor HOME is set");
        return exit::SETTINGS;
    };
    let show = |text: &str| match tehas_core::out::print(&format!("{text}\n")) {
        exit::OK => Ok(()),
        rc => Err((rc, "the answer could not be written".to_string())),
    };
    match confirm(&home, time::now, clock::synchronised, show) {
        Ok(()) => exit::OK,
        Err((rc, why)) => {
            eprintln!("tehas read confirm: {why}");
            rc
        }
    }
}

/// `show` prints. What it could not print is not confirmed.
fn confirm(
    home: &Home,
    now: impl Fn() -> i64,
    synchronised: impl Fn() -> bool,
    show: impl Fn(&str) -> Result<(), Fail>,
) -> Result<(), Fail> {
    let folder = ReadFolder::of(home);
    let refused = |why: String| (exit::FAILED, format!("nothing was written: {why}"));
    if !synchronised() {
        return Err(refused(
            "the system does not say that its clock is synchronised (timedatectl), and the time of a wrong clock would hide an old state".to_string(),
        ));
    }
    if folder.standing(now(), true) == Standing::New {
        return show(&format!(
            "nothing to confirm: {} has no key, no certificate and no time",
            folder.dir().display()
        ));
    }
    // Before the lock: it takes that itself to look a second time.
    if let Some(why) = read_key::health(home).reason {
        return Err(refused(format!(
            "{why}. Run tehas read-key list first, which puts right what it can. {STEPS}"
        )));
    }
    let locked = lock(&folder)?;
    let held = files(&folder)?;
    let store = read_keys::load(&folder)
        .map_err(|_| refused("the list of keys cannot be read".to_string()))?;
    let keys = store.map_or(0, |store| store.items.len());
    let certificate = match (&held.current, &held.next) {
        (Slot::Broken, _) => {
            return Err(refused(format!(
                "{} is no private key with its certificate. Put it back, or make a new one (tehas read-cert make) and switch to it. {STEPS}",
                folder.path(ReadFile::Current).display()
            )))
        }
        // With a key in the list a waiting one is a renewal like any other.
        (current, Slot::Holds(next)) if keys == 0 || *current == Slot::Absent => {
            return Err(refused(format!(
                "a certificate waits that is not served yet, and the server would show the old one or none. Switch to it first: tehas read-cert switch --to {}. {STEPS}",
                next.pin
            )))
        }
        (Slot::Holds(cert), _) => format!("{}, made {}", cert.pin, time::iso(cert.made)),
        (Slot::Absent, Slot::Broken) => return Err(refused(no_use(&folder))),
        (Slot::Absent, _) => "none, the server makes the first".to_string(),
    };
    let before = match folder.written() {
        Written::At(at) => time::iso(at),
        Written::Never | Written::Unreadable => "none that can be read".to_string(),
    };
    show(&format!(
        "This confirms that the machine was only stopped, and that the keys and the certificate here are not from an older day.\n\
         {STEPS}.\n\
         last time    {before}\n\
         keys         {keys}\n\
         certificate  {certificate}"
    ))
    .map_err(|(rc, why)| (rc, format!("nothing was written: {why}")))?;
    let now = now();
    locked
        .write(ReadFile::Alive, alive_text(now).as_bytes())
        .map_err(|e| {
            let path = folder.path(ReadFile::Alive);
            (
                exit::FAILED,
                format!("could not write {}: {e}", path.display()),
            )
        })?;
    show(&format!(
        "confirmed at {}: the port can open from now on. If it was not so, keep tehas-read.service off until the steps are done\n\
         Else start the server: tehas help read has the command",
        time::iso(now)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_cert::{lock, make, plant, slot, switch, DAYS};
    use std::cell::RefCell;
    use std::fs;
    use std::path::Path;
    use tehas_core::testdir::TestDir;

    const HOUR: i64 = 3600;

    /// What it shows.
    fn at(dir: &TestDir, now: i64) -> Result<String, Fail> {
        let shown = RefCell::new(String::new());
        let show = |text: &str| {
            shown.borrow_mut().push_str(text);
            Ok(())
        };
        confirm(&Home::new(dir.path()), || now, || true, show)?;
        Ok(shown.into_inner())
    }

    fn folder(dir: &TestDir) -> ReadFolder {
        ReadFolder::of(&Home::new(dir.path()))
    }

    /// The names and bytes of `read/`.
    fn held(dir: &Path) -> Vec<(String, Vec<u8>)> {
        let mut held: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap())
            .map(|e| {
                let name = e.file_name().into_string().unwrap();
                (name, fs::read(e.path()).unwrap())
            })
            .collect();
        held.sort();
        held
    }

    /// Refused with 1, these words, and nothing changed.
    #[track_caller]
    fn refuses(dir: &TestDir, now: i64, words: &str) {
        let before = held(folder(dir).dir());
        let (rc, why) = at(dir, now).unwrap_err();
        assert_eq!(rc, 1, "{why}");
        assert!(why.starts_with("nothing was written: "), "{why}");
        assert!(why.contains(words), "{why}");
        assert_eq!(held(folder(dir).dir()), before);
    }

    #[test]
    fn it_writes_the_time_and_nothing_else_and_says_what_it_confirms() {
        let (dir, now) = (TestDir::new("confirm"), time::now());
        plant(dir.path(), now - 5 * HOUR);
        let folder = folder(&dir);
        assert_eq!(folder.standing(now, true), Standing::Old);
        let before = held(folder.dir());
        let said = at(&dir, now).unwrap();
        assert_eq!(folder.written(), Written::At(now));
        assert_eq!(folder.standing(now, true), Standing::Good);
        let changed: Vec<String> = held(folder.dir())
            .into_iter()
            .filter(|file| !before.contains(file))
            .map(|(name, _)| name)
            .collect();
        assert_eq!(changed, ["alive"]);
        let pin = slot(&folder, ReadFile::Current).unwrap();
        for part in [
            &pin.cert().unwrap().pin,
            &time::iso(now - 5 * HOUR),
            "keys         0",
            "tehas help read-cert",
        ] {
            assert!(said.contains(part), "{part}: {said}");
        }

        // No time at all is confirmed too.
        fs::remove_file(folder.path(ReadFile::Alive)).unwrap();
        assert!(at(&dir, now).unwrap().contains("none that can be read"));
        assert_eq!(folder.written(), Written::At(now));
    }

    #[test]
    fn a_new_home_has_nothing_to_confirm_and_gets_no_folder() {
        let dir = TestDir::new("confirm-new");
        assert!(at(&dir, time::now()).unwrap().starts_with("nothing to"));
        assert!(!folder(&dir).dir().exists());
    }

    /// The harm: the time of a wrong clock hides an old state, or shuts the
    /// port once the clock is right.
    #[test]
    fn with_a_clock_that_is_not_synchronised_nothing_is_written() {
        let (dir, now) = (TestDir::new("confirm-clock"), time::now());
        plant(dir.path(), now - 5 * HOUR);
        let home = Home::new(dir.path());
        let (rc, why) = confirm(&home, || now, || false, |_| Ok(())).unwrap_err();
        assert_eq!(rc, 1);
        assert!(why.contains("synchronised"), "{why}");
        assert_eq!(folder(&dir).written(), Written::At(now - 5 * HOUR));
    }

    /// The harm: a person reads what was confirmed when the port can open
    /// already, or never.
    #[test]
    fn what_is_confirmed_is_shown_before_the_time_is_written() {
        let (dir, now) = (TestDir::new("confirm-shown"), time::now());
        plant(dir.path(), now - 5 * HOUR);
        let folder = folder(&dir);
        let old = Written::At(now - 5 * HOUR);
        let home = Home::new(dir.path());
        let unshown = |_: &str| Err((141, "unshown".to_string()));
        let (rc, why) = confirm(&home, || now, || true, unshown).unwrap_err();
        assert_eq!((rc, &*why), (141, "nothing was written: unshown"));
        assert_eq!(folder.written(), old);

        let seen = RefCell::new(Vec::new());
        let show = |text: &str| {
            let is_stepped = text.contains("tehas help read-cert");
            seen.borrow_mut().push((is_stepped, folder.written()));
            Ok(())
        };
        confirm(&home, || now, || true, show).unwrap();
        assert_eq!(seen.into_inner(), [(true, old), (false, Written::At(now))]);
    }

    /// The harm: the port opens on a state of which the files show that the
    /// steps after a restore were left half done.
    #[test]
    fn it_refuses_what_shows_that_a_step_is_not_done() {
        let (dir, now) = (TestDir::new("confirm-steps"), time::now());
        plant(dir.path(), now - 5 * HOUR);
        let folder = folder(&dir);

        // Every key is out and the new certificate waits: no switch yet.
        let made = make(&lock(&folder).unwrap(), DAYS, true, now).unwrap();
        refuses(&dir, now, &format!("switch --to {}", made.cert.pin));
        switch(&lock(&folder).unwrap(), &made.cert.pin).unwrap();
        at(&dir, now).unwrap();

        // The list is one that nobody can vouch for.
        crate::read_key::plant_closed(dir.path());
        refuses(&dir, now, "tehas read-key remove --all");
        fs::remove_file(folder.path(ReadFile::Keys)).unwrap();

        fs::write(folder.path(ReadFile::Current), "x").unwrap();
        refuses(&dir, now, "current.pem is no private key");
        fs::remove_file(folder.path(ReadFile::Current)).unwrap();
        lock(&folder).unwrap().write(ReadFile::Next, b"x").unwrap();
        refuses(&dir, now, "tehas read-cert make --replace");
    }
}
