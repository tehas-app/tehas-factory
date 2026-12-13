//! The operator's real `fs` port: a run's files on the operator's disk.
//! `/product` answers only from the narrow view core prepared (#3342;
//! spec part 1.5 H1 and part 5): core places the view in a directory the
//! operator's user can read, and the operator reads nothing else. `/out`
//! and `/work` are the run's own and always writable (`/work` is scratch,
//! never read back); `/state` is the run's kept files,
//! writable with `keep`; `/feed`, `/live` and `/given` are the files core
//! placed for the run, read-only, and only their granted names answer
//! (`/feed` as it stood at the run's start, [`Roots::place_feeds`])
//! (the rules of `tehas_plugin_api::grant` run before a call reaches this
//! port, so a path here holds no `..`, no empty part and no control
//! character, and nothing joined under a root can leave it).
//!
//! The port answers as the fakes of `tehas_plugin_api::fake` do, from
//! bytes on disk instead of a map: `missing` for no file, `refused` for a
//! directory asked as a file (the `/state` root among them), `too-large`
//! for a write over its cap, and `budget` for a read past the run's read
//! pool. The fakes hold no `/state` bounds; here a write past a `/state`
//! bound of bytes, entries or depth answers `too-large`, and one the
//! operator cannot count `/state` for answers `unavailable`. A write or
//! remove answers `timeout` when another run holds `/state` past the
//! call's deadline, or when the deadline passes before a step that
//! changes the disk: past it the call starts no change to the disk,
//! under any root. A step already started may still finish after the
//! answer.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{refused, Grants, Live, Name, Rel, Root, RunPath};
use tehas_plugin_api::port::Fs;

use tehas_core::lock::Held;

use crate::deadline::{self, FS_CALL};

/// The cap on one file a run writes, 256 MiB, as the fakes cap a write.
/// It is one file's cap only; the total of `/state` is its own bound,
/// and `/out` and `/work` hold no total (part 1.4 names no number for
/// them, and none is guessed here).
pub const WRITE_CAP: usize = 256 << 20;

/// What one plugin's `/state` holds in all (part 1.4): 256 MiB. A write
/// past it answers `too-large` before the disk is touched, which fails
/// the call, not the run. Writes that race take turns at it (see
/// [`Files::lock_state`]).
const STATE_TOTAL: usize = 256 << 20;

/// The deepest a file or directory may sit below `/state`: 64 levels.
/// The write of a deeper path answers `too-large` before it makes any
/// directory, so no write can build a tree the walk of [`dir_bytes`]
/// would later refuse; the walk keeps the bound as its backstop.
const STATE_DEPTH_MAX: usize = 64;

/// The most entries `/state` holds, files and directories together:
/// 10,000. The write whose own directories and new file would pass it
/// answers `too-large` before it makes anything; the walk keeps the
/// bound as its backstop.
const STATE_ENTRIES_MAX: usize = 10_000;

/// Where the operator keeps one run's roots on its disk. A root with no
/// directory holds no files for the run: it answers `missing`, its grant
/// having passed already.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Roots {
    /// The narrow view core prepared: tracked files at the commit, the
    /// left-out paths gone. The operator never reads a clone.
    pub product: Option<PathBuf>,
    /// The run's own directory, writable.
    pub out: PathBuf,
    /// The run's scratch directory, writable, never read back.
    pub work: Option<PathBuf>,
    /// The run's kept files, writable with `keep`.
    pub state: Option<PathBuf>,
    /// The directory of the run's feed files, `<name>.json` each.
    pub feed: Option<PathBuf>,
    /// The directory of the live files core serves, `<name>.json` each.
    pub live: Option<PathBuf>,
    /// The directory of the given files, one directory per issue.
    pub given: Option<PathBuf>,
}

impl Roots {
    /// Roots with nothing but the run's own `/out`: every other root
    /// answers `missing` until core places it.
    pub fn new(out: impl Into<PathBuf>) -> Roots {
        Roots {
            product: None,
            out: out.into(),
            work: None,
            state: None,
            feed: None,
            live: None,
            given: None,
        }
    }

    /// Places the run's granted feeds at `/feed/<name>.json` as they stand
    /// now, at the run's start (#3372): each `<name>.json` of core's feed
    /// directory `source` that a `feed:<name>` of `grants` names is copied
    /// into `into`, read-only, and `/feed` answers from that copy. A feed
    /// core writes later reaches the next run, never this one. A name with
    /// no grant, a link, a directory and any other file stay behind, and a
    /// `source` that is not there places no feed. `into` must be new, so a
    /// run never reads what an earlier one left.
    pub fn place_feeds(
        &mut self,
        source: &Path,
        into: impl Into<PathBuf>,
        grants: &Grants,
    ) -> io::Result<()> {
        let into = into.into();
        fs::create_dir(&into)?;
        let read = match fs::read_dir(source) {
            Ok(read) => read,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.feed = Some(into);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        for child in read {
            let child = child?;
            let Some(name) = child.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let granted = json_name(&name)
                .is_some_and(|stem| Name::parse(stem).is_ok() && grants.has_feed(stem));
            if !granted || !child.file_type()?.is_file() {
                continue;
            }
            let placed = into.join(&name);
            fs::write(&placed, fs::read(child.path())?)?;
            fs::set_permissions(&placed, fs::Permissions::from_mode(0o444))?;
        }
        self.feed = Some(into);
        Ok(())
    }
}

/// The run's files, on the operator's disk. A clone is the same files:
/// the port holds where they are and its caps, not their bytes. A clone
/// is the same read pool too: `fs.read` charges the run's own
/// [`Budget`], the one its `Host` spends tokens and modules from.
#[derive(Clone, Debug)]
pub struct Files {
    roots: Roots,
    write_cap: usize,
    /// The run's read pool (part 1.4, H3): what `fs.read` charges.
    read: Budget,
    /// What `/state` holds in all: [`STATE_TOTAL`], lowered for a law.
    state_total: usize,
    /// The entries `/state` holds in all: [`STATE_ENTRIES_MAX`],
    /// lowered for a law.
    state_entries: usize,
    /// How long a write or remove of `/state` waits for another run's at
    /// most: [`FS_CALL`], lowered for a law. The call's own deadline ends
    /// the wait sooner when it comes first.
    lock_wait: Duration,
}

impl Files {
    /// The files under `roots`, reading from `read`: a run's port passes
    /// the run's own [`Budget`], the one its `Host` holds, so the run's
    /// reads and its tokens and modules come out of one whole (part 1.4,
    /// H3). A port that stands outside a run passes a budget of its own
    /// ([`Budget::new`]): nothing here makes a pool silently, so a run's
    /// port can never read from a pool the run does not spend from.
    pub fn new(roots: Roots, read: Budget) -> Files {
        Files {
            roots,
            write_cap: WRITE_CAP,
            read,
            state_total: STATE_TOTAL,
            state_entries: STATE_ENTRIES_MAX,
            lock_wait: FS_CALL,
        }
    }

    /// The cap on one written file, in bytes, lowered for a law.
    #[cfg(test)]
    fn with_write_cap(mut self, bytes: usize) -> Files {
        self.write_cap = bytes;
        self
    }

    /// What `/state` holds in all, lowered for a law.
    #[cfg(test)]
    fn with_state_total(mut self, bytes: usize) -> Files {
        self.state_total = bytes;
        self
    }

    /// The entries `/state` holds in all, lowered for a law.
    #[cfg(test)]
    fn with_state_entries(mut self, count: usize) -> Files {
        self.state_entries = count;
        self
    }

    /// How long a `/state` call waits for another run's, lowered for a
    /// law.
    #[cfg(test)]
    fn with_lock_wait(mut self, wait: Duration) -> Files {
        self.lock_wait = wait;
        self
    }

    /// The lock of `/state`, held by one write or remove at a time: the
    /// runs of a plugin share it, and a write counts it, makes its
    /// directories and takes them back again as one step. With `make`,
    /// a `/state` not there yet is made to lock it, and the answer says
    /// whether this call made it; without, a `/state` not there is None.
    /// The wait ends at [`FS_CALL`] or at the call's deadline
    /// ([`deadline::until`]), the earlier, and a lock taken past the
    /// deadline answers `timeout` too. A lock of a `/state` another run
    /// took away while this one waited is let go and taken again. A
    /// `/state` that is a link answers `unavailable`. An empty `/state`
    /// this call made and could not lock stays: another run may hold it.
    fn lock_state(&self, path: &RunPath, make: bool) -> Result<Option<(Held, bool)>, Error> {
        let Some(state) = self.roots.state.as_deref() else {
            return Ok(None);
        };
        let start = Instant::now();
        let wait = deadline::until().map_or(self.lock_wait, |until| {
            self.lock_wait.min(until.saturating_duration_since(start))
        });
        let take = || loop {
            let mut made = false;
            if make {
                if let Some(up) = state.parent() {
                    in_time(path)?;
                    fs::create_dir_all(up).map_err(unavailable(path))?;
                }
                in_time(path)?;
                match fs::create_dir(state) {
                    Ok(()) => made = true,
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                    Err(e) => return Err(unavailable(path)(e)),
                }
            }
            if fs::symlink_metadata(state).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(Error::Unavailable(format!(
                    "{path}: /state is a link, not a directory"
                )));
            }
            let mut file = match fs::File::open(state) {
                Ok(file) => Some(file),
                Err(e) if e.kind() == io::ErrorKind::NotFound && !make => return Ok(None),
                Err(e) if e.kind() == io::ErrorKind::NotFound => None,
                Err(e) => return Err(unavailable(path)(e)),
            };
            while let Some(open) = file.take() {
                let opened = open.metadata().map_err(unavailable(path))?;
                match Held::try_take(open) {
                    Ok(held) => {
                        let same = fs::symlink_metadata(state)
                            .is_ok_and(|m| m.dev() == opened.dev() && m.ino() == opened.ino());
                        if same {
                            return Ok(Some((held, made)));
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    Err((fs::TryLockError::WouldBlock, open)) => {
                        if start.elapsed() < wait {
                            std::thread::sleep(Duration::from_millis(1));
                            file = Some(open);
                        }
                    }
                    Err((fs::TryLockError::Error(e), _)) => return Err(unavailable(path)(e)),
                }
            }
            if start.elapsed() >= wait {
                return Err(Error::Timeout(format!(
                    "{path}: another run held /state past the call's deadline of {} ms",
                    wait.as_millis()
                )));
            }
        };
        take().and_then(|taken| match taken {
            Some(_) => in_time(path).map(|()| taken),
            None => Ok(None),
        })
    }

    /// The file or directory `path` names on the operator's disk, under
    /// its root. None when the run holds no files under that root.
    fn disk(&self, path: &RunPath) -> Option<PathBuf> {
        let under = |dir: &Path, rel: &Rel| {
            rel.parts()
                .iter()
                .fold(dir.to_path_buf(), |p, part| p.join(part))
        };
        match path.root() {
            Root::Product(rel) => Some(under(self.roots.product.as_ref()?, rel)),
            Root::Out(rel) => Some(under(&self.roots.out, rel)),
            Root::Work(rel) => Some(under(self.roots.work.as_ref()?, rel)),
            Root::State(rel) => Some(under(self.roots.state.as_ref()?, rel)),
            Root::Feed(Some(name)) => Some(
                self.roots
                    .feed
                    .as_ref()?
                    .join(format!("{}.json", name.as_str())),
            ),
            Root::Live(Some(live)) => Some(
                self.roots
                    .live
                    .as_ref()?
                    .join(format!("{}.json", live.word())),
            ),
            Root::Given(Some((issue, rel))) => Some(under(
                &self.roots.given.as_ref()?.join(issue.to_string()),
                rel,
            )),
            Root::Feed(None) => self.roots.feed.clone(),
            Root::Live(None) => self.roots.live.clone(),
            Root::Given(None) => self.roots.given.clone(),
        }
    }

    /// The kind of `path`, without following a link. None when it is not
    /// there.
    fn kind(&self, path: &RunPath) -> Option<Kind> {
        let meta = fs::symlink_metadata(self.disk(path)?).ok()?;
        let kind = if meta.file_type().is_symlink() {
            Kind::Other
        } else if meta.is_dir() {
            Kind::Dir
        } else {
            Kind::File
        };
        Some(kind)
    }

    /// The error of a call that asked for what is not there: a directory
    /// asked as a file is `refused`, the rest is `missing`.
    fn absent(&self, path: &RunPath, what: &str) -> Error {
        match self.kind(path) {
            Some(Kind::Dir) => refused(format!("{path} is a directory")),
            _ => missing(format!("no {what} {path}")),
        }
    }

    /// The entries directly under the directory at `disk`, as run paths
    /// under `prefix`: the names a listing answers. `shown` drops the
    /// names the run's roots do not show (the feed's and the live's
    /// `.json` files, the given issues); a link is listed and never
    /// entered.
    fn entries(
        &self,
        dir: &Path,
        prefix: &str,
        recursive: bool,
        shown: &dyn Fn(&str, Kind) -> bool,
        found: &mut BTreeMap<String, Kind>,
    ) {
        // Iterative, like the walk of `/state`: each directory is read
        // whole before any of its children is entered, so the listing
        // holds one descriptor at a time, not one per level.
        let mut stack = vec![(dir.to_path_buf(), prefix.to_string())];
        while let Some((here, prefix)) = stack.pop() {
            let Ok(read) = fs::read_dir(&here) else {
                continue;
            };
            for child in read.flatten() {
                let Some(name) = child.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                let Ok(kind) = child.file_type().map(|t| {
                    if t.is_symlink() {
                        Kind::Other
                    } else if t.is_dir() {
                        Kind::Dir
                    } else {
                        Kind::File
                    }
                }) else {
                    continue;
                };
                if !shown(&name, kind) {
                    continue;
                }
                let run = format!("{prefix}/{name}");
                found.insert(run.clone(), kind);
                if recursive && kind == Kind::Dir {
                    stack.push((child.path(), run));
                }
            }
        }
    }

    /// The directories a removed `/state` file left empty, taken with
    /// it: each parent strictly below `/state` goes while it is empty.
    /// A parent that holds something, or that the operator cannot take
    /// away, stops the walk with the file already gone; `/state` and
    /// what is above it are never removed.
    fn prune_empty_parents(&self, path: &RunPath, disk: &Path) -> Result<(), Error> {
        let Some(state) = self.roots.state.as_deref() else {
            return Ok(());
        };
        let mut parent = disk.parent();
        while let Some(dir) = parent {
            if dir == state || !dir.starts_with(state) {
                break;
            }
            in_time(path)?;
            if fs::remove_dir(dir).is_err() {
                break;
            }
            parent = dir.parent();
        }
        Ok(())
    }

    /// The write of [`Fs::write`] past its pure checks, with the lock of
    /// `/state` held for a `/state` path.
    fn write_locked(&self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        // The `/state` quota of part 1.4, kept per plugin by the one
        // directory its runs keep files in. The write truncates its
        // target in place (`fs::write` below), so the old copy of the
        // target never stands on the disk beside the new bytes: only a
        // regular file already there is taken off the used total.
        //
        // A write may not build a tree the walk of `/state` would
        // later refuse: its own path holds to [`STATE_DEPTH_MAX`], and
        // the entries it would add (the directories it must make, plus
        // a file that is not there yet) hold `/state` to
        // [`STATE_ENTRIES_MAX`]. Both answer before any directory is
        // made, so a refused write leaves nothing behind.
        if let Root::State(rel) = path.root() {
            if let Some(dir) = self.roots.state.as_deref() {
                let disk = self.disk(path).expect("a state path has its place");
                let replaces = fs::symlink_metadata(&disk)
                    .ok()
                    .filter(|m| m.is_file())
                    .map_or(0, |m| m.len() as usize);
                let mut adds = 0usize;
                let mut part = dir.to_path_buf();
                for name in rel.parts() {
                    part.push(name);
                    if fs::symlink_metadata(&part).is_err() {
                        adds += 1;
                    }
                }
                let (used, entries) =
                    dir_bytes(dir, self.state_entries).map_err(|why| match why {
                        CountFail::Past(why) => Error::TooLarge(format!("{path}: {why}")),
                        CountFail::Io(why) => Error::Unavailable(format!(
                            "{path}: the operator could not count /state: {why}"
                        )),
                    })?;
                let used = used.saturating_sub(replaces);
                if used.saturating_add(data.len()) > self.state_total {
                    return Err(Error::TooLarge(format!(
                        "{path}: /state holds {used} bytes of its {} total",
                        self.state_total
                    )));
                }
                if entries.saturating_add(adds) > self.state_entries {
                    return Err(Error::TooLarge(format!(
                        "{path}: /state holds {entries} entries of its {}",
                        self.state_entries
                    )));
                }
            }
        }
        if self.kind(path) == Some(Kind::Dir) {
            return Err(refused(format!("{path} is a directory")));
        }
        let disk = self
            .disk(path)
            .ok_or_else(|| missing(format!("no root for {path}")))?;
        // A write that fails after making directories takes them away
        // again, deepest first and each only while empty, so a failed
        // write leaves nothing behind. A part the disk refused was never
        // made, nor anything below it, so those are passed over. The
        // walk stops at `/state`, as the prune does.
        let floor = match path.root() {
            Root::State(_) => self.roots.state.as_deref(),
            _ => None,
        };
        let made = not_made(disk.parent(), floor);
        let wrote = in_time(path)
            .and_then(|()| {
                disk.parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .map_err(unavailable(path))
            })
            .and_then(|()| in_time(path))
            .and_then(|()| fs::write(&disk, data).map_err(unavailable(path)));
        if let Err(e) = wrote {
            for dir in made.iter().filter(|d| fs::symlink_metadata(d).is_ok()) {
                if in_time(path).is_err() || fs::remove_dir(dir).is_err() {
                    break;
                }
            }
            return Err(e);
        }
        Ok(())
    }
}

impl Fs for Files {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        // The read budget: at most what the pool holds, plus one byte to
        // learn the read is past it. Past it the call answers `budget`
        // and the bytes are not given; the run goes on.
        let Some(disk) = self
            .disk(path)
            .filter(|d| !fs::symlink_metadata(d).is_ok_and(|m| m.file_type().is_symlink()))
        else {
            return Err(self.absent(path, "file"));
        };
        let left = self.read.read_left();
        let mut bytes = Vec::new();
        let read = fs::File::open(&disk)
            .and_then(|file| file.take((left + 1) as u64).read_to_end(&mut bytes));
        match read {
            Ok(_) => {}
            // A directory opened reads no bytes, and a file that went
            // between the look and the open is not there: as `absent`
            // said before the read began.
            Err(_) => return Err(self.absent(path, "file")),
        }
        self.read.charge_read(bytes.len())?;
        Ok(bytes)
    }

    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        match self.kind(path) {
            Some(Kind::File) | Some(Kind::Other) => {
                return Err(refused(format!("{path} is not a directory")));
            }
            None => return Err(missing(format!("no directory {path}"))),
            Some(Kind::Dir) => {}
        }
        let dir = self.disk(path).expect("a directory has its place");
        let mut found = BTreeMap::new();
        self.entries(&dir, path.as_str(), recursive, &shown(path), &mut found);
        Ok(found
            .into_iter()
            .map(|(path, kind)| Entry { path, kind })
            .collect())
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        let disk = self.disk(path);
        let meta = disk.and_then(|d| fs::symlink_metadata(d).ok());
        match meta {
            Some(meta) if meta.is_dir() => Ok(FileStat {
                kind: Kind::Dir,
                size: 0.0,
                mtime_ms: 0.0,
            }),
            Some(meta) => {
                let mtime_ms = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0.0, |d| d.as_millis() as f64);
                Ok(FileStat {
                    kind: if meta.file_type().is_symlink() {
                        Kind::Other
                    } else {
                        Kind::File
                    },
                    size: meta.len() as f64,
                    mtime_ms,
                })
            }
            None => Err(missing(format!("no file {path}"))),
        }
    }

    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        if data.len() > self.write_cap {
            return Err(Error::TooLarge(format!(
                "{path}: {} bytes is over the cap of {}",
                data.len(),
                self.write_cap
            )));
        }
        if is_state_root(path) {
            return Err(refused(format!("{path} is a directory")));
        }
        if let Root::State(rel) = path.root() {
            if rel.parts().len() > STATE_DEPTH_MAX {
                return Err(Error::TooLarge(format!(
                    "{path}: the write is {} levels below /state, past the {} levels /state may hold",
                    rel.parts().len(),
                    STATE_DEPTH_MAX
                )));
            }
        }
        // Runs of a plugin share `/state`: a write holds its lock from
        // the count to the cleanup, so another run never makes or takes
        // a directory in its way. A `/state` this write made to lock it
        // goes again with a write that fails.
        let lock = match path.root() {
            Root::State(_) => self.lock_state(path, true)?,
            _ => None,
        };
        let wrote = self.write_locked(path, data);
        if let (Err(_), Some((_, true)), Some(state)) = (&wrote, &lock, &self.roots.state) {
            if in_time(path).is_ok() {
                let _ = fs::remove_dir(state);
            }
        }
        drop(lock);
        wrote
    }

    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        if is_state_root(path) {
            return Err(refused(format!("{path} is a directory")));
        }
        // A remove and its prune hold the lock of `/state` as a write
        // does; with no `/state` there is no file in it.
        let _lock = match path.root() {
            Root::State(_) => match self.lock_state(path, false)? {
                Some(lock) => Some(lock),
                None => return Err(missing(format!("no file {path}"))),
            },
            _ => None,
        };
        match self.kind(path) {
            None => Err(missing(format!("no file {path}"))),
            Some(Kind::Dir) => Err(refused(format!("{path} is a directory"))),
            Some(_) => {
                let disk = self.disk(path).expect("there is something to remove");
                in_time(path)?;
                fs::remove_file(&disk).map_err(unavailable(path))?;
                // A file of `/state` goes with the directories it was
                // the last to keep: the world has no rmdir, so the
                // empty directories of its path would else stand and
                // be counted against the entry bound for good. A
                // remove of a directory by name stays refused.
                if matches!(path.root(), Root::State(_)) {
                    self.prune_empty_parents(path, &disk)?;
                }
                Ok(())
            }
        }
    }

    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        let Some(disk) = self.disk(path) else {
            return Ok(false);
        };
        match fs::symlink_metadata(disk) {
            Ok(meta) => Ok(meta.file_type().is_symlink()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(Error::Unavailable(format!(
                "{path}: the operator could not look: {e}"
            ))),
        }
    }
}

/// What a listing of `path` shows under it: the feed's and the live's
/// granted `.json` names and the given issue numbers only, the rest by
/// name. (The run's grants then keep only what they cover, in
/// `tehas_plugin_api::host`.)
fn shown(path: &RunPath) -> impl Fn(&str, Kind) -> bool + '_ {
    let root = path.root();
    move |name: &str, _kind| match root {
        Root::Feed(None) => json_name(name).is_some_and(|stem| Name::parse(stem).is_ok()),
        Root::Live(None) => {
            json_name(name).is_some_and(|stem| Live::ALL.iter().any(|l| l.word() == stem))
        }
        Root::Given(None) => issue_number(name).is_some(),
        _ => true,
    }
}

/// The directories from `dir` up that are not on the disk yet, deepest
/// first: the ones a write would make. With a `floor`, none above it.
fn not_made(dir: Option<&Path>, floor: Option<&Path>) -> Vec<PathBuf> {
    let mut made = Vec::new();
    let mut here = dir;
    while let Some(dir) =
        here.filter(|d| floor.is_none_or(|f| d.starts_with(f)) && fs::symlink_metadata(d).is_err())
    {
        made.push(dir.to_path_buf());
        here = dir.parent();
    }
    made
}

/// Whether `path` is `/state` itself: a directory, as the fakes hold
/// every root to be, whether or not the operator has made it yet.
fn is_state_root(path: &RunPath) -> bool {
    matches!(path.root(), Root::State(rel) if rel.parts().is_empty())
}

/// Why the walk of `/state` could not give a total, as the answer the
/// call must take: a bound passed is `too-large` (the tree is over
/// what `/state` may hold), and a disk that failed the walk is a
/// host-side failure, `unavailable`.
enum CountFail {
    /// Past a bound of `/state` itself.
    Past(String),
    /// The operator could not read its own directory.
    Io(String),
}

/// The bytes and the entries a `/state` directory holds, all the way
/// down, files and directories counted together. The walk is
/// iterative: each directory is read whole before any of its children
/// is entered, so it holds no descriptor while it descends. It fails
/// closed: an entry it cannot read, a tree deeper than
/// [`STATE_DEPTH_MAX`] or more than `entries_max` entries make the
/// total unknown, and the answer then is the [`CountFail`] of what
/// could not be counted, never a smaller number. Names are given as
/// `/state` paths: the operator's absolute directory is none of the
/// plugin's business. A state directory not made yet holds nothing,
/// which is the one reading of nothing that is sure.
fn dir_bytes(dir: &Path, entries_max: usize) -> Result<(usize, usize), CountFail> {
    let mut total = 0usize;
    let mut entries = 0usize;
    let mut stack = vec![(dir.to_path_buf(), String::from("/state"), 0usize)];
    while let Some((here, run, depth)) = stack.pop() {
        if depth > STATE_DEPTH_MAX {
            return Err(CountFail::Past(format!(
                "{run} is deeper than the {} levels the walk enters",
                STATE_DEPTH_MAX
            )));
        }
        let read = match fs::read_dir(&here) {
            Ok(read) => read,
            Err(e) if depth == 0 && e.kind() == io::ErrorKind::NotFound => return Ok((0, 0)),
            Err(e) => return Err(CountFail::Io(format!("{run}: {e}"))),
        };
        for child in read {
            let name = child
                .as_ref()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .unwrap_or_default();
            let child = child.map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
            entries += 1;
            if entries > entries_max {
                return Err(CountFail::Past(format!(
                    "/state holds over {entries_max} entries"
                )));
            }
            let run = format!("{run}/{name}");
            let kind = child
                .file_type()
                .map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
            if kind.is_dir() {
                stack.push((child.path(), run, depth + 1));
            } else if kind.is_file() {
                let len = child
                    .metadata()
                    .map_err(|e| CountFail::Io(format!("{run}: {e}")))?
                    .len();
                total = total.saturating_add(len as usize);
            }
        }
    }
    Ok((total, entries))
}

/// The stem of a `<stem>.json` name.
fn json_name(name: &str) -> Option<&str> {
    name.strip_suffix(".json")
}

/// An issue number as the given files name it: digits, no leading zero.
fn issue_number(part: &str) -> Option<u32> {
    if part.is_empty() || part.starts_with('0') || !part.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    part.parse().ok()
}

/// `timeout` once the deadline of the call this thread runs has passed
/// ([`deadline::until`]): the step after it would land after the answer.
fn in_time(path: &RunPath) -> Result<(), Error> {
    match deadline::until() {
        Some(until) if Instant::now() >= until => Err(Error::Timeout(format!(
            "{path}: the call is past its deadline"
        ))),
        _ => Ok(()),
    }
}

/// The error of a disk that failed the operator's own work.
fn unavailable(path: &RunPath) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.as_str().to_string();
    move |e| Error::Unavailable(format!("{path}: the operator could not write: {e}"))
}

fn missing(why: impl Into<String>) -> Error {
    Error::Missing(why.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view with two files, one in a directory, and a link beside them.
    fn world() -> (tempfile::TempDir, Roots) {
        let root = tempfile::tempdir().expect("a place for the run's files");
        let view = root.path().join("view");
        fs::create_dir_all(view.join("src")).expect("the view");
        fs::write(view.join("README"), b"the product").expect("a file");
        fs::write(view.join("src").join("main.rs"), b"fn main() {}").expect("a nested file");
        std::os::unix::fs::symlink("../clone/.git/config", view.join("escape"))
            .expect("a planted link");
        let out = root.path().join("once/out");
        fs::create_dir_all(&out).expect("the run's out");
        let roots = Roots {
            product: Some(view),
            out,
            work: None,
            state: None,
            feed: None,
            live: None,
            given: None,
        };
        (root, roots)
    }

    /// The port outside a run: its own whole read pool.
    fn port(roots: Roots) -> Files {
        Files::new(roots, Budget::new(&Grants::default()))
    }

    fn path(text: &str) -> RunPath {
        RunPath::parse(text).expect("a run path")
    }

    #[test]
    fn a_file_reads_and_a_directory_is_refused() {
        let (_keep, roots) = world();
        let mut files = port(roots);
        assert_eq!(
            files.read(&path("/product/README")).expect("the file"),
            b"the product"
        );
        assert!(matches!(
            files.read(&path("/product/src")),
            Err(Error::Refused(why)) if why.contains("directory")
        ));
        assert!(matches!(
            files.read(&path("/product/nope")),
            Err(Error::Missing(_))
        ));
    }

    #[test]
    fn the_view_never_reads_a_link_or_what_hides_behind_one() {
        let (_keep, roots) = world();
        let mut files = port(roots);
        assert_eq!(files.is_link(&path("/product/escape")), Ok(true));
        assert_eq!(files.is_link(&path("/product/README")), Ok(false));
        assert_eq!(files.is_link(&path("/product/nope")), Ok(false));
        assert!(matches!(
            files.read(&path("/product/escape")),
            Err(Error::Missing(_))
        ));
        assert_eq!(
            files.stat(&path("/product/escape")).expect("the link").kind,
            Kind::Other
        );
        let entries = files.list(&path("/product"), false).expect("the view");
        let escape = entries
            .iter()
            .find(|e| e.path == "/product/escape")
            .expect("the link is listed");
        assert_eq!(escape.kind, Kind::Other);
    }

    #[test]
    fn a_link_check_the_disk_cannot_answer_is_an_error_not_a_no() {
        use std::os::unix::fs::PermissionsExt;
        let (_keep, roots) = world();
        let shut = roots.out.join("shut");
        fs::create_dir_all(&shut).expect("a directory");
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).expect("shut it");
        let looked = fs::symlink_metadata(shut.join("x"));
        let mut files = port(roots);
        let answer = files.is_link(&path("/out/shut/x"));
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).expect("open it again");
        // A user the mode does not stop (root) sees no error to answer.
        if looked.is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied) {
            assert!(matches!(answer, Err(Error::Unavailable(_))), "{answer:?}");
        }
    }

    #[test]
    fn a_listing_names_the_view_and_recursion_names_what_is_under_it() {
        let (_keep, roots) = world();
        let mut files = port(roots);
        let top = files.list(&path("/product"), false).expect("the top");
        let top: Vec<&str> = top.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(top, ["/product/README", "/product/escape", "/product/src"]);
        let all = files.list(&path("/product"), true).expect("the whole view");
        let all: Vec<&str> = all.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(
            all,
            [
                "/product/README",
                "/product/escape",
                "/product/src",
                "/product/src/main.rs"
            ]
        );
        assert!(matches!(
            files.list(&path("/product/README"), false),
            Err(Error::Refused(_))
        ));
        assert!(matches!(
            files.list(&path("/product/nope"), false),
            Err(Error::Missing(_))
        ));
    }

    #[test]
    fn a_root_the_run_holds_no_files_under_answers_missing() {
        let (_keep, roots) = world();
        let mut files = port(roots);
        assert!(matches!(
            files.read(&path("/state/notes")),
            Err(Error::Missing(_))
        ));
        assert!(matches!(
            files.list(&path("/feed"), false),
            Err(Error::Missing(_))
        ));
    }

    #[test]
    fn a_write_lands_under_its_root_and_a_read_round_trips_it() {
        let (keep, roots) = world();
        let mut files = port(roots);
        files
            .write(&path("/out/report.json"), b"{}".to_vec())
            .expect("a write");
        assert_eq!(
            fs::read(keep.path().join("once/out/report.json")).expect("the written file"),
            b"{}"
        );
        files
            .write(&path("/out/deep/nested.txt"), b"deep".to_vec())
            .expect("a write makes its parents");
        assert!(matches!(
            files.write(&path("/out"), b"x".to_vec()),
            Err(Error::Refused(why)) if why.contains("directory")
        ));
        files.remove(&path("/out/report.json")).expect("a remove");
        assert!(matches!(
            files.remove(&path("/out/report.json")),
            Err(Error::Missing(_))
        ));
    }

    #[test]
    fn the_scratch_is_the_runs_own_and_answers_missing_until_placed() {
        let (keep, roots) = world();
        let mut files = port(roots.clone());
        assert!(matches!(
            files.write(&path("/work/a"), b"x".to_vec()),
            Err(Error::Missing(_))
        ));
        let work = keep.path().join("once/work");
        let mut files = port(Roots {
            work: Some(work.clone()),
            ..roots
        });
        files
            .write(&path("/work/deep/a"), b"scratch".to_vec())
            .expect("a write to the scratch");
        assert_eq!(
            fs::read(work.join("deep/a")).expect("the scratch file"),
            b"scratch"
        );
        assert_eq!(
            files.read(&path("/work/deep/a")).expect("it reads back"),
            b"scratch"
        );
        assert!(!keep.path().join("once/out/deep").exists());
    }

    #[test]
    fn a_write_past_the_cap_is_too_large() {
        let (_keep, roots) = world();
        let mut files = port(roots).with_write_cap(4);
        assert!(matches!(
            files.write(&path("/out/x"), b"12345".to_vec()),
            Err(Error::TooLarge(why)) if why.contains("over the cap of 4")
        ));
        files
            .write(&path("/out/x"), b"1234".to_vec())
            .expect("the cap fits");
    }

    #[test]
    fn the_feed_and_the_live_answer_their_json_names_and_the_given_their_issues() {
        let keep = tempfile::tempdir().expect("a place");
        let feed = keep.path().join("feed");
        let live = keep.path().join("live-files");
        let given = keep.path().join("given");
        fs::create_dir_all(feed.join("inner")).expect("a stray directory in the feed");
        fs::write(feed.join("host.json"), b"{}").expect("a feed file");
        fs::write(feed.join("not-json"), b"x").expect("a stray file");
        fs::create_dir_all(&live).expect("the live directory");
        fs::write(live.join("status.json"), b"{}").expect("a live file");
        fs::write(live.join("secrets.json"), b"{}").expect("a name not in the closed list");
        fs::create_dir_all(given.join("12")).expect("an issue");
        fs::write(given.join("12").join("a.txt"), b"given").expect("a given file");
        fs::create_dir_all(given.join("nope")).expect("not an issue");
        let roots = Roots {
            feed: Some(feed),
            live: Some(live),
            given: Some(given),
            ..Roots::new(keep.path().join("out"))
        };
        let mut files = port(roots);
        let listing = files.list(&path("/feed"), false).expect("the feed");
        let names: Vec<&str> = listing.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, ["/feed/host.json"]);
        let listing = files.list(&path("/live"), false).expect("the live files");
        let names: Vec<&str> = listing.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, ["/live/status.json"]);
        let listing = files.list(&path("/given"), false).expect("the issues");
        let names: Vec<&str> = listing.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(names, ["/given/12"]);
        assert_eq!(
            files.read(&path("/given/12/a.txt")).expect("a given file"),
            b"given"
        );
    }

    /// Core's feed directory: two granted feeds' files, one with no
    /// grant, and what is no feed (a link, a directory, a stray name).
    fn feeds() -> (tempfile::TempDir, PathBuf, Grants) {
        use tehas_plugin_api::grant::Grant;
        let keep = tempfile::tempdir().expect("a place");
        let source = keep.path().join("core-feeds");
        fs::create_dir_all(source.join("inner.json")).expect("a directory with a feed's name");
        fs::write(source.join("host.json"), b"host at start").expect("a feed");
        fs::write(source.join("advisories.json"), b"advisories at start").expect("a feed");
        fs::write(source.join("mesh.json"), b"no grant").expect("a feed with no grant");
        fs::write(source.join("host.txt"), b"not a feed").expect("a stray file");
        fs::write(keep.path().join("secret"), b"OUTSIDE").expect("a file outside");
        std::os::unix::fs::symlink("../secret", source.join("link.json")).expect("a link");
        let grants = Grants::new(
            ["host", "advisories", "link", "inner"]
                .map(|n| Grant::Feed(Name::parse(n).expect("a name"))),
        );
        (keep, source, grants)
    }

    #[test]
    fn a_feed_reads_as_it_stood_at_the_runs_start() {
        let (keep, source, grants) = feeds();
        let mut roots = Roots::new(keep.path().join("once/out"));
        roots
            .place_feeds(&source, keep.path().join("once-feed"), &grants)
            .expect("the feeds placed");
        fs::write(source.join("host.json"), b"host later").expect("core writes again");
        fs::write(source.join("late.json"), b"late").expect("a feed after the start");
        let mut files = port(roots);
        assert_eq!(
            files.read(&path("/feed/host.json")).expect("the feed"),
            b"host at start"
        );
        assert_eq!(
            files
                .read(&path("/feed/advisories.json"))
                .expect("the feed"),
            b"advisories at start"
        );
        assert!(matches!(
            files.read(&path("/feed/late.json")),
            Err(Error::Missing(_))
        ));
    }

    #[test]
    fn only_a_granted_feeds_file_is_placed_and_it_is_read_only() {
        let (keep, source, grants) = feeds();
        let into = keep.path().join("once-feed");
        let mut roots = Roots::new(keep.path().join("once/out"));
        roots
            .place_feeds(&source, &into, &grants)
            .expect("the feeds placed");
        let mut placed: Vec<String> = fs::read_dir(&into)
            .expect("the placed feeds")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        placed.sort();
        assert_eq!(placed, ["advisories.json", "host.json"]);
        let mode = fs::metadata(into.join("host.json"))
            .expect("a placed feed")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o444);
        assert_eq!(roots.feed.as_deref(), Some(into.as_path()));
    }

    #[test]
    fn feeds_are_placed_only_into_a_new_directory_and_none_is_no_feed() {
        let (keep, source, grants) = feeds();
        let into = keep.path().join("once-feed");
        let mut roots = Roots::new(keep.path().join("once/out"));
        roots
            .place_feeds(&keep.path().join("no-feeds"), &into, &grants)
            .expect("no feeds is no error");
        assert_eq!(fs::read_dir(&into).expect("the empty place").count(), 0);
        let mut again = Roots::new(keep.path().join("once/out"));
        assert!(again.place_feeds(&source, &into, &grants).is_err());
        assert_eq!(again.feed, None);
    }

    #[test]
    fn the_cap_is_one_files_and_a_root_holds_more() {
        assert_eq!(WRITE_CAP, 256 << 20);
        let (_keep, roots) = world();
        let mut files = port(roots).with_write_cap(4);
        for name in ["/out/a", "/out/b", "/out/c"] {
            files
                .write(&path(name), b"1234".to_vec())
                .expect("each file is under the cap");
        }
    }

    /// The read budget at the port: the pool reads to the cap whole, the
    /// read past it is `budget` and gives nothing, metadata is uncharged,
    /// and the port of a run reads from the run's own pool.
    #[test]
    fn the_read_pool_keeps_to_the_cap_and_the_read_past_it_answers_budget() {
        let (_keep, roots) = world();
        let mut files = Files::new(roots.clone(), Budget::with_read_cap(12));
        assert_eq!(
            files.read(&path("/product/README")).expect("under the cap"),
            b"the product"
        );
        let mut files = Files::new(roots, Budget::with_read_cap(11));
        assert_eq!(
            files.read(&path("/product/README")).expect("to the cap"),
            b"the product"
        );
        assert!(matches!(
            files.read(&path("/product/README")),
            Err(Error::Budget(why))
                if why.contains("read pool") && why.contains("11 bytes")
        ));
        assert_eq!(
            files.stat(&path("/product/README")).expect("the stat").kind,
            Kind::File,
            "a spent pool still stats"
        );
        assert!(
            matches!(files.read(&path("/product/nope")), Err(Error::Missing(_))),
            "nothing to read spends no bytes"
        );
    }

    #[test]
    fn the_state_quota_refuses_the_write_past_the_total_of_the_directory() {
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        files
            .write(&path("/state/a"), b"12345".to_vec())
            .expect("under the total");
        assert!(matches!(
            files.write(&path("/state/b"), b"1234".to_vec()),
            Err(Error::TooLarge(why)) if why.contains("5 bytes of its 8 total")
        ));
        assert!(!state.join("b").exists(), "the refused write wrote nothing");
        files
            .write(&path("/out/what.it.likes"), vec![b'x'; 9])
            .expect("/out keeps no total");
    }

    #[test]
    fn the_state_total_is_part_1_4s() {
        assert_eq!(STATE_TOTAL, 256 << 20);
    }

    #[test]
    fn a_state_file_over_half_the_total_rewrites_at_its_size_and_smaller() {
        // The write truncates its target in place, so the old copy of
        // the target is never on the disk beside the new bytes: only
        // what else the directory holds counts against the total.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        files
            .write(&path("/state/big"), b"12345".to_vec())
            .expect("over half the total, under the whole of it");
        files
            .write(&path("/state/big"), b"12345".to_vec())
            .expect("a rewrite at the same size");
        files
            .write(&path("/state/big"), b"12".to_vec())
            .expect("a rewrite at a smaller size");
        assert!(matches!(
            files.write(&path("/state/big"), vec![b'x'; 9]),
            Err(Error::TooLarge(_))
        ));
        assert_eq!(
            fs::read(state.join("big")).expect("the kept rewrite"),
            b"12",
            "the refused rewrite left the file whole"
        );
    }

    #[test]
    fn a_state_tree_with_an_unreadable_directory_refuses_the_write() {
        use std::os::unix::fs::PermissionsExt;
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        let hidden = state.join("hidden");
        fs::create_dir_all(&hidden).expect("the state and a subdirectory");
        fs::write(hidden.join("bytes"), vec![b'x'; 6]).expect("bytes below it");
        fs::set_permissions(&hidden, fs::Permissions::from_mode(0o000)).expect("shut it");
        let probe = fs::read_dir(&hidden);
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let answer = files.write(&path("/state/top"), b"12".to_vec());
        fs::set_permissions(&hidden, fs::Permissions::from_mode(0o755)).expect("open it again");
        // A user the mode does not stop (root) sees no error to answer;
        // the law below holds however the user, and the walk's own
        // bound law fails closed on every host.
        if probe.is_err_and(|e| e.kind() == io::ErrorKind::PermissionDenied) {
            assert!(
                matches!(
                    &answer,
                    Err(Error::Unavailable(why)) if why.contains("/state/hidden")
                ),
                "an unreadable directory answered a cap: {answer:?}"
            );
            assert!(
                !state.join("top").exists(),
                "the refused write wrote nothing"
            );
            assert!(
                !answer_text(&answer).contains(&keep.path().display().to_string()),
                "the answer named the operator's disk: {answer:?}"
            );
        }
    }

    #[test]
    fn a_state_the_operator_cannot_walk_answers_unavailable_however_the_user() {
        // The unreadable-directory law needs a user the mode stops;
        // this one holds as root too: a `/state` that cannot be walked
        // is a host-side failure, and the answer is `unavailable`, not
        // a cap nothing here is over.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(state.parent().expect("the run's place")).expect("the run's place");
        fs::write(&state, b"not a directory").expect("a file where /state should be");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let answer = files.write(&path("/state/top"), b"1".to_vec());
        assert!(
            matches!(&answer, Err(Error::Unavailable(why)) if why.contains("/state")),
            "an uncountable /state answered a cap: {answer:?}"
        );
        assert_eq!(
            fs::read(&state).expect("the file stays"),
            b"not a directory",
            "the refused write touched the operator's file"
        );
    }

    fn answer_text(answer: &Result<(), Error>) -> String {
        match answer {
            Ok(()) => String::new(),
            Err(Error::TooLarge(why))
            | Err(Error::Unavailable(why))
            | Err(Error::Refused(why))
            | Err(Error::Missing(why))
            | Err(Error::Budget(why)) => why.clone(),
            Err(other) => format!("{other:?}"),
        }
    }

    #[test]
    fn a_state_answer_names_the_run_path_and_never_the_operators_disk() {
        // The walk's own bound refuses from the plugin's side of the
        // port: the answer names the /state path, as the plugin named
        // it, and never the operator's absolute directory.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        let mut deep = state.clone();
        for _ in 0..=STATE_DEPTH_MAX {
            deep.push("a");
        }
        fs::create_dir_all(&deep).expect("the deep tree");
        fs::write(deep.join("bottom"), b"12").expect("a file at the bottom");
        let roots = Roots {
            state: Some(state),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let answer = files.write(&path("/state/top"), b"1".to_vec());
        let why = answer_text(&answer);
        assert!(
            why.contains("deeper"),
            "the bound did not answer: {answer:?}"
        );
        assert!(
            why.contains("/state/a"),
            "the answer lost the run path: {why}"
        );
        assert!(
            !why.contains(&keep.path().display().to_string()),
            "the answer named the operator's disk: {why}"
        );
    }

    #[test]
    fn a_recursive_listing_of_a_deep_tree_holds_few_descriptors() {
        // The recursive listing enters every directory of a chain 1500
        // levels deep. A listing that kept a descriptor per level
        // would hold 1500 at once and starve the process of them; the
        // port reads each directory whole before entering any child,
        // so a few stand open at a time.
        let keep = tempfile::tempdir().expect("a place for the run");
        let out = keep.path().join("once/out");
        fs::create_dir_all(&out).expect("the run's out");
        let mut chain = out.clone();
        for _ in 0..1500 {
            chain.push("a");
        }
        fs::create_dir_all(&chain).expect("the deep chain");
        fs::write(chain.join("bottom"), b"deep").expect("a file at the bottom");
        let mut files = port(Roots::new(out));
        let base = open_descriptors();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (s, p) = (std::sync::Arc::clone(&stop), std::sync::Arc::clone(&peak));
        let poller = std::thread::spawn(move || {
            while !s.load(std::sync::atomic::Ordering::Relaxed) {
                p.fetch_max(open_descriptors(), std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_micros(50));
            }
        });
        let entries = files
            .list(&path("/out"), true)
            .expect("the deep tree lists");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        poller.join().expect("the poller ends");
        assert_eq!(entries.len(), 1501, "the deep tree did not list whole");
        let held = peak
            .load(std::sync::atomic::Ordering::Relaxed)
            .saturating_sub(base);
        assert!(held <= 64, "the listing held {held} descriptors at once");
    }

    fn open_descriptors() -> usize {
        fs::read_dir("/proc/self/fd")
            .map(|read| read.count())
            .expect("the process says how many descriptors stand open")
    }

    #[test]
    fn a_state_tree_deeper_than_the_walk_is_refused_not_missed() {
        // Past the bound the total is unknown, and an unknown total
        // refuses the write rather than answering from what was counted.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        let mut deep = state.clone();
        for _ in 0..=STATE_DEPTH_MAX {
            deep.push("a");
        }
        fs::create_dir_all(&deep).expect("the deep tree");
        fs::write(deep.join("bottom"), b"12").expect("a file at the bottom");
        let roots = Roots {
            state: Some(state),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        assert!(
            matches!(
                files.write(&path("/state/top"), b"1".to_vec()),
                Err(Error::TooLarge(why)) if why.contains("deeper")
            ),
            "a tree past the bound went uncounted"
        );
    }

    #[test]
    fn the_state_bounds_are_64_levels_and_10_000_entries() {
        assert_eq!(STATE_DEPTH_MAX, 64);
        assert_eq!(STATE_ENTRIES_MAX, 10_000);
    }

    #[test]
    fn a_state_write_far_past_the_depth_bound_is_refused_and_leaves_nothing() {
        // The write that would build a tree past the bound is the one
        // refused, before any directory is made: a tree that stands
        // past the bound makes every later /state write answer
        // too-large, and the plugin has no way to take it away again.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let deep = format!("/state/{}f", "a/".repeat(69));
        assert!(
            matches!(
                files.write(&path(&deep), b"1".to_vec()),
                Err(Error::TooLarge(why)) if why.contains("levels")
            ),
            "a write past the depth bound was accepted"
        );
        assert!(
            !state.join("a").exists(),
            "the refused write made a directory"
        );
        files
            .write(&path("/state/s"), b"1".to_vec())
            .expect("the refused write left /state writable");
    }

    #[test]
    fn the_depth_bound_keeps_a_write_at_its_edge_and_refuses_one_past_it() {
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let edge = format!("/state/keep/{}f", "a/".repeat(62));
        files
            .write(&path(&edge), b"1".to_vec())
            .expect("a write at the bound is kept");
        let past = format!("/state/past/{}f", "a/".repeat(63));
        assert!(
            matches!(
                files.write(&path(&past), b"1".to_vec()),
                Err(Error::TooLarge(why)) if why.contains("levels")
            ),
            "a write one level past the bound was accepted"
        );
        assert!(
            !state.join("past").exists(),
            "the refused write made a directory"
        );
    }

    #[test]
    fn the_entry_bound_keeps_the_write_that_reaches_it_and_refuses_the_next() {
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8).with_state_entries(4);
        files
            .write(&path("/state/a/b"), b"1".to_vec())
            .expect("two entries, under the bound");
        files
            .write(&path("/state/c/d"), b"1".to_vec())
            .expect("the write that makes the fourth entry is kept");
        assert!(
            matches!(
                files.write(&path("/state/e/f"), b"1".to_vec()),
                Err(Error::TooLarge(why)) if why.contains("entries")
            ),
            "a write past the entry bound was accepted"
        );
        assert!(
            !state.join("e").exists(),
            "the refused write made a directory"
        );
        files
            .write(&path("/state/a/b"), b"2".to_vec())
            .expect("a rewrite at the bound adds no entry");
    }

    #[test]
    fn the_remove_of_the_last_file_in_a_deep_path_takes_the_empty_directories() {
        // The plugin has no rmdir, so a remove that left the empty
        // directories of its path behind would leave them to be
        // counted against the entry bound for good.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(64);
        let deep = format!("/state/{}f", "d/".repeat(9));
        files
            .write(&path(&deep), b"12".to_vec())
            .expect("a deep write");
        files.remove(&path(&deep)).expect("the file goes");
        let left: Vec<String> = fs::read_dir(&state)
            .expect("the state")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert!(left.is_empty(), "the remove left {:?} behind", left);
        files
            .write(&path("/state/s"), b"1".to_vec())
            .expect("a later write is unharmed");
        files
            .write(&path("/state/keep/f"), b"1".to_vec())
            .expect("a kept file");
        assert!(
            matches!(
                files.remove(&path("/state/keep")),
                Err(Error::Refused(why)) if why.contains("directory")
            ),
            "a directory came away by name"
        );
        assert!(
            state.join("keep").exists(),
            "the refused remove took the directory"
        );
    }

    #[test]
    fn the_directory_pile_that_once_wedged_state_no_longer_wedges_it() {
        // The probe that wedged /state for good wrote a directory with
        // a file in it past the entry bound, removed the files, and
        // left the empty directories to be counted forever after. The
        // write past the bound now answers before the directory is
        // made, and each remove takes its empty directories, so the
        // state stays writable.
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(64).with_state_entries(6);
        let mut made = Vec::new();
        for n in 0..8 {
            let name = format!("/state/d{n}/x");
            if files.write(&path(&name), b"1".to_vec()).is_ok() {
                made.push(format!("d{n}/x"));
            }
        }
        assert_eq!(made.len(), 3, "the bound let {made:?} directories in");
        for rel in &made {
            files
                .remove(&path(&format!("/state/{rel}")))
                .expect("the file goes");
        }
        assert_eq!(
            fs::read_dir(&state).expect("the state").count(),
            0,
            "empty directories stayed to be counted"
        );
        files
            .write(&path("/state/top"), b"1".to_vec())
            .expect("/state was wedged");
    }

    #[test]
    fn the_deep_bytes_are_counted_to_the_bottom_of_the_bound() {
        let keep = tempfile::tempdir().expect("a place for the run");
        let state = keep.path().join("once/state");
        let mut deep = state.clone();
        for _ in 0..STATE_DEPTH_MAX {
            deep.push("a");
        }
        fs::create_dir_all(&deep).expect("the deep tree");
        fs::write(deep.join("bottom"), b"12345678").expect("the whole total at the bottom");
        let roots = Roots {
            state: Some(state),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        assert!(
            matches!(
                files.write(&path("/state/top"), b"1".to_vec()),
                Err(Error::TooLarge(why)) if why.contains("8 bytes of its 8 total")
            ),
            "the bytes at the bottom went uncounted"
        );
    }

    /// The probe's layout: the state of one plugin among the operator's
    /// own directories, a sibling file keeping the top one.
    fn plugin_state() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let keep = tempfile::tempdir().expect("a place for the run");
        let top = keep.path().join("b");
        fs::create_dir_all(top.join("plugins/p1")).expect("the per plugin directory");
        fs::write(top.join("keepme"), b"1").expect("a sibling file");
        let state = top.join("plugins/p1/state");
        (keep, top, state)
    }

    #[test]
    fn the_state_root_itself_is_never_written_or_removed() {
        for made in [false, true] {
            let (keep, top, state) = plugin_state();
            if made {
                fs::create_dir_all(&state).expect("the state");
            }
            let roots = Roots {
                state: Some(state.clone()),
                ..Roots::new(keep.path().join("once/out"))
            };
            let mut files = port(roots).with_state_total(8);
            assert!(
                matches!(
                    files.write(&path("/state"), b"x".to_vec()),
                    Err(Error::Refused(why)) if why.contains("directory")
                ),
                "a write of the /state root was not refused (made: {made})"
            );
            assert!(!state.is_file(), "/state became a file (made: {made})");
            assert!(
                matches!(
                    files.remove(&path("/state")),
                    Err(Error::Refused(why)) if why.contains("directory")
                ),
                "a remove of the /state root was not refused (made: {made})"
            );
            assert_eq!(state.is_dir(), made, "the remove changed /state");
            assert!(
                top.join("plugins/p1").is_dir() && top.join("plugins").is_dir(),
                "the operator's directories above /state went (made: {made})"
            );
            assert!(top.join("keepme").is_file(), "the sibling file went");
        }
    }

    #[test]
    fn the_prune_never_goes_above_state() {
        // The state not made yet leaves the directories above it empty.
        let (keep, top, state) = plugin_state();
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let files = port(roots);
        let file = path("/state/other");
        files.prune_empty_parents(&file, &state).expect("in time");
        files
            .prune_empty_parents(&file, &top.join("plugins/p1/other"))
            .expect("in time");
        assert!(
            top.join("plugins/p1").is_dir() && top.join("plugins").is_dir(),
            "the prune went above /state"
        );
    }

    #[test]
    fn a_state_write_that_fails_after_making_directories_leaves_none() {
        // A last part longer than a name may be passes every bound and
        // fails only at the file write, after its directories are made.
        let (keep, _top, state) = plugin_state();
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8).with_state_entries(4);
        let long = format!("/state/d/e/{}", "x".repeat(300));
        for _ in 0..8 {
            assert!(
                matches!(
                    files.write(&path(&long), b"1".to_vec()),
                    Err(Error::Unavailable(_))
                ),
                "a name too long for the disk was written"
            );
        }
        assert!(!state.exists(), "the failed write left /state made");
        files
            .write(&path("/state/s"), b"1".to_vec())
            .expect("a later write");
        for _ in 0..8 {
            assert!(files.write(&path(&long), b"1".to_vec()).is_err());
        }
        assert!(
            matches!(dir_bytes(&state, 4), Ok((1, 1))),
            "failed writes raised the entry count"
        );
        files
            .write(&path("/state/a/b/c"), b"1".to_vec())
            .expect("the entries the failed writes did not keep are free");
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(dir)
            .expect("the directory")
            .map(|e| {
                e.expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_failed_write_with_a_long_middle_part_leaves_no_directory() {
        // The disk refuses the long part after the directories above it
        // are made, and the directories below it are never made.
        let (keep, top, state) = plugin_state();
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let long = format!("/state/d/{}/f", "x".repeat(300));
        assert!(
            matches!(
                files.write(&path(&long), b"1".to_vec()),
                Err(Error::Unavailable(_))
            ),
            "a name too long for the disk was written"
        );
        assert!(
            names(&state).is_empty(),
            "the failed write left {:?}",
            names(&state)
        );
        assert_eq!(names(&top), ["keepme", "plugins"]);
    }

    #[test]
    fn a_failed_write_with_a_long_middle_part_leaves_no_state_and_nothing_above() {
        let (keep, top, state) = plugin_state();
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let long = format!("/state/a/{}/f", "x".repeat(300));
        assert!(files.write(&path(&long), b"1".to_vec()).is_err());
        assert!(!state.exists(), "the failed write left /state made");
        assert_eq!(names(&top), ["keepme", "plugins"]);
        assert_eq!(names(&top.join("plugins")), ["p1"]);
        assert!(names(&top.join("plugins/p1")).is_empty());
    }

    #[test]
    fn failed_writes_with_a_long_middle_part_do_not_wedge_state() {
        // Each failed write once left a directory the plugin cannot
        // remove; enough of them filled the entry bound for good.
        let (keep, _top, state) = plugin_state();
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8).with_state_entries(4);
        for n in 0..12 {
            let long = format!("/state/d{n}/{}/f", "x".repeat(300));
            assert!(files.write(&path(&long), b"1".to_vec()).is_err());
        }
        assert!(
            matches!(dir_bytes(&state, 4), Ok((0, 0))),
            "failed writes raised the entry count: {:?}",
            names(&state)
        );
        files
            .write(&path("/state/a/b/c"), b"1".to_vec())
            .expect("/state was wedged");
    }

    #[test]
    fn a_failed_write_never_takes_a_directory_above_state() {
        // The per plugin directory is not made yet: the cleanup stops
        // at /state, as the prune does.
        let keep = tempfile::tempdir().expect("a place for the run");
        let top = keep.path().join("b");
        fs::create_dir_all(top.join("plugins")).expect("the plugins directory");
        let state = top.join("plugins/p2/state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_state_total(8);
        let long = format!("/state/q/{}", "x".repeat(300));
        assert!(files.write(&path(&long), b"1".to_vec()).is_err());
        assert!(!state.exists(), "the failed write left /state made");
        assert!(
            top.join("plugins/p2").is_dir(),
            "the cleanup went above /state"
        );
    }

    /// Every entry under `dir`, as paths below it.
    fn tree(dir: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut stack = vec![dir.to_path_buf()];
        while let Some(here) = stack.pop() {
            for child in fs::read_dir(&here).expect("a directory").flatten() {
                let at = child.path();
                found.push(at.strip_prefix(dir).expect("below").display().to_string());
                if child.file_type().expect("a kind").is_dir() {
                    stack.push(at);
                }
            }
        }
        found.sort();
        found
    }

    #[test]
    fn racing_runs_of_one_plugin_leave_nothing_but_their_good_files() {
        // Runs of one plugin share its /state. Racing failed writes once
        // left the directories another run made in their way, and enough
        // of them filled the entry bound for good.
        let (keep, _top, state) = plugin_state();
        let runs = 8;
        let rounds = 400;
        let gate = std::sync::Arc::new(std::sync::Barrier::new(runs));
        let long = "x".repeat(300);
        let racers: Vec<_> = (0..runs)
            .map(|run| {
                let roots = Roots {
                    state: Some(state.clone()),
                    ..Roots::new(keep.path().join(format!("once{run}/out")))
                };
                let gate = gate.clone();
                let long = long.clone();
                std::thread::spawn(move || {
                    let mut files = port(roots);
                    gate.wait();
                    for n in 0..rounds {
                        let failing = format!("/state/s{}/m/{long}/f", n % 16);
                        assert!(files.write(&path(&failing), b"1".to_vec()).is_err());
                        let good = format!("/state/g{run}/k{n}");
                        if files.write(&path(&good), b"1".to_vec()).is_ok() && n + 1 < rounds {
                            let _ = files.remove(&path(&good));
                        }
                    }
                })
            })
            .collect();
        for racer in racers {
            racer.join().expect("a run ended");
        }
        let mut good: Vec<String> = (0..runs)
            .flat_map(|run| [format!("g{run}"), format!("g{run}/k{}", rounds - 1)])
            .collect();
        good.sort();
        assert_eq!(
            tree(&state),
            good,
            "the racing runs left more than their files"
        );
        port(Roots {
            state: Some(state),
            ..Roots::new(keep.path().join("later/out"))
        })
        .write(&path("/state/later/f"), b"1".to_vec())
        .expect("a later write");
    }

    #[test]
    fn a_state_held_past_the_deadline_answers_timeout_and_never_hangs() {
        let (keep, _top, state) = plugin_state();
        fs::create_dir_all(&state).expect("the state");
        fs::write(state.join("kept"), b"1").expect("a kept file");
        let wait = Duration::from_millis(200);
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let mut files = port(roots).with_lock_wait(wait);
        let other = fs::File::open(&state).expect("the state, as another run opens it");
        other.lock().expect("another run's lock");
        let start = Instant::now();
        let wrote = files.write(&path("/state/a/f"), b"1".to_vec());
        let took = start.elapsed();
        assert!(matches!(&wrote, Err(Error::Timeout(_))), "{wrote:?}");
        assert!(
            took >= wait && took < wait * 10,
            "the write waited {took:?}"
        );
        assert!(
            !state.join("a").exists(),
            "the write went on without the lock"
        );
        let removed = files.remove(&path("/state/kept"));
        assert!(matches!(&removed, Err(Error::Timeout(_))), "{removed:?}");
        assert!(
            state.join("kept").exists(),
            "the remove went on without the lock"
        );
        other.unlock().expect("the other run is done");
        files
            .write(&path("/state/a/f"), b"1".to_vec())
            .expect("the lock let go");
        files.remove(&path("/state/kept")).expect("the lock let go");
    }

    /// A call as `Run::call` makes it, its deadline cut to a run that
    /// ends at `end`.
    fn run_call(
        end: Instant,
        slot: &std::sync::Arc<crate::slots::Slot>,
        call: impl FnOnce() -> Result<(), Error> + Send + 'static,
    ) -> Result<(), Error> {
        let limit = crate::deadline::within_run(FS_CALL, end, Instant::now());
        crate::deadline::call(limit, slot, call, || ())
    }

    #[test]
    fn a_state_call_cut_by_its_run_never_lands_after_its_timeout() {
        let (keep, _top, state) = plugin_state();
        fs::create_dir_all(&state).expect("the state");
        let roots = |run: &str| Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join(format!("{run}/out")))
        };
        let slots = crate::slots::Slots::new(2);
        let slot = std::sync::Arc::new(slots.take().expect("a slot"));
        let other = fs::File::open(&state).expect("the state, as another run opens it");
        other.lock().expect("another run's lock");
        // Each dead call has its own run, so each starts and waits on
        // the lock. Its thread says over a flag when it ends.
        let mut dead = Vec::new();
        for (name, data) in [("late", "old"), ("x", "old")] {
            let end = Instant::now() + Duration::from_millis(200);
            let mut files = port(roots("dead"));
            let file = path(&format!("/state/{name}"));
            let started = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let start = started.clone();
            let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            dead.push((name, started.clone(), ended.clone()));
            let answer = run_call(end, &slot, move || {
                start.store(true, std::sync::atomic::Ordering::Release);
                let answer = files.write(&file, data.into());
                ended.store(true, std::sync::atomic::Ordering::Release);
                answer
            });
            assert!(matches!(&answer, Err(Error::Timeout(_))), "{answer:?}");
        }
        // The lock lets go while the dead calls may still be waiting on
        // it: a call that takes the freed lock after its deadline must
        // still not write. Each thread then says over its flag that it
        // ended, the bound below being the never hangs guard. A loaded
        // runner only has to catch up, never beat a raced sleep. A
        // thread that ended had started, so one check covers both.
        other.unlock().expect("the other run is done");
        for (name, started, ended) in &dead {
            let waited = Instant::now();
            while !ended.load(std::sync::atomic::Ordering::Acquire) {
                assert!(
                    waited.elapsed() < Duration::from_secs(30),
                    "the dead call to /state/{name} never ended"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            assert!(
                started.load(std::sync::atomic::Ordering::Acquire),
                "the call to /state/{name} never started"
            );
        }
        let later = std::sync::Arc::new(slots.take().expect("a second slot"));
        let mut files = port(roots("later"));
        run_call(Instant::now() + FS_CALL, &later, move || {
            files.write(&path("/state/x"), b"new".to_vec())
        })
        .expect("the later run's write");
        assert!(
            !state.join("late").exists(),
            "a write that answered timeout landed"
        );
        assert_eq!(
            fs::read(state.join("x")).expect("the later run's file"),
            b"new",
            "a write that answered timeout overwrote one answered Ok"
        );
    }

    #[test]
    fn an_out_write_past_its_cut_deadline_never_lands() {
        let (_keep, roots) = world();
        let out = roots.out.clone();
        let slots = crate::slots::Slots::new(1);
        let slot = std::sync::Arc::new(slots.take().expect("a slot"));
        // Each abandoned thread says over a flag when its write returns,
        // so the empty check sees the write the thread tried, not a
        // raced sleep. The bound below is the never hangs guard.
        let mut dead = Vec::new();
        for name in ["late", "d/late"] {
            let mut files = port(roots.clone());
            let file = path(&format!("/out/{name}"));
            let end = Instant::now() + Duration::from_millis(100);
            let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            dead.push((name, ended.clone()));
            // The write is held up past its deadline before it reaches
            // the disk.
            let answer = run_call(end, &slot, move || {
                std::thread::sleep(Duration::from_millis(300));
                let answer = files.write(&file, b"1".to_vec());
                ended.store(true, std::sync::atomic::Ordering::Release);
                answer
            });
            assert!(matches!(&answer, Err(Error::Timeout(_))), "{answer:?}");
        }
        for (name, ended) in &dead {
            let waited = Instant::now();
            while !ended.load(std::sync::atomic::Ordering::Acquire) {
                assert!(
                    waited.elapsed() < Duration::from_secs(30),
                    "the abandoned write of /out/{name} never ended"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        assert!(
            names(&out).is_empty(),
            "a write that answered timeout landed: {:?}",
            names(&out)
        );
    }

    #[test]
    fn a_state_another_run_holds_stays_held_after_the_call_that_made_it_times_out() {
        // Run A makes /state for its write under a short deadline while
        // run B spins to open it and take its lock. A trial counts when
        // B holds that lock and A's call answered timeout waiting for
        // it: an empty /state A made and could not lock must stay, and
        // it must stay the very one B holds, so run C waits for B and
        // the inode says the one directory. A trial where A answered Ok
        // had the lock to itself from the first, and a trial where B
        // got no lock proves nothing: both are skipped, and at least
        // one trial must count.
        use std::sync::atomic::{AtomicBool, Ordering};
        let mut held = 0;
        for trial in 0..200 {
            let (keep, _top, state) = plugin_state();
            let roots = |run: &str| Roots {
                state: Some(state.clone()),
                ..Roots::new(keep.path().join(format!("{run}{trial}/out")))
            };
            let spin = std::sync::Arc::new(AtomicBool::new(true));
            let other = {
                let (state, spin) = (state.clone(), spin.clone());
                std::thread::spawn(move || {
                    while spin.load(Ordering::Acquire) {
                        if let Ok(open) = fs::File::open(&state) {
                            return open.try_lock().is_ok().then_some(open);
                        }
                    }
                    None
                })
            };
            let slots = crate::slots::Slots::new(2);
            let slot = std::sync::Arc::new(slots.take().expect("a slot"));
            let mut files = port(roots("a"));
            // A's abandoned thread says over a flag when its call ends,
            // so C starts when the thread is done and not after a raced
            // sleep. The bound below is the never hangs guard.
            let ended = std::sync::Arc::new(AtomicBool::new(false));
            let done = ended.clone();
            let a = crate::deadline::call(
                Duration::from_millis(50),
                &slot,
                move || {
                    let answer = files.write(&path("/state/a"), b"a".to_vec());
                    done.store(true, Ordering::Release);
                    answer
                },
                || (),
            );
            spin.store(false, Ordering::Release);
            let Some(b) = other.join().expect("run B") else {
                continue;
            };
            if !matches!(&a, Err(Error::Timeout(_))) {
                // B took the lock only after A let go: the trial proves
                // nothing, like one where B got no lock.
                continue;
            }
            held += 1;
            let waited = Instant::now();
            while !ended.load(Ordering::Acquire) {
                assert!(
                    waited.elapsed() < Duration::from_secs(30),
                    "run A's call never ended"
                );
                std::thread::sleep(Duration::from_millis(2));
            }
            let ours = b.metadata().expect("the /state B holds");
            let later = std::sync::Arc::new(slots.take().expect("a second slot"));
            let mut files = port(roots("c"));
            let c = crate::deadline::call(
                Duration::from_millis(300),
                &later,
                move || files.write(&path("/state/c"), b"c".to_vec()),
                || (),
            );
            assert!(
                matches!(&c, Err(Error::Timeout(_))),
                "run C wrote while run B held /state: {c:?}"
            );
            let now = fs::symlink_metadata(&state).expect("/state stays");
            assert_eq!(
                (now.dev(), now.ino()),
                (ours.dev(), ours.ino()),
                "/state is no longer the one B holds"
            );
            drop(b);
            if held == 5 {
                break;
            }
        }
        assert!(
            held > 0,
            "in no trial of 200 did run B hold the lock of a /state that run A made and timed out on: {held} counted"
        );
    }

    #[test]
    fn a_state_that_is_a_link_answers_unavailable_at_once() {
        let (keep, top, state) = plugin_state();
        let real = top.join("plugins/p1/real");
        fs::create_dir_all(&real).expect("the link's target");
        fs::write(real.join("kept"), b"1").expect("a file behind the link");
        std::os::unix::fs::symlink(&real, &state).expect("/state as a link");
        let mut files = port(Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        });
        let start = Instant::now();
        let wrote = files.write(&path("/state/a"), b"1".to_vec());
        assert!(matches!(&wrote, Err(Error::Unavailable(_))), "{wrote:?}");
        let removed = files.remove(&path("/state/kept"));
        assert!(
            matches!(&removed, Err(Error::Unavailable(_))),
            "{removed:?}"
        );
        let took = start.elapsed();
        assert!(took < Duration::from_secs(1), "the calls took {took:?}");
        assert!(!real.join("a").exists(), "the write went through the link");
        assert!(
            real.join("kept").exists(),
            "the remove went through the link"
        );
    }
}
