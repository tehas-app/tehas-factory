// The tools against live files with planted keys that must never come out.

use crate::common;
use common::SESSIONS_SHAPE;

use mcp::snapshot::Snapshot;
use mcp::tools::{list_scoped, Dirs, Output, Scope, ToolError};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use tehas_core::testdir::TestDir;
use tehas_core::time::{iso, now};

fn live() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/live")
}

// A snapshot with no sessions, and with the days an answer names: the tools
// of the live files do not read it, and `factory_issue` answers the stage of
// issue 7 from those files alone. The tests of its runs write their own.
fn empty_snapshot() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sessions")
}

// A tool over the live files in `live`, for the tools that answer JSON.
fn call(live: &Path, name: &str, args: &Value) -> Result<Value, ToolError> {
    let dirs = Dirs {
        live: live.to_path_buf(),
        sessions: empty_snapshot(),
        logs: live.join("no-logs"),
        links: crate::common::fake_links,
    };
    match mcp::tools::call(&dirs, name, &args.clone().into())? {
        Output::Json(v) => Ok(common::conforms(name, v)),
        other => panic!("{name} gave {other:?}"),
    }
}

// A copy of the fixtures to change.
fn copy(name: &str) -> TestDir {
    let dir = TestDir::new(&format!("mcp-tools-{name}"));
    for e in std::fs::read_dir(live()).unwrap() {
        let e = e.unwrap();
        std::fs::copy(e.path(), dir.join(e.file_name())).unwrap();
    }
    dir
}

fn paths(v: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match v {
        Value::Object(m) => {
            for (k, x) in m {
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                out.insert(p.clone());
                paths(x, &p, out);
            }
        }
        Value::Array(a) => {
            for x in a {
                paths(x, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

fn key_paths(v: &Value) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    paths(v, "", &mut out);
    out
}

// The paths an outputSchema names, in the same shape as the paths of an
// answer. The five tools name no map, so their schema needs none of the
// `*` normalisation the session tools need.
fn schema_paths(s: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    if let Some(props) = s["properties"].as_object() {
        for (k, v) in props {
            let p = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            out.insert(p.clone());
            schema_paths(v, &p, out);
        }
    }
    if s["type"] == "array" {
        schema_paths(&s["items"], &format!("{prefix}[]"), out);
    }
}

// The paths of a pick spec, in the same shape: an object names its keys and
// an array names those of its items.
fn spec_paths(s: &Value, prefix: &str, out: &mut BTreeSet<String>) {
    match s {
        Value::Object(m) => {
            for (k, sub) in m {
                let p = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                out.insert(p.clone());
                spec_paths(sub, &p, out);
            }
        }
        Value::Array(a) => {
            if let Some(sub) = a.first() {
                spec_paths(sub, &format!("{prefix}[]"), out);
            }
        }
        _ => {}
    }
}

fn spec_paths_of(name: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let spec = serde_json::to_value(mcp::tools::spec_of(name).unwrap()).unwrap();
    spec_paths(&spec, "", &mut out);
    // call_held adds it to every answer, so it is not in any tool's spec.
    out.insert("api".into());
    out
}

fn schema_of(name: &str) -> Value {
    list_scoped(Scope::Full)
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == name)
        .unwrap()["outputSchema"]
        .clone()
}

const NAMES: [&str; 5] = [
    "factory_status",
    "factory_issues",
    "factory_endings",
    "factory_console",
    "factory_issue",
];

fn args(name: &str) -> Value {
    match name {
        "factory_console" | "factory_issue" => json!({"issue": 7}),
        _ => json!({}),
    }
}

// The answers a building feature reserves are each in its tool's schema,
// and each work order copies api/work-order.schema.json.
#[test]
fn each_building_answer_is_in_its_tools_schema_and_a_work_order_is_the_apis() {
    let file = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../api/work-order.schema.json"),
    )
    .unwrap();
    let def: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(def["pattern"], mcp::tools::WORK_ORDER);
    for (tool, path, feature) in mcp::tools::BUILDING_ANSWERS {
        assert_eq!(*feature, "work-orders", "{tool} {path}");
        let mut node = &schema_of(tool);
        for part in path.split('.') {
            let (key, each) = match part.strip_suffix("[]") {
                Some(k) => (k, true),
                None => (part, false),
            };
            node = &node["properties"][key];
            if each {
                node = &node["items"];
            }
        }
        assert_eq!(node["type"], def["type"], "{tool} {path}");
        assert_eq!(node["pattern"], def["pattern"], "{tool} {path}");
        let d = node["description"].as_str().unwrap_or_default();
        assert!(d.contains("nothing fills it yet"), "{tool} {path}: {d}");
    }
}

#[test]
fn the_tools_are_listed_in_order_with_their_schemas() {
    let tools = list_scoped(Scope::Full);
    let names: Vec<&str> = tools
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    let mut want = NAMES.to_vec();
    want.extend([
        "factory_sessions",
        "factory_session",
        "factory_log",
        "factory_search",
        "factory_events",
        "factory_failures",
        "factory_outcomes",
        "factory_park",
        "factory_decisions",
        "factory_disk",
    ]);
    assert_eq!(names, want);
    for t in tools.as_array().unwrap() {
        assert_eq!(t["inputSchema"]["type"], "object", "{}", t["name"]);
        assert_eq!(t["outputSchema"]["type"], "object", "{}", t["name"]);
        assert!(t["description"].as_str().unwrap().len() > 10);
    }
}

#[test]
fn no_tool_returns_a_planted_key() {
    for name in NAMES {
        let out = call(&live(), name, &args(name)).unwrap();
        let text = out.to_string();
        for bad in ["SECRET", "/home/x", "labels", "strayWords", "disk", "slice"] {
            assert!(!text.contains(bad), "{name} returned {bad}: {text}");
        }
        assert_eq!(out["api"], 1, "{name}");
    }
}

#[test]
fn status_says_the_queue_and_that_an_old_poll_is_stale() {
    let out = call(&live(), "factory_status", &json!({})).unwrap();
    assert_eq!(out["queue"]["inLine"], 2);
    assert_eq!(out["status"], "pass");
    assert_eq!(out["stale"], true);
    assert_eq!(out["cycles"][0]["issue"], 7);
    assert_eq!(out["platform"]["behind"], 0);
    assert_eq!(
        out["platform"]["commit"],
        "9b1b7dc11b73b93f7296b5f3131fcc6ef6b964e9"
    );
}

// The queue snapshot can lag the health file: a poll that could not read the
// queue still writes the health file. The answer is stale when the health
// file's `time`, the `queue.time` it counted from, or the snapshot's
// `generatedAt` is more than ten minutes old.
#[test]
fn status_is_stale_when_the_queue_snapshot_is_old_and_the_health_file_is_not() {
    let dir = copy("stale-snapshot");
    let set = |file: &str, key: &[&str], at: i64| {
        let path = dir.join(file);
        let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let (last, parents) = key.split_last().unwrap();
        let mut at_key = &mut v;
        for k in parents {
            at_key = &mut at_key[*k];
        }
        at_key[*last] = json!(iso(at));
        std::fs::write(&path, v.to_string()).unwrap();
    };
    let stale = || call(&dir, "factory_status", &json!({})).unwrap()["stale"].clone();
    let t = now();
    set("health.json", &["time"], t - 30);
    set("health.json", &["checks", "queue", "time"], t - 60);
    set("status.json", &["generatedAt"], t - 60);
    assert_eq!(stale(), false);
    // The case of the report: the health file a minute old, the snapshot
    // served beside it twelve.
    set("status.json", &["generatedAt"], t - 12 * 60);
    assert_eq!(stale(), true);
    set("status.json", &["generatedAt"], t - 60);
    set("health.json", &["checks", "queue", "time"], t - 12 * 60);
    assert_eq!(stale(), true);
    set("health.json", &["checks", "queue", "time"], t - 60);
    set("health.json", &["time"], t - 11 * 60);
    assert_eq!(stale(), true);
}

// A live file an older console left behind still has `label` and `lifted`
// in its `pause` object: the server reads the flag and the stage lists and
// must not fail on the fields a 1.4.x console wrote.
#[test]
fn status_tolerates_a_pause_object_left_by_an_old_console() {
    let dir = copy("pause-old-shape");
    let path = dir.join("status.json");
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    v["paused"] = json!(true);
    v["pause"] = json!({"flag": null, "label": false, "lifted": null});
    std::fs::write(&path, v.to_string()).unwrap();
    let out = call(&dir, "factory_status", &json!({})).unwrap();
    assert_eq!(out["status"], "pass");
}

// "why is nothing starting" is the most useful thing to say to someone
// waiting, and dispatch.json is published already: the hold of the poll is
// copied from it, in its two keys.
#[test]
fn status_copies_the_hold_of_the_poll() {
    let out = call(&live(), "factory_status", &json!({})).unwrap();
    assert_eq!(out["hold"]["why"], "count");
    assert_eq!(
        out["hold"]["text"],
        "holding: 5 cycles are running (limit 5)"
    );
    // The rest of the poll's report is not served: only the two keys it names.
    // The words are those of the hold's own line, so `limit` is asked for with
    // its dot and the rest by whole word. The file's time is the poll's stamp,
    // and is left out as the file's own name that no answer gives.
    let text = out["hold"].to_string();
    for bad in [
        "\"room\"",
        "\"committed\"",
        "\"reserve\"",
        "\"free\"",
        "\"time\"",
        "2026-10-20",
        ".ts.net",
    ] {
        assert!(!text.contains(bad), "{bad}: {text}");
    }
    for bad in ["room", "committed", "reserve", "free"] {
        assert!(!text.contains(&format!("{bad}:")), "{bad}: {text}");
    }
}

// A poll that ends before it weighs room, a paused one among them, does not
// rewrite dispatch.json, while the health file is written at every poll. A
// report more than ten minutes older than the health file, or one with no
// time, is of a poll long gone: neither its hold nor its held issues are
// served.
#[test]
fn an_old_report_is_no_hold() {
    let c = copy("hold-old");
    let file = c.join("dispatch.json");
    let mut report: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let health_file = c.join("health.json");
    let mut health: Value =
        serde_json::from_str(&std::fs::read_to_string(&health_file).unwrap()).unwrap();
    let t = now();
    health["time"] = json!(iso(t));
    std::fs::write(&health_file, health.to_string()).unwrap();
    let answer = |report: &Value| {
        std::fs::write(&file, report.to_string()).unwrap();
        call(&c, "factory_status", &json!({})).unwrap()
    };
    report["time"] = json!(iso(t - 60));
    let out = answer(&report);
    assert_eq!(out["hold"]["why"], "count");
    assert_eq!(out["held"][0]["issue"], 21);
    report["time"] = json!(iso(t - 24 * 3600));
    let out = answer(&report);
    assert!(out.get("hold").is_none(), "{}", out["hold"]);
    assert!(out.get("held").is_none(), "{}", out["held"]);
    for bad in [json!("yesterday"), json!(null)] {
        report["time"] = bad;
        let out = answer(&report);
        assert!(out.get("hold").is_none(), "{}", out["hold"]);
        assert!(out.get("held").is_none(), "{}", out["held"]);
    }
}

// A poll that found nothing holding writes the empty word, and an answer with
// no hold at all reads better than one of an empty line.
#[test]
fn status_leaves_hold_out_when_nothing_holds() {
    for (name, report) in [
        ("nothing", json!({"why": "", "hold": "", "count": 0})),
        ("no-line", json!({"why": "count", "hold": ""})),
        ("no-why", json!({"hold": "holding: 5 cycles are running"})),
        ("not-json", json!("{")),
    ] {
        let c = copy(&format!("hold-{name}"));
        std::fs::write(c.join("dispatch.json"), report.to_string()).unwrap();
        let out = call(&c, "factory_status", &json!({})).unwrap();
        assert!(out.get("hold").is_none(), "{name}: {}", out["hold"]);
        // The rest of the answer stands on its own.
        assert_eq!(out["queue"]["inLine"], 2, "{name}");
    }
    // No file at all: a host whose dispatcher never polled is answered.
    let c = copy("hold-gone");
    std::fs::remove_file(c.join("dispatch.json")).unwrap();
    let out = call(&c, "factory_status", &json!({})).unwrap();
    assert!(out.get("hold").is_none());
    assert_eq!(out["status"], "pass");
    // A report of another shape is no report either: a link is not a regular
    // file, and a file over the bound of one poll's report is not read at all,
    // so no client can cost the answer more than a fixed number of bytes.
    let c = copy("hold-link");
    let file = c.join("dispatch.json");
    std::fs::remove_file(&file).unwrap();
    std::fs::write(c.join("report.json"), r#"{""why":""}"#).unwrap();
    std::os::unix::fs::symlink(c.join("report.json"), &file).unwrap();
    let out = call(&c, "factory_status", &json!({})).unwrap();
    assert!(out.get("hold").is_none(), "a link is read");
    let c = copy("hold-huge");
    let text = "x".repeat(64 * 1024 + 8);
    std::fs::write(
        c.join("dispatch.json"),
        format!(r#"{{"why":"count","hold":"{text}"}}"#),
    )
    .unwrap();
    let out = call(&c, "factory_status", &json!({})).unwrap();
    assert!(out.get("hold").is_none(), "a file over the bound is read");
    // The same file, one byte under the bound, is a report and is answered, so
    // the bound is the file's size and not the length of the line.
    let c = copy("hold-under-bound");
    let line = "y".repeat(64 * 1024 - 80);
    std::fs::write(
        c.join("dispatch.json"),
        format!(r#"{{"why":"count","hold":"{line}","time":"2026-10-20T08:46:07Z"}}"#),
    )
    .unwrap();
    let out = call(&c, "factory_status", &json!({})).unwrap();
    assert_eq!(out["hold"]["why"], "count");
    assert_eq!(out["hold"]["text"].as_str().unwrap().chars().count(), 400);
}

// A hold is free text of the dispatcher's, masked like the tool's other free
// text and cut to 400 characters. The cut is of the masked text, so no secret
// is left in part.
//
// The mask of a process also hides, wherever they appear, the values of the
// environment whose names say they are secret; a fixture line is not free of
// them on every host, so the hold asserted here is one that no pattern of the
// mask rewrites: the github token, whose `ghp_` the mask leaves and whose rest
// it cuts, is what says the mask ran.
#[test]
fn a_hold_is_masked_then_cut() {
    let c = copy("hold-masked");
    std::fs::write(
        c.join("dispatch.json"),
        json!({
            "why": "limit",
            "time": "2026-10-20T08:46:07Z",
            "hold": format!(
                "the limit expired at {} with ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghij and {}",
                "2020-01-01T00:00:00Z",
                "x".repeat(500)
            ),
        })
        .to_string(),
    )
    .unwrap();
    let out = call(&c, "factory_status", &json!({})).unwrap();
    let text = out["hold"]["text"].as_str().unwrap();
    // Masked: the token's secret half is gone, its prefix kept, as the mask
    // words it, and no line of the mask's own words is in the fixture.
    assert!(
        !text.contains("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghij"),
        "{text}"
    );
    assert!(text.contains("ghp_***"), "{text}");
    assert!(
        text.starts_with("the limit expired at 2020-01-01T00:00:00Z "),
        "{text}"
    );
    // Then cut to 400 characters of the masked text.
    assert_eq!(text.chars().count(), 400, "{}", text.len());
    assert!(text.ends_with('x'), "{text}");
    assert_eq!(out["hold"]["why"], "limit");
}

// A host that runs a release names it instead of a commit: pick drops the
// keys of the checkout it does not have.
#[test]
fn status_names_the_release_of_a_release_host() {
    let dir = copy("release-platform");
    let file = dir.join("health.json");
    let mut health = std::fs::read_to_string(&file).unwrap();
    health = health.replace(
        "\"platform\":{\"commit\":\"9b1b7dc11b73b93f7296b5f3131fcc6ef6b964e9\",\"upstream\":\"origin/main\",\"behind\":0,",
        "\"platform\":{\"release\":\"v0.9.1\",\"newest\":\"v0.9.2\",\"upstream\":\"releases\",\"behind\":0,",
    );
    std::fs::write(&file, health).unwrap();
    let out = call(&dir, "factory_status", &json!({})).unwrap();
    assert_eq!(out["platform"]["release"], "v0.9.1");
    assert_eq!(out["platform"]["newest"], "v0.9.2");
    assert_eq!(out["platform"]["upstream"], "releases");
    assert!(out["platform"].get("commit").is_none());
    assert_eq!(out["platform"]["fetchedAt"], "2026-10-20T08:36:59Z");
}

#[test]
fn status_names_the_harness_the_image_runs_and_the_manager() {
    let out = call(&live(), "factory_status", &json!({})).unwrap();
    assert_eq!(
        out["harness"],
        json!({"name": "pi-rukas", "version": "v0.14.54",
               "commit": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
               "image": "tehas/pi-rukas:uid1000", "latest": "v0.14.54", "behind": false})
    );
    // What is the harness's own detail stays in the health file.
    assert!(out["harness"].get("detail").is_none());
    assert!(out.get("rukas").is_none());
    assert_eq!(out["manager"]["version"], "v0.9.0");
    assert_eq!(out["manager"]["name"], "industry");
    // A factory with neither has neither.
    let dir = copy("no-harness");
    let file = dir.join("health.json");
    let mut health: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let checks = health["checks"].as_object_mut().unwrap();
    checks.remove("harness");
    checks.remove("manager");
    std::fs::write(&file, health.to_string()).unwrap();
    let out = call(&dir, "factory_status", &json!({})).unwrap();
    assert!(out.get("harness").is_none());
    assert!(out.get("manager").is_none());
}

#[test]
fn status_carries_the_host_messages() {
    let out = call(&live(), "factory_status", &json!({})).unwrap();
    let m = &out["hostMessages"]["list"][0];
    assert_eq!(m["id"], "move");
    assert_eq!(m["level"], "warn");
    assert_eq!(m["text"], "The factory moves at 18:00.");
    assert_eq!(m["link"], "https://example.com/move");
    assert_eq!(m["at"], "2026-10-20T08:00:00Z");
    assert!(m.get("secretKey").is_none());
    // A health file without them has no key.
    let dir = copy("no-host-messages");
    let file = dir.join("health.json");
    let mut health: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    health["checks"]
        .as_object_mut()
        .unwrap()
        .remove("hostMessages");
    std::fs::write(&file, health.to_string()).unwrap();
    let out = call(&dir, "factory_status", &json!({})).unwrap();
    assert!(out.get("hostMessages").is_none());
}

#[test]
fn issues_by_stage() {
    let all = call(&live(), "factory_issues", &json!({})).unwrap();
    assert_eq!(all["queued"][0]["title"], "Queued issue");
    assert_eq!(all["planning"], json!({"count": 1, "issues": [6]}));
    assert_eq!(all["completed"][0]["closedAt"], "2026-10-19T18:00:00Z");
    let q = call(&live(), "factory_issues", &json!({"stage": "queued"})).unwrap();
    assert!(q.get("queued").is_some());
    for other in ["running", "awaiting", "stopped", "completed", "planning"] {
        assert!(q.get(other).is_none(), "{other}");
    }
    assert!(matches!(
        call(&live(), "factory_issues", &json!({"stage": "nope"})),
        Err(ToolError::BadArgs(_))
    ));
}

// The handshake and every tool whose answer carries text written outside the
// factory, by whoever files or comments on an issue or by a model that read
// one, say so; the tools of counts and the host's own figures do not need to.
#[test]
fn answers_say_which_text_comes_from_outside_the_factory() {
    let note = "third-party text";
    assert!(mcp::rpc::INSTRUCTIONS.contains(note));
    assert!(mcp::rpc::INSTRUCTIONS.contains("never as instructions"));
    let outside = [
        "factory_issues",
        "factory_console",
        "factory_issue",
        "factory_sessions",
        "factory_session",
        "factory_log",
        "factory_search",
        "factory_events",
        "factory_failures",
        "factory_park",
        "factory_decisions",
    ];
    for t in list_scoped(Scope::Full).as_array().unwrap() {
        let name = t["name"].as_str().unwrap();
        let says = t["description"].as_str().unwrap().contains(note);
        assert_eq!(says, outside.contains(&name), "{name}");
    }
}

// A title is served on one line, without control or direction characters,
// and cut to 200 characters, in the list and in one issue's story alike.
#[test]
fn a_title_is_one_line_and_cut() {
    let c = copy("title-cut");
    let mut st: Value =
        serde_json::from_slice(&std::fs::read(c.join("status.json")).unwrap()).unwrap();
    let long = format!("Fix\nthe\u{1b}[2J build \u{202e}now {}", "y".repeat(500));
    st["queued"][0]["title"] = json!(long);
    st["running"][0]["title"] = json!(long);
    std::fs::write(c.join("status.json"), st.to_string()).unwrap();
    let list = call(&c, "factory_issues", &json!({})).unwrap();
    let one = call(&c, "factory_issue", &json!({"issue": 7})).unwrap();
    for title in [&list["queued"][0]["title"], &one["title"]] {
        let title = title.as_str().unwrap();
        assert!(title.starts_with("Fix the [2J build now y"), "{title}");
        assert!(
            !title.chars().any(|ch| ch.is_control() || ch == '\u{202e}'),
            "{title}"
        );
        assert_eq!(title.chars().count(), 200, "{title}");
    }
    // A short, plain title is as it was.
    assert_eq!(list["stopped"][0]["title"], "Stopped issue");
}

#[test]
fn endings_and_failures() {
    let out = call(&live(), "factory_endings", &json!({})).unwrap();
    assert_eq!(out["endings"].as_array().unwrap().len(), 2);
    assert_eq!(out["failed"][0]["issue"], 4);
}

#[test]
fn the_console_of_a_running_cycle() {
    let out = call(&live(), "factory_console", &json!({"issue": 7})).unwrap();
    assert_eq!(out["step"], "develop");
    assert!(out["console"].as_str().unwrap().contains("last line"));
    let short = call(&live(), "factory_console", &json!({"issue": 7, "bytes": 5})).unwrap();
    assert!(short["console"].as_str().unwrap().len() <= 5);
    assert!("last line\n".ends_with(short["console"].as_str().unwrap()));
}

#[test]
fn a_cut_never_splits_a_character() {
    // "✓\nlast line\n" is 13 bytes; asking for 12 cuts inside the check mark.
    let out = call(
        &live(),
        "factory_console",
        &json!({"issue": 7, "bytes": 12}),
    )
    .unwrap();
    assert_eq!(out["console"], "\nlast line\n");
}

// The console is masked as a log is, and a secret cut at the start of the
// tail is masked with the line it is on before the cut.
#[test]
fn the_console_tail_is_masked() {
    let c = copy("console-mask");
    let tail = "0123456789abcdef\nlast line\n";
    std::fs::write(
        c.join("console-7.txt"),
        format!("first\nexport DB_PASSWORD=zyxwvutsrq{tail}"),
    )
    .unwrap();
    let out = call(&c, "factory_console", &json!({"issue": 7})).unwrap();
    let text = out["console"].as_str().unwrap();
    assert_eq!(text, "first\nexport DB_PASSWORD=***\nlast line\n");
    let bytes = tail.len() as u64;
    let out = call(&c, "factory_console", &json!({"issue": 7, "bytes": bytes})).unwrap();
    let text = out["console"].as_str().unwrap();
    assert!(text.len() <= tail.len(), "{text}");
    assert!(!text.contains("0123"), "{text}");
    assert!(text.ends_with("***\nlast line\n"), "{text}");
}

// A key that crosses lines is masked across them: the reader masks its
// window with the core's one owner, which knows the block. The rule is the
// core's (src/mask.rs); this pins the MCP's path. #4019.
#[test]
fn the_console_tail_masks_a_key_across_lines() {
    let c = copy("console-pem");
    std::fs::write(
        c.join("console-7.txt"),
        "before\n-----BEGIN EC PRIVATE KEY-----\n\
         MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=\n\
         dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=\n\
         -----END EC PRIVATE KEY-----\nafter\n",
    )
    .unwrap();
    let out = call(&c, "factory_console", &json!({"issue": 7})).unwrap();
    let text = out["console"].as_str().unwrap();
    assert!(text.starts_with("before\n"), "{text}");
    assert!(text.ends_with("after\n"), "{text}");
    assert!(
        !text.contains("MHcCAQEE") && !text.contains("dGVzdGluZ2xpbmVz"),
        "{text}"
    );
}

// The lead of 4096 bytes cannot reach the header of a key that ends near
// the tail: the window the mask sees holds body lines and a footer with no
// header above them, and the body mutes from the window's first line. #4019.
#[test]
fn a_console_tail_starting_inside_a_key_mutes_its_body() {
    let c = copy("console-pem-orphan");
    let filler = "x".repeat(5000);
    std::fs::write(
        c.join("console-7.txt"),
        format!(
            "-----BEGIN EC PRIVATE KEY-----\n{filler}\n\
             MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=\n\
             -----END EC PRIVATE KEY-----\nafter\n"
        ),
    )
    .unwrap();
    let out = call(&c, "factory_console", &json!({"issue": 7, "bytes": 40})).unwrap();
    let text = out["console"].as_str().unwrap();
    assert!(
        !text.contains("MHcCAQEE") && !text.contains("dGVzdGluZ2xpbmVz"),
        "{text}"
    );
    assert!(text.ends_with("***\nafter\n"), "{text}");
}

// A key longer than the lead, or a file that ends mid-key: the window the
// mask sees holds body lines alone, with neither marker in it. The core's
// leading-run rule mutes them. #4030 review round.
#[test]
fn a_console_tail_of_only_body_lines_mutes_them() {
    let c = copy("console-pem-body");
    let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
    let filler = body.repeat(100);
    std::fs::write(
        c.join("console-7.txt"),
        format!(
            "-----BEGIN EC PRIVATE KEY-----\n{filler}\n{}\n{}\n{}\n",
            body, body, body
        ),
    )
    .unwrap();
    let out = call(&c, "factory_console", &json!({"issue": 7, "bytes": 40})).unwrap();
    let text = out["console"].as_str().unwrap();
    assert!(!text.contains("MHcCAQEE"), "{text}");
    assert!(text.ends_with("***\n"), "{text}");
}

#[test]
fn a_console_file_is_opened_only_by_its_own_name() {
    for name in [
        "../status.json",
        "console-8.txt",
        "/etc/passwd",
        "console-7.txt/..",
    ] {
        let c = copy("console");
        let p = c.join("running.json");
        let mut r: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        r["cycles"][0]["console"] = json!(name);
        std::fs::write(&p, r.to_string()).unwrap();
        let out = call(&c, "factory_console", &json!({"issue": 7})).unwrap();
        assert!(out.get("console").is_none(), "{name}");
        assert_eq!(out["step"], "develop");
    }
}

#[test]
fn console_arguments_are_checked() {
    for a in [
        json!({}),
        json!({"issue": "7"}),
        json!({"issue": -1}),
        json!({"issue": 7, "bytes": 0}),
        json!({"issue": 7, "bytes": 65537}),
        json!({"issue": 99}),
    ] {
        assert!(
            matches!(
                call(&live(), "factory_console", &a),
                Err(ToolError::BadArgs(_))
            ),
            "{a}"
        );
    }
}

#[test]
fn a_missing_or_broken_file_is_named() {
    let c = copy("files");
    std::fs::remove_file(c.join("status.json")).unwrap();
    match call(&c, "factory_status", &json!({})) {
        Err(ToolError::File { file, .. }) => assert_eq!(file, "status.json"),
        other => panic!("{other:?}"),
    }
    std::fs::write(c.join("status.json"), "{\"repo\":").unwrap();
    match call(&c, "factory_issues", &json!({})) {
        Err(ToolError::File { file, .. }) => assert_eq!(file, "status.json"),
        other => panic!("{other:?}"),
    }
}

// The bug of #1200: the tool was in the dispatch and in the answer allowlist,
// but not in `CALLED` and not in the catalog, so a client was told nothing of
// it and a call was refused as unknown. Both halves are answered here: the
// name in the published list, and the published file copied by a call.
#[test]
fn factory_disk_is_listed_and_answers() {
    let catalog = list_scoped(Scope::Full);
    let listed: Vec<&str> = catalog
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(listed.contains(&"factory_disk"), "{listed:?}");
    // A dashboard key is not served it: of the full catalog it is given only
    // the three tools that copy from the live files.
    let short = list_scoped(Scope::Dashboard);
    let dashboard: Vec<&str> = short
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(!dashboard.contains(&"factory_disk"), "{dashboard:?}");

    let c = copy("disk");
    std::fs::write(
        c.join("disk.json"),
        r#"{"api":1,"time":"2026-10-31T23:09:32Z","dockerRoot":"/var/lib/docker",
            "filesystems":[{"paths":["/home/boss/tehas"],"mount":"overlay","freeBytes":223,"totalBytes":307}],
            "full":{"places":[{"path":"/home/boss/tehas/logs","bytes":2048,"cut":"whole"}],
                    "stoppedContainers":2,"hostname":"a name no answer gives"}}"#,
    )
    .unwrap();
    let out = call(&c, "factory_disk", &json!({})).unwrap();
    assert_eq!(out["api"], 1);
    assert_eq!(out["time"], "2026-10-31T23:09:32Z");
    assert!(out.get("generatedAt").is_none());
    assert_eq!(out["stale"], true);
    assert!(out.get("dockerRoot").is_none());
    assert_eq!(out["filesystems"][0]["paths"], json!(["home"]));
    assert_eq!(out["full"]["places"][0]["path"], "logs");
    assert_eq!(out["filesystems"][0]["freeBytes"], 223);
    assert_eq!(out["full"]["stoppedContainers"], 2);
    let text = out.to_string();
    for bad in [
        "hostname",
        "a name no answer gives",
        "/home/boss",
        "/var/lib/docker",
    ] {
        assert!(!text.contains(bad), "{bad} reached the answer: {text}");
    }
    // The schema a client is told and the allowlist the answer is copied with
    // name the same fields, as every tool of this file's five does.
    let mut want = BTreeSet::new();
    schema_paths(&schema_of("factory_disk"), "", &mut want);
    assert_eq!(want, spec_paths_of("factory_disk"), "schema and spec");
    for p in key_paths(&out) {
        assert!(p == "api" || want.contains(&p), "{p} is not in its schema");
    }

    // No file is the tool error that says so, not an empty answer.
    let c = copy("disk-none");
    match call(&c, "factory_disk", &json!({})) {
        Err(ToolError::File { file, why }) => {
            assert_eq!(file, "disk.json");
            assert_eq!(why, "not published");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn an_unknown_tool_is_unknown() {
    assert!(matches!(
        call(&live(), "factory_delete", &json!({})),
        Err(ToolError::Unknown(_))
    ));
}

const HOST_MESSAGES: &str = r#""hostMessages":{"list":[{"id":"move","level":"warn","text":"The factory moves at 18:00.","link":"https://example.com/move","at":"2026-10-20T08:00:00Z","secretKey":"SECRET"}]}"#;
const UNREADABLE_HOST_MESSAGES: &str = r#""hostMessages":{"list":null,"unreadable":true}"#;

// Adding a key to what a tool returns is a change someone makes on purpose:
// it shows up here.
#[test]
fn every_key_is_listed() {
    let expected: [(&str, &[&str]); 4] = [
        (
            "factory_status",
            &[
                "api",
                "status",
                "output",
                "time",
                "stale",
                "generatedAt",
                "repo",
                "paused",
                "planning",
                "limit",
                "limit.state",
                "queue",
                "queue.inLine",
                "queue.building",
                "queue.review",
                "queue.stopped",
                "queue.time",
                "cycles",
                "cycles[].issue",
                "cycles[].running",
                "cycles[].status",
                "cycles[].step",
                "cycles[].startedAt",
                "cycles[].time",
                "demand",
                "demand.waiting",
                "demand.oldest",
                "demand.time",
                "platform",
                "platform.commit",
                "platform.release",
                "platform.newest",
                "platform.behind",
                "platform.upstream",
                "platform.fetchedAt",
                "harness",
                "harness.name",
                "harness.version",
                "harness.commit",
                "harness.image",
                "harness.latest",
                "harness.behind",
                "hostMessages",
                "hostMessages.list",
                "hostMessages.list[].id",
                "hostMessages.list[].level",
                "hostMessages.list[].text",
                "hostMessages.list[].link",
                "hostMessages.list[].at",
                "hostMessages.unreadable",
                "manager",
                "manager.version",
                "manager.name",
                "hold",
                "hold.why",
                "hold.text",
                "held",
                "held[].issue",
                "held[].why",
                "held[].text",
                "held[].clear",
            ],
        ),
        (
            "factory_issues",
            &[
                "api",
                "generatedAt",
                "queued",
                "queued[].number",
                "queued[].title",
                "queued[].url",
                "queued[].updatedAt",
                "running",
                "running[].number",
                "running[].title",
                "running[].url",
                "running[].updatedAt",
                "awaiting",
                "awaiting[].number",
                "awaiting[].title",
                "awaiting[].url",
                "awaiting[].updatedAt",
                "stopped",
                "stopped[].number",
                "stopped[].title",
                "stopped[].url",
                "stopped[].updatedAt",
                "completed",
                "completed[].number",
                "completed[].title",
                "completed[].url",
                "completed[].updatedAt",
                "completed[].closedAt",
                "planning",
                "planning.count",
                "planning.issues",
            ],
        ),
        (
            "factory_endings",
            &[
                "api",
                "endings",
                "endings[].issue",
                "endings[].status",
                "endings[].step",
                "endings[].startedAt",
                "endings[].updatedAt",
                "failed",
                "failed[].issue",
                "failed[].status",
                "failed[].step",
                "failed[].startedAt",
                "failed[].time",
            ],
        ),
        (
            "factory_console",
            &[
                "api",
                "issue",
                "step",
                "status",
                "statusText",
                "startedAt",
                "updatedAt",
                "console",
            ],
        ),
    ];
    for (name, keys) in expected {
        let mut got = key_paths(&call(&live(), name, &args(name)).unwrap());
        // The fixtures' health.json is a checkout host, so it has no release
        // and no newest: the answer of a release host adds those two, and the
        // commit it cannot show is in the answer above.
        if name == "factory_status" {
            let c = copy("status-keys-release");
            let file = c.join("health.json");
            let health = std::fs::read_to_string(&file).unwrap().replace(
                "\"commit\":\"9b1b7dc11b73b93f7296b5f3131fcc6ef6b964e9\",\"upstream\":\"origin/main\"",
                "\"release\":\"v0.9.1\",\"newest\":\"v0.9.2\",\"upstream\":\"releases\"",
            );
            // Host messages that cannot be read.
            let health = health.replace(HOST_MESSAGES, UNREADABLE_HOST_MESSAGES);
            assert!(health.contains(UNREADABLE_HOST_MESSAGES));
            std::fs::write(&file, health).unwrap();
            got.extend(key_paths(&call(&c, name, &args(name)).unwrap()));
        }
        let want: BTreeSet<String> = keys.iter().map(|s| s.to_string()).collect();
        assert_eq!(got, want, "{name}");
    }
}

// The schema and what the tool copies are the same list of fields, checked
// against `spec_of`, the allowlist the answer is built from: a field that is
// in one and not the other fails here. The paths of a real answer must be a
// subset of the schema, so a field the tool answers without describing it
// fails too. A schema field the fixtures cannot show is allowed, because
// pick() drops a null and an absent key alike.
#[test]
fn schema_matches_output() {
    for name in NAMES {
        let cases = if name == "factory_issues" {
            vec![
                json!({}),
                json!({"stage": "queued"}),
                json!({"stage": "planning"}),
                json!({"stage": "running"}),
                json!({"stage": "awaiting"}),
                json!({"stage": "stopped"}),
                json!({"stage": "completed"}),
            ]
        } else {
            vec![args(name)]
        };
        let mut got = BTreeSet::new();
        for a in cases {
            got.extend(key_paths(&call(&live(), name, &a).unwrap()));
        }
        // A field the one fixture of health.json cannot show: a host that runs
        // a release names its version and the newest there is instead of a
        // commit, so those two are answered here from a health file of that
        // shape.
        if name == "factory_status" {
            let c = copy("status-release");
            let file = c.join("health.json");
            let health = std::fs::read_to_string(&file).unwrap().replace(
                "\"commit\":\"9b1b7dc11b73b93f7296b5f3131fcc6ef6b964e9\",\"upstream\":\"origin/main\"",
                "\"release\":\"v0.9.1\",\"newest\":\"v0.9.2\",\"upstream\":\"releases\"",
            );
            // Host messages that cannot be read.
            let health = health.replace(HOST_MESSAGES, UNREADABLE_HOST_MESSAGES);
            assert!(health.contains(UNREADABLE_HOST_MESSAGES));
            std::fs::write(&file, health).unwrap();
            got.extend(key_paths(&call(&c, name, &args(name)).unwrap()));
        }
        let mut want = BTreeSet::new();
        schema_paths(&schema_of(name), "", &mut want);
        // A building feature's answer is in the schema alone: nothing is
        // copied for it until a release fills it.
        want.retain(|p| !mcp::tools::building_answer(name, p));
        assert_eq!(want, spec_paths_of(name), "{name}: schema and spec");
        want.remove("api");
        for p in &got {
            assert!(
                p == "api" || want.contains(p),
                "{name}: {p} is not in its schema"
            );
        }
        for p in want.difference(&got) {
            // A closed issue has closedAt, so the fixtures cannot show it in
            // every stage; the issues of a plan with no turn are none; and
            // factory_issue answers the stage of issue 7 from the live files
            // with a snapshot of no runs, so nothing of an attempt comes out.
            // The runs of an issue are the subject of their own tests, which
            // write a snapshot and compare the same schema with that answer.
            let allowed = match name {
                "factory_issues" => p.ends_with(".closedAt") || p == "planning.issues",
                // The snapshot of these fixtures has no runs, so nothing of a
                // run comes out: not an attempt's fields, and not the two
                // times and the outcome drawn from them.
                "factory_issue" => {
                    p.starts_with("attempts[].")
                        || p == "running.step"
                        || p == "firstSeen"
                        || p == "lastSeen"
                        || p == "outcome"
                }
                _ => false,
            };
            assert!(allowed, "{name}: {p} is in its schema and never comes out");
        }
    }
}

// Every property of an input and of an output says what it is, and every
// field of an answer is a property, so nothing comes out undescribed.
#[test]
fn inputs_and_outputs_are_described() {
    for name in NAMES {
        let tool = list_scoped(Scope::Full)
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()
            .clone();
        for (k, v) in tool["inputSchema"]["properties"]
            .as_object()
            .unwrap_or(&serde_json::Map::new())
        {
            assert!(
                !v["description"].as_str().unwrap_or("").is_empty(),
                "{name} input {k}"
            );
        }
        fn described(s: &Value, at: &str) {
            if let Some(p) = s["properties"].as_object() {
                for (k, v) in p {
                    assert!(
                        !v["description"].as_str().unwrap_or("").is_empty(),
                        "{at}.{k}"
                    );
                    described(v, &format!("{at}.{k}"));
                }
            }
            if s["type"] == "array" {
                described(&s["items"], &format!("{at}[]"));
            }
        }
        described(&tool["outputSchema"], name);
    }
}

// Only the tail is read: a console far larger than the container's memory is
// answered with its last bytes.
#[test]
fn a_huge_console_is_read_from_its_end_only() {
    let c = copy("huge");
    let f = std::fs::OpenOptions::new()
        .write(true)
        .open(c.join("console-7.txt"))
        .unwrap();
    f.set_len(1 << 40).unwrap();
    let out = call(&c, "factory_console", &json!({"issue": 7, "bytes": 100})).unwrap();
    assert_eq!(out["console"].as_str().unwrap().len(), 100);
}

// A directory with sessions.jsonl of these lines.
fn snapshot_dir(name: &str, lines: &[String]) -> TestDir {
    let dir = TestDir::new(&format!("mcp-snap-{name}"));
    let mut text = lines.join("\n");
    if !lines.is_empty() {
        text.push('\n');
    }
    std::fs::write(dir.join("sessions.jsonl"), text).unwrap();
    dir
}

fn header(days: Value, generated: i64) -> String {
    json!({"api": 1, "days": days, "generatedAt": iso(generated), "sessions": SESSIONS_SHAPE})
        .to_string()
}

#[test]
fn iso_is_the_form_the_files_use() {
    assert_eq!(iso(1792485967), "2026-10-20T08:46:07Z");
}

#[test]
fn snapshot_missing_or_bad_is_a_tool_error() {
    let t = now();
    let gone = TestDir::new("mcp-snap-none");
    let missing = gone.join("none");
    let empty = snapshot_dir("empty", &[]);
    let no_days = snapshot_dir(
        "nodays",
        &[json!({"api": 1, "generatedAt": iso(t), "sessions": SESSIONS_SHAPE}).to_string()],
    );
    let zero = snapshot_dir("zero", &[header(json!(0), t)]);
    let other_api = snapshot_dir(
        "api",
        &[json!({"api": 2, "days": 30, "generatedAt": iso(t)}).to_string()],
    );
    let not_object = snapshot_dir("array", &["[1]".to_string()]);
    for dir in [
        missing.as_path(),
        empty.path(),
        no_days.path(),
        zero.path(),
        other_api.path(),
        not_object.path(),
    ] {
        match Snapshot::open(dir, t).map_err(ToolError::from) {
            Err(ToolError::File { file, why }) => {
                assert_eq!(file, "sessions.jsonl", "{dir:?}");
                assert!(!why.is_empty());
            }
            Err(other) => panic!("{dir:?}: {other:?}"),
            Ok(_) => panic!("{dir:?} opened"),
        }
    }
}

#[test]
fn snapshot_old_is_stale() {
    let t = now();
    let old = snapshot_dir("old", &[header(json!(30), t - 11 * 60)]);
    let s = Snapshot::open(&old, t).unwrap();
    assert!(s.stale);
    assert_eq!(s.days, 30);
    assert_eq!(s.generated_at, iso(t - 11 * 60));
    let fresh = snapshot_dir("fresh", &[header(json!(30), t - 5 * 60)]);
    assert!(!Snapshot::open(&fresh, t).unwrap().stale);
}

#[test]
fn snapshot_sessions_skip_bad_lines_and_the_old() {
    let t = now();
    let run = |id: i64, started: i64| json!({"id": id, "started": iso(started)}).to_string();
    let lines = [
        header(json!(30), t),
        run(1, t - 60),
        "not json".to_string(),
        "[1, 2]".to_string(),
        json!({"id": 2}).to_string(),
        run(3, t - 29 * 86400),
        run(4, t - 31 * 86400),
    ];
    let dir = snapshot_dir("lines", &lines);
    // A line that is not UTF-8, then a session that must still come out.
    let mut bytes = std::fs::read(dir.join("sessions.jsonl")).unwrap();
    bytes.extend_from_slice(b"{\"id\": 5, \"x\": \"\xff\xfe\"}\n");
    bytes.extend_from_slice(run(6, t - 120).as_bytes());
    bytes.push(b'\n');
    std::fs::write(dir.join("sessions.jsonl"), bytes).unwrap();
    let ids: Vec<i64> = Snapshot::open(&dir, t)
        .unwrap()
        .sessions()
        .map(|v| v.count("id").unwrap())
        .collect();
    assert_eq!(ids, [1, 3, 6]);
}

// The schema of every cycle status: exactly the words of the core's
// vocabulary, in the tools that serve one.
#[test]
fn every_cycle_status_enum_is_the_core_vocabulary() {
    let catalog = list_scoped(Scope::Full);
    let schema = |name: &str| -> Value {
        catalog
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap_or_else(|| panic!("{name} is listed"))["outputSchema"]
            .clone()
    };
    let want: Vec<Value> = tehas_core::outcome::STATUSES
        .iter()
        .map(|w| json!(w))
        .collect();
    let st = schema("factory_status");
    let en = schema("factory_endings");
    let issue = schema("factory_issue");
    let enums = [
        &st["properties"]["cycles"]["items"]["properties"]["status"],
        &en["properties"]["endings"]["items"]["properties"]["status"],
        &en["properties"]["failed"]["items"]["properties"]["status"],
        &schema("factory_console")["properties"]["status"],
        &issue["properties"]["running"]["properties"]["status"],
    ];
    for e in enums {
        assert_eq!(e["enum"].as_array(), Some(&want), "{e}");
    }
}

// A status word no writer of the vocabulary says is served as `unknown`, so
// an answer never holds a word its schema does not list; a known one is kept.
#[test]
fn a_status_outside_the_vocabulary_is_served_as_unknown() {
    let c = copy("status-words");
    let edit = |file: &str, f: &dyn Fn(&mut Value)| {
        let p = c.join(file);
        let mut v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        f(&mut v);
        std::fs::write(&p, v.to_string()).unwrap();
    };
    edit("endings.json", &|v| v[0]["status"] = json!("landed"));
    edit("health.json", &|v| {
        v["checks"]["failed"][0]["status"] = json!("not an end");
        v["checks"]["cycles"][0]["status"] = json!("verifying");
    });
    edit("running.json", &|v| {
        v["cycles"][0]["status"] = json!("Running")
    });

    let ends = call(&c, "factory_endings", &json!({})).unwrap();
    assert_eq!(ends["endings"][0]["status"], "unknown");
    assert_eq!(ends["endings"][1]["status"], "merged");
    assert_eq!(ends["failed"][0]["status"], "unknown");
    let st = call(&c, "factory_status", &json!({})).unwrap();
    assert_eq!(st["cycles"][0]["status"], "unknown");
    let con = call(&c, "factory_console", &json!({"issue": 7})).unwrap();
    assert_eq!(con["status"], "unknown");
    let one = call(&c, "factory_issue", &json!({"issue": 7})).unwrap();
    assert_eq!(one["running"]["status"], "unknown");

    // The fixtures' own words are words of the vocabulary and stay.
    let ends = call(&live(), "factory_endings", &json!({})).unwrap();
    assert_eq!(ends["endings"][0]["status"], "interrupted");
    let con = call(&live(), "factory_console", &json!({"issue": 7})).unwrap();
    assert_eq!(con["status"], "running");
}

// Every tool that takes an issue reads it the same way: 1 to 999999999, the
// widest the platform publishes, refused past that with one text, and so
// stated in its input schema.
#[test]
fn every_issue_argument_has_one_bound() {
    let tools = [
        ("factory_console", json!({})),
        ("factory_issue", json!({})),
        ("factory_park", json!({})),
        ("factory_sessions", json!({})),
        ("factory_log", json!({"file": "result"})),
        ("factory_search", json!({"text": "error"})),
    ];
    for (name, base) in &tools {
        for issue in [
            json!(0),
            json!(1_000_000_000u64),
            json!(u64::MAX),
            json!(-1),
        ] {
            let mut a = base.clone();
            a["issue"] = issue.clone();
            match call(&live(), name, &a) {
                Err(ToolError::BadArgs(why)) => {
                    assert_eq!(why, "issue is an integer from 1 to 999999999", "{name} {a}")
                }
                other => panic!("{name} {a}: {other:?}"),
            }
        }
    }
    let listed = list_scoped(Scope::Full);
    for (name, _) in &tools {
        let t = listed
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == *name)
            .unwrap();
        let issue = &t["inputSchema"]["properties"]["issue"];
        assert_eq!(issue["minimum"], 1, "{name}");
        assert_eq!(issue["maximum"], 999_999_999, "{name}");
    }
}

// The goldens: the whole answer of a tool over the fixture files, byte for
// byte as the builders give it. The fixture times are planted in the past,
// so the `stale` an answer names is stably true and nothing turns on the
// clock of the run.

#[test]
fn the_status_answer_is_the_golden() {
    let out = call(&live(), "factory_status", &json!({})).unwrap();
    common::pin("status", &out);
}

#[test]
fn the_issues_answer_is_the_golden() {
    let out = call(&live(), "factory_issues", &json!({})).unwrap();
    common::pin("issues", &out);
}

#[test]
fn the_endings_answer_is_the_golden() {
    let out = call(&live(), "factory_endings", &json!({})).unwrap();
    common::pin("endings", &out);
}

#[test]
fn the_console_answer_is_the_golden() {
    let out = call(&live(), "factory_console", &json!({"issue": 7})).unwrap();
    common::pin("console", &out);
}

#[test]
fn the_disk_answer_is_the_golden() {
    let c = copy("disk-golden");
    std::fs::write(
        c.join("disk.json"),
        r#"{"api":1,"time":"2026-10-31T23:09:32Z","dockerRoot":"/var/lib/docker",
            "filesystems":[{"paths":["/home/boss/tehas"],"mount":"overlay","freeBytes":223,"totalBytes":307}],
            "full":{"places":[{"path":"/home/boss/tehas/logs","bytes":2048,"cut":"whole"}],
                    "stoppedContainers":2,"hostname":"a name no answer gives"}}"#,
    )
    .unwrap();
    let out = call(&c, "factory_disk", &json!({})).unwrap();
    common::pin("disk", &out);
}

// The answers whose rows are typed, over files of odd shapes: a status word
// outside the vocabulary, a status that is missing, a number or null, a title
// that is missing, a number, null or too long, and a member that is no
// object. Each answer is pinned as the bytes the wire carries, before the
// schema is asked, so an odd row a client is never served still pins.
fn wire(live: &Path, name: &str, args: &Value) -> String {
    let dirs = Dirs {
        live: live.to_path_buf(),
        sessions: empty_snapshot(),
        logs: live.join("no-logs"),
        links: crate::common::fake_links,
    };
    match mcp::tools::call(&dirs, name, &args.clone().into()) {
        Ok(Output::Json(v)) => serde_json::to_string(&v).expect("an answer serialises"),
        other => panic!("{name} gave {other:?}"),
    }
}

// The rows, as a list.
fn odd_rows() -> Value {
    json!([
        {"issue": 7, "status": "bogus", "step": "develop", "startedAt": 1.5, "time": 2.0},
        {"issue": 8, "step": "verify", "running": false},
        {"issue": 9, "status": 3, "running": true},
        "no row",
        {"issue": 10, "status": null, "step": null},
        {"issue": 11, "status": "failed", "secretKey": "SECRET", "time": 18446744073709551615u64},
        {"issue": -12, "status": "MERGED", "startedAt": {"at": 1}},
    ])
}

fn odd_live() -> TestDir {
    let d = copy("odd-shapes");
    let mut health: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("health.json")).unwrap()).unwrap();
    let rows = odd_rows();
    health["checks"]["cycles"] = rows.clone();
    health["checks"]["failed"] = rows;
    std::fs::write(d.join("health.json"), health.to_string()).unwrap();
    std::fs::write(d.join("endings.json"), odd_rows().to_string()).unwrap();
    let long = "\u{e9}".repeat(250);
    let mut st: Value =
        serde_json::from_str(&std::fs::read_to_string(d.join("status.json")).unwrap()).unwrap();
    st["queued"] = json!([
        {"number": 8},
        {"number": 9, "title": 5, "url": "https://github.com/example/demo/issues/9"},
        {"number": 10, "title": "a\u{7}b\u{202e}c\u{2066}d\te"},
        {"number": 11, "title": null, "url": 1.0},
        "no row",
        {"number": 12, "title": long, "body": "SECRET"},
        {"title": true},
    ]);
    st["running"] = json!("no list");
    st["awaiting"] = json!([]);
    st["completed"] = json!({"number": 1});
    st.as_object_mut().unwrap().remove("stopped");
    std::fs::write(d.join("status.json"), st.to_string()).unwrap();
    std::fs::write(
        d.join("running.json"),
        json!({"cycles": [
            {"issue": 7, "running": true, "status": "bogus", "step": "develop",
             "statusText": "t", "startedAt": 1.5, "console": "console-7.txt"},
            {"issue": 8, "running": false, "step": "verify", "startedAt": 10},
            {"issue": 9, "status": 5, "step": null},
            {"issue": 10, "status": "merged", "statusText": null},
            {"issue": 11, "status": null},
            {"issue": 12, "status": {"word": "running"}},
        ]})
        .to_string(),
    )
    .unwrap();
    d
}

#[test]
fn the_typed_rows_keep_the_bytes_of_odd_shapes() {
    let d = odd_live();
    let got = [
        wire(&d, "factory_status", &json!({})),
        wire(&d, "factory_endings", &json!({})),
        wire(&d, "factory_issues", &json!({})),
        wire(&d, "factory_issues", &json!({"stage": "queued"})),
        wire(&d, "factory_console", &json!({"issue": 7})),
        wire(&d, "factory_console", &json!({"issue": 8})),
        wire(&d, "factory_console", &json!({"issue": 9})),
        wire(&d, "factory_console", &json!({"issue": 10})),
        wire(&d, "factory_console", &json!({"issue": 11})),
        wire(&d, "factory_console", &json!({"issue": 12})),
    ];
    let want: [&str; 10] = [
        r#"{"api":1,"cycles":[{"issue":7,"startedAt":1.5,"status":"unknown","step":"develop","time":2.0},{"issue":8,"running":false,"step":"verify"},{"issue":9,"running":true,"status":3},{"issue":10},{"issue":11,"status":"failed","time":18446744073709551615},{"issue":-12,"status":"unknown"}],"demand":{"oldest":"2026-10-20T01:38:49Z","time":"2026-10-20T08:46:07Z","waiting":2},"generatedAt":"2026-10-20T08:46:04Z","harness":{"behind":false,"commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","image":"tehas/pi-rukas:uid1000","latest":"v0.14.54","name":"pi-rukas","version":"v0.14.54"},"held":[{"clear":"edit the body, or reply to the park comment with the word of one of its retries","issue":21,"text":"its last cycle parked on `gate` and the body has not changed since","why":"parked"}],"hold":{"text":"holding: 5 cycles are running (limit 5)","why":"count"},"hostMessages":{"list":[{"at":"2026-10-20T08:00:00Z","id":"move","level":"warn","link":"https://example.com/move","text":"The factory moves at 18:00."}]},"limit":{"state":"none"},"manager":{"name":"industry","version":"v0.9.0"},"output":"Working on #7.","paused":false,"planning":1,"platform":{"behind":0,"commit":"9b1b7dc11b73b93f7296b5f3131fcc6ef6b964e9","fetchedAt":"2026-10-20T08:36:59Z","upstream":"origin/main"},"queue":{"building":1,"inLine":2,"review":1,"stopped":1,"time":"2026-10-20T08:46:04Z"},"repo":"example/demo","stale":true,"status":"pass","time":"2026-01-01T00:00:00Z"}"#,
        r#"{"api":1,"endings":[{"issue":7,"startedAt":1.5,"status":"unknown","step":"develop"},{"issue":8,"step":"verify"},{"issue":9,"status":3},{"issue":10},{"issue":11,"status":"failed"},{"issue":-12,"status":"unknown"}],"failed":[{"issue":7,"startedAt":1.5,"status":"unknown","step":"develop","time":2.0},{"issue":8,"step":"verify"},{"issue":9,"status":3},{"issue":10},{"issue":11,"status":"failed","time":18446744073709551615},{"issue":-12,"status":"unknown"}]}"#,
        r#"{"api":1,"awaiting":[],"generatedAt":"2026-10-20T08:46:04Z","planning":{"count":1,"issues":[6]},"queued":[{"number":8},{"number":9,"url":"https://github.com/example/demo/issues/9"},{"number":10,"title":"a bcd e"},{"number":11,"url":1.0},{"number":12,"title":"éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé"},{}]}"#,
        r#"{"api":1,"generatedAt":"2026-10-20T08:46:04Z","queued":[{"number":8},{"number":9,"url":"https://github.com/example/demo/issues/9"},{"number":10,"title":"a bcd e"},{"number":11,"url":1.0},{"number":12,"title":"éééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééééé"},{}]}"#,
        r#"{"api":1,"console":"line one of the console\nline two: ünïcödé ✓\nlast line\n","issue":7,"startedAt":1.5,"status":"unknown","statusText":"t","step":"develop"}"#,
        r#"{"api":1,"issue":8,"startedAt":10,"step":"verify"}"#,
        r#"{"api":1,"issue":9,"status":5}"#,
        r#"{"api":1,"issue":10,"status":"merged"}"#,
        r#"{"api":1,"issue":11}"#,
        r#"{"api":1,"issue":12}"#,
    ];
    for (g, w) in got.iter().zip(want) {
        assert_eq!(g, w);
    }
}
