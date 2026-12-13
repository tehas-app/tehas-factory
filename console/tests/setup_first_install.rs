//! `tehas setup` on a fresh host with an upstream named and no adapter
//! host yet, run as libexec/setup execs it: the console's `setup run`
//! beside this repository's real install.sh. setup runs install.sh twice;
//! the first run's first install takes the owed file away and leaves
//! env.sh, so the second run is the first install only by setup's word.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::fs;
use tehas_core::home::{Home, State};

const SPKI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

/// `console setup run` as libexec/setup execs it, on a fresh home.
fn setup(h: &Host) -> Run {
    h.sh(&format!(
        "'{}' setup run '{}' \"$(id -u)\" \"$BASH\" --endpoint http://models.example/v1 --no-build",
        h.console().display(),
        h.checkout.join("libexec").display()
    ))
}

#[test]
fn the_second_install_of_a_fresh_upstream_setup_is_still_the_first() {
    let mut h = Host::new("setup-first");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    // A directory stands at the product's clone, so the run asks gh
    // for no clone and leaves it as it is.
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    let r = setup(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    let deferred = r
        .out
        .matches("tehas: the ids of the accounts come with the first update")
        .count();
    assert_eq!(
        deferred, 2,
        "both installs read the first install: {}",
        r.out
    );
    lacks(&r.out, "nothing was installed");
    has(&r.out, "no adapter host answers yet");
    assert!(
        !Home::new(&h.home).state(State::FirstInstall).exists(),
        "the first install finished"
    );
}

/// The one place install.sh looks the default branch up over the
/// network runs no git of the person's home on the upstream path: a
/// libcurl that ignores NETRC looks for `~/.netrc` in HOME, and the
/// person's netrc login must answer no 401 through this child. The call
/// goes with HOME at the empty directory of the run's own, the one the
/// console makes for its own git.
#[test]
fn the_upstream_install_runs_its_network_git_with_the_run_own_home() {
    let mut h = Host::new("install-set-head-home");
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
        "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    // The product's clone stands, and TEHAS_BRANCH is named nowhere, so
    // install.sh makes its one network git call. The stub git writes what
    // it was asked and the home it stands in.
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"test-model\"}]}'",
    );
    // rev-parse passes to the real git: install.sh records the platform's
    // commit with it, and an empty answer would stop the install before
    // the call this law reads.
    let real_git = std::process::Command::new("which")
        .arg(tehas_core::testing::GIT_BIN)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    assert!(!real_git.is_empty(), "a real git stands beside the stub");
    tehas_core::testing::write_exe(
        h.join("bin/git"),
        format!(
            "#!/bin/sh\ncase \"$*\" in\n  *rev-parse*) exec {real_git} \"$@\" ;;\nesac\n{{\n  echo \"GIT $*\"\n  echo \"HOME=$HOME\"\n  echo \"NETRC=${{NETRC:-}}\"\n}} >>\"$T/git-calls\"\nexit 0\n"
        ),
    )
    .unwrap();
    let r = setup(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    let log = fs::read_to_string(h.join("git-calls")).unwrap_or_default();
    let lines: Vec<&str> = log.lines().collect();
    let at = lines
        .iter()
        .position(|l| l.ends_with("remote set-head origin -a"))
        .unwrap_or_else(|| panic!("install.sh made its network git call: {log}"));
    assert_eq!(
        lines[at + 1],
        format!(
            "HOME={}",
            Home::new(&h.home).state_dir().join("git-home").display()
        ),
        "the network git runs with the home of the run's own, not the person's: {log}"
    );
    assert_eq!(
        lines[at + 2],
        "NETRC=/dev/null",
        "the call also names the empty netrc: {log}"
    );
}
