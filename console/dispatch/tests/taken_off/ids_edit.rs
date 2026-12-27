//! Who edited, renamed or labelled an issue counts by the user id that
//! `state/account-ids` records, not by the login alone: a change by a listed
//! person leaves an approval as it was, one by another account with that login
//! holds the issue as a stranger's does. A hold stays one on a doubt.

use super::ids::{author, Id};
use super::ids_doubt::held_for_accounts;
use super::*;
use tehas_ports::AccountKind;

/// Issue 7 changed `ago` seconds back.
pub(super) fn edited(world: &Fake, by: tehas_ports::Account, ago: i64, text: &str) {
    let now = tehas_core::time::now();
    world.set_now(At::new(now - ago));
    world.edit_as(&world.key(7), text, by);
    world.set_now(At::new(now));
}

/// Its title changed.
pub(super) fn renamed(world: &Fake, by: tehas_ports::Account, ago: i64) {
    let mut e = tehas_ports::TicketEvent::new(Happened::Retitled {
        from: "Six".into(),
        to: "Seven".into(),
    });
    e.by = Some(by);
    e.at = Some(At::new(tehas_core::time::now() - ago));
    e.event_id = Some(tehas_ports::EventId::new(format!("E-renamed-{ago}")));
    let _ = world.clone().ticket(7, |t| t.seeded(e));
}

/// Issue 7 under alice's own label, put on 600 seconds back.
pub(super) fn approved() -> Fake {
    site(From::Comment, &[], &[("alice", 600, true)])
}

/// The host over `world` with bob on the list too, under `on_record`.
fn two_listed(world: &Fake, on_record: Option<u64>) -> (World, tehas_adapter_api::serve::Served) {
    let (w, served) = host(world, From::Comment);
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    let both = "TEHAS_ALLOWED_LABELERS='alice bob'";
    w.slots(1, &[&*repo, &*tree, "TEHAS_COMMENT_APPROVAL=on", both]);
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let kept = std::fs::read_to_string(&ids).unwrap();
    let mut kept: String = kept
        .lines()
        .filter(|l| !l.split(' ').any(|w| w == "bob"))
        .map(|l| format!("{l}\n"))
        .collect();
    if let Some(id) = on_record {
        kept.push_str(&format!("bob {id}\n"));
    }
    std::fs::write(&ids, kept).unwrap();
    (w, served)
}

/// An ordinary host: listed people edit and rename the issue behind the
/// approval, and it starts as it always did, with nothing said.
#[test]
fn a_change_by_a_listed_person_leaves_the_approval_as_it_was() {
    for by in ["alice", "bob"] {
        let world = approved();
        edited(
            &world,
            author(&world, by, Id::Recorded),
            300,
            &with_spec("More words."),
        );
        renamed(&world, author(&world, by, Id::Recorded), 200);
        let (w, _served) = two_listed(&world, Some(uid("bob")));
        let out = w.poll().out;
        assert_eq!(w.started(), "7 ", "{by}: {out}");
        assert!(!out.contains("does not count"), "{by}: {out}");
        assert_eq!(held_for_accounts(&w), Vec::new(), "{by}: {out}");
    }
}

/// What a doubted change says in the log and in the report, and on the issue.
#[track_caller]
fn holds(case: &str, w: &World, world: &Fake, out: &str, login: &str, why: &str, clear: &str) {
    assert_eq!(w.started(), "", "{case}: {out}");
    let line = format!("WARN: #7: an edit of {login} is there and does not count: {why}");
    assert_eq!(out.matches(&line).count(), 1, "{case}: {out}");
    let held = held_for_accounts(w);
    assert_eq!(held.len(), 1, "{case}: {held:?}");
    assert!(held[0].0.contains(why), "{case}: {held:?}");
    assert!(held[0].1.contains(clear), "{case}: {held:?}");
    assert!(
        held[0].1.contains("apply the label again"),
        "{case}: {held:?}"
    );
    assert_eq!(said_of(world, 7), Vec::<String>::new(), "{case}");
}

const OTHER: (&str, &str) = (
    "it has another user id than the recorded one",
    "run `tehas update --accept-id alice`",
);
const NONE: (&str, &str) = (
    "it came without a user id",
    "unless `tehas update` brings a newer adapter",
);

#[test]
fn an_edit_by_another_account_with_a_listed_login_holds_the_issue() {
    for (id, (why, clear)) in [(Id::Another, OTHER), (Id::Missing, NONE)] {
        let world = approved();
        edited(
            &world,
            author(&world, "alice", id),
            300,
            &with_spec("Other words."),
        );
        let (w, _served) = host(&world, From::Comment);
        let out = w.poll().out;
        holds(
            &format!("edit {id:?}"),
            &w,
            &world,
            &out,
            "alice",
            why,
            clear,
        );
    }
}

#[test]
fn a_new_title_by_another_account_with_a_listed_login_holds_the_issue() {
    for (id, (why, clear)) in [(Id::Another, OTHER), (Id::Missing, NONE)] {
        let world = approved();
        renamed(&world, author(&world, "alice", id), 300);
        let (w, _served) = host(&world, From::Comment);
        let out = w.poll().out;
        holds(
            &format!("title {id:?}"),
            &w,
            &world,
            &out,
            "alice",
            why,
            clear,
        );
    }
}

/// The last edit is the listed person's, the one before it is not.
#[test]
fn an_edit_under_a_listed_person_s_later_one_holds_too() {
    let world = approved();
    edited(
        &world,
        author(&world, "alice", Id::Another),
        300,
        &with_spec("Other words."),
    );
    edited(
        &world,
        author(&world, "alice", Id::Recorded),
        200,
        &with_spec("Other words!"),
    );
    let (w, _served) = host(&world, From::Comment);
    let out = w.poll().out;
    holds("history", &w, &world, &out, "alice", OTHER.0, OTHER.1);
}

/// A listed login as the site gives an account that is neither a person nor
/// an app: with no id, of a kind it does not say.
fn without_kind(world: &Fake) -> tehas_ports::Account {
    let mut a = author(world, "alice", Id::Missing);
    a.kind = AccountKind::Unknown;
    a
}

/// Such an account is nobody of the list, as the last to change the issue, by
/// its text or its title, and under a listed person's later change.
#[test]
fn a_change_by_a_listed_login_with_no_id_and_no_kind_holds_the_issue() {
    type Change = fn(&Fake);
    let changes: [(&str, Change); 5] = [
        ("edit", |w| {
            edited(w, without_kind(w), 300, &with_spec("Other words."))
        }),
        ("title", |w| renamed(w, without_kind(w), 300)),
        ("edit, then title", |w| {
            edited(w, without_kind(w), 300, &with_spec("Other words."));
            renamed(w, without_kind(w), 200);
        }),
        ("edit under a later one", |w| {
            edited(w, without_kind(w), 300, &with_spec("Other words."));
            edited(
                w,
                author(w, "alice", Id::Recorded),
                200,
                &with_spec("Other words!"),
            );
        }),
        ("title under a later one", |w| {
            renamed(w, without_kind(w), 300);
            renamed(w, author(w, "alice", Id::Recorded), 200);
        }),
    ];
    for (case, change) in changes {
        let world = approved();
        change(&world);
        let (w, _served) = host(&world, From::Comment);
        let out = w.poll().out;
        tehas_core::outln!("ROW {case} | started {:?}", w.started());
        holds(case, &w, &world, &out, "alice", NONE.0, NONE.1);
    }
}

/// The same account as the author of a part of an approved epic, and as the
/// one who changed it.
#[test]
fn a_part_by_a_listed_login_with_no_id_and_no_kind_starts_nothing() {
    type Change = fn(&Fake);
    let changes: [(&str, Change); 3] = [
        ("author", |w| w.written_by(&w.key(7), without_kind(w))),
        ("edit", |w| edited(w, without_kind(w), 800, WORDS)),
        ("title", |w| renamed(w, without_kind(w), 800)),
    ];
    for (case, change) in changes {
        let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
        change(&world);
        let (w, _served) = host(&world, From::Epic);
        let out = w.poll().out;
        let held = held_for_accounts(&w);
        tehas_core::outln!("ROW part, {case} | started {:?} | {held:?}", w.started());
        assert_eq!(w.started(), "", "{case}: {out}");
        let line = format!("alice is there and does not count: {}", NONE.0);
        assert_eq!(out.matches(&line).count(), 1, "{case}: {out}");
        assert_eq!(held.len(), 1, "{case}: {held:?}");
        assert!(held[0].0.contains(NONE.0), "{case}: {held:?}");
        assert!(held[0].1.contains(NONE.1), "{case}: {held:?}");
    }
}

/// A second listed person with no id on record: the update records it, and the
/// next poll starts the issue.
#[test]
fn an_edit_by_a_listed_person_with_no_id_on_record_holds_until_it_is_recorded() {
    let world = approved();
    edited(
        &world,
        author(&world, "bob", Id::Recorded),
        300,
        &with_spec("More words."),
    );
    let (w, _served) = two_listed(&world, None);
    let out = w.poll().out;
    let why = "no user id is recorded for bob";
    holds(
        "unrecorded",
        &w,
        &world,
        &out,
        "bob",
        why,
        "compare the login's user id with the one on an old comment that you know is theirs; if it is the same, run `tehas update`, which records it; if it is not, take the login out of `TEHAS_ALLOWED_LABELERS` before the next `tehas update`",
    );
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let kept = std::fs::read_to_string(&ids).unwrap();
    std::fs::write(&ids, format!("{kept}bob {}\n", uid("bob"))).unwrap();
    let out = w.poll().out;
    assert_eq!(w.started(), "7 ", "{out}");
}

/// An app that changed the text or the title is told of by the name the record
/// has for it, never by the bare one, which is a person's.
#[test]
fn a_change_by_an_app_is_healed_under_the_app_s_own_name() {
    let changes: [fn(&Fake, tehas_ports::Account); 2] = [
        |w, by| edited(w, by, 300, &with_spec("Other words.")),
        |w, by| renamed(w, by, 300),
    ];
    for change in changes {
        let world = approved();
        let mut by = author(&world, MILL.trim_end_matches("[bot]"), Id::Another);
        by.kind = AccountKind::Bot;
        change(&world, by);
        let (w, _served) = host(&world, From::Comment);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{out}");
        let command = format!("`tehas update --accept-id {MILL}`");
        assert!(out.contains(&command), "{out}");
        let held = held_for_accounts(&w);
        assert!(held.iter().any(|(_, c)| c.contains(&command)), "{held:?}");
    }
}

/// Issue 7 as a part of the approved epic 5, `change` done to it before the
/// approval: what started, what was logged, and what the issue was told.
fn part_with(change: impl FnOnce(&Fake)) -> (String, String, Vec<String>) {
    let world = site(From::Epic, &[600], &[(MILL, 100, true)]);
    change(&world);
    let (w, _served) = host(&world, From::Epic);
    let out = w.poll().out;
    (w.started(), out, said_of(&world, 7))
}

/// A part's author, editors and namers are the listed people or the factory's
/// app, by id and kind. The issue is told neither an id nor that a login
/// changed hands.
#[test]
fn a_part_by_another_account_with_a_known_login_starts_nothing() {
    let slug = |world: &Fake, kind: AccountKind| {
        let mut a = author(world, "tehas-bot", Id::Another);
        a.kind = kind;
        a
    };
    type Change<'a> = Box<dyn FnOnce(&Fake) + 'a>;
    let edit = |a: tehas_ports::Account| -> Change { Box::new(move |w| edited(w, a, 800, WORDS)) };
    let title = |a: tehas_ports::Account| -> Change { Box::new(move |w| renamed(w, a, 800)) };
    let wrote =
        |a: tehas_ports::Account| -> Change { Box::new(move |w| w.written_by(&w.key(7), a)) };
    let at = default_world();
    let (alice, other) = (
        || author(&at, "alice", Id::Recorded),
        || author(&at, "alice", Id::Another),
    );
    let (app, person) = (
        || slug(&at, AccountKind::Bot),
        || slug(&at, AccountKind::Person),
    );
    for (case, change, starts) in [
        ("edited by alice", edit(alice()), true),
        ("edited by the app", edit(app()), true),
        ("edited by another alice", edit(other()), false),
        ("edited by a person named as the app", edit(person()), false),
        ("named by alice", title(alice()), true),
        ("named by the app", title(app()), true),
        ("named by another alice", title(other()), false),
        ("named by a person named as the app", title(person()), false),
        ("written by alice", wrote(alice()), true),
        ("written by the app", wrote(app()), true),
        ("written by another alice", wrote(other()), false),
        (
            "written by a person named as the app",
            wrote(person()),
            false,
        ),
    ] {
        let (started, out, said) = part_with(change);
        tehas_core::outln!("ROW {case} | started {started:?} | want {starts}");
        assert_eq!(started == "7 ", starts, "{case}: {out}");
        assert_eq!(out.contains("does not count: "), !starts, "{case}: {out}");
        assert!(!said.is_empty(), "{case}: {out}");
        for said in said.into_iter().filter(|_| !starts) {
            assert!(
                !said.contains("990001") && !said.contains("user id"),
                "{case}: {said}"
            );
            assert!(said.contains("could not be settled"), "{case}: {said}");
        }
    }
}

/// A person's choice of the driver goes when a listed person takes the label
/// off. By another account of that login it does not: nothing starts, and the
/// issue is told no id.
#[test]
fn a_driver_label_taken_off_by_another_account_with_a_listed_login_starts_nothing() {
    const LEAN_PIN: &str = "LA_choice_lean";
    let word = tehas_core::credit::GrantLabel::Lean.name();
    for id in [Id::Recorded, Id::Another, Id::Missing] {
        let world = approved();
        let lean = Mark::Choice(tehas_ports::Choice::Lean);
        let now = tehas_core::time::now();
        let on = credited_mark(&world, lean.clone(), "alice", now - 700, LEAN_PIN);
        let mut off = credited_mark(&world, lean.clone(), "alice", now - 650, LEAN_PIN);
        off.what = Happened::Unmarked(lean.clone());
        off.by = Some(author(&world, "alice", id));
        // A closed issue carries it, so the poll reads the label's id.
        let world = world
            .ticket(7, |t| t.seeded(on).seeded(off))
            .ticket(901, |t| {
                t.title("Old")
                    .mark(lean)
                    .closed(tehas_ports::CloseReason::Done)
            });
        let (w, _served) = host(&world, From::Comment);
        pins_saved(&w, &[(READY, READY_PIN), (word, LEAN_PIN)]);
        let out = w.poll().out;
        let counts = id == Id::Recorded;
        assert_eq!(w.started() == "7 ", counts, "{id:?}: {out}");
        let line = format!("a removal of {word} of alice is there and does not count: ");
        assert_eq!(out.contains(&line), !counts, "{id:?}: {out}");
        for said in said_of(&world, 7) {
            assert!(!said.contains("alice#"), "{said}");
        }
    }
}

/// `tehas:blocked` holds whoever of that login put it on: a doubt never lets
/// an issue start sooner.
#[test]
fn a_blocked_label_by_another_account_with_a_listed_login_still_holds() {
    let word = tehas_core::credit::GrantLabel::Blocked.name();
    for id in [Id::Recorded, Id::Another, Id::Missing] {
        let both = [Mark::Act(Act::Approve), Mark::Act(Act::Block)];
        let world = site_with(&both, From::Comment, &[], &[("alice", 600, true)]);
        let now = tehas_core::time::now();
        let mut held = credited_mark(&world, both[1].clone(), "alice", now - 100, BLOCKED_PIN);
        held.by = Some(author(&world, "alice", id));
        let world = world.ticket(7, |t| t.seeded(held));
        let (w, _served) = host(&world, From::Comment);
        pins_saved(&w, &[(READY, READY_PIN), (word, BLOCKED_PIN)]);
        let out = w.poll().out;
        assert_eq!(w.started(), "", "{id:?}: {out}");
    }
}

/// An open pull request holds its issue by its author's login: a doubt starts
/// no second cycle beside it.
#[test]
fn a_pull_request_of_another_account_with_a_listed_login_still_holds_its_issue() {
    for (login, on_record, held) in [
        ("bob", uid("bob"), true),
        ("bob", 990_001, true),
        ("mallory", uid("bob"), false),
    ] {
        let world = approved().change(90, "feature/seven", |c| c.author(login).body("Fixes #7"));
        let (w, _served) = two_listed(&world, Some(on_record));
        let out = w.poll().out;
        assert_eq!(w.started().is_empty(), held, "{login} {on_record}: {out}");
    }
}
