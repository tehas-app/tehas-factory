//! What a comment that names a listed account and is not that account's does:
//! as the text's writer and as its editor, on a host whose record lacks the
//! id, and what the log and the poll's report say of it.

use super::ids::{author, says, Id};
use super::*;
use serde_json::Value;
use tehas_ports::{Actor, Caller, Comment, Scope, Site as _};

/// The newest comment of issue 7.
pub(super) fn newest(world: &Fake) -> Comment {
    let site = tehas_ports::fake::FakeSite::new(world);
    let mut b = site
        .blueprints(&Actor::Ours(Scope::Full), Caller::new("newest"))
        .unwrap();
    let seven = tehas_ports::BlueprintNo::new(7).unwrap();
    let all = b
        .comments(seven, tehas_ports::ALL_MAX)
        .unwrap()
        .into_items();
    all.last().unwrap().clone()
}

/// `text` on issue 7 by `by`, edited since by `editor`.
fn says_edited(world: &Fake, by: (&str, Id), editor: Option<(&str, Id)>, ago: i64, text: &str) {
    says(world, by, ago, text);
    let Some((login, id)) = editor else { return };
    let clock = world.clock();
    let now = tehas_core::time::now();
    clock.set(At::new(now - ago + 10));
    let editor = author(world, login, id);
    world.edit_comment_as(&newest(world).id, text, editor);
    clock.set(At::new(now));
}

/// A comment's writer, its editor, and whether it counts for alice.
type Hands = ((&'static str, Id), Option<(&'static str, Id)>, bool);

const HANDS: [Hands; 9] = [
    (("alice", Id::Recorded), None, true),
    (("alice", Id::Recorded), Some(("alice", Id::Recorded)), true),
    (("alice", Id::Recorded), Some(("alice", Id::Another)), false),
    (("alice", Id::Recorded), Some(("alice", Id::Missing)), false),
    (("alice", Id::Another), Some(("alice", Id::Recorded)), false),
    (("alice", Id::Missing), Some(("alice", Id::Recorded)), false),
    // A site's logins differ in case alone for one account only.
    (("Alice", Id::Recorded), None, true),
    (("ALICE", Id::Another), None, false),
    (("Alice", Id::Missing), None, false),
];

/// `login` with the id on record for alice, whatever its case.
fn hand((login, id): (&'static str, Id)) -> (&'static str, Id) {
    match id {
        Id::Recorded if login != "alice" => (login, Id::Of("alice")),
        _ => (login, id),
    }
}

#[test]
fn a_plan_answer_counts_by_the_ids_of_its_writer_and_of_its_editor() {
    for (by, editor, want) in HANDS {
        let (w, _served, _world) = asking_in("mallory", &[], |world| {
            says_edited(&world, hand(by), editor, 40, "Adopt all.");
            world
        });
        let out = w.poll().out + &w.poll().out;
        let taken = w.plan_calls().contains('7');
        tehas_core::outln!(
            "ROW plan answer {by:?} edited {editor:?} | taken {taken} | want {want}"
        );
        assert_eq!(taken, want, "{by:?} edited {editor:?}: {out}");
        assert_eq!(out.contains("does not count"), !want, "{by:?}: {out}");
    }
}

/// The marker names a closed blocker, so the issue starts where it counts; an
/// older one that counts does not speak for a newer one that does not.
#[test]
fn a_blocked_marker_counts_by_the_ids_of_its_writer_and_of_its_editor() {
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    for (by, editor, want) in HANDS {
        let world = site_with(&[Mark::Act(Act::Block)], From::Label, &[], &[]);
        let now = tehas_core::time::now();
        let held = credited_mark(
            &world,
            Mark::Act(Act::Block),
            "alice",
            now - 100,
            BLOCKED_PIN,
        );
        let marker = format!("<!-- {word} by=12 -->");
        let world = world
            .ticket(7, |t| t.seeded(held))
            .ticket(8, |t| t.title("Eight").mark(Mark::Act(Act::Approve)))
            .ticket(12, |t| {
                t.title("Twelve").closed(tehas_ports::CloseReason::Done)
            });
        says(&world, ("alice", Id::Recorded), 95, &marker);
        says_edited(&world, hand(by), editor, 90, &marker);
        let (w, _served) = host(&world, From::Label);
        pins_saved(&w, &[(READY, READY_PIN), (word, BLOCKED_PIN)]);
        let out = w.poll().out;
        let taken = w.started() == "7 ";
        tehas_core::outln!(
            "ROW blocked marker {by:?} edited {editor:?} | taken {taken} | want {want}"
        );
        assert_eq!(taken, want, "{by:?} edited {editor:?}: {out}");
        assert_eq!(out.contains("does not count"), !want, "{by:?}: {out}");
    }
}

/// The issues the last poll's report holds for an account, each its text and
/// what clears it.
pub(super) fn held_for_accounts(w: &World) -> Vec<(String, String)> {
    let text =
        std::fs::read_to_string(Home::new(&w.home).live(tehas_core::home::Live::Dispatch)).unwrap();
    let report: Value = serde_json::from_str(&text).unwrap();
    let held = report["held"].as_array().cloned().unwrap_or_default();
    let word = |h: &Value, k: &str| h[k].as_str().unwrap().to_string();
    held.iter()
        .filter(|h| h["why"] == tehas_core::hold::HELD_ACCOUNT && h["issue"] == 7)
        .map(|h| (word(h, "text"), word(h, "clear")))
        .collect()
}

/// Each reason has its own sentence, in the log and in the report `tehas
/// status` shows, and only a login with another id is told of `--accept-id`,
/// after a look. Nothing of it is written on the issue.
#[test]
fn a_reply_that_does_not_count_is_said_with_its_reason_and_what_heals_it() {
    for (id, on_record, why, clear) in [
        (Id::Another, true, "it has another user id than the recorded one", "find out who has the login now: compare its user id with the one on an old comment that you know is theirs; only if it is the same person, run `tehas update --accept-id alice`"),
        (Id::Missing, true, "it came without a user id", "unless `tehas update` brings a newer adapter"),
        (Id::Recorded, false, "no user id is recorded for alice", "compare the login's user id with the one on an old comment that you know is theirs; if it is the same, run `tehas update`, which records it; if it is not, take the login out of `TEHAS_ALLOWED_LABELERS` before the next `tehas update`"),
    ] {
        let (w, _served, world) = asking_in("mallory", &[], |world| {
            says(&world, ("alice", id), 40, "Adopt all.");
            world
        });
        if !on_record {
            std::fs::remove_file(Home::new(&w.home).state(Kept::AccountIds)).unwrap();
        }
        let out = w.poll().out;
        assert_eq!(w.plan_calls(), "", "{id:?}: {out}");
        let line = format!("WARN: #7: a reply of alice is there and does not count: {why}");
        assert_eq!(out.matches(&line).count(), 1, "{id:?}: {out}");
        let held = held_for_accounts(&w);
        assert_eq!(held.len(), 1, "{id:?}: {held:?}");
        assert!(held[0].0.contains(why), "{held:?}");
        assert!(held[0].1.contains(clear), "{held:?}");
        assert!(held[0].1.contains("`tehas answer` answers at once"), "{held:?}");
        let asks = held[0].1.contains("--accept-id") || out.contains("--accept-id");
        assert_eq!(asks, id == Id::Another, "{held:?} {out}");
        // The comment's text is in neither.
        assert!(!held[0].0.contains("Adopt") && !line.contains("Adopt"), "{held:?}");
        assert_eq!(said_of(&world, 7), Vec::<String>::new(), "{id:?}");
    }
}

/// An app is told of by the name the record has for it: its bare name is a
/// person's, whose number would be taken in its place.
#[test]
fn an_app_that_does_not_count_is_healed_under_its_own_name() {
    let (w, _served, _world) = asking_in("mallory", &[], |world| {
        let mut by = author(&world, MILL.trim_end_matches("[bot]"), Id::Another);
        by.kind = tehas_ports::AccountKind::Bot;
        let text = format!("{}\nAdopt all.", tehas_dispatch::questions::answer_mark(7));
        world.blueprint(7, |b| b.comment_as(by, &text))
    });
    let out = w.poll().out;
    let command = format!("`tehas update --accept-id {MILL}`");
    assert!(out.contains(&command), "{out}");
    let held = held_for_accounts(&w);
    assert!(held.iter().any(|(_, c)| c.contains(&command)), "{held:?}");
}

/// A counted answer after the doubted one is taken, and nothing waits then.
#[test]
fn a_reply_that_does_not_count_keeps_no_counted_one_from_its_turn() {
    let (w, _served, _world) = asking_in("mallory", &[], |world| {
        says(&world, ("alice", Id::Another), 40, "Drop it all.");
        says(&world, ("alice", Id::Recorded), 30, "Adopt all.");
        world
    });
    let out = w.poll().out + &w.poll().out;
    assert!(w.plan_calls().contains('7'), "{out}");
    assert_eq!(held_for_accounts(&w), Vec::new(), "{out}");
}
