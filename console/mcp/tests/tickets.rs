// The ticket tools over files as `console tickets` writes them.

use crate::common;

use mcp::tickets::{call, entries, run, serves, Call, Part, ONE, SEARCH};
use mcp::tools::Scope;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tehas_core::testdir::TestDir;

fn put(dir: &Path, n: u64, t: Value) {
    std::fs::create_dir_all(dir.join("tickets")).unwrap();
    std::fs::write(dir.join(format!("tickets/{n}.json")), t.to_string()).unwrap();
}

// A call and its answer as JSON: the tools answer typed rows, and the tests
// read the document the server would write.
fn ask(dir: &Path, name: &str, args: Value) -> Value {
    let answer = call(dir, name, &args.into()).expect("the call is answered");
    serde_json::to_value(answer).expect("an answer serialises")
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

// A ticket read from a fixture file: the words it names, times among them,
// are held there rather than in this counted file.
fn put_file(dir: &Path, n: u64, file: &str) {
    let text = std::fs::read_to_string(fixtures().join(file)).unwrap();
    std::fs::create_dir_all(dir.join("tickets")).unwrap();
    std::fs::write(dir.join(format!("tickets/{n}.json")), text).unwrap();
}

fn fixture(name: &str) -> TestDir {
    let d = TestDir::new(name);
    put(
        &d,
        5,
        json!({"api": 1, "kind": "issue", "number": 5, "title": "Why the gate\u{202e} is slow",
        "url": "https://github.com/acme/widget/issues/5", "state": "closed", "stateReason": "completed",
        "updatedAt": "2026-11-02T00:00:00Z", "author": "alice", "labels": ["epic"], "parent": 2,
        "subIssues": [{"number": 9, "title": "Part", "state": "open"}],
        "body": "The gate is slow because of ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ.", "commentsTotal": 1,
        "comments": [{"author": "bob", "createdAt": "2026-11-02T00:00:00Z", "body": "Agreed, CACHE it."}]}),
    );
    put(
        &d,
        8,
        json!({"api": 1, "kind": "pull", "number": 8, "title": "Cache the gate", "state": "merged",
        "updatedAt": "2026-11-03T00:00:00Z", "author": "bot", "labels": [], "mergeCommit": "abc123",
        "closes": [5], "body": "Closes #5", "commentsTotal": 0, "comments": []}),
    );
    put(
        &d,
        11,
        json!({"api": 1, "kind": "issue", "number": 11, "title": "Unrelated", "state": "open",
        "updatedAt": "2026-11-04T00:00:00Z", "body": "", "comments": []}),
    );
    std::fs::write(
        d.join("tickets/.cursor.json"),
        r#"{"since":"2026-11-04T00:00:00Z","read":"2026-11-21T12:00:00Z"}"#,
    )
    .unwrap();
    d
}

#[test]
fn a_ticket_is_served_masked_with_its_links() {
    let d = fixture("mcp-ticket-one");
    let v = ask(&d, ONE, json!({"number": 5}));
    assert_eq!(v["kind"], "issue");
    assert_eq!(v["title"], "Why the gate is slow");
    assert_eq!(v["parent"], 2);
    assert_eq!(
        v["subIssues"],
        json!([{"number": 9, "state": "open", "title": "Part"}])
    );
    assert_eq!(v["labels"], json!(["epic"]));
    assert_eq!(v["body"], "The gate is slow because of ghp_***.");
    assert_eq!(v["comments"][0]["author"], "bob");
    assert_eq!(v["readUpTo"], "2026-11-04T00:00:00Z");
    assert!(v["untrusted"].as_str().unwrap().contains("third-party"));
    let p = ask(&d, ONE, json!({"number": 8}));
    assert_eq!(p["closes"], json!([5]));
    assert_eq!(p["mergeCommit"], "abc123");
    let why = call(&d, ONE, &json!({"number": 6}).into()).unwrap_err();
    assert!(why.contains("#6 has not been read"), "{why}");
    for bad in [
        json!({}),
        json!({"number": 0}),
        json!({"number": "5"}),
        json!({"number": 5, "x": 1}),
    ] {
        assert!(call(&d, ONE, &bad.clone().into()).is_err(), "{bad}");
    }
}

#[test]
fn a_long_body_is_cut_and_says_so() {
    let d = TestDir::new("mcp-ticket-cut");
    put(
        &d,
        3,
        json!({"kind": "issue", "number": 3, "state": "open", "body": "x".repeat(30_000)}),
    );
    let v = ask(&d, ONE, json!({"number": 3}));
    assert_eq!(v["body"].as_str().unwrap().len(), 20_000);
    assert_eq!(v["bodyCut"], true);
}

#[test]
fn a_search_finds_the_text_in_any_case_newest_change_first() {
    let d = fixture("mcp-ticket-search");
    let v = ask(&d, SEARCH, json!({"grep": "cache"}));
    let got: Vec<(u64, Value)> = v["tickets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| (t["number"].as_u64().unwrap(), t["in"].clone()))
        .collect();
    assert_eq!(got, vec![(8, json!(["title"])), (5, json!(["comments"]))]);
    // The row names the key the answer is ordered by, as the file wrote it.
    assert_eq!(v["tickets"][0]["updatedAt"], "2026-11-03T00:00:00Z");
    assert_eq!(v["read"], 3);
    assert_eq!(v["more"], false);
    let v = ask(&d, SEARCH, json!({"grep": "gate", "kind": "pull"}));
    assert_eq!(v["tickets"].as_array().unwrap().len(), 1);
    let v = ask(&d, SEARCH, json!({"grep": "gate", "state": "closed"}));
    assert_eq!(v["tickets"][0]["number"], 5);
    let v = ask(&d, SEARCH, json!({"grep": "gate", "limit": 1}));
    assert_eq!(v["more"], true);
    // A masked secret is not found by its value.
    let v = ask(
        &d,
        SEARCH,
        json!({"grep": "ghp_ABCDEFGHIJKLMNOPQRSTUVWXYZ"}),
    );
    assert_eq!(v["tickets"], json!([]), "a secret is found by its value");
    for bad in [
        json!({}),
        json!({"grep": "x"}),
        json!({"grep": "gate", "kind": "pr"}),
        json!({"grep": "gate", "limit": 51}),
    ] {
        assert!(call(&d, SEARCH, &bad.clone().into()).is_err(), "{bad}");
    }
    let empty = TestDir::new("mcp-ticket-none");
    assert!(call(&empty, SEARCH, &json!({"grep": "gate"}).into())
        .unwrap_err()
        .contains("no ticket has been read"));
}

#[test]
fn only_a_full_key_is_served_them() {
    for name in [ONE, SEARCH] {
        assert!(serves(Scope::Full, name));
        assert!(!serves(Scope::Dashboard, name));
    }
    assert_eq!(entries(Scope::Full).len(), 2);
    assert!(entries(Scope::Dashboard).is_empty());
}

// The goldens: the whole answer, byte for byte as the builders give it. The
// one of a pull request is taken from a world whose ticket 8 is the console's
// full record, with the pull request's two times, a body long enough to be
// cut and a comment; its words are in the fixture file.

fn golden_one() -> TestDir {
    let d = fixture("mcp-ticket-golden-one");
    put_file(&d, 8, "tickets/8.json");
    d
}

#[test]
fn the_ticket_one_answer_is_the_golden() {
    let d = golden_one();
    let v = ask(&d, ONE, json!({"number": 8}));
    common::pin("tickets-one", &v);
}

#[test]
fn the_ticket_search_answer_is_the_golden() {
    let d = fixture("mcp-ticket-golden-search");
    let v = ask(&d, SEARCH, json!({"grep": "cache"}));
    common::pin("tickets-search", &v);
}

// #3826: the ticket and the read cursor both named a time under readAt. The
// answer says it once: the cursor's read when it has one, the ticket's own
// else. These fixtures hold both, which none did when the review found it.

#[test]
fn read_at_says_the_cursor_when_the_ticket_names_one_too() {
    let d = TestDir::new("mcp-ticket-readat-both");
    put(
        &d,
        5,
        json!({"api": 1, "kind": "issue", "number": 5, "title": "Both times",
        "readAt": "2026-11-05T00:00:00Z", "body": "", "comments": []}),
    );
    std::fs::write(
        d.join("tickets/.cursor.json"),
        r#"{"since":"2026-11-04T00:00:00Z","read":"2026-11-21T12:00:00Z"}"#,
    )
    .unwrap();
    let v = ask(&d, ONE, json!({"number": 5}));
    assert_eq!(v["readAt"], "2026-11-21T12:00:00Z");
    // The typed answer writes the key once, so a direct to_string says what
    // the server's document says: no second readAt hides under the map.
    let call = Call::read(ONE, &json!({"number": 5}).into()).expect("the arguments are read");
    let a = run(&d, &call).expect("the call is answered");
    let text = serde_json::to_string(&a).expect("an answer serialises");
    assert_eq!(text.matches("\"readAt\"").count(), 1, "{text}");
}

#[test]
fn read_at_says_the_ticket_when_the_cursor_has_not_read() {
    let d = TestDir::new("mcp-ticket-readat-ticket");
    put(
        &d,
        7,
        json!({"api": 1, "kind": "issue", "number": 7, "title": "Its own time",
        "readAt": "2026-11-05T00:00:00Z", "body": "", "comments": []}),
    );
    let v = ask(&d, ONE, json!({"number": 7}));
    assert_eq!(v["readAt"], "2026-11-05T00:00:00Z");
    assert!(v.get("readUpTo").is_none(), "{v}");
    // #3995: the ticket's own field keeps its value as input, and the
    // answer's field is still the one writer: the typed answer writes
    // readAt once beside a part that holds its own.
    let call = Call::read(ONE, &json!({"number": 7}).into()).expect("the arguments are read");
    let a = run(&d, &call).expect("the call is answered");
    if let Part::One(t) = &a.part {
        assert_eq!(t.read_at.as_deref(), Some("2026-11-05T00:00:00Z"), "{a:?}");
    } else {
        panic!("the answer is not one ticket");
    }
    let text = serde_json::to_string(&a).expect("an answer serialises");
    assert_eq!(text.matches("\"readAt\"").count(), 1, "{text}");
}
