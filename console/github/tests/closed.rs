//! `Tickets::closed_since` and `Tickets::several_with_closers` as the
//! adapter answers them, replayed from hand-made recordings under
//! `tests/recorded/closed/` and `tests/recorded/closers/`.

mod replay;

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use tehas_core::forge::GhRunner;
use tehas_github::GitHub;
use tehas_ports::{
    laws, At, Bound, ChangeNo, ChangeState, CloseReason, ClosedTicket, Closer, CommitId, Filter,
    Got, ItemName, KeyText, Mark, Outcome, Passing, ProjectName, Refusal, Sent, State, TicketKey,
    TicketState, Tickets, Unread, WebLink,
};

const MALFORMED: Outcome = Outcome::Unread(Unread::Malformed);
const INCONSISTENT: Outcome = Outcome::Unread(Unread::Inconsistent);
const CUT: Outcome = Outcome::Unread(Unread::Cut);
const SERVER: Outcome = Outcome::Unavailable {
    why: Passing::Server,
    sent: Sent::Maybe,
};

fn adapter() -> GitHub {
    replay::adapter_of(replay::PROJECT).0
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

fn at(iso: &str) -> At {
    At::new(tehas_core::time::from_iso(iso).unwrap())
}

fn bound(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn numbers(keys: &[TicketKey]) -> Vec<u64> {
    keys.iter()
        .map(|k| match k {
            TicketKey::Number(n) => n.get(),
            TicketKey::Key(_) => 0,
        })
        .collect()
}

#[test]
fn several_carries_each_closer_as_the_ticket_does() {
    // 27 is closed by a merged change of this project, 28 and 30 are open.
    let mut gh = adapter();
    let keys = [key(27), key(28), key(30)];
    assert_eq!(
        laws::tickets::several_carries_each_closer(&mut gh, &keys),
        Ok(())
    );
    let got = gh.several_with_closers(&keys);
    let closer = got[0].1.as_ref().unwrap().closer.clone();
    assert_eq!(
        closer,
        Some(Closer::Change {
            no: ChangeNo::new(32).unwrap(),
            merged: true
        })
    );
    assert_eq!(got[1].1.as_ref().unwrap().closer, None);
}

#[test]
fn several_with_closers_is_one_question_in_the_order_asked() {
    let (mut gh, asked) = replay::adapter_of(replay::PROJECT);
    let keys = [key(25), key(20), key(25), key(21)];
    let got = gh.several_with_closers(&keys);
    assert_eq!(asked.get(), 1);
    let order: Vec<TicketKey> = got.iter().map(|(k, _)| k.clone()).collect();
    assert_eq!(order, keys);
    assert_eq!(got[0].1, got[2].1);
    assert_eq!(
        numbers(&[got[1].1.as_ref().unwrap().digest.key.clone()]),
        [20]
    );
}

#[test]
fn a_number_that_is_no_issue_is_not_found_and_the_rest_are_read() {
    // 3 names a pull request: GitHub answers null and NOT_FOUND at its
    // alias, gh exits 1 and the answer beside it is read.
    let mut gh = adapter();
    let got = gh.several_with_closers(&[key(3), key(20)]);
    assert_eq!(got[0].1, Err(Outcome::NotFound));
    let twenty = got[1].1.as_ref().unwrap();
    assert_eq!(twenty.digest.state, TicketState::Closed(CloseReason::Done));
    assert!(twenty.closer.is_some());
}

#[test]
fn an_error_of_the_question_leaves_no_ticket_sure() {
    let mut gh = adapter();
    let got = gh.several_with_closers(&[key(4), key(20)]);
    assert_eq!(got[0].1, Err(INCONSISTENT));
    assert_eq!(got[1].1, Err(INCONSISTENT));
}

#[test]
fn a_failed_question_is_its_outcome_for_every_ticket() {
    let mut gh = adapter();
    let got = gh.several_with_closers(&[key(5), key(20)]);
    assert_eq!(got[0].1, Err(SERVER));
    assert_eq!(got[1].1, Err(SERVER));
}

#[test]
fn an_answer_of_another_number_does_not_add_up() {
    let mut gh = adapter();
    assert_eq!(gh.several_with_closers(&[key(6)])[0].1, Err(INCONSISTENT));
}

#[test]
fn a_closed_issue_with_no_close_read_is_malformed() {
    let mut gh = adapter();
    assert_eq!(gh.several_with_closers(&[key(8)])[0].1, Err(MALFORMED));
}

#[test]
fn a_key_that_is_no_number_is_refused_without_a_question() {
    let (mut gh, asked) = replay::adapter_of(replay::PROJECT);
    let k = TicketKey::Key(KeyText::new("ABC-1").unwrap());
    let got = gh.several_with_closers(&[k]);
    assert_eq!(got[0].1, Err(Outcome::Refused(Refusal::Invalid)));
    assert_eq!(asked.get(), 0);
}

#[test]
fn closed_since_holds_each_ticket_closed_since_in_list_order() {
    let (mut gh, asked) = replay::adapter_of(replay::PROJECT);
    let got = gh
        .closed_since(&Filter::default(), at("2026-02-02T00:00:00Z"), bound(10))
        .unwrap()
        .into_items();
    assert_eq!(asked.get(), 2);
    let keys: Vec<TicketKey> = got.iter().map(|c| c.digest.key.clone()).collect();
    // Oldest filed first, ties by number; 42 closed before the time asked.
    assert_eq!(numbers(&keys), [44, 40, 43, 47]);

    let hand = &got[0];
    assert_eq!(hand.closed, at("2026-02-02T00:00:00Z"));
    assert_eq!(
        hand.digest.state,
        TicketState::Closed(CloseReason::NotPlanned)
    );
    assert!(matches!(hand.closer, Some(Closer::Account(_))));
    assert_eq!(hand.part_count, 2);
    assert!(hand.merged.is_empty(), "an open change is no merge");

    let merged = &got[1];
    assert_eq!(
        merged.closer,
        Some(Closer::Change {
            no: ChangeNo::new(41).unwrap(),
            merged: true
        })
    );
    // The merged change of another project has no number here.
    let nos: Vec<u64> = merged.merged.iter().map(|c| c.no.get()).collect();
    assert_eq!(nos, [41]);
    assert!(matches!(merged.merged[0].state, ChangeState::Merged { .. }));
    let size = merged.merged[0].size.as_ref().unwrap();
    assert_eq!((size.files, size.added, size.deleted), (2, 12, 3));

    let commit = &got[2];
    assert_eq!(
        commit.closer,
        Some(Closer::Commit(
            CommitId::new(format!("c0ffee{}", "0".repeat(34))).unwrap()
        ))
    );
    let nos: Vec<u64> = commit.merged.iter().map(|c| c.no.get()).collect();
    assert_eq!(nos, [46], "the change GitHub lists beside a commit's close");

    // A merged change of another project closed 47: it is named there with
    // its link, and is no merged change here.
    let elsewhere = &got[3];
    assert_eq!(
        elsewhere.closer,
        Some(Closer::change_elsewhere(
            ProjectName::new("other/tools"),
            ItemName::new("7"),
            WebLink::new("https://github.com/other/tools/pull/7").unwrap()
        ))
    );
    assert!(elsewhere.merged.is_empty());
}

#[test]
fn closed_since_past_its_bound_is_cut() {
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-02-02T00:00:00Z"), bound(2)),
        Err(CUT)
    );
}

#[test]
fn closed_since_with_more_closing_changes_than_one_read_names_is_cut() {
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-03-01T00:00:00Z"), bound(10)),
        Err(CUT)
    );
}

#[test]
fn closed_since_reads_no_missing_count_as_none() {
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-03-02T00:00:00Z"), bound(10)),
        Err(INCONSISTENT)
    );
}

#[test]
fn closed_since_with_a_closed_issue_of_no_close_time_is_malformed() {
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-03-03T00:00:00Z"), bound(10)),
        Err(MALFORMED)
    );
}

#[test]
fn closed_since_that_github_refused_is_its_outcome() {
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-03-04T00:00:00Z"), bound(10)),
        Err(SERVER)
    );
}

#[test]
fn closed_since_with_errors_beside_its_data_is_no_answer() {
    // GraphQL answers 200 with errors beside a data that may be partial:
    // the tickets it does hold are no whole answer, so none is read.
    let mut gh = adapter();
    assert_eq!(
        gh.closed_since(&Filter::default(), at("2026-03-05T00:00:00Z"), bound(10)),
        Err(INCONSISTENT)
    );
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
    let gh = GitHub::new(replay::PROJECT, Box::new(stub)).on_clock(|| 1_767_225_600);
    (gh, asked)
}

/// A closed issue of a search page: `n` filed at `created`, closed at
/// `closed`, carrying exactly these of tehas's labels.
fn closed_node(n: u64, labels: &[&str], created: &str, closed: &str) -> String {
    let marks: Vec<String> = labels
        .iter()
        .map(|l| format!(r#"{{"name":"{l}"}}"#))
        .collect();
    format!(
        r#"{{"number":{n},"title":"t{n}","body":"b","state":"CLOSED","stateReason":"COMPLETED","url":"https://github.com/acme/widget/issues/{n}","createdAt":"{created}","updatedAt":"{closed}","author":null,"issueType":null,"milestone":null,"labels":{{"totalCount":{},"nodes":[{}]}},"parent":null,"closedAt":"{closed}","closes":{{"nodes":[]}},"subIssues":{{"totalCount":0}},"closedByPullRequestsReferences":{{"totalCount":0,"nodes":[]}}}}"#,
        labels.len(),
        marks.join(",")
    )
}

/// One page of the marked search read: `info` the page says of the next
/// one, `nodes` its issues. Its figure of hits is what it holds.
fn search_page(info: &str, nodes: &[String]) -> Result<String, &'static str> {
    search_page_count(info, nodes, nodes.len() as u64)
}

/// One page of the marked search read whose figure of hits is `count`,
/// whatever number of `nodes` it holds.
fn search_page_count(
    info: &str,
    nodes: &[String],
    count: u64,
) -> Result<String, &'static str> {
    Ok(format!(
        r#"{{"data":{{"search":{{"issueCount":{count},"pageInfo":{{{info}}},"nodes":[{}]}}}}}}"#,
        nodes.join(",")
    ))
}

const LAST: &str = r#""hasNextPage":false,"endCursor":null"#;
const MORE: &str = r#""hasNextPage":true,"endCursor":"CUR1""#;

fn watched(filter_marks: &[Mark]) -> Filter {
    Filter {
        open: Some(false),
        carrying_any: filter_marks.to_vec(),
        ..Default::default()
    }
}

fn running() -> Vec<Mark> {
    vec![Mark::State(State::Running)]
}

fn closed_of(gh: &mut GitHub, marks: &[Mark], since: &str, n: u32) -> Got<Vec<ClosedTicket>> {
    gh.closed_since(&watched(marks), at(since), bound(n))
        .map(|w| w.into_items())
}

#[test]
fn marked_closed_since_of_one_page_is_one_call_that_asks_the_marks_by_word() {
    let page1 = search_page(
        LAST,
        &[
            closed_node(
                9,
                &["tehas:running"],
                "2026-02-02T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
            closed_node(
                7,
                &["tehas:running"],
                "2026-02-01T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
        ],
    );
    let (mut gh, asked) = stub(vec![page1]);
    let got = closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 1);
    // Oldest filed first, ties by number, whatever order the page held.
    assert_eq!(numbers(&keys_of(&got)), [7, 9]);
    let line = asked.lock().unwrap()[0].clone();
    assert!(line.starts_with("api graphql -f q="), "{line}");
    assert!(
        line.contains(
            r#"q=repo:acme/widget is:issue is:closed label:"tehas:running" closed:>=2026-02-01T00:00:00Z sort:created-asc"#
        ),
        "{line}"
    );
    assert!(
        line.contains("search(type: ISSUE, query: $q, first: 100, after: $cursor)"),
        "{line}"
    );
    assert!(line.contains("closedAt"), "{line}");
}

fn keys_of(got: &[ClosedTicket]) -> Vec<TicketKey> {
    got.iter().map(|c| c.digest.key.clone()).collect()
}

#[test]
fn marked_closed_since_asks_the_next_page_from_the_cursor_it_held() {
    let page1 = search_page(
        MORE,
        &[closed_node(
            7,
            &["tehas:running"],
            "2026-02-01T00:00:00Z",
            "2026-02-03T00:00:00Z",
        )],
    );
    let page2 = search_page(
        LAST,
        &[closed_node(
            9,
            &["tehas:running"],
            "2026-02-02T00:00:00Z",
            "2026-02-04T00:00:00Z",
        )],
    );
    let (mut gh, asked) = stub(vec![page1, page2]);
    let got = closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 2);
    assert_eq!(numbers(&keys_of(&got)), [7, 9]);
    assert!(asked.lock().unwrap()[1].contains("-f cursor=CUR1"));
}

#[test]
fn marked_closed_since_holds_every_hit_to_the_marks_again() {
    // The search's own match is not enough: a hit no longer carries the
    // mark is no closed event of the watched set.
    let page = search_page(
        LAST,
        &[
            closed_node(
                7,
                &["tehas:running"],
                "2026-02-01T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
            closed_node(
                8,
                &["tehas:shipped"],
                "2026-02-01T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
        ],
    );
    let (mut gh, asked) = stub(vec![page]);
    let got = closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10).unwrap();
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_eq!(numbers(&keys_of(&got)), [7]);
}

#[test]
fn marked_closed_since_whose_figure_surpasses_the_served_hits_is_cut() {
    // The search caps at a thousand hits and then says no next page: a
    // figure above what the pages served is a window the search could
    // not serve, and a read that never saw the newest-filed closings is
    // no whole answer. The figure is read before the marks, so a page
    // of hits the marks drop still says how wide the search was.
    let page = search_page_count(
        LAST,
        &[closed_node(
            7,
            &["bug"],
            "2026-02-01T00:00:00Z",
            "2026-02-03T00:00:00Z",
        )],
        1001,
    );
    let (mut gh, _asked) = stub(vec![page]);
    assert_eq!(
        closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10),
        Err(CUT)
    );
}

#[test]
fn marked_closed_since_of_a_page_that_omits_the_figure_is_inconsistent() {
    // The read asks the figure beside every page: an answer without it
    // is no answer the read can hold to its bound.
    let page: Result<String, &str> = Ok(
        r#"{"data":{"search":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":[]}}}"#
            .to_string(),
    );
    let (mut gh, _asked) = stub(vec![page]);
    assert_eq!(
        closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10),
        Err(INCONSISTENT)
    );
}

#[test]
fn marked_closed_since_a_repeated_hit_the_marks_drop_is_inconsistent() {
    // The duplicate check runs before the marks hold the read: a hit
    // they drop is still a hit, and one the pages served twice does not
    // add up.
    let page1 = search_page(
        MORE,
        &[closed_node(
            8,
            &["bug"],
            "2026-02-01T00:00:00Z",
            "2026-02-03T00:00:00Z",
        )],
    );
    let page2 = search_page(
        LAST,
        &[closed_node(
            8,
            &["bug"],
            "2026-02-01T00:00:00Z",
            "2026-02-03T00:00:00Z",
        )],
    );
    let (mut gh, asked) = stub(vec![page1, page2]);
    assert_eq!(
        closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10),
        Err(INCONSISTENT)
    );
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn marked_closed_since_of_a_refused_page_is_its_outcome_never_a_short_list() {
    // A refused second page (a search budget spent) holds no whole answer:
    // the read fails by name, it does not return what the first page held.
    let page1 = search_page(
        MORE,
        &[closed_node(
            7,
            &["tehas:running"],
            "2026-02-01T00:00:00Z",
            "2026-02-03T00:00:00Z",
        )],
    );
    let (mut gh, asked) = stub(vec![page1, Err("HTTP 503: upstream")]);
    assert_eq!(
        closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 10),
        Err(SERVER)
    );
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn marked_closed_since_one_past_its_bound_is_cut_with_the_page_that_shows_it() {
    let page1 = search_page(
        MORE,
        &[
            closed_node(
                7,
                &["tehas:running"],
                "2026-02-01T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
            closed_node(
                8,
                &["tehas:running"],
                "2026-02-01T00:00:00Z",
                "2026-02-03T00:00:00Z",
            ),
        ],
    );
    let page2 = search_page(
        LAST,
        &[closed_node(
            9,
            &["tehas:running"],
            "2026-02-02T00:00:00Z",
            "2026-02-04T00:00:00Z",
        )],
    );
    let (mut gh, asked) = stub(vec![page1, page2]);
    assert_eq!(
        closed_of(&mut gh, &running(), "2026-02-01T00:00:00Z", 2),
        Err(CUT)
    );
    assert_eq!(asked.lock().unwrap().len(), 2);
}

#[test]
fn marked_closed_since_that_asks_open_tickets_or_names_a_kind_is_refused_uncharged() {
    let (mut gh, asked) = stub(vec![]);
    assert_eq!(
        gh.closed_since(
            &Filter {
                open: Some(true),
                carrying_any: running(),
                ..Default::default()
            },
            at("2026-02-01T00:00:00Z"),
            bound(10)
        ),
        Err(Outcome::Refused(Refusal::Invalid))
    );
    assert_eq!(
        gh.closed_since(
            &Filter {
                kind: Some(tehas_ports::Kind::named("Story")),
                carrying_any: running(),
                ..Default::default()
            },
            at("2026-02-01T00:00:00Z"),
            bound(10)
        ),
        Err(Outcome::Refused(Refusal::Unsupported))
    );
    assert_eq!(asked.lock().unwrap().len(), 0);
}
