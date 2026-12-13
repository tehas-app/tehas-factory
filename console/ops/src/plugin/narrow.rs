//! The narrow repository view written (plugin spec 2.0.0, part 1.5 H1 and
//! part 5): the files `tehas_core::plugin::narrow` places, read from the
//! clone's objects at one commit, into a new directory under `root`. The
//! view is readable by its owner and the operator's group alone: every
//! directory of it is made at 02750, setgid kept so entries under it keep
//! the view root's group, and every file at 0640 or 0750, each mode set
//! after creation rather than left to the umask. Nothing of `.git/`, the
//! work tree or the clone's config reaches it. git runs with no config but
//! the repository's, `safe.directory` the clone alone, no hooks and no
//! replaced objects.

use super::exec::{command, local_git as git, Blobs};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use tehas_core::grammar::commit_id;
use tehas_core::plugin::narrow::{self, Rules, LINK_MAX};
use tehas_core::sum::sha256_hex;

/// The mode of every directory of the view: its owner and the operator's
/// group alone, and the setgid bit, so entries made under it keep the view
/// root's group.
const DIR_MODE: u32 = 0o2750;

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
pub fn prepare(clone: &Path, commit: &str, rules: &Rules, root: &Path) -> Result<PathBuf, String> {
    if !commit_id(commit) {
        return Err(format!("not a commit id: {}", super::quoted(commit)));
    }
    // The root is looked at as it stands: a link is refused before
    // anything of the view is read or written, so nothing goes through one.
    if let Ok(m) = fs::symlink_metadata(root) {
        if m.file_type().is_symlink() {
            return Err(format!("the view root is a link: {}", root.display()));
        }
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
    let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let tmp = root.join(format!(
        ".{}.{}.{n}",
        name.unwrap_or_default(),
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&tmp);
    let written = prepare_root(root)
        .and_then(|()| {
            mkdir(&tmp, false).map_err(|e| format!("cannot make {}: {e}", tmp.display()))
        })
        .and_then(|()| placed.iter().try_for_each(|p| write(&mut blobs, &tmp, p)));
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

/// The root the view is written under, ready to hold it: a directory made
/// at [`DIR_MODE`] when it is not there, one standing wider than that
/// (any other bit, or group write) narrowed to it, one already narrower
/// left as it stands. A link is refused by [`prepare`], never followed.
fn prepare_root(root: &Path) -> Result<(), String> {
    let shown = root.display();
    match fs::symlink_metadata(root) {
        Ok(m) if m.is_dir() => {
            if m.permissions().mode() & 0o7777 & !DIR_MODE != 0 {
                fs::set_permissions(root, fs::Permissions::from_mode(DIR_MODE))
                    .map_err(|e| format!("cannot narrow the view root {shown}: {e}"))?;
            }
            Ok(())
        }
        _ => mkdir(root, true).map_err(|e| format!("cannot make the view root {shown}: {e}")),
    }
}

/// A directory made at [`DIR_MODE`], its parents too when `all`. The mode
/// is set after creation, so the umask of the caller shapes nothing.
fn mkdir(path: &Path, all: bool) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(all)
        .mode(DIR_MODE)
        .create(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(DIR_MODE))
}

/// One placed file written under `tmp`, new, [`FILE_MODE`] or
/// [`EXEC_MODE`]. The mode is set on the open file, so the umask of the
/// caller shapes nothing.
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
    file.set_permissions(fs::Permissions::from_mode(mode))
        .map_err(fail)?;
    if !blobs.read(&p.object, u64::MAX, &mut file)? {
        return Err(format!("blob of {} too long", super::quoted(&p.path)));
    }
    file.flush().map_err(fail)
}

#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
