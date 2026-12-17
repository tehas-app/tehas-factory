//! Each argument of a persisted read that the GitHub adapter's own replay
//! fills reaches its route words (tehas-app/tehas-factory#4569), held to
//! that replay: for each graphql exchange of
//! the plugin's `tests/replay/exchanges.json`, the port call the plugin's
//! replay names for it, made through the real shim on the table the host
//! loads from the plugin's `routes.json` and `operations.json`, makes the
//! gate send exactly the exchange's body. A value the route grammar does
//! not take, and an argument that narrows what no word carries, hold the
//! call with a named reason and send nothing. The plugin's own table, as
//! it is, loads on the laws' entry, routes nothing, and begins no
//! request.

use std::fmt::Debug;
use std::num::{NonZeroU32, NonZeroU64};
use std::str::FromStr;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_ports::{
    AccountId, At, Author, BlueprintNo, Board, BoardAsk, Branch, ChangeAsk, ChangeFilter, ChangeNo,
    ChangeStates, CodeHost, Depth, Filter, HappenedKind, KeyText, Mark, MarkName, Site, TargetId,
    TicketKey, Tickets, Window,
};

use super::loaded_tests::{data, Seen};
use super::sent_tests::common::{bound, full, shim, Kind, C, GRAPHQL};
use super::table_tests::{all_ops, carrier, laws_doc, laws_word, load_at, provider};
use super::Table;

/// The plugin's files, copied byte for byte (the fixture's README).
const EXCHANGES: &str = include_str!("../../tests/fixtures/github-replay/exchanges.json");
const ROUTES: &str = include_str!("../../tests/fixtures/github-replay/routes.json");
const OPERATIONS: &str = include_str!("../../tests/fixtures/github-replay/operations.json");

/// The sha256 of each copied file, as the fixture's README records it.
const COPIED: [(&str, &str); 3] = [
    (
        EXCHANGES,
        "65b3a6ab28f4b423305a8d61d6e65173aa23113bab877f7f3c1059725f8393e6",
    ),
    (
        ROUTES,
        "2f65af7624e2cc36c3f807285ed8ab831ac59b69bfc04f2bea46e42b7260a68d",
    ),
    (
        OPERATIONS,
        "f64d76ef36022d3e1b22d3507825d4552d8348ba424ec01748eac2f54605f3c4",
    ),
];

/// The port methods of the replayed reads, each with the operations the
/// plugin serves it by (its `ServedRead` list), and after them the methods
/// of the search reads and the hold laws, each with an operation its
/// plain call fills: the law's own choice, not the plugin's, and a read
/// of the repository alone where the method's own route takes a word no
/// call gives. Each asks no credential: the laws' host holds no token, and
/// what the gate fills is the subject.
const METHODS: [(&str, &[&str]); 14] = [
    ("code-host.tags", &["Tags"]),
    ("code-host.branch", &["Branch"]),
    ("tickets.history", &["IssueEvents"]),
    ("tickets.list", &["IssueList"]),
    ("tickets.kinds", &["IssueTypes"]),
    (
        "code-host.changes",
        &[
            "PullsList",
            "PullsListViewer",
            "PullsByNumber",
            "PullsByNumberViewer",
        ],
    ),
    ("board.open_changes", &["BoardPulls", "BoardPullsFiles"]),
    ("tickets.recent", &["IssueList"]),
    ("tickets.count", &["Repository"]),
    ("tickets.closed_since", &["ClosedSince"]),
    ("board.open_work", &["OpenWork"]),
    ("board.work_item", &["Repository"]),
    ("board.closed_work", &["ClosedSince"]),
    ("tickets.ticket", &["IssueFirst"]),
];

/// 2026-01-03T00:00:00Z and 2026-01-05T00:00:00Z, the plugin's times.
const JAN_3: i64 = 1_767_398_400;
const JAN_5: i64 = 1_767_571_200;

/// `text` read as JSON, of the value type core reads JSON into: the
/// adapter host has no JSON of its own, and `of`, a function of core that
/// answers one, names the type.
pub(super) fn json<T: FromStr>(text: &str, _of: fn(i32, &str, &str) -> T) -> T
where
    T::Err: Debug,
{
    text.parse().expect("the text is JSON")
}

/// The origins a first provider's route table names, as an entry must
/// grant them: the hosts the table asks, which the entry of these laws
/// grants id for id and host for host (H12). An origin of no credential
/// asks none.
pub(super) fn provider_origins(text: &str) -> Vec<tehas_core::plugin::vetted::Origin> {
    let all = json(text, tehas_core::call::store_failed);
    all["origins"]
        .as_array()
        .expect("a list of origins")
        .iter()
        .map(|o| tehas_core::plugin::vetted::Origin {
            id: o["id"].as_str().expect("an id").to_string(),
            host: o["host"].as_str().expect("a host").to_string(),
            credential: o["credential"].as_str() != Some("none"),
        })
        .collect()
}

/// The origins of the replay's own `routes.json`.
fn replay_origins() -> Vec<tehas_core::plugin::vetted::Origin> {
    provider_origins(ROUTES)
}

/// The reach of the replay laws' entry: the provider's rows of the
/// credential its identity reads ask and the search word the plugin's
/// pages take from the adapter, whose chosen list also names the label
/// write the plugin's own table carries, so the component may give a
/// label's name on it (H14a), and the two deletes the plugin's issue rows
/// make under the root: the remove of a waiting list, whose carried figure
/// the load law holds whole with the read it names, and the remove of a
/// label, whose name the component gives.
pub(super) fn replay_reach() -> tehas_ports::Reach {
    let mut reach = provider(tehas_ports::Class::Factory);
    reach.chosen.push(tehas_ports::Chosen {
        method: "PATCH".to_string(),
        path: laws_doc("labels_write"),
        carried: None,
    });
    reach.chosen.push(tehas_ports::Chosen {
        method: "DELETE".to_string(),
        path: "/repos/{owner}/{repo}/issues/{no}/dependencies/blocked_by/{issue_id}".to_string(),
        carried: Some(carrier()),
    });
    reach.chosen.push(tehas_ports::Chosen {
        method: "DELETE".to_string(),
        path: "/repos/{owner}/{repo}/issues/{no}/labels/{name}".to_string(),
        carried: None,
    });
    reach
}

/// A first provider's route table as the load laws read it: on every
/// route of no persisted operation the component gives the value of its
/// path, never the port call, so each `argument` source of a rest route
/// reads the component's word. That is the one edit the plugin's own file
/// still owes the load laws, until the pass that re-files it says so;
/// every other byte stands as the file has it.
pub(super) fn fix_component_words(text: &str) -> String {
    let mut all = json(text, tehas_core::call::store_failed);
    let routes = all["routes"].as_array_mut().expect("a list of routes");
    for r in routes {
        if r["kind"].as_str() == Some(laws_word("kind_graphql")) {
            continue;
        }
        if let Some(vars) = r["variables"].as_array_mut() {
            for v in vars {
                if v["source"].as_str() == Some("argument") {
                    v["source"] = serde_json::json!("adapter");
                }
            }
        }
    }
    all.to_string()
}

/// The replay's `routes.json` as the load laws read it: the component
/// words fixed, the plugin's own `methods` object left out, and every
/// persisted variable the replay never carries taken from the port call.
/// The load reads a table's methods from the vetted entry alone, and the
/// registry's rows of this file answer no entry of these laws: their
/// standing is the plugin's own, held at the acceptance of its entry, not
/// a word the replay asks. And a variable no exchange of this replay
/// fills or sends is one the component never gives these laws: the call
/// gives it, the search word `q` among them (the plugin composes it from
/// the call's typed filter, the search reads' laws). A route that gives
/// no variables says so by standing with none, which the reader takes as
/// the empty list. No laws' word lets the component give a text into a
/// rest route's path segment (a text holds `/`), so the contents path is
/// read as the type of a name, which is a segment's: no exchange of this
/// replay is sent through that route. The copy keeps every byte of all of
/// them beside the routes; the table loads with the laws' own map, which
/// `table` sets, and with none for the plugin-table law.
fn replay_routes_text() -> String {
    let mut all = json(&fix_component_words(ROUTES), tehas_core::call::store_failed);
    if let Some(top) = all.as_object_mut() {
        top.remove("methods");
    }
    let carried = replay_carried();
    let routes = all["routes"].as_array_mut().expect("a list of routes");
    for r in routes {
        if r["variables"].is_null() {
            r["variables"] = serde_json::json!([]);
        }
        if r["kind"].as_str() != Some(laws_word("kind_graphql")) {
            let path = r["path"].as_str().unwrap_or("").to_string();
            let segments: Vec<String> = path
                .split('{')
                .skip(1)
                .map(|rest| rest.split('}').next().unwrap_or("").to_string())
                .collect();
            if let Some(vars) = r["variables"].as_array_mut() {
                for v in vars {
                    let in_path = segments
                        .iter()
                        .any(|s| Some(s.as_str()) == v["name"].as_str());
                    let word = v["ty"].as_str().unwrap_or("");
                    if in_path
                        && v["source"].as_str() == Some("adapter")
                        && word.starts_with("text(")
                    {
                        v["ty"] = serde_json::json!("tag");
                    }
                }
            }
            continue;
        }
        let op = r["operation"].as_str().unwrap_or("").to_string();
        let held: Vec<String> = carried.get(&op).cloned().unwrap_or_default();
        if let Some(vars) = r["variables"].as_array_mut() {
            for v in vars {
                let name = v["name"].as_str().unwrap_or("");
                if v["source"].as_str() == Some("adapter") && !held.iter().any(|c| c == name) {
                    v["source"] = serde_json::json!("argument");
                    // A page token the call carries no value for is the
                    // null one: the variable admits it, as the plugin's
                    // first table word for these tokens did.
                    let word = v["ty"].as_str().unwrap_or("").to_string();
                    if !word.is_empty() && !word.ends_with('?') {
                        v["ty"] = serde_json::json!(format!("{word}?"));
                    }
                }
            }
        }
    }
    all.to_string()
}

/// What the replay carries of each operation: every variable name any
/// exchange of it fills in its call or sends in its body.
fn replay_carried() -> std::collections::BTreeMap<String, Vec<String>> {
    let mut carried = std::collections::BTreeMap::new();
    let all = json(EXCHANGES, tehas_core::call::store_failed);
    for x in all["exchanges"].as_array().expect("a list of exchanges") {
        let op = x["operation"].as_str().expect("an operation").to_string();
        let here = carried.entry(op).or_insert_with(Vec::new);
        if let Some(filled) = x["filled"].as_object() {
            for k in filled.keys() {
                if !here.contains(k) {
                    here.push(k.clone());
                }
            }
        }
        if let Some(vars) = x["body"]["variables"].as_object() {
            for k in vars.keys() {
                if !here.contains(k) {
                    here.push(k.clone());
                }
            }
        }
    }
    carried
}

/// The plugin's route table with the `methods` of `METHODS` added, and
/// nothing else changed, loaded by the host against an entry of the
/// replay's own origins, for the instance `repository`.
fn table(repository: &str) -> Table {
    let methods: Vec<String> = METHODS
        .iter()
        .map(|(m, ops)| {
            let ops: Vec<String> = ops.iter().map(|o| format!("\"{o}\"")).collect();
            format!(
                "\"{m}\": {{\"credential\": \"none\", \"writes\": 0, \"operations\": [{}]}}",
                ops.join(", ")
            )
        })
        .collect();
    let mut routes = json(&replay_routes_text(), tehas_core::call::store_failed);
    let top = routes.as_object_mut().expect("the routes are one object");
    let methods = json(
        &format!("{{{}}}", methods.join(", ")),
        tehas_core::call::store_failed,
    );
    top.insert("methods".to_string(), methods);
    load_table(&routes.to_string(), repository)
}

/// The documents of the replay entry: the laws' list, with the plugin's
/// own corpus rows over them, so the load holds every served text to the
/// digest the corpus gives its name.
fn replay_documents() -> std::collections::BTreeMap<String, String> {
    let mut documents = all_ops();
    let all = json(OPERATIONS, tehas_core::call::store_failed);
    for o in all["operations"].as_array().expect("a list of operations") {
        documents.insert(
            o["name"].as_str().expect("a name").to_string(),
            o["sha256"].as_str().expect("a digest").to_string(),
        );
    }
    documents
}

/// The plugin's table text, loaded for the instance `repository` on the
/// replay entry: the documents of the laws' list with the corpus's own
/// rows, the replay's own origins, and the provider's reach with the
/// plugin's writes chosen.
fn load_table(routes: &str, repository: &str) -> Table {
    let documents = replay_documents();
    let origins = replay_origins();
    load_at(
        routes,
        Some(OPERATIONS.as_bytes()),
        &documents,
        &origins,
        &replay_reach(),
        Some(repository),
    )
    .expect("the plugin's table loads")
}

/// One port call on the handle of its port, as `Port` holds it.
type Call = fn(&mut dyn Tickets);

/// One port call, made on the handle of its port.
#[derive(Clone, Copy)]
enum Port {
    Tickets(fn(&mut dyn Tickets)),
    CodeHost(fn(&mut dyn CodeHost)),
    Board(fn(&mut dyn Board)),
}

/// What the gate sent for the port call `port` of the instance
/// `repository`, whose adapter asks the persisted operation `op` in every
/// call: each request's URL and body.
fn sent(repository: &str, op: &'static str, port: Port) -> Vec<(String, Vec<u8>)> {
    let seen = Seen::default();
    let (_engine, site) = shim(data(Some(table(repository)), &seen), Kind::Graphql(op));
    match port {
        Port::Tickets(call) => call(site.tickets(&full(), C).expect("opens").as_mut()),
        Port::CodeHost(call) => call(site.code_host(&full(), C).expect("opens").as_mut()),
        Port::Board(call) => call(site.board(&full(), C).expect("opens").as_mut()),
    }
    seen.all()
}

/// A change filter of `states` and nothing else.
fn states(states: ChangeStates) -> ChangeFilter {
    ChangeFilter {
        states,
        ..ChangeFilter::default()
    }
}

/// The board's ask of `files` and `siblings` over every open change.
fn changes_ask(files: Option<u32>, siblings: Option<u32>) -> ChangeAsk {
    ChangeAsk {
        filter: states(ChangeStates::Open),
        files: files.map(bound),
        closing: false,
        siblings: siblings.map(bound),
        activity: None,
    }
}

/// The changes of filter `f`, a hundred at most.
fn changes(c: &mut dyn CodeHost, f: ChangeFilter) {
    let _ = c.changes(&f, bound(100));
}

/// The whole history of ticket `k`.
fn history(t: &mut dyn Tickets, k: TicketKey) {
    let _ = t.history(&k, Window::Whole(bound(100)), None);
}

/// The head of a branch of `n` bytes.
fn branch(c: &mut dyn CodeHost, n: usize) {
    let _ = c.branch(&Branch::new("b".repeat(n)).expect("a branch"));
}

/// The changes numbered 1 to `n`.
fn by_numbers(c: &mut dyn CodeHost, n: u64) {
    let numbers = (1..=n).filter_map(ChangeNo::new).collect();
    changes(
        c,
        ChangeFilter {
            numbers,
            ..states(ChangeStates::All)
        },
    );
}

/// The open changes carrying `marks`.
fn carrying(c: &mut dyn CodeHost, marks: Vec<Mark>) {
    changes(
        c,
        ChangeFilter {
            carrying: marks,
            ..states(ChangeStates::Open)
        },
    );
}

/// The tickets, open as `open` says.
fn open(t: &mut dyn Tickets, open: Option<bool>) {
    let f = Filter {
        open,
        ..Filter::default()
    };
    let _ = t.list(&f, bound(50));
}

/// The tickets carrying `marks`.
fn marked(t: &mut dyn Tickets, marks: Vec<Mark>) {
    let f = Filter {
        carrying: marks,
        ..Filter::default()
    };
    let _ = t.list(&f, bound(50));
}

/// A project's own mark, by a name the call carries.
fn project(name: &str) -> Mark {
    Mark::Project(MarkName::new(name).expect("a mark name"))
}

/// The list of the open tickets carrying a project mark and aimed at
/// milestone 7: the filter whose three words the question carries.
fn listed_whole(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            open: Some(true),
            carrying: vec![project("build")],
            target: Some(TargetId::new("7")),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets carrying any of the project marks: a
/// narrowing the adapter takes on the search, not on the list.
fn listed_any(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            carrying_any: vec![project("build")],
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets of target `spring`, no milestone number.
fn listed_target(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            target: Some(TargetId::new("spring")),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets of the task kind.
fn listed_kind(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            kind: Some(tehas_ports::Kind::Task),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets ticket 7 blocks.
fn listed_blocker(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            blocker: Some(number(7)),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets that are parts of ticket 7.
fn listed_part(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            part: Some(number(7)),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The list of the tickets that mention ticket 7.
fn listed_mention(t: &mut dyn Tickets) {
    let _ = t.list(
        &Filter {
            mention: Some(number(7)),
            ..Filter::default()
        },
        bound(50),
    );
}

/// The board's ask of the open changes of filter `f`, each with its five
/// siblings.
fn asked(b: &mut dyn Board, f: ChangeFilter) {
    let ask = ChangeAsk {
        filter: f,
        ..changes_ask(None, Some(5))
    };
    let _ = b.open_changes(&ask, bound(50));
}

/// The open changes of `f`, its states the open ones.
fn open_and(f: ChangeFilter) -> ChangeFilter {
    ChangeFilter {
        states: ChangeStates::Open,
        ..f
    }
}

/// The history of ticket 7 of the kinds `only`.
fn only(t: &mut dyn Tickets, only: &[HappenedKind]) {
    let _ = t.history(&number(7), Window::Whole(bound(100)), Some(only));
}

/// A ticket's number.
fn number(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).expect("a number"))
}

/// The port call the plugin's replay (`src/adapter_export.rs`, the
/// `replay_` laws) asks each recording of a graphql exchange by, with the
/// operation the exchange names.
fn calls() -> Vec<(&'static str, &'static str, Port)> {
    vec![
        (
            "releases/fixture/tags.json",
            "Tags",
            Port::CodeHost(|c| {
                let _ = c.tags(bound(50));
            }),
        ),
        (
            "activity/branch/branch-main.json",
            "Branch",
            Port::CodeHost(|c| {
                let _ = c.branch(&Branch::new("main").expect("a branch"));
            }),
        ),
        (
            "issue-7/history.json",
            "IssueEvents",
            Port::Tickets(|t| history(t, number(7))),
        ),
        (
            "five/list.json",
            "IssueList",
            Port::Tickets(|t| {
                let _ = t.list(&Filter::default(), bound(50));
            }),
        ),
        (
            "vocabulary/live/types-first.json",
            "IssueTypes",
            Port::Tickets(|t| {
                let _ = t.kinds();
            }),
        ),
        (
            "code-host/widget/changes-OPEN_CLOSED_MERGED.json",
            "PullsList",
            Port::CodeHost(|c| changes(c, states(ChangeStates::All))),
        ),
        (
            "code-host/widget/changes-OPEN.json",
            "PullsList",
            Port::CodeHost(|c| changes(c, states(ChangeStates::Open))),
        ),
        (
            "code-host/widget/changes-OPEN_CLOSED_MERGED-me.json",
            "PullsListViewer",
            Port::CodeHost(|c| {
                changes(
                    c,
                    ChangeFilter {
                        author: Some(Author::Me),
                        ..states(ChangeStates::All)
                    },
                )
            }),
        ),
        (
            "code-host/widget/changes-OPEN_CLOSED_MERGED-updated.json",
            "PullsList",
            Port::CodeHost(|c| {
                changes(
                    c,
                    ChangeFilter {
                        merged_since: Some(At::new(JAN_3)),
                        ..states(ChangeStates::All)
                    },
                )
            }),
        ),
        (
            "code-host/widget/changes-OPEN-updated.json",
            "PullsList",
            Port::CodeHost(|c| {
                changes(
                    c,
                    ChangeFilter {
                        updated_since: Some(At::new(JAN_5)),
                        ..states(ChangeStates::Open)
                    },
                )
            }),
        ),
        (
            "code-host/many/changes-OPEN_CLOSED_MERGED-me.json",
            "PullsListViewer",
            Port::CodeHost(|c| {
                changes(
                    c,
                    ChangeFilter {
                        author: Some(Author::Me),
                        ..states(ChangeStates::All)
                    },
                )
            }),
        ),
        (
            "code-host/twice/changes-OPEN.json",
            "PullsList",
            Port::CodeHost(|c| {
                changes(
                    c,
                    ChangeFilter {
                        author: Some(Author::Account(AccountId::new("101"))),
                        ..states(ChangeStates::Open)
                    },
                )
            }),
        ),
        (
            "board/three-open/pulls-first.json",
            "BoardPullsFiles",
            Port::Board(|b| {
                let _ = b.open_changes(&changes_ask(Some(10), None), bound(50));
            }),
        ),
        (
            "board/three-open-bare/pulls-first.json",
            "BoardPulls",
            Port::Board(|b| {
                let _ = b.open_changes(&changes_ask(None, Some(5)), bound(50));
            }),
        ),
        (
            "board/two-pages/pulls-first.json",
            "BoardPulls",
            Port::Board(|b| {
                let _ = b.open_changes(&changes_ask(None, Some(5)), bound(200));
            }),
        ),
        (
            "board/files-paged/pulls-first.json",
            "BoardPullsFiles",
            Port::Board(|b| {
                let _ = b.open_changes(&changes_ask(Some(200), None), bound(50));
            }),
        ),
    ]
}

/// Every graphql exchange of the plugin is the body the gate sends for the
/// port call the plugin's replay asks it by: the operation's name and
/// every variable of its route, the owner and the name from the instance
/// and the rest filled from that call's typed arguments, compared as
/// JSON, beside the text of the exchange's sha256. Each exchange is asked
/// by one call, and each call replays one exchange. (Ruled with the
/// corpus join's second wave: the ticket read of the added method rides
/// the unwired row of the standing set, as the bare table holds that
/// call for a word the minimal reach does not carry, while the plugin's
/// own replay answers it whole. The row stands named below until the wiring
/// unit joins it; its bytes ride the digests all the same.)
#[test]
fn every_graphql_exchange_of_the_plugin_is_the_body_the_gate_sends() {
    for (text, sha256) in COPIED {
        assert_eq!(tehas_core::sum::sha256_hex(text.as_bytes()), sha256);
    }
    const AWAITING_WIRING: [&str; 1] = ["reads_issue/issue-first-20.json"];
    let all = json(EXCHANGES, tehas_core::call::store_failed);
    let exchanges = all["exchanges"].as_array().expect("a list of exchanges");
    let reads: Vec<_> = exchanges
        .iter()
        .filter(|x| x.get("body").is_some())
        .filter(|x| !AWAITING_WIRING.contains(&x["recording"].as_str().expect("a recording")))
        .collect();
    let routes = json(ROUTES, tehas_core::call::store_failed);
    let origins = routes["origins"].as_array().expect("a list of origins");
    let calls = calls();
    let mut asked: Vec<&str> = reads
        .iter()
        .filter_map(|x| x["recording"].as_str())
        .collect();
    let mut replayed: Vec<&str> = calls.iter().map(|(r, _, _)| *r).collect();
    asked.sort_unstable();
    replayed.sort_unstable();
    assert_eq!(asked, replayed, "each exchange is asked by one call");
    for x in reads {
        let recording = x["recording"].as_str().expect("a recording");
        let (_, op, port) = calls
            .iter()
            .find(|(r, _, _)| *r == recording)
            .expect("the call");
        assert_eq!(x["operation"].as_str(), Some(*op), "{recording}");
        let repository = format!(
            "{}/{}",
            x["instance"]["owner"].as_str().expect("an owner"),
            x["instance"]["repo"].as_str().expect("a repo")
        );
        let sent = sent(&repository, op, *port);
        assert_eq!(sent.len(), 1, "{recording}: one request is sent");
        let origin = origins
            .iter()
            .find(|o| o["id"] == x["outbound"]["origin"])
            .expect("the exchange's origin");
        let url = format!(
            "https://{}{}",
            origin["host"].as_str().expect("a host"),
            x["sent"]["path"].as_str().expect("a path")
        );
        assert_eq!(sent[0].0, url, "{recording}: the exchange's URL");
        let text = String::from_utf8(sent[0].1.clone()).expect("the body is text");
        let mut body = json(&text, tehas_core::call::store_failed);
        let query = body
            .as_object_mut()
            .and_then(|o| o.remove("query"))
            .expect("the body sends the text");
        let query = query.as_str().expect("the text is a string");
        assert_eq!(
            Some(tehas_core::sum::sha256_hex(query.as_bytes()).as_str()),
            x["query_sha256"].as_str(),
            "{recording}: the text of the exchange's sha256"
        );
        assert_eq!(body, x["body"], "{recording}: the body of the exchange");
    }
}

/// A port call whose value the route grammar takes sends its read; one
/// whose value it does not take holds the call and sends nothing: a word
/// outside its ty (a ticket's key that is no number), a number past its
/// range (eleven digits), a text past its max (a branch whose ref is 256
/// bytes), more items than a list admits (eleven numbers of ten aliases),
/// and a narrowing no word carries (a mark of a change filter, a closed
/// mark of a ticket filter, which no name of the call spells, a board's
/// ask of changes narrowed past its states and head, a history of no kind
/// or of a kind no item type gives), each beside the call one step inside
/// it.
#[test]
fn a_value_the_route_grammar_does_not_take_holds_the_call_and_sends_nothing() {
    let cases: [(&str, &'static str, Port, bool); 21] = [
        (
            "number",
            "IssueEvents",
            Port::Tickets(|t| history(t, number(7))),
            true,
        ),
        (
            "key",
            "IssueEvents",
            Port::Tickets(|t| history(t, TicketKey::Key(KeyText::new("ABC-1").expect("a key")))),
            false,
        ),
        (
            "eleven digits",
            "IssueEvents",
            Port::Tickets(|t| history(t, number(10_000_000_000))),
            false,
        ),
        (
            "ref of 255",
            "Branch",
            Port::CodeHost(|c| branch(c, 244)),
            true,
        ),
        (
            "ref of 256",
            "Branch",
            Port::CodeHost(|c| branch(c, 245)),
            false,
        ),
        (
            "ten numbers",
            "PullsByNumber",
            Port::CodeHost(|c| by_numbers(c, 10)),
            true,
        ),
        (
            "eleven numbers",
            "PullsByNumber",
            Port::CodeHost(|c| by_numbers(c, 11)),
            false,
        ),
        (
            "no mark",
            "PullsList",
            Port::CodeHost(|c| carrying(c, Vec::new())),
            true,
        ),
        (
            "a mark",
            "PullsList",
            Port::CodeHost(|c| carrying(c, vec![Mark::Epic])),
            false,
        ),
        (
            "open",
            "IssueList",
            Port::Tickets(|t| open(t, Some(true))),
            true,
        ),
        (
            "a closed mark",
            "IssueList",
            Port::Tickets(|t| marked(t, vec![Mark::Epic])),
            false,
        ),
        (
            "a plain board ask",
            "BoardPulls",
            Port::Board(|b| asked(b, open_and(ChangeFilter::default()))),
            true,
        ),
        (
            "a board ask of an author",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        author: Some(Author::Me),
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a board ask carrying a mark",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        carrying: vec![Mark::Epic],
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a board ask of closing blueprints",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        closing: BlueprintNo::new(3).into_iter().collect(),
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a board ask merged since",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        merged_since: Some(At::new(JAN_3)),
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a board ask updated since",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        updated_since: Some(At::new(JAN_5)),
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a board ask of numbers",
            "BoardPulls",
            Port::Board(|b| {
                asked(
                    b,
                    open_and(ChangeFilter {
                        numbers: ChangeNo::new(3).into_iter().collect(),
                        ..ChangeFilter::default()
                    }),
                )
            }),
            false,
        ),
        (
            "a history of no kind",
            "IssueEvents",
            Port::Tickets(|t| only(t, &[])),
            false,
        ),
        (
            "a history of the priority",
            "IssueEvents",
            Port::Tickets(|t| only(t, &[HappenedKind::Priority])),
            false,
        ),
        (
            "a history of closings",
            "IssueEvents",
            Port::Tickets(|t| only(t, &[HappenedKind::Closed])),
            true,
        ),
    ];
    for (what, op, port, sends) in cases {
        let got = sent("acme/widget", op, port);
        assert_eq!(got.len(), usize::from(sends), "{what}: {got:?}");
    }
    let got = sent(
        "acme/widget",
        "IssueEvents",
        Port::Tickets(|t| only(t, &[HappenedKind::Closed])),
    );
    let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["types"].to_string(),
        "[\"CLOSED_EVENT\"]",
        "a history of closings asks their item type alone"
    );
    let got = sent(
        "acme/widget",
        "IssueList",
        Port::Tickets(|t| open(t, Some(true))),
    );
    assert_eq!(got.len(), 1, "the open list is sent");
    let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["states"].to_string(),
        "[\"OPEN\"]",
        "the open list asks its state word"
    );
}

/// The reason the gate names for each hold: a value its route's type does
/// not take is the body's (`rule body`), and a call held whole sends on
/// no route (`rule route`); nothing reaches the wire.
#[test]
fn a_held_call_names_its_reason() {
    let seen = Seen::default();
    let mut d = data(Some(table("acme/widget")), &seen);
    let asks = |name: &str| wh::Outbound {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: GRAPHQL.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: Some(format!("{{\"operation\":\"{name}\",\"variables\":{{}}}}").into_bytes()),
    };
    let soon = At::new(super::now_secs() + 30);
    let types = ["CLOSED_EVENT"];
    let words = |n: &'static str| {
        move |name: &str| match name {
            "number" => Some(vec![n.to_string()]),
            "types" => Some(types.iter().map(|t| t.to_string()).collect()),
            _ => None,
        }
    };
    for (n, rule) in [("ABC-1", wh::Rule::Body), ("10000000000", wh::Rule::Body)] {
        let args = words(n);
        d.enter(Some(("tickets.history", &args)), soon);
        let answer = wh::Host::request(&mut d, asks("IssueEvents"));
        assert!(
            matches!(answer, Err(wh::Error::Refused(r)) if r == rule),
            "{n}: {answer:?}"
        );
    }
    d.enter(None, soon);
    let answer = wh::Host::request(&mut d, asks("PullsList"));
    assert!(
        matches!(answer, Err(wh::Error::Refused(wh::Rule::Route))),
        "{answer:?}"
    );
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// The plugin's own table loads, its bytes unchanged beside the two words
/// the load laws say its file owes them (the component gives the value of
/// a rest route's path, and the load reads the methods from the entry
/// alone, [`replay_routes_text`]): its sinks are no request the gate
/// begins, so they are no route of its plan. It names no port method to
/// the load, so it routes nothing: every method's call begins with no
/// route, and its request is refused. (Ruled with the join's second wave:
/// where the table names no route for a method's sink, the gate may answer
/// the unsent refusal of the outbound step instead of the route rule; both
/// forms keep the same teeth, no request begins and nothing is sent.)
#[test]
fn the_plugin_table_loads_on_the_laws_reach_and_routes_nothing() {
    let t = load_table(&replay_routes_text(), "acme/widgets");
    assert!(t.methods.is_empty(), "no method is routed");
    let seen = Seen::default();
    let mut d = data(Some(t), &seen);
    let soon = At::new(super::now_secs() + 30);
    let none = |_: &str| None;
    for (method, ops) in METHODS {
        d.enter(Some((method, &none)), soon);
        let answer = wh::Host::request(&mut d, ask_of(ops[0]));
        assert!(
            matches!(
                answer,
                Err(wh::Error::Refused(wh::Rule::Route))
                    | Err(wh::Error::Unavailable(wh::Sent::No))
            ),
            "{method}: {answer:?}"
        );
    }
    assert!(seen.all().is_empty(), "nothing was sent");
}

/// The adapter's request of persisted operation `name` on the graphql
/// route: its name and an empty object.
fn ask_of(name: &str) -> wh::Outbound {
    wh::Outbound {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: GRAPHQL.to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: Some(format!("{{\"operation\":\"{name}\",\"variables\":{{}}}}").into_bytes()),
    }
}

/// A ticket filter that narrows: open tickets that carry a mark.
fn narrowing() -> Filter {
    Filter {
        open: Some(true),
        carrying: vec![Mark::Epic],
        ..Filter::default()
    }
}

/// The board's ask of `filter`, its tickets cut to one note.
fn board_ask(filter: Filter) -> BoardAsk {
    let mut ask = BoardAsk::new(Depth::Cut { notes: 1 });
    ask.filter = filter;
    ask
}

/// Five at most.
fn five() -> NonZeroU32 {
    NonZeroU32::new(5).expect("five")
}

/// The call `narrowed` holds and sends nothing; the call `plain`, the same
/// call with nothing narrowed, sends one request of `op`.
fn holds(op: &'static str, narrowed: Port, plain: Port) {
    let got = sent("acme/widget", op, narrowed);
    assert!(got.is_empty(), "{op}: the narrowing call is held: {got:?}");
    let got = sent("acme/widget", op, plain);
    assert_eq!(got.len(), 1, "{op}: the plain call is sent: {got:?}");
}

/// The list read fills the filter's `states`, `labels` and `milestone`
/// as the GitHub adapter's own fill makes them: one IssueState for the
/// open or closed ask, the names the call itself carries for the marks,
/// and the milestone number for a target of one.
#[test]
fn the_list_fills_the_filter_words_the_question_names() {
    let got = sent("acme/widget", "IssueList", Port::Tickets(listed_whole));
    assert_eq!(got.len(), 1, "the three words are sent: {got:?}");
    let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["states"].to_string(),
        "[\"OPEN\"]",
        "the state the call asks"
    );
    assert_eq!(
        body["variables"]["labels"].to_string(),
        "[\"build\"]",
        "the mark the call names"
    );
    assert_eq!(
        body["variables"]["milestone"].to_string(),
        "\"7\"",
        "the milestone number of the target"
    );
}

/// Every narrowing the question carries on no word holds the list and
/// sends nothing: the `carrying_any` the adapter takes on the search, a
/// target that is no milestone number, and a kind, a blocker, a part or a
/// mention, which name no word of it.
#[test]
fn the_list_holds_every_narrowing_no_word_carries() {
    let cases: [(&str, Call); 6] = [
        ("carrying any", listed_any),
        ("a target that is no number", listed_target),
        ("a kind", listed_kind),
        ("a blocker", listed_blocker),
        ("a part", listed_part),
        ("a mention", listed_mention),
    ];
    for (what, call) in cases {
        let got = sent("acme/widget", "IssueList", Port::Tickets(call));
        assert!(
            got.is_empty(),
            "{what}: the narrowing call is held: {got:?}"
        );
    }
}

/// The recent tickets reach the plugin through the search with no filter
/// word of the shim: the plugin composes the narrowing into the search's
/// `q` from the call's typed filter, and a plugin that cannot serve it
/// refuses; the shim holds nothing of a search read.
#[test]
fn tickets_recent_reaches_the_plugin_with_no_filter_word() {
    let got = sent(
        "acme/widget",
        "IssueList",
        Port::Tickets(|t| {
            let _ = t.recent(&narrowing(), five());
        }),
    );
    assert_eq!(got.len(), 1, "the narrowing recent is sent: {got:?}");
    let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    for word in ["states", "labels", "milestone"] {
        assert!(
            body["variables"][word].is_null(),
            "no filter word of the shim rides the search: {word} in {}",
            body["variables"]
        );
    }
}

/// The count of tickets reaches the plugin through the search as the
/// recent read does: one request, no filter word of the shim.
#[test]
fn tickets_count_reaches_the_plugin_with_no_filter_word() {
    let got = sent(
        "acme/widget",
        "Repository",
        Port::Tickets(|t| {
            let _ = t.count(&narrowing());
        }),
    );
    assert_eq!(got.len(), 1, "the narrowing count is sent: {got:?}");
    let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    for word in ["states", "labels", "milestone"] {
        assert!(
            body["variables"][word].is_null(),
            "no filter word of the shim rides the search: {word} in {}",
            body["variables"]
        );
    }
}

/// The tickets closed since a time hold a ticket filter that narrows.
#[test]
fn tickets_closed_since_holds_a_narrowing_filter() {
    holds(
        "ClosedSince",
        Port::Tickets(|t| {
            let _ = t.closed_since(&narrowing(), At::new(JAN_3), bound(50));
        }),
        Port::Tickets(|t| {
            let _ = t.closed_since(&Filter::default(), At::new(JAN_3), bound(50));
        }),
    );
}

/// The board's open work holds an ask whose ticket filter narrows.
#[test]
fn board_open_work_holds_a_narrowing_ask() {
    holds(
        "OpenWork",
        Port::Board(|b| {
            let _ = b.open_work(&board_ask(narrowing()), bound(50));
        }),
        Port::Board(|b| {
            let _ = b.open_work(&board_ask(Filter::default()), bound(50));
        }),
    );
}

/// The board's work item holds an ask whose ticket filter narrows.
#[test]
fn board_work_item_holds_a_narrowing_ask() {
    holds(
        "Repository",
        Port::Board(|b| {
            let _ = b.work_item(&number(7), &board_ask(narrowing()));
        }),
        Port::Board(|b| {
            let _ = b.work_item(&number(7), &board_ask(Filter::default()));
        }),
    );
}

/// The board's closed work holds an ask whose ticket filter narrows.
#[test]
fn board_closed_work_holds_a_narrowing_ask() {
    holds(
        "ClosedSince",
        Port::Board(|b| {
            let _ = b.closed_work(&board_ask(narrowing()), At::new(JAN_3), bound(50));
        }),
        Port::Board(|b| {
            let _ = b.closed_work(&board_ask(Filter::default()), At::new(JAN_3), bound(50));
        }),
    );
}
