//! A plugin whose code nests too deep to be parsed, met by this program as
//! it is built: a check ends with its refusal, and an update goes on to its
//! end. git is real, on scratch repositories; systemctl is a stub.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::home::{Home, State};

/// The files of the plugin `name`, whose view loads `code`.
fn files(name: &str, code: &str) -> [(&'static str, String); 3] {
    let manifest = format!(
        r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "{name}", "label": "{name}",
        "asks": ["menu", "view:map"],
        "views": [{{"id": "map", "entry": "dist/view/map.html", "open": "dock"}}]}}"#
    );
    let page = "<!doctype html><script type=\"module\" src=\"a.js\"></script>\n";
    [
        ("tehas-plugin.json", manifest),
        ("dist/view/map.html", page.to_string()),
        ("dist/view/a.js", code.to_string()),
    ]
}

fn put(dir: &Path, files: &[(&'static str, String)]) {
    for (path, text) in files {
        let at = dir.join(path);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
}

const REFUSED: &str =
    "dist/view/a.js: could not be read as JavaScript: it ended the reader by signal 6";

#[test]
fn this_program_reads_plugin_code_when_asked() {
    let program = Path::new(env!("CARGO_BIN_EXE_console"));
    assert_eq!(tehas_core::plugin::apart::reads(program), Ok(()));
}

#[test]
fn a_check_of_code_that_nests_too_deep_ends_with_its_refusal() {
    let h = Host::new("plugin-check-deep");
    let dir = h.join("plugin");
    let check = format!(
        "exec '{}' tehas plugin check '{}'",
        h.console().display(),
        dir.display()
    );
    put(&dir, &files("deep", "export {};\n"));
    let good = h.sh(&check);
    lacks(&good.out, "could not be read as JavaScript");
    put(&dir, &files("deep", &"[\n".repeat(100_000)));
    let r = h.sh(&check);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, REFUSED);
}

/// A plugin's name, its files and what it is granted.
type Plugin<'a> = (&'a str, Vec<(&'static str, String)>, &'a str);

/// A host whose update meets these plugins, in repositories that need no
/// fetch.
fn updated(host: &str, plugins: &[Plugin]) -> Host {
    let mut h = Host::new(host);
    let mut lines: Vec<String> = MINIMAL.iter().map(|l| l.to_string()).collect();
    lines.push("TEHAS_PLUGIN=on".to_string());
    lines.push("TEHAS_PLUGIN_ACCESS=write".to_string());
    lines.push("TEHAS_DOMAIN=demo.example.org".to_string());
    let mut pins = Vec::new();
    for (name, files, granted) in plugins {
        let work = h.join(format!("work-{name}"));
        put(&work, files);
        git(None, &["init", "-q", "-b", "main", &s(&work)]);
        git(Some(&work), &["add", "."]);
        git(Some(&work), &["commit", "-qm", "the plugin"]);
        let repo = h.home.join("plugins").join(name).join("repo.git");
        fs::create_dir_all(repo.parent().unwrap()).unwrap();
        git(None, &["clone", "-q", "--bare", &s(&work), &s(&repo)]);
        let commit = git(Some(&work), &["rev-parse", "HEAD"]);
        pins.push(format!("{name}=https://plugins.example/{name}@{commit}"));
        let grants = name.to_uppercase();
        lines.push(format!(
            "TEHAS_PLUGIN_GRANTS_{grants}=\"{commit}{granted}\""
        ));
    }
    lines.push(format!("TEHAS_PLUGINS=\"{}\"", pins.join(" ")));
    let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
    h.instance_with(&lines);
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(Home::new(&h.home).state(State::PauseCarried), "").unwrap();
    h.stub(SYSTEMCTL_BIN, "");
    let tree = "tree=/opt/tehas\nmode=update\nfrom=git\nfound=0\nreused=0\n";
    fs::write(h.join("plan"), tree).unwrap();
    h
}

/// The last step of an update, by the program install.sh left, after the
/// shell's words `first`.
fn finish(h: &Host, first: &str) -> Run {
    h.sh(&format!(
        "{first}exec '{}' update finish --plan '{}' --install-rc 0",
        h.console().display(),
        h.join("plan").display()
    ))
}

/// The plugin is refused with its reason, the next one is prepared, the gate
/// is started again, and root's step is said.
#[test]
fn an_update_goes_on_past_a_plugin_that_nests_too_deep() {
    let deep = files("aa", &"[\n".repeat(100_000)).to_vec();
    let good = files("bb", "export {};\n").to_vec();
    let views = " menu view:map";
    let h = updated(
        "plugin-update-deep",
        &[("aa", deep, views), ("bb", good, views)],
    );
    let r = finish(&h, "");
    has(
        &r.out,
        &format!("plugin aa: refused and left off: {REFUSED}"),
    );
    has(&r.out, "plugin bb: on, but not working: ");
    let state = h.home.join("plugins/bb/state.json");
    has(&fs::read_to_string(state).unwrap(), "\"ready\"");
    has(
        &h.calls(SYSTEMCTL_BIN),
        "--user try-restart tehas-plugin-gate.service",
    );
    has(&r.out, "later: the callers' drop ins");
    assert_eq!(r.rc, 1, "a refused plugin is said by the exit: {}", r.out);
}

/// A host with too little memory to read a plugin's code says nothing
/// against the plugin: it does not come on by it, and one that is on stays
/// as it was. The next update that can read it does.
#[test]
fn a_host_that_cannot_read_a_plugin_s_code_leaves_it_as_it_was() {
    let manifest = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "aa", "label": "aa",
        "asks": [], "timeout": 60, "driver": "dist/driver/main.js"}"#;
    let line = format!("{}\n", "a=>a,".repeat(180));
    let dense = format!(
        "export function run(c) {{ return c; }}\nexport const a = [\n{}];\n",
        line.repeat(3 << 20 >> 10)
    );
    let plugin = vec![
        ("tehas-plugin.json", manifest.to_string()),
        ("dist/driver/main.js", dense),
    ];
    let h = updated("plugin-update-host", &[("aa", plugin, "")]);
    let little = "ulimit -v 400000; ";
    let state = || fs::read_to_string(h.home.join("plugins/aa/state.json")).unwrap_or_default();
    let not_known = "plugin aa: not known now, and what it needs is not checked: this host could not read its code: dist/driver/main.js: ";

    let r = finish(&h, little);
    has(&r.out, not_known);
    lacks(&state(), "ready");
    lacks(&r.out, "refused and left off");

    let r = finish(&h, "");
    has(&r.out, "plugin aa: on, but not working: ");
    let ready = state();
    has(&ready, "\"ready\"");

    let r = finish(&h, little);
    has(&r.out, not_known);
    has(&r.out, "it stays as it was");
    assert_eq!(state(), ready);

    let r = h.sh(&format!(
        "{little}exec '{}' tehas plugin check '{}'",
        h.console().display(),
        h.join("work-aa").display()
    ));
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "this host could not read its code");
}

/// The files of the driver `name` that keeps every rule but in `code`, and
/// more of them.
fn driver(name: &str, code: &str, more: Vec<(String, String)>) -> Vec<(&'static str, String)> {
    let manifest = format!(
        r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "{name}", "label": "{name}",
        "asks": [], "timeout": 60, "driver": "dist/driver/main.js"}}"#
    );
    let mut all = vec![
        ("tehas-plugin.json", manifest),
        ("dist/driver/main.js", code.to_string()),
    ];
    all.extend(more.into_iter().map(|(path, text)| (&*path.leak(), text)));
    all
}

const RUNS: &str = "export function run(c) { return c; }\n";

/// The files of the driver `name` with a manifest within its bound, which
/// would be over it with its numbers written out.
fn growing(name: &str, code: &str) -> Vec<(&'static str, String)> {
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let numbers = vec!["1e15"; 200].join(",");
    let args = format!(r#"{{"type":"object","properties":{{"a":{{"enum":[{numbers}]}}}}}}"#);
    let mut manifest = format!(
        r#"{{"plugin":2,"spec":"2.0.0-r8","name":"{name}","label":"{name}","asks":["action:a","action:b"],"timeout":60,"driver":"dist/driver/main.js","actions":{{"a":{{"label":"a","args":{args}}},"b":{{"label":"b","args":{args}}}}},"vendor":{{"lib":{{"version":"1.0.0","upstream":"npm:lib@1.0.0","files":{{"0.js":"{empty}""#
    );
    let mut library = vec![("dist/vendor/lib/0.js".to_string(), String::new())];
    while manifest.len() < 65_300 {
        let file = format!("{}.js", library.len());
        manifest.push_str(&format!(r#","{file}":"{empty}""#));
        library.push((format!("dist/vendor/lib/{file}"), String::new()));
    }
    manifest.push_str("}}}}");
    let most = tehas_core::plugin::manifest::BYTES_MAX;
    let written: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    assert!(manifest.len() <= most && written.to_string().len() > most);
    let mut all = driver(name, code, library);
    all[0].1 = manifest;
    all
}

/// An update refuses the plugin `bad` for `why`, though a release before
/// left it as ready, and a check of its folder says the same. The plugins
/// `good` and `last`, one before it and one after it, are prepared.
fn refused_alone(host: &str, bad: Plugin, last: Plugin, why: &str) {
    let name = bad.0;
    let good = ("aa", driver("aa", RUNS, Vec::new()), "");
    let others = [good.0, last.0];
    let h = updated(host, &[good, bad, last]);
    let state = |name: &str| h.home.join("plugins").join(name).join("state.json");
    for name in [others[0], name, others[1]] {
        let commit = git(
            Some(&h.join(format!("work-{name}"))),
            &["rev-parse", "HEAD"],
        );
        let ready = format!(
            "{{\"api\":1,\"state\":\"ready\",\"refusal\":null,\"commit\":\"{}\",\"manifest_sha256\":null}}\n",
            commit.trim()
        );
        fs::write(state(name), ready).unwrap();
    }
    let short = |text: &str| text.chars().take(4000).collect::<String>();
    let r = finish(&h, "");
    let said = format!("plugin {name}: refused and left off: {why}");
    assert!(r.out.contains(&said), "{}", short(&r.out));
    assert!(!r.out.contains("not known now"), "{}", short(&r.out));
    let kept = fs::read_to_string(state(name)).unwrap();
    assert!(kept.contains("\"refused\""), "{}", short(&kept));
    for name in others {
        let on = format!("plugin {name}: on, but not working: ");
        assert!(r.out.contains(&on), "{}", short(&r.out));
        let kept = fs::read_to_string(state(name)).unwrap();
        has(&kept, "\"ready\"");
        // Written by this update, not left from before.
        lacks(&kept, "\"manifest_sha256\":null");
    }
    let r = h.sh(&format!(
        "exec '{}' tehas plugin check '{}'",
        h.console().display(),
        h.join(format!("work-{name}")).display()
    ));
    assert_eq!(r.rc, 3, "{}", short(&r.out));
    assert!(r.out.contains(why), "{}", short(&r.out));
}

/// A manifest is read as the plugin wrote it, so one that would be too long
/// with its numbers written out hides nothing and refuses nothing.
#[test]
fn a_manifest_that_grows_when_written_again_is_refused_for_its_code_alone() {
    let bad = growing("mm", &format!("eval(1);\n{RUNS}"));
    let last = growing("zz", RUNS);
    let grants = " action:a action:b";
    refused_alone(
        "plugin-ready-grows",
        ("mm", bad, grants),
        ("zz", last, grants),
        "dist/driver/main.js: line 1: eval",
    );
}

/// The names are short enough for git's listing and too long as the reader
/// is told them.
#[test]
fn names_too_long_for_one_reading_are_a_refusal() {
    let folder = vec!["\u{1}".repeat(250); 15].join("/");
    let named = |n: usize| (format!("dist/{folder}/{n}.css"), String::new());
    let bad = driver("mm", RUNS, (0..760).map(named).collect());
    refused_alone(
        "plugin-ready-names",
        ("mm", bad, ""),
        ("zz", driver("zz", RUNS, Vec::new()), ""),
        "dist/: could not be read as JavaScript: its files and their names are more than one reading takes",
    );
}

/// More refusals than one answer holds are cut, and it is said that there
/// are more.
#[test]
fn more_refusals_than_an_answer_holds_are_a_refusal() {
    let folder = "a".repeat(28);
    let named = |n: usize| {
        (
            format!("dist/driver/{folder}/{n}.js"),
            "eval;\n".repeat(3000),
        )
    };
    let bad = driver("mm", RUNS, (0..100).map(named).collect());
    refused_alone(
        "plugin-ready-refusals",
        ("mm", bad, ""),
        ("zz", driver("zz", RUNS, Vec::new()), ""),
        &format!("dist/driver/{folder}/0.js: line 1: eval"),
    );
}

/// Every file and folder under `dir`, with what the files hold.
fn whole(dir: &Path) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
    let mut all = BTreeMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            let is_dir = path.is_dir();
            all.insert(path.clone(), (!is_dir).then(|| fs::read(&path).unwrap()));
            if is_dir {
                open.push(path);
            }
        }
    }
    all
}

/// A host whose home stands in a person's repository, with a stash that was
/// dropped and a staged file, and the one plugin `aa`, ready.
struct Within {
    h: Host,
    commit: String,
}

impl Within {
    fn new(name: &str) -> Within {
        let plugin = driver("aa", RUNS, Vec::new());
        let h = updated(name, &[("aa", plugin, "")]);
        let outer = h.t();
        git(None, &["init", "-q", "-b", "main", &s(outer)]);
        fs::write(h.join("notes"), "one\n").unwrap();
        git(Some(outer), &["add", "notes"]);
        git(Some(outer), &["commit", "-qm", "notes"]);
        fs::write(h.join("notes"), "stashed\n").unwrap();
        git(Some(outer), &["stash", "-q"]);
        let stash = git(Some(outer), &["rev-parse", "refs/stash"]);
        git(Some(outer), &["stash", "drop", "-q"]);
        fs::write(h.join("notes"), "staged\n").unwrap();
        git(Some(outer), &["add", "notes"]);
        let of = stash.as_bytes().split_at(2);
        let of = [of.0, of.1].map(|b| std::str::from_utf8(b).unwrap());
        assert!(h.join(".git/objects").join(of[0]).join(of[1]).is_file());
        let commit = git(Some(&h.join("work-aa")), &["rev-parse", "HEAD"]);
        let w = Within { h, commit };
        w.served_from("work-aa");
        let r = finish(&w.h, "");
        has(&r.out, "plugin aa: on, but not working: ");
        w
    }

    fn at(&self, path: &str) -> PathBuf {
        self.h.home.join("plugins/aa").join(path)
    }

    /// The plugin's address leads to `folder` of this host. One that is not
    /// there is a host with no network.
    fn served_from(&self, folder: &str) {
        let text = format!(
            "[url \"file://{}\"]\n\tinsteadOf = https://plugins.example/aa\n[protocol \"file\"]\n\tallow = always\n",
            self.h.join(folder).display()
        );
        fs::write(self.h.join("home/.gitconfig"), text).unwrap();
    }

    fn state(&self) -> String {
        fs::read_to_string(self.at("state.json")).unwrap()
    }

    /// What the plugin's own copy answers.
    fn copy(&self, args: &[&str]) -> Option<String> {
        let repo = format!("--git-dir={}", self.at("repo.git").display());
        git_try(None, &[&[repo.as_str()], args].concat())
    }

    /// The copy damaged by `harm`. git that looks upward from it finds the
    /// person's repository, and none of this machine's own.
    fn harmed(&self, harm: fn(&Path)) {
        let repo = self.at("repo.git");
        harm(&repo);
        assert_eq!(self.copy(&["rev-parse", "--git-dir"]), None);
        let found = git(Some(&repo), &["rev-parse", "--absolute-git-dir"]);
        assert_eq!(found, s(&self.h.join(".git")));
    }

    fn beside(&self) -> Vec<String> {
        let all = fs::read_dir(self.at("")).unwrap();
        let mut all: Vec<String> = all
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        all.sort();
        all
    }
}

/// A name, and how it damages a copy.
type Harm = (&'static str, fn(&Path));

const HARMS: [Harm; 3] = [
    ("head-empty", |repo| {
        fs::write(repo.join("HEAD"), "").unwrap();
    }),
    ("head-gone", |repo| {
        fs::remove_file(repo.join("HEAD")).unwrap();
    }),
    ("all-gone", |repo| {
        fs::remove_dir_all(repo).unwrap();
        fs::create_dir(repo).unwrap();
    }),
];

/// A damaged copy is fetched anew, and git never works in the repository
/// around the home in its place.
#[test]
fn a_damaged_copy_is_fetched_anew_and_the_repository_around_the_home_is_left_alone() {
    for (name, harm) in HARMS {
        let w = Within::new(name);
        w.harmed(harm);
        let (outer, ready) = (whole(&w.h.join(".git")), w.state());
        let r = finish(&w.h, "");
        assert!(whole(&w.h.join(".git")) == outer, "{name}: {}", r.out);
        has(&r.out, "plugin aa: on, but not working: ");
        assert_eq!(w.state(), ready, "{name}");
        let kept = format!("refs/tehas/{}", w.commit);
        assert_eq!(w.copy(&["rev-parse", &kept]), Some(w.commit.clone()));
        assert!(w.copy(&["fsck", "--strict"]).is_some(), "{name}");
        assert_eq!(w.beside(), ["enablement.json", "repo.git", "state.json"]);
    }
}

/// With no network a damaged copy says nothing against the plugin: its
/// state stays, and so does the copy, which holds the cycle starts.
#[test]
fn a_damaged_copy_that_cannot_be_fetched_leaves_the_plugin_as_it_was() {
    for (name, harm) in HARMS {
        let w = Within::new(name);
        w.harmed(harm);
        w.served_from("nowhere");
        let (outer, ready) = (whole(&w.h.join(".git")), w.state());
        let copy = whole(&w.at("repo.git"));
        let r = finish(&w.h, "");
        assert!(whole(&w.h.join(".git")) == outer, "{name}: {}", r.out);
        has(&r.out, "plugin aa: not known now");
        has(&r.out, "it stays as it was, on, ");
        assert_eq!(w.state(), ready, "{name}");
        assert!(whole(&w.at("repo.git")) == copy, "{name}");
        assert_eq!(w.beside(), ["enablement.json", "repo.git", "state.json"]);
    }
}

#[test]
fn a_plugin_with_a_damaged_copy_is_removed_and_nothing_around_the_home_is() {
    for (name, harm) in HARMS {
        let mut w = Within::new(name);
        w.harmed(harm);
        let outer = whole(&w.h.join(".git"));
        let mut lines: Vec<&str> = MINIMAL.to_vec();
        lines.extend(["TEHAS_PLUGIN=on", "TEHAS_PLUGIN_ACCESS=write"]);
        w.h.instance_with(&lines);
        let r = finish(&w.h, "");
        has(&r.out, "plugin aa: removed");
        assert!(!w.at("").exists(), "{name}");
        assert!(whole(&w.h.join(".git")) == outer, "{name}: {}", r.out);
    }
}

/// A copy that opens needs no network, and only what is not the pin's goes.
#[test]
fn a_good_copy_in_a_repository_is_read_and_cleaned_as_before() {
    let w = Within::new("good");
    w.served_from("nowhere");
    let more = ["update-ref", "refs/tehas/other", &w.commit];
    assert!(w.copy(&more).is_some());
    let (outer, ready) = (whole(&w.h.join(".git")), w.state());
    let r = finish(&w.h, "");
    has(&r.out, "plugin aa: on, but not working: ");
    assert_eq!(w.state(), ready);
    let refs = ["for-each-ref", "--format=%(refname)", "refs/tehas/"];
    assert_eq!(w.copy(&refs), Some(format!("refs/tehas/{}", w.commit)));
    assert!(whole(&w.h.join(".git")) == outer, "{}", r.out);
}
