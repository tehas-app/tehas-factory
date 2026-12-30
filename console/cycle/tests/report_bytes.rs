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

use serde::Serialize;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs;
use std::ops::{Deref, DerefMut};
use std::path::Path;
use tehas_core::sum::sha256_hex;
use tehas_cycle::report::{last_attempts, report, to_json, Action, Given};
use tehas_cycle::Facts;

/// The fields of a pull request as the code host's list gives them.
const CREATED: &str = "createdAt";
const DRAFT: &str = "isDraft";

/// The facts of one cycle, as they were recorded and then changed.
#[derive(Clone)]
struct Cycle {
    facts: Value,
}

impl Deref for Cycle {
    type Target = Value;
    fn deref(&self) -> &Self::Target {
        &self.facts
    }
}

impl DerefMut for Cycle {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.facts
    }
}

/// The fields of a JSON object.
fn fields(of: impl Serialize) -> Vec<(String, impl Serialize)> {
    let of = serde_json::to_value(of).unwrap();
    of.as_object().unwrap().clone().into_iter().collect()
}

/// One thing changed in the facts of a cycle.
type Change = (&'static str, fn(&mut Cycle));

fn file(f: &mut Cycle, name: &str, text: &str) {
    f["files"][name] = json!(text);
}

/// The entry of the issue in the runner's result, with these fields.
fn entry(f: &mut Cycle, new: impl Serialize) {
    let text = f["files"]["result.json"].as_str().unwrap_or("");
    let mut result: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if !result["issues"][0].is_object() {
        result = json!({"schemaVersion": 5, "issues": [
            {"issue": f["issue"], "status": "handoff", "branch": "feature/x"}]});
    }
    for (k, v) in fields(new) {
        result["issues"][0][k] = json!(v);
    }
    file(f, "result.json", &result.to_string());
}

fn progress(f: &mut Cycle, new: impl Serialize) {
    let text = f["files"]["progress.json"].as_str().unwrap_or("");
    let mut p: Value = serde_json::from_str(text).unwrap_or(json!({"roles": [], "reason": ""}));
    for (k, v) in fields(new) {
        p[k] = json!(v);
    }
    file(f, "progress.json", &p.to_string());
}

fn failure(f: &mut Cycle, kind: &str) {
    progress(
        f,
        json!({"reason": "It broke.", "reviewHeld": false, "failure":
            {"kind": kind, "step": "develop", "role": "builder", "cause": "exit", "message": "It broke."}}),
    );
}

/// The issue's pull requests on the branch, each `(number, state, draft)`.
fn prs(f: &mut Cycle, all: &[(u64, &str, bool)]) {
    let at = tehas_core::time::iso(f["started"].as_i64().unwrap() + 5);
    let issue = f["issue"].clone();
    f["github"]["prs"] = all
        .iter()
        .map(|(n, state, draft)| {
            json!({"url": format!("https://fake.test/acme/widget/c/{n}"), "number": n,
                   "state": state, DRAFT: draft, "title": "x", CREATED: at,
                   "body": format!("Fixes #{issue}"), "headCommit": "abc"})
        })
        .collect();
}

fn approval(f: &mut Cycle, new: impl Serialize) {
    let mut current = json!({"used_by": f["start"]["attempt"], "how": "approved", "input": {}});
    for (k, v) in fields(new) {
        current[k] = json!(v);
    }
    f["approval"] = json!({"current": current, "rests_on": {"by": "bob", "at": 1750000000}});
}

fn lean(f: &mut Cycle) {
    approval(f, json!({"input": {"driver": "lean"}}));
    file(f, "runner_exit", "11\n");
}

fn no_result(f: &mut Cycle) {
    f["files"].as_object_mut().unwrap().remove("result.json");
}

fn refused(f: &mut Cycle, rc: i64) {
    no_result(f);
    f["files"].as_object_mut().unwrap().remove("runner_exit");
    f["rc"] = json!(rc);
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
    ("a provider's failure", |f| failure(f, "provider")),
    ("a tool's failure", |f| failure(f, "tool")),
    ("pull requests not read", |f| {
        f["github"]["prs"] = Value::Null
    }),
    ("no pull request", |f| prs(f, &[])),
    ("an open pull request", |f| prs(f, &[(9, "OPEN", false)])),
    ("a draft", |f| prs(f, &[(9, "OPEN", true)])),
    ("a merged pull request", |f| {
        prs(f, &[(8, "CLOSED", false), (9, "MERGED", false)])
    }),
    ("a merged pull request and a merged status", |f| {
        f["rc"] = json!(0);
        entry(f, json!({"status": "merged"}));
        prs(f, &[(9, "MERGED", false)]);
    }),
    ("a closed pull request", |f| prs(f, &[(9, "CLOSED", false)])),
    ("another issue's pull request", |f| {
        prs(f, &[(9, "OPEN", false)]);
        f["github"]["prs"][0]["body"] = json!("Fixes #99");
    }),
    ("a pull request with no number", |f| {
        prs(f, &[(9, "OPEN", false)]);
        f["github"]["prs"][0]["number"] = Value::Null;
    }),
    ("a wait for a merge", |f| {
        f["rc"] = json!(10);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge"}),
        );
        progress(f, json!({"reviewHeld": false}));
        prs(f, &[(9, "OPEN", false)]);
        f["github"]["attention"] = json!(false);
    }),
    ("a wait for a merge with the labels not read", |f| {
        f["rc"] = json!(10);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge"}),
        );
        progress(f, json!({"reviewHeld": false}));
        prs(f, &[(9, "OPEN", false)]);
        f["github"]["attention"] = Value::Null;
    }),
    ("a held review", |f| {
        f["rc"] = json!(11);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge"}),
        );
        progress(f, json!({"reviewHeld": true}));
        prs(f, &[(9, "OPEN", false)]);
    }),
    ("a stop at the checks", |f| {
        f["rc"] = json!(10);
        entry(f, json!({"status": "handoff", "cap": "ci-retry"}));
        prs(f, &[(9, "OPEN", false)]);
        f["github"]["checks"] = json!("none");
    }),
    ("a lean draft", |f| {
        f["rc"] = json!(10);
        lean(f);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge"}),
        );
        prs(f, &[(9, "OPEN", true)]);
    }),
    ("a lean pull request not ready", |f| {
        f["rc"] = json!(10);
        lean(f);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge"}),
        );
        prs(f, &[(9, "OPEN", false)]);
    }),
    ("a lean setup", |f| {
        f["rc"] = json!(10);
        lean(f);
        entry(f, json!({"status": "aborted"}));
        failure(f, "setup");
        prs(f, &[]);
    }),
    ("a lean issue with no spec", |f| {
        f["rc"] = json!(11);
        lean(f);
        entry(f, json!({"status": "aborted"}));
        failure(f, "no-spec");
        prs(f, &[]);
    }),
    ("a lean issue not ready", |f| {
        f["rc"] = json!(11);
        lean(f);
        entry(
            f,
            json!({"status": "aborted", "handoff": {"body": "Rule 3.", "channel": "forge"}}),
        );
        prs(f, &[]);
    }),
    ("a lean attempt that kept no change", |f| {
        f["rc"] = json!(10);
        lean(f);
        no_result(f);
        failure(f, "direct-empty");
        prs(f, &[]);
    }),
    ("a refused start", |f| refused(f, 4)),
    ("a refused start of nobody", |f| {
        refused(f, 4);
        f["start"]["by"] = json!("");
        f["start"]["approval_at"] = Value::Null;
    }),
    ("a refused start for changed files", |f| {
        refused(f, 4);
        file(f, "plugin-files-changed", "x");
    }),
    ("a refused lean start", |f| {
        refused(f, 78);
        file(f, "lean-refused", "");
        file(f, "refused", "caps-lacking\nlean 2\n");
    }),
    ("a refused lean start by default", |f| {
        refused(f, 78);
        f["driver_default"] = json!("lean");
        file(f, "lean-refused", "");
    }),
    ("a lean start that was given what lean never takes", |f| {
        refused(f, 78);
        file(f, "lean-refused", "");
        file(f, "refused", "caps-lacking\nnever-taken --x\n");
    }),
    ("a step of tehas work that failed", |f| refused(f, 78)),
    ("a step of tehas work that failed by name", |f| {
        refused(f, 78);
        file(f, "refused", "install-failed 7\n");
    }),
    ("a sandbox that cannot push", |f| refused(f, 3)),
    ("a refresh that cannot push", |f| {
        refused(f, 3);
        f["start"]["how"] = json!("refresh");
        f["start"]["attention"] = json!(true);
        approval(f, json!({"how": "refresh", "refresh_pr": 9}));
    }),
    ("a refresh", |f| {
        f["start"]["how"] = json!("refresh");
        approval(f, json!({"how": "refresh", "refresh_pr": 9}));
        prs(f, &[(9, "MERGED", false)]);
        f["github"]["prs"][0][CREATED] = json!("2020-01-01T00:00:00Z");
    }),
    ("a refused refresh", |f| {
        refused(f, 4);
        f["start"]["how"] = json!("refresh");
        approval(f, json!({"how": "refresh", "refresh_pr": 9}));
    }),
    ("a refresh that conflicts", |f| {
        refused(f, 78);
        f["start"]["how"] = json!("refresh");
        file(
            f,
            "refresh-conflict",
            r#"{"pr": 9, "branch": "main", "paths": ["src/a.rs"], "more": 2}"#,
        );
    }),
    ("an approval not read", |f| {
        f["approval"] = json!({"error": "busy"})
    }),
    ("a record not read", |f| {
        f["record"] = json!({"error": "busy"})
    }),
    ("an image on record", |f| {
        f["record"]["cycle"]["image"] = json!(format!("sha256:{}", "a".repeat(64)));
        f["record"]["cycle"]["rukas_commit"] = json!("abcdef1234");
        f["image_built"] = json!("2026-10-01T00:00:00Z");
    }),
    ("a comments retry", |f| {
        approval(f, json!({"how": "answer", "input": {"retry_context": [1]}}));
        file(f, "comments", "native\n");
        entry(
            f,
            json!({"comments": {"read": true, "count": 4, "dropped": 1}}),
        );
    }),
    ("a workspace marked", |f| {
        f["workspaces_marked"] = json!(true);
        f["workdir_dir"] = json!(false);
        f["aside"] = json!(["/home/tehas/work/widget-7.before-retry.1767100000"]);
    }),
    ("the same park again", |f| {
        f["rc"] = json!(20);
        entry(
            f,
            json!({"status": "aborted", "failedStep": "develop", "cap": "budget"}),
        );
        progress(f, json!({"reason": "", "failure": null}));
        prs(f, &[]);
        f["history"] = json!({"rows": [{"kind": "cycle", "parked": true, "step": "develop", "cap": "budget"}]});
    }),
    ("a failed step and a later last one", |f| {
        entry(
            f,
            json!({"failedStep": "review", "steps": [{"step": "commit"}]}),
        );
    }),
    ("a person's stop after refused starts", |f| {
        no_result(f);
        file(f, "forks", "12\n512\n");
        file(f, "stopped", "1760000000 alice\n");
    }),
    ("a merged pull request of an earlier start", |f| {
        prs(f, &[(9, "MERGED", false)]);
        f["github"]["prs"][0][CREATED] = json!("2020-01-01T00:00:00Z");
    }),
    ("an open pull request beside a merged one", |f| {
        prs(f, &[(8, "MERGED", false), (9, "OPEN", false)]);
    }),
    ("a lean draft said to be ready", |f| {
        f["rc"] = json!(10);
        lean(f);
        entry(
            f,
            json!({"status": "handoff", "cap": "awaiting-human-merge", "prState": "ready"}),
        );
        progress(f, json!({"reviewHeld": false}));
        prs(f, &[(9, "OPEN", true)]);
        f["github"]["attention"] = json!(false);
    }),
    ("a refused start with a closed pull request", |f| {
        f["rc"] = json!(4);
        entry(f, json!({"status": "running", "branch": "feature/x"}));
        prs(f, &[(9, "CLOSED", false)]);
    }),
];

/// The report of these facts, whole: every field of it, and every wording of
/// its writes, before and after the read of the last attempt.
fn whole(facts: &Cycle) -> (String, &'static str) {
    let mut f = Facts::from_json(&facts.facts).unwrap();
    f.site = common::fixture_site();
    let mut gh = Given(facts["github"].clone());
    let mut r = report(&f, &mut gh);
    let mut out = format!("{r:#?}\n{:#}\n", to_json(&r, f.issue));
    last_attempts(&mut r, &f, &mut gh);
    writeln!(out, "{:#}", to_json(&r, f.issue)).unwrap();
    (out, r.arm)
}

/// The cases of tests/fixtures as they are.
fn recorded() -> Vec<Cycle> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut cases: Vec<Cycle> = vec![];
    for suite in [
        "crash", "handoff", "park", "record", "result", "start", "stop",
    ] {
        let text = fs::read_to_string(dir.join(format!("{suite}.json"))).unwrap();
        let all: Vec<Value> = serde_json::from_str(&text).unwrap();
        cases.extend(all.into_iter().map(|c| Cycle {
            facts: c["facts"].clone(),
        }));
    }
    cases
}

/// A tree that a start set aside may hold the only copy of some work, and nobody looks
/// at an issue that is merged or waits: each comment on an end says where one is.
#[test]
fn every_comment_on_an_end_names_the_tree_that_was_set_aside() {
    let tree = "/home/tehas/work/widget-7.before-retry.1767100000";
    let nothing: Change = ("as it is", |_| {});
    let cases = recorded();
    let mut arms = std::collections::BTreeSet::new();
    let mut quiet = std::collections::BTreeSet::new();
    // Every case as it is, and the spread of them that the sums have for each change.
    for (n, (name, change)) in [&nothing].into_iter().chain(CHANGES).enumerate() {
        let (first, step) = match n {
            0 => (0, 1),
            n => ((n - 1) % 23, 23),
        };
        for mut c in cases.iter().skip(first).step_by(step).cloned() {
            change(&mut c);
            c["aside"] = json!([tree]);
            c["home"] = json!("");
            let mut f = Facts::from_json(&c.facts).unwrap();
            f.site = common::fixture_site();
            let r = report(&f, &mut Given(c["github"].clone()));
            for a in &r.actions {
                let bodies = match a {
                    Action::Comment { ok, stuck } => vec![ok.clone(), stuck.clone()],
                    Action::Park(p) => vec![p.question(f.issue, false).1],
                    _ => continue,
                };
                if !bodies.iter().all(|b| b.contains(tree)) {
                    quiet.insert((r.arm, *name));
                }
            }
            arms.insert(r.arm);
        }
    }
    assert!(quiet.is_empty(), "{quiet:#?}");
    assert!(arms.len() > 14, "{arms:?}");
}

#[test]
fn the_whole_report_of_many_cycles_is_these_bytes() {
    let cases = recorded();
    let out = std::env::var_os("REPORT_BYTES_OUT");
    let mut sums = String::new();
    let mut arms = std::collections::BTreeSet::new();
    let mut sum = |name: &str, of: &mut dyn Iterator<Item = Cycle>| {
        let mut text = String::new();
        for (i, facts) in of.enumerate() {
            let (said, arm) = whole(&facts);
            arms.insert(arm);
            writeln!(text, "== {name}, {i}\n{said}").unwrap();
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
    for arm in [
        "awaiting-merge",
        "died-with-pr",
        "handoff-parked",
        "issue-closed",
        "merged",
        "merged-claimed",
        "merged-outside",
        "never-ran",
        "not-ready",
        "parked",
        "pr-closed",
        "provider",
        "prs-unread",
        "push-fault",
        "refresh-conflict",
    ] {
        assert!(arms.contains(arm), "no cycle here ends in the arm {arm}");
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
