//! `tehas plugin` while a release holds plugins, end to end through
//! bin/tehas and the settings load: the list and its `--json` form answer
//! with 0 and write nothing, every other verb that needs the feature still
//! stops with 78, and `TEHAS_PLUGIN=on` stops even the list at the load.

mod common;

use common::{root, MINIMAL};
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use tehas_core::testdir::TestDir;

const PIN: &str = "0123456789abcdef0123456789abcdef01234567";

/// A host with a fresh, empty home and an instance of the minimal settings
/// and `more`.
struct Fresh {
    t: TestDir,
}

impl Fresh {
    fn new(name: &str, more: &[&str]) -> Fresh {
        let t = TestDir::new(&format!("plugin-list-{name}"));
        fs::create_dir_all(t.join("home/tehas")).unwrap();
        fs::create_dir_all(t.join("instance")).unwrap();
        fs::create_dir_all(t.join("tmp")).unwrap();
        let mut lines: Vec<&str> = MINIMAL.to_vec();
        lines.extend_from_slice(more);
        fs::write(
            t.join("instance/instance.env"),
            format!("{}\n", lines.join("\n")),
        )
        .unwrap();
        Fresh { t }
    }

    fn home(&self) -> PathBuf {
        self.t.join("home/tehas")
    }

    /// bin/tehas of the checkout with these words: its exit status, standard
    /// output and standard error.
    fn tehas(&self, words: &[&str]) -> (i32, String, String) {
        let out = Command::new(root().join("bin/tehas"))
            .args(words)
            .env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", self.home())
            .env("TEHAS_INSTANCE_DIR", self.t.join("instance"))
            .env("TEHAS_CONSOLE", env!("CARGO_BIN_EXE_console"))
            .env("TEHAS_SETTINGS_CMD", env!("CARGO_BIN_EXE_console"))
            .env("TMPDIR", self.t.join("tmp"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }
}

/// The list and its `--json` form answer with 0 on a fresh, empty home
/// while the release holds plugins, with no pin and with one.
#[test]
fn the_list_answers_under_the_hold() {
    let pin = format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}");
    for (name, more) in [("bare", vec![]), ("pinned", vec![pin.as_str()])] {
        let h = Fresh::new(name, &more);
        let (rc, out, err) = h.tehas(&["plugin"]);
        assert_eq!(rc, 0, "{name}: {out}{err}");
        let (rc, out, err) = h.tehas(&["plugin", "--json"]);
        assert_eq!(rc, 0, "{name}: {out}{err}");
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["api"], 1, "{out}");
    }
}

/// Review, skills and test still need the feature: 78 under the hold.
#[test]
fn every_other_verb_stops_under_the_hold() {
    let h = Fresh::new(
        "verbs",
        &[&format!(
            "TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}"
        )],
    );
    let folder = h.t.join("plugin");
    fs::create_dir_all(&folder).unwrap();
    let folder = folder.to_str().unwrap();
    for words in [
        &["plugin", "review", "floorplan"][..],
        &["plugin", "review", "floorplan", "--json"],
        &["plugin", "skills"],
        &["plugin", "skills", "--json"],
        &["plugin", "test", folder],
    ] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 78, "{words:?}: {out}{err}");
        assert!(
            err.contains("needs the feature plugins"),
            "{words:?}: {err}"
        );
    }
}

/// TEHAS_PLUGIN=on is refused at the load, before the list is reached.
#[test]
fn the_switch_on_stops_the_list_at_the_load() {
    let h = Fresh::new("switch", &["TEHAS_PLUGIN=on"]);
    for words in [&["plugin"][..], &["plugin", "--json"]] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 78, "{words:?}: {out}{err}");
        assert!(
            err.contains("TEHAS_PLUGIN is on and this release does not turn plugins on"),
            "{err}"
        );
        assert!(out.is_empty(), "{out}");
    }
}
