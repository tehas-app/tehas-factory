//! The marker of a park and `factory_park` name the same step and carry the
//! same signature. One run of the lean driver goes the whole way: the cycle's
//! report signs the marker, its line of history and the result go into the
//! database, the snapshot comes out of it, and the MCP server answers from that.

use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::process::Command;
use tehas_core::cycle_notes::Note;
use tehas_core::home::Home;
use tehas_core::testdir::TestDir;
use tehas_cycle::report::Given;
use tehas_cycle::{after, progress, report, Facts};

fn analytics(home: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_analytics"))
        .args(args)
        .env("TEHAS_HOME", home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?}: {out:?}");
}

/// The step and the signature of the marker, and of `factory_park`, for a stop
/// with these steps and this result of its checks.
fn both(steps: &[&str], kind: &str, checks: &str) -> [(String, String); 2] {
    let checks: Value = serde_json::from_str(checks).unwrap();
    let dir = TestDir::new("analytics-park-sig");
    let home = Home::new(dir.path());
    fs::create_dir_all(home.cycles_dir()).unwrap();
    fs::create_dir_all(home.live_dir()).unwrap();
    fs::create_dir_all(dir.join("logs")).unwrap();
    let steps: Vec<Value> = steps.iter().map(|s| json!({"step": s})).collect();
    let result = json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": "handoff",
        "driver": "lean", "steps": steps, "gates": {"verify": checks},
        "failure": {"kind": kind, "message": "it is red", "step": "handoff"}}]});
    let noted = home.cycle_note(7, Note::Result);
    fs::write(&noted, result.to_string()).unwrap();
    let stream = dir.join("logs/work-7-1.jsonl");
    fs::write(&stream, "").unwrap();
    let summary = progress::summary(&stream, Some((&noted, 7)));
    fs::write(home.cycle_note(7, Note::Progress), &summary).unwrap();

    let ended = tehas_core::time::now() - 60;
    let facts = json!({
        "issue": 7, "repo": "acme/widget", "signalled": false, "home": "/home/tehas",
        "rc": 10, "started": ended - 600, "now": ended, "start": {"attempt": 1},
        "files": {"result.json": result.to_string(), "progress.json": summary,
            "runner_exit": "10\n"},
        "record": {"cycle": {"attempt": 1}}, "approval": {}, "input": {"driver": "lean"},
    });
    let facts = Facts::from_json(&facts).unwrap();
    let mut asked = Given(json!({"prs": [], "attention": false}));
    let said = report(&facts, &mut asked);
    let told = format!("{said:?}");
    let field = |name: &str| {
        let (_, marker) = told.split_once(" issue=7 ").expect("a marker");
        let word = marker.split(' ').find_map(|w| w.strip_prefix(name));
        word.unwrap_or_else(|| panic!("no {name}")).to_string()
    };
    let marker = (field("step="), field("sig="));

    let line = after::history_line(&said.after, &tehas_core::time::iso(ended)).dump();
    let line: Value = serde_json::from_str(&line).unwrap();
    let given = dir.join("facts.json");
    fs::write(&given, json!({"line": line, "attempt": 1}).to_string()).unwrap();
    analytics(
        dir.path(),
        &["run", "7", "--facts", given.to_str().unwrap()],
    );
    let out = dir.join("mcp");
    analytics(dir.path(), &["sessions", "--out", out.to_str().unwrap()]);
    let dirs = mcp::tools::Dirs {
        live: home.live_dir(),
        sessions: out,
        logs: dir.join("logs"),
        links: mcp::tools::no_links,
    };
    let args = json!({"issue": 7});
    let answer = match mcp::tools::call(&dirs, "factory_park", &args.into()).unwrap() {
        mcp::tools::Output::Json(v) => v,
        other => panic!("factory_park gave {other:?}"),
    };
    let text = |k: &str| answer[k].as_str().unwrap_or("").to_string();
    [marker, (text("step"), text("sig"))]
}

#[test]
fn factory_park_gives_the_step_and_the_signature_of_the_marker() {
    let red = r#"[{"state": "ci", "kind": "red", "tiers": ["full"], "criteria": []}]"#;
    let none = "[]";
    for (steps, kind, checks, step) in [
        (
            &["ready", "publish", "ci", "handback"][..],
            "verify",
            red,
            "ci",
        ),
        (
            &["ready", "direct", "handback"][..],
            "process",
            none,
            "direct",
        ),
        (&["ready"][..], "process", none, "ready"),
    ] {
        let [marker, park] = both(steps, kind, checks);
        assert_eq!(marker.0, step);
        assert_eq!(park, marker, "{steps:?}");
    }
}
