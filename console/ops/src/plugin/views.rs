//! `tehas plugin views`: the granted views of the ready plugins, as their
//! manifests declare them, for a page that lists them
//! (api/plugin-views.schema.json). It runs nothing and writes nothing.

use super::exec::Exec;
use super::ready::{declared, Ready};
use std::path::Path;
use tehas_core::jq::{obj, J};
use tehas_core::plugin::manifest::{Area, Group, View};
use tehas_core::plugin::uses::{uses, Act, Use, Uses};
use tehas_core::plugin::{self, Cap};
use tehas_core::text::coded;

/// The most characters of why a plugin is left out.
const WHY_MAX: usize = 500;

/// One view as a page takes it.
#[derive(Debug, PartialEq, Eq)]
struct Entry {
    plugin: String,
    plugin_label: String,
    commit: String,
    /// The tag the plugin is pinned at. None: it is pinned at a commit.
    version: Option<String>,
    view: View,
    uses: Uses,
    menu: bool,
}

/// What the command found.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Listing {
    entries: Vec<Entry>,
    /// Each with the name of its plugin.
    groups: Vec<(String, Group)>,
    /// Each plugin that is not ready, with why.
    left_out: Vec<(String, String)>,
}

/// The views of the plugins of `get`'s settings. Err: the settings do not
/// read.
pub fn list(
    x: &mut dyn Exec,
    home: &Path,
    get: &dyn Fn(&str) -> String,
) -> Result<Listing, String> {
    let pinned = plugin::pinned_of(get, super::allowed(get))
        .map_err(|why| format!("TEHAS_PLUGINS: {why}"))?;
    let off = plugin::off_list(&get("TEHAS_PLUGINS_OFF"))
        .map_err(|why| format!("TEHAS_PLUGINS_OFF: {why}"))?;
    let mut out = Listing::default();
    for p in pinned.iter().filter(|p| !off.contains(&p.entry.name)) {
        let name = &p.entry.name;
        match declared(x, home, get, name) {
            Ok(r) => {
                let views = granted(&r, p.version());
                if !views.is_empty() {
                    let groups = r.manifest.groups.into_iter();
                    out.groups.extend(groups.map(|g| (name.clone(), g)));
                }
                out.entries.extend(views);
            }
            Err(why) => out.left_out.push((name.clone(), reason(&why))),
        }
    }
    Ok(out)
}

/// The views of a ready plugin that are granted.
fn granted(r: &Ready, version: Option<&str>) -> Vec<Entry> {
    let (m, caps) = (&r.manifest, &r.grants.caps);
    let views = m.views.iter();
    views
        .filter(|v| caps.contains(&Cap::ViewOf(v.id.clone())))
        .map(|v| Entry {
            plugin: r.pin.name.clone(),
            plugin_label: m.label.clone(),
            commit: r.pin.commit.clone(),
            version: version.map(str::to_string),
            view: v.clone(),
            uses: uses(m, &r.grants.words),
            menu: caps.contains(&Cap::Menu),
        })
        .collect()
}

/// Why a plugin is left out, which can hold text of its manifest.
fn reason(why: &str) -> String {
    let why = coded(why);
    if why.chars().count() <= WHY_MAX {
        return why;
    }
    let cut: String = why.chars().take(WHY_MAX - 1).collect();
    format!("{cut}…")
}

/// A plugin's own text as a page may show it: its unseen characters as
/// codes, and `name` for a text of spaces alone.
fn label(given: &str, name: &str) -> String {
    if given.trim().is_empty() {
        name.to_string()
    } else {
        coded(given)
    }
}

fn or_null<T>(v: Option<T>, json: impl Fn(T) -> J) -> J {
    v.map_or(J::Null, json)
}

/// Any whole number a manifest holds, past what [`J::int`] takes.
fn whole(n: u64) -> J {
    J::Num(n.to_string())
}

fn used(u: &Use) -> Vec<(&'static str, J)> {
    vec![("name", J::str(&u.name)), ("from", J::str(u.from.word()))]
}

fn act(a: &Act) -> J {
    let mut fields = used(&a.of);
    fields.push(("label", J::str(label(&a.label, &a.of.name))));
    obj(fields)
}

impl Entry {
    fn json(&self) -> J {
        let v = &self.view;
        let reads = |reads: &Vec<Use>| J::Arr(reads.iter().map(|u| obj(used(u))).collect());
        obj(vec![
            ("plugin", J::str(&self.plugin)),
            (
                "plugin_label",
                J::str(label(&self.plugin_label, &self.plugin)),
            ),
            ("commit", J::str(&self.commit)),
            ("version", or_null(self.version.as_deref(), J::str)),
            ("id", J::str(&v.id)),
            // A view of number 2 has no label of its own.
            ("label", J::str(&v.id)),
            ("method", J::str(v.method())),
            ("open", J::str(v.open.word())),
            ("reads", or_null(self.uses.reads.as_ref(), reads)),
            ("acts", J::Arr(self.uses.acts.iter().map(act).collect())),
            ("menu", J::bool(self.menu)),
            ("area", or_null(v.area.map(Area::word), J::str)),
            ("group", or_null(v.group.as_deref(), J::str)),
            ("order", or_null(v.order, whole)),
        ])
    }

    fn line(&self) -> String {
        let names = |uses: Vec<&Use>| match uses.is_empty() {
            true => "none".to_string(),
            false => {
                let names: Vec<&str> = uses.iter().map(|u| u.name.as_str()).collect();
                names.join(" ")
            }
        };
        let reads = match &self.uses.reads {
            None => "not declared".to_string(),
            Some(reads) => names(reads.iter().collect()),
        };
        let acts = names(self.uses.acts.iter().map(|a| &a.of).collect());
        format!(
            "{}/{}\t{}\t{}\t{}\t{}\t{}\treads: {reads}\tacts: {acts}",
            self.plugin,
            self.view.id,
            label(&self.plugin_label, &self.plugin),
            self.view.id,
            self.view.method(),
            self.view.open.word(),
            if self.menu {
                "in the menu"
            } else {
                "not in the menu"
            },
        )
    }
}

fn group((plugin, g): &(String, Group)) -> J {
    obj(vec![
        ("plugin", J::str(plugin)),
        ("id", J::str(&g.id)),
        ("title", J::str(label(&g.title, &g.id))),
        ("area", J::str(g.area.word())),
        ("order", whole(g.order)),
        ("group", or_null(g.group.as_deref(), J::str)),
    ])
}

impl Listing {
    /// The object of `--json`, api/plugin-views.schema.json.
    pub fn json(&self) -> J {
        let left = |(name, why): &(String, String)| {
            obj(vec![("plugin", J::str(name)), ("why", J::str(why))])
        };
        obj(vec![
            ("api", J::int(1)),
            (
                "views",
                J::Arr(self.entries.iter().map(Entry::json).collect()),
            ),
            ("groups", J::Arr(self.groups.iter().map(group).collect())),
            ("left_out", J::Arr(self.left_out.iter().map(left).collect())),
        ])
    }

    /// The lines a person reads: one a view, then each plugin left out.
    pub fn text(&self) -> Vec<String> {
        let mut out: Vec<String> = self.entries.iter().map(Entry::line).collect();
        if out.is_empty() {
            out.push("no views: no ready plugin has a granted view".to_string());
        }
        let left = self.left_out.iter();
        out.extend(left.map(|(name, why)| format!("left out: {name}: {why}")));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::exec::fake::{fails, Fake};
    use super::super::prepare::{self, tests::commit_files};
    use super::*;
    use serde_json::{json, Value};
    use std::fs;
    use tehas_core::plugin::enablement::Enablement;
    use tehas_core::plugin::state::{State, Word};
    use tehas_core::testdir::TestDir;

    const HOST: &str = "0123456789abcdef0123456789abcdef01234567";
    const OTHER: &str = "89abcdef0123456789abcdef0123456789abcdef";

    /// A home, git's answers and the settings of the plugins in it.
    struct World {
        home: TestDir,
        x: Fake,
        set: Vec<(String, String)>,
    }

    impl World {
        fn new(name: &str) -> World {
            World {
                home: TestDir::new(&format!("views-{name}")),
                x: Fake::new(),
                set: Vec::new(),
            }
        }

        fn set(&mut self, name: &str, value: &str) {
            self.set.insert(0, (name.to_string(), value.to_string()));
        }

        fn get(&self, name: &str) -> String {
            let found = self.set.iter().find(|(k, _)| k == name);
            found.map(|(_, v)| v.clone()).unwrap_or_default()
        }

        /// The plugin `name` after those there, at `at`, with these grants.
        fn pin(&mut self, name: &str, at: &str, commit: &str, grants: &str) {
            let before = self.get("TEHAS_PLUGINS");
            let line = format!("{before} {name}=https://github.com/acme/{name}@{at}");
            self.set("TEHAS_PLUGINS", line.trim_start());
            let line = format!("{commit} {grants}");
            self.set(&plugin::grants_setting(name), line.trim_end());
        }

        /// The commit's files, as `tehas update` leaves a plugin it read.
        fn stands(&mut self, name: &str, commit: &str, manifest: &str) {
            let page = "<!doctype html><p>x</p>\n";
            let driver = "export function run(c) { return c; }\n";
            let files = [
                ("tehas-plugin.json", manifest),
                ("dist/driver/main.js", driver),
                ("dist/view/a.html", page),
                ("dist/view/b.html", page),
            ];
            commit_files(&mut self.x, commit, &files);
            let mut s = State::new(Word::Ready, commit);
            s.manifest_sha256 = Some(prepare::sha256(manifest.as_bytes()));
            prepare::write_state(&self.home, name, &s).unwrap();
            prepare::write_enablement(&self.home, name, &Enablement::on()).unwrap();
        }

        fn list(&mut self) -> Listing {
            let set = std::mem::take(&mut self.set);
            let get = |k: &str| {
                let found = set.iter().find(|(name, _)| name == k);
                found.map(|(_, v)| v.clone()).unwrap_or_default()
            };
            let listing = list(&mut self.x, &self.home, &get);
            self.set = set;
            listing.unwrap()
        }

        /// What `--json` prints.
        fn json(&mut self) -> String {
            self.list().json().dump()
        }
    }

    /// A manifest of number 2 with two views, the second in the group.
    fn manifest(name: &str) -> String {
        json!({
            "plugin": 2, "spec": "2.0.0-r8", "name": name, "label": "Host",
            "timeout": 60, "driver": "dist/driver/main.js",
            "asks": ["view:wide", "view:host", "action:refresh", "action:clear"],
            "actions": {"refresh": {"label": "Refresh"}, "clear": {"label": "Clear"}},
            "views": [
                {"id": "wide", "entry": "dist/view/a.html", "open": "full"},
                {"id": "host", "entry": "dist/view/b.html", "open": "dock",
                 "area": "top", "group": "machines", "order": 10}],
            "groups": [{"id": "machines", "title": "Machines", "area": "top", "order": 1}],
        })
        .to_string()
    }

    const GRANTS: &str = "view:wide view:host action:refresh action:clear";

    /// hoststats, ready with every ask granted.
    fn ready_world(name: &str) -> World {
        let mut w = World::new(name);
        w.pin("hoststats", HOST, HOST, GRANTS);
        w.stands("hoststats", HOST, &manifest("hoststats"));
        w
    }

    fn ids(text: &str) -> Vec<String> {
        let v: Value = read(text);
        let views = v["views"].as_array().unwrap();
        let id = |v: &Value| {
            let (plugin, id) = (v["plugin"].as_str().unwrap(), v["id"].as_str().unwrap());
            format!("{plugin}/{id}")
        };
        views.iter().map(id).collect()
    }

    fn read<T: serde::de::DeserializeOwned>(text: &str) -> T {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn a_granted_view_is_listed_whole() {
        let mut w = World::new("whole");
        let grants = "view:host menu action:refresh";
        w.pin("hoststats", "v1.2.0", HOST, grants);
        w.stands("hoststats", HOST, &manifest("hoststats"));
        w.pin("example", OTHER, OTHER, "view:map");
        let want: Value = read(include_str!("../../../../api/plugin-views.sample.json"));
        assert_eq!(read::<Value>(&w.json()), want);
        let mut none = World::new("empty");
        let want: Value = read(include_str!("../../../../api/plugin-views.empty.json"));
        assert_eq!(read::<Value>(&none.json()), want);
    }

    #[test]
    fn only_granted_views_are_listed() {
        let mut w = ready_world("granted");
        let text = w.json();
        let got: Value = read(&text);
        assert_eq!(ids(&text), ["hoststats/wide", "hoststats/host"]);
        // Served, and in no menu.
        assert_eq!(got["views"][0]["menu"], false);
        assert_eq!(got["views"][0]["open"], "full");
        assert_eq!(got["views"][0]["version"], Value::Null);
        for place in ["area", "group", "order"] {
            assert_eq!(got["views"][0][place], Value::Null, "{place}");
        }
        w.set(
            "TEHAS_PLUGIN_GRANTS_HOSTSTATS",
            &format!("{HOST} view:wide menu"),
        );
        let text = w.json();
        let got: Value = read(&text);
        assert_eq!(ids(&text), ["hoststats/wide"]);
        assert_eq!(got["views"][0]["menu"], true);
        assert_eq!(got["views"][0]["acts"], json!([]));
        // No view of its own is granted: no menu needs its group.
        for grants in ["menu", "view menu", ""] {
            let line = format!("{HOST} {grants}");
            w.set("TEHAS_PLUGIN_GRANTS_HOSTSTATS", line.trim_end());
            let want: Value = read(include_str!("../../../../api/plugin-views.empty.json"));
            assert_eq!(read::<Value>(&w.json()), want, "{grants}");
        }
    }

    #[test]
    fn an_off_plugin_is_not_named() {
        let mut w = ready_world("off");
        assert_eq!(w.list().entries.len(), 2);
        w.set("TEHAS_PLUGINS_OFF", "hoststats");
        let off = Enablement::off("named in TEHAS_PLUGINS_OFF");
        prepare::write_enablement(&w.home, "hoststats", &off).unwrap();
        assert_eq!(w.list(), Listing::default());
    }

    type Fault = fn(&mut World);

    #[test]
    fn a_record_that_does_not_read_leaves_out_its_plugin_alone() {
        fn write(w: &World, file: &str, text: &str) {
            fs::write(prepare::dir(&w.home, "example").join(file), text).unwrap();
        }
        fn gone(w: &World, file: &str) {
            fs::remove_file(prepare::dir(&w.home, "example").join(file)).unwrap();
        }
        let unbuilt = "it is unbuilt at its pin: run tehas update";
        let off = "this host keeps it off";
        let faults: [(&str, Fault, &str); 11] = [
            ("no state", |w| gone(w, "state.json"), unbuilt),
            ("a damaged state", |w| write(w, "state.json", "{"), unbuilt),
            (
                "the state of another commit",
                |w| {
                    let s = State::new(Word::Ready, HOST);
                    prepare::write_state(&w.home, "example", &s).unwrap();
                },
                unbuilt,
            ),
            (
                "a refused state",
                |w| {
                    let s = State::refused(OTHER, "the \u{202e}disk");
                    prepare::write_state(&w.home, "example", &s).unwrap();
                },
                r"it is refused: the \u{202e}disk",
            ),
            ("no record", |w| gone(w, "enablement.json"), off),
            (
                "a damaged record",
                |w| write(w, "enablement.json", "{"),
                off,
            ),
            (
                "another manifest",
                |w| {
                    let mut s = State::new(Word::Ready, OTHER);
                    s.manifest_sha256 = Some("0".repeat(64));
                    prepare::write_state(&w.home, "example", &s).unwrap();
                },
                "the manifest is not the one tehas update read",
            ),
            (
                "a manifest that does not read",
                |w| w.stands("example", OTHER, "{"),
                "tehas-plugin.json",
            ),
            (
                "a manifest with a long list of faults",
                |w| {
                    let mut m: Value = read(&manifest("example"));
                    m["label"] = json!("");
                    for i in 0..40 {
                        m[format!("a-field-that-no-manifest-has-{i}")] = json!(1);
                    }
                    w.stands("example", OTHER, &m.to_string());
                },
                "…",
            ),
            (
                "the grants of another commit",
                |w| w.set("TEHAS_PLUGIN_GRANTS_EXAMPLE", HOST),
                "the grants are not for the pin",
            ),
            (
                "no grants",
                |w| w.set("TEHAS_PLUGIN_GRANTS_EXAMPLE", ""),
                "the grants are not for the pin",
            ),
        ];
        for (name, fault, why) in faults {
            let mut w = World::new("fault");
            w.pin("example", OTHER, OTHER, GRANTS);
            w.stands("example", OTHER, &manifest("example"));
            w.pin("hoststats", HOST, HOST, GRANTS);
            w.stands("hoststats", HOST, &manifest("hoststats"));
            assert_eq!(
                read::<Value>(&w.json())["left_out"],
                json!([]),
                "{name}: before"
            );
            fault(&mut w);
            let text = w.json();
            let got: Value = read(&text);
            assert_eq!(ids(&text), ["hoststats/wide", "hoststats/host"], "{name}");
            let left = got["left_out"].as_array().unwrap();
            assert_eq!(left.len(), 1, "{name}: {got}");
            assert_eq!(left[0]["plugin"], "example", "{name}");
            let said = left[0]["why"].as_str().unwrap();
            assert!(said.contains(why), "{name}: {said}");
            assert!(said.chars().count() <= WHY_MAX, "{name}: {said}");
        }
    }

    /// git's own words name a folder of the host, which a page may show to
    /// whoever reads the list.
    #[test]
    fn a_copy_that_is_gone_or_damaged_is_told_in_words_of_our_own() {
        let git = "fatal: cannot change to '/home/acme/tehas/plugins/example/repo'";
        for (what, line) in [
            ("gone", format!("ls-tree -z {OTHER}")),
            ("damaged", format!("cat-file blob {OTHER}")),
        ] {
            let mut w = ready_world("copy");
            w.pin("example", OTHER, OTHER, GRANTS);
            w.stands("example", OTHER, &manifest("example"));
            w.x.on(&line, fails(git));
            let text = w.json();
            assert_eq!(ids(&text), ["hoststats/wide", "hoststats/host"], "{what}");
            let got: Value = read(&text);
            let left = json!([{"plugin": "example", "why": "this host's copy of it is missing or damaged: run tehas update"}]);
            assert_eq!(got["left_out"], left, "{what}");
        }
    }

    #[test]
    fn settings_that_do_not_read_are_no_empty_list() {
        for (name, value) in [
            ("TEHAS_PLUGINS", "hoststats"),
            ("TEHAS_PLUGINS_OFF", "Hoststats"),
        ] {
            let mut w = ready_world("settings");
            w.set(name, value);
            let (set, home) = (std::mem::take(&mut w.set), &w.home);
            let get = |k: &str| {
                let found = set.iter().find(|(name, _)| name == k);
                found.map(|(_, v)| v.clone()).unwrap_or_default()
            };
            let got = list(&mut w.x, home, &get);
            assert!(got.is_err_and(|why| why.contains(name)), "{name}");
        }
    }

    /// Each text a page may show: as its codes where a reader would not see
    /// it, and as the id where it is spaces alone.
    #[test]
    fn a_label_shows_what_it_holds() {
        let label = |given: &str| {
            let mut m: Value = read(&manifest("hoststats"));
            m["label"] = json!(given);
            m["actions"]["refresh"]["label"] = json!(given);
            m["groups"][0]["title"] = json!(given);
            let mut w = ready_world("label");
            w.stands("hoststats", HOST, &m.to_string());
            let v: Value = read(&w.json());
            let act = |id: &str| {
                let acts = v["views"][0]["acts"].as_array().unwrap();
                let found = acts.iter().find(|a| a["name"] == id);
                found.unwrap()["label"].as_str().unwrap().to_string()
            };
            let text = |v: &Value| v.as_str().unwrap().to_string();
            [
                text(&v["views"][0]["plugin_label"]),
                act("refresh"),
                text(&v["groups"][0]["title"]),
            ]
        };
        assert_eq!(label("Seen"), ["Seen"; 3]);
        assert_eq!(label("a\u{202e}b"), [r"a\u{202e}b"; 3]);
        assert_eq!(label("a\u{200b}"), [r"a\u{200b}"; 3]);
        assert_eq!(label("<b>\"x\""), ["<b>\"x\""; 3]);
        for blank in [" ", "\u{a0} \u{3000}"] {
            assert_eq!(label(blank), ["hoststats", "refresh", "machines"]);
        }
    }

    #[test]
    fn the_order_is_the_settings_and_the_manifests() {
        let mut w = World::new("order");
        w.pin("zeta", OTHER, OTHER, GRANTS);
        w.stands("zeta", OTHER, &manifest("zeta"));
        w.pin("alpha", HOST, HOST, GRANTS);
        w.stands("alpha", HOST, &manifest("alpha"));
        let text = w.json();
        let got: Value = read(&text);
        let want = ["zeta/wide", "zeta/host", "alpha/wide", "alpha/host"];
        assert_eq!(ids(&text), want);
        let groups = got["groups"].as_array().unwrap();
        let of: Vec<&Value> = groups.iter().map(|g| &g["plugin"]).collect();
        assert_eq!(of, ["zeta", "alpha"]);
        let first = w.list().json().dump();
        assert_eq!(w.list().json().dump(), first);
    }

    /// `tehas update` read the whole commit; a list that a page asks for
    /// often reads the manifest alone, and holds it to the sha256 of then.
    #[test]
    fn the_list_reads_no_file_but_the_manifest() {
        let mut w = ready_world("alone");
        assert_eq!(w.list().entries.len(), 2);
        let ran = &w.x.ran;
        assert!(ran.iter().any(|l| l.contains("tehas-plugin.json")));
        let other = |l: &&String| !l.contains("tehas-plugin.json");
        assert_eq!(ran.iter().filter(other).collect::<Vec<_>>(), [""; 0]);
    }

    /// A number a manifest may hold is given as it is.
    #[test]
    fn the_largest_order_is_whole() {
        let mut m: Value = read(&manifest("hoststats"));
        m["views"][1]["order"] = json!(u64::MAX);
        m["groups"][0]["order"] = json!(u64::MAX);
        let mut w = ready_world("largest");
        w.stands("hoststats", HOST, &m.to_string());
        let text = w.json();
        let got: Value = read(&text);
        assert_eq!(got["views"][1]["order"], json!(u64::MAX));
        assert_eq!(got["groups"][0]["order"], json!(u64::MAX));
    }

    #[test]
    fn a_person_reads_a_line_a_view_and_why_a_plugin_is_left_out() {
        let mut w = World::new("text");
        assert_eq!(
            w.list().text(),
            ["no views: no ready plugin has a granted view"]
        );
        w.pin(
            "hoststats",
            HOST,
            HOST,
            "view:wide view:host menu action:refresh",
        );
        w.stands("hoststats", HOST, &manifest("hoststats"));
        w.pin("example", OTHER, OTHER, "view:map");
        assert_eq!(
            w.list().text(),
            [
                "hoststats/wide\tHost\twide\tcomponent\tfull\tin the menu\treads: not declared\tacts: refresh",
                "hoststats/host\tHost\thost\tcomponent\tdock\tin the menu\treads: not declared\tacts: refresh",
                "left out: example: it is unbuilt at its pin: run tehas update",
            ]
        );
        w.set(
            "TEHAS_PLUGIN_GRANTS_HOSTSTATS",
            &format!("{HOST} view:wide"),
        );
        assert_eq!(
            w.list().text()[0],
            "hoststats/wide\tHost\twide\tcomponent\tfull\tnot in the menu\treads: not declared\tacts: none"
        );
    }
}
