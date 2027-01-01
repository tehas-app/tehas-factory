//! `issue list` with `--label`: the question pi-rukas asks before a cycle
//! merges, whether an open `merge-paused` ticket stops it. Each label goes
//! to the adapter as a filter, so the limit counts only the issues that
//! carry it, and a question that is not answered stays an error: an empty
//! list would say "merge".

use serde_json::{json, Value};
use tehas_adapter_api::sockets::Port;
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{self as p, Mark, MarkName, Outcome, Passing, Sent, Took};

use crate::asks::good;
use crate::common::{run, run_gh};
use crate::gh::{first, told};
use crate::served::Forge;

/// pi-rukas 3.4.0's question before a merge, word for word: the line that
/// extension/src/forge-commands.ts:155 builds for the call at
/// extension/src/merge-check/audit.ts:286, as its shell splits it.
const PAUSED: [&str; 10] = [
    "issue",
    "list",
    "--state",
    "open",
    "--label",
    "merge-paused",
    "--limit",
    "100",
    "--json",
    "number,title,body,state,url,author,labels,createdAt,updatedAt",
];

fn paused() -> Mark {
    Mark::Project(MarkName::new("merge-paused").unwrap())
}

/// A project of these tickets, in this order: each its number, whether it
/// carries `merge-paused` and whether it is open.
fn project(tickets: &[(u64, bool, bool)]) -> World {
    let world = World::new().named("acme/widget").default_branch("trunk");
    tickets.iter().fold(world, |world, &(n, labelled, open)| {
        world.ticket(n, |t| {
            let t = t
                .title(&format!("Ticket {n}"))
                .text("Its text.\n")
                .author("alice");
            let t = if labelled { t.mark(paused()) } else { t };
            if open {
                t
            } else {
                t.closed(p::CloseReason::Done)
            }
        })
    })
}

/// An open ticket with the label stops the merge: the list is not empty.
/// More open tickets than the limit changed after it, so a label read
/// after the first page would miss it.
#[test]
fn an_open_merge_paused_ticket_is_in_the_list_past_the_limit() {
    let world = project(&[
        (1, true, true),
        (2, false, true),
        (3, false, true),
        (4, false, true),
    ]);
    let forge = Forge::on(&world);
    let first = forge.gh(&["issue", "list", "--limit", "2", "--json", "number"]);
    let first: Value = serde_json::from_str(&first).expect("JSON");
    let first = first.as_array().expect("a list");
    assert!(!first.contains(&json!({"number": 1})), "{first:?}");
    let line = [
        "issue",
        "list",
        "--state",
        "open",
        "--label",
        "merge-paused",
        "--limit",
        "2",
        "--json",
        "number,labels,state",
    ];
    let (status, out, err) = run_gh(&forge.sock, &line);
    assert_eq!((status, err.as_str()), (0, ""));
    let read: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(
        read,
        json!([{"number": 1, "labels": [{"name": "merge-paused"}], "state": "OPEN"}])
    );
}

/// No open ticket with the label lets the merge go on: an empty list, 0.
#[test]
fn no_open_merge_paused_ticket_is_an_empty_list() {
    let world = project(&[(1, true, false), (2, false, true)]);
    let forge = Forge::on(&world);
    let (status, out, err) = run_gh(&forge.sock, &PAUSED);
    assert_eq!((status, out.as_str(), err.as_str()), (0, "[]\n", ""));
}

/// Open tickets without the label, more of them than the limit, change
/// nothing: the list of the label is still empty.
#[test]
fn tickets_without_the_label_past_the_limit_change_nothing() {
    let world = project(&[(1, false, true), (2, false, true), (3, false, true)]);
    let forge = Forge::on(&world);
    let line = [
        "issue",
        "list",
        "--state",
        "open",
        "--label",
        "merge-paused",
        "--limit",
        "2",
        "--json",
        "number",
    ];
    let (status, out, err) = run_gh(&forge.sock, &line);
    assert_eq!((status, out.as_str(), err.as_str()), (0, "[]\n", ""));
}

/// A forge that does not answer leaves the merge to a person: the line
/// ends 1 with nothing on standard output, never an empty list.
#[test]
fn a_forge_that_does_not_answer_is_an_error_and_no_list() {
    let away = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: Sent::No,
    };
    let (calls, status, out, err) = told(&PAUSED, vec![wire::reply(&Reply::Outcome(away, None))]);
    assert_eq!(calls, ["tickets.recent"]);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("unavailable not-sent timeout"), "{err}");
    let mut args = vec!["gh"];
    args.extend(PAUSED);
    let (status, out, err) = run(&args);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
    assert!(err.contains(": no-forge missing: "), "{err}");
}

/// The label goes to the adapter as a filter, with the state and the limit,
/// and an answer with a row that does not carry it is no answer to the
/// question: it ends 1 with nothing on standard output.
#[test]
fn the_label_is_a_filter_and_a_row_without_it_is_refused() {
    let n = |n| std::num::NonZeroU32::new(n).unwrap();
    let filter = p::Filter {
        open: Some(true),
        carrying: vec![paused()],
        ..p::Filter::default()
    };
    first(
        &PAUSED,
        good(Took::<p::TicketDigest>::default()),
        (Port::Tickets, "recent", (filter, n(100))),
    );
    let key = p::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap());
    let web = p::WebLink::new("https://example.test/7").unwrap();
    let at = p::At::new(1_798_033_724);
    let state = p::TicketState::Open;
    let bare = p::TicketDigest::new(key, state, at, at, p::Revision::new("r"), web);
    let mut took = Took::default();
    took.items = vec![bare];
    let line = [
        "issue",
        "list",
        "--label",
        "merge-paused",
        "--limit",
        "100",
        "--json",
        "number",
    ];
    let (_, status, out, err) = told(&line, vec![good(took)]);
    assert_eq!((status, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("unread inconsistent"), "{err}");
}

/// Each `--label` of a line is asked of the adapter, in the line's order: an
/// issue has to carry them all.
#[test]
fn every_label_of_a_line_is_asked() {
    let filter = p::Filter {
        open: Some(true),
        carrying: vec![paused(), Mark::Project(MarkName::new("later").unwrap())],
        ..p::Filter::default()
    };
    let line = [
        "issue",
        "list",
        "--label",
        "merge-paused",
        "--label",
        "later",
        "--limit",
        "100",
        "--json",
        "number",
    ];
    let limit = std::num::NonZeroU32::new(100).unwrap();
    first(
        &line,
        good(Took::<p::TicketDigest>::default()),
        (Port::Tickets, "recent", (filter, limit)),
    );
}

/// pi-rukas 3.4.0's own question, through the gh of a cycle: taken, and
/// answered with every field it reads.
#[test]
fn pi_rukas_3_4_asks_its_own_line_and_is_answered() {
    let world = project(&[(1, true, true), (2, false, true), (3, true, false)]);
    let forge = Forge::on(&world);
    let (status, out, err) = run_gh(&forge.sock, &PAUSED);
    assert_eq!((status, err.as_str()), (0, ""));
    let read: Value = serde_json::from_str(&out).expect("JSON");
    let [row] = read.as_array().map(Vec::as_slice).unwrap_or_default() else {
        panic!("not one row: {out}")
    };
    assert_eq!(row["number"], 1);
    assert_eq!(row["title"], "Ticket 1");
    assert_eq!(row["body"], "Its text.\n");
    assert_eq!(row["state"], "OPEN");
    assert_eq!(row["author"]["login"], "alice");
    assert_eq!(row["labels"], json!([{"name": "merge-paused"}]));
    for field in ["url", "createdAt", "updatedAt"] {
        assert!(row[field].is_string(), "{field}: {row}");
    }
    assert_eq!(row.as_object().unwrap().len(), 9, "{row}");
}
