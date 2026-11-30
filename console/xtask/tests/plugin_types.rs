//! `xtask plugin-types --root <dir>`: api/tehas.d.ts and api/tehas-test.d.ts
//! written under the checkout it is given, not the one the program was
//! built in.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tehas_core::testdir::TestDir;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn xtask(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("plugin-types")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn it_writes_under_the_root_it_is_given() {
    let root = TestDir::new("plugin-types-root");
    fs::create_dir_all(root.join("api/wit")).unwrap();
    for entry in fs::read_dir(repo().join("api/wit")).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), root.join("api/wit").join(entry.file_name())).unwrap();
    }
    let out = xtask(&["--root", root.to_str().unwrap()]);
    assert!(out.status.success(), "{out:?}");
    for file in ["api/tehas.d.ts", "api/tehas-test.d.ts"] {
        let have = fs::read(root.join(file)).unwrap();
        let want = fs::read(repo().join(file)).unwrap();
        assert!(
            have == want,
            "{file} under the root differs from the repository's"
        );
    }
}

#[test]
fn it_needs_a_root() {
    for args in [&[][..], &["--root"], &["--out", "x"], &["--root", "a", "b"]] {
        let out = xtask(args);
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(String::from_utf8_lossy(&out.stderr).contains("plugin-types --root <dir>"));
    }
}

#[test]
fn a_root_with_no_wit_fails_and_writes_nothing() {
    let root = TestDir::new("plugin-types-empty");
    let out = xtask(&["--root", root.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1), "{out:?}");
    assert!(!root.join("api/tehas.d.ts").exists());
    assert!(!root.join("api/tehas-test.d.ts").exists());
}
