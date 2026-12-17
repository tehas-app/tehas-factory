//! `tehas labels` end to end: the table's labels go to the operator's site
//! as the tickets port's one prepare, gh keeps only the reads the ports do
//! not answer (the node ids of the pins and the creation times), and it needs
//! the repository and nothing else. And `console label allowed`: who applied
//! a label, the marks and the events asked of the served fake. Ported from
//! test/labels_test.sh (T15).

mod common;

use common::*;
use std::fs;
use std::path::PathBuf;
use tehas_core::home::State;
use tehas_core::testing::{install_gh_shim, write_exe};
use tehas_ports::fake::{Fault, Op, TicketsOp};

/// gh for `tehas labels`, on top of the shared stub's answers. With GH_MADE
/// set, a label is read only when GH_MADE names it or the second half of the
/// reads is under way: the command reads each granting label's id before the
/// site makes the marks and again after, so the first seven node-id reads
/// answer only what was there already and the seven after them answer the
/// labels the run made. GH_CREATED answers the question of when the labels
/// were made. The node-id read and the missing reads are the shared stub's.
fn labels_gh() -> String {
    let none = root().join("test/fixtures/labels-none.json");
    format!(
        r#"case "$*" in
  "api repos/"*/labels/*) n=${{2##*/}}
    [ -z "${{GH_MADE:-}}" ] || {{
      c=$(cat "$T/label-reads" 2>/dev/null || echo 0)
      printf '%s' "$((c+1))" >"$T/label-reads"
      {{ [ -e "$GH_MADE/$n" ] || [ "$c" -ge 7 ]; }} || exit 1
    }} ;;
  *"nodes {{ name color description }}"*) cat '{}' ;;
  "api "*"-f query="*) [ -z "${{GH_CREATED:-}}" ] || cat "$GH_CREATED" ;;
esac"#,
        none.display()
    )
}

/// A host with only the repository set (and the App's id), gh answering as
/// `labels_gh`, and no site standing yet. It records no account ids: the
/// allowed cases name their list in `allowed`, and the pinning cases read
/// ids from GitHub.
fn labels_base(name: &str) -> World {
    let w = World::new(&format!("labels-{name}"));
    install_gh_shim(&w.home).unwrap();
    w.instance(&["TEHAS_GITHUB_APP_ID=1", "TEHAS_REPO=acme/widget"]);
    w.gh_stub(&labels_gh());
    w
}

/// `labels_base`, with the operator's site standing: the served fake
/// answers the prepare of the marks, and the stub gh stays for the reads
/// the ports do not answer. The world back is the one it answers from.
fn host(name: &str) -> (World, tehas_ports::fake::World) {
    let w = labels_base(name);
    let world = served_world();
    w.serve_keeping_gh(world.clone());
    (w, world)
}

/// `labels_base`, with the site's prepare answered by `fault` instead.
fn host_faulted(name: &str, fault: Fault) -> World {
    let w = labels_base(name);
    w.site_faults(move |f| f.on(Op::Tickets(TicketsOp::Prepare), fault));
    w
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

/// The seven granting labels: the id suffix gh answers for each, and the
/// port word `host/labels.tsv` names it by.
const GRANTING: &[(&str, &str)] = &[
    ("ready", "Act::Approve"),
    ("plan", "Act::Plan"),
    ("refine", "Act::Refine"),
    ("finish", "Act::Finish"),
    ("blocked", "Act::Block"),
    ("lean", "Choice::Lean"),
    ("classic", "Choice::Classic"),
];

#[test]
fn it_needs_only_the_repository_and_makes_every_label_of_the_table_there() {
    let (w, world) = host("all");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The table's labels are the site's prepare: one write of it, asked of
    // the operator's site, and no label write runs on the command line any
    // more. Which
    // labels the table holds is what the adapter's read of it says.
    let prepares = world
        .wrote()
        .iter()
        .filter(|x| matches!(x.what, tehas_ports::Write::Prepare))
        .count();
    assert_eq!(prepares, 1);
    has(&r.out, "made the tehas labels");
    let gh = w.gh();
    lacks(&gh, "label create");
    // Each granting label is pinned to its id once the labels are made.
    let pinned = pins_text(&w);
    for (suffix, word) in GRANTING {
        let name = label_of(word);
        let read = "api repos/acme/widget/labels/";
        has(&gh, &format!("{read}{name} "));
        has(
            &r.out,
            &format!("pinned the label {name} as LA_{suffix} in state/labels"),
        );
        has(&pinned, &format!("{name}\tLA_{suffix}"));
    }
    assert_eq!(pinned.lines().count(), 7);
    lacks(&pinned, &label_of("State::Running"));
}

#[test]
fn once_the_pins_exist_a_label_there_with_no_pin_is_named_and_not_pinned() {
    let (w, _) = host("unpinned");
    let ready = label_of("Act::Approve");
    let plan = label_of("Act::Plan");
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    fs::write(pins(&w), format!("{ready}\tLA_old\n")).unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!("not pinned: the label {ready} is LA_ready, and state/labels pins LA_old"),
    );
    has(
        &r.out,
        &format!("not pinned: the label {plan} (LA_plan) was there before with no pin"),
    );
    // Left as it was.
    assert_eq!(pins_text(&w), format!("{ready}\tLA_old\n"));
}

#[test]
fn once_the_pins_exist_a_label_this_run_made_is_pinned() {
    let (w, _) = host("made");
    let made = w.t().join("gh-made");
    fs::create_dir_all(&made).unwrap();
    w.env("GH_MADE", &made.to_string_lossy());
    fs::create_dir_all(pins(&w).parent().unwrap()).unwrap();
    let ready = label_of("Act::Approve");
    fs::write(pins(&w), format!("{ready}\tLA_ready\n")).unwrap();
    fs::write(made.join(&ready), "").unwrap();
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "pinned the label {} as LA_plan in state/labels",
            label_of("Act::Plan")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 7);
}

/// The pins of every granting label but the blocked one, and GitHub's answer
/// of when the ready and blocked labels were made.
fn blocked_unpinned(w: &World, blocked_made: &str) {
    let text: String = GRANTING
        .iter()
        .filter(|(suffix, _)| *suffix != "blocked")
        .map(|(suffix, word)| format!("{}\tLA_{suffix}\n", label_of(word)))
        .collect();
    fs::create_dir_all(pins(w).parent().unwrap()).unwrap();
    fs::write(pins(w), text).unwrap();
    let created = w.t().join("created");
    fs::write(
        &created,
        format!("LA_ready\t2026-10-19T18:16:01Z\nLA_blocked\t{blocked_made}\n"),
    )
    .unwrap();
    w.env("GH_CREATED", &created.to_string_lossy());
}

#[test]
fn a_label_there_with_no_pin_is_pinned_when_github_says_it_was_made_with_a_pinned_one() {
    let (w, _) = host("created-with");
    blocked_unpinned(&w, "2026-10-19T18:16:09Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&w.gh(), "-f query=");
    has(&w.gh(), "-f owner=acme -f name=widget");
    has(
        &r.out,
        &format!(
            "pinned the label {} as LA_blocked in state/labels: it was made with the pinned labels",
            label_of("Act::Block")
        ),
    );
    assert_eq!(pins_text(&w).lines().count(), 7);
}

#[test]
fn one_made_long_after_the_pinned_ones_is_still_refused() {
    let (w, _) = host("created-after");
    blocked_unpinned(&w, "2026-11-19T09:00:00Z");
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        &format!(
            "not pinned: the label {} (LA_blocked) was there before with no pin",
            label_of("Act::Block")
        ),
    );
    lacks(&pins_text(&w), &label_of("Act::Block"));
}

#[test]
fn a_label_that_cannot_be_made_is_named_and_the_rest_are_still_made() {
    // The drained make is the site's one prepare: which single label the
    // site could not make is its own answer, named by the site's words in
    // the line the command passes on (src/labels.rs' tests hold the
    // naming). What the command owes is the rest: a refusal stops none of
    // them, the pins are still written and the command still fails.
    let w = host_faulted("fails", Fault::Server { applied: true });
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas labels: could not make the labels: ");
    assert_eq!(pins_text(&w).lines().count(), 7);
    has(&w.gh(), "api repos/acme/widget/labels/");
}

#[test]
fn without_the_repository_nothing_is_called() {
    let (w, _) = host("no-repo");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = labels(&w, &[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "TEHAS_REPO is not set");
    assert_eq!(w.gh(), "");
}

#[test]
fn an_argument_is_a_usage_error_before_the_settings_are_read() {
    let (w, _) = host("usage");
    w.instance(&["TEHAS_GITHUB_APP_ID=1"]);
    let r = labels(&w, &["--force"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas labels");
    lacks(&r.out, "TEHAS_REPO");
    assert_eq!(w.gh(), "");
}

// Retired with the built-in code host crate: `a_labels_description_reaches_
// gh_as_one_argument_as_the_table_has_it`. It pinned the argv of the label
// create call the crate built. The marks are the port's one prepare now and
// the making is the operator's adapter's, out of what this suite can see.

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
    install_gh_shim(&w.home).unwrap();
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
        "TEHAS_REPO=acme/widget TEHAS_ALLOWED_LABELERS='alice bob' '{}' label allowed 7 {}",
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
    assert_eq!(w.gh(), "");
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
fn a_home_whose_shim_cannot_be_run_is_a_stop_that_names_it_exit_78() {
    // With TEHAS_HOME set the shim is the only road to GitHub: a home whose
    // shim of the program cannot be run stops the question naming the path,
    // and never asks the PATH's program past the bot's token and the write
    // log (#3694, hard rule 2).
    let w = events_host("no-shim");
    labelled(&w, &["bob"]);
    fs::remove_file(w.home.join("shim/gh")).unwrap();
    let r = allowed(&w);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "console label:");
    has(&r.out, &w.home.join("shim/gh").display().to_string());
}
