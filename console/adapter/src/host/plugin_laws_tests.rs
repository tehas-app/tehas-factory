//! The ports' laws over the GitHub adapter plugin
//! (#3326): the adapter host serves the plugin's component on its sockets,
//! every request of the component goes through the host's own gate, and
//! the gate's wire is answered from the plugin's recorded GitHub
//! exchanges, read only. Every law of `tehas_ports::laws` is asked through
//! the served socket, one test per law group. No recorded sample is asked:
//! the sample files left the factory in the opening of v2.2.0-alpha.13
//! (see the note where their tests stood), and the samples' rows of
//! `NOT_RUN` are kept only as rows. The harness is a test module of the
//! host, beside its replay law, so it can build the host's own data of a
//! pass over a wire of its own and still serve it over the host's
//! sockets, with nothing of the host made public for it.
//!
//! The component is not built here. `TEHAS_PLUGIN_ADAPTER_WASM` names it,
//! inside the plugin's release, whose `dist/routes.json` and
//! `dist/operations.json` the host loads beside it, against the documents,
//! the origins and the reach of the vetted entry the release ships in
//! `api/plugins-default`, as the host itself loads them; and
//! `TEHAS_PLUGIN_ADAPTER_RECORDED` names the plugin's `tests` directory,
//! which holds `recorded/` and `replay/exchanges.json`. The tests that need
//! them are ignored ones, so the gate needs neither and calls none of them
//! passed; scripts/plugin-laws.sh asks for them. Asked for with no component
//! named, each fails; with `TEHAS_PLUGIN_ADAPTER_REQUIRED` set, so it does
//! with no recordings named.
//! With one named, each test prints one `score|` line per law (pass, fail
//! with what the law saw, or not run with its reason and issue from the
//! one table `NOT_RUN`, only where the call that reason names is refused;
//! and the requests the component asked) and fails if any law it ran
//! failed. The replay's check of the recordings themselves prints one
//! `check|replay|` line per exchange, apart from the score. A group ends
//! with one `lines|` line, the count of its score lines. The table
//! holds the plugin's refusals, the host's missing words (the routes whose
//! variables the host does not fill yet, each call refused by the gate
//! with nothing sent) and the reads the plugin does not serve (each under
//! the issue of its row of the plugin's own list), each asserted to
//! refuse; the laws whose one request the recordings do not hold,
//! each asserted to miss exactly that request with nothing sent; and the
//! laws the recordings leave not run, each under the plugin's ticket,
//! run, and its line not run only where the law does not pass.
//!
//! The harness reads its variables in one place, [`named`], and every
//! test that reads them goes through it. Their 2.1 names,
//! `TEHAS_PLUGIN_GITHUB_WASM` and `TEHAS_PLUGIN_GITHUB_RECORDED`, are
//! read no more: set at all, with any value, either one fails every such
//! test with one line that names it and the name to set instead
//! ([`retired`]), so a person who still sets an old name gets no silent
//! skip. With no old name set, nothing changes.
//!
//! The host is served as an instance is: the host names the instance's
//! repository to the component at its opening, and the caller lends the
//! factory's token over the socket with each call, as core does, since
//! the plugin's own methods map asks that credential. A person is lent a
//! token for the opening of their handle alone. Where the shipped table
//! names no methods, as older releases did, the harness's own map
//! (`METHODS`) is set in it. One table and one served host stand for each
//! repository a law names.
//!
//! A request the gate lets out is answered by the exchange of the
//! recordings it equals whole: origin, method, path, query, and the body
//! the host sends, its persisted text held to the exchange's sha256 and
//! set aside. Any other is answered unavailable, nothing sent, and its
//! line is kept as a miss; a request the gate refuses or holds is kept
//! with the gate's reason. Nothing reaches a network. The recordings
//! cannot change, so a law that moves the site between its reads (a
//! rename, a move, a push) runs with that step left out.

use std::cell::Cell;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::fs;
use std::num::{NonZeroU32, NonZeroU64};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use tehas_adapter_api::bindings::tehas::adapter::{
    blobs as wb, http as wh, log as wl, outcome as w,
};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::http::wire::{Decision, Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::operator::Unreached;
use tehas_adapter_api::site::{AdapterSite, Lender};
use tehas_adapter_api::sockets::Socket;
use tehas_adapter_api::Adapter;
use tehas_core::plugin::dist::{operations, routes};
use tehas_ports::laws::{self, Law};
use tehas_ports::*;
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store};

use super::{live_calls_lock, Data, FromEntry, Table};
use crate::config::Config;
use crate::peer::Peer;

const C: Caller = Caller::new("test.plugin");

/// The variable naming the component.
const WASM: &str = "TEHAS_PLUGIN_ADAPTER_WASM";
/// The variable naming the plugin's `tests` directory.
const RECORDED: &str = "TEHAS_PLUGIN_ADAPTER_RECORDED";
/// The variable that, set and not empty, makes a missing component or
/// recordings a fault: a run meant to test may not pass on nothing.
const REQUIRED: &str = "TEHAS_PLUGIN_ADAPTER_REQUIRED";
/// The 2.1 names of the two variables, each with the name it became.
/// They are kept here for [`retired`] alone: a person may still set them.
const RETIRED: [(&str, &str); 2] = [
    ("TEHAS_PLUGIN_GITHUB_WASM", WASM),
    ("TEHAS_PLUGIN_GITHUB_RECORDED", RECORDED),
];

/// The refusal of the old names, given which names the environment sets
/// (set at all, any value): one line naming each old name set and the
/// name to set instead, or `None` with no old name set.
fn retired(set: impl Fn(&str) -> bool) -> Option<String> {
    let why: Vec<String> = RETIRED
        .iter()
        .filter(|(old, _)| set(old))
        .map(|(old, new)| format!("{old} is no longer read: set {new}"))
        .collect();
    (!why.is_empty()).then(|| why.join("; "))
}

/// Held by [`the_harness_refuses_every_old_name_in_the_real_environment`]
/// for its whole run, while it sets the old names in the process's
/// environment, and by every other read of [`named`] for that read.
static REAL_ENVIRONMENT: Mutex<()> = Mutex::new(());

thread_local! {
    /// Set on the thread of the law that holds [`REAL_ENVIRONMENT`]: the
    /// entry points it calls read [`named`] on that thread without taking
    /// the lock again, which would wait on itself.
    static WALKING: Cell<bool> = const { Cell::new(false) };
}

/// The project the recordings were taken against.
const PROJECT: &str = "acme/widget";
/// The project of the recorded releases.
const RELEASES: &str = "tehas-app/tehas-rec-releases";

/// The harness's own `methods` map, set beside the plugin's route table
/// as it ships: each read the plugin serves at this release (its
/// `SERVED_READS`), by the shim's name of the port method it answers, on
/// the operations of its routes. Each asks no credential and makes no
/// write, and a read writes nothing. It fills in only for a table that
/// ships no `methods` of its own: a table that does (rc.1 does) is read
/// by its own map, and the harness lends the factory's token as core
/// does ([`Lent`]).
const METHODS: [(&str, &[&str]); 30] = [
    ("identity.me", &["Viewer"]),
    ("tickets.notes", &["tickets.notes"]),
    ("tickets.history", &["IssueEvents"]),
    ("tickets.blockers", &["IssueBlockersCounted"]),
    ("tickets.parts", &["IssuePartsCounted"]),
    ("tickets.recent", &["SearchIssues"]),
    ("tickets.search", &["SearchIssues"]),
    ("tickets.closed_since", &["ClosedSince"]),
    ("tickets.kinds", &["IssueTypes"]),
    ("tickets.marks", &["LabelsWithIds"]),
    ("tickets.list", &["IssueList"]),
    ("tickets.count", &["SearchCount"]),
    ("tickets.several", &["IssuesWithClosers"]),
    ("tickets.several_with_closers", &["IssuesWithClosers"]),
    ("blueprints.search", &["SearchIssues"]),
    ("blueprints.body_edits", &["BodiesHistory"]),
    ("blueprints.body_edits_of", &["BodiesHistory"]),
    ("blueprints.body_edits_together", &["BodiesHistory"]),
    ("board.open_work", &["OpenWorkCounted"]),
    ("board.as_blockers", &["ItemsWithState"]),
    ("board.open_changes", &["BoardPulls", "BoardPullsFiles"]),
    ("code-host.branch", &["Branch"]),
    ("code-host.resolve_tag", &["OneTag"]),
    ("code-host.tags", &["Tags"]),
    ("code-host.branch_checks", &["BranchChecks"]),
    ("code-host.releases", &["code_host.releases"]),
    ("code-host.changed_files", &["BoardMoreFiles"]),
    (
        "code-host.changes",
        &[
            "PullsList",
            "PullsListViewer",
            "PullsByNumber",
            "PullsByNumberViewer",
        ],
    ),
    ("code-host.activity", &["PullEvents"]),
    // The delta's REST comment list carries no operation: the change
    // read's REST pages are not listed for its methods either.
    ("code-host.delta", &["DeltaPulls", "ChangeComments"]),
];

/// The line each set of scores begins with: the map is the harness's own.
const MAP_LINE: &str = "score|map|the harness's own methods map, credential none (the plugin's own map is a later release)";

// The recordings.

/// The form of one recording, as the plugin's recorded transport reads it.
#[derive(Clone, Copy, Debug)]
enum Form {
    /// The body alone, of a 200.
    Body,
    /// Status line, headers, blank line, body.
    Http,
}

/// A request as the wire is handed it, keyed whole: the origin's id, the
/// method, the path and the query as sent, and the body as JSON, with the
/// sha256 of the persisted text the host sent in it set aside.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    origin: String,
    method: String,
    path: String,
    query: String,
    body: Option<serde_json::Value>,
    text: Option<String>,
}

impl Asked {
    /// The key of a request the gate let out.
    fn of(out: &Outgoing<'_>) -> Asked {
        let mut text = None;
        let body = out.body.map(|bytes| {
            let mut body = serde_json::from_slice(bytes).unwrap_or_else(|_| {
                serde_json::Value::String(String::from_utf8_lossy(bytes).to_string())
            });
            if let Some(serde_json::Value::String(t)) =
                body.as_object_mut().and_then(|o| o.remove("query"))
            {
                text = Some(tehas_core::sum::sha256_hex(t.as_bytes()));
            }
            body
        });
        Asked {
            origin: out.origin.to_string(),
            method: out.method.to_string(),
            path: out.url.path().to_string(),
            query: out.url.query().unwrap_or_default().to_string(),
            body,
            text,
        }
    }

    /// The request as a score line shows it: the body's operation alone,
    /// or the whole body where `whole`.
    fn shown(&self, whole: bool) -> String {
        let mut line = format!("{} {} {}", self.method, self.origin, self.path);
        if !self.query.is_empty() {
            let _ = write!(line, "?{}", self.query);
        }
        match &self.body {
            Some(b) if whole => {
                let _ = write!(line, " {b}");
            }
            Some(b) => {
                let name = b.get("operationName").and_then(|n| n.as_str());
                let _ = write!(line, " {}", name.unwrap_or("(body)"));
            }
            None => {}
        }
        line
    }
}

/// One exchange of the recordings: the request it answers, and where its
/// answer is.
struct Exchange {
    asked: Asked,
    /// The route it is a call of, by its operation, the instance it was
    /// called for, `owner/name`, and its arguments.
    operation: String,
    instance: String,
    arguments: Vec<(String, String)>,
    recording: String,
    form: Form,
}

/// Every exchange the recordings list, and where they are: only the
/// exchanges of `exchanges.json` answer, each its own request alone.
struct Book {
    root: Option<PathBuf>,
    exchanges: Vec<Exchange>,
    /// The recordings that the plugin composed of others, by its own word.
    composed: Vec<String>,
}

/// What a score line says behind a request that such an answer answered: the
/// site never gave it, so a law that stands on it proves nothing there.
const COMPOSED: &str = "(composed, not recorded)";

/// The recordings under `root` that its PROVENANCE calls composed, in rows of
/// `<name> = <file>: composed, not recorded: <why>`.
fn composed_in(root: &Path) -> Vec<String> {
    let said = fs::read_to_string(root.join("PROVENANCE")).unwrap_or_default();
    said.lines()
        .filter_map(|l| {
            l.split_once(" = ")?
                .1
                .split_once(": composed, not recorded")
        })
        .map(|(file, _)| file.to_string())
        .collect()
}

impl Book {
    fn open(tests: Option<PathBuf>) -> Book {
        let mut exchanges = Vec::new();
        if let Some(tests) = &tests {
            let at = tests.join("replay/exchanges.json");
            let text = fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            let all: serde_json::Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            for x in all["exchanges"].as_array().expect("an exchanges list") {
                let s = |v: &serde_json::Value| v.as_str().expect("text").to_string();
                let form = match x["form"].as_str() {
                    Some("http") => Form::Http,
                    _ => Form::Body,
                };
                let body = x.get("body").filter(|b| !b.is_null()).cloned();
                let word = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
                let arguments = x["arguments"].as_array().map_or_else(Vec::new, |a| {
                    a.iter().map(|p| (word(&p[0]), word(&p[1]))).collect()
                });
                exchanges.push(Exchange {
                    asked: Asked {
                        origin: s(&x["outbound"]["origin"]),
                        method: s(&x["outbound"]["method"]),
                        path: s(&x["sent"]["path"]),
                        query: s(&x["sent"]["query"]),
                        body,
                        text: x["query_sha256"].as_str().map(str::to_string),
                    },
                    operation: word(&x["operation"]),
                    instance: format!(
                        "{}/{}",
                        word(&x["instance"]["owner"]),
                        word(&x["instance"]["repo"])
                    ),
                    arguments,
                    recording: s(&x["recording"]),
                    form,
                });
            }
        }
        let root = tests.map(|t| t.join("recorded"));
        let composed = root.as_deref().map(composed_in).unwrap_or_default();
        Book {
            root,
            exchanges,
            composed,
        }
    }

    /// The words behind a request that a composed answer at `at` answered.
    fn words(&self, at: &Path) -> String {
        match self.composed.iter().any(|file| at.ends_with(file)) {
            true => format!(" {COMPOSED}"),
            false => String::new(),
        }
    }

    /// The recording of the exchange that equals `asked` whole.
    fn find(&self, asked: &Asked) -> Option<(PathBuf, Form)> {
        let root = self.root.as_ref()?;
        let x = self.exchanges.iter().find(|x| x.asked == *asked)?;
        Some((root.join(&x.recording), x.form))
    }
}

/// The id and the time `time` that the book's answer to the route
/// `operation` for `repository` and the number `no`, any query, gives its
/// item whose text is `body`: what the site gave it when the answer was
/// captured. None where the book holds no such answer or item, or the
/// item no id or time.
// No filter by GET: an operation names one route of one method, and both routes asked are reads.
fn recorded_item(
    book: &Book,
    (operation, repository, no): (&str, &str, u64),
    body: &str,
    time: &str,
) -> Option<(u64, At)> {
    let root = book.root.as_ref()?;
    let number = ("number".to_string(), no.to_string());
    let x = book.exchanges.iter().find(|x| {
        x.operation == operation && x.instance == repository && x.arguments.contains(&number)
    })?;
    let answer = answer_of(&root.join(&x.recording), x.form);
    let items: serde_json::Value = serde_json::from_slice(&answer.body).ok()?;
    let item = items.as_array()?.iter().find(|i| i["body"] == body)?;
    let at = tehas_ports::events::rfc3339::read(item[time].as_str()?)?;
    Some((item["id"].as_u64()?, at))
}

/// The text the site gave the ticket `no` of `repository` in the book's
/// answers to the ticket search, the read a search hit comes from: a
/// digest carries no text, and the book holds no read of the ticket
/// itself for every hit. None where no search answer holds the ticket
/// with a text.
fn recorded_text(book: &Book, repository: &str, no: u64) -> Option<String> {
    let root = book.root.as_ref()?;
    book.exchanges
        .iter()
        .filter(|x| x.operation == "SearchIssues" && x.instance == repository)
        .find_map(|x| {
            let answer = answer_of(&root.join(&x.recording), x.form);
            let mut left: Vec<serde_json::Value> = vec![serde_json::from_slice(&answer.body).ok()?];
            while let Some(v) = left.pop() {
                match v {
                    serde_json::Value::Object(mut o) => {
                        let body = o.get("body").and_then(|b| b.as_str()).map(str::to_string);
                        if o.get("number").and_then(|n| n.as_u64()) == Some(no) && body.is_some() {
                            return body;
                        }
                        left.extend(std::mem::take(&mut o).into_iter().map(|(_, v)| v));
                    }
                    serde_json::Value::Array(a) => left.extend(a),
                    _ => {}
                }
            }
            None
        })
}

/// A ticket's text is read from the book's search answers by its project
/// and number; another project, a number no answer holds, or an answer
/// of another route reads as none.
#[test]
fn a_recorded_text_is_read_by_its_number() {
    let dir = temp();
    let tests = dir.0.join("tests");
    fs::create_dir_all(tests.join("replay")).expect("replay");
    fs::create_dir_all(tests.join("recorded/r")).expect("recorded");
    let answer = r#"{"data":{"search":{"nodes":[
        {"number":4,"title":"Alpha","body":"first"},
        {"number":5,"title":"Notes","body":"the alpha docs"}]}}}"#;
    fs::write(tests.join("recorded/r/search.json"), answer).expect("search");
    let row = |operation: &str| {
        serde_json::json!({
            "operation": operation,
            "instance": {"owner": "acme", "repo": "widget"},
            "outbound": {"origin": "api", "method": "POST"},
            "sent": {"path": "/q", "query": ""},
            "recording": "r/search.json",
        })
    };
    let book = serde_json::json!({"exchanges": [row("SearchIssues")]});
    fs::write(tests.join("replay/exchanges.json"), book.to_string()).expect("book");
    let book = Book::open(Some(tests.clone()));
    assert_eq!(
        recorded_text(&book, PROJECT, 5).as_deref(),
        Some("the alpha docs")
    );
    assert_eq!(recorded_text(&book, PROJECT, 4).as_deref(), Some("first"));
    assert_eq!(recorded_text(&book, PROJECT, 6), None);
    assert_eq!(recorded_text(&book, RELEASES, 5), None);
    let other = serde_json::json!({"exchanges": [row("IssueList")]});
    fs::write(tests.join("replay/exchanges.json"), other.to_string()).expect("book");
    assert_eq!(recorded_text(&Book::open(Some(tests)), PROJECT, 5), None);
}

/// An answer that the plugin's PROVENANCE calls composed is named so where a
/// score line shows its request, and a recorded one is not.
#[test]
fn a_composed_answer_is_named_so() {
    let dir = temp();
    let tests = dir.0.join("tests");
    fs::create_dir_all(tests.join("replay")).expect("replay");
    fs::create_dir_all(tests.join("recorded")).expect("recorded");
    fs::write(tests.join("replay/exchanges.json"), r#"{"exchanges": []}"#).expect("book");
    let said = "a.source = b\nrecorded.text = r/text.json: composed, not recorded: of two\n\
                recorded.list = r/list.json: recorded once\n";
    fs::write(tests.join("recorded/PROVENANCE"), said).expect("provenance");
    let book = Book::open(Some(tests));
    let words = |file: &str| book.words(&dir.0.join("tests/recorded").join(file));
    assert_eq!(words("r/text.json"), format!(" {COMPOSED}"));
    assert_eq!(words("r/list.json"), "");
}

/// A review's id and time are read from the book's answer, by its route,
/// project and number, its text and its time field, in the body form and
/// the http form alike; another route, project or number, or a text or a
/// time the answer does not hold, reads as none.
#[test]
fn a_recorded_item_is_read_by_its_text() {
    let dir = temp();
    let tests = dir.0.join("tests");
    fs::create_dir_all(tests.join("replay")).expect("replay");
    fs::create_dir_all(tests.join("recorded/r")).expect("recorded");
    let answer = r#"[{"id":5,"body":"other","submitted_at":"2026-01-01T00:00:00Z"},
        {"id":4242,"body":"looks well done","submitted_at":"2026-12-22T10:11:12Z"}]"#;
    fs::write(tests.join("recorded/r/body.json"), answer).expect("body");
    let http = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\n\r\n{answer}");
    fs::write(tests.join("recorded/r/http"), http).expect("http");
    let row = |no: &str, recording: &str, form: &str| {
        serde_json::json!({
            "operation": "pulls.reviews",
            "instance": {"owner": "acme", "repo": "widget"},
            "arguments": [["number", no]],
            "outbound": {"origin": "api", "method": "GET"},
            "sent": {"path": format!("/{no}"), "query": "per_page=100&page=1"},
            "recording": recording,
            "form": form,
        })
    };
    let book = serde_json::json!({"exchanges": [
        row("21", "r/body.json", "body"),
        row("22", "r/http", "http"),
    ]});
    fs::write(tests.join("replay/exchanges.json"), book.to_string()).expect("book");
    let book = Book::open(Some(tests));
    let at = tehas_ports::events::rfc3339::read("2026-12-22T10:11:12Z").expect("a time");
    let read = |n, body, time| recorded_item(&book, ("pulls.reviews", PROJECT, n), body, time);
    assert_eq!(
        read(21, "looks well done", "submitted_at"),
        Some((4242, at))
    );
    assert_eq!(
        read(22, "looks well done", "submitted_at"),
        Some((4242, at))
    );
    assert_eq!(read(23, "looks well done", "submitted_at"), None);
    assert_eq!(read(21, "not said", "submitted_at"), None);
    assert_eq!(read(21, "looks well done", "created_at"), None);
    let other = recorded_item(
        &book,
        ("pulls.reviews", RELEASES, 21),
        "looks well done",
        "submitted_at",
    );
    assert_eq!(other, None);
    let notes = recorded_item(
        &book,
        ("pulls.review_comments", PROJECT, 21),
        "looks well done",
        "submitted_at",
    );
    assert_eq!(notes, None);
}

/// The answer a recording holds, as the wire hands it to the gate.
fn answer_of(at: &Path, form: Form) -> Incoming {
    let bytes = fs::read(at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    match form {
        Form::Body => Incoming {
            status: 200,
            headers: Vec::new(),
            body: bytes,
            peer: None,
        },
        Form::Http => {
            let split = bytes
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .unwrap_or(bytes.len());
            let head = String::from_utf8_lossy(&bytes[..split]).to_string();
            let mut lines = head.split("\r\n");
            let status = lines
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let headers = lines
                .filter_map(|l| l.split_once(':'))
                .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
                .collect();
            Incoming {
                status,
                headers,
                body: bytes.get(split + 4..).unwrap_or_default().to_vec(),
                peer: None,
            }
        }
    }
}

// The wire behind the host's gate.

/// The requests every host of a test asked, in order, as lines: the
/// wire's sends and the gate's refusals.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, line: String) {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).push(line);
    }

    fn len(&self) -> usize {
        self.0.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    fn since(&self, from: usize) -> Vec<String> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())[from..].to_vec()
    }
}

/// The site's clock, as the `date` of an answer whose recording names none.
type SiteClock = Arc<Mutex<&'static str>>;

/// A day after the recordings of the seeded repository, so that it has come
/// to rest: the deltas hold back what was touched less than a minute ago.
const AT_REST: &str = "Thu, 24 Dec 2026 00:00:00 GMT";

/// The gate's wire: a request the recordings hold is answered with the
/// recording, any other unavailable with nothing sent.
struct Recorded {
    book: Arc<Book>,
    sent: SiteClock,
    log: Log,
}

impl Wire for Recorded {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let asked = Asked::of(out);
        match self.book.find(&asked) {
            Some((at, form)) => {
                let words = self.book.words(&at);
                self.log.push(format!("hit {}{words}", asked.shown(false)));
                let mut answer = answer_of(&at, form);
                if !answer.headers.iter().any(|(name, _)| name == "date") {
                    let sent = *self.sent.lock().unwrap_or_else(|p| p.into_inner());
                    answer.headers.push(("date".to_string(), sent.to_string()));
                }
                Ok(answer)
            }
            None => {
                self.log.push(format!("miss {}", asked.shown(true)));
                Err(Fault::Unavailable(Sent::No))
            }
        }
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The store's data of one pass: the host's own, its gate sending through
/// [`Recorded`], and the log of what the gate refused or held.
struct Pass {
    data: Data,
    log: Log,
}

impl wh::Host for Pass {
    fn request(&mut self, req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        let mut named = format!("{} {} {}", req.method, req.origin, req.path);
        let body = req.body.as_deref();
        if let Some(b) = body.and_then(|b| serde_json::from_slice::<serde_json::Value>(b).ok()) {
            let op = b.get("operation").and_then(|o| o.as_str());
            let _ = write!(named, " {}", op.unwrap_or("(body)"));
        }
        let before = self.data.gate.records().len();
        let out = wh::Host::request(&mut self.data, req);
        let records = &self.data.gate.records()[before..];
        for r in records {
            let line = match r.decision {
                Decision::Refused(rule) => format!("refused {rule:?} {named}"),
                Decision::RefusedAfterSend(rule) => format!("refused after send {rule:?} {named}"),
                Decision::Held => format!("held {named}"),
                Decision::Answered | Decision::Failed(_) => continue,
            };
            self.log.push(line);
        }
        if let (true, Err(e)) = (records.is_empty(), &out) {
            self.log.push(format!("unsent {e:?} {named}"));
        }
        out
    }
}

/// A sink's request rides the data's streaming path, and its record is
/// logged as `request` logs its whole answer.
impl tehas_adapter_api::shim::Sinks for Pass {
    fn request_sink(
        &mut self,
        req: wh::Outbound,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<wh::Answer, wh::Error> {
        let named = format!("{} {} {}", req.method, req.origin, req.path);
        let before = self.data.gate.records().len();
        let out = tehas_adapter_api::shim::Sinks::request_sink(&mut self.data, req, limit, into);
        for r in &self.data.gate.records()[before..] {
            let line = match r.decision {
                Decision::Refused(rule) => format!("refused {rule:?} {named}"),
                Decision::RefusedAfterSend(rule) => format!("refused after send {rule:?} {named}"),
                Decision::Held => format!("held {named}"),
                Decision::Answered | Decision::Failed(_) => continue,
            };
            self.log.push(line);
        }
        if let (true, Err(e)) = (self.data.gate.records().len() == before, &out) {
            self.log.push(format!("unsent {e:?} {named}"));
        }
        out
    }
}

impl wb::Host for Pass {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.data, file, at, len)
    }
}

impl wl::Host for Pass {
    fn log(&mut self, line: String) {
        wl::Host::log(&mut self.data, line);
    }
}

impl Given for Pass {
    fn files(&mut self) -> &mut Files {
        self.data.files()
    }

    fn bounded(&mut self, end: At, call: Option<(&str, &dyn Fn(&str) -> Option<Vec<String>>)>) {
        self.data.bounded(end, call);
    }

    // `bounded_export` is not passed on: the host enters the credential
    // export on an adapter of its own data, never on this pass, and the
    // laws reach the console socket alone.

    fn owner(&mut self, bot: Option<NonZeroU64>) {
        self.data.owner(bot);
    }

    fn stranger(&mut self, bare: bool) {
        self.data.stranger(bare);
    }

    fn standing_read(
        &self,
        asked: &str,
        login: Option<&str>,
    ) -> Option<tehas_adapter_api::shim::StandingRead> {
        self.data.standing_read(asked, login)
    }

    fn made_request(&self) -> bool {
        self.data.made_request()
    }

    fn remote_hosts(&self) -> Vec<String> {
        self.data.remote_hosts()
    }

    fn ends_by(&self) -> Option<At> {
        self.data.ends_by()
    }
}

impl AsMut<dyn ResourceLimiter> for Pass {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        self.data.as_mut()
    }
}

// The served hosts.

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A socket directory, removed with the host; short, for the kernel's
/// limit on a socket's path.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp() -> Temp {
    let tmp = std::env::temp_dir();
    let root = if tmp.as_os_str().len() + 40 < 107 {
        tmp
    } else {
        PathBuf::from("/tmp")
    };
    let dir = root.join(format!(
        "pg-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a temporary directory");
    Temp(dir)
}

/// The engine, with its epoch ticker, the component and the linker of the
/// world's imports: compiled once for every test of the run.
type Compiled = (Engine, Arc<Component>, Arc<Linker<Pass>>);

fn compiled(wasm: &std::ffi::OsStr) -> &'static Compiled {
    static ONCE: OnceLock<Compiled> = OnceLock::new();
    ONCE.get_or_init(|| {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        config.epoch_interruption(true);
        config.wasm_custom_page_sizes(false);
        let engine = Engine::new(&config).expect("the engine starts");
        let tick = engine.clone();
        std::thread::spawn(move || loop {
            tick.increment_epoch();
            std::thread::sleep(tehas_adapter_api::shim::TICK);
        });
        let bytes = fs::read(wasm).expect("the component reads");
        let component = Component::new(&engine, bytes).expect("the component compiles");
        let mut linker = Linker::new(&engine);
        wh::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("http links");
        wb::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("blobs link");
        wl::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("log links");
        (engine, Arc::new(component), Arc::new(linker))
    })
}

/// The plugin's route table as it ships, beside the component, loaded by
/// the host for the instance whose repository is `repository`. Where the
/// shipped table names no methods the harness's own [`METHODS`] map is
/// set in it; where it names its own, as the newer releases do, those
/// words stand and the map stays out of their way.
fn table(dist: &Path, repository: &str) -> Table {
    let read = |name: &str| fs::read(dist.join(name));
    let shipped = read(routes::ROUTES).expect("the plugin's route table reads");
    let operations = read(operations::OPERATIONS).ok();
    load_shipped(&shipped, operations.as_deref(), repository)
        .unwrap_or_else(|why| panic!("the plugin's table does not load for {repository}: {why}"))
}

/// The plugin's route table `shipped` and its operations, loaded against
/// the shipped entry as the host loads them: its documents, its reach and
/// the origins it grants (`host.rs`, the entry's `origins`), never the
/// origins the table names for itself.
fn load_shipped(
    shipped: &[u8],
    operations: Option<&[u8]>,
    repository: &str,
) -> Result<Table, String> {
    let mut all: serde_json::Value =
        serde_json::from_slice(shipped).expect("the plugin's route table is JSON");
    let top = all.as_object_mut().expect("the route table is one object");
    if !top.contains_key("methods") {
        let methods: serde_json::Map<String, serde_json::Value> = METHODS
            .iter()
            .map(|(method, ops)| {
                let read =
                    serde_json::json!({"credential": "none", "writes": 0, "operations": ops});
                (method.to_string(), read)
            })
            .collect();
        top.insert("methods".to_string(), methods.into());
    }
    // The one edit the plugin's own file still owes the load laws, until
    // the pass that re-files it says so: the component gives the value of
    // a rest route's path, never the port call.
    let fixed = super::replay_tests::fix_component_words(&all.to_string());
    let entry = shipped_entry();
    let documents = entry
        .operations
        .as_ref()
        .expect("the shipped entry holds its operations");
    let origins = entry
        .origins
        .as_ref()
        .expect("the shipped entry grants its origins");
    let reach = entry
        .reach
        .as_ref()
        .expect("the shipped entry holds its reach");
    super::table_tests::load_at(
        &fixed,
        operations,
        documents,
        origins,
        reach,
        Some(repository),
    )
}

/// A route table naming an origin the shipped entry does not grant is
/// refused at its load, as the host refuses it; the same table with the
/// entry's own origins alone loads.
#[test]
fn an_origin_the_shipped_entry_does_not_grant_is_refused_at_load() {
    let granted: Vec<serde_json::Value> = shipped_entry()
        .origins
        .expect("the shipped entry grants its origins")
        .iter()
        .map(|o| {
            let credential = if o.credential { "factory" } else { "none" };
            serde_json::json!({"id": o.id, "host": o.host, "credential": credential})
        })
        .collect();
    // One route of the recorded table, as the schema asks one or more.
    let recorded: serde_json::Value =
        serde_json::from_str(super::replay_tests::ROUTES).expect("the recorded table is JSON");
    let route = recorded["routes"]
        .as_array()
        .expect("the recorded routes")
        .iter()
        .find(|r| r["operation"] == "tickets.notes")
        .expect("the recorded notes route")
        .clone();
    let table = |origins: &[serde_json::Value]| {
        serde_json::json!({"mapping": 1, "origins": origins, "routes": [route], "methods": {}})
            .to_string()
    };
    load_shipped(table(&granted).as_bytes(), None, PROJECT)
        .unwrap_or_else(|why| panic!("the entry's own origins load: {why}"));
    let mut more = granted;
    more.push(
        serde_json::json!({"id": "elsewhere", "host": "elsewhere.example", "credential": "none"}),
    );
    let Err(why) = load_shipped(table(&more).as_bytes(), None, PROJECT) else {
        panic!("an origin the entry does not grant is refused");
    };
    assert!(
        why.contains("elsewhere: an origin the vetted entry does not grant"),
        "{why}"
    );
}

/// The vetted entry the release ships for the adapter's plugin, read from
/// `api/plugins-default` by the pin as the host reads it: the plugin's
/// table loads against its documents and its reach, never a fixture's.
fn shipped_entry() -> tehas_core::plugin::vetted::Entry {
    let pin = tehas_core::features::AdapterPin::parse(super::Release::SHIPPED.pin)
        .expect("the release's pin parses");
    let defaults = tehas_core::plugin::vetted::parse_defaults(super::Release::SHIPPED.defaults)
        .expect("the release's defaults parse");
    tehas_core::plugin::vetted::default_adapter(&defaults, &pin)
        .expect("the release names its default adapter")
        .entry
        .clone()
}

/// The table of the staged setting: no routes, the origins of the
/// published table read from the dist beside the component, and the
/// instance's repository. The reads this setting's law drives are the
/// site's own exports, which the component answers of its site side
/// alone; the table's work here is to bind the host to the instance the
/// component names whole addresses for. The published route table is
/// what the rig laws hold to the entry, at the pin's commit; the staged
/// release may ride ahead of the pin, and a law of the component's own
/// naming stands aside from that hold (tehas-app/tehas-factory#5236).
fn instance_table(dist: &Path, repository: &str) -> Arc<Table> {
    use std::collections::BTreeMap;
    let routes = fs::read(dist.join(routes::ROUTES))
        .unwrap_or_else(|why| panic!("the staged route table does not read: {why}"));
    let text = String::from_utf8(routes).expect("the staged route table is text");
    let all: serde_json::Value =
        serde_json::from_str(&text).expect("the staged route table is JSON");
    let mut bare = all;
    let top = bare.as_object_mut().expect("one object");
    // The schema asks for routes, so the reads the site answers itself
    // stand in: none of them goes out, and none binds a taken word.
    let kept: Vec<serde_json::Value> = top["routes"]
        .as_array()
        .expect("the published routes")
        .iter()
        .filter(|r| {
            r["credential"].as_str() == Some("none")
                && !r["variables"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|x| x["source"].as_str() == Some("taken")))
        })
        .take(1)
        .cloned()
        .collect();
    assert!(!kept.is_empty(), "the published table reads no unbound row");
    top.insert("routes".to_string(), serde_json::Value::Array(kept));
    top.insert("methods".to_string(), serde_json::json!({}));
    let origins = super::replay_tests::provider_origins(&text);
    Table::load(
        bare.to_string().as_bytes(),
        None,
        &FromEntry {
            documents: &BTreeMap::new(),
            origins: &origins,
            reach: &super::pinworld_laws::tree_reach(),
        },
        Some(repository),
    )
    .unwrap_or_else(|why| panic!("the instance's table does not load for {repository}: {why}"))
    .into()
}

/// What every test of a run shares: the component, the plugin's release
/// it ships in, the recordings, and the log of the test's hosts.
struct Laws {
    wasm: std::ffi::OsString,
    dist: PathBuf,
    book: Arc<Book>,
    log: Log,
    /// Whether the setting stands on the staged release: the host is then
    /// bound by [`instance_table`], not by the harness's replay table.
    staged: bool,
    /// The site's clock over the book.
    sent: SiteClock,
    /// Where the answers of a written book are, while it is asked.
    _written: Option<Temp>,
}

/// The adapter host serving the plugin's component for one repository,
/// and the caller's site of the console's socket over it.
struct Served {
    _dir: Temp,
    site: Arc<dyn Site>,
    /// No law sets the record's word while the pass's connections read it.
    _share: live_calls_lock::Reading,
}

/// The value of the laws' variable `name`, read once here for every test:
/// [`named_in`] over the process's environment and nothing else. The read
/// takes [`REAL_ENVIRONMENT`], so under plain `cargo test`, where every
/// test is a thread of one process, no test reads while the law that sets
/// the old names walks; the walking law's own thread reads without it.
fn named(name: &str) -> Option<OsString> {
    let _read = (!WALKING.with(Cell::get)).then(|| {
        REAL_ENVIRONMENT
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    });
    named_in(name, |n| std::env::var_os(n))
}

/// The value of the laws' variable `name` in the environment `var` reads,
/// under the rule of [`REQUIRED`]. An old name set fails the test that
/// asks, with the line of [`retired`], before anything else is read.
fn named_in(name: &str, var: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    if let Some(why) = retired(|n| var(n).is_some()) {
        panic!("{why}");
    }
    let required = var(REQUIRED).is_some_and(|v| !v.is_empty());
    setting(name, var(name), required)
}

/// What the variable `name` gives: its value, `None` where it is unset and
/// the run does not require the laws, and a panic naming it where it does.
fn setting(
    name: &str,
    value: Option<std::ffi::OsString>,
    required: bool,
) -> Option<std::ffi::OsString> {
    match value {
        Some(v) => Some(v),
        None if required => panic!("{name} is not set, and {REQUIRED} asks the laws to run"),
        None => None,
    }
}

impl Laws {
    /// The laws' setting. The laws that take it are ignored ones: asked for
    /// with no component named, they fall.
    fn start() -> Laws {
        let wasm = named(WASM).unwrap_or_else(|| panic!("{WASM} names no component"));
        let tests = named(RECORDED).map(PathBuf::from);
        if tests.is_none() {
            eprintln!("{RECORDED} is not set: the replay answers no request");
        }
        let dist = Path::new(&wasm)
            .ancestors()
            .find(|d| d.join(routes::ROUTES).is_file())
            .unwrap_or_else(|| panic!("no {} beside the component", routes::ROUTES))
            .to_path_buf();
        Laws {
            wasm,
            dist,
            book: Arc::new(Book::open(tests)),
            log: Log::default(),
            staged: false,
            sent: Arc::new(Mutex::new(AT_REST)),
            _written: None,
        }
    }

    /// The setting of the laws over the staged release the pin names: the
    /// component at the staged directory's root, its route table and its
    /// operations in the dist beside it, as the pin-world rig takes its
    /// component.
    fn pinworld() -> Laws {
        let dir = super::pinworld_laws::staged();
        let wasm = dir.join("adapter.wasm");
        let dist = wasm
            .ancestors()
            .find(|d| d.join(routes::ROUTES).is_file())
            .unwrap_or_else(|| panic!("no {} beside the staged component", routes::ROUTES))
            .to_path_buf();
        Laws {
            wasm: wasm.into_os_string(),
            dist,
            book: Arc::new(Book::open(None)),
            log: Log::default(),
            staged: true,
            sent: Arc::new(Mutex::new(AT_REST)),
            _written: None,
        }
    }

    /// The same setting on a book written for the page law: the list `named`
    /// of tests/fixtures/delta/a-change-of-a-fork.json, with no comments.
    /// Change 2 is of a fork: the list gives fifty of its sixty links and the
    /// question for the rest has no answer. Asked for by its number, it has
    /// two links and gives both. Another change is `behind` it, or it is the
    /// `last` one.
    fn on_a_written_list(&self, named: &str) -> Laws {
        let written = include_str!("../../tests/fixtures/delta/a-change-of-a-fork.json");
        self.on_a_written_book(written, named)
    }

    /// The same setting on tests/fixtures/delta/touched-just-now.json, at
    /// ten past ten by the site's clock. Issue 2 was touched three seconds
    /// before it and change 2 one second, the others ten minutes.
    fn on_a_list_just_touched(&self) -> Laws {
        let written = include_str!("../../tests/fixtures/delta/touched-just-now.json");
        let laws = self.on_a_written_book(written, "touched");
        *laws.sent.lock().unwrap() = "Thu, 01 Jan 2026 10:10:00 GMT";
        laws
    }

    /// A minute after issue 2 was last touched.
    fn a_minute_on(&self) {
        *self.sent.lock().unwrap() = "Thu, 01 Jan 2026 10:10:57 GMT";
    }

    /// The same setting on the exchanges `named` of the fixture `written`.
    fn on_a_written_book(&self, written: &str, named: &str) -> Laws {
        let read = |text: &str| -> serde_json::Value { serde_json::from_str(text).expect("json") };
        let corpus = fs::read_to_string(self.dist.join(operations::OPERATIONS));
        let corpus = read(&corpus.expect("the operations"));
        let sums = corpus["operations"].as_array().expect("a list");
        let dir = temp();
        let mut exchanges = Vec::new();
        for x in read(written)[named].as_array().expect("a list") {
            let word = |name: &str| x[name].as_str().expect("a word").to_string();
            let recording = format!("{}.json", exchanges.len());
            fs::write(dir.0.join(&recording), x["answer"].to_string()).expect("written");
            let sum = sums.iter().find(|o| o["name"] == x["operation"]);
            exchanges.push(Exchange {
                asked: Asked {
                    origin: word("origin"),
                    method: word("method"),
                    path: word("path"),
                    query: word("query"),
                    body: Some(x["body"].clone()).filter(|b| !b.is_null()),
                    text: sum.and_then(|o| o["sha256"].as_str()).map(str::to_string),
                },
                operation: word("operation"),
                instance: PROJECT.to_string(),
                arguments: Vec::new(),
                recording,
                form: Form::Body,
            });
        }
        let root = Some(dir.0.clone());
        Laws {
            wasm: self.wasm.clone(),
            dist: self.dist.clone(),
            book: Arc::new(Book {
                root,
                exchanges,
                composed: Vec::new(),
            }),
            log: self.log.clone(),
            staged: self.staged,
            sent: Arc::new(Mutex::new(AT_REST)),
            _written: Some(dir),
        }
    }

    /// The host serving the component for `repository`, `owner/name`: one
    /// table, one gate per pass sending through the recordings. Its site
    /// pins no project id.
    fn serve(&self, repository: &str) -> Served {
        self.serve_pinned(repository, None)
    }

    /// As [`Laws::serve`], its site pinned to the project id `pin`, as
    /// core connects with the id on record: every write and push remote
    /// is held to a project of that id.
    fn serve_pinned(&self, repository: &str, pin: Option<ProjectId>) -> Served {
        let (engine, component, linker) = compiled(&self.wasm).clone();
        let table = if self.staged {
            instance_table(&self.dist, repository)
        } else {
            Arc::new(table(&self.dist, repository))
        };
        let dir = temp();
        let cfg = Config {
            id: "plugin".to_string(),
            sock_dir: dir.0.clone(),
            component: PathBuf::from(&self.wasm),
            run: dir.0.clone(),
            peer: Peer::Login {
                login_uid: rustix::process::getuid().as_raw(),
                login_name: "tehas-user".to_string(),
                group: "tehas-plugin".to_string(),
                group_gid: fs::metadata(&dir.0).expect("the directory").gid(),
            },
            group_text: String::new(),
            repo: Some(repository.to_string()),
            upstream: None,
            settings_row: false,
            agent: None,
        };
        let (book, log) = (self.book.clone(), self.log.clone());
        let sent = self.sent.clone();
        let repo = repository.to_string();
        let share = live_calls_lock::reading();
        let _threads = super::bind_and_serve_with(&cfg, move |desk: &Desk| {
            let wire = Recorded {
                book: book.clone(),
                sent: sent.clone(),
                log: log.clone(),
            };
            let data = Data::with_wire(
                "github",
                "plugin",
                Vec::new(),
                Some(table.clone()),
                Box::new(wire),
                &[],
                desk.clone(),
            );
            let made = data.map_err(|why| why.to_string()).and_then(|data| {
                let pass = Pass {
                    data,
                    log: log.clone(),
                };
                let store = Store::new(&engine, pass);
                Adapter::new(
                    store,
                    &component,
                    &linker,
                    Arc::new(SameItem),
                    None,
                    Arc::new(None),
                )
                .map_err(|why| why.to_string())
            });
            match made {
                Ok(adapter) => {
                    // The naming of the instance, as the host's own
                    // opening speaks it for every setting that names a
                    // repository: a copy that carries the naming export
                    // judges an address `here` only once it has heard it.
                    if let Some((owner, name)) = repo
                        .split_once('/')
                        .filter(|_| tehas_core::release::repo_ok(&repo))
                    {
                        Site::configure_instance(
                            &adapter,
                            &InstanceWords {
                                owner: owner.to_string(),
                                name: name.to_string(),
                            },
                        );
                    }
                    Arc::new(adapter) as Arc<dyn Site>
                }
                Err(why) => Arc::new(Unreached {
                    why: format!("the component does not answer: {why}"),
                }) as Arc<dyn Site>,
            }
        })
        .expect("the sockets bind");
        let lent = Arc::new(Lent::default());
        let site: Arc<dyn Site> =
            match AdapterSite::connect_lending(&dir.0, Socket::Console, Ok(pin), lent) {
                Ok(site) => Arc::new(site),
                Err(down) => Arc::new(Unreached { why: down.why }),
            };
        Served {
            _dir: dir,
            site,
            _share: share,
        }
    }
}

/// The caller's lender, as core lends over the socket: a factory token
/// for each call, since the plugin's own methods ask the factory's
/// credential and the gate holds a request that needs one and has none.
/// The recordings answer whatever it carries. A person is lent a token
/// for the opening of their handle alone, then none: they signed out.
#[derive(Default)]
struct Lent {
    person_asked: AtomicU32,
}

/// The end of a lent token: a day on, past any run's renewal window.
fn lent_until() -> At {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("a clock")
        .as_secs();
    At::new(i64::try_from(now).expect("a time") + 86_400)
}

impl Lender for Lent {
    fn lend(&self) -> Option<Token> {
        Some(Token::new(Secret::new("plugin-laws-token"), lent_until()))
    }

    fn person(&self, _key: &PersonKey) -> Option<PersonToken> {
        (self.person_asked.fetch_add(1, Ordering::Relaxed) == 0).then(|| PersonToken {
            token: Token::new(Secret::new("plugin-laws-person"), lent_until()),
            who: AccountId::new("plugin-laws-person"),
        })
    }
}

// The laws and samples not run.

/// Why a law or a sample is not run: the reason, and the issue that
/// brings it to run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Why {
    /// The plugin serves no facts: no document reads them.
    Facts,
    /// The plugin serves no checks: no document reads them.
    Checks,
    /// A read of the newest n, a `Last` window, is served nowhere yet.
    Last,
    /// The samples' own calls the plugin does not serve at this release.
    Samples,
    /// Requests the recordings do not hold: a sample's, or the one
    /// request a law asks first.
    Unrecorded,
    /// The plugin serves no answer of whether an account may write.
    MayWrite,
    /// The host gives no words for the route of the call: its gate
    /// refuses the request before any send. It covers the cursor word
    /// too: the host fills no cursor of a paged read, so a sample whose
    /// point is on a later page is answered from its first page alone,
    /// and no later page is asked.
    HostWords,
    /// A read the plugin does not serve at this release, under the issue
    /// of its row in the plugin's own list of what it does not serve.
    NotServed(&'static str),
    /// A law the recordings of the seeded repository leave not run, under
    /// the plugin's ticket of its row in the plugin's own list of the port
    /// laws left not run: no static book can make it pass. The law is run,
    /// and its line stands only where it does not pass.
    LeftNotRun(&'static str),
    /// A law that passes only on a host that leaves an optional argument
    /// with no value out of the variables, where this host sends it as a
    /// null: the code host reads a null milestone as the tickets with no
    /// milestone. As a law left not run, the law is run and its line
    /// stands only where it does not pass; it runs once the host's cure
    /// is joined.
    NullArgument,
}

/// The issue of the plugin's rows of the reads it does not serve that a
/// law of [`NOT_RUN`] names: the readers not registered.
const NO_READER: &str = "tehas-app/tehas-plugin-github#57";
/// The issue of the code host's draft, a method added for the forge which
/// no plugin serves yet.
const NEW_METHODS: &str = "tehas-app/tehas-factory#5666";

/// The plugin's tickets of the port laws the recordings leave not run: a
/// request a static book answers one way where the law needs it answered
/// before and after a step, check runs of a second App, a call the host's
/// gate refuses before any request, a public repository, two writes the
/// recordings do not hold yet, the post of a cited marker and the text
/// edit of a body whose unreadable markers stand amid its text, and the recordings
/// to take again at the next token: the page of the recent releases, the history reads captured at two moments, a login no account holds, the two spellings of
/// one account, and the board's read of a closed ticket and of a number that
/// names nothing.
const STATIC_BOOK: &str = "tehas-app/tehas-plugin-github#340";
const TWO_APPS: &str = "tehas-app/tehas-plugin-github#341";
const HOST_GATE: &str = "tehas-app/tehas-plugin-github#342";
const PUBLIC_REPO: &str = "tehas-app/tehas-plugin-github#343";
const CITED_MARKER: &str = "tehas-app/tehas-plugin-github#347";
const UNREADABLE_EDIT: &str = "tehas-app/tehas-plugin-github#347";
const NEXT_CAPTURE: &str = "tehas-app/tehas-plugin-github#347";
/// The recordings of the ticket reads of the 2.1 line, and those of its
/// runs, which wait for the site to be asked.
const NOT_YET_ASKED: &str = "tehas-app/tehas-plugin-github#372";
const NO_RUNS_YET: &str = "tehas-app/tehas-plugin-github#373";

impl Why {
    /// The reason and its issue, as the score line gives them.
    fn line(self) -> String {
        let line = match self {
            Why::Facts => "the facts are not served tehas-app/tehas-factory#4601",
            Why::Checks => "the checks are not served tehas-app/tehas-factory#4602",
            Why::Last => "a Last window is not served tehas-app/tehas-factory#4540",
            Why::Samples => "the sample's call is not served tehas-app/tehas-factory#4598",
            Why::Unrecorded => "the requests are not recorded tehas-app/tehas-factory#4606",
            Why::MayWrite => {
                return format!("whether an account may write is not served {NO_READER}")
            }
            Why::HostWords => {
                "the host gives no words for this route yet tehas-app/tehas-factory#4606"
            }
            Why::NotServed(issue) => {
                return format!("a read the plugin does not serve at rc.5 {issue}")
            }
            Why::LeftNotRun(issue) => {
                return format!("no recording can make this law pass {issue}")
            }
            Why::NullArgument => {
                "the host sends an argument with no value as a null tehas-app/tehas-factory#5729"
            }
        };
        line.to_string()
    }
}

/// A call the site must refuse for a law to be not run: the call its
/// reason names, made on the host its group's score asks on (the
/// project's, or the law's own fixture host), with the law's own values.
/// A call of [`Why::HostWords`] must be refused invalid by the host's
/// gate with nothing sent; a call of [`Why::Unrecorded`] must miss its
/// one request with nothing sent; any other, refused unsupported with
/// nothing sent.
#[derive(Clone, Copy, Debug)]
enum Probe {
    /// Every change, with its body.
    ChangesWithBodies,
    /// A remote to fetch, at read scope.
    Remote,
    /// The tickets closed since the epoch, the one request of it both
    /// closed since laws of the table ask.
    ClosedSince,
    /// Change 20 made a draft.
    SetDraft,
}

impl Probe {
    /// The call, asked of `s`; the opening of a handle refused is the
    /// call refused.
    fn ask(self, s: &dyn Site) -> Got<()> {
        let every = || ChangeFilter {
            states: ChangeStates::All,
            ..Default::default()
        };
        match self {
            Probe::ChangesWithBodies => {
                let bodies = ChangeFilter {
                    bodies: true,
                    ..every()
                };
                s.code_host(&full(), C)
                    .and_then(|mut h| h.changes(&bodies, ALL_MAX))
                    .map(drop)
            }
            Probe::Remote => s
                .code_host(&Actor::Ours(Scope::Read), C)
                .and_then(|mut h| h.remote(Access::Fetch))
                .map(drop),
            Probe::ClosedSince => s
                .tickets(&full(), C)
                .and_then(|mut h| h.closed_since(&Filter::default(), At::new(0), b(50)))
                .map(drop),
            Probe::SetDraft => s
                .code_host_writes(&full(), C)
                .and_then(|mut h| h.set_draft(cn(20), true))
                .map(drop),
        }
    }

    /// The words of the one request a call of [`Why::Unrecorded`] asks,
    /// which the recordings do not hold; none for any other call.
    fn unrecorded(self) -> Option<&'static [&'static str]> {
        match self {
            Probe::ClosedSince => Some(&[
                r#""operationName":"ClosedSince""#,
                r#""since":"1970-01-01T00:00:00Z""#,
            ]),
            _ => None,
        }
    }
}

/// Which laws or samples of a group a row of [`NOT_RUN`] names.
#[derive(Clone, Copy, Debug)]
enum Named {
    /// The laws whose name starts so.
    Law(&'static str),
    /// Every sample of the file.
    Every,
    /// Every sample of the file asked with a `Last` window.
    Last,
    /// The samples of the file at these places, counted from 0.
    Samples(&'static [usize]),
    /// The samples of the file at these places, counted from 0, whose
    /// point is on a later page the host gives no cursor word to ask:
    /// each answered exactly its outcome here from its first page alone.
    FirstPage(&'static [(usize, Outcome)]),
}

use self::Named::Law as L;
use Probe as P;

/// The one table of the laws and samples not run, each with its reason
/// and issue. It holds the plugin's refusals, the host's missing words
/// (`Why::HostWords`), the plugin's unserved reads (`Why::NotServed`,
/// each under its own issue) and the requests the recordings do not hold
/// (`Why::Unrecorded`), and the laws the recordings leave not run
/// (`Why::LeftNotRun`, each under its plugin ticket, its law run and its
/// line standing only where the law does not pass), and the laws that
/// pass only on a host that leaves an argument with no value out
/// (`Why::NullArgument`, run and judged so too). Any other law of a
/// row is not run only where every call
/// of its row is refused (`Score::refuses`): refused invalid by the
/// host's gate with nothing sent for the host's missing words, answered
/// unavailable with nothing sent from one miss of its one request for the
/// requests not recorded, refused unsupported with nothing sent for every
/// other reason. A sample is not run only where its own call is refused
/// so; for a sample whose point is on a page the host gives no cursor
/// word to ask, where its call answers exactly the row's outcome with one
/// request sent, its first page; or, for a sample whose requests are not
/// recorded, listed by its place, where the wire missed exactly the
/// requests [`MISSED`] names for it, with nothing sent: so a line not run
/// never stands over a read the plugin serves and the host fills. Every
/// other law and sample runs. The laws the host's own wiring keeps from a
/// socket stay outside it (`NO_WIRING`, `NO_LEDGER`, `NO_SINKS`).
#[rustfmt::skip]
const NOT_RUN: &[(&str, Named, Why, &[Probe])] = &[
    ("tickets", L("a_renamed_mark_keeps_its_id"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("the_sites_way_merges_and_an_unknown_one_is_refused"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("two_apps_runs_of_one_name_are_both_held"), Why::LeftNotRun(TWO_APPS), &[]),
    ("code_host", L("may_write_never_guesses_a_name_it_does_not_know"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("code_host", L("merge_at_a_moved_head_is_a_conflict"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_at_the_proposed_head"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_again_is_done_and_merges_nothing"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("a_closed_proposal_opens_anew"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("takeover_by_shape"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("blueprints", L("only_its_own_comment_is_edited"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("blueprints", L("an_edit_moves_the_revision"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("marks", L("prepare_one_makes_the_mark_held"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("marks", L("a_mark_keeps_its_time_over_a_rename"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("markers", L("a_cited_marker_is_no_marker"), Why::LeftNotRun(CITED_MARKER), &[]),
    ("markers", L("an_unreadable_marker_is_kept"), Why::LeftNotRun(UNREADABLE_EDIT), &[]),
    ("scopes", L("a_cycle_with_the_merge_grant_merges_its_own_change"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("pin", L("its_own_project_is_written"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("tickets", L("blocker_takes_the_tickets_it_blocks"), Why::LeftNotRun(HOST_GATE), &[]),
    ("tickets", L("part_takes_the_parts_of_it"), Why::LeftNotRun(HOST_GATE), &[]),
    ("tickets", L("mention_takes_the_tickets_that_mention_it"), Why::LeftNotRun(HOST_GATE), &[]),
    ("tickets", L("every_digest_answers_parent_or_refuses"), Why::Unrecorded, &[P::ClosedSince]),
    ("code_host", L("carrying_takes_changes_with_every_mark"), Why::LeftNotRun(HOST_GATE), &[]),
    ("identity", L("an_accounts_spellings_fold_to_one_login"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("anonymous", L("reads_public_releases_and_writes_nothing"), Why::LeftNotRun(PUBLIC_REPO), &[]),
    ("code_host", L("recent_releases_are_newest_first"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("history", L("oldest_first"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("code_host", L("merge_as_at_a_moved_head_is_a_conflict"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_into_another_base_is_a_conflict"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_after_the_base_changed_is_a_conflict"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_of_one_merged_into_another_base_is_a_conflict"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_compares_the_head_before_the_base"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_drops_the_head_only_after_the_merge"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_drops_no_branch_of_another_project"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_drops_no_default_branch"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_of_one_merged_at_another_head_is_not_mergeable"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_of_a_closed_change_is_not_mergeable"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_names_a_branch_that_moved"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_again_is_done_again"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("merge_as_sets_a_subject_or_refuses_it"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("scopes", L("merge_as_needs_the_merge_grant"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("scopes", L("a_cycle_with_the_merge_grant_merges_as_its_own_change"), Why::LeftNotRun(STATIC_BOOK), &[]),
    ("code_host", L("set_draft_goes_both_ways"), Why::NotServed(NEW_METHODS), &[P::SetDraft]),
    ("scopes", L("a_cycle_sets_a_draft"), Why::NotServed(NEW_METHODS), &[P::SetDraft]),
    ("tickets", L("several_lists_merged_as_closed_since"), Why::Unrecorded, &[P::ClosedSince]),
    ("items", L("each_is_its_work_item"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("items", L("one_past_a_bound_fails_alone"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("untold", L("a_field_is_told_or_named"), Why::LeftNotRun(NEXT_CAPTURE), &[]),
    ("parts", L("one_answer_for_each_key"), Why::LeftNotRun(NOT_YET_ASKED), &[]),
    ("parts", L("since_the_newest_link"), Why::LeftNotRun(NOT_YET_ASKED), &[]),
    ("parts", L("an_unseen_event_is_cut"), Why::LeftNotRun(NOT_YET_ASKED), &[]),
    ("parts", L("a_move_is_in_the_history"), Why::LeftNotRun(NOT_YET_ASKED), &[]),
    ("runs", L("a_list_keeps_its_filter"), Why::LeftNotRun(NO_RUNS_YET), &[]),
    ("runs", L("a_listed_run_reads_back_the_same"), Why::LeftNotRun(NO_RUNS_YET), &[]),
    ("runs", L("an_unknown_run_is_not_found"), Why::LeftNotRun(NO_RUNS_YET), &[]),
    ("samples/code-host-facts", Named::Every, Why::Facts, &[]),
    ("samples/code-host-checks", Named::Every, Why::Checks, &[]),
    ("samples/code-host-activity", Named::Last, Why::Last, &[]),
    ("samples/tickets-history", Named::Last, Why::Last, &[]),
    ("samples/tickets-marks", Named::Every, Why::Samples, &[]),
    ("samples/blueprints-search", Named::Samples(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27]), Why::HostWords, &[]),
    ("samples/code-host-activity", Named::Samples(&[0, 2, 4, 5, 7, 8, 9, 10, 11, 12, 13]), Why::HostWords, &[]),
    ("samples/tickets-labels", Named::Samples(&[0, 1, 2]), Why::HostWords, &[]),
    ("samples/code-host-changes", Named::FirstPage(&[(10, Outcome::Refused(Refusal::Unsupported)), (18, Outcome::Unread(Unread::Cut))]), Why::HostWords, &[]),
    ("samples/board-open-changes", Named::Samples(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20]), Why::Unrecorded, &[]),
    ("samples/code-host-branch", Named::Samples(&[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]), Why::Unrecorded, &[]),
    ("samples/code-host-changes", Named::Samples(&[1, 4, 7, 11, 12, 13, 14, 15, 16, 17, 19, 20, 21, 22, 23, 24, 25, 26, 27]), Why::Unrecorded, &[]),
    ("samples/tickets-history", Named::Samples(&[0, 3, 4, 5, 6, 7, 8, 9]), Why::Unrecorded, &[]),
];

/// The one request each sample of a [`Why::Unrecorded`] row asks, which
/// the recordings do not hold: its file, its place, and the request's body
/// as the score prints it. The sample is not run only where its call
/// missed exactly these requests, in order, with nothing sent.
#[rustfmt::skip]
const MISSED: &[(&str, usize, &str)] = &[
    ("samples/board-open-changes", 0, r#"{"operationName":"BoardPullsFiles","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 1, r#"{"operationName":"BoardPullsFiles","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 2, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 3, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 4, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":"feature/issue-21","name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 5, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN","MERGED","CLOSED"]}}"#),
    ("samples/board-open-changes", 6, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 7, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 8, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 9, r#"{"operationName":"BoardPullsFiles","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 10, r#"{"operationName":"BoardPullsFiles","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 11, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 12, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 13, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 14, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 15, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 16, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 17, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 18, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 19, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/board-open-changes", 20, r#"{"operationName":"BoardPulls","variables":{"cursor":null,"head":null,"name":"widget","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-branch", 0, r#"{"operationName":"Branch","variables":{"name":"live","owner":"tehas-sample","ref":"refs/heads/trunk"}}"#),
    ("samples/code-host-branch", 1, r#"{"operationName":"Branch","variables":{"name":"live","owner":"tehas-sample","ref":"refs/heads/no-such-branch-here"}}"#),
    ("samples/code-host-branch", 2, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/tehas/7-1"}}"#),
    ("samples/code-host-branch", 3, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/other-name"}}"#),
    ("samples/code-host-branch", 4, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/tag-target"}}"#),
    ("samples/code-host-branch", 5, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/garbled"}}"#),
    ("samples/code-host-branch", 6, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/gone"}}"#),
    ("samples/code-host-branch", 7, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/limited"}}"#),
    ("samples/code-host-branch", 8, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/forbidden"}}"#),
    ("samples/code-host-branch", 9, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/server"}}"#),
    ("samples/code-host-branch", 10, r#"{"operationName":"Branch","variables":{"name":"branch","owner":"tehas-sample","ref":"refs/heads/slow"}}"#),
    ("samples/code-host-changes", 1, r#"{"operationName":"PullsListViewer","variables":{"after":null,"direction":"ASC","head":"tehas/issue-7","labels":null,"name":"widget","order":"CREATED_AT","owner":"acme","states":["OPEN","MERGED","CLOSED"]}}"#),
    ("samples/code-host-changes", 4, r#"{"operationName":"PullsByNumber","variables":{"n0":21,"n1":22,"n2":0,"n3":0,"n4":0,"n5":0,"n6":0,"n7":0,"n8":0,"n9":0,"name":"widget","owner":"acme","use0":true,"use1":true,"use2":false,"use3":false,"use4":false,"use5":false,"use6":false,"use7":false,"use8":false,"use9":false}}"#),
    ("samples/code-host-changes", 7, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"DESC","head":null,"labels":null,"name":"widget","order":"UPDATED_AT","owner":"acme","states":["MERGED"]}}"#),
    ("samples/code-host-changes", 11, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"looping","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 12, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"short","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 13, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"forbidden","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 14, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"spent","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 15, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"down","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 16, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"slow","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 17, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"garbled","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 19, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"nameless","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 20, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"hollow","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 21, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"labelled","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 22, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"erring","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 23, r#"{"operationName":"PullsListViewer","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"crowded","order":"CREATED_AT","owner":"acme","states":["OPEN","MERGED","CLOSED"]}}"#),
    ("samples/code-host-changes", 24, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"crowded","order":"CREATED_AT","owner":"acme","states":["OPEN","MERGED","CLOSED"]}}"#),
    ("samples/code-host-changes", 25, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"gone","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 26, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"locked","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/code-host-changes", 27, r#"{"operationName":"PullsList","variables":{"after":null,"direction":"ASC","head":null,"labels":null,"name":"troubled","order":"CREATED_AT","owner":"acme","states":["OPEN"]}}"#),
    ("samples/tickets-history", 0, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":7,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 3, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":7,"owner":"acme","types":["UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 4, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":7,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 5, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":8,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 6, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":9,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 7, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":10,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 8, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":11,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
    ("samples/tickets-history", 9, r#"{"operationName":"IssueEvents","variables":{"cursor":null,"name":"widget","number":12,"owner":"acme","types":["LABELED_EVENT","UNLABELED_EVENT"]}}"#),
];

/// The requests of `MISSED` the sample at `at` of `group` asks, in order.
fn missed(group: &str, at: usize) -> Vec<&'static str> {
    MISSED
        .iter()
        .filter(|(of, i, _)| *of == group && *i == at)
        .map(|(.., body)| *body)
        .collect()
}

// The score.

/// One law's or sample's line.
struct Score<'a> {
    group: &'static str,
    log: &'a Log,
    /// The site a law's row of [`NOT_RUN`] asks its calls on: the
    /// project's, or the host of the law's own fixture where it names
    /// another.
    site: Option<&'a dyn Site>,
    /// The lines written, which the last line of the group counts.
    lines: usize,
    failed: Vec<String>,
}

impl<'a> Score<'a> {
    fn new(group: &'static str, laws: &'a Laws, site: Option<&'a dyn Site>) -> Self {
        eprintln!("\n{MAP_LINE}");
        Score {
            group,
            log: &laws.log,
            site,
            lines: 0,
            failed: Vec::new(),
        }
    }

    fn line(&mut self, name: &str, verdict: &str, what: &str, from: usize) {
        let asked = self.log.since(from);
        let mut line = format!("score|{}|{name}|{verdict}|{what}|", self.group);
        let _ = write!(line, "asked {}", asked.len());
        for a in &asked {
            let _ = write!(line, "; {a}");
        }
        // A fresh line: under `--nocapture` the harness may hold an open
        // status line here, and a score must start on a line of its own.
        eprintln!("\n{line}");
        self.lines += 1;
        if verdict == "fail" {
            self.failed.push(format!("{name}: {what}"));
        }
    }

    /// The rows of [`NOT_RUN`] of this group.
    fn rows(&self) -> impl Iterator<Item = &'static (&'static str, Named, Why, &'static [Probe])> {
        let group = self.group;
        NOT_RUN.iter().filter(move |(of, ..)| *of == group)
    }

    /// Run one law and keep its line; a law of [`NOT_RUN`] is not run, its
    /// row's calls asked in its place, each to be refused.
    fn law(&mut self, name: &str, run: impl FnOnce() -> Law) {
        let from = self.log.len();
        let row = self
            .rows()
            .find(|(_, named, ..)| matches!(named, Named::Law(l) if name.starts_with(l)));
        if let Some((_, _, why @ (Why::LeftNotRun(_) | Why::NullArgument), _)) = row {
            let ran = run();
            let (verdict, what) = left_line(*why, ran, &self.log.since(from));
            self.line(name, verdict, &what, from);
            return;
        }
        if let Some((_, _, why, probes)) = row {
            let site = self.site.expect("a group of a law not run serves a host");
            let served: Vec<String> = probes
                .iter()
                .filter_map(|p| self.refuses(*why, *p, site).err())
                .collect();
            if served.is_empty() {
                self.line(name, "not run", &why.line(), from);
            } else {
                let what = format!("listed not run ({why:?}) but {}", served.join("; "));
                self.line(name, "fail", &what, from);
            }
            return;
        }
        match run() {
            Ok(()) => self.line(name, "pass", "", from),
            Err(e) => {
                let what = format!("{}: {}", e.law, e.what).replace('\n', " ");
                self.line(name, "fail", &what, from);
            }
        }
    }

    /// Whether `s` refuses the call of `probe` as `why` says it does. For
    /// the host's missing words: refused invalid, with every request of
    /// the call refused by the gate on its route and none sent. For the
    /// requests not recorded: answered unavailable with nothing sent, its
    /// one request a miss of the request the probe names. For any other
    /// reason: refused unsupported, or a handle whose opening is
    /// refused so, which is a closed handle, with nothing sent. Else what
    /// it answered.
    fn refuses(&self, why: Why, probe: Probe, s: &dyn Site) -> Result<(), String> {
        let from = self.log.len();
        let got = probe.ask(s);
        let asked = self.log.since(from);
        let refused = match why {
            Why::HostWords => host_refused(&got, &asked),
            Why::Unrecorded => probe
                .unrecorded()
                .is_some_and(|words| one_miss_of(&got, &asked, words)),
            _ => refused_unsent(&got, &asked),
        };
        if refused {
            Ok(())
        } else {
            Err(format!("{probe:?} answered {got:?} asked {}", asked.len()))
        }
    }

    /// A law this harness cannot run, and why: the host's own wiring.
    fn not_run(&mut self, name: &str, why: &str) {
        let from = self.log.len();
        self.line(name, "not run", why, from);
    }

    /// The group's last line counts its score lines, so that
    /// scripts/plugin-laws.sh sees one that is lost.
    fn end(self) {
        eprintln!("\nlines|{}|{}", self.group, self.lines);
        assert!(
            self.failed.is_empty(),
            "{}: {} failed:\n{}",
            self.group,
            self.failed.len(),
            self.failed.join("\n")
        );
    }
}

/// The verdict and the words of the line of a law the recordings leave
/// not run, from what the law gave when it was run: not run, under its
/// reason and ticket, where it does not pass; where it passes, a fail
/// that says its row stands over a law that passes. A row of the host's gate
/// stands only where that gate refused a request and none missed its
/// recording, any other only where each request reached the recordings: a
/// recording cannot answer a request that never leaves, and the gate is no
/// reason for a recording that is missing.
fn left_line(why: Why, ran: Law, asked: &[String]) -> (&'static str, String) {
    let is = |a: &String, words: &[&str]| words.iter().any(|w| a.starts_with(w));
    let gate = "refused Rule::";
    let (stands, may) = if matches!(why, Why::LeftNotRun(HOST_GATE)) {
        (asked.iter().any(|a| is(a, &[gate])), ["hit ", gate])
    } else {
        (!asked.is_empty(), ["hit ", "miss "])
    };
    let other = asked.iter().find(|a| !is(a, &may));
    match ran {
        Ok(()) => ("fail", format!("listed not run ({why:?}) but it passes")),
        Err(_) if stands && other.is_none() => ("not run", why.line()),
        Err(broken) => {
            let what = format!("listed not run ({why:?}) but it asked {other:?}: {broken:?}");
            ("fail", what.replace('\n', " "))
        }
    }
}

/// Whether `got` is the host's refusal of a call it gives no words for:
/// refused invalid, with each request `asked` refused by the gate on its
/// route and none sent, held or missed.
fn host_refused<T>(got: &Got<T>, asked: &[String]) -> bool {
    matches!(got, Err(Outcome::Refused(Refusal::Invalid)))
        && !asked.is_empty()
        && asked.iter().all(|a| a.starts_with("refused Rule::Route "))
}

/// Whether `got` is a refusal as unsupported of a call that sent
/// nothing: no request of it `asked` was answered by the recordings,
/// missed them, or was refused by the gate after its send.
fn refused_unsent<T>(got: &Got<T>, asked: &[String]) -> bool {
    let sent = |a: &String| {
        a.starts_with("hit ") || a.starts_with("miss ") || a.starts_with("refused after send ")
    };
    matches!(got, Err(Outcome::Refused(Refusal::Unsupported))) && !asked.iter().any(sent)
}

/// Whether `got` is the outcome `want` of a sample read from its first
/// page alone: the one request asked is a send the recordings answered,
/// their first page of the read, so no later page was asked, sent, held
/// or refused.
fn first_page_alone<T>(got: &Got<T>, want: &Outcome, asked: &[String]) -> bool {
    got.as_ref().err() == Some(want) && matches!(asked, [one] if one.starts_with("hit "))
}

/// Whether `got` is a call's answer to the one request it asked, which
/// the recordings do not hold: unavailable with nothing sent, and the
/// only line `asked` a miss of the request holding each of `words`.
fn one_miss_of<T>(got: &Got<T>, asked: &[String], words: &[&str]) -> bool {
    matches!(got, Err(Outcome::Unavailable { sent: Sent::No, .. }))
        && matches!(asked, [one] if one.starts_with("miss ") && words.iter().all(|w| one.contains(w)))
}

/// Whether `got` is a sample's answer to the requests `bodies`, none of
/// which the recordings hold: unavailable with nothing sent, and `asked`
/// exactly one miss of each, in order, its body as the score prints it.
fn missed_alone<T>(got: &Got<T>, asked: &[String], bodies: &[&str]) -> bool {
    let a_miss_of = |line: &String, body: &&str| {
        let mut parts = line.splitn(5, ' ');
        let miss = parts.next() == Some("miss");
        let request = parts.next().is_some() && parts.next().is_some() && parts.next().is_some();
        miss && request && parts.next() == Some(*body)
    };
    matches!(got, Err(Outcome::Unavailable { sent: Sent::No, .. }))
        && !bodies.is_empty()
        && asked.len() == bodies.len()
        && asked.iter().zip(bodies).all(|(a, b)| a_miss_of(a, b))
}

/// The table names the reasons and issues of the ruling alone, each row
/// a group the harness scores, and its samples' rows sample files.
#[test]
fn the_not_run_table_names_the_ruled_reasons_alone() {
    // The plugin's issues by number, as its own lists name them.
    let plugin = |n: u32| format!("tehas-app/tehas-plugin-github#{n}");
    let ruled = [
        (Why::Facts, "tehas-app/tehas-factory#4601".to_string()),
        (Why::Checks, "tehas-app/tehas-factory#4602".to_string()),
        (Why::Last, "tehas-app/tehas-factory#4540".to_string()),
        (Why::Samples, "tehas-app/tehas-factory#4598".to_string()),
        (Why::Unrecorded, "tehas-app/tehas-factory#4606".to_string()),
        (Why::MayWrite, plugin(57)),
        (Why::HostWords, "tehas-app/tehas-factory#4606".to_string()),
        (Why::NotServed(NO_READER), plugin(57)),
        (Why::LeftNotRun(STATIC_BOOK), plugin(340)),
        (Why::LeftNotRun(TWO_APPS), plugin(341)),
        (Why::LeftNotRun(HOST_GATE), plugin(342)),
        (Why::LeftNotRun(PUBLIC_REPO), plugin(343)),
        (Why::LeftNotRun(CITED_MARKER), plugin(347)),
        (Why::LeftNotRun(UNREADABLE_EDIT), plugin(347)),
        (Why::LeftNotRun(NEXT_CAPTURE), plugin(347)),
        (Why::LeftNotRun(NOT_YET_ASKED), plugin(372)),
        (Why::LeftNotRun(NO_RUNS_YET), plugin(373)),
        (
            Why::NullArgument,
            "tehas-app/tehas-factory#5729".to_string(),
        ),
        (
            Why::NotServed(NEW_METHODS),
            "tehas-app/tehas-factory#5666".to_string(),
        ),
    ];
    // The laws an earlier ruling listed not run, which the recordings of
    // the seeded repository now serve: each runs, and no row names it.
    let served = [
        ("scopes", "read_scope_fetches_and_writes_nothing"),
        (
            "code_host",
            "a_change_gives_its_base_and_what_its_text_closes",
        ),
        ("lists", "last_n_is_never_cut"),
        ("pin", "another_projects_id_gives_no_push_remote"),
        // The change readers read an author GitHub calls a contributor
        // as the issue readers do since the plugin v2.0.1
        // (tehas-app/tehas-plugin-github#345).
        ("blueprints", "an_authors_relation_is_given"),
        // The recordings took the comments of change 21 at two moments, so
        // this one runs on a written list ([`Laws::on_a_written_list`]).
        ("delta", "changes_page_on"),
        // Since the plugin v2.1.0-beta.3 the tags keep the site's order
        // (tehas-app/tehas-plugin-github#346).
        ("code_host", "recent_tags_are_newest_first"),
    ];
    for (group, law) in served {
        let row = NOT_RUN
            .iter()
            .find(|(of, named, ..)| *of == group && matches!(named, Named::Law(l) if *l == law));
        assert!(row.is_none(), "{group} {law}");
    }
    // The port laws the plugin lists as left not run by the recordings of
    // the seeded repository, each under its ticket there.
    let left = [
        ("tickets", "a_renamed_mark_keeps_its_id", STATIC_BOOK),
        ("marks", "a_mark_keeps_its_time_over_a_rename", STATIC_BOOK),
        (
            "code_host",
            "the_sites_way_merges_and_an_unknown_one_is_refused",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_at_a_moved_head_is_a_conflict",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_again_is_done_and_merges_nothing",
            STATIC_BOOK,
        ),
        ("code_host", "a_closed_proposal_opens_anew", STATIC_BOOK),
        ("code_host", "takeover_by_shape", STATIC_BOOK),
        ("blueprints", "an_edit_moves_the_revision", STATIC_BOOK),
        ("blueprints", "only_its_own_comment_is_edited", STATIC_BOOK),
        (
            "scopes",
            "a_cycle_with_the_merge_grant_merges_its_own_change",
            STATIC_BOOK,
        ),
        ("marks", "prepare_one_makes_the_mark_held", STATIC_BOOK),
        ("pin", "its_own_project_is_written", STATIC_BOOK),
        (
            "code_host",
            "two_apps_runs_of_one_name_are_both_held",
            TWO_APPS,
        ),
        ("tickets", "part_takes_the_parts_of_it", HOST_GATE),
        (
            "tickets",
            "mention_takes_the_tickets_that_mention_it",
            HOST_GATE,
        ),
        (
            "code_host",
            "carrying_takes_changes_with_every_mark",
            HOST_GATE,
        ),
        (
            "anonymous",
            "reads_public_releases_and_writes_nothing",
            PUBLIC_REPO,
        ),
        ("markers", "a_cited_marker_is_no_marker", CITED_MARKER),
        ("code_host", "merge_at_the_proposed_head", STATIC_BOOK),
        ("tickets", "blocker_takes_the_tickets_it_blocks", HOST_GATE),
        ("markers", "an_unreadable_marker_is_kept", UNREADABLE_EDIT),
        (
            "code_host",
            "recent_releases_are_newest_first",
            NEXT_CAPTURE,
        ),
        ("history", "oldest_first", NEXT_CAPTURE),
        (
            "code_host",
            "may_write_never_guesses_a_name_it_does_not_know",
            NEXT_CAPTURE,
        ),
        (
            "identity",
            "an_accounts_spellings_fold_to_one_login",
            NEXT_CAPTURE,
        ),
        ("items", "each_is_its_work_item", NEXT_CAPTURE),
        ("items", "one_past_a_bound_fails_alone", NEXT_CAPTURE),
        ("untold", "a_field_is_told_or_named", NEXT_CAPTURE),
        ("parts", "one_answer_for_each_key", NOT_YET_ASKED),
        ("parts", "since_the_newest_link", NOT_YET_ASKED),
        ("parts", "an_unseen_event_is_cut", NOT_YET_ASKED),
        ("parts", "a_move_is_in_the_history", NOT_YET_ASKED),
        ("runs", "a_list_keeps_its_filter", NO_RUNS_YET),
        ("runs", "a_listed_run_reads_back_the_same", NO_RUNS_YET),
        ("runs", "an_unknown_run_is_not_found", NO_RUNS_YET),
        (
            "code_host",
            "merge_as_at_a_moved_head_is_a_conflict",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_into_another_base_is_a_conflict",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_after_the_base_changed_is_a_conflict",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_of_one_merged_into_another_base_is_a_conflict",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_compares_the_head_before_the_base",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_drops_the_head_only_after_the_merge",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_drops_no_branch_of_another_project",
            STATIC_BOOK,
        ),
        ("code_host", "merge_as_drops_no_default_branch", STATIC_BOOK),
        (
            "code_host",
            "merge_as_of_one_merged_at_another_head_is_not_mergeable",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_of_a_closed_change_is_not_mergeable",
            STATIC_BOOK,
        ),
        (
            "code_host",
            "merge_as_names_a_branch_that_moved",
            STATIC_BOOK,
        ),
        ("code_host", "merge_as_again_is_done_again", STATIC_BOOK),
        (
            "code_host",
            "merge_as_sets_a_subject_or_refuses_it",
            STATIC_BOOK,
        ),
        ("scopes", "merge_as_needs_the_merge_grant", STATIC_BOOK),
        (
            "scopes",
            "a_cycle_with_the_merge_grant_merges_as_its_own_change",
            STATIC_BOOK,
        ),
    ];
    let mut listed = Vec::new();
    for (of, named, why, _) in NOT_RUN {
        if let (Named::Law(l), Why::LeftNotRun(ticket)) = (named, why) {
            listed.push((*of, *l, *ticket));
        }
    }
    listed.sort_unstable();
    let mut want = left.to_vec();
    want.sort_unstable();
    assert_eq!(listed, want);
    // The laws that passed only on a host that leaves an argument with no
    // value out stood under the host's ticket until its cure was joined:
    // the cure is joined, they run, and no row stands under the ticket.
    let null: Vec<(&str, &str)> = NOT_RUN
        .iter()
        .filter_map(|(of, named, why, _)| match (named, why) {
            (Named::Law(l), Why::NullArgument) => Some((*of, *l)),
            _ => None,
        })
        .collect();
    assert_eq!(null, Vec::<(&str, &str)>::new());
    assert!(Why::Last.line().ends_with(" tehas-app/tehas-factory#4540"));
    for (_, named, why, probes) in NOT_RUN {
        let issue = ruled.iter().find(|(w, _)| w == why).map(|(_, i)| i);
        assert!(
            issue.is_some_and(|i| why.line().ends_with(&format!(" {i}"))),
            "{why:?}"
        );
        match (named, why) {
            (Named::Law(_), Why::LeftNotRun(_) | Why::NullArgument) => {
                assert!(probes.is_empty(), "{named:?}: the law itself is run");
            }
            (Named::Law(_), _) => assert!(!probes.is_empty(), "{named:?}: a law's row asks a call"),
            _ => assert!(probes.is_empty(), "{named:?}: a sample's own call is asked"),
        }
    }
    for (of, named, ..) in NOT_RUN {
        let sample = of.starts_with("samples");
        assert_eq!(sample, !matches!(named, Named::Law(_)), "{of}: {named:?}");
    }
}

/// A line of the host's missing words stands only over a call the gate
/// refused on its route with nothing sent: a request sent, missed or
/// held, none asked, or another answer runs the law. A line of a read
/// not served stands only over a refusal as unsupported, under the issue
/// of the plugin's row, and each such issue has its own lines.
#[test]
fn a_line_not_run_for_the_host_or_the_plugin_stands_only_over_a_refusal() {
    let invalid: Got<()> = Err(Outcome::Refused(Refusal::Invalid));
    let gate = "refused Rule::Route POST api /q SearchIssues".to_string();
    let hit = "hit POST api /q IssueList".to_string();
    let miss = "miss POST api /q {}".to_string();
    let held = "held POST api /q IssueList".to_string();
    assert!(host_refused(&invalid, std::slice::from_ref(&gate)));
    assert!(host_refused(&invalid, &[gate.clone(), gate.clone()]));
    assert!(!host_refused(&invalid, &[]));
    assert!(!host_refused(&invalid, &[gate.clone(), hit]));
    assert!(!host_refused(&invalid, &[miss]));
    assert!(!host_refused(&invalid, &[held]));
    let unsupported: Got<()> = Err(Outcome::Refused(Refusal::Unsupported));
    assert!(!host_refused(&unsupported, std::slice::from_ref(&gate)));
    assert!(!host_refused(&Ok(()), std::slice::from_ref(&gate)));
    let host = NOT_RUN.iter().filter(|(.., why, _)| *why == Why::HostWords);
    for (of, named, ..) in host {
        assert!(
            !matches!(named, Named::Every),
            "{of}: every sample is no host words row"
        );
    }
    let rows = NOT_RUN
        .iter()
        .filter(|(.., why, _)| *why == Why::NotServed(NO_READER));
    // The two laws of reads not served are left not run under the
    // plugin's ticket of the next capture now: no row is under this one.
    assert_eq!(rows.count(), 0, "{NO_READER} names a row");
    assert!(Why::NotServed(NO_READER)
        .line()
        .starts_with("a read the plugin does not serve at rc.5 "));
    let rows = NOT_RUN
        .iter()
        .filter(|(.., why, _)| *why == Why::NotServed(NEW_METHODS));
    assert!(rows.count() > 0, "{NEW_METHODS} names no row");
}

/// A sample line not run for the host's missing cursor word stands only
/// over its row's exact outcome read from one send, its first page: a
/// second page sent, missed, held or refused, no send, or any other
/// answer runs the sample. Each such row is of the host's missing words.
#[test]
fn a_first_page_line_stands_only_over_its_exact_answer_and_one_send() {
    let cut = Outcome::Unread(Unread::Cut);
    let unsupported = Outcome::Refused(Refusal::Unsupported);
    let first = "hit POST api /q PullsList".to_string();
    let second = "hit POST api /q PullsList".to_string();
    let missed = "miss POST api /q {}".to_string();
    let gate = "refused Rule::Route POST api /q PullsList".to_string();
    let held = "held POST api /q PullsList".to_string();
    let got_cut: Got<()> = Err(cut.clone());
    let got_unsupported: Got<()> = Err(unsupported.clone());
    let one = std::slice::from_ref(&first);
    assert!(first_page_alone(&got_cut, &cut, one));
    assert!(first_page_alone(&got_unsupported, &unsupported, one));
    assert!(!first_page_alone(&got_cut, &unsupported, one));
    assert!(!first_page_alone(&got_unsupported, &cut, one));
    assert!(!first_page_alone(&Ok(()), &cut, one));
    assert!(!first_page_alone(&got_cut, &cut, &[]));
    for later in [second, missed.clone(), gate, held] {
        assert!(!first_page_alone(&got_cut, &cut, &[first.clone(), later]));
    }
    assert!(!first_page_alone(&got_cut, &cut, &[missed]));
    let rows = NOT_RUN
        .iter()
        .filter(|(_, named, ..)| matches!(named, Named::FirstPage(_)));
    let mut named = 0;
    for (of, place, why, _) in rows {
        assert_eq!(
            *why,
            Why::HostWords,
            "{of}: a first page row is of the host's words"
        );
        if let Named::FirstPage(these) = place {
            named += these.len();
        }
    }
    assert_eq!(named, 2, "the first page rows name samples 10 and 18 alone");
}

/// A law line not run for a request the recordings do not hold stands
/// only over its row's call answered unavailable with nothing sent, from
/// exactly one request, a miss of the very request its probe names: a
/// send, a hit, a second request, a miss of another request or of a
/// later time, a request refused or held, none asked, or any other
/// answer runs the law. Its law rows are the two closed since laws, each
/// asking the tickets closed since the epoch.
#[test]
fn an_unrecorded_law_line_stands_only_over_its_one_miss_and_nothing_sent() {
    let unsent: Got<()> = Err(Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    });
    let maybe: Got<()> = Err(Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::Maybe,
    });
    let unsupported: Got<()> = Err(Outcome::Refused(Refusal::Unsupported));
    let words = P::ClosedSince
        .unrecorded()
        .expect("the probe names its request");
    let epoch = r#"miss POST api /q {"operationName":"ClosedSince","variables":{"cursor":null,"since":"1970-01-01T00:00:00Z"}}"#.to_string();
    let later = epoch.replace("1970-01-01", "2026-02-02");
    let other = epoch.replace("ClosedSince", "IssueList");
    let hit = epoch.replacen("miss ", "hit ", 1);
    let gate = "refused Rule::Route POST api /q ClosedSince".to_string();
    let held = "held POST api /q ClosedSince".to_string();
    let one = std::slice::from_ref(&epoch);
    assert!(one_miss_of(&unsent, one, words));
    assert!(!one_miss_of(&maybe, one, words));
    assert!(!one_miss_of(&unsupported, one, words));
    assert!(!one_miss_of(&Ok(()), one, words));
    assert!(!one_miss_of(&unsent, &[], words));
    assert!(!one_miss_of(
        &unsent,
        &[epoch.clone(), epoch.clone()],
        words
    ));
    for alone in [later, other, hit, gate, held] {
        assert!(!one_miss_of(&unsent, std::slice::from_ref(&alone), words));
        assert!(!one_miss_of(&unsent, &[epoch.clone(), alone], words));
    }
    assert!(P::Remote.unrecorded().is_none());
    assert!(P::ChangesWithBodies.unrecorded().is_none());
    let of = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../dispatch/src/read/build.rs");
    let asks = fs::read_to_string(&of).expect("the dispatcher's read");
    let bound = format!("const EDITS_MAX: u32 = {EDITS};");
    assert!(
        asks.contains(&bound),
        "the dispatcher asks no {EDITS} versions"
    );
    let rows: Vec<&str> = NOT_RUN
        .iter()
        .filter(|(_, named, why, _)| *why == Why::Unrecorded && matches!(named, Named::Law(_)))
        .map(|(of, named, _, probes)| match named {
            Named::Law(l) => {
                let own = *of == "tickets" && matches!(probes, [P::ClosedSince]);
                assert!(own, "{of}: {named:?}");
                *l
            }
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        rows,
        [
            "every_digest_answers_parent_or_refuses",
            "several_lists_merged_as_closed_since"
        ]
    );
}

/// A line not run for any reason but the host's words and the requests
/// not recorded (the plugin's facts, checks, `Last`
/// windows, samples' calls, whether an account may write, a blueprint's
/// text and the reads not served) stands only over a refusal as
/// unsupported of a call that sent nothing: a call refused so after a
/// send the recordings answered or missed, or after the gate's own
/// send, runs the law or the sample.
#[test]
fn a_line_not_run_for_a_refusal_stands_only_over_a_call_that_sent_nothing() {
    let unsupported: Got<()> = Err(Outcome::Refused(Refusal::Unsupported));
    let invalid: Got<()> = Err(Outcome::Refused(Refusal::Invalid));
    let hit = "hit POST api /q PullsListViewer".to_string();
    let miss = "miss POST api /q {}".to_string();
    let after = "refused after send Rule::Route POST api /q PullsList".to_string();
    assert!(refused_unsent(&unsupported, &[]));
    assert!(!refused_unsent(&invalid, &[]));
    assert!(!refused_unsent(&Ok(()), &[]));
    for sent in [hit, miss, after] {
        assert!(!refused_unsent(&unsupported, std::slice::from_ref(&sent)));
    }
    let refused = NOT_RUN.iter().filter(|(.., why, _)| {
        !matches!(
            why,
            Why::HostWords | Why::Unrecorded | Why::LeftNotRun(_) | Why::NullArgument
        )
    });
    for (_, _, why, _) in refused {
        assert!(matches!(
            why,
            Why::Facts | Why::Checks | Why::Last | Why::Samples | Why::MayWrite | Why::NotServed(_)
        ));
    }
}

/// A line of a law the recordings leave not run stands only over a law
/// that does not pass, under its plugin ticket: a law of such a row that
/// passes fails, and says its row stands over a law that passes. A law
/// that passes only on a host that leaves an argument with no value out
/// is judged so too, under the host's ticket. A row of the host's gate
/// stands only over a request the gate refused, with no recording missed;
/// any other only over requests that reached the recordings. Only the
/// laws of these rows are run in place of a call; their rows ask none.
#[test]
fn a_line_left_not_run_stands_only_over_a_law_that_does_not_pass() {
    let why = Why::LeftNotRun(STATIC_BOOK);
    let broken = laws::Broken {
        law: "tickets".to_string(),
        what: "the rename was not seen".to_string(),
    };
    let missed = ["miss GET api /repos/acme/widget/issues/7".to_string()];
    let (verdict, what) = left_line(why, Err(broken.clone()), &missed);
    assert_eq!(verdict, "not run");
    assert_eq!(
        what,
        "no recording can make this law pass tehas-app/tehas-plugin-github#340"
    );
    let (verdict, what) = left_line(why, Ok(()), &missed);
    assert_eq!(verdict, "fail");
    assert!(what.starts_with("listed not run (LeftNotRun("), "{what}");
    assert!(what.ends_with(" but it passes"), "{what}");
    let (verdict, what) = left_line(
        Why::NullArgument,
        Err(laws::Broken {
            law: "tickets".to_string(),
            what: "counts 22, its list holds 21".to_string(),
        }),
        &missed,
    );
    assert_eq!(verdict, "not run");
    assert_eq!(
        what,
        "the host sends an argument with no value as a null tehas-app/tehas-factory#5729"
    );
    let (verdict, what) = left_line(Why::NullArgument, Ok(()), &missed);
    assert_eq!(verdict, "fail");
    assert_eq!(what, "listed not run (NullArgument) but it passes");
    // What each kind of row stands over, and what it does not.
    let gate = Why::LeftNotRun(HOST_GATE);
    let line = |a: &str| format!("{a} GET api /repos/acme/widget/actions/runs");
    let asks = |of: &[&str]| of.iter().map(|a| line(a)).collect::<Vec<_>>();
    for (asked, in_recordings, at_the_gate) in [
        (asks(&["miss"]), "not run", "fail"),
        (asks(&["hit"]), "not run", "fail"),
        (asks(&["hit", "refused Rule::Route"]), "fail", "not run"),
        (asks(&["refused Rule::Body"]), "fail", "not run"),
        (asks(&["miss", "refused Rule::Route"]), "fail", "fail"),
        (asks(&["refused after send Rule::Route"]), "fail", "fail"),
        (asks(&["held"]), "fail", "fail"),
        (asks(&["unsent"]), "fail", "fail"),
        (asks(&[]), "fail", "fail"),
    ] {
        for (row, want) in [(why, in_recordings), (gate, at_the_gate)] {
            let (verdict, what) = left_line(row, Err(broken.clone()), &asked);
            assert_eq!(verdict, want, "{row:?} over {asked:?}: {what}");
        }
    }
    for (of, named, why, probes) in NOT_RUN {
        if let Why::LeftNotRun(ticket) = why {
            assert!(matches!(named, Named::Law(_)), "{of}: {named:?}");
            assert!(probes.is_empty(), "{of}: {named:?}");
            assert!(
                ticket.starts_with("tehas-app/tehas-plugin-github#"),
                "{ticket}"
            );
        }
    }
}

/// A sample line not run for requests the recordings do not hold stands
/// only over its call answered unavailable with nothing sent, from
/// exactly its own requests of [`MISSED`], each a miss: another request,
/// a hit, a send, a request refused or held, a second request, none
/// asked, or any other answer runs the sample. The rows list each such
/// sample by file and place, every one with its requests, and no other.
#[test]
fn an_unrecorded_sample_line_stands_only_over_its_own_misses() {
    let unsent: Got<()> = Err(Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    });
    let maybe: Got<()> = Err(Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::Maybe,
    });
    let unsupported: Got<()> = Err(Outcome::Refused(Refusal::Unsupported));
    let body = r#"{"operationName":"Branch","variables":{"name":"live"}}"#;
    let miss = format!("miss POST api /q {body}");
    let other = miss.replace("live", "dead");
    let hit = "hit POST api /q Branch".to_string();
    let gate = "refused Rule::Route POST api /q Branch".to_string();
    let held = "held POST api /q Branch".to_string();
    let one = std::slice::from_ref(&miss);
    assert!(missed_alone(&unsent, one, &[body]));
    assert!(!missed_alone(&maybe, one, &[body]));
    assert!(!missed_alone(&unsupported, one, &[body]));
    assert!(!missed_alone(&Ok(()), one, &[body]));
    assert!(!missed_alone(&unsent, &[], &[body]));
    assert!(!missed_alone(&unsent, one, &[]));
    assert!(!missed_alone(
        &unsent,
        &[miss.clone(), miss.clone()],
        &[body]
    ));
    for alone in [other, hit, gate, held] {
        assert!(!missed_alone(
            &unsent,
            std::slice::from_ref(&alone),
            &[body]
        ));
        assert!(!missed_alone(&unsent, &[miss.clone(), alone], &[body]));
    }
    let mut listed = Vec::new();
    for (of, named, why, _) in NOT_RUN {
        if *why != Why::Unrecorded || !of.starts_with("samples/") {
            continue;
        }
        let Named::Samples(these) = named else {
            panic!("{of}: {named:?}: an unrecorded sample is listed by its place");
        };
        for at in *these {
            assert!(!missed(of, *at).is_empty(), "{of} {at}: no request");
            listed.push((*of, *at));
        }
    }
    for (of, at, _) in MISSED {
        assert!(listed.contains(&(*of, *at)), "{of} {at}: not listed");
    }
    let count = |file: &str| listed.iter().filter(|(of, _)| *of == file).count();
    assert_eq!(count("samples/board-open-changes"), 21);
    assert_eq!(count("samples/code-host-changes"), 19);
    assert_eq!(count("samples/code-host-branch"), 11);
    assert_eq!(count("samples/tickets-history"), 8);
    assert_eq!(listed.len(), 59);
}

/// Every law of `tehas_ports::laws`, read from its source, has a line:
/// its group's test asks it by name (where a law of [`NOT_RUN`] is not
/// run), a row of [`NOT_RUN`] names it, or its group's test names it not
/// run under the host's wiring (`NO_WIRING`, `NO_LEDGER`).
/// Two public functions of the module are no law of their own and have
/// no line, each for its reason. A law added to the ports with no line
/// fails here, with no component. Each law is printed as
/// `law|group|name|pass` or `law|group|name|not run`, as this module lists
/// it, and then their number, `laws|N`: scripts/plugin-laws.sh holds the
/// score lines against them.
#[test]
fn every_law_of_the_ports_has_a_line() {
    const NO_LINE: &[(&str, &str, &str)] = &[
        (
            "ledger",
            "all",
            "the four ledger laws together, each with a line of its own",
        ),
        (
            "marks",
            "factory_marks",
            "a helper giving the factory's marks, which the marks test reads",
        ),
    ];
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let read =
        |at: PathBuf| fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    let laws = root.join("../ports/src/laws.rs");
    // The laws of the file itself, group by group, then each group that
    // stands in a file of its own.
    let mut sources = vec![(String::new(), read(laws.clone()))];
    let own = fs::read_dir(laws.with_extension("")).expect("the groups with a file");
    for file in own.map(|f| f.expect("a file").path()) {
        let group = file.file_stem().and_then(|s| s.to_str()).expect("a name");
        sources.push((group.to_string(), read(file.clone())));
    }
    let ours = read(root.join("src/host/plugin_laws_tests.rs"));
    let mut every = Vec::new();
    for (of, source) in &sources {
        let mut group = of.as_str();
        for (at, line) in source.lines().enumerate() {
            if let Some(rest) = line.strip_prefix("pub mod ") {
                group = rest.trim_end_matches(" {");
            }
            let Some(rest) = line.trim_start().strip_prefix("pub fn ") else {
                continue;
            };
            let name = rest.split(['(', '<']).next().unwrap_or_default();
            let after: String = source.lines().skip(at).collect::<Vec<_>>().join("\n");
            let signature = after.split('{').next().unwrap_or_default().trim_end();
            every.push((group, name, signature.ends_with("-> Law")));
        }
    }
    assert!(every.len() > 100, "{} laws read", every.len());
    for group in ["items", "labels", "parts", "runs", "untold"] {
        assert!(every.iter().any(|(g, ..)| *g == group), "{group}: not read");
    }
    let (mut lines, mut listed) = (Vec::new(), 0);
    for (group, name, law) in &every {
        let excepted = NO_LINE.iter().any(|(g, n, _)| g == group && n == name);
        assert!(*law || excepted, "{group}::{name}: no law and no reason");
        let test = format!("\nfn {group}_laws() {{\n");
        let body = ours
            .split_once(test.as_str())
            .and_then(|(_, b)| b.split("\n}\n").next())
            .unwrap_or_else(|| panic!("{group}: no test"));
        let asked = body.contains(&format!("\"{name}\"")) || body.contains(&format!("\"{name} "));
        let row = NOT_RUN
            .iter()
            .any(|(of, named, ..)| of == group && matches!(named, Named::Law(l) if l == name));
        assert!(
            !(excepted && (asked || row)),
            "{group}::{name}: has a line and a reason for none"
        );
        if !(asked || row || excepted) {
            lines.push(format!("{group}::{name}"));
        }
        if !excepted {
            let left = row
                || body.contains(&format!("score.not_run(\"{name}\""))
                || body.contains("score.not_run(name, ");
            let verdict = if left { "not run" } else { "pass" };
            eprintln!("\nlaw|{group}|{name}|{verdict}");
            listed += 1;
        }
    }
    eprintln!("\nlaws|{listed}");
    assert!(lines.is_empty(), "laws with no line: {lines:?}");
    for (group, name, _) in NO_LINE {
        assert!(
            every.iter().any(|(g, n, _)| g == group && n == name),
            "{group}::{name}: no such function"
        );
    }
    for (group, wiring) in [("health", "NO_WIRING"), ("ledger", "NO_LEDGER")] {
        let test = format!("\nfn {group}_laws() {{\n");
        let body = ours.split_once(test.as_str()).map(|(_, b)| b).unwrap_or("");
        let body = body.split("\n}\n").next().unwrap_or("");
        assert!(body.contains(&format!(", {wiring})")), "{group}: {wiring}");
    }
}

// The fixtures, named from the recorded project where it has the item.

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

/// Blueprint 7, edited, 8, never edited, and 9999, which the site does not
/// hold: tests/recorded/edits/several, one answer for all and one for each.
fn edited() -> [BlueprintNo; 4] {
    [7, 8, 9999, 7].map(bp)
}

/// The versions of a text that the dispatcher asks, its `EDITS_MAX`. The
/// host's gate lets no page by that is over 100.
const EDITS: u32 = 99;

/// When blueprint 7 was edited, in the seconds after 2026-12-24T21:09:29Z,
/// oldest first; the last one is 21:12:03. Written out by hand from
/// tests/recorded/edits/several/7.json, which holds them newest first.
const EDITED_AT: [i64; 20] = [
    0, 15, 22, 30, 38, 46, 53, 61, 69, 77, 84, 92, 100, 107, 115, 123, 131, 138, 146, 154,
];

/// Blueprint 7's edits are the recorded ones: every version, oldest first,
/// each with its own time and text and the one account that edited. The law
/// of several edits compares two reads of one reader, so what that reader
/// gets wrong in both is seen here alone.
fn edits_as_recorded(got: Got<Whole<Edit>>) -> Law {
    let broken = |what: String| laws::Broken {
        law: "the recorded edits of blueprint 7".to_string(),
        what,
    };
    let edits = got.map_err(|e| broken(format!("{e:?}")))?.into_items();
    if edits.len() != EDITED_AT.len() {
        let of = EDITED_AT.len();
        return Err(broken(format!("{} versions of {of}", edits.len())));
    }
    for (n, (edit, after)) in (1..).zip(edits.iter().zip(EDITED_AT)) {
        // 2026-12-24T21:09:29Z.
        let at = edit.at == At::new(1_798_146_569 + after);
        let text = edit.after == format!("The text of blueprint 7, version {n}.\n");
        let by = edit.by.as_ref().is_some_and(|a| {
            a.login.as_str() == "octo-dev"
                && a.id.as_ref().is_some_and(|id| id.as_str() == "5001")
                && a.kind == AccountKind::Person
        });
        if !(at && text && by && edit.markers.is_empty()) {
            let what = format!("version {n}: time {at}, text {text}, editor {by}: {edit:?}");
            return Err(broken(what));
        }
    }
    Ok(())
}

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn n32(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

fn k(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn cn(n: u64) -> ChangeNo {
    ChangeNo::new(n).unwrap()
}

fn branch(name: &str) -> Branch {
    Branch::new(name).unwrap()
}

fn tag(name: &str) -> TagName {
    TagName::new(name).unwrap()
}

fn commit(hex: &str) -> CommitId {
    CommitId::new(hex).unwrap()
}

/// The commit the recorded checks sample names: `e1` twenty times, in
/// tests/recorded/code-host/widget/, the checks recording whose name is
/// `checks-`, that commit and `-1.json`.
fn head() -> CommitId {
    commit(&"e1".repeat(20))
}

/// The handle `$open` makes, or the law broken by its refusal.
macro_rules! open {
    ($law:literal, $open:expr) => {
        match $open {
            Ok(h) => h,
            Err(o) => {
                return Err(laws::Broken {
                    law: $law.to_string(),
                    what: format!("the handle did not open: {}", o.line()),
                })
            }
        }
    };
}

/// The files a caller holds, by sum.
struct Held(Vec<(Sum, Vec<u8>)>);

impl Blobs for Held {
    fn open(&self, sum: &Sum) -> Option<Box<dyn std::io::Read + '_>> {
        self.0
            .iter()
            .find(|(s, _)| s == sum)
            .map(|(_, b)| Box::new(&b[..]) as Box<dyn std::io::Read>)
    }
}

fn sum(hex: &str, len: u64) -> Sum {
    Sum {
        sha256: Sha256::new(hex).unwrap(),
        len,
    }
}

/// The file `VERSION` holding `2.0.0\n`, under its true sum. No recording
/// holds it: a write's input, not recorded.
fn version_file() -> (Held, Vec<(RepoPath, Sum)>) {
    let s = sum(
        "c28fcca53637bc88e124af1725df13cb98c69dedefd62fb3cdbe1cdb6b760624",
        6,
    );
    (
        Held(vec![(s.clone(), b"2.0.0\n".to_vec())]),
        vec![(RepoPath::new("VERSION").unwrap(), s)],
    )
}

/// A proposal of `files` on the branch `name`. No recording holds it: a
/// write's input, not recorded.
fn proposal(name: &str, files: &[(RepoPath, Sum)]) -> Proposal {
    Proposal {
        base: head(),
        branch: branch(name),
        files: files.to_vec(),
        message: format!("Propose {name}"),
        change: NewChange {
            head: branch(name),
            base: branch("main"),
            title: format!("Propose {name}"),
            body: Body::Text("A proposal.".into()),
            draft: false,
            closes: vec![],
        },
        takeover: Takeover::Never,
    }
}

/// The numbers of the recorded project's changes, 20 to 24: pull
/// requests, which a read of an issue answers as none.
const CHANGES: [u64; 5] = [20, 21, 22, 23, 24];

/// The recorded tickets of the project, open and closed: 7 with its parts
/// 8 and 17, 18 that 7 blocks, 19, 25, 26 closed not planned, and 27
/// closed by change 21. No change is among them ([`CHANGES`]).
fn keys() -> Vec<TicketKey> {
    [7, 8, 17, 18, 19, 25, 26, 27].into_iter().map(k).collect()
}

/// The recorded tickets name no change: a ticket read of a pull request's
/// number finds nothing.
#[test]
fn the_recorded_tickets_name_no_change() {
    let changes: Vec<TicketKey> = CHANGES.into_iter().map(k).collect();
    let both: Vec<TicketKey> = keys().into_iter().filter(|t| changes.contains(t)).collect();
    assert!(both.is_empty(), "keys name the changes {both:?}");
}

/// Why the laws that need the host's wiring do not run over a socket.
const NO_WIRING: &str = "(d) the law wires the site to a ledger and a sink; the adapter host keeps neither for a component";
const NO_LEDGER: &str = "(d) the law's subject is the core's Ledger, which no adapter serves";
const NO_SINKS: &str = "(d) the law's subject is the sink's limit and the caller's writer as the ports' fake keeps them; the law is run there, in the ports' own tests";

// One test per law group.

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn tickets_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("tickets", &laws, Some(s));
    let t = || s.tickets(&full(), C);
    let tw = || s.ticket_writes(&full(), C);
    score.law("recent_is_newest_updated_first", || {
        let mut h = open!("tickets", t());
        laws::tickets::recent_is_newest_updated_first(h.as_mut(), &Filter::default(), n32(2), b(50))
    });
    score.law("count_is_the_lists_length", || {
        let mut h = open!("tickets", t());
        laws::tickets::count_is_the_lists_length(h.as_mut(), &[Filter::default()], b(50))
    });
    score.law("a_count_it_cannot_express_is_refused", || {
        let mut h = open!("tickets", t());
        // The labels epic and tehas:running, in
        // tests/recorded/vocabulary/live/labels-first.json.
        let any = Filter {
            carrying_any: vec![Mark::Epic, Mark::State(State::Running)],
            ..Filter::default()
        };
        laws::tickets::a_count_it_cannot_express_is_refused(h.as_mut(), &any)
    });
    score.law("a_ticket_names_its_target_as_targets_does", || {
        let mut h = open!("tickets", t());
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::tickets::a_ticket_names_its_target_as_targets_does(h.as_mut(), &k(7), b(50))
    });
    score.law("carrying_any_takes_any_of_the_marks", || {
        let mut h = open!("tickets", t());
        // The labels epic and tehas:running, in
        // tests/recorded/vocabulary/live/labels-first.json.
        laws::tickets::carrying_any_takes_any_of_the_marks(
            h.as_mut(),
            &[Mark::Epic, Mark::State(State::Running)],
            b(50),
        )
    });
    score.law("blocker_takes_the_tickets_it_blocks", || {
        let mut h = open!("tickets", t());
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::tickets::blocker_takes_the_tickets_it_blocks(h.as_mut(), &k(7), b(50))
    });
    score.law("part_takes_the_parts_of_it", || {
        let mut h = open!("tickets", t());
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::tickets::part_takes_the_parts_of_it(h.as_mut(), &k(7), b(50))
    });
    score.law("mention_takes_the_tickets_that_mention_it", || {
        let mut h = open!("tickets", t());
        // Ticket 7, tests/recorded/issue-7/issue.json; the law's row
        // holds the call, so this ask stands for the shape it names.
        laws::tickets::mention_takes_the_tickets_that_mention_it(h.as_mut(), &k(7), &[k(8)], b(50))
    });
    score.law("a_mark_event_names_the_marks_id", || {
        let mut h = open!("tickets", tw());
        // Ticket 7, tests/recorded/issue-7/issue.json; the label
        // tehas:question, tests/recorded/vocabulary/live/labels-first.json.
        laws::tickets::a_mark_event_names_the_marks_id(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Question),
            b(50),
        )
    });
    score.law(
        "a_renamed_mark_keeps_its_id (no rename: recordings)",
        || {
            let mut h = open!("tickets", tw());
            laws::tickets::a_renamed_mark_keeps_its_id(
                h.as_mut(),
                &k(7),
                &Mark::Project(MarkName::new("bug").unwrap()),
                // The new name defect, which no recording holds: a
                // write's input, not recorded.
                &Mark::Project(MarkName::new("defect").unwrap()),
                b(50),
                &mut || {},
            )
        },
    );
    score.law("a_parent_holds_its_parts", || {
        let mut h = open!("tickets", t());
        // The recorded tickets, `keys`.
        laws::tickets::a_parent_holds_its_parts(h.as_mut(), &keys())
    });
    score.law("a_stable_id_survives_a_move (no move: recordings)", || {
        let mut h = open!("tickets", t());
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::tickets::a_stable_id_survives_a_move(h.as_mut(), &k(7), &mut |k| k.clone())
    });
    score.law("stable_ids_are_each_ones", || {
        let mut h = open!("tickets", t());
        // The recorded tickets, `keys`.
        laws::tickets::stable_ids_are_each_ones(h.as_mut(), &keys())
    });
    score.law("every_digest_answers_parent_or_refuses", || {
        let mut h = open!("tickets", t());
        // The recorded tickets, `keys`.
        laws::tickets::every_digest_answers_parent_or_refuses(
            h.as_mut(),
            &keys(),
            At::new(0),
            b(100),
        )
    });
    score.law("every_label_is_in_labels_in_order", || {
        let mut h = open!("tickets", t());
        // Ticket 27's labels in order, tests/recorded/issue-27/issue.json.
        let held = [(
            k(27),
            vec!["bug".into(), "tehas:shipped".into(), "not a label?".into()],
        )];
        laws::tickets::every_label_is_in_labels_in_order(h.as_mut(), &held, b(50))
    });
    score.law("kinds_hold_no_unknown", || {
        let mut h = open!("tickets", t());
        laws::tickets::kinds_hold_no_unknown(h.as_mut())
    });
    score.law("several_carries_each_closer", || {
        let mut h = open!("tickets", t());
        // The recorded tickets, `keys`.
        laws::tickets::several_carries_each_closer(h.as_mut(), &keys())
    });
    score.law("several_lists_merged_as_closed_since", || {
        let mut h = open!("tickets", t());
        // The recorded tickets, `keys`.
        laws::tickets::several_lists_merged_as_closed_since(h.as_mut(), &keys(), b(10))
    });
    score.law("removing_an_absent_mark_is_done", || {
        let mut h = open!("tickets", tw());
        // Ticket 7, tests/recorded/issue-7/issue.json, which does not
        // carry tehas:question, tests/recorded/vocabulary/live/labels-first.json.
        laws::tickets::removing_an_absent_mark_is_done(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Question),
        )
    });
    score.law("closing_a_closed_ticket_is_done", || {
        let mut h = open!("tickets", tw());
        // Ticket 27, closed, tests/recorded/issue-27/issue.json.
        laws::tickets::closing_a_closed_ticket_is_done(h.as_mut(), &k(27), &CloseReason::NotPlanned)
    });
    score.law("a_part_of_another_parent_is_refused", || {
        let mut h = open!("tickets", tw());
        // Tickets 7, 8 and 17: tests/recorded/issue-7/issue.json,
        // tests/recorded/issue-8/issue.json, tests/recorded/issue-17/issue.json.
        laws::tickets::a_part_of_another_parent_is_refused(h.as_mut(), &k(7), &k(8), &k(17))
    });
    score.law("an_account_that_cannot_be_assigned_is_refused", || {
        let mut h = open!("tickets", tw());
        // Ticket 7, tests/recorded/issue-7/issue.json. The account
        // id-mallory, which no recording holds: absent on purpose, the law
        // asks for what is not there (an account that cannot be assigned).
        laws::tickets::an_account_that_cannot_be_assigned_is_refused(
            h.as_mut(),
            &k(7),
            &AccountId::new("id-mallory"),
        )
    });
    score.law("a_part_has_its_own_title", || {
        let mut t = open!("tickets", s.tickets(&full(), C));
        // The parts read and the several read stand in the host's missing
        // words: the row of both asks in the law's place.
        laws::tickets::a_part_has_its_own_title(t.as_mut(), &k(7), &k(8))
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn writes_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("writes", &laws, Some(s));
    score.law("a_write_is_idempotent_by_its_inputs", || {
        let mut writer = Writer {
            tickets: open!("writes", s.ticket_writes(&full(), C)),
            blueprints: open!("writes", s.blueprint_writes(&full(), C)),
            code_host: open!("writes", s.code_host_writes(&full(), C)),
        };
        let mut t = open!("writes", s.tickets(&full(), C));
        laws::writes::a_write_is_idempotent_by_its_inputs(
            &mut writer,
            &Write::Prepare,
            &NoBlobs,
            || t.marks(ALL_MAX),
        )
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn code_host_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let releases = laws.serve(RELEASES);
    let s = host.site.as_ref();
    let r = releases.site.as_ref();
    let mut score = Score::new("code_host", &laws, Some(s));
    let c = || s.code_host(&full(), C);
    let cw = || s.code_host_writes(&full(), C);
    let at = head();
    // The release laws read the recorded releases host, so their rows'
    // calls are asked there too.
    score.site = Some(r);
    score.law("recent_tags_are_newest_first", || {
        // The tags in GitHub's order by the date of the commit, where
        // v1.1.0 is made after v1.2.0:
        // tests/recorded/rec-widget/releases/g-TagsByTime-after_null.json.
        let mut h = open!("code_host", r.code_host(&full(), C));
        laws::code_host::recent_tags_are_newest_first(
            h.as_mut(),
            n32(2),
            b(50),
            &[tag("v1.2.0"), tag("v1.1.0")],
        )
    });
    score.law("recent_releases_are_newest_first", || {
        // The recordings hold the whole list and no page of two.
        let mut h = open!("code_host", r.code_host(&full(), C));
        laws::code_host::recent_releases_are_newest_first(
            h.as_mut(),
            n32(2),
            b(100),
            &tag("v1.1.0"),
        )
    });
    score.law("the_marked_release_is_the_latest", || {
        // The latest release, v1.1.0, tests/recorded/releases/fixture/latest.json.
        let mut h = open!("code_host", r.code_host(&full(), C));
        laws::code_host::the_marked_release_is_the_latest(h.as_mut(), &tag("v1.1.0"))
    });
    score.law("a_release_gives_its_notes", || {
        // The releases v1.1.0 and v1.0.0:
        // tests/recorded/releases/fixture/release-v1.1.0.json and
        // tests/recorded/releases/fixture/ref-v1.0.0.json.
        let mut h = open!("code_host", r.code_host(&full(), C));
        laws::code_host::a_release_gives_its_notes(h.as_mut(), &tag("v1.1.0"), &tag("v1.0.0"))
    });
    score.site = Some(s);
    score.law("the_sites_way_merges_and_an_unknown_one_is_refused", || {
        let mut h = open!("code_host", cw());
        // Change 20, tests/recorded/code-host/widget/changes-OPEN.json; the
        // head, `head`.
        laws::code_host::the_sites_way_merges_and_an_unknown_one_is_refused(h.as_mut(), cn(20), &at)
    });
    score.law("checks_hold_the_newest_run_of_each_app_and_name", || {
        let mut h = open!("code_host", c());
        // The run build at the head, passed, in `head`'s recording.
        laws::code_host::checks_hold_the_newest_run_of_each_app_and_name(
            h.as_mut(),
            &at,
            "build",
            &CheckStatus::Done(Conclusion::Passed),
        )
    });
    score.law("two_apps_runs_of_one_name_are_both_held", || {
        let mut h = open!("code_host", c());
        // The run build at the head, in `head`'s recording.
        laws::code_host::two_apps_runs_of_one_name_are_both_held(h.as_mut(), &at, "build")
    });
    score.law("two_suites_runs_of_one_name_are_both_held", || {
        let mut h = open!("code_host", c());
        // The run test at the head, in `head`'s recording.
        laws::code_host::two_suites_runs_of_one_name_are_both_held(h.as_mut(), &at, "test")
    });
    score.law("a_failed_status_beside_a_passing_run_fails", || {
        let mut h = open!("code_host", c());
        laws::code_host::a_failed_status_beside_a_passing_run_fails(
            h.as_mut(),
            &at,
            "build",
            // The status deploy, which no recording holds (the statuses
            // at the head are empty): feeds a law not run, the checks are
            // not served, tehas-app/tehas-factory#4602.
            "deploy",
        )
    });
    score.law("branch_checks_are_the_branch_then_its_checks", || {
        let mut h = open!("code_host", c());
        laws::code_host::branch_checks_are_the_branch_then_its_checks(
            h.as_mut(),
            &branch("main"),
            // The branch gone/branch, which no recording holds: absent on
            // purpose, the law asks for what is not there.
            &branch("gone/branch"),
            "build",
        )
    });
    score.law("a_change_gives_its_reviews_and_notes", || {
        let mut h = open!("code_host", c());
        // The one review and the one note Bob left on change 21: their
        // texts, file and line are the seed's, their ids and times the
        // site's, read from the book, so a new capture needs no change
        // here. The plugin folds a login to lower case, so it gives Bob
        // as bob.
        let (review, note) = ("looks well done", "use the port here");
        let reviews = ("pulls.reviews", PROJECT, 21);
        let notes = ("pulls.review_comments", PROJECT, 21);
        let (Some((r, reviewed)), Some((n, noted))) = (
            recorded_item(&laws.book, reviews, review, "submitted_at"),
            recorded_item(&laws.book, notes, note, "created_at"),
        ) else {
            return Err(laws::Broken {
                law: "code_host".to_string(),
                what: "the book holds no review or note of change 21".to_string(),
            });
        };
        laws::code_host::a_change_gives_its_reviews_and_notes(
            h.as_mut(),
            cn(21),
            &[(r, "bob", reviewed, review)],
            &[(n, "bob", noted, note, "src/main.rs", 7)],
        )
    });
    score.law("a_change_without_reviews_gives_none", || {
        let mut h = open!("code_host", c());
        // Change 23, tests/recorded/code-host/widget/changes-OPEN.json.
        laws::code_host::a_change_without_reviews_gives_none(h.as_mut(), cn(23))
    });
    score.law("conversation_is_the_changes_conversation", || {
        let mut h = open!("code_host", c());
        // Change 21, tests/recorded/code-host/widget/numbers-21-22.json.
        laws::code_host::conversation_is_the_changes_conversation(h.as_mut(), cn(21))
    });
    score.law("may_write_never_guesses_a_name_it_does_not_know", || {
        let mut h = open!("code_host", c());
        laws::code_host::may_write_never_guesses_a_name_it_does_not_know(
            h.as_mut(),
            &Login::new("alice"),
            // The made-up login outsider-kq4w9, which no account on the
            // site holds, tests/recorded/rec-widget/
            // collaborators-outsider-kq4w9-permission.json.
            &Login::new("outsider-kq4w9"),
        )
    });
    score.law("carrying_takes_changes_with_every_mark", || {
        let mut h = open!("code_host", c());
        // The label tehas:refreshing,
        // tests/recorded/vocabulary/live/labels-first.json.
        laws::code_host::carrying_takes_changes_with_every_mark(
            h.as_mut(),
            &[Mark::State(State::Refreshing)],
        )
    });
    score.law("updated_is_at_or_after_every_time", || {
        let mut h = open!("code_host", c());
        laws::code_host::updated_is_at_or_after_every_time(h.as_mut())
    });
    score.law("a_change_gives_its_base_and_what_its_text_closes", || {
        // Change 20 is open on the base `a0` twenty times, in
        // tests/recorded/code-host/widget/changes-OPEN.json, whose closing
        // references name number 7; its text is not recorded.
        let mut h = open!("code_host", c());
        laws::code_host::a_change_gives_its_base_and_what_its_text_closes(
            h.as_mut(),
            cn(20),
            &commit(&"a0".repeat(20)),
            &[Ref::Here(bp(7))],
        )
    });
    score.law(
        "merge_at_a_moved_head_is_a_conflict (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            // Change 20, tests/recorded/code-host/widget/changes-OPEN.json.
            laws::code_host::merge_at_a_moved_head_is_a_conflict(h.as_mut(), cn(20), &mut |_| {})
        },
    );
    score.law("merge_at_the_proposed_head (no push: recordings)", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        laws::code_host::merge_at_the_proposed_head(
            h.as_mut(),
            &proposal("bump-1", &files),
            &proposal("bump-2", &files),
            &blobs,
            &mut |_| {},
        )
    });
    score.law("merge_again_is_done_and_merges_nothing", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_again_is_done_and_merges_nothing(h.as_mut(), cn(20))
    });
    score.law("a_closed_proposal_opens_anew", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        laws::code_host::a_closed_proposal_opens_anew(
            h.as_mut(),
            &proposal("bump-3", &files),
            &blobs,
        )
    });
    score.law("takeover_by_shape (no branch left: recordings)", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        let mut n = 0;
        laws::code_host::takeover_by_shape(h.as_mut(), &files, &blobs, &mut |_| {
            n += 1;
            laws::code_host::Leftover {
                branch: branch(&format!("left-{n}")),
                base: head(),
                into: branch("main"),
            }
        })
    });
    score.law(
        "merge_as_at_a_moved_head_is_a_conflict (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            // Change 20, tests/recorded/code-host/widget/changes-OPEN.json.
            laws::code_host::merge_as_at_a_moved_head_is_a_conflict(h.as_mut(), cn(20), &mut |_| {})
        },
    );
    score.law("merge_as_into_another_base_is_a_conflict", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_into_another_base_is_a_conflict(
            h.as_mut(),
            cn(20),
            &branch("next"),
        )
    });
    score.law(
        "merge_as_after_the_base_changed_is_a_conflict (no edit: recordings)",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_as_after_the_base_changed_is_a_conflict(
                h.as_mut(),
                cn(20),
                &mut |_| {},
            )
        },
    );
    score.law(
        "merge_as_of_one_merged_into_another_base_is_a_conflict",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_as_of_one_merged_into_another_base_is_a_conflict(
                h.as_mut(),
                cn(20),
                &branch("next"),
            )
        },
    );
    score.law(
        "merge_as_compares_the_head_before_the_base (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_as_compares_the_head_before_the_base(
                h.as_mut(),
                cn(20),
                &branch("next"),
                &mut |_| {},
            )
        },
    );
    score.law("merge_as_drops_the_head_only_after_the_merge", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_drops_the_head_only_after_the_merge(h.as_mut(), cn(20), cn(22))
    });
    score.law("merge_as_drops_no_branch_of_another_project", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_drops_no_branch_of_another_project(h.as_mut(), cn(21))
    });
    score.law("merge_as_drops_no_default_branch", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_drops_no_default_branch(h.as_mut(), cn(20))
    });
    score.law(
        "merge_as_of_one_merged_at_another_head_is_not_mergeable (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_as_of_one_merged_at_another_head_is_not_mergeable(
                h.as_mut(),
                cn(20),
                &mut |_| {},
            )
        },
    );
    score.law("merge_as_of_a_closed_change_is_not_mergeable", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_of_a_closed_change_is_not_mergeable(h.as_mut(), cn(20))
    });
    score.law(
        "merge_as_names_a_branch_that_moved (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_as_names_a_branch_that_moved(h.as_mut(), cn(20), &mut |_| {})
        },
    );
    score.law("merge_as_again_is_done_again", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_again_is_done_again(h.as_mut(), cn(20), cn(22))
    });
    score.law("merge_as_sets_a_subject_or_refuses_it", || {
        let mut h = open!("code_host", cw());
        laws::code_host::merge_as_sets_a_subject_or_refuses_it(h.as_mut(), cn(20), "Merge it")
    });
    score.law("set_draft_goes_both_ways", || {
        let mut h = open!("code_host", cw());
        laws::code_host::set_draft_goes_both_ways(h.as_mut(), cn(20))
    });
    score.law("a_diff_past_its_limit_is_too_large", || {
        let mut h = open!("code_host", c());
        laws::code_host::a_diff_past_its_limit_is_too_large(h.as_mut(), cn(21), 64)
    });
    score.law("merge_ways_are_the_projects", || {
        let mut h = open!("code_host", c());
        let mut ways = MergeWays::new();
        (ways.merge, ways.squash, ways.rebase) = (true, true, true);
        laws::code_host::merge_ways_are_the_projects(h.as_mut(), ways)
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn lists_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("lists", &laws, Some(s));
    // The held counts are the recordings' own. The list: the 22 tickets
    // of the seeded project, numbers 1 to 27 but the changes 20 to 24,
    // captured and restated to acme/widget. The history of ticket 7: 10
    // events, in tests/recorded/issue-7/history.json.
    score.law("past_the_bound_is_unread", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        laws::lists::past_the_bound_is_unread(|bound| h.list(&Filter::default(), bound), 22)
    });
    score.law("last_n_is_never_cut", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        laws::lists::last_n_is_never_cut(|win| h.history(&k(7), win, None), 10)
    });
    score.law("more_is_exact", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        // 9 of the 10: the site holds 10 events of ticket 7, and the
        // plugin drops by design the one that labels "not a label?",
        // which names no label of ours.
        laws::lists::more_is_exact(|win| h.history(&k(7), win, None), 9)
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn board_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("board", &laws, Some(s));
    score.law("as_blockers_name_each_number", || {
        let mut h = open!("board", s.board(&full(), C));
        // Ticket 7 open, tests/recorded/issue-7/issue.json; ticket 27
        // closed, tests/recorded/issue-27/issue.json; change 21 merged,
        // tests/recorded/code-host/widget/numbers-21-22.json.
        let n = |x| NonZeroU64::new(x).unwrap();
        let ticket = |x: u64, st| Ok(Blocker::new(Ref::Here(Item::Ticket(k(x))), st));
        let change = |x: u64, st| Ok(Blocker::new(Ref::Here(Item::Change(cn(x))), st));
        laws::board::as_blockers_name_each_number(
            h.as_mut(),
            &[
                (n(7), ticket(7, BlockerState::Open)),
                (n(27), ticket(27, BlockerState::Closed)),
                (n(21), change(21, BlockerState::Merged)),
            ],
        )
    });
    score.law("one_item_fails_alone", || {
        let mut h = open!("board", s.board(&full(), C));
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history = Some(Window::Whole(b(3)));
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::board::one_item_fails_alone(h.as_mut(), &ask, b(50), &k(7))
    });
    score.law("a_window_per_kind_cuts_no_other", || {
        let mut h = open!("board", s.board(&full(), C));
        let mut t = open!("board", s.tickets(&full(), C));
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history = Some(Window::Last(n32(2)));
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(b(50))),
            (HappenedKind::Unmarked, Window::Last(n32(1))),
        ];
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::board::a_window_per_kind_cuts_no_other(h.as_mut(), t.as_mut(), &k(7), &ask)
    });
    score.end();
}

/// The names of the project's labels as the site gave them when the answer
/// was captured, in its order.
fn recorded_labels(book: &Book) -> Vec<String> {
    let root = book.root.as_ref().expect("the recordings are named");
    let list = book
        .exchanges
        .iter()
        .find(|x| x.operation == "LabelsWithIds" && x.instance == PROJECT)
        .expect("the book holds the list of labels");
    let answer = answer_of(&root.join(&list.recording), list.form);
    let read: serde_json::Value = serde_json::from_slice(&answer.body).expect("the list reads");
    let labels = &read["data"]["repository"]["labels"];
    let nodes = labels["nodes"].as_array().expect("the labels");
    assert_eq!(labels["totalCount"], nodes.len(), "one answer holds them");
    nodes
        .iter()
        .map(|l| l["name"].as_str().expect("a name").to_string())
        .collect()
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn labels_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("labels", &laws, Some(s));
    let held = recorded_labels(&laws.book);
    score.law("every_label_is_named_or_counted", || {
        let mut h = open!("labels", s.tickets(&full(), C));
        laws::labels::every_label_is_named_or_counted(h.as_mut(), &held, ALL_MAX)
    });
    score.law("past_the_bound_is_cut", || {
        let mut h = open!("labels", s.tickets(&full(), C));
        laws::labels::past_the_bound_is_cut(h.as_mut(), held.len() as u32)
    });
    score.law("a_tickets_labels_are_in_the_list", || {
        let mut h = open!("labels", s.tickets(&full(), C));
        // Ticket 7, tests/recorded/issue-7/issue.json.
        laws::labels::a_tickets_labels_are_in_the_list(h.as_mut(), &[k(7)], ALL_MAX)
    });
    score.end();
}

/// The law's subject is a site that keeps no record of a link's time.
const KEEPS_A_RECORD: &str = "(d) the law's subject is a site that does not record when a link was made, and this one does; the law is run there, in the ports' own tests";

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn parts_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("parts", &laws, Some(s));
    // Tickets 7 and 27, tests/recorded/issue-7 and issue-27; 99 names
    // nothing. The times stand open until the site is asked for them.
    score.law("one_answer_for_each_key", || {
        let mut h = open!("parts", s.tickets(&full(), C));
        laws::parts::one_answer_for_each_key(h.as_mut(), &[k(7), k(27)], &k(99))
    });
    score.law("since_the_newest_link", || {
        let mut h = open!("parts", s.tickets(&full(), C));
        laws::parts::since_the_newest_link(h.as_mut(), &[(k(7), None, None)])
    });
    score.law("an_unseen_event_is_cut", || {
        let mut h = open!("parts", s.tickets(&full(), C));
        laws::parts::an_unseen_event_is_cut(h.as_mut(), &k(7), &k(27))
    });
    score.not_run("a_site_without_a_record_refuses_each", KEEPS_A_RECORD);
    score.law("a_move_is_in_the_history", || {
        let mut h = open!("parts", s.tickets(&full(), C));
        laws::parts::a_move_is_in_the_history(h.as_mut(), &k(7), At::new(0))
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn runs_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("runs", &laws, Some(s));
    // The head of change 20. Its runs stand open until the site is asked.
    let filter = RunFilter {
        head_commit: Some(CommitId::new("e1".repeat(20)).expect("a commit")),
        ..RunFilter::default()
    };
    score.law("a_list_keeps_its_filter", || {
        let mut h = open!("runs", s.runs(&full(), C));
        laws::runs::a_list_keeps_its_filter(h.as_mut(), &filter, &[])
    });
    score.law("a_listed_run_reads_back_the_same", || {
        let mut h = open!("runs", s.runs(&full(), C));
        laws::runs::a_listed_run_reads_back_the_same(h.as_mut(), &filter)
    });
    score.law("an_unknown_run_is_not_found", || {
        let mut h = open!("runs", s.runs(&full(), C));
        laws::runs::an_unknown_run_is_not_found(h.as_mut(), RunId::new(1).expect("a run"))
    });
    score.law("a_failure_is_never_no_runs", || {
        // The recordings hold no answer for this list, so the site is down.
        let mut h = open!("runs", s.runs(&full(), C));
        laws::runs::a_failure_is_never_no_runs(h.as_mut())
    });
    score.end();
}

/// The host asks a component of 3.1.0 `work-items` of all the keys at once.
#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn items_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("items", &laws, Some(s));
    let ask = || {
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history = Some(Window::Last(n32(2)));
        ask
    };
    score.law("each_is_its_work_item", || {
        let mut h = open!("items", s.board(&full(), C));
        // Ticket 7 open and ticket 27 closed, tests/recorded/issue-7 and
        // issue-27; 99 names nothing.
        laws::items::each_is_its_work_item(h.as_mut(), &[k(7), k(27), k(99)], &ask())
    });
    score.law("one_past_a_bound_fails_alone", || {
        let mut h = open!("items", s.board(&full(), C));
        let mut ask = ask();
        ask.history = Some(Window::Whole(b(3)));
        // Ticket 7 has 10 events, tests/recorded/issue-7/history.json.
        laws::items::one_past_a_bound_fails_alone(h.as_mut(), &ask, &k(7), &[k(27)])
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn untold_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("untold", &laws, Some(s));
    let bl = || s.blueprints(&full(), C);
    let c = || s.code_host(&full(), C);
    // Every request the component asks has a line of the log.
    let mut sent = || laws.log.len() as u64;
    // Blueprint 7 and change 21, both edited, and 21 closes a blueprint:
    // tests/recorded/rec-widget.
    score.law("untold_asks_nothing_and_stays", || {
        let (mut b, mut c) = (open!("untold", bl()), open!("untold", c()));
        laws::untold::untold_asks_nothing_and_stays(
            b.as_mut(),
            bp(7),
            c.as_mut(),
            cn(21),
            &mut sent,
        )
    });
    score.law("our_own_handles_tell_all", || {
        let (b, c) = (open!("untold", bl()), open!("untold", c()));
        laws::untold::our_own_handles_tell_all(b.as_ref(), c.as_ref())
    });
    score.law("a_field_is_told_or_named", || {
        let (mut b, mut c) = (open!("untold", bl()), open!("untold", c()));
        laws::untold::a_field_is_told_or_named(b.as_mut(), bp(7), c.as_mut(), cn(21))
    });
    score.law("a_link_asks_nothing", || {
        let mut t = open!("untold", s.tickets(&full(), C));
        let (mut b, mut c) = (open!("untold", bl()), open!("untold", c()));
        laws::untold::a_link_asks_nothing(
            s,
            (t.as_mut(), &k(7)),
            (b.as_mut(), bp(7)),
            (c.as_mut(), cn(21)),
            "https://evil.test/",
            &mut sent,
        )
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn history_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("history", &laws, Some(s));
    score.law("oldest_first", || {
        let mut h = open!("history", s.tickets(&full(), C));
        // Ticket 7's history, tests/recorded/issue-7/history.json.
        laws::history::oldest_first(h.as_mut(), &k(7))
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn blueprints_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("blueprints", &laws, Some(s));
    let bl = || s.blueprints(&full(), C);
    let bw = || s.blueprint_writes(&full(), C);
    score.law("attachments_in_a_text_are_the_blueprints", || {
        let mut h = open!("blueprints", bl());
        // Blueprint 7, tests/recorded/issue-7/issue.json.
        laws::blueprints::attachments_in_a_text_are_the_blueprints(h.as_mut(), bp(7))
    });
    score.law("an_authors_relation_is_given", || {
        let mut h = open!("blueprints", bl());
        let mut c = open!("blueprints", s.code_host(&full(), C));
        laws::blueprints::an_authors_relation_is_given(
            h.as_mut(),
            bp(7),
            c.as_mut(),
            cn(21),
            // The site answers CONTRIBUTOR for the author of blueprint 7
            // and of change 21: the organization's membership is private,
            // so it does not say member. The plugin reads CONTRIBUTOR as
            // none of the relations the ports name: outside.
            Relation::Outside,
        )
    });
    score.law("a_changes_number_is_no_blueprint", || {
        let mut h = open!("blueprints", bl());
        // Number 21 is a change, tests/recorded/code-host/widget/numbers-21-22.json.
        laws::blueprints::a_changes_number_is_no_blueprint(h.as_mut(), bp(21))
    });
    score.law("several_edits_are_each_ones", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::several_edits_are_each_ones(h.as_mut(), &edited(), b(EDITS))?;
        edits_as_recorded(h.body_edits(bp(7), b(EDITS)))
    });
    score.law("an_attachment_has_a_link_and_a_pasted_one_no_name", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::an_attachment_has_a_link_and_a_pasted_one_no_name(
            h.as_mut(),
            bp(7),
            // The file plan.pdf, which no recording holds: feeds a law not
            // run, a read the plugin does not serve at rc.5, tehas-app/tehas-plugin-github#57.
            &["plan.pdf"],
            1,
        )
    });
    score.law("only_its_own_comment_is_edited", || {
        let mut h = open!("blueprints", bw());
        let mut other = open!(
            "blueprints",
            s.blueprint_writes(&Actor::Ours(Scope::Agent), C)
        );
        laws::blueprints::only_its_own_comment_is_edited(
            h.as_mut(),
            other.as_mut(),
            bp(7),
            // The comments ours and theirs, which no recording holds:
            // feeds a law not run, the write handles refuse at their opening, tehas-app/tehas-plugin-github#56.
            &CommentId::new("ours"),
            &[CommentId::new("theirs")],
        )
    });
    score.law("an_edit_moves_the_revision", || {
        let mut h = open!("blueprints", bw());
        // Blueprint 7, tests/recorded/issue-7/issue.json.
        laws::blueprints::an_edit_moves_the_revision(h.as_mut(), bp(7))
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn cites_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("cites", &laws, Some(s));
    score.law("a_link_is_the_items_own", || {
        let mut t = open!("cites", s.tickets(&full(), C));
        let mut bl = open!("cites", s.blueprints(&full(), C));
        let mut c = open!("cites", s.code_host(&full(), C));
        // Ticket 7, tests/recorded/issue-7/issue.json; blueprint 8,
        // tests/recorded/issue-8/issue.json; change 21 and its closing
        // reference acme/docs 3,
        // tests/recorded/code-host/widget/numbers-21-22.json.
        laws::cites::a_link_is_the_items_own(
            t.as_mut(),
            &k(7),
            bl.as_mut(),
            bp(8),
            c.as_mut(),
            cn(21),
            Ref::Elsewhere {
                project: ProjectName::new("acme/docs"),
                item: ItemName::new("acme/docs 3"),
            },
        )
    });
    score.end();
}

/// Why the named law of the site's own word does not run over a socket at
/// this release: the component's own answer stands refused at its opening
/// under its own reason, and the law is run on the fake, in the ports' own
/// tests, until the realm half of the site's words is served.
const NO_CITE: &str = "(d) the component names no item by its own word in a text at this release: its names_in answers none; the law is run there, in the ports' own tests over the fake";

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn named_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("named", &laws, Some(s));
    // The published component names an item by its whole link and answers
    // its own pages: these laws run over the socket. The site's own word
    // in a text stands refused, and that law is run on the fake.
    score.law("an_items_own_link_names_it", || {
        let link = WebLink::new("https://github.com/acme/widget/issues/7")
            .expect("the ticket's own address is a whole link");
        laws::named::an_items_own_link_names_it(
            s,
            &link,
            &ProjectName::new(PROJECT),
            &Item::Ticket(TicketKey::Number(NonZeroU64::new(7).expect("7 is no zero"))),
        )
    });
    score.not_run("a_cite_names_its_item", NO_CITE);
    score.law("nothing_in_code_is_named", || {
        // The cite acme/widget 7, held in code; the recorded project is
        // acme/widget.
        laws::named::nothing_in_code_is_named(s, "acme/widget 7")
    });
    score.law("the_remote_of_a_project_names_it", || {
        let mut h = open!("named", s.code_host(&full(), C));
        laws::named::the_remote_of_a_project_names_it(s, h.as_mut(), &ProjectName::new(PROJECT))
    });
    score.law("a_page_is_on_the_sites_host", || {
        laws::named::a_page_is_on_the_sites_host(s)
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn marks_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("marks", &laws, Some(s));
    // The label bug, tests/recorded/vocabulary/live/labels-first.json.
    let ours = [Mark::Project(MarkName::new("bug").unwrap())];
    score.law("prepare_one_makes_the_mark_held", || {
        let mut h = open!("marks", s.ticket_writes(&full(), C));
        // The label tehas:millwright-escalated,
        // tests/recorded/vocabulary/live/labels-first.json.
        laws::marks::prepare_one_makes_the_mark_held(h.as_mut(), &Mark::State(State::Escalated))
    });
    score.law("every_mark_names_a_word", || {
        laws::marks::every_mark_names_a_word(s, &ours)
    });
    for m in laws::marks::factory_marks().iter().chain(&ours) {
        score.law(
            &format!("a_cited_mark_reads_back_as_its_name {m:?}"),
            || {
                let mut h = open!("marks", s.blueprint_writes(&full(), C));
                // Blueprint 7, tests/recorded/issue-7/issue.json.
                laws::marks::a_cited_mark_reads_back_as_its_name(s, h.as_mut(), bp(7), m)
            },
        );
    }
    score.law("a_mark_keeps_its_time_over_a_rename", || {
        let mut h = open!("marks", s.ticket_writes(&full(), C));
        // The rename of the word bug to buggy, on the write handle whose
        // opening the plugin refuses.
        laws::marks::a_mark_keeps_its_time_over_a_rename(
            h.as_mut(),
            &Mark::Project(MarkName::new("bug").unwrap()),
            &Mark::Project(MarkName::new("buggy").unwrap()),
            b(50),
            &mut || {},
        )
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn delta_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("delta", &laws, Some(s));
    score.law("a_change_comment_is_in_the_change_delta", || {
        let mut h = open!("delta", s.code_host_writes(&full(), C));
        let mut t = open!("delta", s.tickets(&full(), C));
        let mut bl = open!("delta", s.blueprints(&full(), C));
        // Change 21, tests/recorded/code-host/widget/numbers-21-22.json.
        laws::delta::a_change_comment_is_in_the_change_delta(
            h.as_mut(),
            t.as_mut(),
            bl.as_mut(),
            cn(21),
        )
    });
    score.law("tickets_page_on", || {
        let mut h = open!("delta", s.tickets(&full(), C));
        laws::delta::tickets_page_on(h.as_mut(), None, b(1))
    });
    score.law("blueprints_page_on", || {
        let mut h = open!("delta", s.blueprints(&full(), C));
        laws::delta::blueprints_page_on(h.as_mut(), None, b(1))
    });
    score.law("changes_page_on", || {
        for named in ["behind", "last"] {
            let written = laws.on_a_written_list(named);
            let host = written.serve(PROJECT);
            let mut h = open!("delta", host.site.code_host(&full(), C));
            laws::delta::changes_page_on(h.as_mut(), None, b(1), &[cn(2)])?;
        }
        Ok(())
    });
    score.law("a_touched_ticket_waits_a_minute", || {
        let written = laws.on_a_list_just_touched();
        let host = written.serve(PROJECT);
        let mut h = open!("delta", host.site.tickets(&full(), C));
        laws::delta::a_touched_ticket_waits_a_minute(h.as_mut(), &k(2), &mut || {
            written.a_minute_on()
        })
    });
    score.law("a_touched_blueprint_waits_a_minute", || {
        let written = laws.on_a_list_just_touched();
        let host = written.serve(PROJECT);
        let mut h = open!("delta", host.site.blueprints(&full(), C));
        laws::delta::a_touched_blueprint_waits_a_minute(h.as_mut(), bp(2), &mut || {
            written.a_minute_on()
        })
    });
    score.law("a_touched_change_waits_a_minute", || {
        let written = laws.on_a_list_just_touched();
        let host = written.serve(PROJECT);
        let mut h = open!("delta", host.site.code_host(&full(), C));
        laws::delta::a_touched_change_waits_a_minute(h.as_mut(), cn(2), &mut || {
            written.a_minute_on()
        })
    });
    score.law("a_changed_ticket_has_its_parts", || {
        let mut t = open!("delta", s.tickets(&full(), C));
        // The ticket 7 whose parts the delta would carry,
        // tests/recorded/issue-7/issue.json; the delta read is not served.
        laws::delta::a_changed_ticket_has_its_parts(t.as_mut(), &k(7))
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn search_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("search", &laws, Some(s));
    score.law("first_n_by_relevance", || {
        let mut h = open!("search", s.blueprints(&full(), C));
        // The word alpha, tests/recorded/search/alpha-titles/page-1.json.
        laws::search::first_n_by_relevance(|n| h.search("alpha", Within::Titles, None, n), 3)
    });
    score.law("titles_only_matches_titles", || {
        let mut h = open!("search", s.blueprints(&full(), C));
        // The word alpha: tests/recorded/search/alpha-titles/page-1.json
        // and tests/recorded/search/alpha-everything/page-1.json.
        laws::search::titles_only_matches_titles(
            |within| h.search("alpha", within, None, n32(50)),
            |hit: &BlueprintHit| hit.title.as_str(),
            "alpha",
        )
    });
    score.law("words_never_widen", || {
        let mut h = open!("search", s.tickets(&full(), C));
        // A hit's title and its text together, as the ports law reads a
        // search of everything: the text is the one the site gave the
        // ticket in the recorded search answers, a digest carrying none.
        let text = |d: &TicketDigest| {
            let body = match &d.key {
                TicketKey::Number(n) => recorded_text(&laws.book, PROJECT, n.get()),
                TicketKey::Key(_) => None,
            };
            format!("{} {}", d.title, body.unwrap_or_default())
        };
        laws::search::words_never_widen(
            |words, within| h.search(words, within, None, n32(50)),
            |d: &TicketDigest| d.title.as_str(),
            text,
            // The words alpha and alpha docs, in titles and in everything:
            // tests/recorded/rec-widget/g-SearchIssues-50-*alpha*.json.
            &["alpha", "alpha docs"],
        )
    });
    score.end();
}

/// The blueprint whose body each marker law reads, one text a law, as
/// the ports' own run gives each its own: the seeded tickets 6 and 9 to
/// 15, each holding the one text its law names, and 7, whose body holds
/// the markers in their order. One body cannot serve them all: a law of
/// an unreadable marker needs no readable one of its kind beside it.
const MARKER_TEXTS: &[(&str, u64)] = &[
    // `> <!-- tehas:blocked by=1 -->`
    ("a_quoted_marker_is_no_marker", 6),
    // `<!-- tehas:blocked by=x -->`
    ("a_bad_field_is_unreadable", 9),
    // `<!-- tehas:blocked by=01 -->`
    ("leading_zeros_are_unreadable", 10),
    // `<!-- tehas:blocked by=1,2,...,21 -->`, one over the limit of 20.
    ("a_list_over_its_limit_is_unreadable", 11),
    // `tehas:blocked by=x`, unwrapped.
    ("a_bare_marker_is_bare", 12),
    // `The tehas:blocked words have no field here.`
    ("words_without_a_field_are_prose", 13),
    // `<!-- tehas:last-attempt base=0...0 -->` with no close line.
    ("a_block_without_its_close_is_unreadable", 14),
    // `<!-- tehas:park kind=park issue=9 turn=1 -->`, of blueprint 9.
    ("another_items_marker_does_not_read", 15),
    ("markers_keep_their_order", 7),
];

/// The blueprint the marker law `law` reads, from [`MARKER_TEXTS`].
fn marker_text(law: &str) -> BlueprintNo {
    let (_, no) = MARKER_TEXTS
        .iter()
        .find(|(l, _)| *l == law)
        .unwrap_or_else(|| panic!("{law}: no marker text"));
    bp(*no)
}

/// Each marker law of a body reads a text of its own: no two share a
/// blueprint, and each body the markers test reads has its row.
#[test]
fn each_marker_law_reads_its_own_text() {
    let mut numbers: Vec<u64> = MARKER_TEXTS.iter().map(|(_, n)| *n).collect();
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), MARKER_TEXTS.len(), "{MARKER_TEXTS:?}");
    let ours = include_str!("plugin_laws_tests.rs");
    let test = ours
        .split_once("\nfn markers_laws() {\n")
        .and_then(|(_, b)| b.split("\n}\n").next())
        .expect("the markers test");
    let asked: Vec<&str> = test
        .split("body!(\"")
        .skip(1)
        .filter_map(|b| b.split('"').next())
        .collect();
    assert_eq!(asked.len(), MARKER_TEXTS.len(), "{asked:?}");
    for law in asked {
        marker_text(law);
    }
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn markers_laws() {
    use laws::markers::{self as m, Text};
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("markers", &laws, Some(s));
    let kind = MarkerKind::Blocked;
    macro_rules! body {
        ($name:literal, |$at:ident| $law:expr) => {
            score.law($name, || {
                let mut h = open!("markers", s.blueprints(&full(), C));
                // The law's own blueprint, `MARKER_TEXTS`.
                let $at = Text::Body(h.as_mut(), marker_text($name));
                $law
            });
        };
    }
    body!("a_quoted_marker_is_no_marker", |at| {
        m::a_quoted_marker_is_no_marker(at)
    });
    body!("a_bad_field_is_unreadable", |at| {
        m::a_bad_field_is_unreadable(at, &kind)
    });
    body!("leading_zeros_are_unreadable", |at| {
        m::leading_zeros_are_unreadable(at, &kind)
    });
    body!("a_list_over_its_limit_is_unreadable", |at| {
        m::a_list_over_its_limit_is_unreadable(at)
    });
    body!("a_bare_marker_is_bare", |at| m::a_bare_marker_is_bare(
        at, &kind, None
    ));
    body!("words_without_a_field_are_prose", |at| {
        m::words_without_a_field_are_prose(at)
    });
    // The ports' own order for this law, which the seeded blueprint 7's
    // text answers with: an unreadable blocked marker, a good one,
    // another unreadable, then the hold cleared. The old fixture named
    // only the hold cleared, an order with no marker on each side of a
    // good one, which fails the law before it reads.
    let order = vec![
        Marker::Unreadable {
            kind: MarkerKind::Blocked,
        },
        Marker::Blocked {
            by: vec![Ref::Here(k(1))],
        },
        Marker::Unreadable {
            kind: MarkerKind::Blocked,
        },
        Marker::HoldCleared,
    ];
    body!("markers_keep_their_order", |at| {
        m::markers_keep_their_order(at, &order)
    });
    body!("another_items_marker_does_not_read", |at| {
        m::another_items_marker_does_not_read(at, &MarkerKind::Park)
    });
    // A block's open line with no close: the last attempt, as in the
    // ports' own run; a blocked marker has no close line.
    body!("a_block_without_its_close_is_unreadable", |at| {
        m::a_block_without_its_close_is_unreadable(at, &MarkerKind::LastAttempt)
    });
    score.law("a_cited_marker_is_no_marker", || {
        let mut h = open!("markers", s.blueprint_writes(&full(), C));
        let marker = Marker::HoldCleared;
        // What a person types to make the marker: the text the plugin
        // itself writes for it, which its cite holds, not the ports'
        // fake's own word for it.
        let typed = s.marker_text(&marker);
        m::a_cited_marker_is_no_marker(h.as_mut(), bp(7), &marker, &typed)
    });
    score.law("an_unreadable_marker_is_kept", || {
        let mut h = open!("markers", s.blueprint_writes(&full(), C));
        // Blueprint 7, tests/recorded/issue-7/issue.json.
        m::an_unreadable_marker_is_kept(h.as_mut(), bp(7))
    });
    score.law("a_written_marker_is_held", || {
        // The hold-cleared marker: what the component's one render writes
        // for it, the site must say holds a marker of ours.
        m::a_written_marker_is_held(s, &[Marker::HoldCleared])
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn scopes_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let releases = laws.serve(RELEASES);
    let s = host.site.as_ref();
    let r = releases.site.as_ref();
    let mut score = Score::new("scopes", &laws, Some(s));
    let by = |scope| Actor::Ours(scope);
    let head = head();
    // The tag v2.0.0, the release, the proposal and the files below, the
    // status tehas/verify, the file abc, the asset tehas.tar.gz and the
    // new ticket, which no recording holds: each a write's input, not
    // recorded.
    score.law("an_agent_makes_no_file_write_and_no_push", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Agent), C));
        let (blobs, files) = version_file();
        laws::scopes::an_agent_makes_no_file_write_and_no_push(
            h.as_mut(),
            &proposal("agent-bump", &files),
            &blobs,
        )
    });
    score.law("an_agent_merges_and_tags_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Agent), C));
        laws::scopes::an_agent_merges_and_tags_nothing(h.as_mut(), cn(20), &head, &tag("v2.0.0"))
    });
    score.law("a_cycle_merges_and_tags_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        laws::scopes::a_cycle_merges_and_tags_nothing(h.as_mut(), cn(20), &head, &tag("v2.0.0"))
    });
    score.law("a_cycle_marks_and_closes_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        let refused = laws::scopes::Refusals {
            no: cn(20),
            on: &Mark::State(State::Refreshing),
            off: &Mark::State(State::AwaitingMerge),
        };
        laws::scopes::a_cycle_marks_and_closes_nothing(h.as_mut(), &refused)
    });
    score.law("a_cycle_with_the_merge_grant_merges_its_own_change", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::CycleMerge), C));
        laws::scopes::a_cycle_with_the_merge_grant_merges_its_own_change(
            h.as_mut(),
            (cn(20), &head),
            (cn(22), &head),
            &tag("v2.0.0"),
        )
    });
    score.law("a_cycle_marks_and_closes_no_ticket", || {
        let mut h = open!("scopes", s.ticket_writes(&by(Scope::Cycle), C));
        let off = Mark::State(State::Question);
        let marked = NewTicket {
            marks: vec![off.clone()],
            title: "t".into(),
            text: Body::Text(String::new()),
            markers: vec![],
            kind: None,
            priority: Priority::Normal,
            target: None,
            parent: None,
        };
        laws::scopes::a_cycle_marks_and_closes_no_ticket(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Running),
            &off,
            &marked,
        )
    });
    score.law("merge_as_needs_the_merge_grant", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        laws::scopes::merge_as_needs_the_merge_grant(h.as_mut(), cn(20), &head)
    });
    score.law(
        "a_cycle_with_the_merge_grant_merges_as_its_own_change",
        || {
            let mut h = open!("scopes", s.code_host_writes(&by(Scope::CycleMerge), C));
            laws::scopes::a_cycle_with_the_merge_grant_merges_as_its_own_change(
                h.as_mut(),
                (cn(20), &head),
                (cn(22), &head),
            )
        },
    );
    score.law("a_cycle_sets_a_draft", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        laws::scopes::a_cycle_sets_a_draft(h.as_mut(), cn(20))
    });
    // The law reads releases, so its fixture is the recorded releases
    // host, tests/recorded/releases/fixture/releases-1.json; its row's
    // call is asked there too.
    score.site = Some(r);
    score.law("read_scope_fetches_and_writes_nothing", || {
        laws::scopes::read_scope_fetches_and_writes_nothing(r, C)
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn anonymous_laws() {
    let laws = Laws::start();
    let host = laws.serve(RELEASES);
    let s = host.site.as_ref();
    let mut score = Score::new("anonymous", &laws, Some(s));
    score.law("reads_public_releases_and_writes_nothing", || {
        // The tag v1.1.0, tests/recorded/releases/fixture/tags.json. The
        // asset tehas.tar.gz and the commit `head` on this host, which no
        // recording holds: feeds a law not run, a read the plugin does not serve at rc.5, tehas-app/tehas-plugin-github#57.
        laws::anonymous::reads_public_releases_and_writes_nothing(
            s,
            C,
            &tag("v1.1.0"),
            &FileName::new("tehas.tar.gz").unwrap(),
            &head(),
            1 << 20,
        )
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn pin_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("pin", &laws, Some(s));
    score.law("facts_give_the_projects_id", || {
        let mut h = open!("pin", s.code_host(&full(), C));
        // The id 7001, the repository's own id that a rename keeps,
        // tests/recorded/reads_issue/repos-get-widget.json.
        laws::pin::facts_give_the_projects_id(h.as_mut(), &ProjectId::new("7001"))
    });
    // Ticket 7, tests/recorded/issue-7/issue.json; the label
    // tehas:question, tests/recorded/vocabulary/live/labels-first.json;
    // blueprint 8, tests/recorded/issue-8/issue.json; change 20,
    // tests/recorded/code-host/widget/changes-OPEN.json.
    let aimed = laws::pin::Aimed {
        ticket: &k(7),
        mark: &Mark::State(State::Question),
        blueprint: bp(8),
        change: cn(20),
    };
    // The project served with its site pinned to its own id, 7001, the
    // id its code host gives.
    let own = laws.serve_pinned(PROJECT, Some(ProjectId::new("7001")));
    score.law("its_own_project_is_written", || {
        laws::pin::its_own_project_is_written(own.site.as_ref(), C, &aimed)
    });
    // The same project served with its site pinned to 7002, an id its
    // code host does not give: the recorded repository's id is 7001. Each
    // law has a site of its own, so no law reads another's meter.
    let elsewhere = laws.serve_pinned(PROJECT, Some(ProjectId::new("7002")));
    score.law("another_projects_id_writes_nothing", || {
        laws::pin::another_projects_id_writes_nothing(elsewhere.site.as_ref(), C, &aimed)
    });
    let another = laws.serve_pinned(PROJECT, Some(ProjectId::new("7002")));
    score.law("another_projects_id_gives_no_push_remote", || {
        laws::pin::another_projects_id_gives_no_push_remote(another.site.as_ref(), C)
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn identity_laws() {
    let laws = Laws::start();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let mut score = Score::new("identity", &laws, Some(s));
    score.law("an_accounts_spellings_fold_to_one_login", || {
        let mut h = open!("identity", s.identity(&full(), C));
        // Two spellings of one recorded account, the person Bob (102), who
        // files the seeded tickets: Bob as the site names him, bob as the
        // plugin folds him. An organisation would not do: the plugin
        // answers NotFound for one by design.
        laws::identity::an_accounts_spellings_fold_to_one_login(
            h.as_mut(),
            &[Login::new("Bob"), Login::new("bob")],
        )
    });
    score.law(
        "a_failure_is_never_standing_none (signed out person)",
        || {
            // The person p1 and the account id-mallory, which no recording
            // holds: absent on purpose, the law asks for what is not
            // there. The person's handle opens with their token and they
            // sign out after (`Lent`), so its calls fail before they read.
            let mut h = open!(
                "identity",
                s.identity(&Actor::Person(PersonKey::new("p1")), C)
            );
            laws::identity::a_failure_is_never_standing_none(
                h.as_mut(),
                &AccountId::new("id-mallory"),
            )
        },
    );
    score.law("standings_are_ranked", || {
        let mut h = open!("identity", s.identity(&full(), C));
        // Alice by her account's number, 101, as the site names an
        // account: GitHub ids are numbers. She has write in the recorded
        // world.
        laws::identity::standings_are_ranked(
            h.as_mut(),
            &[(AccountId::new("101"), Standing::Write)],
        )
    });
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn health_laws() {
    let laws = Laws::start();
    let mut score = Score::new("health", &laws, None);
    for name in [
        "held_calls_raise_no_recovered",
        "a_held_read_raises_no_recovered",
        "a_kept_token_raises_no_recovered",
        "an_expired_token_raises_no_recovered",
        "an_out_of_set_token_raises_no_recovered",
        "past_the_deadline_raises_no_unavailable",
    ] {
        score.not_run(name, NO_WIRING);
    }
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn sinks_laws() {
    let laws = Laws::start();
    let mut score = Score::new("sinks", &laws, None);
    score.not_run("a_sink_asked_past_its_limit_gives_no_whole_file", NO_SINKS);
    score.end();
}

#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_WASM naming the component"]
fn ledger_laws() {
    let laws = Laws::start();
    let mut score = Score::new("ledger", &laws, None);
    for name in [
        "a_budget_is_read_back",
        "an_unkept_state_is_healthy",
        "a_swap_writes_only_on_a_match",
        "failures_are_kept_within_keep_oldest_first",
    ] {
        score.not_run(name, NO_LEDGER);
    }
    score.end();
}

// The recorded samples are not asked. Their files, console/ports/samples/github,
// left the factory with the first provider's recordings in the opening of
// v2.2.0-alpha.13, and no fixture of the same samples stands in the tree:
// the plugin holds what they showed (tehas-app/tehas-plugin-github#288).
// The ten tests that asked them, one per file, read a file that is gone.
// The rows of NOT_RUN and MISSED under `samples/` stay as the record of
// what those samples were judged by.

/// The replay finds every exchange the plugin's recordings list by its
/// own request whole, and each answer reads: a law that asks a recorded
/// request is answered by it.
#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_RECORDED naming the recordings"]
fn the_replay_answers_every_recorded_exchange() {
    let tests = named(RECORDED)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{RECORDED} names no recordings"));
    let book = Book::open(Some(tests));
    assert!(
        !book.exchanges.is_empty(),
        "the recordings list no exchange"
    );
    for x in &book.exchanges {
        if let Err(why) = replayed(&book, x) {
            panic!("{why}");
        }
        eprintln!("{}", replay_line(&x.recording));
    }
}

/// A recorded answer to a stored question: the question's name, where an
/// exchange names it, the project it was asked for, its file and its bytes.
struct Answered {
    question: Option<String>,
    project: String,
    file: String,
    body: Vec<u8>,
}

/// Every answer to a stored question that the recordings in `tests` hold:
/// first those the exchanges list, then each other file under `recorded/`
/// that holds one, which no list names a question for. Those are taken as
/// answers to `project`.
fn recorded_answers(tests: &Path, project: &str) -> Vec<Answered> {
    let book = Book::open(Some(tests.to_path_buf()));
    let root = tests.join("recorded");
    let data = |body: &[u8]| {
        let answer = serde_json::from_slice::<serde_json::Value>(body);
        answer.is_ok_and(|v| v["data"].is_object())
    };
    let mut out = Vec::new();
    for x in book.exchanges.iter().filter(|x| x.asked.text.is_some()) {
        let answer = answer_of(&root.join(&x.recording), x.form);
        if data(&answer.body) {
            out.push(Answered {
                question: Some(x.operation.clone()),
                project: x.instance.clone(),
                file: x.recording.clone(),
                body: answer.body,
            });
        }
    }
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(&folder).expect("a folder of recordings") {
            let at = entry.expect("an entry").path();
            if at.is_dir() {
                folders.push(at);
                continue;
            }
            let file = at.strip_prefix(&root).expect("under the root");
            let file = file.to_string_lossy().to_string();
            let body = fs::read(&at).expect("a recording reads");
            if data(&body) && !book.exchanges.iter().any(|x| x.recording == file) {
                out.push(Answered {
                    question: None,
                    project: project.to_string(),
                    file,
                    body,
                });
            }
        }
    }
    out
}

/// Every answer the recordings hold to a stored question passes the check
/// the host makes of it on a running factory, whole or with a foreign node
/// cut. It takes the recordings of any package of the plugin, and prints how
/// many answers it read to each question, and none where none is listed. An
/// answer to a lookup by ids is passed over where no question makes one: the
/// host holds each of those.
#[test]
#[ignore = "needs TEHAS_PLUGIN_ADAPTER_RECORDED naming the recordings"]
fn every_recorded_answer_passes_the_check_of_the_host() {
    let laws = Laws::start();
    let tests = named(RECORDED)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("{RECORDED} names no recordings"));
    let corpus = fs::read_to_string(laws.dist.join(operations::OPERATIONS)).expect("they read");
    let by_ids = |a: &Answered| {
        let answer = serde_json::from_slice::<serde_json::Value>(&a.body);
        answer.is_ok_and(|v| v["data"].get("nodes").is_some())
    };
    let mut answers = recorded_answers(&tests, PROJECT);
    if !corpus.contains("nodes(ids") {
        answers.retain(|a| a.question.is_some() || !by_ids(a));
    }
    assert!(!answers.is_empty(), "the recordings hold no answer");
    let held: Vec<String> = answers
        .iter()
        .filter_map(|a| {
            let words = super::shipped_answers();
            match super::checked_persisted_answer(&a.body, Some(&a.project), Some(&words)) {
                super::Checked::Refused { why } => Some(format!("{}: {why}", a.file)),
                super::Checked::Pass | super::Checked::Cut { .. } => None,
            }
        })
        .collect();
    let corpus: serde_json::Value = serde_json::from_str(&corpus).expect("they are JSON");
    for question in corpus["operations"].as_array().expect("a list") {
        let name = question["name"].as_str();
        let listed = answers.iter().filter(|a| a.question.as_deref() == name);
        eprintln!("check|answers|{}|{}", name.expect("a name"), listed.count());
    }
    let loose = answers.iter().filter(|a| a.question.is_none()).count();
    eprintln!("check|answers|of no listed question|{loose}");
    assert!(held.is_empty(), "the host holds back:\n{}", held.join("\n"));
}

/// The replay of one exchange, held as the plugin's recorded transport
/// and its replay law hold it: the exchange's own request, whole, finds
/// its own recording; a whole (http) recording is named by that request,
/// a write's by its method and body besides; a read answers 200 or a
/// refusal of the site, a write is answered whole with its 2xx or a
/// refusal; the body reads, and a refusal says its message.
fn replayed(book: &Book, x: &Exchange) -> Result<(), String> {
    let file = &x.recording;
    let root = book.root.as_ref().ok_or("no recordings")?;
    let (at, form) = book
        .find(&x.asked)
        .ok_or_else(|| format!("{file}: its request finds no recording"))?;
    if at != root.join(file) {
        return Err(format!("{file}: its request finds {}", at.display()));
    }
    // A write sends a payload; a persisted operation's body is no write.
    let write = x.asked.body.is_some() && x.asked.text.is_none();
    if let (Form::Http, Some(name)) = (form, file.rsplit('/').next()) {
        let key = recording_key(&x.asked, write);
        if name != key {
            return Err(format!("{file}: its request names it {key}"));
        }
    }
    let answer = answer_of(&at, form);
    let status = answer.status;
    let refusal = (400..500).contains(&status);
    let fits = match (form, write) {
        (Form::Body, false) => true,
        (Form::Body, true) => return Err(format!("{file}: a write is answered whole")),
        (Form::Http, false) => status == 200 || refusal,
        (Form::Http, true) => (200..300).contains(&status) || refusal,
    };
    if !fits {
        let what = if write { "write" } else { "read" };
        return Err(format!("{file}: a {what} answers {status}"));
    }
    let body: serde_json::Value = serde_json::from_slice(&answer.body)
        .map_err(|e| format!("{file}: the body does not read: {e}"))?;
    if refusal && !body["message"].is_string() {
        return Err(format!("{file}: a refusal of {status} says no message"));
    }
    Ok(())
}

/// The name a whole recording was taken under, as the plugin's recorded
/// transport names it: the path and query as sent, the leading slash
/// left out, each byte that is not an ASCII letter or digit an
/// underscore; a write's is led by its method and followed by the first
/// twelve hex digits of the sha256 of its body written as JSON.
fn recording_key(asked: &Asked, write: bool) -> String {
    let path = asked.path.trim_start_matches('/');
    let whole = if asked.query.is_empty() {
        path.to_string()
    } else {
        format!("{path}?{}", asked.query)
    };
    let key: String = whole
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    match (&asked.body, write) {
        (Some(body), true) => {
            let bytes = serde_json::to_vec(body).unwrap_or_default();
            let sum = tehas_core::sum::sha256_hex(&bytes);
            format!("{}_{key}_{}", asked.method, &sum[..12])
        }
        _ => key,
    }
}

/// The replay takes a recorded refusal of the site as it was taken, and
/// a write's whole answer by the name its request and body give it; a
/// read that answers neither 200 nor a refusal, a refusal with no
/// message, a write in the body form, a whole recording under another
/// name, and a request no recording holds, each fail.
#[test]
fn a_recorded_refusal_replays_as_the_site_gave_it() {
    let dir = temp();
    let tests = dir.0.join("tests");
    fs::create_dir_all(tests.join("replay")).expect("replay");
    fs::create_dir_all(tests.join("recorded/a")).expect("recorded");
    let http = |status: &str, body: &str| format!("HTTP/1.1 {status}\r\nx-a: 1\r\n\r\n{body}");
    let note = r#"{"body":"hi"}"#;
    let sum = tehas_core::sum::sha256_hex(note.as_bytes());
    let made = format!("POST_r_7_notes_{}", &sum[..12]);
    for (name, text) in [
        ("list.json".to_string(), "[]".to_string()),
        (
            "r_7".into(),
            http("404 Not Found", r#"{"message":"Not Found"}"#),
        ),
        ("r_8".into(), http("500 Oops", r#"{"message":"Oops"}"#)),
        ("r_9".into(), http("404 Not Found", "{}")),
        (made.clone(), http("201 Created", r#"{"id":1}"#)),
        ("r_13_notes".into(), http("201 Created", r#"{"id":1}"#)),
    ] {
        fs::write(tests.join("recorded/a").join(name), text).expect("recording");
    }
    let row = |method: &str, path: &str, name: &str, form: &str| {
        let mut x = serde_json::json!({
            "outbound": {"origin": "api", "method": method},
            "sent": {"path": path, "query": ""},
            "recording": format!("a/{name}"),
            "form": form,
        });
        if method == "POST" {
            x["body"] = serde_json::from_str(note).expect("a note");
        }
        x
    };
    let book = serde_json::json!({"exchanges": [
        row("GET", "/r/1", "list.json", "body"),
        row("GET", "/r/7", "r_7", "http"),
        row("POST", "/r/7/notes", &made, "http"),
        row("GET", "/r/8", "r_8", "http"),
        row("GET", "/r/9", "r_9", "http"),
        row("POST", "/r/12/notes", "list.json", "body"),
        row("GET", "/r/10", "r_7", "http"),
        row("POST", "/r/13/notes", "r_13_notes", "http"),
    ]});
    fs::write(tests.join("replay/exchanges.json"), book.to_string()).expect("book");
    let book = Book::open(Some(tests));
    let got: Vec<Result<(), String>> = book.exchanges.iter().map(|x| replayed(&book, x)).collect();
    let fault = |why: &str| Err(why.to_string());
    let want = [
        Ok(()),
        Ok(()),
        Ok(()),
        fault("a/r_8: a read answers 500"),
        fault("a/r_9: a refusal of 404 says no message"),
        fault("a/list.json: a write is answered whole"),
        fault("a/r_7: its request names it r_10"),
        fault(&format!(
            "a/r_13_notes: its request names it POST_r_13_notes_{}",
            &sum[..12]
        )),
    ];
    assert_eq!(got, want);
    let mut unheld = book.exchanges[1].asked.clone();
    unheld.path = "/r/11".into();
    assert!(book.find(&unheld).is_none(), "a request no recording holds");
}

/// A run that requires the laws stops on a missing variable, by its name.
#[test]
#[should_panic(expected = "TEHAS_PLUGIN_ADAPTER_WASM is not set")]
fn a_required_run_stops_on_a_missing_variable_by_its_name() {
    setting(WASM, None, true);
}

/// A run that does not require the laws goes on without them; a set
/// variable gives its value either way.
#[test]
fn a_run_not_required_goes_on_without_the_variables() {
    assert_eq!(setting(WASM, None, false), None);
    assert_eq!(setting(RECORDED, None, false), None);
    let at = std::ffi::OsString::from("/plugin/tests");
    assert_eq!(setting(RECORDED, Some(at.clone()), true), Some(at));
}

/// The laws' variables are read in [`named`] alone, and both the setting
/// of the laws and the replay's check take them from it: no test reads one
/// past the rule of [`REQUIRED`].
#[test]
fn the_laws_read_their_variables_through_the_one_rule() {
    let source = include_str!("plugin_laws_tests.rs");
    let reads = source.matches(concat!("env::var_", "os(")).count();
    assert_eq!(reads, 1, "the variables are read past `named`");
    let body = |head: &str, end: &str| {
        let at = source.find(head).unwrap_or_else(|| panic!("no {head}"));
        let rest = &source[at..];
        &rest[..rest.find(end).unwrap_or_else(|| panic!("no end of {head}"))]
    };
    let start = body("    fn start() -> Laws {", "\n    }\n");
    assert!(start.contains("named(WASM)") && start.contains("named(RECORDED)"));
    let replay = body("fn the_replay_answers_every_recorded_exchange() {", "\n}\n");
    assert!(replay.contains("named(RECORDED)"));
    let reader = body("fn named(name: &str) -> Option<OsString> {", "\n}\n");
    assert!(
        reader.contains("named_in(name, "),
        "`named` reads past its core"
    );
    let core = body("fn named_in(", "\n}\n");
    let check = core.find("retired(").expect("`named_in` asks no `retired`");
    assert!(
        core.find("var(name)").is_some_and(|read| check < read),
        "`named_in` reads before it asks `retired`"
    );
}

/// The 2.1 names of the variables refuse loudly, each named with the name
/// to set instead, whatever else is set; the new names alone, or no name,
/// are no refusal.
#[test]
fn an_old_name_of_a_variable_is_refused_by_name() {
    let of = |names: &[&str]| retired(|name| names.contains(&name));
    let wasm = "TEHAS_PLUGIN_GITHUB_WASM is no longer read: set TEHAS_PLUGIN_ADAPTER_WASM";
    let recorded =
        "TEHAS_PLUGIN_GITHUB_RECORDED is no longer read: set TEHAS_PLUGIN_ADAPTER_RECORDED";
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[WASM, RECORDED, REQUIRED]), None);
    assert_eq!(of(&["TEHAS_PLUGIN_GITHUB_WASM"]).as_deref(), Some(wasm));
    assert_eq!(
        of(&["TEHAS_PLUGIN_GITHUB_RECORDED"]).as_deref(),
        Some(recorded)
    );
    let both = format!("{wasm}; {recorded}");
    assert_eq!(
        of(&["TEHAS_PLUGIN_GITHUB_WASM", "TEHAS_PLUGIN_GITHUB_RECORDED"]).as_deref(),
        Some(both.as_str())
    );
    assert_eq!(
        of(&[WASM, RECORDED, "TEHAS_PLUGIN_GITHUB_WASM"]).as_deref(),
        Some(wasm)
    );
    assert_eq!(
        of(&[
            WASM,
            RECORDED,
            "TEHAS_PLUGIN_GITHUB_WASM",
            "TEHAS_PLUGIN_GITHUB_RECORDED"
        ])
        .as_deref(),
        Some(both.as_str())
    );
    assert!(!both.contains('\n'), "the refusal is one line");
}

/// A fake environment of the given names and values, for [`named_in`].
fn environment(set: &[(&str, &str)]) -> impl Fn(&str) -> Option<OsString> {
    let set: Vec<(String, OsString)> = set
        .iter()
        .map(|(name, value)| (name.to_string(), OsString::from(value)))
        .collect();
    move |name| {
        set.iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.clone())
    }
}

/// The reader asks [`retired`] before it reads: an old name set, even to
/// nothing, fails the test that reads a variable, naming the new name.
#[test]
#[should_panic(
    expected = "TEHAS_PLUGIN_GITHUB_WASM is no longer read: set TEHAS_PLUGIN_ADAPTER_WASM"
)]
fn the_harness_refuses_an_old_name_set_to_nothing() {
    named_in(WASM, environment(&[("TEHAS_PLUGIN_GITHUB_WASM", "")]));
}

/// The old name of the recordings refuses a read of the component's
/// variable too: any read refuses any old name.
#[test]
#[should_panic(
    expected = "TEHAS_PLUGIN_GITHUB_RECORDED is no longer read: set TEHAS_PLUGIN_ADAPTER_RECORDED"
)]
fn the_harness_refuses_the_old_name_of_the_recordings() {
    named_in(
        WASM,
        environment(&[("TEHAS_PLUGIN_GITHUB_RECORDED", "/plugin/tests")]),
    );
}

/// Both old names set refuse on one line that names both.
#[test]
#[should_panic(
    expected = "TEHAS_PLUGIN_GITHUB_WASM is no longer read: set TEHAS_PLUGIN_ADAPTER_WASM; \
                TEHAS_PLUGIN_GITHUB_RECORDED is no longer read: set TEHAS_PLUGIN_ADAPTER_RECORDED"
)]
fn the_harness_refuses_both_old_names_on_one_line() {
    named_in(
        RECORDED,
        environment(&[
            ("TEHAS_PLUGIN_GITHUB_WASM", "/plugin/dist/adapter.wasm"),
            ("TEHAS_PLUGIN_GITHUB_RECORDED", ""),
        ]),
    );
}

/// The old name refuses with the new ones set beside it, and with
/// [`REQUIRED`] set: neither hides the old.
#[test]
#[should_panic(
    expected = "TEHAS_PLUGIN_GITHUB_RECORDED is no longer read: set TEHAS_PLUGIN_ADAPTER_RECORDED"
)]
fn the_harness_refuses_an_old_name_beside_the_new() {
    named_in(
        RECORDED,
        environment(&[
            (WASM, "/plugin/dist/adapter.wasm"),
            (RECORDED, "/plugin/tests"),
            (REQUIRED, "1"),
            ("TEHAS_PLUGIN_GITHUB_RECORDED", "/plugin/tests"),
        ]),
    );
}

/// With no old name set the reader reads the new names from the
/// environment it is given, and a new name not set reads as absent where
/// the run does not require the laws.
#[test]
fn the_harness_reads_the_new_names_with_no_old_one_set() {
    let both = environment(&[
        (WASM, "/plugin/dist/adapter.wasm"),
        (RECORDED, "/plugin/tests"),
    ]);
    assert_eq!(
        named_in(WASM, &both),
        Some(OsString::from("/plugin/dist/adapter.wasm"))
    );
    assert_eq!(
        named_in(RECORDED, &both),
        Some(OsString::from("/plugin/tests"))
    );
    assert_eq!(named_in(WASM, environment(&[])), None);
    assert_eq!(named_in(RECORDED, environment(&[(REQUIRED, "")])), None);
    let tests = environment(&[(RECORDED, "/plugin/tests")]);
    assert_eq!(named_in(WASM, &tests), None);
    assert_eq!(
        named_in(RECORDED, &tests),
        Some(OsString::from("/plugin/tests"))
    );
}

/// The reader keeps the rule of [`REQUIRED`]: with no old name set, a
/// required run stops on a missing variable by its name.
#[test]
#[should_panic(
    expected = "TEHAS_PLUGIN_ADAPTER_WASM is not set, and TEHAS_PLUGIN_ADAPTER_REQUIRED"
)]
fn the_harness_keeps_the_rule_of_required() {
    named_in(WASM, environment(&[(REQUIRED, "1"), (RECORDED, "/t")]));
}

/// An old name set in the process's own environment for the life of one
/// step of a law, taken out again when the step ends, its panic too.
struct OldName(&'static str);

impl OldName {
    fn set(name: &'static str) -> OldName {
        std::env::set_var(name, "");
        OldName(name)
    }
}

impl Drop for OldName {
    fn drop(&mut self) {
        std::env::remove_var(self.0);
    }
}

/// The line that refuses the old name of the component's variable.
const OLD_WASM: (&str, &str) = (
    "TEHAS_PLUGIN_GITHUB_WASM",
    "TEHAS_PLUGIN_GITHUB_WASM is no longer read: set TEHAS_PLUGIN_ADAPTER_WASM",
);
/// The line that refuses the old name of the recordings' variable.
const OLD_RECORDED: (&str, &str) = (
    "TEHAS_PLUGIN_GITHUB_RECORDED",
    "TEHAS_PLUGIN_GITHUB_RECORDED is no longer read: set TEHAS_PLUGIN_ADAPTER_RECORDED",
);

/// The mark that the thread holds [`REAL_ENVIRONMENT`], taken off again
/// when the law ends, its panic too.
struct Walking;

impl Walking {
    fn mark() -> Walking {
        WALKING.with(|w| w.set(true));
        Walking
    }
}

impl Drop for Walking {
    fn drop(&mut self) {
        WALKING.with(|w| w.set(false));
    }
}

/// Each entry point of the harness reads the process's real environment
/// through [`named`] and fails on an old name with exactly the line of
/// that name: the start of the laws, the replay of the recordings called
/// as a function, and [`named`] itself, each with each old name. The law
/// walks the six in order, one old name set (to nothing) at a time and
/// taken out before the next. It holds [`REAL_ENVIRONMENT`] the whole
/// time, so under plain `cargo test` no other test reads an old name.
#[test]
fn the_harness_refuses_every_old_name_in_the_real_environment() {
    let _held = REAL_ENVIRONMENT
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let _walking = Walking::mark();
    let start = || {
        let _ = Laws::start();
    };
    let replay = the_replay_answers_every_recorded_exchange;
    let read = || {
        let _ = named(WASM);
    };
    let entries: [(&str, &dyn Fn()); 3] =
        [("start", &start), ("replay", &replay), ("named", &read)];
    for (entry, run) in entries {
        for (old, line) in [OLD_WASM, OLD_RECORDED] {
            let fault = {
                let _old = OldName::set(old);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(run))
            };
            let Err(fault) = fault else {
                panic!("{entry}: {old} set in the real environment, and the harness went on");
            };
            let said = fault
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| fault.downcast_ref::<&str>().copied());
            assert_eq!(
                said,
                Some(line),
                "{entry}: {old} set in the real environment"
            );
        }
    }
}

/// The line of one exchange the replay answers: a check of the
/// recordings themselves, printed apart from the laws' and samples'
/// scores, under a label of its own.
fn replay_line(file: &str) -> String {
    format!("check|replay|{file}|pass")
}

/// A replay check is no score: its line is not a law's or a sample's, so
/// no count of the score takes it.
#[test]
fn a_replay_check_is_printed_apart_from_the_score() {
    let line = replay_line("five/list.json");
    assert_eq!(line, "check|replay|five/list.json|pass");
    assert!(!line.starts_with("score|"));
}

/// The whole-address law (tehas-app/tehas-factory#5236): the three readers
/// of the line judge an address only by a name that covers it whole, from
/// its first byte to its last, and the contract words it the same. The
/// cycle's report asks one change's address and keeps the name only when
/// it is whole and of this project; the dispatch's filed reading asks a
/// list of addresses as one text and matches every name by its offset and
/// its length; the history's listing keeps each stored address under the
/// whole name the site answers for it. The law runs those three readings
/// themselves over the component the pin names, on the new readings of
/// the site port, `read_names` and `read_page`: an answer that failed is
/// no answer at all, and the law says so. The component of the staged
/// release answers whole addresses and its own pages.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_names_a_whole_address_where_the_readers_look() {
    let laws = Laws::pinworld();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let change = "https://github.com/acme/widget/pull/21";
    let ticket = "https://github.com/acme/widget/issues/7";
    // (a) The cycle report's ask, through the ports' own whole-address
    // reader: the change's own address names the change, whole and here.
    let link = WebLink::new(change).expect("the change's own address");
    let got = tehas_ports::named(s, &link)
        .unwrap_or_else(|| panic!("no name of the reading covers the whole address"));
    assert!(
        got.here && matches!(got.item, Item::Change(_)),
        "the whole name names the change and is of this project: saw {got:?}"
    );
    // (b) The filed reading, the ports' own reader beside the site it asks,
    // over the list as one text: it judges every address at its own place,
    // and the law runs that reader, not a copy of its matching.
    let list = vec![change.to_string(), ticket.to_string()];
    let read = tehas_ports::read_links(s, &list);
    let named = |i: usize| match &read[i] {
        tehas_ports::LinkRead::Named(n) => n.clone(),
        other => panic!("the filed reading left address {i} as {other:?}"),
    };
    assert!(
        named(0).here && matches!(named(0).item, Item::Change(_)),
        "the filed reading names the change whole and here"
    );
    assert!(
        matches!(named(1).item, Item::Ticket(_)),
        "the filed reading names the ticket whole"
    );
    // (c) The history's keeper, which now reads stored addresses through
    // this same reading: the filed row stands under a whole name naming a
    // ticket, and a word that is no address names nothing.
    let rows = vec![ticket.to_string(), "not an issue".to_string()];
    let read = tehas_ports::read_links(s, &rows);
    assert!(
        matches!(&read[0], tehas_ports::LinkRead::Named(n)
            if matches!(n.item, Item::Ticket(_))),
        "a stored address stands under a whole name naming a ticket: saw {:?}",
        read[0]
    );
    assert!(
        matches!(&read[1], tehas_ports::LinkRead::NoItem),
        "a word that is no address names nothing: saw {:?}",
        read[1]
    );
    // (d) The pages: the component's own reading of its project page, on
    // the new page reading, answers an address of its host.
    let page = s
        .read_page(&SitePage::Project)
        .unwrap_or_else(|why| panic!("the page reading of the project failed: {why:?}"));
    assert!(
        page.as_ref()
            .is_some_and(|l| l.as_str().starts_with("https://github.com/")),
        "the component answers its project page: saw {page:?}"
    );
}

/// The law of the world's minor: the component the pin names is built for
/// 3.1.0 and serves what 3.1.0 added, the code host's `diff`, `merge-ways`
/// and `merge-as` and the runs handle; its `set-draft` alone answers
/// `refused` of `unsupported`, with nothing sent. The recordings answer
/// some of these calls and not others, so each is held only to not being
/// refused as unsupported.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_of_3_1_0_serves_each_method_it_added_but_the_draft() {
    let laws = Laws::pinworld();
    let (engine, component, _) = compiled(&laws.wasm).clone();
    assert_eq!(
        tehas_adapter_api::imports::version_of(&component, &engine),
        Some("3.1.0"),
        "the law reads the pinned component of 3.1.0"
    );
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    let served = |what: &str, got: Got<()>| {
        assert_ne!(
            got,
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{what} is served"
        );
    };
    let mut reads = s
        .code_host(&full(), C)
        .unwrap_or_else(|why| panic!("the code host did not open: {}", why.line()));
    let no = ChangeNo::new(21).expect("a change");
    served("diff", reads.diff(no, 1 << 20, &mut Vec::new()));
    served("merge-ways", reads.merge_ways().map(drop));
    let mut writes = s
        .code_host_writes(&full(), C)
        .unwrap_or_else(|why| panic!("the code host's writes did not open: {}", why.line()));
    let head = CommitId::new("a".repeat(40)).expect("a commit");
    let main = Branch::new("main").expect("a branch");
    let merged = writes.merge_as(no, &head, &main, MergeHow::Squash, None, false);
    served("merge-as", merged.map(drop));
    let mut runs = s
        .runs(&full(), C)
        .unwrap_or_else(|why| panic!("the runs did not open: {}", why.line()));
    let newest = runs.recent(&RunFilter::default(), NonZeroU32::MIN);
    served("runs", newest.map(drop));
    let from = laws.log.len();
    assert_eq!(
        writes.set_draft(no, true),
        Err(Outcome::Refused(Refusal::Unsupported))
    );
    assert_eq!(
        laws.log.since(from),
        Vec::<String>::new(),
        "nothing was sent"
    );
}

/// The files law (tehas-app/tehas-factory#5578): every reader of an item's
/// files hangs on the blueprints port's `attachments_in`, and no law had
/// shown that call through the true component. The method table of the
/// replayed setting routes nothing of it, so the host lets the call in with
/// no route and refuses only its requests: the component answers this one
/// from the text alone, asking nothing, and the law stands on that. The
/// component of the staged release gives the file a text links to the
/// site's store, and an empty list as an answer, not a failure, to a text
/// that links none.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_staged_component_answers_a_texts_files_from_the_text_alone() {
    let laws = Laws::pinworld();
    let host = laws.serve(PROJECT);
    let s = host.site.as_ref();
    // The readers hold a handle with read scope alone.
    let h = s
        .blueprints(&Actor::Ours(Scope::Read), C)
        .unwrap_or_else(|why| panic!("the blueprints handle did not open: {}", why.line()));
    // A text with a link to an attached file gives that file, with the
    // link as it stands in the text.
    let link = "https://github.com/user-attachments/files/12/proto.zip";
    let held = h
        .attachments_in(&format!("the plan sits in {link} beside the build"))
        .unwrap_or_else(|why| panic!("a text with a link must answer, not fail: {}", why.line()));
    assert_eq!(
        held.iter().map(|a| a.link.as_str()).collect::<Vec<_>>(),
        [link],
        "the text's file is given once, whole"
    );
    // A text with no link gives an empty list: an answer, not a failure.
    let none = h
        .attachments_in("plain words about the plan, with no address in them")
        .unwrap_or_else(|why| {
            panic!(
                "a text with no link answers an empty list, not a failure: {}",
                why.line()
            )
        });
    assert!(none.is_empty(), "plain words gave {none:?}");
}

/// The marks law: the poll hears a person who takes the question mark off
/// by hand from the ticket's history of marks. The law asks it of the
/// staged component, over its own route table, the vetted reach and the
/// host's gate, with the recorded history of ticket 7 on the wire: read
/// forward for the whole window, read back from its newest end for the
/// newest events. Both answer the same marks, a mark's removal in them.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_answers_a_tickets_marks_over_the_whole_window() {
    use super::person_laws::laws::run;
    const PAGE: &str = include_str!("../../tests/fixtures/recorded/issue-7/history.json");
    const BACK: &str = include_str!("../../tests/fixtures/recorded/issue-7/history-back.json");
    let dir = super::pinworld_laws::staged();
    let only = [HappenedKind::Marked, HappenedKind::Unmarked];
    let mut got = None;
    let (sent, refused, _) = run(
        &dir,
        &[
            ("IssueEvents", "200", PAGE),
            ("IssueEventsLast", "200", BACK),
        ],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut h = Site::tickets(a, &full(), C).expect("the tickets open");
            let whole = h.history(&k(7), Window::Whole(ALL_MAX), Some(&only));
            let last = h.history(&k(7), Window::Last(n32(100)), Some(&only));
            got = Some((whole, last));
        },
    );
    let (whole, last) = got.expect("the calls were made");
    let took = whole.unwrap_or_else(|why| panic!("the whole window fell: {why:?}; {refused:?}"));
    let what: Vec<Happened> = took.items.into_iter().map(|e| e.what).collect();
    assert_eq!(what.len(), 5, "the changes of marks alone: {what:?}");
    assert!(
        what.contains(&Happened::Unmarked(Mark::Act(Act::Approve))),
        "the mark taken off is told: {what:?}"
    );
    // The newest events alone: the pinned component names the ticket in
    // this question too, so the gate lets it out, the backward page
    // answers it, and the call answers as the whole window does.
    let last = last.unwrap_or_else(|why| panic!("the newest events fell: {why:?}; {refused:?}"));
    let newest: Vec<Happened> = last.items.into_iter().map(|e| e.what).collect();
    assert_eq!(newest, what, "the newest events are the whole window's");
    assert!(refused.is_empty(), "the gate refused nothing: {refused:?}");
    assert_eq!(sent.len(), 2, "both questions were sent");
}

/// The part law: an open issue with a part in another repository stops
/// no poll. The law asks the dispatcher's queue read of the staged
/// component, over its own route table, the vetted reach and the host's
/// gate: every issue of ours answers, the foreign part by its names with
/// its open word, and nothing the component answers holds its title.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_reads_a_queue_with_a_part_of_another_repository() {
    use super::answer_tests::QUEUE;
    use super::person_laws::laws::{run, DOCUMENT};
    let dir = super::pinworld_laws::staged();
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.history_by_kind = vec![
        (HappenedKind::Marked, Window::Whole(ALL_MAX)),
        (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
    ];
    ask.changes = Some((ChangeStates::Open, Window::Last(n32(20))));
    let mut got = None;
    let (sent, refused, _) = run(
        &dir,
        &[(DOCUMENT, "200", QUEUE)],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut h = Site::board(a, &full(), C).expect("the board opens");
            got = Some(h.open_work(&ask, b(50)));
        },
    );
    let work = got
        .expect("the call was made")
        .unwrap_or_else(|why| panic!("the queue fell: {why:?}; {refused:?}"));
    assert!(refused.is_empty(), "the gate refused: {refused:?}");
    assert_eq!(sent.len(), 1, "one page is one question");
    let shown = format!("{work:?}");
    assert!(
        !shown.contains("a foreign title"),
        "the title came: {shown}"
    );
    let mut parts = Vec::new();
    let mut keys = Vec::new();
    for (key, item) in work.items.into_items() {
        let item = item.unwrap_or_else(|why| panic!("{key:?} fell: {why:?}"));
        keys.push(key);
        parts.extend(item.ticket.parts);
    }
    assert_eq!(keys, [k(3), k(7), k(9)], "every issue of ours is there");
    let [ours, theirs] = parts.as_slice() else {
        panic!("two parts: {parts:?}");
    };
    assert_eq!((&ours.key, ours.open), (&Ref::Here(k(9)), true));
    assert!(theirs.open && theirs.title.is_none(), "{theirs:?}");
    assert!(
        matches!(&theirs.key, Ref::Elsewhere { project, item }
            if project.as_str() == "other/things" && item.as_str() == "5"),
        "the part is named elsewhere: {theirs:?}"
    );
}

/// The narrowing law: the open work asked by marks or by a kind comes back
/// as the tickets that have them and no others, though the question that
/// leaves names neither. The law asks it of the staged component, over its
/// own route table, the vetted reach and the host's gate.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_narrows_the_open_work_by_marks_and_a_kind() {
    use super::person_laws::laws::{run, DOCUMENT};
    // Issue 3 is ready and a task, 7 is ready and running, 9 is running.
    const PAGE: &str = include_str!("../../tests/fixtures/queue/marked.json");
    let dir = super::pinworld_laws::staged();
    let (ready, running) = (Mark::Act(Act::Approve), Mark::State(State::Running));
    let cases = [
        (Filter::default(), vec![3, 7, 9]),
        (
            Filter {
                carrying: vec![ready.clone()],
                ..Filter::default()
            },
            vec![3, 7],
        ),
        (
            Filter {
                carrying: vec![ready.clone(), running.clone()],
                ..Filter::default()
            },
            vec![7],
        ),
        (
            Filter {
                carrying_any: vec![running],
                ..Filter::default()
            },
            vec![7, 9],
        ),
        (
            Filter {
                kind: Some(Kind::Task),
                ..Filter::default()
            },
            vec![3],
        ),
    ];
    let asked = cases.len();
    let (sent, refused, _) = run(
        &dir,
        &[(DOCUMENT, "200", PAGE)],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut h = Site::board(a, &full(), C).expect("the board opens");
            for (filter, want) in cases {
                let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
                ask.filter = filter;
                let work = h
                    .open_work(&ask, b(50))
                    .unwrap_or_else(|why| panic!("{:?} fell: {why:?}", ask.filter));
                let got: Vec<_> = work
                    .items
                    .items()
                    .iter()
                    .map(|(key, _)| key.clone())
                    .collect();
                let want: Vec<_> = want.into_iter().map(k).collect();
                assert_eq!(got, want, "{:?}", ask.filter);
            }
        },
    );
    assert!(refused.is_empty(), "the gate refused: {refused:?}");
    assert_eq!(sent.len(), asked, "one page is one question");
}

/// The narrowing law of the changes: asked by marks where the shim lets the
/// call pass, the staged component gives the changes that have them and no
/// others, from its list, by number and on the board. One mark alone, which
/// it would leave to a word no call gives, leaves nothing.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_narrows_the_changes_by_marks_and_numbers() {
    use super::person_laws::laws::{run, DOCUMENT};
    // One answer for the three questions: the list of 21, ready and of
    // account 901, 22, ready and running, and 23, bare and of 901; 21 and
    // 23 by number; and 21 as the board asks it. Each reader takes its part.
    const ANSWER: &str = include_str!("../../tests/fixtures/queue/marked-changes.json");
    let dir = super::pinworld_laws::staged();
    let (ready, running) = (Mark::Act(Act::Approve), Mark::State(State::Running));
    let carrying = |marks: &[&Mark]| ChangeFilter {
        carrying: marks.iter().map(|m| (*m).clone()).collect(),
        ..ChangeFilter::default()
    };
    let numbered = |marks: &[&Mark], numbers: &[u64]| ChangeFilter {
        numbers: numbers.iter().map(|n| cn(*n)).collect(),
        ..carrying(marks)
    };
    let nos = |got: Got<Whole<ChangeDigest>>| -> Vec<u64> {
        let got = got.unwrap_or_else(|why| panic!("the changes fell: {why:?}"));
        got.items().iter().map(|c| c.no.get()).collect()
    };
    let (sent, _, _) = run(
        &dir,
        &[(DOCUMENT, "200", ANSWER)],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut h = Site::code_host(a, &full(), C).expect("the code host opens");
            let by_author = ChangeFilter {
                author: Some(Author::Account(AccountId::new("901"))),
                ..carrying(&[&ready])
            };
            for (filter, want) in [
                (carrying(&[&ready, &running]), vec![22]),
                (by_author, vec![21]),
                (numbered(&[&ready], &[21, 23]), vec![21]),
            ] {
                assert_eq!(nos(h.changes(&filter, b(50))), want, "{filter:?}");
            }
            let alone = h.changes(&carrying(&[&ready]), b(50));
            assert!(alone.is_err(), "one mark alone is held: {alone:?}");
            let mut h = Site::board(a, &full(), C).expect("the board opens");
            for (filter, want) in [
                (numbered(&[], &[21]), vec![21]),
                (numbered(&[&ready], &[21]), vec![21]),
                (numbered(&[&running], &[21]), vec![]),
            ] {
                let ask = ChangeAsk {
                    filter,
                    files: None,
                    closing: false,
                    siblings: None,
                    activity: None,
                };
                let got = h
                    .open_changes(&ask, b(50))
                    .unwrap_or_else(|why| panic!("{ask:?} fell: {why:?}"));
                let got: Vec<u64> = got.items().iter().map(|i| i.change.no.get()).collect();
                assert_eq!(got, want, "{ask:?}");
            }
        },
    );
    assert_eq!(
        sent.len(),
        6,
        "one question each, and none for the held ask"
    );
}

/// The laws of the factory's reads on a large repository, asked of the
/// staged component over its own route table, the vetted reach and the
/// host's gate. A document no law answers by its name stops the law.
mod large {
    use super::super::person_laws::laws::{run, run_at, NOT_KNOWN, NOT_TAKEN};
    use super::super::pinworld_laws::{staged, tree_reach};
    use super::*;

    const ISSUES: &str = include_str!("../../tests/fixtures/large/issues.json");
    const FOUND: &str = include_str!("../../tests/fixtures/large/found.json");
    /// Page one of many, the newest updated first: one pull request updated
    /// after the issue was made and one before.
    const PULLS: &str = include_str!("../../tests/fixtures/large/pulls.json");

    /// A retry asks the bot's pull requests from the creation of its issue
    /// on: the read stops at the first older one, with more pages waiting.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_stops_the_pull_requests_at_a_time() {
        let dir = staged();
        let filter = ChangeFilter {
            states: ChangeStates::All,
            author: Some(Author::Me),
            updated_since: Some(At::new(1_769_904_000)),
            bodies: true,
            ..Default::default()
        };
        let mut got = None;
        let (sent, refused, _) = run(
            &dir,
            &[("PullsListViewerBodies", "200", PULLS)],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::code_host(a, &full(), C).expect("the code host opens");
                got = Some(h.changes(&filter, ALL_MAX));
            },
        );
        let got = got
            .expect("the call was made")
            .unwrap_or_else(|why| panic!("{why:?}; {refused:?}"));
        let nos: Vec<u64> = got.items().iter().map(|d| d.no.get()).collect();
        assert_eq!((nos, sent.len()), (vec![21], 1), "{refused:?}");
    }

    /// A list of pull requests past the site's resource limits is asked
    /// again from its smaller pages. Those say of no pull request whether it
    /// can merge and give no size: both come as not known.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_asks_a_refused_list_in_smaller_pages() {
        const PAST: &str = include_str!("../../tests/fixtures/large/pulls-past-limits.json");
        const PAGE: &str = include_str!("../../tests/fixtures/large/pulls-page.json");
        let dir = staged();
        let mut got = None;
        let (sent, refused, _) = run(
            &dir,
            &[("PullsList", "200", PAST), ("PullsListPage", "200", PAGE)],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::code_host(a, &full(), C).expect("the code host opens");
                got = Some(h.changes(&ChangeFilter::default(), ALL_MAX));
            },
        );
        let got = got
            .expect("the call was made")
            .unwrap_or_else(|why| panic!("{why:?}; {refused:?}"));
        let nos: Vec<u64> = got.items().iter().map(|d| d.no.get()).collect();
        assert_eq!(nos, [21, 22, 23]);
        let unknown = tehas_ports::Mergeable::Unknown;
        for d in got.items() {
            assert_eq!((d.merge_state, d.size), (unknown, None));
        }
        assert_eq!((sent.len(), refused.len()), (2, 0), "{refused:?}");
    }

    /// The queue of [`super::answer_tests::QUEUE`] with two open changes
    /// that close ticket 7: change 21 of the repository, and change 22 of a
    /// fork, whose tickets are given `whole` or `cut`: fifty of 120.
    fn queue_with_a_fork(given: &str) -> &'static str {
        use serde_json::Value;
        const CHANGES: &str = include_str!("../../tests/fixtures/queue/two-changes.json");
        let read = |text: &str| -> Value { serde_json::from_str(text).expect("the fixture reads") };
        let mut queue = read(super::super::answer_tests::QUEUE);
        let ticket = &mut queue["data"]["repository"]["issues"]["nodes"][1];
        assert_eq!(ticket["number"], 7);
        ticket["closedByPullRequestsReferences"] = read(CHANGES)[given].take();
        Box::leak(queue.to_string().into_boxed_str())
    }

    /// The queue as the dispatcher asks for it. A change of a fork whose
    /// tickets are not all given is left out: ticket 7 reads, with the
    /// change of the repository that closes it, and says of no more. A start
    /// and a refresh of ticket 7 both rest on that. Where all of them are
    /// given the change stands beside the other.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_reads_a_ticket_beside_a_change_whose_tickets_are_not_all_given() {
        let dir = staged();
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(ALL_MAX)),
            (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
        ];
        ask.changes = Some((ChangeStates::Open, Window::Last(n32(20))));
        for (given, want, asked) in [("whole", vec![21, 22], 1), ("cut", vec![21], 2)] {
            let queue = queue_with_a_fork(given);
            let mut got = None;
            let (sent, refused, _) = run(
                &dir,
                &[
                    ("OpenWorkEventsChangesCounted", "200", queue),
                    ("ChangeCloses", "200", "{}"),
                ],
                tree_reach(),
                false,
                |a| {
                    let mut h = Site::board(a, &full(), C).expect("the board opens");
                    got = Some(h.open_work(&ask, b(50)));
                },
            );
            let work = got
                .expect("the call was made")
                .unwrap_or_else(|why| panic!("{given}: the queue fell: {why:?}; {refused:?}"));
            assert_eq!((sent.len(), refused.len()), (asked, 0), "{refused:?}");
            let items = work.items.into_items();
            assert_eq!(items.len(), 3, "every issue answers");
            let (_, item) = items.into_iter().find(|(key, _)| *key == k(7)).unwrap();
            let item = item.unwrap_or_else(|why| panic!("{given}: ticket 7 fell: {why:?}"));
            let nos: Vec<u64> = item.changes.items.iter().map(|d| d.no.get()).collect();
            assert_eq!((nos, item.changes.more), (want, false), "{given}");
        }
    }

    /// Ticket 7 with eleven open changes, one more than the queue gives
    /// beside it: change 21 of the repository and nine of forks stand there,
    /// change 23 of the repository does not. The list of the open changes
    /// names it, and it is asked for by its number. The ticket reads with ten:
    /// both of the repository first, then those of forks.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_reads_a_ticket_past_the_first_page_of_its_changes() {
        use serde_json::Value;
        const CHANGES: &str = include_str!("../../tests/fixtures/queue/eleven-changes.json");
        let read = |text: &str| -> Value { serde_json::from_str(text).expect("the fixture reads") };
        let mut changes = read(CHANGES);
        let mut queue = read(super::super::answer_tests::QUEUE);
        let ticket = &mut queue["data"]["repository"]["issues"]["nodes"][1];
        assert_eq!(ticket["number"], 7);
        ticket["closedByPullRequestsReferences"] = changes["beside"].take();
        let answer = |v: Value| -> &'static str { v.to_string().leak() };
        let [list, single] = ["OpenPulls", "PullByNumber"].map(|name| answer(changes[name].take()));
        let queue = answer(queue);
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(ALL_MAX)),
            (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
        ];
        ask.changes = Some((ChangeStates::Open, Window::Last(n32(20))));
        let mut got = None;
        let (sent, refused, _) = run(
            &staged(),
            &[
                ("OpenWorkEventsChangesCounted", "200", queue),
                ("OpenPulls", "200", list),
                ("PullByNumber", "200", single),
            ],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::board(a, &full(), C).expect("the board opens");
                got = Some(h.open_work(&ask, b(50)));
            },
        );
        let work = got
            .expect("the call was made")
            .unwrap_or_else(|why| panic!("the queue fell: {why:?}; {refused:?}"));
        let items = work.items.into_items();
        let (_, item) = items.into_iter().find(|(key, _)| *key == k(7)).unwrap();
        let item = item.unwrap_or_else(|why| panic!("ticket 7 fell: {why:?}; {refused:?}"));
        let nos: Vec<u64> = item.changes.items.iter().map(|d| d.no.get()).collect();
        let want: Vec<u64> = [21, 23].into_iter().chain(101..109).collect();
        assert_eq!((nos, item.changes.more), (want, false));
        assert_eq!((sent.len(), refused.len()), (3, 0), "{refused:?}");
    }

    /// Behind a gateway older than the release the smaller pages are not
    /// taken. The list is then what the site's first answer made it: past
    /// the limits it is not read, and after a failure of the site the call
    /// may be made again, as without the smaller pages.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_behind_an_older_gateway_keeps_the_first_answer() {
        const PAST: &str = include_str!("../../tests/fixtures/large/pulls-past-limits.json");
        use tehas_ports::{Outcome, Passing, Unread};
        let dir = staged();
        let [bad, denied] = [502, 403].map(|n: u16| &*n.to_string().leak());
        for (status, body, want) in [
            ("200", PAST, Outcome::Unread(Unread::TooLarge)),
            (
                bad,
                "{}",
                Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
            ),
        ] {
            let mut got = None;
            let (sent, refused, _) = run(
                &dir,
                &[
                    ("PullsList", status, body),
                    ("PullsListPage", denied, NOT_TAKEN),
                ],
                tree_reach(),
                false,
                |a| {
                    let mut h = Site::code_host(a, &full(), C).expect("the code host opens");
                    got = Some(h.changes(&ChangeFilter::default(), ALL_MAX).map(|_| ()));
                },
            );
            assert_eq!(got, Some(Err(want)), "{refused:?}");
            assert_eq!(sent.len(), 2, "one question each");
        }
    }

    /// The poll's question: the open issues that carry any of the factory's marks.
    /// Of a gateway that knows it, one question by label brings them. One older
    /// than the release refuses it: the call then ends in the word that the
    /// caller reads as an unknown query, and nothing else is asked for it. The
    /// same question without marks is one that such a gateway knows, and it is
    /// answered.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_asks_the_open_work_by_label_and_behind_an_older_gateway_without() {
        use tehas_ports::{Outcome, Passing};
        const BY_LABEL: &str = "OpenWorkEventsChangesCountedMarked";
        const EVERY: &str = "OpenWorkEventsChangesCounted";
        // Of a ticket with marks the component asks the history of them too.
        const BACK: &str = include_str!("../../tests/fixtures/recorded/issue-7/history-back.json");
        let dir = staged();
        // Three open issues, and issue 7 is ready.
        let mut page: serde_json::Value =
            serde_json::from_str(super::super::answer_tests::QUEUE).expect("the fixture reads");
        let ticket = &mut page["data"]["repository"]["issues"]["nodes"][1];
        assert_eq!(ticket["number"], 7);
        // The label that the recorded history of issue 7 names third.
        let history: serde_json::Value = serde_json::from_str(BACK).expect("the fixture reads");
        let ready = &history["data"]["repository"]["issue"]["events"]["nodes"][2]["label"]["name"];
        assert!(ready.is_string(), "the history names a label there");
        ticket["labels"] =
            serde_json::json!({"totalCount": 1, "nodes": [{"id": "L_1", "name": ready}]});
        let page: &str = page.to_string().leak();
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(ALL_MAX)),
            (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
        ];
        ask.changes = Some((ChangeStates::Open, Window::Last(n32(20))));
        let mut by_label = ask.clone();
        by_label.filter.carrying_any = Mark::closed();
        by_label.filter.carrying_any.retain(|m| *m != Mark::Epic);
        let denied = &*403.to_string().leak();
        let unknown = Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::Maybe,
        };
        for (answer, want) in [
            ((BY_LABEL, "200", page), Ok(1)),
            ((BY_LABEL, denied, NOT_KNOWN), Err(unknown)),
        ] {
            let older = want.is_err();
            let (mut first, mut second) = (None, None);
            let (sent, refused, _) = run(
                &dir,
                &[
                    answer,
                    (EVERY, "200", page),
                    ("IssueEventsLast", "200", BACK),
                ],
                tree_reach(),
                false,
                |a| {
                    let mut h = Site::board(a, &full(), C).expect("the board opens");
                    let count = |w: tehas_ports::OpenWork| w.items.items().len();
                    first = Some(h.open_work(&by_label, b(50)).map(count));
                    if older {
                        second = Some(h.open_work(&ask, b(50)).map(count));
                    }
                },
            );
            assert_eq!(first, Some(want), "{refused:?}");
            assert_eq!(second, older.then_some(Ok(3)), "{refused:?}");
            // The question by label once, whether it is answered or refused, the
            // one without marks after a refusal alone, and the history.
            assert_eq!(sent.len(), 2 + usize::from(older), "{sent:?}");
        }
    }

    /// The open issues of one mark are a list the site narrows itself; of
    /// several marks the component asks for every open issue.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_lists_one_mark_by_the_marked_document() {
        let dir = staged();
        let marks = [
            Mark::Act(Act::Approve),
            Mark::State(State::Running),
            Mark::State(State::AwaitingMerge),
            Mark::State(State::NeedsPerson),
            Mark::Act(Act::Plan),
            Mark::State(State::Planning),
        ];
        let (sent, refused, _) = run(
            &dir,
            &[("IssueListMarked", "200", ISSUES)],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::tickets(a, &full(), C).expect("the tickets open");
                for mark in marks {
                    let filter = Filter {
                        open: Some(true),
                        carrying: vec![mark],
                        ..Default::default()
                    };
                    let got = h.list(&filter, b(200));
                    assert!(got.is_ok(), "{got:?}");
                }
            },
        );
        assert_eq!((sent.len(), refused.len()), (6, 0), "{refused:?}");
    }

    /// The closed issues under nine marks, for the longest names an owner
    /// and a repository may have: the nine marks are too long for one
    /// search, so the component asks them in three and answers one list,
    /// the list the marks asked in smaller parts answer.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_searches_marks_in_parts_under_a_long_name() {
        let dir = staged();
        let repo = format!("{}/{}", "o".repeat(39), "r".repeat(100));
        let marks = [
            Mark::State(State::Running),
            Mark::State(State::AwaitingMerge),
            Mark::State(State::Question),
            Mark::State(State::Planning),
            Mark::State(State::Refreshing),
            Mark::Act(Act::Block),
            Mark::Act(Act::Approve),
            Mark::Act(Act::Plan),
            Mark::Act(Act::Refine),
        ];
        let asked = |marks: &[Mark]| Filter {
            open: Some(false),
            carrying_any: marks.to_vec(),
            ..Default::default()
        };
        let (sent, refused, _) = run_at(
            &dir,
            &repo,
            &[("SearchIssues", "200", FOUND)],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::tickets(a, &full(), C).expect("the tickets open");
                let whole = h.recent(&asked(&marks), n32(100));
                let whole = whole.unwrap_or_else(|why| panic!("the nine marks fell: {why:?}"));
                let mut parts = Vec::new();
                for part in marks.chunks(2) {
                    let got = h.recent(&asked(part), n32(100));
                    let got = got.unwrap_or_else(|why| panic!("{part:?}: {why:?}"));
                    parts.extend(got.items);
                }
                assert_eq!(whole.items, parts, "the one list is the parts' list");
            },
        );
        // Three searches for the nine marks, then one for each part.
        assert_eq!((sent.len(), refused.len()), (8, 0), "{refused:?}");
    }

    /// The search of titles: a title with an accented letter or an
    /// apostrophe is asked, its words quoted, and so is a title too long
    /// for the site's search, by its first words; the plain words go with
    /// the signs the filing of a plan leaves in them.
    #[test]
    #[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
    fn the_published_component_searches_the_plain_words_of_a_title() {
        let dir = staged();
        let (sent, refused, _) = run(
            &dir,
            &[("SearchIssues", "200", FOUND)],
            tree_reach(),
            false,
            |a| {
                let mut h = Site::blueprints(a, &full(), C).expect("the blueprints open");
                let long = "word ".repeat(51);
                let plain =
                    "menu: (count) and/or parts, a_b-c; v2.2 now! really? -x .5 /y ?z !w ,v ;u";
                for title in ["the caf\u{e9} menu", "don't count", long.as_str(), plain] {
                    let got = h.search(title, Within::Titles, None, n32(20));
                    assert!(got.is_ok(), "{title}: {got:?}");
                }
            },
        );
        // Each of the four titles is asked once, none refused.
        assert_eq!((sent.len(), refused.len()), (4, 0), "{refused:?}");
    }
}

/// The closer law: a pull request of another repository that closed an
/// issue of ours stops no list of a target's tickets. The law asks the
/// list of the staged component, over its own route table, the vetted
/// reach and the host's gate: the ticket answers with our own closer
/// alone, and nothing the component answers holds the foreign one's
/// content. A closer whose repository nobody can see leaves its own
/// ticket unread, and the tickets beside it answer.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_lists_a_target_with_a_closer_of_another_repository() {
    use super::answer_tests::QUEUE;
    use super::person_laws::laws::{run, DOCUMENT};
    const CLOSER: &str = include_str!("../../tests/fixtures/queue/closer.json");
    let dir = super::pinworld_laws::staged();
    let closer = |no: u32, word: &str, base: &str| {
        CLOSER
            .trim_end()
            .replace("21", &no.to_string())
            .replace("a-word", word)
            .replace(
                r#""baseRepository":null"#,
                &format!(r#""baseRepository":{base}"#),
            )
    };
    let ours = r#"{"databaseId":7001,"nameWithOwner":"tehas-app/tehas-factory"}"#;
    let theirs = r#"{"databaseId":999,"nameWithOwner":"other/things"}"#;
    let foreign = closer(21, "a-foreign-word", theirs);
    let closers = [
        (3, format!("{foreign},{}", closer(20, "our-word", ours)), 2),
        (7, foreign, 1),
        (9, closer(22, "a-foreign-word", "null"), 1),
    ];
    let mut page = QUEUE.to_string();
    for (no, nodes, count) in closers {
        let issue = format!(r#"{{"number":{no},"title":"our issue {no}","body""#);
        assert_eq!(page.matches(&issue).count(), 1, "issue {no}");
        let with = format!(r#"{{"closers":{{"totalCount":{count},"nodes":[{nodes}]}},"#);
        page = page.replacen(&issue, &format!("{with}{}", &issue[1..]), 1);
    }
    let page: &'static str = page.leak();
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.changes = Some((ChangeStates::Open, Window::Last(n32(5))));
    let mut got = None;
    let (sent, refused, _) = run(
        &dir,
        &[(DOCUMENT, "200", page)],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut h = Site::board(a, &full(), C).expect("the board opens");
            got = Some(h.target_work(&ask, &TargetId::new("3"), b(50)));
        },
    );
    let work = got
        .expect("the call was made")
        .unwrap_or_else(|why| panic!("the list fell: {why:?}; {refused:?}"));
    assert!(refused.is_empty(), "the gate refused: {refused:?}");
    assert_eq!(sent.len(), 1, "one page is one question");
    let shown = format!("{work:?}");
    assert!(!shown.contains("a-foreign-word"), "content came: {shown}");
    let closed_by: Vec<_> = work
        .into_items()
        .into_iter()
        .map(|(key, item)| {
            let changes = item.map(|work| work.changes.items);
            let titles = |all: Vec<ChangeDigest>| all.into_iter().map(|c| c.title).collect();
            (key, changes.map(titles))
        })
        .collect();
    let want: [(TicketKey, Got<Vec<String>>); 3] = [
        (k(3), Ok(vec!["our-word".to_string()])),
        (k(7), Ok(Vec::new())),
        (k(9), Err(Outcome::Unread(Unread::Malformed))),
    ];
    assert_eq!(closed_by, want);
}

/// The limit law: where GitHub limits the factory, the call says that the
/// budget is spent and when it is back, and no fault of the server; which
/// budget is the component's word. The
/// law asks it of the staged component over the vetted reach and the
/// host's gate: of a question that is refused with no calls left, and of
/// one whose answer says so in its body.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_reads_a_limit_with_its_time() {
    use super::person_laws::laws::{run_with, DOCUMENT};
    use hyper::StatusCode;
    const LIMITED: &[(&str, &str)] = &[
        ("x-ratelimit-remaining", "0"),
        ("x-ratelimit-reset", "1796083200"),
    ];
    const REFUSED: &str = r#"{"message":"You may not ask now."}"#;
    const PRICED: &str = r#"{"errors":[{"type":"RATE_LIMITED","message":"spent"}]}"#;
    let dir = super::pinworld_laws::staged();
    for (status, body) in [(StatusCode::FORBIDDEN, REFUSED), (StatusCode::OK, PRICED)] {
        let mut got = None;
        let status: &'static str = status.as_str().to_string().leak();
        let (sent, refused, _) = run_with(
            &dir,
            &[(DOCUMENT, status, body)],
            LIMITED,
            super::pinworld_laws::tree_reach(),
            false,
            |a| {
                let mut h = Site::tickets(a, &full(), C).expect("the tickets open");
                got = Some(h.history(&k(7), Window::Whole(ALL_MAX), None));
            },
        );
        let back = At::new(1_796_083_200);
        assert!(
            matches!(&got, Some(Err(Outcome::Spent { until, .. })) if *until == back),
            "{status}: {got:?} {refused:?}"
        );
        assert_eq!(sent.len(), 1, "{status}: the call asked once");
    }
}

/// The law of an app's name: the pinned component gives a comment of an app
/// and one of a person whose login is the app's name without `[bot]`. The
/// login alone does not tell them apart in every read, so the kind of the
/// account has to come with it, and the id of each its own. The answers are
/// written by hand in the site's shape; the numbers are made up.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_tells_an_app_from_a_person_of_its_name() {
    use super::person_laws::laws::run;
    const ISSUE: &str = r#"{"number":7,"id":107,"node_id":"I_107","title":"t","body":"b","state":"open","html_url":"https://github.com/tehas-app/tehas-factory/issues/7","user":{"login":"alice","id":4101,"node_id":"U_4101","type":"User"},"labels":[],"assignees":[],"comments":2,"created_at":"2026-01-01T00:00:00Z","updated_at":"2026-01-02T00:00:00Z"}"#;
    const COMMENTS: &str = include_str!("../../tests/fixtures/app-and-person-comments.json");
    let mut got = None;
    let (_, refused, _) = run(
        &super::pinworld_laws::staged(),
        &[
            ("GET /repos/tehas-app/tehas-factory/issues/7", "200", ISSUE),
            (
                "GET /repos/tehas-app/tehas-factory/issues/7/comments",
                "200",
                COMMENTS,
            ),
        ],
        super::pinworld_laws::tree_reach(),
        false,
        |a| {
            let mut b = Site::blueprints(a, &full(), C).expect("the blueprints open");
            let no = BlueprintNo::new(7).expect("a number");
            let whole = b.comments(no, ALL_MAX).map(Whole::into_items);
            let mut t = Site::tickets(a, &full(), C).expect("the tickets open");
            let last = t
                .notes(&k(7), Window::Last(n32(100)))
                .map(|took| took.items);
            let all = t
                .notes(&k(7), Window::Whole(ALL_MAX))
                .map(|took| took.items);
            got = Some([
                ("blueprints.comments", whole),
                ("tickets.notes last", last),
                ("tickets.notes whole", all),
            ]);
        },
    );
    // Every read names them so. The dispatcher's law of the numbers judges the
    // same accounts (`dispatch/src/read/comments.rs`).
    const AUTHORS: &str = include_str!("../../tests/fixtures/app-and-person-authors.json");
    let want: Vec<tehas_ports::Account> = serde_json::from_str(AUTHORS).expect("the authors read");
    let mut fell = Vec::new();
    for (read, items) in got.expect("the calls were made") {
        let items = items.unwrap_or_else(|why| panic!("{read} fell: {why:?}; {refused:?}"));
        let who: Vec<tehas_ports::Account> = items
            .into_iter()
            .map(|c| c.author.expect("an author"))
            .collect();
        tehas_core::outln!("ROW {read}: {who:?}");
        let same = |a: &tehas_ports::Account, b: &tehas_ports::Account| {
            (&a.login, a.kind, &a.id) == (&b.login, b.kind, &b.id)
        };
        if who.len() != want.len() || !who.iter().zip(&want).all(|(a, b)| same(a, b)) {
            fell.push(format!("{read}: {who:?}, not {want:?}"));
        }
    }
    assert!(fell.is_empty(), "{fell:#?}");
}

/// The law of an editor that is gone: for an edit whose editor the site does
/// not name the pinned component gives an account all the same, and it is the
/// one the readers take for nobody (`Account::names_nobody`). The writer, and
/// the real account named `ghost`, are themselves. The answers are written by
/// hand in the site's shape; the numbers are made up.
#[test]
#[ignore = "needs TEHAS_PINWORLD_DIR naming the staged release"]
fn the_published_component_names_nobody_for_an_editor_that_is_gone() {
    use super::person_laws::laws::{run, DOCUMENT};
    const ANSWERS: &str = include_str!("../../tests/fixtures/edited-comment.json");
    for (editor, nobody) in [
        ("null", true),
        (
            r#"{"__typename":"User","login":"alice","databaseId":4101}"#,
            false,
        ),
        (
            r#"{"__typename":"User","login":"ghost","databaseId":10137}"#,
            false,
        ),
    ] {
        let answers = ANSWERS.replace(r#""EDITOR""#, editor);
        let answers: Vec<(String, serde_json::Value)> =
            serde_json::from_str(&answers).expect("the answers read");
        let answers: Vec<(&'static str, &'static str, &'static str)> = answers
            .into_iter()
            .map(|(call, body)| {
                let call = if call == "DOCUMENT" {
                    DOCUMENT
                } else {
                    call.leak()
                };
                (call, "200", &*body.to_string().leak())
            })
            .collect();
        let (mut got, mut noted) = (None, None);
        let (_, refused, _) = run(
            &super::pinworld_laws::staged(),
            &answers,
            super::pinworld_laws::tree_reach(),
            false,
            |a| {
                let mut b = Site::blueprints(a, &full(), C).expect("the blueprints open");
                let no = BlueprintNo::new(7).expect("a number");
                got = Some(b.comments(no, ALL_MAX).map(Whole::into_items));
                let mut b = Site::board(a, &full(), C).expect("the board opens");
                let ask = BoardAsk::new(Depth::Cut { notes: 1 });
                noted = Some(b.work_item(&TicketKey::Number(NonZeroU64::new(7).unwrap()), &ask));
            },
        );
        let items = got.expect("the call was made");
        let items = items.unwrap_or_else(|why| panic!("{editor}: {why:?}; {refused:?}"));
        let by = items[0].editor.as_ref().expect("an editor");
        tehas_core::outln!("ROW editor {editor}: {by:?} edited {:?}", items[0].edited);
        assert!(items[0].edited.is_some(), "{editor}");
        assert_eq!(by.names_nobody(), nobody, "{editor}: {by:?}");
        // On the board the ticket's text and its note, which was edited in
        // the second it was written, name the same one.
        let item = noted.expect("the call was made");
        let item = item.unwrap_or_else(|why| panic!("{editor}: {why:?}; {refused:?}"));
        let note = &item.ticket_comments().items[0];
        for on in [&item.blueprints[0].editor, &note.editor] {
            let on = on.as_ref().expect("an editor on the board");
            assert_eq!(on.names_nobody(), nobody, "{editor}: {on:?}");
        }
    }
}
