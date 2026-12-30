//! One probe answers for every reader of a lock file: the store's cycle probe,
//! the dispatcher's snapshot, the health page and the cleaner. A lock is what
//! `flock -n` is asked about, so a reader that kept rules of its own would
//! disagree with the others about the same file, and each would fail closed on
//! a case the next one calls free.
//!
//! The probe never creates the file and never reads or writes its contents. It
//! answers four things, and a reader maps them to what it does: [`Probe::Absent`]
//! for no file, [`Probe::Free`] for one it took and gave back, [`Probe::Held`]
//! for one another process holds, and [`Probe::Unknown`] for the cases no one
//! may read as either, each with the reason a log carries. A link, a directory
//! or any other name that is no regular file is `Unknown`, as is a file that
//! cannot be opened, one replaced while it was opened, and a lock error other
//! than contention: a lock is taken and released by descriptor, so a probe of a
//! name that is not the file that was locked proves nothing either way.
//!
//! [`try_lock`] is the other side: a holder that takes a lock now or not at
//! all, and creates its file to do so, leaving the contents of one that is
//! there alone: what a lock carries is the flock, and a holder may stamp a
//! word into its lock file (the analytics turn does) that its waiters read
//! while it works. What it holds is a [`Held`], which gives the lock back by
//! name when it drops.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

/// A lock this process holds, given back when the value drops.
///
/// An flock belongs to the open file description, and a child that any
/// thread of this process starts holds a copy of every descriptor until its
/// exec closes it. Closing the file alone can then leave the lock held for a
/// moment after the drop, which the next taker reads as a lock still held.
/// So the drop unlocks first, which frees the lock for every copy at once.
/// A lock that is handed down to children on purpose must never be a
/// `Held`, whose drop would free it under the children that still run:
/// a cycle's own lock and the code index's (`tehas-cycle`'s `lock::take`
/// and `lock::hand_down`), and the update's lock (`tehas-ops`'s
/// `update::lock`, `Held::inherit`). A holder that opens a lock file only
/// to take it and give it back is no hand-down and holds it as a `Held`:
/// the poll's reap and sweep of a cycle's lock file, the dispatcher's poll
/// lock, publish's lock, and the store's sweep-locks removal.
#[derive(Debug)]
pub struct Held(File);

impl Held {
    /// The lock of `file`, taken now; else why not, with the file back to
    /// try again (`WouldBlock` when another holds it).
    pub fn try_take(file: File) -> Result<Held, (TryLockError, File)> {
        match file.try_lock() {
            Ok(()) => Ok(Held(file)),
            Err(e) => Err((e, file)),
        }
    }

    /// The lock of `file`, waited for.
    pub fn take(file: File) -> std::io::Result<Held> {
        file.lock()?;
        Ok(Held(file))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.0.unlock();
    }
}

/// A lock taken now, or None when another holds it. The file is made when
/// there is none and left as it is when there is: a holder stamps its word
/// into its lock file for its waiters to read, and an attempt at the lock
/// that emptied the file would wipe a stamp another process still waits on.
pub fn try_lock(path: &Path) -> Result<Option<Held>, String> {
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    // A lock just given back by another process can still be held a moment
    // by a child it forked while it was taken, until that child's exec
    // closes it.
    for _ in 0..10 {
        match Held::try_take(f) {
            Ok(held) => return Ok(Some(held)),
            Err((TryLockError::WouldBlock, back)) => {
                f = back;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err((TryLockError::Error(e), _)) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(None)
}

/// The time now in the lock file at `path`, for [`since`] to read. Written by
/// the holder alone. A file that does not take it costs a line its time.
pub fn stamp(path: &Path) {
    let _ = fs::write(path, crate::time::iso(crate::time::now()));
}

/// Since when the holder of `path` has its lock, as [`stamp`] wrote it. None
/// where no time can be read there.
pub fn since(path: &Path) -> Option<String> {
    let said = fs::read_to_string(path).ok()?;
    let said = said.trim();
    crate::time::from_iso(said).map(|_| said.to_string())
}

/// The names of the `*.lock` files in `dir` that are held, in the order of a
/// glob. One that cannot be read counts as held: nothing may guess that nobody
/// holds it.
pub fn held_in(dir: &Path) -> Vec<String> {
    let mut held: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = path
                .file_name()?
                .to_str()?
                .strip_suffix(".lock")?
                .to_string();
            (!name.is_empty() && !matches!(probe(&path), Probe::Free | Probe::Absent))
                .then_some(name)
        })
        .collect();
    held.sort();
    held
}

/// Whether a descriptor of the process at `proc`, a folder of /proc, holds the
/// lock of `path`: taken there or handed down to it. fdinfo lists the locks of
/// each open file.
pub fn held_in_process(path: &Path, proc: &Path) -> bool {
    let Ok(want) = fs::metadata(path) else {
        return false;
    };
    let Ok(fds) = fs::read_dir(proc.join("fd")) else {
        return false;
    };
    fds.flatten().any(|fd| {
        let same = fs::metadata(fd.path())
            .is_ok_and(|m| m.is_file() && m.dev() == want.dev() && m.ino() == want.ino());
        same && fs::read_to_string(proc.join("fdinfo").join(fd.file_name())).is_ok_and(|info| {
            info.lines()
                .any(|l| l.starts_with("lock:") && l.contains(" FLOCK "))
        })
    })
}

/// A process that holds a lock, with its command line.
#[derive(Debug, PartialEq, Eq)]
pub struct Holder {
    pub pid: u32,
    /// The program's name, as the kernel has it.
    pub program: String,
    /// What it was started with, the program first.
    pub words: Vec<String>,
}

impl Holder {
    /// The process `pid`, when it holds the lock of `path` now.
    pub fn of(path: &Path, pid: u32) -> Option<Holder> {
        let proc = Path::new("/proc").join(pid.to_string());
        if !held_in_process(path, &proc) {
            return None;
        }
        let program = fs::read_to_string(proc.join("comm")).ok()?;
        let words = fs::read(proc.join("cmdline")).ok()?;
        let words = String::from_utf8_lossy(&words);
        let words = words.split_terminator('\0').map(str::to_string);
        Some(Holder {
            pid,
            program: program.trim_end().to_string(),
            words: words.collect(),
        })
    }
}

/// The processes that hold the lock of `path`, by number. The descriptors of
/// another account's process are not to be read, so none of those is here.
pub fn holders(path: &Path) -> Vec<Holder> {
    let pids = fs::read_dir("/proc").into_iter().flatten().flatten();
    let pids = pids.filter_map(|e| e.file_name().to_str()?.parse().ok());
    let mut found: Vec<Holder> = pids.filter_map(|pid| Holder::of(path, pid)).collect();
    found.sort_by_key(|h| h.pid);
    found
}

/// What one probe of one path found.
#[derive(Debug, PartialEq, Eq)]
pub enum Probe {
    /// No file at that path.
    Absent,
    /// A regular file no one holds: the probe took it and gave it back.
    Free,
    /// Another process holds it.
    Held,
    /// A name that is no regular file, a file that could not be opened or
    /// probed, or one replaced while it was opened. The string is the reason.
    Unknown(String),
}

/// Steps 2 to 4 of the probe of one lock file, by its path: [`Probe::Absent`]
/// when there is no such file. The cycle lock and the planning turn's lock
/// (`state/plan-<n>.json.lock`) are probed the same way.
pub fn probe(file: &Path) -> Probe {
    let name = file
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let before = match fs::symlink_metadata(file) {
        Ok(m) if m.file_type().is_file() => m,
        Ok(_) => return Probe::Unknown(format!("{name} is not a regular file")),
        Err(e) if e.kind() == ErrorKind::NotFound => return Probe::Absent,
        Err(e) => return Probe::Unknown(format!("{name}: {e}")),
    };
    let f = match File::open(file) {
        Ok(f) => f,
        Err(e) => return Probe::Unknown(format!("{name}: {e}")),
    };
    match f.metadata() {
        Ok(m) if m.dev() == before.dev() && m.ino() == before.ino() => {}
        Ok(_) => return Probe::Unknown(format!("{name} was replaced")),
        Err(e) => return Probe::Unknown(format!("{name}: {e}")),
    }
    match f.try_lock() {
        Ok(()) => {
            let _ = f.unlock();
            Probe::Free
        }
        Err(TryLockError::WouldBlock) => Probe::Held,
        Err(TryLockError::Error(e)) => Probe::Unknown(format!("{name}: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::io::BufRead;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// The reason of an unknown answer.
    fn reason(p: &Probe) -> String {
        match p {
            Probe::Unknown(why) => why.clone(),
            other => panic!("expected unknown, found {other:?}"),
        }
    }

    /// A file of the issue's own name, made empty.
    fn lock_file(d: &TestDir, n: u64) -> PathBuf {
        let p = d.join(format!("{n}.lock"));
        fs::write(&p, b"").unwrap();
        p
    }

    #[test]
    fn a_holder_is_found_by_the_lock_and_not_by_the_open_file() {
        let d = TestDir::new("holders");
        let (p, other) = (lock_file(&d, 1), lock_file(&d, 2));
        let _open = File::open(&p).unwrap();
        assert_eq!(holders(&p), []);
        let _other = try_lock(&other).unwrap().unwrap();
        assert_eq!(holders(&p), []);
        assert_eq!(holders(&d.join("no.lock")), []);
        let _held = try_lock(&p).unwrap().unwrap();
        let me = std::process::id();
        // Children that other tests start share it until their exec.
        let found = holders(&p);
        let mine = found.iter().find(|h| h.pid == me).expect("this process");
        assert_eq!(mine.words, std::env::args().collect::<Vec<_>>());
        assert_eq!(Holder::of(&p, me).as_ref(), Some(mine));
    }

    #[test]
    fn a_file_no_one_holds_is_free() {
        let d = TestDir::new("free");
        let p = lock_file(&d, 1);
        assert_eq!(probe(&p), Probe::Free);
        // The probe gave it back: the same file answers free again.
        assert_eq!(probe(&p), Probe::Free);
    }

    #[test]
    fn a_missing_file_is_absent() {
        let d = TestDir::new("absent");
        assert_eq!(probe(&d.join("nope.lock")), Probe::Absent);
        // Absent, though the directory of it is not there either.
        assert_eq!(probe(&d.join("gone").join("nope.lock")), Probe::Absent);
    }

    #[test]
    fn the_probe_never_makes_a_file() {
        let d = TestDir::new("creates");
        assert_eq!(probe(&d.join("7.lock")), Probe::Absent);
        assert!(!d.join("7.lock").exists());
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_lock_held_elsewhere_is_not_taken_and_one_given_back_is() {
        let d = TestDir::new("lock-try");
        let f = d.join("x.lock");
        let held = try_lock(&f).unwrap().expect("a free lock is taken");
        assert_eq!(probe(&f), Probe::Held);
        assert!(try_lock(&f).unwrap().is_none());
        drop(held);
        assert!(try_lock(&f).unwrap().is_some());
        let missing = d.join("no/x.lock");
        assert!(try_lock(&missing)
            .unwrap_err()
            .starts_with(&missing.display().to_string()));
    }

    #[test]
    fn a_taken_lock_leaves_the_contents_of_an_existing_file_as_they_are() {
        let d = TestDir::new("contents");
        let p = d.join("15.lock");
        // A holder stamps its word into the lock file and its waiters read
        // that word while it works (the analytics turn). A taker that
        // emptied the file would wipe a stamp another process waits on.
        fs::write(&p, b"123 7").unwrap();
        let held = try_lock(&p)
            .unwrap()
            .expect("a free lock with a word in it is taken");
        assert_eq!(
            fs::read(&p).unwrap(),
            b"123 7",
            "taking the lock emptied the file"
        );
        drop(held);
        assert_eq!(
            fs::read(&p).unwrap(),
            b"123 7",
            "giving the lock back emptied the file"
        );
    }

    #[test]
    fn a_holders_time_is_read_and_anything_else_is_none() {
        let d = TestDir::new("since");
        let p = d.join("plan-7.json.lock");
        assert_eq!(since(&p), None, "no file");
        for other in ["", "123 7", "yesterday\n"] {
            fs::write(&p, other).unwrap();
            assert_eq!(since(&p), None, "{other:?}");
        }
        stamp(&p);
        let said = since(&p).expect("a time");
        assert_eq!(fs::read_to_string(&p).unwrap(), said);
    }

    #[test]
    fn a_held_lock_is_free_at_once_while_other_threads_start_children() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let d = TestDir::new("lock-held-drop");
        let f = d.join("x.lock");
        // Children started all the while: each holds a copy of every open
        // descriptor of this process until its exec. A drop that only closed
        // the file left the next take refused about one time in six.
        let stop = Arc::new(AtomicBool::new(false));
        let spawners: Vec<_> = (0..4)
            .map(|_| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = std::process::Command::new("true").status();
                    }
                })
            })
            .collect();
        let mut refused = 0;
        for _ in 0..2000 {
            match Held::try_take(File::create(&f).unwrap()) {
                Ok(held) => drop(held),
                Err(_) => refused += 1,
            }
        }
        stop.store(true, Ordering::Relaxed);
        for s in spawners {
            s.join().unwrap();
        }
        assert_eq!(refused, 0, "a dropped Held was still held");
    }

    #[test]
    fn a_lock_another_process_holds_is_held() {
        let d = TestDir::new("held");
        let p = lock_file(&d, 4);
        // The holder is a process of its own. A lock this process took would
        // belong to its open file description, which a child another test forks
        // in the meantime shares until it execs, so the lock could outlive its
        // drop here. The holder prints when it holds, waits for a line, and
        // gives the lock up when the pipe closes.
        let mut child = std::process::Command::new("flock")
            .arg("-x")
            .arg(&p)
            .arg("-c")
            .arg("echo held; read _")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut said = String::new();
        std::io::BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut said)
            .unwrap();
        assert_eq!(said.trim(), "held", "the holder never took the lock");
        // Contention is the one answer with no reason beside it: another
        // process holds the lock, which is what was asked.
        assert_eq!(probe(&p), Probe::Held);
        drop(child.stdin.take().unwrap());
        child.wait().unwrap();
        assert_eq!(probe(&p), Probe::Free);
    }

    #[test]
    fn a_lock_that_is_a_directory_is_unknown() {
        let d = TestDir::new("directory");
        let p = d.join("6.lock");
        fs::create_dir(&p).unwrap();
        assert_eq!(
            probe(&p),
            Probe::Unknown("6.lock is not a regular file".to_string())
        );
    }

    #[test]
    fn a_lock_that_is_a_link_to_a_free_file_is_unknown() {
        let d = TestDir::new("link");
        let target = d.join("elsewhere.lock");
        fs::write(&target, b"").unwrap();
        assert_eq!(probe(&target), Probe::Free);
        let p = d.join("8.lock");
        std::os::unix::fs::symlink(&target, &p).unwrap();
        assert_eq!(
            probe(&p),
            Probe::Unknown("8.lock is not a regular file".to_string())
        );
    }

    #[test]
    fn a_dangling_link_is_unknown() {
        let d = TestDir::new("dangling");
        let p = d.join("9.lock");
        std::os::unix::fs::symlink(d.join("nothing"), &p).unwrap();
        assert_eq!(
            probe(&p),
            Probe::Unknown("9.lock is not a regular file".to_string())
        );
    }

    #[test]
    fn a_lock_of_mode_000_is_unknown_when_the_mode_keeps_us_out() {
        let d = TestDir::new("mode");
        let p = lock_file(&d, 11);
        fs::set_permissions(&p, fs::Permissions::from_mode(0o000)).unwrap();
        if File::open(&p).is_ok() {
            // Root, or a mode that binds nobody: the case cannot be made here.
            fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
            return;
        }
        let Probe::Unknown(got) = probe(&p) else {
            panic!("a lock no one can open is not free, held or absent");
        };
        fs::set_permissions(&p, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(got.starts_with("11.lock: "), "{got}");
    }

    #[test]
    fn each_reason_names_the_lock() {
        let d = TestDir::new("reason");
        let p = d.join("12.lock");
        fs::create_dir(&p).unwrap();
        assert!(reason(&probe(&p)).starts_with("12.lock "));
        std::os::unix::fs::symlink(d.join("nothing"), d.join("13.lock")).unwrap();
        assert!(reason(&probe(&d.join("13.lock"))).starts_with("13.lock "));
    }
}
