//! The route-words laws (tehas-app/tehas-factory#5608): what the adapter
//! host fills route variables from. For every method the shipped table
//! routes, and every entry the port methods make by `law_entries`, the
//! call must keep its ground: every operation the method names is carried
//! by some entry's call, every route variable of a non-null argument or
//! intent shape comes from the entry with its value, a nullable the entry
//! does not name stands on the null list with its reason, and every word
//! a call gives a list with words rows names a row. The whole missing
//! list prints before the law fails. Held entry shapes come out of the
//! supply marked held: each must stand by method and shape on the held
//! shape list with its reason. The held, held shape and null lists only
//! shrink: a name that works again makes the law fall, so a cure is
//! taken off the list and a name is never added where a word could go.
//! Beside them the pin law holds the replay fixture to the digest the
//! release's own default entry names for the adapter's plugin, the queue
//! law reads the dispatcher's queue through the host's own gate, and the
//! polling law holds the two polls of the round to leaving it.

use std::collections::BTreeMap;
use std::sync::Arc;

use tehas_adapter_api::http::wire::{Fault, Incoming, Outgoing, Wire};
use tehas_adapter_api::lend::Desk;
use tehas_ports::{
    Act, At, BoardAsk, Bound, ChangeAsk, ChangeFilter, ChangeStates, Depth, Filter, HappenedKind,
    Mark, Secret, Site, State, Token, Window, ALL_MAX,
};

use super::replay_tests::{
    fix_component_words, json, replay_documents, replay_origins, replay_reach, OPERATIONS, ROUTES,
};
use super::sent_tests::common::{full, shim, Kind, C};
use super::table_tests::load_at;
use super::{filled, limits, now_secs, Data, Fill, Release, Table};

/// The methods the law carries as held, with the issue that holds them.
/// A method here needs no entry and its named operations need no route;
/// a method here whose operations all route again makes the law fall, so
/// the list only shrinks (tehas-app/tehas-factory#5608).
const HELD: [(&str, &str); 4] = [
    (
        "tickets.search",
        "the plugin composes the search word itself, tehas-app/tehas-plugin-github#305",
    ),
    (
        "blueprints.search",
        "the plugin composes the search word itself, tehas-app/tehas-plugin-github#305",
    ),
    (
        "tickets.recent",
        "the plugin composes the search word itself, tehas-app/tehas-plugin-github#305",
    ),
    (
        "identity.standing",
        "the host plans the standing pair itself beside the table, and the fill never sees it",
    ),
];

/// The entry shapes the shim holds by purpose, by method and shape (the
/// sorted names of the values the held entry carries), each with the
/// issue or the reason that holds it. The list only shrinks: a shape
/// that cures, and a held shape no entry carries anymore, make the law
/// fall and take the name off (tehas-app/tehas-factory#5608).
const HELD_SHAPES: [(&str, &str, &str); 1] = [
    (
        "board.target_work",
        "bound+target",
        "a target of no milestone number holds the call: the null milestone would make the plugin ignore the target and answer every ticket of the repository as the work of that target",
    ),
];

/// The nullable variables the fill sends as null with the law's blessing,
/// each with its reason: a page token the first page of a walk carries no
/// value for, and a narrowing the call's own argument does not name, are
/// the null ones by purpose (tehas-app/tehas-factory#5608).
const NULLS: [(&str, &str, &str, &str); 20] = [
    (
        "board.work_item",
        "IssueFirstCounted",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
    (
        "board.open_changes",
        "BoardPulls",
        "head",
        "the board's ask of changes names no head branch: null by purpose",
    ),
    (
        "board.open_changes",
        "BoardPullsFiles",
        "head",
        "the board's ask of changes names no head branch: null by purpose",
    ),
    (
        "code-host.changes",
        "PullsList",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListPage",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListBodies",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListBodiesPage",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListViewer",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListViewerPage",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListViewerBodies",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "code-host.changes",
        "PullsListViewerBodiesPage",
        "labels",
        "the plugin keeps the changes by their marks itself after each page, and an ask it would leave to this word is held",
    ),
    (
        "tickets.closed_since",
        "ClosedSince",
        "milestone",
        "the read names no milestone: the null asks no narrowing and no target rides on it",
    ),
    (
        "tickets.closed_since",
        "ClosedSinceMarked",
        "milestone",
        "the read names no milestone: the null asks no narrowing and no target rides on it",
    ),
    (
        "tickets.blockers",
        "IssueBlockersCounted",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
    (
        "tickets.kinds",
        "IssueTypes",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
    (
        "tickets.list",
        "IssueList",
        "milestone",
        "the read names no milestone: the null asks no narrowing and no target rides on it",
    ),
    (
        "tickets.list",
        "IssueListMarked",
        "milestone",
        "the read names no milestone: the null asks no narrowing and no target rides on it",
    ),
    (
        "tickets.ticket",
        "IssueFirstCounted",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
    (
        "tickets.ticket",
        "IssueFirstLastCounted",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
    (
        "tickets.ticket",
        "IssueFirstWholeCounted",
        "cursor",
        "the walk's first page asks with no token; later pages carry the component's own cursor word",
    ),
];

/// The table of the shipped bytes, loaded as the replay laws load: the
/// same fixture, the same entry helpers, the component's words fixed the
/// one way the load laws say (H14, tehas-app/tehas-factory#5608).
fn law_table(repository: &str) -> Table {
    load_at(
        &fix_component_words(ROUTES),
        Some(OPERATIONS.as_bytes()),
        &replay_documents(),
        &replay_origins(),
        &replay_reach(),
        Some(repository),
    )
    .expect("the shipped table loads on the laws' entry")
}

/// A request the law's wire was handed: its URL and body.
type Handed = (String, Vec<u8>);

/// What the law's wire keeps of the pass: every request it was handed.
type Sink = Arc<std::sync::Mutex<Vec<Handed>>>;

/// A wire that answers every request 200, keeping what it was handed.
struct Answering(Sink);

impl Wire for Answering {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let body = out.body.map(<[u8]>::to_vec).unwrap_or_default();
        self.0
            .lock()
            .expect("one lock")
            .push((out.url.to_string(), body));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: b"{}".to_vec(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// The host's data of a pass under the law's table, its desk seated with
/// a whole factory token: the shipped table's methods all speak of the
/// factory's credential, and a factory-credential read leaves the host
/// only while the call's desk lends a token that needs no renewal. The
/// seat is the one a served connection carries; a law that runs a call
/// opens its own (10.2).
fn seated(repository: &str, sink: &Sink) -> Data {
    let desk = Desk::new(limits().renew);
    desk.open(
        1,
        Some((
            9,
            Token::new(
                Secret::new("acme-dev-factory-seated"),
                At::new(now_secs() + 3600),
            ),
        )),
        None,
        None,
        tehas_adapter_api::words::Stamp::default(),
        None,
    );
    Data::with_wire(
        "p",
        "i",
        Vec::new(),
        Some(Arc::new(law_table(repository))),
        Box::new(Answering(sink.clone())),
        &[],
        desk,
    )
    .expect("the data starts")
}

/// The operations each method of the shipped table names, as the file
/// gives them: the law names none by hand (tehas-app/tehas-factory#5608).
fn named_operations() -> BTreeMap<String, Vec<String>> {
    let all = json(ROUTES, tehas_core::call::store_failed);
    let mut named = BTreeMap::new();
    for (name, m) in all["methods"].as_object().expect("a map of methods") {
        let ops = m["operations"]
            .as_array()
            .expect("a list of operations")
            .iter()
            .map(|o| o.as_str().expect("an operation").to_string())
            .collect();
        named.insert(name.clone(), ops);
    }
    named
}

/// The entry's own values, asked by name.
fn args_of<'a>(
    values: &'a [(&'static str, Vec<String>)],
) -> impl Fn(&str) -> Option<Vec<String>> + 'a {
    move |name: &str| {
        values
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.clone())
    }
}

/// Every port method the shipped table routes keeps its ground with the
/// entries the port methods make: each named operation carried by some
/// entry, every non-null variable given, every null given a place on the
/// list, every word of a list with rows a row's own. The whole missing
/// list prints first, then the law fails.
#[test]
fn every_routed_method_keeps_its_ground() {
    let t = law_table("acme/widgets");
    let named = named_operations();
    let entries = tehas_adapter_api::shim::law_entries();
    let mut missing: Vec<String> = Vec::new();
    let mut now_working: Vec<&str> = Vec::new();
    // The null rows some entry really sends null unnamed: the null list
    // only shrinks with them, a row none needs anymore falls with the rest.
    let mut null_needed: Vec<(String, String, String)> = Vec::new();
    for (method, ops) in &named {
        if method.starts_with("credentials.") {
            continue;
        }
        let held = HELD.iter().find(|(m, _)| m == method);
        // A held shape rides no wire, so it grounds nothing; it must
        // stand on the held shape list with its reason instead, and a
        // hold that cures is as much a finding as one nobody names.
        for (_, values, is_held) in entries.iter().filter(|(m, _, _)| m == method) {
            if !*is_held {
                continue;
            }
            let mut names: Vec<&str> = values.iter().map(|(n, _)| *n).collect();
            names.sort();
            let shape = names.join("+");
            if !HELD_SHAPES
                .iter()
                .any(|(m, s, _)| m == method && *s == shape)
            {
                missing.push(format!(
                    "{method}: the held shape {shape} stands on no list with its reason"
                ));
            }
        }
        let made: Vec<&Vec<(&'static str, Vec<String>)>> = entries
            .iter()
            .filter(|(m, _, is_held)| m == method && !*is_held)
            .map(|(_, v, _)| v)
            .collect();
        if made.is_empty() {
            if held.is_none() {
                missing.push(format!("{method}: no entry names it"));
            }
            continue;
        }
        let routed = t
            .methods
            .get(method)
            .unwrap_or_else(|| panic!("{method} loads with no routes"));
        // Each entry's call: every route it keeps gives every non-null
        // variable from the entry, and every word it gives a list with
        // rows names a row. A shape may leave a route out: what it gives
        // narrows what it asks, and another shape asks the rest. Only an
        // operation no entry keeps a route of, and a nullable no entry
        // of the method ever names, are findings; a nullable none names
        // stands on the null list with its reason.
        // The variables some entry names for an operation: their null
        // beside a call that asks them is the call's own, not a gap.
        let mut named_of: Vec<(&str, String)> = Vec::new();
        for values in made.iter() {
            let args = args_of(values);
            for p in &routed.routes {
                for (name, _) in &p.route.vars {
                    if args(name).is_some()
                        && !named_of.contains(&(p.operation.as_str(), name.clone()))
                    {
                        named_of.push((p.operation.as_str(), name.clone()));
                    }
                }
            }
        }
        let mut carried: Vec<&str> = Vec::new();
        // A held method keeps its entries: the law still rides them, to
        // notice when one cures the hold it stands under. It only says
        // nothing while the hold stands.
        let mut note = |line: String| {
            if held.is_none() {
                missing.push(line);
            }
        };
        for values in made.iter() {
            let args = args_of(values);
            for p in &routed.routes {
                let keeps = filled(p, &args, t.repository.as_deref()).is_some();
                for ((name, var), fill) in p.route.vars.iter().zip(&p.fills) {
                    let (null, turns) = match (fill, var) {
                        (Fill::Argument { null, turns }, _)
                        | (Fill::Arguments { null, turns }, _) => (*null, turns),
                        (Fill::Intent { turns, .. }, _) => (false, turns),
                        _ => continue,
                    };
                    let given = args(name);
                    if !null && given.is_none() && keeps {
                        unreachable!("a kept route gives its non-null variable");
                    }
                    if let (true, None) = (null, &given) {
                        let named = named_of.contains(&(p.operation.as_str(), name.clone()));
                        if !named
                            && !null_needed
                                .iter()
                                .any(|(m, o, v)| m == method && o == &p.operation && v == name)
                        {
                            null_needed.push((method.clone(), p.operation.clone(), name.clone()));
                        }
                        let listed = NULLS
                            .iter()
                            .any(|(m, o, v, _)| m == method && o == &p.operation && v == name);
                        if !named && !listed {
                            note(format!(
                                "{method}: {} sends {name} null, off the null list",
                                p.operation
                            ));
                        }
                    }
                    if !turns.is_empty() {
                        if let Some(given) = &given {
                            for word in given {
                                if !turns.iter().any(|(k, _)| k == word) {
                                    note(format!(
                                        "{method}: {} takes {name} word {word}, which names no row",
                                        p.operation
                                    ));
                                }
                            }
                        }
                    }
                }
                if keeps {
                    for op in ops {
                        if &p.operation == op && !carried.contains(&op.as_str()) {
                            carried.push(op.as_str());
                        }
                    }
                }
            }
        }
        for op in ops {
            if !carried.contains(&op.as_str()) && held.is_none() {
                missing.push(format!("{method}: operation {op} keeps no route"));
            }
        }
        // The list only shrinks: a held method whose every named
        // operation routes again from its entries belongs on no list.
        if held.is_some() && !ops.is_empty() && ops.iter().all(|o| carried.contains(&o.as_str())) {
            now_working.push(method);
        }
    }
    if !now_working.is_empty() {
        missing.extend(
            now_working
                .iter()
                .map(|m| format!("{m}: held, yet it now routes everywhere, take it off the list")),
        );
    }
    // The held shape list only shrinks too: a name no entry stands held
    // under anymore belongs on no list.
    for (method, shape, _) in HELD_SHAPES {
        let still_held = entries.iter().any(|(m, values, is_held)| {
            if *m != method || !*is_held {
                return false;
            }
            let mut names: Vec<&str> = values.iter().map(|(n, _)| *n).collect();
            names.sort();
            names.join("+") == *shape
        });
        if !still_held {
            missing.push(format!(
                "{method}: the held shape {shape} is on the list, yet nothing stands held under it now"
            ));
        }
    }
    // The null list only shrinks too: a row no entry sends null unnamed
    // anymore belongs on no list, as the module doc promises.
    for (method, operation, variable, _) in NULLS {
        let still = null_needed
            .iter()
            .any(|(m, o, v)| m == method && o == operation && v == variable);
        if !still {
            missing.push(format!(
                "{method}: the null row {operation}.{variable} is on the list, yet no entry sends it null unnamed now"
            ));
        }
    }
    if !missing.is_empty() {
        for line in &missing {
            eprintln!("LAW FAIL {line}");
        }
        panic!(
            "the route words are missing for {} things, the list above",
            missing.len()
        );
    }
}

/// The replay fixture is the table the release ships: its bytes carry the
/// digest the release's own default entry names for the adapter's plugin
/// (tehas-app/tehas-factory#5608).
#[test]
fn the_replay_fixture_is_the_table_the_release_ships() {
    let pin = tehas_core::features::AdapterPin::parse(Release::SHIPPED.pin)
        .expect("the release's pin parses");
    let defaults = tehas_core::plugin::vetted::parse_defaults(Release::SHIPPED.defaults)
        .expect("the release's defaults parse");
    let one = tehas_core::plugin::vetted::default_adapter(&defaults, &pin)
        .expect("the release names its default adapter");
    assert_eq!(
        tehas_core::sum::sha256_hex(ROUTES.as_bytes()),
        one.entry
            .routes_sha256
            .as_deref()
            .expect("the entry names its table digest"),
        "the replay fixture is the route table the vetted entry names"
    );
}

/// The stored documents that the 2.0 line of the plugin added after 2.0.2:
/// with them a list the site refuses is asked again in smaller pages. A
/// plugin of a later line has them too.
const DOCUMENTS_OF_2_0: [&str; 9] = [
    "BodyHistory",
    "BranchChecksPage",
    "ChangeCloses",
    "IssueCommentEditsPage",
    "PullByNumber",
    "PullsListBodiesPage",
    "PullsListPage",
    "PullsListViewerBodiesPage",
    "PullsListViewerPage",
];

/// The pinned plugin has every document of [`DOCUMENTS_OF_2_0`].
#[test]
fn the_release_ships_the_documents_of_the_2_0_line() {
    let ops: serde_json::Value = serde_json::from_str(OPERATIONS).expect("the operations parse");
    let names: Vec<&str> = ops["operations"]
        .as_array()
        .expect("a list of operations")
        .iter()
        .filter_map(|o| o["name"].as_str())
        .collect();
    let gone: Vec<&&str> = DOCUMENTS_OF_2_0
        .iter()
        .filter(|c| !names.contains(c))
        .collect();
    assert!(gone.is_empty(), "the pinned plugin lacks {gone:?}");
}

/// The dispatcher's queue read, through the host's own gate: the board's
/// open work with the history of marks the poll asks (the ask of the
/// dispatcher's queue build), on the roads the replay laws ride. Each
/// read of the poll ends on the wire, and the events read carries the
/// item types the history's kinds turn to, by the table's rows
/// (tehas-app/tehas-factory#5608).
#[test]
fn the_queue_open_work_read_ends_on_the_wire() {
    let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
    ask.history_by_kind = vec![
        (HappenedKind::Marked, Window::Whole(ALL_MAX)),
        (HappenedKind::Unmarked, Window::Whole(ALL_MAX)),
        (
            HappenedKind::Retitled,
            Window::Last(std::num::NonZeroU32::MIN),
        ),
        (HappenedKind::Reopened, Window::Whole(ALL_MAX)),
    ];
    ask.changes = Some((
        ChangeStates::Open,
        Window::Last(std::num::NonZeroU32::new(20).expect("20 is a window")),
    ));
    ask.marks_not_read = vec![Mark::State(State::Running)];
    let bound = Bound::new(u32::MAX).expect("u32::MAX is a bound");
    for op in [
        "OpenWorkCounted",
        "OpenWorkEventsCounted",
        "OpenWorkChangesCounted",
        "OpenWorkEventsChangesCounted",
    ] {
        let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
        let (_engine, site) = shim(seated("acme/widgets", &sink), Kind::Graphql(op));
        let got = site
            .board(&full(), C)
            .and_then(|mut h| h.open_work(&ask, bound));
        let asks = sink.lock().expect("one lock").clone();
        assert_eq!(
            asks.len(),
            1,
            "{op}: the poll's read of {op} is sent: {got:?}"
        );
        if !op.contains("Events") {
            continue;
        }
        let text = String::from_utf8(asks[0].1.clone()).expect("the body is text");
        let body = json(&text, tehas_core::call::store_failed);
        assert_eq!(
            body["variables"]["types"].to_string(),
            "[\"LABELED_EVENT\",\"UNLABELED_EVENT\",\"RENAMED_TITLE_EVENT\",\"REOPENED_EVENT\"]",
            "{op}: the history's kinds turn to the site's item types, by the table's rows"
        );
    }
}

/// The polls the dispatcher and the queue ride every round, read through
/// the host's own gate: the list of the closed issues still carrying the
/// running mark (the queue build's closed-running read), the board's
/// list of the open changes still carrying the refreshing mark (its
/// refreshing list), and the queue's own status list over the six
/// watched marks. Each read leaves the host with the states the question
/// named in its body, the marks narrowing at the plugin after each page
/// (the queue's marks' read of the closed window rides the same ground
/// through the closed since read, which the ground law holds by name)
/// (tehas-app/tehas-factory#5608).
#[test]
fn the_polling_reads_leave_the_host() {
    let bound = Bound::new(u32::MAX).expect("u32::MAX is a bound");
    let closed_running = Filter {
        open: Some(false),
        carrying: vec![Mark::State(State::Running)],
        ..Filter::default()
    };
    let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (_engine, site) = shim(seated("acme/widgets", &sink), Kind::Graphql("IssueList"));
    let got = site
        .tickets(&full(), C)
        .and_then(|mut h| h.list(&closed_running, bound));
    assert_eq!(
        sink.lock().expect("one lock").len(),
        1,
        "the poll's read of the closed running issues is sent: {got:?}"
    );
    let asks = sink.lock().expect("one lock").clone();
    let text = String::from_utf8(asks[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["states"].to_string(),
        "[\"CLOSED\"]",
        "the closed running poll asks the closed state alone, the mark narrowing the plugin's: {text}"
    );
    assert!(
        body["variables"]["labels"].is_null() && body["variables"]["milestone"].is_null(),
        "the poll sends the narrowings its question names no word for as nulls: {text}"
    );
    let ask = ChangeAsk {
        filter: ChangeFilter {
            states: ChangeStates::Open,
            carrying: vec![Mark::State(State::Refreshing)],
            ..ChangeFilter::default()
        },
        files: None,
        closing: false,
        siblings: None,
        activity: None,
    };
    let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (_engine, site) = shim(seated("acme/widgets", &sink), Kind::Graphql("BoardPulls"));
    let got = site
        .board(&full(), C)
        .and_then(|mut h| h.open_changes(&ask, bound));
    assert_eq!(
        sink.lock().expect("one lock").len(),
        1,
        "the poll's read of the refreshing changes is sent: {got:?}"
    );
    let asks = sink.lock().expect("one lock").clone();
    let text = String::from_utf8(asks[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["states"].to_string(),
        "[\"OPEN\"]",
        "the refreshing poll asks the open state alone, the mark narrowing the plugin's: {text}"
    );
    // The queue's own pair over the six marks it watches: the status
    // list of the open issues, and the closed marks' read beside it.
    let watched = vec![
        Mark::Act(Act::Approve),
        Mark::State(State::Running),
        Mark::State(State::AwaitingMerge),
        Mark::State(State::NeedsPerson),
        Mark::Act(Act::Plan),
        Mark::State(State::Planning),
    ];
    let open_watched = Filter {
        open: Some(true),
        carrying_any: watched.clone(),
        ..Filter::default()
    };
    let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
    let (_engine, site) = shim(seated("acme/widgets", &sink), Kind::Graphql("IssueList"));
    let got = site
        .tickets(&full(), C)
        .and_then(|mut h| h.list(&open_watched, bound));
    assert_eq!(
        sink.lock().expect("one lock").len(),
        1,
        "the queue's list over the watched marks is sent: {got:?}"
    );
    let asks = sink.lock().expect("one lock").clone();
    let text = String::from_utf8(asks[0].1.clone()).expect("the body is text");
    let body = json(&text, tehas_core::call::store_failed);
    assert_eq!(
        body["variables"]["states"].to_string(),
        "[\"OPEN\"]",
        "the queue's status list asks the open state alone, the marks narrowing at the plugin: {text}"
    );
}
