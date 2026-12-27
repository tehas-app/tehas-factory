//! `tehas-lean lean-test` of a file that tests share, on a small workspace of its
//! own. Lean puts the older version of an edited `tests/common/mod.rs` back
//! and runs `lean-test` on it: any status but 0 is an older test that fails.

use std::fs;
use std::path::Path;
use std::process::Command;
use tehas_core::testdir::TestDir;

const SHARED: &str = "console/tests/common/mod.rs";

fn write(root: &Path, file: &str, text: &str) {
    let at = root.join(file);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, text).unwrap();
}

/// A workspace whose `total()` is 2. The target `uses` reads the shared file
/// and calls `holds`, the target `alone` does not read it and always fails.
fn workspace(name: &str, shared: &str) -> TestDir {
    let d = TestDir::new(&format!("lean-shared-{name}"));
    for (file, text) in [
        (
            "console/Cargo.toml",
            "[package]\nname = \"small\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        ),
        (
            "console/Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"small\"\nversion = \"0.1.0\"\n",
        ),
        ("console/src/lib.rs", "pub fn total() -> u8 {\n    2\n}\n"),
        (
            "console/tests/uses.rs",
            "mod common;\n#[test]\nfn it_holds() {\n    common::holds(small::total());\n}\n",
        ),
        (
            "console/tests/alone.rs",
            "#[test]\nfn it_fails() {\n    panic!();\n}\n",
        ),
        ("console/tests/fixtures/sample.rs", ""),
        (SHARED, shared),
    ] {
        write(&d, file, text);
    }
    d
}

/// The status of `lean-test` on `file`, and its words.
fn lean_test(root: &Path, file: &str) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_tehas-lean"))
        .args(["lean-test", "--root"])
        .arg(root)
        .arg(file)
        .env("CARGO_TARGET_DIR", root.join("target"))
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn an_older_shared_file_that_the_tests_pass_with_does_not_fail() {
    let d = workspace("passes", "pub fn holds(n: u8) {\n    assert!(n > 0);\n}\n");
    let (rc, said) = lean_test(&d, SHARED);
    assert_eq!(rc, Some(0), "{said}");
    assert!(said.contains("small::uses passes with"), "{said}");
    assert!(!said.contains("alone"), "{said}");
}

/// The run added `holds`, and the older file does not have it.
#[test]
fn an_older_shared_file_without_a_newer_helper_does_not_fail() {
    let d = workspace("older", "pub fn other() {}\n");
    let (rc, said) = lean_test(&d, SHARED);
    assert_eq!(rc, Some(0), "{said}");
    assert!(said.contains("small::uses does not build with"), "{said}");
}

/// The run made `holds` weaker, and the code does not do what it asked before.
#[test]
fn an_older_shared_file_whose_check_the_code_breaks_fails() {
    let d = workspace(
        "breaks",
        "pub fn holds(n: u8) {\n    assert_eq!(n, 1);\n}\n",
    );
    let (rc, said) = lean_test(&d, SHARED);
    assert_eq!(rc, Some(1), "{said}");
    assert!(said.contains("small::uses fails with"), "{said}");
}

#[test]
fn a_file_that_no_target_reads_is_refused() {
    let d = workspace("fixture", "pub fn holds(_: u8) {}\n");
    let (rc, said) = lean_test(&d, "console/tests/fixtures/sample.rs");
    assert_eq!(rc, Some(64), "{said}");
}
