//! The program `tehas-operator test`, as `tehas plugin test` runs it: its
//! usage, a folder it refuses, and the one object it prints for a folder
//! whose test did not run.

use std::process::{Command, Output};

fn operator(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_tehas-operator"))
        .args(args)
        .output()
        .expect("the program runs")
}

#[test]
fn a_bad_argument_exits_64_and_prints_nothing() {
    for args in [
        &[][..],
        &["test"],
        &["test", ""],
        &["test", "p", "--filter"],
        &["test", "p", "--filter", ""],
        &["run", "p"],
    ] {
        let out = operator(args);
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}

#[test]
fn a_folder_with_no_manifest_exits_78_and_says_why() {
    let d = tehas_core::testdir::TestDir::new("operator-program-empty");
    let out = operator(&["test", &d.to_string_lossy()]);
    assert_eq!(out.status.code(), Some(78));
    assert!(out.stdout.is_empty());
    let why = String::from_utf8_lossy(&out.stderr);
    assert!(why.contains("tehas-plugin.json"), "{why}");
}

#[test]
fn a_test_that_did_not_run_exits_1_with_the_answer() {
    let d = tehas_core::testdir::TestDir::new("operator-program");
    std::fs::write(
        d.join("tehas-plugin.json"),
        r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo", "asks": ["product"]}"#,
    )
    .unwrap();
    std::fs::create_dir_all(d.join("dist/test")).unwrap();
    std::fs::write(d.join("dist/test/a.wasm"), "not a component").unwrap();
    let out = operator(&["test", &d.to_string_lossy(), "--filter", "x"]);
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(text.lines().count(), 1, "{text}");
    for part in [
        r#""api":1"#,
        r#""file":"dist/test/a.wasm""#,
        r#""cases":[]"#,
        r#""failure":"not a component"#,
        r#""passed":0"#,
        r#""failed":1"#,
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}

/// Why a folder is refused can hold a text of its manifest.
#[test]
fn a_refusal_shows_what_hides_by_its_code() {
    let d = tehas_core::testdir::TestDir::new("operator-program-unseen");
    let m = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo", "asks": [], "kind": "adapter", "adapter": {"reach": {"roots": [{"origin": "a\u001b[2K\u202eb", "path": "/v9/a", "barred": []}], "exact": [], "persisted": {"origin": "depot", "path": "/v9/ask"}, "search": {"scope": "shed", "plain": ["is"], "dated": ["closed"], "refused": ["org"], "key": "q"}, "answers": {"data": "note", "roots": {"note": "own"}, "identity": {"at": ["at"], "number": "no", "name": "who"}, "references": [], "accounts": [], "account_keys": [], "self_keys": [], "stub_keys": [], "bare_keys": [], "connection": [], "items": "nodes", "linked": []}}}}"#;
    std::fs::write(d.join("tehas-plugin.json"), m).unwrap();
    for verb in ["test", "vet"] {
        let out = operator(&[verb, &d.to_string_lossy()]);
        assert_eq!(out.status.code(), Some(78));
        let why = String::from_utf8_lossy(&out.stderr);
        assert!(
            why.contains(r"names no origin: a\u{1b}[2K\u{202e}b"),
            "{verb}: {why}"
        );
    }
}
