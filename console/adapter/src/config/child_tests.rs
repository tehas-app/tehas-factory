//! The laws of the child's config: it comes of the arguments alone, its
//! peer is the account that started it, it names no upstream, and the
//! directory it stands in must be one the child made of its own.

use std::fs;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use tehas_adapter_api::sockets::Socket;
use tehas_ports::RepoName;

use super::{child, ChildArgs};
use crate::peer::Peer;

/// The uid this process runs as: the child's own, in every law here.
fn own() -> u32 {
    rustix::process::geteuid().as_raw()
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A directory of a law, removed when the law lets go of it.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Temp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

/// A private directory of the law's own, mode 700, as the child makes it.
fn private() -> Temp {
    let dir = std::env::temp_dir().join(format!(
        "cfgc-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a directory");
    Temp(dir)
}

fn repo(text: &str) -> RepoName {
    RepoName::new(text).expect("a repository name")
}

fn args(dir: &Path, projects: Vec<RepoName>) -> ChildArgs {
    ChildArgs {
        socket: Socket::Console,
        projects,
        dir: dir.to_path_buf(),
    }
}

/// The child's config of one repository: its peer is the account that
/// started it and no group stands in the way, it names no upstream, it
/// reads no record, and the one repository it was told is the one it
/// names to its component.
#[test]
fn the_child_config_comes_of_the_arguments_alone() {
    let dir = private();
    let cfg = child(&args(&dir, vec![repo("tehas-app/tehas-industry")]), own())
        .expect("the child stands");
    assert_eq!(cfg.sock_dir, *dir);
    assert_eq!(cfg.run, *dir);
    assert!(matches!(cfg.peer, Peer::Own { uid } if uid == own()));
    assert!(cfg.group_text.is_empty(), "a child reads no group file");
    assert!(cfg.upstream.is_none(), "a child names no upstream");
    assert_eq!(cfg.repo.as_deref(), Some("tehas-app/tehas-industry"));
}

/// A child asked for more than one repository names none of them to its
/// component: the caller starts one child per repository it asks, and a
/// table that binds the instance word holds such a child rather than
/// answer it with one repository's word for another's.
#[test]
fn a_child_of_several_repositories_names_none() {
    let dir = private();
    let cfg = child(&args(&dir, vec![repo("a/b"), repo("c/d")]), own()).expect("the child stands");
    assert_eq!(cfg.repo, None);
}

/// No repository is no child: with no `--for` it would serve words no
/// one spoke, so it refuses before anything is bound.
#[test]
fn a_child_with_no_for_is_refused() {
    let dir = private();
    let why = child(&args(&dir, Vec::new()), own()).expect_err("no --for is refused");
    assert!(why.contains("--for"), "{why}");
}

/// The directory must be one the child made of its own: one the group or
/// others may reach, or one that is no directory at all, is refused
/// before a socket is bound, as the five sockets' own bind refuses a
/// directory it cannot trust.
#[test]
fn a_child_stands_only_in_a_directory_of_its_own() {
    let shared = std::env::temp_dir().join(format!(
        "cfgw-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o750)
        .create(&shared)
        .expect("a directory");
    let why =
        child(&args(&shared, vec![repo("a/b")]), own()).expect_err("a shared directory is refused");
    assert!(why.contains("700"), "{why}");
    fs::set_permissions(&shared, fs::Permissions::from_mode(0o700)).expect("tightened");
    child(&args(&shared, vec![repo("a/b")]), own()).expect("the tightened directory stands");
    let _ = fs::remove_dir_all(&shared);

    let file = std::env::temp_dir().join(format!(
        "cfgf-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&file, b"not a directory").expect("a file");
    let why = child(&args(&file, vec![repo("a/b")]), own()).expect_err("a file is refused");
    assert!(why.contains("no directory"), "{why}");
    let _ = fs::remove_file(&file);
}
