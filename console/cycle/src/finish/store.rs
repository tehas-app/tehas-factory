//! What the objects of a kept workspace take on the disk, which is the measure of
//! what a fetch of them may bring, and whether its `.git` can be read at all: a
//! pipe there has no end. Nothing is opened and no link is followed.

use super::run::Why;
use crate::host_git::{Halt, Pace, Room, MOST_BYTES, MOST_ENTRIES};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The most entries that are read, and the time for them.
const MOST: u64 = 1_000_000;
const TIME: Duration = Duration::from_secs(120);

/// The room for what comes from the workspace: what its objects take, which the
/// disk holds already, and what any branch may bring.
pub(super) fn room(workspace: &Path, stop: &AtomicBool) -> Result<Room, Why> {
    room_in(workspace, &Pace::new(TIME, stop), MOST)
}

fn room_in(workspace: &Path, pace: &Pace, most: u64) -> Result<Room, Why> {
    let unread = |why: &str| {
        Why::new(format!(
            "the workspace's .git could not be counted: {why}. The workspace stays"
        ))
    };
    let (mut seen, mut bytes) = (0u64, 0u64);
    let mut todo = vec![];
    let git = workspace.join(".git");
    let objects = git.join("objects");
    // With no such folder the run says that there is no repository.
    if super::cmd::dir_exists(&git) {
        todo.push((git, false));
    }
    while let Some((dir, counts)) = todo.pop() {
        for entry in std::fs::read_dir(&dir).map_err(|e| unread(&e.to_string()))? {
            let entry = entry.map_err(|e| unread(&e.to_string()))?;
            let of = entry.metadata().map_err(|e| unread(&e.to_string()))?;
            seen += 1;
            if seen > most {
                return Err(unread(&format!("they are more than {most} files")));
            }
            pace.check().map_err(|halt| match halt {
                Halt::Stopped => unread("the run was stopped"),
                Halt::Late => unread("it takes too long"),
            })?;
            let kind = of.file_type();
            if kind.is_fifo() || kind.is_char_device() || kind.is_block_device() {
                return Err(unread("it holds a pipe or a device"));
            }
            if of.is_dir() {
                let path = entry.path();
                let counts = counts || path == objects;
                todo.push((path, counts));
            } else if counts {
                // What it takes and not what it says: a file can be all hole.
                bytes = bytes.saturating_add(of.blocks().saturating_mul(512));
            }
        }
    }
    Ok(Room {
        entries: MOST_ENTRIES,
        bytes: bytes.saturating_add(MOST_BYTES),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    #[test]
    fn a_count_that_is_not_finished_gives_no_room() {
        let d = TestDir::new("store");
        std::fs::create_dir_all(d.join(".git/objects/aa")).unwrap();
        let (go, over) = (AtomicBool::new(false), AtomicBool::new(true));
        let count = |left, stop, most| {
            let pace = Pace::new(Duration::from_secs(left), stop);
            room_in(d.path(), &pace, most).map_err(|w| w.why)
        };
        let hole = std::fs::File::create(d.join(".git/objects/aa/hole")).unwrap();
        hole.set_len(1 << 40).unwrap();
        // What is beside the objects is no part of them.
        let room = count(60, &go, 3).unwrap();
        assert!(room.bytes < MOST_BYTES + (1 << 20), "{room:?}");
        for (left, stop, most, word) in [
            (60, &go, 2, "more than 2 files"),
            (0, &go, 3, "too long"),
            (60, &over, 3, "stopped"),
        ] {
            let why = count(left, stop, most).unwrap_err();
            assert!(why.contains(word), "{why}");
        }
    }

    /// A reader of a pipe waits for one that writes, and nobody does.
    #[test]
    fn a_git_folder_with_a_pipe_is_not_read() {
        for at in ["packed-refs", "refs/heads/x", "objects/info/alternates"] {
            let d = TestDir::new("store-pipe");
            let pipe = d.join(".git").join(at);
            std::fs::create_dir_all(pipe.parent().unwrap()).unwrap();
            let count = || room(d.path(), &AtomicBool::new(false)).map_err(|w| w.why);
            assert!(count().is_ok(), "{at}");
            let mode = rustix::fs::Mode::RUSR;
            let kind = rustix::fs::FileType::Fifo;
            rustix::fs::mknodat(rustix::fs::CWD, &pipe, kind, mode, 0).unwrap();
            let why = count().unwrap_err();
            assert!(why.contains("a pipe or a device"), "{at}: {why}");
        }
    }

    /// Another folder's objects are not the workspace's.
    #[test]
    fn a_git_folder_that_is_a_link_counts_nothing() {
        let d = TestDir::new("store-link");
        std::fs::create_dir_all(d.join("other/objects")).unwrap();
        std::fs::write(d.join("other/objects/pack"), vec![1; 1 << 20]).unwrap();
        std::fs::create_dir(d.join("ws")).unwrap();
        std::os::unix::fs::symlink(d.join("other"), d.join("ws/.git")).unwrap();
        let bytes = room(&d.join("ws"), &AtomicBool::new(false))
            .ok()
            .unwrap()
            .bytes;
        assert_eq!(bytes, MOST_BYTES);
    }
}
