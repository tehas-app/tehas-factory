//! The contract of the runner commands' objects (`tehas remote`, the
//! feature `remote-runner`, still being built): each `api/remote-*.schema.json`
//! and the samples beside it. Every sample fits its schema and reads back
//! unchanged through its type in `tehas_ports::remote`, and no sample or
//! schema holds a real token. No command prints these objects yet; their
//! shapes are frozen at 2.1.0.

mod common;

use common::{root, schema_errors};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs;
use tehas_ports::{
    RemoteAttempt, RemoteCheckIn, RemoteHold, RemoteOffers, RemoteResult, RemoteState, RemoteToken,
};

/// Each object, by its schema's name, with its samples: `api/<object>.<sample>.json`.
const OBJECTS: &[(&str, &[&str])] = &[
    ("remote-attempt", &["sample"]),
    ("remote-check-in", &["sample"]),
    ("remote-hold", &["sample", "stop"]),
    ("remote-offers", &["local", "sample"]),
    ("remote-result", &["sample"]),
    ("remote-state", &["lost", "sample"]),
    ("remote-token", &["sample"]),
];

fn read(rel: &str) -> String {
    let p = root().join(rel);
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// The JSON text read as `T` and written again is the same JSON.
fn round<T: Serialize + DeserializeOwned>(rel: &str) {
    let text = read(rel);
    let typed: T = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let back = serde_json::to_value(&typed).unwrap();
    let was: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(back, was, "{rel} does not read back unchanged");
}

#[test]
fn api_holds_the_remote_files_of_the_table_and_no_other() {
    let mut want: Vec<String> = OBJECTS
        .iter()
        .flat_map(|(o, samples)| {
            std::iter::once(format!("{o}.schema.json"))
                .chain(samples.iter().map(move |s| format!("{o}.{s}.json")))
        })
        .collect();
    want.sort();
    let mut found: Vec<String> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| f.starts_with("remote-"))
        .collect();
    found.sort();
    assert_eq!(found, want);
}

#[test]
fn every_sample_fits_its_schema() {
    for (object, samples) in OBJECTS {
        for sample in *samples {
            let rel = format!("api/{object}.{sample}.json");
            assert_eq!(schema_errors(object, &read(&rel)), "", "{rel}");
        }
    }
}

#[test]
fn every_sample_reads_back_unchanged_through_its_type() {
    for (object, samples) in OBJECTS {
        for sample in *samples {
            let rel = format!("api/{object}.{sample}.json");
            match *object {
                "remote-attempt" => round::<RemoteAttempt>(&rel),
                "remote-check-in" => round::<RemoteCheckIn>(&rel),
                "remote-hold" => round::<RemoteHold>(&rel),
                "remote-offers" => round::<RemoteOffers>(&rel),
                // The runner's document is the reader's to type.
                "remote-result" => round::<RemoteResult<serde_json::Value>>(&rel),
                "remote-state" => round::<RemoteState>(&rel),
                "remote-token" => round::<RemoteToken>(&rel),
                other => panic!("{other} has no type"),
            }
        }
    }
}

#[test]
fn a_bent_sample_is_refused_by_its_schema() {
    let bent = |object: &str, from: &str, to: &str| {
        let text = read(&format!("api/{object}.sample.json"));
        assert!(text.contains(from), "{object}: {from}");
        schema_errors(object, &text.replacen(from, to, 1))
    };
    assert_eq!(
        bent("remote-attempt", "\"12-4\"", "\"12-04\""),
        r#".cycle: "12-04" does not match "^[1-9][0-9]{0,8}-[1-9][0-9]{0,8}$""#
    );
    assert_eq!(
        bent("remote-check-in", "\"running\"", "\"paused\""),
        r#".state: "paused" is not one of ["requested","starting","running","cancelling"]"#
    );
    assert_eq!(
        bent("remote-state", "\"finished\"", "\"done\""),
        r#".state: "done" is not one of ["finished","refused","failed","lost","cancelled"]"#
    );
    assert_eq!(
        bent("remote-token", "\"api\": 1,", "\"api\": 1, \"jobId\": 3,"),
        ".jobId: not in the schema"
    );
}

#[test]
fn a_token_is_never_debug_printed() {
    let token: RemoteToken = serde_json::from_str(&read("api/remote-token.sample.json")).unwrap();
    let shown = format!("{token:?}");
    assert!(!shown.contains("tok_sample"), "{shown}");
}

#[test]
fn no_sample_or_schema_holds_a_real_token() {
    for (object, samples) in OBJECTS {
        let files = std::iter::once(format!("api/{object}.schema.json"))
            .chain(samples.iter().map(|s| format!("api/{object}.{s}.json")));
        for rel in files {
            let text = read(&rel);
            for prefix in ["ghs_", "ghp_", "gho_", "ghu_", "ghr_", "github_pat_"] {
                assert!(!text.contains(prefix), "{rel} holds {prefix}");
            }
        }
    }
}
