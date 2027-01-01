//! The contract of the --json objects of tehas, as files: each schema in
//! api/ and the samples beside it. One row of `SURFACES` is one object: its
//! schema is held to the rules of the table, its samples to the schema, and
//! the samples to what the command prints. `PINNED` names the objects whose
//! samples their own command's test holds to what it prints.
//!
//! A `check` row bends api/<surface>.sample.json one way (the first sample
//! where there is none), and the schema check must report it with its line.
//! A `bound` row gives one field the least value the schema lets through and
//! one step past it, each a value the command prints or refuses, so a bound
//! the schema states is a bound the check keeps.
//!
//! To write the samples again after a change to an object:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test json_contract

use crate::common;

use common::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Once;
use tehas_core::home::State;
use tehas_core::plugin::hosts;

/// A row that bends a sample: the jq that bends it, what the check must
/// print, and the sample it bends when not the surface's own.
struct Check {
    jq: &'static str,
    line: &'static str,
    from: Option<&'static str>,
}

/// A bound of the schema: the field, the jq of the least value it lets
/// through, the jq of one step past it, and the words the check answers.
struct Bound {
    field: &'static str,
    ok: &'static str,
    bad: &'static str,
    word: &'static str,
}

struct Surface {
    name: &'static str,
    /// The samples of the surface, the way the shell's table wrote them: one
    /// name per sample, for `api/<surface>.<name>.json`.
    /// `surface_samples` refuses an `api/` that is not this set, so a sample
    /// added beside a schema or taken out of `api/` is a change to the table
    /// and not a silent one.
    samples: &'static [&'static str],
    /// The state each sample prints and the name of its sample, in the order
    /// of the shell table: a state of the enum that no sample prints is
    /// refused, and so is a sample that prints another state than its row
    /// names for it. Empty for a surface whose schema names no state of its
    /// own: it has no enum, no rows, and nothing of its samples is a state
    /// of anything, while the command cases still hold its samples to what
    /// the command prints.
    states: &'static [(&'static str, &'static str)],
    /// The path the state of a sample is read at, in the form jq takes a
    /// path with no dot before its first field. A surface that prints its
    /// state itself gives `state`; a surface that carries the limit of
    /// another gives `limit.state`, which is at home in the owner's schema
    /// and not at the top level here.
    state_path: &'static str,
    /// The surface whose schema owns the `limit` object this one carries.
    owner: Option<&'static str>,
    /// The first sample of the table, when the surface has no
    /// api/<surface>.sample.json for the check rows to bend.
    first: Option<&'static str>,
    required: &'static str,
    checks: &'static [Check],
    bounds: &'static [Bound],
}

const fn c(jq: &'static str, line: &'static str) -> Check {
    Check {
        jq,
        line,
        from: None,
    }
}

const fn b(field: &'static str, ok: &'static str, bad: &'static str, word: &'static str) -> Bound {
    Bound {
        field,
        ok,
        bad,
        word,
    }
}

/// 200 characters, the longest reason console/core/src/limit.rs keeps, as
/// a jq string.
macro_rules! reason_200 {
    () => {
        r#""01234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789""#
    };
}

/// 201 characters.
macro_rules! reason_201 {
    () => {
        r#""012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789012345678901234567891""#
    };
}

const SURFACES: &[Surface] = &[
    // The order of issues, on the state store: issues 12 and 8 first,
    // nothing else, an expiry forty minutes on and a reason, written at the
    // moment `limit` is, and read then (`sample`) or after it expired
    // (`expired`). A store that cannot be read is no answer at all: the
    // command exits 1. A store that answers with an order this console
    // cannot read (`unreadable`), as a store of another release might, is a
    // planted answer of the store.
    Surface {
        name: "order",
        samples: &["sample", "expired", "empty", "unreadable", "starts"],
        states: &[
            ("sample", "ok"),
            ("expired", "expired"),
            ("empty", "none"),
            ("unreadable", "unreadable"),
            ("starts", "ok"),
        ],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","state"]"#,
        checks: &[
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".: state is missing",
            ),
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.state) | .zz = 1 | .only = "yes""#,
                ".only: string, not boolean",
            ),
        ],
        bounds: &[
            b("issues[0]", ".issues[0] = 1", ".issues[0] = 0", "under 1"),
            b(
                "reason",
                concat!(".reason = ", reason_200!()),
                concat!(".reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    // The limit of the `limit` samples is one cycle at a time, no planning,
    // an expiry forty minutes ahead and a reason. `expired` is the same file
    // read later, so a `--until` in the past is never given: console flags
    // refuses one with 64, at the moment it is set at. The state each sample
    // above prints is one of the four states of the enum, one printed by one
    // sample: a state of the enum that no sample prints is refused, so a row
    // cannot be dropped and the schema cannot name a state the command never
    // answers with.
    Surface {
        name: "limit",
        samples: &["sample", "expired", "empty", "unreadable"],
        states: &[
            ("sample", "ok"),
            ("expired", "expired"),
            ("empty", "none"),
            ("unreadable", "unreadable"),
        ],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","state"]"#,
        checks: &[
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".: state is missing",
            ),
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.state) | .zz = 1 | .cycles = "1""#,
                ".cycles: string, not integer",
            ),
        ],
        // console/core/src/limit.rs reads a second of 60 and refuses 61.
        bounds: &[
            b("cycles", ".cycles = 0", ".cycles = -1", "under 0"),
            b(
                "until",
                r#".until = "2026-10-17T15:00:60Z""#,
                r#".until = "2026-10-17T15:00:61Z""#,
                "does not match",
            ),
            b(
                "reason",
                concat!(".reason = ", reason_200!()),
                concat!(".reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    // The drain takes no limit of its own: it carries the limit object of
    // `limit`, whose enum it must be, and prints its state at `limit.state`.
    Surface {
        name: "drain",
        samples: &["sample", "running"],
        states: &[("sample", "ok"), ("running", "ok")],
        state_path: "limit.state",
        owner: Some("limit"),
        first: None,
        required: r#"["api","drained","running","limit"]"#,
        checks: &[
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".: drained is missing",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".running: string, not array",
            ),
            c(
                r#"del(.drained) | .zz = 1 | .running = "1" | del(.limit.state)"#,
                ".limit: state is missing",
            ),
        ],
        bounds: &[
            b(
                "drained",
                ".drained = false",
                r#".drained = "true""#,
                "string, not boolean",
            ),
            b(
                "running",
                ".running = [0]",
                ".running = [1.5]",
                "number, not integer",
            ),
            b(
                "limit.cycles",
                ".limit.cycles = 0",
                ".limit.cycles = -1",
                "-1 is under 0",
            ),
            b(
                "limit.plan",
                ".limit.plan = true",
                r#".limit.plan = "on""#,
                "string, not boolean",
            ),
            b(
                "limit.until",
                r#".limit.until = "2026-10-17T15:00:60Z""#,
                r#".limit.until = "2026-10-17T15:00:61Z""#,
                r#""2026-10-17T15:00:61Z" does not match"#,
            ),
            b(
                "limit.reason",
                concat!(".limit.reason = ", reason_200!()),
                concat!(".limit.reason = ", reason_201!()),
                "longer than 200",
            ),
        ],
    },
    // One object for `tehas freeze` and `tehas thaw`, with no state: the
    // four samples are the four readings of the three files of the cycle a
    // person reaches, and are still held to what the two commands print.
    Surface {
        name: "freeze",
        samples: &["idle", "asked", "frozen", "thaw"],
        states: &[],
        state_path: "state",
        owner: None,
        first: Some("idle"),
        required: r#"["api","issue","running","asked","frozen"]"#,
        checks: &[
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".: asked is missing",
            ),
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.asked) | .zz = 1 | .running = "yes""#,
                ".running: string, not boolean",
            ),
        ],
        // 1 is the least issue console/ops/src/stop.rs reads.
        bounds: &[b("issue", ".issue = 1", ".issue = 0", "under 1")],
    },
    // runs[0] of the sample is a cycle's end, runs[3] a planning turn's.
    // The listing `tehas history --json` prints: the ends of cycles and of
    // planning turns, oldest first, and the cursor to keep. The two samples
    // are the two readings of the store: three ends on it, and nothing. The
    // surface prints no state of its own.
    Surface {
        name: "history",
        samples: &["sample", "empty"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","runs","next"]"#,
        checks: &[
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".: next is missing",
            ),
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.next) | .zz = 1 | .runs = "1""#,
                ".runs: string, not array",
            ),
            c(
                "del(.next) | del(.runs[3].outcome)",
                ".runs[3]: outcome is missing",
            ),
            c(
                "del(.next) | .runs[3].zz = 1",
                ".runs[3].zz: not in the schema",
            ),
            c(
                "del(.next) | .runs[0].progress = {}",
                ".runs[0].progress: fewer than 1 properties",
            ),
            c(
                r#"del(.next) | .runs[3].kind = "cycle""#,
                r#".runs[3].kind: "cycle" is not one of ["work","plan"]"#,
            ),
        ],
        // The widest cursor console/src/history.rs prints and one it refuses
        // for --after; a heartbeat's step and round, which
        // console/store/src/live.rs keeps from 1 to 1000; a run of parks
        // counted from 1; an empty park reason, which the store keeps as none
        // (console/store/src/cycle.rs).
        bounds: &[
            b(
                "runs[0].issue",
                ".runs[0].issue = 1",
                ".runs[0].issue = 0",
                "under 1",
            ),
            b(
                "runs[0].status",
                ".runs[0].status = 255",
                ".runs[0].status = 256",
                "over 255",
            ),
            b(
                "runs[0].cursor",
                r#".runs[0].cursor = "9999999999-999999999-999999999999999""#,
                r#".runs[0].cursor = "12345678901-12-1""#,
                "does not match",
            ),
            b(
                "runs[0].progress.stepNumber",
                ".runs[0].progress.stepNumber = 1000",
                ".runs[0].progress.stepNumber = 1001",
                "over 1000",
            ),
            b(
                "runs[0].repeat",
                ".runs[0].repeat = 1",
                ".runs[0].repeat = 0",
                "under 1",
            ),
            b(
                "runs[3].progress.round",
                ".runs[3].progress.round = 1",
                ".runs[3].progress.round = 0",
                "under 1",
            ),
            b(
                "runs[3].parkReason",
                r#".runs[3].parkReason = "merge""#,
                r#".runs[3].parkReason = """#,
                "shorter than 1",
            ),
            b(
                "runs[3].filed[0]",
                ".runs[3].filed = []",
                ".runs[3].filed = [1]",
                "integer, not string",
            ),
        ],
    },
    // `full` is printed only with --full, so its rows bend the full sample.
    // The answer of `tehas disk --json` and `tehas disk --full --json`: how
    // full this host is, and with the flag what fills it. The surface
    // prints no state of its own; `time` is the clock of the run that made
    // the answer, which no name in the environment bounds, so the command
    // cases compare it with the run's own moment taken out of both sides.
    Surface {
        name: "disk",
        samples: &["sample", "full"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","time","filesystems"]"#,
        checks: &[
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".: time is missing",
            ),
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.time) | .zz = 1 | .filesystems = "1""#,
                ".filesystems: string, not array",
            ),
            Check {
                jq: r#"del(.full) | .zz = 1 | .full = "1""#,
                line: ".zz: not in the schema",
                from: Some("full"),
            },
            Check {
                jq: r#"del(.full) | .zz = 1 | .full = "1""#,
                line: ".full: string, not object",
                from: Some("full"),
            },
        ],
        // console/ops/src/disk.rs: stopped_containers counts from 0, a cut is
        // one of the walk's words, bytes is a count or null, docker_df keeps
        // 12 lines, COMMAND_MAX is 200 and file_systems lists paths as text.
        bounds: &[
            b(
                "full.stoppedContainers",
                ".full.stoppedContainers = 0",
                ".full.stoppedContainers = -1",
                "under 0",
            ),
            b(
                "full.places[0].cut",
                r#".full.places[0].cut = "time""#,
                r#".full.places[0].cut = "forever""#,
                "is not one of",
            ),
            b(
                "full.places[0].bytes",
                ".full.places[0].bytes = 0",
                r#".full.places[0].bytes = "many""#,
                "string, not integer or null",
            ),
            b(
                "full.docker.lines",
                r#".full.docker.lines = ["a"]"#,
                r#".full.docker.lines = ["a"] + [range(12) | "b"]"#,
                "more than 12 items",
            ),
            b(
                "full.containers[0].image",
                r#".full.containers[0].image = "a""#,
                r#".full.containers[0].image = "a" * 201"#,
                "longer than 200",
            ),
            b(
                "filesystems[0].paths[0]",
                r#".filesystems[0].paths = ["/home/boss/tehas"]"#,
                ".filesystems[0].paths = [1]",
                "integer, not string",
            ),
        ],
    },
    // The answer of `tehas start <issue> --json` and of `--clear --json`:
    // the approval recorded, the one taken back, and none to take back. The
    // surface has no state.
    Surface {
        name: "start",
        samples: &["sample", "cleared", "none"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","issue","approval","cleared"]"#,
        checks: &[
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".: cleared is missing",
            ),
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.cleared) | .zz = 1 | .issue = "12""#,
                ".issue: string, not integer",
            ),
            c(".approval.zz = 1", ".approval.zz: not in the schema"),
        ],
        bounds: &[
            b("issue", ".issue = 1", ".issue = 0", "under 1"),
            b(
                "approval.bodySha256",
                r#".approval.bodySha256 = ("a" * 64)"#,
                r#".approval.bodySha256 = ("A" * 64)"#,
                "does not match",
            ),
        ],
    },
    // The answer of `tehas state check --json`: the store's own answer to
    // its check, of a new store. A store that fails its check prints no
    // object, so there is one sample.
    Surface {
        name: "state-check",
        samples: &["sample"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","verb","ok","schema","integrity","rows"]"#,
        checks: &[
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".: rows is missing",
            ),
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.rows) | .zz = 1 | .schema = "17""#,
                ".schema: string, not integer",
            ),
        ],
        bounds: &[
            b("schema", ".schema = 1", ".schema = 0", "under 1"),
            b(
                "rows",
                r#".rows = {"cycles": 0}"#,
                ".rows = {}",
                "fewer than 1 properties",
            ),
        ],
    },
    // The answer of `tehas export --json`: the runs of the history samples,
    // copied, and none after the cursor of a store with no end.
    Surface {
        name: "export",
        samples: &["sample", "empty"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","version","runs","next","to"]"#,
        checks: &[
            c(r#"del(.to) | .zz = 1 | .version = 2"#, ".: to is missing"),
            c(
                r#"del(.to) | .zz = 1 | .version = 2"#,
                ".zz: not in the schema",
            ),
            c(r#"del(.to) | .zz = 1 | .version = 2"#, ".version: 2, not 1"),
        ],
        bounds: &[b("to", r#".to = "/a""#, r#".to = "a""#, "does not match")],
    },
    // The tail of one issue's console file, read from the live tree by the
    // rule of src/snapshot.rs.
    // The two samples are the two readings of running.json: `sample` is a
    // cycle of issue 7 running now, `ended` the last one, of issue 9, which
    // has ended. `after` reads issue 7 on from after its first line, as a
    // program that kept an earlier answer's `next` does. A file that is not
    // there is no answer at all: the command exits 1, so no sample prints
    // it. The surface prints no state of its own.
    Surface {
        name: "console",
        samples: &["sample", "ended", "after"],
        states: &[],
        state_path: "state",
        owner: None,
        first: None,
        required: r#"["api","ended","issue","lines","name","next"]"#,
        checks: &[
            c(
                r#"del(.lines) | .zz = 1 | .name = 5"#,
                ".: lines is missing",
            ),
            c(
                r#"del(.lines) | .zz = 1 | .name = 5"#,
                ".zz: not in the schema",
            ),
            c(
                r#"del(.lines) | .zz = 1 | .name = 5"#,
                ".name: integer, not string",
            ),
        ],
        bounds: &[
            b(
                "issue",
                r#".issue = "1""#,
                r#".issue = "0""#,
                "does not match",
            ),
            b(
                "issue",
                r#".issue = "1""#,
                r#".issue = "07""#,
                "does not match",
            ),
            b(
                "name",
                r#".name = "a""#,
                r#".name = "a/b""#,
                "does not match",
            ),
            b(
                "lines[0]",
                r#".lines[0] = "a""#,
                r#".lines[0] = """#,
                "shorter than 1",
            ),
            b(
                "next",
                r#".next = "a:0:0""#,
                r#".next = "a:0:01""#,
                "does not match",
            ),
            b(
                "next",
                r#".next = "a:999999999:0""#,
                r#".next = "a:1000000000:0""#,
                "does not match",
            ),
            b(
                "next",
                r#".next = "a:1:0""#,
                r#".next = "a:0""#,
                "does not match",
            ),
        ],
    },
];

/// The objects whose samples their own command's test holds to what it
/// prints, and that test. `open` is a file the docs server serves, whose
/// schema is left open; `own` an object whose own test walks its fields.
const PINNED: &[(&str, &str, &str)] = &[
    ("status", "console/tests/it/status_contract.rs", "own"),
    ("refresh", "console/dispatch/tests/dispatch_refresh.rs", ""),
    ("analytics-copy", "console/analytics/tests/command.rs", ""),
    ("state-copy", "console/tests/it/state.rs", ""),
    ("state-load", "console/tests/it/state.rs", ""),
    ("disk-cycles", "console/tests/it/disk.rs", "own"),
    ("host-messages", "console/tests/it/host_message.rs", ""),
    ("wake", "console/src/wake.rs", ""),
    ("blockers", "console/src/blockers.rs", ""),
    ("preview", "console/src/preview/list.rs", ""),
    ("epics", "console/src/epics.rs", ""),
    (
        "settings-rules",
        "console/tests/it/settings_rules.rs",
        "own",
    ),
    ("host-bridge", "console/tests/it/host_bridge.rs", "open"),
    ("answer", "console/tests/it/answer.rs", ""),
    ("question", "console/tests/it/answer.rs", ""),
    ("questions", "console/tests/it/answer.rs", ""),
    ("plugin-ctx", "console/tests/it/json_contract.rs", ""),
    ("plugin-test", "console/ops/src/plugin/test.rs", ""),
    ("plugin-check", "console/ops/src/plugin/check.rs", ""),
];

/// Held by Rust tests of their own: console/tests/it/api.rs holds
/// api.schema.json; console/core/src/plugin/, console/plugin-manifest/src/,
/// console/ops/src/plugin.rs and
/// console/tests/it/events_contract.rs the plugins, the adapter's route table
/// and persisted operations and the events, console/core/src/plugin/schema.rs the messages of a
/// plugin's view, and the last the work order id every surface names;
/// console/tests/it/remote_contract.rs the runner commands' objects;
/// console/tests/it/read_contract.rs those of the read interface and its
/// commands;
/// console/core/src/plugin/vetted.rs the vetted list and its signers, and
/// the law `the_named_hosts_file_fits_its_schema` of this file the hosts
/// the release names for plugin distribution and their file, and
/// `the_industry_that_a_release_needs_fits_its_schema` api/requires.json.
const ELSEWHERE: &[&str] = &[
    "api",
    "work-order",
    "adapter-operations",
    "adapter-routes",
    "plugin",
    "plugin-manifest",
    "plugin-review",
    "plugin-skills",
    "plugin-view-answer",
    "plugin-view-context",
    "plugin-view-end",
    "plugin-view-error",
    "plugin-view-event",
    "plugin-view-output",
    "plugin-view-press",
    "plugin-view-ready",
    "plugin-view-request",
    "plugin-view-response",
    "plugin-view-subscribe",
    "plugin-views",
    "event",
    "gate-answer",
    "read-cert-make",
    "read-cert-show",
    "read-cert-switch",
    "read-decisions",
    "read-endings",
    "read-events",
    "read-issues",
    "read-key-list",
    "read-key-make",
    "read-key-remove",
    "read-log",
    "read-problem",
    "read-run",
    "read-runs",
    "read-status",
    "read-stop",
    "remote-attempt",
    "remote-check-in",
    "remote-hold",
    "remote-offers",
    "remote-result",
    "remote-state",
    "remote-token",
    "vetted-list",
    "plugins-signers",
    "plugins-hosts",
    "requires",
];

/// The keywords test/schema.jq knows.
const KEYWORDS: &[&str] = &[
    "$schema",
    "$id",
    "title",
    "description",
    "type",
    "const",
    "enum",
    "required",
    "additionalProperties",
    "properties",
    "items",
    "minimum",
    "maximum",
    "minLength",
    "maxLength",
    "pattern",
    "maxItems",
    "minProperties",
    "format",
    "allOf",
    "if",
    "then",
];

fn api(name: &str) -> PathBuf {
    root().join("api").join(name)
}

fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn schema_text(surface: &str) -> String {
    read(&api(&format!("{surface}.schema.json")))
}

fn sample_text(surface: &str, name: &str) -> String {
    read(&api(&format!("{surface}.{name}.json")))
}

/// The row of the table that names one surface.
fn surface_row(name: &str) -> &'static Surface {
    SURFACES
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("no surface {name} in the table"))
}

/// The samples of a surface: api/<surface>.*.json, without the schema, in
/// the order of their names, read from api/ as `pinned_samples` reads the
/// samples of a pinned surface. The table's `samples` row is the pin: a
/// sample added beside a schema, or one taken out of api/, is refused here
/// as well as by the cases that read the list.
#[track_caller]
fn surface_samples(s: &Surface) -> Vec<String> {
    let surface = s.name;
    let mut out: Vec<String> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|f| {
            f.starts_with(&format!("{surface}."))
                && f.ends_with(".json")
                && *f != format!("{surface}.schema.json")
        })
        .map(|f| f[surface.len() + 1..f.len() - ".json".len()].to_string())
        .collect();
    out.sort();
    let mut want: Vec<String> = s.samples.iter().map(|n| n.to_string()).collect();
    want.sort();
    assert_eq!(want, out, "api/ holds another set of samples of {surface}");
    out
}

/// The sample a row bends: api/<surface>.sample.json, or the first sample.
fn bent_sample(s: &Surface, from: Option<&str>) -> String {
    let name = match from.or_else(|| {
        if api(&format!("{}.sample.json", s.name)).is_file() {
            Some("sample")
        } else {
            s.first
        }
    }) {
        Some(n) => n,
        None => panic!("{} names no first sample and holds no sample.json", s.name),
    };
    sample_text(s.name, name)
}

/// jq -c `filter` of `input`; a panic when jq refuses it.
#[track_caller]
fn bend(filter: &str, input: &str) -> String {
    jq_checked(&["-c", filter], input)
}

/// The string field `key` of the JSON `text`, "" when there is none.
fn text_of(text: &str, key: &str) -> String {
    let doc: serde_json::Value = serde_json::from_str(text).unwrap();
    doc[key].as_str().unwrap_or("").to_string()
}

/// Every field the schema names, as a dotted path: `limit.cycles`. A field
/// whose value is an array is walked through its `items`.
fn schema_paths(schema: &str) -> BTreeSet<String> {
    let doc: serde_json::Value = serde_json::from_str(schema).unwrap();
    let mut out = BTreeSet::new();
    let mut todo = vec![(String::new(), &doc)];
    while let Some((prefix, s)) = todo.pop() {
        for (k, v) in s["properties"].as_object().into_iter().flatten() {
            let path = format!("{prefix}{k}");
            out.insert(path.clone());
            let inner = if v.get("items").is_some_and(|i| !i.is_null()) {
                &v["items"]
            } else {
                v
            };
            todo.push((format!("{path}."), inner));
        }
    }
    out
}

/// The fields a value holds, as the same dotted paths: the elements of an
/// array give their fields once, as a schema names them.
fn held_paths(text: &str) -> BTreeSet<String> {
    let doc: serde_json::Value =
        serde_json::from_str(text).unwrap_or_else(|e| panic!("no object ({e}): {text}"));
    let mut out = BTreeSet::new();
    let mut todo = vec![(String::new(), &doc)];
    while let Some((path, v)) = todo.pop() {
        if !path.is_empty() {
            out.insert(path.clone());
        }
        if let Some(m) = v.as_object() {
            for (k, x) in m {
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                todo.push((p, x));
            }
        } else if let Some(a) = v.as_array() {
            todo.extend(a.iter().map(|x| (path.clone(), x)));
        }
    }
    out
}

/// The keys of every object of the schema that holds a field of its own and
/// that test/schema.jq does not know.
fn unknown_keywords(schema: &str) -> Vec<String> {
    let doc: serde_json::Value = serde_json::from_str(schema).unwrap();
    let mut out = vec![];
    let mut todo = vec![&doc];
    while let Some(v) = todo.pop() {
        if let Some(m) = v.as_object() {
            if ["properties", "const", "enum", "type"]
                .iter()
                .any(|k| m.contains_key(*k))
            {
                out.extend(
                    m.keys()
                        .filter(|k| !KEYWORDS.contains(&k.as_str()))
                        .cloned(),
                );
            }
            todo.extend(m.values());
        } else if let Some(a) = v.as_array() {
            todo.extend(a);
        }
    }
    out
}

/// The paths of `want` that `have` lacks, one per line.
fn lacking(want: &BTreeSet<String>, have: &BTreeSet<String>) -> String {
    want.difference(have)
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

/// The paths of the manual's table rows that `text` lacks.
fn unnamed(paths: &BTreeSet<String>, manual: &str) -> String {
    paths
        .iter()
        .filter(|p| !manual.contains(&format!("| `{p}` |")))
        .cloned()
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn each_surface_schema_is_2020_12_closed_and_names_its_tests() {
    for s in SURFACES {
        let schema = schema_text(s.name);
        let doc: serde_json::Value = serde_json::from_str(&schema).unwrap();
        let table: serde_json::Value = serde_json::from_str(s.required).unwrap();
        assert_eq!(doc["required"], table, "the required of {}", s.name);
        assert_eq!(
            doc["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{}",
            s.name
        );
        assert_eq!(
            doc["$id"],
            format!(
                "https://github.com/tehas-app/tehas-factory/api/{}.schema.json",
                s.name
            ),
        );
        assert_eq!(doc["additionalProperties"], false, "{}", s.name);
        assert_eq!(
            unknown_keywords(&schema),
            Vec::<String>::new(),
            "{}",
            s.name
        );
        let description = text_of(&schema, "description");
        has(&description, "console/tests/it/json_contract.rs");
    }
}

#[test]
fn each_sample_of_a_surface_fits_its_schema() {
    for s in SURFACES {
        for name in surface_samples(s) {
            let errors = schema_errors(s.name, &sample_text(s.name, &name));
            assert_eq!(errors, "", "api/{}.{name}.json", s.name);
        }
    }
}

/// A field of `required` may be left out of no reading, so each sample is
/// asked on its own.
#[test]
fn each_sample_of_a_surface_holds_every_field_its_schema_requires() {
    let mut missing = vec![];
    for s in SURFACES {
        let doc: serde_json::Value = serde_json::from_str(&schema_text(s.name)).unwrap();
        for name in surface_samples(s) {
            let held = held_paths(&sample_text(s.name, &name));
            for path in doc["required"].as_array().unwrap() {
                let path = path.as_str().unwrap();
                assert!(
                    !path.is_empty(),
                    "the required of {} names an empty field",
                    s.name
                );
                if !held.contains(path) {
                    missing.push(format!("{}.{name}:{path}", s.name));
                }
            }
        }
    }
    assert_eq!(missing, Vec::<String>::new());
}

/// No drain holds an `until`, since its limit lasts until it is cleared
/// (host/docs/api.md).
#[test]
fn the_samples_of_a_surface_between_them_hold_every_field_of_its_schema() {
    for s in SURFACES {
        let paths = schema_paths(&schema_text(s.name));
        assert!(!paths.is_empty(), "the schema of {} names no field", s.name);
        let held: BTreeSet<String> = surface_samples(s)
            .iter()
            .flat_map(|n| held_paths(&sample_text(s.name, n)))
            .collect();
        assert!(!held.is_empty(), "no sample of {} holds a field", s.name);
        // The work order of a building feature that nothing fills yet
        // (work-orders): no sample can hold it until a release fills it.
        let wanted: BTreeSet<String> = paths
            .into_iter()
            .filter(|p| p != "limit.until" && p != "runs.workOrder")
            .collect();
        assert_eq!(lacking(&wanted, &held), "", "{}", s.name);
    }
}

#[test]
fn the_manual_names_every_field_of_each_surface_schema() {
    let manual = read(&root().join("host/docs/api.md"));
    for s in SURFACES {
        let paths = schema_paths(&schema_text(s.name));
        assert_eq!(unnamed(&paths, &manual), "", "{}", s.name);
    }
}

/// The three files of the cycle are the whole of what freeze and thaw read.
#[test]
fn the_manual_says_where_the_fields_of_freeze_are_read_from() {
    has(
        &read(&root().join("host/docs/api.md")),
        "The three files of the cycle named under",
    );
}

#[test]
fn the_check_finds_a_field_missing_one_of_the_wrong_type_and_one_it_does_not_know() {
    for s in SURFACES {
        for row in s.checks {
            let bent = bend(row.jq, &bent_sample(s, row.from));
            has(&schema_errors(s.name, &bent), row.line);
        }
    }
}

/// api/ has no $ref, so a surface that carries the limit restates it: the
/// whole of it, less the `api` its owner prints at the top level
/// (console/ops/src/holds.rs, drain_report).
#[test]
fn the_limit_a_surface_carries_is_the_schema_of_its_owner_less_api() {
    let mut seen = 0;
    for s in SURFACES {
        let Some(owner) = s.owner else { continue };
        seen += 1;
        let mut doc: serde_json::Value = serde_json::from_str(&schema_text(s.name)).unwrap();
        let mut own: serde_json::Value = serde_json::from_str(&schema_text(owner)).unwrap();
        let carried = doc["properties"]["limit"]["properties"]
            .as_object_mut()
            .unwrap();
        carried.remove("api");
        let owned = own["properties"].as_object_mut().unwrap();
        owned.remove("api");
        assert_eq!(carried, owned, "the limit of {}", s.name);
        assert_eq!(
            doc["properties"]["limit"]["required"],
            serde_json::json!(["state"]),
            "{}",
            s.name
        );
    }
    assert_eq!(seen, 1);
}

/// The check reports a bound at the path it walked, with the element of
/// each array it went through: the drain's `running` at `.running[0]`.
#[test]
fn the_check_keeps_the_bounds_of_each_surface_schema() {
    for s in SURFACES {
        for row in s.bounds {
            let from = row.field.starts_with("full.").then_some("full");
            let sample = bent_sample(s, from);
            let at = match row.field {
                "running" => "running[0]",
                f => f,
            };
            assert_eq!(
                schema_errors(s.name, &bend(&format!(". | {}", row.ok), &sample)),
                "",
                "{} at the bound of {}",
                s.name,
                row.field
            );
            let lines = schema_errors(s.name, &bend(&format!(". | {}", row.bad), &sample));
            has(&lines, &format!(".{at}:"));
            has(&lines, row.word);
        }
    }
}

#[test]
fn every_schema_in_api_is_a_surface_of_the_table_or_pinned_by_its_own_test() {
    let known: BTreeSet<&str> = SURFACES
        .iter()
        .map(|s| s.name)
        .chain(PINNED.iter().map(|p| p.0))
        .chain(ELSEWHERE.iter().copied())
        .collect();
    let mut stray = vec![];
    for e in fs::read_dir(root().join("api")).unwrap() {
        let file = e.unwrap().file_name().to_string_lossy().into_owned();
        let Some(name) = file.strip_suffix(".schema.json") else {
            continue;
        };
        if !name.starts_with("event-") && !known.contains(name) {
            stray.push(format!("api/{file} is held by no test"));
        }
    }
    assert_eq!(stray, Vec::<String>::new());
}

/// The samples of a pinned surface: api/<surface>.*.json and
/// api/<surface>.json, without the schema.
fn pinned_samples(surface: &str) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let f = p.file_name().unwrap().to_string_lossy();
            f.starts_with(&format!("{surface}."))
                && f.ends_with(".json")
                && f != format!("{surface}.schema.json")
        })
        .collect();
    out.sort();
    out
}

#[test]
fn each_pinned_schema_is_2020_12_names_its_test_and_its_test_reads_it() {
    for (surface, owner, how) in PINNED {
        let schema = schema_text(surface);
        let doc: serde_json::Value = serde_json::from_str(&schema).unwrap();
        assert_eq!(
            doc["$schema"], "https://json-schema.org/draft/2020-12/schema",
            "{surface}"
        );
        assert_eq!(
            doc["$id"],
            format!("https://github.com/tehas-app/tehas-factory/api/{surface}.schema.json"),
        );
        has(&text_of(&schema, "description"), owner);
        has(&read(&root().join(owner)), &format!("api/{surface}."));
        if *how != "open" {
            assert_eq!(doc["additionalProperties"], false, "{surface}");
        }
    }
}

#[test]
fn the_samples_of_each_pinned_schema_fit_it() {
    for (surface, _, _) in PINNED {
        let samples = pinned_samples(surface);
        assert!(!samples.is_empty(), "api/ holds no sample of {surface}");
        for file in samples {
            let errors = schema_errors(surface, &read(&file));
            assert_eq!(errors, "", "{}", file.display());
        }
    }
}

/// The shipped file of the hosts the release names is held to the schema
/// that describes it: the schema is no picture, it keeps that file beside
/// the reader's own laws (tehas-app/tehas-factory#5087).
#[test]
fn the_named_hosts_file_fits_its_schema() {
    assert_eq!(
        schema_errors("plugins-hosts", &read(&api("plugins-hosts"))),
        "",
        "the shipped hosts file does not fit its schema"
    );
}

/// The shipped file fits, and what its reader refuses (the tests of
/// console/xtask/src/requires.rs) the schema refuses too.
#[test]
fn the_industry_that_a_release_needs_fits_its_schema() {
    assert_eq!(schema_errors("requires", &read(&api("requires.json"))), "");
    let named = |tag: &str| format!(r#"{{"api": 1, "industry": "{tag}"}}"#);
    for good in ["v2.4.0", "v2.4.10", "v2.4.0-alpha.10", "v2.4.0-rc.1"] {
        assert_eq!(schema_errors("requires", &named(good)), "", "{good}");
    }
    for bad in [
        r#"{"industry": "v2.4.0"}"#.to_string(),
        r#"{"api": 1}"#.to_string(),
        r#"{"api": 2, "industry": "v2.4.0"}"#.to_string(),
        r#"{"api": 1, "industry": "v2.4.0", "x": 1}"#.to_string(),
        named(""),
        named("2.4.0"),
        named("v2.4"),
        named("v2.04.0"),
        named("v2.4.0-alpha.01"),
        named("v2.4.0-dev.1"),
    ] {
        assert_ne!(schema_errors("requires", &bad), "", "{bad}");
    }
}

/// The reader of the hosts file and the schema of that file hold one
/// shape: a path part of any character the schema's path keeps (letters,
/// digits, dot, dash, slash, underline, tilde and braces) parses and
/// fits, a part of a character outside that set is refused by both, and
/// the last label of a row host and of a file host begins with a letter
/// in both, so an address of numbers names no host while 163.com stands
/// (tehas-app/tehas-factory#5087).
#[test]
fn the_reader_and_the_schema_hold_the_named_hosts_to_one_shape() {
    let row = |host: &str, file: &str| {
        format!(r#"{{"api":1,"git":[{{"host":"{host}","file":"{file}"}}]}}"#)
    };
    let file_of = |authority: &str, part: &str| {
        format!("https://{authority}/{part}/{{owner}}/{{repo}}/{{commit}}/{{file}}")
    };
    for c in ['.', '_', '~', '-', '/', 'a', '7'] {
        let json = row("github.com", &file_of("raw.example", &format!("x{c}y")));
        assert!(
            hosts::parse(json.as_bytes()).is_ok(),
            "the reader refused {c:?}"
        );
        assert_eq!(
            schema_errors("plugins-hosts", &json),
            "",
            "the schema refused {c:?}"
        );
    }
    for c in ['%', '@', ':', '!', '*', ' ', '?', '#', '+', '='] {
        let json = row("github.com", &file_of("raw.example", &format!("x{c}y")));
        assert!(
            hosts::parse(json.as_bytes()).is_err(),
            "the reader took {c:?}"
        );
        assert!(
            !schema_errors("plugins-hosts", &json).is_empty(),
            "the schema took {c:?}"
        );
    }
    for bad_host in ["127.0.0.1", "0x7f.0.0.1", "github.0x7f"] {
        let json = row(bad_host, &file_of("raw.example", "x"));
        assert!(
            hosts::parse(json.as_bytes()).is_err(),
            "the reader took the host {bad_host}"
        );
        assert!(
            !schema_errors("plugins-hosts", &json).is_empty(),
            "the schema took the host {bad_host}"
        );
        let json = row("github.com", &file_of(bad_host, "x"));
        assert!(
            hosts::parse(json.as_bytes()).is_err(),
            "the reader took the file host {bad_host}"
        );
        assert!(
            !schema_errors("plugins-hosts", &json).is_empty(),
            "the schema took the file host {bad_host}"
        );
    }
    let json = row("163.com", &file_of("163.com", "x"));
    assert!(
        hosts::parse(json.as_bytes()).is_ok(),
        "the reader refused 163.com"
    );
    assert_eq!(
        schema_errors("plugins-hosts", &json),
        "",
        "the schema refused 163.com"
    );
}

/// The conditional required of the preview schema: of the ok state the
/// four keys of the list are required, and the check finds their lack.
#[test]
fn the_check_finds_the_list_missing_of_the_ok_preview_state() {
    let mut doc: serde_json::Value =
        serde_json::from_str(&read(&api("preview.sample.json"))).unwrap();
    doc.as_object_mut().unwrap().remove("previews");
    assert_eq!(
        schema_errors("preview", &serde_json::to_string(&doc).unwrap()),
        ".: previews is missing",
        "the if/then that requires the list of the ok state"
    );
}

/// A pinned object whose own test walks its fields, or a file left open, is
/// not walked here.
#[test]
fn the_samples_of_each_pinned_schema_between_them_hold_every_field_and_the_manual_names_it() {
    let mut manual = String::new();
    let mut pages: Vec<PathBuf> = fs::read_dir(root().join("host/docs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    pages.sort();
    for p in pages {
        manual.push_str(&read(&p));
    }
    for (surface, _, how) in PINNED {
        if !how.is_empty() {
            continue;
        }
        let paths = schema_paths(&schema_text(surface));
        let held: BTreeSet<String> = pinned_samples(surface)
            .iter()
            .flat_map(|f| held_paths(&read(f)))
            .collect();
        assert_eq!(lacking(&paths, &held), "", "{surface}");
        assert_eq!(unnamed(&paths, &manual), "", "{surface}");
    }
}

/// The ctx of a plugin's run: a hook's sample, api/plugin-ctx.hook.json,
/// names a work order and an issue with its ids, and fits; a work order of
/// another UUID version, an upper case one, an empty stable id, one past
/// 256 characters, an id that is null and a member the schema does not
/// name are each refused.
#[test]
fn a_ctx_with_a_work_order_and_an_item_fits_and_a_v4_work_order_does_not() {
    let hook: serde_json::Value =
        serde_json::from_str(&read(&api("plugin-ctx.hook.json"))).unwrap();
    assert_eq!(hook["trigger"], "hook");
    assert!(hook["workOrder"].is_string() && hook["item"]["stableId"].is_string());
    assert_eq!(schema_errors("plugin-ctx", &hook.to_string()), "");
    let bent = |path: &[&str], v: serde_json::Value| {
        let mut doc = hook.clone();
        let (last, front) = path.split_last().unwrap();
        let mut at = &mut doc;
        for p in front {
            at = &mut at[*p];
        }
        at[*last] = v;
        schema_errors("plugin-ctx", &doc.to_string())
    };
    let v4 = "018f3e2c-7a41-4d2a-9b6f-3c1d2e4f5a6b";
    has(&bent(&["workOrder"], json!(v4)), "workOrder");
    let upper = "018F3E2C-7A41-7D2A-9B6F-3C1D2E4F5A6B";
    has(&bent(&["workOrder"], json!(upper)), "workOrder");
    has(&bent(&["item", "stableId"], json!("")), "shorter than 1");
    let long = "a".repeat(257);
    has(&bent(&["item", "stableId"], json!(long)), "longer than 256");
    has(&bent(&["item", "url"], json!(null)), "null, not string");
    has(&bent(&["item", "page"], json!("x")), "page");
    has(&bent(&["ticket"], json!(1)), "ticket");
    let at_the_edge = "a".repeat(256);
    assert_eq!(bent(&["item", "parentStableId"], json!(at_the_edge)), "");
    let unknown = bent(&["trigger"], json!("tide"));
    assert_eq!(
        unknown, "",
        "a trigger word a later release adds still fits"
    );
}

#[test]
fn the_ctx_schema_refuses_the_links_and_due_times_its_reader_refuses() {
    let errors = |sample: &str, at: &[&str], v: &str| {
        let mut doc: serde_json::Value =
            serde_json::from_str(&read(&api(&format!("plugin-ctx.{sample}.json")))).unwrap();
        doc[at[0]][at[1]] = json!(v);
        schema_errors("plugin-ctx", &doc.to_string())
    };
    for good in [
        "https://example.test/a?b=c#d",
        "https://example.test",
        "https://example.test/a@b",
    ] {
        assert_eq!(errors("hook", &["item", "url"], good), "", "{good}");
    }
    for bad in [
        "https://user@example.test/",
        "https://user:pass@example.test/",
        "https://example.test/a b",
        "https://example.test/a\u{7}",
        "https://example.test/a\u{85}",
        "https://",
        "https:///path",
        "http://example.test/",
    ] {
        has(&errors("hook", &["item", "url"], bad), "item.url");
    }
    assert_eq!(
        errors("clock", &["clock", "due"], "2026-12-07T05:00:00Z"),
        ""
    );
    for bad in [
        "2026-12-07T05:00:00+00:00",
        "2026-12-07T05:00:00.5Z",
        "2026-12-07T05:00Z",
        "2026-12-07 05:00:00Z",
    ] {
        has(&errors("clock", &["clock", "due"], bad), "clock.due");
    }
}

/// The work order nothing fills yet fits a work line of history and of an
/// export, and an id of another version or case does not.
#[test]
fn a_work_order_fits_a_run_and_one_of_another_shape_does_not() {
    for surface in ["history", "export"] {
        let set = |id: &str| {
            bend(
                &format!(".runs[0].workOrder = \"{id}\""),
                &sample_text(surface, "sample"),
            )
        };
        let good = set("018f3e2c-7a41-7d2a-9b6f-3c1d2e4f5a6b");
        assert_eq!(schema_errors(surface, &good), "", "{surface}");
        for wrong in [
            "018f3e2c-7a41-4d2a-9b6f-3c1d2e4f5a6b",
            "018F3E2C-7A41-7D2A-9B6F-3C1D2E4F5A6B",
        ] {
            has(&schema_errors(surface, &set(wrong)), ".runs[0].workOrder:");
        }
    }
}

/// But for whose fault an end was, which an export does not say yet.
#[test]
fn the_runs_of_an_export_are_the_runs_of_history_without_the_fault() {
    let export: serde_json::Value = serde_json::from_str(&schema_text("export")).unwrap();
    let mut history: serde_json::Value = serde_json::from_str(&schema_text("history")).unwrap();
    let fields = history["properties"]["runs"]["items"]["properties"]
        .as_object_mut()
        .unwrap();
    for field in ["faultClass", "retry"] {
        assert!(fields.remove(field).is_some(), "{field}");
    }
    assert_eq!(export["properties"]["runs"], history["properties"]["runs"]);
    let left = jq(
        "del(.runs[].faultClass, .runs[].retry)",
        &sample_text("history", "sample"),
    );
    assert_eq!(
        json_at(&sample_text("export", "sample"), "/runs"),
        json_at(&left, "/runs")
    );
}

// The command half: what each surface's commands print. A reading is made of
// the world its sample names, the console of this build prints it, and the
// sample of api/ is what the command printed when the samples were written.
// A program that reads an object copies the samples into its own tests, so a
// change here is a change for it.

/// 2026-10-17T14:00:20Z, the moment the limit is in force at, and twenty
/// minutes on, when it has expired. The two moments the `limit` samples are
/// read at: `expired` is the `sample`'s file read later.
const NOW_OK: i64 = 1792245620;
const NOW_EXPIRED: i64 = 1792249280;
/// The moment the limit file is written at, when it is in force, whichever
/// reading of it a sample is. `set` takes the same moment for its own now,
/// so it never sees a `--until` of the past: the limit is written at the
/// moment it is in force at whatever it is read at.
const LIMIT_WRITTEN: i64 = 1792245620;
/// The limit of the `limit` samples, as it is set: one cycle at a time, no
/// planning, an expiry forty minutes ahead and a reason. The reason is one
/// line, so the field prints; a limit with no reason leaves it out, and
/// `until` is the field the samples of the `limit` surface do not print at
/// all, so the walk of the fields over all four of them finds it only in the
/// two that hold an expiry.
const LIMIT_SET: &str = "--cycles 1 --plan off --until 2026-10-17T15:00:20Z --reason held";
/// The seconds of the ends the history samples are read from, as the cursors
/// of api/history.sample.json name them: the first at 2025-10-17T11:20:00Z
/// and the last five minutes on. Named so the ends and the samples say the
/// same moments.
const HISTORY_END: i64 = 1760700000;
/// The scratch disk the disk samples' instance names, and the name `to` is
/// given in the export samples: the scratch tree of a run is named anew each
/// run, so neither sample names it as this run does.
const DISK_SCRATCH: &str = "/mnt/scratch";
/// What the last poll decided of the two ordered issues, as
/// console/dispatch writes it: the file of the `starts` sample. The blocked
/// label of the hold's text is named as host/labels.tsv names it.
fn starts_text() -> String {
    let blocked = label_of("Act::Block");
    format!(
        r#"{{"at": "2026-10-17T14:00:00Z", "issues": [{{"issue": 12, "start": true}}, {{"issue": 8, "start": false, "reason": {{"code": "blocked", "text": "{blocked} holds it: #3 is open"}}}}], "edges": [{{"issue": 8, "kind": "marker", "on": 3, "by": "alice"}}], "holds": [{{"issue": 3, "reason": {{"code": "no-approval", "text": "it is open, and no allowed account made it ready"}}}}]}}"#
    )
}

/// The one `df` answer every disk sample wants: 40 GiB free, for every path
/// but the scratch disk, of which it says nothing: that entry is the
/// sample's "df answered nothing", with no figure and a `why`, as
/// console/tests/it/disk.rs plants it. The path is not under the run's tree:
/// two paths of one file system are one entry (console/ops/src/disk.rs,
/// same_dev), so a scratch under the tree would be folded into the home's
/// entry. The same rule folds the home and /tmp.
const DF: &str = r#"case "$*" in
  *scratch) exit 1 ;;
esac
printf "%s\n" \
  "Filesystem 1024-blocks Used Available Capacity Mounted on" \
  "/dev/x 60000000 1 41943040 1% /"
"#;

/// The daemon of every disk sample: the directory of the images, one no host
/// has so it is a file system of its own whatever a real /var/lib/docker
/// shares, the lines of `docker system df` the sample with `full` holds, and
/// the two containers it holds back, which the `ps` of a `--full` reading
/// without `--publish` asks for: a reader that must not write can still ask
/// for both.
const DOCKER: &str = r#"case "$*" in
  *DockerRootDir*) echo /nonexistent/docker ;;
  "system df"*) printf "TYPE\tTOTAL\tACTIVE\tSIZE\tRECLAIMABLE\nImages\t2\t1\t1.2GB\t0B (0%%)\n" ;;
  "ps "*) printf "ab12c34d5e6f\ttehas-sandbox:latest\t/bin/sh -c sleep\n0123456789ab\tubuntu:24.04\n" ;;
esac
"#;

/// <name>: the moment that `limit` sample is read at. `empty` and
/// `unreadable` print nothing beyond `state`, so the moment makes no
/// difference to either.
fn limit_now(name: &str) -> i64 {
    if name == "expired" {
        NOW_EXPIRED
    } else {
        NOW_OK
    }
}

/// A host of this file: the ports' fake answers the reads of the start
/// samples (the `start_run` law serves it issue 12), df and docker answer
/// the disk worlds, as the shell file stubbed them for every one of its
/// runs. No gh stands: the denied recorder of the PATH records any run of
/// it. The tree stands under /tmp whatever TMPDIR names: the disk samples
/// hold the home and /tmp as one file system, and on another disk they are
/// two.
fn host(name: &str) -> World {
    let w = World::new_tmp(&format!("contract-{name}"));
    w.stub("df", DF);
    w.stub("docker", DOCKER);
    w
}

/// A lock held on `path` until the value drops: a cycle's lock, as a running
/// cycle holds it for the whole of its run (console/tests/it/drain.rs).
fn locked(path: &Path) -> fs::File {
    let f = OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .unwrap();
    f.lock().unwrap();
    f
}

/// The console of this build, in these assignments and with these words:
/// the object it prints, as jq prints it. The object of a `--json` reading
/// is the whole of standard output; the words for a person go to standard
/// error, which the run leaves in a file of its own so jq reads the object
/// alone and a failing case still reads the words.
fn reading(w: &World, env: &str, words: &str) -> String {
    let r = w.sh(&format!(
        "{env}'{}' {words} 2>\"$T/reading.err\"",
        w.console().display()
    ));
    let err = fs::read_to_string(w.t().join("reading.err")).unwrap_or_default();
    assert!(
        !r.out.trim().is_empty(),
        "the console printed nothing: {words}\n{err}"
    );
    jq_checked(&["."], &r.out)
}

/// <name>: the world that `order` sample is a reading of: the store, the
/// order of issues 12 and 8 written at the moment the limit is, and the
/// decision of the last poll for `starts`. A store that answers with an
/// order this console cannot read is a planted answer of the store.
fn order_world(w: &World, name: &str) {
    w.store_home();
    match name {
        "sample" | "expired" | "starts" => {
            let r = w.sh(&format!(
                "TEHAS_STORE_TEST_NOW={LIMIT_WRITTEN} '{}' tehas order set --issues 12,8 --only --until 2026-10-17T15:00:20Z --reason held >/dev/null 2>&1",
                w.console().display()
            ));
            assert_eq!(r.rc, 0, "setting the order failed: {}", r.out);
            if name == "starts" {
                w.home_file(w.at().state(State::Starts), &format!("{}\n", starts_text()));
            }
        }
        "empty" => {}
        "unreadable" => w.store_answers(
            "order-show",
            0,
            r#"{"api":1,"ok":true,"verb":"order-show","order":{"state":"sorted"}}"#,
            0,
        ),
        _ => panic!("no world for the order sample {name}"),
    }
}

fn order_run(w: &World, name: &str) -> String {
    order_world(w, name);
    reading(
        w,
        &format!("TEHAS_STORE_TEST_NOW={} ", limit_now(name)),
        "tehas order --json",
    )
}

/// <name>: the state of the world that `limit` sample is a reading of: the
/// limit file, written at the moment it is in force at, or a directory where
/// it would be. Each run of the console goes through its own environment, so
/// the file lands under the scratch tree and nowhere else. The words `set`
/// prints go to standard error, out of the reading.
fn limit_world(w: &World, name: &str) {
    match name {
        "sample" | "expired" => {
            let r = w.sh(&format!(
                "TEHAS_FLAGS_TEST_NOW={LIMIT_WRITTEN} '{}' flags limit set {LIMIT_SET} 2>&1 >/dev/null",
                w.console().display()
            ));
            assert_eq!(r.rc, 0, "setting the limit failed: {}", r.out);
        }
        "empty" => {}
        "unreadable" => fs::create_dir_all(w.at().state(State::Limit)).unwrap(),
        _ => panic!("no world for the limit sample {name}"),
    }
}

fn limit_run(w: &World, name: &str) -> String {
    limit_world(w, name);
    // The arguments of the limit belong to the set that wrote the file,
    // never to the print.
    reading(
        w,
        &format!("TEHAS_FLAGS_TEST_NOW={} ", limit_now(name)),
        "flags limit show --json",
    )
}

/// <name>: the world that `drain` sample is a reading of. Both of them are
/// drained by the command itself, so the state it finds is one the case puts
/// there: nothing for `sample`, and issue 12's cycle lock held by the case
/// for `running`. The store is there and has no cycle, as install.sh leaves
/// it: without one no drain says `drained`. The drain takes no lock of its own, so 0 is a wait long
/// enough for the lock to be tried and not one the case waits through.
fn drain_run(w: &World, name: &str) -> String {
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    w.store_home();
    let _held = (name == "running").then(|| locked(&w.at().cycle_note(12, "lock")));
    reading(
        w,
        &format!("TEHAS_FLAGS_TEST_NOW={LIMIT_WRITTEN} "),
        "tehas drain --wait 0 --json",
    )
}

/// <name>: the world that a `history` or `export` sample is a reading of.
/// `empty` is a store with no end on it, which is not a home with no store
/// at all: the command prints no object for that one, so the store goes in
/// at the start of every world.
fn history_world(w: &World, name: &str) {
    // The cycle of #12 holds its lock the whole of its run, so the file is
    // there before the store is asked for a start of it, as t_started makes
    // it itself.
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    w.store_home();
    if name == "empty" {
        return;
    }
    // The park both ends of #12 stopped on: the same words each time, since
    // a run of parks counts only the ends that stopped exactly alike
    // (console/src/history.rs), and the second of them is the line that
    // carries `repeat`. The reason of the park is left out of both: the
    // store keeps an empty word as no reason at all
    // (console/store/src/cycle.rs), so a park that names none prints no
    // `parkReason`. The end of #9 below is the line that does name one.
    let parked = r#"{"kind":"work","rc":10,"status":"failed","step":"develop","cap":"step-failed:develop","park_reason":"","failure_kind":"verify-failed","failure_cause":"exit-1","parked":true}"#;
    // The first end, written the steps t_history_end takes for an end with
    // `by`, and with a heartbeat between its start and its end: a heartbeat
    // is refused before the cycle starts and after it ends
    // (console/store/src/live.rs), and the end copies the step number, the
    // total and the round only from a heartbeat of its own step, written at
    // the end's own time (console/store/src/cycle.rs). The helper gives no
    // step number, so the three fields of the sample are this end's and no
    // other's. The pull request of the cycle is its number: the command
    // gives the address of the repository the instance names, so the sample
    // is one of acme/widget.
    let started = HISTORY_END - 60;
    let a = w.attempt(12);
    let at = (started - 1 - a as i64).to_string();
    let label = label_of("Act::Approve");
    let approval = w.store(&[
        "approval-record",
        "12",
        "--at",
        &at,
        "--by",
        "alice",
        "--how",
        "approved",
        "--label",
        &label,
        "--body-sha",
        WORDS_SUM,
        // H2: an approved row starts a cycle only with a proof on it. The
        // label event and the label's id are the row's proof, as the
        // dispatcher's claim writes them.
        "--event-id",
        "LE_12",
        "--label-id",
        "LA_12",
    ]);
    assert_eq!(
        approval.rc, 0,
        "the store refused the approval: {}",
        approval.out
    );
    let r = w.store_at_locked(started, "12.lock", &["cycle-start", "12"]);
    assert_eq!(r.rc, 0, "the store refused the start of #12: {}", r.out);
    let r = w.store_at(
        started + 30,
        &[
            "cycle-heartbeat",
            "12",
            "--running",
            "--status",
            "running",
            "--step",
            "develop",
            "--step-number",
            "7",
            "--step-total",
            "9",
            "--round",
            "3",
        ],
    );
    assert_eq!(r.rc, 0, "the store refused the heartbeat of #12: {}", r.out);
    let attempt = (a + 1).to_string();
    let r = w.store_at_locked(
        HISTORY_END,
        "12.lock",
        &[
            "cycle-end",
            "12",
            "--attempt",
            &attempt,
            "--status",
            "failed",
            "--rc",
            "10",
            "--step",
            "develop",
            "--cap",
            "step-failed:develop",
            "--failure-kind",
            "verify-failed",
            "--failure-cause",
            "exit-1",
            "--pr",
            "9",
            "--parked",
        ],
    );
    assert_eq!(r.rc, 0, "the store refused the first end of #12: {}", r.out);
    // The second park of #12, stopped exactly as the first, so it is the
    // line that carries `repeat`. No by: a by-hand start names no account,
    // and `by` is left out of the line, which is one of the fields the
    // samples hold nowhere else.
    w.history_end(12, HISTORY_END + 60, parked);
    // The end of another issue, stopped as those two did but on a park that
    // names its reason, so this is the line that prints `parkReason`. An
    // issue of its own, because a run of parks counts none of another
    // (console/src/history.rs): the line says nothing of a repeat, and it
    // names no pull request either, so `pr` is the field of the first line
    // alone.
    w.history_end(9, HISTORY_END + 120, r#"{"kind":"work","rc":10,"status":"failed","step":"develop","cap":"step-failed:develop","park_reason":"findings-open","failure_kind":"review","failure_cause":"findings-open","provider":false,"parked":true,"signalled":true}"#);
    // Lost, ended 120 s after its start, so it has `recorded`.
    w.history_end(
        5,
        HISTORY_END + 180,
        r#"{"by":"alice","started":1760699900,"lost":true}"#,
    );
    // The plan end: a refine the factory started on its own, whose turn
    // filed an issue, so `label`, `auto` and `filed` are the fields of a
    // line of that kind. Its turn began with the minute the park of #12
    // ended, so the two lines of the listing name a turn that ran while the
    // cycle of the issue before it ran.
    let refine = "tehas:refine";
    w.plan_end(
        7,
        HISTORY_END + 300,
        &format!(
            r#"{{"kind":"plan","started":1760700000,"rc":0,"status":"finished","turn":1,"by":"alice","label":"{refine}","filed":["41=https://fake.test/acme/widget/t/41"],"auto":true}}"#
        ),
    );
}

/// <name>: the reading a history sample holds, as the command prints it.
/// Run as a host runs it, through bin/tehas: history needs no test clock,
/// whose name the load of the instance would drop.
fn history_run(w: &World, name: &str) -> String {
    history_world(w, name);
    // The command reads the line's addresses through the site: its reading
    // of an address names a filed issue, and its cites give the pull
    // request's own address. The world is named as the sample is.
    w.serve_keeping_gh(tehas_ports::fake::World::new().named("acme/widget"));
    let r = w.tehas("history", &["--json"]);
    assert!(!r.out.trim().is_empty(), "history printed nothing");
    jq_checked(&["."], &r.out)
}

/// The live tree the console samples are readings of: one running row of
/// issue 7 naming its file, the last row of the ended 9 naming its file, and
/// the two files. One world answers both samples: the command reads the row
/// of the issue it is given, as src/snapshot.rs reads it.
fn console_world(w: &World) {
    fs::create_dir_all(&w.live).unwrap();
    fs::write(
        w.live_file("running.json"),
        r#"{"cycles":[{"issue":7,"running":true,"console":"console-7.txt","attempt":2,"status":"working","step":"build"}],"last":{"issue":9,"running":false,"console":"console-9.txt","attempt":1}}"#,
    )
    .unwrap();
    fs::write(
        w.live_file("console-7.txt"),
        "cycle for issue 7 begins\nreading the issue and its linked files\nbuild: 3 of 5 checks pass\n",
    )
    .unwrap();
    fs::write(
        w.live_file("console-9.txt"),
        "cycle for issue 9 begins\nreview: the driver asks for one change\ncycle ended: pull request open\n",
    )
    .unwrap();
}

/// <name>: the reading a console sample holds: `sample` is issue 7 of the
/// running row, `ended` issue 9 of the last one, `after` issue 7 read on
/// from after its first line. Run as a host runs it,
/// through bin/tehas: the verb loads no settings.
fn console_run(w: &World, name: &str) -> String {
    console_world(w);
    let args: &[&str] = match name {
        "sample" => &["7", "--json"],
        "ended" => &["9", "--json"],
        // The first line of console-7.txt is 25 bytes, its newline among
        // them, and its cycle is attempt 2.
        "after" => &["7", "--after", "console-7.txt:2:25", "--json"],
        _ => panic!("no world for the console sample {name}"),
    };
    let r = w.tehas("console", args);
    assert_eq!(r.rc, 0, "console exited {}: {}", r.rc, r.out);
    assert!(!r.out.trim().is_empty(), "console printed nothing");
    jq_checked(&["."], &r.out)
}

/// <name>: the reading an export sample holds. The history world of the same
/// name: the four ends of the history samples, or a store with none. The
/// cursor is a second before the first. The console is run as itself, so the
/// repository the links name is given.
fn export_run(w: &World, name: &str) -> String {
    history_world(w, name);
    // The export's runs are history's runs, read through the site.
    w.serve_keeping_gh(tehas_ports::fake::World::new().named("acme/widget"));
    let dir = w.t().join("archive");
    let r = w.sh(&format!(
        "TEHAS_REPO=acme/widget TEHAS_ADAPTER_APP_ID=1 '{}' tehas export --json --after {}-1 '{}'",
        w.console().display(),
        HISTORY_END - 61,
        dir.display()
    ));
    assert!(!r.out.trim().is_empty(), "export printed nothing");
    // The name `to` is given in the samples: the scratch tree of a run is
    // named anew each run, so the sample names it /tmp.
    jq_checked(
        &[
            "--arg",
            "t",
            &format!("{}/", w.t().display()),
            r#".to |= (if startswith($t) then "/tmp/" + ltrimstr($t) else . end)"#,
        ],
        &r.out,
    )
}

/// The three files of issue 7's cycle that say whether a freeze is asked and
/// whether the watch has paused the container, as the watch leaves them: the
/// lock held by the holder, the request `tehas freeze` writes, and the pause
/// the watch writes. A lock no process holds is read as no cycle, and one a
/// cycle leaves behind when it ends says nothing on its own either
/// (console/ops/src/freeze.rs, and the one probe of console/core/src/lock.rs
/// that `tehas drain` reads the same way). So `idle` is no lock, no request
/// and no pause. `asked` is the lock held, as console/tests/it/drain.rs holds a
/// running cycle's lock, with no request yet, and is read by the freeze that
/// asks for one. `frozen` adds the two files the watch leaves, and is read
/// by `tehas freeze` again, which answers it is frozen already. `thaw` is
/// that same world read by `tehas thaw`, which removes the request and
/// leaves the pause for the watch to take away. The holder is a lock of this
/// process, let go with the reading, so a later reading never waits on a
/// cycle that has ended.
fn freeze_run(w: &World, name: &str) -> String {
    fs::create_dir_all(w.at().cycles_dir()).unwrap();
    let _holder = (name != "idle").then(|| locked(&w.at().cycle_note(7, "lock")));
    if name == "frozen" || name == "thaw" {
        w.home_file(w.at().cycle_note(7, "freeze"), "{}\n");
        w.home_file(w.at().cycle_note(7, "frozen"), "1600\n");
    }
    let verb = if name == "thaw" { "thaw" } else { "freeze" };
    reading(w, "", &format!("tehas {verb} 7 --json"))
}

/// A file of zeros, as `dd` made the trees the disk samples walk.
fn zeros(path: &Path, kib: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![0u8; kib * 1024]).unwrap();
}

/// <name>: the trees the reading of that `disk` sample walks. `sample` is
/// the plain answer, which reads no place at all, and so needs the home
/// alone; `full` is the reading that names them, so it plants the logs of
/// 200 KiB, one clone's build output of 50 KiB, and the tree of six names
/// below the depth the walk goes to, which is the place the sample prints
/// with `cut` of `depth` and no figure. The scratch disk is planted for
/// both: the instance names it either way, so the plain answer names the
/// file system too.
fn disk_world(w: &World, name: &str) {
    fs::create_dir_all(w.home.join("logs")).unwrap();
    fs::create_dir_all(w.home.join("dev/alpha.state/target")).unwrap();
    zeros(&w.home.join("logs/big.log"), 200);
    zeros(&w.home.join("dev/alpha.state/target/out"), 50);
    if name == "full" {
        fs::create_dir_all(w.home.join("deep/a/b/c/d/e")).unwrap();
        zeros(&w.home.join("deep/a/b/c/d/e/f"), 1);
    }
}

/// <name>: the reading a disk sample holds, as the console prints it. The
/// home is named by the settings of the run, so the run asks the instance
/// nothing else and the bounds of the walk are named with it: `--max-depth
/// 2` is the bound the `deep` tree of the `full` sample runs out of, which
/// is the `cut` that sample prints. TMPDIR is named so the home and /tmp are
/// one file system on every host: the reading folds watched paths by device
/// (console/ops/src/disk.rs, same_dev), and the figures themselves come of
/// the two stubs, so a sample is a reading of a host that answered in the
/// words the sample holds and nothing of the machine the tests run on.
fn disk_run(w: &World, name: &str) -> String {
    disk_world(w, name);
    let words = if name == "full" {
        "disk --full --json --max-depth 2"
    } else {
        "disk --json"
    };
    reading(w, "TMPDIR=/tmp ", words)
}

/// <name>: the store that `start` sample is a reading of. `cleared` takes
/// back an approval recorded first; `none` finds nothing to take back. The
/// console is run as itself and not through bin/tehas, whose load of the
/// instance drops the test clock, so the repository is named too.
fn start_run(w: &World, name: &str) -> String {
    w.store_home();
    // The drained approval reads the issue for its sums through the
    // operator's site: the fake holds #12 as the sample names it.
    w.serve_keeping_gh(
        tehas_ports::fake::World::new().ticket(12, |t| t.title("A title").text("Words.")),
    );
    let env = format!("TEHAS_REPO=acme/widget TEHAS_STORE_TEST_NOW={LIMIT_WRITTEN} ");
    if name == "cleared" {
        let r = w.sh(&format!(
            "{env}'{}' tehas start 12 >/dev/null 2>&1",
            w.console().display()
        ));
        assert_eq!(r.rc, 0, "approving #12 failed: {}", r.out);
    }
    let clear = if name == "sample" { "" } else { "--clear " };
    reading(w, &env, &format!("tehas start 12 {clear}--json"))
}

fn state_check_run(w: &World, _name: &str) -> String {
    w.store_home();
    reading(w, "", "tehas state check --json")
}

/// <surface> <name>: the object the code prints for that sample, on a fresh
/// home and the minimal instance, which for disk names the scratch disk: the
/// disk answer names the file system of the instance's scratch disk, and
/// names it only when the instance names one. The console of this run prints
/// it, and the same program wrote the file.
fn printed(w: &World, surface: &str, name: &str) -> String {
    fs::remove_dir_all(&w.home).unwrap();
    // The home goes as the shell file left it: empty, with a state/ for the
    // instance's login file. The libexec the store runs from and the logs/
    // the commands write their event lines into are made by the worlds that
    // want them and by the commands themselves, as in the shell: a disk
    // reading that found a libexec would name a place the sample lacks.
    fs::create_dir_all(w.at().state_dir()).unwrap();
    if surface == "disk" {
        w.minimal(&[&format!("TEHAS_SCRATCH_DIR={DISK_SCRATCH}")]);
    } else {
        w.minimal(&[]);
    }
    let out = match (surface, name) {
        ("order", _) => order_run(w, name),
        ("limit", _) => limit_run(w, name),
        ("drain", _) => drain_run(w, name),
        ("history", _) => history_run(w, name),
        ("freeze", _) => freeze_run(w, name),
        ("disk", _) => disk_run(w, name),
        ("start", _) => start_run(w, name),
        ("state-check", _) => state_check_run(w, name),
        ("export", _) => export_run(w, name),
        ("console", _) => console_run(w, name),
        _ => panic!("no reading for {surface} {name}"),
    };
    assert!(
        !out.trim().is_empty(),
        "the console printed no object for {surface} {name}"
    );
    out
}

/// The object with the two fields that hold no fact of the host taken out:
/// the moment of the reading, which no name in the environment bounds, and
/// the name of the scratch tree of this run, which stands in the paths of
/// the home and of its places and is no more a fact of the host than the
/// moment is, so the tree is named `<home>` on both sides, the way the
/// manual names the home.
fn without_clock(w: &World, text: &str) -> String {
    jq_checked(
        &[
            "-c",
            "--arg",
            "home",
            &w.t().join("home").display().to_string(),
            r#"del(.time)
         | .filesystems[].paths |= map(sub("^" + $home + "/"; "<home>/"))
         | .full.places[]?.path |= sub("^" + $home + "/"; "<home>/")"#,
        ],
        text,
    )
}

/// The reading of one sample, made here and not read from api/: the world of
/// the sample is built and the console runs, so the object of that reading
/// is the one jq prints of it. A caller that means to prove a file of api/
/// against what the code prints now takes it from a call; one that means to
/// ask what the code prints for a field reads the one field out of it. The
/// rewrite of a disk sample is the object the cases compare to api/, so the
/// two fields that hold no fact of the host are taken out of it here as well
/// as of both sides of every other comparison.
fn sample_object(w: &World, surface: &str, name: &str) -> String {
    if surface == "disk" {
        without_clock(w, &printed(w, surface, name))
    } else {
        printed(w, surface, name)
    }
}

/// The state of one sample, as JSON text, from the reading the console
/// makes and not from the file of api/: a sample that stopped printing its
/// state is found here and not agreed with.
fn sample_state(w: &World, surface: &str, name: &str, path: &str) -> String {
    let object = sample_object(w, surface, name);
    let doc: serde_json::Value = serde_json::from_str(&object).unwrap();
    let pointer = format!("/{}", path.replace('.', "/"));
    let got = doc
        .pointer(&pointer)
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    assert_ne!(
        got,
        serde_json::Value::Null,
        "the reading of {surface} {name} holds no state at {path}"
    );
    got.to_string()
}

/// The words of the enum a schema holds at one path of its fields, in the
/// order the schema writes them, and nothing when it holds none there. Each
/// field of the path is taken under `properties`, so the state a surface
/// prints itself is held by its path alone, `state`, and the state of the
/// limit a drain carries by `limit.state`, which lies under the properties
/// of the object that carries it.
fn schema_enum(surface: &str, path: &str) -> Option<Vec<String>> {
    let doc: serde_json::Value = serde_json::from_str(&schema_text(surface)).unwrap();
    let mut at = &doc;
    for field in path.split('.') {
        at = &at["properties"][field];
    }
    at.get("enum")
        .and_then(serde_json::Value::as_array)
        .map(|a| {
            a.iter()
                .map(|v| {
                    v.as_str()
                        .unwrap_or_else(|| panic!("{} names a word that is not a word", path))
                        .to_string()
                })
                .collect()
        })
}

/// The samples are written again once per run when TEHAS_SAMPLES_WRITE asks,
/// the way the shell file's rewrite did: each object the code prints, and of
/// a disk sample the clock of the reading kept, so the file the rewrite
/// leaves is the file the cases then compare.
fn maybe_write() {
    static WRITE: Once = Once::new();
    WRITE.call_once(|| {
        if std::env::var_os("TEHAS_SAMPLES_WRITE").is_some_and(|v| !v.is_empty()) {
            let w = host("write");
            for s in SURFACES {
                for name in surface_samples(s) {
                    let text = printed(&w, s.name, &name);
                    let file = api(&format!("{}.{}.json", s.name, name));
                    if s.name == "disk" {
                        let kept = jq_checked(&[".time"], &text);
                        let rewritten = jq_checked(
                            &[
                                "-c",
                                "--arg",
                                "home",
                                &w.t().join("home").display().to_string(),
                                "--argjson",
                                "kept",
                                &kept,
                                r#". + {time: $kept}
           | .filesystems[].paths |= map(sub("^" + $home + "/"; "<home>/"))
           | .full.places[]?.path |= sub("^" + $home + "/"; "<home>/")"#,
                            ],
                            &text,
                        );
                        fs::write(&file, format!("{rewritten}\n")).unwrap();
                    } else {
                        fs::write(&file, format!("{text}\n")).unwrap();
                    }
                }
            }
        }
    });
}

/// The state of every sample, taken from what the console prints and not
/// from the file in api/, and the whole list compared to the enum: a state
/// of the enum that no sample prints is refused, and so is a sample that
/// prints another state than the row of the table names for it.
#[test]
fn every_state_of_the_schema_of_each_surface_is_printed_by_one_of_its_samples() {
    let w = host("states");
    for s in SURFACES {
        let doc: serde_json::Value = serde_json::from_str(&schema_text(s.name)).unwrap();
        let names = surface_samples(s);
        if s.owner.is_none() && doc["properties"].get("state").is_none() {
            assert!(
                s.states.is_empty(),
                "the table names {} states for a schema of {} with no state",
                s.states.len(),
                s.name
            );
            continue;
        }
        let mut table: Vec<String> = s.states.iter().map(|(n, _)| n.to_string()).collect();
        table.sort();
        assert_eq!(
            table,
            names,
            "the table names {} states for {} samples of {}",
            s.states.len(),
            names.len(),
            s.name
        );
        for (name, want) in s.states {
            let got = sample_state(&w, s.name, name, s.state_path);
            assert_eq!(
                got,
                json!(want).to_string(),
                "{} {name} prints another state at {}",
                s.name,
                s.state_path
            );
        }
        // The enum the samples are read against, held by the schema at the
        // path the table names. For a surface that prints its own state the
        // table's rows are the whole of it, so a state of the enum no sample
        // prints is refused here, and so is a state the schema does not name.
        // For a surface that only carries the object of another the table
        // names the surface that owns the enum: the enum of this schema is
        // asked to be that one's, and every state these samples print is
        // asked to be one of them.
        if let Some(owner) = s.owner {
            let owned = schema_enum(s.name, s.state_path);
            assert_eq!(
                schema_enum(owner, "state"),
                owned,
                "the state of {} is not the enum of {}",
                s.name,
                owner
            );
            let words = owned.unwrap_or_default();
            for (_, word) in s.states {
                assert!(
                    words.iter().any(|e| e == word),
                    "{word} is no state of the schema of {}",
                    s.name
                );
            }
        } else {
            let mut got = schema_enum(s.name, s.state_path).unwrap_or_default();
            // unique: two samples may print one state, as two readings of an
            // order do. The enum is read in its own order against the table
            // above, so only this comparison sorts.
            got.sort();
            let mut want: Vec<String> = s.states.iter().map(|(_, w)| w.to_string()).collect();
            want.sort();
            want.dedup();
            assert_eq!(want, got, "the states of {} are not its enum", s.name);
        }
    }
}

#[test]
fn each_sample_of_a_surface_is_what_the_command_prints_now() {
    maybe_write();
    let w = host("now");
    for s in SURFACES {
        for name in surface_samples(s) {
            // Both sides are read here and refused when they are no object:
            // a side that failed prints nothing, and two sides that print
            // nothing do not differ. The object of the file is the one jq
            // prints of it, which is how every sample in api/ is written.
            let mut printed_now = printed(&w, s.name, &name);
            let mut committed = jq_checked(&["."], &sample_text(s.name, &name));
            // The clock of a disk run is the moment of this run, which no
            // sample can hold: the comparison takes the field out of both
            // sides, and the case of the clock asks that each side has one
            // and that nothing else of them differs. The stubs answer the
            // same way for every run of one file, so the two sides of each
            // comparison are two runs of one host.
            if s.name == "disk" {
                printed_now = without_clock(&w, &printed_now);
                committed = without_clock(&w, &committed);
            }
            assert_eq!(
                printed_now, committed,
                "api/{}.{name}.json is not what the code prints now; when the change is only an addition, write the samples again",
                s.name
            );
        }
    }
}

#[test]
fn the_rewrite_prints_what_api_holds() {
    maybe_write();
    let w = host("rewrite");
    for s in SURFACES {
        for name in surface_samples(s) {
            // The rewrite of TEHAS_SAMPLES_WRITE is run here into the
            // scratch tree and every object of it is compared to the one in
            // api/, so the mode a contributor reaches for after a change to
            // the console is a case of this file and not only a line of the
            // header: a rewrite that lost a clock, a world or the shape jq
            // prints fails here instead of shipping green. The files of api/
            // are read and never written by this case.
            let rewrite = sample_object(&w, s.name, &name);
            let file = sample_text(s.name, &name);
            if s.name == "disk" {
                // The rewrite of a disk sample carries the moment of its own
                // run, in the one field the command cannot print twice, so
                // the comparison below is of the two objects without it. The
                // field itself is the case of the clock's.
                assert_eq!(
                    jq_checked(&["-c", "del(.time)"], &rewrite),
                    jq_checked(&["-c", "del(.time)"], &file),
                    "api/{}.{name}.json is not what the rewrite prints",
                    s.name
                );
                continue;
            }
            assert_eq!(
                rewrite,
                file.trim_end(),
                "api/{}.{name}.json is not what the rewrite prints",
                s.name
            );
        }
    }
}

/// The one field of the disk surface no sample can hold as the command
/// prints it: `time` is the moment the reading was made. The case asks that
/// both sides of it are there, both of the shape the schema states for it,
/// and that the two moments are not the same field of a copied file: the
/// samples are readings of one host made by two runs, and the fields beside
/// them are asked for, field by field, by the case of the diff.
#[test]
fn the_disk_samples_carry_a_time_of_the_run_that_made_them() {
    let w = host("disk-clock");
    for name in surface_samples(surface_row("disk")) {
        let file = sample_text("disk", &name);
        assert_eq!(
            jq_checked(&["-r", ".time | type"], &file),
            "string",
            "api/disk.{name}.json"
        );
        assert_eq!(
            jq_checked(
                &[
                    "-r",
                    r#".time | test("^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$")"#
                ],
                &file
            ),
            "true",
            "api/disk.{name}.json"
        );
        let printed_now = printed(&w, "disk", &name);
        assert_eq!(
            jq_checked(&["-r", ".time | type"], &printed_now),
            "string",
            "the console printed another clock for disk {name}"
        );
    }
}
