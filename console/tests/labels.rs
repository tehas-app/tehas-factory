//! `tehas labels` end to end against a stub gh: which labels it makes, where,
//! that it needs the repository and nothing else, and the pins of the
//! granting labels in state/labels. And `console label allowed`: who applied
//! a label, asked of GitHub. Ported from test/labels_test.sh (T15).

mod common;

use common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use tehas_core::home::State;
use tehas_core::testing::install_gh_shim;

/// gh for `tehas labels`, on top of the shared stub's answers. With GH_MADE
/// set, a label exists only once a label create made it there; FAIL_ON fails
/// any call that holds it; GH_CREATED answers the question of when the labels
/// were made. The node-id read and the missing reads are the shared stub's:
/// this only refuses what GH_MADE has not made.
fn labels_gh() -> String {
    let none = root().join("test/fixtures/labels-none.json");
    format!(
        r#"case "$*" in *"${{FAIL_ON:-no label fails}}"*) exit 1 ;;
  "label create "*) [ -z "${{GH_MADE:-}}" ] || touch "$GH_MADE/$3" ;;
  "api repos/"*/labels/*) n=${{2##*/}}; [ -z "${{GH_MADE:-}}" ] || [ -e "$GH_MADE/$n" ] || exit 1 ;;
  *"nodes {{ name color description }}"*) cat '{}' ;;
  "api "*"-f query="*) [ -z "${{GH_CREATED:-}}" ] || cat "$GH_CREATED" ;;
esac"#,
        none.display()
    )
}

/// The rows of the label table.
fn table() -> Vec<(String, String)> {
    fs::read_to_string(root().join("host/labels.tsv"))
        .unwrap()
        .lines()
        .map(|l| {
            let mut f = l.split('\t');
            let name = f.next().unwrap_or_default().to_string();
            (name, l.to_string())
        })
        .collect()
}

/// A host with only the repository set (and the App's id), gh answering as
/// `labels_gh`. It records no account ids: the allowed cases name their list
/// in `allowed`, and the pinning cases read ids from GitHub.
fn host(name: &str) -> World {
    let w = World::new(&format!("labels-{name}"));
    install_gh_shim(&w.home).unwrap();
    w.instance(&["TEHAS_GITHUB_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    w.gh_stub(&labels_gh());
    w
}

fn labels(w: &World, words: &[&str]) -> Run {
    w.tehas("labels", words)
}

fn pins(w: &World) -> PathBuf {
    w.at().state(State::LabelPins)
}

fn pins_text(w: &World) -> String {
    fs::read_to_string(pins(w)).unwrap_or_default()
}

fn calls_of(w: &World, what: &str) -> usize {
    w.gh().lines().filter(|l| l.contains(what)).count()
}

/// The seven granting labels: the id suffix gh answers for each, and the
/// port word `host/labels.tsv` names it by.
const GRANTING: &[(&str, &str)] = &[
    ("ready", "Act::Approve"),
    ("plan", "Act::Plan"),
    ("refine", "Act::Refine"),
    ("finish", "Act::Finish"),
    ("blocked", "Act::Block"),
    ("lean", "Choice::Lean"),
    ("classic", "Choice::Classic"),
];

#[test]
fn it_needs_only_the_repository_and_makes_every_label_of_the_table_there() {
    let w = host("all");
    let rows = table();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(calls_of(&w, "label create"), rows.len());
    assert_eq!(
        w.gh()
            .lines()
            .filter(|l| {
                l.split_once("--repo acme/widget ")
                    .is_some_and(|(_, rest)| rest.contains("--force"))
            })
            .count(),
        rows.len()
    );
    has(&r.out, "made the tehas labels");
    let gh = w.gh();
    for (name, _) in &rows {
        has(&gh, &format!("label create {name} --repo acme/widget"));
    }
    // The question label and the planning labels among them.
    for name in [
        label_of("State::Question"),
        label_of("Act::Plan"),
        label_of("State::Planning"),
    ] {
        has(&gh, &format!("label create {name} "));
    }
    // Each granting label is pinned to its id once the labels are made.
    let pinned = pins_text(&w);
    for (suffix, word) in GRANTING {
        let name = label_of(word);
        let read = "api repos/acme/widget/labels/";
        has(&gh, &format!("{read}{name} "));
        has(
            &r.out,
            &format!("pinned the label {name} as LA_{suffix} in state/labels"),
        );
        has(&pinned, &format!("{name}\tLA_{suffix}"));
    }
    assert_eq!(pinned.lines().count(), 7);
    lacks(&pinned, &label_of("State::Running"));
}

#[test]
fn once_the_pins_exist_a_label_there_with_no_pin_is_named_and_not_pinned() {
    let w = host("unpinned");
    let ready = label_of("Act::Approve");
    let plan = label_of("Act::Plan");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    fs::write(pins(&w), format!("{ready}\tLA_old\n")).unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("not pinned: the label {ready} is LA_ready, and state/labels pins LA_old"),
    );
    has(
        &r.out,
        &format!("not pinned: the label {plan} (LA_plan) was there before with no pin"),
    );
    // Left as it was.
    assert_eq!(pins_text(&w), format!("{ready}\tLA_old\n"));
}

#[test]
fn once_the_pins_exist_a_label_this_run_made_is_pinned() {
    let w = host("made");
    let made = w.t().join("gh-made");
    fs::create_dir_all(&made).unwrap();
    w.env("GH_MADE", &made.to_string_lossy());
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    let ready = label_of("Act::Approve");
    fs::write(pins(&w), format!("{ready}\tLA_ready\n")).unwrap();
    fs::write(made.join(&ready), "").unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "pinned the label {} as LA_plan in state/labels",
            label_of("Act::Plan")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 7);
}

/// The pins of every granting label but the blocked one, and GitHub's answer
/// of when the ready and blocked labels were made.
fn blocked_unpinned(w: &World, blocked_made: &str) {
    let text: String = GRANTING
        .iter()
        .filter(|(suffix, _)| *suffix != "blocked")
        .map(|(suffix, word)| format!("{}\tLA_{suffix}\n", label_of(word)))
        .collect();
    fs::create_dir_all(pins(w).parent().unwrap()).unwrap();
    fs::write(pins(w), text).unwrap();
    let created = w.t().join("created");
    fs::write(
        &created,
        format!("LA_ready\t2026-10-19T18:16:01Z\nLA_blocked\t{blocked_made}\n"),
    )
    .unwrap();
    w.env("GH_CREATED", &created.to_string_lossy());
}

#[test]
fn a_label_there_with_no_pin_is_pinned_when_github_says_it_was_made_with_a_pinned_one() {
    let w = host("created-with");
    blocked_unpinned(&w, "2026-10-19T18:16:09Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.gh(), "-f query=");
    has(&w.gh(), "-f owner=acme -f name=widget");
    has(
        &r.out,
        &format!(
            "pinned the label {} as LA_blocked in state/labels: it was made with the pinned labels",
            label_of("Act::Block")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 7);
}

#[test]
fn one_made_long_after_the_pinned_ones_is_still_refused() {
    let w = host("created-after");
    blocked_unpinned(&w, "2026-11-19T09:00:00Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "not pinned: the label {} (LA_blocked) was there before with no pin",
            label_of("Act::Block")
        ),
    );
    lacks(&pins_text(&w), &label_of("Act::Block"));
}

#[test]
fn a_label_that_cannot_be_made_is_named_and_the_rest_are_still_made() {
    let w = host("fails");
    let lean = label_of("Choice::Lean");
    w.env("FAIL_ON", &lean);
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("tehas labels: could not make the label {lean}: "),
    );
    assert_eq!(calls_of(&w, "label create"), table().len());
}

#[test]
fn without_the_repository_nothing_is_called() {
    let w = host("no-repo");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
}

#[test]
fn an_argument_is_a_usage_error_before_the_settings_are_read() {
    let w = host("usage");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = labels(&w, &["--force"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas labels");
    lacks(&r.out, "TEHAS_REPO");
    assert_eq!(w.gh(), "");
}

#[test]
fn a_labels_description_reaches_gh_as_one_argument_as_the_table_has_it() {
    let w = host("description");
    labels(&w, &[]);
    let ready = label_of("Act::Approve");
    let row = table()
        .into_iter()
        .find(|(name, _)| *name == ready)
        .unwrap()
        .1;
    let cols: Vec<&str> = row.split('\t').collect();
    has(
        &w.gh(),
        &format!(
            "label create {} --repo acme/widget --color {} --description {} --force",
            cols[0], cols[1], cols[2]
        ),
    );
}

// --- console label allowed ----------------------------------------------------

/// The id of the ready label the pins name and the timeline carries.
const READY_ID: &str = "LA_ready";

/// The two calls of the judged read, in order: the repository's labels, so
/// the pins' word is checked against the site, then the issue's timeline of
/// label events.
fn labels_call() -> String {
    GH_API_GRAPHQL.to_string()
        + " -F owner=acme -F name=widget -f query=query LabelsWithIds($owner: String!, $name: String!, $cursor: String) { repository(owner: $owner, name: $name) { labels(first: 100, after: $cursor, orderBy: {field: NAME, direction: ASC}) { pageInfo { hasNextPage endCursor } nodes { id name } } } }"
}

fn timeline_call() -> String {
    GH_API_GRAPHQL.to_string()
        + " -F owner=acme -F name=widget -F number=7 -f types[]=LABELED_EVENT -f types[]=UNLABELED_EVENT -f types[]=RENAMED_TITLE_EVENT -f query=query IssueEvents($owner: String!, $name: String!, $number: Int!, $cursor: String, $types: [IssueTimelineItemsItemType!]!) { repository(owner: $owner, name: $name) { databaseId issue(number: $number) { number milestone { number title } events: timelineItems(itemTypes: $types, first: 100, after: $cursor) { pageInfo { hasNextPage endCursor } nodes { __typename ... on LabeledEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } id label { id name } } ... on UnlabeledEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } id label { id name } } ... on AssignedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } assignee { __typename ...on User { login databaseId } ...on Bot { login databaseId } } } ... on UnassignedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } assignee { __typename ...on User { login databaseId } ...on Bot { login databaseId } } } ... on MilestonedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } milestoneTitle } ... on DemilestonedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } milestoneTitle } ... on RenamedTitleEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } previousTitle currentTitle } ... on ClosedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } stateReason closer { __typename ...on PullRequest { number merged url repository { databaseId nameWithOwner } } ...on Commit { oid } } } ... on ReopenedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } }  } ... on IssueTypeAddedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } issueType { name } } ... on IssueTypeChangedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } issueType { name } } ... on IssueTypeRemovedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } }  } ... on BlockedByAddedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } blockingIssue { number repository { databaseId nameWithOwner } } } ... on BlockedByRemovedEvent { createdAt actor { __typename login ...on User { databaseId } ...on Bot { databaseId } } blockingIssue { number repository { databaseId nameWithOwner } } } } } } } }"
}

/// The user id the site gives a login of these tests. The case of a login
/// is no difference to GitHub.
fn uid(login: &str) -> u64 {
    match login.to_lowercase().as_str() {
        "alice" => 510,
        "bob" => 307,
        _ => 777,
    }
}

/// The timeline of issue 7, of these label events, as GitHub answers.
fn timeline(nodes: Vec<String>) -> String {
    timeline_answer(&nodes)
}

/// One application of the ready label, as the site names it: the event
/// carries its own id, the label pin, and the actor's user id.
fn event(login: &str, id: Value, at: &str) -> String {
    labelled_event(login, id, READY_ID, &label_of("Act::Approve"), at)
}

/// The repository's labels, as GitHub answers: the ready label, pinned.
fn marks() -> String {
    marks_answer(READY_ID, &label_of("Act::Approve"))
}

/// A host whose gh answers the two reads of the judged read: the timeline
/// from timeline.json, or fails while events-fail is there, and the
/// repository's labels from marks.json. The pins name the ready label.
fn events_host(name: &str) -> World {
    let w = World::new(&format!("labels-allowed-{name}"));
    install_gh_shim(&w.home).unwrap();
    w.gh_stub(
        r#"case "$*" in
  *"number=7"*) [ ! -e "$T/events-fail" ] || exit 1; cat "$T/timeline.json" ;;
  *"labels(first: 100"*) cat "$T/marks.json" ;;
esac"#,
    );
    fs::write(
        pins(&w),
        format!("{}\t{READY_ID}\n", label_of("Act::Approve")),
    )
    .unwrap();
    fs::write(w.t().join("marks.json"), marks()).unwrap();
    w
}

fn allowed(w: &World) -> Run {
    w.sh(&format!(
        "TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS='alice bob' '{}' label allowed 7 {}",
        w.console().display(),
        label_of("Act::Approve")
    ))
}

/// Each of `logins` applies the ready label in turn, oldest first, each
/// actor carrying the site's user id of its login.
fn labelled(logins: &[&str]) -> String {
    timeline(
        logins
            .iter()
            .enumerate()
            .map(|(i, login)| {
                event(
                    login,
                    json!(uid(login)),
                    &format!("2026-10-1{}T00:00:00Z", i + 1),
                )
            })
            .collect(),
    )
}

/// `labelled` of one login, the actor carrying this user id: None is the
/// id GitHub gives for an account it cannot name.
fn labelled_id(login: &str, id: Option<u64>) -> String {
    timeline(vec![event(
        login,
        id.map(|i| json!(i)).unwrap_or(Value::Null),
        "2026-10-11T00:00:00Z",
    )])
}

/// The timeline gh answers from.
fn timeline_of(w: &World, text: &str) {
    fs::write(w.t().join("timeline.json"), text).unwrap();
}

#[test]
fn the_label_counts_when_an_allowed_account_applied_it_most_recently() {
    let w = events_host("counts");
    timeline_of(&w, &labelled(&["mallory", "bob"]));
    let r = allowed(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The judged read asks the timeline, not the REST events: the two
    // GH_API_GRAPHQL calls, the labels first, then the timeline.
    assert_eq!(
        w.gh().trim_end(),
        format!("{}\n{}", labels_call(), timeline_call())
    );
}

#[test]
fn it_does_not_when_the_last_account_is_not_allowed_or_no_event_applies_it() {
    let w = events_host("not");
    timeline_of(&w, &labelled(&["alice", "mallory"]));
    let r = allowed(&w);
    assert_eq!(r.rc, 1);
    assert_eq!(r.out, "");
    timeline_of(&w, &timeline(vec![]));
    let r = allowed(&w);
    assert_eq!(r.rc, 1);
    assert_eq!(r.out, "");
}

#[test]
fn it_does_not_when_the_allowed_login_in_any_case_comes_with_another_user_id_or_none() {
    let w = events_host("ids");
    for (login, id) in [
        ("bob", Some(99)),
        ("bob", None),
        ("Bob", Some(99)),
        ("BOB", None),
    ] {
        timeline_of(&w, &labelled_id(login, id));
        let r = allowed(&w);
        assert_eq!(r.rc, 1, "{login} {id:?}: {}", r.out);
        has(&r.out, "does not count");
    }
}

#[test]
fn events_that_cannot_be_read_are_2_not_a_refusal() {
    let w = events_host("unread");
    fs::write(w.t().join("events-fail"), "").unwrap();
    assert_eq!(allowed(&w).rc, 2);
    fs::remove_file(w.t().join("events-fail")).unwrap();
    fs::write(w.t().join("timeline.json"), r#"{"message":"Not Found"}"#).unwrap();
    assert_eq!(allowed(&w).rc, 2);
}

#[test]
fn a_home_whose_shim_cannot_be_run_is_a_stop_that_names_it_exit_78() {
    // With TEHAS_HOME set the shim is the only road to GitHub: a home whose
    // shim of the program cannot be run stops the question naming the path,
    // and never asks the PATH's program past the bot's token and the write
    // log (#3694, hard rule 2).
    let w = events_host("no-shim");
    fs::remove_file(w.home.join("shim/gh")).unwrap();
    let r = allowed(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "console label:");
    has(&r.out, &w.home.join("shim/gh").display().to_string());
}
