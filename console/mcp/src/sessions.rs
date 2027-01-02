//! The session tools: `factory_sessions`, `factory_session` and
//! `factory_failures`, over the sessions snapshot. They read it one line at a
//! time and copy only the fields of the contract in `tehas_core::snapshot`,
//! which the analytics writer reads too. A log's file name is never returned.

use crate::args::{Arg, Args};
use crate::error::{self, Absent, BadSource, Fault, ReadError, SourceFile};
use crate::logs::{self, open_plain, Sizes};
use crate::read::schema::Schema;
use crate::snapshot::{Fact, Loose, Many, Row, Scalar, Session, Snapshot};
use crate::spec::Spec;
use crate::tools::{self, word, Dirs, Links};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::sync::LazyLock;
use tehas_core::links;
use tehas_core::queue_lists::{AWAITING, COMPLETED, QUEUED, RUNNING, STOPPED};
use tehas_ports::events::FaultClass;
use tehas_ports::{Actor, BlueprintNo, Caller, ChangeNo, Cite, CodeHost, Ref, Scope};

// The words an answer may give for an outcome or a kind, and the words the
// filters of `factory_sessions` accept. The outcomes are the core's one
// vocabulary; `factory_issue` describes the same fields of an attempt, so it
// reads these rather than a list written twice.
pub const OUTCOMES: [&str; 7] = tehas_core::outcome::OUTCOMES;
pub const KINDS: [&str; 2] = ["work", "plan"];
// Every word a record's `how` can hold, work and plan words alike: the words
// the store's verbs take and the plan words analytics' `plan::how` writes. The tool's
// schema enum and its filter both read this list, and nothing else in the
// crate names it; the test of the filter reads it here, so it pins the tool to
// what it says rather than to a list written twice.
pub const HOWS: [&str; 9] = [
    "approved",
    "refresh",
    "outage-retry",
    "millwright",
    "host",
    "answer",
    "reply",
    "refine",
    "hand",
];
const DEFAULT_LIMIT: u64 = 50;
const MAX_LIMIT: u64 = 200;
const TOP_CAUSES: usize = 5;
const CAUSE_ISSUES: usize = 10;

pub(crate) static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(work|plan)-[1-9][0-9]{0,8}-[0-9]{9,11}$").unwrap());
// The word of a version, a failure kind or a park reason: the one rule of the
// crate, from tools, which the schemas below name as their pattern.
pub use tools::WORD;
// An image id, or its first 12 hex or more, with or without `sha256:`.
static IMAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(sha256:)?[0-9a-f]{12,64}$").unwrap());
const GROUPS: [&str; 2] = ["version", "image"];

/// The snapshot's fields as this crate names them: key, JSON type,
/// description. All three come from `tehas_core::snapshot`, in its order, so
/// the writer's columns and the fields this reader copies are one list.
const fn contract<const N: usize>(
    fields: [tehas_core::snapshot::Field; N],
) -> [(&'static str, &'static str, &'static str); N] {
    let mut out: [(&'static str, &'static str, &'static str); N] = [("", "", ""); N];
    let mut i = 0;
    while i < N {
        out[i] = (fields[i].0, fields[i].1.json_type(), fields[i].2);
        i += 1;
    }
    out
}

/// The scalar fields of a session, `concurrent` last. A summary and an attempt
/// answer a subset of them, named below.
const FIELDS: [(&str, &str, &str); 41] = contract(tehas_core::snapshot::RUN_FIELDS);
/// What a summary of a session answers: a subset of `FIELDS`. A name here
/// that is not a field of the contract would answer nothing for it, so the
/// tests check these names against the contract.
pub const SUMMARY: [&str; 19] = [
    "id",
    "kind",
    "issue",
    "attempt",
    "how",
    "started",
    "ended",
    "seconds",
    "outcome",
    "failedStep",
    "failureKind",
    "failureCause",
    "faultClass",
    "retry",
    "parkReason",
    "tehasVersion",
    "rukasVersion",
    "image",
    "imageBuilt",
];
const STEP: [(&str, &str, &str); 5] = contract(tehas_core::snapshot::STEP_FIELDS);
const ROLE: [(&str, &str, &str); 10] = contract(tehas_core::snapshot::ROLE_FIELDS);

fn field(f: (&str, &str, &str)) -> (String, Value) {
    (f.0.to_string(), json!({"type": f.1, "description": f.2}))
}

/// The fields as schema properties. A field that holds a word of a closed
/// list names the list, so an answer is checked against the words too.
fn object_of(fields: &[(&str, &str, &str)]) -> Value {
    let mut props: Map<String, Value> = fields.iter().map(|f| field(*f)).collect();
    let faults = FaultClass::ALL.map(FaultClass::as_str);
    for (key, words) in [
        ("outcome", &OUTCOMES[..]),
        ("faultClass", &faults[..]),
        ("kind", &KINDS[..]),
        ("how", &HOWS[..]),
    ] {
        if let Some(p) = props.get_mut(key) {
            p["enum"] = json!(words);
        }
    }
    json!({"type": "object", "properties": props})
}

fn text(desc: &str) -> Value {
    json!({"type": "string", "description": desc})
}

fn count(desc: &str) -> Value {
    json!({"type": "integer", "description": desc})
}

fn array_of(item: Value, desc: &str) -> Value {
    json!({"type": "array", "description": desc, "items": item})
}

fn schema(props: Vec<(&str, Value)>) -> Value {
    let props: Map<String, Value> = props.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
    json!({"type": "object", "properties": props, "required": ["api"]})
}

fn links_props() -> Vec<(&'static str, Value)> {
    vec![
        (
            "issueUrl",
            text("The issue. Left out without a valid repo."),
        ),
        (
            "prUrl",
            text("The pull request. Left out without a pull request or a valid repo."),
        ),
    ]
}

fn summary_schema() -> Value {
    let mut item = object_of(
        &FIELDS
            .iter()
            .filter(|f| SUMMARY.contains(&f.0))
            .copied()
            .collect::<Vec<_>>(),
    );
    for (k, v) in links_props() {
        item["properties"][k] = v;
    }
    item["properties"]["workOrder"] = json!({"type": "string", "pattern": tools::WORK_ORDER, "description": tools::WORK_ORDER_SAYS});
    item
}

fn session_schema() -> Value {
    let mut item = object_of(&FIELDS);
    let p = &mut item["properties"];
    p["steps"] = array_of(object_of(&STEP), "The steps it went through, in order.");
    p["roles"] = array_of(object_of(&ROLE), "Model use per role.");
    p["logs"] = array_of(
        json!({"type": "object", "properties": {
            "file": text("Which log: a word to give factory_log."),
            "bytes": count("The size of the masked log in bytes, the size factory_log gives."),
        }}),
        "The logs it left that factory_log serves.",
    );
    p["logsLeftOut"] = count("The logs it left that are not in logs, because factory_log does not serve them: one is too large, or its file is gone. Left out when none.");
    p["filed"] = array_of(
        json!({"type": "object", "properties": {
            "issue": count("The issue number a planning session filed."),
            "url": text("Its link."),
        }}),
        "The issues a planning session filed.",
    );
    for (k, v) in links_props() {
        p[k] = v;
    }
    p["workOrder"] = json!({"type": "string", "pattern": tools::WORK_ORDER, "description": tools::WORK_ORDER_SAYS});
    item
}

fn counts(desc: &str) -> Value {
    json!({"type": "object", "description": desc,
           "additionalProperties": {"type": "integer"}})
}

fn failures_schema() -> Value {
    let cause = json!({"type": "object", "properties": {
        "cause": text("The failure cause."),
        "kind": text("Its failure kind. Left out when none was recorded."),
        "n": count("Work sessions with this cause."),
        "issues": array_of(text("An issue link."), "Up to ten issues, newest first. Empty when the dashboard publishes no status file or no valid repo in it."),
    }});
    let pair = json!({"type": "object", "properties": {
        "tehasVersion": text("The tehas version. Left out when unknown."),
        "rukasVersion": text("The pi-rukas version, or its commit. Left out when unknown."),
        "image": text("With by image: the sandbox image's id. Left out when the runs recorded none."),
        "imageBuilt": text("With by image: when that image was built, UTC. Left out when unknown."),
        "runs": count("Work sessions on this pair."),
        "outcomes": {"type": "object", "description": "Sessions per outcome, by the outcome words.",
                     "propertyNames": {"enum": OUTCOMES},
                     "additionalProperties": {"type": "integer"}},
        "outcomesUnknown": count("Sessions with no outcome word on record: none, or a word that is not an outcome. Counted here and not in outcomes."),
        "failureKinds": counts("Sessions per failure kind."),
        "causes": array_of(cause, "The five most common failure causes."),
    }});
    schema(vec![
        ("api", count("The API version, 1.")),
        ("days", count("The days the snapshot covers.")),
        (
            "stale",
            json!({"type": "boolean", "description": "True when the snapshot is more than ten minutes old."}),
        ),
        (
            "versions",
            array_of(pair, "One entry per version pair, or per pair and image with by image, the most runs first. An entry with either version unknown comes after every entry that names both."),
        ),
    ])
}

fn arg(name: &str, ty: &str, desc: &str) -> (String, Value) {
    (name.to_string(), json!({"type": ty, "description": desc}))
}

/// The three tools, for `tools::list`.
pub fn tools() -> Vec<Value> {
    let mut props: Map<String, Value> = Map::new();
    let mut with = |(k, mut v): (String, Value), extra: Value| {
        if let Value::Object(e) = extra {
            v.as_object_mut().unwrap().extend(e);
        }
        props.insert(k, v);
    };
    with(
        arg("outcome", "string", "Only sessions with this outcome."),
        json!({"enum": OUTCOMES}),
    );
    with(
        arg(
            "failureKind",
            "string",
            "Only sessions with this failure kind, matched exactly.",
        ),
        json!({"pattern": WORD.as_str()}),
    );
    with(
        arg(
            "tehasVersion",
            "string",
            "Only sessions that ran this tehas version, matched exactly.",
        ),
        json!({"pattern": WORD.as_str()}),
    );
    with(
        arg(
            "rukasVersion",
            "string",
            "Only sessions that ran this pi-rukas version or commit, matched exactly.",
        ),
        json!({"pattern": WORD.as_str()}),
    );
    with(
        arg(
            "image",
            "string",
            "Only sessions that ran this sandbox image: its id sha256:<hex>, or the first 12 hex or more of it.",
        ),
        json!({"pattern": IMAGE.as_str()}),
    );
    with(
        arg("kind", "string", "Only work or plan sessions."),
        json!({"enum": KINDS}),
    );
    with(
        arg(
            "how",
            "string",
            "Only sessions started this way. refine lists refining sessions alone; a value outside the list is a tool error.",
        ),
        json!({"enum": HOWS}),
    );
    with(
        arg("issue", "integer", "Only sessions on this issue."),
        json!({"minimum": 1, "maximum": tools::ISSUE_MAX}),
    );
    with(
        arg(
            "limit",
            "integer",
            "How many sessions to return, from 1 to 200. 50 without it.",
        ),
        json!({"minimum": 1, "maximum": MAX_LIMIT}),
    );
    with(
        arg(
            "before",
            "string",
            "A session id: return the sessions after it. Pass the next of the last answer.",
        ),
        json!({"pattern": ID.as_str()}),
    );
    let list_out = schema(vec![
        ("api", count("The API version, 1.")),
        ("days", count("The days the snapshot covers.")),
        (
            "stale",
            json!({"type": "boolean", "description": "True when the snapshot is more than ten minutes old."}),
        ),
        (
            "sessions",
            array_of(summary_schema(), "The sessions, newest first."),
        ),
        (
            "next",
            text("The id of the last session when more remain; pass it as before."),
        ),
        (
            "leftOut",
            count("Sessions skipped while filling this page because a field of theirs is not of the type or a word the schema names. A page counts only its own; later pages count theirs. Left out when none."),
        ),
    ]);
    let one_out = schema(vec![
        ("api", count("The API version, 1.")),
        (
            "stale",
            json!({"type": "boolean", "description": "True when the snapshot is more than ten minutes old."}),
        ),
        ("session", session_schema()),
    ]);
    vec![
        json!({
            "name": "factory_sessions",
            "description": "The runs of the last 30 days, newest first, with their outcome, failure, versions and sandbox image. Filter by outcome, failure kind, version, image, kind, how it started or issue, and page with limit and before.",
            "inputSchema": {"type": "object", "properties": props, "additionalProperties": false},
            "outputSchema": list_out,
        }),
        json!({
            "name": "factory_session",
            "description": "One run of the last 30 days: every figure of the session, its steps, its roles, its logs by word and size, the issues a planning session filed, and links to the issue and pull request.",
            "inputSchema": {"type": "object", "properties": {
                "id": {"type": "string", "pattern": ID.as_str(), "description": "The session id from factory_sessions."},
            }, "required": ["id"], "additionalProperties": false},
            "outputSchema": one_out,
        }),
        json!({
            "name": "factory_failures",
            "description": "Work runs of the last 30 days per tehas and pi-rukas version pair: runs, outcomes, failure kinds and the five most common causes with links to the issues. Most runs first. With by image, per pair and sandbox image, so two builds of one pi-rukas version can be compared; rukasVersion keeps one version.",
            "inputSchema": {"type": "object", "properties": {
                "by": {"type": "string", "enum": GROUPS, "description": "version (the default) or image: also split each pair by the image its runs used."},
                "rukasVersion": {"type": "string", "pattern": WORD.as_str(), "description": "Only runs of this pi-rukas version or commit, matched exactly."},
            }, "additionalProperties": false},
            "outputSchema": failures_schema(),
        }),
    ]
}

/// Where a person opens an issue and its pull request, as the code host
/// links them (`Cites::link`). With no code host for the repository, or a
/// number that is no item's, nothing is linked.
pub struct Linker(MadeBy);

enum MadeBy {
    Nothing,
    Site(Box<dyn CodeHost + Send>),
    /// The host made them.
    File(links::Links),
}

/// Who the server reads as: the factory's account at read scope, which the
/// site gives no write handle. A link is made with no request.
const READER: Actor = Actor::Ours(Scope::Read);

/// The name the server's handles are metered under.
const CALLER: Caller = Caller::new("mcp");

impl Linker {
    /// The links of the repository `repo` names: the code host's read
    /// handle of the site `links` makes. A site that makes none links
    /// nothing.
    pub fn of(site: Links, repo: Option<&str>) -> Linker {
        Linker(
            repo.and_then(site)
                .and_then(|site| site.code_host(&READER, CALLER).ok())
                .map_or(MadeBy::Nothing, MadeBy::Site),
        )
    }

    /// Those in the host's file, for the server that has no way to the code host.
    /// Without a good file of the repository that the status names, or without a
    /// status, nothing is linked, and the answer is the same but for that.
    fn kept(dirs: &Dirs) -> Linker {
        let repo = live::<Status>(dirs, "status.json").map(|found| found.read.repo.into_inner());
        let file = open_plain(&dirs.sessions.join(links::FILE), links::BOUND)
            .ok()
            .and_then(|(file, _)| std::io::read_to_string(file.take(links::BOUND)).ok())
            .and_then(|text| links::Links::read(text.as_bytes()));
        match (repo, file) {
            (Ok(Some(repo)), Some(file)) if file.repo == repo => Linker(MadeBy::File(file)),
            _ => Linker(MadeBy::Nothing),
        }
    }

    /// The link of issue `issue`.
    pub fn issue(&self, issue: i64) -> Option<String> {
        let no = u64::try_from(issue).ok()?;
        match &self.0 {
            MadeBy::Nothing => None,
            MadeBy::Site(site) => link(&**site, Cite::Blueprint(Ref::Here(BlueprintNo::new(no)?))),
            MadeBy::File(links) => links.issues.get(&no).cloned(),
        }
    }

    /// The link of pull request `pr`.
    pub fn pr(&self, pr: i64) -> Option<String> {
        let no = u64::try_from(pr).ok()?;
        match &self.0 {
            MadeBy::Nothing => None,
            MadeBy::Site(site) => link(&**site, Cite::Change(Ref::Here(ChangeNo::new(no)?))),
            MadeBy::File(links) => links.changes.get(&no).cloned(),
        }
    }
}

fn link(site: &dyn CodeHost, what: Cite) -> Option<String> {
    Some(site.link(&what)?.as_str().to_string())
}

/// The session `id` as the snapshot has it, inside the window. The id is
/// checked before anything is opened.
pub fn find(snap: &Snapshot, id: &str) -> Result<Session, ReadError> {
    if !ID.is_match(id) {
        return Err(error::session_id());
    }
    let mut runs = snap.sessions();
    while let Some(row) = runs.row() {
        match row {
            Row::Run(s) if s.text("id") == Some(id) => return Ok(s),
            // It is there, and says no time that it started at.
            Row::Misfit(Some(s)) if s.text("id") == Some(id) => {
                return Err(SourceFile::Runs.bad(Fault::RunShape {
                    id: id.to_string(),
                    why: "started".into(),
                }))
            }
            _ => {}
        }
    }
    Err(runs.lacks(Absent::Run {
        id: id.to_string(),
        days: snap.days,
    }))
}

/// `live/status.json`, read for the server: the repository whose items an
/// answer links, and the numbers the dashboard lists under each stage.
#[derive(Deserialize, Default)]
pub(crate) struct Status {
    #[serde(default)]
    pub repo: Loose<String>,
    #[serde(flatten)]
    pub stages: BTreeMap<String, Many<StageRow>>,
}

/// One row of a stage list: its number and its title, each as a scalar: the
/// readers compare the number as `as_i64` compared it, so a whole-valued
/// fraction still matches, and `tools::title` serves the title on one line.
#[derive(Deserialize, Default)]
pub(crate) struct StageRow {
    #[serde(default)]
    pub number: Fact,
    #[serde(default)]
    pub title: Fact,
}

/// `live/running.json`, read for the server: the cycles it says are running.
#[derive(Deserialize, Default)]
pub(crate) struct Running {
    #[serde(default)]
    pub cycles: Many<CycleRow>,
}

/// One cycle of the running file: the issue it runs, whether it runs, the
/// store's start its id is built from, and the step and status word the
/// dashboard gives it.
#[derive(Deserialize, Default)]
pub(crate) struct CycleRow {
    #[serde(default)]
    pub issue: Fact,
    #[serde(default)]
    pub running: Loose<bool>,
    #[serde(rename = "startedAt", default)]
    pub started_at: Fact,
    #[serde(default)]
    pub step: Fact,
    #[serde(default)]
    pub status: Fact,
}

/// `live/health.json`, read for the server: the issues of the planning check.
#[derive(Deserialize, Default)]
pub(crate) struct Health {
    #[serde(default)]
    pub checks: Loose<Checks>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Checks {
    #[serde(default)]
    pub plans: Many<Planned>,
}

#[derive(Deserialize, Default)]
pub(crate) struct Planned {
    #[serde(default)]
    pub issue: Fact,
}

/// A published file as `live` read it.
pub(crate) struct Published<T> {
    pub read: T,
    /// Why `read` is empty when the file did not say so itself.
    pub unread: Option<BadSource>,
}

/// A published file, read and typed: a file the host has not written reads as
/// the empty reading, and a field of another type than the one named reads as
/// nothing - what indexing a document gave for any shape this file is not. A
/// file that is there and cannot be read or parsed is the tool's error: "I
/// could not look" is never answered as "it is not listed".
pub(crate) fn live<T: serde::de::DeserializeOwned + Default>(
    dirs: &Dirs,
    file: &'static str,
) -> Result<Published<T>, ReadError> {
    match std::fs::metadata(dirs.live.join(file)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Published {
            read: T::default(),
            unread: Some(BadSource::live(file, Fault::Missing)),
        }),
        _ => tools::read(&dirs.live, file).map(|v| Published {
            unread: (!v.is_object()).then(|| BadSource::live(file, Fault::NotObject)),
            read: serde_json::from_value(v).unwrap_or_default(),
        }),
    }
}

/// The links of the repository the published status names.
fn linker(dirs: &Dirs) -> Result<Linker, ReadError> {
    let status = live::<Status>(dirs, "status.json")?.read;
    Ok(Linker::of(
        dirs.links,
        status.repo.get().map(String::as_str),
    ))
}

fn session_links(links: &Linker, s: &Session) -> (Option<String>, Option<String>) {
    match s.count("issue") {
        Some(n) => (links.issue(n), s.count("change").and_then(|p| links.pr(p))),
        None => (None, None),
    }
}

fn one_of(args: &Args, key: &'static str, allowed: &[&str]) -> Result<Option<String>, ReadError> {
    match args.get(key) {
        Arg::Absent => Ok(None),
        Arg::Text(s) if allowed.contains(&s) => Ok(Some(s.to_string())),
        _ => Err(error::one_of(key, allowed)),
    }
}

fn open(dirs: &Dirs) -> Result<Snapshot, ReadError> {
    Snapshot::open(&dirs.sessions, tools::now())
}

/// What `factory_sessions` takes: the filters, each given or not, the most
/// sessions of a page and the session the page comes after.
#[derive(Debug)]
pub struct ListArgs {
    outcome: Option<String>,
    kind: Option<String>,
    how: Option<String>,
    failure_kind: Option<String>,
    tehas: Option<String>,
    rukas: Option<String>,
    /// The image id's hex, without `sha256:`.
    image: Option<String>,
    issue: Option<i64>,
    limit: usize,
    before: Option<String>,
}

impl ListArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        let outcome = one_of(args, "outcome", &OUTCOMES)?;
        let kind = one_of(args, "kind", &KINDS)?;
        let how = one_of(args, "how", &HOWS)?;
        let failure_kind = word(args, "failureKind")?;
        let tehas = word(args, "tehasVersion")?;
        let rukas = word(args, "rukasVersion")?;
        let image = match args.get("image") {
            Arg::Absent => None,
            Arg::Text(s) if IMAGE.is_match(s) => {
                Some(s.strip_prefix("sha256:").unwrap_or(s).to_string())
            }
            _ => {
                return Err(error::value(
                    "image",
                    "is an image id sha256:<hex>, or 12 to 64 of its hex",
                ))
            }
        };
        let issue = match args.get("issue") {
            Arg::Absent => None,
            v => Some(i64::from(tools::issue_arg("issue", &v)?)),
        };
        let limit = match args.get("limit") {
            Arg::Absent => DEFAULT_LIMIT,
            v => v
                .whole()
                .filter(|n| (1..=MAX_LIMIT).contains(n))
                .ok_or_else(|| error::range("limit", MAX_LIMIT))?,
        } as usize;
        let before = match args.get("before") {
            Arg::Absent => None,
            Arg::Text(s) if ID.is_match(s) => Some(s.to_string()),
            _ => return Err(error::value("before", "is a session id")),
        };
        Ok(ListArgs {
            outcome,
            kind,
            how,
            failure_kind,
            tehas,
            rukas,
            image,
            issue,
            limit,
            before,
        })
    }
}

/// The answer of `factory_sessions`: the window, its page of summaries and
/// where the next page begins. A summary's keys are the contract's, named by
/// `tehas_core::snapshot`, so its rows stay documents copied field by field.
#[derive(Serialize)]
pub(crate) struct ListAnswer {
    days: i64,
    stale: bool,
    sessions: Vec<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<Value>,
    #[serde(rename = "leftOut", skip_serializing_if = "Option::is_none")]
    left_out: Option<u64>,
}

impl From<ListAnswer> for Map<String, Value> {
    fn from(answer: ListAnswer) -> Self {
        serde_json::to_value(answer)
            .expect("an answer serialises")
            .as_object()
            .expect("an answer is an object")
            .clone()
    }
}

/// The links that the tools give of `dirs`, or those of the read interface.
type Linking = fn(&Dirs) -> Result<Linker, ReadError>;

fn kept(dirs: &Dirs) -> Result<Linker, ReadError> {
    Ok(Linker::kept(dirs))
}

pub(crate) fn list(dirs: &Dirs, asked: &ListArgs) -> Result<ListAnswer, ReadError> {
    list_by(dirs, asked, linker, None)
}

/// The list of the read interface, with the links that the host made. A run that does
/// not fit `own`, its schema there, is left out and counted, as one that misfits the
/// tool's.
pub(crate) fn read_list(
    dirs: &Dirs,
    asked: &ListArgs,
    own: &Schema,
) -> Result<ListAnswer, ReadError> {
    list_by(dirs, asked, kept, Some(own))
}

fn list_by(
    dirs: &Dirs,
    asked: &ListArgs,
    linking: Linking,
    own: Option<&Schema>,
) -> Result<ListAnswer, ReadError> {
    let ListArgs {
        outcome,
        kind,
        how,
        failure_kind,
        tehas,
        rukas,
        image,
        issue,
        limit,
        before,
    } = asked;
    let (limit, before) = (*limit, before.as_deref());
    let json_of = |f: &Scalar| serde_json::to_value(f).expect("a scalar serialises");

    let snap = open(dirs)?;
    let links = linking(dirs)?;
    let eq = |s: &Session, key: &str, want: &Option<String>| {
        want.as_deref().is_none_or(|w| s.text(key) == Some(w))
    };
    let item = summary_schema();
    let summary = |s: &Session| {
        let mut o = Map::new();
        for k in SUMMARY {
            if let Some(f) = s.field(k) {
                o.insert(k.to_string(), json_of(f));
            }
        }
        let (i, p) = session_links(&links, s);
        if let Some(v) = i {
            o.insert("issueUrl".into(), json!(v));
        }
        if let Some(v) = p {
            o.insert("prUrl".into(), json!(v));
        }
        Value::Object(o)
    };
    let mut passed = before.is_none();
    let mut found: Vec<Value> = Vec::new();
    let mut left_out = 0u64;
    // Those before the last run of the page. The next page begins after that
    // run, and counts the others.
    let mut of_page = 0u64;
    let mut runs = snap.sessions();
    while let Some(row) = runs.row() {
        let s = match row {
            Row::Run(s) => s,
            Row::Misfit(_) => {
                left_out += u64::from(passed);
                continue;
            }
        };
        if !passed {
            passed = s.text("id") == before;
            continue;
        }
        let keep = eq(&s, "outcome", outcome)
            && eq(&s, "kind", kind)
            && eq(&s, "how", how)
            && eq(&s, "failureKind", failure_kind)
            && eq(&s, "tehasVersion", tehas)
            && rukas.as_deref().is_none_or(|w| {
                s.text("rukasVersion") == Some(w) || s.text("rukasCommit") == Some(w)
            })
            && image.as_deref().is_none_or(|w| {
                s.text("image")
                    .and_then(|i| i.strip_prefix("sha256:"))
                    .is_some_and(|i| i.starts_with(w))
            })
            && issue.is_none_or(|n| s.count("issue") == Some(n));
        if !keep {
            continue;
        }
        let o = summary(&s);
        if crate::conform::check(&o, &item).is_err() || own.is_some_and(|own| !own.fits(&o)) {
            left_out += 1;
            continue;
        }
        found.push(o);
        if found.len() == limit {
            of_page = left_out;
        }
        if found.len() > limit {
            left_out = of_page;
            break;
        }
    }
    if !passed {
        return Err(runs.lacks(Absent::Before { days: snap.days }));
    }
    // What was read before a fault would look like all there is.
    runs.whole()?;
    let more = found.len() > limit;
    found.truncate(limit);
    let next = more
        .then(|| found.last().map(|s| s["id"].clone()))
        .flatten();

    Ok(ListAnswer {
        days: snap.days,
        stale: snap.stale,
        sessions: found,
        next,
        left_out: (left_out > 0).then_some(left_out),
    })
}

/// What `factory_session` takes: the id of one session.
#[derive(Debug)]
pub struct OneArgs {
    id: String,
}

impl OneArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        let id = args.get("id").text().ok_or_else(error::session_id_text)?;
        if !ID.is_match(id) {
            return Err(error::session_id());
        }
        Ok(OneArgs { id: id.to_string() })
    }
}

/// The answer of `factory_session`: the window and the one session. The
/// session's keys are the contract's, named by `tehas_core::snapshot`, so it
/// stays a document copied field by field.
#[derive(Serialize)]
pub(crate) struct SessionAnswer {
    stale: bool,
    session: Value,
}

impl From<SessionAnswer> for Map<String, Value> {
    fn from(answer: SessionAnswer) -> Self {
        serde_json::to_value(answer)
            .expect("an answer serialises")
            .as_object()
            .expect("an answer is an object")
            .clone()
    }
}

pub(crate) fn one(dirs: &Dirs, asked: &OneArgs) -> Result<SessionAnswer, ReadError> {
    one_by(dirs, asked, linker, || Ok::<_, ReadError>(()))
}

/// The run of the read interface, with the links that the host made. `turn` is
/// asked before each log that has to be masked for its size.
pub(crate) fn read_one<T, E: From<ReadError>>(
    dirs: &Dirs,
    asked: &OneArgs,
    turn: impl FnMut() -> Result<T, E>,
) -> Result<SessionAnswer, E> {
    one_by(dirs, asked, kept, turn)
}

fn one_by<T, E: From<ReadError>>(
    dirs: &Dirs,
    asked: &OneArgs,
    linking: Linking,
    turn: impl FnMut() -> Result<T, E>,
) -> Result<SessionAnswer, E> {
    let json_of = |f: &Scalar| serde_json::to_value(f).expect("a scalar serialises");
    let id = asked.id.as_str();
    let snap = open(dirs)?;
    let raw = find(&snap, id)?;
    let mut s = Map::new();
    for (k, _, _) in FIELDS {
        if let Some(f) = raw.field(k) {
            s.insert(k.to_string(), json_of(f));
        }
    }
    // The three lists of the session, each element copied with its named keys,
    // as `pick` copied them: a key the line holds as an object, an array or
    // null is left out, and one of another scalar type travels to the check.
    let step_keys: Vec<&str> = STEP.iter().map(|f| f.0).collect();
    let role_keys: Vec<&str> = ROLE.iter().map(|f| f.0).collect();
    for (key, named, rows) in [
        ("steps", &step_keys[..], raw.steps()),
        ("roles", &role_keys[..], raw.roles()),
        ("filed", &["issue", "url"][..], raw.filed()),
    ] {
        if let Some(rows) = rows {
            let a: Vec<Value> = rows
                .iter()
                .map(|row| {
                    let mut o = Map::new();
                    for k in named {
                        if let Some(f) = row.get(*k) {
                            o.insert((*k).to_string(), json_of(f));
                        }
                    }
                    Value::Object(o)
                })
                .collect();
            s.insert(key.to_string(), Value::Array(a));
        }
    }
    let Sizes { served, left_out } = logs::sizes(dirs, &raw, turn)?;
    let logs: Vec<Value> = served
        .into_iter()
        .map(|(word, size)| json!({"file": word, "bytes": size}))
        .collect();
    s.insert("logs".into(), Value::Array(logs));
    if left_out > 0 {
        s.insert("logsLeftOut".into(), json!(left_out));
    }
    let (i, p) = session_links(&linking(dirs)?, &raw);
    if let Some(v) = i {
        s.insert("issueUrl".into(), json!(v));
    }
    if let Some(v) = p {
        s.insert("prUrl".into(), json!(v));
    }
    let s = Value::Object(s);
    crate::conform::check(&s, &session_schema()).map_err(|why| {
        SourceFile::Runs.bad(Fault::RunShape {
            id: id.to_string(),
            why,
        })
    })?;
    Ok(SessionAnswer {
        stale: snap.stale,
        session: s,
    })
}

#[derive(Default)]
struct Pair {
    built: Option<String>,
    runs: u64,
    outcomes: BTreeMap<String, u64>,
    outcomes_unknown: u64,
    kinds: BTreeMap<String, u64>,
    causes: BTreeMap<(String, Option<String>), Cause>,
}

#[derive(Default)]
struct Cause {
    n: u64,
    issues: Vec<i64>,
}

/// What `factory_failures` takes: whether to group by image, and the one
/// rukas version to count.
#[derive(Debug)]
pub struct FailuresArgs {
    by_image: bool,
    only: Option<String>,
}

impl FailuresArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        let by_image = one_of(args, "by", &GROUPS)?.as_deref() == Some("image");
        let only = word(args, "rukasVersion")?;
        Ok(FailuresArgs { by_image, only })
    }
}

/// One cause of the failures, with the issues it names.
#[derive(Serialize)]
struct CauseAnswer {
    cause: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    n: u64,
    issues: Vec<String>,
}

/// One version pair, or one image, of the failures answer.
#[derive(Serialize)]
struct VersionAnswer {
    #[serde(rename = "tehasVersion", skip_serializing_if = "Option::is_none")]
    tehas_version: Option<String>,
    #[serde(rename = "rukasVersion", skip_serializing_if = "Option::is_none")]
    rukas_version: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    image: String,
    #[serde(rename = "imageBuilt", skip_serializing_if = "Option::is_none")]
    image_built: Option<String>,
    runs: u64,
    outcomes: BTreeMap<String, u64>,
    #[serde(rename = "outcomesUnknown")]
    outcomes_unknown: u64,
    #[serde(rename = "failureKinds")]
    failure_kinds: BTreeMap<String, u64>,
    causes: Vec<CauseAnswer>,
}

/// The answer of `factory_failures`: the window and the groups, newest story
/// first, each its own counts.
#[derive(Serialize)]
pub(crate) struct FailuresAnswer {
    days: i64,
    stale: bool,
    versions: Vec<VersionAnswer>,
}

impl From<FailuresAnswer> for Map<String, Value> {
    fn from(answer: FailuresAnswer) -> Self {
        serde_json::to_value(answer)
            .expect("an answer serialises")
            .as_object()
            .expect("an answer is an object")
            .clone()
    }
}

pub(crate) fn failures(dirs: &Dirs, asked: &FailuresArgs) -> Result<FailuresAnswer, ReadError> {
    let (by_image, only) = (asked.by_image, &asked.only);
    let snap = open(dirs)?;
    let links = linker(dirs)?;
    let mut pairs: BTreeMap<(Option<String>, Option<String>, String), Pair> = BTreeMap::new();
    let mut runs = snap.sessions();
    for s in runs.by_ref().filter(|s| s.text("kind") == Some("work")) {
        let text = |k: &str| s.text(k).map(str::to_string);
        if only.as_deref().is_some_and(|w| {
            text("rukasVersion").as_deref() != Some(w) && text("rukasCommit").as_deref() != Some(w)
        }) {
            continue;
        }
        let named = |k: &str| text(k).filter(|v| !v.is_empty());
        let tehas = named("tehasVersion");
        let rukas = named("rukasVersion").or_else(|| named("rukasCommit"));
        let image = match by_image {
            true => text("image").unwrap_or_default(),
            false => String::new(),
        };
        let p = pairs.entry((tehas, rukas, image)).or_default();
        if by_image && p.built.is_none() {
            p.built = text("imageBuilt");
        }
        p.runs += 1;
        match text("outcome").filter(|o| OUTCOMES.contains(&o.as_str())) {
            Some(o) => *p.outcomes.entry(o).or_default() += 1,
            None => p.outcomes_unknown += 1,
        }
        let kind = text("failureKind");
        if let Some(k) = &kind {
            *p.kinds.entry(k.clone()).or_default() += 1;
        }
        if let Some(cause) = text("failureCause") {
            let c = p.causes.entry((cause, kind)).or_default();
            c.n += 1;
            if let Some(i) = s.count("issue") {
                if c.issues.len() < CAUSE_ISSUES && !c.issues.contains(&i) {
                    c.issues.push(i);
                }
            }
        }
    }
    runs.whole()?;
    let mut ordered: Vec<_> = pairs.into_iter().collect();
    ordered.sort_by_key(|((t, r, _), p)| (t.is_none() || r.is_none(), std::cmp::Reverse(p.runs)));
    let versions: Vec<VersionAnswer> = ordered
        .into_iter()
        .map(|((tehas, rukas, image), p)| {
            let mut causes: Vec<_> = p.causes.into_iter().collect();
            causes.sort_by_key(|a| std::cmp::Reverse(a.1.n));
            let causes = causes
                .into_iter()
                .take(TOP_CAUSES)
                .map(|((cause, kind), c)| {
                    let issues: Vec<String> =
                        c.issues.iter().filter_map(|i| links.issue(*i)).collect();
                    CauseAnswer {
                        cause,
                        kind,
                        n: c.n,
                        issues,
                    }
                })
                .collect();
            VersionAnswer {
                tehas_version: tehas,
                rukas_version: rukas,
                image_built: if image.is_empty() { None } else { p.built },
                image,
                runs: p.runs,
                outcomes: p.outcomes,
                outcomes_unknown: p.outcomes_unknown,
                failure_kinds: p.kinds,
                causes,
            }
        })
        .collect();
    Ok(FailuresAnswer {
        days: snap.days,
        stale: snap.stale,
        versions,
    })
}

/// The stage lists of the dashboard, in the order `factory_issues` gives them.
pub(crate) const ISSUE_STAGES: [&str; 5] = [QUEUED, RUNNING, AWAITING, STOPPED, COMPLETED];

// The attempt's fields this tool copies as the snapshot gives them, as
// `SUMMARY` is for a summary: a name here that is not a field of the contract
// would answer nothing for it, so the tests check these names against it. Two
// more are named by `issue_spec` and put in by hand: `prUrl`, whose link the
// snapshot does not hold, and the session's own `id`, which `factory_sessions`
// gives and this answer leaves out to keep an attempt to its story.
pub const ATTEMPT_KEYS: [&str; 11] = [
    "kind",
    "attempt",
    "how",
    "started",
    "ended",
    "seconds",
    "outcome",
    "failedStep",
    "failureKind",
    "failureCause",
    "parkReason",
];

pub(crate) fn issue_spec() -> Spec {
    // `id` and `prUrl` are named by the schema and written here, so they are
    // named in the allowlist too: `pick` never sees either, as both come from
    // outside the record.
    let attempt = Spec::keys(&ATTEMPT_KEYS)
        .with("id", Spec::Keep)
        .with("prUrl", Spec::Keep);
    Spec::keys(&[
        "issue",
        "issueUrl",
        "stage",
        "title",
        "firstSeen",
        "lastSeen",
        "outcome",
    ])
    .with("running", Spec::keys(&["step", "status"]))
    .with("attempts", Spec::each(attempt))
}

/// What `factory_issue` takes: the issue's number.
#[derive(Debug)]
pub struct IssueArgs {
    issue: i64,
}

impl IssueArgs {
    pub(crate) fn read(args: &Args) -> Result<Self, ReadError> {
        let issue = i64::from(tools::issue_arg("issue", &args.get("issue"))?);
        Ok(IssueArgs { issue })
    }
}

/// The running cycle of the issue answer: its step and status, as the running
/// file writes them and the status vocabulary reads them.
#[derive(Serialize)]
struct RunningAnswer {
    #[serde(skip_serializing_if = "Option::is_none")]
    step: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    status: Option<Scalar>,
}

/// One issue's story: the stage the dashboard lists it under, the cycle that
/// owns it now, and its runs of the snapshot's window. The caller does not
/// join `factory_issues`, `factory_sessions` and `factory_session`. The
/// attempt rows are the contract's fields, so they stay documents.
#[derive(Serialize)]
pub(crate) struct IssueAnswer {
    issue: i64,
    #[serde(rename = "issueUrl", skip_serializing_if = "Option::is_none")]
    issue_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    stage: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    running: Option<RunningAnswer>,
    attempts: Vec<AttemptAnswer>,
    #[serde(rename = "firstSeen", skip_serializing_if = "Option::is_none")]
    first_seen: Option<Scalar>,
    #[serde(rename = "lastSeen", skip_serializing_if = "Option::is_none")]
    last_seen: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<Scalar>,
}

/// One run of an issue's story: the fields of `ATTEMPT_KEYS` as the snapshot
/// gives them, its `id`, and `prUrl`, the link of its pull request.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AttemptAnswer {
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attempt: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    how: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    ended: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    seconds: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    outcome: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failed_step: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_kind: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    failure_cause: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    park_reason: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<Scalar>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr_url: Option<Scalar>,
}

impl From<IssueAnswer> for Map<String, Value> {
    fn from(answer: IssueAnswer) -> Self {
        serde_json::to_value(answer)
            .expect("an answer serialises")
            .as_object()
            .expect("an answer is an object")
            .clone()
    }
}

pub(crate) fn issue(dirs: &Dirs, asked: &IssueArgs) -> Result<IssueAnswer, ReadError> {
    let issue = asked.issue;
    // The snapshot first: its header is the one file this tool must read, and
    // a host without it has nothing to answer with.
    let snap = open(dirs)?;
    let Published {
        read: status,
        unread,
    } = live::<Status>(dirs, "status.json")?;
    let links = Linker::of(dirs.links, status.repo.get().map(String::as_str));

    // The first list that holds the number, as the dashboard shows it. The
    // planning list is not in status.json: it gives a count, so the numbers
    // come from the poll's plans, as `factory_issues` takes them.
    let mut stage: Option<&'static str> = None;
    let mut title: Option<Scalar> = None;
    for name in ISSUE_STAGES {
        let row = status
            .stages
            .get(name)
            .into_iter()
            .flat_map(|m| m.list())
            .find(|r| r.number.count() == Some(issue));
        if let Some(r) = row {
            stage = Some(name);
            title = r.title.0.clone();
            break;
        }
    }
    let Published {
        read: running,
        unread: no_running,
    } = live::<Running>(dirs, "running.json")?;
    let mut unread = unread.or(no_running);
    let running_cycle = running
        .cycles
        .list()
        .iter()
        .find(|c| c.issue.count() == Some(issue));
    if stage.is_none() && running_cycle.is_none() {
        let health = live::<Health>(dirs, "health.json")?;
        unread = unread.or(health.unread);
        let planning = health.read.checks.into_inner().is_some_and(|c| {
            c.plans
                .list()
                .iter()
                .any(|p| p.issue.count() == Some(issue))
        });
        if planning {
            stage = Some("planning");
        }
    }
    // A row of the running file is the dashboard's own word for the issue:
    // its step and status are served whatever the stage, but only a cycle
    // that is running counts as the `running` stage.
    if stage.is_none() && running_cycle.is_some_and(|c| c.running.get() == Some(&true)) {
        stage = Some("running");
    }

    // The attempt's fields the answer copies, as the snapshot gives them, with
    // the two the answer writes: `prUrl`, whose link the snapshot does not
    // hold, is named here too so one of a hand-written line is no more served
    // than `pick` once served it, until the link replaces it.
    let mut runs = snap.sessions();
    let mut attempts: Vec<AttemptAnswer> = runs
        .by_ref()
        .filter(|s| s.count("issue") == Some(issue))
        .map(|s| {
            let f = |k: &str| s.field(k).cloned();
            let link = s.count("change").and_then(|p| links.pr(p));
            AttemptAnswer {
                kind: f("kind"),
                attempt: f("attempt"),
                how: f("how"),
                started: f("started"),
                ended: f("ended"),
                seconds: f("seconds"),
                outcome: f("outcome"),
                failed_step: f("failedStep"),
                failure_kind: f("failureKind"),
                failure_cause: f("failureCause"),
                park_reason: f("parkReason"),
                id: f("id"),
                pr_url: link.map(Scalar::Text).or_else(|| f("prUrl")),
            }
        })
        .collect();
    // The snapshot is newest first; the story reads oldest first.
    attempts.reverse();
    if stage.is_none() && attempts.is_empty() {
        // The dashboard lists it nowhere and it has not run in the window.
        let days = snap.days;
        return Err(runs.lacks(Absent::Story { issue, days }).unless(unread));
    }
    runs.whole()?;
    // The named fields copied as they are: an attempt holds only scalars, so
    // the field is the value or nothing, which is all `pick` with `true` made.
    let first_seen = attempts.first().and_then(|f| f.started.clone());
    let (last_seen, outcome) = match attempts.last() {
        Some(last) => (last.started.clone(), last.outcome.clone()),
        None => (None, None),
    };
    let running = running_cycle.map(|c| {
        let status = c.status.0.clone().map(|f| match f {
            Scalar::Text(w) => Scalar::Text(tehas_core::outcome::status(&w).to_string()),
            other => other,
        });
        RunningAnswer {
            step: c.step.0.clone(),
            status,
        }
    });
    let running = running.filter(|r| r.step.is_some() || r.status.is_some());
    Ok(IssueAnswer {
        issue,
        issue_url: links.issue(issue),
        stage,
        title: tools::title(title.as_ref().and_then(Scalar::text)),
        running,
        attempts,
        first_seen,
        last_seen,
        outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::{AttemptAnswer, ATTEMPT_KEYS};
    use crate::snapshot::Scalar;

    // The run of a story names the keys of `ATTEMPT_KEYS` with `id` and
    // `prUrl`, which the spec of `factory_issue` names too: a field the
    // struct adds or drops would be served or lost with no spec to say so.
    #[test]
    fn an_attempt_names_the_attempt_keys() {
        let w = || Some(Scalar::Flag(true));
        let full = AttemptAnswer {
            kind: w(),
            attempt: w(),
            how: w(),
            started: w(),
            ended: w(),
            seconds: w(),
            outcome: w(),
            failed_step: w(),
            failure_kind: w(),
            failure_cause: w(),
            park_reason: w(),
            id: w(),
            pr_url: w(),
        };
        let served = serde_json::to_value(full).expect("an attempt serialises");
        let mut keys: Vec<&str> = served
            .as_object()
            .expect("an attempt is an object")
            .keys()
            .map(String::as_str)
            .collect();
        let mut want: Vec<&str> = ATTEMPT_KEYS.into_iter().chain(["id", "prUrl"]).collect();
        keys.sort_unstable();
        want.sort_unstable();
        assert_eq!(keys, want);
    }
}
