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

use crate::common;

use common::{has, root, run, schema_errors, Run};
use serde_json::{json, Value};
use std::fs;
use std::process::Command;

fn read(rel: &str) -> String {
    fs::read_to_string(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

/// `console settings valid <name> <value>`, in an environment of its own:
/// the check is a function of the rules table, as this test reads it.
fn valid(name: &str, value: &str) -> Run {
    let mut c = Command::new(env!("CARGO_BIN_EXE_console"));
    c.args(["settings", "valid", name, value]).env_clear();
    run(c)
}

#[test]
fn the_schema_is_2020_12_and_closes_every_object_of_it_at_any_depth() {
    let text = read("api/settings-rules.schema.json");
    let doc: Value = serde_json::from_str(&text).expect("api/settings-rules.schema.json");
    assert_eq!(
        doc["$schema"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    assert_eq!(
        doc["$id"],
        "https://github.com/tehas-app/tehas-factory/api/settings-rules.schema.json"
    );
    // The walk of `.. | objects`: every node of its type is checked, so a
    // node closed at the top is not enough.
    let mut open: Vec<String> = Vec::new();
    let mut objects = 0;
    let mut stack: Vec<(String, &Value)> = vec![("".to_string(), &doc)];
    while let Some((path, node)) = stack.pop() {
        match node {
            Value::Object(map) => {
                if node["type"] == json!("object") {
                    objects += 1;
                    if node["additionalProperties"] != json!(false) {
                        open.push(path.clone());
                    }
                }
                for (key, value) in map {
                    let at = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    stack.push((at, value));
                }
            }
            Value::Array(items) => {
                for (i, value) in items.iter().enumerate() {
                    stack.push((format!("{path}[{i}]"), value));
                }
            }
            _ => {}
        }
    }
    assert!(objects > 0, "the schema holds no object");
    open.sort();
    assert_eq!(open, Vec::<String>::new());
}

#[test]
fn the_schema_check_refuses_a_row_with_a_field_it_does_not_hold_or_a_when_it_does_not_know() {
    let text = read("api/settings-rules.json");
    let mut doc: Value = serde_json::from_str(&text).expect("api/settings-rules.json");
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
    let text = read("api/settings-rules.json");
    let mut doc: Value = serde_json::from_str(&text).expect("api/settings-rules.json");
    let mut marked = false;
    for row in doc["settings"].as_array_mut().unwrap() {
        if row["name"] == json!("TEHAS_WORK_ORDERS") {
            assert_eq!(
                row["building"],
                json!(true),
                "TEHAS_WORK_ORDERS is building"
            );
            row["building"] = json!(false);
            marked = true;
        }
        // Plugins, the adapter, its upstream and lean have shipped: their
        // rows are not marked.
        for name in [
            "TEHAS_PLUGIN",
            "TEHAS_PLUGINS",
            "TEHAS_ADAPTER",
            "TEHAS_ADAPTER_UPSTREAM",
            "TEHAS_ADAPTER_UPSTREAM_SPKI",
            "TEHAS_ADAPTER_UPSTREAM_CERT",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
            "TEHAS_LEAN",
        ] {
            if row["name"] == json!(name) {
                assert!(row.get("building").is_none(), "{name} is marked building");
            }
        }
    }
    assert!(
        marked,
        "no TEHAS_WORK_ORDERS row in api/settings-rules.json"
    );
    let errors = schema_errors("settings-rules", &doc.to_string());
    has(&errors, ".building");
}

#[test]
fn settings_valid_takes_every_word_of_a_one_of_row_and_gives_the_files_reason_for_any_other() {
    let text = read("api/settings-rules.json");
    let doc: Value = serde_json::from_str(&text).expect("api/settings-rules.json");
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
    let text = read("api/settings-rules.json");
    let doc: Value = serde_json::from_str(&text).expect("api/settings-rules.json");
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

/// The section `### <name>` of host/docs/contract.md, up to the next
/// heading of its level or above, read when the test runs.
fn contract_section(name: &str) -> String {
    let page = read("host/docs/contract.md");
    let head = format!("\n### {name}\n");
    let start = page
        .find(&head)
        .unwrap_or_else(|| panic!("contract.md has no section {name}"));
    let rest = &page[start + head.len()..];
    let end = [rest.find("\n### "), rest.find("\n## ")]
        .into_iter()
        .flatten()
        .min()
        .unwrap_or(rest.len());
    rest[..end].to_string()
}

#[test]
fn the_contract_states_the_adapter_selector_as_the_load_takes_it() {
    let section = contract_section("adapter");
    // Unset, empty and the one name of the default are all the load
    // takes, and the contract says so (tehas-app/tehas-factory#5094).
    let done = valid("TEHAS_ADAPTER", "");
    assert_eq!((done.rc, done.out.as_str()), (0, ""));
    has(&section, "`TEHAS_ADAPTER` is its selector");
    has(&section, "the release names as its default");
    has(&section, "does what the line taken out does");
    // The one plugin name of the default, read the way the release's own
    // default_adapter reads it, over the release's entries and its pin:
    // entries that single out no one adapter are an error there that says
    // why, so this law holds the rule to the same source the rule itself
    // reads.
    let name = tehas_core::features::release_adapter_plugin(
        &fs::read(root().join("api/plugins-default")).unwrap(),
        &fs::read_to_string(root().join("api/adapter/component.pin")).unwrap(),
    )
    .unwrap_or_else(|why| panic!("the default entries give no one name: {why}"));
    // Choosing the default does what the line taken out does.
    let done = valid("TEHAS_ADAPTER", &name);
    assert_eq!(
        (done.rc, done.out.as_str()),
        (0, ""),
        "the default's name is taken"
    );
    // The words the 2.0 manual wrote for the default load as unset, and
    // the contract says so.
    for value in ["off", "0"] {
        has(&section, &format!("`{value}`"));
        let done = valid("TEHAS_ADAPTER", value);
        assert_eq!(
            (done.rc, done.out.as_str()),
            (0, ""),
            "TEHAS_ADAPTER={value}"
        );
    }
    // Each value the contract names as refused, the load refuses, with a
    // reason naming the one value it takes.
    for value in ["on", "1"] {
        has(&section, &format!("`{value}`"));
        let done = valid("TEHAS_ADAPTER", value);
        assert_eq!(done.rc, 1, "TEHAS_ADAPTER={value}");
        assert!(done.out.starts_with("expected no value"), "{}", done.out);
        assert!(done.out.contains(&name), "names the value: {}", done.out);
    }
    has(&section, "any `plugin:` form");
    let pin = "plugin:github@0123456789abcdef0123456789abcdef01234567";
    let done = valid("TEHAS_ADAPTER", pin);
    assert_eq!(done.rc, 1, "{pin}");
    // The value is the entry's own word: the label it shows a screen, a
    // padded name and the prefixed form of a text all refuse, each naming
    // the one value the setting takes (tehas-app/tehas-factory#5094).
    for value in ["GitHub", " github", "plugin:github"] {
        let done = valid("TEHAS_ADAPTER", value);
        assert_eq!(done.rc, 1, "TEHAS_ADAPTER={value:?}");
        assert!(done.out.starts_with("expected no value"), "{}", done.out);
        assert!(done.out.contains(&name), "names the value: {}", done.out);
    }
    // The pin is named as planned, and growth only adds.
    has(
        &section,
        "`plugin:<name>@<40 lower hex>` is the planned admin pin",
    );
    has(&section, "Values are only added within 2.x");
    has(&section, "a value once accepted never changes\nits meaning");
    has(&section, "the rule `selector`, no default");
    // No word names what a later release might take for the default.
    for word in ["builtin", "built-in value", "TEHAS_ADAPTER=on"] {
        assert!(!section.contains(word), "the adapter section says {word}");
    }
    // The file says the same of the row.
    let doc: Value = serde_json::from_str(&read("api/settings-rules.json")).unwrap();
    let row = doc["settings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == json!("TEHAS_ADAPTER"))
        .expect("a TEHAS_ADAPTER row");
    assert_eq!(
        (&row["rule"], &row["when"], &row["default"]),
        (&json!("selector"), &json!("given"), &Value::Null)
    );
    assert_eq!(row.get("words"), None);
}

#[test]
fn the_contract_names_the_adapter_upstream_settings_as_its_own_feature() {
    let section = contract_section("adapter-upstream");
    for name in [
        "TEHAS_ADAPTER_UPSTREAM",
        "TEHAS_ADAPTER_UPSTREAM_SPKI",
        "TEHAS_ADAPTER_UPSTREAM_CERT",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
    ] {
        has(&section, &format!("`{name}`"));
    }
}

#[test]
fn the_contract_names_the_egress_settings_as_adapter_egress() {
    let section = contract_section("adapter-egress");
    for name in [
        "TEHAS_ADAPTER_EGRESS",
        "TEHAS_ADAPTER_EGRESS_DENY",
        "TEHAS_PLUGIN_ORIGINS_<NAME>",
    ] {
        has(&section, &format!("`{name}`"));
    }
    has(&section, "names `adapter-egress`");
}
