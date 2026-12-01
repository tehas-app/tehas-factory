//! api/settings-rules.json and its schema, api/settings-rules.schema.json:
//! the rules of the instance settings and the host settings a release
//! carries. The schema is JSON Schema 2020-12 and closes every object it
//! holds at any depth, the schema check of test/schema.jq refuses a row with
//! a field it does not hold or a when it does not know, and the words and
//! the reason of a row are what `console settings valid` answers. The
//! console's own tests hold the file byte for byte against the table
//! (console/ops/src/settings.rs) and the rows of the host beside it. See
//! "Settings rules" in host/docs/api.md. Moved from
//! test/settings_rules_test.sh.

mod common;

use common::{has, root, run, schema_errors, Run};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn rules() -> Value {
    serde_json::from_str(&read("api/settings-rules.json")).expect("api/settings-rules.json")
}

fn schema() -> Value {
    let text = read("api/settings-rules.schema.json");
    serde_json::from_str(&text).expect("api/settings-rules.schema.json")
}

/// `console settings valid <name> <value>`, in an environment of its own:
/// the check is a function of the rules table, as this test reads it.
fn valid(name: &str, value: &str) -> Run {
    let mut c = Command::new(env!("CARGO_BIN_EXE_console"));
    c.args(["settings", "valid", name, value]).env_clear();
    run(c)
}

/// Every node of the JSON tree that is an object schema, as (path, node):
/// the walk of `.. | objects`, so a node closed at the top is not enough.
fn object_schemas<'a>(doc: &'a Value, path: &str, out: &mut Vec<(String, &'a Value)>) {
    match doc {
        Value::Object(map) => {
            if doc["type"] == json!("object") {
                out.push((path.to_string(), doc));
            }
            for (key, value) in map {
                let at = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                object_schemas(value, &at, out);
            }
        }
        Value::Array(items) => {
            for (i, value) in items.iter().enumerate() {
                object_schemas(value, &format!("{path}[{i}]"), out);
            }
        }
        _ => {}
    }
}

#[test]
fn the_schema_is_2020_12_and_closes_every_object_of_it_at_any_depth() {
    let doc = schema();
    assert_eq!(
        doc["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(
        doc["$id"],
        "https://github.com/tehas-app/tehas-factory/api/settings-rules.schema.json"
    );
    let mut nodes = vec![];
    object_schemas(&doc, "", &mut nodes);
    assert!(!nodes.is_empty(), "the schema holds no object");
    let open: Vec<&str> = nodes
        .iter()
        .filter(|(_, node)| node["additionalProperties"] != json!(false))
        .map(|(path, _)| path.as_str())
        .collect();
    assert_eq!(open, Vec::<&str>::new());
}

#[test]
fn the_schema_check_refuses_a_row_with_a_field_it_does_not_hold_or_a_when_it_does_not_know() {
    let mut doc = rules();
    doc["settings"][0]["when"] = json!("sometimes");
    doc["settings"][1]["refused"] = json!("x");
    doc["settings"][2].as_object_mut().unwrap().remove("reason");
    assert_eq!(
        schema_errors("settings-rules", &doc.to_string()),
        ".settings[0].when: \"sometimes\" is not one of [\"always\",\"given\",\"named\",\"required\"]\n\
         .settings[1].refused: not in the schema\n\
         .settings[2]: reason is missing"
    );
}

#[test]
fn the_schema_refuses_a_row_whose_building_is_false() {
    // The file's marked rows are held to the feature registry by the
    // console's own tests (console/ops/src/settings.rs); here the schema is
    // the one that takes only true.
    let mut doc = rules();
    let mut marked = false;
    for row in doc["settings"].as_array_mut().unwrap() {
        if row["name"] == json!("TEHAS_PLUGIN") {
            row["building"] = json!(false);
            marked = true;
        }
    }
    assert!(marked, "no TEHAS_PLUGIN row in api/settings-rules.json");
    let errors = schema_errors("settings-rules", &doc.to_string());
    has(&errors, ".building");
}

#[test]
fn settings_valid_takes_every_word_of_a_one_of_row_and_gives_the_files_reason_for_any_other() {
    let doc = rules();
    let rows: Vec<&Value> = doc["settings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["rule"] == json!("one-of"))
        .collect();
    assert!(!rows.is_empty(), "no one-of row in api/settings-rules.json");
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let reason = row["reason"].as_str().unwrap();
        let words: Vec<&str> = row["words"]
            .as_array()
            .unwrap()
            .iter()
            .map(|w| w.as_str().unwrap())
            .collect();
        for word in &words {
            let done = valid(name, word);
            assert_eq!((done.rc, done.out.as_str()), (0, ""), "{name}={word}");
        }
        let other = format!("{}x", words[0]);
        let done = valid(name, &other);
        assert_eq!((done.rc, done.out.as_str()), (1, reason), "{name}={other}");
    }
}

#[test]
fn the_host_settings_answer_two_words_with_the_files_reason() {
    let doc = rules();
    let rows: Vec<&Value> = doc["host"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["rule"] != json!("mcp-keys"))
        .collect();
    assert!(!rows.is_empty(), "no host row of its own rule");
    for row in rows {
        let name = row["name"].as_str().unwrap();
        let reason = row["reason"].as_str().unwrap();
        let done = valid(name, "a b");
        assert_eq!((done.rc, done.out.as_str()), (1, reason), "{name}");
    }
}
