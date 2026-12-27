//! The contract of the read interface as files: api/openapi.yaml and the
//! schemas api/read-*.schema.json. The feature `read-interface` is still being
//! built, so these are its planned names: no server answers them yet.
//!
//! Each route gives the facts of one MCP tool, so the schema of its answer has
//! the fields of that tool, but for the differences that the specification
//! names (docs/specs/2026-12-24-read-interface.md, "The answers"). Those are
//! written once more here, in [`ROUTES`]. A sample beside a schema fits it.

mod common;

use common::{openapi, root, schema_errors};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use tehas_core::features::{Stage, FEATURES};

/// A route: its address, the right it needs, the schema of its answer, the
/// tool with the same facts, the tool's fields that the answer has not, and
/// the list or object it calls by another name.
struct Route {
    path: &'static str,
    right: &'static str,
    answer: &'static str,
    tool: &'static str,
    less: &'static [&'static str],
    renamed: Option<(&'static str, &'static str)>,
}

const fn same(
    path: &'static str,
    right: &'static str,
    answer: &'static str,
    tool: &'static str,
) -> Route {
    Route {
        path,
        right,
        answer,
        tool,
        less: &[],
        renamed: None,
    }
}

const ROUTES: &[Route] = &[
    same("/v1/status", "status", "read-status", "factory_status"),
    same("/v1/issues", "status", "read-issues", "factory_issues"),
    same("/v1/endings", "status", "read-endings", "factory_endings"),
    same("/v1/events", "events", "read-events", "factory_events"),
    same(
        "/v1/decisions",
        "events",
        "read-decisions",
        "factory_decisions",
    ),
    Route {
        renamed: Some(("sessions", "runs")),
        ..same("/v1/runs", "runs", "read-runs", "factory_sessions")
    },
    Route {
        renamed: Some(("session", "run")),
        ..same("/v1/runs/{id}", "runs", "read-run", "factory_session")
    },
    same("/v1/issues/{n}/stop", "runs", "read-stop", "factory_park"),
    Route {
        less: &["gzipBytes"],
        ..same(
            "/v1/runs/{id}/logs/{file}",
            "logs",
            "read-log",
            "factory_log",
        )
    },
];

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn schema(name: &str) -> Value {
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

fn paths(at: &str, schema: &Value, out: &mut BTreeSet<String>) {
    for (key, sub) in schema["properties"].as_object().into_iter().flatten() {
        let path = format!("{at}{key}");
        paths(&format!("{path}."), sub, out);
        paths(&format!("{path}[]."), &sub["items"], out);
        out.insert(path);
    }
}

#[test]
fn the_document_has_these_routes_each_with_its_right_and_its_answer() {
    let doc = openapi();
    let have: BTreeSet<&str> = doc["paths"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(have, ROUTES.iter().map(|r| r.path).collect());
    let building = FEATURES
        .iter()
        .any(|f| f.name == "read-interface" && f.stage == Stage::Building);
    for r in ROUTES {
        let item = &doc["paths"][r.path];
        let mark = building.then_some("read-interface");
        assert_eq!(item["x-building"].as_str(), mark, "{}", r.path);
        let get = &item["get"];
        assert_eq!(get["x-right"], r.right, "{}", r.path);
        assert_eq!(get["security"][0]["readKey"], serde_json::json!([]));
        assert_eq!(
            get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"],
            format!("{}.schema.json", r.answer),
        );
        // Each word in braces is a parameter of the address, and no other is.
        let named: BTreeSet<String> = r
            .path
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
        assert_eq!(named, given, "{}", r.path);
    }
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
            .map(|f| match r.renamed {
                Some((was, is)) if f.split(['.', '[']).next() == Some(was) => {
                    f.replacen(was, is, 1)
                }
                _ => f.clone(),
            })
            .collect();
        let mut have = BTreeSet::new();
        paths("", &schema(r.answer), &mut have);
        assert_eq!(have, want, "{} against {}", r.answer, r.tool);
    }
}

/// The kinds of refusal are one list: the document's, the types of the
/// problem's schema, and those that the answers name.
#[test]
fn every_refusal_is_in_the_list_with_its_status_and_its_members() {
    let doc = openapi();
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
    let types: BTreeSet<String> = problem["properties"]["type"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap().to_string())
        .collect();
    let urns = kinds.keys().map(|k| format!("urn:tehas:factory:{k}"));
    assert_eq!(types, urns.collect());
    let statuses: BTreeSet<u64> = problem["properties"]["status"]["enum"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_u64().unwrap())
        .collect();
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
    let have = problem["properties"].as_object().unwrap().keys();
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
    for r in ROUTES {
        hold(&doc["paths"][r.path]["get"]["responses"]);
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
        assert_eq!(
            doc["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
        assert_eq!(
            doc["$id"],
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
