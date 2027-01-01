//! What the update tests of an older host share: an instance with the app's
//! login. The home an older version left and the settings check its updater
//! asks stand in `old.rs`, taken by the older-host suites alone; where
//! current points is asked by the suites that switch, beside their own
//! cases. The release feed itself stands with no served answer: a follow-up
//! unit brings it back with its stand-ins.

/// The older home and its settings check, for the older-host suites.
pub mod old;

use crate::update_host::Host;
use std::fs;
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
