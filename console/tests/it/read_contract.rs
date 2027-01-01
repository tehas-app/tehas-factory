//! The contract of the read interface as files: api/openapi.yaml and the
//! schemas api/read-*.schema.json. What the server has of them
//! (`mcp::read`) is held to the document here, and the document to it.
//!
//! Each route gives the facts of one MCP tool, so the schema of its answer has
//! the fields of that tool, but for the differences that the specification
//! names (docs/specs/2026-12-24-read-interface.md, "The answers"). Those are
//! written once more here, in [`ROUTES`]. A sample beside a schema fits it.

use crate::common;
use crate::openapi;

use common::{root, schema_errors};
use mcp::read::refusal::{Refusal, Source};
use mcp::read::routes::{Parameter, Route as Served};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use tehas_core::features::{Stage, FEATURES};
use tehas_core::read_keys::Right;
use tehas_ports::events::FaultClass;

/// A route by the schema of its answer: the right it needs, the tool with the
/// same facts, the tool's fields that the answer has not, and the field at the
/// top that it calls by another name. Its address is in api/surface-2.4.txt,
/// which console/tests/it/surface.rs holds to the document.
struct Route {
    answer: &'static str,
    right: &'static str,
    tool: &'static str,
    less: &'static [&'static str],
    renamed: Option<(&'static str, &'static str)>,
    /// Whether that field has the tool's name too, until 3.0.
    both: bool,
}

const fn same(answer: &'static str, right: &'static str, tool: &'static str) -> Route {
    Route {
        answer,
        right,
        tool,
        less: &[],
        renamed: None,
        both: false,
    }
}

const ROUTES: &[Route] = &[
    same("read-status", "status", "factory_status"),
    same("read-issues", "status", "factory_issues"),
    same("read-endings", "status", "factory_endings"),
    same("read-events", "events", "factory_events"),
    same("read-decisions", "events", "factory_decisions"),
    Route {
        renamed: Some(("sessions", "runs")),
        ..same("read-runs", "runs", "factory_sessions")
    },
    Route {
        renamed: Some(("session", "run")),
        ..same("read-run", "runs", "factory_session")
    },
    // `providerOutage` is what a run calls it too; the tool keeps its own name.
    Route {
        renamed: Some(("provider", "providerOutage")),
        both: true,
        ..same("read-stop", "runs", "factory_park")
    },
    Route {
        less: &["gzipBytes"],
        ..same("read-log", "logs", "factory_log")
    },
];

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The parts of a schema that these tests read.
#[derive(Deserialize)]
struct Schema {
    #[serde(rename = "$schema")]
    dialect: Option<String>,
    #[serde(rename = "$id")]
    id: Option<String>,
    #[serde(default)]
    properties: BTreeMap<String, Schema>,
    items: Option<Box<Schema>>,
    #[serde(default)]
    required: Vec<String>,
    #[serde(rename = "enum", default)]
    words: Vec<Value>,
}

fn schema(name: &str) -> Schema {
    let rel = format!("api/{name}.schema.json");
    serde_json::from_str(&read(&rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// The files of api/ that are this interface's.
fn files() -> Vec<String> {
    let mut out: Vec<String> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.starts_with("read-"))
        .collect();
    out.sort();
    out
}

fn paths(at: &str, schema: &Schema, out: &mut BTreeSet<String>) {
    for (key, sub) in &schema.properties {
        let path = format!("{at}{key}");
        paths(&format!("{path}."), sub, out);
        if let Some(items) = &sub.items {
            paths(&format!("{path}[]."), items, out);
        }
        out.insert(path);
    }
}

#[test]
fn the_document_has_these_routes_each_with_its_right_and_its_answer() {
    let doc: Value = serde_json::from_str(&openapi::text()).unwrap();
    let building = FEATURES
        .iter()
        .any(|f| f.name == "read-interface" && f.stage == Stage::Building);
    let mut have = Vec::new();
    for (path, item) in doc["paths"].as_object().unwrap() {
        let mark = building.then_some("read-interface");
        assert_eq!(item["x-building"].as_str(), mark, "{path}");
        assert!(path.starts_with("/v1/"), "{path}");
        let get = &item["get"];
        assert_eq!(get["security"][0]["readKey"], serde_json::json!([]));
        let answer = &get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"];
        have.push((
            answer.as_str().unwrap().to_string(),
            get["x-right"].as_str().unwrap().to_string(),
        ));
        // Each word in braces is a parameter of the address, and no other is.
        let named: BTreeSet<String> = path
            .split('/')
            .filter_map(|p| p.strip_prefix('{')?.strip_suffix('}'))
            .map(str::to_string)
            .collect();
        let given: BTreeSet<String> = get["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["in"] == "path")
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(named, given, "{path}");
    }
    let mut want: Vec<(String, String)> = ROUTES
        .iter()
        .map(|r| (format!("{}.schema.json", r.answer), r.right.to_string()))
        .collect();
    have.sort();
    want.sort();
    assert_eq!(have, want);
}

#[test]
fn each_answer_has_the_fields_of_its_tool_but_for_the_named_differences() {
    let tools: BTreeMap<String, BTreeSet<String>> = mcp::tools::surface()
        .into_iter()
        .map(|t| {
            let front = format!("tool {} answer ", t.name);
            let of = |a: &String| a.strip_prefix(&front).map(str::to_string);
            (
                t.name.to_string(),
                t.answers.iter().filter_map(of).collect(),
            )
        })
        .collect();
    for r in ROUTES {
        let want: BTreeSet<String> = tools[r.tool]
            .iter()
            .filter(|f| !r.less.contains(&f.as_str()))
            .flat_map(|f| match r.renamed {
                Some((was, is)) if f.split(['.', '[']).next() == Some(was) => {
                    let kept = r.both.then(|| f.clone());
                    kept.into_iter().chain([f.replacen(was, is, 1)]).collect()
                }
                _ => vec![f.clone()],
            })
            .collect();
        let mut have = BTreeSet::new();
        paths("", &schema(r.answer), &mut have);
        assert_eq!(have, want, "{} against {}", r.answer, r.tool);
    }
}

// Harm: a reader that goes by the schema refuses a word that the factory
// gives, or waits for one that never comes.
#[test]
fn the_words_of_a_run_are_the_ones_the_factory_has() {
    let (one, list) = (schema("read-run"), schema("read-runs"));
    let row = list.properties["runs"].items.as_ref().unwrap();
    let faults = FaultClass::ALL.map(FaultClass::as_str);
    for (field, words) in [
        ("faultClass", &faults[..]),
        ("outcome", &mcp::sessions::OUTCOMES[..]),
        ("how", &mcp::sessions::HOWS[..]),
        ("kind", &mcp::sessions::KINDS[..]),
    ] {
        for (of, run) in [("read-run", &one.properties["run"]), ("read-runs", &**row)] {
            assert_eq!(run.properties[field].words, words, "{of} {field}");
        }
    }
}

/// What each route's answer always has, at the top and in the rows a reader
/// decides on: the maker of the tool's answer gives each of them today.
const ALWAYS: &[(&str, &str, &str)] = &[
    ("read-status", "", "api limit paused stale status time"),
    ("read-status", "limit", "state"),
    ("read-status", "queue", "building inLine review stopped"),
    ("read-status", "cycles[]", "issue running"),
    ("read-events", "", "api events more next"),
    ("read-events", "events[]", "kind log text"),
    ("read-decisions", "", "api decisions whole"),
    (
        "read-decisions",
        "decisions[]",
        "decision issue reason time",
    ),
    ("read-runs", "", "api days runs stale"),
    ("read-runs", "runs[]", "id issue kind started"),
    ("read-run", "", "api run stale"),
    ("read-run", "run", "id issue kind logs started"),
    ("read-run", "run.logs[]", "bytes file"),
    ("read-log", "", "api file id offset size text"),
];

/// Each required field is a field of its object, and those that a reader
/// decides on are required.
#[test]
fn what_a_reader_decides_on_is_always_there() {
    fn walk(at: &str, schema: &Schema, out: &mut BTreeMap<String, String>) {
        for name in &schema.required {
            assert!(schema.properties.contains_key(name), "{at}: {name}");
        }
        let mut required = schema.required.clone();
        required.sort();
        out.insert(at.to_string(), required.join(" "));
        for (key, sub) in &schema.properties {
            let path = if at.is_empty() {
                key.clone()
            } else {
                format!("{at}.{key}")
            };
            walk(&path, sub, out);
            if let Some(items) = &sub.items {
                walk(&format!("{path}[]"), items, out);
            }
        }
    }
    for (name, at, want) in ALWAYS {
        let mut required = BTreeMap::new();
        walk("", &schema(name), &mut required);
        assert_eq!(required[*at], *want, "{name} {at}");
    }
}

/// What the tools print on their fixtures fits the schemas of the routes, with
/// the names that the routes change.
#[test]
fn what_the_tools_print_fits_the_answers_of_the_routes() {
    for (file, answer) in [
        ("status", "read-status"),
        ("issues", "read-issues"),
        ("endings", "read-endings"),
        ("decisions", "read-decisions"),
        ("sessions-list", "read-runs"),
        ("sessions-one", "read-run"),
        ("park", "read-stop"),
    ] {
        let mut text = read(&format!("console/mcp/tests/fixtures/golden/{file}.json"));
        let route = ROUTES.iter().find(|r| r.answer == answer).unwrap();
        if let Some((was, is)) = route.renamed {
            let (was, is) = (format!("\"{was}\":"), format!("\"{is}\":"));
            assert!(text.contains(&was), "{file} has no {was}");
            text = text.replacen(&was, &is, 1);
        }
        // A word that this fixture alone has: no writer of the snapshot has it.
        let text = text.replace("\"file\": \"developer\"", "\"file\": \"console\"");
        assert_eq!(schema_errors(answer, &text), "", "{file} as {answer}");
    }
}

/// The kinds of refusal are one list: the document's, the types of the
/// problem's schema, and those that the answers name.
#[test]
fn every_refusal_is_in_the_list_with_its_status_and_its_members() {
    let doc: Value = serde_json::from_str(&openapi::text()).unwrap();
    let problem = schema("read-problem");
    let list = doc["x-refusals"].as_array().unwrap();
    let kinds: BTreeMap<String, u64> = list
        .iter()
        .map(|r| {
            let kind = r["kind"].as_str().unwrap();
            assert!(r["title"].as_str().unwrap().ends_with('.'), "{kind}");
            (kind.to_string(), r["status"].as_u64().unwrap())
        })
        .collect();
    assert_eq!(kinds.len(), list.len(), "a kind twice");
    // A type is one front and the kind.
    let words = |field: &str| problem.properties[field].words.iter();
    let types: Vec<(&str, &str)> = words("type")
        .map(|t| t.as_str().unwrap().rsplit_once(':').unwrap())
        .collect();
    assert!(types.iter().all(|(front, _)| *front == types[0].0));
    let named: BTreeSet<&str> = types.iter().map(|(_, kind)| *kind).collect();
    assert_eq!(named, kinds.keys().map(String::as_str).collect());
    let statuses: BTreeSet<u64> = words("status").map(|s| s.as_u64().unwrap()).collect();
    assert_eq!(statuses, kinds.values().copied().collect());
    let mut members: BTreeSet<&str> = ["type", "title", "status"].into();
    for r in list {
        members.extend(
            r["members"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|m| m.as_str().unwrap()),
        );
    }
    let have = problem.properties.keys();
    assert_eq!(have.map(String::as_str).collect::<BTreeSet<_>>(), members);

    // What the answers name, by status, and every kind is named somewhere.
    let mut named = BTreeSet::new();
    let mut hold = |responses: &Value| {
        for (status, one) in responses.as_object().unwrap() {
            for kind in one["x-kinds"].as_array().into_iter().flatten() {
                let kind = kind.as_str().unwrap();
                assert_eq!(kinds[kind].to_string(), *status, "{kind}");
                named.insert(kind.to_string());
            }
        }
    };
    for item in doc["paths"].as_object().unwrap().values() {
        hold(&item["get"]["responses"]);
    }
    hold(&doc["x-any-address"]["responses"]);
    for one in doc["components"]["responses"].as_object().unwrap().values() {
        let of: Vec<&str> = one["x-kinds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|k| k.as_str().unwrap())
            .collect();
        let statuses: BTreeSet<u64> = of.iter().map(|k| kinds[*k]).collect();
        assert_eq!(statuses.len(), 1, "{of:?} are of more than one status");
        named.extend(of.into_iter().map(str::to_string));
    }
    assert_eq!(named, kinds.keys().cloned().collect());
}

/// Every schema says what it is and by which release, and no file of the
/// interface stands in api/ without a schema.
#[test]
fn each_schema_is_2020_12_and_each_sample_fits_its_own() {
    let files = files();
    let objects: Vec<&str> = files
        .iter()
        .filter_map(|f| f.strip_suffix(".schema.json"))
        .collect();
    for name in &objects {
        let doc = schema(name);
        let dialect = "https://json-schema.org/draft/2020-12/schema";
        assert_eq!(doc.dialect.as_deref(), Some(dialect));
        assert_eq!(
            doc.id.unwrap(),
            format!("https://github.com/tehas-app/tehas-factory/api/{name}.schema.json")
        );
    }
    for file in files.iter().filter(|f| !f.ends_with(".schema.json")) {
        let name = file.split('.').next().unwrap();
        assert!(objects.contains(&name), "api/{file} has no schema");
        assert_eq!(
            schema_errors(name, &read(&format!("api/{file}"))),
            "",
            "{file}"
        );
    }
}

// Harm: a reader is built on the document and the server does something else.
#[test]
fn the_document_and_the_server_have_the_same_routes() {
    let doc: Value = serde_json::from_str(&openapi::text()).unwrap();
    let paths = doc["paths"].as_object().unwrap();
    let planned: BTreeSet<&str> = paths.keys().map(String::as_str).collect();
    let served = BTreeSet::from(Served::ALL.map(Served::address));
    assert_eq!(planned, served);
    assert_eq!(served.len(), Served::ALL.len());
    for route in Served::ALL {
        let (at, item) = (route.address(), &paths[route.address()]);
        let methods: Vec<&String> = item.as_object().unwrap().keys().collect();
        assert!(
            methods.iter().all(|m| *m == "get" || m.starts_with("x-")),
            "{at}"
        );
        let get = &item["get"];
        assert_eq!(get["x-right"], route.right().word(), "{at}");
        let answer = &get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"];
        assert_eq!(*answer, format!("{}.schema.json", route.schema()), "{at}");
        // Whole numbers and texts are read in two ways.
        let given: BTreeSet<(&str, bool)> = get["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["in"] == "query")
            .map(|p| {
                (
                    p["name"].as_str().unwrap(),
                    p["schema"]["type"] == "integer",
                )
            })
            .collect();
        let taken = route.parameters().iter();
        let taken = taken.map(|p| (p.name(), matches!(p, Parameter::Whole(_))));
        assert_eq!(given, taken.collect(), "{at}");
    }
}

/// Each refusal that the server knows, once, in the order of the document.
fn refusals() -> Vec<Refusal> {
    vec![
        Refusal::BadRequest,
        Refusal::BadParameter("limit"),
        Refusal::OldMarker { days: 30 },
        Refusal::PastEnd { size: 1_048_576 },
        Refusal::NoKey,
        // 2026-12-01T00:00:00Z
        Refusal::KeyEnded {
            ended: 1_796_083_200,
        },
        Refusal::NoRight(Right::Logs),
        Refusal::Browser,
        Refusal::NoRoute,
        Refusal::NoRun { days: 30 },
        Refusal::NoLog {
            logs: vec!["transcript", "err"],
        },
        Refusal::NoStop { days: 30 },
        Refusal::Method,
        Refusal::Slow,
        Refusal::LogTooLarge,
        Refusal::TooMany,
        Refusal::HeadTooLarge,
        Refusal::NoSource(Source::Live),
        Refusal::Busy,
    ]
}

// Harm: a reader decides by a kind or a status that the server does not send.
#[test]
fn the_document_the_samples_and_the_server_have_the_same_refusals() {
    let doc: Value = serde_json::from_str(&openapi::text()).unwrap();
    let list = doc["x-refusals"].as_array().unwrap();
    let all = refusals();
    assert_eq!(all.len(), list.len());
    let holds = |sample: &str, why: &Refusal| -> BTreeMap<String, Value> {
        let text = read(&format!("api/read-problem.{sample}.json"));
        let body = String::from_utf8(why.body()).unwrap();
        assert_eq!(schema_errors("read-problem", &body), "", "{sample}");
        let sent: BTreeMap<String, Value> = serde_json::from_str(&body).unwrap();
        assert_eq!(sent, serde_json::from_str(&text).unwrap(), "{sample}");
        sent
    };
    for (row, why) in list.iter().zip(&all) {
        let kind = why.kind();
        assert_eq!(
            (&row["kind"], &row["status"]),
            (&kind.into(), &why.status().into())
        );
        let mut sent = holds(kind, why);
        assert_eq!(
            sent["type"].as_str().unwrap().rsplit(':').next(),
            Some(kind)
        );
        assert_eq!(sent["title"], row["title"], "{kind}");
        for always in ["type", "title", "status"] {
            sent.remove(always);
        }
        let members: Vec<&str> = row["members"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| m.as_str().unwrap())
            .collect();
        assert_eq!(
            sent.keys().map(String::as_str).collect::<Vec<_>>(),
            members,
            "{kind}"
        );
        // Its own headers are those of the answers that name it.
        let any = doc["x-any-address"]["responses"].as_object().unwrap();
        let shared = doc["components"]["responses"].as_object().unwrap();
        let of = |one: &&Value| one["x-kinds"].as_array().unwrap().contains(&kind.into());
        let named: BTreeMap<&str, String> = any
            .values()
            .chain(shared.values())
            .filter(of)
            .flat_map(|one| one["headers"].as_object().into_iter().flatten())
            // no-source stands beside busy, and only busy has the header.
            .filter(|(_, h)| h["required"] == true || kind == "busy")
            .map(|(name, h)| (name.as_str(), h["schema"]["const"].to_string()))
            .collect();
        let own = why.headers().iter().map(|(name, value)| (*name, *value));
        let own: BTreeMap<&str, String> = own
            .map(|(name, value)| {
                (
                    name,
                    value
                        .parse()
                        .map_or(format!("{value:?}"), |n: u32| n.to_string()),
                )
            })
            .collect();
        assert_eq!(own, named, "{kind}");
    }
    holds("unknown-parameter", &Refusal::BadParameter("unknown"));
}

/// The full samples are what the tools print on their fixtures. That a route
/// prints the same as its tool is the server's own test, and so are the full
/// samples of the events, the runs and one run.
#[test]
fn the_full_samples_are_what_the_tools_print() {
    for (golden, sample) in [
        ("status", "read-status"),
        ("issues", "read-issues"),
        ("endings", "read-endings"),
        ("decisions", "read-decisions"),
        ("park", "read-stop"),
    ] {
        let mut printed = read(&format!("console/mcp/tests/fixtures/golden/{golden}.json"));
        let route = ROUTES.iter().find(|r| r.answer == sample).unwrap();
        if let Some((was, is)) = route.renamed {
            let (was, is) = (format!("\n  \"{was}\":"), format!("\n  \"{is}\":"));
            assert_eq!(printed.matches(&was).count(), 1, "{golden}: {was}");
            let at = printed.find(&was).unwrap();
            let end = at + 1 + printed[at + 1..].find('\n').unwrap();
            let line = printed[at..end].to_string();
            let renamed = line.replacen(&was, &is, 1);
            let kept = if route.both { line.as_str() } else { "" };
            printed.replace_range(at..end, &format!("{kept}{renamed}"));
        }
        assert_eq!(
            read(&format!("api/{sample}.sample.json")),
            printed,
            "{sample}"
        );
    }
}
