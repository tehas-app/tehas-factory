//! The commits that each tree of an issue started from, by the host's own word. The
//! workspace has refs of its own for it, and a container writes those. The cleaner asks
//! it what of a tree is the project's: `state/cycles/<issue>.started-from`.
//!
//! An entry is of one tree, told by its inode and time of birth, so it goes with a tree
//! that a retry sets aside, and no tree is judged by the start of another. It goes when
//! its tree is gone, and no start, stop or end clears it before.

use crate::cycle_notes::Note;
use crate::file::{read_regular, write_atomic, ReadError, Temp};
use crate::grammar::commit_id;
use crate::home::Home;
use crate::issue_folders::{tree_at, Folders, Tree};
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The most that is read of a record.
const MOST: u64 = 1 << 20;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Start {
    tree: Tree,
    commits: Vec<String>,
}

fn file_of(home: &Path, issue: u64) -> PathBuf {
    Home::new(home).cycle_note(issue, Note::StartedFrom)
}

fn all(home: &Path, issue: u64) -> Result<Vec<Start>, String> {
    let bytes = match read_regular(&file_of(home, issue), MOST) {
        Ok((bytes, _)) => bytes,
        Err(ReadError::Io(e)) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err("the record of its start cannot be read".into()),
    };
    serde_json::from_slice(&bytes).map_err(|_| "the record of its start is broken".into())
}

/// Those that `tree`, a tree of `issue`, started from: the tip that was cloned, and for a
/// refresh the head of its pull request too. Err: why it cannot be told.
pub fn read(home: &Path, issue: u64, tree: &Path) -> Result<Vec<String>, String> {
    let is = tree_at(tree).ok_or("its folder cannot be told from another one")?;
    let own = all(home, issue)?.into_iter().find(|start| start.tree == is);
    let commits = own.map(|start| start.commits).unwrap_or_default();
    match commits.is_empty() || commits.iter().any(|c| !commit_id(c)) {
        true => Err("no commit is on record that it started from".into()),
        false => Ok(commits),
    }
}

/// Puts on record that `tree`, one of `folders`, started from `commits`. One that is no
/// commit is an error, and nothing is written.
pub fn keep(home: &Path, folders: &Folders, tree: &Path, commits: &[&str]) -> Result<(), String> {
    if let Some(bad) = commits.iter().find(|c| !commit_id(c)) {
        return Err(format!("{bad:?} is no commit"));
    }
    let is = tree_at(tree).ok_or("the file system has no time of birth")?;
    // One that cannot be read says nothing of any tree, and is written anew.
    let mut starts = all(home, folders.issue()).unwrap_or_default();
    if let Ok(trees) = folders.trees() {
        let there: Vec<Tree> = trees.iter().filter_map(|t| tree_at(t)).collect();
        starts.retain(|start| there.contains(&start.tree));
    }
    starts.retain(|start| start.tree != is);
    starts.push(Start {
        tree: is,
        commits: commits.iter().map(|c| c.to_string()).collect(),
    });
    let file = file_of(home, folders.issue());
    let text = serde_json::to_vec(&starts).map_err(|e| e.to_string())?;
    write_atomic(&file, &text, 0o600, &Temp::Pid).map_err(|e| format!("{}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cycle_notes;
    use crate::testdir::TestDir;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    /// The harm: a tree is judged by the start of another one, and what was its own goes.
    #[test]
    fn a_start_is_of_one_tree_goes_with_it_and_outlives_every_other() {
        let home = TestDir::new("started-from");
        fs::create_dir_all(Home::new(home.path()).cycles_dir()).unwrap();
        let folders = Folders::of(&home.join("work/widget").display().to_string(), "", 7);
        let (ws, commit) = (folders.workspace(), |n: usize| format!("{n:040x}"));
        let read = |tree: &Path| read(home.path(), 7, tree);
        let mut aside = Vec::new();
        for n in 0..12 {
            fs::create_dir_all(ws).unwrap();
            assert!(read(ws).is_err(), "{n}: another tree's start is its own");
            keep(home.path(), &folders, ws, &[&commit(n), &commit(n + 100)]).unwrap();
            let (_, to) = folders.of_a_start(1000 + n as u64);
            fs::rename(ws, &to).unwrap();
            aside.push(to);
        }
        for (n, tree) in aside.iter().enumerate() {
            assert_eq!(read(tree).unwrap(), [commit(n), commit(n + 100)]);
        }
        // Kept again it stands once, and what is gone is off the record.
        fs::remove_dir(&aside[0]).unwrap();
        keep(home.path(), &folders, &aside[1], &[&commit(5)]).unwrap();
        assert_eq!(read(&aside[1]).unwrap(), [commit(5)]);
        assert_eq!(all(home.path(), 7).unwrap().len(), 11);
        assert!(keep(home.path(), &folders, &aside[1], &["HEAD"]).is_err());
        assert_eq!(read(&aside[1]).unwrap(), [commit(5)]);
        assert!(super::read(home.path(), 8, &aside[1]).is_err());
        assert!(!cycle_notes::is_note(Note::StartedFrom.as_ref()));
    }

    #[test]
    fn a_record_that_is_no_whole_one_says_nothing_and_is_written_anew() {
        let home = TestDir::new("started-from-broken");
        fs::create_dir_all(Home::new(home.path()).cycles_dir()).unwrap();
        let folders = Folders::of(&home.join("work/widget").display().to_string(), "", 7);
        let (ws, file) = (folders.workspace(), file_of(home.path(), 7));
        fs::create_dir_all(ws).unwrap();
        let commit = "a".repeat(40);
        keep(home.path(), &folders, ws, &[&commit]).unwrap();
        let whole = fs::read_to_string(&file).unwrap();
        let no_commit = whole.replace(&commit, "main");
        for text in ["", "{}", &whole[..whole.len() - 2], &no_commit] {
            fs::write(&file, text).unwrap();
            assert!(read(home.path(), 7, ws).is_err(), "{text}");
        }
        fs::remove_file(&file).unwrap();
        let why = read(home.path(), 7, ws).unwrap_err();
        assert_eq!(why, "no commit is on record that it started from");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &file,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
            0,
        )
        .unwrap();
        let unread = "the record of its start cannot be read";
        assert_eq!(read(home.path(), 7, ws).unwrap_err(), unread);
        // One that is there and cannot be opened is no record that is not there.
        fs::remove_file(&file).unwrap();
        fs::write(&file, &whole).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        assert_eq!(read(home.path(), 7, ws).unwrap_err(), unread);
        keep(home.path(), &folders, ws, &[&commit]).unwrap();
        assert_eq!(read(home.path(), 7, ws).unwrap(), [commit]);
    }
}
