//! The parts the update tests of an older host share: the home the older
//! version left and the settings check its updater asks of a release tree.
//! A 2.0 host brings its own home, so only the older-host suites take
//! this file; as part of `releases` its lines would be dead weight in the
//! 2.0 suite's binary.

use crate::update_host::{s, Host};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use tehas_core::home::{Home, State};

/// The home an older version left, running `version` from current:
/// `fixture` holds its versions.env, its key and its VERSION.
pub fn old_home(h: &Host, fixture: &Path, version: &str) {
    let th = &h.home;
    let _ = fs::remove_dir_all(th);
    h.clear_calls();
    for d in [
        format!("versions/{version}"),
        "release".into(),
        "state".into(),
    ] {
        fs::create_dir_all(th.join(d)).unwrap();
    }
    fs::write(th.join(".tehas-home"), "").unwrap();
    fs::copy(fixture.join("versions.env"), th.join("versions.env")).unwrap();
    fs::copy(
        fixture.join("release/minisign.pub"),
        th.join("release/minisign.pub"),
    )
    .unwrap();
    fs::copy(
        fixture.join("VERSION"),
        th.join(format!("versions/{version}/VERSION")),
    )
    .unwrap();
    symlink(format!("versions/{version}"), th.join("current")).unwrap();
    fs::write(
        Home::new(th).state(State::ReleaseHistory),
        format!("{version}\n"),
    )
    .unwrap();
}

/// The settings check an older updater asks of a release tree before it
/// switches current.
pub fn settings_hold(h: &Host, tree: &Path) -> crate::update_host::Run {
    h.sh(&format!(
        ". '{}/lib/config.sh' && tehas_load && tehas_require_instance_settings",
        s(tree)
    ))
}

/// The lines of a file.
pub fn lines(p: &Path) -> Vec<String> {
    fs::read_to_string(p)
        .unwrap()
        .lines()
        .map(str::to_string)
        .collect()
}
