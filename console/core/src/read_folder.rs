//! The two folders of the read interface in a tehas home: `read/`, which
//! holds the keys' hashes and the certificate with its private key, and
//! `read-log/`, which holds the kept log and the lock of both. This is the one
//! place that makes them and writes their files whole.
//!
//! Each folder has mode 0700 and each file 0600 from its first byte, whatever
//! the umask is. A folder that is a link, another account's or open to others
//! is refused and not mended: what stood open may have been read. A file is
//! written under another name, is on the disk before it is renamed, and the
//! folder is on the disk after it, so a reader sees the old one or the new one
//! and a cut leaves one of the two.
//!
//! Only who holds the lock can write ([`Locked`]). It is one lock for the keys
//! and the certificate.
//!
//! The lock stands in `read-log/` and not in `read/`: the read server's
//! container is given `read/`, and who may open a file may lock it, on a
//! read-only mount too. A container that was taken over could then keep
//! `tehas read-key remove` waiting for as long as it runs.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::file::{own_uid, read_regular, write_atomic, ReadError, Temp};
use crate::home::Home;
use crate::lock::Held;

/// The mode of both folders.
pub const FOLDER_MODE: u32 = 0o700;
/// The mode of every file in them.
pub const FILE_MODE: u32 = 0o600;

/// How long a command waits for the folder's lock before it gives up.
pub const LOCK_WAIT: Duration = Duration::from_secs(10);
/// The oldest that the time in `alive` may be, in seconds.
pub const ALIVE_OLDEST: i64 = 3600;
/// How far ahead of the clock it may be, in seconds.
pub const ALIVE_AHEAD: i64 = 300;

/// The bound of a file of `read-log/` that is read whole.
const LOG_BOUND: u64 = 64 << 20;
/// How long apart the lock is tried.
const LOCK_APART: Duration = Duration::from_millis(50);

/// A file of `read/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadFile {
    /// The keys, each with the hash of its secret.
    Keys,
    /// The certificate that is served, with its private key.
    Current,
    /// The certificate that waits for the switch, with its private key.
    Next,
    /// The time the interface was last known to run.
    Alive,
}

impl ReadFile {
    pub const ALL: [ReadFile; 4] = [
        ReadFile::Keys,
        ReadFile::Current,
        ReadFile::Next,
        ReadFile::Alive,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            ReadFile::Keys => "keys.json",
            ReadFile::Current => "current.pem",
            ReadFile::Next => "next.pem",
            ReadFile::Alive => "alive",
        }
    }
}

/// Why the lock was not taken.
#[derive(Debug)]
pub enum LockError {
    /// Another command held it for the whole wait: the command ends with
    /// `exit::read::BUSY`.
    Busy,
    /// The folder or the file of the lock is refused or cannot be made.
    Io(io::Error),
}

/// The folders of one home. Naming them makes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadFolder {
    dir: PathBuf,
    log: PathBuf,
}

impl ReadFolder {
    pub fn of(home: &Home) -> ReadFolder {
        ReadFolder {
            dir: home.read_dir(),
            log: home.read_log_dir(),
        }
    }

    /// `read/` itself.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// `read-log/` itself.
    pub fn log_dir(&self) -> &Path {
        &self.log
    }

    pub fn path(&self, file: ReadFile) -> PathBuf {
        self.dir.join(file.name())
    }

    /// The bytes of a file of `read/`; None when there is none. A link, a
    /// folder or a file over `bound` bytes is an error. It asks for no lock.
    pub fn read(&self, file: ReadFile, bound: u64) -> Result<Option<Vec<u8>>, ReadError> {
        match read_regular(&self.path(file), bound) {
            Ok((bytes, _)) => Ok(Some(bytes)),
            Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Whether the time in `alive` fits the clock that says `now`: at most an
    /// hour old and at most five minutes ahead. A missing one, and one that
    /// cannot be read, does not. It says nothing of whether the clock is right.
    pub fn alive_fits(&self, now: i64) -> bool {
        let Ok(Some(bytes)) = self.read(ReadFile::Alive, 64) else {
            return false;
        };
        std::str::from_utf8(&bytes)
            .ok()
            .and_then(|t| crate::time::from_iso(t.trim_end()))
            .is_some_and(|t| t >= now - ALIVE_OLDEST && t <= now + ALIVE_AHEAD)
    }

    /// The text of a file of `read-log/`, empty when there is none.
    pub fn read_log(&self, name: &str) -> Result<String, ReadError> {
        match read_regular(&self.log.join(name), LOG_BOUND) {
            Ok((bytes, _)) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
            Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(e) => Err(e),
        }
    }

    /// The lock that a command which writes holds from its first look to its
    /// last write, waited for as long as `wait` ([`LOCK_WAIT`] for a command).
    /// Both folders are made here, or refused.
    pub fn lock(&self, wait: Duration) -> Result<Locked<'_>, LockError> {
        make_dir(&self.log).map_err(LockError::Io)?;
        make_dir(&self.dir).map_err(LockError::Io)?;
        let nofollow = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
        let mut file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(FILE_MODE)
            .custom_flags(nofollow.bits() as i32)
            .open(self.log.join("lock"))
            .map_err(LockError::Io)?;
        let until = Instant::now() + wait;
        loop {
            match Held::try_take(file) {
                Ok(held) => {
                    return Ok(Locked {
                        folder: self,
                        _held: held,
                    })
                }
                Err((TryLockError::WouldBlock, back)) => file = back,
                Err((TryLockError::Error(e), _)) => return Err(LockError::Io(e)),
            }
            if Instant::now() >= until {
                return Err(LockError::Busy);
            }
            std::thread::sleep(LOCK_APART);
        }
    }
}

/// The folders with their lock held, which is given back when this drops.
#[derive(Debug)]
pub struct Locked<'a> {
    folder: &'a ReadFolder,
    _held: Held,
}

impl Locked<'_> {
    /// The folders this holds.
    pub fn folder(&self) -> &ReadFolder {
        self.folder
    }

    /// Write a file of `read/` whole or not at all. When the bytes cannot be
    /// written the old file stands as it was.
    pub fn write(&self, file: ReadFile, bytes: &[u8]) -> io::Result<()> {
        // One name for the file in progress, so what a cut left of a private
        // key goes with the next write.
        write_atomic(
            &self.folder.path(file),
            bytes,
            FILE_MODE,
            &Temp::Predictable,
        )?;
        self.sync()
    }

    /// Put one file of `read/` in the place of another, by one rename.
    pub fn rename(&self, from: ReadFile, to: ReadFile) -> io::Result<()> {
        fs::rename(self.folder.path(from), self.folder.path(to))?;
        self.sync()
    }

    /// Write the time `now`, in seconds since 1970, to `alive`, but only in a
    /// folder that has no keys, no certificate and no `alive`. The command
    /// that makes the first key or certificate calls it before it writes.
    /// Whether it was written.
    ///
    /// In any other folder a missing time is a sign of an old state, and a
    /// fresh one would hide it. So a name that cannot be looked at is an error,
    /// and a keys file counts though it may hold no key.
    pub fn first_alive(&self, now: i64) -> io::Result<bool> {
        for file in ReadFile::ALL {
            match fs::symlink_metadata(self.folder.path(file)) {
                Ok(_) => return Ok(false),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        self.write(ReadFile::Alive, alive_text(now).as_bytes())?;
        Ok(true)
    }

    /// Add `lines` to a file of `read-log/`, on the disk before it returns.
    /// What a cut left of a line at its end stays a line of its own.
    pub fn append_log(&self, name: &str, lines: &[String]) -> io::Result<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let nofollow = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .mode(FILE_MODE)
            .custom_flags(nofollow.bits() as i32)
            .open(self.folder.log.join(name))?;
        if !file.metadata()?.is_file() {
            return Err(io::Error::new(ErrorKind::InvalidInput, "not a plain file"));
        }
        let mut text = String::new();
        if file.metadata()?.len() > 0 {
            let mut last = [0u8];
            file.seek(SeekFrom::End(-1))?;
            file.read_exact(&mut last)?;
            if last != *b"\n" {
                text.push('\n');
            }
        }
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        File::open(&self.folder.log)?.sync_all()
    }

    fn sync(&self) -> io::Result<()> {
        File::open(&self.folder.dir)?.sync_all()
    }
}

/// What `alive` holds: the time as tehas writes it, and a line break.
pub fn alive_text(now: i64) -> String {
    format!("{}\n", crate::time::iso(now))
}

/// A folder made with mode 0700, or one that stands and is this account's
/// alone. Its parent must be there: a home is not made here.
fn make_dir(dir: &Path) -> io::Result<()> {
    match DirBuilder::new().mode(FOLDER_MODE).create(dir) {
        // The umask may have taken more than the mode leaves out.
        Ok(()) => return fs::set_permissions(dir, Permissions::from_mode(FOLDER_MODE)),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let found = fs::symlink_metadata(dir)?;
    let refused = |why: &str| Err(io::Error::new(ErrorKind::PermissionDenied, why));
    if !found.is_dir() {
        return refused("it is not a folder");
    }
    if own_uid() != Some(found.uid()) {
        return refused("it belongs to another account");
    }
    if found.permissions().mode() & 0o7777 & !FOLDER_MODE != 0 {
        return refused("other accounts can open it: its mode must be 0700");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::os::unix::fs::symlink;

    fn folder(d: &TestDir) -> ReadFolder {
        ReadFolder::of(&Home::new(d.path()))
    }

    fn mode(p: &Path) -> u32 {
        fs::symlink_metadata(p).unwrap().permissions().mode() & 0o7777
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn both_folders_are_the_owners_alone_and_so_is_each_file() {
        let d = TestDir::new("read-modes");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        for file in ReadFile::ALL {
            locked.write(file, b"x").unwrap();
            assert_eq!(mode(&f.path(file)), 0o600, "{file:?}");
        }
        assert_eq!(mode(f.dir()), 0o700);
        assert_eq!(mode(f.log_dir()), 0o700);
        assert_eq!(mode(&f.log_dir().join("lock")), 0o600);
    }

    /// The file in progress is closed to others too, at every moment that a
    /// second thread can see.
    #[test]
    fn a_file_is_the_owners_alone_while_it_is_written() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let d = TestDir::new("read-progress");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        let done = AtomicBool::new(false);
        let tmp = f.dir().join("next.pem.new");
        let (seen, open) = std::thread::scope(|s| {
            let watch = s.spawn(|| {
                let (mut seen, mut open) = (0, 0);
                while !done.load(Ordering::Relaxed) {
                    if let Ok(m) = fs::symlink_metadata(&tmp) {
                        seen += 1;
                        open += u32::from(m.permissions().mode() & 0o077 != 0);
                    }
                }
                (seen, open)
            });
            for _ in 0..100 {
                locked.write(ReadFile::Next, &[b'x'; 4096]).unwrap();
            }
            done.store(true, Ordering::Relaxed);
            watch.join().unwrap()
        });
        assert!(seen > 0, "the file in progress was never seen");
        assert_eq!(open, 0, "of {seen} looks");
    }

    #[test]
    fn a_folder_that_others_can_open_is_refused_and_left_as_it_is() {
        for wide in [0o755, 0o710, 0o701, 0o1700] {
            let d = TestDir::new("read-open");
            let f = folder(&d);
            fs::create_dir(f.dir()).unwrap();
            fs::set_permissions(f.dir(), Permissions::from_mode(wide)).unwrap();
            assert!(
                matches!(f.lock(Duration::ZERO), Err(LockError::Io(_))),
                "{wide:o}"
            );
            assert_eq!(mode(f.dir()), wide);
            assert!(names(f.dir()).is_empty());
        }
    }

    /// `/` stands for a folder of another account.
    #[test]
    fn a_folder_of_another_account_is_refused() {
        let e = make_dir(Path::new("/")).unwrap_err();
        if own_uid() != Some(0) {
            assert!(e.to_string().contains("another account"), "{e}");
        }
    }

    /// What a cut write left behind is gone with the next one.
    #[test]
    fn no_file_in_progress_is_left() {
        let d = TestDir::new("read-left");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Next, b"old").unwrap();
        fs::write(f.dir().join("next.pem.new"), "half").unwrap();
        assert_eq!(f.read(ReadFile::Next, 9).unwrap().unwrap(), b"old");
        locked.write(ReadFile::Next, b"new").unwrap();
        assert_eq!(names(f.dir()), ["next.pem"]);
        assert_eq!(f.read(ReadFile::Next, 9).unwrap().unwrap(), b"new");
    }

    /// A write that fails leaves the old file and nothing beside it.
    #[test]
    fn a_write_that_fails_leaves_the_old_file() {
        let d = TestDir::new("read-fails");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Keys, b"old").unwrap();
        // A folder under the name of the file in progress: it cannot be made.
        fs::create_dir(f.dir().join("keys.json.new")).unwrap();
        assert!(locked.write(ReadFile::Keys, b"new").is_err());
        assert_eq!(f.read(ReadFile::Keys, 9).unwrap().unwrap(), b"old");
    }

    #[test]
    fn a_rename_moves_the_whole_file_and_a_missing_one_changes_nothing() {
        let d = TestDir::new("read-rename");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Current, b"old").unwrap();
        assert!(locked.rename(ReadFile::Next, ReadFile::Current).is_err());
        assert_eq!(f.read(ReadFile::Current, 9).unwrap().unwrap(), b"old");
        locked.write(ReadFile::Next, b"new").unwrap();
        locked.rename(ReadFile::Next, ReadFile::Current).unwrap();
        assert_eq!(names(f.dir()), ["current.pem"]);
        assert_eq!(f.read(ReadFile::Current, 9).unwrap().unwrap(), b"new");
        assert_eq!(mode(&f.path(ReadFile::Current)), 0o600);
    }

    #[test]
    fn a_missing_file_is_none_and_a_link_is_an_error() {
        let d = TestDir::new("read-link");
        let f = folder(&d);
        assert!(f.read(ReadFile::Keys, 9).unwrap().is_none());
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Alive, b"x").unwrap();
        symlink(f.path(ReadFile::Alive), f.path(ReadFile::Keys)).unwrap();
        assert!(f.read(ReadFile::Keys, 9).is_err());
        assert!(f.read(ReadFile::Alive, 0).is_err(), "over the bound");
    }

    /// A link in the place of a folder or of the lock leads nowhere.
    #[test]
    fn no_link_is_followed_to_write() {
        let d = TestDir::new("read-link-dir");
        let f = folder(&d);
        let other = d.join("other");
        fs::create_dir(&other).unwrap();
        fs::set_permissions(&other, Permissions::from_mode(0o700)).unwrap();
        symlink(&other, f.dir()).unwrap();
        assert!(matches!(f.lock(Duration::ZERO), Err(LockError::Io(_))));
        fs::remove_file(f.dir()).unwrap();
        symlink(other.join("made"), f.log_dir().join("lock")).unwrap();
        assert!(matches!(f.lock(Duration::ZERO), Err(LockError::Io(_))));
        assert!(names(&other).is_empty());
    }

    #[test]
    fn one_command_at_a_time_holds_the_lock() {
        let d = TestDir::new("read-lock");
        let f = folder(&d);
        let held = f.lock(Duration::ZERO).unwrap();
        assert!(matches!(f.lock(Duration::ZERO), Err(LockError::Busy)));
        drop(held);
        f.lock(LOCK_WAIT).unwrap();
        // The container is given `read/` alone, so it cannot hold the lock.
        assert!(names(f.dir()).is_empty());
    }

    #[test]
    fn the_time_fits_a_clock_within_an_hour_behind_and_five_minutes_ahead() {
        let d = TestDir::new("read-fits");
        let f = folder(&d);
        let t = 1_800_000_000;
        assert!(!f.alive_fits(t), "a missing time");
        let locked = f.lock(Duration::ZERO).unwrap();
        locked
            .write(ReadFile::Alive, alive_text(t).as_bytes())
            .unwrap();
        for (now, fits) in [
            (t, true),
            (t + 3600, true),
            (t + 3601, false),
            (t - 300, true),
            (t - 301, false),
        ] {
            assert_eq!(f.alive_fits(now), fits, "{}", now - t);
        }
        locked.write(ReadFile::Alive, b"soon\n").unwrap();
        assert!(!f.alive_fits(t));
    }

    #[test]
    fn a_line_is_added_to_the_log_and_a_cut_one_stays_apart() {
        let d = TestDir::new("read-append");
        let f = folder(&d);
        assert_eq!(f.read_log("keys.log").unwrap(), "");
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.append_log("keys.log", &["one".into()]).unwrap();
        let path = f.log_dir().join("keys.log");
        assert_eq!(mode(&path), 0o600);
        fs::write(&path, "one\nha").unwrap();
        locked
            .append_log("keys.log", &["two".into(), "three".into()])
            .unwrap();
        assert_eq!(f.read_log("keys.log").unwrap(), "one\nha\ntwo\nthree\n");
        fs::remove_file(&path).unwrap();
        symlink(d.join("other"), &path).unwrap();
        assert!(locked.append_log("keys.log", &["x".into()]).is_err());
        assert!(!d.join("other").exists());
    }

    #[test]
    fn the_time_is_written_first_in_an_empty_folder_only() {
        let d = TestDir::new("read-alive");
        let f = folder(&d);
        assert!(f.lock(Duration::ZERO).unwrap().first_alive(0).unwrap());
        let written = f.read(ReadFile::Alive, 99).unwrap().unwrap();
        assert_eq!(written, b"1970-01-01T00:00:00Z\n");
        for file in ReadFile::ALL {
            let d = TestDir::new("read-alive-not");
            let f = folder(&d);
            let locked = f.lock(Duration::ZERO).unwrap();
            locked.write(file, b"").unwrap();
            assert!(!locked.first_alive(0).unwrap(), "{file:?}");
            assert_eq!(names(f.dir()), [file.name()]);
        }
    }
}
