//! The scratch folder of a roster's tests, their `TMPDIR`: a new one in the
//! temporary folder, so that what they leave shows.
//!
//! In a cycle's container that is a tmpfs, and it is the right place, though
//! the tests then copy the built programs and cannot link them: they write
//! through stores that sync each change, and one test of the dispatcher took
//! 63 s on a busy disk where it took 25 s on a tmpfs.

use std::fs;
use std::path::{Path, PathBuf};

/// A folder that is there until the value drops.
pub struct Scratch(PathBuf);

impl Scratch {
    /// By a short name: a socket's path under it holds 107 bytes.
    pub fn new(temp: &Path) -> std::io::Result<Scratch> {
        forget_the_dead(temp, ".t")?;
        let dir = temp.join(format!(".t{}", std::process::id()));
        fs::create_dir(&dir)?;
        Ok(Scratch(dir))
    }

    pub fn dir(&self) -> &Path {
        &self.0
    }

    /// What the tests left in it, two levels deep: the name below a test
    /// program's folder says which test it was.
    pub fn left(&self) -> std::io::Result<Vec<String>> {
        let mut left = Vec::new();
        for of in fs::read_dir(&self.0)? {
            let of = of?.path();
            left.push(of.display().to_string());
            for e in fs::read_dir(&of).into_iter().flatten().flatten() {
                left.push(e.path().display().to_string());
            }
        }
        Ok(left)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Removes the folders in `temp` named by `prefix` and the pid of a process
/// that is gone: lean kills a command that takes too long, and a tmpfs is
/// memory.
pub fn forget_the_dead(temp: &Path, prefix: &str) -> std::io::Result<()> {
    for e in fs::read_dir(temp)? {
        let e = e?;
        let name = e.file_name();
        let pid = name.to_str().and_then(|n| n.strip_prefix(prefix));
        let Some(pid) = pid.and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        if e.file_type()?.is_dir() && !Path::new("/proc").join(pid.to_string()).exists() {
            // Another account's stays.
            let _ = fs::remove_dir_all(e.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    #[test]
    fn it_is_new_and_goes_with_the_value_and_those_of_the_dead_go_too() {
        let d = TestDir::new("lean-scratch");
        // Above the largest pid Linux gives.
        let (dead, other) = (d.join(".t4999999"), d.join(".tmp"));
        fs::create_dir_all(dead.join("in")).unwrap();
        fs::create_dir_all(&other).unwrap();
        let s = Scratch::new(&d).unwrap();
        let dir = s.dir().to_path_buf();
        assert!(dir.exists() && other.exists() && !dead.exists());
        assert!(s.left().unwrap().is_empty());
        fs::create_dir_all(dir.join("tehas-cargo-7/of-a-test-0")).unwrap();
        assert!(s.left().unwrap()[1].ends_with("tehas-cargo-7/of-a-test-0"));
        drop(s);
        assert!(!dir.exists());
    }
}
