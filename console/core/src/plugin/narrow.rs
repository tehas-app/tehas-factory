//! The narrow repository view (plugin spec 2.0.0, part 1.5 H1 and part 5):
//! what of the product a plugin's `product` and `history` may read. Tracked
//! files at one commit, the files left out gone, symlinks resolved. This
//! decides; `tehas_ops::plugin::narrow` reads the clone and writes the view.

use std::collections::BTreeMap;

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
/// read and resolved, how a name is matched, what a path must be. Raise it
/// with any change to those, so a view made before is not served again.
const VERSION: u32 = 1;

/// The longest path an added rule may name.
const RULE_MAX: usize = 256;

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
}
