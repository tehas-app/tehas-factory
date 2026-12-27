//! The branch that is checked out in a folder, read from git's own files: the
//! program starts no other.

use std::io::{self, ErrorKind};
use std::path::Path;

use tehas_ports::Branch;

use crate::file;

/// More than any file that is read here holds.
const MOST: u64 = 64 << 10;

/// The branch of the repository that `folder` is in, or why there is none to
/// name. As git does, the nearest folder above that has a repository is the
/// one, and a file `.git` names the folder of a linked worktree.
pub fn branch(folder: &Path) -> Result<Branch, String> {
    for at in folder.ancestors() {
        let git = at.join(".git");
        let head = match text(&git.join("HEAD")) {
            Err(why) if why.kind() == ErrorKind::NotFound => continue,
            Err(why) if why.kind() == ErrorKind::NotADirectory => linked(at, &git)?,
            head => head.map_err(|why| format!("cannot read git's HEAD: {why}"))?,
        };
        let Some(name) = head.trim_end().strip_prefix("ref:") else {
            return Err("not on any branch".to_string());
        };
        // A repository of another ref format has a name here that is none.
        let name = name.trim_start().strip_prefix("refs/heads/");
        return name
            .and_then(|name| Branch::new(name).ok())
            .ok_or_else(|| "git's HEAD names no branch".to_string());
    }
    Err("not a git repository".to_string())
}

/// The HEAD of the worktree at `at`, whose `.git` is the file `git`.
fn linked(at: &Path, git: &Path) -> Result<String, String> {
    let named = text(git).map_err(|why| format!("cannot read .git: {why}"))?;
    let Some(dir) = named.trim_end().strip_prefix("gitdir: ") else {
        return Err("the file .git names no repository".to_string());
    };
    text(&at.join(dir).join("HEAD")).map_err(|why| format!("cannot read git's HEAD: {why}"))
}

fn text(path: &Path) -> io::Result<String> {
    let bytes = file::read(path, MOST)?;
    String::from_utf8(bytes).map_err(|_| ErrorKind::InvalidData.into())
}
