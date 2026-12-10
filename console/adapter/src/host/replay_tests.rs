//! Every argument of a persisted read reaches its route words (#4569),
//! held to the GitHub adapter's own replay: for each graphql exchange of
//! the plugin's `tests/replay/exchanges.json`, the port call the plugin's
//! replay names for it, made through the real shim on the table the host
//! loads from the plugin's `routes.json` and `operations.json`, makes the
//! gate send exactly the exchange's body. A value the route grammar does
//! not take, and an argument that narrows what no word carries, hold the
//! call with a named reason and send nothing.

use std::fmt::Debug;
use std::num::NonZeroU64;
use std::str::FromStr;

use tehas_adapter_api::bindings::tehas::adapter::http as wh;
use tehas_ports::{
    AccountId, At, Author, Board, Branch, ChangeAsk, ChangeFilter, ChangeNo, ChangeStates,
    CodeHost, Filter, KeyText, Mark, Site, TicketKey, Tickets, Window,
};

use super::loaded_tests::{data, Seen};
use super::sent_tests::common::{bound, full, shim, Kind, C, GRAPHQL};
use super::Table;

/// The plugin's files, copied byte for byte (the fixture's README).
const EXCHANGES: &str = include_str!("../../tests/fixtures/github-replay/exchanges.json");
const ROUTES: &str = include_str!("../../tests/fixtures/github-replay/routes.json");
const OPERATIONS: &str = include_str!("../../tests/fixtures/github-replay/operations.json");

/// The sha256 of each copied file, as the fixture's README records it.
const COPIED: [(&str, &str); 3] = [
    (
        EXCHANGES,
        "c79d4f614af739c3624d05745ff500bf3f6a4ce22421615c247ee2f9bbba3f66",
    ),
    (
        ROUTES,
        "658fff111cce58b4705e5a9e9e2c1a2590a1244d59d7e8fbc1a6ec2a50bd7f6c",
    ),
    (
        OPERATIONS,
        "0ecdefaa550c2ca78d05ac19d4fa2621fbf0247f233821c5d8acb05e3f1e9ede",
    ),
];

/// The port methods of the replayed reads, each with the operations the
/// plugin serves it by (its `ServedRead` list). Each asks no credential:
/// the laws' host holds no token, and what the gate fills is the subject.
const METHODS: [(&str, &[&str]); 7] = [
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
];

/// 2026-01-03T00:00:00Z and 2026-01-05T00:00:00Z, the plugin's times.
const JAN_3: i64 = 1_767_398_400;
const JAN_5: i64 = 1_767_571_200;

/// `text` read as JSON, of the value type core reads JSON into: the
/// adapter host has no JSON of its own, and `of`, a function of core that
/// answers one, names the type.
fn json<T: FromStr>(text: &str, _of: fn(i32, &str, &str) -> T) -> T
where
    T::Err: Debug,
{
    text.parse().expect("the text is JSON")
}

/// The plugin's route table, its sink routes taken out and the `methods`
/// of the replayed reads added, loaded by the host for the instance
/// `repository`. The host refuses the plugin's sinks as they are (a
/// `text` path variable is no segment's type), and no replayed read is a
/// sink's.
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
    let mut routes = json(ROUTES, tehas_core::call::store_failed);
    let top = routes.as_object_mut().expect("the routes are one object");
    top.get_mut("routes")
        .and_then(|r| r.as_array_mut())
        .expect("a list of routes")
        .retain(|r| r["kind"] != "sink");
    let methods = json(
        &format!("{{{}}}", methods.join(", ")),
        tehas_core::call::store_failed,
    );
    top.insert("methods".to_string(), methods);
    Table::load(
        routes.to_string().as_bytes(),
        Some(OPERATIONS.as_bytes()),
        None,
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
/// by one call, and each call replays one exchange.
#[test]
fn every_graphql_exchange_of_the_plugin_is_the_body_the_gate_sends() {
    for (text, sha256) in COPIED {
        assert_eq!(tehas_core::sum::sha256_hex(text.as_bytes()), sha256);
    }
    let all = json(EXCHANGES, tehas_core::call::store_failed);
    let exchanges = all["exchanges"].as_array().expect("a list of exchanges");
    let reads: Vec<_> = exchanges
        .iter()
        .filter(|x| x.get("body").is_some())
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
/// and a narrowing no word carries (a mark of a change filter, an open of
/// a ticket filter), each beside the call one step inside it.
#[test]
fn a_value_the_route_grammar_does_not_take_holds_the_call_and_sends_nothing() {
    let cases: [(&str, &'static str, Port, bool); 10] = [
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
            false,
        ),
    ];
    for (what, op, port, sends) in cases {
        let got = sent("acme/widget", op, port);
        assert_eq!(got.len(), usize::from(sends), "{what}: {got:?}");
    }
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
