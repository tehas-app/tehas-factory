//! How a cycle calls the analytics program, and when it stays silent about it.

mod common;

use common::World;
use serde_json::{json, Value};

fn image_id() -> String {
    format!("sha256:{}", "e".repeat(64))
}

/// The analytics program, where install.sh puts it. Each call notes how many
/// history lines the issue had and whether the status was refreshed yet, and
/// a run keeps its facts.
fn analytics_stub(w: &World, more: &str) {
    w.stub_analytics(&format!(
        r#"printf "%s %s\n" "$("$T/store-bin" history-show 7 | jq ".rows | length")" \
  "$([ -e "$T/calls/fake-status" ] && echo late || echo early)" >>"$T/calls/analytics.moment"
[ "$1 $3" != "run --facts" ] || cp "$4" "$T/calls/analytics.facts"
{more}"#
    ));
}

fn facts(w: &World) -> Value {
    serde_json::from_str(&w.calls("analytics.facts")).unwrap()
}

/// The record the shell's analytics cases ran on: alice's reply of
/// 2026-10-24T10:59:00Z, a cycle of attempt 1 that took it and holds the
/// rukas, its image and settings.
fn record(w: &World) {
    w.approve("alice", "reply", 1_792_839_540, &[]);
    w.store_locked(&["cycle-start", "7", "--rukas", "abcdef1"]);
    w.fx(
        "settings.json",
        r#"{"container": {"PI_ENSEMBLE_SUBAGENT_MODEL": "m"}, "host": {"TEHAS_WORK_TIMEOUT": "60"}, "concurrentCycles": 2}"#,
    );
    let settings = w.fx.join("settings.json").display().to_string();
    let image = image_id();
    w.store_locked(&[
        "cycle-image",
        "7",
        "--attempt",
        "1",
        "--image",
        &image,
        "--settings",
        &settings,
    ]);
}

/// `tehas-cycle after 7` for a merged reply of this attempt, with the
/// approval `tehas-cycle approved` gives it, as the supervisor passes it.
fn run_facts(w: &World, attempt: &str) -> common::Run {
    let approved = w.exec(&["approved", "7", attempt]).out;
    w.after(&[
        "--attempt",
        attempt,
        "--started",
        "840",
        "--rc",
        "0",
        "--status",
        "merged",
        "--how",
        "reply",
        "--pr",
        "https://github.com/o/r/pull/3",
        "--approved",
        &approved,
        "--oom",
        "0",
        "--forks",
        "0",
        "--signalled",
        "1",
        "--workdir",
        "/nowhere",
        "--console",
        "true",
        "--status-cmd",
        "true",
    ])
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

#[test]
fn a_fact_the_store_has_none_of_for_this_attempt_or_cannot_give_is_null() {
    let mut w = World::new("an-atnull");
    analytics_stub(&w, "");
    // The store's clock stays at the record's moment for the whole case.
    w.env("TEHAS_STORE_TEST_NOW", &unix_now().to_string());
    record(&w);
    let r = run_facts(&w, "2");
    assert_eq!(r.rc, 0, "{}", r.out);
    let f = facts(&w);
    assert_eq!(
        json!([
            f["attempt"],
            f["approval"],
            f["settings"],
            f["rukas"],
            f["line"]["status"]
        ]),
        json!([2, null, null, null, "merged"])
    );
    w.store_answers(
        "settings-view",
        1,
        "store: busy #7: the database is locked",
        0,
    );
    run_facts(&w, "1");
    let f = facts(&w);
    assert_eq!(
        json!([f["approval"]["how"], f["settings"], f["rukas"]]),
        json!(["reply", null, null])
    );
    w.store_answers(
        "approval-view",
        78,
        "store: corrupt: the file is not a database",
        0,
    );
    run_facts(&w, "1");
    let f = facts(&w);
    assert_eq!(
        json!([f["approval"], f["settings"]["concurrentCycles"]]),
        json!([null, 2])
    );
    w.store_answers_off();
    assert_eq!(w.files(&w.home.join("tmp")).len(), 0);
}
