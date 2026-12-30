//! No text of a run brings a secret of the environment into the database:
//! each is masked as it came, before it is made one line, filtered to a word
//! and cut. The line of history is made by the cycle's own functions from the
//! result the runner left, since that is where a run's texts are filtered
//! first; the program is then run as tehas-cycle runs it, with made-up secrets
//! in its environment, and every text of the database is read.

use rusqlite::Connection;
use serde::Serialize;
use serde_json::json;
use std::fs;
use std::process::Command;
use std::sync::Once;
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;
use tehas_cycle::report::Given;
use tehas_cycle::{after, progress, report, Facts};

/// A secret of two lines, as the environment holds it.
const TWO_LINES: &str = "first-half-4417\nsecond-half-9026";
/// One whose line end the environment holds as a backslash and an n.
const WRITTEN_END: &str = r"left-part-5508\nright-part-6619";
/// One of one line.
const ONE_LINE: &str = "plain-word-7731";
/// A document of several lines that holds a named value of its own.
const DOCUMENT: &str =
    "{\n  \"password\": \"inner-value-1203\",\n  \"account\": \"robot-name-3345\"\n}";
/// What of them no row may hold, whatever a filter or a cut left out.
const PIECES: [&str; 12] = [
    "first-h", "second-h", "left-p", "right-p", "plain-w", "word-77", "inner-v", "robot-n", "4417",
    "Tr0ub", "zz9", "8871",
];
/// One of one line with signs a word does not hold.
const SIGNS: &str = "Tr0ub4dor!&3x$zz9";
/// One longer than a cause of the history.
const LONG: &str =
    "a+long/secret=8871/of+more=8871/than-a-cause+holds/8871+in/its=sixty/characters";

const SECRETS: [(&str, &str); 6] = [
    ("MADEUP_SECRET", TWO_LINES),
    ("MADEUP_TOKEN", WRITTEN_END),
    ("MADEUP_PASSWORD", ONE_LINE),
    ("MADEUP_CREDENTIAL", DOCUMENT),
    ("MADEUP_KEY", SIGNS),
    ("MADEUP_LONG_KEY", LONG),
];

const STARTED: i64 = 1_792_000_000;

/// The secrets in this process's environment, which the cycle's functions
/// mask by, and no file of the person's home.
fn secrets() {
    static SET: Once = Once::new();
    SET.call_once(|| {
        std::env::set_var("HOME", "/nonexistent");
        for (name, value) in SECRETS {
            std::env::set_var(name, value);
        }
    });
}

/// What an ended cycle of issue 7 leaves, by its entry in the result and the
/// lines of its stream.
struct Left {
    dir: TestDir,
}

impl Left {
    fn new(name: &str, entry: impl Serialize, stream: &[String]) -> Left {
        secrets();
        let dir = TestDir::new(&format!("analytics-masked-{name}"));
        let left = Left { dir };
        fs::create_dir_all(left.home().cycles_dir()).unwrap();
        fs::create_dir_all(left.dir.join("logs")).unwrap();
        let mut issue = json!({"issue": 7, "status": "handoff"});
        for (key, value) in json!(entry).as_object().unwrap() {
            issue[key] = value.clone();
        }
        let result = json!({"schemaVersion": 5, "buildVersion": format!("v1.2.3 {ONE_LINE}"),
            "issues": [issue]});
        fs::write(left.home().cycle_note(7, Note::Result), result.to_string()).unwrap();
        fs::write(left.log(), stream.concat()).unwrap();
        left
    }

    fn home(&self) -> Home {
        Home::new(self.dir.path())
    }

    fn log(&self) -> std::path::PathBuf {
        self.dir.join("logs/work-7-1.jsonl")
    }

    /// The end of the cycle as tehas-cycle writes it: the summary of the
    /// progress, the report, and the line of history made from it.
    fn history(&self) -> String {
        let result = self.home().cycle_note(7, Note::Result);
        let summary = progress::summary(&self.log(), Some((&result, 7)));
        fs::write(self.home().cycle_note(7, Note::Progress), &summary).unwrap();
        let facts = json!({
            "issue": 7, "repo": "acme/widget", "signalled": false, "home": "/home/tehas",
            "rc": 10, "started": STARTED, "now": STARTED + 60, "start": {"attempt": 1},
            "files": {"result.json": fs::read_to_string(&result).unwrap(),
                "progress.json": summary, "runner_exit": "10\n"},
            "record": {"cycle": {"attempt": 1}}, "approval": {},
        });
        let facts = Facts::from_json(&facts).unwrap();
        let mut asked = Given(json!({"prs": [], "attention": false}));
        let said = report(&facts, &mut asked);
        // The comment, the store's record and the log line are read by people.
        let all = format!("{said:?}");
        for piece in PIECES {
            assert!(!all.contains(piece), "the report holds {piece}: {all}");
        }
        let at = tehas_core::time::iso(STARTED + 60);
        after::history_line(&said.after, &at).dump()
    }

    /// The run recorded with this line of history and these other facts.
    fn recorded(self, line: &str, facts: impl Serialize) -> (TestDir, Connection) {
        let dir = self.dir.path();
        let mut given = json!({"line": null, "attempt": 1});
        given["line"] = serde_json::from_str(line).unwrap();
        for (key, value) in json!(facts).as_object().unwrap() {
            given[key] = value.clone();
        }
        let file = dir.join("facts.json");
        fs::write(&file, given.to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_analytics"))
            .args(["run", "7", "--facts", file.to_str().unwrap()])
            .env("TEHAS_HOME", dir)
            .envs(SECRETS)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        let db = Connection::open(self.home().state(State::AnalyticsDb)).unwrap();
        self.kept_file_holds_no_secret(&file, &db);
        holds_no_secret(&db);
        (self.dir, db)
    }

    /// The same run recorded while another program holds the database: what
    /// is kept in a file for a later call holds no secret either.
    fn kept_file_holds_no_secret(&self, facts: &std::path::Path, db: &Connection) {
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_analytics"))
            .args(["run", "7", "--facts", facts.to_str().unwrap()])
            .env("TEHAS_HOME", self.dir.path())
            .envs(SECRETS)
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let folder = self.home().state(State::AnalyticsSpool);
        let kept = || {
            let mut all = fs::read_dir(&folder).ok()?.flatten().map(|e| e.path());
            all.find(|p| p.extension().is_some_and(|e| e == "run"))
        };
        let mut found = None;
        for _ in 0..500 {
            found = kept();
            if found.is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let text = found.map(|p| fs::read_to_string(p).unwrap());
        let _ = child.kill();
        let _ = child.wait();
        db.execute_batch("ROLLBACK").unwrap();
        let text = text.expect("the run is kept in a file");
        assert!(text.contains("\"work\""), "{text}");
        for piece in PIECES {
            assert!(!text.contains(piece), "the kept file holds {piece}: {text}");
        }
    }
}

/// A line of history that says how the run ended and none of its texts, so
/// the program reads them from the result.
fn bare() -> String {
    json!({"at": tehas_core::time::iso(STARTED + 60), "started": STARTED, "rc": 10}).to_string()
}

/// A run recorded with the cycle's own line of history.
fn recorded(name: &str, entry: impl Serialize, stream: &[String]) -> (TestDir, Connection) {
    let left = Left::new(name, entry, stream);
    let line = left.history();
    left.recorded(&line, json!({}))
}

/// The same with the texts read from the result.
fn recorded_raw(name: &str, entry: impl Serialize, stream: &[String]) -> (TestDir, Connection) {
    Left::new(name, entry, stream).recorded(&bare(), json!({}))
}

fn one(db: &Connection, sql: &str) -> Option<String> {
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn all(db: &Connection, sql: &str) -> Vec<Option<String>> {
    let mut q = db.prepare(sql).unwrap();
    let rows = q.query_map([], |r| r.get(0)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// Every text of every table, searched for a piece of a secret.
fn holds_no_secret(db: &Connection) {
    let mut seen = 0;
    for table in ["runs", "run_steps", "run_roles", "run_gate_runs"] {
        let mut q = db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        let columns = q.column_count();
        let mut rows = q.query([]).unwrap();
        while let Some(row) = rows.next().unwrap() {
            for i in 0..columns {
                let Ok(Some(text)) = row.get::<_, Option<String>>(i) else {
                    continue;
                };
                seen += 1;
                for piece in PIECES {
                    assert!(!text.contains(piece), "{table} holds {piece}: {text}");
                }
            }
        }
    }
    assert!(seen > 0);
}

/// A line of the stream that ends a run of the gate.
fn gate(command: &str, step: &str) -> String {
    let line = json!({"v": 1, "kind": "verify-completed", "issue": 7,
           "event": {"step": step, "command": command, "target.kind": "full",
                      "ok": true, "ms": 1000, "at": (STARTED + 9) * 1000}});
    format!("{line}\n")
}

/// One that starts a step, `at` seconds after the run.
fn step(name: &str, at: i64) -> String {
    let line = json!({"v": 1, "kind": "step-started", "issue": 7,
           "event": {"step": name, "at": (STARTED + at) * 1000}});
    format!("{line}\n")
}

/// The cause of a run, by the cycle's line of history and by the result.
fn causes(name: &str, raw: &str) -> [String; 2] {
    let entry = json!({"failure": {"kind": "provider", "cause": raw, "message": raw}});
    [recorded, recorded_raw].map(|run| {
        let (_dir, db) = run(name, &entry, &[]);
        one(&db, "SELECT failure_cause FROM runs").unwrap()
    })
}

#[test]
fn a_secret_is_not_in_a_cause() {
    let escaped = |end: &str| TWO_LINES.replace('\n', end);
    let shown = [
        ("one", ONE_LINE.to_string()),
        ("signs", SIGNS.to_string()),
        ("long", LONG.to_string()),
        ("two", TWO_LINES.to_string()),
        ("returns", escaped("\r\n")),
        ("escaped", escaped(r"\n")),
        ("escaped-returns", escaped(r"\r\n")),
        ("written", WRITTEN_END.replace(r"\n", "\n")),
        ("as-written", WRITTEN_END.to_string()),
    ];
    for (name, secret) in shown {
        let [history, raw] = causes(name, &format!("login with {secret} was refused"));
        assert_eq!(history, "withheld", "{name}");
        assert_eq!(raw, "login with *** was refused", "{name}");
    }
}

#[test]
fn a_secret_that_is_parted_is_not_in_a_cause() {
    for between in [" ", "\t", "\r\n", "' '", " / "] {
        for secret in [ONE_LINE, SIGNS, LONG] {
            let said = format!("{}{between}{}", &secret[..6], &secret[6..]);
            let [history, raw] = causes("parted", &format!("login with {said} was refused"));
            assert_eq!(history, "withheld", "{said:?}");
            // Where the masks hide a part of it by its form, the rest is no value.
            assert!(raw == "withheld" || raw.contains("***"), "{said:?}: {raw}");
        }
    }
}

#[test]
fn a_document_printed_inside_a_json_text_is_not_in_a_cause() {
    let quoted = json!(DOCUMENT).to_string();
    let [history, raw] = causes("document", &format!("could not parse {quoted}"));
    assert_eq!(history, "withheld");
    assert_eq!(raw, r#"could not parse "***""#);
}

#[test]
fn a_secret_across_the_bound_of_a_cause_leaves_no_half() {
    for (name, before) in [("cut-history", 27), ("cut-result", 97)] {
        let [_, raw] = causes(name, &format!("{}{TWO_LINES}", "x ".repeat(before)));
        assert_eq!(raw, format!("{}***", "x ".repeat(before)));
    }
}

#[test]
fn a_line_end_beside_a_named_value_hides_no_more_than_the_value() {
    let [_, raw] = causes("beside", "DB_PASSWORD=made-up-value\nerror: no route");
    assert_eq!(raw, "DB_PASSWORD=*** error: no route");
}

#[test]
fn a_secret_is_not_in_a_gate_command() {
    let commands = [
        format!("X={ONE_LINE} ./verify"),
        format!("X='{TWO_LINES}' ./verify"),
        format!("X='{}' ./verify", TWO_LINES.replace('\n', r"\n")),
        "DB_PASSWORD=plain-w ./verify".to_string(),
        "scripts/verify.sh --fast".to_string(),
    ];
    let lines: Vec<String> = commands.iter().map(|c| gate(c, "develop")).collect();
    let (_dir, db) = recorded("gate", json!({}), &lines);
    let kept = all(&db, "SELECT command FROM run_gate_runs ORDER BY seq");
    let hidden = "withheld";
    let want = [hidden, hidden, hidden, hidden, "scriptsverify.sh--fast"];
    assert_eq!(kept, want.map(|w| Some(w.to_string())));
}

#[test]
fn a_secret_across_the_bound_of_a_gate_command_leaves_no_half() {
    let line = gate(&format!("{} {ONE_LINE}", "a".repeat(190)), "develop");
    let (_dir, db) = recorded("cut-gate", json!({}), &[line]);
    let kept = one(&db, "SELECT command FROM run_gate_runs");
    assert_eq!(kept, Some("withheld".to_string()));
}

#[test]
fn a_secret_is_not_in_the_name_of_a_step() {
    let of_stream = [
        step("develop", 1),
        step(&format!("retry {ONE_LINE}"), 5),
        step(TWO_LINES, 7),
        step("handoff", 9),
        gate("./verify", &format!("retry {ONE_LINE}")),
    ];
    let (_dir, db) = recorded("step", json!({}), &of_stream);
    // A step whose name is not given is still a step, with its own time.
    let mut q = db
        .prepare("SELECT step, seconds FROM run_steps ORDER BY started")
        .unwrap();
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    let kept: Vec<(String, i64)> = rows.map(Result::unwrap).collect();
    let want = [
        ("develop", 4),
        ("withheld", 2),
        ("withheld", 2),
        ("handoff", 51),
    ];
    assert_eq!(kept, want.map(|(s, n)| (s.to_string(), n)));

    let entry = json!({"failedStep": ONE_LINE, "steps": [{"step": "explore"}, {"step": ONE_LINE}]});
    for run in [recorded, recorded_raw] {
        let (_dir, db) = run("step-result", &entry, &[]);
        let kept = one(&db, "SELECT last_step || ' ' || failed_step FROM runs");
        assert_eq!(kept, Some("withheld withheld".to_string()));
    }
}

#[test]
fn a_secret_is_in_no_other_word_of_a_run() {
    let usage = json!({"turns": 1});
    let entry = json!({"status": ONE_LINE, "cap": format!("step-failed:{ONE_LINE}"),
        "parkReason": ONE_LINE, "failure": {"kind": ONE_LINE, "role": ONE_LINE},
        "usage": {"byRole": {"": usage, "ops": usage, ONE_LINE: usage}}});
    let recorded = recorded("words", &entry, &[]);
    let raw = recorded_raw("words", &entry, &[]);
    // A word is given whole or not at all.
    for (_dir, db) in [recorded, raw] {
        let kept = one(
            &db,
            "SELECT status || ' ' || cap || ' ' || park_reason || ' ' || failure_kind || ' ' ||
               rukas_version FROM runs",
        );
        assert_eq!(kept, Some(["withheld"; 5].join(" ")));
        // The hidden role is not taken for the driver's own row.
        let roles = all(&db, "SELECT role FROM run_roles ORDER BY role");
        let want = ["driver", "ops", "withheld"];
        assert_eq!(roles, want.map(|w| Some(w.to_string())));
    }
}

#[test]
fn two_roles_hidden_whole_keep_their_own_usage() {
    let entry = json!({"usage": {"byRole": {
        ONE_LINE: {"turns": 1}, SIGNS: {"turns": 20}, "ops": {"turns": 300}}}});
    let (_dir, db) = recorded("roles", &entry, &[]);
    let kept = all(
        &db,
        "SELECT role || ' ' || turns FROM run_roles ORDER BY role",
    );
    assert_eq!(kept.len(), 3);
    assert_eq!(kept[0], Some("ops 300".to_string()));
    let turns = one(&db, "SELECT CAST(sum(turns) AS TEXT) FROM run_roles");
    assert_eq!(turns, Some("321".to_string()));
}

#[test]
fn a_secret_is_not_in_a_model_a_provider_a_tier_or_how_a_run_started() {
    let line = json!({"v": 1, "kind": "verify-completed", "issue": 7,
        "event": {"command": "./verify", "tier": format!("full {ONE_LINE}"), "ms": 1000}});
    let entry = json!({"usage": {"byRole": {"ops": {"turns": 1}}}});
    let left = Left::new("model", entry, &[format!("{line}\n")]);
    let line = left.history();
    let facts = json!({"approval": {"how": ONE_LINE}, "settings": {"container": {
        "PI_ENSEMBLE_SUBAGENT_MODEL": format!("model {ONE_LINE}"),
        "PI_ENSEMBLE_SUBAGENT_PROVIDER": SIGNS}}});
    let (_dir, db) = left.recorded(&line, facts);
    let kept = one(
        &db,
        "SELECT model || ' ' || provider || ' ' || tier || ' ' || how
         FROM runs JOIN run_roles AS r ON r.run_id = id JOIN run_gate_runs AS g ON g.run_id = id",
    );
    assert_eq!(kept, Some(["withheld"; 4].join(" ")));
}

#[test]
fn a_secret_is_not_in_the_kind_of_a_gate_s_target() {
    let line = json!({"v": 1, "kind": "verify-completed", "issue": 7,
        "event": {"command": "./verify", "target.kind": format!("quick {ONE_LINE}"), "ms": 1000}});
    let (_dir, db) = recorded("target", json!({}), &[format!("{line}\n")]);
    let kept = one(&db, "SELECT tier FROM run_gate_runs");
    assert_eq!(kept, Some("withheld".to_string()));
}

#[test]
fn a_secret_is_not_in_a_step_of_the_driver_s_own_record() {
    let left = Left::new("lean", json!({}), &[]);
    let state = json!({"steps": [{"state": "ready"}, {"state": ONE_LINE}, {"state": "build"}]});
    fs::write(
        left.home().cycle_note(7, Note::LeanState),
        state.to_string(),
    )
    .unwrap();
    let line = left.history();
    let facts = json!({"approval": {"how": "approved", "driver": "lean"}});
    let (_dir, db) = left.recorded(&line, facts);
    let kept = all(&db, "SELECT step FROM run_steps ORDER BY rowid");
    let want = ["ready", "withheld", "build"];
    assert_eq!(kept, want.map(|w| Some(w.to_string())));
}

/// A word has no white space, so each is read without it too, from the result, the
/// line of history, the stream, the settings and the approval. The signs of a value
/// are dropped from a word, and it is known all the same.
#[test]
fn a_word_is_masked_as_the_database_holds_it() {
    for (name, between) in [
        ("tab", "\t"),
        ("end", "\n"),
        ("returns", "\r\n"),
        ("blank", " "),
    ] {
        for (kind, said) in [
            ("plain", ONE_LINE.replace('-', &format!("-{between}"))),
            ("signs", SIGNS.replace('!', &format!("!{between}"))),
            ("long", LONG.replace('/', &format!("/{between}"))),
        ] {
            let usage = json!({"turns": 1});
            let of_result = json!({"status": said, "cap": said, "parkReason": said, "failedStep": said,
            "failure": {"kind": said}, "steps": [{"step": said}],
            "usage": {"byRole": {said.as_str(): usage}}});
            let line = json!({"v": 1, "kind": "verify-completed", "issue": 7,
            "event": {"step": said, "command": said, "tier": said, "ms": 1000,
                      "at": (STARTED + 9) * 1000}});
            let facts = json!({"approval": {"how": said}, "settings": {"container": {
            "PI_ENSEMBLE_SUBAGENT_MODEL": said, "PI_ENSEMBLE_SUBAGENT_PROVIDER": said}}});
            let of_history = json!({"at": tehas_core::time::iso(STARTED + 60), "started": STARTED,
            "rc": 10, "status": said, "step": said, "cap": said, "park_reason": said,
            "failure_kind": said, "how": said});
            let runs = [
                (of_result, bare(), facts),
                (json!({}), of_history.to_string(), json!({})),
            ];
            for (n, (entry, history, facts)) in runs.into_iter().enumerate() {
                let left = Left::new(
                    &format!("read-{name}-{kind}-{n}"),
                    entry,
                    &[step(&said, 1), format!("{line}\n")],
                );
                let result = left.home().cycle_note(7, Note::Result);
                let mut doc: serde_json::Value =
                    serde_json::from_str(&fs::read_to_string(&result).unwrap()).unwrap();
                doc["buildVersion"] = json!(said);
                fs::write(&result, doc.to_string()).unwrap();
                // Every text column of every table is read there too.
                let (_dir, db) = left.recorded(&history, facts);
                let columns = [
                    "SELECT rukas_version FROM runs",
                    "SELECT cap FROM runs",
                    "SELECT park_reason FROM runs",
                    "SELECT failure_kind FROM runs",
                    "SELECT how FROM runs",
                    "SELECT command FROM run_gate_runs",
                    "SELECT tier FROM run_gate_runs",
                    "SELECT step FROM run_gate_runs",
                    "SELECT step FROM run_steps",
                ];
                for sql in columns {
                    assert_eq!(
                        one(&db, sql).as_deref(),
                        Some("withheld"),
                        "{name} {n}: {sql}"
                    );
                }
                if n == 0 {
                    let roles = "SELECT role || ' ' || model || ' ' || provider FROM run_roles
                             WHERE role != 'driver'";
                    assert_eq!(one(&db, roles), Some(["withheld"; 3].join(" ")), "{name}");
                }
            }
        }
    }
}

#[test]
fn an_ordinary_word_is_kept_as_it_came() {
    let usage = json!({"turns": 1});
    let entry = json!({"failedStep": "commit-pr", "cap": "verify-failed:develop",
        "parkReason": "awaiting-human-merge",
        "failure": {"kind": "verify-failed", "cause": "exit:1"},
        "usage": {"byRole": {"code-review-specialist": usage}}});
    let names = ["explore", "develop", "adversarial-review", "commit-pr"];
    let stream: Vec<String> = (1..).zip(names).map(|(at, n)| step(n, at)).collect();
    for run in [recorded, recorded_raw] {
        let (_dir, db) = run("ordinary", &entry, &stream);
        let kept = one(
            &db,
            "SELECT status || ' ' || failed_step || ' ' || cap || ' ' || park_reason || ' ' ||
               failure_kind || ' ' || failure_cause || ' ' || role
             FROM runs JOIN run_roles ON run_id = id",
        );
        let want = "handoff commit-pr verify-failed:develop awaiting-human-merge \
                    verify-failed exit:1 code-review-specialist";
        assert_eq!(kept, Some(want.to_string()));
        let steps = all(&db, "SELECT step FROM run_steps ORDER BY started");
        assert_eq!(steps, names.map(|w| Some(w.to_string())));
    }
}
