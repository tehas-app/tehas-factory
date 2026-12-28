//! The scratch folder of a roster's tests, their `TMPDIR`: on the file system
//! of the build, so that the tests link the built programs and copy none. A
//! cycle's `/tmp` is a tmpfs, where each copy is work and memory.
//!
//! scripts/verify.sh does the same for the gate, with the same bound: its
//! `pick` is the other place to change.

use std::fs;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// What a socket's path of 107 bytes leaves for the folder, less the steps and
/// the name a test puts under it (console/core/src/testdir.rs).
const LONGEST: usize = 48;

/// A folder that is there until the value drops.
pub struct Scratch(PathBuf);

impl Scratch {
    /// In the target folder of `root`, or, as a worktree's path may be too
    /// long, in that of a checkout it stands in. Where neither fits, in `temp`.
    pub fn new(root: &Path, temp: &Path) -> std::io::Result<Scratch> {
        let name = format!(".t{}", std::process::id());
        let build = fs::metadata(root.join("console/target"))?.dev();
        let beside = root
            .ancestors()
            .filter(|a| a.join("console/Cargo.toml").is_file())
            .map(|a| a.join("console/target"))
            .filter(|t| t.join(&name).as_os_str().len() <= LONGEST)
            .find(|t| {
                fs::create_dir_all(t).is_ok() && fs::metadata(t).is_ok_and(|m| m.dev() == build)
            });
        let within = beside.as_deref().unwrap_or(temp);
        forget_the_dead(within)?;
        let dir = within.join(name);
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

/// Removes the scratch folders in `within` of processes that are gone: lean
/// kills a roster that takes too long.
fn forget_the_dead(within: &Path) -> std::io::Result<()> {
    for e in fs::read_dir(within)? {
        let e = e?;
        let name = e.file_name();
        let pid = name.to_str().and_then(|n| n.strip_prefix(".t"));
        let Some(pid) = pid.and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        if e.file_type()?.is_dir() && !Path::new("/proc").join(pid.to_string()).exists() {
            fs::remove_dir_all(e.path())?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    fn checkout(at: &Path) {
        fs::create_dir_all(at.join("console/target")).unwrap();
        fs::write(at.join("console/Cargo.toml"), "").unwrap();
    }

    #[test]
    fn it_stands_beside_the_build_and_goes_with_the_value() {
        let d = TestDir::short();
        checkout(&d);
        let s = Scratch::new(&d, Path::new("/nonexistent")).unwrap();
        let dir = s.dir().to_path_buf();
        assert_eq!(dir.parent(), Some(&*d.join("console/target")));
        assert!(s.left().unwrap().is_empty());
        fs::create_dir_all(dir.join("tehas-cargo-7/of-a-test-0")).unwrap();
        // Above the largest pid Linux gives.
        let (dead, other) = (dir.with_file_name(".t4999999"), dir.with_file_name(".tmp"));
        fs::create_dir_all(dead.join("in")).unwrap();
        fs::create_dir_all(&other).unwrap();
        forget_the_dead(dir.parent().unwrap()).unwrap();
        assert!(dir.exists() && other.exists() && !dead.exists());
        assert!(s.left().unwrap()[1].ends_with("tehas-cargo-7/of-a-test-0"));
        drop(s);
        assert!(!dir.exists());
    }

    #[test]
    fn a_long_worktree_takes_its_checkout_and_a_long_checkout_the_temporary_folder() {
        let d = TestDir::short();
        checkout(&d);
        let tree = d.join(".worktrees/lean-1234-roster-base-and-more");
        checkout(&tree);
        let s = Scratch::new(&tree, Path::new("/nonexistent")).unwrap();
        assert_eq!(s.dir().parent(), Some(&*d.join("console/target")));
        let long = d.join("a-folder-that-is-no-checkout-and-has-a-long-name");
        checkout(&long.join("tree"));
        fs::remove_file(d.join("console/Cargo.toml")).unwrap();
        let s = Scratch::new(&long.join("tree"), &d).unwrap();
        assert_eq!(s.dir().parent(), Some(&*d));
    }
}
