//! The feed: who may not be on the allowed list, which label is the pinned
//! one, and how the texts are read. Each case was a case of the Protolab's
//! shell test, which read the feed through its pass.

use super::*;
use std::collections::BTreeMap;

const LABEL: &str = crate::kinds::Kind::Improvement.label();
const STAGE: &str = "the marked stage";

#[test]
fn an_allowed_list_that_names_the_bot_is_refused() {
    let line = "ERROR: the bot account tehas-bot[bot] is in TEHAS_ALLOWED_LABELERS; the bot never authorises work";
    assert_eq!(
        bot_refusal("tehas-bot[bot]", "alice tehas-bot").as_deref(),
        Some(line)
    );
    assert_eq!(
        bot_refusal("tehas-bot[bot]", "alice tehas-bot[bot]").as_deref(),
        Some(line)
    );
    assert_eq!(bot_refusal("tehas-bot[bot]", "alice"), None);
}

/// A runner that answers every call with one answer and keeps what it was
/// asked.
struct Answers {
    answer: Result<String, String>,
    asked: Vec<Vec<String>>,
}

impl GhRunner for Answers {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.asked
            .push(args.iter().map(|a| (*a).to_string()).collect());
        self.answer.clone()
    }
}

fn answers(answer: Result<&str, &str>) -> Answers {
    Answers {
        answer: answer.map(str::to_string).map_err(str::to_string),
        asked: Vec::new(),
    }
}

#[test]
fn only_the_pinned_label_read_from_github_puts_an_issue_at_the_stage() {
    let home = crate::testdir::TestDir::new("feed-pins");
    std::fs::create_dir_all(home.join(crate::label_pins::FILE).parent().unwrap()).unwrap();
    let pins = BTreeMap::from([(LABEL.to_string(), "LA_proto".to_string())]);
    crate::label_pins::save(&home, &pins).unwrap();
    let pinned = format!(r#"{{"name":"{LABEL}","node_id":"LA_proto"}}"#);
    let mut gh = answers(Ok(&pinned));
    assert_eq!(
        pin_refusal(&mut gh, &home, "acme/widget", LABEL, STAGE),
        Ok(None)
    );
    assert_eq!(
        gh.asked,
        [[
            "api".to_string(),
            ["repos/acme/widget/labels/", LABEL].concat()
        ]]
    );

    let other = format!(r#"{{"name":"{LABEL}","node_id":"LA_bug"}}"#);
    assert_eq!(
        pin_refusal(&mut answers(Ok(&other)), &home, "acme/widget", LABEL, STAGE),
        Ok(Some(format!("refused: the label {LABEL} is not the one pinned in state/labels (pinned LA_proto, now LA_bug): no ticket is at {STAGE}")))
    );
    assert_eq!(
        pin_refusal(
            &mut answers(Err("no answer")),
            &home,
            "acme/widget",
            LABEL,
            STAGE
        ),
        Err(format!(
            "the label {LABEL} could not be read, nothing built or removed"
        ))
    );

    let bare = crate::testdir::TestDir::new("feed-no-pins");
    let refused = pin_refusal(
        &mut answers(Ok(&pinned)),
        &bare,
        "acme/widget",
        LABEL,
        STAGE,
    );
    assert!(
        refused.clone().unwrap().unwrap().starts_with(&format!(
            "refused: the label {LABEL} (LA_proto) has no pin in state/labels"
        )),
        "{refused:?}"
    );
}

#[test]
fn the_texts_are_the_issue_of_the_answer_or_none() {
    let answer = r#"{"data":{"repository":{"issue":{"body":"hi","author":{"login":"alice"},"editor":null,"comments":{"nodes":[]}}}}}"#;
    let mut gh = answers(Ok(answer));
    let issue = texts("acme/widget", &mut gh, 7).unwrap();
    assert_eq!(issue["body"], "hi");
    assert_eq!(issue["author"]["login"], "alice");
    let asked = &gh.asked[0];
    for word in ["owner=acme", "name=widget", "number=7"] {
        assert!(asked.iter().any(|a| a == word), "{asked:?}");
    }
    let query = asked.iter().find(|a| a.starts_with("query=")).unwrap();
    assert!(query.contains("comments(first: 100)"), "{query}");
    assert!(query.contains(WHO), "{query}");

    for bad in [
        r#"{"data":{"repository":{"issue":null}}}"#,
        r#"{"message":"Bad credentials"}"#,
        "not json",
    ] {
        assert!(
            texts("acme/widget", &mut answers(Ok(bad)), 7).is_none(),
            "{bad}"
        );
    }
    assert!(texts("acme/widget", &mut answers(Err("no answer")), 7).is_none());
    // A repository with no owner asks nothing.
    let mut gh = answers(Ok(answer));
    assert!(texts("widget", &mut gh, 7).is_none());
    assert!(gh.asked.is_empty());
}

fn filler() -> String {
    "filler x".repeat(256)
}

/// A hundred comments of two KiB each, together past the 128 KiB one
/// argument may hold. The author's id disagrees with the one this seat's
/// vouch test records for it; the comment authors carry the recorded id.
fn big_answer() -> String {
    let nodes: Vec<serde_json::Value> = (0..100)
        .map(|i| {
            serde_json::json!({
                "body": format!("{i} {}", filler()),
                "author": {"login": "alice", "databaseId": 1001},
            })
        })
        .collect();
    serde_json::json!({"data": {"repository": {"issue": {
        "body": "the issue body",
        "author": {"login": "alice", "databaseId": 66},
        "comments": {"nodes": nodes},
    }}}})
    .to_string()
}

/// The read brings the big answer back whole and in order from one call,
/// the issue's own body with the comments. (The Protolab's shell test read
/// comments past that bound.)
#[test]
fn an_answer_past_the_one_argument_bound_is_read_whole() {
    let mut gh = answers(Ok(&big_answer()));
    let issue = texts("acme/widget", &mut gh, 7).expect("the read answers");
    assert_eq!(issue["body"], "the issue body");
    let nodes = issue["comments"]["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 100);
    let read: usize = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| {
            assert_eq!(n["body"].as_str().unwrap(), format!("{i} {}", filler()));
            n["body"].as_str().unwrap().len()
        })
        .sum();
    assert!(read > 128 * 1024, "the comments are past the bound: {read}");
    assert_eq!(gh.asked.len(), 1);
}

/// The same answer through the vouch with accounts recorded, so the vouch
/// is not the no-op of an empty list: the author whose id disagrees with
/// the record is renamed, the comment authors the record vouches for keep
/// their logins, and every `body` comes back unchanged.
#[test]
fn the_vouch_of_recorded_accounts_renames_the_doubtful_and_keeps_the_bodies() {
    let mut v: serde_json::Value = serde_json::from_str(&big_answer()).unwrap();
    crate::accounts::Accounts::new(
        crate::accounts::listed("alice", ""),
        crate::accounts::parse("alice 1001\n").unwrap(),
    )
    .vouch(&mut v);
    let issue = &v["data"]["repository"]["issue"];
    assert_eq!(issue["author"]["login"], "alice#66", "the vouch ran");
    assert_eq!(issue["body"], "the issue body");
    for (i, n) in issue["comments"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .enumerate()
    {
        assert_eq!(n["body"].as_str().unwrap(), format!("{i} {}", filler()));
        assert_eq!(n["author"]["login"], "alice", "the record vouches for it");
    }
}

#[test]
fn pins_that_cannot_be_read_put_no_issue_at_the_stage() {
    let home = crate::testdir::TestDir::new("feed-pins-unreadable");
    let file = home.join(crate::label_pins::FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(home.join("gone"), &file).unwrap();
    let pinned = format!(r#"{{"name":"{LABEL}","node_id":"LA_proto"}}"#);
    let refused = pin_refusal(
        &mut answers(Ok(&pinned)),
        &home,
        "acme/widget",
        LABEL,
        STAGE,
    );
    assert!(
        refused.clone().unwrap().unwrap().starts_with(&format!(
            "refused: the label pins in {} cannot be read",
            crate::label_pins::FILE
        )),
        "{refused:?}"
    );
}
