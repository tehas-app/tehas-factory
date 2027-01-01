//! The folders that an issue has on this host: their names, and the one way by
//! which any of them is removed or moved.
//!
//! A cycle works in the workspace. What stood there when a start took its place is
//! set aside under a name with the second of that start, which is never used twice,
//! and goes by age alone: whether a tree holds work is never concluded from what is in
//! it. A start clones under a name of its own, which no cycle's container is ever
//! given, and brings the clone to the workspace's name right before the container
//! runs. So a tree of that name holds no work.
//!
//! The client that started a container can end before it, so a free lock says that no
//! command is at work, and not that no container is. So a folder goes only by a
//! [`Right`], which [`ask`] gives where this process holds the issue's lock and docker,
//! asked under that lock, names no container of the issue: of a cycle, of a finish or a
//! helper of a start, whosever it is. While the lock is held
//! nothing starts one, so the answer stands for as long as the lock does, and each
//! removal looks that it is still held. A docker that does not answer gives no right.
//!
//! The workspace is the tree of the last start, or it is the work of a cycle before:
//! a start that ended before its container has not touched it. Which of the two is on
//! record beside the lock, by the folder's inode and time of birth. A start clears the
//! record before anything else ([`begin`]) and writes it when its clone has the
//! workspace's name ([`Right::claim`]). [`Right::remove_tree`] alone reads it. Work of
//! a cycle before is set aside and not removed, whoever asks, and so is a tree without
//! a record, or with one that cannot be read: each doubt keeps a tree too long.

use crate::cycle_notes::Note;
use crate::file::{write_atomic, Temp};
use crate::finish_folder;
use crate::lock::{held_in_process, holders};
use crate::{sandbox, units};
use rustix::fs::OFlags;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, UNIX_EPOCH};

/// What stands on the end of the workspace's name.
const ASIDE: &str = ".before-retry";
/// Where an older version had the folder that it was about to replace.
const OLDER: &str = ".before-retry.old";
const STARTING: &str = ".starting";
const STATE: &str = ".state";
const IMAGES: &str = ".images";
const LAYOUT: &str = ".layout";

/// A tree set aside.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aside {
    pub path: PathBuf,
    /// The second of the start that set it aside. None for one of an older version.
    pub at: Option<u64>,
}

/// A folder, told from every other one: an inode is given out again once its folder is
/// gone, with another time of birth.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tree {
    inode: u64,
    /// In nanoseconds.
    born: String,
}

/// The folder at `path`. None where the file system has no time of birth.
pub(crate) fn tree_at(path: &Path) -> Option<Tree> {
    let m = fs::symlink_metadata(path).ok().filter(|m| m.is_dir())?;
    let born = m.created().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some(Tree {
        inode: m.ino(),
        born: born.as_nanos().to_string(),
    })
}

/// Where it is on record which tree the last start has, beside the issue's `lock`.
fn record(lock: &Path) -> PathBuf {
    lock.with_extension(Note::Tree.as_ref())
}

fn synced(file: &Path) -> io::Result<()> {
    fs::File::open(file.parent().unwrap_or(Path::new("/")))?.sync_all()
}

fn put_on_record(lock: &Path, workspace: &Path) -> io::Result<()> {
    let Some(tree) = tree_at(workspace) else {
        return Ok(());
    };
    let (file, text) = (record(lock), serde_json::to_vec(&tree)?);
    write_atomic(&file, &text, 0o600, &Temp::Predictable)?;
    synced(&file)
}

/// For tests: `workspace` is the tree of the last start of the issue with this `lock`.
pub fn last_start_has(lock: &Path, workspace: &Path) {
    put_on_record(lock, workspace).expect("the workspace is on record");
}

/// The first act of a start, for who holds the issue's `lock`: from here on the
/// workspace is the work of a cycle before, whatever becomes of this start, also behind
/// a power cut. A second time does nothing. Nothing may start after an Err.
pub fn begin(lock: &Path) -> io::Result<()> {
    if !locked(lock, None) {
        return Err(io::Error::other(Kept::Unlocked.to_string()));
    }
    gone(&record(lock))?;
    // Also where it was gone: a start that was killed may not have come to this.
    synced(lock)
}

/// What became of a tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Went {
    Gone,
    /// It is the work of a cycle before, and stands here now.
    Aside(PathBuf),
    /// There was none.
    Nothing,
}

/// Why a tree in which a cycle may have worked goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// The runner's own result says that the work was merged or has its pull request.
    Result,
    /// A person's tehas stop.
    Stopped,
    /// The site says that the issue is closed.
    Closed,
    /// Nothing used it for the days that a workspace is kept.
    Aged,
}

/// What a folder of an issue is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Workspace,
    Aside(Option<u64>),
    /// A clone in preparation, or what a cycle has for itself: no work.
    NoWork,
}

/// The names of the folders of one issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    issue: u64,
    workspace: PathBuf,
    scratch: Option<PathBuf>,
    /// They are those of a planning turn.
    turn: bool,
}

impl Folders {
    /// Of `issue`, by TEHAS_WORK_DIR and TEHAS_SCRATCH_DIR, which may be empty. There is no
    /// scratch where it would be the workspace, or a folder that has them all in it.
    pub fn of(work_dir: &str, scratch_dir: &str, issue: u64) -> Folders {
        let mut folders = Folders::with_scratch(work_dir, scratch_dir, issue);
        let works = folders.workspace.parent().unwrap_or(Path::new(""));
        folders.scratch = (folders.scratch.take()).filter(|scratch| may_be_scratch(scratch, works));
        folders
    }

    /// The same for who was given the scratch alone, and has no folder of workspaces to
    /// hold it against.
    pub fn with_scratch(work_dir: &str, scratch_dir: &str, issue: u64) -> Folders {
        let base = work_dir.rsplit('/').next().unwrap_or("");
        Folders {
            issue,
            workspace: PathBuf::from(format!("{work_dir}-{issue}")),
            scratch: (!scratch_dir.is_empty())
                .then(|| Path::new(scratch_dir).join(format!("{base}-{issue}"))),
            turn: false,
        }
    }

    /// Of a planning turn of `issue`: its tree, state, images and layout. None holds work: what a
    /// session keeps is outside them.
    pub fn of_a_turn(work_dir: &str, issue: u64) -> Folders {
        Folders {
            turn: true,
            ..Folders::with_scratch(&format!("{work_dir}-plan"), "", issue)
        }
    }

    pub fn issue(&self) -> u64 {
        self.issue
    }

    /// Each tree of the issue that may be there: the workspace, those set aside, and the
    /// clones in preparation.
    pub(crate) fn trees(&self) -> io::Result<Vec<PathBuf>> {
        let mut all = vec![self.workspace.clone()];
        all.extend(self.aside()?.into_iter().map(|a| a.path));
        all.extend(self.starting()?);
        Ok(all)
    }

    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// The trees set aside, the newest first; those of an older version, whose time is
    /// not known, last. Err where the folder of the workspaces cannot be read.
    pub fn aside(&self) -> io::Result<Vec<Aside>> {
        let mut found: Vec<Aside> = self
            .beside_all()?
            .into_iter()
            .filter_map(|(path, kind)| match kind {
                Kind::Aside(at) => Some(Aside { path, at }),
                _ => None,
            })
            .collect();
        found.sort_by(|a, b| b.at.cmp(&a.at).then(a.path.cmp(&b.path)));
        Ok(found)
    }

    /// The clones in preparation, of starts that were cut off too.
    pub fn starting(&self) -> io::Result<Vec<PathBuf>> {
        let all = self.beside_all()?.into_iter();
        let is_one = |p: &PathBuf| self.end_of(p).is_some_and(|e| e.starts_with(STARTING));
        Ok(all.map(|(path, _)| path).filter(is_one).collect())
    }

    /// The names of a start at `now`: of its clone, and of what it sets aside. The
    /// second is moved on while either name is taken.
    pub fn of_a_start(&self, now: u64) -> (PathBuf, PathBuf) {
        let names = |t| {
            let at = |end| self.beside(&format!("{end}.{t}"));
            (at(STARTING), at(ASIDE))
        };
        let free = |p: &Path| fs::symlink_metadata(p).is_err();
        let mut t = now;
        while !free(&names(t).0) || !free(&names(t).1) {
            t += 1;
        }
        names(t)
    }

    /// The clones in preparation gone, or `only` one of them: no cycle's container was
    /// ever given one, so none holds work. For who holds the issue's lock.
    pub fn drop_starting(&self, only: Option<&Path>) -> io::Result<()> {
        let all = self.starting()?.into_iter();
        for clone in all.filter(|p| only.is_none_or(|only| p == only)) {
            gone(&clone)?;
        }
        Ok(())
    }

    /// Each folder beside the workspace that is of this issue, and what it is.
    fn beside_all(&self) -> io::Result<Vec<(PathBuf, Kind)>> {
        let works = self.workspace.parent().unwrap_or(Path::new(""));
        let entries = match fs::read_dir(works) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e),
        };
        let mut found = Vec::new();
        for entry in entries {
            let path = entry?.path();
            let kind = self.end_of(&path).and_then(|end| kind_of(&end));
            found.extend(kind.map(|kind| (path, kind)));
        }
        Ok(found)
    }

    /// What stands behind the workspace's name in that of `path`, a folder beside it.
    fn end_of(&self, path: &Path) -> Option<String> {
        let beside = path.parent() == self.workspace.parent();
        let base = self.workspace.file_name()?.to_str()?;
        let end = path.file_name()?.to_str()?.strip_prefix(base)?;
        beside.then(|| end.to_string())
    }

    pub fn state(&self) -> PathBuf {
        self.beside(STATE)
    }

    pub fn images(&self) -> PathBuf {
        self.beside(IMAGES)
    }

    /// What the first planning turn is given of tehas: its layout and the request.
    pub fn layout(&self) -> PathBuf {
        self.beside(LAYOUT)
    }

    /// The /tmp of the cycle's container, where it is a folder of the host.
    pub fn scratch(&self) -> Option<&Path> {
        self.scratch.as_deref()
    }

    fn beside(&self, end: &str) -> PathBuf {
        let mut name = self.workspace.as_os_str().to_owned();
        name.push(end);
        PathBuf::from(name)
    }

    /// The folder of the issue that `path` is or lies in, what it is, and whether
    /// `path` is that folder itself. None where a link on the way leads out of it.
    fn holds(&self, path: &Path) -> Option<(Kind, bool)> {
        if path.components().any(|c| c == Component::ParentDir) {
            return None;
        }
        let works = self.workspace.parent()?;
        let (root, kind) = match self.scratch.as_ref().filter(|s| path.starts_with(s)) {
            Some(scratch) => (scratch.clone(), Kind::NoWork),
            None => {
                let root = works.join(path.strip_prefix(works).ok()?.components().next()?);
                if self.turn {
                    let own = [
                        self.workspace.clone(),
                        self.state(),
                        self.images(),
                        self.layout(),
                    ];
                    return (own.contains(&root) && path == root).then_some((Kind::NoWork, true));
                }
                let finish = finish_folder::root_of(path, &self.workspace).map(|_| Kind::NoWork);
                let kind = finish.or_else(|| kind_of(&self.end_of(&root)?))?;
                (root, kind)
            }
        };
        let below = path.strip_prefix(&root).ok()?;
        let mut at = root.clone();
        for step in below.components() {
            if !fs::symlink_metadata(&at).is_ok_and(|m| m.is_dir()) {
                return None;
            }
            at.push(step);
        }
        Some((kind, path == root))
    }
}

fn plain(n: &str) -> Option<u64> {
    let digits = !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| n.parse().ok()).flatten()
}

/// The number of an issue, ten digits at the most.
fn number(n: &str) -> Option<u64> {
    plain(n).filter(|_| n.len() <= 10)
}

/// What the folder is whose name ends in `end` behind the workspace's.
fn kind_of(end: &str) -> Option<Kind> {
    match end {
        "" => Some(Kind::Workspace),
        ASIDE | OLDER => Some(Kind::Aside(None)),
        STATE | IMAGES | LAYOUT => Some(Kind::NoWork),
        _ => {
            let (name, t) = end.rsplit_once('.')?;
            let t = plain(t)?;
            match name {
                ASIDE => Some(Kind::Aside(Some(t))),
                STARTING => Some(Kind::NoWork),
                _ => None,
            }
        }
    }
}

/// The issue whose folder `name` is, for the project `base`.
pub fn issue_of(name: &str, base: &str) -> Option<u64> {
    let rest = name.strip_prefix(base)?.strip_prefix('-')?;
    let (n, end) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
    kind_of(end)?;
    number(n)
}

/// The issue, the project and the kind of the folder `name`. A project's name may hold a
/// dash and a dot too.
fn of_an_issue(name: &str) -> Option<(u64, &str, Kind)> {
    name.rmatch_indices('-').find_map(|(at, _)| {
        let (base, rest) = (&name[..at], &name[at + 1..]);
        let (n, end) = rest.split_at(rest.find('.').unwrap_or(rest.len()));
        Some((number(n)?, base, kind_of(end)?))
    })
}

/// The issue whose folder `name` is, whatever the project: one of a finish too.
pub fn folder_of(name: &str) -> Option<u64> {
    let (workspace, _) = finish_folder::workspace_of(name).unwrap_or((name, 0));
    of_an_issue(workspace).map(|(n, _, _)| n)
}

/// The issue whose folder in `works` the path `path` is, or lies in. A path may lead
/// through a link, as docker keeps the one it was given, so the real ones count too.
pub fn issue_in(works: &Path, path: &Path) -> Option<u64> {
    let leads_out = path.components().any(|c| c == Component::ParentDir);
    if !works.is_absolute() || leads_out {
        return None;
    }
    let both = |p: &Path| [p.to_path_buf(), real(p)];
    let paths = both(path);
    both(works).iter().find_map(|works| {
        paths.iter().find_map(|path| {
            let folder = path.strip_prefix(works).ok()?.components().next()?;
            folder_of(folder.as_os_str().to_str()?)
        })
    })
}

/// `path` with its links resolved as far as it is there: a folder that is gone keeps its
/// name in the real folder that had it.
fn real(path: &Path) -> PathBuf {
    let there = path.ancestors().find_map(|at| {
        let rest = path.strip_prefix(at).ok()?;
        Some(at.canonicalize().ok()?.join(rest))
    });
    there.map_or_else(|| path.to_path_buf(), |p| p.components().collect())
}

/// Whether `scratch`, which each start empties, takes none of the workspaces in `works`
/// with it: it is no folder of an issue there, lies in none, and is not on the way to them
/// or to the factory's home, which has `works` in it as a folder or as a link elsewhere.
fn may_be_scratch(scratch: &Path, works: &Path) -> bool {
    let home = works.parent().unwrap_or(works);
    let leads = leads_to(scratch, works) || leads_to(scratch, home);
    issue_in(works, scratch).is_none() && !leads
}

/// Whether `path` is the folder `to`, or has it in it, with the links of both resolved.
pub fn leads_to(path: &Path, to: &Path) -> bool {
    real(to).starts_with(real(path))
}

/// Whether the tree `path` was set aside.
pub fn is_aside(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    matches!(of_an_issue(name), Some((_, _, Kind::Aside(_))))
}

/// The trees of every issue among the folders of `works`: its workspace first, then
/// what was set aside, the newest first.
pub fn trees_in(works: &Path) -> io::Result<Vec<(u64, Vec<PathBuf>)>> {
    let entries = match fs::read_dir(works) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found: BTreeMap<(u64, String), Vec<(Kind, PathBuf)>> = BTreeMap::new();
    for entry in entries {
        let path = entry?.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let of = of_an_issue(name).map(|(n, base, kind)| (n, base.to_string(), kind));
        if let Some((n, base, kind)) = of.filter(|(_, _, kind)| *kind != Kind::NoWork) {
            found.entry((n, base)).or_default().push((kind, path));
        }
    }
    let ordered = found.into_iter().map(|((n, _), mut trees)| {
        trees.sort_by_key(|(kind, _)| match kind {
            Kind::Aside(at) => (1, std::cmp::Reverse(*at)),
            _ => (0, std::cmp::Reverse(None)),
        });
        (n, trees.into_iter().map(|(_, path)| path).collect())
    });
    Ok(ordered.collect())
}

/// Why nothing of an issue may be removed or moved now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kept {
    /// These containers of it are there.
    There(Vec<String>),
    /// Docker did not say whether one is.
    Silent,
    /// This process does not hold the issue's lock.
    Unlocked,
}

impl std::fmt::Display for Kept {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Kept::There(all) => write!(f, "its container {} is still there", all.join(", ")),
            Kept::Silent => f.write_str("docker did not say whether its container is gone"),
            Kept::Unlocked => f.write_str("its lock is not held here"),
        }
    }
}

/// How long docker may take to answer: `bound`, and `grace` to be ended in.
#[derive(Clone, Copy)]
pub struct Wait {
    pub bound: Duration,
    pub grace: Duration,
}

impl Wait {
    pub const USUAL: Wait = Wait {
        bound: Duration::from_secs(10),
        grace: crate::call::GRACE,
    };
    /// For the end of a cycle that was stopped, which has seconds.
    pub const AT_A_STOP: Wait = Wait {
        bound: sandbox::LISTED_AT_A_STOP[0],
        grace: sandbox::LISTED_AT_A_STOP[1],
    };
}

/// The right to remove and to move the folders of one issue. No copy of it is
/// made, and only [`ask`] gives one.
#[derive(Debug)]
pub struct Right {
    folders: Folders,
    lock: PathBuf,
    unit: Option<String>,
}

/// `unit`: this process runs in that unit, which took the lock and may not have handed it
/// down.
fn locked(lock: &Path, unit: Option<&str>) -> bool {
    unit.map_or_else(
        || locked_by(lock, |_| false),
        |unit| {
            locked_by(lock, |pid| {
                let cgroups = fs::read_to_string(format!("/proc/{pid}/cgroup"));
                cgroups.is_ok_and(|text| units::is_in(&text, unit))
            })
        },
    )
}

/// Whether this process holds the lock, or one that is `ours` by its number does.
fn locked_by(lock: &Path, ours: impl Fn(u32) -> bool) -> bool {
    held_in_process(lock, Path::new("/proc/self")) || holders(lock).iter().any(|h| ours(h.pid))
}

/// The right to the folders of an issue whose lock `lock` this process holds, taken
/// here or handed down to it.
pub fn ask(docker: &str, folders: &Folders, lock: &Path, wait: Wait) -> Result<Right, Kept> {
    ask_in(docker, folders, lock, None, wait)
}

/// [`ask`] for a planning turn, whose unit takes its lock: this process runs in `unit`.
/// One started by a dispatcher of 2.2 does not hand it down, so the lock counts where a
/// process of that unit holds it.
pub fn ask_in(
    docker: &str,
    folders: &Folders,
    lock: &Path,
    unit: Option<&str>,
    wait: Wait,
) -> Result<Right, Kept> {
    if !locked(lock, unit) {
        return Err(Kept::Unlocked);
    }
    let all = sandbox::containers_within(docker, wait.bound, wait.grace).ok_or(Kept::Silent)?;
    let of_it = |name: &String| match folders.turn {
        true => *name == sandbox::turn_container(folders.issue),
        false => sandbox::is_container_of(name, folders.issue),
    };
    let there: Vec<String> = all.into_iter().filter(of_it).collect();
    if !there.is_empty() {
        return Err(Kept::There(there));
    }
    Ok(Right {
        folders: folders.clone(),
        lock: lock.to_path_buf(),
        unit: unit.map(str::to_string),
    })
}

impl Right {
    pub fn folders(&self) -> &Folders {
        &self.folders
    }

    fn covers(&self, path: &Path) -> io::Result<(Kind, bool)> {
        if !locked(&self.lock, self.unit.as_deref()) {
            return Err(io::Error::other(Kept::Unlocked.to_string()));
        }
        self.folders.holds(path).ok_or_else(|| {
            io::Error::other(format!(
                "{} is no folder of #{}",
                path.display(),
                self.folders.issue
            ))
        })
    }

    /// The workspace or a tree set aside gone, on `ground`; the second by age alone. A
    /// workspace that is not on record as the last start's is set aside instead, but
    /// where its age is the ground.
    pub fn remove_tree(&self, path: &Path, ground: Ground) -> io::Result<Went> {
        let kind = self.covers(path)?;
        match kind {
            (Kind::Workspace, true) => {}
            (Kind::Aside(_), true) if ground == Ground::Aged => {}
            _ => {
                return Err(io::Error::other(format!(
                    "{} does not go for that",
                    path.display()
                )))
            }
        }
        let is_tree = fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
        if is_tree && ground != Ground::Aged && !self.is_of_last_start() {
            let now = crate::time::now().unsigned_abs();
            let (_, to) = self.folders.of_a_start(now);
            self.set_aside(&to)?;
            return Ok(Went::Aside(to));
        }
        let went = match gone(path)? {
            true => Went::Gone,
            false => Went::Nothing,
        };
        if kind.0 == Kind::Workspace {
            // Without its tree it says nothing.
            let _ = gone(&record(&self.lock));
        }
        Ok(went)
    }

    /// Whether what stands at the workspace's name is on record as the last start's.
    fn is_of_last_start(&self) -> bool {
        let file = record(&self.lock);
        let is_file = fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
        let text = fs::read_to_string(file).ok().filter(|_| is_file);
        let on_record = text.and_then(|t| serde_json::from_str::<Tree>(&t).ok());
        on_record.is_some() && on_record == tree_at(self.folders.workspace())
    }

    /// Puts on record that the workspace is the tree of this start, right after
    /// [`Right::bring`] and before a container is given it. No container may run after an
    /// Err. A file system without times of birth gets no record, and its trees are kept.
    pub fn claim(&self) -> io::Result<()> {
        self.covers(self.folders.workspace())?;
        put_on_record(&self.lock, self.folders.workspace())
    }

    /// What stands at the workspace's name set aside as `to`.
    pub fn set_aside(&self, to: &Path) -> io::Result<()> {
        self.renamed(self.folders.workspace(), to, |kind| {
            matches!(kind, Kind::Aside(Some(_)))
        })
    }

    /// A tree set aside by an older version under the name `to`, with its time.
    pub fn date(&self, from: &Path, to: &Path) -> io::Result<()> {
        match self.covers(from)? {
            (Kind::Aside(None), true) => {
                self.renamed(from, to, |kind| matches!(kind, Kind::Aside(Some(_))))
            }
            _ => Err(io::Error::other(format!("{} has its time", from.display()))),
        }
    }

    /// The clone `from` at the workspace's name.
    pub fn bring(&self, from: &Path) -> io::Result<()> {
        if !self.folders.starting()?.iter().any(|p| p == from) {
            return Err(io::Error::other(format!(
                "{} is no clone of a start",
                from.display()
            )));
        }
        self.renamed(from, self.folders.workspace(), |kind| {
            kind == Kind::Workspace
        })
    }

    /// `from` at the free name `to`, on the disk. A rename onto a folder with
    /// something in it fails by itself, and an empty one holds no work.
    fn renamed(&self, from: &Path, to: &Path, may: impl Fn(Kind) -> bool) -> io::Result<()> {
        self.covers(from)?;
        match self.covers(to)? {
            (kind, true) if may(kind) => {}
            _ => {
                return Err(io::Error::other(format!(
                    "{} is no such name",
                    to.display()
                )))
            }
        }
        if fs::symlink_metadata(to).is_ok() {
            return Err(io::Error::other(format!("{} is there", to.display())));
        }
        fs::rename(from, to)?;
        fs::File::open(to.parent().unwrap_or(Path::new("/")))?.sync_all()
    }

    /// What holds no work gone, with all in it: a cycle's state, images and scratch, a
    /// finish's folder, a clone in preparation, and what lies in a tree. Whether it was
    /// there. A tree itself goes by [`Right::remove_tree`].
    pub fn remove(&self, path: &Path) -> io::Result<bool> {
        match self.covers(path)? {
            (Kind::Workspace | Kind::Aside(_), true) => Err(io::Error::other(format!(
                "{} may hold work",
                path.display()
            ))),
            _ => {
                if finish_folder::root_of(path, &self.folders.workspace).as_deref() == Some(path) {
                    finish_folder::flatten(path);
                }
                gone(path)
            }
        }
    }
}

/// Gives `u+rwx` to every directory of the tree, no link followed. Only the
/// owner may change a mode, so a directory of another account stays as it is.
///
/// Each directory is opened by its name in the one above, which is open too, and its mode
/// is changed through what was opened: one that is swapped for a link meanwhile is not
/// opened, so nothing outside the tree is changed.
pub fn open_up(root: &Path) {
    let open = |path: &Path| {
        let flags = OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW;
        let mut how = fs::OpenOptions::new();
        how.read(true).custom_flags(flags.bits() as i32);
        how.open(path).ok().map(Rc::new)
    };
    let at = |dir: &fs::File| PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    // A directory is open for as long as one below it waits, so for its depth alone.
    let mut dirs = vec![(None::<Rc<fs::File>>, root.to_path_buf())];
    while let Some((above, path)) = dirs.pop() {
        let Some(dir) = open(&path) else {
            continue;
        };
        drop(above);
        let Ok(mode) = dir.metadata().map(|m| m.permissions().mode()) else {
            continue;
        };
        let here = at(&dir);
        if mode & 0o700 != 0o700 {
            let _ = fs::set_permissions(&here, fs::Permissions::from_mode(mode | 0o700));
        }
        for entry in fs::read_dir(&here).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                dirs.push((Some(dir.clone()), entry.path()));
            }
        }
    }
}

/// A link goes, and never what it names. An agent may have closed a folder of its own,
/// so a tree that does not go is opened up once.
fn gone(path: &Path) -> io::Result<bool> {
    let is_dir = match fs::symlink_metadata(path) {
        Ok(m) => m.is_dir(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    match is_dir {
        true => fs::remove_dir_all(path).or_else(|_| {
            open_up(path);
            fs::remove_dir_all(path)
        })?,
        false => fs::remove_file(path)?,
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::try_lock;
    use crate::testdir::TestDir;
    use crate::testing::{write_exe, DOCKER_BIN};

    struct Host {
        d: TestDir,
        docker: String,
        folders: Folders,
    }

    /// A docker that names what stands in `ps`, and does not answer while `silent` is
    /// there.
    fn host(name: &str) -> Host {
        let d = TestDir::new(name);
        let docker = d.join(DOCKER_BIN);
        let at = d.path().display().to_string();
        let body = format!(
            "#!/bin/sh\ncd '{at}'\ncase \"$1\" in\nps) [ ! -e silent ] || exit 1; cat ps ;;\nesac\n"
        );
        write_exe(&docker, body).unwrap();
        fs::write(d.join("ps"), "").unwrap();
        fs::create_dir_all(d.join("work")).unwrap();
        fs::create_dir_all(d.join("tmp")).unwrap();
        let folders = Folders::of(&format!("{at}/work/widget"), &format!("{at}/tmp"), 7);
        Host {
            docker: docker.display().to_string(),
            d,
            folders,
        }
    }

    impl Host {
        fn lock(&self) -> PathBuf {
            self.d.join("7.lock")
        }

        fn asked(&self) -> Result<Right, Kept> {
            ask(&self.docker, &self.folders, &self.lock(), Wait::USUAL)
        }

        fn lists(&self, names: &str) {
            fs::write(self.d.join("ps"), names).unwrap();
        }
    }

    #[test]
    fn a_folder_of_an_issue_is_read_back_from_its_name() {
        let ends = [
            "",
            ".state",
            ".images",
            ".before-retry",
            ".before-retry.old",
        ];
        for base in ["widget", "my.site", "a-b.c"] {
            let is = |end: &str| is_aside(Path::new(&format!("/w/{base}-7{end}")));
            assert!(
                is(".before-retry") && is(".before-retry.1767100000"),
                "{base}"
            );
            assert!(!is("") && !is(".state") && !is(".starting.5"), "{base}");
        }
        for end in ends
            .iter()
            .chain(&[".before-retry.1767100000", ".starting.1767100000"])
        {
            assert_eq!(
                issue_of(&format!("widget-7{end}"), "widget"),
                Some(7),
                "{end}"
            );
        }
        for other in [
            "widget-07",
            "widget-12345678901",
            "widget-",
            "widget-7.git",
            "widget7",
            "gadget-7",
            "widget-7.starting",
            "widget-7.before-retry.x",
            "widget-7.before-retry.0",
            "widget-7.state.1",
        ] {
            assert_eq!(issue_of(other, "widget"), None, "{other}");
        }
        assert_eq!(Folders::of("/w/widget", "", 7).scratch(), None);
        let f = Folders::of("/w/widget", "/s", 7);
        assert_eq!(f.workspace(), Path::new("/w/widget-7"));
        assert_eq!(f.state(), Path::new("/w/widget-7.state"));
        assert_eq!(f.images(), Path::new("/w/widget-7.images"));
        assert_eq!(f.scratch(), Some(Path::new("/s/widget-7")));
    }

    #[test]
    fn a_start_has_names_that_nothing_has_and_the_newest_aside_is_first() {
        let h = host("folders-names");
        let at = |end: &str| h.d.join("work").join(format!("widget-7{end}"));
        for end in [
            ".before-retry.5",
            ".starting.6",
            ".before-retry",
            ".before-retry.12",
        ] {
            fs::create_dir_all(at(end)).unwrap();
        }
        fs::create_dir_all(h.d.join("work/widget-71.before-retry.9")).unwrap();
        let start = h.folders.of_a_start(5);
        assert_eq!(start, (at(".starting.7"), at(".before-retry.7")));
        let aside: Vec<_> = h.folders.aside().unwrap().iter().map(|a| a.at).collect();
        assert_eq!(aside, [Some(12), Some(5), None]);
        assert_eq!(h.folders.starting().unwrap(), [at(".starting.6")]);
        // One clone goes by its name, then every other, and no tree with them.
        fs::create_dir_all(at(".starting.8/in")).unwrap();
        h.folders.drop_starting(Some(&at(".starting.8"))).unwrap();
        assert_eq!(h.folders.starting().unwrap(), [at(".starting.6")]);
        h.folders
            .drop_starting(Some(&at(".before-retry.5")))
            .unwrap();
        h.folders.drop_starting(None).unwrap();
        assert!(h.folders.starting().unwrap().is_empty());
        assert_eq!(h.folders.aside().unwrap().len(), 3);
    }

    /// Folders that are not there are none. Those that cannot be read are not none.
    #[test]
    fn a_place_that_cannot_be_read_is_no_empty_one() {
        let h = host("folders-unread");
        let of = |works: &Path| Folders::of(&works.join("widget").display().to_string(), "", 7);
        let (none, file) = (h.d.join("none"), h.d.join("ps"));
        assert!(of(&none).aside().unwrap().is_empty());
        assert!(trees_in(&none).unwrap().is_empty());
        assert!(of(&file).aside().is_err() && of(&file).starting().is_err());
        assert!(of(&file).drop_starting(None).is_err());
        assert!(trees_in(&file).is_err());
    }

    #[test]
    fn a_tree_goes_on_its_ground_alone_and_one_set_aside_by_age_alone() {
        let h = host("folders-ground");
        let _held = try_lock(&h.lock()).unwrap().unwrap();
        let right = h.asked().unwrap();
        let (clone, aside) = h.folders.of_a_start(9);
        let ws = h.folders.workspace().to_path_buf();
        let older = h.d.join("work/widget-7.before-retry");
        for dir in [&clone, &ws, &older] {
            fs::create_dir_all(dir.join("in")).unwrap();
        }
        assert!(right.bring(&clone).is_err(), "the work stands there");
        assert!(right.set_aside(&older).is_err());
        assert!(right.set_aside(&h.folders.state()).is_err());
        right.set_aside(&aside).unwrap();
        assert!(right.bring(&aside).is_err(), "no clone of a start");
        right.bring(&clone).unwrap();
        let dated = h.d.join("work/widget-7.before-retry.4");
        right.date(&older, &dated).unwrap();
        for tree in [&ws, &aside, &dated] {
            assert!(right.remove(tree).is_err(), "{}", tree.display());
        }
        for ground in [Ground::Result, Ground::Stopped, Ground::Closed] {
            assert!(right.remove_tree(&aside, ground).is_err());
            right.claim().unwrap();
            assert_eq!(right.remove_tree(&ws, ground).unwrap(), Went::Gone);
            assert_eq!(right.remove_tree(&ws, ground).unwrap(), Went::Nothing);
            fs::create_dir_all(&ws).unwrap();
        }
        assert!(right.remove_tree(&ws.join("in"), Ground::Aged).is_err());
        assert_eq!(right.remove_tree(&aside, Ground::Aged).unwrap(), Went::Gone);
        assert!(dated.join("in").is_dir());
    }

    #[test]
    fn the_trees_of_every_issue_are_found_and_nothing_else() {
        let d = TestDir::new("folders-trees");
        let of = |names: &[&str]| names.iter().map(|n| d.join(n)).collect::<Vec<_>>();
        assert!(trees_in(&d.join("none")).unwrap().is_empty());
        for name in [
            "a-b-7",
            "a-b-7.before-retry.5",
            "a-b-7.before-retry.12",
            "a-b-7.before-retry",
            "a-b-7.state",
            "a-b-9.images",
            "a-b-11.starting.4",
            "a-b-12.before-retry.4",
            "a-b",
            "notes",
        ] {
            fs::create_dir(d.join(name)).unwrap();
        }
        let seven = [
            "a-b-7",
            "a-b-7.before-retry.12",
            "a-b-7.before-retry.5",
            "a-b-7.before-retry",
        ];
        let all = [(7, of(&seven)), (12, of(&["a-b-12.before-retry.4"]))];
        assert_eq!(trees_in(d.path()).unwrap(), all);
    }

    /// The files of `workspace` that a tree beside it holds, by the tree.
    fn kept(h: &Host) -> Vec<String> {
        let all = h.folders.aside().unwrap().into_iter();
        let mut all: Vec<String> = all
            .filter_map(|a| fs::read_to_string(a.path.join("work")).ok())
            .collect();
        all.sort();
        all
    }

    /// Nobody works out from what runs whose tree it is: it is on record or it is kept.
    #[test]
    fn a_workspace_goes_at_once_only_where_it_is_on_record_as_the_last_starts() {
        let h = host("folders-record");
        let _held = try_lock(&h.lock()).unwrap().unwrap();
        let right = h.asked().unwrap();
        let ws = h.folders.workspace().to_path_buf();
        let on_record = record(&h.lock());
        let fill = |what: &str| {
            fs::create_dir_all(&ws).unwrap();
            fs::write(ws.join("work"), what).unwrap();
        };
        let mut want = Vec::new();
        for ground in [Ground::Result, Ground::Stopped, Ground::Closed] {
            let mut stays = |why: &str| {
                let went = right.remove_tree(&ws, ground).unwrap();
                assert!(matches!(went, Went::Aside(_)), "{why}: {went:?}");
                want.push(format!("{ground:?} {why}"));
                want.sort();
                assert_eq!(kept(&h), want);
                let _ = gone(&on_record);
            };
            let mut doubt = |why: &str, damage: &dyn Fn()| {
                fill(&format!("{ground:?} {why}"));
                right.claim().unwrap();
                damage();
                stays(why);
            };
            let own = || tree_at(&ws).unwrap();
            let write = |t: &str| fs::write(&on_record, t).unwrap();
            let json = |t: &Tree| serde_json::to_string(t).unwrap();
            doubt("no record", &|| fs::remove_file(&on_record).unwrap());
            doubt("a start began", &|| begin(&h.lock()).unwrap());
            doubt("an empty one", &|| write(""));
            doubt("one cut short", &|| write(&json(&own())[..12]));
            doubt("no json", &|| write("tree"));
            doubt("one that cannot be read", &|| {
                fs::set_permissions(&on_record, fs::Permissions::from_mode(0o000)).unwrap();
            });
            doubt("a folder", &|| {
                fs::remove_file(&on_record).unwrap();
                fs::create_dir_all(on_record.join("in")).unwrap();
            });
            doubt("a link to it", &|| {
                let to = h.d.join("elsewhere");
                fs::rename(&on_record, &to).unwrap();
                std::os::unix::fs::symlink(to, &on_record).unwrap();
            });
            doubt("another tree", &|| {
                let (inode, born) = (own().inode + 1, own().born);
                write(&json(&Tree { inode, born }));
            });
            // An older version removed the folder, and its next one has the same inode.
            doubt("the same inode of another time", &|| {
                let (inode, born) = (own().inode, "1767100000000000000".into());
                write(&json(&Tree { inode, born }));
            });
            fill("its own");
            right.claim().unwrap();
            assert_eq!(right.remove_tree(&ws, ground).unwrap(), Went::Gone);
            assert!(!on_record.exists(), "a record without its tree");
        }
        // By its age it goes whosever it is.
        fill("old");
        assert_eq!(right.remove_tree(&ws, Ground::Aged).unwrap(), Went::Gone);
        assert_eq!(kept(&h), want);
    }

    /// The first act of a start needs the lock, and lasts; a second time does nothing.
    #[test]
    fn a_start_that_begins_leaves_no_record_or_says_so() {
        let h = host("folders-begin");
        assert!(begin(&h.lock()).is_err(), "without the lock");
        let _held = try_lock(&h.lock()).unwrap().unwrap();
        begin(&h.lock()).unwrap();
        fs::create_dir_all(h.folders.workspace()).unwrap();
        let right = h.asked().unwrap();
        right.claim().unwrap();
        assert!(right.is_of_last_start());
        begin(&h.lock()).unwrap();
        begin(&h.lock()).unwrap();
        assert!(!record(&h.lock()).exists() && !right.is_of_last_start());
        // A record that cannot be written is an error, and one that is there a folder.
        fs::create_dir_all(record(&h.lock()).join("in")).unwrap();
        assert!(right.claim().is_err());
        begin(&h.lock()).unwrap();
        right.claim().unwrap();
    }

    /// An agent may close a folder of its own. What is not there is told from what
    /// cannot be looked at.
    #[test]
    fn a_tree_with_closed_folders_goes_and_what_cannot_be_read_is_an_error() {
        let h = host("folders-closed");
        let tree = h.d.join("tree");
        for (name, mode) in [("shut", 0o000), ("fixed", 0o500)] {
            fs::create_dir_all(tree.join(name).join("in")).unwrap();
            fs::write(tree.join(name).join("file"), "x").unwrap();
            fs::set_permissions(tree.join(name), fs::Permissions::from_mode(mode)).unwrap();
        }
        assert!(gone(&tree).unwrap());
        assert!(!tree.exists());
        assert!(!gone(&tree).unwrap());
        assert!(gone(&h.d.join("ps/under-a-file")).is_err());
    }

    #[test]
    fn each_reason_to_keep_says_itself() {
        let there = Kept::There(vec!["tehas-work-7".into(), "tehas-finish-7-9".into()]);
        assert!(there.to_string().contains("tehas-work-7, tehas-finish-7-9"));
        assert!(Kept::Silent.to_string().contains("docker did not say"));
        assert!(Kept::Unlocked.to_string().contains("lock is not held"));
    }

    #[test]
    fn there_is_no_right_without_the_lock_and_the_answer_of_docker() {
        let h = host("folders-right");
        assert_eq!(h.asked().unwrap_err(), Kept::Unlocked);
        let _held = try_lock(&h.lock()).unwrap().unwrap();
        h.lists("tehas-work-7\ntehas-finish-7-12\ntehas-prepare-7-41\ntehas-work-71\ntehas-prepare-71-41\n");
        let all = ["tehas-work-7", "tehas-finish-7-12", "tehas-prepare-7-41"].map(String::from);
        assert_eq!(h.asked().unwrap_err(), Kept::There(all.to_vec()));
        fs::write(h.d.join("silent"), "").unwrap();
        assert_eq!(h.asked().unwrap_err(), Kept::Silent);
        fs::remove_file(h.d.join("silent")).unwrap();
        h.lists("tehas-work-71\n");
        assert!(h.asked().is_ok());
    }

    /// A start empties its scratch, and the cleaner removes it.
    #[test]
    fn no_scratch_is_a_workspace_or_has_them_in_it() {
        let h = host("folders-scratch");
        let works = h.d.join("work");
        let link = h.d.join("link");
        std::os::unix::fs::symlink(&works, &link).unwrap();
        let work_dir = works.join("widget").display().to_string();
        let of = |dir: &Path| Folders::of(&work_dir, &dir.display().to_string(), 7);
        for no in [
            &works,
            &link,
            &works.join("widget-7"),
            &link.join("widget-7/tmp"),
        ] {
            assert_eq!(of(no).scratch(), None, "{}", no.display());
        }
        for yes in [h.d.path(), &h.d.join("tmp"), &works.join("scratch")] {
            let at = yes.join("widget-7");
            assert_eq!(of(yes).scratch(), Some(at.as_path()));
        }
        // A folder on the way to the workspaces that has the name of a scratch.
        let home = h.d.join("srv/widget-7/tehas");
        fs::create_dir_all(home.join("work")).unwrap();
        let way = h.d.join("way");
        std::os::unix::fs::symlink(h.d.join("srv"), &way).unwrap();
        let work_dir = home.join("work/widget").display().to_string();
        for above in [h.d.join("srv"), way] {
            let of = |issue| Folders::of(&work_dir, &above.display().to_string(), issue);
            assert_eq!(of(7).scratch(), None);
            assert!(of(8).scratch().is_some());
        }
        // The workspaces are on another disk, and the home is on the way all the same.
        fs::remove_dir(home.join("work")).unwrap();
        std::os::unix::fs::symlink(&works, home.join("work")).unwrap();
        let above = h.d.join("srv").display().to_string();
        assert_eq!(Folders::of(&work_dir, &above, 7).scratch(), None);
        assert!(Folders::of(&work_dir, &above, 8).scratch().is_some());
    }

    /// A folder that was swapped for a link is not opened, and what it names keeps its
    /// mode; the closed ones of the tree are opened, one in another.
    #[test]
    fn what_is_opened_up_lies_in_the_tree() {
        let h = host("folders-open");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let shut = |p: &Path| fs::set_permissions(p, fs::Permissions::from_mode(0o500)).unwrap();
        let (tree, out) = (h.d.join("tree"), h.d.join("out"));
        fs::create_dir_all(tree.join("a/b")).unwrap();
        fs::create_dir_all(&out).unwrap();
        std::os::unix::fs::symlink(&out, tree.join("a/link")).unwrap();
        let root = h.d.join("root");
        std::os::unix::fs::symlink(&out, &root).unwrap();
        for closed in [&tree.join("a/b"), &tree.join("a"), &tree, &out] {
            shut(closed);
        }
        open_up(&tree);
        open_up(&root);
        assert_eq!(mode(&out), 0o500);
        for open in [tree.join("a/b"), tree.join("a"), tree.clone()] {
            assert_eq!(mode(&open), 0o700, "{}", open.display());
        }
        let deep = h.d.join("deep");
        crate::testing::deeper_than_open_files(&deep);
        open_up(&deep);
        // The case's own folder goes with it only when it is flat.
        finish_folder::flatten(&deep);
    }

    #[test]
    fn a_right_ends_with_the_lock_it_was_given_under() {
        let h = host("folders-lock");
        let ws = h.folders.workspace().to_path_buf();
        fs::create_dir_all(&ws).unwrap();
        let held = try_lock(&h.lock()).unwrap().unwrap();
        let right = h.asked().unwrap();
        drop(held);
        assert!(right.remove_tree(&ws, Ground::Aged).is_err());
        assert!(right.set_aside(&h.folders.of_a_start(9).1).is_err());
        assert!(ws.is_dir());
    }

    /// The harm: a turn takes its folders while another process works in them, or while
    /// nobody keeps one from starting. A lock of another process is its own only where it
    /// runs in the unit that took it.
    #[test]
    fn a_lock_that_another_process_holds_counts_for_its_unit_alone() {
        use std::process::{Command, Stdio};
        let d = TestDir::new("folders-unit");
        let lock = d.join("7.lock");
        let both = |lock: &Path| [locked_by(lock, |_| false), locked_by(lock, |_| true)];
        assert_eq!(both(&lock), [false, false], "no file");
        let file = fs::File::create(&lock).unwrap();
        assert_eq!(both(&lock), [false, false], "free");
        file.lock().unwrap();
        assert_eq!(both(&lock), [true, true], "held here");
        // The descriptor of this process goes with the command.
        let mut other = Command::new("cat")
            .stdin(Stdio::piped())
            .stdout(Stdio::from(file))
            .spawn()
            .unwrap();
        let said = both(&lock);
        let asked = locked_by(&lock, |pid| pid == other.id());
        let elsewhere = locked(&lock, Some("tehas-plan-7.service"));
        drop(other.stdin.take());
        other.wait().unwrap();
        assert_eq!(said, [false, true], "held by another process");
        assert!(asked && !elsewhere, "by the holder's own unit");
    }

    #[test]
    fn a_right_reaches_the_folders_of_its_issue_and_nothing_else() {
        let h = host("folders-reach");
        let _held = try_lock(&h.lock()).unwrap().unwrap();
        let right = h.asked().unwrap();
        let work = h.d.join("work");
        let out = h.d.join("out");
        for dir in [
            "widget-7/target",
            "widget-71",
            "widget-7.git",
            "widget-7.finish.12",
        ] {
            fs::create_dir_all(work.join(dir)).unwrap();
        }
        fs::create_dir_all(out.join("kept")).unwrap();
        std::os::unix::fs::symlink(&out, work.join("widget-7/link")).unwrap();
        for no in [
            work.clone(),
            work.join("widget-71"),
            work.join("widget-7.git"),
            work.join("widget-7/../widget-71"),
            work.join("widget-7/link/kept"),
            out.clone(),
        ] {
            assert!(right.remove(&no).is_err(), "{}", no.display());
        }
        assert!(work.join("widget-71").is_dir() && out.join("kept").is_dir());
        for yes in ["widget-7/target", "widget-7/link", "widget-7.finish.12"] {
            assert!(right.remove(&work.join(yes)).unwrap(), "{yes}");
            assert!(fs::symlink_metadata(work.join(yes)).is_err(), "{yes}");
        }
        assert!(out.join("kept").is_dir());
    }

    /// The harm: a planning turn takes the folder of another issue, or of a cycle, for one
    /// of its own four.
    #[test]
    fn a_turn_has_its_four_folders_whole_and_no_other() {
        let turn = Folders::of_a_turn("/w/widget", 7);
        for own in ["", ".state", ".images", ".layout"] {
            let own = PathBuf::from(format!("/w/widget-plan-7{own}"));
            assert_eq!(turn.holds(&own), Some((Kind::NoWork, true)), "{own:?}");
            assert_eq!(turn.holds(&own.join("in")), None, "{own:?}");
        }
        for other in [
            "widget-7",
            "widget-7.state",
            "widget-plan-8",
            "widget-plan-7.git",
            "",
        ] {
            assert_eq!(turn.holds(&Path::new("/w").join(other)), None, "{other}");
        }
    }
}
