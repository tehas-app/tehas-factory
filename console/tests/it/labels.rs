//! `tehas labels` end to end: the rows of the table go to the operator's
//! site as the tickets port's `ensure_mark`, one per row the site does not
//! hold yet, and every read of the marks, their ids and their made times is
//! the marks read of the site: the command asks gh nothing. And
//! `console label allowed`: who applied a label, the marks and the events
//! asked of the served fake. Ported from test/labels_test.sh (T15).

use crate::common;

use common::*;
use std::fs;
use std::path::PathBuf;
use tehas_core::home::State;
use tehas_core::testing::write_exe;
use tehas_ports::fake::{FakeSite, Fault, Op, TicketsOp};
use tehas_ports::{Actor, At, Caller, Mark, MarkName, MarkSpec, Scope, Site};

/// `labels_base`, with the operator's site standing: the served fake
/// answers the marks read and the `ensure_mark` of the rows, and the
/// gh of the PATH records that nothing runs there. The world back is
/// the one it answers from.
fn host(name: &str) -> (World, tehas_ports::fake::World) {
    let w = labels_base(name);
    let world = served_world();
    w.serve_keeping_gh(world.clone());
    (w, world)
}

/// A host with only the repository set (and the App's id), and no site
/// standing yet. It records no account ids: the allowed cases name their
/// list in `allowed`, and the pinning cases read ids from the site.
fn labels_base(name: &str) -> World {
    let w = World::new(&format!("labels-{name}"));
    w.instance(&["TEHAS_ADAPTER_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    w
}

/// `labels_base`, with the site's `ensure_mark` answered by `fault` instead.
fn host_faulted(name: &str, fault: Fault) -> World {
    let w = labels_base(name);
    w.site_faults(move |f| f.on(Op::Tickets(TicketsOp::EnsureMark), fault));
    w
}

/// Put the rows of `words` on the site, as `ensure_mark` leaves them: the
/// site's own marks of those names, made at `at` when it names a time.
fn seed(world: &tehas_ports::fake::World, words: &[&str], at: Option<i64>) {
    let mut t = FakeSite::new(world)
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("seed"))
        .unwrap();
    for word in words {
        let name = MarkName::new(label_of(word)).unwrap();
        if let Some(at) = at {
            world.mark_made(&Mark::Project(name.clone()), At::new(at));
        }
        t.ensure_mark(&MarkSpec {
            name,
            colour: None,
            about: None,
        })
        .expect("the seed marks the site");
    }
}

fn labels(w: &World, words: &[&str]) -> Run {
    w.tehas("labels", words)
}

fn pins(w: &World) -> PathBuf {
    w.at().state(State::LabelPins)
}

fn pins_text(w: &World) -> String {
    fs::read_to_string(pins(w)).unwrap_or_default()
}

/// The rows of `host/labels.tsv`, the table the command brings.
fn table_rows() -> usize {
    fs::read_to_string(root().join("host/labels.tsv"))
        .unwrap()
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter(|l| l.split('\t').count() == 4)
        .count()
}

/// The granting labels: the port word of each, as the table names it by.
const GRANTING: &[&str] = &[
    "Act::Approve",
    "Act::Plan",
    "Act::Finish",
    "Act::Block",
    "Choice::Lean",
    "Choice::Classic",
];

/// The id the site gives the ensured mark of a granting word: the fake's
/// own id shape, a label of that name made by `ensure_mark`.
fn site_id(word: &str) -> String {
    format!("LA_{}", label_of(word))
}

#[test]
fn it_needs_only_the_repository_and_makes_every_label_of_the_table_there() {
    let (w, world) = host("all");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The table's rows are the site's marks: one `ensure_mark` write per
    // row the site does not hold yet, asked of the operator's site, and no
    // label write runs on the command line any more. Which rows the table
    // holds is the one owner's answer.
    let ensured = world
        .wrote()
        .iter()
        .filter(|x| matches!(x.what, tehas_ports::Write::EnsureMark(_)))
        .count();
    assert_eq!(ensured, table_rows());
    has(&r.out, "made the tehas labels");
    // The marks read answers the ids and the made times: gh is asked
    // nothing, not even once.
    w.no_gh_ran();
    // Each granting label is pinned to the id the site gives it, once the
    // labels are made.
    let pinned = pins_text(&w);
    for word in GRANTING {
        let name = label_of(word);
        has(
            &r.out,
            &format!(
                "pinned the label {name} as {} in state/labels",
                site_id(word)
            ),
        );
        has(&pinned, &format!("{name}\t{}", site_id(word)));
    }
    assert_eq!(pinned.lines().count(), 6);
    lacks(&pinned, &label_of("State::Running"));
}

/// The three labels of the frozen list that no table makes: a run makes and
/// pins none of them, and takes none off the issue that carries it.
#[test]
fn it_makes_no_label_of_a_refine_and_takes_none_off() {
    let of_a_refine = ["tehas:refine", "tehas:refined", "tehas:replaced"];
    for there in [false, true] {
        let (w, world) = host("refine");
        if there {
            world.clone().ticket(7, |t| {
                (of_a_refine.iter())
                    .fold(t, |t, m| t.mark(Mark::Project(MarkName::new(*m).unwrap())))
            });
        }
        let r = labels(&w, &[]);
        assert_eq!(r.rc, 0, "{}", r.out);
        let made: Vec<String> = (world.wrote().into_iter())
            .map(|x| match x.what {
                tehas_ports::Write::EnsureMark(spec) => spec.name.as_str().to_string(),
                other => panic!("no write but a label of the table: {other:?}"),
            })
            .collect();
        assert!(made.contains(&label_of("Act::Plan")), "{made:?}");
        for name in of_a_refine {
            assert!(!made.iter().any(|m| m == name), "{name}: {made:?}");
            lacks(&r.out, name);
            lacks(&pins_text(&w), name);
        }
    }
}

#[test]
fn a_row_the_site_holds_already_is_not_ensured_again() {
    // The marks read says what the site holds: of the table's rows, only
    // the rows the site is without are asked of it to make.
    let (w, world) = host("held");
    seed(&world, &["Act::Approve", "State::Running"], None);
    // The seeding's own writes stand before the run: only the writes the
    // command takes are of this law.
    let from = world.wrote().len();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let names: Vec<String> = world
        .wrote()
        .into_iter()
        .skip(from)
        .filter_map(|x| match x.what {
            tehas_ports::Write::EnsureMark(spec) => Some(spec.name.as_str().to_string()),
            _ => None,
        })
        .collect();
    assert!(
        !names.contains(&label_of("Act::Approve")),
        "ready was ensured again: {names:?}"
    );
    assert!(
        !names.contains(&label_of("State::Running")),
        "running was ensured again: {names:?}"
    );
    assert!(
        names.contains(&label_of("Act::Plan")),
        "plan was not ensured: {names:?}"
    );
}

#[test]
fn once_the_pins_exist_a_label_there_with_no_pin_is_named_and_not_pinned() {
    // All seven granting labels stand on the site before the run: none of
    // them is new, so a label the pins do not hold is one that may be
    // another label renamed to the name, and it is refused.
    let (w, world) = host("unpinned");
    seed(&world, GRANTING, None);
    let ready = label_of("Act::Approve");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    fs::write(pins(&w), format!("{ready}\tLA_old\n")).unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "not pinned: the label {ready} is {}, and state/labels pins LA_old",
            site_id("Act::Approve")
        ),
    );
    has(
        &r.out,
        &format!(
            "not pinned: the label {} ({}) was there before with no pin",
            label_of("Act::Plan"),
            site_id("Act::Plan")
        ),
    );
    // Left as it was.
    assert_eq!(pins_text(&w), format!("{ready}\tLA_old\n"));
}

#[test]
fn once_the_pins_exist_a_label_this_run_made_is_pinned() {
    // The ready label is pinned to the id the site gives it; the rest of
    // the granting labels stand on the site for the first time this run,
    // so the run pins them.
    let (w, _) = host("made");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    let ready = label_of("Act::Approve");
    fs::write(pins(&w), format!("{ready}\t{}\n", site_id("Act::Approve"))).unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "pinned the label {} as {} in state/labels",
            label_of("Act::Plan"),
            site_id("Act::Plan")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 6);
}

/// The pins of every granting label but the blocked one, to the ids the
/// site gives, and the site's answer of when the six and the blocked label
/// were made: the six together at `made`, the blocked one at `blocked_made`.
fn blocked_unpinned(w: &World, world: &tehas_ports::fake::World, made: &str, blocked_made: &str) {
    let pinned: Vec<&str> = GRANTING
        .iter()
        .copied()
        .filter(|word| *word != "Act::Block")
        .collect();
    seed(
        world,
        &pinned,
        Some(tehas_core::time::from_iso(made).unwrap()),
    );
    seed(
        world,
        &["Act::Block"],
        Some(tehas_core::time::from_iso(blocked_made).unwrap()),
    );
    let text: String = pinned
        .iter()
        .map(|word| format!("{}\t{}\n", label_of(word), site_id(word)))
        .collect();
    fs::create_dir_all(pins(w).parent().unwrap()).unwrap();
    fs::write(pins(w), text).unwrap();
}

#[test]
fn a_label_there_with_no_pin_is_pinned_when_the_site_says_it_was_made_with_a_pinned_one() {
    let (w, world) = host("created-with");
    blocked_unpinned(&w, &world, "2026-10-19T18:16:01Z", "2026-10-19T18:16:09Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The made time is the marks read's own answer: the site is asked for
    // it as for the ids, and gh is asked nothing.
    w.no_gh_ran();
    has(
        &r.out,
        &format!(
            "pinned the label {} as {} in state/labels: it was made with the pinned labels",
            label_of("Act::Block"),
            site_id("Act::Block")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 6);
}

#[test]
fn one_made_long_after_the_pinned_ones_is_still_refused() {
    let (w, world) = host("created-after");
    blocked_unpinned(&w, &world, "2026-10-19T18:16:01Z", "2026-11-19T09:00:00Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "not pinned: the label {} ({}) was there before with no pin",
            label_of("Act::Block"),
            site_id("Act::Block")
        ),
    );
    lacks(&pins_text(&w), &label_of("Act::Block"));
}

#[test]
fn a_label_that_cannot_be_made_is_named_and_the_rest_are_still_made() {
    // The drained make is the site's one `ensure_mark` per row the site is
    // without: the fault stops every ask, and the site applied each one
    // before it failed. The naming of the first label refused is of the
    // command's own laws (src/labels.rs holds them). What the command owes
    // is the rest: a refusal stops none of them, the pins are still
    // written and the command still fails.
    let w = host_faulted("fails", Fault::Server { applied: true });
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "tehas labels: could not make the label {}: ",
            label_of("Act::Approve")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 6);
    w.no_gh_ran();
}

/// The instance names an upstream: the industry makes the labels.
fn upstream(w: &World) {
    w.instance(&[
        "TEHAS_ADAPTER_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        "TEHAS_ADAPTER_UPSTREAM_SPKI=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
    ]);
}

/// With an upstream named the industry makes the labels and then runs
/// `tehas labels` on the host: the command makes none, names each row the
/// site is without, and pins every granting label the site holds, read
/// through the operator's site.
#[test]
fn with_an_upstream_named_it_makes_no_label_and_pins_the_ones_there() {
    let (w, world) = host("upstream");
    upstream(&w);
    // The industry made every row but the running one.
    let table = fs::read_to_string(root().join("host/labels.tsv")).unwrap();
    let words: Vec<&str> = table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split('\t').nth(3))
        .filter(|word| *word != "State::Running")
        .collect();
    seed(&world, &words, None);
    let from = world.wrote().len();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "a missing label fails the command: {}", r.out);
    assert_eq!(world.wrote().len(), from, "no label was made");
    has(&r.out, "no labels made: with an upstream named");
    has(
        &r.out,
        &format!(
            "the label {} is not in the repository",
            label_of("State::Running")
        ),
    );
    let pinned = pins_text(&w);
    for word in GRANTING {
        let name = label_of(word);
        has(&pinned, &format!("{name}\t{}", site_id(word)));
    }
    assert_eq!(pinned.lines().count(), 6);
}

/// The pins were made while the blocked label was missing. The industry
/// makes it later and runs `tehas labels` again: made in the minute before
/// the run, it is pinned and the command passes; made long before, it may
/// be another label renamed to the name and stays refused
/// (tehas-app/tehas-factory#5724).
#[test]
fn with_an_upstream_named_a_label_the_industry_made_just_before_is_pinned() {
    let now = tehas_core::time::now();
    for (name, blocked_made, rc) in [
        ("upstream-late", now - 5, 0),
        ("upstream-old", now - 86_400, 1),
    ] {
        let (w, world) = host(name);
        upstream(&w);
        blocked_unpinned(
            &w,
            &world,
            &tehas_core::time::iso(now - 30 * 86_400),
            &tehas_core::time::iso(blocked_made),
        );
        let table = fs::read_to_string(root().join("host/labels.tsv")).unwrap();
        let rest: Vec<&str> = table
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .filter_map(|l| l.split('\t').nth(3))
            .filter(|word| !GRANTING.contains(word))
            .collect();
        seed(&world, &rest, None);
        let r = labels(&w, &[]);
        assert_eq!(r.rc, rc, "{name}: {}", r.out);
        let blocked = label_of("Act::Block");
        if rc == 0 {
            has(
                &r.out,
                &format!(
                    "pinned the label {blocked} as {} in state/labels",
                    site_id("Act::Block")
                ),
            );
            assert_eq!(pins_text(&w).lines().count(), 6);
        } else {
            has(
                &r.out,
                &format!(
                    "not pinned: the label {blocked} ({}) was there before with no pin",
                    site_id("Act::Block")
                ),
            );
            lacks(&pins_text(&w), &blocked);
        }
    }
}

/// With an upstream named and the pins there, a granting label with no pin
/// that the site held long before the run may be another label renamed to
/// the name: it is named and not pinned, a label that is not the pinned one
/// is named, no label is made and the file is left as it was
/// (tehas-app/tehas-factory#5724).
#[test]
fn with_an_upstream_named_and_the_pins_there_an_older_label_is_named_and_not_pinned() {
    let (w, world) = host("upstream-pinned");
    upstream(&w);
    let table = fs::read_to_string(root().join("host/labels.tsv")).unwrap();
    let words: Vec<&str> = table
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.split('\t').nth(3))
        .collect();
    seed(&world, &words, Some(tehas_core::time::now() - 30 * 86_400));
    let ready = label_of("Act::Approve");
    let kept = format!("{ready}\tLA_old\n");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    fs::write(pins(&w), &kept).unwrap();
    let from = world.wrote().len();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(world.wrote().len(), from, "no label was made");
    lacks(&r.out, "is not in the repository");
    has(
        &r.out,
        &format!(
            "not pinned: the label {ready} is {}, and state/labels pins LA_old",
            site_id("Act::Approve")
        ),
    );
    for word in GRANTING.iter().filter(|word| **word != "Act::Approve") {
        has(
            &r.out,
            &format!(
                "not pinned: the label {} ({}) was there before with no pin",
                label_of(word),
                site_id(word)
            ),
        );
    }
    assert_eq!(pins_text(&w), kept);
}

/// A marks read the site refuses on the direct road: the command names
/// the read and fails, makes no label, and writes no pins file
/// (tehas-app/tehas-factory#5724).
#[test]
fn a_marks_read_the_site_refuses_makes_and_pins_nothing() {
    let w = labels_base("unread");
    w.site_faults(|f| f.on(Op::Tickets(TicketsOp::Marks), Fault::Forbidden));
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas labels: the marks could not be read: ");
    lacks(&r.out, "made the tehas labels");
    assert!(w.site_world().wrote().is_empty(), "no label was made");
    assert!(!pins(&w).exists(), "no pins file");
    w.no_gh_ran();
}

#[test]
fn without_the_repository_nothing_is_called() {
    let (w, _) = host("no-repo");
    w.instance(&["TEHAS_ADAPTER_APP_ID=1"]);
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_REPO is not set");
    w.no_gh_ran();
}

#[test]
fn an_argument_is_a_usage_error_before_the_settings_are_read() {
    let (w, _) = host("usage");
    w.instance(&["TEHAS_ADAPTER_APP_ID=1"]);
    let r = labels(&w, &["--force"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas labels");
    lacks(&r.out, "TEHAS_REPO");
    w.no_gh_ran();
}

// Retired with the built-in code host crate: `a_labels_description_reaches_
// gh_as_one_argument_as_the_table_has_it`. It pinned the argv of the label
// create call the crate built. The marks ride the port's `ensure_mark` now
// and the making is the operator's adapter's, out of what this suite can see.

// --- console label allowed ----------------------------------------------------

/// The id the site's fake gives the ready mark, which is what its events
/// carry and what the pins therefore pin.
const READY_ID: &str = "LA_act:approve";

fn ready() -> tehas_ports::Mark {
    tehas_ports::Mark::Act(tehas_ports::Act::Approve)
}

/// The user id the site gives a login of these tests. The case of a login
/// is no difference to the account behind it.
fn uid(login: &str) -> u64 {
    match login.to_lowercase().as_str() {
        "alice" => 510,
        "bob" => 307,
        _ => 777,
    }
}

/// A host with the ready label pinned to the mark id the site gives it and
/// the ids of alice and bob on record. The judged read is the ports': the
/// repository's marks and the issue's events answer from the served fake,
/// and GitHub is asked neither.
fn events_host(name: &str) -> World {
    let w = World::new(&format!("labels-allowed-{name}"));
    w.home_file(tehas_core::accounts::FILE, "alice 510\nbob 307\n");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    fs::write(
        pins(&w),
        format!("{}\t{READY_ID}\n", label_of("Act::Approve")),
    )
    .unwrap();
    // The App's token program: the judged read stands as the factory.
    let token = w.home.join("bin/tehasbot");
    fs::create_dir_all(token.parent().unwrap()).unwrap();
    write_exe(&token, "#!/bin/sh\necho ghs_app\n").unwrap();
    w
}

fn allowed(w: &World) -> Run {
    w.sh(&format!(
        "TEHAS_REPO=acme/widget TEHAS_ADAPTER_APP_ID=1 TEHAS_ALLOWED_LABELERS='alice bob' '{}' label allowed 7 {}",
        w.console().display(),
        label_of("Act::Approve")
    ))
}

/// One application of the ready mark by `login`, as the drained read gives
/// it: the event carries its own id, the mark's id, and the actor's user
/// id (None for an account the site cannot name).
fn event(login: &str, id: Option<u64>, at: i64, n: usize) -> tehas_ports::TicketEvent {
    let mut a = tehas_ports::Account::new(
        tehas_ports::Realm::CodeHost,
        tehas_ports::Login::new(login),
        tehas_ports::AccountKind::Person,
    );
    a.id = id.map(|i| tehas_ports::AccountId::new(i.to_string()));
    let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(ready()));
    e.by = Some(a);
    e.at = Some(tehas_ports::At::new(at));
    e.mark_id = Some(tehas_ports::MarkId::new(READY_ID));
    e.event_id = Some(tehas_ports::EventId::new(format!("LE_{login}_{n}")));
    e
}

/// A world whose issue 7 carries the ready mark and these applications.
fn events_world(evs: Vec<tehas_ports::TicketEvent>) -> tehas_ports::fake::World {
    served_world().ticket(7, move |t| {
        let mut t = t.mark(ready());
        for e in evs {
            t = t.seeded(e);
        }
        t
    })
}

/// Issue 7 as the site holds it, and a fresh served fake answering from
/// that world: each of `logins` applied the ready mark in turn, oldest
/// first, each actor carrying the site's user id of its login.
fn labelled(w: &World, logins: &[&str]) {
    let evs: Vec<_> = logins
        .iter()
        .enumerate()
        .map(|(i, login)| event(login, Some(uid(login)), 1_760_000_000 + i as i64, i))
        .collect();
    w.serve_keeping_gh(events_world(evs));
}

/// `labelled` of one login, the actor carrying this user id: None is the
/// id the site has for an account it cannot name.
fn labelled_id(w: &World, login: &str, id: Option<u64>) {
    w.serve_keeping_gh(events_world(vec![event(login, id, 1_760_000_000, 0)]));
}

#[test]
fn the_label_counts_when_an_allowed_account_applied_it_most_recently() {
    let w = events_host("counts");
    labelled(&w, &["mallory", "bob"]);
    let r = allowed(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The judged read is the ports': the repository's marks and the
    // issue's events come from the site, and GitHub is asked nothing.
    w.no_gh_ran();
}

#[test]
fn it_does_not_when_the_last_account_is_not_allowed_or_no_event_applies_it() {
    let w = events_host("not");
    labelled(&w, &["alice", "mallory"]);
    let r = allowed(&w);
    assert_eq!(r.rc, 1);
    assert_eq!(r.out, "");
    labelled(&w, &[]);
    let r = allowed(&w);
    assert_eq!(r.rc, 1);
    assert_eq!(r.out, "");
}

#[test]
fn it_does_not_when_the_allowed_login_in_any_case_comes_with_another_user_id_or_none() {
    let w = events_host("ids");
    for (login, id) in [
        ("bob", Some(99)),
        ("bob", None),
        ("Bob", Some(99)),
        ("BOB", None),
    ] {
        labelled_id(&w, login, id);
        let r = allowed(&w);
        assert_eq!(r.rc, 1, "{login} {id:?}: {}", r.out);
        has(&r.out, "does not count");
    }
}

#[test]
fn events_that_cannot_be_read_are_2_not_a_refusal() {
    let w = events_host("unread");
    // Issue 7 as the site holds it, with bob's application standing: the
    // fault is then what cannot be read.
    w.site_world().ticket(7, |t| {
        t.mark(ready())
            .seeded(event("bob", Some(307), 1_760_000_000, 0))
    });
    // The site's answer of the events that does not arrive, and one that
    // does not parse: both read as unread, which is 2, not a refusal.
    w.site_faults(|f| f.on(Op::Tickets(TicketsOp::History), Fault::Timeout));
    assert_eq!(allowed(&w).rc, 2);
    w.site_faults(|f| f.on(Op::Tickets(TicketsOp::History), Fault::Malformed));
    assert_eq!(allowed(&w).rc, 2);
}

#[test]
fn a_home_without_the_shim_is_answered_by_the_site() {
    // Who applied a label is the site's answer alone: a home that holds no
    // shim of gh is asked nothing for it.
    let w = events_host("no-shim");
    labelled(&w, &["bob"]);
    let _ = fs::remove_dir_all(w.home.join("shim"));
    let r = allowed(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    w.no_gh_ran();
}
