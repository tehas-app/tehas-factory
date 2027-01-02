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
//!
//! No open under a root follows a link or crosses a mount, at any step
//! or in any race, whether it serves a read, a write, a listing, a
//! stat or the walk that counts `/state` (the cleaning of the run
//! directories lives in `rundirs`, under laws of its own): every open
//! is made by handle from the root's own descriptor, with openat2
//! refusing anything the root does not hold beneath it, no link at
//! any step, no magic link and no mount crossing, and a per part walk
//! with O_NOFOLLOW where the kernel lacks it, every step and the last
//! part judged by mount identity. Every open adds O_NONBLOCK and
//! O_CLOEXEC, so no open of this port ever waits. The read and the
//! stat judge their entry on an `O_PATH` handle that attaches to
//! nothing, the read opening for bytes only what that handle itself
//! says is a regular file; a write judges what its own open found.
//! The count of a `/state` write is the one open that asks only
//! whether the last part stands there, opened read only with
//! O_NONBLOCK: a fifo or a device opens with it, and it judges
//! nothing. A listing judges the kind of its directory and of what it
//! holds on a look that follows no link, so a mount point under a
//! root answers an empty directory: its kind comes from the look, the
//! open of the directory meets the mount and the listing skips it.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::fs::{self as rfs, AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags};

use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{refused, Grants, Live, Name, Root, RunPath};
use tehas_plugin_api::port::Fs;

use tehas_core::lock::Held;

use crate::deadline::{self, FS_CALL};
use crate::{mount_of, stays_on_root};

/// The cap on one file a run writes, 256 MiB, as the fakes cap a write.
/// It is one file's cap only; the total of `/state` is its own bound,
/// and the run's `/out` and `/work` share the one total of
/// [`RUN_TOTAL`].
pub const WRITE_CAP: usize = 256 << 20;

/// The bytes one run's `/out` and `/work` hold in all, together: 1 GiB.
/// The spec's Disk section caps each file a run writes at 256 MiB
/// within a host-call budget of 10 000, which leaves a run free to ask
/// for terabytes; one GiB sits an order of magnitude over a single
/// full file, where a deliberate plugin stays and a runaway one is
/// refused with room left on the operator's disk for its own state and
/// the other runs. A write that would cross it is refused with
/// `too-large` before anything is made; the bytes written before it
/// stand and the run goes on.
pub const RUN_TOTAL: usize = 1 << 30;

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
    /// answers `missing` until core places it. The door's roots come
    /// whole from [`RunDirs::fresh`](crate::rundirs::RunDirs::fresh);
    /// only the laws and the fuzz body stand a lone `/out` this way.
    #[cfg(any(test, feature = "testing", feature = "fuzzing"))]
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
        // The copy is made by handle at both ends: the source is read
        // as one open directory, each feed is judged and read on a
        // handle opened without following a link, and each copy is
        // made new in the opened place, at once readable by all.
        let source = match rfs::openat(rfs::CWD, source, DIR_FLAGS, Mode::empty()) {
            Ok(source) => source,
            Err(rustix::io::Errno::NOENT) => {
                self.feed = Some(into);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let into_dir = rfs::openat(rfs::CWD, &into, DIR_FLAGS, Mode::empty())?;
        let read = Dir::read_from(&source)?;
        for child in read.flatten() {
            if is_dot(child.file_name()) {
                continue;
            }
            let Some(name) = child.file_name().to_str().ok().map(str::to_string) else {
                continue;
            };
            let granted = json_name(&name)
                .is_some_and(|stem| Name::parse(stem).is_ok() && grants.has_feed(stem));
            if !granted {
                continue;
            }
            let open = OFlags::RDONLY
                .union(OFlags::NOFOLLOW)
                .union(OFlags::NONBLOCK)
                .union(OFlags::NOCTTY)
                .union(OFlags::CLOEXEC);
            let Ok(handle) = rfs::openat(&source, child.file_name(), open, Mode::empty()) else {
                continue;
            };
            if !rfs::fstat(&handle)
                .is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile)
            {
                continue;
            }
            let mut bytes = Vec::new();
            fs::File::from(handle).read_to_end(&mut bytes)?;
            let create = OFlags::WRONLY
                .union(OFlags::CREATE)
                .union(OFlags::EXCL)
                .union(OFlags::NOFOLLOW)
                .union(OFlags::NONBLOCK)
                .union(OFlags::CLOEXEC);
            let placed = rfs::openat(
                &into_dir,
                child.file_name(),
                create,
                Mode::from_bits_retain(0o444),
            )?;
            fs::File::from(placed).write_all(&bytes)?;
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
    /// What the run's `/out` and `/work` hold in all, together:
    /// [`RUN_TOTAL`].
    run_total: usize,
    /// The entries `/state` holds in all: [`STATE_ENTRIES_MAX`],
    /// lowered for a law.
    state_entries: usize,
    /// How long a write or remove of `/state` waits for another run's at
    /// most: [`FS_CALL`], lowered for a law. The call's own deadline ends
    /// the wait sooner when it comes first.
    lock_wait: Duration,
    /// The laws' stand-in for a disk that refuses the bytes of a write
    /// after the file already stands: a full one, or one with a quota
    /// spent. Test only, like the other lowered caps.
    #[cfg(test)]
    fail_bytes: bool,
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
            run_total: RUN_TOTAL,
            state_total: STATE_TOTAL,
            state_entries: STATE_ENTRIES_MAX,
            lock_wait: FS_CALL,
            #[cfg(test)]
            fail_bytes: false,
        }
    }

    /// The laws' switch: with it on, every open under a root takes the
    /// walk one part at a time, as it does on a kernel without openat2.
    /// Nothing else turns it, and it is read again at each open, so a
    /// law may set it for one table of cases and let it go after. The
    /// door of an instance has no way to turn it: the walk takes the
    /// fallback only where the kernel lacks openat2.
    #[cfg(any(test, feature = "testing"))]
    pub fn force_fallback_walk(on: bool) {
        FORCE_WALK.store(on, Ordering::Relaxed);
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

    /// The laws' switch: the disk refuses the bytes of a write after its
    /// file stands, as a full disk or a spent quota does. The answer is
    /// the one such a disk gives.
    #[cfg(test)]
    fn with_fail_bytes(mut self, on: bool) -> Files {
        self.fail_bytes = on;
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

    /// What the run's set will hold when the cleaning comes for it:
    /// every entry of the set, files and directories counted together,
    /// judged the way the cleaning judges them. The cleaning enters at
    /// the set's own directory (`/out`'s parent), so its single counter
    /// runs over the set's top level and everything below it; the walk
    /// here starts at that same directory with one counter of its own,
    /// so no write can build a set that stands past the number the
    /// walk admits. The bytes are the run's own: the files under the
    /// writable roots `/out` and `/work`, which share the one total;
    /// what the host placed (feed, given, view) costs entries the
    /// cleaning must walk but no bytes of the run's total. The walk
    /// fails closed like the one that counts `/state`: past a bound or
    /// past the operator's own read the total is unknown, and the
    /// answer is the [`CountFail`] of what could not be counted.
    fn run_dirs_used(&self) -> Result<(usize, usize), CountFail> {
        // The set is the directory `/out` stands in: where the
        // cleaning enters, not `/out` itself.
        let base = self.roots.out.parent().ok_or_else(|| {
            CountFail::Io("the run's /out stands without a set directory".to_string())
        })?;
        let root = match open_root(base, false) {
            Ok(root) => root,
            // A set not made yet holds nothing: the one reading of
            // nothing that is sure.
            Err(rustix::io::Errno::NOENT) => return Ok((0, 0)),
            Err(e) => return Err(CountFail::Io(format!("the run's set: {e}"))),
        };
        // The writable roots by the names they bear under the set: a
        // top-level directory of either name is the run's own to spend
        // bytes in; every other entry of the set only costs the
        // cleaning a step.
        let out_name = self
            .roots
            .out
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let work_name = self
            .roots
            .work
            .as_deref()
            .and_then(|w| w.file_name().map(|n| n.to_string_lossy().into_owned()));
        let mut bytes = 0usize;
        let mut entries = 0usize;
        // Each item: the opened directory, its label, how many levels
        // below the set it stands, and whether the files beneath it
        // are the run's. The depth is judged at the same step the
        // cleaning judges it: entering a directory one level past the
        // cleaning's bound fails the walk, so a set already past it
        // fails closed instead of costing the walk unbounded time.
        let mut stack: Vec<(OwnedFd, String, usize, bool)> =
            vec![(root, String::new(), 0usize, false)];
        while let Some((here, label, depth, run_writes)) = stack.pop() {
            if depth > crate::rundirs::CLEAN_DEPTH_MAX {
                return Err(CountFail::Past(format!(
                    "the run's set stands deeper than the {} levels the cleaning enters",
                    crate::rundirs::CLEAN_DEPTH_MAX
                )));
            }
            let read = Dir::read_from(&here).map_err(|e| CountFail::Io(format!("{label}: {e}")))?;
            for child in read.flatten() {
                if is_dot(child.file_name()) {
                    continue;
                }
                entries += 1;
                if entries > crate::rundirs::CLEAN_ENTRIES_MAX {
                    return Err(CountFail::Past(format!(
                        "the run's set holds over the {} entries the cleaning walks",
                        crate::rundirs::CLEAN_ENTRIES_MAX
                    )));
                }
                let name = child.file_name().to_string_lossy().into_owned();
                let run = if label.is_empty() {
                    name.clone()
                } else {
                    format!("{label}/{name}")
                };
                // The kind and the size are taken by the parent's
                // handle, the link not followed: what counts is what
                // stands in the directory, not what a name leads to.
                let stat = rfs::statat(&here, child.file_name(), AtFlags::SYMLINK_NOFOLLOW)
                    .map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
                match FileType::from_raw_mode(stat.st_mode) {
                    FileType::Directory => {
                        let is_writes = depth == 0
                            && (Some(name.as_str()) == out_name.as_deref()
                                || Some(name.as_str()) == work_name.as_deref());
                        let child = open_part(&here, &name, DIR_FLAGS, Mode::empty())
                            .map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
                        stack.push((child, run, depth + 1, run_writes || is_writes));
                    }
                    FileType::RegularFile if run_writes => {
                        bytes = bytes.saturating_add(stat.st_size as usize);
                    }
                    _ => {}
                }
            }
        }
        Ok((bytes, entries))
    }

    /// The open of the root `path` stands under, and the parts of its
    /// name below it. Ok(None) when the run holds no files under that
    /// root; an Err when the operator's own disk refused the root. With
    /// `make`, a root that is not there yet is made: the root itself
    /// stands in the operator's own tree, and only a write may ask.
    fn below(
        &self,
        path: &RunPath,
        make: bool,
    ) -> rustix::io::Result<Option<(OwnedFd, Vec<String>)>> {
        let (dir, parts) = match path.root() {
            Root::Product(rel) => (self.roots.product.as_deref(), rel.parts().to_vec()),
            Root::Out(rel) => (Some(self.roots.out.as_path()), rel.parts().to_vec()),
            Root::Work(rel) => (self.roots.work.as_deref(), rel.parts().to_vec()),
            Root::State(rel) => (self.roots.state.as_deref(), rel.parts().to_vec()),
            Root::Feed(Some(name)) => (
                self.roots.feed.as_deref(),
                vec![format!("{}.json", name.as_str())],
            ),
            Root::Live(Some(live)) => (
                self.roots.live.as_deref(),
                vec![format!("{}.json", live.word())],
            ),
            Root::Given(Some((issue, rel))) => {
                let mut parts = vec![issue.to_string()];
                parts.extend(rel.parts().iter().cloned());
                (self.roots.given.as_deref(), parts)
            }
            Root::Feed(None) => (self.roots.feed.as_deref(), Vec::new()),
            Root::Live(None) => (self.roots.live.as_deref(), Vec::new()),
            Root::Given(None) => (self.roots.given.as_deref(), Vec::new()),
        };
        let Some(dir) = dir else { return Ok(None) };
        open_root(dir, make).map(|root| Some((root, parts)))
    }

    /// The kind of `path`'s entry under an open root, its own link not
    /// followed. None when it is not there or the disk refused the look.
    fn kind_at(&self, root: &OwnedFd, parts: &[String]) -> Option<Kind> {
        look(root, parts)
            .ok()
            .flatten()
            .map(|stat| kind_of_stat(&stat))
    }

    /// What a read of what its open refused answers: a directory asked
    /// as a file is `refused`, a device, fifo or socket is refused too
    /// (it is never opened for reading), and the rest is `missing`.
    fn read_absent(&self, root: &OwnedFd, parts: &[String], path: &RunPath) -> Error {
        match look(root, parts).ok().flatten() {
            Some(stat) => match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => refused(format!("{path} is a directory")),
                FileType::RegularFile | FileType::Symlink => missing(format!("no file {path}")),
                _ => refused(format!("{path} is no regular file")),
            },
            None => missing(format!("no file {path}")),
        }
    }

    /// The entries under the directory at `parts`, as run paths under
    /// `prefix`: the names a listing answers. `shown` drops the names
    /// the run's roots do not show (the feed's and the live's `.json`
    /// files, the given issues); a link is listed and never entered.
    ///
    /// Iterative, like the walk of `/state`: each directory is read
    /// whole from its open handle before any of its children is
    /// entered, so the listing holds one descriptor at a time, not one
    /// per level. A directory kept for recursion is opened again from
    /// the root handle and follows no link: one swapped in since the
    /// parent was read is listed as what it is and not entered.
    fn entries(
        &self,
        root: &OwnedFd,
        base: &[String],
        prefix: &str,
        recursive: bool,
        shown: &dyn Fn(&str, Kind) -> bool,
        found: &mut BTreeMap<String, Kind>,
    ) {
        let mut stack: Vec<(Vec<String>, String)> = vec![(base.to_vec(), prefix.to_string())];
        while let Some((chain, prefix)) = stack.pop() {
            let Ok(dir) = open_dirs(root, &chain) else {
                continue;
            };
            let Ok(read) = Dir::read_from(&dir) else {
                continue;
            };
            for child in read.flatten() {
                if is_dot(child.file_name()) {
                    continue;
                }
                let Ok(name) = child.file_name().to_str() else {
                    continue;
                };
                let name = name.to_string();
                let kind = match child.file_type() {
                    t if t.is_symlink() => Some(Kind::Other),
                    t if t.is_dir() => Some(Kind::Dir),
                    t if t.is_file() => Some(Kind::File),
                    _ => look_at(&dir, OsStr::new(&name))
                        .ok()
                        .flatten()
                        .map(|stat| kind_of_stat(&stat)),
                };
                let Some(kind) = kind else { continue };
                if !shown(&name, kind) {
                    continue;
                }
                let run = format!("{prefix}/{name}");
                found.insert(run.clone(), kind);
                if recursive && kind == Kind::Dir {
                    let mut deeper = chain.clone();
                    deeper.push(name);
                    stack.push((deeper, run));
                }
            }
        }
    }

    /// The directories a removed `/state` file left empty, taken with
    /// it: each parent strictly below `/state` goes while it is empty,
    /// unlinked by handle from its own opened parent. A parent that
    /// holds something, or that the operator cannot take away, stops the
    /// walk with the file already gone; `/state` and what is above it
    /// are never removed.
    fn prune_empty_parents(&self, path: &RunPath) -> Result<(), Error> {
        let Root::State(rel) = path.root() else {
            return Ok(());
        };
        let Some(state) = self.roots.state.as_deref() else {
            return Ok(());
        };
        if rel.parts().len() <= 1 {
            return Ok(());
        }
        // A root or a parent not on the disk leaves nothing to prune:
        // the walk that cannot reach the file's parents has no empty
        // directory of this file to take.
        let Ok(root) = open_root(state, false) else {
            return Ok(());
        };
        let chain = &rel.parts()[..rel.parts().len() - 1];
        let Ok(opened) = open_chain(&root, chain) else {
            return Ok(());
        };
        for (depth, name) in chain.iter().enumerate().rev() {
            in_time(path)?;
            let at = depth
                .checked_sub(1)
                .map_or(root.as_fd(), |up| opened[up].as_fd());
            if rfs::unlinkat(at, name.as_str(), AtFlags::REMOVEDIR).is_err() {
                break;
            }
        }
        Ok(())
    }

    /// The write of [`Fs::write`] past its pure checks, with the lock of
    /// `/state` held for a `/state` path. Every step is done by handle
    /// under the root: directories are made with mkdirat in a walk that
    /// follows no link, and the file itself is opened relative to its
    /// opened parent, created with O_CREAT and O_EXCL where it is not
    /// there and truncated in place where it is.
    fn write_locked(&self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        let (root, parts) = match self.below(path, true) {
            Ok(Some(placed)) => placed,
            Ok(None) => return Err(missing(format!("no root for {path}"))),
            Err(e) => return Err(unavailable(path)(e.into())),
        };
        let Some((last, parents)) = parts.split_last() else {
            return Err(refused(format!("{path} is a directory")));
        };
        // The `/state` quota of part 1.4, kept per plugin by the one
        // directory its runs keep files in. The write truncates its
        // target in place, so the old copy of the target never stands on
        // the disk beside the new bytes: only a regular file already
        // there is taken off the used total, judged on its open handle.
        //
        // A write may not build a tree the walk of `/state` would later
        // refuse: the entries it would add (the directories it must
        // make, plus a file that is not there yet) hold `/state` to
        // [`STATE_ENTRIES_MAX`]. Both answer before any directory is
        // made, so a refused write leaves nothing behind.
        if matches!(path.root(), Root::State(_)) {
            let dir = self
                .roots
                .state
                .as_deref()
                .expect("a state path has its place");
            // A write that would cross a mount is refused with the
            // answer a read of the same path gives: the open refuses
            // the crossing and the name reads as nothing there.
            let adds = missing_below(&root, parents, last).map_err(|e| match e {
                e if e == rustix::io::Errno::LOOP => refused(format!("{path} is a link")),
                e if e == rustix::io::Errno::XDEV => missing(format!("no file {path}")),
                e => unavailable(path)(e.into()),
            })?;
            // The file already stands: judge its size on the open
            // handle, the same kind of look the write itself takes.
            let mut replaces = 0usize;
            if adds.is_none() {
                let parent = open_dirs(&root, parents).map_err(|e| unavailable(path)(e.into()))?;
                if let Ok((fd, fresh)) = open_write(&parent, last) {
                    if !fresh {
                        if let Ok(stat) = rfs::fstat(&fd) {
                            if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
                                replaces = stat.st_size as usize;
                            }
                        }
                    }
                }
            }
            let (used, entries) =
                dir_bytes(dir, self.state_entries, "/state").map_err(|why| match why {
                    CountFail::Past(why) => Error::TooLarge(format!("{path}: {why}")),
                    CountFail::Io(why) => Error::Unavailable(format!(
                        "{path}: the operator could not count /state: {why}"
                    )),
                })?;
            let used = used.saturating_sub(replaces);
            let adds = adds.unwrap_or(0);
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
        in_time(path)?;
        // A write that fails after making directories takes them away
        // again, deepest first and each only while empty, so a failed
        // write leaves nothing behind. The walk never climbs out of the
        // root, so nothing above it can go with it.
        let (opened, first_made) = match dirs_for_write(&root, parents) {
            Ok(opened) => opened,
            Err(e) if e == rustix::io::Errno::LOOP => {
                return Err(refused(format!("{path} is a link")))
            }
            Err(e) if e == rustix::io::Errno::XDEV => {
                return Err(missing(format!("no file {path}")))
            }
            Err(e) => return Err(unavailable(path)(e.into())),
        };
        let parent = opened.last().map_or(root.as_fd(), |dir| dir.as_fd());
        // Whether this call made the file new. Only a file this call
        // made can go back with a failure of the write: a name that
        // already stood belongs to whoever wrote it, and stands still.
        let mut made_file = false;
        let wrote = in_time(path).and_then(|()| {
            let (fd, fresh) = open_write(&parent, last).map_err(|e| match e {
                e if e == rustix::io::Errno::LOOP => refused(format!("{path} is a link")),
                e if e == rustix::io::Errno::ISDIR => refused(format!("{path} is a directory")),
                e if e == rustix::io::Errno::XDEV => missing(format!("no file {path}")),
                e => unavailable(path)(e.into()),
            })?;
            made_file = fresh;
            if !fresh {
                // The kind of what stands there is judged on this
                // handle, never on an earlier look.
                let kind = rfs::fstat(&fd)
                    .map(|stat| FileType::from_raw_mode(stat.st_mode))
                    .map_err(|e| unavailable(path)(e.into()))?;
                if kind != FileType::RegularFile {
                    let why = if kind == FileType::Directory {
                        format!("{path} is a directory")
                    } else {
                        format!("{path} is no regular file")
                    };
                    return Err(refused(why));
                }
            }
            let mut file = fs::File::from(fd);
            file.set_len(0)
                .and_then(|()| {
                    // The stand-in fires where a full disk would: the
                    // file stands, truncated, and the bytes are refused.
                    #[cfg(test)]
                    if self.fail_bytes {
                        return Err(io::Error::from_raw_os_error(
                            rustix::io::Errno::NOSPC.raw_os_error(),
                        ));
                    }
                    file.write_all(&data)
                })
                .map_err(|e| unavailable(path)(e))
        });
        if let Err(e) = wrote {
            // A write that fails after opening its file new would else
            // leave the empty or half-written file standing while its
            // directories are taken back: the answer is failure, yet the
            // bytes it never wrote count against the `/state` total for
            // good, and enough failed writes fill the entry bound. The
            // name goes by handle from its opened parent, and only when
            // this call made it new under `O_EXCL`, so no other run's
            // file can stand in its place; a file that already stood
            // stays, emptied by the truncation as it is today. It goes
            // before the undo, so the undo's walk finds the directories
            // empty as it does after a remove.
            if made_file {
                let _ = rfs::unlinkat(parent, last, AtFlags::empty());
            }
            undo_made(&root, parents, &opened, first_made);
            return Err(e);
        }
        Ok(())
    }
}

impl Fs for Files {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        let Ok(Some((root, parts))) = self.below(path, false) else {
            return Err(missing(format!("no file {path}")));
        };
        // The judgment is made on an `O_PATH` handle: opening one
        // attaches to nothing, so a fifo whose writer stands blocked in
        // its open stays blocked and a device is never entered. Only
        // what this handle itself says is a regular file is opened
        // again for its bytes.
        let judged = match open_entry(&root, &parts, OFlags::PATH) {
            Ok(handle) => match rfs::fstat(&handle) {
                Ok(stat) => match FileType::from_raw_mode(stat.st_mode) {
                    FileType::RegularFile => Ok((stat.st_dev, stat.st_ino)),
                    FileType::Directory => Err(refused(format!("{path} is a directory"))),
                    // A link is not opened for reading at all: the name
                    // answers as `read_absent` judges it, naming the
                    // link, as the view's law holds it.
                    FileType::Symlink => Err(self.read_absent(&root, &parts, path)),
                    _ => Err(refused(format!("{path} is no regular file"))),
                },
                Err(_) => Err(self.read_absent(&root, &parts, path)),
            },
            Err(_) => Err(self.read_absent(&root, &parts, path)),
        };
        let (dev, ino) = judged?;
        // The bytes come from a second open of the same no-follow walk.
        // What it opens must be the entry that was judged, by device and
        // inode, or the read refuses what was swapped in; the kind is
        // judged on this handle too, and `O_NONBLOCK` again says no
        // open of this port ever waits.
        let entry_flags = OFlags::RDONLY.union(OFlags::NONBLOCK).union(OFlags::NOCTTY);
        let handle = match open_entry(&root, &parts, entry_flags) {
            Ok(handle) => handle,
            Err(_) => return Err(self.read_absent(&root, &parts, path)),
        };
        match rfs::fstat(&handle) {
            Ok(stat)
                if stat.st_dev == dev
                    && stat.st_ino == ino
                    && FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {}
            Ok(_) => return Err(refused(format!("{path} was swapped under the read"))),
            Err(_) => return Err(self.read_absent(&root, &parts, path)),
        }
        // The read budget: at most what the pool holds, plus one byte to
        // learn the read is past it. Past it the call answers `budget`
        // and the bytes are not given; the run goes on.
        let left = self.read.read_left();
        let mut bytes = Vec::new();
        let file = fs::File::from(handle);
        let read = file.take((left + 1) as u64).read_to_end(&mut bytes);
        match read {
            Ok(_) => {}
            // The file went under the open, or the disk refused the
            // read: as `read_absent` judges the name now.
            Err(_) => return Err(self.read_absent(&root, &parts, path)),
        }
        self.read.charge_read(bytes.len())?;
        Ok(bytes)
    }

    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        let Ok(Some((root, parts))) = self.below(path, false) else {
            return Err(missing(format!("no directory {path}")));
        };
        match self.kind_at(&root, &parts) {
            Some(Kind::File) | Some(Kind::Other) => {
                return Err(refused(format!("{path} is not a directory")));
            }
            None => return Err(missing(format!("no directory {path}"))),
            Some(Kind::Dir) => {}
        }
        let mut found = BTreeMap::new();
        self.entries(
            &root,
            &parts,
            path.as_str(),
            recursive,
            &shown(path),
            &mut found,
        );
        Ok(found
            .into_iter()
            .map(|(path, kind)| Entry { path, kind })
            .collect())
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        let Ok(Some((root, parts))) = self.below(path, false) else {
            return Err(missing(format!("no file {path}")));
        };
        // The kind and the size are judged on an `O_PATH` handle, as
        // the read judges its entry: the open adds O_NOFOLLOW to
        // O_PATH, so it attaches to the entry itself and to nothing
        // else. A fifo whose writer stands blocked in its open stays
        // blocked, a device is never entered for reading, and a link
        // at the last part is met by this same open: the handle
        // attaches to the link itself, and its stat gives the kind
        // the fakes name for a link. Where that open refuses, the
        // name is looked up once, with the link not followed, and
        // only a link answers there; anything else is `missing`. A
        // stat never answers what stands across a mount: openat2
        // refuses the last part reached across a mount, and so does
        // the mount check of the walk that stands in for it.
        let judged = match open_entry(&root, &parts, OFlags::PATH) {
            Ok(handle) => rfs::fstat(&handle).ok(),
            Err(_) => match look(&root, &parts) {
                Ok(Some(stat)) if FileType::from_raw_mode(stat.st_mode) == FileType::Symlink => {
                    Some(stat)
                }
                _ => return Err(missing(format!("no file {path}"))),
            },
        };
        let Some(stat) = judged else {
            return Err(missing(format!("no file {path}")));
        };
        let kind = kind_of_stat(&stat);
        let (size, mtime_ms) = if kind == Kind::Dir {
            (0.0, 0.0)
        } else {
            (
                stat.st_size as f64,
                stat.st_mtime as f64 * 1e3 + stat.st_mtime_nsec as f64 / 1e6,
            )
        };
        Ok(FileStat {
            kind,
            size,
            mtime_ms,
        })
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
        // The bounds of the run's own directories, the cleaning's own
        // numbers (src/rundirs.rs, so no write builds a tree the
        // cleaning would refuse to take): the depth below the root, the
        // entries the set would hold when the cleaning walks it from
        // its own directory (one counter, top level included), and the
        // bytes `/out` and `/work` hold together (spec part 1.2, Disk).
        // The walk of `/state` counts its own pair and fails closed the
        // same way. The write
        // truncates its target in place, so the bytes of a file already
        // there are taken off the used total first, judged on a look
        // that follows no link. Past a bound the write is refused with
        // `too-large` before anything is made; the bytes written before
        // it stand and the run goes on.
        if matches!(path.root(), Root::Out(_) | Root::Work(_)) {
            let depth = match path.root() {
                Root::Out(rel) | Root::Work(rel) => rel.parts().len(),
                _ => 0,
            };
            if depth > crate::rundirs::CLEAN_DEPTH_MAX {
                return Err(Error::TooLarge(format!(
                    "{path}: the write is {depth} levels below its root, past the {} levels the cleaning walks",
                    crate::rundirs::CLEAN_DEPTH_MAX
                )));
            }
            // What this write would add to the entry count: the
            // directories it must make, plus a file that is not there
            // yet. A link on the way is met by the write itself and
            // answers as it does today. A mount on the way answers here
            // as a read of the path does: the count below cannot enter
            // it and would say that the host failed. A root not on the
            // disk yet, or one the walk cannot read here, is judged
            // nothing: the write itself opens or makes it and answers
            // as it does today, and a new root holds no tree.
            let mut adds = 0usize;
            let mut replaces = 0usize;
            if let Ok(Some((root, parts))) = self.below(path, false) {
                if let Some((last, parents)) = parts.split_last() {
                    match missing_below(&root, parents, last) {
                        Ok(missing) => adds = missing.unwrap_or(0),
                        Err(rustix::io::Errno::LOOP) => {}
                        Err(rustix::io::Errno::XDEV) => {
                            return Err(missing(format!("no file {path}")))
                        }
                        Err(e) => return Err(unavailable(path)(e.into())),
                    }
                    if let Ok(Some(stat)) = look(&root, &parts) {
                        if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile {
                            replaces = stat.st_size as usize;
                        }
                    }
                }
            }
            let (used, entries) = self.run_dirs_used().map_err(|why| match why {
                CountFail::Past(why) => Error::TooLarge(format!("{path}: {why}")),
                CountFail::Io(why) => Error::Unavailable(format!(
                    "{path}: the operator could not count the run's directories: {why}"
                )),
            })?;
            if entries.saturating_add(adds) > crate::rundirs::CLEAN_ENTRIES_MAX {
                return Err(Error::TooLarge(format!(
                    "{path}: the run's set holds {entries} entries of the {} the cleaning walks from the set's own directory",
                    crate::rundirs::CLEAN_ENTRIES_MAX
                )));
            }
            let used = used.saturating_sub(replaces);
            if used.saturating_add(data.len()) > self.run_total {
                return Err(Error::TooLarge(format!(
                    "{path}: the run's /out and /work hold {used} bytes of the run's total of {} bytes",
                    self.run_total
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
        let Ok(Some((root, parts))) = self.below(path, false) else {
            return Err(missing(format!("no file {path}")));
        };
        // The parent is opened by the walk that follows no link, and
        // the name goes with `unlinkat` in that opened parent: the
        // remove reaches what stands in the directory, and a link at
        // any step of the path stops it rather than leading it out.
        let Some((last, parents)) = parts.split_last() else {
            return Err(refused(format!("{path} is a directory")));
        };
        let Ok(dir) = open_dirs(&root, parents) else {
            return Err(missing(format!("no file {path}")));
        };
        in_time(path)?;
        match rfs::unlinkat(&dir, last, AtFlags::empty()) {
            Ok(()) => {
                // A file of `/state` goes with the directories it was
                // the last to keep: the world has no rmdir, so the
                // empty directories of its path would else stand and
                // be counted against the entry bound for good. A
                // remove of a directory by name stays refused.
                if matches!(path.root(), Root::State(_)) {
                    self.prune_empty_parents(path)?;
                }
                Ok(())
            }
            // A directory is taken away by name nowhere: the answer is
            // the same refusal the fakes give, whatever the name held.
            Err(rustix::io::Errno::ISDIR) => Err(refused(format!("{path} is a directory"))),
            Err(_) => Err(missing(format!("no file {path}"))),
        }
    }

    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        // A root that is not there holds no link either; anything else
        // the disk says about the root is an error to ask the question.
        let (root, parts) = match self.below(path, false) {
            Ok(Some(placed)) => placed,
            Ok(None) => return Ok(false),
            Err(rustix::io::Errno::NOENT) => return Ok(false),
            Err(e) => {
                return Err(Error::Unavailable(format!(
                    "{path}: the operator could not look: {e}"
                )))
            }
        };
        let Some((last, parents)) = parts.split_last() else {
            return Ok(false);
        };
        // The parents open by the walk that follows no link, so a link
        // on the way is what this look could not answer: it is an
        // error to ask what it is, never a quiet no. A parent that is
        // not there holds no link: the name cannot be one either.
        let dir = match open_dirs(&root, parents) {
            Ok(dir) => dir,
            Err(rustix::io::Errno::NOENT) => return Ok(false),
            Err(e) => {
                return Err(Error::Unavailable(format!(
                    "{path}: the operator could not look: {e}"
                )))
            }
        };
        match look_at(&dir, OsStr::new(last)) {
            Ok(Some(stat)) => Ok(FileType::from_raw_mode(stat.st_mode) == FileType::Symlink),
            Ok(None) => Ok(false),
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

/// The laws' switch, read at every open under a root: with it on, the
/// walk goes one part at a time even where openat2 works (see
/// [`Files::force_fallback_walk`]).
static FORCE_WALK: AtomicBool = AtomicBool::new(false);

/// Everything openat2 is asked to refuse: nothing above the given
/// descriptor, no link at any step, no magic link, and no crossing to
/// another device.
fn resolve_all() -> ResolveFlags {
    ResolveFlags::BENEATH
        | ResolveFlags::NO_SYMLINKS
        | ResolveFlags::NO_MAGICLINKS
        | ResolveFlags::NO_XDEV
}

/// How a directory is opened under a root: read only, never a link,
/// never waiting, and the descriptor does not cross an exec.
const DIR_FLAGS: OFlags = OFlags::empty()
    .union(OFlags::RDONLY)
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

/// Opens the directory at `path` (a root of the run, a path the
/// operator itself made) as a descriptor every later open is made from.
/// With `make`, a root not on the disk yet is made whole first: these
/// are the operator's own directories, made once, and the standard
/// library's walk of them stays under a path the operator chose.
fn open_root(path: &Path, make: bool) -> rustix::io::Result<OwnedFd> {
    let open = || rfs::openat(rfs::CWD, path, DIR_FLAGS, Mode::empty());
    let fd = match open() {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) if make => {
            fs::create_dir_all(path).map_err(|e| {
                rustix::io::Errno::from_io_error(&e).unwrap_or(rustix::io::Errno::IO)
            })?;
            open()?
        }
        Err(e) => return Err(e),
    };
    if rfs::fstat(&fd)
        .is_ok_and(|stat| FileType::from_raw_mode(stat.st_mode) == FileType::Directory)
    {
        Ok(fd)
    } else {
        Err(rustix::io::Errno::NOTDIR)
    }
}

/// Opens the directory at `parts` under the open `root`, following no
/// link and crossing no mount at any step: openat2 with the whole path
/// where the kernel has it, else the walk one part at a time, every
/// part by the rule of [`open_part`]. The empty chain is the root
/// itself.
fn open_dirs<Fd: AsFd>(root: &Fd, parts: &[String]) -> rustix::io::Result<OwnedFd> {
    if parts.is_empty() {
        return rfs::openat(root, ".", DIR_FLAGS, Mode::empty());
    }
    if !FORCE_WALK.load(Ordering::Relaxed) {
        match rfs::openat2(
            root,
            parts.join("/"),
            DIR_FLAGS,
            Mode::empty(),
            resolve_all(),
        ) {
            Ok(fd) => return Ok(fd),
            // The kernel lacks openat2, or a policy refuses it: the
            // walk below refuses the same things one part at a time.
            Err(rustix::io::Errno::NOSYS) | Err(rustix::io::Errno::PERM) => {}
            Err(e) => return Err(e),
        }
    }
    let mut here = rfs::openat(root, ".", DIR_FLAGS, Mode::empty())?;
    for part in parts {
        here = open_part(&here, part.as_str(), DIR_FLAGS, Mode::empty())?;
    }
    Ok(here)
}

/// Opens the entry named `name` under the open `dir`, read or written:
/// where the kernel has openat2 the open goes through it with
/// [`resolve_all`], and under the forced walk, or where the kernel
/// lacks openat2 or a policy refuses it, the plain `openat` stands in
/// and the opened entry is judged by mount identity against the
/// directory it was opened from. The walk has itself kept that
/// directory on the root's own mount, so the same rule answers for
/// every step from the root down. One open of one part serves every
/// call of this port: no write opens by a path, and no read of the
/// same name meets a weaker rule.
fn open_part<Fd: AsFd>(
    dir: &Fd,
    name: &str,
    flags: OFlags,
    mode: Mode,
) -> rustix::io::Result<OwnedFd> {
    if !FORCE_WALK.load(Ordering::Relaxed) {
        match rfs::openat2(dir, name, flags, mode, resolve_all()) {
            Ok(fd) => return Ok(fd),
            Err(rustix::io::Errno::NOSYS) | Err(rustix::io::Errno::PERM) => {}
            Err(e) => return Err(e),
        }
    }
    let opened = rfs::openat(dir, name, flags, mode)?;
    stays_on_root(&mount_of(dir)?, &mount_of(&opened)?)?;
    Ok(opened)
}

/// The chain of directories from the root down to `parts`, each opened
/// under the root: a caller that walks the chain upward (the prune of a
/// removed file's parents) takes its descriptors from here and opens
/// nothing by name.
fn open_chain<Fd: AsFd>(root: &Fd, parts: &[String]) -> rustix::io::Result<Vec<OwnedFd>> {
    let mut opened = Vec::with_capacity(parts.len());
    for depth in 1..=parts.len() {
        opened.push(open_dirs(root, &parts[..depth])?);
    }
    Ok(opened)
}

/// Opens the entry at `parts` under the open `root` with `flags`: every
/// parent by the walk that follows no link, and the last part opened
/// relative to its opened parent, never by a path the parent could have
/// swapped under the caller.
fn open_entry<Fd: AsFd>(root: &Fd, parts: &[String], flags: OFlags) -> rustix::io::Result<OwnedFd> {
    let Some((last, parents)) = parts.split_last() else {
        return open_dirs(root, parts);
    };
    let parent = open_dirs(root, parents)?;
    let flags = flags.union(OFlags::NOFOLLOW).union(OFlags::CLOEXEC);
    // The last part is opened by the rule that opens every step: an
    // entry reached across a mount is what openat2 with NO_XDEV
    // refuses, so the open that stands in for it must refuse it too.
    open_part(&parent, last.as_str(), flags, Mode::empty())
}

/// What stands at `parts` under the open `root`, its own link not
/// followed, as the `stat` of it: None for what is not there. A look
/// for a report only; no open trusts it for a kind.
fn look<Fd: AsFd>(root: &Fd, parts: &[String]) -> rustix::io::Result<Option<rfs::Stat>> {
    let Some((last, parents)) = parts.split_last() else {
        let here = open_dirs(root, parts)?;
        return rfs::fstat(&here).map(Some);
    };
    let parent = open_dirs(root, parents)?;
    look_at(&parent, OsStr::new(last))
}

/// What stands at `name` in the open `dir`, its link not followed.
fn look_at<Fd: AsFd>(dir: &Fd, name: &OsStr) -> rustix::io::Result<Option<rfs::Stat>> {
    match rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(stat)),
        Err(rustix::io::Errno::NOENT) => Ok(None),
        Err(e) => Err(e),
    }
}

/// The kind of an entry from a `stat` that did not follow its link, as
/// the answers name kinds: a link is `other`, as the fakes hold it.
fn kind_of_stat(stat: &rfs::Stat) -> Kind {
    match FileType::from_raw_mode(stat.st_mode) {
        FileType::Directory => Kind::Dir,
        FileType::RegularFile => Kind::File,
        _ => Kind::Other,
    }
}

/// Opens the file at `last` in the open `parent` for the write, by the
/// same open as the read's last part: the handle it writes through is
/// the handle the write judges, created with `O_CREAT` and `O_EXCL`
/// where nothing stands and taken as it stands where something does.
/// The second field says whether this write made the file new.
fn open_write<Fd: AsFd>(parent: &Fd, last: &str) -> rustix::io::Result<(OwnedFd, bool)> {
    let plain = OFlags::WRONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);
    for _ in 0..2 {
        match open_part(parent, last, plain, Mode::empty()) {
            Ok(fd) => return Ok((fd, false)),
            Err(rustix::io::Errno::NOENT) => {
                let create = plain.union(OFlags::CREATE).union(OFlags::EXCL);
                match open_part(parent, last, create, Mode::from_bits_retain(0o666)) {
                    Ok(fd) => return Ok((fd, true)),
                    // Something stood there after all: take it as it
                    // stands, the way the first open would have.
                    Err(rustix::io::Errno::EXIST) => continue,
                    Err(e) => return Err(e),
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(rustix::io::Errno::EXIST)
}

/// Opens each directory of `parts` under the open `root`, making the
/// ones that are not there with `mkdirat` in the opened parent, and
/// returns the handles with the depth of the first directory this walk
/// made (the chain length with none). A failure inside the walk takes
/// the made directories away again, deepest first, so a walk that fails
/// leaves nothing behind; none of them is ever entered through a link.
fn dirs_for_write<Fd: AsFd>(
    root: &Fd,
    parts: &[String],
) -> rustix::io::Result<(Vec<OwnedFd>, usize)> {
    let mut opened: Vec<OwnedFd> = Vec::with_capacity(parts.len());
    // The first of the directories this walk made; with none, the
    // length of the chain.
    let mut first_made = parts.len();
    for (depth, part) in parts.iter().enumerate() {
        let at = opened
            .last()
            .map_or_else(|| root.as_fd(), |dir| dir.as_fd());
        // Each part opens by [`open_part`], the write's own step of the
        // walk that follows no link and crosses no mount: a part that
        // stands on another mount is refused before it is entered, as
        // the read refuses it.
        let opened_here = match open_part(&at, part.as_str(), DIR_FLAGS, Mode::empty()) {
            Ok(fd) => fd,
            Err(rustix::io::Errno::NOENT) => {
                let mut made_here = false;
                match rfs::mkdirat(at, part.as_str(), Mode::from_bits_retain(0o755)) {
                    Ok(()) => {
                        made_here = true;
                        first_made = first_made.min(depth);
                    }
                    Err(rustix::io::Errno::EXIST) => {}
                    Err(e) => {
                        undo_made(root, parts, &opened, first_made);
                        return Err(e);
                    }
                }
                match open_part(&at, part.as_str(), DIR_FLAGS, Mode::empty()) {
                    Ok(fd) => fd,
                    Err(e) => {
                        // The name this step made is not in `opened` yet.
                        if made_here {
                            let _ = rfs::unlinkat(at, part.as_str(), AtFlags::REMOVEDIR);
                        }
                        undo_made(root, parts, &opened, first_made);
                        return Err(e);
                    }
                }
            }
            Err(e) => {
                undo_made(root, parts, &opened, first_made);
                return Err(e);
            }
        };
        opened.push(opened_here);
    }
    Ok((opened, first_made))
}

/// Takes away the directories `dirs_for_write` made, deepest first,
/// each only while empty: a directory another run is filling stays, and
/// the walk above it stops with it.
fn undo_made<Fd: AsFd>(root: &Fd, parts: &[String], opened: &[OwnedFd], first_made: usize) {
    for depth in (first_made..opened.len()).rev() {
        let at = depth
            .checked_sub(1)
            .map_or_else(|| root.as_fd(), |up| opened[up].as_fd());
        let Some(name) = parts.get(depth) else { break };
        if rfs::unlinkat(at, name.as_str(), AtFlags::REMOVEDIR).is_err() {
            break;
        }
    }
}

/// How many entries below the open `root` a write of `last` in `parents`
/// would add: the directories not there yet and the file itself, or
/// None when the file already stands. The walk opens one part at a time
/// by [`open_part`], so a link on the way answers `ELOOP` and a part
/// standing on another mount answers `EXDEV` here, as they do at the
/// write itself, before anything is made: the count never enters a
/// directory the write itself would refuse.
fn missing_below<Fd: AsFd>(
    root: &Fd,
    parents: &[String],
    last: &str,
) -> rustix::io::Result<Option<usize>> {
    let mut here = open_dirs(root, &[])?;
    for (depth, part) in parents.iter().enumerate() {
        match open_part(&here, part.as_str(), DIR_FLAGS, Mode::empty()) {
            Ok(next) => here = next,
            Err(rustix::io::Errno::NOENT) => {
                // This directory and every one below it, plus the file.
                return Ok(Some(parents.len() - depth + 1));
            }
            Err(e) => return Err(e),
        }
    }
    let file = OFlags::RDONLY
        .union(OFlags::NOFOLLOW)
        .union(OFlags::NONBLOCK)
        .union(OFlags::CLOEXEC);
    match open_part(&here, last, file, Mode::empty()) {
        Ok(_) => Ok(None),
        Err(rustix::io::Errno::NOENT) => Ok(Some(1)),
        Err(e) => Err(e),
    }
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

/// The bytes and the entries a directory holds, all the way down, files
/// and directories counted together, named under `label` (the `/state`
/// one, or one of the run's own roots). The walk is
/// iterative: each directory is read whole before any of its children
/// is entered, so it holds no descriptor while it descends. It fails
/// closed: an entry it cannot read, a tree deeper than
/// [`STATE_DEPTH_MAX`] or more than `entries_max` entries make the
/// total unknown, and the answer then is the [`CountFail`] of what
/// could not be counted, never a smaller number. Names are given as
/// paths under `label`: the operator's absolute directory is none of
/// the plugin's business. A directory not made yet holds nothing,
/// which is the one reading of nothing that is sure.
fn dir_bytes(dir: &Path, entries_max: usize, label: &str) -> Result<(usize, usize), CountFail> {
    let root = match open_root(dir, false) {
        Ok(root) => root,
        Err(rustix::io::Errno::NOENT) => return Ok((0, 0)),
        Err(e) => return Err(CountFail::Io(format!("{label}: {e}"))),
    };
    let mut total = 0usize;
    let mut entries = 0usize;
    let mut stack: Vec<(OwnedFd, String, usize)> = vec![(root, label.to_string(), 0usize)];
    while let Some((here, run, depth)) = stack.pop() {
        if depth > STATE_DEPTH_MAX {
            return Err(CountFail::Past(format!(
                "{run} is deeper than the {} levels the walk enters",
                STATE_DEPTH_MAX
            )));
        }
        let read = Dir::read_from(&here).map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
        for child in read.flatten() {
            if is_dot(child.file_name()) {
                continue;
            }
            let name = child.file_name().to_string_lossy();
            entries += 1;
            if entries > entries_max {
                return Err(CountFail::Past(format!(
                    "{label} holds over {entries_max} entries"
                )));
            }
            let run = format!("{run}/{name}");
            // The kind and the size are taken by the parent's handle,
            // the link not followed: what counts is what stands in the
            // directory, not what a name leads to.
            let stat = rfs::statat(&here, child.file_name(), AtFlags::SYMLINK_NOFOLLOW)
                .map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
            match FileType::from_raw_mode(stat.st_mode) {
                FileType::Directory => {
                    // Entered by the open that follows no link and
                    // crosses no mount: a directory swapped for a link
                    // since the parent was read fails the walk, and a
                    // directory mounted under `/state` fails it too,
                    // rather than counting or entering what stands on
                    // another mount.
                    let child = open_part(&here, &name, DIR_FLAGS, Mode::empty())
                        .map_err(|e| CountFail::Io(format!("{run}: {e}")))?;
                    stack.push((child, run, depth + 1));
                }
                FileType::RegularFile => total = total.saturating_add(stat.st_size as usize),
                _ => {}
            }
        }
    }
    Ok((total, entries))
}

/// Whether a raw directory entry is the walking name of a directory
/// itself or its parent: the raw reader of `rustix` hands both out, the
/// way `getdents` does, and no listing, count or clean walks them.
fn is_dot(name: &rustix::ffi::CStr) -> bool {
    name.to_bytes() == b"." || name.to_bytes() == b".."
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
    use std::os::unix::fs::PermissionsExt;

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
        // so a few stand open at a time. The law counts only what the
        // listing itself can hold: a descriptor stands in the number
        // when the `/proc/self/fd` link leads into this test's own
        // directory. The rest of the process belongs to the tests
        // running beside this one, whose sockets and files are no
        // answer to this question and used to make it fail on their
        // account.
        let keep = tempfile::tempdir().expect("a place for the run");
        let root = keep
            .path()
            .canonicalize()
            .expect("the run's place is there");
        let out = root.join("once/out");
        fs::create_dir_all(&out).expect("the run's out");
        let mut chain = out.clone();
        for _ in 0..1500 {
            chain.push("a");
        }
        fs::create_dir_all(&chain).expect("the deep chain");
        fs::write(chain.join("bottom"), b"deep").expect("a file at the bottom");
        let mut files = port(Roots::new(out));
        let own = root.clone();
        let base = own_descriptors(&own);
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (s, p, o) = (
            std::sync::Arc::clone(&stop),
            std::sync::Arc::clone(&peak),
            own.clone(),
        );
        let poller = std::thread::spawn(move || {
            while !s.load(std::sync::atomic::Ordering::Relaxed) {
                p.fetch_max(own_descriptors(&o), std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_micros(50));
            }
        });
        let entries = files
            .list(&path("/out"), true)
            .expect("the deep tree lists");
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        poller.join().expect("the poller ends");
        // Taken down from the bottom, one level at a time: `TempDir` holds
        // a descriptor per level, and under a limit of 1024 it stops part
        // way and says nothing.
        fs::remove_file(chain.join("bottom"))
            .unwrap_or_else(|why| panic!("the file at the bottom of the chain stays: {why}"));
        for level in (1..=1500).rev() {
            fs::remove_dir(&chain)
                .unwrap_or_else(|why| panic!("level {level} of the deep chain stays: {why}"));
            chain.pop();
        }
        assert_eq!(entries.len(), 1501, "the deep tree did not list whole");
        let held = peak
            .load(std::sync::atomic::Ordering::Relaxed)
            .saturating_sub(base);
        assert!(
            held <= 64,
            "the listing held {held} descriptors of its own folder at once"
        );
    }

    /// The descriptors of the process whose `/proc/self/fd` link leads
    /// into `under`: what one law's own directory holds, and nothing
    /// of the sockets and files the tests beside it stand open. The
    /// reader's own descriptor of `/proc/self/fd` leads to
    /// `/proc/self/fd` and never into `under`, so counting says nothing
    /// about the counter.
    fn own_descriptors(under: &Path) -> usize {
        fs::read_dir("/proc/self/fd")
            .map(|read| {
                read.flatten()
                    .filter(|entry| {
                        fs::read_link(entry.path()).is_ok_and(|target| target.starts_with(under))
                    })
                    .count()
            })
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
        files.prune_empty_parents(&file).expect("in time");
        files
            .prune_empty_parents(&path("/state/a/b/c"))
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
            matches!(dir_bytes(&state, 4, "/state"), Ok((1, 1))),
            "failed writes raised the entry count"
        );
        files
            .write(&path("/state/a/b/c"), b"1".to_vec())
            .expect("the entries the failed writes did not keep are free");
    }

    #[test]
    fn a_state_write_the_disk_refuses_after_the_file_stands_leaves_no_file() {
        // The bounds answer before a write makes anything, and a write
        // that fails after making its directories takes them back. A
        // disk that refused the bytes after the file stood once left
        // the file itself: the answer was failure, yet the empty husk
        // stood in `/state` and counted against the totals for good.
        let (keep, _top, state) = plugin_state();
        fs::create_dir_all(&state).expect("the state");
        let roots = Roots {
            state: Some(state.clone()),
            ..Roots::new(keep.path().join("once/out"))
        };
        let refused = port(roots.clone())
            .with_fail_bytes(true)
            .write(&path("/state/g/k1"), b"1".to_vec());
        assert!(
            matches!(refused, Err(Error::Unavailable(_))),
            "a disk that refuses its bytes was answered {refused:?}"
        );
        assert_eq!(
            tree(&state),
            Vec::<String>::new(),
            "the refused write left its file or its directories"
        );
        // What stood before the write stands still, truncated as a cut
        // write leaves it today: only the file this call made new goes
        // back with the failure.
        port(roots.clone())
            .write(&path("/state/r/old"), b"old".to_vec())
            .expect("a first write");
        let rewrote = port(roots.clone())
            .with_fail_bytes(true)
            .write(&path("/state/r/old"), b"new".to_vec());
        assert!(
            matches!(rewrote, Err(Error::Unavailable(_))),
            "a refused rewrite was answered {rewrote:?}"
        );
        assert!(
            state.join("r/old").exists(),
            "a refused rewrite took a file that stood before it"
        );
        // The refusal wedges nothing: the state takes writes after it.
        port(roots)
            .write(&path("/state/after/f"), b"1".to_vec())
            .expect("a later write");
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
            matches!(dir_bytes(&state, 4, "/state"), Ok((0, 0))),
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
                            // A remove answers `timeout` while another
                            // run holds `/state` past the call's wait,
                            // and the file then stands: the test may
                            // not read the folder before the removal it
                            // asked for has landed. Ask again until the
                            // answer is not a timeout, and sleep none
                            // of it: what it waits for is the file gone,
                            // never a length of time. `missing` after a
                            // timeout is the same truth: a remove takes
                            // the file before it prunes, so one cut
                            // short can leave the name gone and the
                            // answer still timeout. Any other answer on
                            // the run's own fresh file is a fault.
                            let mut removed = files.remove(&path(&good));
                            while matches!(removed, Err(Error::Timeout(_))) {
                                removed = files.remove(&path(&good));
                            }
                            assert!(
                                removed.is_ok() || matches!(removed, Err(Error::Missing(_))),
                                "the remove of {good} answered {removed:?}"
                            );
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
