use super::*;
use crate::text::body_sha256;
use serde_json::json;
use tehas_core::text::masked;

const AT: &str = "2026-11-01T10:00:00Z";
const BODY: &str = "Do the thing.";

fn settings() -> Settings {
    Settings::parse(&json!({
        "TEHAS_ALLOWED_LABELERS": "alice bob",
        "TEHAS_MILLWRIGHT_LOGIN": "acme-millwright[bot]",
    }))
}

fn labelled(by: &str) -> Events {
    Events::Read(vec![Event {
        event: "labeled".into(),
        label: LABEL.into(),
        actor: by.into(),
        at: Some(AT.into()),
    }])
}

fn comment(by: &str, at: &str, body: &str) -> Value {
    json!({"databaseId": 5, "author": {"login": by}, "body": body, "createdAt": at,
        "lastEditedAt": null, "editor": null})
}

fn comments(list: Vec<Value>) -> Value {
    json!({"data": {"repository": {"issue": {"comments": {"nodes": list}}}}})
}

fn ask_comment(by: &str) -> Value {
    comment(
        by,
        "2026-11-01T09:58:00Z",
        "<!-- tehas:millwright issue=7 action=finish -->\nThe flaky test in other.rs failed, not the change.",
    )
}

fn approved() -> Value {
    json!({"at": "2026-10-30T10:00:00Z", "by": "alice", "how": "approved",
        "body_sha256": body_sha256(&json!({"body": BODY})), "proof": "event"})
}

fn ask(by: &str) -> Ask {
    Ask {
        n: 7,
        events: labelled(by),
        comments: comments(vec![ask_comment(by)]),
        edit: json!({"body": BODY, "title": "T", "lastEditedAt": null, "editor": null}),
        doubted: Default::default(),
        approval: Ok(Some(approved())),
        running: false,
    }
}

const REASON: &str = "The flaky test in other.rs failed, not the change.";

#[derive(Default)]
struct Fake {
    unlabel_fails: bool,
    answer: Option<Result<String, String>>,
    unlabelled: Vec<u64>,
    finished: Vec<(u64, String)>,
    said: Vec<(u64, String)>,
    /// The acts recorded: issue, asker and the label event's moment.
    acted: Vec<(u64, String, String)>,
    /// The markers beside each text said, in the same order.
    markers: Vec<Vec<Marker>>,
    lines: Vec<String>,
    /// What the report is given.
    held: Vec<Held>,
    /// Why the approval does not let the millwright's finish begin.
    over: Option<Halt>,
}

impl Hands for Fake {
    fn goes(&mut self, _: String) -> bool {
        true
    }
    fn stands(&mut self, _: u64, _: &Base) -> Result<(), Halt> {
        self.over.clone().map_or(Ok(()), Err)
    }
    fn unlabel(&mut self, n: u64) -> bool {
        self.unlabelled.push(n);
        !self.unlabel_fails
    }
    fn acted(&mut self, n: u64, by: &str, at: &str) {
        self.acted.push((n, by.to_string(), at.to_string()));
    }
    fn finish(&mut self, n: u64, reason: &str) -> Result<String, String> {
        self.finished.push((n, reason.to_string()));
        self.answer
            .clone()
            .unwrap_or_else(|| Ok("https://github.com/acme/widget/pull/9".into()))
    }
    fn say(&mut self, n: u64, reply: Reply) {
        self.said.push((n, reply.text));
        self.markers.push(reply.markers);
    }
    fn log(&mut self, line: String) {
        self.lines.push(line);
    }
    fn held(&mut self, held: Held) {
        self.held.push(held);
    }
}

/// Who credits each approval of `snap`, as a poll judges its events.
fn credits_of(snap: &str) -> Credits {
    let c = settings();
    let who = crate::case_credits::Who {
        allowed: &c.allowed,
        bot: &c.bot_login,
        millwright: &c.millwright,
    };
    crate::case_credits::of_snapshot(snap, &who, &Default::default())
}

/// The ask with the `rawBody` the fixtures' loader gives.
fn filled(mut a: Ask) -> Ask {
    let record = a.edit.as_object_mut();
    if let Some(r) = record.filter(|r| !r.is_empty() && r.get("failed") != Some(&json!(true))) {
        let body = r.get("body").filter(|b| !b.is_null());
        let body = body.cloned().unwrap_or_else(|| json!(""));
        r.entry("rawBody").or_insert(body);
    }
    a
}

fn run(a: Ask, f: &mut Fake) {
    let a = filled(a);
    // The ask's events as GitHub's REST answer gives them.
    let events = match &a.events {
        Events::Read(v) => v
            .iter()
            .map(|e| {
                json!({"event": e.event, "label": {"name": e.label},
                    "actor": if e.actor.is_empty() { Value::Null } else { json!({"login": e.actor}) },
                    "created_at": e.at})
            })
            .collect(),
        _ => json!({"failed": true}),
    };
    let snap = json!({"issues": {a.n.to_string(): {"events": events,
        "work": {"labels": [{"name": LABEL}]}}}});
    step(&settings(), &credits_of(&snap.to_string()), &[a], f);
}

mod text;

/// An ask whose label event carries no id is no one's proof: it is ignored,
/// and the label stays.
#[test]
fn a_finish_ask_with_no_event_id_is_ignored() {
    let snap = json!({"issues": {"7": {"events": [{"event": "labeled", "label": {"name": LABEL},
        "actor": {"login": "alice"}, "created_at": AT, "id": null}],
        "work": {"labels": [{"name": LABEL}]}}}});
    let mut f = Fake::default();
    step(
        &settings(),
        &credits_of(&snap.to_string()),
        &[ask("alice")],
        &mut f,
    );
    assert!(f.unlabelled.is_empty() && f.finished.is_empty());
    assert_eq!(
        f.lines,
        ["ignore #7: tehas:finish grants nothing: its label event carries no id"]
    );
}

/// A user whose login folds as the millwright app's, with another id, is not
/// the millwright: its ask is a stranger's, though a person approved.
#[test]
fn a_lookalike_of_the_millwright_with_another_id_asks_nothing() {
    let snap = json!({"issues": {"7": {"events": [{"event": "labeled", "label": {"name": LABEL},
        "actor": {"login": "acme-millwright", "id": "U_lookalike"}, "created_at": AT}],
        "work": {"labels": [{"name": LABEL}]}}}});
    let mut f = Fake::default();
    step(
        &settings(),
        &credits_of(&snap.to_string()),
        &[ask("acme-millwright")],
        &mut f,
    );
    assert!(f.unlabelled.is_empty() && f.finished.is_empty() && f.acted.is_empty());
    assert_eq!(
        f.lines,
        [format!(
            "ignore #7: {LABEL} was applied by 'acme-millwright', not an allowed account"
        )]
    );
}

/// The lookalike on a default host, the approvers read from the settings
/// and `state/account-ids` as a poll reads them: the millwright is the
/// factory's app by login, and a user `factory-bot` with another id puts
/// the label on a parked, approved issue. Nothing finishes.
#[test]
fn on_a_default_host_a_user_named_as_the_app_finishes_nothing() {
    use crate::read::credit::Reads;
    use std::collections::BTreeMap;
    use std::num::NonZeroU64;
    use tehas_core::credit::PinState;
    use tehas_core::label_pins::Record;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        Account, AccountId, AccountKind, Act, Actor, At, Caller, EventId, Got, Happened, Login,
        Mark, MarkHeld, MarkId, Realm, Scope, Site, State, TicketEvent, Tickets, Took, Whole,
    };
    const FINISH_ID: &str = "LA_finish";
    let c = Settings::parse(&json!({
        "TEHAS_ALLOWED_LABELERS": "alice",
        "TEHAS_BOT_LOGIN": "factory-bot[bot]",
        "TEHAS_MILLWRIGHT_LOGIN": "factory-bot[bot]",
    }));
    let d = tehas_core::testdir::TestDir::new("finish-lookalike-default");
    let file = d.path().join(tehas_core::accounts::FILE);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "code-host alice 101\ncode-host factory-bot[bot] 9\n").unwrap();
    let approvers = crate::read::credit::approvers(d.path(), &c);

    let mut by = Account::new(
        Realm::CodeHost,
        Login::new("factory-bot"),
        AccountKind::Person,
    );
    by.id = Some(AccountId::new("77"));
    let mut e = TicketEvent::new(Happened::Marked(Mark::Act(Act::Finish)));
    e.by = Some(by);
    e.at = tehas_core::time::from_iso(AT).map(At::new);
    e.event_id = Some(EventId::new("LE_finish"));
    e.mark_id = Some(MarkId::new(FINISH_ID));
    let world = World::new().ticket(7, |t| {
        t.title("t")
            .mark(Mark::State(State::NeedsPerson))
            .mark(Mark::Act(Act::Finish))
            .seeded(e)
    });
    // The board answers finish with the pinned id, as a site answers every
    // label it carries with one (#4050).
    world.board_id(&Mark::Act(Act::Finish), FINISH_ID);
    let label = crate::read::board::fake::label;
    let open = crate::read::board::fake::work(&world);
    let marks = || -> Got<Whole<MarkHeld>> {
        Ok(Whole::new(vec![MarkHeld::new(
            Mark::Act(Act::Finish),
            MarkId::new(FINISH_ID),
        )]))
    };
    let pins: BTreeMap<String, String> = [(label(&Mark::Act(Act::Finish)), FINISH_ID.to_string())]
        .into_iter()
        .collect();
    let pins = PinState::of(&Ok(Record::Kept(pins)));
    // The histories from the world, the repository's marks as pinned.
    struct Read<'a>(&'a mut dyn Tickets, Got<Whole<MarkHeld>>);
    impl Reads for Read<'_> {
        fn history(&mut self, n: NonZeroU64) -> Got<Took<TicketEvent>> {
            Reads::history(&mut *self.0, n)
        }
        fn marks(&mut self) -> Got<Whole<MarkHeld>> {
            self.1.clone()
        }
    }
    let site = FakeSite::new(&world);
    let mut t = site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("test"))
        .unwrap();
    let judged = crate::read::credit::judge(
        &mut Read(&mut *t, marks()),
        &open,
        &Default::default(),
        &Default::default(),
        &Default::default(),
        &marks(),
        &pins,
        &approvers,
        &label,
        Some(&Default::default()),
    );

    let mut f = Fake::default();
    step(&c, &judged.credits, &[ask("factory-bot")], &mut f);
    assert!(
        f.unlabelled.is_empty() && f.finished.is_empty() && f.acted.is_empty(),
        "{:?}",
        f.lines
    );
    assert_eq!(
        f.lines,
        [format!(
            "ignore #7: {LABEL} was applied by 'factory-bot', not an allowed account"
        )]
    );
}

#[test]
fn an_allowed_ask_runs_the_finish_takes_the_label_off_and_gives_the_url() {
    let mut f = Fake::default();
    run(ask("bob"), &mut f);
    assert_eq!(f.unlabelled, [7]);
    assert_eq!(f.finished, [(7, REASON.to_string())]);
    // The person's ask is recorded as an act, keyed on the label's moment.
    assert_eq!(f.acted, [(7, "bob".to_string(), AT.to_string())]);
    assert_eq!(f.said.len(), 1);
    let said = &f.said[0].1;
    assert_eq!(f.markers, [vec![finish(7, FinishResult::Opened)]]);
    assert!(!tehas_core::text::has_marker(said), "{said}");
    assert!(
        said.contains("https://github.com/acme/widget/pull/9"),
        "{said}"
    );
    assert_eq!(
        f.lines,
        [format!(
            "finish #7: opened https://github.com/acme/widget/pull/9, asked by bob (label): {REASON}"
        )]
    );
}

#[test]
fn the_millwright_asks_on_a_persons_approval() {
    let mut f = Fake::default();
    run(ask("acme-millwright"), &mut f);
    assert_eq!(f.finished.len(), 1);
    // The millwright's own ask is the factory acting: no act of a person to
    // record, so nothing is raised.
    assert!(f.acted.is_empty(), "{:?}", f.acted);
    assert!(
        f.lines[0].contains("asked by acme-millwright (millwright)"),
        "{:?}",
        f.lines
    );
    // A millwright start on record rests on the person's approval.
    let mut a = ask("acme-millwright[bot]");
    let mut r = approved();
    r = json!({"at": "2026-10-31T10:00:00Z", "by": "acme-millwright", "how": "millwright",
        "rests_on": r});
    a.approval = Ok(Some(r));
    a.comments = comments(vec![ask_comment("acme-millwright[bot]")]);
    let mut f = Fake::default();
    run(a, &mut f);
    assert_eq!(f.finished.len(), 1, "{:?}", f.lines);
}

/// An edit or a rename since by another account with the approver's login
/// refuses the finish. The log has the reason and what heals it, and the issue
/// is told only that its text was changed.
#[test]
fn a_change_by_another_account_of_the_approver_s_login_refuses_and_the_log_says_why() {
    let by = json!({"login": "alice#990001", "databaseId": 990001, "claims": "alice", "doubt": "other-id"});
    let at = "2026-10-31T00:00:00Z";
    let edited = json!({"body": BODY, "rawBody": BODY, "title": "T", "lastEditedAt": at, "editor": by,
        "userContentEdits": {"totalCount": 1, "nodes": [{"editedAt": at, "editor": by}]}});
    let renamed = json!([{"event": "renamed", "actor": by, "created_at": at}]);
    for (edit, events) in [(Some(edited), json!([])), (None, renamed)] {
        let mut a = filled(ask("acme-millwright"));
        a.doubted = crate::snapshot::Snapshot::parse(
            &json!({"issues": {"7": {"edit": edit, "events": events}}}),
        )
        .issues[&7]
            .doubted
            .clone();
        assert_eq!(a.doubted.len(), 1);
        if let Some(edit) = edit {
            a.edit = edit;
        }
        let (Events::Read(all), Events::Read(more)) = (&mut a.events, Events::parse(&events))
        else {
            unreachable!()
        };
        all.splice(0..0, more);
        let mut f = Fake::default();
        run(a, &mut f);
        assert!(f.finished.is_empty(), "{:?}", f.lines);
        assert_eq!(f.unlabelled, [7]);
        let line = "WARN: #7: an edit of alice is there and does not count: it has another user id";
        assert!(
            f.lines
                .iter()
                .any(|l| l.starts_with(line) && l.contains("--accept-id alice")),
            "{:?}",
            f.lines
        );
        let said = &f.said[0].1;
        assert!(said.contains("changed since alice approved it"), "{said}");
        assert!(
            !said.contains("990001") && !said.contains("user id"),
            "{said}"
        );
    }
}

/// H1, the millwright's ask: it runs on the base, so a row of no proof, a
/// row by an account the list no longer names and a derived row resting on
/// neither are each refused with the label taken off, as no person approved
/// a cycle. The host's own row needs no list.
#[test]
fn a_record_without_proof_is_no_base_of_the_millwrights_finish() {
    let none_of_them = [
        // The row of a store of before the proof, or one written without
        // the claim's event.
        |a: &mut Ask| {
            let mut r = approved();
            r.as_object_mut().unwrap().remove("proof");
            a.approval = Ok(Some(r));
        },
        // The same row by an account the list no longer names.
        |a: &mut Ask| {
            let mut r = approved();
            r["by"] = json!("mallory");
            a.approval = Ok(Some(r));
        },
        // A derived row whose root holds no proof.
        |a: &mut Ask| {
            let mut r = approved();
            r.as_object_mut().unwrap().remove("proof");
            a.approval = Ok(Some(json!({
                "at": "2026-10-31T10:00:00Z", "by": "acme-millwright",
                "how": "millwright", "rests_on": r})));
        },
    ];
    for change in none_of_them {
        let mut a = ask("acme-millwright");
        change(&mut a);
        let mut f = Fake::default();
        run(a, &mut f);
        assert!(f.finished.is_empty(), "{:?}", f.lines);
        assert_eq!(f.unlabelled, [7], "{:?}", f.lines);
        assert!(
            f.said[0].1.contains("no person approved a cycle of it"),
            "{:?}",
            f.said
        );
    }
    // The host's own row, whose proof is the host's, needs no list.
    let mut a = ask("acme-millwright");
    a.approval = Ok(Some(json!({"at": "2026-10-30T10:00:00Z", "by": "host",
        "how": "host", "body_sha256": body_sha256(&json!({"body": BODY})),
        "proof": "host"})));
    let mut f = Fake::default();
    run(a, &mut f);
    assert_eq!(f.finished.len(), 1, "{:?}", f.lines);
}

/// #2571: a host approval names no account. An edit or a rename in its own
/// second by an outside account called `host` is after it and refuses the
/// finish; the same change a second earlier does not.
#[test]
fn a_change_in_the_second_of_a_host_approval_by_an_account_called_host_refuses() {
    let since = "2026-10-30T10:00:00Z";
    let host = || {
        let mut r = approved();
        r["by"] = json!("host");
        r["how"] = json!("host");
        r["proof"] = json!("host");
        json!({"at": "2026-10-31T10:00:00Z", "by": "acme-millwright", "how": "millwright",
            "rests_on": r})
    };
    let edited = |at: &str| {
        let mut a = ask("acme-millwright");
        a.approval = Ok(Some(host()));
        a.edit = json!({"body": BODY, "title": "T", "lastEditedAt": at,
            "editor": {"login": "host"}});
        a
    };
    let renamed = |at: &str| {
        let mut a = ask("acme-millwright");
        a.approval = Ok(Some(host()));
        let Events::Read(ev) = &mut a.events else {
            unreachable!()
        };
        ev.insert(
            0,
            Event {
                event: "renamed".into(),
                label: String::new(),
                actor: "host".into(),
                at: Some(at.into()),
            },
        );
        a
    };
    for a in [edited(since), renamed(since)] {
        let mut f = Fake::default();
        run(a, &mut f);
        assert!(f.finished.is_empty(), "{:?}", f.lines);
        assert!(
            f.said[0].1.contains("changed since host approved it"),
            "{}",
            f.said[0].1
        );
    }
    for a in [
        edited("2026-10-30T09:59:59Z"),
        renamed("2026-10-30T09:59:59Z"),
    ] {
        let mut f = Fake::default();
        run(a, &mut f);
        assert_eq!(f.finished.len(), 1, "{:?}", f.lines);
    }
}

#[test]
fn a_refusal_of_the_command_takes_the_label_off_and_gives_its_line() {
    for why in [
        "no workspace is kept for it",
        "its branch has no commit of its own",
        "a pull request is open for it",
        "the rebase onto main conflicts",
    ] {
        let mut f = Fake {
            answer: Some(Err(why.into())),
            ..Fake::default()
        };
        run(ask("alice"), &mut f);
        assert_eq!(f.unlabelled, [7]);
        let said = &f.said[0].1;
        assert_eq!(f.markers, [vec![finish(7, FinishResult::Refused)]]);
        assert!(said.contains(why), "{said}");
        assert_eq!(
            f.lines,
            [format!("finish #7: refused, asked by alice (label): {why}")]
        );
    }
}

#[test]
fn a_rule_not_met_takes_the_label_off_runs_nothing_and_says_why() {
    let cases: Vec<(Ask, &str)> = vec![
        (
            Ask {
                running: true,
                ..ask("alice")
            },
            "a cycle of it is running",
        ),
        (
            Ask {
                comments: comments(vec![]),
                ..ask("alice")
            },
            "no comment of alice",
        ),
        (
            Ask {
                comments: comments(vec![ask_comment("bob")]),
                ..ask("alice")
            },
            "no comment of alice",
        ),
        (
            Ask {
                comments: comments(vec![comment(
                    "alice",
                    "2026-11-01T09:40:00Z",
                    "<!-- tehas:millwright issue=7 action=finish -->\nToo old.",
                )]),
                ..ask("alice")
            },
            "no comment of alice",
        ),
        (
            Ask {
                comments: comments(vec![comment(
                    "alice",
                    "2026-11-01T09:58:00Z",
                    "<!-- tehas:millwright issue=8 action=finish -->\nAnother issue.",
                )]),
                ..ask("alice")
            },
            "no comment of alice",
        ),
        (
            Ask {
                comments: comments(vec![comment(
                    "alice",
                    "2026-11-01T09:58:00Z",
                    "<!-- tehas:millwright issue=7 action=finish -->\n  ",
                )]),
                ..ask("alice")
            },
            "gives no reason",
        ),
        (
            Ask {
                comments: comments(vec![{
                    let mut c = ask_comment("alice");
                    c["lastEditedAt"] = json!("2026-11-01T10:05:00Z");
                    c["editor"] = json!({"login": "alice"});
                    c
                }]),
                ..ask("alice")
            },
            "edited after the label",
        ),
        (
            Ask {
                approval: Ok(None),
                ..ask("acme-millwright")
            },
            "no person approved a cycle of it",
        ),
        (
            Ask {
                edit: json!({"body": "Another text.", "title": "T"}),
                ..ask("acme-millwright")
            },
            "its text is not the text alice approved",
        ),
        (
            Ask {
                edit: json!({"body": BODY, "title": "T", "lastEditedAt": "2026-10-31T00:00:00Z",
                    "editor": {"login": "mallory"}}),
                ..ask("acme-millwright")
            },
            "changed since alice approved it",
        ),
        (
            // An allowed account's last edit does not clear an outside one.
            Ask {
                edit: json!({"body": BODY, "title": "T", "lastEditedAt": "2026-10-31T00:00:00Z",
                    "editor": {"login": "alice"}, "userContentEdits": {"totalCount": 2, "nodes": [
                        {"editedAt": "2026-10-30T12:00:00Z", "editor": {"login": "mallory"}},
                        {"editedAt": "2026-10-31T00:00:00Z", "editor": {"login": "alice"}}]}}),
                ..ask("acme-millwright")
            },
            "changed since alice approved it",
        ),
        (
            // GitHub stamps to the second: an edit in the approval's second
            // may be after it.
            Ask {
                edit: json!({"body": BODY, "title": "T", "lastEditedAt": "2026-10-30T10:00:00Z",
                    "editor": {"login": "mallory"}}),
                ..ask("acme-millwright")
            },
            "changed since alice approved it",
        ),
    ];
    for (a, want) in cases {
        let mut f = Fake::default();
        run(a, &mut f);
        assert_eq!(f.unlabelled, [7], "{want}");
        assert!(f.finished.is_empty(), "{want}");
        assert_eq!(f.said.len(), 1, "{want}");
        assert!(f.said[0].1.contains(want), "{want}: {}", f.said[0].1);
        assert!(
            f.lines[0].starts_with("finish #7: refused, asked by "),
            "{:?}",
            f.lines
        );
    }
}

#[test]
fn an_ask_from_someone_not_allowed_is_ignored() {
    let mut f = Fake::default();
    run(ask("mallory"), &mut f);
    assert!(f.unlabelled.is_empty());
    assert!(f.finished.is_empty());
    assert!(f.said.is_empty());
    assert_eq!(
        f.lines,
        ["ignore #7: tehas:finish was applied by 'mallory', not an allowed account"]
    );
}

#[test]
fn what_cannot_be_read_waits_with_the_label_on() {
    let cases = [
        Ask {
            events: Events::Failed,
            ..ask("alice")
        },
        Ask {
            comments: json!({"failed": true}),
            ..ask("alice")
        },
        Ask {
            approval: Err(()),
            ..ask("acme-millwright")
        },
        Ask {
            edit: json!({"body": BODY, "title": "T", "lastEditedAt": "2026-10-31T00:00:00Z",
                "editor": {"login": "alice"}, "userContentEdits": {"failed": true}}),
            ..ask("acme-millwright")
        },
        Ask {
            edit: json!({"body": BODY, "title": "T", "lastEditedAt": "2026-10-31T00:00:00Z",
                "editor": {"login": "alice"}, "userContentEdits": {"unjudged": true}}),
            ..ask("acme-millwright")
        },
    ];
    for a in cases {
        let mut f = Fake::default();
        run(a, &mut f);
        assert!(f.unlabelled.is_empty());
        assert!(f.finished.is_empty());
        assert!(
            f.lines[0].starts_with("wait #7: tehas:finish waits: "),
            "{:?}",
            f.lines
        );
    }
}

#[test]
fn an_edited_reason_whose_editor_is_not_named_waits_with_the_label_on() {
    let edited = |at: &str, by: &str| {
        let mut c = ask_comment("alice");
        c["lastEditedAt"] = json!(at);
        c["editor"] = json!({"login": by});
        if by == crate::read::comments::UNNAMED {
            c["editor"]["claims"] = json!("alice");
            c["editor"]["doubt"] = json!("no-editor");
        }
        Ask {
            comments: comments(vec![c]),
            ..ask("alice")
        }
    };
    let before = "2026-11-01T09:59:00Z";
    let mut f = Fake::default();
    run(edited(before, crate::read::comments::UNNAMED), &mut f);
    assert!(f.unlabelled.is_empty() && f.finished.is_empty());
    assert!(f.said.is_empty() && f.acted.is_empty());
    assert!(f.lines[0].starts_with("wait #7: "), "{:?}", f.lines);
    assert!(f.lines[0].contains("in a new comment"), "{:?}", f.lines);
    // The asker's own edit goes on; another's, or one after the label, is
    // refused as before.
    let mut f = Fake::default();
    run(edited(before, "alice"), &mut f);
    assert_eq!(f.finished.len(), 1);
    for (at, by) in [
        (before, "mallory"),
        ("2026-11-01T10:05:00Z", crate::read::comments::UNNAMED),
    ] {
        let mut f = Fake::default();
        run(edited(at, by), &mut f);
        assert_eq!((f.unlabelled.len(), f.finished.len()), (1, 0), "{by}");
    }
}

#[test]
fn a_label_that_did_not_come_off_runs_nothing() {
    let mut f = Fake {
        unlabel_fails: true,
        ..Fake::default()
    };
    run(ask("alice"), &mut f);
    assert!(f.finished.is_empty());
    assert!(f.said.is_empty());
    assert!(f.acted.is_empty(), "an ask still labelled records no act");
}

#[test]
fn the_asked_issues_are_those_with_the_label() {
    let snap = json!({"issues": {
        "1": {"work": {"labels": [{"name": LABEL}]}},
        "7": {"work": {"labels": [{"name": "bug"}, {"name": LABEL}]}},
        "8": {"work": {"labels": [{"name": "tehas:ready"}]}},
        "12": {"work": {"labels": [{"name": LABEL}]}},
    }});
    assert_eq!(asked(&snap), [1, 7, 12]);
}

#[test]
fn asks_of_accounts_not_allowed_take_no_turn_of_the_poll() {
    let ev = |by: &str| json!([{"event": "labeled", "label": {"name": LABEL}, "actor": {"login": by}, "created_at": AT}]);
    let issue = |by: &str| json!({"work": {"labels": [{"name": LABEL}]}, "events": ev(by)});
    let snap = json!({"issues": {
        "2": issue("mallory"), "3": issue("mallory"), "4": issue("mallory"),
        "5": {"work": {"labels": [{"name": LABEL}]}, "events": {"failed": true}},
        "9": issue("alice"), "10": issue("acme-millwright"), "11": issue("bob"),
    }});
    let (asks, ignored) = counted(&credits_of(&snap.to_string()), &snap);
    assert_eq!(asks, [5, 9, 10, 11]);
    assert_eq!(
        ignored,
        [2, 3, 4].map(|n| format!(
            "ignore #{n}: tehas:finish was applied by 'mallory', not an allowed account"
        ))
    );
}

#[test]
fn an_ask_taken_off_since_it_was_given_runs_nothing() {
    let applied = Event {
        event: "labeled".into(),
        label: LABEL.into(),
        actor: "alice".into(),
        at: Some(AT.into()),
    };
    let removed = Event {
        event: "unlabeled".into(),
        at: Some("2026-11-01T10:01:00Z".into()),
        ..applied.clone()
    };
    let mut f = Fake::default();
    run(
        Ask {
            events: Events::Read(vec![applied, removed]),
            ..ask("alice")
        },
        &mut f,
    );
    assert!(f.unlabelled.is_empty());
    assert!(f.finished.is_empty());
    assert!(f.said.is_empty());
    assert_eq!(
        f.lines,
        ["ignore #7: tehas:finish was taken off by 'alice' since it was applied"]
    );
}

fn ran(status: Option<i32>, out: &str, err: &str) -> Ran {
    Ran {
        status,
        out: out.into(),
        err: err.into(),
        truncated: false,
        unread: false,
    }
}

#[test]
fn the_command_is_read_by_its_exit_and_its_one_line() {
    let url = "https://github.com/acme/widget/pull/9";
    assert_eq!(
        outcome(7, &ran(Some(0), &format!("{url}\n"), ""), 300),
        Ok(url.into())
    );
    assert_eq!(
        outcome(7, &ran(Some(0), "", ""), 300),
        Err("tehas-cycle finish printed no pull request".into())
    );
    assert_eq!(
        outcome(
            7,
            &ran(
                Some(1),
                "",
                "tehas-cycle: finish: #7: no workspace is kept for it\n"
            ),
            300
        ),
        Err("no workspace is kept for it".into())
    );
    assert_eq!(
        outcome(7, &ran(Some(78), "", ""), 300),
        Err("tehas-cycle finish could not run (exit 78)".into())
    );
    assert_eq!(
        outcome(7, &ran(None, "", "tehas-cycle could not be run"), 300),
        Err("tehas-cycle finish could not be run".into())
    );
    assert_eq!(
        outcome(7, &ran(None, "", ""), 300),
        Err("tehas-cycle finish did not end within 300 seconds".into())
    );
}

#[test]
fn a_line_that_is_not_the_commands_own_is_never_quoted() {
    for err in [
        "/i/instance.env: line 9: Made0Up1Word2: command not found\n",
        "tehas-cycle: finish: #7: the rebase conflicts\nMade0Up1Word2\n",
        "tehas-cycle: finish: #8: Made0Up1Word2\n",
    ] {
        let why = outcome(7, &ran(Some(1), "", err), 300).unwrap_err();
        assert_eq!(why, "tehas-cycle finish ended without a reason of its own");
        assert!(!refused(7, &why).text.contains("Made0Up1Word2"));
    }
}

#[test]
fn what_the_refusing_command_said_goes_to_the_log_and_not_the_issue() {
    let err = "tehas-cycle: finish: #7: the command said: Rebasing (1/1)\rerror: could not apply 1a2b... @alice <b>\n\
               tehas-cycle: finish: #7: the rebase onto origin/main conflicts\n";
    let r = ran(Some(1), "", err);
    let why = outcome(7, &r, 300).unwrap_err();
    assert_eq!(why, "the rebase onto origin/main conflicts");
    assert!(!refused(7, &why).text.contains("@alice"));
    assert_eq!(
        said(7, &r).as_deref(),
        Some("the finish of #7 was refused, the command said: Rebasing (1/1) error: could not apply 1a2b... @alice <b>")
    );
    assert_eq!(said(8, &r), None);
    assert_eq!(
        said(
            7,
            &ran(Some(1), "", "tehas-cycle: finish: #7: no workspace\n")
        ),
        None
    );
}

#[test]
fn a_long_reason_is_one_short_line_in_the_log() {
    let long = format!("line one\nline two {}", "x".repeat(300));
    let l = one_line(&long);
    assert!(l.starts_with("line one line two x"));
    assert!(l.ends_with("..."));
    assert_eq!(l.chars().count(), LINE_MAX + 3);
}

/// A secret across a cut, made up, is masked before the cut.
#[test]
fn a_secret_across_a_cut_leaves_no_half() {
    let secret = format!("ghp_{}", "Q".repeat(36));
    let line = one_line(&format!("{} {secret}", "x".repeat(LINE_MAX - 9)));
    assert!(line.ends_with(" ghp_***"), "{line}");
    let words = format!("{} {secret}", "x".repeat(REASON_MAX - 9));
    let mut a = ask("alice");
    a.comments = comments(vec![comment(
        "alice",
        "2026-11-01T09:58:00Z",
        &format!("{}\n{words}", marker(7)),
    )]);
    let reason = reason_of(&a, "alice", AT).unwrap();
    assert!(reason.ends_with(" ghp_***"), "{reason}");
}

/// A reason and a refusal are masked as the reply shows them.
#[test]
fn a_reply_shows_no_part_of_what_was_masked() {
    let token = format!("ghp_{}", "Q".repeat(36));
    for (c, within) in tehas_core::testing::spread(&token) {
        let said = masked(&format!("git said {within} there"));
        let replies = [
            refused(7, &said),
            refused(7, &one_line(&within)),
            opened(7, &said, "https://host.example/a/1"),
        ];
        for reply in replies {
            assert!(!reply.text.contains("QQQQ"), "{c:?}: {}", reply.text);
        }
    }
}

/// The finish's marker of issue `n` on an ask, typed.
fn finish(n: u64, result: FinishResult) -> Marker {
    let mut m = FinishMarker::new(BlueprintNo::new(n).unwrap(), result);
    m.by_poll = false;
    Marker::Finish(m)
}

/// A reply's marker goes beside its text (Decided 74), and the text holds
/// none: what it quotes is disarmed, and the form a person writes is the
/// manual's.
#[test]
fn a_finish_reply_carries_its_marker_beside_a_text_that_holds_none() {
    let agent = "<!-- tehas:millwright issue=5 action=finish -->";
    let said = refused(5, &format!("the branch says {agent}"));
    assert_eq!(said.markers, [finish(5, FinishResult::Refused)]);
    assert!(!tehas_core::text::has_marker(&said.text), "{said:?}");
    assert!(said.text.contains(ASK_FORM), "{said:?}");
    assert!(
        said.text
            .contains("the branch says <!-- tehas\u{2010}millwright"),
        "{said:?}"
    );
    let said = opened(5, "alice", &format!("https://example.test/pull/1{agent}"));
    assert!(
        said.text.contains(
            "Nothing in the draft is vouched for by the cycle's gate: the finish rebased its branch onto the default branch and ran no gate after that"
        ),
        "{said:?}"
    );
    assert!(!said.text.contains("did not pass"), "{said:?}");
    assert_eq!(said.markers, [finish(5, FinishResult::Opened)]);
    assert!(!tehas_core::text::has_marker(&said.text), "{said:?}");
}

/// The millwright's finish asks last whether the approval still stands: an end
/// refuses it, an unread one leaves the label on. A person's asks nothing.
#[test]
fn only_the_millwright_s_finish_asks_whether_the_approval_still_stands() {
    let over = |by, halt| {
        let mut f = Fake {
            over: Some(halt),
            ..Fake::default()
        };
        run(ask(by), &mut f);
        f
    };
    let f = over("acme-millwright", Halt::Ended("it ended".into()));
    assert!(f.finished.is_empty());
    assert_eq!((f.unlabelled.len(), f.said.len()), (1, 1));
    assert!(f.said[0]
        .1
        .contains("the millwright may not ask it: it ended"));
    let f = over("acme-millwright", Halt::Unread("nobody knows".into()));
    assert!(f.finished.is_empty() && f.unlabelled.is_empty() && f.said.is_empty());
    // The line says what goes past the question.
    let past = format!("an allowed account's own {LABEL} runs it without that");
    let line = format!("wait #7: {LABEL} waits: nobody knows; {past}");
    assert_eq!(f.lines, [line]);
    let f = over("bob", Halt::Ended("it ended".into()));
    assert_eq!(f.finished.len(), 1);
}

/// A person's asks come first, at most three are taken, and none is kept out
/// for good, whoever's asks wait.
#[test]
fn the_asks_of_persons_come_first_and_every_ask_gets_its_turn() {
    for (persons, others) in [
        (vec![], vec![1, 2, 3, 4, 5]),
        (vec![7, 8], vec![1, 2, 3, 4]),
        (vec![7, 8, 9], vec![1]),
        (vec![6, 7, 8, 9], vec![]),
        (vec![6, 7, 8, 9], vec![1, 2]),
    ] {
        let mut seen = std::collections::BTreeSet::new();
        for now in 0..200 {
            let got = turns(persons.clone(), others.clone(), now);
            assert_eq!(got.len(), PER_POLL);
            let first = got.iter().take_while(|n| persons.contains(n)).count();
            assert!(first >= persons.len().min(PER_POLL - 1), "{got:?}");
            seen.extend(got);
        }
        let all = persons.iter().chain(&others).copied().collect();
        assert_eq!(seen, all);
    }
    // With room for all, nothing moves.
    assert_eq!(turns(vec![7], vec![1, 2], 5), [7, 1, 2]);
}

/// A newer reason that may be the asker's, with no user id on it, leaves no
/// older one to act in its place: the ask waits. One with another id does not
/// stop the older one.
#[test]
fn a_newer_reason_in_doubt_leaves_no_older_one_to_finish_on() {
    for (doubt, finishes) in [("no-id", false), ("other-id", true)] {
        let mut a = ask("alice");
        let older = ask_comment("alice");
        let mut newer = older.clone();
        newer["author"] = json!({"login": "alice#", "claims": "alice", "doubt": doubt});
        a.comments = comments(vec![older, newer]);
        let mut f = Fake::default();
        run(a, &mut f);
        assert_eq!(!f.finished.is_empty(), finishes, "{doubt}: {:?}", f.lines);
        assert_eq!(f.unlabelled.is_empty(), !finishes, "{doubt}: {:?}", f.lines);
    }
}

/// A finish comment that names the asker and is not its account's gives no
/// reason: with no user id it may be the asker's own, so the ask waits, and
/// with another id it is refused. The log names the login and what to do.
#[test]
fn a_reason_counts_by_the_ids_of_its_writer_and_of_its_editor() {
    let doubted = |word: &str| json!({"login": "alice#990001", "claims": "alice", "doubt": word});
    let own = json!({"login": "alice"});
    for (author, editor, waits, finishes) in [
        (own.clone(), Value::Null, false, true),
        (json!({"login": "Alice"}), Value::Null, false, true),
        (doubted("no-id"), Value::Null, true, false),
        (doubted("other-id"), Value::Null, false, false),
        (own.clone(), doubted("no-id"), true, false),
        (own.clone(), doubted("other-id"), false, false),
        (doubted("other-id"), own.clone(), false, false),
    ] {
        let mut a = ask("alice");
        let mut c = ask_comment("alice");
        c["author"] = author.clone();
        c["editor"] = editor.clone();
        if !editor.is_null() {
            c["lastEditedAt"] = json!("2026-11-01T09:59:00Z");
        }
        a.comments = comments(vec![c]);
        let mut f = Fake::default();
        run(a, &mut f);
        let row = format!("{author} edited {editor}: {:?}", f.lines);
        assert_eq!(!f.finished.is_empty(), finishes, "{row}");
        // The label stays on only where the ask waits.
        assert_eq!(f.unlabelled.is_empty(), waits, "{row}");
        let doubt = author["doubt"].is_string() || editor["doubt"].is_string();
        // The issue is told what it is told where no comment is there.
        let mut none = Fake::default();
        run(
            Ask {
                comments: comments(vec![]),
                ..ask("alice")
            },
            &mut none,
        );
        if !finishes && !waits {
            assert!(!f.said.is_empty(), "{row}");
            assert_eq!(f.said, none.said, "{row}");
        }
        // The host's log has the reason and what heals it.
        let word = |v: &Value| v["doubt"].as_str().unwrap_or("").to_string();
        let log = "WARN: #7: a finish comment of alice is there and does not count: ";
        let heals = match (word(&author) + &word(&editor)).as_str() {
            "no-id" => "it came without a user id; nothing on this host gives it one, unless `tehas update` brings a newer adapter; or a person takes the label off, writes the reason in a new comment and asks again",
            "other-id" => "it has another user id than the recorded one, so another account may have this login now; find out who has the login now: compare its user id with the one on an old comment that you know is theirs; only if it is the same person, run `tehas update --accept-id alice`; once that is done, ask for the finish again",
            _ => "",
        };
        let lines: Vec<_> = f.lines.iter().filter(|l| l.starts_with(log)).collect();
        assert_eq!(lines.len(), usize::from(doubt), "{row}");
        // The report has the same where the ask came to nothing for it.
        let held = f.held.iter().map(crate::decide::uncounted_line);
        let held: Vec<_> = held.collect();
        let want: Vec<_> = lines.iter().filter(|_| !finishes).collect();
        assert_eq!(
            held.iter().collect::<Vec<_>>(),
            want.into_iter().copied().collect::<Vec<_>>(),
            "{row}"
        );
        assert!(
            lines.iter().all(|l| **l == format!("{log}{heals}")),
            "{row}"
        );
    }
}

/// An edit after the label by the asker's own account, and one by another
/// login, are told as they always were.
#[test]
fn an_ordinary_edit_after_the_label_is_told_in_its_own_words() {
    for (editor, edited) in [
        ("alice", "2026-11-01T10:01:00Z"),
        ("bob", "2026-11-01T09:59:00Z"),
    ] {
        let mut a = ask("alice");
        let mut c = ask_comment("alice");
        c["editor"] = json!({"login": editor});
        c["lastEditedAt"] = json!(edited);
        a.comments = comments(vec![c]);
        let mut f = Fake::default();
        run(a, &mut f);
        let told =
            "finished nothing: its comment was edited after the label or by another account.";
        assert!(f.said[0].1.contains(told), "{editor}: {:?}", f.said);
        let doubts = f.lines.iter().any(|l| l.contains("does not count"));
        assert!(!doubts, "{:?}", f.lines);
    }
}

/// An app is healed under the name the record has for it: its bare name is a
/// person's, whose number would be taken in its place.
#[test]
fn an_app_s_reason_that_does_not_count_is_healed_under_its_own_name() {
    let mut a = ask("alice");
    let mut c = ask_comment("acme-millwright");
    c["author"] = json!({"login": "acme-millwright#9", "claims": "acme-millwright",
        "doubt": "other-id", "app": true});
    a.comments = comments(vec![c]);
    let mut f = Fake::default();
    run(a, &mut f);
    let command = "`tehas update --accept-id acme-millwright[bot]`";
    assert!(f.lines.iter().any(|l| l.contains(command)), "{:?}", f.lines);
}
