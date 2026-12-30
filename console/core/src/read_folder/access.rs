//! The kept access log in `read-log/`: a file for each day, and one for each
//! key whose days were shrunk. It has one writer, `tehasbot read serve`, which
//! holds a lock of its own for as long as it runs. So a command that is stuck
//! with the lock of the keys keeps no log from being read, and the two write no
//! file of one another.
//!
//! A line is a [`Line`] and nothing else.

use super::*;
use crate::read_access::{KeyId, Line};
use crate::time::{civil_from_days, days_from_civil};

/// The bound of a file that is read whole. The log in all stays under it.
const BOUND: u64 = 512 << 20;
const LOCK: &str = "access.lock";
const START: &str = "access-";
const PROGRESS: &str = ".new";

/// A file of the kept access log.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccessFile {
    /// A day, counted since 1970.
    Day(i64),
    /// The days of a key that were shrunk.
    Key(KeyId),
}

impl AccessFile {
    pub fn name(&self) -> String {
        match self {
            AccessFile::Day(day) => {
                let (year, month, day) = civil_from_days(*day);
                format!("{START}{year:04}-{month:02}-{day:02}.log")
            }
            AccessFile::Key(id) => format!("{START}key-{}.log", id.text()),
        }
    }

    fn of(name: &str) -> Option<AccessFile> {
        let word = name.strip_prefix(START)?.strip_suffix(".log")?;
        let file = match word.strip_prefix("key-") {
            Some(id) => AccessFile::Key(KeyId::of(id)?),
            None => {
                let mut parts = word.split('-').map(|part| part.parse().ok());
                let mut next = || parts.next().flatten();
                AccessFile::Day(days_from_civil(next()?, next()?, next()?))
            }
        };
        (file.name() == name).then_some(file)
    }
}

/// What a file holds.
#[derive(Debug, Default)]
pub struct Lines {
    pub lines: Vec<Line>,
    /// Whether another line than a cut one at the end does not read.
    pub is_damaged: bool,
}

impl Lines {
    fn of(bytes: &[u8]) -> Lines {
        let mut found = Lines::default();
        for line in bytes.split_inclusive(|b| *b == b'\n') {
            match serde_json::from_slice(line) {
                Ok(line) => found.lines.push(line),
                // Its answer was never sent.
                Err(_) if !line.ends_with(b"\n") => {}
                Err(_) => found.is_damaged = true,
            }
        }
        found
    }
}

/// The kept access log with its lock held.
#[derive(Debug)]
pub struct Access {
    dir: PathBuf,
    _held: Held,
}

impl ReadFolder {
    /// The kept access log, for its one writer. What a cut left of a file in
    /// progress goes.
    pub fn access(&self, wait: Duration) -> Result<Access, LockError> {
        make_dir(&self.log).map_err(LockError::Io)?;
        let access = Access {
            dir: self.log.clone(),
            _held: hold(&self.log.join(LOCK), wait)?,
        };
        for (name, _) in access.names().map_err(LockError::Io)? {
            if name.starts_with(START) && name.ends_with(PROGRESS) {
                fs::remove_file(self.log.join(name)).map_err(LockError::Io)?;
            }
        }
        Ok(access)
    }
}

/// A file of this account alone to write at its end, made when it is not there.
fn open_own(path: &Path) -> io::Result<File> {
    let file = open_log(path)?;
    alone(&file.metadata()?, FILE_MODE)?;
    Ok(file)
}

impl Access {
    /// What `file` holds; None when there is none.
    pub fn read(&self, file: &AccessFile) -> io::Result<Option<Lines>> {
        let bytes = read_own(&self.dir, &file.name(), BOUND).map_err(|e| match e {
            ReadError::Io(e) => e,
            ReadError::NotRegular => io::Error::other("something else stands in its place"),
            ReadError::Replaced => io::Error::other("it is replaced each time it is read"),
            ReadError::TooLarge => io::Error::other("it is too large"),
        })?;
        Ok(bytes.map(|bytes| Lines::of(&bytes)))
    }

    /// Add `line`, on the disk before this returns.
    pub fn append(&self, file: &AccessFile, line: &Line) -> io::Result<()> {
        own_dir(&self.dir)?;
        let open = open_own(&self.dir.join(file.name()))?;
        append_lines(open, &self.dir, std::slice::from_ref(line))
    }

    /// Put `lines` in the place of what `file` has, whole or not at all. The
    /// bytes it has then.
    pub fn replace(&self, file: &AccessFile, lines: &[Line]) -> io::Result<u64> {
        own_dir(&self.dir)?;
        let path = self.dir.join(file.name());
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            found => {
                let found = found?;
                if !found.is_file() {
                    return refused("not a plain file").map(|()| 0);
                }
                alone(&found, FILE_MODE)?;
            }
        }
        let mut bytes = Vec::new();
        for line in lines {
            bytes.extend(crate::read_access::line_of(line));
        }
        write_atomic(&path, &bytes, FILE_MODE, &Temp::Predictable)?;
        Ok(bytes.len() as u64)
    }

    pub fn remove(&self, file: &AccessFile) -> io::Result<()> {
        fs::remove_file(self.dir.join(file.name()))?;
        File::open(&self.dir)?.sync_all()
    }

    /// Keep what `file` is under another name.
    pub fn put_aside(&self, file: &AccessFile, now: i64) -> io::Result<PathBuf> {
        aside(&self.dir, &file.name(), now)
    }

    /// The files of this log, each with its bytes.
    pub fn files(&self) -> io::Result<Vec<(AccessFile, u64)>> {
        let named = |(name, len): (String, u64)| Some((AccessFile::of(&name)?, len));
        Ok(self.names()?.into_iter().filter_map(named).collect())
    }

    /// The bytes of all that is in the folder, the log of the keys and what was
    /// put aside among them.
    pub fn size(&self) -> io::Result<u64> {
        Ok(self.names()?.iter().map(|(_, len)| len).sum())
    }

    fn names(&self) -> io::Result<Vec<(String, u64)>> {
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            match entry.metadata() {
                Ok(found) => names.extend(
                    entry
                        .file_name()
                        .into_string()
                        .map(|n| (n, found.len()))
                        .ok(),
                ),
                // One of a command.
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        Ok(names)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read_access::{day_of, Kind, LogWord, RunId, Span};
    use crate::testdir::TestDir;
    use std::os::unix::fs::symlink;

    const NOW: i64 = 1_800_000_000;

    fn folder(d: &TestDir) -> ReadFolder {
        ReadFolder::of(&Home::new(d.path()))
    }

    fn today() -> AccessFile {
        AccessFile::Day(day_of(NOW))
    }

    fn line(count: u64) -> Line {
        Line::Read {
            key: KeyId::of("0a1b2c3d").unwrap(),
            run: RunId::of("work-7-1792485967").unwrap(),
            file: LogWord::of("err"),
            span: Span {
                count,
                ..Span::once(NOW)
            },
        }
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_file_has_one_name_and_no_other_is_one() {
        let key = AccessFile::Key(KeyId::of("0a1b2c3d").unwrap());
        assert_eq!(today().name(), "access-2027-01-15.log");
        assert_eq!(key.name(), "access-key-0a1b2c3d.log");
        for file in [today(), key] {
            assert_eq!(AccessFile::of(&file.name()), Some(file));
        }
        for name in [
            "keys.log",
            "access.lock",
            "access-2027-1-15.log",
            "access-2027-02-30.log",
            "access-2027-01-15.log.new",
            "access-key-0A1B2C3D.log",
            "access-x.log",
        ] {
            assert_eq!(AccessFile::of(name), None, "{name}");
        }
    }

    /// The harm: another account reads which key read what, also while a file is
    /// written.
    #[test]
    fn each_file_is_the_owners_alone_and_an_open_one_is_not_used() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let d = TestDir::new("access-modes");
        let access = folder(&d).access(Duration::ZERO).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let looks = Rc::clone(&seen);
        crate::file::in_progress::watch(move |tmp| looks.borrow_mut().push(mode(tmp)));
        access.append(&today(), &line(1)).unwrap();
        let path = d.join("read-log").join(today().name());
        assert_eq!(mode(&path), 0o600);
        access.replace(&today(), &[line(2)]).unwrap();
        assert_eq!(seen.take(), [0o600, 0o600]);
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&d.join("read-log")), 0o700);
        for (at, wide, narrow) in [(path, 0o640, 0o600), (d.join("read-log"), 0o750, 0o700)] {
            fs::set_permissions(&at, Permissions::from_mode(wide)).unwrap();
            assert!(access.append(&today(), &line(1)).is_err());
            assert!(access.replace(&today(), &[line(1)]).is_err());
            assert!(access.read(&today()).is_err());
            assert_eq!(mode(&at), wide, "it was mended");
            fs::set_permissions(&at, Permissions::from_mode(narrow)).unwrap();
        }
        assert_eq!(access.read(&today()).unwrap().unwrap().lines, [line(2)]);
    }

    #[test]
    fn a_cut_line_at_the_end_is_no_damage_and_any_other_is() {
        let d = TestDir::new("access-cut");
        let access = folder(&d).access(Duration::ZERO).unwrap();
        assert!(access.read(&today()).unwrap().is_none());
        access.append(&today(), &line(1)).unwrap();
        let path = d.join("read-log").join(today().name());
        let whole = fs::read_to_string(&path).unwrap();
        fs::write(&path, whole.clone() + &whole[..40]).unwrap();
        let found = access.read(&today()).unwrap().unwrap();
        assert_eq!((found.lines, found.is_damaged), (vec![line(1)], false));
        access.append(&today(), &line(2)).unwrap();
        let found = access.read(&today()).unwrap().unwrap();
        assert_eq!(found.lines, [line(1), line(2)]);
        assert!(found.is_damaged);
    }

    #[test]
    fn no_link_is_followed() {
        let d = TestDir::new("access-link");
        let access = folder(&d).access(Duration::ZERO).unwrap();
        let other = d.join("other");
        fs::write(&other, "other").unwrap();
        symlink(&other, d.join("read-log").join(today().name())).unwrap();
        assert!(access.append(&today(), &line(1)).is_err());
        assert!(access.replace(&today(), &[line(1)]).is_err());
        assert_eq!(fs::read(&other).unwrap(), b"other");
    }

    /// The harm: two writers each keep half, or a command that is stuck with the
    /// lock of the keys stops the reads.
    #[test]
    fn it_has_one_writer_and_does_not_wait_for_a_command() {
        let d = TestDir::new("access-lock");
        let f = folder(&d);
        let _command = f.lock(Duration::ZERO).unwrap();
        let access = f.access(Duration::ZERO).unwrap();
        assert!(matches!(f.access(Duration::ZERO), Err(LockError::Busy)));
        drop(access);
        // What a cut left goes with the next writer, and nothing else does.
        for name in ["access-2027-01-15.log.new", "keys.log", "x.new"] {
            fs::write(d.join("read-log").join(name), "1234").unwrap();
        }
        let access = f.access(Duration::ZERO).unwrap();
        assert_eq!(access.size().unwrap(), 8);
        assert!(access.files().unwrap().is_empty());
        let count = Line::Stranger {
            kind: Kind::of("no-key").unwrap(),
            count: 2,
        };
        let len = access.replace(&today(), &[count]).unwrap();
        assert_eq!(access.files().unwrap(), [(today(), len)]);
        assert_eq!(access.size().unwrap(), 8 + len);
    }

    /// The harm: a log whose files cannot be looked at counts as an empty one, and
    /// is never shortened.
    #[test]
    fn files_that_cannot_be_looked_at_are_an_error_and_not_none() {
        use std::os::unix::fs::PermissionsExt;
        if rustix::process::geteuid().is_root() {
            eprintln!("SKIPPED: root can look at every file");
            return;
        }
        let d = TestDir::new("access-shut");
        let access = folder(&d).access(std::time::Duration::ZERO).unwrap();
        access.append(&today(), &line(1)).unwrap();
        assert_eq!(access.files().unwrap().len(), 1);
        let dir = d.join("read-log");
        let mode = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode)).unwrap();
        mode(0o600);
        let found = (access.files().is_err(), access.size().is_err());
        mode(0o700);
        assert_eq!(found, (true, true));
    }
}
