//! The newest word decides, also where it may be a listed person's and cannot
//! be told: with no user id on it, or none on record, nothing older acts and a
//! person sees why. Another account's word, by its id, holds nothing up.

use super::ids::{says, Id};
use super::ids_doubt::held_for_accounts;
use super::*;

/// The host of `w` with alice and bob on the list; bob's id is on record where
/// `bob` says so.
fn two_listed(w: &World, world: &Fake, bob: bool) {
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let mill = format!("TEHAS_MILLWRIGHT_APP={MILL}");
    let both = "TEHAS_ALLOWED_LABELERS='alice bob'";
    w.slots(
        1,
        &[&*repo, &*tree, &*mill, "TEHAS_MILLWRIGHT_EPICS=on", both],
    );
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let kept = std::fs::read_to_string(&ids).unwrap();
    let others = kept.lines().filter(|l| !l.split(' ').any(|w| w == "bob"));
    let mut kept: String = others.map(|l| format!("{l}\n")).collect();
    if bob {
        kept.push_str(&format!("bob {}\n", uid("bob")));
    }
    std::fs::write(&ids, kept).unwrap();
}

/// A newer word, whether bob's id is on record, and whether the older one of
/// alice acts all the same.
type Newer = ((&'static str, Id), bool, bool);

const NEWER: [Newer; 6] = [
    (("bob", Id::Recorded), true, false),
    (("bob", Id::Missing), true, false),
    (("bob", Id::Recorded), false, false),
    (("alice", Id::Missing), true, false),
    (("bob", Id::Another), true, true),
    (("alice", Id::Another), true, true),
];

/// Whether the wait is told where a person looks: only for a word in doubt.
#[track_caller]
fn told(w: &World, ((login, id), bob, acts): Newer, out: &str) {
    let doubted = !acts && (id != Id::Recorded || !bob);
    let held = held_for_accounts(w);
    assert_eq!(held.len(), usize::from(doubted), "{held:?}: {out}");
    for (text, clear) in held {
        assert!(
            text.contains(&format!("a reply of {login} is there")),
            "{text}"
        );
        assert!(clear.contains("`tehas update`"), "{clear}");
        assert!(clear.contains("no older answer acts"), "{clear}");
    }
}

/// A park of issue 7 with what `said` says after its question, polled once, and
/// the log; `bob` as [`two_listed`] has it.
fn park_with(bob: bool, said: impl Fn(&Fake)) -> (World, String) {
    let now = tehas_core::time::now();
    let asks = [State::NeedsPerson, State::Question].map(Mark::State);
    let question = park_body(&[" ", " "]);
    let world = site_with(&asks, From::Epic, &[], &[]).ticket(7, |t| {
        t.note(4001, "tehas-bot", At::new(now - 450), &question)
            .seeded(approved_event())
    });
    said(&world);
    let (w, _served) = host(&world, From::Epic);
    two_listed(&w, &world, bob);
    bot_by_login(&w);
    pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    let out = w.poll().out;
    (w, out)
}

#[test]
fn a_newer_leave_of_a_park_that_may_be_a_listed_person_s_lets_no_older_retry_start() {
    for newer in NEWER {
        let (w, out) = park_with(newer.1, |world| {
            says(world, ("alice", Id::Recorded), 100, "retry");
            says(world, newer.0, 50, "Leave it parked");
            // Words that choose nothing take nothing back, whoever's they are.
            says(world, ("bob", Id::Missing), 40, "Thanks!");
        });
        assert_eq!(w.started() == "7 ", newer.2, "{newer:?}: {out}");
        told(&w, newer, &out);
    }
}

#[test]
fn a_newer_end_of_a_session_that_may_be_a_listed_person_s_lets_no_older_answer_run() {
    for newer in NEWER {
        let (w, _served, world) = asking_in("mallory", &[], |world| {
            says(&world, ("alice", Id::Recorded), 45, "Adopt all.");
            says(&world, newer.0, 40, "end");
            world
        });
        two_listed(&w, &world, newer.1);
        let out = w.poll().out;
        let ran = w.plan_calls().contains('7') || (w.poll(), w.plan_calls().contains('7')).1;
        assert_eq!(ran, newer.2, "{newer:?}: {out}");
        if !newer.2 {
            told(&w, newer, &out);
        }
    }
}

/// A hold of a listed person whose id is not on record holds, though the site
/// gives them no standing; one of another account with the login does not.
#[test]
fn a_hold_by_a_listed_person_with_no_id_on_record_ends_the_approval() {
    for (id, bob, starts) in [
        (Id::Recorded, false, false),
        (Id::Recorded, true, false),
        (Id::Another, true, true),
    ] {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        says(&world, ("bob", id), 400, HOLD);
        let (w, _served) = host(&world, From::Epic);
        two_listed(&w, &world, bob);
        w.env("TEHAS_MANAGER_NAME", "industry");
        let out = w.poll().out;
        assert_eq!(w.started() == "7 ", starts, "{id:?} {bob}: {out}");
    }
}

/// Who edited a comment of alice's since: nobody, alice, or somebody the site
/// does not name, by no editor or by the word the plugin has for one.
const EDITS: [Option<Option<&str>>; 4] =
    [None, Some(Some("alice")), Some(None), Some(Some("(gone)"))];

/// Whether the site names who made `edit`.
fn is_named(edit: Option<Option<&str>>) -> bool {
    edit != Some(None) && edit != Some(Some("(gone)"))
}

/// `text` of alice on issue 7, `ago` seconds back, edited since as `edit` says.
fn says_edited(world: &Fake, ago: i64, text: &str, edit: Option<Option<&str>>) {
    says(world, ("alice", Id::Recorded), ago, text);
    let Some(by) = edit else { return };
    let now = tehas_core::time::now();
    world.set_now(At::new(now - ago + 5));
    let by = by.map(|l| match l {
        "(gone)" => super::ids::gone(),
        _ => super::ids::author(world, l, Id::Recorded),
    });
    world.edit_comment_as(&super::ids_doubt::newest(world).id, text, by);
    world.set_now(At::new(now));
}

/// A reply that somebody edited and the site does not say who is not its
/// writer's own word: it starts nothing, no older one acts in its place, and a
/// person sees what to do. Nobody's edit, and the writer's own, are as before.
#[test]
fn a_reply_edited_by_nobody_named_waits_and_leaves_no_older_one_to_act() {
    for edit in EDITS {
        let named = is_named(edit);
        let (w, out) = park_with(true, |w| says_edited(w, 100, "retry", edit));
        let (started, held) = (w.started() == "7 ", held_for_accounts(&w));
        assert_eq!(started, named, "{edit:?}: {out}");
        assert_eq!(held.is_empty(), named, "{edit:?}: {held:?}");
        let (w, out) = park_with(true, |w| {
            says(w, ("bob", Id::Recorded), 100, "retry");
            says_edited(w, 50, "Leave it parked", edit);
        });
        let held = held_for_accounts(&w);
        assert_eq!(w.started(), "", "{edit:?}: {out}");
        assert_eq!(held.is_empty(), named, "{edit:?}: {held:?}");
        for (text, clear) in held {
            let why =
                "a reply of alice is there and does not count: who edited it could not be read";
            assert_eq!(text, why);
            assert!(clear.starts_with("write a new comment; "), "{clear}");
        }
    }
}

/// A hold comment holds, whoever edited it.
#[test]
fn a_hold_edited_by_nobody_named_ends_the_choice_before_it() {
    for edit in EDITS {
        let (w, out) = park_with(true, |w| {
            says(w, ("bob", Id::Recorded), 100, "retry");
            says_edited(w, 50, HOLD, edit);
        });
        assert_eq!(w.started(), "", "{edit:?}: {out}");
        assert!(
            out.contains("alice put the issue on hold after it"),
            "{out}"
        );
    }
}

/// A comment that names a closed blocker lets the issue start, but not one
/// that nobody named edited; an older one does not speak for it.
#[test]
fn a_blocked_marker_edited_by_nobody_named_holds() {
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    for edit in EDITS {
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
        says_edited(&world, 90, &marker, edit);
        let (w, _served) = host(&world, From::Label);
        pins_saved(&w, &[(READY, READY_PIN), (word, BLOCKED_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.started() == "7 ", is_named(edit), "{edit:?}: {out}");
    }
}

/// `ghost` is a login like any other where it comes with an id: a stranger,
/// whose edit takes the words from their writer and holds nothing up.
#[test]
fn a_reply_edited_by_the_real_account_named_ghost_holds_nothing_up() {
    let (w, out) = park_with(true, |w| {
        says(w, ("alice", Id::Recorded), 100, "retry");
        says(w, ("bob", Id::Recorded), 50, "Leave it parked");
        let mut by = super::ids::gone();
        by.id = Some(tehas_ports::AccountId::new("10137"));
        let id = super::ids_doubt::newest(w).id;
        w.edit_comment_as(&id, "Leave it parked", by);
    });
    assert_eq!(w.started(), "7 ", "{out}");
    assert_eq!(held_for_accounts(&w), Vec::new(), "{out}");
}

/// The status names the listed person whose own word is in doubt, and says of
/// that one alone that no older answer acts until it is settled. A stranger
/// with a listed login beside it, before or after, neither takes that line's
/// place nor is said to hold anything back.
#[test]
fn a_stranger_s_reply_is_not_said_to_hold_the_older_answers_back() {
    const HOLDS: &str = "until then no older answer acts";
    for (bob, stranger) in [(50, 40), (40, 50)] {
        let (w, out) = park_with(true, |w| {
            says(w, ("alice", Id::Recorded), 100, "retry");
            let mut said = [
                (bob, ("bob", Id::Missing), "Leave it parked"),
                (stranger, ("alice", Id::Another), "retry"),
            ];
            said.sort_by_key(|(ago, _, _)| -ago);
            for (ago, by, text) in said {
                says(w, by, ago, text);
            }
        });
        assert_eq!(w.started(), "", "{out}");
        let held = held_for_accounts(&w);
        assert_eq!(held.len(), 1, "{held:?}");
        assert!(held[0].0.contains("a reply of bob is there"), "{held:?}");
        assert!(held[0].1.contains(HOLDS), "{held:?}");
        let of = |who: &str| {
            let line = format!("a reply of {who} is there");
            let mut lines = out.lines().filter(|l| l.contains(&line));
            lines.next().unwrap_or_else(|| panic!("{who}: {out}"))
        };
        assert!(of("bob").contains(HOLDS), "{out}");
        assert!(of("alice").contains("--accept-id alice"), "{out}");
        assert!(!of("alice").contains(HOLDS), "{out}");
        assert!(out.find(of("bob")) < out.find(of("alice")), "{out}");
    }
}

/// A later reply of the same login that a stranger edited is no word of the
/// person's, and leaves the line of the earlier one as it was.
#[test]
fn the_line_of_a_reply_in_doubt_outlasts_a_later_one_that_a_stranger_edited() {
    let (w, out) = park_with(true, |w| {
        says(w, ("alice", Id::Recorded), 100, "retry");
        says(w, ("bob", Id::Missing), 50, "Leave it parked");
        says(w, ("bob", Id::Missing), 40, "retry");
        let mallory = super::ids::author(w, "mallory", Id::Recorded);
        w.edit_comment_as(&super::ids_doubt::newest(w).id, "retry", mallory);
    });
    assert_eq!(w.started(), "", "{out}");
    let held = held_for_accounts(&w);
    assert_eq!(held.len(), 1, "{held:?}");
    assert!(held[0].1.contains("no older answer acts"), "{held:?}");
}

/// A word in doubt holds nothing back once a newer one counts: a person ends
/// the wait by answering anew, with nothing recorded meanwhile.
#[test]
fn a_newer_reply_that_counts_ends_the_wait() {
    for (id, bob) in [(Id::Missing, true), (Id::Recorded, false)] {
        let (w, out) = park_with(bob, |w| {
            says(w, ("bob", id), 50, "Leave it parked");
            says(w, ("alice", Id::Recorded), 40, "retry");
        });
        assert_eq!(w.started(), "7 ", "{id:?}: {out}");
        assert_eq!(held_for_accounts(&w), Vec::new(), "{id:?}: {out}");
        let (w, _served, world) = asking_in("mallory", &[], |world| {
            says(&world, ("bob", id), 45, "end");
            says(&world, ("alice", Id::Recorded), 40, "Adopt all.");
            world
        });
        two_listed(&w, &world, bob);
        let out = w.poll().out + &w.poll().out;
        assert!(w.plan_calls().contains('7'), "{id:?}: {out}");
        assert_eq!(held_for_accounts(&w), Vec::new(), "{id:?}: {out}");
    }
}
