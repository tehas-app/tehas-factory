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
