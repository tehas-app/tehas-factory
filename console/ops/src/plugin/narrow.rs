//! The narrow repository view written (plugin spec 2.0.0, part 1.5 H1 and
//! part 5): the files `tehas_core::plugin::narrow` places, read from the
//! clone's objects at one commit, into a new directory under `root` that
//! the operator's user can read. Nothing of `.git/`, the work tree or the
//! clone's config reaches it. git runs with no config but the repository's,
//! `safe.directory` the clone alone, no hooks and no replaced objects.

use super::exec::{command, local_git as git, Blobs};
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use tehas_core::grammar::commit_id;
use tehas_core::plugin::narrow::{self, Rules, LINK_MAX};
use tehas_core::sum::sha256_hex;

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
    let written = mkdir(root, true)
        .and_then(|()| mkdir(&tmp, false))
        .map_err(|e| format!("cannot make {}: {e}", tmp.display()))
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

/// A directory made with mode 0755, its parents too when `all`.
fn mkdir(path: &Path, all: bool) -> io::Result<()> {
    fs::DirBuilder::new()
        .recursive(all)
        .mode(0o755)
        .create(path)
}

/// One placed file written under `tmp`, new, 0644 or 0755.
fn write(blobs: &mut Blobs, tmp: &Path, p: &narrow::Placed) -> Result<(), String> {
    let path = tmp.join(&p.path);
    let fail = |e: io::Error| format!("cannot write {}: {e}", super::quoted(&p.path));
    if let Some(parent) = path.parent() {
        mkdir(parent, true).map_err(fail)?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(if p.exec { 0o755 } else { 0o644 })
        .open(&path)
        .map_err(fail)?;
    if !blobs.read(&p.object, u64::MAX, &mut file)? {
        return Err(format!("blob of {} too long", super::quoted(&p.path)));
    }
    file.flush().map_err(fail)
}

#[cfg(test)]
#[path = "narrow_tests.rs"]
mod tests;
