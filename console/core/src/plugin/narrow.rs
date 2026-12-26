//! The narrow repository view (plugin spec 2.0.0, part 1.5 H1 and part 5):
//! what of the product a plugin's `product` may read. Tracked files at one
//! commit, the files left out gone, symlinks resolved. This decides;
//! `tehas_ops::plugin::narrow` reads the clone and writes the view. Only
//! `product` (`fs.*` under `/product`, through the operator) reads the
//! view: `history` and every `git.*` call are answered by core from its
//! own clone with the same left out rules (operator spec part 5,
//! revision 7).

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use super::exec::{local_git, Blobs, Cmd, Exec, Host, Over, Within};

/// Left out of every view, matched against each part of a path, so a
/// directory of the name goes with all under it. A repository may add to
/// these and never remove one.
pub const LEFT_OUT: [&str; 13] = [
    ".git",
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "id_rsa*",
    "id_ed25519*",
    "credentials*",
    "*.p12",
    "*.keystore",
    ".npmrc",
    ".pypirc",
    ".netrc",
];

/// The most symlinks one path is resolved through, as the kernel's limit.
pub const HOPS: usize = 40;

/// The longest symlink target read: a longer one is left out.
pub const LINK_MAX: u64 = 4096;

/// The version of how a view is made beyond the lists above: how a link is
/// read and resolved, how a name is matched, what a path must be, and how
/// the view is written: its directories at 0750 and its files at 0640 or
/// 0750, every mode set after the whole view is written, and its group
/// taken from a setgid root that core refuses to make or to widen. Raise
/// it with any change to those, so a view made before is not served again.
const VERSION: u32 = 2;

/// The longest path an added rule may name.
const RULE_MAX: usize = 256;

/// The file a repository adds its left out paths in, at its root.
const TABLE_FILE: &str = "tehas.toml";

/// The most bytes of that file one read takes.
const TABLE_MAX: u64 = 64 * 1024;

/// The most bytes and the longest time one listing of the product's tree may
/// take: room for a million files.
const LISTED_MAX: usize = 128 << 20;
const LISTED_TIME: Duration = Duration::from_secs(120);

/// The answer of `git ls-tree` with `args` for the tree of `commit`, in
/// `clone`. Err: there is no such commit, or it is past its bounds.
pub fn listed(clone: &Path, args: &[&str], commit: &str) -> Result<Vec<u8>, String> {
    let within = Within {
        until: Instant::now() + LISTED_TIME,
        most: LISTED_MAX,
    };
    listed_within(clone, args, commit, within)
}

fn listed_within(
    clone: &Path,
    args: &[&str],
    commit: &str,
    within: Within,
) -> Result<Vec<u8>, String> {
    let at = format!("{commit}^{{commit}}");
    let words = [&["ls-tree", "-z", "--full-tree"], args, &[&at]].concat();
    let done = Host.run(&Cmd {
        within: Some(within),
        ..local_git(clone, &words)
    });
    let shown = clone.display();
    match done.over {
        Some(Over::Late) => Err(format!(
            "the tree of {commit} in {shown} was not listed in its time: this host may be busy, try again"
        )),
        Some(Over::Long) => Err(format!(
            "the tree of {commit} in {shown} has too many files to list"
        )),
        None if done.ok => Ok(done.out),
        None if done.exit.is_none() => Err(format!(
            "cannot list the tree of {shown}: {}",
            super::shown(&done.err, false)
        )),
        None => Err(format!("no commit {commit} in {shown}")),
    }
}

/// The rules of the run's commit: the defaults and the paths the
/// repository adds in the `[plugin]` table of its root `tehas.toml`, read
/// at `commit` from the object store as the view itself is read. Ok with
/// the defaults alone when the file or its table is absent. Err, and
/// never the defaults, when `commit` is no commit id or the clone holds
/// it not, when the file is a link, a submodule or longer than
/// [`TABLE_MAX`], when it is no UTF-8 text, or when its table is refused.
pub fn repository_rules(clone: &Path, commit: &str) -> Result<Rules, String> {
    if !crate::grammar::commit_id(commit) {
        return Err(format!("not a commit id: {}", super::shown(commit, false)));
    }
    let object = match tracked(&listed(clone, &[], commit)?)?
        .into_iter()
        .find(|t| t.path == TABLE_FILE)
    {
        None => return Rules::new(&[]),
        Some(t) if matches!(t.mode, Mode::File | Mode::Exec) => t.object,
        Some(_) => return Err(format!("{TABLE_FILE} is not a plain file of the tree")),
    };
    let mut bytes = Vec::new();
    if !Blobs::open(clone)?.read(&object, TABLE_MAX, &mut bytes)? {
        return Err(format!("{TABLE_FILE} is over {TABLE_MAX} bytes"));
    }
    let text = String::from_utf8(bytes).map_err(|_| format!("{TABLE_FILE} is no UTF-8 text"))?;
    Rules::new(&plugin_table(&text)?)
}

/// Why a `tehas.toml` is refused: what it holds, and the offending text
/// quoted and cut to the house length, so nothing hostile shapes the
/// reason.
fn refused(what: &str, text: &str) -> String {
    const REFUSED_MAX: usize = 80;
    let shown: String = text.chars().take(REFUSED_MAX).map(super::printed).collect();
    let cut = if text.chars().count() > REFUSED_MAX {
        "…"
    } else {
        ""
    };
    format!("{TABLE_FILE} {what}: \"{shown}{cut}\"")
}

/// The root of a `tehas.toml` as the reader sees it: the plugin table
/// alone matters, every other key of the file is accepted and ignored.
#[derive(serde::Deserialize)]
struct RootFile {
    #[serde(default)]
    plugin: Option<PluginTable>,
}

/// The `[plugin]` table: its one key, absent when the table holds none.
/// A key other than `left-out` is no table of ours: the file is refused.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginTable {
    #[serde(rename = "left-out")]
    left_out: Option<Vec<String>>,
}

/// The added paths of the `[plugin]` table of a root `tehas.toml`: the
/// entries of its one `left-out` array. The text is read as TOML by the
/// toml crate: only the `plugin` table and its one key `left-out` are
/// used, other tables are parsed and ignored, and the whole file is
/// refused when the crate cannot read it. So a file that is no valid
/// TOML is refused, as is a `plugin` that is present and no table, a
/// `plugin` holding any key but `left-out`, a `left-out` that is no
/// array of strings, an entry that starts with `!`, and a byte order
/// mark at the start of the file. The plainness of a path belongs to
/// [`Rules::new`], which reads what this returns.
fn plugin_table(text: &str) -> Result<Vec<String>, String> {
    if text.starts_with('\u{feff}') {
        return Err(format!("{TABLE_FILE} begins with a byte order mark"));
    }
    let file = toml::from_str::<RootFile>(text).map_err(|e| {
        let why = e.to_string();
        let what = if why.contains("unknown field") {
            "holds a key other than left-out"
        } else {
            "is refused"
        };
        refused(what, &why)
    })?;
    let added = file.plugin.and_then(|t| t.left_out).unwrap_or_default();
    for entry in &added {
        if entry.starts_with('!') {
            return Err(refused("holds an entry that starts with !", entry));
        }
    }
    Ok(added)
}

/// What a tracked entry is, by its mode in the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    File,
    Exec,
    Link,
    /// A submodule's commit, or a mode git does not write: never in a view.
    Other,
}

/// One entry of `git ls-tree -r -z --full-tree`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tracked {
    pub path: String,
    pub mode: Mode,
    pub object: String,
}

/// A file of the view: its path, the blob that fills it, and whether it runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    pub path: String,
    pub object: String,
    pub exec: bool,
}

/// One rule: a pattern for one part of a path, or a path from the root
/// whose parts are patterns.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Rule {
    Part(String),
    Path(Vec<String>),
}

/// The rules of one view: the defaults and what the repository added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    added: Vec<Rule>,
}

impl Rules {
    /// The defaults and `added`, each a pattern for any part of a path, or,
    /// with a `/`, a path from the root. `*` matches any run of characters
    /// within one part. Err: the first rule that is not one.
    pub fn new(added: &[String]) -> Result<Rules, String> {
        let mut rules = Vec::new();
        for a in added {
            let parts = parts(a.trim_end_matches('/')).filter(|_| a.len() <= RULE_MAX);
            match parts {
                Some(p) if p.len() == 1 => rules.push(Rule::Part(p[0].to_string())),
                Some(p) => rules.push(Rule::Path(p.iter().map(|s| s.to_string()).collect())),
                None => return Err(format!("not a path a view can leave out: {a:?}")),
            }
        }
        Ok(Rules { added: rules })
    }

    /// The rules as one text, the same for the same rules in any order: what
    /// names a prepared view beside its commit. It holds the version of how
    /// a view is made, the defaults, [`HOPS`] and [`LINK_MAX`] as well, so a
    /// view made under other rules is never taken for this one.
    pub fn key(&self) -> String {
        let mut words: Vec<String> = self
            .added
            .iter()
            .map(|r| match r {
                Rule::Part(p) => p.clone(),
                Rule::Path(p) => p.join("/"),
            })
            .collect();
        words.sort();
        words.dedup();
        key(VERSION, &LEFT_OUT, HOPS, LINK_MAX, &words)
    }

    /// Whether `path` stays out of the view: a part of it matches a default
    /// or an added pattern, or it or a directory above it is an added path.
    /// A path that is not a plain relative one stays out too.
    pub fn left_out(&self, path: &str) -> bool {
        let Some(parts) = parts(path) else {
            return true;
        };
        let part = |pattern: &str| parts.iter().any(|p| matches(pattern, p));
        LEFT_OUT.iter().any(|d| part(d))
            || self.added.iter().any(|r| match r {
                Rule::Part(p) => part(p),
                Rule::Path(rule) => {
                    rule.len() <= parts.len() && rule.iter().zip(&parts).all(|(r, p)| matches(r, p))
                }
            })
    }
}

/// The key of a view made by `version` with `defaults`, `hops` and
/// `link_max`, and the sorted `added` rules. No rule holds a newline, so
/// the lines tell each part apart.
fn key(version: u32, defaults: &[&str], hops: usize, link_max: u64, added: &[String]) -> String {
    format!(
        "version {version}\nhops {hops}\nlink {link_max}\ndefaults\n{}\nadded\n{}",
        defaults.join("\n"),
        added.join("\n")
    )
}

/// The parts of a plain relative path: no empty part, no `.` or `..`, no
/// control character, no backslash. None when it is not one.
fn parts(path: &str) -> Option<Vec<&str>> {
    if path.chars().any(|c| c.is_control() || c == '\\') {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let plain = parts
        .iter()
        .all(|p| !p.is_empty() && *p != "." && *p != "..");
    plain.then_some(parts)
}

/// `pattern` against one part, `*` any run of characters, ASCII case
/// folded so `.ENV` and `KEY.PEM` stay out as well.
fn matches(pattern: &str, part: &str) -> bool {
    let p = pattern.to_ascii_lowercase();
    let s = part.to_ascii_lowercase();
    let mut pieces = p.split('*');
    let first = pieces.next().unwrap_or_default();
    let Some(mut rest) = s.strip_prefix(first) else {
        return false;
    };
    let pieces: Vec<&str> = pieces.collect();
    let Some((last, middle)) = pieces.split_last() else {
        return rest.is_empty();
    };
    for m in middle {
        match rest.find(m) {
            Some(at) => rest = &rest[at + m.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

/// The tree's entries from `git ls-tree -r -z --full-tree <commit>`:
/// `<mode> <type> <object>\t<path>` ended by NUL. A path that is not UTF-8
/// is dropped, as a plugin names its files by strings. Err: a record not of that
/// shape.
pub fn tracked(listing: &[u8]) -> Result<Vec<Tracked>, String> {
    let mut out = Vec::new();
    for record in listing.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let bad = || {
            format!(
                "not a tree entry: {}",
                super::shown(&String::from_utf8_lossy(record), false)
            )
        };
        let tab = record.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
        let head = std::str::from_utf8(&record[..tab]).map_err(|_| bad())?;
        let mut words = head.split(' ');
        let (Some(mode), Some(_kind), Some(object), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err(bad());
        };
        if !crate::grammar::is_hex(object, 40, 64) {
            return Err(bad());
        }
        let mode = match mode {
            "100644" => Mode::File,
            "100755" => Mode::Exec,
            "120000" => Mode::Link,
            _ => Mode::Other,
        };
        if let Ok(path) = std::str::from_utf8(&record[tab + 1..]) {
            out.push(Tracked {
                path: path.to_string(),
                mode,
                object: object.to_string(),
            });
        }
    }
    Ok(out)
}

/// The links whose targets [`plan`] needs: those not left out themselves.
pub fn links<'a>(tracked: &'a [Tracked], rules: &Rules) -> Vec<&'a Tracked> {
    tracked
        .iter()
        .filter(|t| t.mode == Mode::Link && !rules.left_out(&t.path))
        .collect()
}

/// The files of the view, in the tree's order. A file or link left out by
/// `rules` is not in it. A link becomes a copy of the file it resolves to,
/// through links in the tree up to [`HOPS`]; one that leaves the view, is
/// absolute, reaches a path left out, a directory or nothing, or whose
/// target is not in `targets` (by the link's path), is left out too.
pub fn plan(tracked: &[Tracked], targets: &BTreeMap<String, String>, rules: &Rules) -> Vec<Placed> {
    let by_path: BTreeMap<&str, &Tracked> = tracked.iter().map(|t| (t.path.as_str(), t)).collect();
    tracked
        .iter()
        .filter(|t| !rules.left_out(&t.path))
        .filter_map(|t| {
            let file = match t.mode {
                Mode::File | Mode::Exec => Some(t),
                Mode::Link => resolve(t, &by_path, targets, rules),
                Mode::Other => None,
            }?;
            Some(Placed {
                path: t.path.clone(),
                object: file.object.clone(),
                exec: file.mode == Mode::Exec,
            })
        })
        .collect()
}

/// The file `link` resolves to, or None.
fn resolve<'a>(
    link: &'a Tracked,
    by_path: &BTreeMap<&str, &'a Tracked>,
    targets: &BTreeMap<String, String>,
    rules: &Rules,
) -> Option<&'a Tracked> {
    let mut at = link;
    for _ in 0..HOPS {
        let target = targets.get(&at.path)?;
        let path = joined(&at.path, target)?;
        if rules.left_out(&path) {
            return None;
        }
        let next = *by_path.get(path.as_str())?;
        match next.mode {
            Mode::File | Mode::Exec => return Some(next),
            Mode::Link => at = next,
            Mode::Other => return None,
        }
    }
    None
}

/// `target` read from the directory of the link at `link`, as a path from
/// the root: None when it is absolute or climbs above the root.
fn joined(link: &str, target: &str) -> Option<String> {
    if target.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = link.split('/').collect();
    parts.pop();
    for p in target.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "1111111111111111111111111111111111111111";
    const B: &str = "2222222222222222222222222222222222222222";
    const C: &str = "3333333333333333333333333333333333333333";

    fn entry(path: &str, mode: Mode, object: &str) -> Tracked {
        Tracked {
            path: path.to_string(),
            mode,
            object: object.to_string(),
        }
    }

    fn rules(added: &[&str]) -> Rules {
        Rules::new(&added.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    fn names(placed: &[Placed]) -> Vec<&str> {
        placed.iter().map(|p| p.path.as_str()).collect()
    }

    fn links_to(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(l, t)| (l.to_string(), t.to_string()))
            .collect()
    }

    #[test]
    fn every_default_is_left_out_at_any_depth_and_its_directory_with_it() {
        let r = rules(&[]);
        for p in [
            ".env",
            ".env.local",
            "deploy/.env.production",
            "tls/server.pem",
            "a/b/c.key",
            "id_rsa",
            "home/id_rsa.pub",
            "id_ed25519",
            "credentials",
            "aws/credentials.json",
            "cert.p12",
            "android/release.keystore",
            ".npmrc",
            "py/.pypirc",
            ".netrc",
            ".git/config",
            "sub/.git/hooks/pre-commit",
            ".env/inside",
            "KEY.PEM",
            ".ENV",
        ] {
            assert!(r.left_out(p), "{p} should be left out");
        }
    }

    #[test]
    fn ordinary_files_stay_and_near_names_are_not_taken_for_secrets() {
        let r = rules(&[]);
        for p in [
            "README.md",
            "src/main.rs",
            "environment.md",
            "docs/key.md",
            "pem.txt",
            "keys/readme",
            "my.env",
            "id_rs",
            "credential",
            "netrc",
            ".gitignore",
            ".github/workflows/check.yml",
        ] {
            assert!(!r.left_out(p), "{p} should stay");
        }
    }

    #[test]
    fn a_path_that_is_not_plain_and_relative_is_left_out() {
        let r = rules(&[]);
        for p in [
            "",
            "/etc/passwd",
            "a//b",
            "./a",
            "a/./b",
            "../a",
            "a/../b",
            "a/",
            "a\\b",
            "a\nb",
        ] {
            assert!(r.left_out(p), "{p:?} should be left out");
        }
    }

    #[test]
    fn a_repository_adds_parts_and_trees_and_never_removes_a_default() {
        let r = rules(&["secrets.yml", "config/prod", "data/*.sql"]);
        assert!(r.left_out("secrets.yml"));
        assert!(r.left_out("deep/secrets.yml"));
        assert!(r.left_out("config/prod"));
        assert!(r.left_out("config/prod/db.toml"));
        assert!(!r.left_out("config/dev/db.toml"));
        assert!(!r.left_out("x/config/prod"));
        assert!(r.left_out("data/dump.sql"));
        assert!(!r.left_out("data/dump.csv"));
        assert!(!r.left_out("data"));
        assert!(r.left_out(".env"), "a default stays whatever is added");
        assert!(rules(&["*"]).left_out("anything"));
    }

    #[test]
    fn an_added_rule_that_is_not_a_plain_path_is_refused() {
        for bad in ["", "/abs", "a//b", "../up", "a/../b", "./a", "a\\b"] {
            assert!(
                Rules::new(&[bad.to_string()]).is_err(),
                "{bad:?} should be refused"
            );
        }
        assert!(Rules::new(&["x".repeat(RULE_MAX + 1)]).is_err());
        assert!(Rules::new(&["x".repeat(RULE_MAX)]).is_ok());
        assert!(Rules::new(&["dir/".to_string()]).is_ok());
    }

    #[test]
    fn the_key_is_the_same_for_the_same_rules_in_any_order() {
        assert_eq!(rules(&["b", "a/c"]).key(), rules(&["a/c", "b", "b"]).key());
        assert_ne!(rules(&["b"]).key(), rules(&["a"]).key());
        assert_eq!(rules(&["dir/"]).key(), rules(&["dir"]).key());
        assert_ne!(rules(&[]).key(), rules(&["a"]).key());
    }

    #[test]
    fn the_key_changes_with_the_version_the_defaults_and_the_limits() {
        let none: [String; 0] = [];
        let base = key(VERSION, &LEFT_OUT, HOPS, LINK_MAX, &none);
        assert_eq!(rules(&[]).key(), base);
        assert_ne!(key(VERSION + 1, &LEFT_OUT, HOPS, LINK_MAX, &none), base);
        assert_ne!(key(VERSION, &LEFT_OUT[1..], HOPS, LINK_MAX, &none), base);
        let more = [LEFT_OUT.as_slice(), &["*.pfx"]].concat();
        assert_ne!(key(VERSION, &more, HOPS, LINK_MAX, &none), base);
        assert_ne!(key(VERSION, &LEFT_OUT, HOPS + 1, LINK_MAX, &none), base);
        assert_ne!(key(VERSION, &LEFT_OUT, HOPS, LINK_MAX + 1, &none), base);
        for d in LEFT_OUT {
            assert!(base.lines().any(|l| l == d), "{d} is in the key");
        }
    }

    #[test]
    fn patterns_match_a_whole_part() {
        assert!(matches("*.pem", "a.pem"));
        assert!(matches("*.pem", ".pem"));
        assert!(!matches("*.pem", "a.pem.txt"));
        assert!(matches("id_rsa*", "id_rsa"));
        assert!(!matches("id_rsa*", "xid_rsa"));
        assert!(matches("a*b*c", "aXbYc"));
        assert!(matches("a*b*c", "abc"));
        assert!(!matches("a*b*c", "acb"));
        assert!(!matches("a*a", "a"));
        assert!(matches("a*a", "aa"));
        assert!(matches(".env", ".env"));
        assert!(!matches(".env", ".envx"));
        assert!(!matches(".env", "x.env"));
    }

    #[test]
    fn the_listing_is_read_and_a_bad_record_refused() {
        let listing = format!(
            "100644 blob {A}\tREADME.md\0100755 blob {B}\tbin/run\0120000 blob {C}\tlink\0160000 commit {A}\tsub\0"
        );
        let got = tracked(listing.as_bytes()).unwrap();
        assert_eq!(
            got,
            vec![
                entry("README.md", Mode::File, A),
                entry("bin/run", Mode::Exec, B),
                entry("link", Mode::Link, C),
                entry("sub", Mode::Other, A),
            ]
        );
        let mut odd = b"100644 blob ".to_vec();
        odd.extend_from_slice(A.as_bytes());
        odd.extend_from_slice(b"\tbad\xff\0");
        assert_eq!(
            tracked(&odd).unwrap(),
            Vec::new(),
            "a path not UTF-8 is dropped"
        );
        for bad in [
            "100644 blob\tx\0".to_string(),
            format!("100644 blob {A}x\tx\0"),
            format!("100644 blob {A} extra\tx\0"),
            format!("100644 blob {A} x\0"),
            "100644 blob zz\tx\0".to_string(),
        ] {
            assert!(tracked(bad.as_bytes()).is_err(), "{bad:?}");
        }
        assert_eq!(tracked(b"").unwrap(), Vec::new());
    }

    #[test]
    fn the_plan_keeps_files_drops_secrets_and_submodules() {
        let t = vec![
            entry("README.md", Mode::File, A),
            entry("bin/run", Mode::Exec, B),
            entry(".env", Mode::File, C),
            entry("tls/k.pem", Mode::File, C),
            entry("sub", Mode::Other, A),
        ];
        let got = plan(&t, &BTreeMap::new(), &rules(&[]));
        assert_eq!(
            got,
            vec![
                Placed {
                    path: "README.md".into(),
                    object: A.into(),
                    exec: false
                },
                Placed {
                    path: "bin/run".into(),
                    object: B.into(),
                    exec: true
                },
            ]
        );
    }

    #[test]
    fn a_link_inside_becomes_a_copy_of_its_file() {
        let t = vec![
            entry("docs/guide.md", Mode::File, A),
            entry("bin/tool", Mode::Exec, B),
            entry("GUIDE.md", Mode::Link, C),
            entry("docs/up/tool", Mode::Link, C),
        ];
        let targets = links_to(&[
            ("GUIDE.md", "docs/guide.md"),
            ("docs/up/tool", "../../bin/./tool"),
        ]);
        let got = plan(&t, &targets, &rules(&[]));
        let guide = got.iter().find(|p| p.path == "GUIDE.md").unwrap();
        assert_eq!((guide.object.as_str(), guide.exec), (A, false));
        let tool = got.iter().find(|p| p.path == "docs/up/tool").unwrap();
        assert_eq!((tool.object.as_str(), tool.exec), (B, true));
    }

    #[test]
    fn a_link_out_of_the_view_or_to_a_secret_is_left_out() {
        let t = vec![
            entry("a.md", Mode::File, A),
            entry(".env", Mode::File, B),
            entry("dir/x.md", Mode::File, A),
            entry("abs", Mode::Link, C),
            entry("up", Mode::Link, C),
            entry("deep/up", Mode::Link, C),
            entry("secret", Mode::Link, C),
            entry("to-dir", Mode::Link, C),
            entry("nowhere", Mode::Link, C),
            entry("unread", Mode::Link, C),
            entry("loop1", Mode::Link, C),
            entry("loop2", Mode::Link, C),
            entry("to-sub", Mode::Link, C),
            entry("sub", Mode::Other, A),
            entry("ok", Mode::Link, C),
        ];
        let targets = links_to(&[
            ("abs", "/etc/passwd"),
            ("up", "../outside"),
            ("deep/up", "../../a.md"),
            ("secret", ".env"),
            ("to-dir", "dir"),
            ("nowhere", "missing.md"),
            ("loop1", "loop2"),
            ("loop2", "loop1"),
            ("to-sub", "sub"),
            ("ok", "a.md"),
        ]);
        let got = plan(&t, &targets, &rules(&[]));
        assert_eq!(names(&got), vec!["a.md", "dir/x.md", "ok"]);
    }

    #[test]
    fn a_link_resolves_through_links_up_to_the_hop_limit() {
        let mut t = vec![entry("f", Mode::File, A)];
        let mut targets = BTreeMap::new();
        // l0 -> l1 -> ... -> l{n-1} -> f: n hops in all.
        let chain =
            |n: usize, t: &mut Vec<Tracked>, targets: &mut BTreeMap<String, String>, tag: &str| {
                for i in 0..n {
                    let name = format!("{tag}{i}");
                    t.push(entry(&name, Mode::Link, C));
                    let to = if i + 1 == n {
                        "f".to_string()
                    } else {
                        format!("{tag}{}", i + 1)
                    };
                    targets.insert(name, to);
                }
            };
        chain(HOPS, &mut t, &mut targets, "in");
        chain(HOPS + 1, &mut t, &mut targets, "out");
        let got = plan(&t, &targets, &rules(&[]));
        assert!(got.iter().any(|p| p.path == "in0"), "{HOPS} hops resolve");
        assert!(
            !got.iter().any(|p| p.path == "out0"),
            "{} hops do not",
            HOPS + 1
        );
        assert!(got.iter().any(|p| p.path == "out1"));
    }

    #[test]
    fn only_links_not_left_out_are_read() {
        let t = vec![
            entry("a", Mode::Link, A),
            entry("x.pem", Mode::Link, B),
            entry("f", Mode::File, C),
        ];
        let got: Vec<&str> = links(&t, &rules(&[]))
            .iter()
            .map(|t| t.path.as_str())
            .collect();
        assert_eq!(got, vec!["a"]);
    }

    #[test]
    fn joined_reads_from_the_links_directory() {
        assert_eq!(joined("a/b/l", "c").as_deref(), Some("a/b/c"));
        assert_eq!(joined("a/b/l", "../c").as_deref(), Some("a/c"));
        assert_eq!(joined("l", "./c//d").as_deref(), Some("c/d"));
        assert_eq!(joined("l", "../c"), None);
        assert_eq!(joined("a/l", "/c"), None);
    }

    /// A record that is no tree entry shows quoted and cut.
    #[test]
    fn a_bad_record_is_shown_cut() {
        let record = format!("\u{1b}[2J\u{202e}{}\u{200b}", "x".repeat(200));
        let why = tracked(record.as_bytes()).unwrap_err();
        assert_eq!(crate::plugin::unruly(&why), None);
    }

    use crate::testdir::TestDir;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// One command on the repository at `repo`, with no config but its
    /// own: its standard output, trimmed.
    fn named_git(repo: &Path, args: &[&str]) -> String {
        let out = std::process::Command::new(crate::testing::GIT_BIN)
            .arg("-C")
            .arg(repo)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
            .output()
            .expect("the command runs");
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout)
            .expect("text")
            .trim()
            .to_string()
    }

    fn put(repo: &Path, path: &str, text: &str) {
        let p = repo.join(path);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("a directory");
        }
        fs::write(p, text).expect("a file");
    }

    /// A repository of one commit holding `README.md` and, when `table`
    /// is Some, a root `tehas.toml` holding `table`. The directory and
    /// the commit.
    fn clone_with_table(t: &TestDir, name: &str, table: Option<&str>) -> (PathBuf, String) {
        let repo = t.join(name);
        fs::create_dir_all(&repo).expect("a directory");
        named_git(&repo, &["init", "--quiet", "-b", "main"]);
        put(&repo, "README.md", "read me\n");
        if let Some(text) = table {
            put(&repo, "tehas.toml", text);
        }
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "one"]);
        let head = named_git(&repo, &["rev-parse", "HEAD"]);
        (repo, head)
    }

    /// The table of one `tehas.toml`, refused.
    fn refused(text: &str) {
        assert!(plugin_table(text).is_err(), "{text:?} should be refused");
    }

    /// The table of one `tehas.toml`, read.
    fn read(text: &str) -> Vec<String> {
        plugin_table(text).unwrap_or_else(|why| panic!("{text:?}: {why}"))
    }

    /// A `tehas.toml` whose plugin table names `secrets`: the file is
    /// either read with the path among the added ones, or refused whole.
    /// Ok without the path would serve the secret, so it never happens.
    fn served(text: &str) {
        if let Ok(paths) = plugin_table(text) {
            assert!(
                paths.iter().any(|p| p == "secrets"),
                "{text:?} reads as no plugin table and would serve the secret"
            );
        }
        // An Err refuses the whole file: the secret is not served either.
    }

    #[test]
    fn a_plugin_table_adds_its_paths_to_the_defaults() {
        let t = TestDir::new("narrow-table");
        let text = [
            "[plugin]",
            "# the repository's own paths",
            "left-out = [",
            "  \"secrets\",",
            "  \"notes/private\",",
            "  \".env\",",
            "]",
            "",
        ]
        .join("\n");
        let (clone, head) = clone_with_table(&t, "adds", Some(&text));
        let r = repository_rules(&clone, &head).expect("the table");
        let want = Rules::new(&[
            "secrets".to_string(),
            "notes/private".to_string(),
            ".env".to_string(),
        ])
        .expect("the same rules");
        assert_eq!(r.key(), want.key());
        assert!(r.left_out("secrets"));
        assert!(r.left_out("deep/secrets/key.txt"));
        assert!(r.left_out("notes/private/plan.md"));
        assert!(!r.left_out("notes/public.md"));
        assert!(
            r.left_out(".env"),
            "a default stays whatever the table adds"
        );
        assert!(!r.left_out("README.md"));
    }

    #[test]
    fn no_tehas_toml_or_no_plugin_table_adds_nothing() {
        let t = TestDir::new("narrow-table-none");
        let plain = Rules::new(&[]).expect("the defaults").key();
        let (clone, head) = clone_with_table(&t, "no-file", None);
        assert_eq!(
            repository_rules(&clone, &head).expect("the defaults").key(),
            plain
        );
        let (clone, head) =
            clone_with_table(&t, "no-table", Some("[standard]\nversion = \"std4\"\n"));
        assert_eq!(
            repository_rules(&clone, &head).expect("the defaults").key(),
            plain
        );
        let (clone, head) = clone_with_table(
            &t,
            "other-table",
            Some("[other]\nleft-out = [\"secrets\"]\nkept = [\"keys\"]\n"),
        );
        let r = repository_rules(&clone, &head).expect("the defaults");
        assert_eq!(r.key(), plain);
        assert!(!r.left_out("secrets"), "another table is read by no one");
    }

    #[test]
    fn a_refused_plugin_table_is_shown_cut() {
        let t = TestDir::new("narrow-table-cut");
        let text = format!("[plugin]\nkeep = \"\u{1b}[2J{}\"\n", "x".repeat(200));
        let (clone, head) = clone_with_table(&t, "cut", Some(&text));
        let why = repository_rules(&clone, &head).expect_err("the table is refused");
        assert!(why.starts_with("tehas.toml is refused"), "{why}");
        assert!(why.contains("\\u{1b}") && why.contains('…'), "{why}");
        assert!(!why.contains('\u{1b}'), "{why}");
        assert!(!why.contains(&"x".repeat(80)), "{why}");
    }

    #[test]
    fn another_key_in_the_plugin_table_is_refused() {
        refused("[plugin]\nkeep = [\"a\"]\n");
        refused("[plugin]\nunignore = [\"x\"]\n");
        refused("[plugin]\ninclude = 1\n");
    }

    #[test]
    fn a_dotted_key_in_the_plugin_table_is_refused() {
        refused("[plugin]\nleft-out.extra = [\"a\"]\n");
        refused("[plugin]\nplugin.left-out = [\"a\"]\n");
    }

    #[test]
    fn an_inline_table_in_the_plugin_table_is_refused() {
        refused("[plugin]\nleft-out = { a = \"b\" }\n");
    }

    #[test]
    fn a_left_out_that_is_not_an_array_of_strings_is_refused() {
        refused("[plugin]\nleft-out = \"secrets\"\n");
        refused("[plugin]\nleft-out = 1\n");
        refused("[plugin]\nleft-out = [secrets]\n");
        refused("[plugin]\nleft-out = [\"a\", 2]\n");
    }

    #[test]
    fn a_left_out_entry_starting_with_a_bang_is_refused() {
        refused("[plugin]\nleft-out = [\"!secrets\"]\n");
        refused("[plugin]\nleft-out = [\"ok\", \"!x\"]\n");
    }

    #[test]
    fn a_second_left_out_is_refused() {
        refused("[plugin]\nleft-out = [\"a\"]\nleft-out = [\"b\"]\n");
        refused("[plugin]\nleft-out = [\n \"a\",\n]\nleft-out = []\n");
    }

    #[test]
    fn a_plugin_subtable_is_refused() {
        refused("[plugin.x]\nleft-out = [\"a\"]\n");
        refused("[plugin]\nleft-out = [\"a\"]\n[plugin.x]\n");
    }

    #[test]
    fn an_escape_or_single_quote_in_left_out_is_read_as_its_entry() {
        let escaped = read("[plugin]\nleft-out = [\"a\\nb\"]\n");
        assert_eq!(escaped, vec!["a\nb".to_string()]);
        assert!(
            Rules::new(&escaped).is_err(),
            "what is no plain path stays refused by the rules"
        );
        assert_eq!(read("[plugin]\nleft-out = ['a']\n"), vec!["a".to_string()]);
    }

    #[test]
    fn an_unclosed_left_out_array_is_refused() {
        refused("[plugin]\nleft-out = [\"a\"\n");
        refused("[plugin]\nleft-out = [\n");
        refused("[plugin]\nleft-out = [\"a\n");
    }

    #[test]
    fn a_left_out_path_that_is_not_plain_is_refused() {
        let added = read("[plugin]\nleft-out = [\"../up\", \"a//b\"]\n");
        assert_eq!(added, vec!["../up".to_string(), "a//b".to_string()]);
        assert!(
            Rules::new(&added).is_err(),
            "the rules refuse what the parser read"
        );
    }

    #[test]
    fn a_second_plugin_table_is_refused() {
        refused("[plugin]\nleft-out = [\"a\"]\n[plugin]\n");
    }

    #[test]
    fn text_after_the_left_out_array_is_refused() {
        refused("[plugin]\nleft-out = [\"a\"] junk\n");
        refused("[plugin]\nleft-out = [\"a\"], junk\n");
    }

    #[test]
    fn a_table_header_of_no_shape_is_refused() {
        refused("[plugin\n");
    }

    #[test]
    fn the_one_shape_is_read_and_other_tables_are_ignored() {
        assert_eq!(read(""), Vec::<String>::new());
        assert_eq!(read("[plugin]\n"), Vec::<String>::new());
        assert_eq!(read("[plugin]\nleft-out = []\n"), Vec::<String>::new());
        assert_eq!(
            read(
                "[a]\nleft-out = \"not ours\"\n[plugin]\nleft-out = [\"secrets\",] # trailing\n[other]\nleft-out = [\"gone\"]\n"
            ),
            vec!["secrets".to_string()],
        );
    }

    #[test]
    fn a_quoted_plugin_header_is_read_as_the_plugin_table() {
        assert_eq!(read("['plugin']\n"), Vec::<String>::new());
        assert_eq!(
            read("[\"plugin\"]\nleft-out = [\"secrets\"]\n"),
            vec!["secrets".to_string()],
        );
        // One table named twice is no table at all: the file is refused.
        refused("[plugin]\nleft-out = [\"secrets\"]\n['plugin']\n");
    }

    #[test]
    fn an_array_of_plugin_tables_is_refused() {
        refused("[[plugin]]\n");
        refused("[[\"plugin\"]]\n");
        refused("[['plugin']]\n");
        refused("[plugin]\nleft-out = [\"secrets\"]\n[[plugin]]\n");
    }

    #[test]
    fn a_quoted_plugin_subtable_is_refused() {
        refused("[\"plugin\".x]\n");
        refused("['plugin'.x]\n");
        refused("[plugin . x]\nleft-out = [\"secrets\"]\n");
    }

    #[test]
    fn a_root_dotted_plugin_key_is_read_as_the_plugin_table() {
        assert_eq!(
            read("plugin.left-out = [\"secrets\"]\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("\"plugin\".left-out = [\"secrets\"]\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("'plugin'.left-out = [\"secrets\"]\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("plugin . left-out = [\"secrets\"]\n"),
            vec!["secrets".to_string()],
        );
    }

    #[test]
    fn a_root_inline_plugin_table_is_read() {
        assert_eq!(
            read("plugin = { left-out = [\"secrets\"] }\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("\"plugin\" = { left-out = [\"secrets\"] }\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("'plugin' = { left-out = [\"secrets\"] }\n"),
            vec!["secrets".to_string()],
        );
    }

    #[test]
    fn a_root_plugin_key_of_any_value_is_refused() {
        refused("plugin = \"secrets\"\n");
        refused("plugin = 1\n");
        refused("plugin = true\n");
        refused("plugin = [\"secrets\"]\n");
        refused("'plugin' = 2\n");
    }

    #[test]
    fn a_byte_order_mark_is_refused() {
        refused("\u{feff}[plugin]\nleft-out = [\"secrets\"]\n");
        refused("\u{feff}");
    }

    #[test]
    fn a_header_with_a_space_inside_its_name_is_refused() {
        refused("[plu gin]\nleft-out = [\"secrets\"]\n");
        refused("[a . b c]\n");
    }

    #[test]
    fn a_header_with_a_trailing_comment_is_read() {
        assert_eq!(
            read("[plugin] # ours\nleft-out = [\"secrets\"]\n[other] # x\nleft-out = [\"gone\"]\n"),
            vec!["secrets".to_string()],
        );
        assert_eq!(
            read("[plugin] # ours\nleft-out = [\"a\"] # here too\n"),
            vec!["a".to_string()],
        );
    }

    #[test]
    fn an_escaped_quoted_plugin_header_is_read_as_the_plugin_table() {
        served("[\"plug\\u0069n\"]\nleft-out = [\"secrets\"]\n");
        served("\"plug\\u0069n\".left-out = [\"secrets\"]\n");
        served("\"plug\\u0069n\" = { left-out = [\"secrets\"] }\n");
    }

    #[test]
    fn a_header_line_inside_a_root_multi_line_string_keeps_the_root() {
        served("a = \"\"\"\n[x]\n\"\"\"\nplugin.left-out = [\"secrets\"]\n");
        served("a = '''\n[x]\n'''\nplugin = { left-out = [\"secrets\"] }\n");
    }

    #[test]
    fn a_nested_array_line_inside_a_root_array_keeps_the_root() {
        served("a = [\n[\"x\"]\n]\nplugin.left-out = [\"secrets\"]\n");
    }

    #[test]
    fn a_multi_line_string_entry_is_one_entry() {
        assert_eq!(
            read("[plugin]\nleft-out = [\"\"\"secrets\"\"\"]\n"),
            vec!["secrets".to_string()],
        );
    }

    #[test]
    fn the_tables_rules_are_read_at_the_runs_commit() {
        let t = TestDir::new("narrow-table-commit");
        let repo = t.join("runs");
        fs::create_dir_all(&repo).expect("a directory");
        named_git(&repo, &["init", "--quiet", "-b", "main"]);
        put(&repo, "README.md", "read me\n");
        put(&repo, "tehas.toml", "[plugin]\nleft-out = [\"secrets\"]\n");
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "one"]);
        let first = named_git(&repo, &["rev-parse", "HEAD"]);
        put(&repo, "tehas.toml", "[plugin]\nleft-out = [\"notes\"]\n");
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "two"]);
        let second = named_git(&repo, &["rev-parse", "HEAD"]);
        // The work tree says another thing, uncommitted.
        put(&repo, "tehas.toml", "[plugin]\nleft-out = [\"worktree\"]\n");
        let at_first = repository_rules(&repo, &first).expect("the first table");
        assert_eq!(
            at_first.key(),
            Rules::new(&["secrets".to_string()])
                .expect("the rules")
                .key()
        );
        let at_second = repository_rules(&repo, &second).expect("the second table");
        assert_eq!(
            at_second.key(),
            Rules::new(&["notes".to_string()]).expect("the rules").key()
        );
        assert!(
            !at_first.left_out("worktree") && !at_second.left_out("worktree"),
            "the work tree is never read"
        );
    }

    #[test]
    fn a_tehas_toml_that_is_a_link_or_too_long_is_refused() {
        let t = TestDir::new("narrow-table-odd");
        let (clone, _) = clone_with_table(&t, "link", None);
        std::os::unix::fs::symlink("README.md", clone.join("tehas.toml")).expect("a link");
        named_git(&clone, &["add", "-A"]);
        named_git(&clone, &["commit", "--quiet", "-m", "link"]);
        let head = named_git(&clone, &["rev-parse", "HEAD"]);
        assert!(
            repository_rules(&clone, &head).is_err(),
            "a link is not a table"
        );
        let long = format!("[plugin]\n# {}\n", "p".repeat(70 * 1024));
        let (clone, head) = clone_with_table(&t, "long", Some(&long));
        assert!(
            repository_rules(&clone, &head).is_err(),
            "a table over the cap is refused"
        );
        let (clone, _) = clone_with_table(&t, "sub", None);
        let other = "1".repeat(40);
        named_git(
            &clone,
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{other},tehas.toml"),
            ],
        );
        named_git(&clone, &["commit", "--quiet", "-m", "sub"]);
        let head = named_git(&clone, &["rev-parse", "HEAD"]);
        assert!(
            repository_rules(&clone, &head).is_err(),
            "a submodule is not a table"
        );
    }

    /// A tree that names one folder many times over is ended at each bound.
    #[test]
    fn a_listing_of_the_product_ends_at_its_size_and_at_its_time() {
        let t = TestDir::new("narrow-listed");
        let (repo, head) = clone_with_table(&t, "a", None);
        let mut tree = named_git(&repo, &["rev-parse", "HEAD^{tree}"]);
        for _ in 0..3 {
            named_git(&repo, &["read-tree", "--empty"]);
            for n in 0..10 {
                let prefix = format!("--prefix=folder-{n}/");
                named_git(&repo, &["read-tree", &prefix, &tree]);
            }
            tree = named_git(&repo, &["write-tree"]);
        }
        // 1000 files, each some 90 bytes of the listing.
        let bomb = named_git(&repo, &["commit-tree", &tree, "-m", "many"]);
        let within = |most, time| Within {
            until: Instant::now() + time,
            most,
        };
        let minute = Duration::from_secs(60);
        let list = |c: &str, w| listed_within(&repo, &["-r"], c, w);
        assert!(list(&head, within(4096, minute)).is_ok());
        let long = list(&bomb, within(4096, minute)).unwrap_err();
        assert!(long.contains("too many files to list"), "{long}");
        let late = list(&bomb, within(LISTED_MAX, Duration::ZERO)).unwrap_err();
        assert!(late.contains("try again"), "{late}");
        assert_eq!(
            list(&bomb, within(LISTED_MAX, minute))
                .unwrap()
                .iter()
                .filter(|b| **b == 0)
                .count(),
            1000
        );
    }
}
