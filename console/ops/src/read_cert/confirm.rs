//! `tehas read confirm`: a person says that this machine was only stopped, so
//! the state of the read interface is not an old one
//! (docs/specs/2026-12-24-read-interface.md, "An old state is noticed").
//!
//!   console tehas read confirm
//!
//! It writes the time and nothing else. A machine that was only off and one
//! that was restored look the same, so it says what is confirmed. It refuses
//! where the files show that a step after a restore is not done.
//!
//! Exit: 0 written, or nothing was there to confirm; 1 refused or failed; 64
//! usage; 75 another command holds the folder; 78 no home is named.

use super::{files, lock, Fail, Slot};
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
    match confirm(&home, time::now, clock::synchronised) {
        Ok(text) => {
            let rc = tehas_core::out::print(&format!("{text}\n"));
            if rc == exit::FAILED {
                eprintln!("tehas read confirm: the answer could not be written");
            }
            rc
        }
        Err((rc, why)) => {
            eprintln!("tehas read confirm: {why}");
            rc
        }
    }
}

pub(super) fn confirm(
    home: &Home,
    now: impl Fn() -> i64,
    synchronised: impl Fn() -> bool,
) -> Result<String, Fail> {
    let folder = ReadFolder::of(home);
    let refused = |why: String| (exit::FAILED, format!("nothing was written: {why}"));
    if !synchronised() {
        return Err(refused(
            "the system does not say that its clock is synchronised (timedatectl), and the time of a wrong clock would hide an old state".to_string(),
        ));
    }
    if folder.standing(now(), true) == Standing::New {
        return Ok(format!(
            "nothing to confirm: {} has no key, no certificate and no time",
            folder.dir().display()
        ));
    }
    // Before the lock: it takes that itself to look a second time.
    if let Some(why) = read_key::health(home).reason {
        return Err(refused(format!("{why}. {STEPS}")));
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
        (Slot::Absent, _) => "none, the server makes the first".to_string(),
    };
    let before = match folder.written() {
        Written::At(at) => time::iso(at),
        Written::Never | Written::Unreadable => "none that can be read".to_string(),
    };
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
    Ok(format!(
        "confirmed: this machine was only stopped, and the keys and the certificate here are not from an older day\n\
         last time    {before}\n\
         now          {}\n\
         keys         {keys}\n\
         certificate  {certificate}\n\
         If that is not so, stop here: {STEPS}\n\
         Then start the server: tehas help read has the command",
        time::iso(now)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_cert::{lock, make, plant, slot, switch, DAYS};
    use std::fs;
    use std::path::Path;
    use tehas_core::testdir::TestDir;

    const HOUR: i64 = 3600;

    fn at(dir: &TestDir, now: i64) -> Result<String, Fail> {
        confirm(&Home::new(dir.path()), || now, || true)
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
        let (rc, why) = confirm(&home, || now, || false).unwrap_err();
        assert_eq!(rc, 1);
        assert!(why.contains("synchronised"), "{why}");
        assert_eq!(folder(&dir).written(), Written::At(now - 5 * HOUR));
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
    }
}
