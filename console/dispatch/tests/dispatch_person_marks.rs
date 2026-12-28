//! The two marks a dev session on a person's own login may set
//! (tehas_forge_supervise::person::MAY) start no cycle, on real polls: the
//! dispatcher cannot tell that session from the person, so each is set here
//! by an account of the list. A mark of that list that starts one has to
//! leave it.

mod common;

use common::*;
use tehas_core::home::{Home, State};
use tehas_ports::{Act, At, Mark};

/// The text the bot writes over an issue's: one a start can read, so that only
/// the approval decides.
fn rewrite() -> String {
    format!("The plan, as the text.\n\n{SPEC_BLOCK}")
}

/// The settings that change what a label or a comment may start.
const SETTINGS: [&[&str]; 4] = [
    &[],
    &["TEHAS_COMMENT_APPROVAL=on"],
    &["TEHAS_WORK_IMAGES=1", "TEHAS_SIZE_MAX_FILES=1"],
    &[
        "TEHAS_MILLWRIGHT_APP=mill[bot]",
        "TEHAS_MILLWRIGHT_EPICS=on",
    ],
];

/// One poll over issue 7, that `act` was just set on by alice, with the
/// marked comment a finish asks for beside it. `worked` is whether a cycle
/// of it stands on record, approved by her. What started, the planning
/// turns that ran, the finishes that ran, and what the poll said.
fn polled(act: Act, word: &str, settings: &[&str], worked: bool) -> [String; 4] {
    let site = default_world();
    let mark = Mark::Act(act);
    let pin = pin(act);
    site.board_id(&mark, pin);
    let now = tehas_core::time::now();
    let applied = credited_mark(&site, mark.clone(), "alice", now - 60, pin);
    let ours = tehas_core::label_pins::OURS;
    let ask = format!(
        "<!-- {ours}millwright issue=7 action=finish -->\nThe failure is outside the change."
    );
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(WORDS)
            .mark(mark)
            .note(71, "alice", At::new(now - 120), &ask)
            .seeded(applied)
    });
    let (w, _served) = served_world(&world, "person-marks", 1);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mut lines = vec![repo.as_str(), tree.as_str()];
    lines.extend_from_slice(settings);
    w.slots(1, &lines);
    pins_saved(&w, &[(word, pin)]);
    w.stub("fake-finish", "echo https://github.com/acme/widget/pull/90");
    w.env("TEHAS_FINISH_CMD", "fake-finish");
    if worked {
        w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    }
    let r = w.poll();
    [w.started(), w.plan_calls(), w.calls("fake-finish"), r.out]
}

/// The id the fake's board answers for the mark of `act`.
fn pin(act: Act) -> &'static str {
    match act {
        Act::Approve => READY_PIN,
        Act::Refine => "LA_act_refine",
        Act::Finish => "LA_act_finish",
        other => panic!("{other:?}"),
    }
}

fn word(act: Act) -> &'static str {
    let at = match act {
        Act::Approve => 0,
        Act::Plan => 1,
        Act::Finish => 2,
        Act::Block => 3,
        Act::Refine => return "tehas:refine",
        other => panic!("{other:?}"),
    };
    tehas_core::label_pins::GRANTING[at]
}

#[test]
fn a_finish_starts_no_cycle_under_any_setting() {
    for settings in SETTINGS {
        for worked in [false, true] {
            let [started, planned, finished, out] =
                polled(Act::Finish, word(Act::Finish), settings, worked);
            assert_eq!(started, "", "{settings:?} {worked}: {out}");
            assert_eq!(planned, "", "{settings:?} {worked}: {out}");
            // The poll read the mark and acted on it.
            assert!(finished.contains('7'), "{settings:?} {worked}: {out}");
        }
    }
}

/// The label starts nothing, whether it is pinned or not.
#[test]
fn a_refine_starts_no_session_and_no_cycle_under_any_setting() {
    for settings in SETTINGS {
        for worked in [false, true] {
            let [started, planned, finished, out] =
                polled(Act::Refine, word(Act::Refine), settings, worked);
            assert_eq!(started, "", "{settings:?} {worked}: {out}");
            assert_eq!(planned, "", "{settings:?} {worked}: {out}");
            assert_eq!(finished, "", "{settings:?} {worked}: {out}");
        }
    }
}

/// The same poll starts a cycle on the approval, so the two laws above
/// would see one.
#[test]
fn the_approval_starts_one_on_the_same_poll() {
    let ready = word(Act::Approve);
    let [started, _, _, out] = polled(Act::Approve, ready, &[], false);
    assert_eq!(started, "7 ", "{out}");
}

/// One poll over issue 7, that alice approved by `ready` or by `blocked` on
/// an issue that is closed since. A planning session came after: its label
/// by her account and gone again, its question, and the reply of one word
/// that takes the plan as the issue's text. `rewritten` is whether the bot
/// wrote that text, as `Update this issue` does. What started, and what the
/// poll said.
fn planned_after(blocked: bool, rewritten: bool, settings: &[&str]) -> [String; 2] {
    let site = default_world();
    let (act, pin) = if blocked {
        (Act::Block, "LA_act_block")
    } else {
        (Act::Approve, READY_PIN)
    };
    let approval = Mark::Act(act);
    let plan = Mark::Act(Act::Plan);
    site.board_id(&approval, pin);
    site.board_id(&plan, PLAN_PIN);
    let now = tehas_core::time::now();
    let approved = credited_mark(&site, approval.clone(), "alice", now - 600, pin);
    let asked = credited_mark(&site, plan, "alice", now - 300, PLAN_PIN);
    let blocker = format!("{}12 -->", tehas_core::label_pins::BLOCKED_BY);
    let question = tehas_core::question::question_marker("plan", 7, 1);
    let world = site
        .ticket(7, |t| {
            let t = t.title("Seven").text(WORDS).mark(approval);
            let t = t.seeded(approved).seeded(asked);
            let t = if blocked {
                t.note(70, "alice", At::new(now - 590), &blocker)
            } else {
                t
            };
            let words = format!("Which?\n\n{question}");
            t.note(71, "tehas-bot", At::new(now - 200), &words).note(
                72,
                "alice",
                At::new(now - 100),
                "1",
            )
        })
        .ticket(12, |t| {
            t.title("Twelve")
                .text("Words.")
                .closed(tehas_ports::CloseReason::Done)
        });
    if rewritten {
        world.edit_elsewhere(&world.key(7), &rewrite(), "tehas-bot");
    }
    let (w, _served) = served_world(&world, "person-planned", 1);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mut lines = vec![repo.as_str(), tree.as_str()];
    lines.extend_from_slice(settings);
    w.slots(1, &lines);
    pins_saved(
        &w,
        &[
            (word(Act::Approve), READY_PIN),
            (word(Act::Plan), PLAN_PIN),
            (word(Act::Block), "LA_act_block"),
        ],
    );
    let r = w.poll();
    [w.started(), r.out]
}

/// A planning session on an issue the person approved, answered so that the
/// bot makes the plan its text, starts nothing on that approval: the text
/// is another's since. Without the rewrite the same poll starts it.
#[test]
fn a_text_a_plan_rewrote_after_the_approval_starts_nothing_under_any_setting() {
    for settings in SETTINGS {
        for blocked in [false, true] {
            let [started, out] = planned_after(blocked, false, settings);
            assert_eq!(started, "7 ", "{settings:?} blocked={blocked}: {out}");
            let [started, out] = planned_after(blocked, true, settings);
            assert_eq!(started, "", "{settings:?} blocked={blocked}: {out}");
            has(&out, "its text was changed by 'tehas-bot");
        }
    }
}

/// What happened to part 7 of epic 5 after alice approved the epic.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Since {
    Nothing,
    /// A plan of the part was taken: the bot wrote its text.
    Rewritten,
    /// The factory filed the part.
    Filed,
    /// Her own account, as a session's is, changed the title.
    Renamed,
    /// It was closed before the approval, and the millwright opened it again.
    Reopened,
    /// The poll could not read the epic.
    EpicUnread,
    /// She closed the epic, and it stays closed.
    EpicClosed,
    /// She closed the epic to take her approval back, and the millwright
    /// opened it again.
    EpicReopened,
    /// The same, both before she approved it.
    EpicReopenedBefore,
}

const EPICS: &[&str] = &[
    "TEHAS_MILLWRIGHT_APP=mill[bot]",
    "TEHAS_MILLWRIGHT_EPICS=on",
];

/// Two polls over epic 5, that alice approved, and its part 7, that carries
/// the millwright's `ready`. `again` is whether she approved the epic once
/// more after the change. What started, what the first poll said, and the
/// notes on the part after both.
fn epic_part(since: Since, again: bool) -> (String, String, Vec<String>) {
    let now = tehas_core::time::now();
    let clock = tehas_ports::fake::Clock::new(At::new(now - 1000));
    let site = default_world().on_clock(clock.clone());
    let ready = Mark::Act(Act::Approve);
    site.board_id(&ready, READY_PIN);
    let on = |who: &str, at: i64| credited_mark(&site, ready.clone(), who, at, READY_PIN);
    let mut off = on("tehas-bot[bot]", now - 590);
    off.what = tehas_ports::Happened::Unmarked(ready.clone());
    let mut renamed = on("alice", now - 400);
    renamed.what = tehas_ports::Happened::Retitled {
        from: "Six".into(),
        to: "Seven".into(),
    };
    renamed.mark_id = None;
    let mut closed = on("alice", now - 700);
    closed.what = tehas_ports::Happened::Closed {
        reason: tehas_ports::CloseReason::Done,
        closer: None,
    };
    closed.mark_id = None;
    let mut reopened = on("mill[bot]", now - 400);
    reopened.what = tehas_ports::Happened::Reopened;
    reopened.mark_id = None;
    let of_epic = |event: &tehas_ports::TicketEvent, at: i64| {
        let mut e = event.clone();
        e.at = Some(At::new(at));
        e
    };
    let epic_events = match since {
        Since::EpicReopened => vec![of_epic(&closed, now - 500), of_epic(&reopened, now - 400)],
        Since::EpicReopenedBefore => {
            vec![of_epic(&closed, now - 800), of_epic(&reopened, now - 700)]
        }
        _ => Vec::new(),
    };
    let approved = on("alice", now - 600);
    let anew = on("alice", now - 200);
    let carried = on("mill[bot]", now - 100);
    let filed = since == Since::Filed;
    if filed {
        clock.set(At::new(now - 400));
    }
    let world = site.ticket(7, |t| {
        let t = t.title("Seven").text(WORDS).mark(ready.clone());
        let t = t.author(if filed { "tehas-bot" } else { "alice" });
        let t = if since == Since::Renamed {
            t.seeded(renamed)
        } else {
            t
        };
        let t = if since == Since::Reopened {
            t.seeded(closed).seeded(reopened)
        } else {
            t
        };
        t.seeded(carried)
    });
    let part = world.key(7);
    let world = world.ticket(5, |t| {
        let t = t.title("Five").text("The epic.").part(part.clone());
        let t = t.seeded(approved).seeded(off);
        let t = match since {
            Since::EpicUnread => t.mark(Mark::Unknown),
            Since::EpicClosed => t.closed(tehas_ports::CloseReason::Done),
            _ => t,
        };
        let t = epic_events.into_iter().fold(t, |t, e| t.seeded(e));
        if again {
            t.mark(ready.clone()).seeded(anew)
        } else {
            t
        }
    });
    if since == Since::Rewritten {
        clock.set(At::new(now - 400));
        world.edit_elsewhere(&part, &rewrite(), "tehas-bot");
    }
    clock.set(At::new(now));
    let (w, _served) = served_world(&world, "person-epic", 1);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mut lines = vec![repo.as_str(), tree.as_str()];
    lines.extend_from_slice(EPICS);
    w.slots(1, &lines);
    pins_saved(&w, &[(word(Act::Approve), READY_PIN)]);
    let ids = Home::new(&w.home).state(State::AccountIds);
    let mut kept = std::fs::read_to_string(&ids).unwrap();
    kept.push_str(&format!("mill[bot] {}\n", uid("mill[bot]")));
    std::fs::write(&ids, kept).unwrap();
    let r = w.poll();
    w.poll();
    (w.started(), r.out, said_of(&world, 7))
}

/// The approval of an epic covers its parts as they stood then: the same
/// part unchanged starts on the millwright's label.
#[test]
fn a_part_of_an_approved_epic_that_nobody_changed_since_starts() {
    let (started, out, _) = epic_part(Since::Nothing, false);
    assert_eq!(started, "7 ", "{out}");
}

/// A text the bot wrote, a part the factory filed and a title her own account
/// changed after the approval are not what the person approved, and neither
/// is a part that was closed then: nothing starts, and the part says once why
/// and which label goes on.
#[test]
fn a_part_changed_after_the_epic_s_approval_starts_nothing_and_says_so_once() {
    for (since, why) in [
        (Since::Rewritten, "its text was changed by tehas-bot"),
        (Since::Filed, "it was written after that approval"),
        (Since::Renamed, "its title was changed by alice"),
        (Since::Reopened, "it was opened again after that approval"),
    ] {
        let (started, out, said) = epic_part(since, false);
        assert_eq!(started, "", "{since:?}: {out}");
        has(&out, "its epic #5 is approved, but ");
        has(&out, why);
        assert_eq!(said.len(), 1, "{since:?}: {said:?}");
        has(&said[0], why);
        let ready = word(Act::Approve);
        has(&said[0], &format!("applies `{ready}` to start a cycle"));
    }
}

/// The way on without a label on each part: her newer approval of the epic
/// covers the text as it stood then.
#[test]
fn an_epic_approved_again_after_the_change_starts_its_part() {
    for since in [
        Since::Rewritten,
        Since::Filed,
        Since::Renamed,
        Since::Reopened,
        Since::EpicReopened,
    ] {
        let (started, out, _) = epic_part(since, true);
        assert_eq!(started, "7 ", "{since:?}: {out}");
    }
}

/// A read of the epic that failed decides nothing: the part keeps the label
/// and waits, the log names both, and the part is told nothing.
#[test]
fn a_part_waits_with_its_label_on_while_its_epic_cannot_be_read() {
    let (started, out, said) = epic_part(Since::EpicUnread, false);
    assert_eq!(started, "", "{out}");
    let ready = word(Act::Approve);
    let line = "from the millwright waits: its epic #5 could not be read this poll";
    has(&out, &format!("skip #7: {ready} {line}"));
    assert_eq!(said, Vec::<String>::new(), "{out}");
}

/// A closed epic was read, and it approves nothing: the label comes off.
#[test]
fn a_part_of_a_closed_epic_loses_the_millwright_s_label() {
    let (started, out, said) = epic_part(Since::EpicClosed, false);
    assert_eq!(started, "", "{out}");
    assert_eq!(said.len(), 1, "{said:?}");
}

/// Closing the epic takes her approval back for good: opened again, by
/// whomever, it approves no part, and the part says so once.
#[test]
fn an_epic_opened_again_after_its_approval_starts_no_part_and_says_so_once() {
    let (started, out, said) = epic_part(Since::EpicReopened, false);
    assert_eq!(started, "", "{out}");
    let why = "its epic #5 was opened again after its approval, which ended that approval";
    has(&out, why);
    assert_eq!(said.len(), 1, "{said:?}");
    has(&said[0], why);
}

/// One closed and opened again before the approval was open when she gave it.
#[test]
fn an_epic_opened_again_before_its_approval_starts_its_part() {
    let (started, out, _) = epic_part(Since::EpicReopenedBefore, false);
    assert_eq!(started, "7 ", "{out}");
}
