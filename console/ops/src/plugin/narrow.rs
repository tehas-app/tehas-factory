//! The narrow repository view written (plugin spec 2.0.0, part 1.5 H1 and
//! part 5): the files `tehas_core::plugin::narrow` places, read from the
//! clone's objects at one commit, into a new directory under `root`. The
//! view is readable by its owner and the operator's group and by no one
//! else: every directory and file is first written whole under a work
//! directory, and only then is the mode of every entry of it set, the
//! directories to 0750 and the files to 0640 or 0750, so no directory is
//! ever chmodded while something is still to be written under it and the
//! umask of the writer shapes nothing. `root` belongs to bootstrap: core
//! neither makes it nor chmods it, and refuses one that is not a setgid
//! directory whose group cannot write and other read nothing, so every
//! entry of the view takes the operator's group from it as it is made.
//! Nothing of `.git/`, the work tree or the clone's config reaches it.
//! git runs with no config but the repository's, `safe.directory` the
//! clone alone, no hooks and no replaced objects.

use super::exec::{command, local_git as git, Blobs};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use tehas_core::grammar::commit_id;
use tehas_core::plugin::narrow::{self, Rules, LINK_MAX};
use tehas_core::sum::sha256_hex;

/// The mode of every directory of the view: its owner and the operator's
/// group alone. The group comes from the setgid root at creation, and the
/// mode is set after the whole view is written, when the kernel's clearing
/// of the setgid bit no longer matters because nothing is written under a
/// directory once its mode has been set.
const DIR_MODE: u32 = 0o750;

/// The mode of a file of the view, and of one that runs.
const FILE_MODE: u32 = 0o640;
const EXEC_MODE: u32 = 0o750;

/// Tells apart the work directories of two prepares in one process.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// The directory of the view of `commit` under `rules`: one per commit and
/// key of the rules, so a view a run reads is never changed under it, and a
/// view made under older rules is never served for newer ones.
pub fn dir(root: &Path, commit: &str, rules: &Rules) -> PathBuf {
    let key = sha256_hex(rules.key().as_bytes());
    root.join(format!("{commit}-{}", &key[..12]))
}

/// The view of `commit` in `clone`, prepared under `root` unless it is
/// there already. A commit not in `clone` is refused, even when its view
/// is there. Ok: its directory. Err: why not, and nothing is left.
///
/// The root belongs to bootstrap. It is looked at once, before anything
/// is read or written and before a kept view is returned, and refused
/// unless it is a directory of its own that is setgid, writable by no
/// group and readable by no other: the view inherits its group, and a
/// root gone wrong serves no view, kept or new.
pub fn prepare(clone: &Path, commit: &str, rules: &Rules, root: &Path) -> Result<PathBuf, String> {
    if !commit_id(commit) {
        return Err(format!("not a commit id: {}", super::quoted(commit)));
    }
    // One look at the root, whose single answer serves every check, so
    // nothing of the view is read or written before or after another.
    let shown = root.display();
    let root_meta =
        fs::symlink_metadata(root).map_err(|_| format!("the view root is not there: {shown}"))?;
    if root_meta.file_type().is_symlink() {
        return Err(format!("the view root is a link: {shown}"));
    }
    if !root_meta.is_dir() {
        return Err(format!("the view root is not a directory: {shown}"));
    }
    let mode = root_meta.permissions().mode();
    if mode & 0o2000 == 0 {
        return Err(format!("the view root has no setgid bit: {shown}"));
    }
    if mode & 0o007 != 0 {
        return Err(format!("the view root leaves bits to other: {shown}"));
    }
    if mode & 0o020 != 0 {
        return Err(format!("the view root is writable by its group: {shown}"));
    }
    let at = format!("{commit}^{{commit}}");
    let listed = command(&git(clone, &["ls-tree", "-r", "-z", "--full-tree", &at]))
        .stderr(Stdio::null())
        .output()
        .map_err(|e| format!("cannot list the tree: {e}"))?;
    if !listed.status.success() {
        return Err(format!("no commit {commit} in {}", clone.display()));
    }
    // Only a commit this clone holds is answered, from a view kept or new.
    let to = dir(root, commit, rules);
    if to.is_dir() {
        return Ok(to);
    }
    let tracked = narrow::tracked(&listed.stdout)?;
    let mut blobs = Blobs::open(clone)?;
    let mut targets = BTreeMap::new();
    for link in narrow::links(&tracked, rules) {
        let mut text = Vec::new();
        if blobs.read(&link.object, LINK_MAX, &mut text)? {
            if let Ok(t) = String::from_utf8(text) {
                targets.insert(link.path.clone(), t);
            }
        }
    }
    let placed = narrow::plan(&tracked, &targets, rules);
    let execs: BTreeSet<String> = placed
        .iter()
        .filter(|p| p.exec)
        .map(|p| p.path.clone())
        .collect();
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = root.join(format!(
        ".{}.{}.{n}",
        name.unwrap_or_default(),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let written = mkdir(&tmp, false)
        .map_err(|e| format!("cannot make {}: {e}", tmp.display()))
        .and_then(|()| placed.iter().try_for_each(|p| write(&mut blobs, &tmp, p)))
        .and_then(|()| set_modes(&tmp, "", &execs))
        .and_then(|()| check_group(&tmp, root_meta.gid()));
    drop(blobs);
    if let Err(e) = written {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    match fs::rename(&tmp, &to) {
        Ok(()) => Ok(to),
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp);
            // Another prepare of the same view came first.
            to.is_dir()
                .then_some(to.clone())
                .ok_or_else(|| format!("cannot place {}: {e}", to.display()))
        }
    }
}

/// A directory made under the work directory, its parents too when `all`,
/// at [`DIR_MODE`] for a start: the writer owns what it makes and can
/// always write into it whatever the start says, and [`set_modes`] sets
/// the mode for good after the whole view is written.
fn mkdir(path: &Path, all: bool) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(all)
        .mode(DIR_MODE)
        .create(path)
}

/// One placed file written under `tmp`, new, at [`FILE_MODE`] or
/// [`EXEC_MODE`] for a start, which [`set_modes`] replaces with the file's
/// mode for good once the whole view is written.
fn write(blobs: &mut Blobs, tmp: &Path, p: &narrow::Placed) -> Result<(), String> {
    let path = tmp.join(&p.path);
    let fail = |e: io::Error| format!("cannot write {}: {e}", super::quoted(&p.path));
    if let Some(parent) = path.parent() {
        mkdir(parent, true).map_err(fail)?;
    }
    let mode = if p.exec { EXEC_MODE } else { FILE_MODE };
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(mode)
        .open(&path)
        .map_err(fail)?;
    if !blobs.read(&p.object, u64::MAX, &mut file)? {
        return Err(format!("blob of {} too long", super::quoted(&p.path)));
    }
    file.flush().map_err(fail)
}

/// The mode pass, run when every placed file is written and nothing more
/// will be written under `tmp`: the whole tree as it stands on disk, the
/// intermediate directories `create_dir_all` made included, walked deepest
/// entries first with every directory set to [`DIR_MODE`] and every file
/// to [`FILE_MODE`], or to [`EXEC_MODE`] where [`prepare`] placed it as an
/// executable. The view holds no links, so a link met here is an error,
/// and none is followed.
fn set_modes(at: &Path, rel: &str, execs: &BTreeSet<String>) -> Result<(), String> {
    let fail = |e: io::Error| format!("cannot set the modes of {}: {e}", at.display());
    for entry in fs::read_dir(at).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = if rel.is_empty() {
            name.clone()
        } else {
            format!("{rel}/{name}")
        };
        let child = entry.path();
        let kind = fs::symlink_metadata(&child).map_err(fail)?.file_type();
        if kind.is_symlink() {
            return Err(format!("the view holds a link: {}", super::quoted(&path)));
        }
        if kind.is_dir() {
            set_modes(&child, &path, execs)?;
            fs::set_permissions(&child, fs::Permissions::from_mode(DIR_MODE)).map_err(fail)?;
        } else if kind.is_file() {
            let mode = if execs.contains(&path) {
                EXEC_MODE
            } else {
                FILE_MODE
            };
            fs::set_permissions(&child, fs::Permissions::from_mode(mode)).map_err(fail)?;
        } else {
            return Err(format!(
                "the view holds neither a file nor a directory: {}",
                super::quoted(&path)
            ));
        }
    }
    fs::set_permissions(at, fs::Permissions::from_mode(DIR_MODE)).map_err(fail)
}

/// The group pass, run after [`set_modes`] and before the rename: every
/// entry under `at`, and `at` itself, must carry the group `want`, which
/// the setgid root gives to everything made under it. A link met here is
/// an error, as in [`set_modes`].
fn check_group(at: &Path, want: u32) -> Result<(), String> {
    let shown = at.display();
    let meta = fs::symlink_metadata(at).map_err(|e| format!("cannot read {shown}: {e}"))?;
    if meta.file_type().is_symlink() {
        return Err(format!("the view holds a link: {shown}"));
    }
    if meta.gid() != want {
        return Err(format!(
            "the root's group did not pass to the view: {shown}"
        ));
    }
    if meta.is_dir() {
        for entry in fs::read_dir(at).map_err(|e| format!("cannot read {shown}: {e}"))? {
            let child = entry
                .map_err(|e| format!("cannot read {shown}: {e}"))?
                .path();
            check_group(&child, want)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
