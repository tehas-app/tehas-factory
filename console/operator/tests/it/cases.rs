//! The runner of a plugin's tests (`tehas_operator::cases`): a WAT
//! component of the world plugin-test (`tests/cases/cases.wat`) runs on the
//! operator, linked to the fakes, and its cases come back by name, each
//! with why it failed. A case starts from the manifest's grants, and the
//! filter reaches the test as it was given.

use std::time::Duration;

use tehas_operator::cases::{self, Case};
use tehas_operator::{Limits, Operator};
use wasmtime::component::Component;

fn words(w: &[&str]) -> Vec<String> {
    w.iter().map(|w| w.to_string()).collect()
}

fn run(asks: &[&str], filter: Option<&str>) -> Result<Vec<Case>, String> {
    let operator = Operator::new(1).expect("an operator");
    let wat = include_str!("../cases/cases.wat");
    let component = Component::new(operator.engine(), wat).expect("the test compiles");
    let asks = cases::asks(&words(asks), &[]).expect("the asks read");
    let limits = Limits::for_timeout(Duration::from_secs(30));
    cases::run(&operator, &component, &asks, filter, limits)
}

fn case(name: &str, failure: Option<&str>) -> Case {
    Case {
        name: name.into(),
        failure: failure.map(str::to_string),
    }
}

#[test]
fn the_cases_come_back_by_name_with_why_each_failed() {
    assert_eq!(
        run(&["product"], None),
        Ok(vec![
            case("passes", None),
            case("fails", Some("it failed")),
            case("reads-the-fake", None),
        ])
    );
}

#[test]
fn a_case_starts_from_the_manifests_grants() {
    let got = run(&[], None).expect("the test runs");
    assert_eq!(got[2], case("reads-the-fake", Some("unread")));
}

#[test]
fn the_filter_reaches_the_test_as_it_was_given() {
    assert_eq!(
        run(&["product"], Some("reads")),
        Ok(vec![case("reads", None)])
    );
}

#[test]
fn a_component_of_another_world_does_not_run_and_says_why() {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), "(component)").unwrap();
    let asks = cases::asks(&[], &[]).unwrap();
    let limits = Limits::for_timeout(Duration::from_secs(30));
    let why = cases::run(&operator, &component, &asks, None, limits).unwrap_err();
    assert!(why.contains("/tests@2.0.0"), "{why}");
}

#[test]
fn an_ask_gives_the_grant_a_run_is_held_to_and_a_word_that_is_no_ask_is_refused() {
    use tehas_plugin_api::grant::{Grant, Live, Name};
    let name = |n: &str| Name::parse(n).unwrap();
    assert_eq!(cases::ask("product"), Ok(Some(Grant::Product)));
    assert_eq!(cases::ask("history"), Ok(Some(Grant::History)));
    assert_eq!(cases::ask("keep"), Ok(Some(Grant::Keep)));
    assert_eq!(cases::ask("files"), Ok(Some(Grant::Files { issues: 1 })));
    assert_eq!(
        cases::ask("model:100"),
        Ok(Some(Grant::Model { tokens: 100 }))
    );
    assert_eq!(cases::ask("feed:host"), Ok(Some(Grant::Feed(name("host")))));
    assert_eq!(
        cases::ask("live:status"),
        Ok(Some(Grant::Live(Live::Status)))
    );
    for nothing in [
        "view",
        "model:images",
        "hook:after:change.offered",
        "every:5m",
    ] {
        assert_eq!(cases::ask(nothing), Ok(None), "{nothing}");
    }
    for bad in ["weather", "live:weather", "model:", ""] {
        assert!(cases::ask(bad).is_err(), "{bad}");
    }
    assert!(cases::ask("model:99999999999").is_err());
}

/// A plugin's folder with its manifest and its tests, each test file
/// holding the given text (WAT: the tests' wasmtime reads text).
fn plugin(asks: &str, tests: &[(&str, &str)]) -> tehas_core::testdir::TestDir {
    let d = tehas_core::testdir::TestDir::new("plugin-test");
    let manifest = format!(
        r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo", "asks": [{asks}]}}"#
    );
    std::fs::write(d.join("tehas-plugin.json"), manifest).unwrap();
    std::fs::create_dir_all(d.join("dist/test")).unwrap();
    for (name, text) in tests {
        std::fs::write(d.join("dist/test").join(name), text).unwrap();
    }
    d
}

#[test]
fn a_folder_runs_each_test_in_the_order_of_their_names_under_the_manifests_grants() {
    let wat = include_str!("../cases/cases.wat");
    let d = plugin(
        r#""product""#,
        &[
            ("b.wasm", wat),
            ("a.wasm", "(component)"),
            ("notes.txt", "x"),
        ],
    );
    let ran = cases::folder(&d, None).expect("the folder runs");
    let files: Vec<&str> = ran.iter().map(|r| r.file.as_str()).collect();
    assert_eq!(files, ["dist/test/a.wasm", "dist/test/b.wasm"]);
    assert!(ran[0].cases.is_empty());
    assert!(ran[0].failure.as_deref().unwrap().contains("/tests@2.0.0"));
    assert_eq!(ran[1].failure, None);
    assert_eq!(ran[1].cases[2], case("reads-the-fake", None));
    let filtered = cases::folder(&d, Some("pass")).unwrap();
    assert_eq!(filtered[1].cases, [case("pass", None)]);
}

#[test]
fn a_folder_with_no_manifest_that_reads_or_no_test_runs_nothing_and_says_why() {
    let none = plugin(r#""product""#, &[]);
    let why = cases::folder(&none, None).unwrap_err();
    assert!(why.contains("holds no test"), "{why}");
    std::fs::write(none.join("tehas-plugin.json"), "{").unwrap();
    let why = cases::folder(&none, None).unwrap_err();
    assert!(why.contains("tehas-plugin.json"), "{why}");
    let weather = plugin(r#""weather""#, &[("a.wasm", "(component)")]);
    assert!(cases::folder(&weather, None).is_err());
    let d = tehas_core::testdir::TestDir::new("plugin-test-empty");
    assert!(cases::folder(&d, None).is_err());
}

#[test]
fn a_test_reached_through_a_link_does_not_run() {
    let d = plugin(r#""product""#, &[]);
    let real = d.join("real.wasm");
    std::fs::write(&real, include_str!("../cases/cases.wat")).unwrap();
    std::os::unix::fs::symlink(&real, d.join("dist/test/a.wasm")).unwrap();
    let ran = cases::folder(&d, None).unwrap();
    assert_eq!(ran[0].failure.as_deref(), Some("not a regular file"));
}
