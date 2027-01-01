//! The stub log of a failed case names only the stubs that did not finish,
//! and gives each finished one its exit status and standard error.

use crate::common;

use common::World;
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};

fn call(w: &World, name: &str) -> std::process::ExitStatus {
    Command::new(w.t().join("bin").join(name))
        .env("T", w.t())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
}

/// The names of a stub's files are fixed when the stub is made, not read
/// from the environment: attach runs its verb under `timeout` with
/// `env_clear` (#3661), and a stub whose log path came out of a lost `$T`
/// wrote to `/calls`, polluted the answer with its error line, and turned
/// the image cases red.
#[test]
fn a_stub_records_into_its_own_world_dir_with_a_cleared_environment() {
    let w = World::new("stub-pin");
    w.stub("logger", "echo logged");
    let out = Command::new(w.t().join("bin").join("logger"))
        .arg("a word")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "logger: {:?}", out);
    assert!(
        out.stderr.is_empty(),
        "stderr {:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    // The call line is the arguments the stub saw, so a call with none
    // would leave the file empty; the word shows the call reached the
    // pinned calls file.
    assert_eq!(w.calls("logger"), "a word\n");
}

#[test]
fn only_a_killed_stub_is_reported_as_not_finished() {
    let w = World::new("stub-log");
    w.stub("done", "echo said >&2\nexit 3");
    w.stub("signalled", "kill -TERM \"$BASHPID\"");
    w.stub("killed", "echo half >&2\nkill -KILL \"$$\"");

    assert_eq!(call(&w, "done").code(), Some(3));
    assert_eq!(call(&w, "signalled").code(), Some(128 + 15));
    assert_eq!(call(&w, "killed").signal(), Some(9));

    let log = std::fs::read_to_string(w.t().join("stub.log")).unwrap();
    assert_eq!(log, "done rc=3\nsaid\nsignalled rc=143\n");
    let unfinished = w.unfinished();
    assert_eq!(unfinished.len(), 1, "{unfinished:?}");
    let (stub, err) = &unfinished[0];
    assert!(stub.starts_with("killed."), "{stub}");
    assert_eq!(err, "half\n");
}
