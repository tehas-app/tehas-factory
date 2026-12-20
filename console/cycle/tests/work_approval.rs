//! tehas work and the dispatcher's approval record: the text a cycle works on
//! is the text somebody approved, and the links and comments the record names
//! are what the cycle is given. This suite runs on the served path: the fake
//! world answers the reads over the adapter sockets, the writes reach the
//! asked log, and no stub gh stands on the child's PATH.

mod work;

use serde_json::json;
use std::fs;
use tehas_core::cycle_notes::Note;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testing::install_gh_shim;
use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, TicketsOp, World as FakeWorld};
use tehas_ports::{Act, Mark, Relation, Write as PortWrite};
use work::{has, lacks, uid, World, A, PNG};

fn world(name: &str) -> World {
    let w = World::new(name);
    // The home keeps its own shim of gh, as install.sh leaves it: the judged
    // read asks GitHub only through it, and a served law answers the read on
    // the site, so the runner behind the shim never runs. Nothing answers the
    // code host here: a run that still asks it reaches the denied recorder
    // and fails the test.
    install_gh_shim(&w.home).unwrap();
    // What the curl stub hands out for the files the fetch asks.
    w.stub_curl();
    w
}

/// The pins of the labels hold tehas:ready to the id the served site
/// names it, as install.sh pins the labels of the site a host really
/// talks to. `images_on` and `images_off` reset the state files, so the
/// pin is set with every serve.
fn pin_ready(w: &World) {
    w.home_file(
        Home::new(&w.home).state(State::LabelPins),
        format!(
            "{}\tLA_act:approve\n",
            tehas_core::credit::GrantLabel::Ready.name()
        ),
    );
}

/// Serve this world on the served path.
fn served(w: &World, world: FakeWorld) -> work::Stand {
    pin_ready(w);
    w.serve(world)
}

/// The served path with faults armed on the site.
fn served_with(
    w: &World,
    world: FakeWorld,
    faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
) {
    pin_ready(w);
    w.serve_with(world, faults);
}

/// The world the served site answers from: acme/widget with #7 open, this
/// text and title, written by `author` standing `association` to the
/// project (the seeding `issue_is` gave the fixture and the site).
fn issue(body: &str, association: &str, title: &str) -> FakeWorld {
    let who = if association.is_empty() {
        "OWNER"
    } else {
        association
    };
    let relation = match who {
        "OWNER" => Relation::Owner,
        "MEMBER" => Relation::Member,
        "COLLABORATOR" => Relation::Collaborator,
        _ => Relation::Outside,
    };
    let title = if title.is_empty() { "The issue" } else { title };
    FakeWorld::new()
        .named("acme/widget")
        .relation("author", relation)
        .ticket(7, |t| {
            t.title(title)
                .text(body)
                .raw(body)
                .author("author")
                .listed_of_text(World::SITE_STORES)
        })
}

/// The same, with `tehas:ready` applied by `who` at the id the home
/// records for the login: the event the judged read of
/// `console label allowed` credits, read through the tickets port.
fn issue_labelled(body: &str, association: &str, who: &str) -> FakeWorld {
    let world = issue(body, association, "");
    let at = 1_760_000_000;
    let mut by = world.account(who, tehas_ports::Realm::CodeHost);
    by.id = Some(tehas_ports::AccountId::new(uid(who).to_string()));
    let mut e =
        tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(Mark::Act(Act::Approve)));
    e.by = Some(by);
    e.at = Some(tehas_ports::At::new(at));
    e.mark_id = Some(tehas_ports::MarkId::new("LA_act:approve"));
    e.event_id = Some(tehas_ports::EventId::new(format!("E-{who}-{at}")));
    // `marked` also puts the mark on the repository's list of labels,
    // which the pins and the judge read; `seeded` brings the event with
    // the credited account id.
    world.ticket(7, |t| t.marked(Mark::Act(Act::Approve), who).seeded(e))
}

/// What a stub was called with, as `$(t_calls name)` gives it.
fn calls(w: &World, name: &str) -> String {
    w.calls(name).trim_end_matches('\n').to_string()
}

fn curl(w: &World) -> String {
    calls(w, "curl")
}

/// How many docker calls ran something: a container started for each.
fn containers(w: &World) -> usize {
    fs::read_dir(w.path("calls"))
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
                .count()
        })
        .unwrap_or(0)
}

/// The notes the served site took, as one text per line: what the stub gh
/// used to record for a comment, read back through the asked log and the
/// fake's writes.
fn notes(w: &World) -> String {
    w.writes()
        .iter()
        .filter_map(|wr| match &wr.what {
            PortWrite::TicketNote { body, .. } => Some(format!("{body:?}")),
            _ => None,
        })
        .collect::<Vec<String>>()
        .join("\n")
}

/// The method of every call the served site was asked, one per line.
fn ops(w: &World) -> String {
    w.asked()
        .iter()
        .map(|c| format!("{:?}", c.op))
        .collect::<Vec<String>>()
        .join("\n")
}

// --- The text a cycle works on -----------------------------------------------

#[test]
fn without_the_state_store_a_start_stops_at_78_before_github_is_asked() {
    let w = world("no-store");
    w.images_off();
    served(&w, issue("Words only.", "NONE", ""));
    w.record_is("alice", "Words only.", &[]);
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "tehas work: ERROR: the state store is not installed (run install.sh)",
    );
    assert!(w.asked().is_empty(), "the site was asked: {}", ops(&w));
    assert_eq!(containers(&w), 0);
}

/// An account ids file that is there and cannot be read stops a start with an
/// approval at 78 before GitHub is asked: no read, no comment, no label. One
/// line says what cannot be read and how to repair it, and the refusal note
/// carries it to the factory's line. With no token kept, a start that asked
/// for one would mint it from GitHub: none is asked for.
#[test]
fn an_account_ids_file_that_cannot_be_read_stops_a_start_at_78_before_github_is_asked() {
    let w = world("ids-unread");
    w.images_off();
    served(&w, issue("Words only.", "NONE", ""));
    w.record_is("alice", "Words only.", &[]);
    for dir in [TokenDir::App, TokenDir::Cycle] {
        let _ = fs::remove_dir_all(Home::new(&w.home).token_dir(dir));
    }
    let ids = Home::new(&w.home).state(State::AccountIds);
    let _ = fs::remove_file(&ids);
    fs::create_dir_all(&ids).unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    let file = State::AccountIds.relative();
    let said: Vec<&str> = r
        .out
        .lines()
        .filter(|l| l.starts_with("tehas work:") && l.contains(file))
        .collect();
    assert_eq!(said.len(), 1, "{}", r.out);
    has(said[0], &format!("tehas work: {file} cannot be read: "));
    has(said[0], "tehas update");
    has(said[0], "not starting a cycle");
    assert!(
        w.asked().is_empty(),
        "no call reaches the code host: {}",
        ops(&w)
    );
    assert_eq!(curl(&w), "", "no token is minted");
    for dir in [TokenDir::App, TokenDir::Cycle] {
        assert!(!Home::new(&w.home).token_dir(dir).join("token").exists());
    }
    assert_eq!(containers(&w), 0);
    assert_eq!(
        fs::read_to_string(Home::new(&w.home).cycle_note(7, Note::Refused)).unwrap(),
        "account-ids-unreadable\n"
    );
}

// --- The title of the issue --------------------------------------------------

const STORE_FAULTS: &[(i32, &str)] = &[
    (78, "store: corrupt: the file is not a database"),
    (1, "store: busy #7: the database is locked"),
];

#[test]
fn with_nothing_given_approvals_the_store_cannot_read_start_no_cycle_exit_4_and_nothing_falls_back_to_running_anyway(
) {
    let w = world("approval-unread");
    for (rc, line) in STORE_FAULTS {
        w.images_off();
        served(&w, issue("Words only.", "NONE", ""));
        w.record_is("alice", "Words only.", &[]);
        w.store_answers("approval-view", *rc, line, 0);
        let r = w.work7();
        assert_eq!(r.rc, 4, "{line}: {}", r.out);
        assert_eq!(containers(&w), 0);
        has(
            &r.out,
            "tehas work: the approval of this issue could not be read, not starting a cycle",
        );
        lacks(&r.out, "a run by hand");
        // The refusal note goes through the tickets port: the fake holds
        // the write, and the asked log held the call that made it.
        has(
            &notes(&w),
            "Tehas started no cycle: the approval of this issue could not be read. To retry, apply `tehas:ready`.",
        );
        lacks(&ops(&w), "History");
        lacks(&ops(&w), "Timeline");
    }
}

#[test]
fn with_nothing_given_an_issue_that_cannot_be_read_starts_no_cycle_exit_4_and_it_is_not_said_as_a_change(
) {
    let w = world("issue-unread");
    w.images_off();
    w.record_is("alice", "Words only.", &[]);
    served_with(
        &w,
        issue("Words only.", "NONE", ""),
        |f: Faulty<FakeSite>| f.on(Op::Blueprints(BlueprintsOp::Blueprint), Fault::Forbidden),
    );
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(containers(&w), 0);
    has(&r.out, "tehas work: the issue could not be read for its text: GitHub refused the read, not starting a cycle");
    lacks(&r.out, "changed after the approval");
    has(
        &notes(&w),
        "Tehas started no cycle: the issue could not be read for its text: GitHub refused the read. To retry, apply `tehas:ready`.",
    );
}

#[test]
fn with_nothing_given_and_no_record_the_cycle_starts_and_the_line_says_a_run_by_hand_is_its_own_approval(
) {
    let w = world("no-record");
    w.images_off();
    served(&w, issue("Words only.", "NONE", ""));
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval is recorded on this host for #7; a run by hand is its own approval",
    );
    lacks(&r.out, "changed");
    assert!(w.asked().is_empty(), "the site was asked: {}", ops(&w));
}

#[test]
fn with_nothing_given_an_approval_that_started_nothing_is_no_approval_the_run_is_by_hand() {
    let w = world("approval-unused");
    w.images_off();
    served(&w, issue("Words only.", "NONE", ""));
    w.approve(7, "alice", "approved", 1_760_000_000, &[]);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval is recorded on this host for #7; a run by hand is its own approval",
    );
    assert!(w.asked().is_empty(), "the site was asked: {}", ops(&w));
}

// --- The links of the record -------------------------------------------------

#[test]
fn an_approval_that_cannot_be_read_starts_no_cycle_exit_4() {
    let w = world("links-unread");
    w.images_on(&[]);
    served(&w, issue("Words only.", "OWNER", ""));
    w.record_is("alice", "Words only.", &[]);
    w.store_answers(
        "approval-view",
        78,
        "store: unreadable: the store holds no schema",
        0,
    );
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    has(&r.out, "the approval of this issue could not be read");
    assert_eq!(containers(&w), 0);
    assert_eq!(curl(&w), "");
}

#[test]
fn with_no_start_on_record_the_issue_is_read_as_by_hand() {
    let w = world("links-by-hand");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    served(
        &w,
        issue_labelled(&format!("![a]({A}/1111)"), "NONE", "alice"),
    );
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest("[(.images | map(.link)), .approval]"),
        format!("[[\"{A}/1111\"],null]")
    );
    assert!(
        w.port_calls(Op::Tickets(TicketsOp::History)) > 0,
        "the judged label was read through the tickets port: {}",
        ops(&w)
    );
    has(
        &r.out,
        "no approval is recorded on this host for #7; a run by hand is its own approval",
    );
}

// --- Comments ----------------------------------------------------------------

// --- Under tehasbot cycle ----------------------------------------------------

/// The start the cycle made from the unit on `by`'s approval of the issue's
/// text, and tehas work given its attempt.
fn unit_start(w: &World, by: &str) {
    w.record_is(by, "Words only.", &[]);
    w.env("TEHAS_CYCLE_ATTEMPT", "1");
}

#[test]
fn under_a_cycle_a_store_that_cannot_be_read_is_never_a_run_by_hand_exit_4_no_labeller_asked_f3() {
    let w = world("unit-unread");
    for (rc, line) in STORE_FAULTS {
        w.images_on(&[]);
        w.net(&format!("{A}/1111"), PNG);
        served(
            &w,
            issue_labelled(&format!("![a]({A}/1111)"), "NONE", "alice"),
        );
        unit_start(&w, "alice");
        w.store_answers("approval-view", *rc, line, 0);
        let r = w.work7();
        assert_eq!(r.rc, 4, "{line}: {}", r.out);
        has(
            &r.out,
            "tehas work: the approval of this start could not be read, not starting a cycle",
        );
        lacks(&r.out, "a run by hand");
        lacks(&ops(&w), "History");
        assert_eq!(curl(&w), "");
        assert_eq!(containers(&w), 0);
    }
}

#[test]
fn under_a_cycle_a_start_that_used_no_approval_and_is_no_start_by_hand_starts_nothing() {
    let w = world("unit-unused");
    w.images_off();
    served(&w, issue("Words only.", "NONE", ""));
    unit_start(&w, "alice");
    // The attempt named is not the one that used it.
    w.env("TEHAS_CYCLE_ATTEMPT", "2");
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    has(
        &r.out,
        "tehas work: no approval of this start is on record, not starting a cycle",
    );
    assert_eq!(containers(&w), 0);
}

#[test]
fn under_a_cycle_by_hand_the_run_is_by_hand_the_label_s_account_approves_as_it_always_has() {
    let w = world("unit-by-hand");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    served(
        &w,
        issue_labelled(&format!("![a]({A}/1111)"), "NONE", "alice"),
    );
    w.started(7, &["--by-hand"]);
    w.env("TEHAS_CYCLE_ATTEMPT", "1");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(&r.out, "a run by hand is its own approval");
    assert!(
        w.port_calls(Op::Tickets(TicketsOp::History)) > 0,
        "the judged label was read through the tickets port: {}",
        ops(&w)
    );
    assert_eq!(w.manifest(".images | length"), "1");
    // It touched no approval.
    let v = w.row(&["approval-current", "7"]);
    assert_eq!(
        json!([v["approval"], v["current"]]).to_string(),
        "[null,null]"
    );
}
