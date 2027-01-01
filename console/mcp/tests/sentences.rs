// Every sentence a tool of the server refuses with, and its status, as a
// client reads them: the whole body, byte for byte. The errors behind them
// have types (src/error.rs); these tests say that no sentence moved with them.

use crate::common::SESSIONS_SHAPE;
use crate::logs::turn;
use mcp::keys::{parse_keys, Setting};
use mcp::logs::acquire;
use mcp::rpc::{handle, Request};
use mcp::tools::Dirs;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tehas_core::home::Home;
use tehas_core::testdir::TestDir;
use tehas_core::time::{iso, now};

const KEY: &str = "abcdefghijklmnopqrstuvwxyz012345";
const STAMP: &str = "261021-100000";

/// The directories of a server, empty until a test writes them.
struct World {
    root: TestDir,
    dirs: Dirs,
}

impl World {
    fn new(name: &str) -> World {
        let root = TestDir::new(&format!("mcp-said-{name}"));
        let dirs = Dirs {
            live: Home::new(&*root).live_dir(),
            sessions: root.join("mcp"),
            logs: root.join("logs"),
            links: mcp::tools::no_links,
        };
        for d in [&dirs.live, &dirs.sessions, &dirs.logs] {
            std::fs::create_dir_all(d).unwrap();
        }
        World { root, dirs }
    }

    /// A published file, by its name.
    fn live(&self, file: &str) -> PathBuf {
        self.dirs.live.join(file)
    }

    /// Writes a file, by its path or its place in the world.
    fn put(&self, file: impl AsRef<Path>, text: impl AsRef<[u8]>) -> PathBuf {
        let path = self.root.join(file);
        clear(&path);
        std::fs::write(&path, text).unwrap();
        path
    }

    /// A directory where the file should be: it is there and cannot be read.
    fn block(&self, file: impl AsRef<Path>) {
        let path = self.root.join(file);
        clear(&path);
        std::fs::create_dir(path).unwrap();
    }

    fn link(&self, file: impl AsRef<Path>) {
        let path = self.root.join(file);
        clear(&path);
        std::os::unix::fs::symlink("/dev/null", path).unwrap();
    }

    fn runs(&self, rows: &[String]) {
        let head =
            json!({"api": 1, "days": 30, "generatedAt": iso(now()), "sessions": SESSIONS_SHAPE});
        let lines: String = rows.iter().map(|r| format!("{r}\n")).collect();
        self.put("mcp/sessions.jsonl", format!("{head}\n{lines}"));
    }

    /// The tool answers this call with this sentence, and with nothing else.
    #[track_caller]
    fn says(&self, tool: &str, args: impl Serialize, sentence: &str) {
        let args = json!(args);
        let (status, body) = ask(&self.dirs, tool, &args);
        let want = format!(
            r#"{{"id":1,"jsonrpc":"2.0","result":{{"content":[{{"text":{},"type":"text"}}],"isError":true,"resultType":"complete"}}}}"#,
            json!(sentence)
        );
        assert_eq!(
            (status, body.as_str()),
            (200, want.as_str()),
            "{tool} {args}"
        );
    }

    /// `says` for one tool and many arguments.
    #[track_caller]
    fn refuses(&self, tool: &str, cases: &[(impl Serialize, &str)]) {
        for (args, sentence) in cases {
            self.says(tool, args, sentence);
        }
    }
}

fn clear(path: &Path) {
    if path.is_dir() {
        std::fs::remove_dir_all(path).unwrap();
    } else {
        std::fs::remove_file(path).ok();
    }
}

fn ask(dirs: &Dirs, tool: &str, args: &impl Serialize) -> (u16, String) {
    let keys = parse_keys([(&Setting::Full, KEY), (&Setting::Dashboard, "")]).unwrap();
    let body = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": tool, "arguments": args}})
    .to_string();
    let headers = [
        ("Authorization", format!("Bearer {KEY}")),
        ("MCP-Protocol-Version", "2025-11-25".to_string()),
    ];
    let req = Request {
        method: "POST",
        headers: headers.map(|(k, v)| (k.to_string(), v)).to_vec(),
        body: body.as_bytes(),
    };
    let r = handle(&req, &keys, dirs, "v9.9.9");
    (r.status, String::from_utf8(r.body).unwrap())
}

/// The line of one work run of `issue`, started a minute ago, with `more`.
fn run(issue: u64, more: impl Serialize) -> String {
    let t = now() - 60;
    let mut r = json!({"id": format!("work-{issue}-1792485967"), "kind": "work", "issue": issue,
                       "started": iso(t), "ended": iso(t + 30), "outcome": "merged", "logs": []});
    for (k, v) in json!(more).as_object().unwrap() {
        r[k] = v.clone();
    }
    r.to_string()
}

fn log_name(issue: u64, suffix: &str) -> String {
    format!("work-{issue}-{STAMP}{suffix}")
}

fn logged(issue: u64, word: &str, name: &str) -> String {
    run(
        issue,
        json!({"logs": [{"word": word, "name": name, "bytes": 1}]}),
    )
}

const GONE_ID: &str = "work-9-1792485967";

#[test]
fn a_tool_the_server_has_not() {
    let w = World::new("unknown");
    let (status, body) = ask(&w.dirs, "factory_nothing", &json!({}));
    assert_eq!(status, 200);
    assert_eq!(
        body,
        r#"{"error":{"code":-32602,"message":"Unknown tool"},"id":1,"jsonrpc":"2.0"}"#
    );
}

#[test]
fn a_live_file_that_does_not_answer() {
    let w = World::new("live");
    let files = [
        "health.json",
        "status.json",
        "endings.json",
        "running.json",
        "disk.json",
    ];
    for (file, tool, args) in [
        ("health.json", "factory_status", json!({})),
        ("status.json", "factory_status", json!({})),
        ("status.json", "factory_issues", json!({})),
        (
            "health.json",
            "factory_issues",
            json!({"stage": "planning"}),
        ),
        ("endings.json", "factory_endings", json!({})),
        ("health.json", "factory_endings", json!({})),
        ("running.json", "factory_console", json!({"issue": 1})),
        ("disk.json", "factory_disk", json!({})),
    ] {
        for f in files {
            w.put(w.live(f), "{}");
        }
        let at = w.live(file);
        clear(&at);
        w.says(tool, args.clone(), &format!("{file} not published"));
        w.block(&at);
        w.says(tool, args.clone(), &format!("{file} could not be read"));
        w.put(&at, "{\"a\":");
        w.says(tool, args, &format!("{file} is not complete JSON"));
    }
}

/// The tools that read a live file beside the snapshot answer without one
/// that is not there, and refuse one they cannot read.
#[test]
fn a_live_file_beside_the_runs() {
    let _t = turn();
    let w = World::new("beside");
    w.runs(&[run(7, json!({}))]);
    let id = json!({"id": "work-7-1792485967"});
    for (file, tool, args) in [
        ("status.json", "factory_sessions", json!({})),
        ("status.json", "factory_session", id),
        ("status.json", "factory_failures", json!({})),
        ("status.json", "factory_issue", json!({"issue": 7})),
        ("running.json", "factory_issue", json!({"issue": 7})),
        ("health.json", "factory_issue", json!({"issue": 7})),
        (
            "running.json",
            "factory_log",
            json!({"issue": 7, "file": "err"}),
        ),
        (
            "running.json",
            "factory_log",
            json!({"id": GONE_ID, "file": "err"}),
        ),
    ] {
        let at = w.live(file);
        w.block(&at);
        w.says(tool, args.clone(), &format!("{file} could not be read"));
        w.put(&at, "{\"a\":");
        w.says(tool, args, &format!("{file} is not complete JSON"));
        clear(&at);
    }
}

#[test]
fn a_disk_reading_that_is_none() {
    let w = World::new("disk");
    for (text, why) in [
        ("[]", "is not one object"),
        (r#"{"api":2}"#, "is of another api"),
        (r#"{"api":1}"#, "names no file system"),
    ] {
        w.put(w.live("disk.json"), text);
        w.says("factory_disk", json!({}), &format!("disk.json {why}"));
    }
}

#[test]
fn the_arguments_of_the_live_tools() {
    let w = World::new("live-args");
    w.refuses(
        "factory_issues",
        &[(
            json!({"stage": "done"}),
            "stage is one of queued, planning, running, awaiting, stopped, completed",
        )],
    );
    let issue = "issue is an integer from 1 to 999999999";
    let bytes = "bytes is from 1 to 65536";
    w.refuses(
        "factory_console",
        &[
            (json!({}), issue),
            (json!({"issue": 0}), issue),
            (json!({"issue": 1, "bytes": 0}), bytes),
        ],
    );
    let none = "no running cycle for issue 5";
    for running in [r#"{"cycles":[]}"#, "[]"] {
        w.put(w.live("running.json"), running);
        w.says("factory_console", json!({"issue": 5}), none);
    }
}

/// The header of the runs' file, by each tool that opens it.
#[test]
fn a_runs_file_that_does_not_answer() {
    let _t = turn();
    let w = World::new("runs");
    let calls = [
        ("factory_sessions", json!({})),
        ("factory_session", json!({"id": GONE_ID})),
        ("factory_failures", json!({})),
        ("factory_issue", json!({"issue": 9})),
        ("factory_park", json!({"issue": 9})),
        ("factory_log", json!({"id": GONE_ID, "file": "err"})),
        ("factory_search", json!({"issue": 9, "text": "abc"})),
    ];
    let all_say = |why: &str| {
        for (tool, args) in &calls {
            w.says(tool, args.clone(), &format!("sessions.jsonl {why}"));
        }
    };
    all_say("not written");
    w.block("mcp/sessions.jsonl");
    all_say("could not be read");
    let long = json!({"api": 1, "days": 30, "sessions": SESSIONS_SHAPE,
                      "filler": "x".repeat(1024 * 1024)});
    for (head, why) in [
        (long.to_string(), "could not be read"),
        (String::new(), "has no header"),
        ("no json".into(), "has no header"),
        (r#"{"api":2}"#.into(), "has a header of another api"),
        (
            r#"{"api":1,"sessions":1}"#.into(),
            "has a header of another shape: run tehas update, or analytics sessions, to rewrite it",
        ),
        (
            json!({"api": 1, "sessions": SESSIONS_SHAPE, "days": 0}).to_string(),
            "has a header without days",
        ),
    ] {
        w.put("mcp/sessions.jsonl", format!("{head}\n"));
        all_say(why);
    }
    clear(&w.dirs.sessions);
    w.put("mcp", "a file where the folder should be");
    all_say("could not be read");
}

#[test]
fn a_counts_file_that_does_not_answer() {
    let w = World::new("counts");
    let says = |why: &str| {
        w.says(
            "factory_outcomes",
            json!({}),
            &format!("outcomes.jsonl {why}"),
        )
    };
    says("not written");
    w.block("mcp/outcomes.jsonl");
    says("could not be read");
    let shape = tehas_core::snapshot::OUTCOMES_SHAPE;
    let whole = json!({"api": 1, "days": 30, "outcomes": shape, "file": "outcomes.jsonl",
                       "by": "week", "generatedAt": iso(now())});
    let but = |key: &str, v: Value| {
        let mut head = whole.clone();
        head[key] = v;
        head.to_string()
    };
    for (head, why) in [
        (
            but("filler", json!("x".repeat(1024 * 1024))),
            "could not be read",
        ),
        ("no json".into(), "has no header"),
        (but("api", json!(2)), "has a header of another api"),
        (but("days", json!(0)), "has a header without days"),
        (but("outcomes", json!(0)), "has a header of another shape"),
        (but("file", json!("x")), "has a header for another file"),
        (but("by", json!("day")), "has a header without a grouping"),
        (but("generatedAt", json!(1)), "has a header without a time"),
    ] {
        w.put("mcp/outcomes.jsonl", format!("{head}\n"));
        says(why);
    }
    w.put("mcp/outcomes.jsonl", format!("{whole}\n"));
    w.says(
        "factory_outcomes",
        json!({}),
        "the host writes its counts grouped by week, not version",
    );
    clear(&w.dirs.sessions);
    w.put("mcp", "a file where the folder should be");
    says("could not be read");
}

#[test]
fn the_arguments_of_the_counts() {
    let w = World::new("counts-args");
    w.refuses(
        "factory_outcomes",
        &[
            (json!({"by": "day"}), "by is one of version, week"),
            (json!({"by": 1}), "by is one of version, week"),
            (
                json!({"tehasVersion": "a b"}),
                "tehasVersion is 1 to 64 of A-Za-z0-9._+-",
            ),
            (
                json!({"rukasVersion": 1}),
                "rukasVersion is 1 to 64 of A-Za-z0-9._+-",
            ),
            (
                json!({"since": "2026"}),
                "since is YYYY-MM-DD or YYYY-MM-DDTHH:MM:SSZ",
            ),
            (
                json!({"until": "2026-13-40"}),
                "until is YYYY-MM-DD or YYYY-MM-DDTHH:MM:SSZ",
            ),
        ],
    );
}

#[test]
fn the_arguments_of_the_runs() {
    let w = World::new("runs-args");
    w.runs(&[run(7, json!({}))]);
    let outcomes = format!("outcome is one of {}", mcp::sessions::OUTCOMES.join(", "));
    let hows = format!("how is one of {}", mcp::sessions::HOWS.join(", "));
    let kinds = format!("kind is one of {}", mcp::sessions::KINDS.join(", "));
    w.refuses(
        "factory_sessions",
        &[
            (json!({"outcome": "x"}), outcomes.as_str()),
            (json!({"kind": 1}), kinds.as_str()),
            (json!({"how": "x"}), hows.as_str()),
            (
                json!({"failureKind": ""}),
                "failureKind is 1 to 64 of A-Za-z0-9._+-",
            ),
            (
                json!({"image": "sha256:zz"}),
                "image is an image id sha256:<hex>, or 12 to 64 of its hex",
            ),
            (
                json!({"issue": 1_000_000_000}),
                "issue is an integer from 1 to 999999999",
            ),
            (json!({"limit": 201}), "limit is from 1 to 200"),
            (json!({"before": "x"}), "before is a session id"),
            (
                json!({"before": GONE_ID}),
                "before is not a session of the last 30 days",
            ),
        ],
    );
    w.refuses(
        "factory_session",
        &[
            (json!({}), "id is a string like work-12-1792485967"),
            (json!({"id": "../x"}), "id is like work-12-1792485967"),
            (
                json!({"id": GONE_ID}),
                "no session work-9-1792485967 in the last 30 days",
            ),
        ],
    );
    let by = "by is one of version, image";
    w.says("factory_failures", json!({"by": "week"}), by);
    w.says(
        "factory_issue",
        json!({"issue": -1}),
        "issue is an integer from 1 to 999999999",
    );
    w.says(
        "factory_issue",
        json!({"issue": 9}),
        "no cycle of the last 30 days and no stage for issue 9",
    );
}

#[test]
fn a_run_of_another_shape() {
    let w = World::new("shape");
    w.runs(&[run(7, json!({"attempt": "one"}))]);
    w.says(
        "factory_session",
        json!({"id": "work-7-1792485967"}),
        "sessions.jsonl has session work-7-1792485967 that does not match the schema: attempt: a string, not integer",
    );
    // A page that ends at a run without an id has no marker for the next.
    let bare = run(7, json!({"id": null}));
    w.runs(&[bare.clone(), bare]);
    w.says(
        "factory_sessions",
        json!({"limit": 1}),
        "sessions.jsonl gives an answer that does not match the schema of factory_sessions: next: null, not string",
    );
}

#[test]
fn a_stop_that_is_not_there() {
    let w = World::new("stop");
    w.runs(&[run(7, json!({}))]);
    w.refuses(
        "factory_park",
        &[
            (json!(null), "arguments are an object with issue"),
            (
                json!({"issue": 7, "days": 1}),
                "days is not an argument: issue is",
            ),
            (json!({}), "issue is an integer from 1 to 999999999"),
            (
                json!({"issue": 7}),
                "issue 7 has no stopped work run in the last 30 days",
            ),
        ],
    );
}

#[test]
fn the_dispatchers_log() {
    let w = World::new("dispatch");
    let decisions = |why: &str| {
        w.says(
            "factory_decisions",
            json!({}),
            &format!("dispatch.log {why}"),
        );
    };
    let events = |why: &str| w.says("factory_events", json!({}), &format!("dispatch.log {why}"));
    decisions("is not written yet");
    w.block("logs/dispatch.log");
    decisions("is not a plain file");
    events("is not a plain file");
    w.link("logs/dispatch.log");
    decisions("is not a plain file");
    events("is not a plain file");
    clear(&w.root.join("logs/dispatch.log"));
    w.link("logs/dispatch.log.1");
    w.says(
        "factory_events",
        json!({}),
        "dispatch.log.1 is not a plain file",
    );
    clear(&w.root.join("logs/dispatch.log.1"));
    w.link("logs/refresh.log");
    w.says(
        "factory_events",
        json!({}),
        "refresh.log is not a plain file",
    );
    clear(&w.dirs.logs);
    w.put("logs", "a file where the folder should be");
    decisions("could not be read");
    events("could not be read");
}

#[test]
fn the_arguments_of_the_dispatchers_log() {
    let w = World::new("dispatch-args");
    w.refuses(
        "factory_decisions",
        &[
            (json!([]), "the arguments are an object"),
            (
                json!({"after": 1}),
                "after is not an argument; limit is the only one",
            ),
            (json!({"limit": 0}), "limit is from 1 to 200"),
            (json!({"limit": null}), "limit is from 1 to 200"),
        ],
    );
    let after = "after is a cursor from an earlier answer's next";
    let over = "99999999999999999999.0.0.0123456789abcdef";
    w.refuses(
        "factory_events",
        &[
            (json!("x"), "the arguments are an object"),
            (
                json!({"since": 1}),
                "since is not an argument: factory_events takes after and limit",
            ),
            (json!({"limit": 501}), "limit is from 1 to 500"),
            (json!({"after": 1}), after),
            (json!({"after": "x"}), after),
            (json!({"after": format!("1.{over}.{over}")}), after),
        ],
    );
}

#[test]
fn the_arguments_of_a_log() {
    let _t = turn();
    let w = World::new("log-args");
    let id = GONE_ID;
    let words = "file is one of transcript, err, preflight, console, result, dispatch, progress";
    w.refuses(
        "factory_log",
        &[
            (json!({"file": "err"}), "give id or issue"),
            (
                json!({"id": id, "issue": 9, "file": "err"}),
                "give id or issue, not both",
            ),
            (
                json!({"id": 9, "file": "err"}),
                "id is a string like work-12-1792485967",
            ),
            (
                json!({"id": "x", "file": "err"}),
                "id is like work-12-1792485967",
            ),
            (
                json!({"issue": 0, "file": "err"}),
                "issue is an integer from 1 to 999999999",
            ),
            (json!({"id": id}), words),
            (json!({"id": id, "file": "x"}), words),
            (
                json!({"id": id, "file": "err", "gzip": 1}),
                "gzip is true or false",
            ),
            (
                json!({"id": id, "file": "err", "gzip": true, "offset": 1}),
                "offset and bytes are for plain reads, not gzip",
            ),
            (
                json!({"id": id, "file": "err", "offset": -1}),
                "offset is an integer of at least 0",
            ),
            (
                json!({"id": id, "file": "err", "bytes": 0}),
                "bytes is from 1 to 1048576",
            ),
        ],
    );
}

#[test]
fn a_log_that_is_not_served() {
    let _t = turn();
    let w = World::new("log");
    let read = |issue: u64, sentence: &str| {
        w.says(
            "factory_log",
            json!({"id": format!("work-{issue}-1792485967"), "file": "err"}),
            sentence,
        );
    };
    let search = |issue: u64, sentence: &str| {
        w.says(
            "factory_search",
            json!({"issue": issue, "text": "abc"}),
            sentence,
        );
    };
    let name = log_name(7, ".jsonl.err");
    let twice = json!([{"word": "err", "name": name, "bytes": 1},
                       {"word": "err", "name": name, "bytes": 1}]);
    w.runs(&[
        logged(7, "err", &name),
        run(1, json!({})),
        logged(2, "result", &log_name(2, ".jsonl.result.json")),
        logged(3, "err", "../../etc/passwd"),
        run(4, json!({"logs": twice})),
        run(5, json!({"kind": "other"})),
    ]);
    read(9, "no session work-9-1792485967 in the last 30 days");
    read(1, "the session has no err log; its logs are none");
    read(2, "the session has no err log; its logs are result");
    read(3, "err has a name in the snapshot that is not a log's");
    search(3, "err has a name in the snapshot that is not a log's");
    let lists = "sessions.jsonl lists the err log of work-4-1792485967 twice";
    read(4, lists);
    search(4, lists);
    read(5, "the session has no kind and issue to find its logs by");
    search(
        5,
        "sessions.jsonl has no session work-5-1792485967 with a kind and issue to find its logs by",
    );
    w.says(
        "factory_log",
        json!({"issue": 7, "file": "err"}),
        "no running cycle for issue 7",
    );

    let at = format!("logs/{name}");
    let both = |why: &str| {
        read(7, why);
        search(7, why);
    };
    both("err is gone");
    w.block(&at);
    both("err is not a plain file");
    w.link(&at);
    both("err is not a plain file");
    let path = w.put(&at, "");
    std::fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_len(16 * 1024 * 1024 + 1))
        .unwrap();
    both("err is over 16 MiB and is not served");
    w.put(&at, "\n".repeat(1_000_001));
    both("err has over 1,000,000 lines and is not served");
    w.put(&at, "012345678\n");
    w.says(
        "factory_log",
        json!({"id": "work-7-1792485967", "file": "err", "offset": 11}),
        "offset is past the end; the size is 10",
    );

    let held = (acquire().unwrap(), acquire().unwrap());
    both("two logs are being sent; try again in a few seconds");
    drop(held);

    clear(&w.dirs.logs);
    w.put("logs", "a file where the folder should be");
    both("err could not be read");
}

#[test]
fn the_arguments_of_a_search() {
    let w = World::new("search-args");
    w.runs(&[run(7, json!({}))]);
    let text = "text is a string of 3 to 200 characters";
    let many = vec![GONE_ID; 51];
    w.refuses(
        "factory_search",
        &[
            (
                json!(null),
                "arguments are an object of text, issue or ids, files and limit",
            ),
            (
                json!({"bytes": 1}),
                "bytes is not an argument: text, issue or ids, files and limit are",
            ),
            (json!({"issue": 7}), text),
            (json!({"text": 1, "issue": 7}), text),
            (
                json!({"text": "abc", "issue": 7, "ids": []}),
                "give issue or ids, not both",
            ),
            (json!({"text": "abc"}), "give issue or ids"),
            (json!({"text": "abc", "ids": []}), "give issue or ids"),
            (
                json!({"text": "abc", "issue": 0}),
                "issue is an integer from 1 to 999999999",
            ),
            (
                json!({"text": "abc", "ids": many}),
                "ids is at most 50 session ids",
            ),
            (
                json!({"text": "abc", "ids": ["x"]}),
                "ids are ids like work-12-1792485967",
            ),
            (
                json!({"text": "abc", "ids": 1}),
                "ids is a list of session ids",
            ),
            (
                json!({"text": "abc", "issue": 7, "files": ["x"]}),
                "files are words of transcript, err, preflight, console, result, dispatch, progress",
            ),
            (
                json!({"text": "abc", "issue": 7, "files": 1}),
                "files is a list of log words",
            ),
            (
                json!({"text": "abc", "issue": 7, "limit": 201}),
                "limit is from 1 to 200",
            ),
            (
                json!({"text": "abc", "ids": ["work-7-1792485967", GONE_ID]}),
                "no session work-9-1792485967 in the last 30 days",
            ),
        ],
    );
}

/// The length of a search's text is read after the runs, and the sentence
/// counts it.
#[test]
fn a_search_text_of_another_length() {
    let _t = turn();
    let w = World::new("search-text");
    w.runs(&[run(7, json!({}))]);
    w.says(
        "factory_search",
        json!({"text": "ab", "issue": 7}),
        "text is 3 to 200 characters, not 2",
    );
}

/// The ticket tools read an issue number as the others do and name it by
/// their own argument.
#[test]
fn the_number_of_a_ticket() {
    let w = World::new("ticket");
    w.says(
        "factory_ticket",
        json!({"number": 0}),
        "number is an integer from 1 to 999999999",
    );
}
