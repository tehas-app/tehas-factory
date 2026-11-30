//! The contract of the --json objects of tehas, as files: each schema in
//! api/ and the samples beside it. One row of `SURFACES` is one object whose
//! samples test/json_contract_test.sh holds to what its command prints; here
//! its schema is held to the rules of the table and its samples to the
//! schema. `PINNED` names the objects whose samples their own command's test
//! holds to what it prints. Moved from test/json_contract_test.sh.
//!
//! A `check` row bends api/<surface>.sample.json one way (the first sample
//! where there is none), and the schema check must report it with its line.
//! A `bound` row gives one field the least value the schema lets through and
//! one step past it, each a value the command prints or refuses, so a bound
//! the schema states is a bound the check keeps.

mod common;

use common::*;
use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A row that bends a sample: the jq that bends it, what the check must
/// print, and the sample it bends when not the surface's own.
struct Check {
    jq: &'static str,
    line: &'static str,
    from: Option<&'static str>,
}

/// A bound of the schema: the field, the jq of the least value it lets
/// through, the jq of one step past it, and the words the check answers.
struct Bound {
    field: &'static str,
    ok: &'static str,
    bad: &'static str,
    word: &'static str,
}

struct Surface {
    name: &'static str,
    samples: &'static [&'static str],
    /// The surface whose schema owns the `limit` object this one carries.
    owner: Option<&'static str>,
    required: &'static str,
    checks: &'static [Check],
    bounds: &'static [Bound],
}

const fn c(jq: &'static str, line: &'static str) -> Check {
    Check {
        jq,
        line,
        from: None,
    }
}

const fn b(field: &'static str, ok: &'static str, bad: &'static str, word: &'static str) -> Bound {
    Bound {
        field,
        ok,
        bad,
        word,
    }
}

/// 200 characters, the longest reason console/core/src/limit.rs keeps, as
/// a jq string.
macro_rules! reason_200 {
    () => {
        r#""01234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789""#
    };
}

/// 201 characters.
macro_rules! reason_201 {
    () => {
        r#""012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567891""#
    };
}

const SURFACES: &[Surface] = &[
    Surface {
        name: "order",
        samples: &["sample", "expired", "empty", "unreadable", "starts"],
        owner: None,
        required: r#"["api","state"]"#,
        checks: &[
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".: state is missing",
            ),
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".only: string, not boolean",
            ),
        ],
        bounds: &[
            b("issues[0]", ".issues[0] = 1", ".issues[0] = 0", "under 1"),
            b(
                "reason",
                concat!(".reason = ", reason_200!()),
                concat!(".reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    Surface {
        name: "limit",
        samples: &["sample", "expired", "empty", "unreadable"],
        owner: None,
        required: r#"["api","state"]"#,
        checks: &[
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".: state is missing",
            ),
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".cycles: string, not integer",
            ),
        ],
        // console/core/src/limit.rs reads a second of 60 and refuses 61.
        bounds: &[
            b("cycles", ".cycles = 0", ".cycles = -1", "under 0"),
            b(
                "until",
                r#".until = "2026-10-17T15:00:60Z""#,
                r#".until = "2026-10-17T15:00:61Z""#,
                "does not match",
            ),
            b(
                "reason",
                concat!(".reason = ", reason_200!()),
                concat!(".reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    Surface {
        name: "drain",
        samples: &["sample", "running"],
        owner: Some("limit"),
        required: r#"["api","drained","running","limit"]"#,
        checks: &[
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".: drained is missing",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".running: string, not array",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".limit: state is missing",
            ),
        ],
        bounds: &[
            b(
                "drained",
                ".drained = false",
                r#".drained = "true""#,
                "string, not boolean",
            ),
            b(
                "running",
                ".running = [0]",
                ".running = [1.5]",
                "number, not integer",
            ),
            b(
                "limit.cycles",
                ".limit.cycles = 0",
                ".limit.cycles = -1",
                "-1 is under 0",
            ),
            b(
                "limit.plan",
                ".limit.plan = true",
                r#".limit.plan = "on""#,
                "string, not boolean",
            ),
            b(
                "limit.until",
                r#".limit.until = "2026-10-17T15:00:60Z""#,
                r#".limit.until = "2026-10-17T15:00:61Z""#,
                r#""2026-10-17T15:00:61Z" does not match"#,
            ),
            b(
                "limit.reason",
                concat!(".limit.reason = ", reason_200!()),
                concat!(".limit.reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    // One object for `tehas freeze` and `tehas thaw`, with no state.
    Surface {
        name: "freeze",
        samples: &["idle", "asked", "frozen", "thaw"],
        owner: None,
        required: r#"["api","issue","running","asked","frozen"]"#,
        checks: &[
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".: asked is missing",
            ),
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".running: string, not boolean",
            ),
        ],
        // 1 is the least issue console/ops/src/stop.rs reads.
        bounds: &[b("issue", ".issue = 1", ".issue = 0", "under 1")],
    },
    // runs[0] of the sample is a cycle's end, runs[3] a planning turn's.
    Surface {
        name: "history",
        samples: &["sample", "empty"],
        owner: None,
        required: r#"["api","runs","next"]"#,
        checks: &[
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".: next is missing",
            ),
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".runs: string, not array",
            ),
            c(
                "del(.next) | del(.runs[3].outcome)",
                ".runs[3]: outcome is missing",
            ),
            c(
                "del(.next) | .runs[3].zz = 1",
                ".runs[3].zz: not in the schema",
            ),
            c(
                "del(.next) | .runs[0].progress = {}",
                ".runs[0].progress: fewer than 1 properties",
            ),
            c(
                r#"del(.next) | .runs[3].kind = "cycle""#,
                r#".runs[3].kind: "cycle" is not one of ["work","plan"]"#,
            ),
        ],
        // The widest cursor console/src/history.rs prints and one it refuses
        // for --after; a heartbeat's step and round, which
        // console/store/src/live.rs keeps from 1 to 1000; a run of parks
        // counted from 1; an empty park reason, which the store keeps as none
        // (console/store/src/cycle.rs).
        bounds: &[
            b(
                "runs[0].issue",
                ".runs[0].issue = 1",
                ".runs[0].issue = 0",
                "under 1",
            ),
            b(
                "runs[0].status",
                ".runs[0].status = 255",
                ".runs[0].status = 256",
                "over 255",
            ),
            b(
                "runs[0].cursor",
                r#".runs[0].cursor = "9999999999-999999999-999999999999999""#,
                r#".runs[0].cursor = "12345678901-12-1""#,
                "does not match",
            ),
            b(
                "runs[0].progress.stepNumber",
                ".runs[0].progress.stepNumber = 1000",
                ".runs[0].progress.stepNumber = 1001",
                "over 1000",
            ),
            b(
                "runs[0].repeat",
                ".runs[0].repeat = 1",
                ".runs[0].repeat = 0",
                "under 1",
            ),
            b(
                "runs[3].progress.round",
                ".runs[3].progress.round = 1",
                ".runs[3].progress.round = 0",
                "under 1",
            ),
            b(
                "runs[3].parkReason",
                r#".runs[3].parkReason = "merge""#,
                r#".runs[3].parkReason = """#,
                "shorter than 1",
            ),
            b(
                "runs[3].filed[0]",
                ".runs[3].filed = []",
                ".runs[3].filed = [1]",
                "integer, not string",
            ),
        ],
    },
    // `full` is printed only with --full, so its rows bend the full sample.
    Surface {
        name: "disk",
        samples: &["sample", "full"],
        owner: None,
        required: r#"["api","time","filesystems"]"#,
        checks: &[
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".: time is missing",
            ),
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".filesystems: string, not array",
            ),
            Check {
                jq: r#"del(.full) | .zz = 1 | .full = "1""#,
                line: ".zz: not in the schema",
                from: Some("full"),
            },
            Check {
                jq: r#"del(.full) | .zz = 1 | .full = "1""#,
                line: ".full: string, not object",
                from: Some("full"),
            },
        ],
        // console/ops/src/disk.rs: stopped_containers counts from 0, a cut is
        // one of the walk's words, bytes is a count or null, docker_df keeps
        // 12 lines, COMMAND_MAX is 200 and file_systems lists paths as text.
        bounds: &[
            b(
                "full.stoppedContainers",
                ".full.stoppedContainers = 0",
                ".full.stoppedContainers = -1",
                "under 0",
            ),
            b(
                "full.places[0].cut",
                r#".full.places[0].cut = "time""#,
                r#".full.places[0].cut = "forever""#,
                "is not one of",
            ),
            b(
                "full.places[0].bytes",
                ".full.places[0].bytes = 0",
                r#".full.places[0].bytes = "many""#,
                "string, not integer or null",
            ),
            b(
                "full.docker.lines",
                r#".full.docker.lines = ["a"]"#,
                r#".full.docker.lines = ["a"] + [range(12) | "b"]"#,
                "more than 12 items",
            ),
            b(
                "full.containers[0].image",
                r#".full.containers[0].image = "a""#,
                r#".full.containers[0].image = "a" * 201"#,
                "longer than 200",
            ),
            b(
                "filesystems[0].paths[0]",
                r#".filesystems[0].paths = ["/home/boss/tehas"]"#,
                ".filesystems[0].paths = [1]",
                "integer, not string",
            ),
        ],
    },
    Surface {
        name: "start",
        samples: &["sample", "cleared", "none"],
        owner: None,
        required: r#"["api","issue","approval","cleared"]"#,
        checks: &[
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".: cleared is missing",
            ),
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".issue: string, not integer",
            ),
            c(".approval.zz = 1", ".approval.zz: not in the schema"),
        ],
        bounds: &[
            b("issue", ".issue = 1", ".issue = 0", "under 1"),
            b(
                "approval.bodySha256",
                r#".approval.bodySha256 = ("a" * 64)"#,
                r#".approval.bodySha256 = ("A" * 64)"#,
                "does not match",
            ),
        ],
    },
    Surface {
        name: "state-check",
        samples: &["sample"],
        owner: None,
        required: r#"["api","verb","ok","schema","integrity","rows"]"#,
        checks: &[
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".: rows is missing",
            ),
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".schema: string, not integer",
            ),
        ],
        bounds: &[
            b("schema", ".schema = 1", ".schema = 0", "under 1"),
            b(
                "rows",
                r#".rows = {"cycles": 0}"#,
                ".rows = {}",
                "fewer than 1 properties",
            ),
        ],
    },
    Surface {
        name: "export",
        samples: &["sample", "empty"],
        owner: None,
        required: r#"["api","version","runs","next","to"]"#,
        checks: &[
            c(r#"del(.to) | .zz = 1 | .version = 2"#, ".: to is missing"),
            c(
                r#"del(.to) | .zz = 1 | .version = 2"#,
                ".zz: not in the schema",
            ),
            c(r#"del(.to) | .zz = 1 | .version = 2"#, ".version: 2, not 1"),
        ],
        bounds: &[b("to", r#".to = "/a""#, r#".to = "a""#, "does not match")],
    },
];

/// The objects whose samples their own command's test holds to what it
/// prints, and that test. `open` is a file the docs server serves, whose
/// schema is left open; `own` an object whose own test walks its fields.
const PINNED: &[(&str, &str, &str)] = &[
    ("status", "console/tests/status_contract.rs", "own"),
    ("refresh", "test/refresh_test.sh", ""),
    ("analytics-copy", "console/analytics/tests/command.rs", ""),
    ("state-copy", "console/tests/state.rs", ""),
    ("state-load", "console/tests/state.rs", ""),
    ("disk-cycles", "console/tests/disk.rs", "own"),
    ("host-messages", "console/tests/host_message.rs", ""),
    ("wake", "console/src/wake.rs", ""),
    ("blockers", "console/src/blockers.rs", ""),
    ("settings-rules", "test/settings_rules_test.sh", "own"),
    ("host-bridge", "console/tests/host_bridge.rs", "open"),
    ("answer", "console/tests/answer.rs", ""),
    ("question", "console/tests/answer.rs", ""),
    ("questions", "console/tests/answer.rs", ""),
];

/// Held by Rust tests of their own: console/tests/api.rs holds
/// api.schema.json; console/core/src/plugin/, console/ops/src/plugin.rs and
/// console/tests/events_contract.rs the plugins and the events.
const ELSEWHERE: &[&str] = &[
    "api",
    "plugin",
    "plugin-manifest",
    "plugin-context",
    "plugin-review",
    "plugin-skills",
    "plugin-verdict",
    "event",
    "gate-answer",
];

/// The keywords test/schema.jq knows.
const KEYWORDS: &[&str] = &[
    "$schema",
    "$id",
    "title",
    "description",
    "type",
    "const",
    "enum",
    "required",
    "additionalProperties",
    "properties",
    "items",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
    "pattern",
    "maxItems",
    "minProperties",
    "format",
];

fn api(name: &str) -> PathBuf {
    root().join("api").join(name)
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn schema_text(surface: &str) -> String {
    read(&api(&format!("{surface}.schema.json")))
}

fn sample_text(surface: &str, name: &str) -> String {
    read(&api(&format!("{surface}.{name}.json")))
}

/// The sample a row bends: api/<surface>.sample.json, or the first sample.
fn bent_sample(s: &Surface, from: Option<&str>) -> String {
    let name = from.unwrap_or(if api(&format!("{}.sample.json", s.name)).is_file() {
        "sample"
    } else {
        s.samples[0]
    });
    sample_text(s.name, name)
}

/// jq -c `filter` of `input`; a panic when jq refuses it.
#[track_caller]
fn bend(filter: &str, input: &str) -> String {
    let mut child = Command::new("jq")
        .args(["-c", filter])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "no jq: {filter}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

/// The string field `key` of the JSON `text`, "" when there is none.
fn text_of(text: &str, key: &str) -> String {
    let doc: serde_json::Value = serde_json::from_str(text).unwrap();
    doc[key].as_str().unwrap_or("").to_string()
}

/// Every field the schema names, as a dotted path: `limit.cycles`. A field
/// whose value is an array is walked through its `items`.
fn schema_paths(schema: &str) -> BTreeSet<String> {
    let doc: serde_json::Value = serde_json::from_str(schema).unwrap();
    let mut out = BTreeSet::new();
    let mut todo = vec![(String::new(), &doc)];
    while let Some((prefix, s)) = todo.pop() {
        for (k, v) in s["properties"].as_object().into_iter().flatten() {
            let path = format!("{prefix}{k}");
            out.insert(path.clone());
            let inner = if v.get("items").is_some_and(|i| !i.is_null()) {
                &v["items"]
            } else {
                v
            };
            todo.push((format!("{path}."), inner));
        }
    }
    out
}

/// The fields a value holds, as the same dotted paths: the elements of an
/// array give their fields once, as a schema names them.
fn held_paths(text: &str) -> BTreeSet<String> {
    let doc: serde_json::Value =
        serde_json::from_str(text).unwrap_or_else(|e| panic!("no object ({e}): {text}"));
    let mut out = BTreeSet::new();
    let mut todo = vec![(String::new(), &doc)];
    while let Some((path, v)) = todo.pop() {
        if !path.is_empty() {
            out.insert(path.clone());
        }
        if let Some(m) = v.as_object() {
            for (k, x) in m {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                todo.push((p, x));
            }
        } else if let Some(a) = v.as_array() {
            todo.extend(a.iter().map(|x| (path.clone(), x)));
        }
    }
    out
}

/// The keys of every object of the schema that holds a field of its own and
/// that test/schema.jq does not know.
fn unknown_keywords(schema: &str) -> Vec<String> {
    let doc: serde_json::Value = serde_json::from_str(schema).unwrap();
    let mut out = vec![];
    let mut todo = vec![&doc];
    while let Some(v) = todo.pop() {
        if let Some(m) = v.as_object() {
            if ["properties", "const", "enum", "type"]
                .iter()
                .any(|k| m.contains_key(*k))
            {
                out.extend(
                    m.keys()
                        .filter(|k| !KEYWORDS.contains(&k.as_str()))
                        .cloned(),
                );
            }
            todo.extend(m.values());
        } else if let Some(a) = v.as_array() {
            todo.extend(a);
        }
    }
    out
}

/// The paths of `want` that `have` lacks, one per line.
fn lacking(want: &BTreeSet<String>, have: &BTreeSet<String>) -> String {
    want.difference(have)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

/// The paths of the manual's table rows that `text` lacks.
fn unnamed(paths: &BTreeSet<String>, manual: &str) -> String {
    paths
        .iter()
        .filter(|p| !manual.contains(&format!("| `{p}` |")))
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn each_surface_schema_is_2020_12_closed_and_names_its_tests() {
    for s in SURFACES {
        let schema = schema_text(s.name);
        let doc: serde_json::Value = serde_json::from_str(&schema).unwrap();
        let table: serde_json::Value = serde_json::from_str(s.required).unwrap();
        assert_eq!(doc["required"], table, "the required of {}", s.name);
        assert_eq!(
            doc["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{}",
            s.name
        );
        assert_eq!(
            doc["$id"],
            format!(
                "https://github.com/tehas-app/tehas-factory/api/{}.schema.json",
                s.name
            ),
        );
        assert_eq!(doc["additionalProperties"], false, "{}", s.name);
        assert_eq!(
            unknown_keywords(&schema),
            Vec::<String>::new(),
            "{}",
            s.name
        );
        let description = text_of(&schema, "description");
        has(&description, "test/json_contract_test.sh");
        has(&description, "console/tests/json_contract.rs");
    }
}

#[test]
fn each_sample_of_a_surface_fits_its_schema() {
    for s in SURFACES {
        for name in s.samples {
            let errors = schema_errors(s.name, &sample_text(s.name, name));
            assert_eq!(errors, "", "api/{}.{name}.json", s.name);
        }
    }
}

/// A field of `required` may be left out of no reading, so each sample is
/// asked on its own.
#[test]
fn each_sample_of_a_surface_holds_every_field_its_schema_requires() {
    let mut missing = vec![];
    for s in SURFACES {
        let doc: serde_json::Value = serde_json::from_str(&schema_text(s.name)).unwrap();
        for name in s.samples {
            let held = held_paths(&sample_text(s.name, name));
            for path in doc["required"].as_array().unwrap() {
                let path = path.as_str().unwrap();
                assert!(
                    !path.is_empty(),
                    "the required of {} names an empty field",
                    s.name
                );
                if !held.contains(path) {
                    missing.push(format!("{}.{name}:{path}", s.name));
                }
            }
        }
    }
    assert_eq!(missing, Vec::<String>::new());
}

/// The fields of a `limit` a surface carries are asked of the samples of the
/// surface that owns it; and no drain holds an `until`, since its limit
/// lasts until it is cleared (host/docs/api.md).
#[test]
fn the_samples_of_a_surface_between_them_hold_every_field_of_its_schema() {
    for s in SURFACES {
        let paths = schema_paths(&schema_text(s.name));
        assert!(!paths.is_empty(), "the schema of {} names no field", s.name);
        let held: BTreeSet<String> = s
            .samples
            .iter()
            .flat_map(|n| held_paths(&sample_text(s.name, n)))
            .collect();
        assert!(!held.is_empty(), "no sample of {} holds a field", s.name);
        let wanted: BTreeSet<String> = paths
            .into_iter()
            .filter(|p| s.owner.is_none() || !p.starts_with("limit."))
            .filter(|p| p != "limit.until")
            .collect();
        assert_eq!(lacking(&wanted, &held), "", "{}", s.name);
    }
}

#[test]
fn the_manual_names_every_field_of_each_surface_schema() {
    let manual = read(&root().join("host/docs/api.md"));
    for s in SURFACES {
        let paths = schema_paths(&schema_text(s.name));
        assert_eq!(unnamed(&paths, &manual), "", "{}", s.name);
    }
}

/// The three files of the cycle are the whole of what freeze and thaw read.
#[test]
fn the_manual_says_where_the_fields_of_freeze_are_read_from() {
    has(
        &read(&root().join("host/docs/api.md")),
        "The three files of the cycle named under",
    );
}

#[test]
fn the_check_finds_a_field_missing_one_of_the_wrong_type_and_one_it_does_not_know() {
    for s in SURFACES {
        for row in s.checks {
            let bent = bend(row.jq, &bent_sample(s, row.from));
            has(&schema_errors(s.name, &bent), row.line);
        }
    }
}

/// api/ has no $ref, so a surface that carries the limit restates it: the
/// whole of it, less the `api` its owner prints at the top level
/// (console/ops/src/holds.rs, drain_report).
#[test]
fn the_limit_a_surface_carries_is_the_schema_of_its_owner_less_api() {
    let mut seen = 0;
    for s in SURFACES {
        let Some(owner) = s.owner else { continue };
        seen += 1;
        let mut doc: serde_json::Value = serde_json::from_str(&schema_text(s.name)).unwrap();
        let mut own: serde_json::Value = serde_json::from_str(&schema_text(owner)).unwrap();
        let carried = doc["properties"]["limit"]["properties"]
            .as_object_mut()
            .unwrap();
        carried.remove("api");
        let owned = own["properties"].as_object_mut().unwrap();
        owned.remove("api");
        assert_eq!(carried, owned, "the limit of {}", s.name);
        assert_eq!(
            doc["properties"]["limit"]["required"],
            serde_json::json!(["state"]),
            "{}",
            s.name
        );
    }
    assert_eq!(seen, 1);
}

/// The check reports a bound at the path it walked, with the element of
/// each array it went through: the drain's `running` at `.running[0]`.
#[test]
fn the_check_keeps_the_bounds_of_each_surface_schema() {
    for s in SURFACES {
        for row in s.bounds {
            let from = row.field.starts_with("full.").then_some("full");
            let sample = bent_sample(s, from);
            let at = match row.field {
                "running" => "running[0]",
                f => f,
            };
            assert_eq!(
                schema_errors(s.name, &bend(&format!(". | {}", row.ok), &sample)),
                "",
                "{} at the bound of {}",
                s.name,
                row.field
            );
            let lines = schema_errors(s.name, &bend(&format!(". | {}", row.bad), &sample));
            has(&lines, &format!(".{at}:"));
            has(&lines, row.word);
        }
    }
}

#[test]
fn every_schema_in_api_is_a_surface_of_the_table_or_pinned_by_its_own_test() {
    let known: BTreeSet<&str> = SURFACES
        .iter()
        .map(|s| s.name)
        .chain(PINNED.iter().map(|p| p.0))
        .chain(ELSEWHERE.iter().copied())
        .collect();
    let mut stray = vec![];
    for e in fs::read_dir(root().join("api")).unwrap() {
        let file = e.unwrap().file_name().to_string_lossy().into_owned();
        let Some(name) = file.strip_suffix(".schema.json") else {
            continue;
        };
        if !name.starts_with("event-") && !known.contains(name) {
            stray.push(format!("api/{file} is held by no test"));
        }
    }
    assert_eq!(stray, Vec::<String>::new());
}

/// The samples of a pinned surface: api/<surface>.*.json and
/// api/<surface>.json, without the schema.
fn pinned_samples(surface: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let f = p.file_name().unwrap().to_string_lossy();
            f.starts_with(&format!("{surface}."))
                && f.ends_with(".json")
                && f != format!("{surface}.schema.json")
        })
        .collect();
    out.sort();
    out
}

#[test]
fn each_pinned_schema_is_2020_12_names_its_test_and_its_test_reads_it() {
    for (surface, owner, how) in PINNED {
        let schema = schema_text(surface);
        let doc: serde_json::Value = serde_json::from_str(&schema).unwrap();
        assert_eq!(
            doc["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{surface}"
        );
        assert_eq!(
            doc["$id"],
            format!("https://github.com/tehas-app/tehas-factory/api/{surface}.schema.json"),
        );
        has(&text_of(&schema, "description"), owner);
        has(&read(&root().join(owner)), &format!("api/{surface}."));
        if *how != "open" {
            assert_eq!(doc["additionalProperties"], false, "{surface}");
        }
    }
}

#[test]
fn the_samples_of_each_pinned_schema_fit_it() {
    for (surface, _, _) in PINNED {
        let samples = pinned_samples(surface);
        assert!(!samples.is_empty(), "api/ holds no sample of {surface}");
        for file in samples {
            let errors = schema_errors(surface, &read(&file));
            assert_eq!(errors, "", "{}", file.display());
        }
    }
}

/// A pinned object whose own test walks its fields, or a file left open, is
/// not walked here.
#[test]
fn the_samples_of_each_pinned_schema_between_them_hold_every_field_and_the_manual_names_it() {
    let mut manual = String::new();
    let mut pages: Vec<PathBuf> = fs::read_dir(root().join("host/docs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    pages.sort();
    for p in pages {
        manual.push_str(&read(&p));
    }
    for (surface, _, how) in PINNED {
        if !how.is_empty() {
            continue;
        }
        let paths = schema_paths(&schema_text(surface));
        let held: BTreeSet<String> = pinned_samples(surface)
            .iter()
            .flat_map(|f| held_paths(&read(f)))
            .collect();
        assert_eq!(lacking(&paths, &held), "", "{surface}");
        assert_eq!(unnamed(&paths, &manual), "", "{surface}");
    }
}

#[test]
fn the_runs_of_an_export_are_the_runs_of_history() {
    let export: serde_json::Value = serde_json::from_str(&schema_text("export")).unwrap();
    let history: serde_json::Value = serde_json::from_str(&schema_text("history")).unwrap();
    assert_eq!(export["properties"]["runs"], history["properties"]["runs"]);
    assert_eq!(
        json_at(&sample_text("export", "sample"), "/runs"),
        json_at(&sample_text("history", "sample"), "/runs")
    );
}

#[test]
fn tehas_top_json_is_not_public_no_schema_and_the_manual_says_so() {
    let tops = fs::read_dir(root().join("api"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("top")
        })
        .count();
    assert_eq!(tops, 0);
    let docs = root().join("host/docs");
    has(&read(&docs.join("api.md")), "`tehas top --json` is not:");
    has(
        &read(&docs.join("tools-status.md")),
        "The snapshot is not public",
    );
    has(
        &read(&docs.join("contract.md")),
        "`tehas top --json`, a snapshot for the screen",
    );
}
