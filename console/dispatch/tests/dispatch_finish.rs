//! tehasbot dispatch without the test seams, filling the slots, stopping
//! finished cycles and the retry after a provider outage: the cases that
//! need the process. The decisions are the fixtures of finish.json.

mod common;

use common::*;
use serde_json::json;
use std::fs;
use std::process::{Command, Stdio};

fn world() -> World {
    let w = World::new("finish");
    w.mesh_curl();
    w
}

/// Pull requests of the bot's, each `(no, n, state, at)`: from issue `n`'s
/// own branch, in a state, opened and last updated at a time, written to
/// `file` as the code host's list gives them, in the order given.
fn own_prs(w: &World, file: &str, prs: &[(u64, u64, &str, &str)]) {
    let all: Vec<_> = prs
        .iter()
        .map(|&(no, n, state, at)| {
            let mut p = json!({"number": no, "state": state, "body": format!("Fixes #{n}"),
                "headRefName": format!("feature/issue-{n}-x"), "createdAt": at, "updatedAt": at,
                "author": {"login": "tehas-bot[bot]", "databaseId": 903}});
            match state {
                "MERGED" => p["mergedAt"] = json!(at),
                "CLOSED" => p["closedAt"] = json!(at),
                _ => {}
            }
            p
        })
        .collect();
    w.fx_json(file, &json!(all));
}

/// A running cycle of #9: its lock held, its start on record by hand, and
/// the stop it would be given recorded.
fn running_9(w: &World) {
    w.stub("fake-stop", "");
    w.env("TEHAS_CYCLE_STOP_CMD", "fake-stop");
    w.ready(&[7]);
    w.hold(9);
    let r = w.store(&["cycle-start", "9", "--by-hand"]);
    assert_eq!(r.rc, 0, "{}", r.out);
}

/// The file of the list the poll read before the code host did, by gh
/// with `--limit`: what a case writes there is all that read saw.
const CUT_LIST: &str = "prlist.json";

#[test]
fn an_older_merged_pull_request_does_not_stop_a_cycle_whose_newer_one_is_open() {
    let w = world();
    running_9(&w);
    let older = (90, 9, "MERGED", "2099-01-01T00:00:00Z");
    let newer = (91, 9, "OPEN", "2099-02-01T00:00:00Z");
    // The whole list, newest updated first, as the code host pages it.
    own_prs(&w, "pulls.json", &[newer, older]);
    own_prs(&w, CUT_LIST, &[older]);
    let r = w.poll();
    lacks(&r.out, "stop #9");
    assert_eq!(w.calls("fake-stop"), "");
}

#[test]
fn with_no_cycle_running_the_bot_s_pull_requests_are_not_asked_for() {
    let w = world();
    w.poll();
    lacks(&w.gh(), "pr list");
}

// --- A cycle a provider outage parked ---------------------------------------

const MESH: &str = r#"{"data":[{"id":"test-model"}]}"#;

/// A verb of the store under the issue's lock.
fn store_locked(w: &World, n: u64, args: &[&str]) {
    fs::create_dir_all(w.cycles_dir()).unwrap();
    let out = Command::new("flock")
        .args(["-w", "5"])
        .arg(w.cycles_dir().join(format!("{n}.lock")))
        .arg(w.home.join("libexec/store"))
        .args(args)
        .env("TEHAS_HOME", &w.home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "store {args:?}: {out:?}");
}

/// Issue 7 was parked on `reason` after a cycle `by` started at 02:00 ("-"
/// for by hand), its question unticked, and the endpoint answers again.
fn outage_parked(by: &str, reason: &str) -> World {
    let w = world();
    w.fx("ready.json", "[]");
    w.fx(
        "asking.json",
        r#"[{"number":7,"labels":[{"name":"needs-human-attention"},{"name":"tehas:question"}]}]"#,
    );
    w.comments(7, &park_body(&[" ", " "]), "", json!([]));
    w.mesh(Some(MESH));
    let s = epoch("2026-01-01T02:00:00Z");
    if by == "-" {
        w.t_started(7, Some(s), &["--by-hand"]);
    } else {
        w.t_approve(7, by, "approved", s - 60, &[]);
        w.t_started(7, Some(s), &[]);
    }
    store_locked(
        &w,
        7,
        &[
            "cycle-end",
            "7",
            "--attempt",
            "1",
            "--status",
            "handoff",
            "--cap",
            "step-failed:adversarial",
            "--provider",
            "--parked",
        ],
    );
    w.t_park(7, reason, "4001", &[]);
    w.fx(
        "issue-7.json",
        r#"{"state":"OPEN","labels":[{"name":"needs-human-attention"},{"name":"tehas:question"}]}"#,
    );
    w
}

fn park_is(w: &World, filter: &str) -> String {
    jq(filter, &w.park_of().to_string())
}

#[test]
fn an_outage_park_of_a_cycle_started_by_hand_asks_for_no_retry_nothing_starts_nothing_is_said() {
    let w = outage_parked("-", "provider-outage");
    let r = w.poll();
    assert_eq!(w.calls("fake-start"), "");
    lacks(&w.gh(), "issue edit");
    assert_eq!(w.marks(None), 0);
    lacks(&r.out, "provider outage");
    assert_eq!(park_is(&w, "[.automatic, .retries]"), "[false,0]");
}
