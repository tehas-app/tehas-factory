//! What the gate knows of each plugin, behind [`Catalog`] so the tests stub
//! it: whether its view is served, whether it asked for the kit, and the
//! actions granted. [`Installed`] reads it from the host: the settings' pins
//! and grants, `~/tehas/plugins/<name>/state.json`, its `enablement.json`
//! (core/src/plugin/enablement.rs: only a record of on serves), and the
//! manifest at the pinned commit in `repo.git`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::SystemTime;
use tehas_core::git_call::{self, At};
use tehas_core::plugin::{self, Cap, Grants, Pin};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// `view` granted, and a good refresh's files there to serve, made at
    /// the pin.
    pub view: bool,
    /// `"ui": {"kit": 1}`.
    pub kit: bool,
    /// The ids of the actions asked for and granted.
    pub actions: Vec<String>,
    /// The folders of the plugin's views, each with whether it is granted:
    /// `/` for v1's `view`, each 2.x view's folder `/<id>/`.
    pub paths: Vec<(String, bool)>,
    /// Kept files to frame at `/_frame/`. `keep:` is not a capability yet,
    /// so no plugin has any.
    pub keep: bool,
    /// The version of the view's paths `/_v/<version>/`, the digest its
    /// refresh wrote, with a view to serve. None: the view is served at its
    /// plain paths only.
    pub version: Option<String>,
}

pub trait Catalog: Send + Sync {
    /// The facts of the plugin `name` of the settings. None: no such plugin.
    fn facts(&self, name: &str) -> Option<Facts>;
}

/// The plugin's directory: `~/tehas/plugins/<name>`.
pub fn dir(home: &Path, name: &str) -> PathBuf {
    home.join("plugins").join(name)
}

/// The facts of a plugin from its manifest's asks, its kit and its actions,
/// against its grants at the pinned commit. Refused, it has none but its
/// name.
pub fn facts_of(
    asks: &[String],
    kit: bool,
    actions: &[String],
    grants: Option<&Grants>,
    pin: &str,
) -> Facts {
    if !plugin::compare(asks, grants, pin).granted() {
        return Facts::default();
    }
    let caps: &[Cap] = grants.map_or(&[], |g| &g.caps);
    Facts {
        view: caps.contains(&Cap::View),
        kit,
        actions: actions
            .iter()
            .filter(|id| caps.contains(&Cap::Action(id.to_string())))
            .cloned()
            .collect(),
        paths: Vec::new(),
        keep: false,
        version: None,
    }
}

/// Whether a path of the view, its segments, is served: the view with the
/// longest folder that holds it is granted. A shorter view's grant never
/// serves a path a longer view's folder holds.
pub fn covered(paths: &[(String, bool)], segs: &[String]) -> bool {
    holder(paths, segs).is_some_and(|(_, granted)| *granted)
}

/// The view with the longest folder that holds a path, its segments.
fn holder<'a>(paths: &'a [(String, bool)], segs: &[String]) -> Option<&'a (String, bool)> {
    let at = format!("/{}/", segs.join("/")).replace("//", "/");
    paths
        .iter()
        .filter(|(p, _)| at.starts_with(p.as_str()))
        .max_by_key(|(p, _)| p.len())
}

/// Whether a path of the view, its segments, is in a 2.x view: the longest
/// folder that holds it is a view's own `/<id>/`, not v1's `/`.
pub fn spec_2(paths: &[(String, bool)], segs: &[String]) -> bool {
    holder(paths, segs).is_some_and(|(p, _)| p != "/")
}

/// Whether the gate serves the plugin the kit: v1 asked for it, or a 2.x
/// view is granted, whose pages the import map sends to the kit.
pub fn serves_kit(f: &Facts) -> bool {
    f.kit || f.paths.iter().any(|(p, granted)| *granted && p != "/")
}

/// Whether the text of `state.json` says the plugin is ready at `commit`.
/// It is read here until the state's reader of the build
/// (console/core/src/plugin/state.rs) can be used.
pub fn ready(text: &str, commit: &str) -> bool {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    v["api"] == 1 && v["state"] == "ready" && v["commit"] == commit
}

/// The host's catalog.
pub struct Installed {
    pub home: PathBuf,
    pub pins: Vec<Pin>,
    pub grants: HashMap<String, Grants>,
    // The facts of each plugin, with the state file's time they were read at.
    kept: Mutex<HashMap<String, (Option<SystemTime>, Facts)>>,
}

impl Installed {
    pub fn new(home: PathBuf, pins: Vec<Pin>, grants: HashMap<String, Grants>) -> Installed {
        Installed {
            home,
            pins,
            grants,
            kept: Mutex::new(HashMap::new()),
        }
    }

    fn manifest(&self, pin: &Pin) -> Option<plugin::manifest::Manifest> {
        let repo = dir(&self.home, &pin.name).join("repo.git");
        let start = |git: &str| {
            let mut cmd = Command::new(git);
            cmd.env_clear()
                .env("PATH", std::env::var_os("PATH").unwrap_or_default());
            cmd
        };
        let out = git_call::by(start, At::Bare(&repo))
            .arg("show")
            .arg(format!("{}:tehas-plugin.json", pin.commit))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|o| o.status.success())?;
        plugin::manifest::read(&out.stdout, &pin.name).ok()
    }

    fn read(&self, pin: &Pin) -> Facts {
        let state = dir(&self.home, &pin.name).join("state.json");
        let ok = std::fs::read_to_string(&state).is_ok_and(|t| ready(&t, &pin.commit));
        let Some(m) = ok.then(|| self.manifest(pin)).flatten() else {
            return Facts::default();
        };
        let actions: Vec<String> = m.actions.iter().map(|a| a.id.clone()).collect();
        let mut f = facts_of(
            &m.asks,
            m.v1.kit,
            &actions,
            self.grants.get(&pin.name),
            &pin.commit,
        );
        let grants = self.grants.get(&pin.name);
        if plugin::compare(&m.asks, grants, &pin.commit).granted() {
            let caps = grants.map_or(&[][..], |g| &g.caps);
            if m.v1.view.is_some() {
                f.paths.push(("/".to_string(), f.view));
            }
            for v in &m.views {
                f.paths.push((
                    format!("/{}/", v.id),
                    caps.contains(&Cap::ViewOf(v.id.clone())),
                ));
            }
        }
        f.view = f.paths.iter().any(|(_, granted)| *granted);
        f
    }
}

impl Catalog for Installed {
    fn facts(&self, name: &str) -> Option<Facts> {
        let pin = self.pins.iter().find(|p| p.name == name)?;
        let state = dir(&self.home, name).join("state.json");
        let time = std::fs::metadata(&state).and_then(|m| m.modified()).ok();
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let mut f = match kept.get(name) {
            Some((t, f)) if *t == time && time.is_some() => f.clone(),
            _ => {
                let f = self.read(pin);
                kept.insert(name.to_string(), (time, f.clone()));
                f
            }
        };
        drop(kept);
        // Read on each request: a refresh swaps a view in without touching
        // state.json.
        f.view &= made_at(&self.home, name, &pin.commit);
        f.version = f
            .view
            .then(|| tehas_ops::plugin::runs::view_version(&self.home, name))
            .flatten();
        // Read on each request too: the host turns a plugin off without
        // touching its other files, and only a record that reads as enabled
        // serves. A file dropped to nothing readable holds the plugin.
        if !plugin::enablement::serves(
            std::fs::read_to_string(dir(&self.home, name).join("enablement.json")).ok(),
        ) {
            return Some(Facts::default());
        }
        Some(f)
    }
}

/// Whether `view/` says it was made at `commit`, the pin. A view of
/// another commit ran under that commit's grants.
pub fn made_at(home: &Path, name: &str, commit: &str) -> bool {
    tehas_ops::plugin::runs::view_made_at(home, name).as_deref() == Some(commit)
}

/// The files of the kit's MANIFEST, `kit 1` and then `file <sha256> <size>
/// <path>` lines. None: no manifest of kit 1.
pub fn kit_files(manifest: &str) -> Option<Vec<String>> {
    kit_lines(manifest).map(|l| l.into_iter().map(|(_, _, p)| p.to_string()).collect())
}

/// The sha256 and size the kit's MANIFEST lists for `file`. None: not
/// listed, or no manifest of kit 1.
pub(super) fn kit_file(manifest: &str, file: &str) -> Option<(String, u64)> {
    kit_lines(manifest)?
        .into_iter()
        .find(|(_, _, p)| *p == file)
        .and_then(|(sum, size, _)| Some((sum.to_string(), size.parse().ok()?)))
}

/// The `(sha256, size, path)` of each line of a MANIFEST of kit 1.
fn kit_lines(manifest: &str) -> Option<Vec<(&str, &str, &str)>> {
    let mut lines = manifest.lines();
    if lines.next()? != "kit 1" {
        return None;
    }
    let mut out = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let w: Vec<&str> = line.split(' ').collect();
        match w.as_slice() {
            ["file", sum, size, path] => out.push((*sum, *size, *path)),
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    /// The views of a plugin are those of its manifest at the pinned commit, read
    /// from the host's own copy of its repository.
    #[test]
    fn the_facts_of_a_plugin_are_those_of_its_manifest_at_the_pin() {
        let manifest = include_str!("../../../../api/fixtures/manifest/valid/versioned.json");
        let said: serde_json::Value = serde_json::from_str(manifest).unwrap();
        let name = said["name"].as_str().unwrap();
        let home = TestDir::new("gate-catalog");
        let (at, src) = (dir(&home, name), home.join("src"));
        let git = |args: &[&str]| {
            let out = git_call::git(At::Checkout(home.path()))
                .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        std::fs::create_dir_all(&at).unwrap();
        git(&["init", "-q", "src"]);
        std::fs::write(src.join("tehas-plugin.json"), manifest).unwrap();
        git(&["-C", "src", "add", "tehas-plugin.json"]);
        git(&["-C", "src", "commit", "-q", "-m", "one"]);
        let commit = git(&["-C", "src", "rev-parse", "HEAD"]);
        // The branch moves on, and the pin does not.
        std::fs::write(src.join("tehas-plugin.json"), "{}").unwrap();
        git(&["-C", "src", "commit", "-q", "-a", "-m", "two"]);
        let bare = at.join("repo.git").display().to_string();
        git(&["clone", "-q", "--bare", "src", &bare]);
        let state = serde_json::json!({"api": 1, "state": "ready", "commit": commit});
        std::fs::write(at.join("state.json"), state.to_string()).unwrap();
        let asks: Vec<&str> = said["asks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let granted = plugin::grants(&format!("{commit} {}", asks.join(" "))).unwrap();
        let pin = Pin {
            name: name.to_string(),
            url: format!("https://github.com/o/{name}"),
            commit,
        };
        let grants = HashMap::from([(name.to_string(), granted)]);
        let facts = Installed::new(home.path().to_path_buf(), vec![], grants).read(&pin);
        let views = said["views"].as_array().unwrap().iter();
        let folder = |v: &serde_json::Value| format!("/{}/", v["id"].as_str().unwrap());
        let views: Vec<(String, bool)> = views.map(|v| (folder(v), true)).collect();
        assert!(!views.is_empty());
        assert_eq!(facts.paths, views);
    }
}
