//! The scratch directory of a test. Every test of the workspace makes its
//! directories here: under one root per test process,
//! `$TMPDIR/tehas-cargo-<pid>/` (under `/tmp` where `$TMPDIR` is too long,
//! see [`base`]), so a killed run leaves one directory. The
//! guard removes its directory when it drops, which is also when its test
//! panics, and the root with the last one.

use std::fs;
use std::io;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Held while the root is changed: a directory dropped, or a program shared.
pub(crate) static ROOT: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Where `testing::link_exe` keeps the one copy of each program it shares.
pub(crate) const SHARED: &str = "shared-exe";

/// The root of this process's test directories.
pub fn root() -> PathBuf {
    base().join(format!("tehas-cargo-{}", std::process::id()))
}

/// Where a test's scratch goes: the temporary directory, or `/tmp` where
/// that leaves a law's socket under it no room. A socket's path holds 107
/// bytes; the steps and socket of a law take up to 48 of them, the room
/// scripts/verify.sh leaves under the TMPDIR it gives the tests.
pub fn base() -> PathBuf {
    base_of(std::env::temp_dir())
}

fn base_of(temp: PathBuf) -> PathBuf {
    if temp.as_os_str().len() + 48 < 107 {
        temp
    } else {
        PathBuf::from("/tmp")
    }
}

/// A directory that exists until the value drops.
#[derive(Debug)]
pub struct TestDir {
    path: PathBuf,
}

impl TestDir {
    /// A new, empty directory whose name starts with `name`.
    pub fn new(name: &str) -> TestDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = root().join(format!("{name}-{n}"));
        let _held = ROOT.lock().unwrap_or_else(|e| e.into_inner());
        // Another guard may remove the root between the two creates.
        let mut tries = 0;
        loop {
            match fs::create_dir_all(&path) {
                Ok(()) => break,
                Err(e) if tries < 10 && e.kind() == io::ErrorKind::NotFound => tries += 1,
                Err(e) => panic!("cannot create {}: {e}", path.display()),
            }
        }
        TestDir { path }
    }

    /// A new, empty directory with a short path, `/tmp/tehas-s<pid>-<n>`, for
    /// a test that serves a Unix socket in it. A socket's path holds at most
    /// 108 bytes, and one under `$TMPDIR`, a test's name and a counter can be
    /// longer, or not, as the counter grows. Not under the root, so the root's
    /// check of `$TMPDIR` does not see it.
    pub fn short() -> TestDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = PathBuf::from(format!("/tmp/tehas-s{}-{n}", std::process::id()));
        if let Err(e) = fs::create_dir_all(&path) {
            panic!("cannot create {}: {e}", path.display());
        }
        TestDir { path }
    }

    /// A new, empty directory under `base`, whose name starts with `name`,
    /// for a test whose answer depends on the file system its tree stands
    /// on: `new` takes `$TMPDIR`, which may name another disk than the paths
    /// the answer reads. Like `short`, its name holds the pid and a counter,
    /// so two processes never build one tree, and it is not under the root,
    /// so the root's check of `$TMPDIR` does not see it.
    pub fn new_under(base: &Path, name: &str) -> TestDir {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = base.join(format!("{name}-{}-{n}", std::process::id()));
        if let Err(e) = fs::create_dir_all(&path) {
            panic!("cannot create {}: {e}", path.display());
        }
        TestDir { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// A path in the directory.
    pub fn join(&self, p: impl AsRef<Path>) -> PathBuf {
        self.path.join(p)
    }
}

impl Deref for TestDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _held = ROOT.lock().unwrap_or_else(|e| e.into_inner());
        let _ = fs::remove_dir_all(&self.path);
        // The last directory takes the shared programs with it; while another
        // test's directory is still there the root stays.
        let only_shared = fs::read_dir(root())
            .is_ok_and(|mut d| d.all(|e| e.is_ok_and(|e| e.file_name() == SHARED)));
        if only_shared {
            let _ = fs::remove_dir_all(root());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_removed_on_drop_and_on_panic() {
        let d = TestDir::new("drop");
        fs::write(d.join("f"), "x").unwrap();
        let p = d.path().to_path_buf();
        assert!(p.starts_with(root()));
        drop(d);
        assert!(!p.exists());

        let held = std::thread::spawn(|| {
            let d = TestDir::new("panic");
            let p = d.path().to_path_buf();
            std::panic::catch_unwind(move || {
                let _d = d;
                panic!("the case fails");
            })
            .unwrap_err();
            p
        })
        .join()
        .unwrap();
        assert!(!held.exists());
    }

    /// The longest temporary directory scripts/verify.sh gives the tests
    /// keeps the root, with the door law's socket under it inside the
    /// bound; one character more takes `/tmp` (tehas-app/tehas-factory#5746).
    #[test]
    fn a_temporary_directory_too_long_for_a_socket_gives_tmp() {
        let kept = PathBuf::from(format!("/{}", "t".repeat(57)));
        assert_eq!(base_of(kept.clone()), kept);
        let door = kept
            // The highest pid Linux gives.
            .join("tehas-cargo-4194304")
            .join("door-never-reads-99/op.sock");
        assert!(door.as_os_str().len() <= 107, "{door:?}");
        let long = PathBuf::from(format!("/{}", "t".repeat(58)));
        assert_eq!(base_of(long), Path::new("/tmp"));
    }

    #[test]
    fn names_are_unique() {
        let a = TestDir::new("same");
        let b = TestDir::new("same");
        assert_ne!(a.path(), b.path());
    }

    #[test]
    fn new_under_makes_its_directory_under_the_base_and_removes_it_on_drop() {
        let base = TestDir::new("under");
        let dir = TestDir::new_under(&base.join("sub"), "u");
        let p = dir.path().to_path_buf();
        assert!(p.starts_with(base.join("sub")));
        assert!(p.is_dir());
        assert_ne!(p, TestDir::new_under(&base.join("sub"), "u").path());
        drop(dir);
        assert!(!p.exists());
    }
}
