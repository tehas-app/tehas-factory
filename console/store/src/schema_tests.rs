//! The schema this binary writes, and the steps from the store of the
//! release 2.0 updates from (1.4.x), which must keep every row. A store
//! older than v1.4 wrote is refused. The stores are the ones those releases
//! made, kept as SQL in tests/fixtures/store-v<n>.sql: the ones below 23
//! stay to prove the refusal.

use crate::db;
use crate::verbs_tests::*;
use crate::{execute, Settings, Verb};
use rusqlite::types::Value as Sql;
use rusqlite::Connection;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use tehas_core::home::{Home, State};

/// The store each tagged release writes, by the schema it is at. 2.0
/// migrates from v1.4.0's 23 (`db::OLDEST`) up; the fixtures below it stay
/// to prove the refusal of a store that old.
const RELEASES: [(&str, i64, &str); 6] = [
    (
        "v0.30.0",
        12,
        include_str!("../tests/fixtures/store-v0.30.0.sql"),
    ),
    (
        "v0.30.1",
        13,
        include_str!("../tests/fixtures/store-v0.30.1.sql"),
    ),
    (
        "v0.30.2",
        14,
        include_str!("../tests/fixtures/store-v0.30.2.sql"),
    ),
    (
        "v0.31.0",
        16,
        include_str!("../tests/fixtures/store-v0.31.0.sql"),
    ),
    (
        "v0.32.0",
        17,
        include_str!("../tests/fixtures/store-v0.32.0.sql"),
    ),
    (
        "v1.4.0",
        23,
        include_str!("../tests/fixtures/store-v1.4.0.sql"),
    ),
];

fn settings() -> Settings {
    Settings {
        version: "v1.0.0".to_string(),
        commit: "cb6912a".to_string(),
        instance: "tehas-tehas".to_string(),
        repo: "example-owner/example-product".to_string(),
    }
}

/// A home whose store is the one a release made, from its SQL.
fn release_home(name: &str, sql: &str) -> TestDir {
    let home = scratch(name);
    let state = Home::new(home.path()).state_dir();
    fs::DirBuilder::new().mode(0o700).create(&state).unwrap();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(db::path(&home))
        .unwrap();
    let c = Connection::open(db::path(&home)).unwrap();
    c.pragma_update(None, "journal_mode", "WAL").unwrap();
    c.execute_batch(sql).unwrap();
    home
}

/// The store of a release at `schema`, and that schema.
fn release(name: &str, schema: i64) -> TestDir {
    let (_, _, sql) = RELEASES.iter().find(|r| r.1 == schema).unwrap();
    release_home(name, sql)
}

/// A store of v1.4.0 brought to `to` by the steps below it and no further:
/// the state of a migrate that stopped between two steps.
fn at(name: &str, to: i64) -> TestDir {
    let home = release(name, db::OLDEST);
    let mut c = conn(&home);
    for (t, run) in db::STEPS {
        if (db::OLDEST + 1..=to).contains(t) {
            run(&mut c).unwrap();
        }
    }
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), to);
    home
}

/// The SQL of the step to `to`, as one transaction runs it.
fn step_sql(to: i64) -> &'static str {
    match to {
        24 => db::STEP_24,
        25 => db::STEP_25,
        26 => db::STEP_26,
        27 => db::STEP_27,
        28 => db::STEP_28,
        db::DROP_OUTSOURCE_STEP => db::DROP_OUTSOURCE,
        30 => db::STEP_30,
        31 => db::STEP_31,
        32 => db::STEP_32,
        33 => db::STEP_33,
        34 => db::STEP_34,
        35 => db::STEP_35,
        36 => db::STEP_36,
        37 => db::STEP_37,
        38 => db::STEP_38,
        39 => db::STEP_39,
        _ => unreachable!("no step to {to}"),
    }
}

/// Every table but meta, plugin_runs, plugin_records, answers and links,
/// with its rows, in rowid order. The four are new at 19, 20, 24 and 32, so
/// no store a step starts from holds them.
fn rows(c: &Connection) -> Vec<(String, usize)> {
    tables(c)
        .into_iter()
        .filter(|t| {
            !["meta", "plugin_runs", "plugin_records", "answers", "links"].contains(&t.as_str())
        })
        .map(|t| {
            let n = dump(c, &t, &columns(c, &t)).len();
            (t, n)
        })
        .collect()
}

/// The rows of every table but the outsource ones, which a store of 15 to 28
/// has and no other does.
fn host_rows(c: &Connection) -> Vec<(String, usize)> {
    rows(c)
        .into_iter()
        .filter(|(t, _)| !db::DROPPED_TABLES.contains(&t.as_str()))
        .collect()
}

/// The CHECK clauses of a table's CREATE, in order: a rebuilt table's text is
/// quoted differently, and ADD COLUMN changes its spacing, but its CHECKs are
/// written as schema.sql writes them.
fn checks(c: &Connection, table: &str) -> Vec<String> {
    let sql: String = c
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = ?1",
            [table],
            |r| r.get(0),
        )
        .unwrap();
    let mut out = Vec::new();
    let mut rest = sql.as_str();
    while let Some(i) = rest.find("CHECK (") {
        let tail = &rest[i..];
        let mut depth = 0;
        let end = tail
            .char_indices()
            .find(|&(_, ch)| {
                match ch {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                ch == ')' && depth == 0
            })
            .map(|(j, _)| j + 1)
            .unwrap();
        out.push(tail[..end].to_string());
        rest = &tail[end..];
    }
    out
}

fn migrate(home: &Path) -> Result<String, (u8, String)> {
    migrate_at(home, NOW)
}

/// `store migrate` at `now`: two migrations of one store in one second would
/// name the same copy.
fn migrate_at(home: &Path, now: i64) -> Result<String, (u8, String)> {
    execute(
        home,
        &Verb::Migrate {
            backup: Home::new(home).state(State::Backups),
            settings: settings(),
        },
        now,
    )
}

/// The tables of the schema, SQLite's own (sqlite_sequence, which the
/// AUTOINCREMENT of `questions` lays) left out.
fn tables(c: &Connection) -> Vec<String> {
    let mut q = c
        .prepare(
            "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'
             ORDER BY name",
        )
        .unwrap();
    q.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Rows of a pragma that describes one table, as text.
fn described(c: &Connection, pragma: &str, table: &str) -> Vec<String> {
    let mut q = c
        .prepare(&format!("SELECT * FROM pragma_{pragma}('{table}')"))
        .unwrap();
    let n = q.column_count();
    let rows = q
        .query_map([], |r| {
            (0..n)
                .map(|i| r.get::<_, Sql>(i).map(|v| format!("{v:?}")))
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    rows.map(|r| r.unwrap().join("|")).collect()
}

/// Every row of a table, the named columns only, in rowid order.
fn dump(c: &Connection, table: &str, columns: &[String]) -> Vec<Vec<Sql>> {
    let cols: Vec<String> = columns.iter().map(|c| format!("\"{c}\"")).collect();
    let mut q = c
        .prepare(&format!(
            "SELECT {} FROM {table} ORDER BY rowid",
            cols.join(", ")
        ))
        .unwrap();
    let rows = q
        .query_map([], |r| {
            (0..columns.len())
                .map(|i| r.get::<_, Sql>(i))
                .collect::<Result<Vec<_>, _>>()
        })
        .unwrap();
    rows.map(Result::unwrap).collect()
}

fn columns(c: &Connection, table: &str) -> Vec<String> {
    let mut q = c
        .prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))
        .unwrap();
    q.query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

#[test]
fn init_writes_schema_39() {
    assert_eq!(db::SCHEMA_VERSION, 39);
    let home = home("schema-33");
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 39);
    assert_eq!(
        one::<String>(&home, "SELECT value FROM meta WHERE key = 'schema'"),
        "39"
    );
    // Schema 38: what a planning session was opened on, last of the row after
    // the polls a waiting turn has waited of schema 37, and when an answer came.
    let planning = columns(&conn(&home), "planning");
    assert!(
        planning.ends_with(&["waits", "event_id", "epic_issue"].map(str::to_string)),
        "{planning:?}"
    );
    let answers = columns(&conn(&home), "planning_answers");
    assert_eq!(answers.last().map(String::as_str), Some("at"));
    // Schema 33: what a question's sum sums.
    assert_eq!(
        columns(&conn(&home), "questions")
            .last()
            .map(String::as_str),
        Some("body_form")
    );
    // Schema 32: the links of a ticket to its blueprints, empty.
    assert_eq!(
        columns(&conn(&home), "links"),
        [
            "ticket",
            "blueprint",
            "made_by",
            "made_by_realm",
            "made_at",
            "how"
        ]
    );
    assert_eq!(count(&home, "links"), 0);
    // Schema 30: the store's id; `approved` in place of `label`; the history's
    // recorded_at and signalled; the store's own numbers of the questions.
    crate::tests::assert_store_id(&conn(&home));
    let how = checks(&conn(&home), "cycles");
    assert!(how.iter().any(|c| c.contains("'approved'")), "{how:?}");
    assert!(how.iter().all(|c| !c.contains("'label'")), "{how:?}");
    let history = columns(&conn(&home), "cycle_history");
    // Schema 31: whether a report wrote the line. Schema 39: whose fault its
    // end was.
    assert_eq!(
        history[history.len() - 5..],
        [
            "recorded_at",
            "signalled",
            "reported",
            "fault_class",
            "retry"
        ]
    );
    assert_eq!(
        columns(&conn(&home), "questions"),
        [
            "id",
            "comment_id",
            "issue",
            "attempt",
            "kind",
            "posted_at",
            "body_sha256",
            "answered_at",
            "answered_by",
            "offers",
            "reask",
            "withdrawn_at",
            "body_form"
        ]
    );
    // Schema 28: the millwright's old name is no word of a CHECK.
    for t in ["cycles", "planning_notes"] {
        assert!(
            checks(&conn(&home), t).iter().all(|c| !c.contains("fixer")),
            "{t}"
        );
    }
    // Schema 27: a question asked again in 2.0's words.
    assert!(columns(&conn(&home), "questions").contains(&"reask".to_string()));
    // Schema 25: the choices a park's question offers.
    assert!(columns(&conn(&home), "questions").contains(&"offers".to_string()));
    // Outsource was dropped, and init lays none of its tables.
    for t in db::DROPPED_TABLES {
        assert!(!tables(&conn(&home)).iter().any(|n| n == t), "{t}");
    }
    assert_eq!(count(&home, "meta WHERE key = 'outsource'"), 0);
    assert_eq!(count(&home, "planning_notes"), 0);
    let c = conn(&home);
    assert!(columns(&c, "heartbeats").contains(&"text".to_string()));
    assert!(columns(&c, "planning_answers").contains(&"millwright".to_string()));
    assert!(!columns(&c, "planning_answers").contains(&"fixer".to_string()));
    for t in ["planning", "plan_history"] {
        assert!(columns(&c, t).contains(&"auto".to_string()), "{t}");
    }
    // Schema 19: a run of a plugin. Schema 23: the size of a call's answer.
    assert_eq!(
        columns(&c, "plugin_runs"),
        [
            "id",
            "plugin",
            "plugin_commit",
            "kind",
            "how",
            "started_by",
            "head",
            "started_at",
            "ended_at",
            "result",
            "tokens",
            "size"
        ]
    );
    assert_eq!(count(&home, "plugin_runs"), 0);
    // Schema 20: a plugin's records, none until a plugin keeps one.
    assert_eq!(count(&home, "plugin_records"), 0);
    // Schema 21: who filed a record's issue.
    assert!(columns(&c, "plugin_records").contains(&"filed_by".to_string()));
    assert!(columns(&c, "plugin_records").contains(&"filed_by_id".to_string()));
    // Schema 24: the answers of `tehas answer`, none until one is given.
    assert_eq!(
        columns(&c, "answers"),
        [
            "question",
            "issue",
            "at",
            "by_account",
            "choice",
            "option_key",
            "text"
        ]
    );
    assert_eq!(count(&home, "answers"), 0);
    let made = tables(&c);
    for t in DROPPED {
        assert!(!made.contains(&t.to_string()), "{t}");
    }
}

/// What a store migrated here must be: the schema init writes, table for
/// table, index for index and CHECK for CHECK.
fn same_shape_as_init(migrated: &Path, made: &Connection, from: &str) {
    let index_sql = |c: &Connection| -> Vec<Option<String>> {
        let mut q = c
            .prepare(
                "SELECT sql FROM sqlite_master WHERE type IN ('index', 'trigger') ORDER BY name",
            )
            .unwrap();
        q.query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let a = conn(migrated);
    assert_eq!(tables(&a), tables(made), "from {from}");
    for t in tables(made) {
        for pragma in ["table_info", "index_list", "foreign_key_list"] {
            assert_eq!(
                described(&a, pragma, &t),
                described(made, pragma, &t),
                "{pragma} of {t} from {from}"
            );
        }
        assert_eq!(
            checks(&a, &t),
            checks(made, &t),
            "CHECKs of {t} from {from}"
        );
    }
    assert_eq!(index_sql(&a), index_sql(made), "from {from}");
}

#[test]
fn the_fixtures_are_the_stores_of_the_releases() {
    for (version, schema, _) in RELEASES {
        let home = release(&format!("fixture-{version}"), schema);
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
        assert_eq!(
            one::<String>(&home, "SELECT value FROM meta WHERE key = 'schema'"),
            schema.to_string()
        );
        assert_eq!(
            one::<String>(&home, "SELECT value FROM meta WHERE key = 'tehas_version'"),
            version
        );
        // A row in every table a host writes, so a step is seen to keep each.
        for (t, n) in rows(&conn(&home)) {
            if !db::DROPPED_TABLES.contains(&t.as_str()) {
                assert!(n > 0, "{version} has no row in {t}");
            }
        }
    }
}

#[test]
fn a_store_of_each_release_1_0_updates_from_comes_to_18_with_every_row() {
    let made = home("init-shape");
    let b = conn(&made);
    for &(version, schema, _) in RELEASES.iter().filter(|r| r.1 >= db::OLDEST) {
        let home = release(&format!("release-{version}"), schema);
        let before = host_rows(&conn(&home));
        let meta = count(&home, "meta");
        let v: serde_json::Value = serde_json::from_str(&migrate(&home).unwrap()).unwrap();
        assert_eq!(
            (v["from"].as_i64(), v["to"].as_i64()),
            (Some(schema), Some(db::SCHEMA_VERSION)),
            "{version}"
        );
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
        assert_eq!(
            one::<String>(&home, "SELECT value FROM meta WHERE key = 'schema'"),
            db::SCHEMA_VERSION.to_string()
        );
        // The store's id is the one row the steps add (schema 30).
        assert_eq!(count(&home, "meta"), meta + 1, "{version}");
        crate::tests::assert_store_id(&conn(&home));
        // Every row kept; the outsource tables are gone.
        let after = host_rows(&conn(&home));
        assert_eq!(after, before, "{version}");
        for t in db::DROPPED_TABLES {
            assert!(
                !tables(&conn(&home)).iter().any(|n| n == t),
                "{t} of {version}"
            );
        }
        assert_eq!(count(&home, "meta WHERE key = 'outsource'"), 0);
        same_shape_as_init(&home, &b, version);
        // The millwright's old word is gone from the rows (schema 16).
        assert_eq!(count(&home, "cycles WHERE how = 'fixer'"), 0);
        assert_eq!(count(&home, "cycles WHERE how = 'millwright'"), 1);
        assert_eq!(
            count(&home, "planning_notes WHERE kind = 'fixer-refused'"),
            0
        );
        // The verbs read what the release wrote.
        assert_eq!(
            ok(&home, &["approval-current", "7"])["current"]["by"],
            "alice"
        );
        let p = ok(&home, &["plan-show", "7"])["planning"].clone();
        assert_eq!(p["answers"][0]["by"], "bob", "{version}");
        assert_eq!(p["notes"]["millwright_refused"], serde_json::json!([55]));
        let h = ok(&home, &["history-show", "8", "--kind", "cycle"]);
        assert_eq!(h["rows"][0]["how"], "millwright", "{version}");
        let open = ok(&home, &["journal-open"]);
        assert_eq!(open["actions"][0]["state"], "attempted", "{version}");
        // The copy the migrate took is the store as the release left it.
        let copy = Home::new(home.path())
            .state(State::Backups)
            .join(format!("tehas-{schema}-{NOW}.db"));
        let c = Connection::open(&copy).unwrap();
        let at: i64 = c
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(at, schema, "{}", copy.display());
        let report = execute(&home, &Verb::Check, NOW).unwrap();
        assert!(
            report.contains(&format!(
                "\"schema\":{},\"integrity\":\"ok\"",
                db::SCHEMA_VERSION
            )),
            "{report}"
        );
    }
}

/// Plan 6.7: an update stopped at any step, then run again. A step is one
/// transaction, so a stop between two steps leaves the store at the last one,
/// and a stop inside a step leaves it where the step began. Either way the
/// next migrate goes on from there to the schema init writes, with every row.
#[test]
fn a_migrate_stopped_at_any_step_comes_to_18_when_it_runs_again() {
    let made = home("stopped-shape");
    let b = conn(&made);
    for &(version, schema, _) in RELEASES.iter().filter(|r| r.1 >= db::OLDEST) {
        for stop in schema + 1..=db::SCHEMA_VERSION {
            let name = format!("stopped-{version}-at-{stop}");
            let home = release(&name, schema);
            let before = host_rows(&conn(&home));
            let mut c = conn(&home);
            for (to, run) in db::STEPS {
                if *to > schema && *to < stop {
                    run(&mut c).unwrap();
                }
            }
            // The step to `stop` begun and its work done, then the process
            // gone before the commit.
            {
                c.pragma_update(None, "foreign_keys", "OFF").unwrap();
                let tx = c.transaction().unwrap();
                tx.execute_batch(step_sql(stop)).unwrap();
                drop(tx);
                c.pragma_update(None, "foreign_keys", "ON").unwrap();
            }
            drop(c);
            assert_eq!(one::<i64>(&home, "PRAGMA user_version"), stop - 1, "{name}");
            assert_eq!(
                one::<String>(&home, "SELECT value FROM meta WHERE key = 'schema'"),
                (stop - 1).to_string(),
                "{name}"
            );
            let v: serde_json::Value = serde_json::from_str(&migrate(&home).unwrap()).unwrap();
            assert_eq!(
                (v["from"].as_i64(), v["to"].as_i64()),
                (Some(stop - 1), Some(db::SCHEMA_VERSION)),
                "{name}"
            );
            let after = host_rows(&conn(&home));
            assert_eq!(after, before, "{name}");
            same_shape_as_init(&home, &b, &name);
        }
    }
}

/// The step that drops outsource, run over a store at the schema before it:
/// the five tables go with whatever rows a development store held, and the
/// feature's row of meta, and every other row stays.
#[test]
fn the_step_that_drops_outsource_takes_its_tables_and_keeps_every_other_row() {
    let made = home("drop-outsource-init");
    let home = release("drop-outsource", 23);
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (24..db::DROP_OUTSOURCE_STEP).contains(to) {
            run(&mut c).unwrap();
        }
    }
    drop(c);
    assert_eq!(
        one::<i64>(&home, "PRAGMA user_version"),
        db::DROP_OUTSOURCE_STEP - 1
    );
    let key = "0".repeat(64);
    conn(&home)
        .execute_batch(&format!(
            "INSERT OR IGNORE INTO issues (issue, kind, kind_at, checked_at) VALUES (7, 'issue', 1, 1);
             INSERT INTO contractors (name, public_key, added_at) VALUES ('box1', '{key}', 100);
             INSERT INTO jobs (issue, contractor, attempt, state, offered_at, expires_at, updated_at)
               VALUES (7, 'box1', 1, 'offered', 100, 200, 100);
             INSERT INTO job_history (job, at, to_state, said_by) VALUES (1, 100, 'offered', 'factory');
             INSERT INTO issue_attempts (issue, given) VALUES (7, 1);
             INSERT INTO meta (key, value) VALUES ('outsource', '1');"
        ))
        .unwrap();
    let before = host_rows(&conn(&home));
    let meta = count(&home, "meta");
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    for t in db::DROPPED_TABLES {
        assert!(!tables(&conn(&home)).iter().any(|n| n == t), "{t}");
    }
    assert_eq!(count(&home, "meta WHERE key = 'outsource'"), 0);
    // The outsource row gone, the store's id given (schema 30).
    assert_eq!(count(&home, "meta"), meta);
    assert_eq!(host_rows(&conn(&home)), before);
    same_shape_as_init(&home, &conn(&made), "the schema before the drop");
}

/// Two migrates of one store that both read the old version: whichever waits
/// at a step finds it done and goes on, and both end well.
#[test]
fn two_migrates_at_once_both_end_well() {
    let home = release("migrate-twice", db::OLDEST);
    let file = db::path(&home);
    let before = host_rows(&conn(&home));
    let both = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let runs: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    let mut c = db::open_write(&file).unwrap();
                    both.wait();
                    db::migrate(&mut c, &file, db::OLDEST, NOW, &settings())
                })
            })
            .collect();
        for run in runs {
            assert_eq!(run.join().unwrap().map_err(|e| e.detail()), Ok(()));
        }
    });
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), before);
    same_shape_as_init(&home, &conn(&self::home("migrate-once")), "two at once");
}

/// The same over an empty file that is in WAL mode already: the second finds
/// the schema laid and does not call it corrupt. A file that has tables and no
/// version is still refused.
#[test]
fn a_second_migrate_of_an_empty_store_does_not_call_it_corrupt() {
    let home = release_home("migrate-empty-twice", "");
    let file = db::path(&home);
    let both = std::sync::Barrier::new(2);
    std::thread::scope(|s| {
        let runs: Vec<_> = (0..2)
            .map(|_| {
                s.spawn(|| {
                    let mut c = db::open_write(&file).unwrap();
                    both.wait();
                    db::migrate(&mut c, &file, 0, NOW, &settings())
                })
            })
            .collect();
        for run in runs {
            assert_eq!(run.join().unwrap().map_err(|e| e.detail()), Ok(()));
        }
    });
    same_shape_as_init(&home, &conn(&self::home("migrate-empty")), "two at once");

    let other = release_home("migrate-no-version", "CREATE TABLE mine (a)");
    let file = db::path(&other);
    let mut c = db::open_write(&file).unwrap();
    let said = db::migrate(&mut c, &file, 0, NOW, &settings()).map_err(|e| e.detail());
    assert_eq!(
        said,
        Err(Some("the file already holds a schema".to_string()))
    );
}

/// An empty file that another release laid its store in after its version was
/// read: only the schema this binary writes is taken for its own work.
#[test]
fn a_migrate_of_an_empty_store_refuses_one_another_release_laid_meanwhile() {
    let home = release("migrate-other-release", db::OLDEST);
    let file = db::path(&home);
    for version in [db::OLDEST, db::SCHEMA_VERSION - 1, db::SCHEMA_VERSION + 1] {
        let mut c = db::open_write(&file).unwrap();
        c.pragma_update(None, "user_version", version).unwrap();
        let said = db::migrate(&mut c, &file, 0, NOW, &settings()).map_err(|e| e.detail());
        let want = "the file already holds a schema".to_string();
        assert_eq!(said, Err(Some(want)), "{version}");
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), version);
    }
}

/// A step and its version are one commit: a run killed between two would leave
/// a store that no migrate can take on.
#[test]
fn a_step_and_its_version_are_one_commit() {
    unsafe extern "C" fn commit(count: *mut std::ffi::c_void) -> std::ffi::c_int {
        let count = &*count.cast::<std::cell::Cell<u32>>();
        count.set(count.get() + 1);
        0
    }
    let home = release("step-one-commit", db::OLDEST);
    let mut c = db::open_write(&db::path(&home)).unwrap();
    let last = db::STEPS.len() - 1;
    for (_, step) in &db::STEPS[..last] {
        step(&mut c).unwrap();
    }
    let commits = std::cell::Cell::new(0);
    let to = std::ptr::from_ref(&commits).cast_mut().cast();
    unsafe { rusqlite::ffi::sqlite3_commit_hook(c.handle(), Some(commit), to) };
    let said = (db::STEPS[last].1)(&mut c).map_err(|e| e.detail());
    unsafe { rusqlite::ffi::sqlite3_commit_hook(c.handle(), None, std::ptr::null_mut()) };
    assert_eq!(said, Ok(()));
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(commits.get(), 1);
}

/// The copies in `dir` whose name says `from`, each with the schema it holds.
fn copies_of(dir: &Path, from: i64) -> Vec<(PathBuf, i64)> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_str().unwrap();
            name.starts_with(&format!("tehas-{from}-")) && name.ends_with(".db")
        })
        .map(|p| {
            let c = Connection::open(&p).unwrap();
            let held = c.query_row("PRAGMA user_version", [], |r| r.get(0));
            (p, held.unwrap())
        })
        .collect();
    all.sort();
    all
}

/// Backups asked for in one second, all at once: each has a file of its own.
#[test]
fn backups_of_one_second_never_share_a_name() {
    let home = release("backups-at-once", db::OLDEST);
    let dir = home.join("copies");
    fs::create_dir(&dir).unwrap();
    let all = std::sync::Barrier::new(8);
    std::thread::scope(|s| {
        let runs: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    let c = db::open_write(&db::path(&home)).unwrap();
                    all.wait();
                    db::backup(&c, &dir, db::OLDEST, NOW).map(|_| ())
                })
            })
            .collect();
        for run in runs {
            assert_eq!(run.join().unwrap().map_err(|e| e.detail()), Ok(()));
        }
    });
    let copies = copies_of(&dir, db::OLDEST);
    assert_eq!(copies.len(), 8, "{copies:?}");
    assert!(copies.iter().all(|(_, held)| *held == db::OLDEST));
}

/// A migrate that is killed while it copies leaves nothing under a name that
/// says it is a backup: until the copy is whole it has another one.
#[test]
fn a_backup_has_its_name_only_once_it_is_whole() {
    type Look = std::cell::RefCell<(PathBuf, std::collections::BTreeSet<String>)>;
    // SQLite calls it over and over while it copies.
    unsafe extern "C" fn look(to: *mut std::ffi::c_void) -> std::ffi::c_int {
        let (dir, seen) = &mut *(*to.cast::<Look>()).borrow_mut();
        seen.extend(names(dir));
        0
    }
    fn names(dir: &Path) -> Vec<String> {
        let files = fs::read_dir(dir).unwrap();
        files
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect()
    }
    let home = release("backup-part", db::OLDEST);
    let dir = home.join("copies");
    fs::create_dir(&dir).unwrap();
    let c = db::open_write(&db::path(&home)).unwrap();
    let seen: Look = std::cell::RefCell::new((dir.clone(), Default::default()));
    let to = std::ptr::from_ref(&seen).cast_mut().cast();
    unsafe { rusqlite::ffi::sqlite3_progress_handler(c.handle(), 20, Some(look), to) };
    let (copy, _) = db::backup(&c, &dir, db::OLDEST, NOW).unwrap();
    unsafe { rusqlite::ffi::sqlite3_progress_handler(c.handle(), 0, None, to) };
    let whole = copy.file_name().unwrap().to_str().unwrap().to_string();
    let part = format!("{whole}.part");
    let seen = seen.into_inner().1;
    assert!(seen.contains(&part), "{seen:?}");
    assert!(
        !seen.contains(&whole),
        "it had its name too early: {seen:?}"
    );
    assert_eq!(names(&dir), [whole], "when it was done");
}

/// A copy named for the schema a store came from is what a person goes back
/// to. Where another migrate has moved the store on before the copy was made,
/// no copy stays under that name.
#[test]
fn a_copy_named_for_the_old_schema_holds_it_or_is_not_kept() {
    let home = release("copy-too-late", db::OLDEST);
    let file = db::path(&home);
    let dir = home.join("copies");
    fs::create_dir(&dir).unwrap();
    let mut c = db::open_write(&file).unwrap();
    crate::keep_the_old(&c, &dir, db::OLDEST, NOW).unwrap();
    assert_eq!(copies_of(&dir, db::OLDEST).len(), 1);
    db::migrate(&mut c, &file, db::OLDEST, NOW, &settings()).unwrap();
    crate::keep_the_old(&c, &dir, db::OLDEST, NOW + 1).unwrap();
    let copies = copies_of(&dir, db::OLDEST);
    assert_eq!(copies.len(), 1, "{copies:?}");
    assert_eq!(copies[0].1, db::OLDEST);
}

/// A step passes over a schema it or a later step of this binary made, and no
/// other: one below its own start, or one a later release made, is refused.
#[test]
fn a_step_refuses_a_schema_it_does_not_know() {
    let (_, first) = db::STEPS[0];
    let (_, second) = db::STEPS[1];
    let home = release("step-order", db::OLDEST);
    assert!(second(&mut conn(&home)).is_err());
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::OLDEST);
    let later = db::SCHEMA_VERSION + 1;
    conn(&home)
        .pragma_update(None, "user_version", later)
        .unwrap();
    assert!(first(&mut conn(&home)).is_err());
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), later);
}

#[test]
fn a_step_that_fails_leaves_the_store_where_it_was_with_its_rows() {
    // A table of the step's own name already there: the step to 25 fails, and
    // the store is at 24 with every row, ready for a migrate once it is gone.
    let home = at("step-fails", 23);
    conn(&home)
        .execute_batch("CREATE TABLE answers (a);")
        .unwrap();
    let before = rows(&conn(&home));
    let (code, line) = migrate(&home).unwrap_err();
    assert_eq!(code, 78, "{line}");
    assert!(
        line.contains("the step from schema 23 to 24 failed"),
        "{line}"
    );
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 23);
    assert_eq!(rows(&conn(&home)), before);
    conn(&home).execute_batch("DROP TABLE answers;").unwrap();
    migrate_at(&home, NOW + 1).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
}

/// A store older than v1.4 wrote: a kept fixture where one exists, and the
/// v1.4.0 store with its recorded version lowered otherwise.
fn pre_1_4(name: &str, schema: i64) -> TestDir {
    if let Some((_, _, sql)) = RELEASES.iter().find(|r| r.1 == schema) {
        assert!(schema < db::OLDEST);
        return release_home(name, sql);
    }
    let home = release(name, db::OLDEST);
    let c = conn(&home);
    c.execute(
        "UPDATE meta SET value = ?1 WHERE key = 'schema'",
        [schema.to_string()],
    )
    .unwrap();
    c.pragma_update(None, "user_version", schema).unwrap();
    home
}

#[test]
fn a_store_older_than_v1_4_is_refused_and_left_as_it_was() {
    let mut schemas: Vec<i64> = RELEASES
        .iter()
        .filter(|r| r.1 < db::OLDEST)
        .map(|r| r.1)
        .collect();
    schemas.extend([1, 6, 10, 11, 22]);
    for schema in schemas {
        let home = pre_1_4(&format!("pre-1.4-{schema}"), schema);
        let before = rows(&conn(&home));
        let (code, line) = migrate(&home).unwrap_err();
        assert_eq!(code, 78, "{line}");
        assert!(line.starts_with("unreadable "), "{line}");
        assert!(
            line.contains(&format!(
                "is at schema {schema}, older than v1.4 wrote: update to a v1.4 release first, then to this one"
            )),
            "{line}"
        );
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
        assert_eq!(rows(&conn(&home)), before);
        // Refused before the copy: no backup of it is written.
        let backups = Home::new(home.path()).state(State::Backups);
        let kept = fs::read_dir(&backups).map_or(0, |d| d.count());
        assert_eq!(kept, 0, "{}", backups.display());
        // The dry run, which install.sh asks before it copies anything,
        // refuses it the same way.
        let (code, line) = execute(&home, &Verb::MigrateDry { backup: None }, NOW).unwrap_err();
        assert_eq!(code, 78, "{line}");
        assert!(line.contains("update to a v1.4 release first"), "{line}");
        // The verbs say the same.
        let (code, line) = call(&home, &["plan-show", "7"]).unwrap_err();
        assert_eq!(code, 78);
        assert!(line.contains("update to a v1.4 release first"), "{line}");
        // A copy of it does not load either.
        let into = crate::verbs_tests::home(&format!("pre-1.4-into-{schema}"));
        let copy = db::path(&home);
        let (code, line) = call(&into, &["load", "--from", copy.to_str().unwrap()]).unwrap_err();
        assert_eq!(code, 1, "{line}");
        assert!(line.contains("older than v1.4 wrote"), "{line}");
    }
}

#[test]
fn the_project_id_is_read_before_the_migration_and_nothing_else_is() {
    let show = |home: &Path| call(home, &["project-pin", "--show"]).map(|v| v["id"].clone());
    // 35 is what 2.1 wrote.
    for schema in [db::OLDEST, 35, db::SCHEMA_VERSION - 1] {
        let home = at(&format!("pin-{schema}"), schema);
        assert_eq!(show(&home).unwrap(), serde_json::Value::Null);
        conn(&home)
            .execute("INSERT INTO meta VALUES ('project_id', '4001')", [])
            .unwrap();
        let before = fs::read(db::path(&home)).unwrap();
        assert_eq!(show(&home).unwrap(), "4001", "schema {schema}");
        for args in [&["project-pin", "4001"][..], &["plan-show", "7"]] {
            let (code, line) = call(&home, args).unwrap_err();
            assert_eq!(code, 78, "{line}");
            assert!(line.contains("run store migrate"), "{line}");
        }
        assert_eq!(fs::read(db::path(&home)).unwrap(), before);
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
    }
    let set = |schema: i64| {
        let home = at(&format!("pin-{schema}"), db::OLDEST);
        conn(&home)
            .pragma_update(None, "user_version", schema)
            .unwrap();
        show(&home).unwrap_err()
    };
    let (code, line) = set(db::SCHEMA_VERSION + 1);
    assert_eq!((code, word(&line).as_str()), (78, "future"), "{line}");
    let (code, line) = set(db::OLDEST - 1);
    assert_eq!(code, 78, "{line}");
    assert!(line.contains("update to a v1.4 release first"), "{line}");
    let (code, line) = set(0);
    assert_eq!(code, 78, "{line}");
    assert!(line.contains("holds no schema"), "{line}");
}

#[test]
fn the_dry_run_of_migrate_judges_a_release_store_and_writes_nothing() {
    for schema in [db::OLDEST, db::SCHEMA_VERSION] {
        let home = release(&format!("dry-{schema}"), db::OLDEST);
        if schema == db::SCHEMA_VERSION {
            migrate(&home).unwrap();
        }
        let file = db::path(&home);
        let before = fs::read(&file).unwrap();
        let said = execute(&home, &Verb::MigrateDry { backup: None }, NOW).unwrap();
        let v: serde_json::Value = serde_json::from_str(&said).unwrap();
        assert_eq!(v["ok"], true, "{said}");
        assert_eq!(v["dry_run"], true, "{said}");
        assert_eq!(v["from"], schema, "{said}");
        assert_eq!(v["to"], db::SCHEMA_VERSION, "{said}");
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
    }
}

#[test]
fn the_dry_run_of_migrate_takes_a_backup_directory_and_no_other_word() {
    let p = |a: &[&str]| crate::parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
    let dry = |backup: Option<&str>| {
        Some(Verb::MigrateDry {
            backup: backup.map(std::path::PathBuf::from),
        })
    };
    assert_eq!(p(&["migrate", "--dry-run"]), dry(None));
    assert_eq!(p(&["migrate", "--dry-run", "--json"]), dry(None));
    assert_eq!(
        p(&["migrate", "--dry-run", "--backup", "/x"]),
        dry(Some("/x"))
    );
    assert_eq!(
        p(&["migrate", "--backup", "/x", "--dry-run"]),
        dry(Some("/x"))
    );
    assert_eq!(p(&["migrate", "--dry-run", "--backup", "x"]), None);
    assert_eq!(p(&["migrate", "--dry-run", "--backup"]), None);
    assert_eq!(
        p(&["migrate", "--dry-run", "--backup", "/x", "--backup", "/y"]),
        None
    );
    assert_eq!(p(&["migrate", "--dry-run", "--dry-run"]), None);
}

fn rehearse(home: &Path, backup: &Path) -> Result<String, (u8, String)> {
    execute(
        home,
        &Verb::MigrateDry {
            backup: Some(backup.to_path_buf()),
        },
        NOW,
    )
}

// install.sh asks it before its first copy, so what stops the real migration
// before its first step stops the install while nothing is installed.
#[test]
fn the_dry_run_with_a_backup_writes_the_copies_and_takes_them_away() {
    for schema in [db::OLDEST, db::SCHEMA_VERSION] {
        let home = release(&format!("rehearse-{schema}"), db::OLDEST);
        if schema == db::SCHEMA_VERSION {
            migrate(&home).unwrap();
            for copy in fs::read_dir(Home::new(home.path()).state(State::Backups)).unwrap() {
                fs::remove_file(copy.unwrap().path()).unwrap();
            }
        }
        let file = db::path(&home);
        let before = fs::read(&file).unwrap();
        let backup = Home::new(home.path()).state(State::Backups);
        let said = rehearse(&home, &backup).unwrap();
        let v: serde_json::Value = serde_json::from_str(&said).unwrap();
        assert_eq!(v["dry_run"], true, "{said}");
        assert_eq!(v["from"], schema, "{said}");
        assert_eq!(v["to"], db::SCHEMA_VERSION, "{said}");
        let made = backup.canonicalize().unwrap();
        assert_eq!(v["backup"], made.to_str().unwrap(), "{said}");
        assert_eq!(fs::read_dir(&backup).unwrap().count(), 0);
        assert_eq!(fs::read(&file).unwrap(), before);
        assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
    }
}

#[test]
fn the_dry_run_with_a_backup_refuses_a_directory_out_of_the_home() {
    let home = release("rehearse-out", db::OLDEST);
    let elsewhere = home.join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, Home::new(home.path()).state(State::Backups)).unwrap();
    let file = db::path(&home);
    let before = fs::read(&file).unwrap();
    // The plain dry run cannot see it, which is why install.sh asks with it.
    execute(&home, &Verb::MigrateDry { backup: None }, NOW).unwrap();
    let (code, line) = rehearse(&home, &Home::new(home.path()).state(State::Backups)).unwrap_err();
    assert_eq!(code, 78, "{line}");
    assert!(
        line.contains("the backup goes in the state/ or state/backup/ of the store's home"),
        "{line}"
    );
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(fs::read(&file).unwrap(), before);
    // The real migration is refused the same way.
    let (code, _) = migrate(&home).unwrap_err();
    assert_eq!(code, 78);
}

#[test]
fn the_verbs_refuse_an_unmigrated_store_until_it_is_migrated() {
    let home = release("verbs-at-23", 23);
    let (code, line) = call(&home, &["plan-show", "7"]).unwrap_err();
    assert_eq!(code, 78);
    assert!(
        line.contains(&format!(
            "the store is at schema 23, this store writes {}; run store migrate",
            db::SCHEMA_VERSION
        )),
        "{line}"
    );
    migrate(&home).unwrap();
    assert_eq!(
        ok(&home, &["approval-current", "7"])["current"]["used_by"],
        2
    );
}

/// A cycle of the store v1.4.0 wrote may say it was started from the host:
/// the word is in the CHECK where the migrate starts, and every row that
/// references a cycle keeps its rows over the migrate.
#[test]
fn the_store_at_23_takes_a_host_start() {
    let home = release("store-23-host", 23);
    let children = ["heartbeats", "cycle_settings", "cycle_notes"];
    let before: Vec<i64> = children.iter().map(|t| count(&home, t)).collect();
    assert!(before.iter().all(|&n| n > 0), "{before:?}");
    let cycles = count(&home, "cycles");
    let insert = "INSERT OR IGNORE INTO issues (issue, kind, kind_at, checked_at) VALUES (90, 'issue', 1, 1);
         INSERT INTO cycles (issue, started_at, started_by, how) VALUES (90, 400, 'host', 'host');";
    conn(&home).execute_batch(insert).unwrap();
    assert_eq!(count(&home, "cycles WHERE how = 'host'"), 1);
    migrate(&home).unwrap();
    let after: Vec<i64> = children.iter().map(|t| count(&home, t)).collect();
    assert_eq!(after, before);
    assert_eq!(count(&home, "cycles"), cycles + 1);
}

/// An action of the store v1.4.0 wrote may be `unknown`, a write GitHub may
/// have taken that a read has still to settle: the word is in the CHECK where
/// the migrate starts, and the migrate keeps the row and its journal.
#[test]
fn the_store_at_23_keeps_the_journal_and_takes_unknown() {
    let home = release("store-23-unknown", 23);
    let unknown =
        "INSERT INTO actions (poll_at, kind, issue, args_json, before_snapshot, state, intended_at)
         VALUES (1790000300, 'comment-post', 7, '{}', 0, 'unknown', 200);";
    conn(&home).execute_batch(unknown).unwrap();
    let (actions, journal) = (count(&home, "actions"), count(&home, "journal"));
    assert!(actions > 0 && journal > 0);
    migrate(&home).unwrap();
    assert_eq!(count(&home, "actions"), actions);
    assert_eq!(count(&home, "journal"), journal);
    assert_eq!(count(&home, "actions WHERE state = 'unknown'"), 1);
}

/// The v1.4.0 store keeps every run of a plugin with no size, and a row may
/// be a call: schema 23 is where the migrate starts, so this is the release's
/// own shape, which init must hold too.
#[test]
fn the_store_at_23_keeps_the_plugin_runs_and_takes_a_call() {
    let home = release("store-23-runs", 23);
    let (c40, h40) = ("0".repeat(40), "1".repeat(40));
    conn(&home)
        .execute_batch(&format!(
            "INSERT INTO plugin_runs (plugin, plugin_commit, kind, how, started_by, head, started_at, ended_at, result, tokens)
               VALUES ('floorplan', '{c40}', 'refresh', 'timer', 'timer', '{h40}', 100, 160, 'done', 30);
             INSERT INTO plugin_runs (plugin, plugin_commit, kind, how, started_by, head, started_at)
               VALUES ('floorplan', '{c40}', 'hook', 'cycle', 'host', '{h40}', 200);"
        ))
        .unwrap();
    let call = format!(
        "INSERT INTO plugin_runs (plugin, plugin_commit, kind, how, started_by, head, started_at)
           VALUES ('floorplan', '{c40}', 'call', 'chat', 'chat', '{c40}', 300);"
    );
    conn(&home).execute_batch(&call).unwrap();
    assert_eq!(
        count(&home, "plugin_runs WHERE kind = 'call' AND size IS NULL"),
        1
    );
    conn(&home)
        .execute_batch("DELETE FROM plugin_runs WHERE kind = 'call';")
        .unwrap();
    let kept = |home: &Path| {
        let cols = [
            "id",
            "plugin",
            "plugin_commit",
            "kind",
            "how",
            "started_by",
            "head",
            "started_at",
            "ended_at",
            "result",
            "tokens",
        ]
        .map(str::to_string);
        dump(&conn(home), "plugin_runs", &cols)
    };
    let before = kept(&home);
    assert_eq!(before.len(), 2);
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(kept(&home), before);
    assert_eq!(count(&home, "plugin_runs WHERE size IS NULL"), 2);
    conn(&home).execute_batch(&call).unwrap();
    assert_eq!(count(&home, "plugin_runs WHERE kind = 'call'"), 1);
    let made = crate::verbs_tests::home("store-23-shape");
    same_shape_as_init(&home, &conn(&made), "22");
}

/// The step to 24 keeps every row and adds the answers, empty, which go with
/// their question.
#[test]
fn the_step_from_23_adds_the_answers_and_an_answer_goes_with_its_question() {
    let home = at("step-24-answers", 23);
    let before = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), before);
    assert_eq!(count(&home, "answers"), 0);
    let c = conn(&home);
    c.execute_batch("PRAGMA foreign_keys = ON").unwrap();
    let id: i64 = c
        .query_row("SELECT id FROM questions LIMIT 1", [], |r| r.get(0))
        .unwrap();
    c.execute(
        "INSERT INTO answers (question, issue, at, by_account, choice) VALUES (?1, 7, 100, 'alice', 'retry')",
        [id],
    )
    .unwrap();
    assert!(c
        .execute(
            "INSERT INTO answers (question, issue, at, by_account, choice) VALUES (?1, 7, 100, 'alice', 'tick')",
            [id + 1],
        )
        .is_err());
    c.execute("DELETE FROM questions WHERE id = ?1", [id])
        .unwrap();
    assert_eq!(count(&home, "answers"), 0);
    // And a cycle's start may say `answer`, every cycle kept.
    c.execute("UPDATE cycles SET how = 'answer'", []).unwrap();
    assert_eq!(
        count(&home, "cycles WHERE how = 'answer'"),
        count(&home, "cycles")
    );
    let made = crate::verbs_tests::home("step-24-shape");
    same_shape_as_init(&home, &conn(&made), "23");
}

/// The step to 25 keeps every question and gives none the choices it
/// offered: they were not kept before.
#[test]
fn the_step_from_24_adds_the_offers_of_a_question_and_keeps_every_row() {
    let home = at("step-25-offers", 24);
    let before = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), before);
    assert_eq!(count(&home, "questions WHERE offers IS NOT NULL"), 0);
    let made = crate::verbs_tests::home("step-25-shape");
    same_shape_as_init(&home, &conn(&made), "24");
}

/// The step to 27 from a store of v1.4.0 with a retry ticked and two
/// questions open: every `retry-tick` is `reply` (cycles, approvals and the
/// history), `cycles.how` takes `retry-tick` no more, and each open question
/// is marked to be asked again, which question-known says.
#[test]
fn the_step_to_27_rewrites_retry_tick_and_marks_the_open_questions() {
    let sql = format!(
        "{}\n{}",
        include_str!("../tests/fixtures/store-v1.4.0.sql"),
        include_str!("../tests/fixtures/store-v1.4.0-open.sql")
    );
    let home = release_home("step-27-reask", &sql);
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    for t in ["cycles", "approvals", "cycle_history"] {
        assert_eq!(
            count(&home, &format!("{t} WHERE how = 'retry-tick'")),
            0,
            "{t}"
        );
        assert_eq!(
            count(&home, &format!("{t} WHERE issue = 21 AND how = 'reply'")),
            1,
            "{t}"
        );
    }
    assert_eq!(count(&home, "approvals WHERE label = 'retry-tick'"), 0);
    assert_eq!(
        count(&home, "approvals WHERE started_how = 'retry-tick'"),
        0
    );
    assert_eq!(
        count(
            &home,
            "approvals WHERE issue = 21 AND started_how = 'reply'"
        ),
        1
    );
    assert!(conn(&home)
        .execute("UPDATE cycles SET how = 'retry-tick' WHERE issue = 21", [])
        .is_err());
    // The open questions, and only they, are marked.
    assert_eq!(
        count(&home, "questions WHERE reask = 1"),
        count(&home, "questions WHERE answered_at IS NULL")
    );
    for (issue, id) in [("21", "2101"), ("22", "2201")] {
        let v = ok(&home, &["question-known", issue, "--id", id]);
        assert_eq!(
            (v["known"].clone(), v["reask"].clone()),
            (serde_json::json!(true), serde_json::json!(true)),
            "{v}"
        );
    }
    let made = crate::verbs_tests::home("step-27-shape");
    same_shape_as_init(&home, &conn(&made), "v1.4.0");
}

/// The step to 28 from a store at 27 that still says `fixer` in a cycle and a
/// planning note: each is written in the millwright's word, a note of a
/// comment already noted under it kept once, every other row kept, and the
/// old words are refused after. An approval's input loses `comment_links` and
/// keeps every other key; one without the key is left as it was.
#[test]
fn the_step_from_27_drops_the_millwrights_old_name() {
    let home = release("step-28-fixer", 23);
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (24..=27).contains(to) {
            run(&mut c).unwrap();
        }
    }
    c.execute_batch(
        "UPDATE cycles SET how = 'fixer' WHERE issue = 8;
         INSERT INTO planning_notes (issue, kind, comment_id, at) VALUES (7, 'fixer-refused', 55, 1789999700);
         INSERT INTO planning_notes (issue, kind, comment_id, at) VALUES (7, 'fixer-refused', 57, 1789999800);
         UPDATE approvals SET input_json = '{\"links\":[\"a\"],\"comment_links\":[\"b\"],\"driver\":\"lean\",\"retry_context\":[{\"source\":\"comment:9\"}]}' WHERE issue = 7;
         UPDATE approvals SET input_json = '{\"links\":[],\"driver\":\"classic\"}' WHERE issue = 8;",
    )
    .unwrap();
    let kept = one::<String>(&home, "SELECT input_json FROM approvals WHERE issue = 8");
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 27);
    let cycles = count(&home, "cycles");
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(count(&home, "cycles"), cycles);
    assert_eq!(count(&home, "cycles WHERE how = 'fixer'"), 0);
    assert_eq!(
        count(&home, "cycles WHERE issue = 8 AND how = 'millwright'"),
        1
    );
    assert_eq!(
        count(&home, "planning_notes WHERE kind = 'fixer-refused'"),
        0
    );
    assert_eq!(
        count(&home, "planning_notes WHERE kind = 'millwright-refused'"),
        2
    );
    assert_eq!(count(&home, "planning_notes WHERE kind = 'held'"), 1);
    let input: serde_json::Value = serde_json::from_str(&one::<String>(
        &home,
        "SELECT input_json FROM approvals WHERE issue = 7",
    ))
    .unwrap();
    assert_eq!(
        input,
        serde_json::json!({"links": ["a"], "driver": "lean", "retry_context": [{"source": "comment:9"}]})
    );
    assert_eq!(
        one::<String>(&home, "SELECT input_json FROM approvals WHERE issue = 8"),
        kept
    );
    let c = conn(&home);
    assert!(c
        .execute("UPDATE cycles SET how = 'fixer' WHERE issue = 8", [])
        .is_err());
    assert!(c
        .execute(
            "INSERT INTO planning_notes (issue, kind, comment_id, at) VALUES (7, 'fixer-refused', 58, 1789999900)",
            []
        )
        .is_err());
    drop(c);
    let made = crate::verbs_tests::home("step-28-shape");
    same_shape_as_init(&home, &conn(&made), "27");
}

/// A store at 29: v1.4.0's, brought forward by the real steps to 29 and no
/// further, as a host on 2.0 before the step to 30 holds it.
fn at_29(name: &str) -> TestDir {
    let home = release(name, 23);
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (24..=29).contains(to) {
            run(&mut c).unwrap();
        }
    }
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 29);
    home
}

/// The step to 30 from a store at 29 that says `label` in every place a how
/// is kept, has history lines without a start time, and questions known by
/// their comments with answers on two of them: every `label` is `approved`
/// and `cycles.how` takes `label` no more; every history line has its
/// `recorded_at` (its `at`), a start time, and `signalled` 0; the questions
/// are numbered by the store in the order they were asked, each with its
/// comment beside it, and the answers moved with them; and `meta` has the
/// store's id. No `label` word is left in the store.
#[test]
fn the_step_to_30_rewrites_label_numbers_the_questions_and_gives_the_store_an_id() {
    let home = at_29("step-30");
    conn(&home)
        .execute_batch(
            "UPDATE approvals SET started_how = 'label' WHERE issue = 7;
             INSERT INTO approvals (issue, at, by_account, how, label, body_sha256)
               VALUES (8, 1790000300, 'alice', 'label', 'label', 'cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc');
             INSERT INTO cycle_history (issue, attempt, at, status, how, started_at)
               VALUES (7, 2, 1790000500, 'failed', 'label', 1790000100);
             INSERT INTO questions (id, issue, attempt, kind, posted_at) VALUES (5000, 8, 1, 'park', 1789990650);
             INSERT INTO questions (id, issue, attempt, kind, posted_at, answered_at, answered_by)
               VALUES (40, 8, 1, 'park', 1789990800, 1789990900, 'bob');
             INSERT INTO answers (question, issue, at, by_account, choice) VALUES (900, 7, 1789990750, 'bob', 'retry');
             INSERT INTO answers (question, issue, at, by_account, choice) VALUES (40, 8, 1789990850, 'carol', 'park');",
        )
        .unwrap();
    let label = "(SELECT count(*) FROM cycles WHERE how = 'label')
        + (SELECT count(*) FROM cycle_history WHERE how = 'label')
        + (SELECT count(*) FROM approvals WHERE 'label' IN (how, label, started_how))";
    assert_eq!(one::<i64>(&home, &format!("SELECT {label}")), 5);
    assert!(count(&home, "cycle_history WHERE started_at IS NULL") > 0);
    let before: Vec<(i64, i64, Option<i64>)> = {
        let c = conn(&home);
        let mut q = c
            .prepare("SELECT id, at, started_at FROM cycle_history ORDER BY id")
            .unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let rows = host_rows(&conn(&home));
    let meta = count(&home, "meta");
    assert_eq!(count(&home, "meta WHERE key = 'store'"), 0);
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), rows);
    // Every `label` is `approved`, and none is left.
    assert_eq!(one::<i64>(&home, &format!("SELECT {label}")), 0);
    assert_eq!(
        count(&home, "cycles WHERE issue = 7 AND how = 'approved'"),
        1
    );
    assert_eq!(count(&home, "cycle_history WHERE how = 'approved'"), 2);
    assert_eq!(
        count(
            &home,
            "approvals WHERE issue = 7 AND how = 'approved' AND started_how = 'approved'"
        ),
        1
    );
    assert_eq!(
        count(
            &home,
            "approvals WHERE issue = 8 AND how = 'approved' AND label = 'approved'"
        ),
        1
    );
    assert_eq!(count(&home, "approvals WHERE label LIKE 'tehas_%'"), 2);
    let c = conn(&home);
    assert!(c
        .execute("UPDATE cycles SET how = 'label' WHERE issue = 7", [])
        .is_err());
    c.execute("UPDATE cycles SET how = 'approved' WHERE issue = 8", [])
        .unwrap();
    drop(c);
    // The history: recorded at its `at`, a start time on every line, the one
    // it had kept, and no signal on record.
    for (id, at, started) in before {
        let (recorded, start, signalled): (i64, i64, i64) = conn(&home)
            .query_row(
                "SELECT recorded_at, started_at, signalled FROM cycle_history WHERE id = ?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (recorded, start, signalled),
            (at, started.unwrap_or(at), 0),
            "{id}"
        );
    }
    assert!(conn(&home)
        .execute("UPDATE cycle_history SET signalled = 2", [])
        .is_err());
    // The questions, numbered in the order they were asked, the comments
    // beside them, and the answers moved with their questions.
    let numbered: Vec<(i64, i64, i64)> = {
        let c = conn(&home);
        let mut q = c
            .prepare("SELECT id, comment_id, issue FROM questions ORDER BY id")
            .unwrap();
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    assert_eq!(numbered, [(1, 5000, 8), (2, 900, 7), (3, 40, 8)]);
    assert_eq!(
        one::<String>(
            &home,
            "SELECT group_concat(question || ':' || issue || ':' || by_account, ' ')
             FROM (SELECT * FROM answers ORDER BY question)"
        ),
        "2:7:bob 3:8:carol"
    );
    assert_eq!(count(&home, "questions WHERE withdrawn_at IS NOT NULL"), 0);
    assert_eq!(
        count(
            &home,
            "questions WHERE comment_id = 40 AND answered_by = 'bob'"
        ),
        1
    );
    // A number is never given again: the newest question gone, the next one
    // asked takes the number after it.
    conn(&home)
        .execute_batch(
            "DELETE FROM answers WHERE question = 3; DELETE FROM questions WHERE id = 3;
             INSERT INTO questions (comment_id, issue, attempt, kind, posted_at)
               VALUES (41, 8, 1, 'park', 1790000000);",
        )
        .unwrap();
    assert_eq!(
        one::<i64>(&home, "SELECT id FROM questions WHERE comment_id = 41"),
        4
    );
    // The store's id, the one row of meta the step adds.
    assert_eq!(count(&home, "meta"), meta + 1);
    crate::tests::assert_store_id(&conn(&home));
    let made = crate::verbs_tests::home("step-30-shape");
    same_shape_as_init(&home, &conn(&made), "29");
}

/// The step to 31 from a store at 30: every line of the history was written by
/// a report, as every line before 2.0 was, so each says `reported` 1; the
/// column takes 0 and 1 alone; and the store has the shape init lays.
#[test]
fn the_step_to_31_says_every_line_there_was_reported() {
    let home = at_29("step-31");
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if *to == 30 {
            run(&mut c).unwrap();
        }
    }
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 30);
    let lines = count(&home, "cycle_history");
    assert!(lines > 0);
    let rows = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), rows);
    assert_eq!(count(&home, "cycle_history WHERE reported = 1"), lines);
    assert!(conn(&home)
        .execute("UPDATE cycle_history SET reported = 2", [])
        .is_err());
    let made = crate::verbs_tests::home("step-31-shape");
    same_shape_as_init(&home, &conn(&made), "30");
}

/// The step to 32 from a store at 31 adds `links`, empty, keeps every row,
/// and leaves the store in the shape init lays. A row names a blueprint once,
/// in the realm and the how the spec gives, and nothing else.
#[test]
fn the_step_to_32_adds_the_links_empty_and_keeps_every_row() {
    let home = at_29("step-32");
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (30..=31).contains(to) {
            run(&mut c).unwrap();
        }
    }
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 31);
    let rows = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), rows);
    assert_eq!(count(&home, "links"), 0);
    let c = conn(&home);
    let put = |ticket: &str, blueprint: i64, realm: &str, how: &str| {
        c.execute(
            "INSERT INTO links (ticket, blueprint, made_by, made_by_realm, made_at, how)
             VALUES (?1, ?2, 'alice', ?3, 1790000000, ?4)",
            rusqlite::params![ticket, blueprint, realm, how],
        )
    };
    put("PROJ-1", 7, "tickets", "linked").unwrap();
    put("PROJ-1", 8, "code-host", "opened").unwrap();
    assert!(
        put("PROJ-2", 7, "tickets", "linked").is_err(),
        "one ticket a blueprint"
    );
    assert!(put("PROJ-1", 9, "jira", "linked").is_err());
    assert!(put("PROJ-1", 9, "tickets", "same-item").is_err());
    assert!(put("PROJ-1", 0, "tickets", "linked").is_err());
    assert!(put("", 9, "tickets", "linked").is_err());
    c.execute("DELETE FROM links", []).unwrap();
    drop(c);
    let made = crate::verbs_tests::home("step-32-shape");
    same_shape_as_init(&home, &conn(&made), "31");
}

/// The step to 33 from a store at 32 (T4.7, the lead's ruling on the
/// question's sum): every question with a sum is marked `rendered`, 1.x's
/// form, of the comment as it was posted; one with none stays without a
/// form; no row is added or lost; the column takes the two forms alone; and
/// the store has the shape init lays.
#[test]
fn the_step_to_33_marks_every_sum_of_before_as_rendered() {
    let home = at_29("step-33");
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (30..=32).contains(to) {
            run(&mut c).unwrap();
        }
    }
    // Two questions of an issue the store has: one with a sum, one without.
    let issue: i64 = c
        .query_row("SELECT issue FROM issues ORDER BY issue LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    c.execute_batch(&format!(
        "INSERT INTO questions (comment_id, issue, attempt, kind, posted_at, body_sha256)
           VALUES (9101, {issue}, 1, 'park', 1790000000, '{}'),
                  (9102, {issue}, 1, 'plan', 1790000001, NULL);",
        "c".repeat(64)
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 32);
    let rows = host_rows(&conn(&home));
    let summed = count(&home, "questions WHERE body_sha256 IS NOT NULL");
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), rows);
    assert_eq!(
        count(&home, "questions WHERE body_form = 'rendered'"),
        summed
    );
    assert_eq!(
        count(&home, "questions WHERE body_form IS NULL"),
        count(&home, "questions WHERE body_sha256 IS NULL")
    );
    let form = |id: i64| {
        one::<Option<String>>(
            &home,
            &format!("SELECT body_form FROM questions WHERE comment_id = {id}"),
        )
    };
    assert_eq!(form(9101).as_deref(), Some("rendered"));
    assert_eq!(form(9102), None);
    assert!(conn(&home)
        .execute("UPDATE questions SET body_form = 'raw'", [])
        .is_err());
    let made = crate::verbs_tests::home("step-33-shape");
    same_shape_as_init(&home, &conn(&made), "32");
}

/// The step to 34 from a store at 33 with approvals in it: `approvals.body_form`
/// is added with no backfill, so every row kept says NULL; no row is added or
/// lost; NULL and `raw` satisfy the CHECK and any other word is refused; and the
/// store has the shape init lays.
#[test]
fn the_step_to_34_adds_the_approvals_form_null_on_every_row() {
    let home = at_29("step-34");
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (30..=33).contains(to) {
            run(&mut c).unwrap();
        }
    }
    let issue: i64 = c
        .query_row("SELECT issue FROM issues ORDER BY issue LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    c.execute_batch(&format!(
        "INSERT INTO approvals (issue, at, by_account, how, label, body_sha256)
           VALUES ({issue}, 1790009000, 'alice', 'approved', 'the label', '{}');",
        "d".repeat(64)
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 33);
    let kept = count(&home, "approvals");
    assert!(kept >= 2, "{kept}");
    let rows = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 39);
    assert_eq!(db::SCHEMA_VERSION, 39);
    assert_eq!(host_rows(&conn(&home)), rows);
    assert_eq!(count(&home, "approvals WHERE body_form IS NULL"), kept);
    assert!(columns(&conn(&home), "approvals").contains(&"body_form".to_string()));
    let c = conn(&home);
    let set = |form: Option<&str>| {
        c.execute(
            "UPDATE approvals SET body_form = ?1 WHERE at = 1790009000",
            [form],
        )
    };
    set(None).unwrap();
    set(Some("raw")).unwrap();
    for word in ["board", "rendered", "visible", "RAW", "raw ", ""] {
        assert!(set(Some(word)).is_err(), "{word:?}");
    }
    set(None).unwrap();
    drop(c);
    let made = crate::verbs_tests::home("step-34-shape");
    same_shape_as_init(&home, &conn(&made), "33");
}

/// The step to 35 from a store at 34 with approvals in it: the five columns
/// of an approval's proof are added with no backfill, so every row kept reads
/// NULL proof and no row is added or lost; the proof's CHECK takes NULL and
/// its three words and nothing else; and the store has the shape init lays.
#[test]
fn the_step_to_35_reads_null_proof_on_every_old_row() {
    let home = at_29("step-35");
    let mut c = conn(&home);
    for (to, run) in db::STEPS {
        if (30..=34).contains(to) {
            run(&mut c).unwrap();
        }
    }
    let issue: i64 = c
        .query_row("SELECT issue FROM issues ORDER BY issue LIMIT 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    c.execute_batch(&format!(
        "INSERT INTO approvals (issue, at, by_account, how, label, body_sha256)
           VALUES ({issue}, 1790009000, 'alice', 'approved', 'the label', '{}');",
        "d".repeat(64)
    ))
    .unwrap_or_else(|e| panic!("{e}"));
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 34);
    let kept = count(&home, "approvals");
    assert!(kept >= 2, "{kept}");
    let rows = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 39);
    assert_eq!(host_rows(&conn(&home)), rows);
    for column in [
        "event_id",
        "label_id",
        "proof",
        "rests_issue_at",
        "consumed_through",
    ] {
        assert_eq!(
            count(&home, &format!("approvals WHERE {column} IS NULL")),
            kept,
            "{column}"
        );
    }
    assert_eq!(
        columns(&conn(&home), "approvals")[columns(&conn(&home), "approvals").len() - 5..],
        [
            "event_id",
            "label_id",
            "proof",
            "rests_issue_at",
            "consumed_through"
        ]
    );
    let c = conn(&home);
    let set = |proof: Option<&str>| {
        c.execute(
            "UPDATE approvals SET proof = ?1 WHERE at = 1790009000",
            [proof],
        )
    };
    for word in [None, Some("event"), Some("host"), Some("comment")] {
        set(word).unwrap();
    }
    for word in ["label", "Event", "event ", "", "approved"] {
        assert!(set(Some(word)).is_err(), "{word:?}");
    }
    set(None).unwrap();
    drop(c);
    let made = crate::verbs_tests::home("step-35-shape");
    same_shape_as_init(&home, &conn(&made), "34");
}

/// Two stores laid apart have two ids, and a migrate run again keeps the id.
#[test]
fn each_store_has_its_own_id_and_keeps_it() {
    let a = crate::verbs_tests::home("store-id-a");
    let b = crate::verbs_tests::home("store-id-b");
    let id = |h: &Path| one::<String>(h, "SELECT value FROM meta WHERE key = 'store'");
    assert_ne!(id(&a), id(&b));
    let held = id(&a);
    migrate(&a).unwrap();
    assert_eq!(id(&a), held);
    let ids: std::collections::BTreeSet<String> =
        (0..64).map(|_| db::store_id().unwrap()).collect();
    assert_eq!(ids.len(), 64);
}

/// The step to 26 keeps every cycle, and a cycle's start may then say
/// `reply`, the how of a retry a person's reply asked for.
#[test]
fn the_step_from_25_lets_a_cycle_say_reply_and_keeps_every_row() {
    let home = at("step-26-reply", 25);
    assert!(conn(&home)
        .execute("UPDATE cycles SET how = 'reply'", [])
        .is_err());
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), 25);
    let before = host_rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), db::SCHEMA_VERSION);
    assert_eq!(host_rows(&conn(&home)), before);
    let c = conn(&home);
    c.execute("UPDATE cycles SET how = 'reply'", []).unwrap();
    assert_eq!(
        count(&home, "cycles WHERE how = 'reply'"),
        count(&home, "cycles")
    );
    let made = crate::verbs_tests::home("step-26-shape");
    same_shape_as_init(&home, &conn(&made), "25");
}

/// The CHECK of `answers.choice` is the words of the choices, which the
/// command, the verb and the dispatcher read in tehas_core::question.
#[test]
fn the_answers_take_the_words_of_the_choices() {
    let home = home("answers-check");
    let words: Vec<String> = tehas_core::question::CHOICES
        .iter()
        .map(|c| format!("'{}'", c.word()))
        .collect();
    let want = format!("CHECK (choice IN ({}))", words.join(","));
    let got = checks(&conn(&home), "answers");
    assert!(got.contains(&want), "{got:?} does not hold {want}");
}

#[test]
fn the_steps_are_the_ladder_from_v1_4_up_to_the_schema_this_binary_writes() {
    // The list migrate walks is one entry per schema, in order, each once: a
    // step put after a later one, or left out, or doubled, is caught here.
    let targets: Vec<i64> = db::STEPS.iter().map(|(to, _)| *to).collect();
    assert_eq!(
        targets,
        (db::OLDEST + 1..=db::SCHEMA_VERSION).collect::<Vec<_>>()
    );
    assert_eq!(db::OLDEST, RELEASES.last().unwrap().1);
}

#[test]
fn a_store_above_this_schema_is_future() {
    let home = home("schema-future");
    conn(&home)
        .pragma_update(None, "user_version", db::SCHEMA_VERSION + 1)
        .unwrap();
    let (code, line) = migrate(&home).unwrap_err();
    assert_eq!(code, 78);
    assert!(line.starts_with("future "), "{line}");
}

#[cfg(debug_assertions)]
#[test]
fn the_test_clock_is_read_from_its_variable() {
    use crate::test_clock;
    use std::ffi::OsStr;
    assert_eq!(test_clock(None), Ok(None));
    assert_eq!(
        test_clock(Some(OsStr::new("1792000123"))),
        Ok(Some(1_792_000_123))
    );
    for bad in ["", "0", "-5", "12x", "017", "123456789012"] {
        let err = test_clock(Some(OsStr::new(bad))).unwrap_err();
        assert!(err.contains("TEHAS_STORE_TEST_NOW"), "{bad}: {err}");
    }
}

#[test]
fn load_brings_a_copy_of_a_1_4_store_forward_as_migrate_does() {
    for (name, old) in [
        ("23", release("load-old-23", 23)),
        ("26", at("load-old-26", 26)),
    ] {
        let from = one::<i64>(&old, "PRAGMA user_version");
        let into = home(&format!("load-old-into-{name}"));
        let copy = db::path(&old);
        let v = call(&into, &["load", "--from", copy.to_str().unwrap()]).unwrap();
        assert_eq!(v["schema"], from, "{v}");
        assert!(v["rows"].as_i64().unwrap() > 0, "{v}");
        assert_eq!(one::<i64>(&into, "PRAGMA user_version"), db::SCHEMA_VERSION);
        assert_eq!(count(&into, "cycles WHERE issue = 7"), 1);
        assert_eq!(count(&into, "plan_history WHERE issue = 7"), 1);
        // The copy itself is read, never changed.
        assert_eq!(one::<i64>(&old, "PRAGMA user_version"), from);
    }
}

/// The sources of the verbs, without their tests.
const VERB_SOURCES: [(&str, &str); 25] = [
    ("answer.rs", include_str!("answer.rs")),
    ("approval.rs", include_str!("approval.rs")),
    ("batch.rs", include_str!("batch.rs")),
    ("by_hand.rs", include_str!("by_hand.rs")),
    ("call.rs", include_str!("call.rs")),
    ("cycle.rs", include_str!("cycle.rs")),
    ("db.rs", include_str!("db.rs")),
    ("history.rs", include_str!("history.rs")),
    ("journal.rs", include_str!("journal.rs")),
    ("lib.rs", include_str!("lib.rs")),
    ("link.rs", include_str!("link.rs")),
    ("live.rs", include_str!("live.rs")),
    ("load.rs", include_str!("load.rs")),
    ("lock.rs", include_str!("lock.rs")),
    ("main.rs", include_str!("main.rs")),
    ("order.rs", include_str!("order.rs")),
    ("park.rs", include_str!("park.rs")),
    ("pin.rs", include_str!("pin.rs")),
    ("plan.rs", include_str!("plan.rs")),
    ("plugin.rs", include_str!("plugin.rs")),
    ("poll.rs", include_str!("poll.rs")),
    ("record.rs", include_str!("record.rs")),
    ("say.rs", include_str!("say.rs")),
    ("upkeep.rs", include_str!("upkeep.rs")),
    ("verbs.rs", include_str!("verbs.rs")),
];

/// Whether `src` holds an INSERT or UPDATE of `table` written out by name.
fn writes(src: &str, table: &str) -> bool {
    [
        "INSERT INTO ",
        "INSERT OR IGNORE INTO ",
        "INSERT OR REPLACE INTO ",
        "UPDATE ",
    ]
    .iter()
    .any(|kw| {
        src.match_indices(&format!("{kw}{table}")).any(|(at, m)| {
            !src[at + m.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        })
    })
}

/// A table nobody writes is a table to drop (#1770): every counted table has
/// a verb that writes it.
#[test]
fn every_counted_table_has_a_writer() {
    for t in db::COUNTED_TABLES {
        assert!(
            VERB_SOURCES.iter().any(|(_, s)| writes(s, t)),
            "no verb writes {t}: drop it, or name its writer"
        );
    }
    for t in DROPPED {
        assert!(!db::COUNTED_TABLES.contains(&t), "{t}");
    }
}

#[test]
fn the_writer_test_sees_every_verb_source() {
    let mut files: Vec<String> = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".rs") && !n.ends_with("_tests.rs"))
        // `test-write` is no host's writer.
        .filter(|n| n != "tests.rs" && n != "exercise.rs")
        .collect();
    files.sort();
    let named: Vec<&str> = VERB_SOURCES.iter().map(|(n, _)| *n).collect();
    assert_eq!(files, named);
}

/// The tables schema 11 drops (#1770): no verb wrote them and nothing read them.
const DROPPED: [&str; 18] = [
    "branch_checks",
    "check_product",
    "cycle_locks",
    "edge_takeover",
    "endpoints",
    "energy_samples",
    "health_samples",
    "improve_cap",
    "index_state",
    "limits",
    "pause_flag",
    "platform_state",
    "poll_demand",
    "queue_snapshot",
    "refresh_hold",
    "refresh_requests",
    "refined",
    "release_history",
];

/// No dropped table comes back: no step and no init lays one.
#[test]
fn the_dropped_tables_stay_dropped_after_a_migrate() {
    let home = release("dropped-stay", 23);
    migrate(&home).unwrap();
    migrate_at(&home, NOW + 1).unwrap();
    let left = tables(&conn(&home));
    for t in DROPPED {
        assert!(!left.contains(&t.to_string()), "{t}");
        assert!(
            !include_str!("schema.sql").contains(&format!("CREATE TABLE {t} ")),
            "{t}"
        );
    }
}

/// The step to 36 as v2.3.0-alpha.2 ran it, its `STEP_36` written out: that
/// alpha gave the number 36 to other words of `cycles.how`, and its poll_cost
/// has no `adapter`.
const STEP_36_OF_ALPHA_2: &str = "
CREATE TABLE cycles_new (
  issue          INTEGER PRIMARY KEY REFERENCES issues (issue) ON DELETE CASCADE,
  attempt        INTEGER NOT NULL DEFAULT 1,
  started_at     INTEGER NOT NULL,
  started_by     TEXT,
  how            TEXT NOT NULL CHECK (how IN ('approved','refresh','outage-retry','millwright','hand','host','answer','reply','lean-fallback')),
  requeued       INTEGER NOT NULL DEFAULT 0,
  rukas_commit   TEXT,
  image          TEXT,
  branch         TEXT,
  end_reason     TEXT CHECK (end_reason IN ('closed','merged','handoff','parked','failed','stopped','timeout','killed','lost','interrupted','stalled','unknown')),
  ended_at       INTEGER,
  oom_kills      INTEGER,
  forks_refused  INTEGER,
  stalled_seconds INTEGER,
  timed_out      INTEGER NOT NULL DEFAULT 0,
  runner_exit    INTEGER,
  watched        INTEGER NOT NULL DEFAULT 0,
  host_saw       TEXT CHECK (host_saw IN ('killed')),
  stop_asked_at  INTEGER,
  stop_said_times INTEGER NOT NULL DEFAULT 0
);
INSERT INTO cycles_new SELECT * FROM cycles;
DROP TABLE cycles;
ALTER TABLE cycles_new RENAME TO cycles;
CREATE INDEX cycles_running ON cycles (ended_at, started_at);
";

/// A store as v2.3.0-alpha.2 left it: 2.1's at 35, that alpha's own step and
/// a cycle it started again on classic. At 37 it went through this release's
/// last step after it, as a release without the refusal took it.
fn of_alpha_2(name: &str, schema: i64) -> TestDir {
    let home = at(name, 35);
    let c = conn(&home);
    c.execute_batch(&format!(
        "PRAGMA foreign_keys = OFF; BEGIN; {STEP_36_OF_ALPHA_2}
         UPDATE meta SET value = '36' WHERE key = 'schema';
         PRAGMA user_version = 36; COMMIT; VACUUM;"
    ))
    .unwrap();
    let fell_back = c
        .execute(
            "UPDATE cycles SET how = 'lean-fallback' WHERE issue = (SELECT min(issue) FROM cycles)",
            [],
        )
        .unwrap();
    assert_eq!(fell_back, 1);
    if schema == 37 {
        c.execute_batch(&format!(
            "BEGIN; {} UPDATE meta SET value = '37' WHERE key = 'schema';
             PRAGMA user_version = 37; COMMIT;",
            db::STEP_37
        ))
        .unwrap();
    }
    c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    drop(c);
    assert_eq!(one::<i64>(&home, "PRAGMA user_version"), schema);
    home
}

/// The refusal, and what a person does about it, in one line a log keeps whole.
fn says_the_way_back(line: &str) {
    assert!(line.contains("2.3.0-alpha.2"), "{line}");
    let copy = format!("~/tehas/{}/tehas-35-<time>.db", State::Backups.relative());
    assert!(line.contains(&copy), "{line}");
    assert!(
        line.contains("\"A host that ran 2.3.0-alpha.2\" in the manual"),
        "{line}"
    );
    assert!(line.contains("recorded since then is lost"), "{line}");
    assert!(!line.contains('\n') && line.len() < 290, "{line}");
}

#[test]
fn the_store_of_2_3_0_alpha_2_is_refused_on_every_road_and_left_as_it_was() {
    for schema in [36, 37] {
        let home = of_alpha_2(&format!("alpha-2-{schema}"), schema);
        let file = db::path(&home);
        let backups = Home::new(home.path()).state(State::Backups);
        let before = fs::read(&file).unwrap();
        let copy = home.join("copy.db");
        let mut said = vec![
            migrate(&home).unwrap_err(),
            rehearse(&home, &backups).unwrap_err(),
            execute(&home, &Verb::MigrateDry { backup: None }, NOW).unwrap_err(),
            execute(&home, &Verb::Check, NOW).unwrap_err(),
        ];
        for args in [
            &["plan-show", "7"][..],
            &["project-pin", "--show"],
            &["project-pin", "4001"],
            &["poll-begin"],
            &["backup"],
            &["copy", "--to", copy.to_str().unwrap()],
        ] {
            said.push(call(&home, args).unwrap_err());
        }
        for (code, line) in &said {
            assert_eq!(*code, 78, "{line}");
            assert!(line.starts_with("unreadable the database: "), "{line}");
            says_the_way_back(line);
        }
        assert_eq!(fs::read(&file).unwrap(), before, "schema {schema}");
        assert!(!copy.exists());
        let copies = fs::read_dir(&backups).map_or(0, |found| found.count());
        assert_eq!(copies, 0, "schema {schema}");
    }
}

/// A copy a person made with `sqlite3` is not in WAL mode, and the refusal
/// comes before the open that would put it there.
#[test]
fn the_store_of_2_3_0_alpha_2_is_refused_before_its_journal_mode_is_set() {
    let home = of_alpha_2("alpha-2-delete", 36);
    conn(&home)
        .query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))
        .unwrap();
    let before = fs::read(db::path(&home)).unwrap();
    says_the_way_back(&migrate(&home).unwrap_err().1);
    assert_eq!(fs::read(db::path(&home)).unwrap(), before);
}

#[test]
fn a_copy_of_the_store_of_2_3_0_alpha_2_is_not_loaded() {
    for schema in [36, 37] {
        let from = of_alpha_2(&format!("alpha-2-load-from-{schema}"), schema);
        let into = home(&format!("alpha-2-load-{schema}"));
        let copy = db::path(&from);
        let (code, line) = call(&into, &["load", "--from", copy.to_str().unwrap()]).unwrap_err();
        assert_eq!(code, 1, "{line}");
        assert!(line.starts_with("bad-copy: "), "{line}");
        assert!(line.contains("2.3.0-alpha.2"), "{line}");
        assert_eq!(count(&into, "cycles"), 0);
    }
}

/// The step to 38 from a store at 37 with an open session and an answer: every
/// row is kept, and none says what it was opened on or when it was given.
#[test]
fn the_step_to_38_guesses_nothing_of_an_open_session() {
    let home = at("step-38", 37);
    let c = conn(&home);
    c.execute_batch(
        "INSERT OR IGNORE INTO issues (issue, kind, kind_at, checked_at) VALUES (77, 'issue', 1, 1);
         INSERT INTO planning (issue, by_account, opened_at) VALUES (77, 'alice', 5);
         INSERT INTO planning_answers (issue, turn, by_account) VALUES (77, 2, 'alice');",
    )
    .unwrap();
    drop(c);
    let before = rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(rows(&conn(&home)), before);
    let none = "planning WHERE issue = 77 AND event_id IS NULL AND epic_issue IS NULL";
    assert_eq!(count(&home, none), 1);
    assert_eq!(
        count(&home, "planning_answers WHERE at IS NULL AND issue = 77"),
        1
    );
    let made = crate::verbs_tests::home("step-38-shape");
    same_shape_as_init(&home, &conn(&made), "37");
}

/// The step to 39 from a store at 38 with an end that failed: every row is
/// kept, none says whose fault its end was, and the reader leaves it out.
#[test]
fn the_step_to_39_says_nothing_of_the_ends_of_before() {
    let home = at("step-39", 38);
    let c = conn(&home);
    c.execute_batch(
        "INSERT INTO cycle_history (issue, attempt, at, status, started_at, rc, failure_kind)
           VALUES (77, 1, 9, 'aborted', 5, 20, 'verify-failed');",
    )
    .unwrap();
    drop(c);
    let before = rows(&conn(&home));
    migrate(&home).unwrap();
    assert_eq!(rows(&conn(&home)), before);
    let lines = count(&home, "cycle_history");
    assert_eq!(
        count(
            &home,
            "cycle_history WHERE fault_class IS NULL AND retry IS NULL"
        ),
        lines
    );
    let said = crate::verbs_tests::ok(&home, &["history-show", "77"]);
    assert_eq!(said["rows"][0]["failure_kind"], "verify-failed");
    assert!(said["rows"][0].get("fault_class").is_none(), "{said}");
    let c = conn(&home);
    for bad in ["fault_class = 'tooling'", "retry = 2"] {
        let sql = format!("UPDATE cycle_history SET {bad} WHERE issue = 77");
        assert!(c.execute(&sql, []).is_err(), "{bad}");
    }
    let made = crate::verbs_tests::home("step-39-shape");
    same_shape_as_init(&home, &conn(&made), "38");
}

/// The copy put back is an ordinary 35, and so are the 36 and 37 of a store
/// that never met that alpha.
#[test]
fn an_ordinary_35_36_and_37_come_to_this_schema_as_before() {
    let made = home("ordinary-made");
    for schema in [35, 36, 37] {
        let home = at(&format!("ordinary-{schema}"), schema);
        let before = rows(&conn(&home));
        execute(&home, &Verb::Check, NOW).unwrap();
        rehearse(&home, &Home::new(home.path()).state(State::Backups)).unwrap();
        let said: serde_json::Value = serde_json::from_str(&migrate(&home).unwrap()).unwrap();
        assert_eq!((&said["from"], &said["to"]), (&schema.into(), &39.into()));
        assert_eq!(rows(&conn(&home)), before);
        assert!(columns(&conn(&home), "poll_cost").contains(&"adapter".to_string()));
        same_shape_as_init(&home, &conn(&made), &format!("schema {schema}"));
    }
}
