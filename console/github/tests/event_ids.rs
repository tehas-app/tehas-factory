//! A label event carries GitHub's own id of that event: the timeline asks
//! it beside the label's id, the label events' REST read takes its node
//! id, and an answer without it, or with an empty one, reads as None. A
//! `TicketEvent` written without the id reads back as None too. The two reads give one event the
//! same id: `recorded/issue-2824/` holds both answers for a label event of
//! a public tehas-app issue.

mod replay;

use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};

use replay::adapter_of;
use tehas_core::forge::GhRunner;
use tehas_github::GitHub;
use tehas_ports::{
    Act, EventId, Happened, HappenedKind, Mark, MarkId, TicketEvent, TicketKey, Window, ALL_MAX,
};

const PROJECT: &str = "acme/widget";

type Asked = Arc<Mutex<Vec<String>>>;

/// Answers each call from the list in turn; a call past it fails.
struct Stub {
    answers: Vec<String>,
    asked: Asked,
}

impl GhRunner for Stub {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        let mut asked = self.asked.lock().unwrap();
        asked.push(args.join(" "));
        (self.answers.get(asked.len() - 1).cloned()).ok_or_else(|| "no fixture".to_string())
    }
}

fn stub(answers: Vec<String>) -> (GitHub, Asked) {
    let asked = Asked::default();
    let stub = Stub {
        answers,
        asked: Arc::clone(&asked),
    };
    let gh = GitHub::new(PROJECT, Box::new(stub)).on_clock(|| 1_767_225_600);
    (gh, asked)
}

fn key(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

/// A label event of issue 7, `id` its own fields before the label.
fn labeled(kind: &str, at: &str, id: &str) -> String {
    format!(
        r#"{{"__typename":"{kind}","createdAt":"{at}","actor":{{"__typename":"User","login":"alice","databaseId":101}},{id}"label":{{"id":"LA_bug","name":"bug"}}}}"#
    )
}

/// Issue 7's history, one page.
fn history(nodes: &[String]) -> String {
    format!(
        r#"{{"data":{{"repository":{{"databaseId":7001,"issue":{{"number":7,"milestone":null,"events":{{"pageInfo":{{"hasNextPage":false,"endCursor":null}},"nodes":[{}]}}}}}}}}}}"#,
        nodes.join(",")
    )
}

#[test]
fn a_label_event_carries_the_id_github_gave_it() {
    let nodes = [
        labeled("LabeledEvent", "2026-01-01T00:00:00Z", r#""id":"LE_one","#),
        labeled(
            "UnlabeledEvent",
            "2026-01-02T00:00:00Z",
            r#""id":"UNLE_two","#,
        ),
    ];
    let (mut gh, asked) = stub(vec![history(&nodes)]);
    let got = gh.history(&key(7), Window::Whole(ALL_MAX), None).unwrap();
    let ids: Vec<_> = got.items.iter().map(|e| e.event_id.clone()).collect();
    assert_eq!(
        ids,
        [Some(EventId::new("LE_one")), Some(EventId::new("UNLE_two"))]
    );
    assert!(got
        .items
        .iter()
        .all(|e| e.mark_id == Some(MarkId::new("LA_bug"))));
    // Both label kinds ask the event's id beside the label's.
    let asked = asked.lock().unwrap();
    let both = asked[0].matches(" } id label { id name } }").count();
    assert_eq!(both, 2, "{}", asked[0]);
}

#[test]
fn a_label_event_without_an_id_reads_as_none() {
    let nodes = [
        labeled("LabeledEvent", "2026-01-01T00:00:00Z", ""),
        labeled("UnlabeledEvent", "2026-01-02T00:00:00Z", r#""id":null,"#),
    ];
    let (mut gh, _) = stub(vec![history(&nodes)]);
    let got = gh.history(&key(7), Window::Whole(ALL_MAX), None).unwrap();
    assert_eq!(got.items.len(), 2);
    assert!(got.items.iter().all(|e| e.event_id.is_none()));
}

#[test]
fn an_empty_event_id_reads_as_none() {
    let nodes = [labeled(
        "LabeledEvent",
        "2026-01-01T00:00:00Z",
        r#""id":"","#,
    )];
    let (mut gh, _) = stub(vec![history(&nodes)]);
    let got = gh.history(&key(7), Window::Whole(ALL_MAX), None).unwrap();
    assert_eq!(got.items.len(), 1);
    assert_eq!(got.items[0].event_id, None);

    let events = [rest_labeled(
        "labeled",
        "tehas:ready",
        "2026-01-01T00:00:00Z",
        r#""id":11,"node_id":"","#,
    )];
    let (mut gh, _) = stub(vec![format!("[{}]", events.join(","))]);
    let marks = [HappenedKind::Marked, HappenedKind::Unmarked];
    let got = gh
        .history(&key(7), Window::Whole(ALL_MAX), Some(&marks))
        .unwrap();
    assert_eq!(got.items.len(), 1);
    assert_eq!(got.items[0].event_id, None);
}

/// A label event of issue 7 as the REST read gives it, in the shape of
/// `tests/recorded/issue-7/events.json`, `id` its fields before the label.
fn rest_labeled(kind: &str, label: &str, at: &str, id: &str) -> String {
    format!(
        r#"{{"event":"{kind}",{id}"label":{{"name":"{label}"}},"actor":{{"login":"alice","id":101,"type":"User"}},"created_at":"{at}"}}"#
    )
}

#[test]
fn a_mark_event_of_the_rest_read_carries_its_node_id() {
    let events = [
        rest_labeled(
            "labeled",
            "tehas:ready",
            "2026-01-01T00:00:00Z",
            r#""id":11,"node_id":"LE_one","#,
        ),
        rest_labeled(
            "unlabeled",
            "tehas:ready",
            "2026-01-02T00:00:00Z",
            r#""id":12,"#,
        ),
        rest_labeled(
            "labeled",
            "bug",
            "2026-01-03T00:00:00Z",
            r#""node_id":null,"#,
        ),
    ];
    let (mut gh, asked) = stub(vec![format!("[{}]", events.join(","))]);
    let marks = [HappenedKind::Marked, HappenedKind::Unmarked];
    let got = gh
        .history(&key(7), Window::Whole(ALL_MAX), Some(&marks))
        .unwrap();
    let ids: Vec<_> = got.items.iter().map(|e| e.event_id.clone()).collect();
    assert_eq!(ids, [Some(EventId::new("LE_one")), None, None]);
    let asked = asked.lock().unwrap();
    assert_eq!(
        *asked,
        ["api repos/acme/widget/issues/7/events?per_page=100 --paginate"]
    );
}

#[test]
fn a_ticket_event_written_without_an_event_id_reads_as_none() {
    let text = r#"{"what":{"type":"Reopened"},"by":null,"at":null,"mark_id":null}"#;
    let e: TicketEvent = serde_json::from_str(text).unwrap();
    assert_eq!(e, TicketEvent::new(Happened::Reopened));
    assert_eq!(e.event_id, None);
    let mut marked = TicketEvent::new(Happened::Marked(Mark::Act(Act::Approve)));
    marked.mark_id = Some(MarkId::new("LA_kwDO"));
    marked.event_id = Some(EventId::new("LE_kwDO"));
    let json = serde_json::to_value(&marked).unwrap();
    assert_eq!(json["event_id"], "LE_kwDO");
    let back: TicketEvent = serde_json::from_value(json).unwrap();
    assert_eq!(back, marked);
}

/// tehas-app/tehas-factory#2824's one label event, read live on 2026-11-29:
/// `events.json` is the REST list as GitHub gave it, and the timeline answer
/// beside it is made from the GraphQL read of the same event, whose id and
/// time matched. Retitled is asked beside the marks so the read goes
/// through the timeline; the issue has no rename event.
#[test]
fn both_reads_give_a_recorded_label_event_the_same_id() {
    let id = Some(EventId::new("LE_lADOVB1zmM8AAAABhgsCq88AAAAImSvIUA"));
    let (mut gh, _) = adapter_of("tehas-app/tehas-factory");
    let marks = [HappenedKind::Marked, HappenedKind::Unmarked];
    let rest = gh
        .history(&key(2824), Window::Whole(ALL_MAX), Some(&marks))
        .unwrap();
    let kinds = [
        HappenedKind::Marked,
        HappenedKind::Unmarked,
        HappenedKind::Retitled,
    ];
    let timeline = gh
        .history(&key(2824), Window::Whole(ALL_MAX), Some(&kinds))
        .unwrap();
    let ids = |items: &[TicketEvent]| items.iter().map(|e| e.event_id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&rest.items), ids(&timeline.items));
    assert_eq!(ids(&rest.items), [id]);
}
