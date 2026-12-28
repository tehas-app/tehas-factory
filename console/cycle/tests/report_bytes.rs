//! The whole report of many cycles, held to its bytes: its log, its writes in
//! their order with every wording a park has, the end on record, the history,
//! the analytics and what follows the end.
//!
//! The cycles are the cases of tests/fixtures as they are, and a spread of
//! them with one thing changed at a time: how the runner ended, what tehas
//! work left beside it, what the code host answers. Each change has one line
//! in report-bytes.txt, the sum of its reports.
//!
//! A change of a report's words moves the sums. To see what moved, run this
//! test with REPORT_BYTES_OUT set to a folder before and after the change and
//! compare the two; it then writes the reports, and the sums to put in the
//! file.

mod common;

use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use tehas_core::sum::sha256_hex;
use tehas_cycle::report::{last_attempts, report, to_json, Given};
use tehas_cycle::Facts;

/// One thing changed in the facts of a cycle.
type Change = (&'static str, fn(&mut Value));

fn file(f: &mut Value, name: &str, text: &str) {
    f["files"][name] = json!(text);
}

/// The entry of the issue in the runner's result, with these fields.
fn entry(f: &mut Value, fields: Value) {
    let text = f["files"]["result.json"].as_str().unwrap_or("");
    let mut result: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if !result["issues"][0].is_object() {
        result = json!({"schemaVersion": 5, "issues": [
            {"issue": f["issue"], "status": "handoff", "branch": "feature/x"}]});
    }
    for (k, v) in fields.as_object().unwrap() {
        result["issues"][0][k] = v.clone();
    }
    file(f, "result.json", &result.to_string());
}

fn progress(f: &mut Value, fields: Value) {
    let text = f["files"]["progress.json"].as_str().unwrap_or("");
    let mut p: Value = serde_json::from_str(text).unwrap_or(json!({"roles": [], "reason": ""}));
    for (k, v) in fields.as_object().unwrap() {
        p[k] = v.clone();
    }
    file(f, "progress.json", &p.to_string());
}

/// The issue's pull requests on the branch, each `(number, state, draft)`.
fn prs(f: &mut Value, all: &[(u64, &str, bool)]) {
    let at = tehas_core::time::iso(f["started"].as_i64().unwrap() + 5);
    let issue = f["issue"].clone();
    f["github"]["prs"] = all
        .iter()
        .map(|(n, state, draft)| {
            json!({"url": format!("https://fake.test/acme/widget/c/{n}"), "number": n,
                   "state": state, "isDraft": draft, "title": "x", "createdAt": at,
                   "body": format!("Fixes #{issue}"), "headCommit": "abc"})
        })
        .collect();
}

fn no_result(f: &mut Value) {
    f["files"].as_object_mut().unwrap().remove("result.json");
}

const CHANGES: &[Change] = &[
    ("exit 0", |f| f["rc"] = json!(0)),
    ("exit 10", |f| f["rc"] = json!(10)),
    ("exit 137", |f| f["rc"] = json!(137)),
    ("exit 137 with no result", |f| {
        no_result(f);
        f["rc"] = json!(137);
    }),
    ("a signal stopped it", |f| f["signalled"] = json!(true)),
    ("a later end", |f| {
        f["now"] = json!(f["started"].as_i64().unwrap() + 4000)
    }),
    ("no result", no_result),
    ("a result that is a link", |f| {
        f["files"]["result.json"] = json!({"link": true})
    }),
    ("a progress that is a link", |f| {
        f["files"]["progress.json"] = json!({"link": true})
    }),
    ("a progress that does not parse", |f| {
        file(f, "progress.json", "{")
    }),
    ("lines that do not parse", |f| {
        progress(f, json!({"unparsed": {"lines": 3, "of": 9}}));
    }),
    ("usage", |f| {
        progress(
            f,
            json!({"roles": [{"role": "builder", "model": "m", "input": 10, "output": 5,
            "turns": 2, "usage": {"input": 10, "output": 5}}]}),
        );
    }),
    ("a merged status", |f| entry(f, json!({"status": "merged"}))),
    ("an aborted status", |f| {
        entry(f, json!({"status": "aborted", "steps": [{"step": "plan"}]}))
    }),
    ("an unknown status with odd letters", |f| {
        entry(f, json!({"status": "r!un ning", "failedStep": "de velop"}));
    }),
    ("a running status", |f| {
        entry(f, json!({"status": "running", "failedStep": "develop"}))
    }),
    ("a branch with a space", |f| {
        entry(f, json!({"branch": "a b"}))
    }),
    ("a cap and its reason", |f| {
        entry(
            f,
            json!({"cap": "child-timeout:develop", "parkReason": "too-long"}),
        );
    }),
    ("the deadline", |f| entry(f, json!({"cap": "deadline"}))),
    ("a handoff text", |f| {
        entry(
            f,
            json!({"handoff": {"body": "<!-- pi-rukas:handoff issue=7 -->\nRun `/work 7 --restart`."}}),
        );
    }),
    ("the runner's exit", |f| file(f, "runner_exit", "30\n")),
    ("a killed container", |f| {
        no_result(f);
        file(f, "status", "killed\n");
        file(f, "runner_exit", "137\n");
        file(f, "oom", "2");
    }),
    ("a container that never started", |f| {
        no_result(f);
        file(f, "nostart", "125\n");
    }),
    ("a never started note with no status", |f| {
        no_result(f);
        file(f, "nostart", "x\n");
    }),
    ("a never started note not read", |f| {
        no_result(f);
        f["files"]["nostart"] = json!({"unreadable": true});
    }),
    ("a never started note that is a link", |f| {
        no_result(f);
        f["files"]["nostart"] = json!({"link": true});
    }),
    ("a stall", |f| {
        entry(f, json!({"status": "running"}));
        file(f, "stalled", "1200\ndevelop\n");
    }),
    ("a stall with no result", |f| {
        no_result(f);
        file(f, "stalled", "1200\ndevelop\n");
    }),
    ("a stall note of no count", |f| {
        file(f, "stalled", "soon\ndevelop\n")
    }),
    ("the time limit", |f| {
        no_result(f);
        file(f, "timed", "7200 tehas review\n");
    }),
    ("the time limit the runner kept", |f| {
        entry(f, json!({"status": "running"}));
        file(f, "timed", "7200 runner review\n");
    }),
    ("a time limit note of no count", |f| {
        file(f, "timed", "x tehas review\n")
    }),
    ("a stop note not read", |f| {
        f["files"]["stopped"] = json!({"unreadable": true})
    }),
    ("the disk's cap", |f| {
        no_result(f);
        file(f, "disk", "cap 4294967296 2147483648\ndevelop\n");
    }),
    ("the disk's floor", |f| {
        entry(f, json!({"status": "running"}));
        file(f, "disk", "floor 4294967296 1048576 2147483648\ndevelop\n");
    }),
    ("a signal note", |f| {
        no_result(f);
        file(f, "signal", "TERM develop\n");
    }),
    ("a signal note of no name", |f| {
        entry(f, json!({"status": "running"}));
        file(f, "signal", "- -\n");
    }),
    ("a person's stop", |f| {
        no_result(f);
        file(f, "stopped", "1760000000 alice\n");
    }),
    ("a stop by nobody named", |f| {
        file(f, "stopped", "1760000000 a/b\n")
    }),
    ("refused starts of a process", |f| {
        file(f, "forks", "12\n512\n")
    }),
    ("a run log", |f| {
        no_result(f);
        file(f, "runner_exit", "134\n");
        f["run_log"] = json!({"name": "/T/run.jsonl", "text":
            "{\"v\":1,\"kind\":\"step-started\",\"issue\":7,\"event\":{\"step\":\"review\"}}\n"});
    }),
    ("a run log not read", |f| {
        no_result(f);
        file(f, "runner_exit", "134\n");
        f["run_log"] = json!({"name": "/T/run.jsonl", "unreadable": true});
    }),
    ("a run log's end alone", |f| {
        no_result(f);
        file(f, "runner_exit", "134\n");
        prs(f, &[(9, "OPEN", false)]);
        f["run_log"] = json!({"name": "/T/run.jsonl", "truncated": true, "text":
            "{\"v\":1,\"kind\":\"step-started\",\"issue\":7,\"event\":{\"step\":\"review\"}}\n"});
    }),
    ("the dispatcher's quiet stop", |f| {
        file(f, "done", "quiet\n")
    }),
    ("a closed issue", |f| file(f, "done", "closed\n")),
];

/// The report of these facts, whole: every field of it, and every wording of
/// its writes, before and after the read of the last attempt.
fn whole(facts: &Value) -> String {
    let mut f = Facts::from_json(facts).unwrap();
    f.site = common::fixture_site();
    let mut gh = Given(facts["github"].clone());
    let mut r = report(&f, &mut gh);
    let mut out = format!("{r:#?}\n{:#}\n", to_json(&r, f.issue));
    last_attempts(&mut r, &f, &mut gh);
    writeln!(out, "{:#}", to_json(&r, f.issue)).unwrap();
    out
}

#[test]
fn the_whole_report_of_many_cycles_is_these_bytes() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut cases: Vec<Value> = vec![];
    for suite in [
        "crash", "handoff", "park", "record", "result", "start", "stop",
    ] {
        let text = fs::read_to_string(dir.join(format!("{suite}.json"))).unwrap();
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        cases.extend(all.into_iter().map(|c| c["facts"].clone()));
    }
    let out = std::env::var_os("REPORT_BYTES_OUT");
    let mut sums = String::new();
    let mut sum = |name: &str, of: &mut dyn Iterator<Item = Value>| {
        let mut text = String::new();
        for (i, facts) in of.enumerate() {
            writeln!(text, "== {name}, {i}\n{}", whole(&facts)).unwrap();
        }
        writeln!(sums, "{} {name}", sha256_hex(text.as_bytes())).unwrap();
        if let Some(to) = &out {
            let name = name.replace(' ', "-");
            fs::write(Path::new(to).join(format!("{name}.txt")), text).unwrap();
        }
    };
    sum("the cases as they are", &mut cases.iter().cloned());
    // A spread of the cases, another one for each change.
    for (n, (name, change)) in CHANGES.iter().enumerate() {
        let spread = cases.iter().skip(n % 23).step_by(23).cloned();
        sum(
            name,
            &mut spread.map(|mut f| {
                change(&mut f);
                f
            }),
        );
    }
    if let Some(to) = &out {
        fs::write(Path::new(to).join("report-bytes.txt"), &sums).unwrap();
    }
    let held = include_str!("fixtures/report-bytes.txt");
    let moved: Vec<&str> = sums
        .lines()
        .filter(|l| !held.lines().any(|h| h == *l))
        .map(|l| l.split_once(' ').unwrap().1)
        .collect();
    assert!(moved.is_empty(), "the reports of these moved: {moved:#?}");
    assert_eq!(sums, held);
}
