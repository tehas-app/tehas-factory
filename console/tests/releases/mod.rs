//! What the update tests of an older host share: the home an older version
//! left, an instance with the app's login, and the settings check an older
//! updater asks of a release tree. The release feed itself stands with no
//! served answer: a follow-up unit brings it back with its stand-ins.

use crate::common::{s, Host};
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use tehas_core::home::{Home, State};

/// The tokens and login of the app, as t_instance makes them (t_app_world).
pub fn app_world(h: &Host) {
    let state = Home::new(&h.home).state_dir();
    let until = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 86400;
    for (dir, token) in [
        ("github", "app"),
        ("adapter-cycle", "cycle"),
        ("adapter-session", "session"),
    ] {
        fs::create_dir_all(state.join(dir)).unwrap();
        fs::write(state.join(dir).join("user"), "tehas-bot[bot]\n").unwrap();
        fs::write(state.join(dir).join("token"), format!("ghs_{token}\n")).unwrap();
        fs::write(state.join(dir).join("token.expires"), format!("{until}\n")).unwrap();
    }
    fs::write(state.join("github/login"), "tehas-bot[bot]\n").unwrap();
}

/// instance.env as given, and the app world unless the host has a login
/// (t_instance).
pub fn instance(h: &mut Host, lines: &[&str]) {
    h.instance_with(lines);
    if !Home::new(&h.home).state(State::BotLogin).exists() {
        app_world(h);
    }
}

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
pub fn settings_hold(h: &Host, tree: &Path) -> crate::common::Run {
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
