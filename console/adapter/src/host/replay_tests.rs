//! What the table laws and the plugin's laws kept when the first
//! provider's recordings and the replay laws on them left the factory:
//! the JSON read of `json`, which the table laws ask on every fixture of
//! theirs, and the three readings the plugin's laws, run under neutral
//! names by the pin job, ask on the component's own table. Beside them
//! stand the laws of the gate the HOST makes, which no law in the plugin
//! can hold: a value the route grammar does not take holds the call and
//! sends nothing, a held call names its reason, and the plugin's own
//! table loads on these laws' entry and routes nothing. Those three read
//! the route table and the persisted operations, kept under the recorded
//! fixtures beside the pin job's copy, and the carried words written down
//! from the corpus that left with the rest; no exchange stands here, and
//! each of the four shared readings is a pure reading of text it is
//! handed.

use std::fmt::Debug;
use std::num::NonZeroU64;
use std::str::FromStr;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_ports::{
    At, Author, BlueprintNo, Board, Branch, ChangeAsk, ChangeFilter, ChangeNo, ChangeStates,
    CodeHost, Filter, HappenedKind, KeyText, Mark, Site, TicketKey, Tickets, Window,
};

use super::loaded_tests::{data, Seen};
use super::sent_tests::common::{bound, full, shim, Kind, C, GRAPHQL};
use super::table_tests::{all_ops, carrier, laws_doc, laws_word, load_at, provider};
use super::Table;

/// The route table and the persisted operations of the first provider, as
/// the pin job's copy keeps them under the recorded fixtures.
const ROUTES: &str = include_str!("../../tests/fixtures/recorded/github-replay/routes.json");
const OPERATIONS: &str =
    include_str!("../../tests/fixtures/recorded/github-replay/operations.json");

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

/// The origins of the recorded route table.
fn replay_origins() -> Vec<tehas_core::plugin::vetted::Origin> {
    provider_origins(ROUTES)
}

/// The reach of the plugin's laws' entry: the provider's rows of the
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

/// What each operation carries: every variable name the provider's
/// recorded exchanges of it filled in their call or sent in their body,
/// written down here for the operations these laws ask, as the corpus
/// itself left with the rest of the recordings. An operation named by no
/// row carries nothing.
fn replay_carried() -> std::collections::BTreeMap<String, Vec<String>> {
    let written: [(&str, &[&str]); 10] = [
        ("BoardPulls", &["states", "owner", "name", "cursor", "head"]),
        (
            "BoardPullsFiles",
            &["states", "owner", "name", "cursor", "head"],
        ),
        ("Branch", &["ref", "owner", "name"]),
        (
            "IssueEvents",
            &["number", "types", "owner", "name", "cursor"],
        ),
        ("IssueFirst", &["number", "owner", "name", "cursor"]),
        (
            "IssueList",
            &["owner", "name", "cursor", "states", "labels", "milestone"],
        ),
        ("IssueTypes", &["owner", "name", "cursor"]),
        (
            "PullsList",
            &[
                "states",
                "order",
                "direction",
                "owner",
                "name",
                "head",
                "after",
                "labels",
            ],
        ),
        (
            "PullsListViewer",
            &[
                "states",
                "order",
                "direction",
                "owner",
                "name",
                "head",
                "after",
                "labels",
            ],
        ),
        ("Tags", &["owner", "name", "after"]),
    ];
    written
        .into_iter()
        .map(|(op, names)| {
            (
                op.to_string(),
                names.iter().map(|n| n.to_string()).collect(),
            )
        })
        .collect()
}

/// The recorded route table as the load laws read it: the component
/// words fixed, the plugin's own `methods` object left out, and every
/// persisted variable the replay never carries taken from the port call.
/// The load reads a table's methods from the vetted entry alone, and the
/// registry's rows of this file answer no entry of these laws: their
/// standing is the plugin's own, held at the acceptance of its entry, not
/// a word the replay asks. And a variable the carried words name no
/// recording of as filling or sending is one the component never gives
/// these laws: the call gives it, the search word `q` among them (the
/// plugin composes it from the call's typed filter, the search reads'
/// laws). A route that gives no variables says so by standing with none,
/// which the reader takes as the empty list. No laws' word lets the
/// component give a text into a rest route's path segment (a text holds
/// `/`), so the contents path is read as the type of a name, which is a
/// segment's: no recording these laws read is sent through that route.
/// The copy keeps every byte of all of them beside the routes; the table
/// loads with the laws' own map, which `table` sets, and with none for
/// the plugin-table law.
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

/// The recorded route table with the `methods` of `METHODS` added, and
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

/// The documents of the replay entry: the laws' list, with the recorded
/// corpus rows over them, so the load holds every served text to the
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
    let types = ["closed"];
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
