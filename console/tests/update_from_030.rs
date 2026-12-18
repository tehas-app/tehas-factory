//! The update of a host on 0.30.x to this release: this release's
//! lib/config.sh answers whether a 0.30.x instance holds, the file the 0.30.x
//! updater asks before it switches current. The release feed the updater
//! listed stands with no served answer until the follow-up unit brings it
//! back. test/fixtures/install-0.30 is what a v0.30.6 install leaves in the
//! home and settings an instance of 0.30.x may set that this release renamed
//! or removed.

#[path = "update/mod.rs"]
mod common;
#[path = "releases/old.rs"]
mod old_host;
mod releases;

use common::{has, root, Host, MINIMAL};
use old_host::{lines, old_home, settings_hold};
use releases::*;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

fn old() -> PathBuf {
    root().join("test/fixtures/install-0.30")
}

fn home_030(h: &Host) {
    old_home(h, &old(), "v0.30.6");
}

/// The 0.30.x instance with each setting row of api/renames-1.0.tsv applied:
/// a renamed setting under its new name, a removed one gone.
fn renamed_030() -> Vec<String> {
    let tsv = fs::read_to_string(root().join("api/renames-1.0.tsv")).unwrap();
    let new: HashMap<&str, &str> = tsv
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[0] == "setting").then(|| (f[1], f.get(2).copied().unwrap_or("")))
        })
        .collect();
    lines(&old().join("instance.env"))
        .into_iter()
        .filter_map(|l| {
            let (key, rest) = l.split_once('=').unwrap_or((&l, ""));
            match new.get(key) {
                Some(&"") => None,
                Some(n) => Some(format!("{n}={rest}")),
                None => Some(l.clone()),
            }
        })
        .collect()
}

/// MINIMAL, TEHAS_UPDATE_FROM=release, then these lines.
fn instance_of(h: &mut Host, extra: &[String]) {
    let mut all: Vec<&str> = MINIMAL.to_vec();
    all.push("TEHAS_UPDATE_FROM=release");
    all.extend(extra.iter().map(String::as_str));
    instance(h, &all);
}

#[test]
fn this_releases_settings_check_refuses_a_0_30_x_instance_that_sets_a_renamed_setting() {
    let mut h = Host::new("from030");
    home_030(&h);
    instance_of(&mut h, &lines(&old().join("instance.env")));
    let r = settings_hold(&h, &root());
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_EASY_MERGE is no longer read");
    has(
        &r.out,
        &h.instance_dir().join("instance.env").display().to_string(),
    );
}

#[test]
fn this_releases_settings_check_lists_every_renamed_removed_or_building_line_of_a_0_30_x_host_at_once(
) {
    let mut h = Host::new("from030");
    home_030(&h);
    let mut extra = lines(&old().join("instance.env"));
    extra.push("TEHAS_OVERLAP_HOLD=1".into());
    extra.push("TEHAS_REMOTE_RUNNER=on".into());
    instance_of(&mut h, &extra);
    let env = h.join("home/.config/tehas/env");
    fs::create_dir_all(env.parent().unwrap()).unwrap();
    fs::write(&env, "TEHAS_BOT_LOGIN=acme[bot]\n").unwrap();
    let r = settings_hold(&h, &root());
    assert_eq!(r.rc, 78, "{}", r.out);
    for name in [
        "TEHAS_TICKET_CONCURRENCY",
        "TEHAS_CONCURRENCY",
        "TEHAS_REFRESH_MAX",
        "TEHAS_OWNER",
        "TEHAS_INDEXING",
        "TEHAS_EASY_MERGE",
        "TEHAS_CYCLE_REPORT",
        "TEHAS_OVERLAP_HOLD",
    ] {
        has(&r.out, &format!("tehas: {name} is no longer read: "));
    }
    let dir = h.instance_dir().display().to_string();
    has(&r.out, &format!("tehas: TEHAS_REMOTE_RUNNER is on and remote-runner is still being built in this release: set it to off or take the line out (see {dir}/instance.env)"));
    has(&r.out, &format!("tehas: TEHAS_BOT_LOGIN is no longer read: the bot is the GitHub App's login, kept in state/github/login, so take the line out (see {})", env.display()));
    assert_eq!(
        r.out.lines().filter(|l| l.starts_with("tehas: ")).count(),
        10,
        "{}",
        r.out
    );
}

#[test]
fn with_the_renames_applied_this_releases_settings_check_holds() {
    let mut h = Host::new("from030");
    home_030(&h);
    instance_of(&mut h, &renamed_030());
    let r = settings_hold(&h, &root());
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &fs::read_to_string(h.instance_dir().join("instance.env")).unwrap(),
        "TEHAS_MAX_CYCLES=3",
    );
}
