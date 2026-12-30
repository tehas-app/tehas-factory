//! What a dry poll says of an action, held to what the hands of apply send for it.

use super::*;
use crate::decide::action::REFRESHING;
use crate::decide::clean::RUNNING;
use crate::decide::known::{self, Known, Reason};
use crate::decide::retry::ASKS;
use crate::decide::{
    Action, CreditKind, CreditRef, CycleStart, LabelChange, NoteKind, QuietDue, RefreshOf,
    StartExtra, Turn, ATTENTION,
};
use std::collections::BTreeSet;
use tehas_core::question::{q_render, Kind};

/// The place of each kind of an action. The match names every one, so a new one has
/// its number here, and by that a case in [`one_of_each`], before the tests compile.
fn kind(a: &Action) -> usize {
    match a {
        Action::Label(_) => 0,
        Action::SayOnce { .. } => 1,
        Action::ApprovalSaid { .. } => 2,
        Action::RefineSaid { .. } => 3,
        Action::ParkTold { .. } => 4,
        Action::Say { .. } => 5,
        Action::AnswerDrop { .. } => 6,
        Action::Reask { .. } => 7,
        Action::ParkAsk { .. } => 8,
        Action::Adopt { .. } => 9,
        Action::Unmark { .. } => 10,
        Action::PlanNote { .. } => 11,
        Action::RefreshDrop(_) => 12,
        Action::RefreshHeld(_) => 13,
        Action::BranchNote(_) => 14,
        Action::Reap { .. } => 15,
        Action::Quiet { .. } => 16,
        Action::StopDone { .. } => 17,
        Action::Lost { .. } => 18,
        Action::Sweep { .. } => 19,
        Action::PlanCollect(_) => 20,
        Action::PlanPost(_) => 21,
        Action::PlanClose { .. } => 22,
        Action::PlanStartDrop(_) => 23,
        Action::Units { .. } => 24,
        Action::IndexGate { .. } => 25,
        Action::PlanTurn { .. } => 26,
        Action::ParkRetry(_) => 27,
        Action::PlanEnd { .. } => 28,
        Action::Start(_) => 29,
    }
}
const KINDS: usize = 30;

/// The kinds whose hands write at the code host.
const WRITERS: [usize; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 20, 21, 26, 28, 29];

fn start(refresh: bool) -> Action {
    let refresh = refresh.then(|| RefreshOf {
        pr: 12,
        url: "https://fake.test/pr/12".into(),
        head_sha: "h".into(),
        base_sha: "b".into(),
        branch: "main".into(),
    });
    Action::Start(Box::new(CycleStart {
        issue: 7,
        by: "alice".into(),
        how: "`tehas:ready` label".into(),
        at: "2026-10-26T10:00:00Z".into(),
        given: "approved".into(),
        remove: vec![READY.into()],
        verb: "labelled".into(),
        log: "start #7".into(),
        text: true,
        body_sha256: "a".repeat(64),
        title_sha256: Some("b".repeat(64)),
        links: vec![],
        last_edit: None,
        extra: StartExtra {
            credit: Some(CreditRef {
                kind: CreditKind::Start,
                issue: 7,
                event_id: "LE_7".into(),
            }),
            refresh,
            ..StartExtra::default()
        },
    }))
}

fn one_of_each() -> Vec<Action> {
    let say = || "Some  words\n\nof the poll.".to_string();
    let question = |kind| {
        let out = json!({"text": "It ended.", "retry": true,
            "question": {"question": "Which?", "options": [{"label": "A"}]}});
        q_render(kind, 7, 1, &out, "")
    };
    let Some(Known::Closed(closed)) = known::read(7, "closed") else {
        unreachable!("closed is a read");
    };
    let why = || Reason::IssueClosed(closed.clone());
    let reask = |body: Option<String>, unlabel: Option<&str>| Action::Reask {
        issue: 7,
        unlabel: unlabel.map(String::from),
        kind: "plan".into(),
        old: "2101".into(),
        old_body: question(Kind::Plan),
        since: tehas_ports::Revision::new("r1"),
        body,
        offers: String::new(),
    };
    vec![
        Action::Label(
            LabelChange::new(7, &[READY], "f")
                .put_on(&[ATTENTION])
                .say(say()),
        ),
        Action::SayOnce {
            issue: 7,
            key: "k".into(),
            say: say(),
        },
        Action::ApprovalSaid {
            issue: 7,
            key: "k".into(),
            say: say(),
        },
        Action::RefineSaid {
            issue: 7,
            say: say(),
        },
        Action::ParkTold {
            issue: 7,
            say: say(),
        },
        Action::Say {
            issue: 7,
            say: say(),
            markers: vec![],
        },
        Action::AnswerDrop {
            issue: 7,
            id: 2101,
            fail: "f".into(),
            say: Some(say()),
        },
        reask(Some(question(Kind::Plan)), None),
        reask(None, Some(ASKS[0])),
        Action::ParkAsk {
            issue: 7,
            first: "park #7".into(),
            body: question(Kind::Park),
            offers: "retry".into(),
            since: 900,
        },
        Action::Adopt {
            issue: 7,
            id: "2101".into(),
            posted: "p".into(),
            sum: None,
        },
        Action::Unmark {
            pr: 12,
            log: "clear".into(),
        },
        Action::PlanNote {
            issue: 7,
            kind: NoteKind::MillwrightRefused,
            id: "1".into(),
            say: say(),
        },
        Action::RefreshDrop(7),
        Action::RefreshHeld("held".into()),
        Action::BranchNote("note".into()),
        Action::Reap {
            name: "tehas-work-7".into(),
            why: "w".into(),
            lock: 7,
        },
        Action::Quiet {
            issue: 7,
            said_for: 1,
            now: 5000,
            due: QuietDue::Stop { log: "l".into() },
        },
        Action::StopDone {
            issue: 7,
            why: why(),
        },
        Action::Lost {
            issue: 7,
            attempt: 1,
        },
        Action::Sweep {
            issue: 7,
            log: "l".into(),
            why: why(),
            whole: true,
            days: 7,
        },
        Action::PlanCollect(7),
        Action::PlanPost(7),
        Action::PlanClose {
            issue: 7,
            why: why(),
        },
        Action::PlanStartDrop(7),
        Action::Units { first: 7 },
        Action::IndexGate { running: vec![] },
        Action::PlanTurn {
            issue: 7,
            turn: Turn::First {
                by: "alice".into(),
                title: Some("Make it".into()),
                body: Some("The body.".into()),
                log: "start planning #7".into(),
                epic: None,
                rests: None,
                at: None,
            },
        },
        Action::PlanTurn {
            issue: 7,
            turn: Turn::Next {
                answer: "Do A.".into(),
                by: "alice".into(),
                at: None,
                log: "planning #7 continues".into(),
                reply: None,
            },
        },
        Action::PlanTurn {
            issue: 7,
            turn: Turn::Over {
                next: Box::new(Turn::Next {
                    answer: "Do B.".into(),
                    by: "alice".into(),
                    at: None,
                    log: "planning #7 continues".into(),
                    reply: None,
                }),
                max: 20,
            },
        },
        Action::ParkRetry(7),
        Action::PlanEnd {
            issue: 7,
            say: say(),
        },
        start(false),
        start(true),
    ]
}

/// The label that a write names, by the word a person sees.
fn label_of(mark: &str) -> &str {
    match mark {
        "Running" => RUNNING,
        "NeedsPerson" => ATTENTION,
        "Question" => ASKS[0],
        word => word,
    }
}

/// A write at the code host, as a dry poll's line and as the site has it: what is
/// done, to which issue or pull request, and the label or the words of it.
type Named = (&'static str, u64, String);

/// Each change of a label that a line names: "would take a and b off #7 and put c on
/// it" is three.
fn marks_of(line: &str) -> Vec<Named> {
    let words = line.split([' ', ',']).map(|w| w.trim_end_matches(':'));
    let words = words.filter(|w| !w.is_empty());
    let words: Vec<&str> = words.collect();
    let (mut did, mut labels, mut last, mut found) = (None, Vec::new(), 0, Vec::new());
    for (at, word) in words.iter().enumerate() {
        match (*word, did) {
            ("put", _) => (did, labels) = (Some("on"), Vec::new()),
            ("take", _) => (did, labels) = (Some("off"), Vec::new()),
            ("on" | "off", Some(way)) => {
                let on = words[at + 1..]
                    .iter()
                    .find(|w| w.starts_with('#') || **w == "it");
                last = on
                    .and_then(|w| w.strip_prefix('#')?.parse().ok())
                    .unwrap_or(last);
                assert_eq!(*word, way, "{line}");
                found.extend(labels.drain(..).map(|l: &str| (way, last, l.to_string())));
                did = None;
            }
            ("and", _) | (_, None) => {}
            (label, Some(_)) => labels.push(label),
        }
    }
    found
}

/// What the lines of a dry poll name. Of a comment whose words only the poll that acts
/// has, the words are "".
fn said_by(lines: &[String]) -> Vec<Named> {
    let mut named = Vec::new();
    for line in lines {
        named.extend(marks_of(line));
        let at_7 = |front: &str| line.strip_prefix(front).map(str::to_string);
        if let Some(words) = at_7("would say on #7: ") {
            named.push(("comment", 7, words));
        } else if line.starts_with("would say on #7 that ") || line.contains(" and say there that ")
        {
            named.push(("comment", 7, String::new()));
        }
        if line.contains("assign it") {
            named.push(("assign", 7, String::new()));
        }
        if line.starts_with("would write below the old question of #7 ") {
            named.push(("edit", 7, String::new()));
        }
    }
    named
}

/// The write of `line`, by `said` where only its presence is said.
fn sent_by(line: &str, said: &Vec<Named>) -> Option<Named> {
    let w: Value = serde_json::from_str(line.strip_prefix("send ")?).unwrap();
    let v = &w["value"];
    let label = || label_of(v["mark"]["value"].as_str().unwrap()).to_string();
    let issue = || v["ticket"]["Number"].as_u64().unwrap();
    let change = || v["no"].as_u64().unwrap();
    Some(match w["type"].as_str().unwrap() {
        "TicketNote" => {
            let words = note_text(line)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let is_known = said.contains(&("comment", issue(), words.clone()));
            (
                "comment",
                issue(),
                if is_known { words } else { String::new() },
            )
        }
        "Mark" => ("on", issue(), label()),
        "Unmark" => ("off", issue(), label()),
        "MarkChange" => ("on", change(), label()),
        "UnmarkChange" => ("off", change(), label()),
        "Assign" => ("assign", issue(), String::new()),
        "EditComment" => ("edit", 7, String::new()),
        other => panic!("a write that this test does not know: {other}: {line}"),
    })
}

/// The kinds whose outcome is read only when they are carried out.
const LATER: [usize; 2] = [20, 21];

/// The harm: the next poll writes something at the code host that a dry poll, asked
/// before it, kept to itself, or said otherwise.
#[test]
fn each_write_of_each_action_is_named_by_a_dry_poll() {
    let (mut kinds, mut wrote, mut bad) = (BTreeSet::new(), BTreeSet::new(), Vec::new());
    for action in one_of_each() {
        let mut t = world();
        t.w.assignee = Some(tehas_ports::AccountId::new("904"));
        t.w.host.owner = "carol".into();
        let site = open_issues()
            .ticket(7, |i| {
                i.title("an issue")
                    .mark(tehas_ports::Mark::State(tehas_ports::State::Running))
            })
            .change(12, "work-7", |c| c.mark(mark(REFRESHING)));
        reads_from(&mut t, &site);
        let kind = kind(&action);
        if LATER.contains(&kind) {
            plan_row(
                &t,
                json!({"turns": 1, "session": "s-1", "label": PLAN,
                "outcome": {"session": "s-2", "text": "Which?"}}),
            );
            let out = json!({"session": "s-2", "text": "Which?",
                "question": {"question": "Q", "options": [{"label": "A"}]}});
            turn_ended(&t, 7, "0", out);
        }
        if let Action::PlanTurn {
            turn: Turn::Over { max, .. },
            ..
        } = &action
        {
            t.w.host.plan_max_turns = *max;
            plan_row(&t, json!({"turns": max, "session": "s-1", "label": PLAN}));
        }
        kinds.insert(kind);
        t.w.apply(&[Value::from(&action)]);
        let writes = t.writes();
        let writes: Vec<&String> = writes.iter().filter(|l| l.starts_with("send ")).collect();
        wrote.extend((!writes.is_empty()).then_some(kind));
        let own = action.would();
        let ruled = action.would_as("would do it: a reason".into());
        assert_eq!(ruled[1..], own, "a rule's words take something away");
        // What such an act writes is not known: its line says all that it may.
        let may = format!("may write on #7, once its planning turn has ended: a comment, the issue's title and text, and its labels, with {READY} the one that starts a cycle");
        assert_eq!(own.contains(&may), LATER.contains(&kind), "{own:?}");
        if !LATER.contains(&kind) {
            // As often as it is done, in any order.
            let mut said = said_by(&own);
            said.sort();
            let sent = writes.iter().filter_map(|l| sent_by(l, &said));
            let mut sent: Vec<Named> = sent.collect();
            sent.sort();
            if said != sent {
                bad.push(format!("{action:?}\n  says {said:?}\n  sends {sent:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert_eq!(kinds, (0..KINDS).collect(), "a kind of action has no case");
    assert_eq!(
        wrote,
        WRITERS.into(),
        "a case writes nothing, or one more does"
    );
}

/// The reader of the lines above, by itself.
#[test]
fn the_changes_of_labels_are_read_out_of_a_line() {
    let of = |line| {
        marks_of(line)
            .into_iter()
            .map(|(way, n, l)| format!("{way} {n} {l}"))
    };
    let all = |line| of(line).collect::<Vec<_>>().join("; ");
    assert_eq!(
        all("would take a and b off #7 and put c on it"),
        "off 7 a; off 7 b; on 7 c"
    );
    assert_eq!(
        all("would put a on #70 and take b, c and d off it"),
        "on 70 a; off 70 b; off 70 c; off 70 d"
    );
    assert_eq!(all("would take a off pull request #12"), "off 12 a");
    assert_eq!(all("would say on #7: x"), "");
}

/// The words of a rule stand in place of the action's own line only where they say
/// all of it.
#[test]
fn a_rules_words_take_nothing_away() {
    let change = Action::Label(LabelChange::new(7, &[READY], "f"));
    let own = format!("would take {READY} off #7");
    for (words, lines) in [
        (format!("{own}: a reason"), 1),
        (own.clone(), 1),
        (format!("would take {READY} off #70: a reason"), 2),
        ("would park #7".to_string(), 2),
    ] {
        let said = change.would_as(words.clone());
        assert_eq!(said.len(), lines, "{said:?}");
        assert_eq!(said[0], words);
        assert!(said.iter().any(|l| l.starts_with(&own)), "{said:?}");
    }
}
