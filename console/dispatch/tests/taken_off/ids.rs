//! A comment counts for the account that `state/account-ids` records, by its
//! user id: each kind of comment by the listed login with the recorded id,
//! with another id, as after the login changed hands, and with none.

use super::*;

/// The user id a comment's author carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Id {
    Recorded,
    /// The recorded one of this login.
    Of(&'static str),
    Another,
    Missing,
}

/// `login` as the author of a comment, with `id`.
pub(super) fn author(world: &Fake, login: &str, id: Id) -> tehas_ports::Account {
    let mut a = credited(world, login);
    match id {
        Id::Recorded => {}
        Id::Of(other) => a.id = credited(world, other).id,
        Id::Another => a.id = Some(tehas_ports::AccountId::new("990001")),
        Id::Missing => a.id = None,
    }
    a
}

/// What the plugin gives for an account the site cannot name
/// (`the_published_component_names_nobody_for_an_editor_that_is_gone`).
pub(super) fn gone() -> tehas_ports::Account {
    use tehas_ports::{Account, AccountKind, Login, Realm};
    Account::new(Realm::CodeHost, Login::new("ghost"), AccountKind::Unknown)
}

/// `text` on issue 7 by `login` with `id`, `ago` seconds back.
pub(super) fn says(world: &Fake, (login, id): (&str, Id), ago: i64, text: &str) {
    let now = tehas_core::time::now();
    let by = author(world, login, id);
    let clock = world.clock();
    clock.set(At::new(now - ago));
    let _ = world.clone().blueprint(7, |b| b.comment_as(by, text));
    clock.set(At::new(now));
}

/// Fails unless what `what` does with `id` is `want`; the line stands in the
/// log of a run that passes too.
#[track_caller]
fn row(what: &str, id: Id, taken: bool, want: bool, out: &str) {
    tehas_core::outln!("ROW {what} | id {id:?} | taken {taken} | want {want}");
    assert_eq!(taken, want, "{what}, id {id:?}: {out}");
}

/// The comment that approves the start of issue 7.
#[track_caller]
fn approves(id: Id, want: bool) {
    let world = site(From::Comment, &[], &[(MILL, 100, true)]);
    let line = format!("Start #7 on {}", plan_sum_of("Seven", "Words."));
    says(&world, ("alice", id), 600, &line);
    let (w, _served) = host(&world, From::Comment);
    let out = w.poll().out;
    row("approval", id, w.started() == "7 ", want, &out);
}

#[test]
fn an_approval_with_the_recorded_id_starts() {
    approves(Id::Recorded, true);
}

#[test]
fn an_approval_with_another_id_starts_nothing() {
    approves(Id::Another, false);
}

#[test]
fn an_approval_with_no_id_starts_nothing() {
    approves(Id::Missing, false);
}

/// The reply to a planning question: whether it runs the session's next turn.
/// The reply beside it is a stranger's and answers nothing.
#[track_caller]
fn answers(what: &str, login: &str, text: &str, id: Id, want: bool) {
    let (w, _served, _world) = asking_in("mallory", &[], |world| {
        says(&world, (login, id), 40, text);
        world
    });
    let out = w.poll().out + &w.poll().out;
    row(what, id, w.plan_calls().contains('7'), want, &out);
}

#[test]
fn a_plan_answer_of_a_stranger_alone_runs_no_turn() {
    let (w, _served, _world) = asking_in("mallory", &[], |world| world);
    let out = w.poll().out + &w.poll().out;
    assert_eq!(w.plan_calls(), "", "{out}");
}

#[test]
fn a_plan_answer_with_the_recorded_id_runs_the_turn() {
    answers("plan answer", "alice", "Adopt all.", Id::Recorded, true);
}

#[test]
fn a_plan_answer_with_another_id_runs_no_turn() {
    answers("plan answer", "alice", "Adopt all.", Id::Another, false);
}

#[test]
fn a_plan_answer_with_no_id_runs_no_turn() {
    answers("plan answer", "alice", "Adopt all.", Id::Missing, false);
}

/// The millwright's marked reply to the same question, under the bare login
/// that a comment gives an app.
#[track_caller]
fn millwright_answers(id: Id, want: bool) {
    slug_answers(tehas_ports::AccountKind::Bot, id, true, want);
}

#[test]
fn a_millwright_reply_with_the_recorded_id_runs_the_turn() {
    millwright_answers(Id::Recorded, true);
}

#[test]
fn a_millwright_reply_with_another_id_runs_no_turn() {
    millwright_answers(Id::Another, false);
}

#[test]
fn a_millwright_reply_with_no_id_runs_no_turn() {
    millwright_answers(Id::Missing, false);
}

/// Issue 7 parked on its question 4001, with the comments `said` after it,
/// each its author, seconds back and text: what one poll started and said.
fn at_a_park(said: &[((&str, Id), i64, &str)]) -> (String, String) {
    let now = tehas_core::time::now();
    let asks = [State::NeedsPerson, State::Question].map(Mark::State);
    let question = park_body(&[" ", " "]);
    let world = site_with(&asks, From::Epic, &[], &[]).ticket(7, |t| {
        t.note(4001, "tehas-bot", At::new(now - 450), &question)
            .seeded(approved_event())
    });
    for (by, ago, text) in said {
        says(&world, *by, *ago, text);
    }
    let (w, _served) = host(&world, From::Epic);
    bot_by_login(&w);
    pins_saved(&w, &[(READY, READY_PIN), (PLAN_MARK, PLAN_PIN)]);
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    let out = w.poll().out;
    (w.started(), out)
}

#[track_caller]
fn retries(id: Id, want: bool) {
    let (started, out) = at_a_park(&[(("alice", id), 100, "retry")]);
    row("park choice", id, started == "7 ", want, &out);
}

#[test]
fn a_park_choice_with_the_recorded_id_starts() {
    retries(Id::Recorded, true);
}

#[test]
fn a_park_choice_with_another_id_starts_nothing() {
    retries(Id::Another, false);
}

#[test]
fn a_park_choice_with_no_id_starts_nothing() {
    retries(Id::Missing, false);
}

/// A hold comment newer than the approval, on a host a program manages.
#[track_caller]
fn holds(id: Id, want: bool) {
    for from in [From::Epic, From::Comment] {
        let world = site(from, &[600], &[(MILL, 100, true)]);
        says(&world, ("alice", id), 400, HOLD);
        let (started, out) = managed(&world, from);
        let what = format!("hold of an approval ({from:?})");
        row(&what, id, started.is_empty(), want, &out);
    }
}

#[test]
fn a_hold_with_the_recorded_id_holds() {
    holds(Id::Recorded, true);
}

#[test]
fn a_hold_with_another_id_holds_nothing() {
    holds(Id::Another, false);
}

/// An author the site does not name whole holds, as held.rs has it.
#[test]
fn a_hold_with_no_id_holds() {
    holds(Id::Missing, true);
}

/// A hold comment newer than the choice made of a park's question: it is as
/// strong from an account whose id does not fit, since it starts nothing.
#[track_caller]
fn ends_the_choice(id: Id, want: bool) {
    let choice = (("alice", Id::Recorded), 100, "retry");
    let (started, out) = at_a_park(&[choice, (("alice", id), 50, HOLD)]);
    row("hold of a park choice", id, started.is_empty(), want, &out);
}

#[test]
fn a_hold_after_a_park_choice_with_the_recorded_id_ends_it() {
    ends_the_choice(Id::Recorded, true);
}

#[test]
fn a_hold_after_a_park_choice_with_another_id_ends_it_too() {
    ends_the_choice(Id::Another, true);
}

#[test]
fn a_hold_after_a_park_choice_with_no_id_ends_it_too() {
    ends_the_choice(Id::Missing, true);
}

/// The log says of a person with the name of the millwright's app that the two
/// are of another kind, and never tells anyone to accept the person's id.
#[track_caller]
fn said_of_kind(kind: tehas_ports::AccountKind, millwright: bool, out: &str) {
    let person = kind == tehas_ports::AccountKind::Person;
    let said = out.contains("one is an app, the other is not");
    assert_eq!(said, person && millwright, "{kind:?}: {out}");
    assert!(!person || !out.contains("--accept-id"), "{out}");
}

/// The marked reply of an account of `kind` whose bare login is the
/// millwright's app's, on a host whose millwright is that app or, with
/// `app` false, the factory's own: whether it runs the session's next turn.
#[track_caller]
fn slug_answers(kind: tehas_ports::AccountKind, id: Id, app: bool, want: bool) {
    let (w, _served, world) = asking_in("mallory", &[], |world| {
        let mut by = author(&world, MILL.trim_end_matches("[bot]"), id);
        by.kind = kind;
        let mark = tehas_dispatch::questions::answer_mark(7);
        let now = tehas_core::time::now();
        let clock = world.clock();
        clock.set(At::new(now - 40));
        let text = format!("{mark}\nAdopt all.");
        let world = world.blueprint(7, |b| b.comment_as(by, &text));
        clock.set(At::new(now));
        world
    });
    if !app {
        let repo = format!("TEHAS_REPO={}", world.project().as_str());
        let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
        w.slots(1, &[&repo, &tree, "TEHAS_MILLWRIGHT_EPICS=on"]);
    }
    let out = w.poll().out + &w.poll().out;
    let what = format!("reply as mill, kind {kind:?}, millwright is mill[bot]: {app}");
    row(&what, id, w.plan_calls().contains('7'), want, &out);
    said_of_kind(kind, app, &out);
}

#[test]
fn the_millwright_s_app_itself_answers() {
    slug_answers(tehas_ports::AccountKind::Bot, Id::Recorded, true, true);
}

#[test]
fn a_person_named_as_the_millwright_s_app_answers_nothing() {
    slug_answers(tehas_ports::AccountKind::Person, Id::Another, true, false);
}

#[test]
fn a_person_named_as_the_millwright_s_app_with_no_id_answers_nothing() {
    slug_answers(tehas_ports::AccountKind::Person, Id::Missing, true, false);
}

#[test]
fn a_person_named_as_an_app_that_is_not_the_millwright_answers_nothing() {
    slug_answers(tehas_ports::AccountKind::Person, Id::Another, false, false);
}

/// The marked reply of an account with the bare login of the factory's own
/// app, on a host that names no other app: the factory's own is then the
/// millwright. The app's user id is on record, and its question carries it.
#[track_caller]
fn own_slug_answers(kind: tehas_ports::AccountKind, id: Id, want: bool) {
    let own = FACTORY.trim_end_matches("[bot]");
    let (w, _served, world) = asking_in("mallory", &[], |world| {
        let mut by = author(&world, own, id);
        if id == Id::Recorded {
            by.id = Some(tehas_ports::AccountId::new(uid(FACTORY).to_string()));
        }
        by.kind = kind;
        let text = format!("{}\nAdopt all.", tehas_dispatch::questions::answer_mark(7));
        let now = tehas_core::time::now();
        let clock = world.clock();
        clock.set(At::new(now - 40));
        let world = world.blueprint(7, |b| b.comment_as(by, &text));
        clock.set(At::new(now));
        world
    });
    let ids = Home::new(&w.home).state(Kept::AccountIds);
    let kept = std::fs::read_to_string(&ids).unwrap();
    std::fs::write(&ids, format!("{kept}{FACTORY} {}\n", uid(FACTORY))).unwrap();
    let repo = format!("TEHAS_REPO={}", world.project().as_str());
    let tree = format!("TEHAS_WORK_REPO={}", w.checkout().display());
    w.slots(1, &[&repo, &tree]);
    let out = w.poll().out + &w.poll().out;
    let what = format!("reply as {own}, kind {kind:?}, millwright is the factory's own {FACTORY}");
    row(&what, id, w.plan_calls().contains('7'), want, &out);
    said_of_kind(kind, true, &out);
}

#[test]
fn the_factory_s_own_app_answers_as_the_millwright() {
    own_slug_answers(tehas_ports::AccountKind::Bot, Id::Recorded, true);
}

#[test]
fn a_person_named_as_the_factory_s_own_app_answers_nothing() {
    own_slug_answers(tehas_ports::AccountKind::Person, Id::Another, false);
}

#[test]
fn a_person_named_as_the_factory_s_own_app_with_no_id_answers_nothing() {
    own_slug_answers(tehas_ports::AccountKind::Person, Id::Missing, false);
}
