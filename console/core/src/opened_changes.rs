//! The numbers of the pull requests a cycle of an issue opened, by the host's
//! own answer to the open. A later attempt may merge the one an earlier opened,
//! so no start, stop or end clears them. A container writes none of it.
//!
//! The file is `state/cycles/<issue>.opened-changes.json`, a JSON list.

use crate::cycle_notes::Note;
use crate::file::{write_atomic, Temp};
use crate::home::Home;
use std::collections::BTreeSet;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub fn path(home: &Path, issue: u64) -> PathBuf {
    Home::new(home).cycle_note(issue, Note::OpenedChanges)
}

/// The numbers kept for `issue`: none where there is no file. Err for one
/// that does not read, of which nothing counts.
pub fn read(home: &Path, issue: u64) -> Result<BTreeSet<u64>, String> {
    let p = path(home, issue);
    let bad = |why: String| format!("{}: {why}", p.display());
    match fs::read_to_string(&p) {
        Ok(text) => parsed(&text).ok_or_else(|| bad("not a list of numbers".into())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(bad(e.to_string())),
    }
}

fn parsed(text: &str) -> Option<BTreeSet<u64>> {
    serde_json::from_str(text).ok()
}

/// Keeps `no` with those of `issue`. A file that is no list is written anew:
/// no number is guessed. One the disk did not give may hold some, and stays.
pub fn add(home: &Path, issue: u64, no: u64) -> Result<(), String> {
    let p = path(home, issue);
    let mut all = match fs::read(&p) {
        Err(e) if e.kind() != ErrorKind::NotFound => return Err(format!("{}: {e}", p.display())),
        got => got
            .ok()
            .and_then(|bytes| parsed(&String::from_utf8_lossy(&bytes)))
            .unwrap_or_default(),
    };
    all.insert(no);
    serde_json::to_vec(&all)
        .map_err(std::io::Error::other)
        .and_then(|bytes| write_atomic(&p, &bytes, 0o600, &Temp::Pid))
        .map_err(|e| format!("{}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cycle_notes;
    use crate::testdir::TestDir;

    #[test]
    fn the_numbers_of_an_issue_are_kept_apart_and_outlive_every_clearing() {
        let d = TestDir::new("opened-changes");
        let home = d.path();
        fs::create_dir_all(Home::new(home).cycles_dir()).unwrap();
        assert_eq!(read(home, 7), Ok(BTreeSet::new()));
        for no in [60, 50, 60] {
            add(home, 7, no).unwrap();
        }
        let cleared = cycle_notes::stopped()
            .chain(cycle_notes::started())
            .chain(cycle_notes::ENDED);
        for name in cleared {
            let _ = fs::remove_file(Home::new(home).cycle_note(7, name));
        }
        assert_eq!(read(home, 7), Ok(BTreeSet::from([50, 60])));
        assert_eq!(read(home, 70), Ok(BTreeSet::new()));
        for bad in ["{", "[\"50\"]", "[-1]", "50"] {
            fs::write(path(home, 7), bad).unwrap();
            assert!(read(home, 7).is_err(), "{bad}");
        }
        add(home, 7, 61).unwrap();
        assert_eq!(read(home, 7), Ok(BTreeSet::from([61])));
        // One the disk did not give may hold numbers: it is left as it is.
        fs::remove_file(path(home, 7)).unwrap();
        std::os::unix::fs::symlink(path(home, 7), path(home, 7)).unwrap();
        assert_eq!(add(home, 7, 62), read(home, 7).map(|_| ()));
        assert!(add(home, 7, 62).is_err());
    }
}
