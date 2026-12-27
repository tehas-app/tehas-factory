//! A split setup's own tracker, whose tickets have keys and no numbers: the
//! dispatcher takes none of them as an issue, so no comment there, whoever
//! wrote it, starts or answers anything.

use super::*;

/// The marks an issue waits with, and the comment that would let it go on.
fn waits() -> [(&'static str, Vec<Mark>, String); 4] {
    let blocked = tehas_core::credit::GrantLabel::Blocked.name();
    let asks = || {
        vec![
            Mark::State(State::NeedsPerson),
            Mark::State(State::Question),
        ]
    };
    [
        (
            "retry comment",
            vec![Mark::Act(Act::Approve)],
            "A word for the retry.".into(),
        ),
        ("park choice", asks(), "retry".into()),
        ("plan answer", asks(), "Adopt all.".into()),
        (
            "blocked marker",
            vec![Mark::Act(Act::Block)],
            format!("<!-- {blocked} by=12 -->"),
        ),
    ]
}

/// Issue 7 of `world` with `marks`, approved by alice, and her `text` on it.
fn laid(world: Fake, marks: &[Mark], text: &str) -> Fake {
    let now = tehas_core::time::now();
    let world = world
        .named("acme/widget")
        .on_clock(tehas_ports::fake::Clock::new(At::new(now)));
    world.board_id(&Mark::Act(Act::Approve), READY_PIN);
    world.board_id(&Mark::Act(Act::Block), BLOCKED_PIN);
    let turns: Vec<_> = (marks.iter())
        .filter(|m| matches!(m, Mark::Act(_)))
        .map(|m| {
            let pin = if *m == Mark::Act(Act::Block) {
                BLOCKED_PIN
            } else {
                READY_PIN
            };
            credited_mark(&world, m.clone(), "alice", now - 100, pin)
        })
        .collect();
    world
        .ticket(7, |t| {
            let t = t.title("Seven").text("Words.").author("alice");
            let t = marks.iter().fold(t, |t, m| t.mark(m.clone()));
            let t = turns.into_iter().fold(t, |t, e| t.seeded(e));
            t.note(4002, "alice", At::new(now - 50), text)
        })
        .ticket(12, |t| {
            t.title("Twelve").closed(tehas_ports::CloseReason::Done)
        })
}

/// What one poll of `world` started, planned and said.
fn polled(world: &Fake) -> (String, String, String) {
    let fake = tehas_ports::fake::FakeSite::new(world);
    let site = std::sync::Arc::new(CleanIds::new(std::sync::Arc::new(fake)));
    let (w, _served) = served_over(site, world, "split-tracker", 1);
    set_up(&w, world, &[], 1);
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    pins_saved(&w, &[(READY, READY_PIN), (word, BLOCKED_PIN)]);
    let out = w.poll().out;
    (w.started(), w.plan_calls(), out)
}

#[test]
fn a_comment_on_a_split_tracker_starts_and_answers_nothing() {
    for (what, marks, text) in waits() {
        let (started, planned, out) = polled(&laid(Fake::split(), &marks, &text));
        tehas_core::outln!("ROW split tracker, {what} | started {started:?} | planned {planned:?}");
        assert_eq!(
            (started.as_str(), planned.as_str()),
            ("", ""),
            "{what}: {out}"
        );
        assert!(
            !out.contains("#7"),
            "no ticket of it is an issue, {what}: {out}"
        );
    }
}

/// The same comments on the code host's own tracker are read, so the case
/// above is the tracker's and not a world that starts nothing.
#[test]
fn the_same_issue_on_the_code_hosts_tracker_starts() {
    for (what, marks, text) in waits() {
        if !marks.iter().any(|m| matches!(m, Mark::Act(_))) {
            continue;
        }
        let (started, _, out) = polled(&laid(Fake::new(), &marks, &text));
        assert_eq!(started, "7 ", "{what}: {out}");
    }
}
