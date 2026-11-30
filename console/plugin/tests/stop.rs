//! `tehas-plugin` with a home whose shim of the host's program cannot be
//! run: the program builds its code host before any work, so even `tick`
//! stops naming the shim instead of reaching GitHub past the bot's token
//! and the write log, unmeasured and exit 0 (#3694, hard rule 2).

use std::process::Command;
use tehas_core::testdir::TestDir;

#[test]
fn a_home_whose_shim_cannot_be_run_stops_the_tick_exit_78() {
    let dir = TestDir::new("plugin-tick-stop");
    let out = Command::new(env!("CARGO_BIN_EXE_tehas-plugin"))
        .arg("tick")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TEHAS_HOME", dir.path())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(78), "{text}");
    assert!(
        text.contains(&format!("{}/shim/gh", dir.path().display())),
        "{text}"
    );
}
