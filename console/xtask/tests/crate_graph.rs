//! The workspace's crate graph (R8) against its one written owner, the
//! "Crate graph" table of docs/architecture.md. The table is held to
//! `cargo metadata`, so it cannot go stale, and the graph is held to the
//! direction R8 asks for: an edge points inward only.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// The layers of the graph, inner to outer (the T6 cut, section 7, for the
/// crates there are today). A normal edge points to an earlier layer.
// TODO(T6 step 3): tehas-sandbox, above tehas-core; step 4: tehas-decide,
// above tehas-core; step 5: tehas-host, below tehas-sandbox; step 7:
// tehas-testkit, a dev edge of every crate.
const LAYERS: &[&[&str]] = &[
    &["tehas-ports"],
    &["tehas-plugin-manifest", "tehas-adapter-api"],
    &["tehas-core"],
    &["tehas-plugin-host"],
    &["attach", "tehas-forge-supervise", "tehas-plugin-api"],
    &[
        "store",
        "analytics",
        "tehas-front",
        "tehas-operator",
        "tehas-forge",
    ],
    &["tehas-mcp", "tehas-dispatch", "tehas-cycle"],
    &["tehas-ops"],
    &["tehas-plugin"],
    &["tehas-adapter", "tehas-plugin-gate", "console"],
    // The repository's own tools, which nothing that ships depends on.
    &["tehas-lean"],
    &["tehas-xtask"],
];

/// The pure crates, and the only outside crates they may use.
// TODO(T6 step 3): tehas-core joins (its one libc use, the reader of a
// plugin's /out, is gone); step 4: tehas-decide joins.
const PURE: &[&str] = &["tehas-ports", "tehas-plugin-manifest"];
const PURE_MAY_USE: &[&str] = &["serde", "serde_json", "regex", "sha2"];

const HEADER: &str = "| Crate | Depends on | Its tests also use |\n| --- | --- | --- |";
const NOTHING: &str = "nothing of the workspace";

#[derive(Default, PartialEq, Debug)]
struct Edges {
    normal: BTreeSet<String>,
    dev: BTreeSet<String>,
}

struct Crate {
    edges: Edges,
    outside: BTreeSet<String>,
    /// The features of tehas-core that it turns on, its tests' too.
    of_core: BTreeSet<String>,
}

fn console() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The workspace's crates from `cargo metadata`, with their edges to each
/// other and the outside crates of their normal edges.
fn workspace() -> &'static BTreeMap<String, Crate> {
    static CRATES: OnceLock<BTreeMap<String, Crate>> = OnceLock::new();
    CRATES.get_or_init(metadata)
}

fn metadata() -> BTreeMap<String, Crate> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--offline",
        ])
        .arg("--manifest-path")
        .arg(console().join("Cargo.toml"))
        .output()
        .expect("cargo metadata runs");
    assert!(
        out.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: serde_json::Value = serde_json::from_slice(&out.stdout).expect("metadata is JSON");
    let packages = meta["packages"].as_array().expect("metadata has packages");
    let names: BTreeSet<String> = packages
        .iter()
        .map(|p| {
            p["name"]
                .as_str()
                .expect("a package has a name")
                .to_string()
        })
        .collect();
    let mut crates = BTreeMap::new();
    for p in packages {
        let mut krate = Crate {
            edges: Edges::default(),
            outside: BTreeSet::new(),
            of_core: BTreeSet::new(),
        };
        for d in p["dependencies"].as_array().into_iter().flatten() {
            let name = d["name"].as_str().expect("a dependency has a name");
            if name == "tehas-core" {
                let on = d["features"].as_array().into_iter().flatten();
                krate
                    .of_core
                    .extend(on.filter_map(|f| f.as_str()).map(String::from));
            }
            // A build edge counts as normal: it runs the crate's code too.
            let dev = d["kind"].as_str() == Some("dev");
            match (names.contains(name), dev) {
                (true, true) => krate.edges.dev.insert(name.into()),
                (true, false) => krate.edges.normal.insert(name.into()),
                (false, false) => krate.outside.insert(name.into()),
                (false, true) => false,
            };
        }
        crates.insert(p["name"].as_str().unwrap().to_string(), krate);
    }
    crates
}

fn cell(names: &BTreeSet<String>, empty: &str) -> String {
    if names.is_empty() {
        return empty.into();
    }
    names.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// The table as it should be: one row per crate, inner layers first.
fn table(crates: &BTreeMap<String, Crate>) -> String {
    let mut rows = vec![HEADER.to_string()];
    let mut order: Vec<&String> = crates.keys().collect();
    order.sort_by_key(|n| (layer(n), n.as_str()));
    for name in order {
        let e = &crates[name].edges;
        let dev = cell(&e.dev, "");
        let dev = if dev.is_empty() {
            " |".into()
        } else {
            format!(" {dev} |")
        };
        rows.push(format!("| {name} | {} |{dev}", cell(&e.normal, NOTHING)));
    }
    rows.join("\n")
}

fn names(cell: &str) -> BTreeSet<String> {
    let cell = cell.trim();
    if cell.is_empty() || cell == NOTHING {
        return BTreeSet::new();
    }
    cell.split(',').map(|n| n.trim().to_string()).collect()
}

/// The rows of docs/architecture.md's "Crate graph" table.
fn written() -> BTreeMap<String, Edges> {
    let page = fs::read_to_string(console().join("../docs/architecture.md")).unwrap();
    let section = page
        .split("\n## Crate graph\n")
        .nth(1)
        .expect("docs/architecture.md has no section \"Crate graph\"");
    let section = section.split("\n## ").next().unwrap_or("");
    let mut rows = BTreeMap::new();
    let lines: Vec<&str> = section.lines().filter(|l| l.starts_with('|')).collect();
    assert_eq!(
        lines.iter().take(2).copied().collect::<Vec<_>>().join("\n"),
        HEADER,
        "the table starts with its header row and separator"
    );
    for line in &lines[2..] {
        let cells: Vec<&str> = line.split('|').collect();
        assert_eq!(cells.len(), 5, "a row of three cells: {line}");
        let edges = Edges {
            normal: names(cells[2]),
            dev: names(cells[3]),
        };
        let crate_name = cells[1].trim().to_string();
        assert!(
            rows.insert(crate_name.clone(), edges).is_none(),
            "the table has {crate_name} twice"
        );
    }
    rows
}

fn layer(name: &str) -> usize {
    LAYERS
        .iter()
        .position(|l| l.contains(&name))
        .unwrap_or_else(|| panic!("{name} is in no layer of LAYERS"))
}

#[test]
fn the_architecture_page_holds_the_crate_graph() {
    let crates = workspace();
    let actual: BTreeMap<&String, &Edges> = crates.iter().map(|(n, c)| (n, &c.edges)).collect();
    let page = written();
    let page: BTreeMap<&String, &Edges> = page.iter().collect();
    assert!(
        actual == page,
        "docs/architecture.md's \"Crate graph\" table differs from cargo metadata. \
         The table as it should be:\n\n{}\n",
        table(crates)
    );
}

#[test]
fn every_crate_is_in_one_layer_and_every_layer_names_a_crate() {
    let crates = workspace();
    let listed: Vec<&str> = LAYERS.iter().flat_map(|l| l.iter().copied()).collect();
    let unique: BTreeSet<&str> = listed.iter().copied().collect();
    assert_eq!(listed.len(), unique.len(), "a crate is in two layers");
    for name in crates.keys() {
        layer(name);
    }
    for name in unique {
        assert!(
            crates.contains_key(name),
            "LAYERS names {name}, not a crate"
        );
    }
}

#[test]
fn a_normal_edge_points_inward() {
    for (name, krate) in workspace() {
        for to in &krate.edges.normal {
            assert!(
                layer(to) < layer(name),
                "{name} -> {to} points outward or across its layer (R8)"
            );
        }
    }
}

#[test]
fn a_pure_crate_uses_only_the_allowed_outside_crates() {
    let crates = workspace();
    for name in PURE {
        for dep in &crates[*name].outside {
            assert!(
                PURE_MAY_USE.contains(&dep.as_str()),
                "{name} is pure and uses {dep}, not one of {PURE_MAY_USE:?} (R3, R8)"
            );
        }
    }
}

/// The crates that ask core for its `parsers`: the readers of a plugin's page,
/// sheets and code, with oxc, html5ever and cssparser. Each of these uses
/// `plugin::dist`, `plugin::page` or the reader apart, `plugin::apart`;
/// plugin-api does in its tests alone. The list may only get shorter.
const PARSERS: &[&str] = &[
    "console",
    "tehas-adapter",
    "tehas-dispatch",
    "tehas-operator",
    "tehas-ops",
    "tehas-plugin",
    "tehas-plugin-api",
    "tehas-xtask",
];

#[test]
fn only_the_crates_that_read_a_plugins_dist_ask_for_the_parsers() {
    let crates = workspace();
    let of = |feature: &str| -> Vec<&str> {
        let asks = crates.iter().filter(|(_, c)| c.of_core.contains(feature));
        asks.map(|(name, _)| name.as_str()).collect()
    };
    assert_eq!(of("parsers"), PARSERS);
    assert_eq!(of("mask"), [""; 0], "the feature is gone");
}

/// The store, whose state belongs to the dispatcher and the console:
/// the adapter host is none of their callers.
const STORE: &str = "store";

#[test]
fn the_adapter_host_reads_no_state_store() {
    let krate = &workspace()["tehas-adapter"];
    assert!(
        !krate.edges.normal.contains(STORE) && !krate.edges.dev.contains(STORE),
        "tehas-adapter depends on {STORE}: the adapter host asks the state \
         store nothing, its own settings and the unit's words are all it reads (R2, R8)"
    );
}
