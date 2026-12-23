//! The two marks a dev session on a person's own login may set
//! (tehas_forge_supervise::person::MAY) start no cycle, on real polls: the
//! dispatcher cannot tell that session from the person, so each is set here
//! by an account of the list. A mark of that list that starts one has to
//! leave it.

mod common;

use common::*;
use tehas_ports::{Act, At, Mark};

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
            .text("Words.")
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
        Act::Refine => 2,
        Act::Finish => 3,
        Act::Block => 4,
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

#[test]
fn a_refine_starts_a_planning_turn_and_no_cycle_under_any_setting() {
    for settings in SETTINGS {
        for worked in [false, true] {
            let [started, planned, _, out] =
                polled(Act::Refine, word(Act::Refine), settings, worked);
            assert_eq!(started, "", "{settings:?} {worked}: {out}");
            assert!(planned.contains('7'), "{settings:?} {worked}: {out}");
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
/// an issue that is closed since. A refining session came after: its label
/// by her account and gone again, its question, and the reply of one word
/// that takes the plan as the issue's text. `rewritten` is whether the bot
/// wrote that text, as `Update this issue` does. What started, and what the
/// poll said.
fn refined_after(blocked: bool, rewritten: bool, settings: &[&str]) -> [String; 2] {
    let site = default_world();
    let (act, pin) = if blocked {
        (Act::Block, "LA_act_block")
    } else {
        (Act::Approve, READY_PIN)
    };
    let approval = Mark::Act(act);
    let refine = Mark::Act(Act::Refine);
    site.board_id(&approval, pin);
    site.board_id(&refine, "LA_act_refine");
    let now = tehas_core::time::now();
    let approved = credited_mark(&site, approval.clone(), "alice", now - 600, pin);
    let asked = credited_mark(&site, refine, "alice", now - 300, "LA_act_refine");
    let blocker = format!("{}12 -->", tehas_core::label_pins::BLOCKED_BY);
    let question = tehas_core::question::question_marker("plan", 7, 1);
    let world = site
        .ticket(7, |t| {
            let t = t.title("Seven").text("Words.").mark(approval);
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
        world.edit_elsewhere(&world.key(7), "The plan, as the text.", "tehas-bot");
    }
    let (w, _served) = served_world(&world, "person-refined", 1);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mut lines = vec![repo.as_str(), tree.as_str()];
    lines.extend_from_slice(settings);
    w.slots(1, &lines);
    pins_saved(
        &w,
        &[
            (word(Act::Approve), READY_PIN),
            (word(Act::Refine), "LA_act_refine"),
            (word(Act::Block), "LA_act_block"),
        ],
    );
    let r = w.poll();
    [w.started(), r.out]
}

/// A refining session on an issue the person approved, answered so that the
/// bot makes the plan its text, starts nothing on that approval: the text
/// is another's since. Without the rewrite the same poll starts it.
#[test]
fn a_text_a_refine_rewrote_after_the_approval_starts_nothing_under_any_setting() {
    for settings in SETTINGS {
        for blocked in [false, true] {
            let [started, out] = refined_after(blocked, false, settings);
            assert_eq!(started, "7 ", "{settings:?} blocked={blocked}: {out}");
            let [started, out] = refined_after(blocked, true, settings);
            assert_eq!(started, "", "{settings:?} blocked={blocked}: {out}");
            has(&out, "its text was changed by 'tehas-bot");
        }
    }
}
