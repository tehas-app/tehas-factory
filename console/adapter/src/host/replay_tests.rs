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
    At, Author, BlueprintNo, Blueprints, Board, BoardAsk, Branch, ChangeAsk, ChangeFilter,
    ChangeNo, ChangeStates, CodeHost, Depth, Filter, HappenedKind, KeyText, Mark, Site, State,
    TicketKey, Tickets, Window,
};

use super::loaded_tests::{data, Seen};
use super::sent_tests::common::{bound, full, shim, Kind, C, GRAPHQL};
use super::table_tests::{all_ops, carrier, laws_doc, laws_word, load_at, provider};
use super::{Table, REST_WRITE_BODY};

/// The route table and the persisted operations of the first provider, as
/// the pin job's copy keeps them under the recorded fixtures.
pub(super) const ROUTES: &str =
    include_str!("../../tests/fixtures/recorded/github-replay/routes.json");
pub(super) const OPERATIONS: &str =
    include_str!("../../tests/fixtures/recorded/github-replay/operations.json");

/// The port methods of the replayed reads, each with the operations the
/// plugin serves it by (its `ServedRead` list), and after them the methods
/// of the search reads and the hold laws, each with an operation its
/// plain call fills: the law's own choice, not the plugin's, and a read
/// of the repository alone where the method's own route takes a word no
/// call gives. Each asks no credential: the laws' host holds no token, and
/// what the gate fills is the subject.
const METHODS: [(&str, &[&str]); 20] = [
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
    (
        "board.open_changes",
        &["BoardPulls", "BoardPullsFiles", "BoardOnePull"],
    ),
    ("tickets.recent", &["IssueList"]),
    ("tickets.count", &["Repository"]),
    ("tickets.closed_since", &["ClosedSince"]),
    ("board.open_work", &["OpenWorkCounted"]),
    ("board.work_item", &["Repository", "IssuesWithClosers"]),
    ("board.closed_work", &["ClosedSince"]),
    ("tickets.ticket", &["IssueFirstCounted"]),
    // The roads the batched reads of tehas-app/tehas-factory#5604 cure,
    // each on the aliased document its plain call asks by number words.
    ("tickets.what_is", &["Items"]),
    ("tickets.what_are", &["Items"]),
    ("tickets.several", &["IssuesWithClosers"]),
    ("tickets.several_with_closers", &["IssuesWithClosers"]),
    ("board.as_blockers", &["ItemsWithState"]),
    ("blueprints.body_edits_together", &["BodiesHistory"]),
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
pub(super) fn replay_origins() -> Vec<tehas_core::plugin::vetted::Origin> {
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
    // The release entry's own exact rows, so the replay entry carries
    // what the release entry carries: the standing pair's routes leave
    // the plan only when their rows stand, and a factory-credential
    // route on a credentialless origin rides its row alone
    // (tehas-app/tehas-factory#5608).
    reach.exact.extend(entry_rows());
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

/// The exact rows of the release's own default entry, the way
/// `table_beside` reads it: the pin, the defaults, the one adapter entry.
/// The rows are the entry's, never written down here: the standing pair
/// of the host's own read stands on them (DS7 3.4), and so does every
/// route of the factory's credential on an origin the table gives no
/// credential, whose token rides its row alone.
fn entry_rows() -> Vec<tehas_ports::Exact> {
    let pin = tehas_core::features::AdapterPin::parse(super::Release::SHIPPED.pin)
        .expect("the release's pin parses");
    let defaults = tehas_core::plugin::vetted::parse_defaults(super::Release::SHIPPED.defaults)
        .expect("the release's defaults parse");
    let one = tehas_core::plugin::vetted::default_adapter(&defaults, &pin)
        .expect("the release names its default adapter");
    one.entry
        .reach
        .as_ref()
        .expect("the entry carries its reach")
        .exact
        .clone()
}

/// A first provider's route table as the load laws read it: on every
/// route of no persisted operation the component gives the value of its
/// path, never the port call, so each `argument` source of a rest route
/// reads the component's word. That is the one edit the plugin's own file
/// still owes the load laws, until the pass that re-files it says so;
/// every other byte stands as the file has it.
pub(super) fn fix_component_words(text: &str) -> String {
    let mut all = json(text, tehas_core::call::store_failed);
    // The standing pair is the host's own read beside the credential
    // rows: the component gives no word of it, so its bytes stand as the
    // file has them and the entry's rows fit it whole (DS7 3.4).
    let standing: Vec<String> = all["methods"][tehas_adapter_api::shim::STANDING_PORT]
        ["operations"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|o| o.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let routes = all["routes"].as_array_mut().expect("a list of routes");
    for r in routes {
        if r["kind"].as_str() == Some(laws_word("kind_graphql")) {
            continue;
        }
        if standing
            .iter()
            .any(|o| Some(o.as_str()) == r["operation"].as_str())
        {
            continue;
        }
        // The credential ports' own rows are no component's either: the
        // ports answer them from the entry's rows whole.
        let ports = r["operation"]
            .as_str()
            .is_some_and(|o| o.starts_with("credentials."))
            || matches!(r["credential"].as_str(), Some("app") | Some("taken"))
            || r["variables"].as_array().is_some_and(|vs| {
                vs.iter()
                    .any(|v| matches!(v["source"].as_str(), Some("taken") | Some("holder")))
            });
        if ports {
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
        ("IssueFirstCounted", &["number", "owner", "name", "cursor"]),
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
/// words fixed, the plugin's own `methods` object left out but for the
/// standing port method, whose two rows the reader admits under that
/// name alone and whose place in the plan the entry's standing rows keep
/// empty (DS7 3.4, tehas-app/tehas-factory#5608), and every persisted
/// variable the replay never carries taken from the port call.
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
        // Only the standing port method stands in the rewritten map: the
        // reader admits the pair's rows under its name alone, and the
        // load leaves them out of every plan on the entry's rows.
        let standing = top
            .get("methods")
            .and_then(|m| m.get(tehas_adapter_api::shim::STANDING_PORT))
            .cloned()
            .expect("the shipped table names its standing method");
        let mut kept = serde_json::Map::new();
        kept.insert(tehas_adapter_api::shim::STANDING_PORT.to_string(), standing);
        top.insert("methods".to_string(), serde_json::Value::Object(kept));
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

/// The recorded route table with the `methods` of `METHODS` and the
/// standing port method added, and nothing else changed, loaded by the
/// host against an entry of the replay's own origins, for the instance
/// `repository`.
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
    let standing = top["methods"][tehas_adapter_api::shim::STANDING_PORT].clone();
    let mut methods = json(
        &format!("{{{}}}", methods.join(", ")),
        tehas_core::call::store_failed,
    )
    .as_object()
    .expect("the methods are one object")
    .clone();
    methods.insert(tehas_adapter_api::shim::STANDING_PORT.to_string(), standing);
    top.insert("methods".to_string(), serde_json::Value::Object(methods));
    load_table(&routes.to_string(), repository)
}

/// The documents of the replay entry: the laws' list, with the recorded
/// corpus rows over them, so the load holds every served text to the
/// digest the corpus gives its name.
pub(super) fn replay_documents() -> std::collections::BTreeMap<String, String> {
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
    let reach = replay_reach();
    load_at(
        routes,
        Some(OPERATIONS.as_bytes()),
        &documents,
        &origins,
        &reach,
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
    Blueprints(fn(&mut dyn Blueprints)),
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
        Port::Blueprints(call) => call(site.blueprints(&full(), C).expect("opens").as_mut()),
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

/// The board's open change of number 3.
fn board_by_number(b: &mut dyn Board) {
    asked(
        b,
        open_and(ChangeFilter {
            numbers: ChangeNo::new(3).into_iter().collect(),
            ..ChangeFilter::default()
        }),
    );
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
/// bytes), and a narrowing no word carries (a board's ask of changes
/// narrowed past its states and head, a history of no kind or of a kind
/// no item type gives), each beside the call one step inside it. More
/// keys than the ten aliases are no such value: the read asks them part
/// by part before it enters (tehas-app/tehas-factory#5604). The marks a
/// ticket filter carries and the author a board ask names narrow at the
/// plugin after each page, so those calls send with the rest, as the
/// polls of the round do, and so do two marks of a changes filter; one
/// mark alone stays held in the shim, for the plugin leaves it to a word
/// no call gives (tehas-app/tehas-factory#5608). A board ask of numbers
/// rides the one change's question and never the list.
#[test]
fn a_value_the_route_grammar_does_not_take_holds_the_call_and_sends_nothing() {
    let cases: [(&str, &'static str, Port, bool); 22] = [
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
            "two marks",
            "PullsList",
            Port::CodeHost(|c| carrying(c, vec![Mark::Epic, Mark::State(State::Running)])),
            true,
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
            true,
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
            true,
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
            true,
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
            "a board ask of numbers, on the list",
            "BoardPulls",
            Port::Board(board_by_number),
            false,
        ),
        (
            "a board ask of numbers",
            "BoardOnePull",
            Port::Board(board_by_number),
            true,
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

/// A list of tickets, and the tickets closed since a time, that name no
/// target send no milestone: the code host reads a null milestone as
/// "no milestone" and would leave out every ticket that has one
/// (tehas-app/tehas-factory#5729). A list that names target 3 still
/// sends its number.
#[test]
fn a_list_that_names_no_target_sends_no_milestone() {
    let variables = |op: &'static str, port: Port| {
        let got = sent("acme/widget", op, port);
        assert_eq!(got.len(), 1, "{op} is sent: {got:?}");
        let text = String::from_utf8(got[0].1.clone()).expect("the body is text");
        let body = json(&text, tehas_core::call::store_failed);
        body["variables"].clone()
    };
    for (op, port) in [
        ("IssueList", Port::Tickets(|t| open(t, Some(true)))),
        (
            "ClosedSince",
            Port::Tickets(|t| {
                let _ = t.closed_since(&Filter::default(), At::new(JAN_3), bound(50));
            }),
        ),
    ] {
        let vars = variables(op, port);
        assert!(
            vars.get("milestone").is_none(),
            "{op} with no target sends no milestone: {vars}"
        );
    }
    let vars = variables(
        "IssueList",
        Port::Tickets(|t| {
            let f = Filter {
                target: Some(tehas_ports::TargetId::new("3")),
                ..Filter::default()
            };
            let _ = t.list(&f, bound(50));
        }),
    );
    assert_eq!(
        vars["milestone"].to_string(),
        "\"3\"",
        "a list of target 3 sends its number"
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
/// begins, so they are no route of its plan. It names no port method of
/// its own to the load, so it routes nothing but the standing pair the
/// adopted entry carries and the reader admits by its name alone: every
/// other method's call begins with no route, and its request is refused.
/// (Ruled with the join's second wave:
/// where the table names no route for a method's sink, the gate may answer
/// the unsent refusal of the outbound step instead of the route rule; both
/// forms keep the same teeth, no request begins and nothing is sent.)
#[test]
fn the_plugin_table_loads_on_the_laws_reach_and_routes_nothing() {
    let t = load_table(&replay_routes_text(), "acme/widgets");
    // The adopted entry carries the standing pair, whose rows the reader
    // admits under its name alone: it is the one method this load routes,
    // and the host plans that pair itself beside the table. Every other
    // method names nothing to the load and routes nothing.
    let mut routed: Vec<&str> = t.methods.keys().map(String::as_str).collect();
    routed.sort_unstable();
    assert_eq!(
        routed,
        [tehas_adapter_api::shim::STANDING_PORT],
        "only the standing pair the reader admits is routed"
    );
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

/// The sent body of a request the gate sent, read as JSON. The untyped
/// document rides inside this name: no signature of these laws gives or
/// takes it, as the typed seams of the standard ask.
struct Body {
    document: serde_json::Value,
}

impl Body {
    /// Read the body of `sent` as JSON.
    fn read(sent: &(String, Vec<u8>)) -> Self {
        let text = String::from_utf8(sent.1.clone()).expect("the body is text");
        Body {
            document: json(&text, tehas_core::call::store_failed),
        }
    }

    /// The number behind the variable word `name`, when a number
    /// stands there.
    fn number(&self, name: &str) -> Option<u64> {
        self.document["variables"][name].as_u64()
    }

    /// The truth behind the variable word `name`, when a truth stands
    /// there.
    fn truth(&self, name: &str) -> Option<bool> {
        self.document["variables"][name].as_bool()
    }

    /// The name of the operation the call speaks.
    fn operation(&self) -> Option<String> {
        self.document["operationName"].as_str().map(str::to_string)
    }
}

/// Three numbers, as a plain list read asks them.
fn three() -> Vec<NonZeroU64> {
    (1..=3).filter_map(NonZeroU64::new).collect()
}

/// Ten numbers, the most one aliased question asks.
fn ten() -> Vec<NonZeroU64> {
    (1..=10).filter_map(NonZeroU64::new).collect()
}

/// Three blueprints, as a plain bodies read asks them.
fn three_bps() -> Vec<BlueprintNo> {
    (1..=3).filter_map(BlueprintNo::new).collect()
}

/// A plain read of each cured road, named as the law's table knows it.
fn r_what_is(t: &mut dyn Tickets) {
    let _ = t.what_is(NonZeroU64::new(7).expect("a number"));
}
fn r_what_are(t: &mut dyn Tickets) {
    let _ = t.what_are(&three());
}
fn r_ten_are(t: &mut dyn Tickets) {
    let _ = t.what_are(&ten());
}
fn r_several(t: &mut dyn Tickets) {
    let _ = t.several(&[number(3)]);
}
fn r_closers(t: &mut dyn Tickets) {
    let _ = t.several_with_closers(&[number(3)]);
}
fn r_blockers(b: &mut dyn Board) {
    let _ = b.as_blockers(&three());
}
fn r_together(p: &mut dyn Blueprints) {
    let _ = p.body_edits_together(&three_bps(), bound(50));
}

/// The numbers of `first` to `last` asked as their own part's aliases,
/// and `0` beside false past them: the words of the one giver, read as
/// they leave (tehas-app/tehas-factory#5604).
fn alias_words(body: &Body, part: usize, first: u64, last: u64) {
    for k in 0..10u64 {
        let on = first + k <= last;
        let want = if on { first + k } else { 0 };
        assert_eq!(body.number(&format!("n{k}")), Some(want), "part {part}");
        assert_eq!(body.truth(&format!("use{k}")), Some(on), "part {part}");
    }
}

/// The batched read of a list past the ten aliases asks the aliased
/// document part by part (tehas-app/tehas-factory#5604): the twenty-three
/// numbers of `what_are` leave as three port calls, of ten, ten and
/// three, every asked key answers once in the asked order, and every
/// call that leaves carries the number words of its own part beside its
/// `usek` truths, the words the route table of `Items` asks: a call
/// without them rides no route at all and not one ticket is read.
#[test]
fn a_read_of_twentythree_numbers_leaves_three_calls_with_their_words() {
    let seen = Seen::default();
    let (_engine, site) = shim(
        data(Some(table("acme/widget")), &seen),
        Kind::Graphql("Items"),
    );
    let mut t = site.tickets(&full(), C).expect("opens");
    let numbers: Vec<NonZeroU64> = (1..=23).filter_map(NonZeroU64::new).collect();
    let asked = t.what_are(&numbers);
    let got = seen.all();
    assert_eq!(got.len(), 3, "of ten, ten and three, three calls leave");
    let keys: Vec<u64> = asked.iter().map(|(n, _)| n.get()).collect();
    assert_eq!(
        keys,
        (1..=23).collect::<Vec<u64>>(),
        "every asked key answers once, in the asked order"
    );
    for (part, first, last) in [(0usize, 1u64, 10u64), (1, 11, 20), (2, 21, 23)] {
        alias_words(&Body::read(&got[part]), part, first, last);
    }
}

/// A list that fits the ten aliases is one call as today, and a single
/// number is asked as a number word too (tehas-app/tehas-factory#5604):
/// `what_is` gives `n0` the number beside `use0` true, and no other
/// alias stands used.
#[test]
fn a_read_of_ten_numbers_is_one_call() {
    let got = sent("acme/widget", "Items", Port::Tickets(r_ten_are));
    assert_eq!(
        got.len(),
        1,
        "ten asked is one call, split only past the ten"
    );
    alias_words(&Body::read(&got[0]), 0, 1, 10);
    let got = sent("acme/widget", "Items", Port::Tickets(r_what_is));
    assert_eq!(got.len(), 1, "what_is is one call");
    let body = Body::read(&got[0]);
    assert_eq!(body.number("n0"), Some(7), "its number as a word");
    assert_eq!(body.truth("use0"), Some(true));
    assert_eq!(body.truth("use1"), Some(false), "no other alias used");
}

/// No cured road is dropped on the shipped table (tehas-app/tehas-factory#5604):
/// each plain read of the roads the batched reads cure gets a route and
/// leaves, where before the cure the host dropped their route for the
/// missing number words and not one ticket was read. Eleven numbers of
/// `change_filter`, held whole before, leave as two calls of ten and one.
#[test]
fn no_cured_read_is_dropped_from_the_shipped_table() {
    let cases: [(&str, &'static str, Port, usize); 7] = [
        ("what_is", "Items", Port::Tickets(r_what_is), 1),
        ("what_are", "Items", Port::Tickets(r_what_are), 1),
        ("several", "IssuesWithClosers", Port::Tickets(r_several), 1),
        (
            "with_closers",
            "IssuesWithClosers",
            Port::Tickets(r_closers),
            1,
        ),
        ("as_blockers", "ItemsWithState", Port::Board(r_blockers), 1),
        (
            "body_edits_together",
            "BodiesHistory",
            Port::Blueprints(r_together),
            1,
        ),
        (
            "changes by number",
            "PullsByNumber",
            Port::CodeHost(|c| by_numbers(c, 11)),
            2,
        ),
    ];
    for (road, op, port, calls) in cases {
        let got = sent("acme/widget", op, port);
        assert_eq!(got.len(), calls, "{road} gets its route: {got:?}");
    }
}

/// The board's ask of the changes that close the one ticket's blueprints.
fn changes_item() -> BoardAsk {
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.changes = Some((ChangeStates::Open, Window::Whole(bound(5))));
    ask
}

/// The board's ask of the tickets `filter` takes.
fn board_of(filter: Filter) -> BoardAsk {
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.filter = filter;
    ask
}

/// The filter of one mark, the epic's.
fn epics() -> Filter {
    Filter {
        carrying: vec![Mark::Epic],
        ..Filter::default()
    }
}

/// The open work of `filter`.
fn open_work(b: &mut dyn Board, filter: Filter) {
    let _ = b.open_work(&board_of(filter), bound(50));
}

/// The tickets closed since a time, of `filter`.
fn closed_work(b: &mut dyn Board, filter: Filter) {
    let _ = b.closed_work(&board_of(filter), At::new(JAN_3), bound(50));
}

/// Ticket 7 as the board holds it, of `filter`.
fn work_item(b: &mut dyn Board, filter: Filter) {
    let _ = b.work_item(&number(7), &board_of(filter));
}

/// The open work asked by marks or a kind leaves the host on the shipped
/// table, where the plugin narrows by them after its pages. A filter it
/// would answer past sends nothing, and the closed tickets and the one
/// ticket asked by a mark or a kind, which the plugin does not narrow,
/// send nothing either.
#[test]
fn the_open_work_by_marks_leaves_the_host_and_a_blocker_holds_it() {
    let cases: [(&str, &'static str, Port, bool); 11] = [
        (
            "no filter",
            "OpenWorkCounted",
            Port::Board(|b| open_work(b, Filter::default())),
            true,
        ),
        (
            "every mark",
            "OpenWorkCounted",
            Port::Board(|b| open_work(b, epics())),
            true,
        ),
        (
            "any mark",
            "OpenWorkCounted",
            Port::Board(|b| {
                open_work(
                    b,
                    Filter {
                        carrying_any: vec![Mark::Epic],
                        ..Filter::default()
                    },
                )
            }),
            true,
        ),
        (
            "a kind",
            "OpenWorkCounted",
            Port::Board(|b| {
                open_work(
                    b,
                    Filter {
                        kind: Some(tehas_ports::Kind::Task),
                        ..Filter::default()
                    },
                )
            }),
            true,
        ),
        (
            "a blocker",
            "OpenWorkCounted",
            Port::Board(|b| {
                open_work(
                    b,
                    Filter {
                        blocker: Some(number(7)),
                        ..Filter::default()
                    },
                )
            }),
            false,
        ),
        (
            "a mark and a mention",
            "OpenWorkCounted",
            Port::Board(|b| {
                open_work(
                    b,
                    Filter {
                        mention: Some(number(7)),
                        ..epics()
                    },
                )
            }),
            false,
        ),
        (
            "the closed tickets",
            "ClosedSince",
            Port::Board(|b| closed_work(b, Filter::default())),
            true,
        ),
        (
            "the closed tickets by a mark",
            "ClosedSince",
            Port::Board(|b| closed_work(b, epics())),
            false,
        ),
        (
            "one ticket",
            "Repository",
            Port::Board(|b| work_item(b, Filter::default())),
            true,
        ),
        (
            "one ticket by a mark",
            "Repository",
            Port::Board(|b| work_item(b, epics())),
            false,
        ),
        (
            "one ticket by a kind",
            "Repository",
            Port::Board(|b| {
                work_item(
                    b,
                    Filter {
                        kind: Some(tehas_ports::Kind::Task),
                        ..Filter::default()
                    },
                )
            }),
            false,
        ),
    ];
    for (what, op, port, sends) in cases {
        let got = sent("acme/widget", op, port);
        assert_eq!(got.len(), usize::from(sends), "{what}: {got:?}");
    }
}

/// The ask of changes of `work_item` is one road more of the aliased
/// question (tehas-app/tehas-factory#5604): the read is not dropped on
/// the shipped table, and its one ticket, which plugin alpha.16 asks
/// with the closers, leaves as the one giver gives it, `n0` its number
/// beside `use0` true and every other alias `0` beside false. A key of
/// no number gives no word of the group: its entry is held, and
/// nothing leaves.
#[test]
fn the_work_item_ask_of_changes_leaves_the_one_ticket_as_the_giver_gives_it() {
    let got = sent(
        "acme/widget",
        "IssuesWithClosers",
        Port::Board(|b| {
            let _ = b.work_item(&number(7), &changes_item());
        }),
    );
    assert_eq!(
        got.len(),
        1,
        "the ask of changes keeps its route, where the missing words once dropped it: {got:?}"
    );
    let body = Body::read(&got[0]);
    assert_eq!(
        body.operation().as_deref(),
        Some("IssuesWithClosers"),
        "the closers of the one ticket are the call the ask of changes asks"
    );
    alias_words(&body, 0, 7, 7);
    let held = sent(
        "acme/widget",
        "IssuesWithClosers",
        Port::Board(|b| {
            let key = TicketKey::Key(KeyText::new("ABC-1").expect("a key"));
            let _ = b.work_item(&key, &changes_item());
        }),
    );
    assert!(
        held.is_empty(),
        "a key of no number gives no word of the group: held, nothing leaves: {held:?}"
    );
}

#[test]
fn the_proposal_moves_the_branch_its_call_named_and_no_other() {
    // The call that opens a change gives the host its branch, and the
    // book's own row of the ref update takes it as the call's intent, the
    // slash of the name kept: the host fills the path itself, so the
    // component cannot name another branch, and a call that names none
    // leaves the row out (tehas-app/tehas-factory#5609). The replay text
    // keeps the standing method alone, so this law puts the book's own
    // entry of the method beside it.
    use tehas_adapter_api::http::grant::{Type, Var};
    let book = json(&fix_component_words(ROUTES), tehas_core::call::store_failed);
    let entry = book["methods"]["code-host-writes.propose"].clone();
    let mut routes = json(&replay_routes_text(), tehas_core::call::store_failed);
    routes["methods"]["code-host-writes.propose"] = entry;
    let t = load_table(&routes.to_string(), "acme/widgets");
    // The method's one PATCH is its ref update.
    let update = |words: &[(&str, &[&str])]| {
        let mut patches: Vec<_> = t
            .call(
                "code-host-writes.propose",
                &super::table_tests::given(words),
            )
            .expect("the proposal is routed")
            .routes
            .into_iter()
            .filter(|r| r.method == "PATCH")
            .collect();
        assert!(patches.len() <= 1, "one ref update: {patches:?}");
        patches.pop()
    };
    let moved = update(&[("ref", &["heads/tehas/7-fix-labels"][..])])
        .expect("the ref update stands in the call");
    assert!(moved.write, "the ref update is a write");
    let word = moved.vars.iter().find(|(k, _)| k == "ref").map(|(_, v)| v);
    assert_eq!(
        word,
        Some(&Var::Intent(
            Type::Ref,
            "heads/tehas/7-fix-labels".to_string()
        )),
        "the branch is the call's, never the component's"
    );
    assert!(
        update(&[("files-bytes", &["1024"][..])]).is_none(),
        "a call that names no branch moves none"
    );
}

#[test]
fn the_propose_call_carries_the_bound_of_its_files() {
    // The host sets the bound of the proposal call from the files it
    // was given: every write row of the call that carries a body rises
    // together, the host naming no path of the site, the five writes
    // with the ceiling holding it; a call of no such word and every
    // other method keeps the cap (tehas-app/tehas-factory#5609). The
    // replay text keeps the standing method alone, so this law puts
    // the book's own entry of the method beside it.
    let book = json(&fix_component_words(ROUTES), tehas_core::call::store_failed);
    let entry = book["methods"]["code-host-writes.propose"].clone();
    let mut routes = json(&replay_routes_text(), tehas_core::call::store_failed);
    routes["methods"]["code-host-writes.propose"] = entry;
    let t = load_table(&routes.to_string(), "acme/widgets");
    let bodies = |word: &[&str]| {
        let call = t
            .call(
                "code-host-writes.propose",
                &super::table_tests::given(&[
                    ("files-bytes", word),
                    ("ref", &["heads/feat/x"][..]),
                ]),
            )
            .expect("the proposal is routed");
        assert_eq!(
            call.writes, 5,
            "the method keeps its five writes, the ceiling's other half"
        );
        assert!(
            call.routes
                .iter()
                .filter(|r| !r.write)
                .all(|r| r.body.is_none()),
            "a reading row of the call carries no body to rise"
        );
        let risen: Vec<u32> = call
            .routes
            .iter()
            .filter(|r| r.write && r.body.is_some())
            .map(|r| r.body.unwrap_or_default())
            .collect();
        assert!(risen.len() >= 3, "the call carries its body rows");
        risen
    };
    assert!(bodies(&["3145728"]).iter().all(|b| *b == 3145728));
    assert!(
        bodies(&["99999999"]).iter().all(|b| *b == 4 << 20),
        "the ceiling"
    );
    assert!(
        bodies(&["1024"]).iter().all(|b| *b == REST_WRITE_BODY),
        "the floor"
    );
    assert!(
        bodies(&[]).iter().all(|b| *b == REST_WRITE_BODY),
        "a call of no files stays at the standing bound"
    );
}
