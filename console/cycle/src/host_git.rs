//! git as the host runs it over commits nobody has read: what every call is
//! pinned to, how much a tree may be before a call writes it to the disk, and
//! how long all of it may take. `merge` lays out a merge with it; `finish` takes
//! its pins from here.
//!
//! Three bounds, each over everything of its kind: what is written
//! ([`MOST_ENTRIES`], [`MOST_PARTS`], [`MOST_BYTES`]) is counted before the first
//! of it, the time is one [`Pace`] for every call and every loop, and a call of
//! git has [`MEMORY`].

use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What every call of git is pinned to: no hooks and no fsmonitor, both of them
/// programs a config can name. They are `args` and not the environment, so a
/// case can see that a call was given them.
pub const PINS: [&str; 4] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
];

/// No program of the config but git's own: attributes are read from an empty tree
/// and from no file of the account, the driver of a merge that no attribute names
/// is git's, and no signature of a commit is asked about. A commit
/// names a filter, a merge driver or an encoding for its own files in
/// `.gitattributes`, and the config of the host says which program a name
/// starts. What is left is `info/attributes` of the repository, which git reads
/// in any case ([`own_attributes`]), and the system's file, which is the host's.
pub const NO_ATTRIBUTES: [&str; 7] = [
    "--attr-source=4b825dc642cb6eb9a060e54bf8d69288fbee4904",
    "-c",
    "core.attributesFile=/dev/null",
    "-c",
    "merge.default=text",
    "-c",
    "log.showSignature=false",
];

/// The most a tree may hold. An entry is a file, a link, a submodule or a folder,
/// an empty folder too: each costs the disk an inode. The bytes are those of the
/// files, of the links and of every path, which an index and a list hold. This
/// project's own tree is 5 142 entries, 9 parts deep, and 62 MB.
pub const MOST_ENTRIES: u64 = 50_000;
pub const MOST_BYTES: u64 = 512 << 20;

/// The most parts of one path. A folder that is very deep cannot be removed
/// again.
pub const MOST_PARTS: usize = 40;

/// The longest path, and the longest name in it that a file system takes: a path
/// of the kernel's has 4096 bytes, the folder of the merge in front among them.
const LONGEST_PATH: usize = 3000;
const LONGEST_NAME: usize = 255;

/// The longest line of a listing that is read.
const LONGEST_LINE: u64 = 4 * 1024;

/// The memory one call of git may take, in bytes, for its own data: a merge of
/// two files of nothing but line ends asks for sixteen bytes and more a line.
const MEMORY: &str = "2147483648";

/// The time that is left for what the host does about one pull request, and the
/// flag that says the cycle is to stop.
pub struct Pace<'a> {
    until: Instant,
    stop: &'a AtomicBool,
}

/// Why no more is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Halt {
    Stopped,
    Late,
}

impl<'a> Pace<'a> {
    pub fn new(left: Duration, stop: &'a AtomicBool) -> Pace<'a> {
        Pace {
            until: Instant::now() + left,
            stop,
        }
    }

    pub fn left(&self) -> Duration {
        self.until.saturating_duration_since(Instant::now())
    }

    /// Asked before and after each call and in each long loop.
    pub fn check(&self) -> Result<(), Halt> {
        if self.stop.load(Ordering::SeqCst) {
            Err(Halt::Stopped)
        } else if self.left().is_zero() {
            Err(Halt::Late)
        } else {
            Ok(())
        }
    }

    /// git for the time that is left and in its memory. No replacement of an
    /// object is read, which a fetch can bring.
    pub fn git(&self) -> Command {
        // `timeout` takes 0 for no bound.
        let left = format!("{:.3}", self.left().as_secs_f64().max(0.001));
        let memory = format!("--data={MEMORY}");
        let mut cmd = crate::conflict::git_behind("timeout", &left, &["prlimit", &memory]);
        cmd.args(PINS).arg("--no-replace-objects");
        cmd
    }
}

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

/// Whether the tree of `commit` in `repo` is within the bounds, with `beside`
/// bytes that are written as well. Asked before anything writes it out or reads
/// it into an index: a few objects of some kilobytes can name a tree of many
/// gigabytes, or of folders alone. The listing is read as it comes and none of it
/// is kept.
pub fn fits(repo: &Path, commit: &str, beside: u64, pace: &Pace) -> Result<(), NoTree> {
    let mut child = pace
        .git()
        .arg("-C")
        .arg(repo)
        .args(["ls-tree", "-r", "-t", "-l", "-z", "--full-tree", commit])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| NoTree::Unread)?;
    let judged = match child.stdout.take() {
        Some(out) => counted(BufReader::new(out), MOST_ENTRIES, MOST_BYTES, beside),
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

/// Count a listing of `git ls-tree -r -t -l -z`, which names each folder too, an
/// empty one as well, until it ends or passes a bound. `size` is counted from.
fn counted(mut from: impl BufRead, entries: u64, bytes: u64, mut size: u64) -> Result<(), NoTree> {
    let large = |why: &str| Err(NoTree::Large(why.to_string()));
    let (mut found, mut line) = (0, vec![]);
    loop {
        if size > bytes {
            return large(&format!("it is more than {} MiB", bytes >> 20));
        }
        if found > entries {
            return large(&format!("it has more than {entries} files and folders"));
        }
        line.clear();
        let mut one = from.by_ref().take(LONGEST_LINE);
        let read = one.read_until(0, &mut line).map_err(|_| NoTree::Unread)?;
        if read == 0 {
            return Ok(());
        }
        if line.pop() != Some(0) {
            return match read as u64 {
                LONGEST_LINE => large("a path of it is too long"),
                _ => Err(NoTree::Unread),
            };
        }
        let tab = line.iter().position(|b| *b == b'\t');
        let (meta, path) = line.split_at(tab.ok_or(NoTree::Unread)?);
        let mut parts = path[1..].split(|b| *b == b'/');
        if path.len() > LONGEST_PATH || parts.any(|p| p.len() > LONGEST_NAME) {
            return large("a path of it is too long");
        }
        if path.iter().filter(|b| **b == b'/').count() >= MOST_PARTS {
            return large(&format!("a path of it has more than {MOST_PARTS} parts"));
        }
        let meta = std::str::from_utf8(meta).map_err(|_| NoTree::Unread)?;
        let of = meta.split_whitespace().nth(3).ok_or(NoTree::Unread)?;
        // A folder and a submodule have no size here.
        let of: u64 = match of {
            "-" => 0,
            of => of.parse().map_err(|_| NoTree::Unread)?,
        };
        if meta.starts_with("120000") && of > LONGEST_PATH as u64 {
            return large("a link of it is too long");
        }
        found += 1;
        size = size.saturating_add(of).saturating_add(path.len() as u64);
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
        let count = |text: &str| counted(text.as_bytes(), 3, 100, 0);
        let folder = format!("040000 tree {ID}       -\td\0");
        let sub = format!("160000 commit {ID}       -\ts\0");
        let three = [&line("50", "a"), &folder, &sub].map(|l| &l[..]).concat();
        assert_eq!(count(&three), Ok(()));
        assert_eq!(count(""), Ok(()));
        let large = |text: &str, part: &str| match count(text) {
            Err(NoTree::Large(why)) => assert!(why.contains(part), "{why}"),
            other => panic!("{part}: {other:?}"),
        };
        // Each kind is an entry: a file, a link, a folder and a submodule.
        for one in [
            &line("0", "f"),
            &folder,
            &sub,
            &line("0", "l").replace("100644", "120000"),
        ] {
            large(&one.repeat(4), "more than 3 files and folders");
        }
        large(&[line("50", "a"), line("51", "b")].concat(), "MiB");
        large(&line(&u64::MAX.to_string(), "a").repeat(2), "MiB");
        // The paths are bytes too, and so is what is written beside the tree.
        large(&line("0", &"p".repeat(200)), "MiB");
        assert!(counted(line("50", "a").as_bytes(), 3, 100, 60).is_err());
        large(&line("1", &"p".repeat(9000)), "too long");
        large(&line("1", &"p".repeat(LONGEST_NAME + 1)), "too long");
        large(&line("1", &"p/".repeat(LONGEST_PATH / 2 + 1)), "too long");
        large(&line("3001", "l").replace("100644", "120000"), "a link");
        let deep = |parts: usize| line("1", &vec!["d"; parts].join("/"));
        assert_eq!(count(&deep(MOST_PARTS)), Ok(()));
        large(&deep(MOST_PARTS + 1), "parts");
        // What cannot be read is no small tree.
        for bad in [
            &three[..three.len() - 1],
            "100644 blob\ta\0",
            "a b c x\tp\0",
            "a b c 1 p\0",
        ] {
            assert_eq!(count(bad), Err(NoTree::Unread), "{bad:?}");
        }
        // The rest of a listing that is too large is not read.
        let mut left = io::Cursor::new(line("0", "a").repeat(1000));
        assert!(counted(&mut left, 3, 100, 0).is_err());
        assert!(left.position() < 500, "{}", left.position());
    }

    #[test]
    fn a_pace_ends_by_its_time_and_by_a_stop() {
        let stop = AtomicBool::new(false);
        assert_eq!(Pace::new(Duration::from_secs(9), &stop).check(), Ok(()));
        let late = Pace::new(Duration::ZERO, &stop);
        assert_eq!(late.check(), Err(Halt::Late));
        // A call of a pace that is over ends at once.
        let began = Instant::now();
        let mut cmd = late.git();
        cmd.args(["-c", "alias.wait=!sleep 20", "wait"]);
        assert!(cmd.output().is_ok_and(|o| !o.status.success()));
        assert!(began.elapsed() < Duration::from_secs(10));
        stop.store(true, Ordering::SeqCst);
        assert_eq!(
            Pace::new(Duration::from_secs(9), &stop).check(),
            Err(Halt::Stopped)
        );
    }

    #[test]
    fn what_is_written_beside_a_tree_counts() {
        let d = tehas_core::testdir::TestDir::new("fits");
        let stop = AtomicBool::new(false);
        let pace = Pace::new(Duration::from_secs(60), &stop);
        let git = |args: &[&str]| {
            let out = pace.git().arg("-C").arg(d.path()).args(args).output();
            String::from_utf8(out.unwrap().stdout).unwrap()
        };
        git(&["init", "-q"]);
        std::fs::write(d.join("a"), "a").unwrap();
        git(&["add", "a"]);
        let tree = git(&["write-tree"]);
        let fits = |beside| fits(d.path(), tree.trim(), beside, &pace);
        assert_eq!(fits(0), Ok(()));
        assert!(matches!(fits(MOST_BYTES), Err(NoTree::Large(_))));
    }

    #[test]
    fn a_call_of_git_has_a_bound_of_memory() {
        let stop = AtomicBool::new(false);
        let mut cmd = Pace::new(Duration::from_secs(20), &stop).git();
        cmd.args([
            "-c",
            "alias.data=!prlimit --data -o SOFT --noheadings",
            "data",
        ]);
        let said = cmd.output().unwrap();
        assert_eq!(String::from_utf8_lossy(&said.stdout).trim(), MEMORY);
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
