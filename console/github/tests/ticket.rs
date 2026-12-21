//! The tickets port's reads past the digest, as the adapter answers them:
//! one ticket to a depth, a history of every kind, a ticket's parts and the
//! list a filter takes. Recorded samples, in the ports' form, say what each
//! call must answer, the adapter answers from its recordings under
//! `tests/recorded/`,
//! and the laws of `tehas_ports::laws` check the same answers. The cases a
//! recording cannot hold, an answer that disagrees with itself among them,
//! run against a runner that answers from a list.

mod raw_body;
mod replay;

use raw_body::{marked, with_body};
use replay::{adapter_of, PROJECT};
use serde::Deserialize;
use std::num::{NonZeroU32, NonZeroU64};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tehas_core::forge::GhRunner;
use tehas_github::GitHub;
use tehas_ports::laws;
use tehas_ports::{
    Act, Actor, Bound, ChangeNo, Closer, CommitId, Depth, Filter, Got, HappenedKind, Mark,
    MarkName, Outcome, Part, Passing, Pool, Refusal, Relation, Sent, State, TargetId, Ticket,
    TicketDigest, TicketEvent, TicketKey, Tickets, Took, Unread, Whole, Window, ALL_MAX,
};

/// A project of 102 open tickets, for a list of more than a page.
const BUSY: &str = "acme/busy";

/// The project of five tickets the list samples name, 20 to 25, its
/// lists as they were before the live recordings took the project's own.
const FIVE: &str = "acme/five";

fn adapter() -> GitHub {
    adapter_of(PROJECT).0
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

fn last(n: u32) -> Window {
    Window::Last(NonZeroU32::new(n).unwrap())
}

fn bound(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

/// The samples of one file: the ports' own, under `console/ports/samples/`,
/// or, by a name with `own/` before it, those of this pull request, kept
/// beside the adapter's tests until the ports' owner takes them in.
fn samples<T: for<'de> Deserialize<'de>>(file: &str) -> Vec<T> {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let at = match file.strip_prefix("own/") {
        Some(own) => here.join("tests/samples").join(own),
        None => here.join("../ports/samples/github").join(file),
    };
    let text = std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    let mut all: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    // The ports' samples still give REST's `x[bot]` for an app until their
    // owner takes the adapter's one spelling in.
    let mut left = vec![&mut all];
    while let Some(v) = left.pop() {
        match v {
            serde_json::Value::Object(o) => {
                if o.contains_key("realm") {
                    if let Some(serde_json::Value::String(login)) = o.get_mut("login") {
                        *login = tehas_core::accounts::folded(tehas_core::accounts::account(login));
                    }
                }
                left.extend(o.values_mut());
            }
            serde_json::Value::Array(a) => left.extend(a.iter_mut()),
            _ => {}
        }
    }
    let all: Vec<T> =
        serde_json::from_value(all).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    assert!(!all.is_empty(), "{file}");
    all
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfTicket {
    op: String,
    actor: Actor,
    fixture: String,
    ticket: TicketKey,
    depth: Depth,
    history: Option<Window>,
    answer: Got<Ticket>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfHistory {
    op: String,
    actor: Actor,
    fixture: String,
    ticket: TicketKey,
    window: Window,
    only: Option<Vec<HappenedKind>>,
    answer: Got<Took<TicketEvent>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfParts {
    op: String,
    actor: Actor,
    fixture: String,
    ticket: TicketKey,
    answer: Got<Whole<Part>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfList {
    op: String,
    actor: Actor,
    fixture: String,
    filter: Filter,
    bound: Bound,
    answer: Got<Whole<TicketDigest>>,
}

#[test]
fn a_ticket_answers_as_each_sample_says() {
    for s in samples::<OfTicket>("own/tickets-ticket.json") {
        assert_eq!(s.op, "Tickets::ticket");
        assert!(matches!(s.actor, Actor::Ours(_)), "{}", s.fixture);
        let got = adapter().ticket(&s.ticket, s.depth, s.history);
        assert_eq!(got, s.answer, "{:?} {:?}: {}", s.ticket, s.depth, s.fixture);
    }
}

#[test]
fn a_history_of_any_kind_answers_as_each_sample_says() {
    for s in samples::<OfHistory>("own/tickets-history-kinds.json") {
        assert_eq!(s.op, "Tickets::history");
        assert!(matches!(s.actor, Actor::Ours(_)), "{}", s.fixture);
        let mut gh = adapter();
        let got = Tickets::history(&mut gh, &s.ticket, s.window, s.only.as_deref());
        assert_eq!(
            got, s.answer,
            "{:?} {:?}: {}",
            s.ticket, s.window, s.fixture
        );
    }
}

#[test]
fn the_marks_history_answers_the_same_through_the_port() {
    // The marks alone stay the label events' read, as their samples say.
    for s in samples::<OfHistory>("tickets-history.json") {
        let mut gh = adapter();
        let got = Tickets::history(&mut gh, &s.ticket, s.window, s.only.as_deref());
        assert_eq!(
            got, s.answer,
            "{:?} {:?}: {}",
            s.ticket, s.window, s.fixture
        );
    }
}

#[test]
fn the_parts_answer_as_each_sample_says() {
    for s in samples::<OfParts>("own/tickets-parts.json") {
        assert_eq!(s.op, "Tickets::parts");
        assert!(matches!(s.actor, Actor::Ours(_)), "{}", s.fixture);
        assert_eq!(
            adapter().parts(&s.ticket),
            s.answer,
            "{:?}: {}",
            s.ticket,
            s.fixture
        );
    }
}

#[test]
fn a_list_answers_as_each_sample_says() {
    for s in samples::<OfList>("own/tickets-list.json") {
        assert_eq!(s.op, "Tickets::list");
        assert!(matches!(s.actor, Actor::Ours(_)), "{}", s.fixture);
        let got = adapter_of(FIVE).0.list(&s.filter, s.bound);
        assert_eq!(got, s.answer, "{:?}: {}", s.filter, s.fixture);
    }
}

#[test]
fn an_unknown_history_is_every_events_unknown_ones() {
    // Ticket 7's unknown events: an assignee whose account is gone and a
    // target that is gone, as every kind's history reads them.
    let whole = Window::Whole(ALL_MAX);
    let unknown = Some(&[HappenedKind::Unknown][..]);
    let only = adapter().history(&key(7), whole, unknown).unwrap();
    let all = adapter().history(&key(7), whole, None).unwrap();
    let cut: Vec<TicketEvent> = all
        .items
        .into_iter()
        .filter(|e| e.what.kind() == HappenedKind::Unknown)
        .collect();
    assert_eq!(cut.len(), 2);
    assert_eq!(only.items, cut);
}

#[test]
fn one_account_has_one_login_in_every_read() {
    // REST spells an app `x[bot]`, GraphQL `x`; the ids are the same.
    // The recorded world has no bot yet (the reviewer App's bot is
    // pending), so this checks the one account it does have, by id.
    let mut seen: std::collections::HashMap<String, String> = Default::default();
    let mut hold = |a: &tehas_ports::Account, read: &str| {
        let id = a.id.as_ref().unwrap().as_str().to_string();
        let login = a.login.as_str().to_string();
        let was = seen.entry(id.clone()).or_insert(login.clone());
        assert_eq!(*was, login, "account {id} in {read}");
    };
    // The marks-filtered history read has no live recording yet: the
    // whole read gives the same events, all of them marks.
    for e in adapter()
        .history(&key(30), Window::Whole(ALL_MAX), None)
        .unwrap()
        .items
    {
        e.by.iter().for_each(|a| hold(a, "the history"));
    }
    for (_, d) in adapter().several(&[key(27), key(28), key(30)]) {
        d.unwrap().author.iter().for_each(|a| hold(a, "several"));
    }
    let t = adapter().ticket(&key(27), Depth::All, None).unwrap();
    t.assignees
        .iter()
        .for_each(|a| hold(a, "the ticket's assignees"));
    for d in adapter()
        .list(&Filter::default(), bound(50))
        .unwrap()
        .items()
    {
        d.author.iter().for_each(|a| hold(a, "the list"));
    }
    assert_eq!(seen.get("198965").map(String::as_str), Some("janit"));
}

fn ok(law: laws::Law) {
    assert_eq!(law, Ok(()));
}

#[test]
fn the_history_keeps_its_laws() {
    // The ticket's own history and the history read agree, oldest first.
    ok(laws::history::oldest_first(&mut adapter(), &key(20)));
    // 103 events: a page and three more, read from either end.
    let mut gh = adapter();
    let mut read = |w| gh.history(&key(25), w, None);
    ok(laws::lists::last_n_is_never_cut(&mut read, 103));
    ok(laws::lists::more_is_exact(&mut read, 103));
    let mut gh = adapter();
    let mut read = |w| gh.ticket(&key(25), Depth::All, Some(w)).map(|t| t.history);
    ok(laws::lists::more_is_exact(&mut read, 103));
}

#[test]
fn a_list_past_its_bound_is_unread() {
    let all = Filter::default();
    ok(laws::lists::past_the_bound_is_unread(
        |b| adapter().list(&all, b),
        30,
    ));
    let open = Filter {
        open: Some(true),
        ..Filter::default()
    };
    ok(laws::lists::past_the_bound_is_unread(
        |b| adapter_of(BUSY).0.list(&open, b),
        102,
    ));
}

#[test]
fn taking_off_a_mark_that_is_not_on_is_done() {
    ok(laws::tickets::removing_an_absent_mark_is_done(
        &mut adapter(),
        &key(20),
        &Mark::Act(Act::Pause),
    ));
}

#[test]
fn a_history_is_paged_to_its_end_or_one_past_its_bound() {
    let whole = |b: Bound| {
        let (mut gh, asked) = adapter_of(PROJECT);
        let got = gh.history(&key(25), Window::Whole(b), None);
        (got.map(|t| (t.items.len(), t.more)), asked.get())
    };
    assert_eq!(whole(bound(103)), (Ok((103, false)), 2));
    assert_eq!(whole(bound(102)), (Err(Outcome::Unread(Unread::Cut)), 2));
    // At the page's own size: the page after it is what says there is more.
    assert_eq!(whole(bound(100)), (Err(Outcome::Unread(Unread::Cut)), 2));
    assert_eq!(whole(bound(99)), (Err(Outcome::Unread(Unread::Cut)), 1));

    let newest = |n: u32| {
        let (mut gh, asked) = adapter_of(PROJECT);
        let got = gh.history(&key(25), last(n), None).unwrap();
        (got.items.len(), got.more, asked.get())
    };
    // The newest page holds them, and says so alone.
    assert_eq!(newest(3), (3, true, 1));
    assert_eq!(newest(99), (99, true, 1));
    // A page full of them does not say whether one more is older.
    assert_eq!(newest(100), (100, true, 2));
    assert_eq!(newest(103), (103, false, 2));
    assert_eq!(newest(500), (103, false, 2));
}

#[test]
fn a_ticket_costs_the_issues_read_and_one_question_a_page() {
    let read = |depth, history| {
        let (mut gh, asked) = adapter_of(PROJECT);
        let t = gh.ticket(&key(25), depth, history).unwrap();
        (t.history.items.len(), t.history.more, asked.get())
    };
    assert_eq!(read(Depth::Cut { notes: 0 }, None), (0, true, 2));
    assert_eq!(read(Depth::All, None), (103, false, 3));
    let two = Depth::Last {
        notes: NonZeroU32::new(2).unwrap(),
    };
    assert_eq!(read(two, None), (2, true, 2));
    // The window given beside the depth is the one read.
    assert_eq!(read(Depth::All, Some(last(1))), (1, true, 2));
}

#[test]
fn a_name_no_mark_can_have_is_kept_once_to_report() {
    let mut gh = adapter_of(FIVE).0;
    gh.ticket(&key(20), Depth::All, None).unwrap();
    gh.list(&Filter::default(), bound(50)).unwrap();
    assert_eq!(gh.take_left_out(), ["not a label?"]);
    assert!(gh.take_left_out().is_empty());
}

#[test]
fn a_list_of_more_than_a_page_is_whole_and_oldest_first() {
    let open = Filter {
        open: Some(true),
        ..Filter::default()
    };
    let (mut gh, asked) = adapter_of(BUSY);
    let all = gh.list(&open, bound(102)).unwrap();
    assert_eq!(asked.get(), 2);
    let keys: Vec<TicketKey> = all.items().iter().map(|d| d.key.clone()).collect();
    assert_eq!(keys, (100..202).map(key).collect::<Vec<_>>());
    // One under: the second page is what shows it.
    let (mut gh, asked) = adapter_of(BUSY);
    assert_eq!(
        gh.list(&open, bound(101)),
        Err(Outcome::Unread(Unread::Cut))
    );
    assert_eq!(asked.get(), 2);
    // Under the first page: no second page is asked.
    let (mut gh, asked) = adapter_of(BUSY);
    assert_eq!(gh.list(&open, bound(99)), Err(Outcome::Unread(Unread::Cut)));
    assert_eq!(asked.get(), 1);
}

type Asked = Arc<Mutex<Vec<String>>>;

/// Answers each call from the list in turn; a call past it fails.
struct Stub {
    answers: Vec<Result<String, String>>,
    asked: Asked,
}

impl GhRunner for Stub {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        let mut asked = self.asked.lock().unwrap();
        asked.push(args.join(" "));
        self.answers
            .get(asked.len() - 1)
            .cloned()
            .unwrap_or_else(|| Err("no fixture".to_string()))
    }
}

fn stub(answers: Vec<Result<String, &str>>) -> (GitHub, Asked) {
    let asked = Asked::default();
    let stub = Stub {
        answers: answers
            .into_iter()
            .map(|a| a.map_err(str::to_string))
            .collect(),
        asked: Arc::clone(&asked),
    };
    let gh = GitHub::new(PROJECT, Box::new(stub)).on_clock(|| 1_767_225_600);
    (gh, asked)
}

/// One issue's answer to a question, `inner` its fields.
fn issue(inner: &str) -> Result<String, &'static str> {
    Ok(format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,"issue":{{"number":7,{inner}}}}}}}}}"#
    ))
}

fn labeled(kind: &str, at: &str) -> String {
    format!(
        r#"{{"__typename":"{kind}","createdAt":"{at}","actor":{{"__typename":"User","login":"alice","databaseId":101}},"label":{{"name":"bug"}}}}"#
    )
}

fn events(info: &str, nodes: &[String]) -> Result<String, &'static str> {
    issue(&format!(
        r#""milestone":null,"events":{{"pageInfo":{{{info}}},"nodes":[{}]}}"#,
        nodes.join(",")
    ))
}

const INCONSISTENT: Outcome = Outcome::Unread(Unread::Inconsistent);
const MALFORMED: Outcome = Outcome::Unread(Unread::Malformed);
const SERVER: Outcome = Outcome::Unavailable {
    why: Passing::Server,
    sent: Sent::Maybe,
};

fn whole_history(answers: Vec<Result<String, &str>>) -> (Got<usize>, usize) {
    let (mut gh, asked) = stub(answers);
    let got = gh.history(&key(7), Window::Whole(ALL_MAX), None);
    let calls = asked.lock().unwrap().len();
    (got.map(|t| t.items.len()), calls)
}

#[test]
fn pages_that_disagree_are_inconsistent_and_never_a_part_as_the_whole() {
    let one = [labeled("LabeledEvent", "2026-01-01T00:00:00Z")];
    let more = r#""hasNextPage":true,"endCursor":"A""#;
    let end = r#""hasNextPage":false,"endCursor":"B""#;
    // The pages follow their cursors to the end.
    let (mut gh, asked) = stub(vec![events(more, &one), events(end, &one)]);
    assert_eq!(
        gh.history(&key(7), Window::Whole(ALL_MAX), None)
            .map(|t| t.items.len()),
        Ok(2)
    );
    let asked = asked.lock().unwrap();
    assert!(asked[0].starts_with(
        "api graphql -F owner=acme -F name=widget -F number=7 -f types[]=LABELED_EVENT -f types[]=UNLABELED_EVENT"
    ));
    assert_eq!(asked[0].matches(" -f types[]=").count(), 14, "{}", asked[0]);
    assert!(asked[0].contains(" -f query=query IssueEvents("));
    assert!(!asked[0].contains("cursor="));
    assert!(asked[1].ends_with(" -f cursor=A"), "{}", asked[1]);
    // A cursor handed back twice.
    assert_eq!(
        whole_history(vec![
            events(more, &one),
            events(more, &one),
            events(end, &one)
        ]),
        (Err(INCONSISTENT), 2)
    );
    // More, with no cursor to read it from.
    assert_eq!(
        whole_history(vec![events(r#""hasNextPage":true,"endCursor":null"#, &one)]),
        (Err(INCONSISTENT), 1)
    );
    // A page that does not say whether there is more.
    assert_eq!(
        whole_history(vec![events(r#""endCursor":"A""#, &one)]),
        (Err(INCONSISTENT), 1)
    );
    assert_eq!(
        whole_history(vec![issue(r#""milestone":null,"events":{"nodes":[]}"#)]),
        (Err(INCONSISTENT), 1)
    );
    // A second page that fails fails the read: no first page as the whole.
    assert_eq!(
        whole_history(vec![events(more, &one), Err("HTTP 502")]),
        (Err(SERVER), 2)
    );
    assert_eq!(
        whole_history(vec![
            events(more, &one),
            Ok("{\"data\":{\"repo".to_string())
        ]),
        (Err(MALFORMED), 2)
    );
}

#[test]
fn an_answer_that_is_no_history_is_malformed() {
    let end = r#""hasNextPage":false,"endCursor":null"#;
    for answer in [
        Ok("not json".to_string()),
        Ok(String::new()),
        Ok(r#"{"data":{"repository":null}}"#.to_string()),
        Ok(r#"{"data":{"repository":{"databaseId":7001,"issue":null}}}"#.to_string()),
        issue(r#""milestone":null"#),
        issue(r#""milestone":null,"events":{"pageInfo":{},"nodes":{}}"#),
        // A stamp that is no time, and one that is no text.
        events(end, &[labeled("LabeledEvent", "yesterday")]),
        events(end, &[labeled("LabeledEvent", "2026-01-01T00:00:00Z").replace("\"2026-01-01T00:00:00Z\"", "17")]),
        // A label event with no label, a title change with no titles.
        events(end, &[r#"{"__typename":"LabeledEvent","createdAt":null,"actor":null}"#.to_string()]),
        events(end, &[r#"{"__typename":"RenamedTitleEvent","createdAt":null,"actor":null}"#.to_string()]),
        // A close that does not say what closed it, not even nothing.
        events(end, &[r#"{"__typename":"ClosedEvent","createdAt":null,"actor":null,"stateReason":"COMPLETED"}"#.to_string()]),
        // A close by a change with no number, and by a commit that is none.
        events(end, &[r#"{"__typename":"ClosedEvent","closer":{"__typename":"PullRequest","repository":{"databaseId":7001,"nameWithOwner":"acme/widget"},"merged":true}}"#.to_string()]),
        events(end, &[r#"{"__typename":"ClosedEvent","closer":{"__typename":"Commit","oid":"zz"}}"#.to_string()]),
        // A change of another project with no link to name it by.
        events(end, &[r#"{"__typename":"ClosedEvent","closer":{"__typename":"PullRequest","number":4,"merged":true,"repository":{"databaseId":7101,"nameWithOwner":"octo/tools"}}}"#.to_string()]),
    ] {
        let shown = format!("{answer:?}");
        assert_eq!(whole_history(vec![answer]), (Err(MALFORMED), 1), "{shown}");
    }
}

#[test]
fn an_event_is_read_in_the_ports_words() {
    let end = r#""hasNextPage":false,"endCursor":null"#;
    let nodes = [
        // No stamp and no actor: a fact, read as the oldest.
        r#"{"__typename":"ReopenedEvent","createdAt":null,"actor":null}"#.to_string(),
        r#"{"__typename":"ClosedEvent","createdAt":"2026-01-01T00:00:03Z","actor":{"__typename":"User","login":"Alice","databaseId":101},"stateReason":"NOT_PLANNED","closer":null}"#.to_string(),
        r#"{"__typename":"ClosedEvent","createdAt":"2026-01-01T00:00:04Z","actor":null,"stateReason":"COMPLETED","closer":{"__typename":"Commit","oid":"0123456789abcdef0123456789abcdef01234567"}}"#.to_string(),
        r#"{"__typename":"ClosedEvent","createdAt":"2026-01-01T00:00:05Z","actor":null,"stateReason":"COMPLETED","closer":{"__typename":"PullRequest","number":4,"merged":false,"repository":{"databaseId":7001,"nameWithOwner":"Acme/Widget"}}}"#.to_string(),
        r#"{"__typename":"ClosedEvent","createdAt":"2026-01-01T00:00:06Z","actor":null,"stateReason":"DUPLICATE","closer":{"__typename":"PullRequest","number":4,"merged":true,"url":"https://github.com/octo/tools/pull/4","repository":{"databaseId":7101,"nameWithOwner":"octo/tools"}}}"#.to_string(),
        r#"{"__typename":"IssueTypeRemovedEvent","createdAt":"2026-01-01T00:00:07Z","actor":null}"#.to_string(),
        r#"{"__typename":"UnassignedEvent","createdAt":"2026-01-01T00:00:08Z","actor":null,"assignee":null}"#.to_string(),
        r#"{"__typename":"BlockedByRemovedEvent","createdAt":"2026-01-01T00:00:09Z","actor":null,"blockingIssue":{"number":3,"repository":{"databaseId":7101,"nameWithOwner":"octo/tools"}}}"#.to_string(),
    ];
    let (mut gh, _) = stub(vec![events(end, &nodes)]);
    let got = gh.history(&key(7), Window::Whole(ALL_MAX), None).unwrap();
    let shown: Vec<String> = got
        .items
        .iter()
        .map(|e| serde_json::to_string(&e.what).unwrap())
        .collect();
    assert_eq!(
        shown,
        [
            r#"{"type":"Reopened"}"#,
            r#"{"type":"Closed","value":{"reason":"NotPlanned","closer":{"Account":{"realm":"CodeHost","login":"alice","id":"101","kind":"Person"}}}}"#,
            r#"{"type":"Closed","value":{"reason":"Done","closer":{"Commit":"0123456789abcdef0123456789abcdef01234567"}}}"#,
            r#"{"type":"Closed","value":{"reason":"Done","closer":{"Change":{"no":4,"merged":false}}}}"#,
            // A duplicate's original is not asked, and a change of another
            // project is named as GitHub names it there, with its link.
            r#"{"type":"Closed","value":{"reason":"NotPlanned","closer":{"ChangeElsewhere":{"project":"octo/tools","item":"4","link":"https://github.com/octo/tools/pull/4"}}}}"#,
            r#"{"type":"Kind","value":null}"#,
            // An account that is gone cannot be named.
            r#"{"type":"Unknown"}"#,
            r#"{"type":"BlockerRemoved","value":{"Elsewhere":{"project":"octo/tools","item":"3"}}}"#,
        ]
    );
    assert_eq!(got.items[0].at, None);
    assert_eq!(got.items[0].by, None);
    assert_eq!(
        got.items[2].what,
        tehas_ports::Happened::Closed {
            reason: tehas_ports::CloseReason::Done,
            closer: Some(Closer::Commit(
                CommitId::new("0123456789abcdef0123456789abcdef01234567").unwrap()
            )),
        }
    );
    assert!(matches!(
        &got.items[3].what,
        tehas_ports::Happened::Closed { closer: Some(Closer::Change { no, merged: false }), .. }
            if *no == ChangeNo::new(4).unwrap()
    ));
}

#[test]
fn the_newest_n_are_read_back_until_no_event_of_their_second_can_be_older() {
    let back =
        |more: bool, cursor: &str| format!(r#""hasPreviousPage":{more},"startCursor":"{cursor}""#);
    let t0 = "2026-01-01T00:00:00Z";
    let t1 = "2026-01-01T00:00:01Z";
    // In one second the site lists the removal before the addition; the
    // addition sorts first, so the newest one is the removal.
    let newest = [labeled("UnlabeledEvent", t1), labeled("LabeledEvent", t1)];
    let older = [labeled("LabeledEvent", t0)];
    let (mut gh, asked) = stub(vec![
        events(&back(true, "B"), &newest),
        events(&back(false, "A"), &older),
    ]);
    let got = gh.history(&key(7), last(1), None).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert!(asked.lock().unwrap()[1].ends_with(" -f cursor=B"));
    assert!(got.more);
    assert!(matches!(
        got.items[..],
        [TicketEvent {
            what: tehas_ports::Happened::Unmarked(_),
            ..
        }]
    ));
    // Two seconds on the newest page: it is sure alone.
    let apart = [labeled("LabeledEvent", t0), labeled("UnlabeledEvent", t1)];
    let (mut gh, asked) = stub(vec![events(&back(true, "B"), &apart)]);
    let got = gh.history(&key(7), last(1), None).unwrap();
    assert_eq!(
        (got.items.len(), got.more, asked.lock().unwrap().len()),
        (1, true, 1)
    );
}

#[test]
fn a_question_gh_gives_no_reason_for_is_settled_by_the_issues_read() {
    let whole = Window::Whole(ALL_MAX);
    // Not there: the repository's own read answers beside the settling
    // 404, so a visible repository makes it the issue's own (#4083).
    let (mut gh, asked) = stub(vec![
        Err(": gh exited 1"),
        Err(": HTTP 404"),
        Ok(r#"{"id":7001,"name":"widget","private":false}"#.to_string()),
    ]);
    assert_eq!(gh.history(&key(7), whole, None), Err(Outcome::NotFound));
    assert_eq!(asked.lock().unwrap()[1], "api repos/acme/widget/issues/7");
    // A change's number.
    let pull = r#"{"number":7,"pull_request":{"url":"x"}}"#.to_string();
    let (mut gh, _) = stub(vec![Err(": gh exited 1"), Ok(pull)]);
    assert_eq!(gh.parts(&key(7)), Err(Outcome::NotFound));
    // There: the question's own failure stands.
    let (mut gh, _) = stub(vec![
        Err(": gh exited 1"),
        Ok(r#"{"number":7}"#.to_string()),
    ]);
    assert_eq!(gh.history(&key(7), whole, None), Err(SERVER));
    // The settling read fails too: the question's failure stands.
    let (mut gh, _) = stub(vec![Err(": gh exited 1"), Err(": HTTP 502")]);
    assert_eq!(gh.parts(&key(7)), Err(SERVER));
    // A failure with a reason is its outcome, with no second call.
    for (why, want) in [
        (": HTTP 403", Outcome::Forbidden),
        (": HTTP 401", Outcome::SignedOut),
        (
            ": secondary rate limit",
            Outcome::Spent {
                pool: Pool::Calls,
                until: tehas_ports::At::new(1_767_225_660),
            },
        ),
        (
            "gh ran out of its 30s bound",
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe,
            },
        ),
        (
            ": connection refused",
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        ),
    ] {
        let (mut gh, asked) = stub(vec![Err(why)]);
        assert_eq!(gh.history(&key(7), whole, None), Err(want.clone()), "{why}");
        assert_eq!(asked.lock().unwrap().len(), 1, "{why}");
        let (mut gh, _) = stub(vec![Err(why)]);
        assert_eq!(gh.parts(&key(7)), Err(want.clone()), "{why}");
        // `list` is a read the poll's queue asks: its bare 403 is the bad
        // minute the queue read retries once, not a refusal.
        let list_want = if why == ": HTTP 403" {
            SERVER
        } else {
            want.clone()
        };
        let (mut gh, _) = stub(vec![Err(why)]);
        assert_eq!(
            gh.list(&Filter::default(), bound(5)),
            Err(list_want),
            "{why}"
        );
    }
    // A key that is no number names no ticket here: no call.
    let (mut gh, asked) = stub(vec![]);
    let named = TicketKey::Key(tehas_ports::KeyText::new("PROJ-1").unwrap());
    assert_eq!(gh.parts(&named), Err(Outcome::Refused(Refusal::Invalid)));
    assert_eq!(
        gh.ticket(&named, Depth::All, None).map(|_| ()),
        Err(Outcome::Refused(Refusal::Invalid))
    );
    assert!(asked.lock().unwrap().is_empty());
}

/// The queue's reads answer a 403 by what it says: the bare one and the
/// ones carrying limit headers are the bad minute the poll's queue read
/// asks once more, and the one naming its permission is a refusal the
/// poll never asks again. `list` stands for the queue's reads; the rule
/// is the one of `outcome_queue_read` in the crate.
#[test]
fn a_403_that_says_retry_after_is_a_bad_minute_of_the_timeout() {
    let (mut gh, asked) = stub(vec![Err(": HTTP 403: slow down, retry-after: 3")]);
    assert_eq!(
        gh.list(&Filter::default(), bound(5)),
        Err(Outcome::Unavailable {
            why: Passing::Timeout,
            sent: Sent::Maybe,
        })
    );
    assert_eq!(
        asked.lock().unwrap().len(),
        1,
        "asked once, the poll retries"
    );
}

#[test]
fn a_403_that_says_the_budget_is_empty_is_a_bad_minute_of_the_site() {
    let (mut gh, asked) = stub(vec![Err(": HTTP 403: x-ratelimit-remaining: 0")]);
    assert_eq!(
        gh.list(&Filter::default(), bound(5)),
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        })
    );
    assert_eq!(
        asked.lock().unwrap().len(),
        1,
        "asked once, the poll retries"
    );
}

#[test]
fn a_403_that_names_its_permission_is_a_refusal_the_queue_never_asks_again() {
    let (mut gh, asked) = stub(vec![Err(": HTTP 403: Forbidden")]);
    assert_eq!(
        gh.list(&Filter::default(), bound(5)),
        Err(Outcome::Forbidden)
    );
    assert_eq!(asked.lock().unwrap().len(), 1, "asked once, no retry owed");
}

#[test]
fn a_kind_github_keeps_no_event_of_asks_no_question_and_settles_the_issue() {
    let priority = Some(&[HappenedKind::Priority][..]);
    let whole = Window::Whole(ALL_MAX);
    // There: nothing happened of that kind, from the issue's read alone.
    let (mut gh, asked) = stub(vec![Ok(REST.to_string())]);
    assert_eq!(gh.history(&key(7), whole, priority), Ok(Took::default()));
    assert_eq!(*asked.lock().unwrap(), ["api repos/acme/widget/issues/7"]);
    let (mut gh, _) = stub(vec![Ok(REST.to_string())]);
    assert_eq!(gh.history(&key(7), last(3), priority), Ok(Took::default()));
    // Not there, a change's number, a failure, an answer that is no issue.
    let pull = r#"{"number":7,"pull_request":{"url":"x"}}"#.to_string();
    for (answer, want) in [
        (Ok(pull), Outcome::NotFound),
        (Err(": HTTP 403"), Outcome::Forbidden),
        (Err("HTTP 502"), SERVER),
        (Ok(r#"{"number":7}"#.to_string()), MALFORMED),
    ] {
        let shown = format!("{answer:?}");
        let (mut gh, asked) = stub(vec![answer]);
        assert_eq!(gh.history(&key(7), whole, priority), Err(want), "{shown}");
        assert_eq!(asked.lock().unwrap().len(), 1, "{shown}");
    }
    // A 404 is a refused read until the repository itself is read: with
    // a visible repository it stays the issue's own; a token that cannot
    // see the repository is refused, not absent (#4083).
    let (mut gh, asked) = stub(vec![
        Err(": HTTP 404"),
        Ok(r#"{"id":7001,"name":"widget","private":false}"#.to_string()),
    ]);
    assert_eq!(gh.history(&key(7), whole, priority), Err(Outcome::NotFound));
    assert_eq!(asked.lock().unwrap().len(), 2);
    let (mut gh, asked) = stub(vec![Err(": HTTP 404"), Err(": HTTP 404")]);
    assert_eq!(
        gh.history(&key(7), whole, priority),
        Err(Outcome::Forbidden)
    );
    assert_eq!(asked.lock().unwrap().len(), 2);
}

fn sub(n: u64) -> String {
    format!(
        r#"{{"number":{n},"state":"OPEN","repository":{{"databaseId":7001,"nameWithOwner":"acme/widget"}}}}"#
    )
}

fn subs(total: u64, info: &str, nodes: &[String]) -> Result<String, &'static str> {
    issue(&format!(
        r#""subIssues":{{"totalCount":{total},"pageInfo":{{{info}}},"nodes":[{}]}}"#,
        nodes.join(",")
    ))
}

#[test]
fn the_parts_are_paged_whole_and_counted() {
    let more = r#""hasNextPage":true,"endCursor":"P""#;
    let end = r#""hasNextPage":false,"endCursor":"Q""#;
    let (mut gh, asked) = stub(vec![
        subs(3, more, &[sub(1), sub(2)]),
        subs(3, end, &[sub(3)]),
    ]);
    let got = gh.parts(&key(7)).unwrap();
    assert_eq!(got.items().len(), 3);
    assert!(asked.lock().unwrap()[1].ends_with(" -f cursor=P"));
    // A count that does not add up, a part with no number, an empty entry,
    // a part that does not say whether it is open.
    let parts = |answers| stub(answers).0.parts(&key(7)).map(|w| w.items().len());
    assert_eq!(parts(vec![subs(4, end, &[sub(1)])]), Err(INCONSISTENT));
    let nameless =
        r#"{"state":"OPEN","repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}"#
            .to_string();
    assert_eq!(parts(vec![subs(1, end, &[nameless])]), Err(INCONSISTENT));
    assert_eq!(
        parts(vec![subs(1, end, &["null".to_string()])]),
        Err(INCONSISTENT)
    );
    assert_eq!(
        parts(vec![subs(1, end, &[sub(1).replace("OPEN", "DRAFT")])]),
        Err(MALFORMED)
    );
    assert_eq!(parts(vec![issue(r#""title":"x""#)]), Err(MALFORMED));
    assert_eq!(
        parts(vec![subs(3, more, &[sub(1)]), Err("HTTP 502")]),
        Err(SERVER)
    );
}

const REST: &str = r#"{"number":7,"title":"T","state":"closed","state_reason":"completed","labels":[],
"user":{"login":"alice","id":101,"type":"User"},"assignees":[],"body":null,
"created_at":"2026-01-02T03:04:05Z","updated_at":"2026-01-03T00:00:00Z","closed_at":"2026-01-03T00:00:00Z",
"html_url":"https://github.com/acme/widget/issues/7"}"#;

/// The built-in site answers the standing on its own read: the digest fill
/// takes the word the REST answer brings beside its author, the same words
/// the change digest road reads, and an answer that brings no word leaves
/// the standing absent.
#[test]
fn the_rest_read_answers_the_standing_beside_its_author() {
    for (word, want) in [
        (Some("OWNER"), Some(Relation::Owner)),
        (Some("MEMBER"), Some(Relation::Member)),
        (Some("COLLABORATOR"), Some(Relation::Collaborator)),
        (Some("CONTRIBUTOR"), Some(Relation::Outside)),
        (Some("FIRST_TIME_CONTRIBUTOR"), Some(Relation::Outside)),
        (Some("NONE"), Some(Relation::Outside)),
        (Some("SOMETHING_NEW"), Some(Relation::Unknown)),
        (None, None),
    ] {
        let answer = match word {
            Some(w) => REST.replacen(
                "\"user\"",
                &format!("\"author_association\":\"{w}\",\"user\""),
                1,
            ),
            None => REST.to_string(),
        };
        let (mut gh, _) = stub(vec![
            Ok(answer),
            Ok(
                r#"{"data":{"repository":{"databaseId":7001,"s0":{"number":7,"parent":null}}}}"#
                    .to_string(),
            ),
        ]);
        let (_, got) = gh.several(&[key(7)]).remove(0);
        let d = got.unwrap_or_else(|e| panic!("{word:?}: {e:?}"));
        assert_eq!(d.author_relation, want, "{word:?}");
    }
}

fn beside(closes: &str, blocked: &str, mentions: &str) -> Result<String, &'static str> {
    issue(&format!(
        r#""closes":{{"nodes":[{closes}]}},"blockedBy":{blocked},"subIssues":{{"totalCount":0,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[]}},"mentions":{mentions},"parent":null"#
    ))
}

const NO_BLOCKERS: &str = r#"{"totalCount":0,"nodes":[]}"#;
const NO_MENTIONS: &str = r#"{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}"#;

fn cut_ticket(answers: Vec<Result<String, &str>>) -> (Got<Ticket>, usize) {
    let (mut gh, asked) = stub(answers);
    let got = gh.ticket(&key(7), Depth::Cut { notes: 0 }, None);
    let calls = asked.lock().unwrap().len();
    (got, calls)
}

#[test]
fn what_stands_beside_a_ticket_is_whole_or_the_ticket_is_unread() {
    // Closed by hand: the account of its newest close.
    let by_hand = r#"{"__typename":"ClosedEvent","createdAt":"2026-01-03T00:00:00Z","actor":{"__typename":"User","login":"Bob","databaseId":102},"stateReason":"COMPLETED","closer":null}"#;
    let (got, calls) = cut_ticket(vec![
        Ok(REST.to_string()),
        beside(by_hand, NO_BLOCKERS, NO_MENTIONS),
    ]);
    let t = got.unwrap();
    assert_eq!(calls, 2);
    assert!(matches!(&t.closer, Some(Closer::Account(a)) if a.login.as_str() == "bob"));
    assert_eq!((t.text.as_str(), t.markers.len()), ("", 0));
    // More blockers than the answer holds.
    let cut = r#"{"totalCount":2,"nodes":[{"number":1,"state":"OPEN","repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}]}"#;
    assert_eq!(
        cut_ticket(vec![Ok(REST.to_string()), beside("", cut, NO_MENTIONS)]).0,
        Err(Outcome::Unread(Unread::Cut))
    );
    // The changes that name it run to a second page, which is asked.
    let pull = |n: u64| {
        format!(
            r#"{{"__typename":"CrossReferencedEvent","source":{{"__typename":"PullRequest","number":{n},"repository":{{"databaseId":7001,"nameWithOwner":"acme/widget"}}}}}}"#
        )
    };
    let page = |more: bool, cursor: &str, n: u64| {
        format!(
            r#"{{"pageInfo":{{"hasNextPage":{more},"endCursor":"{cursor}"}},"nodes":[{}]}}"#,
            pull(n)
        )
    };
    let (mut gh, asked) = stub(vec![
        Ok(REST.to_string()),
        beside("", NO_BLOCKERS, &page(true, "M", 31)),
        issue(&format!(r#""mentions":{}"#, page(false, "N", 32))),
    ]);
    let t = gh.ticket(&key(7), Depth::Cut { notes: 0 }, None).unwrap();
    assert_eq!(t.mentioned_by.len(), 2);
    assert!(asked.lock().unwrap()[2].ends_with(" -f cursor=M"));
    // That page failing fails the ticket.
    assert_eq!(
        cut_ticket(vec![
            Ok(REST.to_string()),
            beside("", NO_BLOCKERS, &page(true, "M", 31)),
            Err("HTTP 502"),
        ])
        .0,
        Err(SERVER)
    );
    // The question failing with no reason, after the issue was read, is the
    // site's failure: the issue is there.
    assert_eq!(
        cut_ticket(vec![Ok(REST.to_string()), Err(": gh exited 1")]),
        (Err(SERVER), 2)
    );
    // A part of the answer that is not there.
    assert_eq!(
        cut_ticket(vec![
            Ok(REST.to_string()),
            issue(r#""closes":{"nodes":[]}"#)
        ])
        .0,
        Err(MALFORMED)
    );
    // An issue's read without its text, its assignees or its close.
    for field in [
        r#""body":null,"#,
        r#""assignees":[],"#,
        r#""closed_at":"2026-01-03T00:00:00Z","#,
    ] {
        assert!(REST.contains(field), "{field}");
        assert_eq!(
            cut_ticket(vec![
                Ok(REST.replace(field, "")),
                beside("", NO_BLOCKERS, NO_MENTIONS)
            ])
            .0,
            Err(MALFORMED),
            "{field}"
        );
    }
    // A close time that is no time.
    let odd = REST.replace(
        r#""closed_at":"2026-01-03T00:00:00Z""#,
        r#""closed_at":"soon""#,
    );
    assert_eq!(
        cut_ticket(vec![Ok(odd), beside("", NO_BLOCKERS, NO_MENTIONS)]).0,
        Err(MALFORMED)
    );
}

/// What a ticket read makes of each body: none, or one that is not text,
/// is malformed, a null is the empty text, and a text is read and kept
/// whole. The answers are made by hand: this tests our reader, not what
/// GitHub sends.
#[test]
fn a_ticket_read_of_each_kind_of_body() {
    let read = |body: Option<&str>| {
        let rest = with_body(REST, "", body);
        let answers = vec![Ok(rest), beside("", NO_BLOCKERS, NO_MENTIONS)];
        cut_ticket(answers).0
    };
    let marked = marked();
    let json = serde_json::to_string(&marked).unwrap();
    let refused = [read(None), read(Some("7"))].map(|t| t.err());
    assert_eq!(refused, [Some(MALFORMED), Some(MALFORMED)]);
    let [null, text] = [read(Some("null")).unwrap(), read(Some(&json)).unwrap()];
    let shown = tehas_github::markers::read(&marked, key(7).same_item()).text;
    assert!(shown.chars().count() > 200 && !shown.contains("<!--"));
    let cut: String = shown.chars().take(200).collect();
    assert_eq!([&null.text, &text.text], ["", &cut]);
    assert_eq!(
        [null.markers, text.markers],
        [vec![], vec![tehas_ports::Marker::HoldCleared]]
    );
    assert_eq!([null.raw, text.raw], [Some(String::new()), Some(marked)]);
}

fn node(n: u64, labels: &str, total: u64) -> String {
    format!(
        r#"{{"number":{n},"title":"T{n}","body":"","state":"OPEN","stateReason":null,"url":"https://github.com/acme/widget/issues/{n}","createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","author":null,"issueType":null,"milestone":null,"labels":{{"totalCount":{total},"nodes":[{labels}]}},"parent":null}}"#
    )
}

fn page(info: &str, nodes: &[String]) -> Result<String, &'static str> {
    Ok(format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,"issues":{{"pageInfo":{{{info}}},"nodes":[{}]}}}}}}}}"#,
        nodes.join(",")
    ))
}

#[test]
fn a_list_asks_githubs_filter_and_holds_every_ticket_to_the_callers() {
    let end = r#""hasNextPage":false,"endCursor":null"#;
    let more = r#""hasNextPage":true,"endCursor":"L""#;
    let bug = r#"{"name":"bug"}"#;
    let filter = Filter {
        open: Some(true),
        carrying: vec![
            Mark::Project(MarkName::new("bug").unwrap()),
            Mark::Act(Act::Pause),
        ],
        carrying_any: vec![],
        kind: None,
        target: Some(TargetId::new("3")),
        blocker: None,
        part: None,
        mention: None,
    };
    // GitHub's filter narrows; a ticket it hands back that the caller's
    // filter does not take is left out.
    let (mut gh, asked) = stub(vec![page(end, &[node(1, bug, 1)])]);
    assert_eq!(gh.list(&filter, bound(5)).map(|w| w.items().len()), Ok(0));
    let asked = asked.lock().unwrap();
    // The filter is the document's variables, never its text: the one
    // fixed list question asks it.
    assert!(
        asked[0].starts_with(
            "api graphql -F owner=acme -F name=widget -f states[]=OPEN -f labels[]=bug -f labels[]=tehas:pause -f milestone=3 -f query=query IssueList("
        ),
        "{}",
        asked[0]
    );
    assert!(asked[0]
        .contains("filterBy: {states: $states, labels: $labels, milestoneNumber: $milestone})"));
    assert!(asked[0].contains("orderBy: {field: CREATED_AT, direction: ASC}"));
    let (mut gh, asked) = stub(vec![page(end, &[])]);
    assert_eq!(
        gh.list(&Filter::default(), bound(5))
            .map(|w| w.items().len()),
        Ok(0)
    );
    // No filter gives no variable of it: the same document asks it.
    let all = asked.lock().unwrap()[0].clone();
    assert!(
        all.starts_with("api graphql -F owner=acme -F name=widget -f query=query IssueList("),
        "{all}"
    );
    assert!(
        !all.contains("states[]=") && !all.contains("labels[]=") && !all.contains("milestone=")
    );

    let list = |answers| {
        stub(answers)
            .0
            .list(&Filter::default(), bound(5))
            .map(|w| w.items().len())
    };
    // The pages follow their cursors; a ticket handed back twice, a cursor
    // twice, an entry with no number or none at all.
    assert_eq!(
        list(vec![
            page(more, &[node(1, "", 0)]),
            page(end, &[node(2, "", 0)])
        ]),
        Ok(2)
    );
    assert_eq!(
        list(vec![
            page(more, &[node(1, "", 0)]),
            page(end, &[node(1, "", 0)])
        ]),
        Err(INCONSISTENT)
    );
    assert_eq!(
        list(vec![
            page(more, &[node(1, "", 0)]),
            page(more, &[node(2, "", 0)])
        ]),
        Err(INCONSISTENT)
    );
    assert_eq!(
        list(vec![page(
            end,
            &[node(1, "", 0).replace(r#""number":1,"#, "")]
        )]),
        Err(INCONSISTENT)
    );
    assert_eq!(
        list(vec![page(end, &["null".to_string()])]),
        Err(INCONSISTENT)
    );
    assert_eq!(
        list(vec![page(r#""endCursor":null"#, &[])]),
        Err(INCONSISTENT)
    );
    // A ticket with more labels than its page of them holds.
    assert_eq!(
        list(vec![page(end, &[node(1, bug, 101)])]),
        Err(Outcome::Unread(Unread::Cut))
    );
    // A second page that fails, an answer that is no list.
    assert_eq!(
        list(vec![page(more, &[node(1, "", 0)]), Err("HTTP 502")]),
        Err(SERVER)
    );
    assert_eq!(list(vec![Ok("[]".to_string())]), Err(MALFORMED));
    assert_eq!(
        list(vec![Ok(r#"{"data":{"repository":null}}"#.to_string())]),
        Err(MALFORMED)
    );
    assert_eq!(
        list(vec![page(end, &[node(1, "", 0).replace("OPEN", "DRAFT")])]),
        Err(MALFORMED)
    );
}

#[test]
fn a_filter_githubs_list_cannot_take_is_refused_before_any_request() {
    let invalid = Err(Outcome::Refused(Refusal::Invalid));
    for filter in [
        Filter {
            carrying: vec![Mark::Unknown],
            ..Filter::default()
        },
        Filter {
            target: Some(TargetId::new("v2")),
            ..Filter::default()
        },
        Filter {
            target: Some(TargetId::new("")),
            ..Filter::default()
        },
    ] {
        let (mut gh, asked) = stub(vec![]);
        assert_eq!(
            gh.list(&filter, bound(5)).map(|_| ()),
            invalid,
            "{filter:?}"
        );
        assert!(asked.lock().unwrap().is_empty());
    }
}

#[test]
fn a_changes_number_is_no_ticket_to_any_read() {
    // GitHub answers a pull request at an issue's path: it is no ticket.
    let mut gh = adapter();
    assert_eq!(gh.several(&[key(29)]), [(key(29), Err(Outcome::NotFound))]);
    assert_eq!(
        gh.ticket(&key(29), Depth::Cut { notes: 0 }, None)
            .map(|_| ()),
        Err(Outcome::NotFound)
    );
    assert_eq!(gh.parts(&key(29)), Err(Outcome::NotFound));
}

#[test]
fn a_ticket_and_a_list_name_the_ticket_each_is_a_part_of() {
    let here = r#"{"number":3,"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}"#;
    let there = r#"{"number":5,"repository":{"databaseId":7100,"nameWithOwner":"other/lib"}}"#;
    let with =
        |parent: &str| node(1, "", 0).replace(r#""parent":null"#, &format!(r#""parent":{parent}"#));
    let end = r#""hasNextPage":false,"endCursor":null"#;
    let nodes = [
        with(here),
        node(2, "", 0),
        with(there).replace(r#""number":1,"title":"T1""#, r#""number":4,"title":"T4""#),
    ];
    let (mut gh, _) = stub(vec![page(end, &nodes)]);
    let parents: Vec<_> = gh
        .list(&Filter::default(), bound(5))
        .unwrap()
        .into_items()
        .into_iter()
        .map(|d| d.parent)
        .collect();
    assert_eq!(
        parents,
        [
            Some(tehas_ports::Ref::Here(key(3))),
            None,
            Some(tehas_ports::Ref::Elsewhere {
                project: tehas_ports::ProjectName::new("other/lib"),
                item: tehas_ports::ItemName::new("5"),
            }),
        ]
    );
    // A list node that leaves the parent out does not say there is none.
    let bare = node(2, "", 0).replace(r#","parent":null"#, "");
    let (mut gh, _) = stub(vec![page(end, &[bare])]);
    assert_eq!(
        gh.list(&Filter::default(), bound(5)).map(|_| ()),
        Err(Outcome::Unread(Unread::Malformed))
    );

    // The ticket asks it in the question it makes beside the REST read.
    let with_parent = |parent: &str| {
        issue(&format!(
            r#""closes":{{"nodes":[]}},"blockedBy":{NO_BLOCKERS},"subIssues":{{"totalCount":0,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[]}},"mentions":{NO_MENTIONS},"parent":{parent}"#
        ))
    };
    let (got, calls) = cut_ticket(vec![Ok(REST.to_string()), with_parent(here)]);
    assert_eq!(calls, 2);
    assert_eq!(
        got.unwrap().digest.parent,
        Some(tehas_ports::Ref::Here(key(3)))
    );
    let left_out = issue(&format!(
        r#""closes":{{"nodes":[]}},"blockedBy":{NO_BLOCKERS},"subIssues":{{"totalCount":0,"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[]}},"mentions":{NO_MENTIONS}"#
    ));
    let (got, _) = cut_ticket(vec![Ok(REST.to_string()), left_out]);
    assert_eq!(got.map(|_| ()), Err(Outcome::Unread(Unread::Malformed)));
}

/// One page of the search the recent read asks: `nodes` its hits.
fn search_page(info: &str, nodes: &[String]) -> Result<String, &'static str> {
    Ok(format!(
        r#"{{"data":{{"search":{{"pageInfo":{{{info}}},"nodes":[{}]}}}}}}"#,
        nodes.join(",")
    ))
}

/// A hit of that page: issue `n` open with `labels`, last changed at
/// `updated`.
fn hit(n: u64, labels: &str, updated: &str) -> String {
    format!(
        r#"{{"__typename":"Issue","number":{n},"title":"T{n}","body":"","state":"OPEN","stateReason":null,"url":"https://github.com/acme/widget/issues/{n}","createdAt":"2026-01-01T00:00:00Z","updatedAt":"{updated}","author":null,"issueType":null,"milestone":null,"labels":{{"totalCount":{},"nodes":[{labels}]}},"parent":null}}"#,
        labels.matches(r#""name""#).count()
    )
}

fn first(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

#[test]
fn the_recent_read_asks_the_search_and_holds_every_hit_to_the_callers_filter() {
    let end = r#""hasNextPage":false"#;
    let awaiting = r#"{"name":"tehas:awaiting-merge"}"#;
    let paused = r#"{"name":"tehas:pause"}"#;
    let filter = Filter {
        open: Some(true),
        carrying_any: vec![Mark::Act(Act::Pause), Mark::State(State::AwaitingMerge)],
        ..Filter::default()
    };
    let (mut gh, asked) = stub(vec![search_page(
        end,
        &[
            hit(2, awaiting, "2026-01-02T00:00:00Z"),
            hit(1, paused, "2026-01-01T00:00:00Z"),
            hit(3, r#"{"name":"bug"}"#, "2026-01-03T00:00:00Z"),
        ],
    )]);
    let got = gh.recent(&filter, first(20)).unwrap();
    let numbers: Vec<u64> = got
        .items
        .iter()
        .map(|d| match &d.key {
            TicketKey::Number(n) => n.get(),
            TicketKey::Key(_) => 0,
        })
        .collect();
    // The site's order stands, a hit the caller's filter does not take is
    // left out, and nothing waits past this page.
    assert_eq!(numbers, [2, 1]);
    assert!(!got.more);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 1);
    assert!(
        asked[0].contains(
            r#"q=repo:acme/widget is:issue is:open label:"tehas:pause","tehas:awaiting-merge" sort:updated-desc"#
        ),
        "{}",
        asked[0]
    );
    assert!(
        asked[0].contains(" -F first=20 -f query=query SearchIssues("),
        "{}",
        asked[0]
    );
    assert!(
        asked[0].contains("search(type: ISSUE, query: $q, first: $first)"),
        "{}",
        asked[0]
    );
    // A page GitHub says has more hits leaves the `more` flag set.
    let (mut gh, _) = stub(vec![search_page(
        r#""hasNextPage":true"#,
        &[hit(1, awaiting, "2026-01-01T00:00:00Z")],
    )]);
    assert_eq!(gh.recent(&filter, first(20)).map(|t| t.more), Ok(true));
    // A hit that is no issue, an answer that is no page, a call that fails.
    let recent = |answers| stub(answers).0.recent(&filter, first(20)).map(|_| ());
    assert_eq!(
        recent(vec![search_page(end, &["null".to_string()])]),
        Err(INCONSISTENT)
    );
    assert_eq!(recent(vec![Ok("[]".to_string())]), Err(MALFORMED));
    assert_eq!(
        recent(vec![Err("HTTP 502: Bad Gateway")]),
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        })
    );
}

#[test]
fn the_count_is_the_searchs_own_figure() {
    let filter = Filter {
        open: Some(false),
        carrying: vec![Mark::State(State::Shipped)],
        ..Filter::default()
    };
    let (mut gh, asked) = stub(vec![Ok(
        r#"{"data":{"search":{"issueCount":4000}}}"#.to_string()
    )]);
    assert_eq!(gh.count(&filter), Ok(4000));
    let asked = asked.lock().unwrap();
    assert!(
        asked[0].contains(r#"q=repo:acme/widget is:issue is:closed label:"tehas:shipped" "#),
        "{}",
        asked[0]
    );
    // The figure alone is asked, so no sort rides along.
    assert!(
        asked[0].contains("search(type: ISSUE, query: $q, first: 0) { issueCount }"),
        "{}",
        asked[0]
    );
    assert!(!asked[0].contains("sort:updated-desc"));
    drop(asked);
    // A figure the answer does not hold, and a call that fails.
    assert_eq!(
        stub(vec![Ok(r#"{"data":{"search":{}}}"#.to_string())])
            .0
            .count(&filter),
        Err(MALFORMED)
    );
    assert_eq!(
        stub(vec![Err("HTTP 502: Bad Gateway")]).0.count(&filter),
        Err(Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        })
    );
    // A kind or a target is no search word: refused before any request.
    for filter in [
        Filter {
            kind: Some(tehas_ports::Kind::named("Bug")),
            ..Filter::default()
        },
        Filter {
            target: Some(TargetId::new("3")),
            ..Filter::default()
        },
    ] {
        let (mut gh, asked) = stub(vec![]);
        assert_eq!(
            gh.count(&filter),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert_eq!(
            gh.recent(&filter, first(5)),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert!(asked.lock().unwrap().is_empty());
    }
}

#[test]
fn a_filter_that_names_a_shape_is_refused() {
    // The three shapes of the list: a blocker, a part and a mention name
    // no site word this port can ask, so a filter that names one is
    // refused before any request, never answered by tickets the filter
    // does not narrow. The words are the stored form of the filter, so
    // the refusal holds for a copy that spells the selector the same way.
    let hold = r#""open":null,"carrying":[],"carrying_any":[],"kind":null,"target":null"#;
    for selector in ["blocker", "part", "mention"] {
        let words = format!(r#"{{{hold},"{selector}":{{"Number":7}}}}"#);
        let filter: Filter = serde_json::from_str(&words).unwrap();
        let (mut gh, asked) = stub(vec![]);
        assert_eq!(
            gh.list(&filter, bound(5)),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert_eq!(
            gh.recent(&filter, first(5)),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert_eq!(
            gh.count(&filter),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert_eq!(
            gh.closed_since(&filter, tehas_ports::At::new(0), bound(5)),
            Err(Outcome::Refused(Refusal::Unsupported)),
            "{filter:?}"
        );
        assert!(asked.lock().unwrap().is_empty(), "{filter:?}");
    }
}

// A 404 from a token that cannot see the repository is a refused read,
// not an answer: it must not read as absent until a read of the
// repository itself says the token can see it (#4083).

/// The one call that asks whether the token sees the repository.
const REPO: &str = "api repos/acme/widget";

#[test]
fn a_blind_token_cannot_make_a_ticket_absent_to_several() {
    // The issue read says 404 and the repository read says 404 too:
    // the token cannot see the repository, so no answer was had.
    let (mut gh, asked) = stub(vec![Err(": HTTP 404"), Err(": HTTP 404")]);
    assert_eq!(gh.several(&[key(7)]), [(key(7), Err(Outcome::Forbidden))]);
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0], "api repos/acme/widget/issues/7");
    assert_eq!(asked[1], REPO);
}

#[test]
fn a_blind_token_cannot_make_a_history_absent_when_it_settles() {
    let whole = Window::Whole(ALL_MAX);
    let (mut gh, asked) = stub(vec![
        Err(": gh exited 1"),
        Err(": HTTP 404"),
        Err(": HTTP 404"),
    ]);
    assert_eq!(gh.history(&key(7), whole, None), Err(Outcome::Forbidden));
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[2], REPO);
}

#[test]
fn a_blind_token_cannot_make_mark_events_absent() {
    let kinds = [HappenedKind::Marked, HappenedKind::Unmarked];
    let (mut gh, asked) = stub(vec![Err(": HTTP 404"), Err(": HTTP 404")]);
    assert_eq!(
        gh.history(&key(7), Window::Whole(ALL_MAX), Some(&kinds)),
        Err(Outcome::Forbidden)
    );
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[1], REPO);
}

#[test]
fn an_absent_ticket_in_a_visible_repository_is_still_absent() {
    // The repository read answers: the token sees it, so the 404 of
    // the issue is its own.
    let visible = Ok(r#"{"id":7001,"name":"widget","private":false}"#.to_string());
    let (mut gh, asked) = stub(vec![Err(": HTTP 404"), visible]);
    assert_eq!(gh.several(&[key(7)]), [(key(7), Err(Outcome::NotFound))]);
    assert_eq!(asked.lock().unwrap().len(), 2);
    let (mut gh, _) = stub(vec![
        Err(": gh exited 1"),
        Err(": HTTP 404"),
        Ok(r#"{"id":7001,"name":"widget","private":false}"#.to_string()),
    ]);
    assert_eq!(
        gh.history(&key(7), Window::Whole(ALL_MAX), None),
        Err(Outcome::NotFound)
    );
}

#[test]
fn a_repository_read_that_fails_passes_its_own_failure_through() {
    let (mut gh, _) = stub(vec![Err(": HTTP 404"), Err(": HTTP 502")]);
    assert_eq!(gh.several(&[key(7)]), [(key(7), Err(SERVER))]);
}

#[test]
fn a_blind_token_cannot_make_a_ticket_absent_to_the_ticket_read() {
    // The depth read's first call is the issue's own REST read: its 404
    // asks the repository before it may answer an absence. The token
    // cannot see the repository, so the read is refused, not an answer
    // that the issue is gone (#4083).
    let (mut gh, asked) = stub(vec![Err(": HTTP 404"), Err(": HTTP 404")]);
    assert_eq!(
        gh.ticket(&key(7), Depth::Cut { notes: 0 }, None),
        Err(Outcome::Forbidden)
    );
    let asked = asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert_eq!(asked[0], "api repos/acme/widget/issues/7");
    assert_eq!(asked[1], REPO);
}

#[test]
fn two_absent_tickets_ask_the_repository_once() {
    let (mut gh, asked) = stub(vec![
        Err(": HTTP 404"),
        Err(": HTTP 404"),
        Err(": HTTP 404"),
    ]);
    assert_eq!(
        gh.several(&[key(7), key(8)]),
        [
            (key(7), Err(Outcome::Forbidden)),
            (key(8), Err(Outcome::Forbidden))
        ]
    );
    let asked = asked.lock().unwrap();
    // The probe sits beside the first settling 404, and the kept verdict
    // answers the second ticket: no second repository call.
    assert_eq!(asked.len(), 3);
    assert_eq!(asked[0], "api repos/acme/widget/issues/7");
    assert_eq!(asked[1], REPO);
    assert_eq!(asked[2], "api repos/acme/widget/issues/8");
}

#[test]
fn a_pull_request_number_is_no_ticket_without_a_repository_read() {
    // digest_of answers a pull request NotFound itself: the question
    // had an answer, so no repository probe is asked.
    let pull = r#"{"number":7,"pull_request":{"url":"x"}}"#.to_string();
    let (mut gh, asked) = stub(vec![Err(": gh exited 1"), Ok(pull)]);
    assert_eq!(gh.parts(&key(7)), Err(Outcome::NotFound));
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// GitHub's search as the site answers it, for the paged reads: `open`
/// issues, 1 to `open`, each carrying `tehas:running`, a page of what the
/// question's `first` asks from the cursor `c<n>` on. Like GitHub it
/// refuses the whole question when `first` asks more than a hundred: gh
/// exits 1 and prints the answer, which holds only the error. With a
/// `shift`, a page from a cursor starts that many hits early, as when an
/// issue updated between two pages moves up past the boundary.
struct Search {
    open: u64,
    shift: u64,
    asked: Asked,
}

/// The answer GitHub gives a search whose `first` is above a hundred, as
/// gh prints it: an HTTP 200 whose `errors` alone say why.
const EXCESSIVE: &str = r#"{"errors":[{"type":"EXCESSIVE_PAGINATION","path":["search"],"locations":[{"line":1,"column":60}],"message":"Requesting 200 records on the `search` connection exceeds the `first` limit of 100 records."}]}"#;

/// The hits one search request asks: its `-F first=` or the `first:` its
/// search names in its text.
fn page_size(request: &str) -> u64 {
    let digits = |s: &str| -> u64 {
        s.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap()
    };
    if let Some((_, n)) = request.split_once("-F first=") {
        return digits(n);
    }
    let (_, rest) = request
        .split_once("search(type: ISSUE, query: $q, first: ")
        .expect("a search");
    digits(rest)
}

impl GhRunner for Search {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.run_answer(args).map_err(|f| f.why)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, tehas_core::forge::Failed> {
        let request = args.join(" ");
        self.asked.lock().unwrap().push(request.clone());
        let size = page_size(&request);
        if size > 100 {
            return Err(tehas_core::forge::Failed {
                why: ": gh exited 1".to_string(),
                answer: Some(EXCESSIVE.to_string()),
            });
        }
        let from = args
            .iter()
            .find_map(|a| a.strip_prefix("cursor=c"))
            .map_or(0, |n| n.parse::<u64>().unwrap().saturating_sub(self.shift));
        let to = (from + size).min(self.open);
        let running = r#"{"name":"tehas:running"}"#;
        let nodes: Vec<String> = (from + 1..=to)
            .map(|n| hit(n, running, "2026-01-02T00:00:00Z"))
            .collect();
        let info = format!(r#""hasNextPage":{},"endCursor":"c{to}""#, to < self.open);
        search_page(&info, &nodes).map_err(|_| unreachable!())
    }
}

fn search_site(open: u64) -> (GitHub, Asked) {
    shifting_search_site(open, 0)
}

fn shifting_search_site(open: u64, shift: u64) -> (GitHub, Asked) {
    let asked = Asked::default();
    let site = Search {
        open,
        shift,
        asked: Arc::clone(&asked),
    };
    let gh = GitHub::new(PROJECT, Box::new(site)).on_clock(|| 1_767_225_600);
    (gh, asked)
}

fn running_open() -> Filter {
    Filter {
        open: Some(true),
        carrying_any: vec![Mark::State(State::Running)],
        ..Filter::default()
    }
}

fn numbers_of(items: &[TicketDigest]) -> Vec<u64> {
    items
        .iter()
        .map(|d| match &d.key {
            TicketKey::Number(n) => n.get(),
            TicketKey::Key(_) => 0,
        })
        .collect()
}

/// The queue's read, a marked list bounded at 200 (the console's
/// `QUEUE_MOST`): GitHub gives a hundred a page, so 150 open issues come
/// whole in two pages, the second from the first's cursor, and more than
/// the bound is cut as before. A recent read of more than a page is paged
/// the same way.
#[test]
fn a_marked_list_of_more_than_a_page_follows_its_cursor_whole() {
    let (mut gh, asked) = search_site(150);
    let all = gh.list(&running_open(), bound(200)).unwrap();
    assert_eq!(numbers_of(all.items()), (1..=150).collect::<Vec<_>>());
    {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 2, "{asked:?}");
        assert!(!asked[0].contains("cursor="), "{}", asked[0]);
        assert!(asked[1].contains("-f cursor=c100"), "{}", asked[1]);
    }

    let (mut gh, asked) = search_site(201);
    assert_eq!(
        gh.list(&running_open(), bound(200)),
        Err(Outcome::Unread(Unread::Cut))
    );
    assert_eq!(asked.lock().unwrap().len(), 3);

    let (mut gh, asked) = search_site(250);
    let took = gh.recent(&running_open(), first(150)).unwrap();
    assert_eq!(numbers_of(&took.items), (1..=150).collect::<Vec<_>>());
    assert!(took.more);
    assert_eq!(asked.lock().unwrap().len(), 2);
    let (mut gh, _) = search_site(150);
    let took = gh.recent(&running_open(), first(150)).unwrap();
    assert_eq!(took.items.len(), 150);
    assert!(!took.more);
}

/// A search whose hits shift by one between pages repeats the boundary
/// hit on page two: a recent read of more than a page gives no ticket
/// twice, but `Unread(Inconsistent)`, as the marked list does.
#[test]
fn a_recent_read_whose_hits_shift_between_pages_gives_no_ticket_twice() {
    let inconsistent = || Some(Outcome::Unread(Unread::Inconsistent));
    let (mut gh, _) = shifting_search_site(250, 1);
    assert_eq!(gh.list(&running_open(), bound(200)).err(), inconsistent());
    let (mut gh, asked) = shifting_search_site(250, 1);
    assert_eq!(gh.recent(&running_open(), first(150)).err(), inconsistent());
    assert_eq!(asked.lock().unwrap().len(), 2);
}

/// A recent read past the page cap (a first page and a hundred more) is
/// the newest hits read, with `more`: never `Unread(Cut)`, as the port
/// says.
#[test]
fn a_recent_read_past_the_page_cap_is_its_newest_part() {
    let (mut gh, asked) = search_site(20_000);
    let took = gh.recent(&running_open(), first(15_000)).unwrap();
    assert_eq!(took.items.len(), 10_100);
    assert!(took.more);
    assert_eq!(asked.lock().unwrap().len(), 101);
}

/// No request of the search reads asks GitHub for more than a hundred
/// hits a page, whatever the bound or the count the caller gives.
#[test]
fn no_search_request_asks_more_than_a_hundred_a_page() {
    let (mut gh, asked) = search_site(250);
    let _ = gh.list(&running_open(), bound(200));
    let _ = gh.list(&running_open(), bound(1000));
    let _ = gh.recent(&running_open(), first(20));
    let _ = gh.recent(&running_open(), first(200));
    let _ = gh.recent(&running_open(), first(1000));
    let asked = asked.lock().unwrap();
    assert!(asked.len() >= 5, "{asked:?}");
    for request in asked.iter() {
        assert!(page_size(request) <= 100, "{request}");
    }
}

/// A gh that answers every call with GitHub's EXCESSIVE_PAGINATION
/// answer: as gh gives it, exiting 1 with the answer printed, or as a
/// runner that hands on the HTTP 200 as an answer.
struct Refuses {
    exits: bool,
}

impl GhRunner for Refuses {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.run_answer(args).map_err(|f| f.why)
    }

    fn run_answer(&mut self, _: &[&str]) -> Result<String, tehas_core::forge::Failed> {
        match self.exits {
            true => Err(tehas_core::forge::Failed {
                why: ": gh exited 1".to_string(),
                answer: Some(EXCESSIVE.to_string()),
            }),
            false => Ok(EXCESSIVE.to_string()),
        }
    }
}

/// A read GitHub refused as EXCESSIVE_PAGINATION is a refusal, never a
/// site that did not answer, and the adapter keeps the line that names
/// the type for the caller to show.
#[test]
fn a_read_github_refuses_is_a_refusal_naming_its_type() {
    for exits in [true, false] {
        let gh = || GitHub::new(PROJECT, Box::new(Refuses { exits })).on_clock(|| 1_767_225_600);
        let mut list = gh();
        let got = list.list(&running_open(), bound(200));
        assert_eq!(got, Err(Outcome::Refused(Refusal::Invalid)), "{exits}");
        assert!(!got.unwrap_err().sites_fault());
        let lines = list.take_lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("GitHub refused the read"),
            "{}",
            lines[0]
        );
        assert!(lines[0].contains("EXCESSIVE_PAGINATION"), "{}", lines[0]);
        let mut all = gh();
        assert_eq!(
            all.list(&Filter::default(), bound(200)),
            Err(Outcome::Refused(Refusal::Invalid))
        );
        assert_eq!(all.take_lines(), lines);
        let mut count = gh();
        assert_eq!(
            count.count(&running_open()),
            Err(Outcome::Refused(Refusal::Invalid))
        );
        assert_eq!(count.take_lines(), lines);
        let mut closed = gh();
        assert_eq!(
            closed.closed_since(&Filter::default(), tehas_ports::At::new(0), bound(200)),
            Err(Outcome::Refused(Refusal::Invalid))
        );
        assert_eq!(closed.take_lines(), lines);
    }
}
