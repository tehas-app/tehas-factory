//! The run directories of the operator: the directories one invocation
//! of a plugin runs between. Each run gets a fresh set under the
//! operator's own var directory, made new and standing at 0700, and
//! they are gone when the invocation returns, on every path it ends
//! by, save that a mount found under the run is left standing with the
//! run's set and the cleaning reports it. The cleaning walks the tree
//! by handle from the run's own directory: it opens and unlinks
//! nothing a link leads to (the one chmod made by a name the step has
//! not opened states its own residual where it stands), enters no
//! directory that stands on another mount (a mount point and what it
//! holds stay where they are, and the refusal is an error of the
//! cleaning; only the root of a mounted directory its owner cannot
//! read is made 0700 on the other mount before the refusal, and what
//! it holds is untouched), enters no device, fifo or socket, and stops
//! with a report past its bounds rather than looping. A plugin's kept
//! files stand apart, in their own directory under the operator's var
//! directory, between the runs of that plugin.

use std::ffi::CStr;
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use rustix::fs::{self as rfs, AtFlags, Dir, FileType, Mode, OFlags};

use tehas_core::plugin::repo_spelling;
use tehas_core::sum::sha256_hex;
use tehas_plugin_api::grant::Grants;

use crate::deadline;
use crate::files::Roots;
use crate::{mount_of, stays_on_root};

/// The directory of run directories, under the operator's var directory.
const RUNS: &str = "runs";
/// The directory of the plugins' kept files, under the operator's var
/// directory: one directory per plugin of one repository, standing between
/// its runs, its name [`state_name`].
const STATE: &str = "state";
/// Where kept files go while [`RunDirs::forget_state`] deletes them. No run
/// is given a folder of it, so files half deleted are never read again.
pub(crate) const FORGOTTEN: &str = "forgotten";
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
/// not take and stops descending; it never loops. The `fs` port writes
/// by this bound too, so no write builds a tree the cleaning would
/// refuse to take.
pub const CLEAN_DEPTH_MAX: usize = 64;

/// How many entries the cleaning walks in all. Past it it reports too.
/// The `fs` port writes by this bound too, so no write builds a set the
/// cleaning would refuse to walk.
pub const CLEAN_ENTRIES_MAX: usize = 10_000;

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
/// returns on any path it ends by, save that a mount found under the
/// run is left standing with the set and the cleaning reports it.
pub struct RunDirs {
    /// Where the set stands: `<op>/runs/<plugin>_<run>`.
    base: PathBuf,
    /// The roots the set answers for, with the feed's copy joined once
    /// [`RunDirs::place_feeds`] has made it.
    roots: Roots,
}

/// Whether `plugin` may name a plugin's directories: lowercase letters,
/// digits and dashes, the shape a directory name takes without needing an
/// escape.
fn name_ok(plugin: &str) -> io::Result<()> {
    if plugin.is_empty()
        || !plugin
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a run directory name is lowercase letters, digits and dashes only",
        ));
    }
    Ok(())
}

/// The name of the folder that the plugin `plugin` of the repository `repo`
/// keeps its files in: the plugin's name, `_`, and the sha256 of the
/// address's one spelling ([`repo_spelling`]) in lowercase hex.
///
/// Nothing of the address itself is in the name, so no `/`, no `..` and no
/// letter case of it can lead elsewhere. A plugin's name holds no `_` and
/// the digest has one length, so two pairs never make one name.
fn state_name(plugin: &str, repo: &str) -> io::Result<String> {
    name_ok(plugin)?;
    let repo = repo_spelling(repo).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "the plugin's repository has no address the settings take",
        )
    })?;
    Ok(format!("{plugin}_{}", sha256_hex(repo.as_bytes())))
}

/// The directory `name` of the open `dir`, made at 0700 when it is not
/// there. A link in its place is an error.
fn made_dir<Fd: AsFd>(dir: &Fd, name: &str) -> io::Result<OwnedFd> {
    match rfs::mkdirat(dir, name, Mode::from_bits_retain(0o700)) {
        Ok(()) | Err(rustix::io::Errno::EXIST) => {}
        Err(e) => return Err(e.into()),
    }
    Ok(rfs::openat(dir, name, DIR_FLAGS, Mode::empty())?)
}

impl RunDirs {
    /// Makes a new set of run directories for plugin `plugin` and run
    /// `run` under the operator's var directory `op`: `out`, `work` and
    /// `given`, and `view` when the run has one, each made at 0700. The
    /// name is taken only once: with a set of that name standing, this
    /// is an error, so a run never starts inside what an earlier one
    /// left. An error means no directory was left behind. The plugin's
    /// kept files are not part of the set: [`Self::plugin_state`] keeps
    /// them between its runs.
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

    /// The place the runs of one plugin of one repository keep files
    /// between them: `<op>/state/`[`state_name`], made at 0700 at its first
    /// use and never taken by a run's cleaning. The cap gives one plugin
    /// one run at a time, so its runs take turns at this directory. A link
    /// in its place is an error, and the run does not start.
    ///
    /// Operators of builds before this one named the folder by the plugin
    /// alone. No release carried one. Such a folder is not read, moved or
    /// deleted: whose it was is not written anywhere.
    pub fn plugin_state(op: &Path, plugin: &str, repo: &str) -> io::Result<PathBuf> {
        let name = state_name(plugin, repo)?;
        let op_dir = rfs::openat(rfs::CWD, op, DIR_FLAGS, Mode::empty())?;
        made_dir(&made_dir(&op_dir, STATE)?, &name)?;
        Ok(op.join(STATE).join(name))
    }

    /// Deletes what the plugin `plugin` of the repository `repo` kept, and
    /// nothing else. Ok: nothing of it is left, also where there was
    /// nothing. The caller sees to it that no run of the plugin is going.
    ///
    /// The folder is first moved to [`FORGOTTEN`] in one step, so a stop
    /// halfway leaves no run a part of the files. What an earlier stop left
    /// there goes too: with this call, or at the operator's next start. A
    /// link in the folder's place goes as the link it is.
    pub fn forget_state(op: &Path, plugin: &str, repo: &str) -> io::Result<()> {
        let name = state_name(plugin, repo)?;
        let op_dir = rfs::openat(rfs::CWD, op, DIR_FLAGS, Mode::empty())?;
        let state = match rfs::openat(&op_dir, STATE, DIR_FLAGS, Mode::empty()) {
            Ok(state) => Some(state),
            Err(rustix::io::Errno::NOENT) => None,
            Err(e) => return Err(e.into()),
        };
        let forgotten = made_dir(&op_dir, FORGOTTEN)?;
        let at = op.join(FORGOTTEN).join(&name);
        // The name is free before the folder moves onto it.
        take(&forgotten, &at, &name)?;
        if let Some(state) = state {
            match rfs::renameat(&state, name.as_str(), &forgotten, name.as_str()) {
                Ok(()) => {}
                Err(rustix::io::Errno::NOENT) => return Ok(()),
                Err(e) => return Err(e.into()),
            }
            // "It is gone" has to hold after a power cut as well.
            rfs::fsync(&state)?;
            take(&forgotten, &at, &name)?;
            rfs::fsync(&forgotten)?;
        }
        Ok(())
    }

    /// The roots of this set, for the run's `fs` port.
    pub fn roots(&self) -> Roots {
        self.roots.clone()
    }

    /// Where the set stands: the number a law reads to watch the place
    /// the door is about to clean.
    #[cfg(any(test, feature = "testing"))]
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

/// Takes away the run sets left standing under the operator's runs
/// directory `runs` by a run that was killed or crashed before its own
/// cleaning: each set goes by the same walk the drop of a run takes its
/// own with. A set the walk cannot take is handed to `report` where it
/// stands, as the cleaning reports what it could not take: one set
/// never stops the sweep, and a door starts over sets it cannot take.
/// The names the sets stood under are free again for the runs of that
/// plugin, whose counter starts again with the door. Returns how many
/// sets went away; a `runs` directory not there holds no set and says
/// nothing.
pub fn sweep_stale_sets(runs: &Path, report: &mut dyn FnMut(String)) -> usize {
    let dir = match rfs::openat(rfs::CWD, runs, DIR_FLAGS, Mode::empty()) {
        Ok(dir) => dir,
        // No runs directory: no run has ever stood there, and there is
        // nothing to sweep or to say.
        Err(rustix::io::Errno::NOENT) => return 0,
        Err(e) => {
            report(format!("the operator's sweep could not open {runs:?}: {e}"));
            return 0;
        }
    };
    let read = match Dir::read_from(&dir) {
        Ok(read) => read,
        Err(e) => {
            report(format!("the operator's sweep could not read {runs:?}: {e}"));
            return 0;
        }
    };
    let mut names: Vec<std::ffi::OsString> = Vec::new();
    for child in read.flatten() {
        let name = child.file_name();
        if name.to_bytes() == b"." || name.to_bytes() == b".." {
            continue;
        }
        names.push(
            <std::ffi::OsString as std::os::unix::ffi::OsStringExt>::from_vec(
                name.to_bytes().to_vec(),
            ),
        );
    }
    // Oldest name first, so the sets of a long crash go in the order a
    // person would read them in the report.
    names.sort();
    let mut taken = 0usize;
    for name in &names {
        match clean(&runs.join(name)) {
            Ok(()) => taken += 1,
            Err(e) => report(format!("the operator's sweep could not take {name:?}: {e}")),
        }
    }
    taken
}

/// Takes `name` out of the open directory `dir`, `at` being its path: a
/// directory with all it holds, anything else as the entry it is.
fn take<Fd: AsFd>(dir: &Fd, at: &Path, name: &str) -> io::Result<()> {
    match rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::Directory => clean(at),
        Ok(_) => Ok(rfs::unlinkat(dir, name, AtFlags::empty())?),
        Err(rustix::io::Errno::NOENT) => Ok(()),
        Err(e) => Err(e.into()),
    }
}

/// Takes the set at `base` away: every entry of the run's directory and
/// its subdirectories, walked by handle from the directory itself. A
/// link is unlinked as the link it is and never entered; a directory
/// the owner cannot enter or write is opened, made writable for its
/// owner and then taken with its contents. Past a bound the walk reports
/// what stopped it, never looping.
pub(crate) fn clean(base: &Path) -> io::Result<()> {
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

/// The step of the cleaning that runs after the look said directory:
/// the entry is opened beneath the parent's handle with the link not
/// followed and judged by mount identity, so the walk enters its own
/// mount only: a directory mounted under the run stands where it was
/// made and what it holds is untouched, and the refusal is reported as
/// an error of the cleaning; the one thing this step can still reach
/// on the other mount is the mode of a mounted directory whose root
/// its owner cannot read, which the by-name chmod of the branch below
/// makes 0700 before the refusal. The opened descriptor is made
/// writable for its owner by `fchmod`, so the walk reaches it by
/// handle alone. A run that left a directory unreadable or shut still
/// means to have it gone, and the owner may always make it writable
/// under its own directory; a directory the owner cannot read at all
/// is made writable by a chmod that goes by name, whose residual the
/// branch states. An entry swapped for a link between the look and
/// here is met at the open, which follows nothing: it answers `ELOOP`
/// or `ENOTDIR`, and the caller takes the entry as the non directory
/// it is.
fn open_writable_dir<Fd: AsFd>(dir: &Fd, name: &CStr) -> io::Result<OwnedFd> {
    let opened = match rfs::openat(dir, name, DIR_FLAGS, Mode::empty()) {
        Ok(opened) => opened,
        Err(rustix::io::Errno::ACCESS) => {
            // A directory the owner cannot read at all opens only
            // after a chmod that goes by name. The look again, with
            // the link not followed, says it still is a directory;
            // the open that follows the chmod answers `ENOTDIR` or
            // `ELOOP` for a name swapped in since, and the caller
            // takes the entry as the non directory it is and never
            // follows it. The chmod with the link not followed is
            // asked first, but rustix's linux_raw backend (1.1.6)
            // refuses it itself as `OPNOTSUPP`, the value `ENOTSUP`
            // shares on Linux, without the request ever reaching the
            // kernel, so the chmod goes by name on every kernel. The
            // residual is plain and holds on every kernel: for a
            // directory its owner cannot read, a name swapped for a
            // link between the look and the chmod has the link's
            // target made 0700. Only the operator's own user or root
            // can make that swap: the set stands under the operator's
            // var directory at 0700.
            match rfs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::Directory => {
                    let nofollow = rfs::chmodat(
                        dir,
                        name,
                        Mode::from_bits_retain(0o700),
                        AtFlags::SYMLINK_NOFOLLOW,
                    );
                    if matches!(nofollow, Err(rustix::io::Errno::OPNOTSUPP)) {
                        let _ = rfs::chmodat(
                            dir,
                            name,
                            Mode::from_bits_retain(0o700),
                            AtFlags::empty(),
                        );
                    }
                    rfs::openat(dir, name, DIR_FLAGS, Mode::empty()).map_err(io::Error::from)?
                }
                Ok(_) => return Err(io::Error::from(rustix::io::Errno::NOTDIR)),
                Err(e) => return Err(e.into()),
            }
        }
        Err(e) => return Err(e.into()),
    };
    // The walk enters its own mount only, judged by the same rule the
    // opens of the `fs` port hold to. The check runs before the
    // fchmod that follows, so a mount the walk will not enter keeps
    // its mode; a mounted directory the owner could not read has
    // already been made 0700 by the branch's own chmod above, and
    // what it holds is untouched.
    stays_on_root(&mount_of(dir)?, &mount_of(&opened)?).map_err(io::Error::from)?;
    // The chmod rides the opened descriptor: it can reach no target a
    // name leads to. A failure here leaves the entry as it stands; the
    // walk goes on and the removal reports what it could not take.
    let _ = rfs::fchmod(&opened, Mode::from_bits_retain(0o700));
    Ok(opened)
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
        // The step that runs after the look said directory.
        let child_dir = match open_writable_dir(dir, name) {
            Ok(child_dir) => child_dir,
            Err(e)
                if e.raw_os_error() == Some(rustix::io::Errno::LOOP.raw_os_error())
                    || e.raw_os_error() == Some(rustix::io::Errno::NOTDIR.raw_os_error()) =>
            {
                // The entry is no directory, whatever the look read:
                // take it as the non directory it is and never follow.
                match rfs::unlinkat(dir, name, AtFlags::empty()) {
                    Ok(()) | Err(rustix::io::Errno::NOENT) => {}
                    Err(e) => failed = failed.or(Some(e.into())),
                }
                continue;
            }
            Err(e) => {
                failed = failed.or(Some(e));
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

#[cfg(test)]
mod tests {
    use std::ffi::CString;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    /// The state a swap leaves behind: the name the look judged a
    /// directory is a link to a directory outside the run, standing at
    /// 0755 with a file of its own. The step after the look reports a
    /// non directory and reaches neither a chmod nor an entry past the
    /// link: the outside directory keeps its mode and its file. (The
    /// one step that still chmods a name it has not opened, the shut
    /// directory's branch above, states its own residual where it
    /// stands.)
    #[test]
    fn the_writable_open_meets_a_swapped_link_at_the_open() {
        let keep = tempfile::tempdir().expect("a place for the parent and the outside");
        let outside = keep.path().join("outside");
        fs::create_dir_all(&outside).expect("the outside directory");
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o755)).expect("the outside mode");
        fs::write(outside.join("keep.txt"), b"OUTSIDE_SENTINEL").expect("a file outside");
        let parent = keep.path().join("parent");
        fs::create_dir_all(&parent).expect("the parent directory");
        std::os::unix::fs::symlink(&outside, parent.join("swapped"))
            .expect("the swap makes the name a link");
        let parent_fd =
            rfs::openat(rfs::CWD, &parent, DIR_FLAGS, Mode::empty()).expect("the parent opens");
        let err = open_writable_dir(&parent_fd, &CString::new("swapped").expect("a name"))
            .expect_err("a link is no directory to open");
        assert!(
            [
                rustix::io::Errno::LOOP.raw_os_error(),
                rustix::io::Errno::NOTDIR.raw_os_error(),
            ]
            .contains(&err.raw_os_error().unwrap_or(0)),
            "the swap was not met as a non directory: {err}"
        );
        assert_eq!(
            fs::metadata(&outside)
                .expect("the outside directory stands")
                .permissions()
                .mode()
                & 0o777,
            0o755,
            "the writable open chmodded through the swapped link"
        );
        assert_eq!(
            fs::read(outside.join("keep.txt")).expect("the outside file reads"),
            b"OUTSIDE_SENTINEL".to_vec(),
            "the writable open touched what the link leads to"
        );
    }

    /// A directory mounted from elsewhere is no directory of the run:
    /// the writable open refuses the crossing before it enters, and
    /// before any chmod for a mounted root its owner can read (the
    /// root the owner cannot read is made 0700 by the branch's own
    /// chmod before the refusal, as that branch states), and the walk
    /// reports it as an error of the cleaning. (Making a mount without
    /// privilege is what the host will not give; the law of the whole
    /// cleaning with a mount stands in `rundir_laws.rs`, and both say
    /// so when the host refuses to mount.)
    #[test]
    fn the_cleaning_refuses_a_directory_on_another_mount() {
        let keep = tempfile::tempdir().expect("a place for the parent and the outside");
        let outside = keep.path().join("outside");
        fs::create_dir_all(&outside).expect("the outside directory");
        fs::write(outside.join("keep.txt"), b"OUTSIDE_SENTINEL").expect("a file outside");
        let parent = keep.path().join("parent");
        let mnt = parent.join("mnt");
        fs::create_dir_all(&mnt).expect("the mount point");
        if let Err(e) = rustix::mount::mount_bind(outside.as_os_str(), mnt.as_os_str()) {
            eprintln!(
                "skipped: the host refused an unprivileged mount ({e}); \
                 the cleaning's mount check stands with the walk's laws in src"
            );
            return;
        }
        fs::write(parent.join("mine"), b"mine").expect("a file of the walk");
        let parent_fd =
            rfs::openat(rfs::CWD, &parent, DIR_FLAGS, Mode::empty()).expect("the parent opens");
        let mut entries = 0usize;
        let cleaned = clean_below(&parent_fd, 0, &mut entries, None);
        // The mount is still up while these are asked: what stands on
        // it is what the walk must not have touched.
        let stood = fs::read(outside.join("keep.txt"));
        let _ = rustix::mount::unmount(mnt.as_os_str(), rustix::mount::UnmountFlags::DETACH);
        assert_eq!(
            stood.expect("the file on the mount stands"),
            b"OUTSIDE_SENTINEL".to_vec(),
            "the cleaning entered another mount"
        );
        let err = cleaned.expect_err("a mounted directory is no directory of the walk");
        assert_eq!(
            err.raw_os_error(),
            Some(rustix::io::Errno::XDEV.raw_os_error()),
            "the cleaning did not report the crossing it refused: {err}"
        );
        assert!(
            !parent.join("mine").exists(),
            "the cleaning stopped at the mount and left the run's own file"
        );
    }

    /// The step after the look opens a real directory by handle and
    /// makes it writable for its owner, the way a shut directory needs.
    #[test]
    fn the_writable_open_takes_a_directory_by_handle() {
        let keep = tempfile::tempdir().expect("a place for the parent");
        let parent = keep.path().join("parent");
        let shut = parent.join("shut");
        fs::create_dir_all(&shut).expect("the directories");
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o500)).expect("the shut mode");
        let parent_fd =
            rfs::openat(rfs::CWD, &parent, DIR_FLAGS, Mode::empty()).expect("the parent opens");
        let opened = open_writable_dir(&parent_fd, &CString::new("shut").expect("a name"))
            .expect("a directory of one's own opens");
        assert_eq!(
            rfs::fstat(&opened)
                .expect("the opened directory answers")
                .st_mode
                & 0o7777,
            0o700,
            "the opened directory was not made writable for its owner"
        );
    }
}
