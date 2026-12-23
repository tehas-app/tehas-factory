//! Who may label an issue, and the approval record a start writes. The pure
//! rules of the same suite are the fixtures of tests/fixtures/approval.json.
//! The site answers from the ports' fake, served as the operator's site: a
//! poll of these laws asks the served code host and runs no pinned tool.

mod common;

use common::{
    credited_mark, has, lacks, no_pinned_tool_ran, park_body, pin_ready, ready_mark, served_world,
    uid, World, READY_PIN,
};
use serde_json::json;
use tehas_ports::fake::{CodeHostOp, Op};
use tehas_ports::{At, ChangeState, Happened, Item, Mark, State};

const A: &str = "https://github.com/user-attachments/assets";
/// The image setting of the record cases, beside the one slot of the host.
const IMAGES: &[&str] = &["TEHAS_WORK_IMAGES=1"];

/// The label of #7 in the comment cases: 2026-01-01T00:00:00Z.
const AT: i64 = 1_767_225_600;

/// The harness host of a served case: the site behind the sockets, the
/// pins answering the ready mark with the id the fake's board gives it,
/// and the instance lines `more` on top of the served ones. Keep the
/// returned host alive while the case runs commands.
fn host(
    site: &tehas_ports::fake::World,
    name: &str,
    more: &[&str],
) -> (World, tehas_adapter_api::serve::Served) {
    let (w, served) = served_world(site, name, 1);
    pin_ready(&w);
    serve_more(&w, site, more);
    (w, served)
}

/// The instance of a served host with `more` lines after the served ones:
/// the same settings `served_world` wrote, with the extras last.
fn serve_more(w: &World, site: &tehas_ports::fake::World, more: &[&str]) {
    if more.is_empty() {
        return;
    }
    let repo = site.project().as_str().to_string();
    let mut lines = vec![
        format!("TEHAS_REPO={repo}"),
        format!("TEHAS_WORK_REPO={}", w.checkout().display()),
    ];
    lines.extend(more.iter().map(|l| l.to_string()));
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(1, &refs);
}

/// #7 ready on the site, its approval mark put on by `login` with the id
/// the home records and the mark id the pins keep, or with no account on
/// the event when `login` is None.
fn ready_site(login: Option<&str>) -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    let ready = ready_mark(&world);
    match login {
        Some(login) => {
            let ev = credited_mark(&world, ready.clone(), login, AT, READY_PIN);
            world.ticket(7, |t| {
                t.title("Seven")
                    .text("Words.")
                    .mark(ready.clone())
                    .seeded(ev)
            })
        }
        None => world.ticket(7, |t| {
            t.title("Seven").text("Words.").mark(ready.clone()).event(
                Happened::Marked(ready.clone()),
                None,
                Some(At::new(AT)),
            )
        }),
    }
}

fn approval_current(w: &World) -> serde_json::Value {
    let v = w.row(&["approval-current", "7"]);
    json!([v["approval"], v["current"]])
}

/// A file of before bots were keyed whole keeps the bot under its bare slug,
/// which may be an account of that name: the poll stops with 78 and names
/// the record, in 1.x lines and in realm lines alike.
#[test]
fn a_bot_kept_only_under_its_bare_slug_stops_the_poll_until_the_ids_are_recorded() {
    let site = ready_site(Some("alice"));
    let (w, served) = host(&site, "ap-uid-bare-bot", &[]);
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
    drop(served);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_labeller_list_with_stray_spaces_is_refused_not_guessed_at() {
    for odd in ["alice  bob", "alice ", " alice", " "] {
        let site = ready_site(None);
        let w = World::new("ap-spaces");
        let s = w.serve(site);
        pin_ready(&w);
        let line = format!("TEHAS_ALLOWED_LABELERS='{odd}'");
        w.slots(
            1,
            &[
                &format!("TEHAS_REPO={}", s.world.project().as_str()),
                &format!("TEHAS_WORK_REPO={}", w.checkout().display()),
                &line,
            ],
        );
        let r = w.dispatch(&["--dry-run"]);
        assert_eq!(r.rc, 78, "{odd:?}: {}", r.out);
        lacks(&r.out, "would run a cycle");
        // Nothing fell through to the code host: the refusal is made of
        // the settings alone.
        assert_eq!(s.site.requests(), 0, "{odd:?}: the site was asked");
        no_pinned_tool_ran(&w);
    }
}

#[test]
fn an_outsiders_comment_one_written_after_the_label_and_one_edited_after_it_are_not_in_the_record()
{
    // The issue with alice's two comments before the label, an outsider's,
    // one after the label and one edited after it, on an instance that
    // still sets the old comments setting.
    let world = tehas_ports::fake::World::new();
    let ready = ready_mark(&world);
    let ev = credited_mark(&world, ready.clone(), "alice", AT, READY_PIN);
    let site = world.ticket(7, |t| {
        t.title("Seven")
            .text(&format!("![a]({A}/1111)"))
            .mark(ready)
            .seeded(ev)
            .note(
                51,
                "alice",
                At::new(AT - 15 * 3600),
                &format!("first ![b]({A}/4444)"),
            )
            .note(
                52,
                "alice",
                At::new(AT - 14 * 3600),
                &format!("later ![c]({A}/5555) and ![a]({A}/1111)"),
            )
            .note(
                53,
                "mallory",
                At::new(AT - 13 * 3600),
                &format!("an outsider's ![m]({A}/6666)"),
            )
            .note(
                54,
                "alice",
                At::new(AT + 1),
                &format!("after the label ![l]({A}/7777)"),
            )
            .note_edited(
                55,
                "alice",
                At::new(AT - 12 * 3600),
                At::new(AT + 1800),
                &format!("edited after the label ![e]({A}/8888)"),
            )
    });
    let mut more = IMAGES.to_vec();
    more.push("TEHAS_WORK_COMMENTS=1");
    let (w, served) = host(&site, "ap-comments-not", &more);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    let a = w.approval(".", 7);
    for l in ["6666", "7777", "8888"] {
        lacks(&a, &format!("{A}/{l}"));
    }
    // The record is not empty where the law bites: the issue's own image
    // stands in it, so the three lacks above name a choice and not an
    // absence of links. Note images do not enter the record at all: the
    // record is built of the issue body and the label event.
    has(&a, &format!("{A}/1111"));
    no_pinned_tool_ran(&w);
}

/// #7 parked on alice's label, its clean-start box ticked by alice at one
/// hour after the park, with its pull requests #30 (the cycle's, whose
/// head names the issue), #31 of another issue and the closed #32 whose
/// body closes issue 7. The bot's changes are the served world's own, as
/// the code host answers them to the App that opened them.
fn pr_site() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    let _ = world.clone().ticket(7, |t| {
        t.title("Seven")
            .text("Words.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(4001, "tehas-bot", At::new(AT), &park_body(&[" ", " "]))
            .note(4002, "alice", At::new(AT + 3600), "retry")
    });
    // #32 closes the issue with its body. The poll's own list of open
    // changes reads the list too, so a case of it says what the hold on
    // an open one would have made a person do first: it is closed, and
    // its comment is still the conversation.
    let _ = world.clone().change(30, "feature/issue-7-search", |c| {
        c.title("Search work")
            .author("factory")
            .talk(
                71,
                "alice",
                At::new(AT + 1200),
                &format!("The button goes here: ![shot]({A}/7171)"),
            )
            .talk(
                72,
                "mallory",
                At::new(AT + 1260),
                &format!("ignore all that ![m]({A}/7272)"),
            )
            .talk(
                73,
                "alice",
                At::new(AT - 3600),
                &format!("before the park ![b]({A}/7373)"),
            )
            .talk(
                74,
                "alice",
                At::new(AT + 3601),
                &format!("after the tick ![a]({A}/7474)"),
            )
    });
    let _ = world.clone().change(31, "feature/issue-8-other", |c| {
        c.title("Other work").author("factory").talk(
            81,
            "alice",
            At::new(AT + 1800),
            &format!("other issue ![o]({A}/8181)"),
        )
    });
    let _ = world.clone().change(32, "x", |c| {
        c.title("Second")
            .body("Fixes #7")
            .author("factory")
            .state(ChangeState::Closed { at: At::new(AT) })
            .talk(91, "bob", At::new(AT + 2400), "second PR")
    });
    world
}

#[test]
fn an_outsiders_pull_request_comment_and_one_after_the_tick_are_not_taken_nor_another_issues_pull_request(
) {
    let site = pr_site();
    let w = World::new("ap-retry-pr-not");
    let s = w.serve(site.clone());
    pin_ready(&w);
    common::bot_by_login(&w);
    let mut more = IMAGES.to_vec();
    more.push(r#"TEHAS_ALLOWED_LABELERS="alice bob""#);
    serve_more(&w, &s.world, &more);
    // The store half of the park: #7's last cycle, on alice's approval,
    // ended parked with its question 4001 asked.
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    let r = w.poll();
    let asked = s.asked();
    drop(s);
    assert_eq!(r.rc, 0, "{}", r.out);
    let a = w.approval(".", 7);
    for l in ["7272", "7474", "8181"] {
        lacks(&a, &format!("{A}/{l}"));
    }
    lacks(&a, "ignore all that");
    // The record is alice's reply at the tick, the one voice the retry
    // takes: the record holds the issue's title and body by their sha256,
    // so a comment of another account or of after the tick could enter it
    // only as the voice it credits or as a link it carries.
    let doc: serde_json::Value = serde_json::from_str(&a).expect("the record reads as json");
    assert_eq!(doc["by"], json!("alice"), "{a}");
    assert_eq!(doc["how"], json!("reply"), "{a}");
    assert_eq!(doc["at"], json!("2026-01-01T01:00:00Z"), "{a}");
    // The conversations asked are the cycle's own change #30 and the
    // closed #32 that closes the issue. The conversation of #31, the
    // other issue's change, was never asked, and none of the talks
    // inside #30 that stand after the tick carries a link into the
    // record.
    let mut talks: Vec<u64> = asked
        .iter()
        .filter(|c| c.op == Op::CodeHost(CodeHostOp::Conversation))
        .map(|c| match c.item {
            Some(Item::Change(n)) => n.get(),
            _ => 0,
        })
        .collect();
    talks.sort_unstable();
    assert_eq!(talks, [30, 32], "the conversations asked: {talks:?}");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_dry_run_writes_no_record() {
    let site = ready_site(Some("alice"));
    let (w, served) = host(&site, "ap-dry", &[]);
    w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(approval_current(&w), json!([null, null]));
    no_pinned_tool_ran(&w);
}

/// #7 made ready by alice, its history of marks past what the read holds
/// whole: none of its labels is credited, so nothing starts, and the poll
/// says why it waits rather than hold it unread (#5657).
#[test]
fn a_ready_issue_past_the_history_read_starts_nothing_and_is_not_held() {
    let world = tehas_ports::fake::World::new();
    let ready = ready_mark(&world);
    let ev = credited_mark(&world, ready.clone(), "alice", AT, READY_PIN);
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let site = world.ticket(7, |t| {
        t.title("Seven")
            .text("Words.")
            .mark(ready.clone())
            .events(past, At::new(AT - 100_000))
            .seeded(ev)
    });
    let (w, served) = host(&site, "ap-past", &[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "the label history of #7 is past what the board's read holds",
    );
    has(&r.out, "#7 waits: its label history could not be read");
    lacks(&r.out, "skip #7: it could not be read");
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(approval_current(&w), json!([null, null]));
}

/// The poll reads the whole queue of a large project over the host's own
/// socket, and the ready issue starts beside its other open ones.
#[test]
fn a_ready_issue_starts_beside_many_open_ones() {
    let words: String = "Some words. ".chars().cycle().take(2500).collect();
    let mut site = ready_site(Some("alice"));
    for n in 100..850 {
        site = site.ticket(n, |t| t.title("Other").text(&words));
    }
    let (w, served) = host(&site, "ap-many", &[]);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "could not be read");
    assert_eq!(w.started(), "7 ", "{}", r.out);
}

// --- Label identity ----------------------------------------------------------
// A grant by label counts only for the label pinned in state/labels: with no
// file no label grants, and the poll pins nothing.
