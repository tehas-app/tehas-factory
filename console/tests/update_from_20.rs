//! The first update of a host on 2.0.x to this release. A 2.0 console has no
//! check of its own on the pi-rukas line an instance follows: before it
//! switches current it asks the target's own lib/config.sh whether the
//! instance holds, and the target's console answers. So a `PI_RUKAS_FOLLOW`
//! whose newest release this release's sandbox image cannot run stops the
//! crossing there, whatever the console that runs the update knows.

#[path = "update/mod.rs"]
mod common;
mod releases;

use common::{has, lacks, root, s, Host, MINIMAL};
use releases::*;
use std::fs;
use std::os::unix::fs::symlink;

/// The steps of a 2.0 console from the unpacked target to the switch, with
/// no follow line check of its own: the settings check it runs, word for
/// word as its update runs it, then current moved only when that holds.
const GUARDLESS: &str = r#"tree=$TEHAS_HOME/versions/$1
if ! bash -c '. "$1/lib/config.sh" && tehas_load && tehas_require_instance_settings' _ "$tree"; then
  echo "settings: $1 asks for settings this instance does not have; nothing was switched"
  exit 78
fi
ln -sfn "versions/$1" "$TEHAS_HOME/current"
"#;

/// A home on v2.0.1 with this release unpacked beside it as v2.1.0, as the
/// 2.0 console leaves it after its two checks of the download.
fn home_20(h: &Host) {
    let th = &h.home;
    let _ = fs::remove_dir_all(th);
    fs::create_dir_all(th.join("versions/v2.0.1")).unwrap();
    fs::write(th.join("versions/v2.0.1/VERSION"), "v2.0.1\n").unwrap();
    let tree = th.join("versions/v2.1.0");
    fs::create_dir_all(tree.join("instances")).unwrap();
    let copied = std::process::Command::new("cp")
        .args(["-R", &s(&root().join("lib")), &s(&tree.join("lib"))])
        .status()
        .unwrap();
    assert!(copied.success());
    fs::write(tree.join("VERSION"), "v2.1.0\n").unwrap();
    symlink("versions/v2.0.1", th.join("current")).unwrap();
}

/// Where current points.
fn current(h: &Host) -> String {
    fs::read_link(h.home.join("current"))
        .map(|p| s(&p))
        .unwrap_or_default()
}

fn cross(h: &Host) -> common::Run {
    h.sh(&format!("bash -c {} _ v2.1.0", shell_word(GUARDLESS)))
}

fn shell_word(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn instance_20(h: &mut Host, follow: &str) {
    let mut lines: Vec<String> = MINIMAL.iter().map(|l| l.to_string()).collect();
    lines.push(format!("PI_RUKAS_FOLLOW={follow}"));
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    instance(h, &lines);
}

#[test]
fn a_2_0_console_that_crosses_with_a_follow_line_too_low_is_stopped_by_this_release_before_it_switches(
) {
    let mut h = Host::new("from20");
    home_20(&h);
    instance_20(&mut h, "release:0.16");
    let r = cross(&h);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "PI_RUKAS_FOLLOW=release:0.16 follows a line");
    // Harm: the line to set comes first, and the older release that runs the
    // update refuses it.
    has(&r.out, "; drop the line to follow the pin this release carries, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW=release:2.2 (");
    has(
        &r.out,
        &h.instance_dir().join("instance.env").display().to_string(),
    );
    has(&r.out, "nothing was switched");
    assert_eq!(current(&h), "versions/v2.0.1");
    // The line it names is the one that crosses.
    instance_20(&mut h, "release:2.2");
    let r = cross(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "PI_RUKAS_FOLLOW");
    assert_eq!(current(&h), "versions/v2.1.0");
}

/// The host's clone holds the pi-rukas followed, as a host that built its image
/// from it does.
#[test]
fn a_commit_followed_that_is_too_old_stops_the_crossing_before_it_switches() {
    let mut h = Host::new("from20");
    for (version, crosses) in [("2.1.1", false), ("next", false), ("2.2.0", true)] {
        home_20(&h);
        h.rukas_clone(&"a".repeat(40));
        let clone = h.home.join("repos/pi-rukas");
        fs::create_dir_all(clone.join("extension")).unwrap();
        let text = format!("{{\"version\": \"{version}\"}}\n");
        fs::write(clone.join("extension/package.json"), text).unwrap();
        let git = |args: &str| h.sh(&format!("git -C '{}' {args}", s(&clone)));
        git("add extension/package.json");
        git("commit -q --no-gpg-sign -m version");
        let follow = format!("commit:{}", git("rev-parse HEAD").out.trim());
        instance_20(&mut h, &follow);
        // What install.sh asks on a host that runs from a checkout.
        let models = h.instance_dir().join("models.json");
        let listed = r#"{"providers": {"test-provider": {"apiKey": "unused", "models": [{"id": "test-model"}]}}}"#;
        fs::write(models, listed).unwrap();
        let found = h.sh("\"$TEHAS_SETTINGS_CMD\" update findings \"$(id -u)\"");
        assert_eq!(found.rc, if crosses { 0 } else { 78 }, "{}", found.out);
        if !crosses {
            has(&found.out, "PI_RUKAS_FOLLOW names ");
            // Harm: a refused value may be a secret put in the wrong place.
            lacks(&found.out, &follow);
        }
        let r = cross(&h);
        if crosses {
            assert_eq!(r.rc, 0, "{}", r.out);
            assert_eq!(current(&h), "versions/v2.1.0");
            continue;
        }
        assert_eq!(r.rc, 78, "{}", r.out);
        has(&r.out, "PI_RUKAS_FOLLOW names ");
        lacks(&r.out, &follow);
        has(&r.out, "; drop the line to follow the pin this release carries, or name a commit or branch of v2.2.0 or later, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW=release:2.2 (");
        has(&r.out, "nothing was switched");
        assert_eq!(current(&h), "versions/v2.0.1");
    }
}

#[test]
fn lines_this_release_runs_or_cannot_judge_still_cross_from_a_2_0_console() {
    let mut h = Host::new("from20");
    let commit = format!("commit:{}", "a".repeat(40));
    for follow in ["release:2", "branch:main", commit.as_str()] {
        home_20(&h);
        instance_20(&mut h, follow);
        let r = cross(&h);
        assert_eq!(r.rc, 0, "{follow}: {}", r.out);
        assert_eq!(current(&h), "versions/v2.1.0", "{follow}");
    }
    // An instance that follows no line of its own takes the pin the release
    // carries, and crosses as before.
    home_20(&h);
    instance(&mut h, MINIMAL);
    let r = cross(&h);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current(&h), "versions/v2.1.0");
}
