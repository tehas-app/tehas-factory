//! Which file a park's comment sends a person to for what a cycle's driver
//! said: the driver's own, where this cycle's driver ran.

use serde_json::json;
use std::collections::BTreeMap;
use tehas_cycle::report::{report, Action, Given};
use tehas_cycle::Facts;

const LOG: &str = "/home/tehas/tehas/logs/work-7-261101-093921.jsonl";
const UNIT: &str = "the run log is `~/tehas/logs/dispatch-work-7.log` on `box`";

/// The comment of a cycle that ended with `rc`, with these files and this
/// newest log of a run.
fn said(rc: i64, files: &[(&str, &str)], log: Option<&str>) -> String {
    let files: BTreeMap<_, _> = files.iter().copied().collect();
    let mut facts = json!({"issue": 7, "repo": "acme/widget", "signalled": false,
        "home": "/home/tehas", "hostname": "box", "rc": rc, "started": 1000, "now": 2000,
        "start": {"attempt": 1}, "files": files, "record": {"cycle": {"attempt": 1}},
        "approval": {}});
    if let Some(name) = log {
        facts["run_log"] = json!({"name": name, "text": "{}\n"});
    }
    let mut asked = Given(json!({"prs": [], "attention": false}));
    let told = report(&Facts::from_json(&facts).unwrap(), &mut asked);
    let park = told.actions.iter().find_map(|a| match a {
        Action::Park(park) => Some(park.comment(false, true)),
        _ => None,
    });
    park.expect("the cycle is parked")
}

fn result() -> String {
    json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": "failed"}]}).to_string()
}

#[test]
fn a_cycle_with_a_result_names_the_file_that_holds_it() {
    let said = said(
        10,
        &[("result.json", &result()), ("runner_exit", "10\n")],
        Some(LOG),
    );
    let own = "`~/tehas/logs/work-7-261101-093921.jsonl.result.json`";
    let want = format!("{UNIT}, and what its driver said is in {own} there.");
    assert!(said.contains(&want), "{said}");
}

#[test]
fn a_cycle_with_no_result_names_the_log_of_its_driver() {
    let said = said(2, &[("runner_exit", "2\n")], Some(LOG));
    let own = "`~/tehas/logs/work-7-261101-093921.jsonl`";
    let want = format!("{UNIT}, and what its driver said is in {own} there.");
    assert!(said.contains(&want), "{said}");
}

/// The newest log can be an older run's, and then it is not named.
#[test]
fn a_start_whose_driver_did_not_run_names_the_log_of_its_unit_alone() {
    let result = result();
    let ran = &[("result.json", &*result), ("runner_exit", "10\n")][..];
    for (rc, files, log) in [
        (4, &[][..], Some(LOG)),
        (78, &[], Some(LOG)),
        (78, &[("lean-refused", "no lean\n")], Some(LOG)),
        (137, &[], Some(LOG)),
        (10, ran, None),
        (10, ran, Some("/home/tehas/tehas/logs/work-7-`x`.jsonl")),
        (
            10,
            ran,
            Some("/home/tehas/tehas/logs/work-8-261101-093921.jsonl"),
        ),
    ] {
        let said = said(rc, files, log);
        assert!(said.contains(&format!("{UNIT}.")), "{rc} {log:?}: {said}");
        assert!(!said.contains("logs/work-"), "{rc} {log:?}: {said}");
    }
}
