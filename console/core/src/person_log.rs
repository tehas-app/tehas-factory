//! The writes that dev sessions sent in a person's name: one line each in
//! `state/person-writes.log` of the home, a file of the host's that no
//! container is given. The line's words are the caller's
//! (tehas_forge_supervise::person); this holds the file: a plain file of
//! mode 600, no link followed at its name, and never past [`MAX`] bytes,
//! where its oldest half makes room.

use std::fs::{File, OpenOptions, Permissions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::home::{Home, State};
use crate::lock::Held;

/// The most bytes the log holds.
pub const MAX: u64 = 1 << 20;

/// How often its lock is tried, and how long apart: a write in a person's
/// name waits no longer for its line.
const TRIES: u32 = 10;
const APART: Duration = Duration::from_millis(20);

/// Where the log is kept.
pub fn path(home: &Path) -> PathBuf {
    Home::new(home).state(State::PersonWrites)
}

/// Add `line` to the log of `home`, a line break in it made a space.
pub fn append(home: &Path, line: &str) -> io::Result<()> {
    append_within(home, line, MAX)
}

fn append_within(home: &Path, line: &str, max: u64) -> io::Result<()> {
    let path = path(home);
    let line = format!("{}\n", line.replace(['\n', '\r'], " "));
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let open = || {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .custom_flags(flags.bits() as i32)
            .open(&path)
    };
    let mut file = open()?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a plain file",
        ));
    }
    let _held = held(open()?)?;
    if file.metadata()?.permissions().mode() & 0o7777 != 0o600 {
        file.set_permissions(Permissions::from_mode(0o600))?;
    }
    let len = file.metadata()?.len();
    if len.saturating_add(line.len() as u64) > max {
        keep_newest(&mut file, len, max / 2)?;
    }
    file.seek(SeekFrom::End(0))?;
    file.write_all(line.as_bytes())
}

/// The lock of the log, tried for a moment: two sessions write one log.
fn held(mut file: File) -> io::Result<Held> {
    for _ in 0..TRIES {
        match Held::try_take(file) {
            Ok(held) => return Ok(held),
            Err((_, back)) => file = back,
        }
        std::thread::sleep(APART);
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "another session holds it",
    ))
}

/// The last `most` bytes of the file, from the start of a line, moved to
/// its start, and the rest cut off.
fn keep_newest(file: &mut File, len: u64, most: u64) -> io::Result<()> {
    file.seek(SeekFrom::Start(len.saturating_sub(most)))?;
    let mut tail = Vec::new();
    Read::by_ref(file).take(most).read_to_end(&mut tail)?;
    let from = tail
        .iter()
        .position(|b| *b == b'\n')
        .map_or(tail.len(), |i| i + 1);
    let tail = &tail[from..];
    file.seek(SeekFrom::Start(0))?;
    file.write_all(tail)?;
    file.set_len(tail.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::fs;

    fn home(name: &str) -> TestDir {
        let d = TestDir::new(name);
        fs::create_dir_all(path(d.path()).parent().unwrap()).unwrap();
        d
    }

    #[test]
    fn a_line_is_added_to_a_file_of_the_owner_alone() {
        let d = home("person-log");
        append(d.path(), "one").unwrap();
        fs::set_permissions(path(d.path()), Permissions::from_mode(0o644)).unwrap();
        append(d.path(), "two\nthree").unwrap();
        assert_eq!(
            fs::read_to_string(path(d.path())).unwrap(),
            "one\ntwo three\n"
        );
        let mode = fs::metadata(path(d.path())).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    /// Past its bound the newest lines stay, each whole.
    #[test]
    fn the_log_keeps_its_newest_lines_within_its_bound() {
        let d = home("person-log-bound");
        for n in 0..200 {
            append_within(d.path(), &format!("line {n:04}"), 256).unwrap();
            assert!(fs::metadata(path(d.path())).unwrap().len() <= 256, "{n}");
        }
        let text = fs::read_to_string(path(d.path())).unwrap();
        assert!(text.ends_with("line 0198\nline 0199\n"), "{text}");
        assert!(text.lines().all(|l| l.len() == 9), "{text}");
        assert!(text.lines().count() > 5, "{text}");
    }

    /// A link at its name is not followed, to a file or to none, and
    /// nothing that is no plain file is written or waited on.
    #[test]
    fn no_link_is_followed_and_nothing_but_a_plain_file_is_written() {
        let d = home("person-log-link");
        let other = d.path().join("other");
        fs::write(&other, "kept").unwrap();
        std::os::unix::fs::symlink(&other, path(d.path())).unwrap();
        assert!(append(d.path(), "x").is_err());
        assert_eq!(fs::read_to_string(&other).unwrap(), "kept");
        fs::remove_file(&other).unwrap();
        assert!(append(d.path(), "x").is_err());
        assert!(!other.exists(), "made through the link");
        fs::remove_file(path(d.path())).unwrap();
        fs::create_dir(path(d.path())).unwrap();
        assert!(append(d.path(), "x").is_err());
    }

    /// A lock another holds is waited for a moment and no longer.
    #[test]
    fn a_held_log_is_an_error_and_no_wait_without_end() {
        let d = home("person-log-held");
        append(d.path(), "one").unwrap();
        let held = Held::take(File::open(path(d.path())).unwrap()).unwrap();
        assert!(append(d.path(), "two").is_err());
        drop(held);
        append(d.path(), "three").unwrap();
        assert_eq!(fs::read_to_string(path(d.path())).unwrap(), "one\nthree\n");
    }
}
