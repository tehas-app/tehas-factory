//! `xtask gh-lines` as the release gate calls it: the built program. What it
//! measures and says is held in console/xtask/src/gh_lines/command_tests.rs.

use std::process::Command;

#[test]
fn the_built_command_knows_its_words() {
    let clone = ["--root", ".", "--source", ".", "--commit", "d"];
    for (rest, why) in [
        (
            &["--face", "true", "--unknown", "stop"][..],
            "with a / in it",
        ),
        (
            &["--face", "./x", "--unknown", "maybe"],
            "usage: xtask gh-lines",
        ),
        (&[], "usage: xtask gh-lines"),
    ] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
        let out = command.arg("gh-lines").args(clone).args(rest).output();
        let out = out.unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(64), "{rest:?}: {err}");
        assert!(
            err.contains(why) && out.stdout.is_empty(),
            "{rest:?}: {err}"
        );
    }
}
