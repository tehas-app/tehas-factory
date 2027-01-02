//! What a run reads of the branch before any of it is laid out: how much its
//! commits hold, and how much git-lfs would copy.
//!
//! The host's disk is every cycle's. So each tree that a call will
//! write out, or read into an index, is counted first ([`crate::host_git`]): the
//! commit the workspace stood at, and every commit of the branch, since a rebase
//! lays out each in turn. The default branch is the project's own and is taken
//! at any size, and a branch has the resolver's bounds on top of it.

use super::run::Why;
use crate::host_git::{
    answered, answered_in, fits_in, read_by, Halt, Limit, NoTree, Pace, Read, Room, MOST_BYTES,
};
use std::ffi::OsStr;
use std::io::{BufRead, ErrorKind, Read as _};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use tehas_core::file::{read_regular, ReadError};

/// The most one answer may say, a list of files at the longest.
const MOST_SAID: u64 = 64 << 20;

/// A repository in a folder that was made for it: git runs under its config, and
/// what it is asked is written into it, so it is never one that a cycle's
/// container wrote or that somebody else works in.
pub(crate) struct Own(PathBuf);

impl Own {
    /// `<dir>/repo`, a new folder for the caller to make the repository in. One
    /// that is there already is not taken.
    pub fn new(dir: &Path) -> Result<Own, String> {
        let repo = dir.join("repo");
        std::fs::create_dir(&repo).map_err(|e| format!("{}: {e}", repo.display()))?;
        Ok(Own(repo))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

/// The run's repository as it is read, under one time for all of it.
pub(crate) struct Look<'a> {
    pub repo: &'a Path,
    pace: Pace<'a>,
}

impl<'a> Look<'a> {
    pub fn new(own: &'a Own, stop: &'a AtomicBool) -> Look<'a> {
        Look {
            repo: own.path(),
            pace: Pace::new(super::cmd::BOUND, stop),
        }
    }

    fn check(&self) -> Result<(), Why> {
        self.pace.check().map_err(|halt| match halt {
            Halt::Stopped => Why::new("the branch was not read to its end"),
            Halt::Late => Why::new("the branch takes too long to be read"),
        })
    }

    /// What git answers to `what` with `words`, given `input` to read. None when it fails or
    /// says more than a run reads.
    pub fn says(
        &self,
        what: Read,
        words: &[&str],
        input: Option<&str>,
    ) -> Result<Option<Vec<u8>>, Why> {
        self.read(&[], what, words, input)
    }

    /// [`Look::says`] with words `first`, before those of the call.
    pub fn read(
        &self,
        first: &[&str],
        what: Read,
        words: &[&str],
        input: Option<&str>,
    ) -> Result<Option<Vec<u8>>, Why> {
        let cmd = self.asks(first, what, words, input)?;
        let said = answered(cmd, MOST_SAID, &self.pace).map_err(not_run)?;
        self.check()?;
        let more = said.as_ref().filter(|s| s.rc != 0);
        if let Some(why) = more.and_then(|s| Why::of_memory(&String::from_utf8_lossy(&s.err))) {
            return Err(why);
        }
        Ok(said.filter(|s| s.rc == 0).map(|s| s.out))
    }

    /// The call of `what`, which reads `input`.
    fn asks(
        &self,
        first: &[&str],
        what: Read,
        words: &[&str],
        input: Option<&str>,
    ) -> Result<Command, Why> {
        self.call(first, what.words(), words, input.map(str::as_bytes))
    }

    /// A call of `verb`, with words `first` before it.
    fn call(
        &self,
        first: &[&str],
        verb: &[&str],
        words: &[&str],
        input: Option<&[u8]>,
    ) -> Result<Command, Why> {
        self.check()?;
        let mut cmd = self.pace.git(self.repo);
        cmd.args(first).args(verb).args(words);
        if let Some(text) = input {
            let file = self.repo.join(".git/asked");
            let open = std::fs::write(&file, text).and_then(|()| std::fs::File::open(&file));
            let open = open.map_err(|e| Why::new(format!("{}: {e}", file.display())))?;
            cmd.stdin(Stdio::from(open));
        }
        Ok(cmd)
    }

    /// The first `most` bytes of each file of `ids`. The rest is read and not held.
    /// None when git does not answer for each.
    pub fn starts(&self, ids: &[&str], most: usize) -> Result<Option<Vec<Vec<u8>>>, Why> {
        let input: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let cmd = self.asks(&[], Read::Objects, &["--batch"], Some(&input))?;
        let all = |from: &mut dyn BufRead| ids.iter().map(|id| start(from, id, most)).collect();
        let starts = read_by(cmd, &self.pace, all).map_err(not_run)?;
        self.check()?;
        Ok(starts)
    }

    /// Have the submodules of the index taken as they stand in it: a finish has no
    /// look into a repository of the workspace.
    pub fn leave_submodules(&self, limit: &Limit) -> Result<(), Why> {
        let unread = || Why::new("the submodules of the workspace could not be left alone");
        let cmd = self.asks(&[], Read::Files, &["--stage", "-z"], None)?;
        let all = |from: &mut dyn BufRead| {
            let (mut names, mut line) = (vec![], vec![]);
            while from.read_until(0, &mut line)? > 0 {
                let tab = line.iter().position(|b| *b == b'\t');
                if let (true, Some(tab)) = (line.starts_with(b"160000 "), tab) {
                    names.extend_from_slice(&line[tab + 1..]);
                }
                line.clear();
            }
            Ok(names)
        };
        let names = read_by(cmd, &self.pace, all).map_err(not_run)?;
        self.check()?;
        let names = names.ok_or_else(unread)?;
        if names.is_empty() {
            return Ok(());
        }
        let words = ["-z", "--assume-unchanged", "--stdin"];
        let cmd = self.call(&[], &["update-index"], &words, Some(&names))?;
        let done = answered_in(cmd, MOST_SAID, &self.pace, Some(limit.watch()));
        self.check()?;
        match done.map_err(not_run)? {
            Some(Some(said)) if said.rc == 0 => Ok(()),
            _ => Err(unread()),
        }
    }

    /// Whether git-lfs has its settings from the workspace's `.lfsconfig` alone, as
    /// the file stands there and as `commit` holds it.
    pub fn lfs_config_alone(&self, workspace: &Path, commit: &str) -> Result<(), Why> {
        let other = || {
            Err(Why::new(format!(
                "the workspace's {LFS_CONFIG} takes settings from another file, which a finish does not read. The workspace stays"
            )))
        };
        match read_regular(&workspace.join(LFS_CONFIG), LFS_CONFIG_MOST) {
            Ok((text, _)) if alone(&text) => {}
            Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => {}
            _ => return other(),
        }
        let listed = self.says(Read::Tree, &["--full-tree", commit, LFS_CONFIG], None)?;
        let listed = listed.ok_or_else(|| Why::new("the workspace's commit could not be read"))?;
        if listed.is_empty() {
            return Ok(());
        }
        let plain = listed.starts_with(b"100");
        let name = format!("{commit}:{LFS_CONFIG}");
        let held = self.says(Read::Objects, &["blob", &name], None)?;
        match held {
            Some(text) if plain && alone(&text) => Ok(()),
            _ => other(),
        }
    }

    /// The bytes that the disk has free, or a number that is no large one.
    pub fn free(&self) -> u64 {
        crate::scratch::free(self.repo).unwrap_or(MOST_BYTES)
    }

    fn judged<T>(&self, what: &str, tree: Result<T, NoTree>) -> Result<T, Why> {
        self.check()?;
        tree.map_err(|no| match no {
            NoTree::Large(why) => Why::new(format!(
                "{what} is too large to be laid out on the host: {why}. The workspace stays"
            )),
            NoTree::Unread => Why::new(format!("the files of {what} could not be listed")),
        })
    }

    /// The room a branch over `onto` has.
    pub fn room(&self, onto: &str) -> Result<Room, Why> {
        self.judged(
            "the default branch",
            Room::beside(self.repo, onto, &self.pace),
        )
    }

    pub fn fits(&self, what: &str, commit: &str, room: Room) -> Result<(), Why> {
        self.judged(what, fits_in(self.repo, commit, room, &self.pace))
    }

    /// Each commit of `kept` over `onto` within `room`.
    pub fn each_fits(&self, onto: &str, kept: &str, room: Room) -> Result<(), Why> {
        let commits = self
            .says(Read::Commits, &[kept, "--not", onto], None)?
            .ok_or_else(|| Why::new("the commits of the branch could not be listed"))?;
        for commit in String::from_utf8_lossy(&commits).lines() {
            self.fits("a commit of the branch", commit, room)?;
        }
        Ok(())
    }

    /// Whether the disk has room for what git-lfs copies when the files of the
    /// workspace are read against the commit: each file that is its by the
    /// attributes, whole. The room those copies take.
    pub fn copies_fit(&self, workspace: &Path) -> Result<Room, Why> {
        let tree = format!("--work-tree={}", workspace.display());
        let words = ["-z", "--", ":(top,attr:filter=lfs)"];
        let names = self
            .read(&[&tree], Read::Files, &words, None)?
            .ok_or_else(|| Why::new("the files of the workspace could not be listed"))?;
        let (mut files, mut bytes) = (0u64, 0u64);
        for name in names.split(|b| *b == 0).filter(|n| !n.is_empty()) {
            // A name is bytes: as text it would be the name of no file.
            match std::fs::symlink_metadata(workspace.join(OsStr::from_bytes(name))) {
                Ok(m) if m.is_file() => {
                    files += 1;
                    bytes = bytes.saturating_add(m.len());
                }
                Ok(_) => {}
                // Taken away since the commit, which the status will say.
                Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
                Err(e) => {
                    return Err(Why::new(format!(
                        "a file of the workspace that git-lfs would copy could not be read: {e}"
                    )))
                }
            }
        }
        let free = self.free();
        if bytes > free / 2 {
            return Err(Why::new(format!(
                "git-lfs would copy {} MiB of the workspace to read it, more than half of the {} MiB that are free. The workspace stays",
                bytes >> 20,
                free >> 20
            )));
        }
        // Each copy may have two folders of its own, and is made beside its place.
        let entries = files.saturating_mul(4);
        Ok(Room { entries, bytes })
    }
}

/// The settings of git-lfs that a project keeps in its tree, and the most of them
/// that are read.
const LFS_CONFIG: &str = ".lfsconfig";
const LFS_CONFIG_MOST: u64 = 1 << 16;

/// Whether a text of settings has no section that names another file.
fn alone(text: &[u8]) -> bool {
    let text = text.to_ascii_lowercase();
    !text.windows(8).any(|some| some == b"[include")
}

fn not_run(e: std::io::Error) -> Why {
    Why::new(format!("git could not be run: {e}"))
}

/// The next object of an answer of `cat-file --batch`, which is `id`: its first
/// `most` bytes.
fn start(mut from: &mut dyn BufRead, id: &str, most: usize) -> std::io::Result<Vec<u8>> {
    let other = || std::io::Error::from(ErrorKind::InvalidData);
    let mut head = vec![];
    (&mut from).take(200).read_until(b'\n', &mut head)?;
    let head = String::from_utf8(head).map_err(|_| other())?;
    let size = head.strip_prefix(id).and_then(|h| h.strip_prefix(" blob "));
    let size: u64 = size
        .and_then(|s| s.strip_suffix('\n')?.parse().ok())
        .ok_or_else(other)?;
    let mut text = vec![];
    (&mut from)
        .take(size.min(most as u64))
        .read_to_end(&mut text)?;
    // What is left of it, and the line end behind it.
    let left = size - text.len() as u64 + 1;
    let gone = std::io::copy(&mut (&mut from).take(left), &mut std::io::sink())?;
    if gone != left {
        return Err(other());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_of_a_batch_is_read_one_by_one() {
        let mut from: &[u8] = b"ab blob 3\na\nb\ncd blob 0\n\nef blob 5\n12345\n";
        let mut next = |id| start(&mut from, id, 4).unwrap();
        assert_eq!(next("ab"), b"a\nb");
        assert_eq!(next("cd"), b"");
        assert_eq!(next("ef"), b"1234");
        for no in ["", "ab missing\n", "ab blob 9\nx\n", "cd blob 1\nx\n"] {
            assert!(start(&mut no.as_bytes(), "ab", 4).is_err(), "{no}");
        }
    }
    use tehas_core::testdir::TestDir;

    #[test]
    fn what_is_asked_is_written_into_a_repository_of_its_own() {
        let d = TestDir::new("look");
        // The folder of the kept workspaces, where others work as well.
        std::fs::write(d.join("asked"), "of another").unwrap();
        let own = Own::new(d.path()).unwrap();
        assert!(Own::new(d.path()).is_err(), "it was there");
        let stop = AtomicBool::new(false);
        let look = Look::new(&own, &stop);
        let made = look
            .pace
            .git(d.path())
            .args(["init", "-q"])
            .arg(own.path())
            .status();
        assert!(made.unwrap().success());
        // git knows this one of itself.
        let empty = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
        let said = look.says(Read::Objects, &["--batch-check"], Some(empty));
        let want = format!("{empty} tree 0\n");
        assert_eq!(said.ok().flatten().unwrap(), want.as_bytes());
        let beside = std::fs::read_to_string(d.join("asked")).unwrap();
        assert_eq!(beside, "of another");
        assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 2);
    }
}
