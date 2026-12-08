//! project-pin against a real store: the one writer of the project's id.

use crate::verbs_tests::*;
use std::path::Path;

/// The id on record after a call, null for none, and whether the call
/// changed it.
type Answer = Result<(serde_json::Value, bool), (u8, String)>;

fn pin(home: &Path, args: &[&str]) -> Answer {
    let mut all = vec!["project-pin"];
    all.extend_from_slice(args);
    call(home, &all).map(|v| (v["id"].clone(), v["changed"].as_bool().unwrap()))
}

fn kept(home: &Path) -> i64 {
    count(home, "meta WHERE key = 'project_id'")
}

#[test]
fn the_first_id_is_recorded_and_the_same_one_again_stands() {
    let home = home("project-pin");
    assert_eq!(
        pin(&home, &["--show"]).unwrap(),
        (serde_json::Value::Null, false)
    );
    assert_eq!(pin(&home, &["4001"]).unwrap(), ("4001".into(), true));
    assert_eq!(pin(&home, &["4001"]).unwrap(), ("4001".into(), false));
    assert_eq!(pin(&home, &["--show"]).unwrap(), ("4001".into(), false));
    assert_eq!(kept(&home), 1);
}

#[test]
fn another_id_is_refused_and_the_one_on_record_stays() {
    let home = home("project-pin");
    pin(&home, &["4001"]).unwrap();
    let (rc, why) = pin(&home, &["4002"]).unwrap_err();
    assert_eq!(rc, 1, "{why}");
    assert!(why.contains("not the one setup recorded"), "{why}");
    assert_eq!(pin(&home, &["--show"]).unwrap(), ("4001".into(), false));
    assert_eq!(kept(&home), 1);
}

#[test]
fn an_id_outside_its_grammar_or_both_forms_are_a_usage_error() {
    let home = home("project-pin");
    let long = "7".repeat(129);
    for args in [
        &[][..],
        &[""],
        &["has space"],
        &["tab\there"],
        &[long.as_str()],
        &["4001", "--show"],
        &["4001", "4002"],
        &["--other"],
    ] {
        let (rc, why) = pin(&home, args).unwrap_err();
        assert_eq!(rc, 64, "{args:?}: {why}");
        assert!(why.starts_with("usage project-pin:"), "{args:?}: {why}");
    }
    assert_eq!(kept(&home), 0);
    let most = "7".repeat(128);
    assert_eq!(pin(&home, &[&most]).unwrap(), (most.as_str().into(), true));
}
