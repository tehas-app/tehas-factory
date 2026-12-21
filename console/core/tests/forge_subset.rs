//! The laws of api/forge/subset.toml, the frozen list of command lines
//! tehas-forge's compatibility face serves or refuses by name. Each row
//! names its line, the group it is measured in, the places it was measured
//! at and their count, the port method it maps to and its phase. A row
//! deferred to phase 4 names the exit it is refused with until then.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde::Deserialize;

/// The groups a line is measured in, in the order a row's `group` follows.
const GROUPS: [&str; 3] = ["builders", "driver", "prompts"];

/// The exit a deferred line is refused with: a usage error.
const REFUSED: u8 = 64;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Subset {
    line: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    id: String,
    line: String,
    group: String,
    builders: Vec<String>,
    driver: Vec<String>,
    prompts: Vec<String>,
    count: usize,
    port: String,
    phase: u8,
    refused: Option<u8>,
}

impl Row {
    fn groups(&self) -> [(&'static str, &[String]); 3] {
        [
            (GROUPS[0], self.builders.as_slice()),
            (GROUPS[1], self.driver.as_slice()),
            (GROUPS[2], self.prompts.as_slice()),
        ]
    }
}

/// Every rule a row breaks, one line each; empty when the file holds.
fn problems(text: &str) -> Vec<String> {
    let subset: Subset = match toml::from_str(text) {
        Ok(s) => s,
        Err(e) => return vec![format!("unreadable: {e}")],
    };
    let mut out = Vec::new();
    if subset.line.is_empty() {
        out.push("no rows".to_string());
    }
    let mut ids = BTreeSet::new();
    let mut lines = BTreeSet::new();
    for row in &subset.line {
        let id = &row.id;
        for (name, value) in [("id", id), ("line", &row.line), ("port", &row.port)] {
            if value.trim().is_empty() {
                out.push(format!("{id}: {name} is empty"));
            }
        }
        if !ids.insert(id.as_str()) {
            out.push(format!("{id}: a second row with this id"));
        }
        if !lines.insert(row.line.as_str()) {
            out.push(format!("{id}: a second row with the line {}", row.line));
        }
        if !GROUPS.contains(&row.group.as_str()) {
            out.push(format!("{id}: group {} is none of {GROUPS:?}", row.group));
        }
        let first = row.groups().into_iter().find(|(_, s)| !s.is_empty());
        if first.map(|(g, _)| g) != Some(row.group.as_str()) {
            out.push(format!(
                "{id}: group {} is not the first group it is measured in",
                row.group
            ));
        }
        let mut seen = BTreeSet::new();
        let mut count = 0;
        for (group, sites) in row.groups() {
            for site in sites {
                count += 1;
                if !is_place(site) {
                    out.push(format!("{id}: {group} place {site} is not path:line"));
                }
                if !seen.insert(site.as_str()) {
                    out.push(format!("{id}: place {site} twice"));
                }
            }
        }
        if count == 0 || count != row.count {
            out.push(format!("{id}: count {} but {count} places", row.count));
        }
        match (row.phase, row.refused) {
            (1, None) => {}
            (1, Some(code)) => {
                out.push(format!("{id}: phase 1 is served, yet refused with {code}"))
            }
            (4, Some(REFUSED)) => {}
            (4, other) => out.push(format!(
                "{id}: phase 4 is refused with {REFUSED}, not {other:?}"
            )),
            (phase, _) => out.push(format!("{id}: phase {phase} is neither 1 nor 4")),
        }
    }
    out
}

/// `path:line`: a relative path, then a line number from 1.
fn is_place(site: &str) -> bool {
    let Some((path, line)) = site.rsplit_once(':') else {
        return false;
    };
    !path.is_empty()
        && !path.starts_with('/')
        && !path.split('/').any(|p| p.is_empty() || p == "..")
        && line.parse::<u32>().is_ok_and(|n| n > 0)
}

fn subset_file() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/forge/subset.toml");
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const GOOD: &str = r#"
[[line]]
id = "a"
line = "a N"
group = "builders"
builders = ["src/a.ts:1"]
driver = ["src/b.ts:2"]
prompts = []
count = 2
port = "p.a"
phase = 1

[[line]]
id = "b"
line = "b N --late"
group = "prompts"
builders = []
driver = []
prompts = ["src/c.ts:3"]
count = 1
port = "p.b"
phase = 4
refused = 64
"#;

#[test]
fn the_subset_file_holds_every_rule() {
    assert_eq!(problems(&subset_file()), Vec::<String>::new());
}

#[test]
fn the_subset_file_has_served_and_deferred_rows_in_every_group() {
    let subset: Subset = toml::from_str(&subset_file()).expect("reads");
    for group in GROUPS {
        assert!(
            subset.line.iter().any(|r| r.group == group),
            "no row in {group}"
        );
    }
    assert!(subset.line.iter().any(|r| r.phase == 1));
    assert!(subset.line.iter().any(|r| r.phase == 4));
}

#[test]
fn a_good_document_has_no_problems() {
    assert_eq!(problems(GOOD), Vec::<String>::new());
}

#[test]
fn each_broken_rule_is_named() {
    let cases = [
        (
            GOOD.replace("line = \"b N --late\"", "line = \"a N\""),
            "a second row with the line",
        ),
        (
            GOOD.replace("id = \"b\"", "id = \"a\""),
            "a second row with this id",
        ),
        (
            GOOD.replace("phase = 4", "phase = 2"),
            "phase 2 is neither 1 nor 4",
        ),
        (
            GOOD.replace("refused = 64", "refused = 1"),
            "phase 4 is refused with 64",
        ),
        (
            GOOD.replace("refused = 64", ""),
            "phase 4 is refused with 64",
        ),
        (
            GOOD.replace("phase = 1", "phase = 1\nrefused = 64"),
            "phase 1 is served",
        ),
        (
            GOOD.replace("group = \"builders\"", "group = \"people\""),
            "is none of",
        ),
        (
            GOOD.replace("group = \"builders\"", "group = \"driver\""),
            "not the first group",
        ),
        (
            GOOD.replace("count = 2", "count = 3"),
            "count 3 but 2 places",
        ),
        (GOOD.replace("src/a.ts:1", "src/a.ts"), "is not path:line"),
        (GOOD.replace("src/a.ts:1", "src/b.ts:2"), "twice"),
        (
            GOOD.replace("port = \"p.a\"", "port = \" \""),
            "port is empty",
        ),
        (GOOD.replace("port = \"p.a\"\n", ""), "unreadable"),
        (
            GOOD.replace("phase = 1", "phase = 1\nsource = \"x\""),
            "unreadable",
        ),
    ];
    for (text, want) in cases {
        let got = problems(&text);
        assert!(
            got.iter().any(|p| p.contains(want)),
            "want {want:?}, got {got:?}"
        );
    }
}
