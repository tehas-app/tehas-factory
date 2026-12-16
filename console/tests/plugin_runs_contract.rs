//! The contract of a plugin's runs (the feature `plugin-runs`, still being
//! built): each of its schemas and the samples beside it. Every sample fits
//! its schema and reads back unchanged through its type in
//! `tehas_core::plugin::runs`. No command prints these objects yet.

mod common;

use common::{root, schema_errors};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use tehas_core::plugin::runs::{PluginOutput, PluginRun, PluginRuns, PluginView};

/// Whether a sample read as its type and written again is the same JSON.
type Same = fn(&str) -> bool;

/// Each sample, `api/<object>.<sample>.json`, and its reader.
const SAMPLES: &[(&str, &str, Same)] = &[
    ("plugin-run", "press", same::<PluginRun<Value>>),
    ("plugin-run", "failed", same::<PluginRun<Value>>),
    ("plugin-runs", "sample", same::<PluginRuns>),
    ("plugin-runs", "paused", same::<PluginRuns>),
    ("plugin-runs", "empty", same::<PluginRuns>),
    ("plugin-output", "sample", same::<PluginOutput>),
    ("plugin-output", "empty", same::<PluginOutput>),
    ("plugin-view", "sample", same::<PluginView>),
];

fn same<T: Serialize + DeserializeOwned>(text: &str) -> bool {
    let typed: T = serde_json::from_str(text).unwrap_or_else(|e| panic!("{text}: {e}"));
    let was: Value = serde_json::from_str(text).unwrap();
    serde_json::to_value(&typed).unwrap() == was
}

fn sample(object: &str, name: &str) -> String {
    let at = root().join(format!("api/{object}.{name}.json"));
    std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()))
}

#[test]
fn every_sample_fits_its_schema_and_reads_back_through_its_type() {
    for (object, name, same) in SAMPLES {
        let text = sample(object, name);
        assert_eq!(schema_errors(object, &text), "", "{object}.{name}");
        assert!(same(&text), "{object}.{name} does not read back");
    }
}

#[test]
fn a_schema_refuses_a_field_or_a_word_it_does_not_hold() {
    for (object, name, at, put) in [
        ("plugin-run", "press", "/run/result", "fine"),
        ("plugin-run", "press", "/run/trigger", "timer"),
        ("plugin-runs", "sample", "/schedule/word", "hourly"),
        ("plugin-output", "sample", "/run/at", "yesterday"),
        ("plugin-output", "sample", "/files/0/name", "/etc/x"),
        ("plugin-view", "sample", "/files/0/path", "src/host.js"),
    ] {
        let mut doc: Value = serde_json::from_str(&sample(object, name)).unwrap();
        *doc.pointer_mut(at).expect("the sample has it") = Value::from(put);
        assert_ne!(schema_errors(object, &doc.to_string()), "", "{object}{at}");
    }
    let mut doc: Value = serde_json::from_str(&sample("plugin-runs", "empty")).unwrap();
    doc["more"] = Value::from(1);
    assert_ne!(schema_errors("plugin-runs", &doc.to_string()), "");
}
