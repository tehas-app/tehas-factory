//! The contract of tehas status --json. api/status.schema.json says what the
//! object holds. The samples beside it, api/status.busy.json,
//! api/status.quiet.json, api/status.readonly.json, api/status.pushfault.json,
//! api/status.limit-changed.json (the limit changed after the health file was
//! written), api/status.lab.json (TEHAS_TEST_FEATURES set on a lab build),
//! api/status.harness-unknown.json (a harness none of whose values can be
//! read: all six null, never left out), api/status.cycles-unread.json (not
//! every running cycle could be read) and api/status.starting.json (a cycle that
//! has begun and not reported yet), are what
//! console status json (console/src/status.rs) makes of the health files in
//! test/fixtures/status-json/, with the previews' list beside one of them and
//! the limit's file beside two, at a fixed time. A program that
//! reads the object copies the samples into its own tests, so a change here is
//! a change for it: docs/specs/2026-10-24-status-json-contract.md.
//!
//! To write the samples again after a change to the object:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test status_contract

use crate::common;

use common::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::{Duration, SystemTime};
use tehas_core::home::{Live, State};
use tehas_core::testdir::TestDir;

/// 2026-10-17T14:00:20Z: forty seconds after the time in the health files.
const NOW: &str = "1792245620";
const SAMPLES: &[&str] = &[
    "busy",
    "limit-changed",
    "quiet",
    "readonly",
    "pushfault",
    "lab",
    "harness-unknown",
    "cycles-unread",
    "starting",
];

fn api(name: &str) -> PathBuf {
    root().join("api").join(name)
}

fn fixtures() -> PathBuf {
    root().join("test/fixtures/status-json")
}

fn schema_file() -> PathBuf {
    api("status.schema.json")
}

fn sample_file(name: &str) -> String {
    maybe_write();
    read(&api(&format!("status.{name}.json")))
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

/// The limit's file of a sample at `to`; none for a sample without one.
fn put_limit(name: &str, to: &Path) {
    let _ = fs::remove_file(to);
    let from = fixtures().join(format!("{name}.limit.json"));
    if from.exists() {
        fs::copy(from, to).unwrap();
    }
}

/// The sample as the console makes it, as committed.
fn sample(name: &str) -> String {
    let dir = TestDir::new(&format!("status-sample-{name}"));
    let limit = dir.join("limit.json");
    put_limit(name, &limit);
    let out = Command::new(env!("CARGO_BIN_EXE_console"))
        .args(["status", "json"])
        .arg(fixtures().join(format!("{name}.health.json")))
        .args([NOW, "--limit"])
        .arg(&limit)
        .output()
        .unwrap();
    // The newline jq_checked trims: the file's text ends with it.
    format!(
        "{}\n",
        jq_checked(&["."], &String::from_utf8_lossy(&out.stdout))
    )
}

/// The samples are written again once per run when TEHAS_SAMPLES_WRITE asks.
fn maybe_write() {
    static WRITE: Once = Once::new();
    WRITE.call_once(|| {
        if std::env::var_os("TEHAS_SAMPLES_WRITE").is_some_and(|v| !v.is_empty()) {
            for name in SAMPLES {
                fs::write(api(&format!("status.{name}.json")), sample(name)).unwrap();
            }
        }
    });
}

/// The lines test/schema.jq prints for `value` against the schema at `schema`.
fn check_with(schema: &Path, value: &str) -> String {
    jq_checked(
        &[
            "-r",
            "--slurpfile",
            "schema",
            &schema.to_string_lossy(),
            "-f",
            &root().join("test/schema.jq").to_string_lossy(),
        ],
        value,
    )
}

fn check(value: &str) -> String {
    check_with(&schema_file(), value)
}

/// A sample with a jq change made to it.
fn bad(name: &str, filter: &str) -> String {
    jq(filter, &sample_file(name))
}

/// Every field the schema names, as a path: paused.local, running.step.
fn schema_paths() -> BTreeSet<String> {
    fn walk(v: &Value, prefix: &str, out: &mut BTreeSet<String>) {
        let Some(props) = v.get("properties").and_then(Value::as_object) else {
            return;
        };
        for (k, p) in props {
            let q = format!("{prefix}{k}");
            out.insert(q.clone());
            walk(p.get("items").unwrap_or(p), &format!("{q}."), out);
        }
    }
    let mut out = BTreeSet::new();
    walk(&json(&read(&schema_file())), "", &mut out);
    out
}

/// The paths of a value by its keys alone, indexes left out: running.step.
fn held_paths(v: &Value, prefix: &[String], out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let mut p = prefix.to_vec();
                p.push(k.clone());
                out.insert(p.join("."));
                held_paths(x, &p, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                if !prefix.is_empty() {
                    out.insert(prefix.join("."));
                }
                held_paths(x, prefix, out);
            }
        }
        _ => {}
    }
}

#[test]
fn api_status_name_json_is_what_the_console_makes_of_name_health_json() {
    for name in SAMPLES {
        assert_eq!(
            sample_file(name),
            sample(name),
            "{name}: the code prints another object; check the change is only an addition, then write the samples again"
        );
    }
}

#[test]
fn api_status_name_json_fits_the_schema() {
    for name in SAMPLES {
        assert_eq!(check(&sample_file(name)), "", "{name}");
    }
}

#[test]
fn tehas_status_json_prints_what_the_sample_holds_but_for_the_clock() {
    let w = World::new("contract-samples");
    fs::create_dir_all(&w.live).unwrap();
    let clockless = "del(.age, .stale, .runningKnown, .demand.oldestWait?)";
    for name in SAMPLES {
        fs::copy(
            fixtures().join(format!("{name}.health.json")),
            w.live_file("health.json"),
        )
        .unwrap();
        let to = w.live_file("previews.json");
        let _ = fs::remove_file(&to);
        let from = fixtures().join(format!("{name}.previews.json"));
        if from.exists() {
            fs::copy(from, to).unwrap();
        }
        let to = w.live_file("status.json");
        let _ = fs::remove_file(&to);
        let from = fixtures().join(format!("{name}.status.json"));
        if from.exists() {
            fs::copy(from, to).unwrap();
        }
        put_limit(name, &w.at().state(State::Limit));
        let r = w.summary(&["--json"]);
        // The health file is days old: stale, so the exit status is 3.
        assert_eq!(r.rc, 3, "{name}: {}", r.out);
        assert_eq!(jq("has(\"runningKnown\")", &r.out), "false", "{name}");
        assert_eq!(
            jq(clockless, &r.out),
            jq(clockless, &sample_file(name)),
            "{name}"
        );
    }
}

#[test]
fn a_queue_file_that_cannot_be_read_or_parsed_leaves_its_fields_out_like_no_file() {
    // The queue's own file beside the health file is read and parsed by one
    // fallible step (#4029): an unreadable file, one that is not valid JSON
    // and one that is not there all leave the lists, their links and the
    // resources word out, with no word said and the same answer as before.
    let w = World::new("contract-queue-file");
    fs::create_dir_all(&w.live).unwrap();
    fs::copy(
        fixtures().join("busy.health.json"),
        w.live_file("health.json"),
    )
    .unwrap();
    let previews = fixtures().join("busy.previews.json");
    if previews.exists() {
        fs::copy(previews, w.live_file("previews.json")).unwrap();
    }
    let queue = w.live_file("status.json");
    let _ = fs::remove_file(&queue);
    let none = w.summary(&["--json"]);
    fs::write(&queue, "{ this is not json").unwrap();
    let corrupt = w.summary(&["--json"]);
    fs::write(&queue, "").unwrap();
    let empty = w.summary(&["--json"]);
    assert_eq!(corrupt.rc, none.rc, "{}", corrupt.out);
    assert_eq!(empty.rc, none.rc, "{}", empty.out);
    // The clock may tick between the runs; the object is otherwise the same.
    let clockless = "del(.age, .stale, .demand.oldestWait?)";
    assert_eq!(jq(clockless, &corrupt.out), jq(clockless, &none.out));
    assert_eq!(jq(clockless, &empty.out), jq(clockless, &none.out));
    let names = [
        "queued",
        "awaiting",
        "stopped",
        "completed",
        "links",
        "noResources",
        "queueTime",
    ];
    let fields = format!("[{}]", names.map(|n| format!("has(\"{n}\")")).join(","));
    let absent = "[false,false,false,false,false,false,false]";
    assert_eq!(
        jq(&fields, &corrupt.out),
        absent,
        "the corrupt file gave fields"
    );
    assert_eq!(
        jq(&fields, &none.out),
        absent,
        "busy without a queue file gave fields"
    );
    // With the fixture file the fields are there, so the runs above answer
    // for a file that cannot be read, not for a fixture that holds nothing.
    fs::copy(fixtures().join("busy.status.json"), &queue).unwrap();
    let full = w.summary(&["--json"]);
    assert_eq!(
        jq(&fields, &full.out),
        "[true,true,true,true,true,true,true]"
    );
    // The cycles' titles come from the same file and go with it.
    let titles = "[(.running[], .last) | has(\"title\")]";
    assert_eq!(jq(titles, &none.out), "[false,false,false]");
    assert_eq!(jq(titles, &corrupt.out), "[false,false,false]");
    assert_eq!(jq(titles, &full.out), "[true,false,true]");
}

#[test]
fn a_cycle_takes_its_title_from_the_first_list_of_the_queue_file_that_names_it() {
    // The dashboard shows the title of the issue beside its console, looked
    // up in the queue's own file (#3897). A row with no number of its own in
    // the lists keeps no title; a title that says nothing is no title, and
    // the next list that names the issue answers.
    let w = World::new("contract-cycle-titles");
    fs::create_dir_all(&w.live).unwrap();
    fs::copy(
        fixtures().join("busy.health.json"),
        w.live_file("health.json"),
    )
    .unwrap();
    fs::write(
        w.live_file("status.json"),
        r#"{"generatedAt":"2026-10-17T13:58:00Z",
 "running":[{"number":12,"title":""},{"number":15,"title":"Fifteen runs"}],
 "stopped":[{"number":12,"title":"Twelve stopped once"}],
 "completed":[{"number":11,"title":"Eleven closed"},{"number":15,"title":"Not this one"}]}
"#,
    )
    .unwrap();
    let r = w.summary(&["--json"]);
    assert_eq!(
        jq("[(.running[], .last) | [.issue, .title]]", &r.out),
        r#"[[12,"Twelve stopped once"],[15,"Fifteen runs"],[11,"Eleven closed"]]"#
    );
    // The title stands right after the issue, as the schema lists it.
    assert_eq!(
        jq(".last | keys_unsorted[:2]", &r.out),
        r#"["issue","title"]"#
    );
    assert_eq!(jq(".queueTime", &r.out), r#""2026-10-17T13:58:00Z""#);
    // A time that does not read as one is no time.
    fs::write(w.live_file("status.json"), r#"{"generatedAt":"soon"}"#).unwrap();
    let r = w.summary(&["--json"]);
    assert_eq!(jq("has(\"queueTime\")", &r.out), "false");
}

#[test]
fn tehas_status_json_gives_a_preview_s_address_only_while_it_serves() {
    let w = World::new("contract-previews");
    fs::create_dir_all(&w.live).unwrap();
    fs::copy(
        fixtures().join("busy.health.json"),
        w.live_file("health.json"),
    )
    .unwrap();
    // A preview whose build failed keeps the address it served at before. The
    // address is where a person tries the change, so a stale one is not given.
    w.home_file(
        w.at().live(Live::Previews),
        r#"{"generatedAt":"2026-10-17T13:58:00Z","previews":[
 {"number":31,"state":"serving","address":"https://uat-31.example.org/"},
 {"number":26,"state":"build-failed","address":"https://uat-26.example.org/"},
 {"number":25,"state":"removing","address":"https://uat-25.example.org/"}]}
"#,
    );
    let r = w.summary(&["--json"]);
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(
        jq(".previews", &r.out),
        r#"[{"number":31,"state":"serving","url":"https://uat-31.example.org/"},{"number":26,"state":"build-failed"},{"number":25,"state":"removing"}]"#
    );
}

/// The law of #5759: a limit changed after the health file was written is
/// marked, in the line and in JSON, until a poll has written health again.
#[test]
fn limit_changed_after_the_health_file_is_marked_until_the_next_poll() {
    let w = World::new("status-limit-changed");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let limit = |words: &[&str]| {
        let r = w.tehas("limit", words);
        assert_eq!(r.rc, 0, "{}", r.out);
    };
    let file = w.at().state(State::Limit);
    let set_at = || {
        let set = &json(&read(&file))["set"];
        set.as_str().unwrap().to_string()
    };
    let polled = |w: &World| {
        assert_eq!(w.status().rc, 0);
        w.summary(&[])
    };
    let line = |out: &str| {
        let own = out.lines().find(|l| l.starts_with("limit "));
        own.unwrap_or("").to_string()
    };
    assert_eq!(line(&polled(&w).out), "");

    // Set after a health file that shows none.
    limit(&["set", "--cycles", "2", "--reason", "held for alpha"]);
    let at = set_at();
    assert_eq!(
        line(&w.summary(&[]).out),
        format!("limit     read before the last change of the limit, made at {at}: none")
    );
    assert_eq!(
        json_of(&w.summary(&["--json"]))["limit"],
        json!({"state": "none", "outdated": true, "changedAt": at})
    );

    // The next health file shows it, with no mark, and the same limit set
    // again is no change.
    let now = "limit     2 cycles at once, planning on, until cleared: held for alpha";
    assert_eq!(line(&polled(&w).out), now);
    limit(&["set", "--cycles", "2", "--reason", "held for alpha"]);
    assert_eq!(line(&w.summary(&[]).out), now);
    assert_eq!(
        json_of(&w.summary(&["--json"]))["limit"],
        json!({"state": "ok", "cycles": 2, "plan": true})
    );

    // Another limit over it.
    limit(&["set", "--cycles", "1", "--reason", "held for alpha"]);
    let at = set_at();
    assert_eq!(
        line(&w.summary(&[]).out),
        format!("limit     read before the last change of the limit, made at {at}: 2 cycles at once, planning on, until cleared: held for alpha")
    );

    // Another program renews that limit every minute: the change keeps its
    // time, whatever the file's own is.
    limit(&[
        "set",
        "--cycles",
        "1",
        "--for",
        "300",
        "--reason",
        "held for alpha",
    ]);
    let touched = SystemTime::now() + Duration::from_secs(3600);
    let held = fs::File::options().append(true).open(&file).unwrap();
    held.set_modified(touched).unwrap();
    assert_eq!(
        json_of(&w.summary(&["--json"]))["limit"],
        json!({"state": "ok", "cycles": 2, "plan": true, "outdated": true, "changedAt": at})
    );

    // A cleared limit leaves no file, and so no time.
    limit(&["clear"]);
    assert_eq!(
        line(&w.summary(&[]).out),
        "limit     read before the last change of the limit: 2 cycles at once, planning on, until cleared: held for alpha"
    );
    assert_eq!(
        json_of(&w.summary(&["--json"]))["limit"],
        json!({"state": "ok", "cycles": 2, "plan": true, "outdated": true})
    );
    let r = polled(&w);
    assert_eq!(line(&r.out), "");
    assert_eq!(
        json_of(&w.summary(&["--json"]))["limit"],
        json!({"state": "none"})
    );
}

/// An industry sets the same limit each minute with a later end, and a poll
/// runs every other: nobody changed the limit, so nothing says it, save when
/// the poll read it as expired and it is in force again.
#[test]
fn a_limit_renewed_between_two_polls_is_not_marked() {
    let w = World::new("status-limit-renewed");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let renew = |seconds: &str| {
        let words = ["--cycles", "2", "--for", seconds, "--reason", "shared"];
        let r = w.tehas("limit", &[&["set"][..], &words].concat());
        assert_eq!(r.rc, 0, "{}", r.out);
    };
    let line = || {
        let out = w.summary(&[]).out;
        let own = out.lines().find(|l| l.starts_with("limit "));
        own.unwrap_or("").to_string()
    };
    renew("300");
    assert_eq!(w.status().rc, 0);
    let (shown, object) = (line(), json_of(&w.summary(&["--json"]))["limit"].clone());
    assert!(shown.starts_with("limit     2 cycles at once"), "{shown}");
    for seconds in ["360", "420", "480"] {
        renew(seconds);
        assert_eq!(line(), shown);
        assert_eq!(json_of(&w.summary(&["--json"]))["limit"], object);
    }

    // Past its end with nobody setting it, the limit is the one shown, and
    // its line names the end: no change is told.
    assert_eq!(w.status().rc, 0);
    let shown = line();
    let file = w.at().state(State::Limit);
    let out = Command::new(env!("CARGO_BIN_EXE_console"))
        .args(["status", "show"])
        .arg(w.live_file("health.json"))
        .arg((tehas_core::time::now() + 550).to_string())
        .arg("--limit")
        .arg(&file)
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&out.stdout).to_string();
    assert_eq!(out.lines().find(|l| l.starts_with("limit ")), Some(&*shown));

    // The industry was away, and a poll read the limit as expired. Its next
    // renewal puts the limit in force again: the line is untrue by then, and
    // the time the limit was set is not that of the renewal.
    fs::write(
        &file,
        r#"{"v":1,"cycles":2,"plan":true,"until":"2026-10-17T14:00:00Z","reason":"shared","set":"2026-10-17T13:00:00Z"}"#,
    )
    .unwrap();
    w.status();
    let expired =
        "expired at 2026-10-17T14:00:00Z: nothing starts until it is set again or cleared";
    assert_eq!(line(), format!("limit     {expired}"));
    renew("300");
    assert_eq!(
        line(),
        format!("limit     read before the last change of the limit: {expired}")
    );
    let object = json_of(&w.summary(&["--json"]))["limit"].clone();
    assert_eq!(object["state"], "expired");
    assert_eq!(object["outdated"], true);
    assert_eq!(object.get("changedAt"), None);
    assert_eq!(w.status().rc, 0);
    assert!(
        line().starts_with("limit     2 cycles at once"),
        "{}",
        line()
    );
}

#[test]
fn the_samples_between_them_hold_every_field_of_the_schema() {
    let mut held = BTreeSet::new();
    for name in SAMPLES {
        held_paths(&json(&sample_file(name)), &[], &mut held);
    }
    let paths = schema_paths();
    assert!(paths.len() > 10, "{paths:?}");
    // The work order of a building feature that nothing fills yet
    // (work-orders): no sample can hold it until a release fills it.
    let unfilled = BTreeSet::from([
        "running.workOrder".to_string(),
        "last.workOrder".to_string(),
    ]);
    let missing: Vec<_> = paths
        .difference(&held)
        .filter(|p| !unfilled.contains(*p))
        .cloned()
        .collect();
    assert!(missing.is_empty(), "in no sample: {missing:?}");
}

/// The work order nothing fills yet fits where the schema names it, and
/// an id of another version or case does not.
#[test]
fn a_work_order_fits_a_cycle_row_and_one_of_another_shape_does_not() {
    let set = |id: &str| format!(".running[0].workOrder = \"{id}\" | .last.workOrder = \"{id}\"");
    assert_eq!(
        check(&bad("busy", &set("018f3e2c-7a41-7d2a-9b6f-3c1d2e4f5a6b"))),
        ""
    );
    for wrong in [
        "018f3e2c-7a41-4d2a-9b6f-3c1d2e4f5a6b",
        "018F3E2C-7A41-7D2A-9B6F-3C1D2E4F5A6B",
    ] {
        let out = check(&bad("busy", &set(wrong)));
        has(&out, ".running[0].workOrder:");
        has(&out, ".last.workOrder:");
    }
}

#[test]
fn the_manual_names_every_field_of_the_schema() {
    let manual = read(&root().join("host/docs/api.md"));
    let mut unnamed = String::new();
    for path in schema_paths() {
        // paused has a row for each of its fields and none of its own; limit,
        // order, running, planning, last and starts have one row that names
        // their fields.
        let word = match path.split_once('.') {
            _ if path == "paused" => continue,
            Some((head, _))
                if ["limit", "order", "running", "planning", "last", "starts"].contains(&head) =>
            {
                head
            }
            _ => path.as_str(),
        };
        if !manual.contains(&format!("| `{word}` |")) {
            unnamed.push(' ');
            unnamed.push_str(word);
        }
    }
    assert_eq!(unnamed, "");
}

#[test]
fn the_manual_names_every_hold_why_word() {
    let manual = read(&root().join("host/docs/api.md"));
    let row = manual
        .lines()
        .find(|line| line.starts_with("| `hold.why` |"))
        .expect("api.md has no hold.why row");
    let mut missing = String::new();
    for why in tehas_core::hold::Why::ALL {
        let word = format!("`{}`", why.as_str());
        if !row.contains(&word) {
            missing.push(' ');
            missing.push_str(why.as_str());
        }
    }
    assert_eq!(missing, "");
}

#[test]
fn the_manual_names_every_word_a_start_how_carries() {
    let manual = read(&root().join("host/docs/api.md"));
    let row = manual
        .lines()
        .find(|l| l.starts_with("| `starts` |"))
        .expect("api.md has a starts row");
    for how in tehas_core::read_only::HOWS {
        assert!(
            row.contains(&format!("`{how}`")),
            "the starts row omits {how}"
        );
    }
}

#[test]
fn the_check_finds_a_field_missing_a_field_of_the_wrong_type_and_a_field_it_does_not_know() {
    let out = check(&bad(
        "busy",
        r#"del(.paused.label) | .age = "40" | .room.later = 1"#,
    ));
    has(&out, ".paused: label is missing");
    has(&out, ".age: string, not integer");
    has(&out, ".room.later: not in the schema");
}

#[test]
fn the_check_finds_a_value_out_of_its_list_under_its_minimum_or_not_a_date_time() {
    let out = check(&bad(
        "busy",
        r#".state = "later" | .demand.waiting = -1 | .running[0].since = "yesterday" | .api = 2"#,
    ));
    has(&out, r#".state: "later" is not one of"#);
    has(&out, ".demand.waiting: -1 is under 0");
    has(&out, r#".running[0].since: "yesterday" is not a date-time"#);
    has(&out, ".api: 2, not 1");
}

/// The object of the case on a running cycle's step and readOnly.
fn step_and_read_only() -> String {
    check(&bad(
        "busy",
        r#".running[0].step = "review" | .running[0].progress.zz = 1 | .readOnly = false"#,
    ))
}

#[test]
fn where_a_running_cycle_s_step_is_goes_only_under_progress_and_read_only_is_only_true() {
    let out = step_and_read_only();
    has(&out, ".running[0].step: not in the schema");
    has(&out, ".running[0].progress.zz: not in the schema");
}

#[test]
fn a_progress_with_nothing_in_it_is_left_out_never_printed_empty() {
    has(
        &check(&bad("busy", ".running[0].progress = {}")),
        ".running[0].progress: fewer than 1 properties",
    );
    // The shell case checked the object of the case before here.
    has(&step_and_read_only(), ".readOnly: false, not true");
}

#[test]
fn a_null_where_the_schema_allows_none_is_refused_and_allowed_where_it_does() {
    let out = check(&bad("busy", ".limit = null | .hold = null"));
    has(&out, ".limit: null, not object");
    lacks(&out, ".hold");
    // The answer leaves out a last that is no row the contract allows,
    // so null is not a value this field can have (#4080).
    has(
        &check(&bad("busy", ".last = null")),
        ".last: null, not object",
    );
}

/// The longest change body the answer can hold: tehas cuts it there when
/// the start left it (console/core/src/read_only.rs), and the schema now
/// says so (#4080).
#[test]
fn a_change_body_of_four_thousand_characters_is_the_longest_one() {
    let body = |n| {
        jq(
            &format!(".starts[0].change.body = \"{}\"", "x".repeat(n)),
            &sample_file("readonly"),
        )
    };
    assert_eq!(check(&body(4000)), "");
    has(
        &check(&body(4001)),
        ".starts[0].change.body: longer than 4000",
    );
}

#[test]
fn the_starts_follow_the_read_only_word_of_the_health_record() {
    // #4080: readOnly says what health says, and the table follows it
    // rather than the queue file's own word. The queue file alone brings
    // no starts, and a missing or malformed one holds no table even on a
    // read-only instance.
    let w = World::new("contract-readonly-pair");
    fs::create_dir_all(&w.live).unwrap();
    fs::copy(
        fixtures().join("readonly.health.json"),
        w.live_file("health.json"),
    )
    .unwrap();
    let queue = w.live_file("status.json");
    // A read-only instance with its queue file: the two fields are there.
    fs::copy(fixtures().join("readonly.status.json"), &queue).unwrap();
    let both = w.summary(&["--json"]);
    assert_eq!(jq(".readOnly", &both.out), "true");
    assert_eq!(jq("has(\"starts\")", &both.out), "true");
    // A queue file that is not there, and one that cannot be parsed,
    // give the same answer: the word without a table.
    fs::remove_file(&queue).unwrap();
    let none = w.summary(&["--json"]);
    fs::write(&queue, "{ this is not json").unwrap();
    let corrupt = w.summary(&["--json"]);
    let clockless = "del(.age, .stale)";
    assert_eq!(jq(clockless, &corrupt.out), jq(clockless, &none.out));
    assert_eq!(jq("has(\"starts\")", &none.out), "false");
    // The queue file's own word asks for nothing the health record
    // refuses: an ordinary instance with the read-only instance's queue
    // file left beside it says neither.
    fs::copy(
        fixtures().join("quiet.health.json"),
        w.live_file("health.json"),
    )
    .unwrap();
    fs::copy(fixtures().join("readonly.status.json"), &queue).unwrap();
    let stale = w.summary(&["--json"]);
    assert_eq!(jq("has(\"readOnly\")", &stale.out), "false");
    assert_eq!(jq("has(\"starts\")", &stale.out), "false");
}

#[test]
fn a_schema_keyword_the_check_does_not_know_is_an_error_not_passed_over() {
    let t = TestDir::new("status-contract-schema");
    let schema = t.join("schema.json");
    fs::write(
        &schema,
        jq(".properties.age.multipleOf = 10", &read(&schema_file())),
    )
    .unwrap();
    has(
        &check_with(&schema, &sample_file("busy")),
        ".age: the schema uses multipleOf, which this check does not know",
    );
}

#[test]
fn a_sample_s_words_name_no_other_program_than_tehas() {
    // A program copies the samples into its own tests, so a reason in them is
    // read as an example of what a factory says.
    let mut files: Vec<PathBuf> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let n = p.file_name().unwrap().to_string_lossy();
            n.starts_with("status.") && n.ends_with(".json")
        })
        .collect();
    files.extend(
        fs::read_dir(fixtures())
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "json")),
    );
    assert!(files.len() > SAMPLES.len());
    let named: Vec<_> = files
        .iter()
        .filter(|p| read(p).to_lowercase().contains("industry"))
        .collect();
    assert!(named.is_empty(), "{named:?}");
}
