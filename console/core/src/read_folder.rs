//! The two folders of the read interface in a tehas home: `read/`, which
//! holds the keys' hashes and the certificate with its private key, and
//! `read-log/`, which holds the kept log and the lock of both. This is the one
//! place that makes them and writes their files whole.
//!
//! Each folder has mode 0700 and each file 0600 from its first byte, whatever
//! the umask is. A folder or a file that is a link, another account's or open
//! to others is refused and not mended: what stood open may have been read, or
//! written by another. A read asks this as well as the lock, so no key is good
//! in a store that the commands refuse. A file is written under another name, is
//! on the disk before it is renamed, and the folder is on the disk after it, so a
//! reader sees the old one or the new one and a cut leaves one of the two.
//!
//! Only who holds the lock can write ([`Locked`]). It is one lock for the keys
//! and the certificate.
//!
//! The lock stands in `read-log/` and not in `read/`: the read server's
//! container is given `read/`, and who may open a file may lock it, on a
//! read-only mount too. A container that was taken over could then keep
//! `tehas read-key remove` waiting for as long as it runs.
//!
//! The log of who read what stands beside the keys' log and has a writer and a
//! lock of its own ([`Access`]).

use std::fs::{self, DirBuilder, File, Metadata, OpenOptions, Permissions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::file::{read_regular, write_atomic, write_atomic_if, ReadError, Temp};
use crate::home::Home;
use crate::lock::Held;

mod access;
pub use access::{Access, AccessFile, Lines};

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
/// How many rounds a removal of the list goes while others write one.
const REMOVE_ROUNDS: u32 = 1000;
/// How often a file is looked at that is replaced each time.
const READ_TRIES: u32 = 16;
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

/// A file of `read-log/`. Its name is one of these and comes from nowhere else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFile {
    /// A line for each key made and each taken out. No key works against it,
    /// so whatever shortens it keeps each line of a key taken out, and that of
    /// each key made that is still in the list.
    Keys,
}

impl LogFile {
    pub const fn name(self) -> &'static str {
        match self {
            LogFile::Keys => "keys.log",
        }
    }
}

/// A line of the kept log: a type of fields that says which file it is for.
/// No text is one, so what a client sent cannot stand as a line of its own.
pub trait LogLine: serde::Serialize {
    const FILE: LogFile;
}

/// The time in `alive`, as it was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Written {
    /// There is none.
    Never,
    /// Something stands in its place that is no time.
    Unreadable,
    /// In seconds since 1970.
    At(i64),
}

/// Whether the state of `read/` is this machine's own of a moment ago, or may
/// be an old one: a restored backup, a copy, or a return from a release that
/// could not take out a key ("An old state is noticed" in the specification).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The time that was written last fits the clock.
    Good,
    /// Nothing was written yet, and there is nothing that could be old.
    New,
    /// The time is more than an hour ago.
    Old,
    /// The time is more than five minutes in the future.
    Ahead,
    /// There are keys or a certificate and no time that can be read.
    Missing,
    /// The system does not say that its clock is synchronised, so nothing was
    /// compared.
    Clock,
}

impl Standing {
    pub const ALL: [Standing; 6] = [
        Standing::Good,
        Standing::New,
        Standing::Old,
        Standing::Ahead,
        Standing::Missing,
        Standing::Clock,
    ];

    /// Its word in `tehas read-cert show --json`.
    pub const fn word(self) -> &'static str {
        match self {
            Standing::Good => "good",
            Standing::New => "new",
            Standing::Old => "old",
            Standing::Ahead => "ahead",
            Standing::Missing => "missing",
            Standing::Clock => "clock",
        }
    }

    /// Whether the port may open, and a key be put down as ended for good.
    pub const fn is_open(self) -> bool {
        matches!(self, Standing::Good | Standing::New)
    }
}

/// The one rule of the old state: the time `written` last against the clock
/// that says `now`. `is_used` is whether the folder has keys or a certificate,
/// and `synchronised` whether the system says that of its clock.
pub fn standing(written: Written, now: i64, is_used: bool, synchronised: bool) -> Standing {
    if !synchronised {
        return Standing::Clock;
    }
    match written {
        Written::Never if !is_used => Standing::New,
        Written::Never | Written::Unreadable => Standing::Missing,
        Written::At(t) if t < now.saturating_sub(ALIVE_OLDEST) => Standing::Old,
        Written::At(t) if t > now.saturating_add(ALIVE_AHEAD) => Standing::Ahead,
        Written::At(_) => Standing::Good,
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

/// The list of keys that a command found, which its own takes the place of.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Before {
    /// There was none.
    #[default]
    None,
    /// The SHA-256 of its bytes. The number of a file is given anew once it is
    /// deleted, so that would not tell two lists apart.
    Bytes([u8; 32]),
    /// Whatever stands there: for a list without a key, which opens nothing.
    Any,
}

/// The sum that [`Before::Bytes`] has of a list.
pub fn sum_of(bytes: &[u8]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).into()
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
    /// folder or a file over `bound` bytes is an error, and so is one that
    /// this account does not have alone. It asks for no lock.
    pub fn read(&self, file: ReadFile, bound: u64) -> Result<Option<Vec<u8>>, ReadError> {
        read_own(&self.dir, file.name(), bound)
    }

    /// The time that was written last.
    pub fn written(&self) -> Written {
        match self.read(ReadFile::Alive, 64) {
            Ok(None) => Written::Never,
            Err(_) => Written::Unreadable,
            Ok(Some(bytes)) => std::str::from_utf8(&bytes)
                .ok()
                .and_then(|t| crate::time::from_iso(t.trim_end()))
                .map_or(Written::Unreadable, Written::At),
        }
    }

    /// [`standing`] of this folder at `now`. A name that cannot be looked at
    /// counts as a file that is there, and so does a keys file with no key: a
    /// doubt keeps the port shut.
    pub fn standing(&self, now: i64, synchronised: bool) -> Standing {
        let is_there = |file| {
            !matches!(
                fs::symlink_metadata(self.path(file)),
                Err(e) if e.kind() == ErrorKind::NotFound
            )
        };
        let is_used = [ReadFile::Keys, ReadFile::Current, ReadFile::Next]
            .into_iter()
            .any(is_there);
        standing(self.written(), now, is_used, synchronised)
    }

    /// Take the list of keys away, so that no key is good, now or when a mode is
    /// mended. It needs no room and no lock: a command that has the lock may be
    /// stuck, or hold one that is no longer the folder's.
    ///
    /// No such command brings the list back. [`Locked::replace_keys`] makes its
    /// new file first, looks at the list then, and renames last. So one that saw
    /// the list before the first removal here has its new file there already:
    /// the sweep takes that, and the rename finds nothing, or the rename came
    /// before, and the second removal takes the list. A list that came so may
    /// have been read by one more command. So a round that found anything is
    /// followed by another: after one that found nothing no file is left that a
    /// command could still rename, and no list that it could have looked at.
    pub fn remove_keys(&self) -> io::Result<()> {
        own_dir_whatever_mode(&self.dir)?;
        let path = self.path(ReadFile::Keys);
        // Whether there was one.
        let take = || match fs::remove_file(&path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        };
        for _ in 0..REMOVE_ROUNDS {
            let first = take()?;
            #[cfg(test)]
            crate::file::in_progress::look(&path);
            let swept = self.sweep_new_keys()?;
            let last = take()?;
            if !(first || swept || last) {
                return File::open(&self.dir)?.sync_all();
            }
        }
        Err(io::Error::other("a new list comes again and again"))
    }

    /// Delete each new list that a command had not put in its place. Whether there
    /// was one.
    fn sweep_new_keys(&self) -> io::Result<bool> {
        let mut found = false;
        let start = format!("{}.", ReadFile::Keys.name());
        for entry in fs::read_dir(&self.dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let is_new = name
                .to_str()
                .is_some_and(|n| n.starts_with(&start) && n.ends_with(".new"));
            if is_new && !entry.file_type()?.is_dir() {
                found = true;
                match fs::remove_file(entry.path()) {
                    Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
                    _ => {}
                }
            }
        }
        Ok(found)
    }

    /// The text of a file of `read-log/`, empty when there is none.
    pub fn read_log(&self, file: LogFile) -> Result<String, ReadError> {
        let bytes = read_own(&self.log, file.name(), LOG_BOUND)?.unwrap_or_default();
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The lock that a command which writes holds from its first look to its
    /// last write, waited for as long as `wait` ([`LOCK_WAIT`] for a command).
    /// Both folders are made here, or refused.
    pub fn lock(&self, wait: Duration) -> Result<Locked<'_>, LockError> {
        make_dir(&self.log).map_err(LockError::Io)?;
        make_dir(&self.dir).map_err(LockError::Io)?;
        Ok(Locked {
            _held: hold(&self.log.join("lock"), wait)?,
            folder: self,
        })
    }
}

/// The lock on the file `path`, which is made when it is not there.
fn hold(path: &Path, wait: Duration) -> Result<Held, LockError> {
    let nofollow = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(FILE_MODE)
        .custom_flags(nofollow.bits() as i32)
        .open(path)
        .map_err(LockError::Io)?;
    let until = Instant::now() + wait;
    loop {
        match Held::try_take(file) {
            Ok(held) => return Ok(held),
            Err((TryLockError::WouldBlock, back)) => file = back,
            Err((TryLockError::Error(e), _)) => return Err(LockError::Io(e)),
        }
        if Instant::now() >= until {
            return Err(LockError::Busy);
        }
        std::thread::sleep(LOCK_APART);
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
    /// written the old file stands as it was. The list of keys is refused:
    /// [`Locked::replace_keys`] alone writes it.
    pub fn write(&self, file: ReadFile, bytes: &[u8]) -> io::Result<()> {
        not_the_keys(file)?;
        self.put(file, bytes)
    }

    fn put(&self, file: ReadFile, bytes: &[u8]) -> io::Result<()> {
        let path = self.folder.path(file);
        // One name for the file in progress, so what a cut left of a private
        // key goes with the next write. A link, a pipe or a folder of that
        // name is no such leftover: it stays, and another name is taken.
        let taken = fs::symlink_metadata(self.folder.dir.join(format!("{}.new", file.name())))
            .is_ok_and(|m| !m.is_file());
        let temp = if taken {
            Temp::Unique
        } else {
            Temp::Predictable
        };
        write_atomic(&path, bytes, FILE_MODE, &temp)?;
        self.sync()
    }

    /// Write the list of keys, but only over the one that `before` says: a
    /// command that read a list which was taken away or replaced since writes
    /// nothing. The lock alone does not hold that ([`ReadFolder::remove_keys`]).
    /// Each new file has a name of its own, so no command renames another's.
    ///
    /// The order is the rule, and not to be tidied away: first the new file, then
    /// the look at the list, then the rename, and [`Locked::confirm_keys`] last.
    pub fn replace_keys(&self, bytes: &[u8], before: &Before) -> io::Result<()> {
        let path = self.folder.path(ReadFile::Keys);
        // What a cut write left goes with the next.
        self.folder.sweep_new_keys()?;
        write_atomic_if(&path, bytes, FILE_MODE, &Temp::Unique, || {
            stands(&path, before)
        })?;
        self.sync()?;
        self.confirm_keys(&Before::Bytes(sum_of(bytes)))
    }

    /// Whether the list is the one that `before` says, and no other command can
    /// put one in its place that it had made ready before. What is told of the
    /// keys as done is told after this alone.
    ///
    /// A command that looked at the list before this one changed it has its new
    /// file there by now: the sweep takes that, and its rename finds nothing. Or
    /// it has renamed already, and the look finds its list.
    pub fn confirm_keys(&self, before: &Before) -> io::Result<()> {
        let path = self.folder.path(ReadFile::Keys);
        #[cfg(test)]
        crate::file::in_progress::look(&path);
        self.folder.sweep_new_keys()?;
        stands(&path, before)
    }

    /// Put one file of `read/` in the place of another, by one rename. Neither is
    /// the list of keys.
    pub fn rename(&self, from: ReadFile, to: ReadFile) -> io::Result<()> {
        not_the_keys(from)?;
        not_the_keys(to)?;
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

    /// Add `lines` to their file of `read-log/`, on the disk before it
    /// returns. What a cut left of a line at its end stays a line of its own.
    /// Lines that find no room leave nothing of themselves.
    pub fn append_log<L: LogLine>(&self, lines: &[L]) -> io::Result<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let file = open_log(&self.folder.log.join(L::FILE.name()))?;
        append_lines(file, &self.folder.log, lines)
    }

    /// Take the list of keys away, so that no key is good. It needs no room.
    pub fn remove_keys(&self) -> io::Result<()> {
        self.folder.remove_keys()
    }

    /// Put what stands in the place of `file` aside, whatever it is, under a
    /// name that holds the time `now` and is no other's. Nothing is deleted.
    pub fn put_aside(&self, file: LogFile, now: i64) -> io::Result<PathBuf> {
        aside(&self.folder.log, file.name(), now)
    }

    fn sync(&self) -> io::Result<()> {
        File::open(&self.folder.dir)?.sync_all()
    }
}

/// The plain file at `path` to add lines to, made when it is not there.
fn open_log(path: &Path) -> io::Result<File> {
    let nofollow = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let file = OpenOptions::new()
        .read(true)
        .append(true)
        .create(true)
        .mode(FILE_MODE)
        .custom_flags(nofollow.bits() as i32)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(ErrorKind::InvalidInput, "not a plain file"));
    }
    Ok(file)
}

/// Add `lines` to `file` of the folder `dir`: see [`Locked::append_log`].
fn append_lines<L: serde::Serialize>(mut file: File, dir: &Path, lines: &[L]) -> io::Result<()> {
    let mut text = String::new();
    let before = file.metadata()?.len();
    if before > 0 {
        let mut last = [0u8];
        file.seek(SeekFrom::End(-1))?;
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            text.push('\n');
        }
    }
    for line in lines {
        let line = serde_json::to_string(line)?;
        if line.contains(['\n', '\r']) {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "a line that breaks",
            ));
        }
        text.push_str(&line);
        text.push('\n');
    }
    let written = file.write_all(text.as_bytes());
    if let Err(e) = written.and_then(|()| file.sync_all()) {
        let _ = file.set_len(before);
        return Err(e);
    }
    File::open(dir)?.sync_all()
}

/// Rename the file `name` of the folder `dir` to a name that holds the time
/// `now` and is no other's.
fn aside(dir: &Path, name: &str, now: i64) -> io::Result<PathBuf> {
    let time = crate::time::iso(now).replace(['-', ':'], "");
    for count in 0..1000 {
        let aside = dir.join(format!("{name}.aside-{time}-{count}"));
        match fs::symlink_metadata(&aside) {
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        fs::rename(dir.join(name), &aside)?;
        File::open(dir)?.sync_all()?;
        return Ok(aside);
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// An error for the list of keys, which one place alone writes.
fn not_the_keys(file: ReadFile) -> io::Result<()> {
    if file == ReadFile::Keys {
        return refused("the list of keys is not written this way");
    }
    Ok(())
}

/// An error unless the list at `path` is the one that `before` says.
fn stands(path: &Path, before: &Before) -> io::Result<()> {
    let is_same = match before {
        Before::Any => true,
        Before::None => matches!(
            fs::symlink_metadata(path),
            Err(e) if e.kind() == ErrorKind::NotFound
        ),
        Before::Bytes(sum) => fs::read(path).is_ok_and(|found| sum_of(&found) == *sum),
    };
    if is_same {
        return Ok(());
    }
    refused("the list of keys was taken away or changed meanwhile")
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
    own_dir(dir)
}

/// Whether `dir` is a folder of this account and no link, whoever can enter it.
fn own_dir_whatever_mode(dir: &Path) -> io::Result<()> {
    let found = fs::symlink_metadata(dir)?;
    if !found.is_dir() {
        return refused("it is not a folder");
    }
    alone(&found, 0o7777)
}

/// Whether `dir` is a folder, no link, and this account's alone.
fn own_dir(dir: &Path) -> io::Result<()> {
    let found = fs::symlink_metadata(dir)?;
    if !found.is_dir() {
        return refused("it is not a folder");
    }
    alone(&found, FOLDER_MODE)
}

/// Whether what was found is this account's, with no more than `most` of a
/// mode.
fn alone(found: &Metadata, most: u32) -> io::Result<()> {
    if rustix::process::geteuid().as_raw() != found.uid() {
        return refused("it belongs to another account");
    }
    if found.permissions().mode() & 0o7777 & !most != 0 {
        return refused(&format!(
            "other accounts can open it: its mode must be 0{most:o}"
        ));
    }
    Ok(())
}

fn refused(why: &str) -> io::Result<()> {
    Err(io::Error::new(ErrorKind::PermissionDenied, why))
}

/// The file `name` of the folder `dir`, both this account's alone; None when
/// either is not there. A file that is replaced while it is looked at is read
/// again: a command renames a whole one into its place.
fn read_own(dir: &Path, name: &str, bound: u64) -> Result<Option<Vec<u8>>, ReadError> {
    let mut tries = READ_TRIES;
    loop {
        tries -= 1;
        let read = own_dir(dir)
            .map_err(ReadError::Io)
            .and_then(|()| read_regular(&dir.join(name), bound));
        return match read {
            Err(ReadError::Replaced) if tries > 0 => continue,
            Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
            Ok((bytes, found)) => {
                alone(&found, FILE_MODE).map_err(ReadError::Io)?;
                Ok(Some(bytes))
            }
        };
    }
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
            locked.put(file, b"x").unwrap();
            assert_eq!(mode(&f.path(file)), 0o600, "{file:?}");
        }
        assert_eq!(mode(f.dir()), 0o700);
        assert_eq!(mode(f.log_dir()), 0o700);
        assert_eq!(mode(&f.log_dir().join("lock")), 0o600);
    }

    /// The file in progress is closed to others too: as it is made, and with
    /// all its bytes in it.
    #[test]
    fn a_file_is_the_owners_alone_while_it_is_written() {
        use std::cell::RefCell;
        use std::rc::Rc;
        let d = TestDir::new("read-progress");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let looks = Rc::clone(&seen);
        crate::file::in_progress::watch(move |tmp| {
            let bytes = fs::metadata(tmp).unwrap().len();
            looks
                .borrow_mut()
                .push((tmp.to_path_buf(), bytes, mode(tmp)));
        });
        for file in ReadFile::ALL {
            locked.put(file, b"four").unwrap();
            let tmp = f.dir().join(format!("{}.new", file.name()));
            let want = [(tmp.clone(), 0, 0o600), (tmp, 4, 0o600)];
            assert_eq!(seen.take(), want, "{file:?}");
        }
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
        if rustix::process::geteuid().as_raw() != 0 {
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
        locked.put(ReadFile::Keys, b"old").unwrap();
        // A folder that nothing can be made in.
        fs::set_permissions(f.dir(), Permissions::from_mode(0o500)).unwrap();
        let wrote = locked.put(ReadFile::Keys, b"new");
        fs::set_permissions(f.dir(), Permissions::from_mode(0o700)).unwrap();
        if rustix::process::geteuid().as_raw() != 0 {
            assert!(wrote.is_err());
            assert_eq!(f.read(ReadFile::Keys, 9).unwrap().unwrap(), b"old");
        }
        assert_eq!(names(f.dir()), ["keys.json"]);
    }

    /// Something else under the name of the file in progress keeps no write
    /// from its work, and is neither followed nor taken away.
    #[test]
    fn a_name_in_the_way_of_the_file_in_progress_stops_no_write() {
        for kind in ["link", "socket", "folder"] {
            // It has a socket.
            let d = TestDir::short();
            let f = folder(&d);
            let locked = f.lock(Duration::ZERO).unwrap();
            locked.put(ReadFile::Keys, b"old").unwrap();
            let way = f.dir().join("keys.json.new");
            let other = d.join("other");
            fs::write(&other, "other").unwrap();
            match kind {
                "link" => symlink(&other, &way).unwrap(),
                "folder" => fs::create_dir_all(way.join("full")).unwrap(),
                _ => drop(std::os::unix::net::UnixListener::bind(&way).unwrap()),
            }
            locked.put(ReadFile::Keys, b"new").unwrap();
            assert_eq!(f.read(ReadFile::Keys, 9).unwrap().unwrap(), b"new");
            assert_eq!(mode(&f.path(ReadFile::Keys)), 0o600);
            assert_eq!(names(f.dir()), ["keys.json", "keys.json.new"], "{kind}");
            assert_eq!(fs::read(&other).unwrap(), b"other");
        }
    }

    /// What the lock refuses, a read refuses too.
    #[test]
    fn a_file_or_a_folder_that_others_can_open_is_not_read() {
        let d = TestDir::new("read-wide");
        let f = folder(&d);
        let line = Told { word: "x".into() };
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.put(ReadFile::Keys, b"x").unwrap();
        locked.append_log(&[line]).unwrap();
        let reads = || {
            (
                f.read(ReadFile::Keys, 9).is_ok(),
                f.read_log(LogFile::Keys).is_ok(),
            )
        };
        let keys = f.path(ReadFile::Keys);
        let log = f.log_dir().join("keys.log");
        assert_eq!(reads(), (true, true));
        for (path, wide, narrow, want) in [
            (keys.as_path(), 0o666, 0o600, (false, true)),
            (&keys, 0o640, 0o600, (false, true)),
            (f.dir(), 0o777, 0o700, (false, true)),
            (f.dir(), 0o1700, 0o700, (false, true)),
            (&log, 0o604, 0o600, (true, false)),
            (f.log_dir(), 0o750, 0o700, (true, false)),
        ] {
            fs::set_permissions(path, Permissions::from_mode(wide)).unwrap();
            assert_eq!(reads(), want, "{} {wide:o}", path.display());
            fs::set_permissions(path, Permissions::from_mode(narrow)).unwrap();
        }
        for (dir, want) in [(f.dir(), (false, true)), (f.log_dir(), (true, false))] {
            let away = d.join("away");
            fs::rename(dir, &away).unwrap();
            symlink(&away, dir).unwrap();
            assert_eq!(reads(), want, "a link to {}", dir.display());
            fs::remove_file(dir).unwrap();
            fs::rename(&away, dir).unwrap();
        }
    }

    /// A command puts a new file in the place of the old one all the time, and
    /// a reader that holds no lock finds one of them at every look.
    #[test]
    fn a_file_that_is_replaced_while_it_is_read_is_read_again() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let d = TestDir::new("read-replaced");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Current, b"one").unwrap();
        let done = AtomicBool::new(false);
        let bad = std::thread::scope(|s| {
            let readers: Vec<_> = (0..4)
                .map(|_| {
                    s.spawn(|| {
                        let mut bad = 0;
                        while !done.load(Ordering::Relaxed) {
                            bad += u32::from(!matches!(f.read(ReadFile::Current, 9), Ok(Some(_))));
                        }
                        bad
                    })
                })
                .collect();
            for _ in 0..2000 {
                // As a command does it, but for the wait for the disk.
                let new = f.dir().join("current.pem.new");
                fs::write(&new, "two").unwrap();
                fs::set_permissions(&new, Permissions::from_mode(0o600)).unwrap();
                fs::rename(&new, f.path(ReadFile::Current)).unwrap();
            }
            done.store(true, Ordering::Relaxed);
            readers.into_iter().map(|r| r.join().unwrap()).sum::<u32>()
        });
        assert_eq!(bad, 0);
    }

    /// The harm: a write that does not look first brings a list back that was
    /// taken away.
    #[test]
    fn the_list_of_keys_is_written_in_one_way_alone() {
        let d = TestDir::new("read-one-way");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.write(ReadFile::Next, b"x").unwrap();
        assert!(locked.write(ReadFile::Keys, b"x").is_err());
        assert!(locked.rename(ReadFile::Next, ReadFile::Keys).is_err());
        assert_eq!(names(f.dir()), ["next.pem"]);
        locked.replace_keys(b"x", &Before::None).unwrap();
        assert!(locked.rename(ReadFile::Keys, ReadFile::Next).is_err());
        assert_eq!(names(f.dir()), ["keys.json", "next.pem"]);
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

    /// The rule at its bounds, whatever is in the folder.
    #[test]
    fn the_time_fits_a_clock_within_an_hour_behind_and_five_minutes_ahead() {
        let t = 1_800_000_000;
        for is_used in [true, false] {
            for (now, want) in [
                (t, Standing::Good),
                (t + 3600, Standing::Good),
                (t + 3601, Standing::Old),
                (t + 730 * 86_400, Standing::Old),
                (t - 300, Standing::Good),
                (t - 301, Standing::Ahead),
                (0, Standing::Ahead),
                (i64::MAX, Standing::Old),
                (i64::MIN, Standing::Ahead),
            ] {
                let at = Written::At(t);
                assert_eq!(standing(at, now, is_used, true), want, "{now}");
                assert_eq!(standing(at, now, is_used, false), Standing::Clock);
            }
            let missing = standing(Written::Unreadable, t, is_used, true);
            assert_eq!(missing, Standing::Missing);
        }
        assert_eq!(standing(Written::Never, t, false, true), Standing::New);
        assert_eq!(standing(Written::Never, t, true, true), Standing::Missing);
        assert_eq!(standing(Written::Never, t, false, false), Standing::Clock);
        let open = Standing::ALL.into_iter().filter(|s| s.is_open());
        assert_eq!(
            open.map(Standing::word).collect::<Vec<_>>(),
            ["good", "new"]
        );
    }

    /// The words are those of the schema, in its order.
    #[test]
    fn the_words_of_the_standing_are_those_of_the_schema() {
        #[derive(serde::Deserialize)]
        struct Schema {
            #[serde(default)]
            properties: std::collections::BTreeMap<String, Schema>,
            #[serde(rename = "enum", default)]
            words: Vec<String>,
        }
        let text = include_str!("../../../api/read-cert-show.schema.json");
        let schema: Schema = serde_json::from_str(text).unwrap();
        let words = &schema.properties["state"].properties["word"].words;
        assert_eq!(*words, Standing::ALL.map(Standing::word));
    }

    /// A restored folder without its time is not taken for a new one, whichever
    /// of the other files came back.
    #[test]
    fn a_folder_is_new_only_when_none_of_its_files_is_there() {
        let t = 1_800_000_000;
        let d = TestDir::new("read-new");
        let f = folder(&d);
        assert_eq!(f.standing(t, true), Standing::New, "no folder at all");
        let locked = f.lock(Duration::ZERO).unwrap();
        assert_eq!(f.standing(t, true), Standing::New);
        assert!(locked.first_alive(t).unwrap());
        assert_eq!(f.written(), Written::At(t));
        assert_eq!(f.standing(t + 3601, true), Standing::Old);
        locked.write(ReadFile::Alive, b"soon\n").unwrap();
        assert_eq!(f.written(), Written::Unreadable);
        assert_eq!(f.standing(t, true), Standing::Missing);
        for file in [ReadFile::Keys, ReadFile::Current, ReadFile::Next] {
            let d = TestDir::new("read-back");
            let f = folder(&d);
            f.lock(Duration::ZERO).unwrap().put(file, b"").unwrap();
            assert_eq!(f.standing(t, true), Standing::Missing, "{file:?}");
        }
    }

    #[derive(serde::Serialize)]
    struct Told {
        word: String,
    }

    impl LogLine for Told {
        const FILE: LogFile = LogFile::Keys;
    }

    fn told(word: &str) -> Told {
        Told { word: word.into() }
    }

    #[test]
    fn a_line_is_added_to_the_log_and_a_cut_one_stays_apart() {
        let d = TestDir::new("read-append");
        let f = folder(&d);
        assert_eq!(f.read_log(LogFile::Keys).unwrap(), "");
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.append_log(&[told("one")]).unwrap();
        let path = f.log_dir().join("keys.log");
        assert_eq!(mode(&path), 0o600);
        fs::write(&path, "one\nha").unwrap();
        locked.append_log(&[told("two"), told("three")]).unwrap();
        assert_eq!(
            f.read_log(LogFile::Keys).unwrap(),
            "one\nha\n{\"word\":\"two\"}\n{\"word\":\"three\"}\n"
        );
        fs::remove_file(&path).unwrap();
        symlink(d.join("other"), &path).unwrap();
        assert!(locked.append_log(&[told("x")]).is_err());
        assert!(!d.join("other").exists());
    }

    /// The harm: a word with a line break in it forges a line, such as that a
    /// key was taken out.
    #[test]
    fn a_line_break_in_a_word_makes_no_second_line() {
        #[derive(serde::Serialize)]
        struct Raw(Box<serde_json::value::RawValue>);
        impl LogLine for Raw {
            const FILE: LogFile = LogFile::Keys;
        }
        let d = TestDir::new("read-forged");
        let f = folder(&d);
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.append_log(&[told("a\n{\"removed\":1}\r")]).unwrap();
        assert_eq!(f.read_log(LogFile::Keys).unwrap().lines().count(), 1);
        let raw = serde_json::from_str("{\"a\":1,\n\"b\":2}").unwrap();
        assert!(locked.append_log(&[Raw(raw)]).is_err());
        assert_eq!(f.read_log(LogFile::Keys).unwrap().lines().count(), 1);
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
            locked.put(file, b"").unwrap();
            assert!(!locked.first_alive(0).unwrap(), "{file:?}");
            assert_eq!(names(f.dir()), [file.name()]);
        }
    }
}
