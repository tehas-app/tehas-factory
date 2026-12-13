//! The host route of the gh wrapper (#4860): `tehas-gh host` hands a call of
//! its table to the home's `libexec/tehas-cycle gh-port` where the adapter
//! host serves the home, and runs the real gh otherwise or when the port
//! answers 75. The real gh here is `echo`, which prints the words it was
//! given, and tehas-cycle a script that prints its own and ends with the
//! status the case asks.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Home(PathBuf);

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn home(name: &str) -> Home {
    let d = std::env::temp_dir().join(format!("tehas-gh-route-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("libexec")).expect("the home is made");
    std::fs::write(d.join("libexec/tehas-adapter"), "").expect("the adapter host is put");
    let cycle = d.join("libexec/tehas-cycle");
    std::fs::write(&cycle, "#!/bin/sh\necho \"port: $*\"\nexit ${PORT_RC:-0}\n")
        .expect("the stand-in is put");
    std::fs::set_permissions(&cycle, std::fs::Permissions::from_mode(0o755))
        .expect("the stand-in runs");
    Home(d)
}

/// The wrapper's stdout and status for `words`, the port ending with `rc`.
fn run(home: &Path, rc: i32, words: &str) -> (String, i32) {
    let echo = ["/bin/echo", "/usr/bin/echo"]
        .into_iter()
        .find(|p| Path::new(p).exists())
        .expect("an echo");
    let o = Command::new(env!("CARGO_BIN_EXE_tehas-gh"))
        .arg("host")
        .arg(echo)
        .arg(home.join("writes.log"))
        .args(words.split(' '))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("TEHAS_HOME", home)
        .env("TEHAS_REPO", "o/r")
        .env("TEHAS_ADAPTER_SOCK_DIR", "/nonexistent")
        .env("GH_TOKEN", "t")
        .env("PORT_RC", rc.to_string())
        .output()
        .expect("tehas-gh runs");
    (
        String::from_utf8_lossy(&o.stdout).into_owned(),
        o.status.code().unwrap_or(-1),
    )
}

#[test]
fn a_call_of_the_table_goes_to_the_port_and_its_answer_is_the_wrapper_s() {
    let h = home("port");
    let (out, rc) = run(&h.0, 0, "issue view 1 --json title -R o/r");
    assert_eq!(out, "port: gh-port issue view 1 --json title -R o/r\n");
    assert_eq!(rc, 0);
}

#[test]
fn a_port_that_did_not_take_the_call_leaves_it_to_gh() {
    let h = home("fallback");
    let (out, rc) = run(&h.0, 75, "issue view 1 --json title -R o/r");
    assert_eq!(
        out,
        "port: gh-port issue view 1 --json title -R o/r\nissue view 1 --json title -R o/r\n"
    );
    assert_eq!(rc, 0);
}

#[test]
fn a_write_the_port_failed_is_not_sent_again_by_gh() {
    let h = home("failed");
    let (out, rc) = run(&h.0, 1, "issue comment 1 --body b -R o/r");
    assert_eq!(out, "port: gh-port issue comment 1 --body b -R o/r\n");
    assert_eq!(rc, 1);
}

#[test]
fn another_repository_or_a_call_not_in_the_table_goes_to_gh() {
    let h = home("elsewhere");
    for words in ["issue view 1 --json title -R x/y", "pr list -R o/r"] {
        let (out, rc) = run(&h.0, 0, words);
        assert_eq!(out, format!("{words}\n"), "{words}");
        assert_eq!(rc, 0, "{words}");
    }
}

#[test]
fn without_the_adapter_host_every_call_goes_to_gh() {
    let h = home("bare");
    std::fs::remove_file(h.0.join("libexec/tehas-adapter")).expect("the adapter host goes");
    let (out, _) = run(&h.0, 0, "issue view 1 --json title -R o/r");
    assert_eq!(out, "issue view 1 --json title -R o/r\n");
}
