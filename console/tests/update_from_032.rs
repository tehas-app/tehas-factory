//! The update of a host on 0.32.x to this release. 0.31.x and 0.32.x refuse
//! every setting 1.0 renamed or removed, so an instance that loads there holds
//! here. The release feed the updater listed stands with no served answer
//! until the follow-up unit brings it back. test/fixtures/install-0.32 is
//! what a v0.32.0 install leaves in the home and an instance that v0.32.0
//! loads.

#[path = "update/mod.rs"]
mod common;
#[path = "releases/old.rs"]
mod old_host;
mod releases;

use common::{root, Host, MINIMAL};
use old_host::{lines, old_home, settings_hold};
use releases::*;
use std::path::PathBuf;

fn old() -> PathBuf {
    root().join("test/fixtures/install-0.32")
}

fn home_032(h: &Host) {
    old_home(h, &old(), "v0.32.0");
}

/// MINIMAL, TEHAS_UPDATE_FROM=release, the 0.32.x instance, then `extra`.
fn instance_032(h: &mut Host, extra: &[&str]) {
    let old_lines = lines(&old().join("instance.env"));
    let mut all: Vec<&str> = MINIMAL.to_vec();
    all.push("TEHAS_UPDATE_FROM=release");
    all.extend(old_lines.iter().map(String::as_str));
    all.extend(extra);
    instance(h, &all);
}

#[test]
fn an_instance_that_0_32_x_loads_holds_on_this_releases_settings_check_unchanged() {
    let mut h = Host::new("from032");
    home_032(&h);
    instance_032(&mut h, &[]);
    let r = settings_hold(&h, &root());
    assert_eq!(r.rc, 0, "{}", r.out);
}
