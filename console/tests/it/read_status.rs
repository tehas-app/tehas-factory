//! The status from its sources on: the store's publish and the health run
//! themselves write what the server answers from. What the dispatcher, the
//! dashboard's run and the commands leave is written here as they write it.

use crate::common;

use common::schema_errors;
use mcp::tools::{answer, no_links, Call, Dirs, Output};
use serde_json::{json, Value};
use tehas_core::home::{Home, Live, State};
use tehas_core::lock::Held;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;
use tehas_core::time::{iso, now};
use tehas_core::verb::Verb;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const ISSUE: u64 = 5;

struct Host {
    root: TestDir,
    home: Home,
}

impl Host {
    /// A factory with a store, on which no cycle has run.
    fn new(name: &str) -> Host {
        let root = TestDir::new(&format!("read-{name}"));
        let home = Home::new(root.path());
        for dir in ["libexec", "state", "mcp", "logs"] {
            std::fs::create_dir_all(root.join(dir)).unwrap();
        }
        std::fs::create_dir_all(home.live_dir()).unwrap();
        std::fs::create_dir_all(home.cycles_dir()).unwrap();
        let program = tehas_ops::store::program(root.path());
        write_exe(program, "#!/bin/sh\nexit 1\n").unwrap();
        let init = "init --version v0.0.0 --commit";
        let mut init: Vec<&str> = init.split(' ').chain([COMMIT]).collect();
        init.extend(["--instance", "instance", "--repo", "acme/widget"]);
        for args in [init.as_slice(), &["backup"]] {
            store::call(root.path(), args, &mut std::io::empty()).unwrap();
        }
        let host = Host { root, home };
        host.publish_is_refused(false);
        let answers = host.root.join("answers");
        tehas_ops::store::testing::plant(host.root.path(), &answers);
        host.put(host.home.live(Live::Status), &queue());
        host
    }

    fn put(&self, at: std::path::PathBuf, what: &impl ToString) {
        std::fs::write(at, what.to_string()).unwrap();
    }

    /// Whether the store is busy at each publish of the views alone.
    fn publish_is_refused(&self, is_refused: bool) {
        let text = if is_refused {
            "publish|1|store: busy #0: the read is held|1\n"
        } else {
            ""
        };
        std::fs::write(self.root.join("answers"), text).unwrap();
    }

    /// A cycle on record that has not been heard from yet.
    fn begin_cycle(&self) -> Held {
        let lock = self.home.cycle_note(ISSUE, "lock");
        let held = Held::take(std::fs::File::create(&lock).unwrap()).unwrap();
        let root = self.root.path();
        tehas_ops::store::call(root, &Verb::CycleStartByHand { issue: ISSUE }).unwrap();
        held
    }

    fn start_cycle(&self) -> Held {
        let held = self.begin_cycle();
        let root = self.root.path();
        let beat = Verb::CycleHeartbeat {
            issue: ISSUE,
            attempt: None,
            running: true,
            status: "running".into(),
            step: Some("build".into()),
            text: "Building".into(),
            progress: vec![],
        };
        tehas_ops::store::call(root, &beat).unwrap();
        held
    }

    fn health_runs(&self) {
        let home = self.root.path().display().to_string();
        assert_eq!(tehas_ops::health::run(&[home]), 0);
    }

    /// What the read interface answers, or None where it has no source.
    fn status(&self) -> Option<String> {
        self.answer(&Call::ReadStatus)
    }

    fn answer(&self, call: &Call) -> Option<String> {
        let dirs = Dirs {
            live: self.home.live_dir(),
            sessions: self.root.join("mcp"),
            logs: self.root.join("logs"),
            links: no_links,
        };
        match answer(&dirs, call) {
            Ok((Output::Json(facts), _)) => Some(facts.to_string()),
            Ok((Output::Blob { .. }, _)) => panic!("a status is no file"),
            Err(_) => None,
        }
    }

    fn fields(&self) -> String {
        self.status().unwrap()
    }
}

fn queue() -> String {
    let t = iso(now());
    json!({"generatedAt": t, "queueAt": t, "repo": "acme/widget", "paused": true, "planning": 1,
        "queued": [{"number": 1}, {"number": 2}], "running": [{"number": 5}],
        "awaiting": [{"number": 3}], "stopped": [{"number": 4}], "planned": [{"number": 6}]})
    .to_string()
}

// Harm: a reader starts, stops or updates a factory by an answer that says
// none of what nobody could read.
#[test]
fn no_source_that_cannot_be_read_is_answered_as_none() {
    let host = Host::new("sources");
    let _held = host.start_cycle();
    let t = iso(now());
    let live = |file| host.home.live(file);
    let state = |file| host.home.state(file);
    let sources = [
        (live(Live::Running), Value::Null),
        (live(Live::Status), serde_json::from_str(&queue()).unwrap()),
        (
            live(Live::Demand),
            json!({"time": t, "waiting": 3, "oldest": t}),
        ),
        (
            live(Live::Dispatch),
            json!({"time": t, "why": "count", "hold": "holding: 1 cycle is running (limit 1)",
                "held": [{"issue": 1, "why": "parked", "text": "it parked", "clear": "edit it"}]}),
        ),
        (
            live(Live::Rukas),
            json!({"generatedAt": t, "follow": "release:0", "target": COMMIT,
                "targetVersion": "v0.14.54", "image": COMMIT, "imageName": "tehas/pi-rukas",
                "imageVersion": "v0.14.54", "behind": false}),
        ),
        (
            live(Live::Platform),
            json!({"generatedAt": t, "release": "v2.4.0", "newest": "v2.4.0", "behind": 0,
                "upstream": "releases", "fetchedAt": t}),
        ),
        (
            state(State::Limit),
            json!({"v": 1, "cycles": 1, "plan": true}),
        ),
        (
            state(State::HostMessages),
            json!({"v": 1, "messages": [{"id": "move", "level": "info", "text": "It moves.",
                "link": null, "at": t}]}),
        ),
    ];
    for (file, whole) in &sources[1..] {
        host.put(file.clone(), whole);
    }
    host.health_runs();
    let truth: Value = serde_json::from_str(&host.fields()).unwrap();
    for field in [
        "output",
        "queue",
        "cycles",
        "demand",
        "hold",
        "held",
        "harness",
        "platform",
        "hostMessages",
    ] {
        assert!(truth.get(field).is_some(), "{field}: {truth}");
    }
    assert_eq!(truth["cycles"][0]["issue"], ISSUE);
    assert_eq!(truth["limit"]["state"], "ok");
    assert_eq!(truth["hostMessages"]["list"][0]["id"], "move");
    assert_eq!(truth["stale"], false);

    // The marks that an answer gives in place of a value.
    let marks = [
        ("limit", json!({"state": "unreadable"})),
        ("hostMessages", json!({"unreadable": true})),
    ];
    let holds_to_the_truth = |case: &str| {
        let Some(got) = host.status() else {
            return;
        };
        let got: Value = serde_json::from_str(&got).unwrap();
        // The tool of the MCP server has no word for what is not known, so its
        // `status` is all that tells of it.
        let tool = host.answer(&Call::Status).unwrap();
        let tool: Value = serde_json::from_str(&tool).unwrap();
        if got.get("cycles").is_none() {
            assert_ne!(got["status"], "pass", "{case}");
            assert_ne!(tool["status"], "pass", "{case}");
            assert_eq!(tool["stale"], true, "{case}");
        }
        for (field, value) in got.as_object().unwrap() {
            let is_own = ["time", "status", "stale"].contains(&field.as_str());
            let is_mark = marks.iter().any(|(f, mark)| f == field && mark == value);
            // The line of what cannot be read: a limit, a message, the view.
            let is_said = field == "output"
                && ["cannot be read", "could not be read"]
                    .iter()
                    .any(|w| value.as_str().unwrap().contains(w));
            assert!(
                is_own || is_mark || is_said || *value == truth[field],
                "{case}: {field} is {value}"
            );
        }
        for field in ["queue", "cycles", "demand", "hold", "held", "harness"] {
            let is_out = got.get(field).is_none();
            let is_none = case.ends_with("missing") && !["queue", "cycles"].contains(&field);
            assert!(
                !is_out || is_none || got["stale"] == true,
                "{case}: {field} is out and the answer is not stale"
            );
        }
    };
    for (file, whole) in &sources {
        let is_view = whole.is_null();
        let is_state = !file.starts_with(host.home.live_dir());
        let name = file.file_name().unwrap().to_str().unwrap();
        for broken in [
            Some(""),
            Some("{\"cycles\": ["),
            Some("{}"),
            Some("5"),
            Some("[7]"),
            Some("{\"cycles\": null, \"queued\": 5}"),
            // A folder, which nobody can read as a file.
            Some("/"),
            None,
        ] {
            // No limit and no message are what such a file's absence says.
            if (is_state && broken.is_none()) || (is_view && broken == Some("/")) {
                continue;
            }
            let case = format!("{name} {}", broken.unwrap_or("missing"));
            std::fs::remove_file(file).unwrap();
            match broken {
                Some("/") => std::fs::create_dir(file).unwrap(),
                Some(text) => std::fs::write(file, text).unwrap(),
                None => {}
            }
            // The publish of the views makes a broken one whole.
            host.publish_is_refused(is_view);
            host.health_runs();
            if !is_view {
                holds_to_the_truth(&case);
            }
            // The same file is whole again when the question comes.
            if broken == Some("/") {
                std::fs::remove_dir(file).unwrap();
            }
            if !is_view {
                host.put(file.clone(), whole);
            }
            let view = std::fs::read_to_string(live(Live::Running)).unwrap();
            assert!(view.contains("\"issue\":5"), "{case}: {view}");
            holds_to_the_truth(&case);
        }
    }
    host.publish_is_refused(false);
    host.health_runs();
    let mut again: Value = serde_json::from_str(&host.fields()).unwrap();
    again["time"] = truth["time"].clone();
    assert_eq!(again, truth);
}

// Harm: a factory with a running cycle is answered as idle, or an idle one is
// never said to be.
#[test]
fn an_empty_list_of_cycles_is_served_only_of_a_view_that_held_none() {
    let host = Host::new("idle");
    let is_told = |cycles: Option<usize>| {
        let got: Value = serde_json::from_str(&host.fields()).unwrap();
        let rows = got.get("cycles").map(|c| c.as_array().unwrap().len());
        assert_eq!((rows, &got["stale"]), (cycles, &json!(cycles.is_none())));
        // The tool gives a list all the same, and says that it is not to be believed.
        let tool = host.answer(&Call::Status).unwrap();
        let tool: Value = serde_json::from_str(&tool).unwrap();
        assert_eq!(tool["stale"], cycles.is_none(), "{tool}");
        let status = if cycles.is_none() { "warn" } else { "pass" };
        assert_eq!(got["status"], status, "{got}");
        if cycles.is_none() {
            let sample = include_str!("../../../api/read-status.no-cycles.json");
            let sample: Value = serde_json::from_str(sample).unwrap();
            for field in ["status", "output", "stale"] {
                assert_eq!(got[field], sample[field], "{field}");
            }
        }
    };
    host.health_runs();
    is_told(Some(0));
    // A view of an earlier run, whole and without the cycle that began since.
    let _held = host.start_cycle();
    host.publish_is_refused(true);
    host.health_runs();
    is_told(None);
    host.publish_is_refused(false);
    host.health_runs();
    is_told(Some(1));
}

// Harm: a factory with a cycle that has just begun is answered as idle, and is
// updated or stopped under it.
#[test]
fn a_cycle_that_was_not_heard_from_yet_is_in_every_answer() {
    let host = Host::new("begun");
    let _held = host.begin_cycle();
    host.health_runs();
    let read = |text: &str| -> Value { serde_json::from_str(text).unwrap() };
    let health = std::fs::read_to_string(host.home.live(Live::Health)).unwrap();
    let health = &read(&health)["checks"];
    assert_eq!(health["unknown"], json!([]));
    let tool = read(&host.answer(&Call::Status).unwrap());
    let route = read(&host.fields());
    for (of, answer) in [("health", health), ("tool", &tool), ("route", &route)] {
        let rows = answer["cycles"].as_array().unwrap();
        assert_eq!(rows.len(), 1, "{of}: {answer}");
        let row = &rows[0];
        assert_eq!(row["issue"], ISSUE, "{of}");
        assert_eq!(row["running"], true, "{of}");
        assert_eq!(row["status"], "running", "{of}");
        assert_eq!(row["step"], "starting", "{of}");
        assert!(row["startedAt"].is_string(), "{of}");
        // When it last reported: it has not.
        assert!(row["time"].is_null(), "{of}: {row}");
    }
    assert_eq!(
        (&tool["stale"], &route["stale"]),
        (&json!(false), &json!(false))
    );
    // The server answers with no status at all where one row does not fit.
    let mut whole = route.clone();
    whole["api"] = json!(1);
    assert_eq!(schema_errors("read-status", &whole.to_string()), "");
}
