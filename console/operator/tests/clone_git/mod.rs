//! The git the laws make their clones with: no config of the machine, one
//! author and one time, so a commit has the same hash on every run.

use std::path::Path;

/// One git command in `dir`: its standard output, trimmed.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = tehas_core::testing::git()
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_NAME", "Law Author")
        .env("GIT_AUTHOR_EMAIL", "law@example.invalid")
        .env("GIT_COMMITTER_NAME", "Law Author")
        .env("GIT_COMMITTER_EMAIL", "law@example.invalid")
        .env("GIT_AUTHOR_DATE", "1765000000 +0000")
        .env("GIT_COMMITTER_DATE", "1765000000 +0000")
        .output()
        .expect("the git program runs");
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .to_string()
}
