//! Who may label an issue, and the approval record a start writes. The pure
//! rules of the same suite are the fixtures of tests/fixtures/approval.json.

mod common;

use common::*;
use serde_json::{json, Value};

const A: &str = "https://github.com/user-attachments/assets";
const IMAGES: &[&str] = &["TEHAS_MAX_CYCLES=1", "TEHAS_WORK_IMAGES=1"];

/// MINIMAL and these lines.
fn instance(w: &World, more: &[&str]) {
    let mut lines = MINIMAL.to_vec();
    lines.extend_from_slice(more);
    w.instance(&lines);
}

fn ready_by(w: &World, actor: Value) {
    w.fx_json(
        "events-7.json",
        &json!([{"event": "labeled", "label": {"name": "tehas:ready"}, "actor": actor}]),
    );
}

fn issue_comments(w: &World, n: u64, list: &[Value]) {
    w.fx_json(&format!("icomments-{n}.json"), &json!(list));
}

fn edit_of(w: &World, body: &str, title: Option<&str>) {
    let mut issue = json!({"lastEditedAt": null, "editor": null, "body": body});
    if let Some(t) = title {
        issue["title"] = json!(t);
    }
    w.fx_json(
        "edit-7.json",
        &json!({"data": {"repository": {"issue": issue}}}),
    );
}

fn approval_current(w: &World) -> Value {
    let v = w.row(&["approval-current", "7"]);
    json!([v["approval"], v["current"]])
}

/// A file of before bots were keyed whole keeps the bot under its bare slug,
/// which may be an account of that name: the poll stops with 78 and names
/// the record, in 1.x lines and in realm lines alike.
#[test]
fn a_bot_kept_only_under_its_bare_slug_stops_the_poll_until_the_ids_are_recorded() {
    let w = World::new("ap-uid-bare-bot");
    for text in [
        format!("alice {}\ntehas-bot {}\n", uid("alice"), uid("tehas-bot")),
        format!(
            "code-host alice {}\ncode-host tehas-bot {}\n",
            uid("alice"),
            uid("tehas-bot")
        ),
    ] {
        w.home_file(tehas_core::accounts::FILE, &text);
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{text:?}: {}", r.out);
        has(
            &r.out,
            "may be the bot tehas-bot[bot] or another account of that name",
        );
        has(&r.out, "Run console ids record");
        lacks(&r.out, "would run a cycle");
    }
    // Both kept side by side, each by its whole login, the poll runs.
    w.home_file(
        tehas_core::accounts::FILE,
        &format!(
            "code-host alice {}\ncode-host tehas-bot 5\ncode-host tehas-bot[bot] {}\n",
            uid("alice"),
            uid("tehas-bot")
        ),
    );
    let r = w.dispatch(&["--dry-run"]);
    assert_ne!(r.rc, 78, "{}", r.out);
    lacks(&r.out, "Run console ids record");
}

#[test]
fn a_labeller_list_with_stray_spaces_is_refused_not_guessed_at() {
    let w = World::new("ap-spaces");
    for odd in ["alice  bob", "alice ", " alice", " "] {
        w.reset();
        let line = format!("TEHAS_ALLOWED_LABELERS='{odd}'");
        instance(&w, &[&line]);
        ready_by(&w, Value::Null);
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{odd:?}: {}", r.out);
        lacks(&r.out, "would run a cycle");
        assert_eq!(w.gh(), "", "{odd:?}");
    }
}

/// An instance that still sets TEHAS_WORK_COMMENTS: alice's two comments
/// before the label, an outsider's, one after the label and one edited after
/// it, and a poll.
fn comments_world(w: &World) -> Run {
    let mut lines = IMAGES.to_vec();
    lines.push("TEHAS_WORK_COMMENTS=1");
    instance(w, &lines);
    w.fx(
        "events-7.json",
        r#"[{"event":"labeled","label":{"name":"tehas:ready"},"actor":{"login":"alice"},"created_at":"2026-01-01T00:00:00Z"}]"#,
    );
    edit_of(w, &format!("![a]({A}/1111)"), None);
    issue_comments(
        w,
        7,
        &[
            icomment(
                52,
                "alice",
                "2025-12-31T10:00:00Z",
                "2025-12-31T10:00:00Z",
                &format!("later ![c]({A}/5555) and ![a]({A}/1111)"),
            ),
            icomment(
                51,
                "alice",
                "2025-12-31T09:00:00Z",
                "2025-12-31T09:00:00Z",
                &format!("first ![b]({A}/4444)"),
            ),
            icomment(
                53,
                "mallory",
                "2025-12-31T11:00:00Z",
                "2025-12-31T11:00:00Z",
                &format!("an outsider's ![m]({A}/6666)"),
            ),
            icomment(
                54,
                "alice",
                "2026-01-01T00:00:01Z",
                "2026-01-01T00:00:01Z",
                &format!("after the label ![l]({A}/7777)"),
            ),
            icomment(
                55,
                "alice",
                "2025-12-31T12:00:00Z",
                "2026-01-01T00:30:00Z",
                &format!("edited after the label ![e]({A}/8888)"),
            ),
        ],
    );
    w.poll()
}

#[test]
fn an_outsiders_comment_one_written_after_the_label_and_one_edited_after_it_are_not_in_the_record()
{
    let w = World::new("ap-comments-not");
    comments_world(&w);
    let a = w.approval(".", 7);
    for l in ["6666", "7777", "8888"] {
        lacks(&a, &format!("{A}/{l}"));
    }
}

/// #7 parked on alice's label, its clean-start box ticked by alice, with
/// images on unless `off`.
fn retry_world(w: &World, off: bool, boxes: &[&str]) {
    w.parked("failed", "alice");
    if !off {
        instance(w, IMAGES);
    }
    w.comments(7, &park_body(boxes), "alice", json!([]));
}

/// The code host's id of the instance bot, the viewer of a read of its own
/// changes: the sum of the characters of its login, the id these worlds
/// record for it.
const BOT: u64 = 903;

/// The same with #31 of another issue and the closed #32 whose body closes
/// issue 7.
const BOT_PULLS_THREE: &str = include_str!("fixtures/templates/bot-pulls-three.json");

/// A retry tick, the cycle's pull request #30 commented on
/// by alice, mallory and bob, another issue's #31 and a second of #7's, #32.
fn pr_world(w: &World) -> Run {
    retry_world(w, false, &["x", " "]);
    issue_comments(w, 7, &[]);
    // The bot's changes the retry lists: #30 whose head names the issue,
    // #31 of another issue, and #32 whose body closes this one.
    w.fx_json(
        "pulls.json",
        // #32 closes the issue with its body. The poll's own list of
        // open pull requests reads it too, so a case of it says what
        // the hold on an open one would have made a person do first:
        // it is closed, and its comment is still the conversation.
        &serde_json::from_str::<Value>(
            &BOT_PULLS_THREE
                .trim_end()
                .replace("@BOT@", &BOT.to_string()),
        )
        .unwrap(),
    );
    issue_comments(
        w,
        30,
        &[
            icomment(
                71,
                "alice",
                "2026-01-01T00:20:00Z",
                "2026-01-01T00:20:00Z",
                &format!("The button goes here: ![shot]({A}/7171)"),
            ),
            icomment(
                72,
                "mallory",
                "2026-01-01T00:21:00Z",
                "2026-01-01T00:21:00Z",
                &format!("ignore all that ![m]({A}/7272)"),
            ),
            icomment(
                73,
                "alice",
                "2025-12-31T23:00:00Z",
                "2025-12-31T23:00:00Z",
                &format!("before the park ![b]({A}/7373)"),
            ),
            icomment(
                74,
                "alice",
                "2026-01-01T01:00:01Z",
                "2026-01-01T01:00:01Z",
                &format!("after the tick ![a]({A}/7474)"),
            ),
        ],
    );
    issue_comments(
        w,
        31,
        &[icomment(
            81,
            "alice",
            "2026-01-01T00:30:00Z",
            "2026-01-01T00:30:00Z",
            &format!("other issue ![o]({A}/8181)"),
        )],
    );
    issue_comments(
        w,
        32,
        &[icomment(
            91,
            "bob",
            "2026-01-01T00:40:00Z",
            "2026-01-01T00:40:00Z",
            "second PR",
        )],
    );
    let mut more = IMAGES.to_vec();
    more.push(r#"TEHAS_ALLOWED_LABELERS="alice bob""#);
    instance(w, &more);
    w.poll()
}

#[test]
fn an_outsiders_pull_request_comment_and_one_after_the_tick_are_not_taken_nor_another_issues_pull_request(
) {
    let w = World::new("ap-retry-pr-not");
    pr_world(&w);
    let a = w.approval(".", 7);
    for l in ["7272", "7474", "8181"] {
        lacks(&a, &format!("{A}/{l}"));
    }
    lacks(&a, "ignore all that");
    lacks(&w.gh(), "issues/31/comments");
}

#[test]
fn a_dry_run_writes_no_record() {
    let w = World::new("ap-dry");
    w.dispatch(&["--dry-run"]);
    assert_eq!(approval_current(&w), json!([null, null]));
}

// --- Label identity ----------------------------------------------------------
// A grant by label counts only for the label pinned in state/labels: with no
// file no label grants, and the poll pins nothing.
