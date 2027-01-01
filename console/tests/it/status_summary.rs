//! What tehas status prints of the health file tehasbot status wrote: the
//! lines of the summary, the object of --json and the holds on a factory.

use crate::common;

use common::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tehas_core::home::State;
use tehas_core::time::{iso, now};
use tehas_ports::{Act, Mark, State as SiteState};

/// The drained status asks the operator's site for every read: a served
/// fake answers from the pages the reset planted.
fn arm_site(w: &World) {
    let site = served_world();
    let marks = [
        Mark::Act(Act::Approve),
        Mark::Act(Act::Approve),
        Mark::State(SiteState::AwaitingMerge),
        Mark::State(SiteState::NeedsPerson),
    ];
    for (n, m) in [3u64, 4, 5, 6].into_iter().zip(marks) {
        site.clone()
            .ticket(n, |t| t.title("t").text("Words.").mark(m.clone()));
    }
    let _st = w.serve(site);
}

/// `$status && $summary <words>`, the two outputs as one.
fn status_then(w: &World, words: &[&str]) -> Run {
    let s = w.status();
    if s.rc != 0 {
        return s;
    }
    let r = w.summary(words);
    let out = [s.out, r.out]
        .into_iter()
        .filter(|o| !o.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Run { rc: r.rc, out }
}

/// A JSON file of live/, changed in place.
fn edit(w: &World, name: &str, f: impl FnOnce(&mut Value)) {
    let mut v = w.live_json(name);
    assert!(v.is_object(), "no {name}");
    f(&mut v);
    fs::write(w.live_file(name), v.to_string()).unwrap();
}

fn health_time(w: &World, time: Value) {
    edit(w, "health.json", |v| v["time"] = time);
}

/// What the dispatcher's last poll wrote of the demand: `waiting`, the oldest
/// accepted `oldest` seconds ago, which tehas status counts, and the file
/// written `age` seconds ago, which tehasbot judges on the real clock.
fn demand(w: &World, waiting: u64, oldest: i64, age: i64) {
    fs::create_dir_all(&w.live).unwrap();
    let mut v = json!({"time": iso(now() - age), "waiting": waiting});
    if waiting > 0 {
        v["oldest"] = json!(iso(w.now() - oldest));
    }
    fs::write(w.live_file("demand.json"), v.to_string()).unwrap();
}

/// The files of live/ and what they hold, as `cksum ./*` tells them apart.
fn sums(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

/// The types status --json promises, for every object it prints.
#[track_caller]
fn shape(out: &str) {
    let v: Value = serde_json::from_str(out).unwrap_or_else(|e| panic!("{e}:\n{out}"));
    let null_or = |x: &Value, f: &dyn Fn(&Value) -> bool| x.is_null() || f(x);
    let checks = [
        ("api", v["api"] == 1),
        ("time", v["time"].is_string()),
        ("age", v["age"].is_number()),
        ("stale", v["stale"].is_boolean()),
        (
            "state",
            ["pass", "warn", "fail"].contains(&v["state"].as_str().unwrap_or("")),
        ),
        (
            "reasons",
            v["reasons"]
                .as_array()
                .is_some_and(|a| a.iter().all(Value::is_string)),
        ),
        (
            "paused",
            v["paused"]["local"].is_boolean() && v["paused"]["label"].is_boolean(),
        ),
        ("limit", v["limit"]["state"].is_string()),
        (
            "running",
            v["running"].as_array().is_some_and(|a| {
                a.iter()
                    .all(|x| x["issue"].is_number() && x["since"].is_string())
            }),
        ),
        (
            "planning",
            v["planning"].as_array().is_some_and(|a| {
                a.iter()
                    .all(|x| x["issue"].is_number() && x["turn"].is_number())
            }),
        ),
        (
            "demand",
            null_or(&v["demand"], &|d| d["waiting"].is_number()),
        ),
        (
            "hold",
            null_or(&v["hold"], &|h| {
                h["why"].is_string() && h["text"].is_string()
            }),
        ),
        ("room", null_or(&v["room"], &Value::is_object)),
    ];
    for (key, ok) in checks {
        assert!(ok, "{key} is not of the promised shape:\n{out}");
    }
}

fn field(v: &Value, keys: &[&str]) -> Value {
    keys.iter()
        .map(|k| (k.to_string(), v[*k].clone()))
        .collect()
}

#[test]
fn summary_a_health_file_older_than_ten_minutes_is_not_believed_exit_3() {
    let w = World::new("summary-old");
    arm_site(&w);
    w.status();
    health_time(&w, json!(iso(w.now() - 3 * 3600)));
    let r = w.summary(&[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "factory   stale: the dispatcher last reported 3 h ago",
    );
    has(&r.out, "It said pass: Idle, taking work.");
    has(&r.out, "queue     2 in line");
}

#[test]
fn summary_nine_minutes_old_is_still_believed() {
    let w = World::new("summary-nine");
    arm_site(&w);
    w.status();
    health_time(&w, json!(iso(w.now() - 9 * 60)));
    let r = w.summary(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "factory   pass: Idle, taking work. (9 min ago)");
}

/// A debug build refuses a test clock that is no Unix time; a release build
/// never reads the variable.
#[test]
fn a_test_clock_that_is_no_unix_time_stops_a_debug_build_and_a_release_build_ignores_it() {
    let w = World::new("bad-clock");
    arm_site(&w);
    w.status();
    for cmd in ["tehas status", "tehas status --json"] {
        let r = w.sh(&format!(
            "TEHAS_STORE_TEST_NOW=soon {}",
            root().join("bin").join(cmd).display()
        ));
        if cfg!(debug_assertions) {
            assert_eq!(r.rc, 64, "{cmd}: {}", r.out);
            let name: Vec<&str> = cmd.split(' ').take(2).collect();
            has(
                &r.out,
                &format!(
                    "{}: TEHAS_STORE_TEST_NOW is not a Unix time",
                    name.join(" ")
                ),
            );
        } else {
            assert_eq!(r.rc, 0, "{cmd}: {}", r.out);
        }
    }
}

#[test]
fn summary_a_time_that_cannot_be_read_counts_as_old() {
    let w = World::new("summary-unread");
    arm_site(&w);
    w.status();
    health_time(&w, json!("yesterday"));
    let r = w.summary(&[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "factory   stale: the dispatcher last reported at an unknown time",
    );
}

#[test]
fn summary_no_snapshot_yet_fails_exit_3_with_the_reason() {
    let w = World::new("summary-no-snapshot");
    arm_site(&w);
    let h = w.health();
    let r = w.summary(&[]);
    let out = format!("{}\n{}", h.out, r.out);
    assert_eq!(r.rc, 3, "{out}");
    has(&out, "factory   fail: No queue snapshot yet");
    has(&out, "queue     no snapshot yet");
}

#[test]
fn summary_no_health_file_is_exit_3_with_one_line_and_nothing_is_written() {
    let w = World::new("summary-no-health");
    arm_site(&w);
    let r = w.summary(&[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        &format!(
            "tehas status: no health file at {} yet",
            w.live_file("health.json").display()
        ),
    );
    assert!(!w.live.exists());
}

#[test]
fn summary_a_health_file_that_is_not_json_is_the_same() {
    let w = World::new("summary-not-json");
    arm_site(&w);
    fs::create_dir_all(&w.live).unwrap();
    fs::write(w.live_file("health.json"), "not json\n").unwrap();
    let r = w.summary(&[]);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "no health file");
}

#[test]
fn summary_reads_nothing_but_the_health_file_no_settings_no_gh_no_write() {
    let w = World::new("summary-reads");
    arm_site(&w);
    w.status();
    w.clear_calls();
    w.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let before = sums(&w.live);
    let r = w.summary(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "settings were read");
    w.no_gh_ran();
    assert_eq!(sums(&w.live), before);
}

#[test]
fn summary_takes_no_argument_but_json() {
    let w = World::new("summary-args");
    arm_site(&w);
    let r = w.summary(&["--jsn"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas status [--json]");
    let r = w.summary(&["--json", "--json"]);
    assert_eq!(r.rc, 64, "{}", r.out);
}

#[test]
fn status_json_a_fresh_idle_factory_one_object_of_the_promised_shape() {
    let w = World::new("json-idle");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let objects = serde_json::Deserializer::from_str(&r.out)
        .into_iter::<Value>()
        .count();
    assert_eq!(objects, 1, "{}", r.out);
    shape(&r.out);
    let v = json_of(&r);
    assert_eq!(
        field(
            &v,
            &[
                "state",
                "stale",
                "reasons",
                "paused",
                "limit",
                "running",
                "runningKnown",
                "demand",
                "hold"
            ]
        ),
        json!({"state":"pass","stale":false,"reasons":[],"paused":{"local":false,"label":false},"limit":{"state":"none"},"running":[],"runningKnown":true,"demand":{"waiting":0},"hold":null})
    );
    assert!(v["age"].as_f64().unwrap() < 60.0, "{v}");
}

#[test]
fn status_json_a_read_only_instance_says_so_the_snapshot_lists_what_its_starts_left_and_no_other_instance_has_the_key(
) {
    let w = World::new("json-read-only");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    let r = status_then(&w, &["--json"]);
    assert_eq!(json_of(&r)["readOnly"], Value::Null);
    assert_eq!(w.live_json("status.json")["readOnly"], Value::Null);
    w.reset();
    // The reset takes the served site's evidence away with the rest of the
    // run variables: arm it again for the read-only runs.
    arm_site(&w);
    demand(&w, 0, 0, 30);
    w.minimal(&["TEHAS_READ_ONLY=1"]);
    // The workspace of #7, beside TEHAS_WORK_DIR, the default <home>/work/widget.
    w.home_file(
        w.at().state(State::ReadOnly).join("7.json"),
        "{\"issue\":7,\"how\":\"cycle\",\"at\":\"2026-11-06T10:00:00Z\"}\n",
    );
    w.home_file(
        "work/widget-7/.git/tehas-read-only-pr.md",
        "# Fix the thing\n\nBranch: feature/issue-7\n\nThe body.\n",
    );
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    shape(&r.out);
    assert_eq!(json_of(&r)["readOnly"], true);
    let s = w.live_json("status.json");
    assert_eq!(
        field(&s["readOnly"]["starts"][0], &["issue", "how", "change"]),
        json!({"how":"cycle","issue":7,"change":{"body":"The body.","branch":"feature/issue-7","title":"Fix the thing"}})
    );
    assert_eq!(s["readOnly"]["on"], true);
}

#[test]
fn status_json_the_demand_with_how_long_the_oldest_has_waited() {
    let w = World::new("json-demand");
    arm_site(&w);
    demand(&w, 2, 5400, 30);
    let r = status_then(&w, &["--json"]);
    let v = json_of(&r);
    assert_eq!(v["demand"]["waiting"], 2);
    let wait = v["demand"]["oldestWait"].as_f64().unwrap();
    assert!((5400.0..5460.0).contains(&wait), "{v}");
}

#[test]
fn status_a_hold_on_refreshes_is_in_the_demand_and_in_the_text() {
    let w = World::new("refresh-hold");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    let hold = "the pi-rukas in the sandbox image does not take --continue-pr";
    edit(&w, "demand.json", |v| v["refreshHold"] = json!(hold));
    let r = status_then(&w, &["--json"]);
    assert_eq!(json_of(&r)["demand"]["refreshHold"], hold);
    shape(&r.out);
    let r = status_then(&w, &[]);
    has(&r.out, &format!("refresh   held: {hold}"));
}

#[test]
fn status_issues_tehas_blocked_holds_by_the_label_alone_are_in_the_demand_and_in_the_text() {
    let w = World::new("label-alone");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    edit(&w, "demand.json", |v| v["labelAlone"] = json!([7, 9]));
    let r = status_then(&w, &["--json"]);
    assert_eq!(json_of(&r)["demand"]["labelAlone"], json!([7, 9]));
    shape(&r.out);
    let r = status_then(&w, &[]);
    has(
        &r.out,
        "blocked   by the label alone, no blockers named: #7, #9.",
    );
}

#[test]
fn status_no_hold_on_refreshes_no_line_and_no_field() {
    let w = World::new("no-refresh-hold");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    let r = status_then(&w, &[]);
    lacks(&r.out, "refresh   ");
    let r = w.summary(&["--json"]);
    let d = &json_of(&r)["demand"];
    assert!(d.is_object(), "{d}");
    assert!(d.get("refreshHold").is_none(), "{d}");
    assert!(d.get("labelAlone").is_none(), "{d}");
}

#[test]
fn status_json_no_demand_from_the_last_ten_minutes_is_null() {
    let w = World::new("json-old-demand");
    arm_site(&w);
    demand(&w, 2, 5400, 700);
    let r = status_then(&w, &["--json"]);
    assert_eq!(json_of(&r)["demand"], Value::Null);
    shape(&r.out);
}

#[test]
fn status_json_a_busy_factory_lists_its_running_cycles() {
    let w = World::new("json-busy");
    arm_site(&w);
    w.cycle(true, "running", "develop");
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let v = json_of(&r);
    let running: Vec<Value> = v["running"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| json!({"issue": x["issue"], "step": x["progress"]["step"]}))
        .collect();
    assert_eq!(Value::from(running), json!([{"issue":12,"step":"develop"}]));
    let since = v["running"][0]["since"].as_str().unwrap();
    assert_eq!(
        jq("fromdateiso8601 | type", &json!(since).to_string()),
        "\"number\""
    );
    shape(&r.out);
}

// Harm: a factory with a cycle that has just begun is told as idle, and is
// updated or stopped under it.
#[test]
fn a_cycle_on_record_that_was_not_heard_from_yet_is_running() {
    let w = World::new("json-begun");
    arm_site(&w);
    let r = w.store_locked(12, &["cycle-start", "12", "--by-hand"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let r = status_then(&w, &[]);
    has(&r.out, "#12 running, step starting, started ");
    let r = w.summary(&["--json"]);
    shape(&r.out);
    let v = json_of(&r);
    assert_eq!(v["runningKnown"], true);
    let rows = v["running"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{v}");
    let row = &rows[0];
    assert_eq!(row["issue"], 12);
    assert_eq!(row["status"], "running");
    assert_eq!(row["progress"]["step"], "starting");
    assert!(
        row["since"].is_string() && row.get("updatedAt").is_none(),
        "{row}"
    );
}

#[test]
fn status_json_a_held_factory_says_why_and_the_room_under_each_cap() {
    let w = World::new("json-held");
    arm_site(&w);
    w.held(
        "count",
        "holding: 1 cycles are running (limit 1)",
        json!(0),
        json!(3),
    );
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let v = json_of(&r);
    assert_eq!(
        v["hold"],
        json!({"why":"count","text":"holding: 1 cycles are running (limit 1)"})
    );
    assert_eq!(v["room"], json!({"cycles":0,"maxAwaiting":3,"slice":3}));
    shape(&r.out);
}

/// A gate whose runs finished without saying they passed holds the same way
/// as a red branch, under a word of its own: the one tells a person to fix
/// the branch, the other to name the right check.
#[test]
fn status_an_unknown_gate_is_the_hold_in_the_text_and_in_json() {
    let w = World::new("unknown-gate");
    arm_site(&w);
    demand(&w, 0, 0, 30);
    let text = r#"holding: the check "build / verify (linux)" on main at 0123456789ab finished without saying it passed: cycles start"#;
    w.held("unknown-gate", text, json!(1), json!(3));
    let r = status_then(&w, &[]);
    has(
        &r.out,
        r#"slice     holding: the check "build / verify (linux)" on main at 0123456789ab"#,
    );
    let r = status_then(&w, &["--json"]);
    assert_eq!(
        json_of(&r)["hold"],
        json!({"why":"unknown-gate","text":text})
    );
}

#[test]
fn status_a_red_branch_is_the_hold_in_the_text_and_in_json() {
    for text in [
        "holding: main is red at 0123456789ab",
        "holding: main is red at 0123456789ab: red when last read, at 2026-10-17T13:00:00Z; not readable since: the last read failed. It holds until main has a new commit or the check can be read",
    ] {
        let w = World::new("red");
        arm_site(&w);
        w.held("red", text, json!(1), json!(3));
        let r = status_then(&w, &[]);
        has(&r.out, &format!("slice     {text} ("));
        let r = status_then(&w, &["--json"]);
        assert_eq!(json_of(&r)["hold"], json!({"why":"red","text":text}));
    }
}

#[test]
fn status_json_room_the_last_poll_did_not_read_is_left_out() {
    let w = World::new("json-room");
    arm_site(&w);
    w.held("", "", json!(1), Value::Null);
    let r = status_then(&w, &["--json"]);
    let v = json_of(&r);
    assert_eq!(v["hold"], Value::Null);
    assert_eq!(v["room"], json!({"cycles":1,"slice":3}));
}

#[test]
fn status_json_a_paused_factory_by_the_flag_is_held_by_the_pause() {
    let w = World::new("json-paused");
    arm_site(&w);
    w.home_file(
        w.at().state(State::Pause),
        r#"{"by":"boss","at":"2026-10-15T10:00:00Z","reason":"waiting for the gate"}"#,
    );
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let v = json_of(&r);
    assert_eq!(
        json!([v["state"], v["paused"], v["hold"]["why"]]),
        json!(["warn", {"local":true,"label":false}, "pause"])
    );
    has(v["hold"]["text"].as_str().unwrap(), "waiting for the gate");
    lacks(&r.out, "boss");
    assert_eq!(v["reasons"].as_array().unwrap().len(), 1);
    shape(&r.out);
}

#[test]
fn status_json_a_failed_cycle_is_exit_3_as_the_text_is() {
    let w = World::new("json-failed");
    arm_site(&w);
    w.cycle(false, "aborted", "develop");
    let r = status_then(&w, &["--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    let v = json_of(&r);
    assert_eq!(v["state"], "fail");
    has(v["reasons"][0].as_str().unwrap(), "#12 ended as aborted");
}

#[test]
fn status_json_a_stale_health_file_is_exit_3_and_says_so() {
    let w = World::new("json-stale");
    arm_site(&w);
    w.status();
    health_time(&w, json!(iso(w.now() - 3 * 3600)));
    let r = w.summary(&["--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    let v = json_of(&r);
    assert_eq!(v["stale"], true);
    assert!(v["age"].as_f64().unwrap() >= 10800.0, "{v}");
    shape(&r.out);
}

#[test]
fn status_json_no_health_file_is_exit_3_with_nothing_on_standard_output() {
    let w = World::new("json-no-health");
    arm_site(&w);
    let r = w.sh(&format!("{} --json 2>/dev/null", w.summary_cmd()));
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn status_json_reads_nothing_but_the_health_file_no_settings_no_gh_no_write() {
    let w = World::new("json-reads");
    arm_site(&w);
    demand(&w, 1, 60, 30);
    w.status();
    w.clear_calls();
    w.instance(&[r#"echo "settings were read" >&2; exit 9"#]);
    let before = sums(&w.live);
    let r = w.summary(&["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "settings were read");
    w.no_gh_ran();
    assert_eq!(sums(&w.live), before);
}
