//! The run directories of the operator: the directories one invocation
//! of a plugin runs between. Each run gets a fresh set under the
//! operator's own var directory, made new and standing at 0700, and they
//! are gone when the invocation returns, on every path it ends by. The
//! cleaning walks the tree by handle from the run's own directory: it
//! follows no link out of it, enters no device, fifo or socket, and
//! stops with a report past its bounds rather than looping. A plugin's
//! kept files stand apart, in their own directory under the operator's
//! var directory, between the runs of that plugin.

use std::io;
use std::os::fd::AsFd;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::{self as rfs, AtFlags, Dir, FileType, Mode, OFlags};

use tehas_plugin_api::grant::Grants;

use crate::deadline;
use crate::files::Roots;

/// The directory of run directories, under the operator's var directory.
const RUNS: &str = "runs";
/// The directory of the plugins' kept files, under the operator's var
/// directory: one directory per plugin, standing between its runs.
const STATE: &str = "state";
/// The run's own writable directory (`/out`).
const OUT: &str = "out";
/// The run's scratch (`/work`).
const WORK: &str = "work";
/// The run's copy of its feeds (`/feed`), made by [`RunDirs::place_feeds`].
const FEED: &str = "feed";
/// The run's given files (`/given`).
const GIVEN: &str = "given";
/// The narrow view core prepared (`/product`), when the run has one.
const VIEW: &str = "view";

/// How deep the cleaning walks below the run's directory: the same 64
/// levels `/state` may hold. Past it the cleaning reports what it could
/// not take and stops descending; it never loops.
const CLEAN_DEPTH_MAX: usize = 64;

/// How many entries the cleaning walks in all. Past it it reports too.
const CLEAN_ENTRIES_MAX: usize = 10_000;

/// How the operator opens its own directories: read only, never a
/// link, never waiting, and the descriptor does not cross an exec.
const DIR_FLAGS: OFlags = OFlags::empty()
    .union(OFlags::RDONLY)
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);

/// One run's directories. The set is made new by [`RunDirs::fresh`] and
/// taken away when the value is dropped, which is when the invocation
/// returns on any path it ends by.
pub struct RunDirs {
    /// Where the set stands: `<op>/runs/<plugin>_<run>`.
    base: PathBuf,
    /// The roots the set answers for, with the feed's copy joined once
    /// [`RunDirs::place_feeds`] has made it.
    roots: Roots,
}

/// Whether `plugin` may name a plugin's directories: letters, digits and
/// dashes, the shape a directory name takes without needing an escape.
fn name_ok(plugin: &str) -> io::Result<()> {
    if plugin.is_empty()
        || !plugin
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a run directory name is letters, digits and dashes only",
        ));
    }
    Ok(())
}

impl RunDirs {
    /// Makes a new set of run directories for plugin `plugin` and run
    /// `run` under the operator's var directory `op`: `out`, `work` and
    /// `given`, and `view` when the run has one, each made at 0700. The
    /// name is taken only once: with a set of that name standing, this
    /// is an error, so a run never starts inside what an earlier one
    /// left. An error means no directory was left behind. The plugin's
    /// kept files are not part of the set: [`plugin_state`] keeps them
    /// between its runs.
    pub fn fresh(op: &Path, plugin: &str, run: u64, view: bool) -> io::Result<RunDirs> {
        name_ok(plugin)?;
        let name = format!("{plugin}_{run}");
        let op_dir = rfs::openat(rfs::CWD, op, DIR_FLAGS, Mode::empty())?;
        match rfs::mkdirat(&op_dir, RUNS, Mode::from_bits_retain(0o700)) {
            Ok(()) => {}
            Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        let runs = rfs::openat(&op_dir, RUNS, DIR_FLAGS, Mode::empty())?;
        // Made new, never again: a standing name is the earlier run's
        // set, and two runs of it are one run's files on another's.
        rfs::mkdirat(&runs, name.as_str(), Mode::from_bits_retain(0o700))?;
        let base_dir = rfs::openat(&runs, name.as_str(), DIR_FLAGS, Mode::empty())?;
        let mut made: Vec<&str> = Vec::new();
        for child in [OUT, WORK, GIVEN].into_iter().chain(view.then_some(VIEW)) {
            let opened = match rfs::mkdirat(&base_dir, child, Mode::from_bits_retain(0o700)) {
                Ok(()) => {
                    made.push(child);
                    Ok(())
                }
                Err(rustix::io::Errno::EXIST) => {
                    // Only this walk makes the name, once; a directory
                    // standing here is not this run's to keep.
                    match rfs::unlinkat(&base_dir, child, AtFlags::REMOVEDIR) {
                        Ok(()) => {
                            made.push(child);
                            rfs::mkdirat(&base_dir, child, Mode::from_bits_retain(0o700))
                        }
                        Err(e) => Err(e),
                    }
                }
                Err(e) => Err(e),
            };
            if let Err(e) = opened {
                // An error means no set is left behind: what this walk
                // made goes again, deepest first of the few it made.
                for name in made.iter().rev() {
                    let _ = rfs::unlinkat(&base_dir, *name, AtFlags::REMOVEDIR);
                }
                let _ = rfs::unlinkat(&runs, name.as_str(), AtFlags::REMOVEDIR);
                return Err(e.into());
            }
        }
        let base = {
            let mut base = op.to_path_buf();
            base.push(RUNS);
            base.push(&name);
            base
        };
        let roots = Roots {
            product: view.then(|| base.join(VIEW)),
            out: base.join(OUT),
            work: Some(base.join(WORK)),
            // The kept files are the plugin's own, not the run's: see
            // [`plugin_state`].
            state: None,
            feed: None,
            live: None,
            given: Some(base.join(GIVEN)),
        };
        Ok(RunDirs { base, roots })
    }

    /// The place one plugin's runs keep files between them:
    /// `<op>/state/<plugin>`, made at 0700 at its first use and never
    /// taken by a run's cleaning. The cap gives one plugin one run at a
    /// time, so its runs take turns at this directory.
    pub fn plugin_state(op: &Path, plugin: &str) -> io::Result<PathBuf> {
        name_ok(plugin)?;
        let op_dir = rfs::openat(rfs::CWD, op, DIR_FLAGS, Mode::empty())?;
        match rfs::mkdirat(&op_dir, STATE, Mode::from_bits_retain(0o700)) {
            Ok(()) => {}
            Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        let state = rfs::openat(&op_dir, STATE, DIR_FLAGS, Mode::empty())?;
        match rfs::mkdirat(&state, plugin, Mode::from_bits_retain(0o700)) {
            Ok(()) => {}
            Err(rustix::io::Errno::EXIST) => {}
            Err(e) => return Err(e.into()),
        }
        Ok(op.join(STATE).join(plugin))
    }

    /// The roots of this set, for the run's `fs` port.
    pub fn roots(&self) -> Roots {
        self.roots.clone()
    }

    /// Where the set stands.
    pub fn path(&self) -> &Path {
        &self.base
    }

    /// Places the run's granted feeds as they stand now, from core's
    /// feed directory `source`, into the set's own feed copy: the same
    /// copy [`Roots::place_feeds`] makes, into a directory of this set,
    /// standing at 0700 like the rest of it.
    pub fn place_feeds(&mut self, source: &Path, grants: &Grants) -> io::Result<()> {
        let into = self.base.join(FEED);
        self.roots.place_feeds(source, &into, grants)?;
        std::fs::set_permissions(&into, std::fs::Permissions::from_mode(0o700))?;
        Ok(())
    }
}

impl Drop for RunDirs {
    fn drop(&mut self) {
        if let Err(e) = clean(&self.base) {
            // The invocation has ended either way; what could not be
            // taken away is reported, and a later cleaning of the
            // operator's var directory has it.
            eprintln!(
                "tehas-operator: the run directories at {:?} were not fully cleaned: {e}",
                self.base
            );
        }
    }
}

/// Takes the set at `base` away: every entry of the run's directory and
/// its subdirectories, walked by handle from the directory itself. A
/// link is unlinked as the link it is and never entered; a directory
/// the owner cannot enter or write is opened, made writable for its
/// owner and then taken with its contents. Past a bound the walk reports
/// what stopped it, never looping.
fn clean(base: &Path) -> io::Result<()> {
    let runs = rfs::openat(
        rfs::CWD,
        base.parent().ok_or(rustix::io::Errno::INVAL)?,
        DIR_FLAGS,
        Mode::empty(),
    )?;
    let Some(name) = base.file_name().map(|n| n.to_os_string()) else {
        return Err(rustix::io::Errno::INVAL.into());
    };
    // The thread that cleans can carry the deadline of a host call that
    // was still in flight when the run ended. A budget already spent at
    // the walk's start is no budget: the walk goes on with its depth and
    // entry bounds, since the set must go. One still ahead bounds it.
    let budget = deadline::until().filter(|until| std::time::Instant::now() < *until);
    match rfs::openat(&runs, &name, DIR_FLAGS, Mode::empty()) {
        Ok(dir) => {
            let mut entries = 0usize;
            let walked = clean_below(&dir, 0, &mut entries, budget);
            // The set goes even after a report: what the walk could
            // not take stands in the way of the directory itself, so
            // the removal below answers the same failure again and the
            // report above holds the reason.
            match rfs::unlinkat(&runs, &name, AtFlags::REMOVEDIR) {
                Ok(()) => walked,
                Err(rustix::io::Errno::NOENT) => walked,
                Err(e) => Err(e.into()),
            }
        }
        // The set is not there: the invocation cleaned nothing because
        // nothing was made.
        Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// One directory of the walk: each entry judged by the opened parent,
/// files and links unlinked, directories made writable, entered by
/// handle and removed after. The bounds are the whole walk's.
fn clean_below<Fd: AsFd>(
    dir: &Fd,
    depth: usize,
    entries: &mut usize,
    budget: Option<std::time::Instant>,
) -> io::Result<()> {
    let mut failed: Option<io::Error> = None;
    if depth > CLEAN_DEPTH_MAX {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the run directories stand deeper than {CLEAN_DEPTH_MAX} levels"),
        ));
    }
    if let Some(deadline) = budget {
        if std::time::Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the cleaning is past its deadline",
            ));
        }
    }
    let read = Dir::read_from(dir).map_err(io::Error::from)?;
    for child in read {
        let Ok(child) = child else {
            failed = failed.or(Some(io::Error::from(rustix::io::Errno::IO)));
            continue;
        };
        let name = child.file_name();
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        *entries += 1;
        if *entries > CLEAN_ENTRIES_MAX {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("the run directories hold over {CLEAN_ENTRIES_MAX} entries"),
            ));
        }
        // The kind is judged on the parent's handle with the link not
        // followed, so the walk enters what stands in the directory
        // and nothing a name leads to.
        let stat = match rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
            Ok(stat) => stat,
            Err(rustix::io::Errno::NOENT) => continue,
            Err(e) => {
                failed = failed.or(Some(e.into()));
                continue;
            }
        };
        if FileType::from_raw_mode(stat.st_mode) != FileType::Directory {
            match rfs::unlinkat(dir, name, AtFlags::empty()) {
                Ok(()) | Err(rustix::io::Errno::NOENT) => {}
                Err(e) => failed = failed.or(Some(e.into())),
            }
            continue;
        }
        // A directory is made writable and enterable for its owner
        // first: a run that left a directory unreadable or shut still
        // means to have it gone, and the owner may always do this much
        // under its own directory.
        // The name was just judged a directory with the link not
        // followed, so the chmod goes to the directory itself. The
        // no-follow flag is not carried: this filesystem answers it
        // with EOPNOTSUPP, and the open below follows no link anyway.
        let _ = rfs::chmodat(dir, name, Mode::from_bits_retain(0o700), AtFlags::empty());
        let child_dir = match rfs::openat(dir, name, DIR_FLAGS, Mode::empty()) {
            Ok(child_dir) => child_dir,
            Err(e) => {
                failed = failed.or(Some(e.into()));
                // A directory that cannot be opened cannot be taken
                // away either; say so and go on with the siblings.
                continue;
            }
        };
        if let Err(e) = clean_below(&child_dir, depth + 1, entries, budget) {
            failed = failed.or(Some(e));
        }
        drop(child_dir);
        match rfs::unlinkat(dir, name, AtFlags::REMOVEDIR) {
            Ok(()) | Err(rustix::io::Errno::NOENT) => {}
            Err(e) => failed = failed.or(Some(e.into())),
        }
    }
    match failed {
        Some(e) => Err(e),
        None => Ok(()),
    }
}
