//! `tehas plugin` end to end through bin/tehas and the settings load:
//! while the feature is off the list and its `--json` form answer with 0
//! and write nothing, every other verb that needs the feature stops with
//! 78, and `TEHAS_PLUGIN=on` loads and lists the plugins of the settings.

use crate::common;

use common::{git, root, MINIMAL, SYSTEMCTL_BIN};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tehas_core::home::{Home, State};
use tehas_core::plugin::enablement::Enablement;
use tehas_core::plugin::state::{State as PluginState, Word};
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

/// The flag that asks the list for one JSON object.
const JSON: &str = "--json";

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
        // No run here reaches the units of the machine.
        fs::create_dir_all(t.join("bin")).unwrap();
        write_exe(t.join("bin").join(SYSTEMCTL_BIN), "#!/bin/sh\nexit 0\n").unwrap();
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
        self.tehas_given(words, Stdio::null())
    }

    /// [`Fresh::tehas`] with this standard input.
    fn tehas_given(&self, words: &[&str], stdin: Stdio) -> (i32, String, String) {
        let out = Command::new(root().join("bin/tehas"))
            .args(words)
            .env_clear()
            .env(
                "PATH",
                format!(
                    "{}:{}",
                    self.t.join("bin").display(),
                    std::env::var("PATH").unwrap_or_default()
                ),
            )
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", self.home())
            .env("TEHAS_INSTANCE_DIR", self.t.join("instance"))
            .env("TEHAS_CONSOLE", env!("CARGO_BIN_EXE_console"))
            .env("TEHAS_SETTINGS_CMD", env!("CARGO_BIN_EXE_console"))
            .env("TMPDIR", self.t.join("tmp"))
            .stdin(stdin)
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    /// Every path under the home and the instance, with its size and
    /// modification time.
    fn tree(&self) -> BTreeMap<PathBuf, (u64, i64, i64)> {
        let mut all = BTreeMap::new();
        for top in [self.home(), self.t.join("instance")] {
            walk(&top, &mut all);
        }
        all
    }
}

fn walk(dir: &Path, all: &mut BTreeMap<PathBuf, (u64, i64, i64)>) {
    let m = fs::symlink_metadata(dir).unwrap();
    all.insert(dir.to_path_buf(), (m.size(), m.mtime(), m.mtime_nsec()));
    if m.is_dir() {
        for e in fs::read_dir(dir).unwrap() {
            walk(&e.unwrap().path(), all);
        }
    }
}

/// The list and its `--json` form answer with 0 on a fresh, empty home
/// while the feature is off, with no pin and with one.
#[test]
fn the_list_answers_while_the_feature_is_off() {
    let pin = format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}");
    for (name, more) in [("bare", vec![]), ("pinned", vec![pin.as_str()])] {
        let h = Fresh::new(name, &more);
        let (rc, out, err) = h.tehas(&["plugin"]);
        assert_eq!(rc, 0, "{name}: {out}{err}");
        assert!(
            out.ends_with("\trefused: not installed: libexec has no tehas-adapter\n"),
            "{out}"
        );
        assert!(
            out.lines().last().unwrap().starts_with("github\tadapter "),
            "{out}"
        );
        let (rc, out, err) = h.tehas(&["plugin", JSON]);
        assert_eq!(rc, 0, "{name}: {out}{err}");
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(j["api"], 1, "{out}");
        assert_eq!(j["adapter"], "github", "{out}");
        // An install from a checkout carries no adapter.
        let adapter = j["plugins"].as_array().unwrap().last().unwrap();
        assert_eq!(adapter["kind"], "adapter", "{out}");
        assert_eq!(adapter["state"], "refused", "{out}");
        assert_eq!(
            adapter["refusal"], "not installed: libexec has no tehas-adapter",
            "{out}"
        );
        let pinned: Vec<&serde_json::Value> = j["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["name"] == "floorplan")
            .collect();
        assert_eq!(pinned.len(), usize::from(name == "pinned"), "{out}");
        for p in pinned {
            assert_eq!(p["state"], "off", "{out}");
            assert_eq!(
                p["refusal"], "this plugin needs the feature plugins: set TEHAS_PLUGIN=on",
                "{out}"
            );
        }
    }
}

/// The schema check the core's tests hold api/ to.
mod fits {
    use serde_json::{json, Value};
    include!("../../core/src/plugin/schema/fits.rs");
}

/// With the feature off the list answers with JSON its schema holds,
/// however many plugins a host pins up to TEHAS_PLUGINS_MAX's default of
/// 42, and with a plugin an annex delivered after them.
#[test]
fn the_list_with_the_feature_off_fits_its_schema_with_many_plugins() {
    let schema = fs::read_to_string(root().join("api/plugin.schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    for count in [5, 42] {
        let pins: Vec<String> = (0..count)
            .map(|i| format!("p{i}=https://github.com/acme/p{i}@{PIN}"))
            .collect();
        let h = Fresh::new(
            &format!("many{count}"),
            &[&format!("TEHAS_PLUGINS='{}'", pins.join(" "))],
        );
        // Industry's vouched set names one plugin of an annex: its row
        // follows the pins.
        let set = serde_json::json!({"obeya": {"annex": "obeya", "tag": "v1.1.0",
            "key_sha256": "b".repeat(64), "plugins": [{"name": "panel",
            "repo_id": "R_kgDOH3xk7c", "commit": PIN, "package_sha256": "c".repeat(64)}]}});
        let vouched = h.t.join("instance/vouched.json");
        fs::write(&vouched, set.to_string()).unwrap();
        fs::set_permissions(&vouched, fs::Permissions::from_mode(0o600)).unwrap();
        let (rc, out, err) = h.tehas(&["plugin", JSON]);
        assert_eq!(rc, 0, "{count}: {out}{err}");
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        let rows = j["plugins"].as_array().unwrap();
        assert_eq!(rows.len(), count + 2, "{out}");
        assert_eq!(rows[count]["annex"], "obeya", "{out}");
        assert!(rows[..=count].iter().all(|p| p["state"] == "off"), "{out}");
        assert_eq!(rows[count + 1]["kind"], "adapter", "{out}");
        assert!(fits::fits(&j, &schema), "{count} pins: {out}");
    }
}

/// The eight verbs that need the feature still stop: 78 while it is off.
#[test]
fn every_other_verb_stops_while_the_feature_is_off() {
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
        &["plugin", "review", "floorplan", JSON],
        &["plugin", "skills"],
        &["plugin", "skills", JSON],
        &["plugin", "views"],
        &["plugin", "views", JSON],
        &["plugin", "take", "floorplan", PIN],
        &["plugin", "disable", "floorplan", "--yes", PIN],
        &["plugin", "remove", "floorplan", "--yes", PIN],
        &["plugin", "update", "floorplan"],
        &["plugin", "test", folder],
    ] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 78, "{words:?}: {out}{err}");
        assert!(
            err.contains("needs the feature plugins"),
            "{words:?}: {err}"
        );
    }
    // `enable` turns the feature on, so it goes on to ask the repository.
    let gone = "https://127.0.0.1:1/acme/guard@v1.0.0";
    let (rc, out, err) = h.tehas(&["plugin", "enable", gone]);
    assert_eq!((rc, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("nothing is written"), "{err}");
}

/// TEHAS_PLUGIN=on loads, and the list answers with the plugin of the
/// settings: its row is of the settings' pin and no longer off.
#[test]
fn the_switch_on_loads_and_lists_the_pinned_plugin() {
    let pin = format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}");
    let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN=\"{PIN} view\"");
    let h = Fresh::new(
        "switch",
        &[
            "TEHAS_PLUGIN=on",
            "TEHAS_DOMAIN=example.test",
            "TEHAS_PLUGIN_ACCESS=read",
            &pin,
            &grants,
        ],
    );
    for words in [&["plugin"][..], &["plugin", JSON]] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 0, "{words:?}: {out}{err}");
    }
    let (rc, out, err) = h.tehas(&["plugin", JSON]);
    assert_eq!(rc, 0, "{out}{err}");
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    let rows = j["plugins"].as_array().unwrap();
    let floorplan = rows.iter().find(|p| p["name"] == "floorplan").expect(&out);
    assert_eq!(floorplan["state"], "unbuilt", "{out}");
    assert_eq!(floorplan["refusal"], serde_json::Value::Null, "{out}");
    assert_eq!(floorplan["grants"], serde_json::json!(["view"]), "{out}");
}

/// `tehas plugin views` on three plugins that git holds: what it prints
/// fits its schema, and no file of the home or the instance is written.
#[test]
fn the_views_fit_their_schema_and_the_list_changes_no_file() {
    let schema = fs::read_to_string(root().join("api/plugin-views.schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    let names = ["one", "two", "three"];
    let made: Vec<(TestDir, String, String)> = names.iter().map(|n| viewed(n)).collect();
    let mut pins = Vec::new();
    let on = [
        "TEHAS_PLUGIN=on",
        "TEHAS_DOMAIN=example.test",
        "TEHAS_PLUGIN_ACCESS=read",
    ];
    let mut lines: Vec<String> = on.map(str::to_string).to_vec();
    for (name, (_, commit, _)) in names.iter().zip(&made) {
        pins.push(format!("{name}=https://127.0.0.1:1/acme/{name}@{commit}"));
        let key = name.to_uppercase();
        lines.push(format!(
            "TEHAS_PLUGIN_GRANTS_{key}=\"{commit} view:host menu action:refresh\""
        ));
    }
    pins.push(format!("four=https://127.0.0.1:1/acme/four@{PIN}"));
    lines.push(format!("TEHAS_PLUGINS=\"{}\"", pins.join(" ")));
    let h = Fresh::new(
        "views",
        &lines.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    for (name, (from, commit, sha256)) in names.iter().zip(&made) {
        let at = h.home().join("plugins").join(name);
        fs::create_dir_all(&at).unwrap();
        let (from, to) = (from.join(".git"), at.join("repo.git"));
        let (from, to) = (from.to_string_lossy(), to.to_string_lossy());
        git(&at, &["clone", "--quiet", "--bare", &from, &to]);
        let mut state = PluginState::new(Word::Ready, commit);
        state.manifest_sha256 = Some(sha256.clone());
        fs::write(at.join("state.json"), state.json()).unwrap();
        fs::write(at.join("enablement.json"), Enablement::on().json()).unwrap();
    }
    // The settings' load may leave its own files the first time.
    let (rc, out, err) = h.tehas(&["plugin", "views"]);
    assert_eq!(rc, 0, "{out}{err}");
    assert_eq!(out.lines().count(), 4, "{out}{err}");
    let before = h.tree();
    let (rc, out, err) = h.tehas(&["plugin", "views", JSON]);
    assert_eq!((rc, err.as_str()), (0, ""), "{out}");
    assert_eq!(h.tree(), before);
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(fits::fits(&j, &schema), "{out}");
    let views = j["views"].as_array().unwrap();
    let of: Vec<&serde_json::Value> = views.iter().map(|v| &v["plugin"]).collect();
    assert_eq!(of, names, "{out}");
    assert_eq!(j["left_out"][0]["plugin"], "four", "{out}");
}

/// A repository of a plugin with one view, its commit, and the sha256 of
/// its manifest.
fn viewed(name: &str) -> (TestDir, String, String) {
    let made = TestDir::new(&format!("plugin-list-viewed-{name}"));
    let manifest = serde_json::json!({
        "plugin": 2, "spec": "2.0.0-r8", "name": name, "label": "Host",
        "timeout": 60, "driver": "dist/driver/main.js",
        "asks": ["view:host", "action:refresh"],
        "actions": {"refresh": {"label": "Refresh"}},
        "views": [{"id": "host", "entry": "dist/view/index.html", "open": "dock"}],
    })
    .to_string();
    for (path, text) in [
        ("tehas-plugin.json", manifest.as_str()),
        (
            "dist/driver/main.js",
            "export function run(c) { return c; }\n",
        ),
        ("dist/view/index.html", "<!doctype html><p>x</p>\n"),
    ] {
        fs::create_dir_all(made.join(path).parent().unwrap()).unwrap();
        fs::write(made.join(path), text).unwrap();
    }
    git(&made, &["init", "--quiet"]);
    git(&made, &["add", "--all"]);
    let named = ["-c", "user.name=t", "commit", "--quiet", "-m", "x"];
    git(&made, &named);
    let commit = git(&made, &["rev-parse", "HEAD"]);
    let sha256 = tehas_core::sum::sha256_hex(manifest.as_bytes());
    (made, commit, sha256)
}

/// A plugin pinned at a version, with the feature on and off, granted and
/// not: the list answers, its JSON fits the schema and a row with no commit
/// is one nobody granted. A branch stops the command as a broken setting.
#[test]
fn a_version_is_listed_and_a_branch_stops_the_command() {
    let schema = fs::read_to_string(root().join("api/plugin.schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema).unwrap();
    let at = |tag: &str| format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{tag}");
    let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN={PIN}");
    let version = at("v1.2.0");
    for (name, on, granted, state) in [
        ("version-off", false, true, "off"),
        ("version-off-new", false, false, "off"),
        ("version-new", true, false, "refused"),
        ("version-granted", true, true, "unbuilt"),
    ] {
        let mut lines = vec![version.as_str()];
        lines.extend(on.then_some("TEHAS_PLUGIN=on"));
        lines.extend(granted.then_some(grants.as_str()));
        let (rc, out, err) = Fresh::new(name, &lines).tehas(&["plugin", JSON]);
        assert_eq!(rc, 0, "{name}: {out}{err}");
        let j: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert!(fits::fits(&j, &schema), "{name}: {out}");
        let p = &j["plugins"][0];
        assert_eq!(
            (&p["version"], &p["state"]),
            (&"v1.2.0".into(), &state.into())
        );
        let commit = granted.then_some(PIN);
        assert_eq!(p["commit"], serde_json::json!(commit), "{name}");
    }
    let main = at("main");
    let (rc, out, err) = Fresh::new("version-branch", &[&main]).tehas(&["plugin"]);
    assert_eq!(rc, 78, "{out}{err}");
    assert!(err.contains("or a version's tag"), "{err}");
}

/// The accepted list's external entry speaks in both answers: the row
/// `--json` prints says `external` true beside `vetted_serial`, the
/// listing says it beside the name, and every other row leaves the field
/// out. The whole object fits `api/plugin.schema.json`. The schema of 2.2
/// refuses it for the external row alone: before the host accepted the
/// list, the same settings answered with rows that schema takes.
#[test]
fn an_accepted_external_entry_shows_in_the_listing_and_the_json() {
    let pin = format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}");
    let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN=\"{PIN} view\"");
    let h = Fresh::new(
        "external",
        &[
            "TEHAS_PLUGIN=on",
            "TEHAS_DOMAIN=example.test",
            "TEHAS_PLUGIN_ACCESS=read",
            &pin,
            &grants,
        ],
    );
    // The list the update accepted: floorplan stands vetted at the pin
    // with the external map of the third-party row of
    // api/vetted-list.sample.json.
    let mut list: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(root().join("api/vetted-list.sample.json")).unwrap(),
    )
    .unwrap();
    // api/plugin.schema.json of the tag v2.2.1, kept beside tehas-core's
    // tests.
    let of_2_2: serde_json::Value = serde_json::from_str(include_str!(
        "../../core/src/plugin/schema/plugin.schema.2.2.json"
    ))
    .unwrap();
    let (rc, out, err) = h.tehas(&["plugin", JSON]);
    assert_eq!(rc, 0, "{out}{err}");
    let before: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(
        fits::fits(&before, &of_2_2),
        "a field or value the schema of 2.2 does not take: a released \
         industry (2.1.0, 2.2.0) refuses the adapter's row for one unknown field: {out}"
    );
    let external = list["plugins"][3]["vetted"]["external"].clone();
    list["plugins"][1]["state"] = serde_json::json!("vetted");
    list["plugins"][1]["vetted"] = serde_json::json!({
        "repo": "acme/tehas-plugin-floorplan",
        "commit": PIN,
        "version": "1.0.0",
        "dist_sha256": "a".repeat(64),
        "manifest_sha256": "b".repeat(64),
        "vendor": {},
        "wasm": {},
        "external": external,
        "grants": ["view"],
        // concat: the state words are owned by tehas-core (R1), as in
        // the core's own `WORLD_PLUGIN`.
        "policy": concat!("tehas", ":plugin@2.0.0"),
        "tests": "passed",
        "blessed": false,
        "state": "vetted",
        "at": "2026-12-02T00:00:00Z",
        "by": "vet.yml",
    });
    let at = tehas_core::home::Home::new(h.home()).state(tehas_core::home::State::VettedList);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(&at, list.to_string()).unwrap();
    let schema: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root().join("api/plugin.schema.json")).unwrap())
            .unwrap();
    let (rc, listed, err) = h.tehas(&["plugin"]);
    assert_eq!(rc, 0, "{listed}{err}");
    assert!(
        listed.contains("floorplan external\t"),
        "the listing: {listed}"
    );
    let (rc, out, err) = h.tehas(&["plugin", JSON]);
    assert_eq!(rc, 0, "{out}{err}");
    assert!(
        fits::fits(&serde_json::from_str(&out).unwrap(), &schema),
        "{out}"
    );
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    let rows = j["plugins"].as_array().unwrap();
    let floorplan = rows.iter().find(|p| p["name"] == "floorplan").expect(&out);
    assert_eq!(floorplan["external"], serde_json::json!(true), "{out}");
    for p in rows.iter().filter(|p| p["name"] != "floorplan") {
        assert_eq!(p.get("external"), None, "{out}");
    }
    assert!(!fits::fits(&j, &of_2_2), "2.2 knows no external: {out}");
    let mut others = j.clone();
    others["plugins"]
        .as_array_mut()
        .unwrap()
        .retain(|p| p["name"] != "floorplan");
    assert!(fits::fits(&others, &of_2_2), "{out}");
    // The two answers agree row by row: the listing says external beside
    // the name of just the rows the json marks true.
    for p in rows {
        let name = p["name"].as_str().unwrap();
        let said = p["external"] == serde_json::json!(true);
        let prefix = format!("{name}{}\t", if said { " external" } else { "" });
        assert!(
            listed.lines().any(|l| l.starts_with(&prefix)),
            "{name}: json says {said}, the listing: {listed}"
        );
    }
}

/// A stored list that is there and does not read is no list and no failure:
/// the listing answers as with none, on standard output alone, and names the
/// file on standard error.
#[test]
fn a_stored_list_that_does_not_read_is_said_beside_the_listing() {
    let h = Fresh::new("unread", &["TEHAS_PLUGIN=on"]);
    let answers = || [h.tehas(&["plugin"]), h.tehas(&["plugin", JSON])];
    let none = answers();
    for file in [State::OlderVettedList, State::VettedList] {
        let at = Home::new(h.home()).state(file);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(&at, "{ not a list").unwrap();
        for ((rc, out, err), was) in answers().iter().zip(&none) {
            assert_eq!((rc, out), (&0, &was.1), "{err}");
            let file = format!("tehas plugin: {} does not read: ", at.display());
            assert!(err.contains(&file), "{err}");
            assert!(err.contains("tehas update says the way out"), "{err}");
        }
        fs::remove_file(&at).unwrap();
    }
    assert_eq!(answers(), none);
}

/// Nothing that starts a host or runs a plugin reads the stored list, so one
/// that does not read stops neither: the plugin commands and the update's
/// plugins step are its only readers.
#[test]
fn only_the_plugin_commands_and_the_update_read_the_stored_list() {
    let mut files = BTreeMap::new();
    for e in fs::read_dir(root().join("console")).unwrap() {
        let at = e.unwrap().path();
        let src = if at.ends_with("src") {
            at
        } else {
            at.join("src")
        };
        if src.is_dir() {
            walk(&src, &mut files);
        }
    }
    let mut readers: Vec<String> = files
        .into_keys()
        .filter(|f| f.extension().is_some_and(|e| e == "rs"))
        .filter(|f| fs::read_to_string(f).unwrap().contains("State::VettedList"))
        .map(|f| f.strip_prefix(root()).unwrap().display().to_string())
        .collect();
    readers.sort_unstable();
    assert_eq!(
        readers,
        [
            "console/core/src/home.rs",
            "console/ops/src/plugin.rs",
            "console/ops/src/plugin/update.rs",
        ]
    );
}

/// On a fresh home the list on a feature that is on answers with 0: the
/// store is absent, and its absence reads as no runs, not a failure.
#[test]
fn the_switch_on_answers_with_no_store_in_the_home() {
    let h = Fresh::new("switch-nostore", &["TEHAS_PLUGIN=on"]);
    let (rc, out, err) = h.tehas(&["plugin"]);
    assert_eq!(rc, 0, "{out}{err}");
    // No plugin is set: the list says so and shows the adapter's own row.
    assert_eq!(out.lines().count(), 2, "{out}");
    assert!(out.contains("no plugins"), "{out}");
    assert!(out.contains("adapter"), "{out}");
    let (rc, out, err) = h.tehas(&["plugin", JSON]);
    assert_eq!(rc, 0, "{out}{err}");
    let j: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(j["plugins"].as_array().unwrap().len(), 1, "{out}");
    assert_eq!(j["plugins"][0]["kind"], "adapter", "{out}");
}

/// The list on a fresh home creates, migrates and writes nothing: every
/// path under the home and the instance is the same after it.
#[test]
fn the_list_on_a_fresh_home_writes_nothing() {
    let h = Fresh::new(
        "still",
        &[&format!(
            "TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}"
        )],
    );
    let before = h.tree();
    for words in [&["plugin"][..], &["plugin", JSON]] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 0, "{words:?}: {out}{err}");
    }
    assert_eq!(h.tree(), before);
}

/// With the feature off the list leaves a home that has the store's program
/// as it was: no database is opened, created or migrated there. The store
/// runs in the console's own process, so this test cannot see a call; the
/// unit law `with_the_feature_off_the_list_reads_nothing_of_the_home` of
/// console/ops/src/plugin.rs pins that no store is called, with readers
/// that panic if they are.
#[test]
fn the_list_with_the_feature_off_leaves_a_home_with_a_store_unchanged() {
    let h = Fresh::new(
        "nostore",
        &[&format!(
            "TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}"
        )],
    );
    let store = h.home().join("libexec/store");
    fs::create_dir_all(store.parent().unwrap()).unwrap();
    fs::write(&store, "#!/bin/sh\nexit 97\n").unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
    let before = h.tree();
    for words in [&["plugin"][..], &["plugin", JSON]] {
        let (rc, out, err) = h.tehas(words);
        assert_eq!(rc, 0, "{words:?}: {out}{err}");
    }
    let after = h.tree();
    let new: Vec<&PathBuf> = after.keys().filter(|p| !before.contains_key(*p)).collect();
    assert!(new.is_empty(), "{new:?}");
    assert_eq!(after, before);
}

/// A commit of one file with no parent, and it packed.
const TAKEN: &str = "2d0832153f90aaf5dccaa88b23e86cbf331048e6";
const PACK: &[&str] = &[
    "5041434b00000002000000039808789c8dca410e82301005d07d4f317b83a164646c620c57f96da7",
    "b109158323e1f87004dffad9aa4a4029c2e1ce29a5ec6f23780c28901c107daf2c2251e3c00e3f7b",
    "2d2b997ead337ad8a43bda67d66b7d6f986b7e92a74b7f726969ad9ae95fd9edee00a8ee2af2ad01",
    "789c333430303331514864a89821a99468adf53b419545ffdbdef6ae8333fd5a017c690a6632789c",
    "4be4020000ce006cd51031fd651f82e1b85c9b1dd81c5aaa1bfbf554",
];

/// `tehas plugin disable` and `remove` from the program's words to the file:
/// each status that needs no failing host, and a refusal that writes nothing.
#[test]
fn disable_and_remove_write_the_settings_after_a_yes() {
    let plugins = format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{PIN}");
    let grants = format!("TEHAS_PLUGIN_GRANTS_FLOORPLAN='{PIN} product'");
    let h = Fresh::new("change", &["TEHAS_PLUGIN=on", &plugins, &grants]);
    let file = h.t.join("instance/instance.env");
    let text = || fs::read_to_string(&file).unwrap();
    let was = text();
    let refused = |words: &[&str], want: i32, says: &str| {
        let (rc, out, err) = h.tehas(&[&["plugin"], words].concat());
        assert_eq!((rc, out.as_str()), (want, ""), "{words:?}: {err}");
        assert!(err.contains(says), "{words:?}: {err}");
        assert_eq!(text(), was, "{words:?}");
    };
    refused(&["update"], 64, "usage");
    refused(&["update", "floorplan", "main"], 64, "usage");
    refused(
        &["update", "floorplan", "v1.0.0", "--yes", "0123"],
        64,
        "usage",
    );
    for bad in [
        &["0"][..],
        &["1e6"],
        &["1000000000"],
        &[],
        &["5", "--tokens", "6"],
        &["5", "v1.0.0"],
    ] {
        let words = [&["update", "floorplan", "--tokens"], bad].concat();
        refused(&words, 64, "usage");
    }
    let both = ["update", "guard", "--yes", PIN, "--tokens", "5"];
    refused(&both, 64, "names no such plugin");
    refused(&["update", "guard"], 64, "names no such plugin");
    let gone = "https://127.0.0.1:1/acme/guard";
    refused(&["enable"], 64, "usage");
    refused(&["enable", gone, "v1.0.0"], 64, "usage");
    refused(&["enable", "guard"], 64, "expected an https:// address");
    refused(&["enable", gone], 1, "nothing is written");
    let there = "https://github.com/acme/floorplan@v9.0.0";
    refused(
        &["enable", there],
        64,
        "tehas plugin update floorplan v9.0.0",
    );
    for verb in ["disable", "remove"] {
        refused(&[verb], 64, "usage");
        refused(&[verb, "floorplan", "--yes"], 64, "usage");
        refused(&[verb, "floorplan", "--yes", "0123"], 64, "usage");
        refused(&[verb, "guard"], 64, "names no such plugin");
        refused(&[verb, "floorplan"], 75, "nobody can be asked here");
        refused(
            &[verb, "floorplan", "--yes", TAKEN],
            3,
            "nothing is written",
        );
    }
    let marks = h.t.join("home/.config/tehas");
    fs::create_dir_all(&marks).unwrap();
    fs::write(marks.join("env"), "TEHAS_MANAGER_VERSION=v1.0.0\n").unwrap();
    refused(
        &["disable", "floorplan", "--yes", PIN],
        78,
        "TEHAS_MANAGER_VERSION",
    );
    refused(&["update", "floorplan"], 78, "TEHAS_MANAGER_VERSION");
    refused(&["enable", gone], 78, "TEHAS_MANAGER_VERSION");
    fs::remove_file(marks.join("env")).unwrap();
    let done = |verb: &str| {
        let (rc, out, err) = h.tehas(&["plugin", verb, "floorplan", "--yes", PIN]);
        assert_eq!(rc, 0, "{err}");
        out
    };
    assert_eq!(done("disable"), "floorplan is off\n");
    assert_eq!(text(), format!("{was}TEHAS_PLUGINS_OFF=floorplan\n"));
    let (_, list, _) = h.tehas(&["plugin"]);
    assert!(list.contains("off: named in TEHAS_PLUGINS_OFF"), "{list}");
    assert!(done("disable").contains("off already"));
    assert_eq!(done("remove"), "floorplan is removed\n");
    assert!(!text().contains("floorplan"), "{}", text());
    assert_eq!(h.tehas(&["plugin"]).0, 0);
}

/// Each status of `tehas plugin take` that needs no failing host, one line
/// that names the plugin with each but 0, and nothing on standard output.
#[test]
fn take_answers_with_its_status_alone() {
    let h = Fresh::new(
        "take",
        &[
            "TEHAS_PLUGIN=on",
            &format!("TEHAS_PLUGINS=floorplan=https://github.com/acme/floorplan@{TAKEN}"),
        ],
    );
    let hex = PACK.concat();
    let pack: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    let file = h.t.join("pack");
    fs::write(&file, pack).unwrap();
    let take = |name: &str, commit: &str, given: bool, want: i32, says: &str| {
        let stdin = if given {
            fs::File::open(&file).unwrap().into()
        } else {
            Stdio::null()
        };
        let (rc, out, err) = h.tehas_given(&["plugin", "take", name, commit], stdin);
        assert_eq!((rc, out.as_str()), (want, ""), "{says}: {err}");
        assert!(err.contains(says), "{err}");
        assert_eq!(err.lines().count(), usize::from(want != 0), "{err}");
        assert!(want == 0 || err.contains(name), "{err}");
    };
    take("floorplan", PIN, true, 78, "the settings run it at");
    take("guard", TAKEN, true, 78, "names no such plugin");
    take("floorplan", TAKEN, false, 3, "the pack ends before");
    let home = h.home();
    let home = Home::new(&home);
    fs::create_dir_all(home.state_dir()).unwrap();
    let lock = fs::File::create(home.state(State::UpdateLock)).unwrap();
    lock.lock().unwrap();
    take(
        "floorplan",
        TAKEN,
        true,
        75,
        "another take or a change of a plugin is running",
    );
    lock.unlock().unwrap();
    take("floorplan", TAKEN, true, 0, "");
    // It is there now, so nothing has to be given.
    take("floorplan", TAKEN, false, 0, "");
}

/// Why a plugin is refused can hold a text of its manifest: `enable` and
/// `update` show it by its codes, in the review they tell and in their last
/// line. Both read the host's own copy here, so nothing is fetched.
#[test]
fn enable_and_update_show_what_a_refusal_hides_by_its_code() {
    let made = TestDir::new("plugin-list-refused-made");
    let reach = r#"{"roots": [{"origin": "a\u001b[2K\u202eb", "path": "/v9/a", "barred": []}], "exact": [], "persisted": {"origin": "depot", "path": "/v9/ask"}, "search": {"scope": "shed", "plain": ["is"], "dated": ["closed"], "refused": ["org"], "key": "q"}, "answers": {"data": "note", "roots": {"note": "own"}, "identity": {"at": ["at"], "number": "no", "name": "who"}, "references": [], "accounts": [], "account_keys": [], "self_keys": [], "stub_keys": [], "bare_keys": [], "connection": [], "items": "nodes", "linked": []}}"#;
    let manifest = format!(
        r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "De\u202emo", "asks": [], "kind": "adapter", "adapter": {{"reach": {reach}}}}}"#
    );
    fs::write(made.join("tehas-plugin.json"), manifest).unwrap();
    git(&made, &["init", "--quiet"]);
    git(&made, &["add", "--all"]);
    // The name is given here: an account of a machine need not have one.
    let named = ["-c", "user.name=t", "commit", "--quiet", "-m", "x"];
    git(&made, &named);
    let commit = git(&made, &["rev-parse", "HEAD"]);
    let url = "https://127.0.0.1:1/acme/demo";
    let pin = format!("TEHAS_PLUGINS=demo={url}@{commit}");
    for (verb, more, words) in [
        ("enable", &["TEHAS_PLUGINS_OFF=demo"][..], &[url][..]),
        ("update", &[], &["demo", &commit]),
    ] {
        let h = Fresh::new(verb, &[&["TEHAS_PLUGIN=on", &pin], more].concat());
        let store = h.home().join("plugins/demo");
        fs::create_dir_all(&store).unwrap();
        let (from, to) = (made.join(".git"), store.join("repo.git"));
        git(
            &store,
            &[
                "clone",
                "--quiet",
                "--bare",
                &from.to_string_lossy(),
                &to.to_string_lossy(),
            ],
        );
        let (rc, out, err) = h.tehas(&[&["plugin", verb], words].concat());
        assert_eq!((rc, out.as_str()), (3, ""), "{err}");
        let shown = r"names no origin: a\u{1b}[2K\u{202e}b";
        let said: Vec<&str> = err.lines().filter(|l| l.contains(shown)).collect();
        assert_eq!(said.len(), 2, "{verb}: {err}");
        assert!(said[0].starts_with("  tehas-plugin.json: "), "{err}");
        let last = format!("tehas plugin {verb}: {}: {commit} is refused: ", words[0]);
        assert!(said[1].starts_with(&last), "{err}");
        assert!(!err.contains(['\u{1b}', '\u{202e}']), "{verb}: {err:?}");
    }
}
