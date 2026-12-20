//! How a cycle calls the analytics program, and when it stays silent about it.

mod common;

use common::{has, lacks, World};
use regex::Regex;
use serde_json::{json, Value};
use std::time::Instant;
use tehas_core::testing::DOCKER_BIN;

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

const RUKAS: &str = "0123456789abcdef0123456789abcdef01234567";

/// The calls, without the facts file's name, which is new each time.
fn analytics_calls(w: &World) -> String {
    let re = Regex::new(r" --facts [^ ]*").unwrap();
    re.replace_all(w.calls("analytics").trim_end(), "")
        .to_string()
}

/// The calls of a cycle whose run has no image and met no kill.
const PLAIN: &str = "run 7 --oom 0 --forks 0\nevent 7 ended";

#[test]
fn the_run_in_analytics_carries_when_its_image_was_built_as_docker_says_of_the_id_on_record() {
    let w = World::new("an-image");
    analytics_stub(&w, "");
    let id = image_id();
    w.fx("image.label", "2026-10-29T14:44:16.123456789Z\n");
    w.work(&format!(
        r#""$T/store-bin" cycle-image 7 --attempt "$TEHAS_CYCLE_ATTEMPT" --image {id} >/dev/null; exit 2"#
    ));
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        analytics_calls(&w).lines().next().unwrap(),
        format!(
            "run 7 --image {id} --image-built 2026-10-29T14:44:16.123456789Z --oom 0 --forks 0"
        )
    );
    has(
        &w.calls(DOCKER_BIN),
        &format!("image inspect --format {{{{.Created}}}} {id}"),
    );
}

#[test]
fn the_cycle_records_its_run_and_its_end_in_analytics_after_the_history_line_with_what_it_read_and_removed(
) {
    let w = World::new("an-run");
    analytics_stub(&w, "");
    let id = image_id();
    w.work(&format!(
        r#""$T/store-bin" cycle-image 7 --attempt "$TEHAS_CYCLE_ATTEMPT" --image {id} --rukas {RUKAS} >/dev/null
echo 3 >"$T_CYCLES/7.oom"; echo 2 >"$T_CYCLES/7.forks"; exit 2"#
    ));
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        analytics_calls(&w),
        format!("run 7 --image {id} --rukas-image {RUKAS} --oom 3 --forks 2\nevent 7 ended")
    );
    assert_eq!(w.calls("analytics.moment"), "1 early\n1 early\n");
    let f = facts(&w);
    let l = &f["line"];
    assert_eq!(
        json!([
            l["rc"],
            l["status"],
            l["how"],
            l["parked"],
            f["attempt"],
            f["rukas"]
        ]),
        json!([2, "unknown", "hand", true, 1, RUKAS])
    );
    let h = w.history0();
    assert_eq!(
        json!([h["rc"], h["status"], h["how"], h["parked"]]),
        json!([2, "unknown", "hand", true])
    );
    lacks(&r.out, "analytics");
}

#[test]
fn an_option_with_no_value_is_left_out_of_the_run() {
    let w = World::new("an-novalue");
    analytics_stub(&w, "");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.run7();
    assert_eq!(analytics_calls(&w), PLAIN);
}

#[test]
fn a_cycle_stopped_by_a_signal_is_recorded_too() {
    let mut w = World::new("an-signal");
    analytics_stub(&w, "");
    // The TERM goes to the supervisor, which passes it on: this tehas work
    // ends on the one it is sent, and by itself only long after.
    w.work(
        r#"trap 'echo passed on >>"$T/calls/term"; exit 143' TERM
kill -TERM "$PPID"
for _ in $(seq 600); do sleep 0.1; done
exit 1"#,
    );
    let world = common::site_of(&w);
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("term"), "passed on\n");
    has(&r.out, "done #7 rc=143 ");
    let said: Vec<_> = world.wrote().into_iter().map(|x| x.what).collect();
    has(&common::said(&said), "note: Tehas cycle stopped");
    assert!(!w.row(&["cycle-show", "7"])["cycle"]["ended_at"].is_null());
    assert_eq!(analytics_calls(&w), PLAIN);
    // A stop leaves little time: the status waits for the next poll.
    assert_eq!(w.calls("fake-status"), "");
}

#[test]
fn a_start_that_never_ran_gives_analytics_the_approval_it_used_though_the_record_goes_with_the_report(
) {
    let mut w = World::new("an-never");
    w.env("TEHAS_CYCLE_FROM", "unit");
    analytics_stub(&w, "");
    // 2026-01-01T00:00:00Z
    w.approve("alice", "approved", 1_767_225_600, &[]);
    w.work("exit 4");
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let f = facts(&w);
    assert_eq!(
        json!([f["approval"]["at"], f["approval"]["how"]]),
        json!(["2026-01-01T00:00:00Z", "approved"])
    );
    assert_eq!(w.row(&["approval-current", "7"])["current"], Value::Null);
}

#[test]
fn with_tehas_analytics_off_the_cycle_calls_no_analytics() {
    // The console gives the cycle what instance.env says.
    let mut w = World::new("an-off");
    analytics_stub(&w, "");
    w.env("TEHAS_ANALYTICS", "off");
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("analytics"), "");
    // The end is on record all the same.
    assert_eq!(w.history0()["status"], "unknown");
}

#[test]
fn a_host_without_the_analytics_program_is_silent() {
    let w = World::new("an-none");
    assert!(!w.home.join("libexec/analytics").exists());
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "analytics");
}

/// What a handoff wrote to the site: its run on a world `setup` changed.
fn handed_off(name: &str, setup: impl Fn(&mut World)) -> (World, common::Run, String) {
    let mut w = World::new(name);
    w.ended("handoff", "commit-pr", "feature/x", "");
    setup(&mut w);
    let world = common::site_of(&w);
    let served = w.serves(&world);
    let r = w.run7();
    drop(served);
    let all: Vec<_> = world.wrote().into_iter().map(|x| x.what).collect();
    // The minutes a run took may differ from one run to the next.
    let mins = Regex::new(r"\d+ min").unwrap();
    let said = mins.replace_all(&common::said(&all), "N min").to_string();
    (w, r, said)
}

#[test]
fn a_failing_analytics_is_a_warning_and_the_cycle_is_reported_as_without_it() {
    let (_, _, without) = handed_off("an-without", |_| {});
    let (w, r, said) = handed_off("an-failing", |w| analytics_stub(w, "exit 70"));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "WARN analytics run: exit 70");
    has(&r.out, "WARN analytics event: exit 70");
    has(&r.out, "done #7 rc=10 status=handoff");
    has(&said, "note: ");
    assert_eq!(said, without);
    assert_eq!(w.calls("fake-status").lines().count(), 1);
    let rows = &w.row(&["history-show", "7"])["rows"];
    assert_eq!(rows.as_array().unwrap().len(), 1);
}

#[test]
fn an_analytics_that_hangs_is_cut_off_and_the_cycle_is_reported() {
    let mut w = World::new("an-hangs");
    // Far past any wait of a slow machine, so the bound alone ends it.
    analytics_stub(&w, "exec sleep 300");
    w.env("TEHAS_ANALYTICS_WAIT", "1");
    let before = Instant::now();
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(before.elapsed().as_secs() < 150, "{:?}", before.elapsed());
    // GNU timeout reports the TERM as 124; uutils reports the kill that
    // follows as 137.
    for sub in ["run", "event"] {
        let re = Regex::new(&format!("WARN analytics {sub}: exit (124|137)")).unwrap();
        assert!(re.is_match(&r.out), "no cut said for {sub}: {}", r.out);
    }
    has(&r.out, "done #7 ");
    assert_eq!(w.calls("fake-status").lines().count(), 1);
}
