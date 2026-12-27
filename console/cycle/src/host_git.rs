//! git as the host runs it over commits nobody has read: what every call is
//! pinned to, and how large a tree may be before a call writes it to the disk.
//! `merge` lays out a merge with it; `finish` takes its pins from here.

use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What every call of git is pinned to: no hooks and no fsmonitor, both of them
/// programs a config can name. They are `args` and not the environment, so a
/// case can see that a call was given them.
pub const PINS: [&str; 4] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
];

/// Attributes read from an empty tree and from no file of the account: a commit
/// names a filter, a merge driver or an encoding for its own files in
/// `.gitattributes`, and the config of the host says which program a name
/// starts. What is left is `info/attributes` of the repository, which git reads
/// in any case ([`own_attributes`]), and the system's file, which is the host's.
pub const NO_ATTRIBUTES: [&str; 3] = [
    "--attr-source=4b825dc642cb6eb9a060e54bf8d69288fbee4904",
    "-c",
    "core.attributesFile=/dev/null",
];

/// The most a tree may hold. This project's own is 4 509 files and 62 MB, its
/// largest file 2 MB.
pub const MOST_ENTRIES: u64 = 50_000;
pub const MOST_BYTES: u64 = 512 << 20;

/// The longest line of a listing that is read: a path of 4096 bytes is the
/// longest the kernel takes.
const LONGEST_LINE: u64 = 8 * 1024;

/// What a call answered.
pub struct Said {
    pub rc: i32,
    pub out: Vec<u8>,
    pub err: Vec<u8>,
}

/// The most of a call's error stream that is kept.
const KEPT_ERR: u64 = 64 * 1024;

/// Run `cmd` and take what it prints, None when that is more than `most` bytes:
/// its pipe is closed then, which ends it, and nothing past the bound is held.
pub fn answered(mut cmd: Command, most: u64) -> io::Result<Option<Said>> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let err = child.stderr.take();
    let reader = std::thread::spawn(move || {
        let mut kept = vec![];
        if let Some(mut err) = err {
            let _ = err.by_ref().take(KEPT_ERR).read_to_end(&mut kept);
            let _ = io::copy(&mut err, &mut io::sink());
        }
        kept
    });
    let mut out = vec![];
    if let Some(from) = child.stdout.take() {
        from.take(most + 1).read_to_end(&mut out)?;
    }
    let over = out.len() as u64 > most;
    let rc = child.wait()?.code().unwrap_or(-1);
    let err = reader.join().unwrap_or_default();
    Ok((!over).then_some(Said { rc, out, err }))
}

/// Why a tree is not taken.
#[derive(Debug, PartialEq)]
pub enum NoTree {
    /// It is larger than a tree may be, in words that name no path.
    Large(String),
    /// Its listing could not be read.
    Unread,
}

/// Whether the tree of `commit` in `repo` is within [`MOST_ENTRIES`] and
/// [`MOST_BYTES`]. Asked before anything writes it out or reads it into an
/// index: a few objects of some kilobytes can name a tree of many gigabytes. The
/// listing is read as it comes and none of it is kept.
pub fn fits(repo: &Path, commit: &str) -> Result<(), NoTree> {
    fits_in(repo, commit, MOST_ENTRIES, MOST_BYTES)
}

fn fits_in(repo: &Path, commit: &str, entries: u64, bytes: u64) -> Result<(), NoTree> {
    let mut child = crate::conflict::bounded_git("timeout")
        .args(PINS)
        .args(["--no-replace-objects", "-C"])
        .arg(repo)
        .args(["ls-tree", "-r", "-l", "-z", "--full-tree", commit])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NoTree::Unread)?;
    let judged = match child.stdout.take() {
        Some(out) => counted(BufReader::new(out), entries, bytes),
        None => Err(NoTree::Unread),
    };
    let ended = child.wait().is_ok_and(|s| s.success());
    judged?;
    if ended {
        Ok(())
    } else {
        Err(NoTree::Unread)
    }
}

/// Count a listing of `git ls-tree -r -l -z` until it ends or passes a bound.
fn counted(mut from: impl BufRead, entries: u64, bytes: u64) -> Result<(), NoTree> {
    let (mut files, mut size, mut line) = (0, 0u64, vec![]);
    loop {
        line.clear();
        let mut one = from.by_ref().take(LONGEST_LINE);
        let read = one.read_until(0, &mut line).map_err(|_| NoTree::Unread)?;
        if read == 0 {
            return Ok(());
        }
        if line.pop() != Some(0) {
            return Err(match read as u64 {
                LONGEST_LINE => NoTree::Large("a path of its tree is too long".into()),
                _ => NoTree::Unread,
            });
        }
        let meta = line.split(|b| *b == b'\t').next().unwrap_or_default();
        let meta = std::str::from_utf8(meta).map_err(|_| NoTree::Unread)?;
        let of = meta.split_whitespace().nth(3).ok_or(NoTree::Unread)?;
        // A submodule has no size here and writes no file.
        let of: u64 = match of {
            "-" => 0,
            of => of.parse().map_err(|_| NoTree::Unread)?,
        };
        files += 1;
        size = size.saturating_add(of);
        if files > entries {
            return Err(NoTree::Large(format!(
                "its tree has more than {entries} files"
            )));
        }
        if size > bytes {
            let mib = bytes >> 20;
            return Err(NoTree::Large(format!(
                "the files of its tree are more than {mib} MiB"
            )));
        }
    }
}

/// The repository's own `info/attributes`, when it says anything. No option of
/// git leaves it unread, so a caller that must have no attributes stops at it.
pub fn own_attributes(git_path: PathBuf) -> bool {
    match std::fs::read(git_path) {
        Ok(text) => text
            .split(|b| *b == b'\n')
            .map(<[u8]>::trim_ascii)
            .any(|l| !l.is_empty() && !l.starts_with(b"#")),
        Err(e) => e.kind() != io::ErrorKind::NotFound,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn line(size: &str, path: &str) -> String {
        format!("100644 blob {ID} {size:>7}\t{path}\0")
    }

    #[test]
    fn a_listing_is_counted_until_it_is_too_large() {
        let count = |text: &str| counted(text.as_bytes(), 3, 100);
        let three = [line("50", "a"), line("50", "b\tc"), line("-", "sub")].concat();
        assert_eq!(count(&three), Ok(()));
        assert_eq!(count(""), Ok(()));
        let large = |text: &str, part: &str| match count(text) {
            Err(NoTree::Large(why)) => assert!(why.contains(part), "{why}"),
            other => panic!("{part}: {other:?}"),
        };
        large(&format!("{three}{}", line("0", "d")), "more than 3 files");
        large(&[line("50", "a"), line("51", "b")].concat(), "MiB");
        large(&line(&u64::MAX.to_string(), "a").repeat(2), "MiB");
        large(&line("1", &"p".repeat(9000)), "too long");
        // What cannot be read is no small tree.
        for bad in [
            &three[..three.len() - 1],
            "100644 blob\ta\0",
            "a b c x\tp\0",
        ] {
            assert_eq!(count(bad), Err(NoTree::Unread), "{bad:?}");
        }
        // The rest of a listing that is too large is not read.
        let mut left = io::Cursor::new(line("0", "a").repeat(1000));
        assert!(counted(&mut left, 3, 100).is_err());
        assert!(left.position() < 500, "{}", left.position());
    }

    #[test]
    fn an_answer_past_its_bound_is_not_held() {
        let said = |script: &str, most| {
            let mut cmd = Command::new("timeout");
            cmd.args(["-k", "5", "20", "sh", "-c", script]);
            answered(cmd, most).unwrap()
        };
        let one = said("echo out; echo err >&2; exit 3", 4).unwrap();
        assert_eq!(
            (one.rc, &one.out[..], &one.err[..]),
            (3, &b"out\n"[..], &b"err\n"[..])
        );
        assert!(said("exec cat /dev/zero", 1000).is_none());
        let loud = said("head -c 300000 /dev/zero >&2", 10).unwrap();
        assert_eq!((loud.rc, loud.err.len() as u64), (0, KEPT_ERR));
    }
}
