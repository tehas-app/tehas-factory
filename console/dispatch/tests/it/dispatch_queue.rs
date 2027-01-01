//! tehas:blocked, the demand and the fault of a sandbox that cannot push,
//! where the poll's process says more than its decision: what the site is
//! asked, the store's record of a start, the files the poll writes, and the
//! console that reads them. The fault of a host that cannot push is told
//! where every production host of 2.2 stands: on the operator's site, served
//! from the ports' fake.

use crate::common;

use common::*;
use std::fs;
use tehas_core::home::{Home, State};

#[test]
fn tehas_blocked_alone_from_the_millwright_holds_the_issue_but_does_not_start_it() {
    // The block mark of the millwright's tool, applied by the factory's bot,
    // its marker naming #12 as the blocker, and #12 closed on the site: the
    // issue is held, starts nothing, and no poll edits it.
    let site = tehas_ports::fake::World::new();
    let blocked = tehas_ports::Mark::Act(tehas_ports::Act::Block);
    site.board_id(&blocked, "LA_act_blocked");
    let key12 = site.key(12);
    let world = site
        .ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .marked(blocked.clone(), "tehas-bot")
                .note(
                    10,
                    "tehas-bot",
                    tehas_ports::At::new(tehas_core::time::now() - 120),
                    "<!-- tehas:blocked by=12 -->",
                )
                .blocker(tehas_ports::Item::Ticket(key12))
        })
        .ticket(12, |t| {
            t.title("Twelve")
                .text(common::WORDS)
                .closed(tehas_ports::CloseReason::Done)
        });
    let w = World::new("queue-alone-millwright");
    let s = w.serve(world);
    // The board answers the block mark by this id, and the pin spells it,
    // as the ready laws do theirs.
    pins_saved(&w, &[("tehas:blocked", "LA_act_blocked")]);
    w.poll();
    // Nothing ran, and the site took no edit of issue 7: the hold of the
    // mark left the issue as the bot's marker wrote it.
    assert_eq!(w.started(), "");
    no_gh_ran(&w);
    assert!(
        s.writes_on(7)
            .into_iter()
            .all(|wt| !matches!(wt, tehas_ports::Write::EditTicket { .. })),
        "the poll edited issue 7: {:?}",
        s.writes()
    );
}

/// #7 ready by alice, as `more` makes it, on a host of two slots.
fn ready_seven(
    name: &str,
    more: impl FnOnce(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
) -> (World, Stand) {
    let w = World::new(name);
    let s = w.serve(ready_two().ticket(7, more));
    let lines = slot_lines(&s.world, &w);
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(2, &words);
    pin_ready(&w);
    (w, s)
}

/// The issues the poll's report holds, each with its word, text and `clear`,
/// which `tehas status` prints.
fn held(w: &World) -> Vec<(u64, String, String, String)> {
    let report: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(w.dispatch_json()).unwrap()).unwrap();
    let list = report["held"].as_array().into_iter().flatten();
    list.map(|h| tehas_core::hold::Held::parse(h).expect("an entry of the report"))
        .collect()
}

/// The entry of #7 that waits for `tickets` it cannot see.
fn waits(tickets: u64) -> Vec<(u64, String, String, String)> {
    let (text, clear) = tehas_core::hold::unseen(tickets).unwrap();
    vec![(7, "unseen-ticket".into(), text, clear.into())]
}

/// The word the port has for a ticket that cannot be seen is no name: no file
/// of the poll, no line and no comment shows it.
fn no_made_up_name(w: &World, s: &Stand, out: &str) {
    let starts = Home::new(&w.home).state(State::Starts);
    let starts = fs::read_to_string(starts).unwrap();
    let report = format!("{:?}", held(w));
    let said = s.notes_on(7).join("\n");
    for text in [out, starts.as_str(), report.as_str(), said.as_str()] {
        lacks(text, "unknown/unknown");
        lacks(text, "#unknown");
    }
}

#[test]
fn an_epic_whose_open_parts_cannot_be_seen_does_not_start() {
    let (w, s) = ready_seven("queue-unseen-parts", |t| t.unseen_parts(2));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "8 ", "{}", r.out);
    has(&r.out, "skip #7: it is an epic with 2 sub-issues open, and an epic is never started; it waits for 2 tickets that this factory cannot see; somebody who can see them closes them or takes the links away");
    assert_eq!(held(&w), waits(2));
    // There is no sub-issue the reader could be sent to.
    let said = s.notes_on(7).join("\n");
    lacks(&said, "to one of its sub-issues");
    no_made_up_name(&w, &s, &r.out);
}

/// The comment on the epic is the same whatever their number, and has no
/// digit; the log and the report have the number.
#[test]
fn the_comment_on_an_epic_does_not_count_the_tickets_it_cannot_see() {
    let start = format!("Tehas took `{READY_MARK}` off this issue and started nothing. It has open sub-issues, so it is an epic: a plan, not a change. An epic is never started. ");
    let label = format!("Apply `{READY_MARK}` to one of its sub-issues instead. ");
    let waits_for = format!("It waits for tickets that this factory cannot see: somebody who can see them closes them or takes the links away, and then `{READY_MARK}` can be applied again.");
    for (seen, unseen, next) in [(0, 1, ""), (0, 2, ""), (1, 1, label.as_str())] {
        let nine = tehas_ports::fake::World::new().key(9);
        let (w, s) = ready_seven(&format!("queue-unseen-said-{seen}-{unseen}"), |t| {
            let t = t.unseen_parts(unseen);
            if seen == 1 {
                t.part(nine)
            } else {
                t
            }
        });
        let _ = s.world.clone().ticket(9, |t| t.title("Nine"));
        let r = w.poll();
        assert_eq!(s.notes_on(7), [format!("{start}{next}{waits_for}")]);
        assert!(!s.notes_on(7)[0].contains(|c: char| c.is_ascii_digit()));
        assert_eq!(held(&w), waits(unseen as u64), "{}", r.out);
    }
}

#[test]
fn an_open_blocker_that_cannot_be_seen_holds_and_each_counts() {
    let one = "a blocked-by link holds it: 1 blocker is open; it waits for a ticket that this factory cannot see; somebody who can see it closes it or takes the link away";
    let two = "a blocked-by link holds it: 2 blockers are open; it waits for 2 tickets that this factory cannot see; somebody who can see them closes them or takes the links away";
    for (n, line) in [(1, one), (2, two)] {
        let name = format!("queue-unseen-blockers-{n}");
        let (w, s) = ready_seven(&name, |t| t.unseen_blockers(n));
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.started(), "8 ", "{}", r.out);
        has(&r.out, &format!("wait #7: {line}"));
        assert_eq!(held(&w), waits(n as u64));
        no_made_up_name(&w, &s, &r.out);
    }
}

/// `tehas status` says it on a poll that comes to no issue too.
#[test]
fn a_poll_with_no_room_reports_what_waits_for_a_ticket_it_cannot_see() {
    let (w, s) = ready_seven("queue-unseen-no-room", |t| t.unseen_blockers(1));
    for n in [20, 21] {
        w.hold(n);
    }
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "{}", r.out);
    assert_eq!(held(&w), waits(1), "{}", r.out);
    no_made_up_name(&w, &s, &r.out);
}

/// An adapter that names every blocker and part, or tells of no other: the
/// lines are the ones they were, and the report holds nothing.
#[test]
fn a_blocker_and_a_part_with_a_name_are_said_as_ever() {
    let nine = |s: &tehas_ports::fake::World| s.key(9);
    let key = nine(&tehas_ports::fake::World::new());
    let blocked = key.clone();
    let (w, s) = ready_seven("queue-seen-blocker", |t| {
        t.blocker(tehas_ports::Item::Ticket(blocked))
    });
    let _ = s.world.clone().ticket(9, |t| t.title("Nine"));
    let r = w.poll();
    has(
        &r.out,
        "wait #7: a blocked-by link holds it: 1 blocker is open\n",
    );
    assert_eq!(held(&w), []);
    let (w, s) = ready_seven("queue-seen-part", |t| t.part(key));
    let _ = s.world.clone().ticket(9, |t| t.title("Nine"));
    let r = w.poll();
    has(
        &r.out,
        "skip #7: it is an epic with 1 sub-issue open, and an epic is never started\n",
    );
    assert_eq!(held(&w), []);
    has(
        &s.notes_on(7).join("\n"),
        "to one of its sub-issues instead.",
    );
}

// The fault of a minute ago is well inside the ten minutes the poll holds
// on; one of an hour ago is past the wait, and the poll starts a push probe,
// which belongs to no issue. The record on disk stands until the probe takes it
// off or writes it fresh (console/cycle/tests/push_probe.rs).

/// The record of a sandbox that cannot push, as the cycle's push check
/// writes it: the moment, the bot's login, and the line of the refusal.
fn fault(at: &str) -> String {
    format!(
        r#"{{"at":"{at}","login":"tehas-bot","line":"remote: Permission to acme/widget denied to tehas-bot"}}"#
    )
}

/// Stand the fault of `at` in the home's state, and say what the file holds.
fn seed_fault(w: &World, at: &str) -> String {
    let file = Home::new(&w.home).state(State::PushFault);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let text = format!("{}\n", fault(at));
    fs::write(&file, &text).unwrap();
    text
}

/// What the fault file holds now.
fn kept_fault(w: &World) -> String {
    fs::read_to_string(Home::new(&w.home).state(State::PushFault)).unwrap()
}

/// The site of the fault's laws: #7 and #8 both ready, each credited to
/// alice, which a poll with room starts both of when nothing holds it.
fn ready_two() -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    site.ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready.clone())
            .seeded(asked.clone())
    })
    .ticket(8, |t| {
        t.title("Eight")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    })
}

/// A fault of a minute ago holds the poll: it says what the sandbox refused,
/// starts nothing, and the record stands untouched.
#[test]
fn a_young_push_fault_starts_nothing() {
    let (w, served) = served_world(&ready_two(), "queue-fault-young", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &tehas_core::time::iso(tehas_core::time::now() - 60));
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    has(
        &r.out,
        "holding: the sandbox cannot push: remote: Permission to acme/widget denied to tehas-bot (tehas-bot)",
    );
    lacks(&r.out, "start #");
    lacks(&r.out, "push probe");
    assert_eq!(w.calls("systemd-run"), "");
    assert_eq!(kept_fault(&w), text, "the poll touches no file");
}

/// What the unit of a push probe is started with.
const PROBE: &str = "--unit tehas-push-probe";

/// A push probe of an earlier poll ended with this status.
fn probe_ended(w: &World, rc: &str) {
    fs::write(Home::new(&w.home).state(State::PushProbeRc), rc).unwrap();
}

#[test]
fn a_dry_poll_on_an_aged_fault_starts_no_probe_and_keeps_the_hold() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let (w, served) = served_world(&ready_two(), "queue-fault-dry", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    probe_ended(&w, "78\n");
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    lacks(&r.out, "start #");
    lacks(&r.out, "push probe");
    has(&r.out, "would ask the sandbox whether it can push");
    assert_eq!(w.calls("systemd-run"), "");
    assert!(Home::new(&w.home).state(State::PushProbeRc).exists());
    assert_eq!(kept_fault(&w), text, "the dry poll touches no file");
}

/// Past its wait a fault costs no issue a start: the poll starts a check that
/// belongs to none, writes nothing on the site however often it comes, and asks
/// for no cycle token. The issues go on by themselves once the record is off.
#[test]
fn an_aged_push_fault_starts_a_probe_and_no_issue() {
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let world = ready_two();
    let (w, served) = served_world(&world, "queue-fault-aged", 2);
    pin_ready(&w);
    let text = seed_fault(&w, &at);
    for polls in 1..=3 {
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.started(), "", "{}", r.out);
        has(
            &r.out,
            "push probe: asking the sandbox whether it can push, as tehas-push-probe.service",
        );
        has(&r.out, "holding: the sandbox cannot push:");
        assert_eq!(w.calls("systemd-run").matches(PROBE).count(), polls);
    }
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
    lacks(&w.calls("tehasbot"), "--cycle");
    let unit = w.calls("systemd-run");
    has(&unit, "/bin/tehasbot push-probe");
    has(&unit, "/bin/tehasbot\" push-probe --clean");
    has(&unit, "-p RuntimeMaxSec=");
    lacks(&unit, "ghs_");
    assert_eq!(kept_fault(&w), text, "the poll touches no file");
    fs::remove_file(Home::new(&w.home).state(State::PushFault)).unwrap();
    probe_ended(&w, "0\n");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "push probe: the sandbox can push");
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
}

/// The unit's own script: the probe's status is kept, and only a push that
/// works asks for a poll at once. A host that cannot ask would poll without end.
#[test]
fn a_probe_that_ends_asks_for_a_poll_only_when_the_push_works() {
    for (rc, again) in [(0, true), (3, false), (78, false)] {
        let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
        let (w, served) = served_world(&ready_two(), &format!("queue-probe-{rc}"), 2);
        pin_ready(&w);
        seed_fault(&w, &at);
        // The unit, run to its end, with a probe that ends so.
        tehas_core::testing::write_exe(
            w.t().join("probe"),
            format!("#!/bin/sh\necho said $1\nexit {rc}\n"),
        )
        .unwrap();
        w.stub(
            "systemd-run",
            r#"while [ "$1" != env-sh ]; do shift; done; shift
"${@:1:7}" "$T/probe" "${@:9}""#,
        );
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{}", r.out);
        let home = Home::new(&w.home);
        let kept = fs::read_to_string(home.state(State::PushProbeRc)).unwrap();
        assert_eq!(kept.trim(), rc.to_string());
        assert_eq!(home.state(State::DispatchAgain).exists(), again, "{rc}");
        let log = fs::read_to_string(w.home.join("logs/dispatch-push-probe.log")).unwrap();
        assert_eq!(log, "said push-probe\n");
    }
}

/// A probe that was refused wrote the record fresh, so the poll waits again. One
/// that could not ask left it, so the poll says so and asks again.
#[test]
fn a_refused_probe_renews_the_wait_and_one_that_could_not_ask_is_asked_again() {
    let (w, served) = served_world(&ready_two(), "queue-probe-ends", 2);
    pin_ready(&w);
    let now = tehas_core::time::now();
    seed_fault(&w, &tehas_core::time::iso(now - 10));
    probe_ended(&w, "3\n");
    let r = w.poll();
    has(&r.out, "push probe: the sandbox cannot push, see ");
    lacks(&r.out, "asking the sandbox");
    assert_eq!(w.calls("systemd-run"), "");
    // Said once.
    lacks(&w.poll().out, "push probe");
    seed_fault(&w, &tehas_core::time::iso(now - 3600));
    probe_ended(&w, "78\n");
    let r = w.poll();
    drop(served);
    has(
        &r.out,
        "WARN: the sandbox could not be asked whether it can push, see ",
    );
    has(&r.out, "asking the sandbox");
    assert_eq!(w.calls("systemd-run").matches(PROBE).count(), 1);
    assert_eq!(w.started(), "");
}

/// A start whose push check was refused left `needs-human-attention` on its
/// issue. A person's fresh `tehas:ready` starts it again, and the start's
/// record says it answers that label: the cycle takes it off on that word
/// (console/cycle/tests/push_refused.rs).
#[test]
fn a_fresh_tehas_ready_answers_the_attention_label_of_a_refused_start() {
    let needs = tehas_ports::Mark::State(tehas_ports::State::NeedsPerson);
    let site = ready_two().ticket(7, |t| t.mark(needs));
    let (w, served) = served_world(&site, "queue-refused-again", 2);
    pin_ready(&w);
    w.past(
        7,
        "alice",
        "approved",
        "2026-10-01T00:00:00Z",
        &["--status", "push-fault"],
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    let a = w.row(&["approval-current", "7"]);
    assert_eq!(a["current"]["how"], "approved", "{a}");
    assert_eq!(a["current"]["input"]["attention"], true, "{a}");
}

// The open pull requests are asked for in parts: the list, and then the
// factory's own by number.

const CHANGES: tehas_ports::fake::Op =
    tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Changes);

/// The pin of the blocked label, by the id the served site gives its mark.
const BLOCK_PIN: &str = "LA_act_block";

const BLOCK_MARK: &str = tehas_core::label_pins::GRANTING[3];

/// `own` open pull requests of the factory from #60, the last with `last` as
/// its body, beside the two ready issues.
fn with_own(own: u64, last: &str) -> tehas_ports::fake::World {
    (60..60 + own).fold(ready_two(), |w, n| {
        let text = if n + 1 == 60 + own { last } else { "Words." };
        w.change(n, &format!("work-{n}"), |c| {
            c.author("tehas-bot").body(text)
        })
    })
}

/// A poll of `world` with its faults, #7 and #8 ready and three slots:
/// the world of the host, the served site and what the poll said.
fn polled(
    world: tehas_ports::fake::World,
    name: &str,
    faults: impl FnOnce(
        tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
    ) -> tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
) -> (World, Stand, Run) {
    let w = World::new(name);
    let s = w.serve_with(world, faults);
    let repo = s.world.project().as_str().to_string();
    let work = w.checkout().display().to_string();
    w.slots(
        3,
        &[
            &format!("TEHAS_REPO={repo}"),
            &format!("TEHAS_WORK_REPO={work}"),
        ],
    );
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    pins_saved(&w, &[(READY_MARK, READY_PIN), (BLOCK_MARK, BLOCK_PIN)]);
    let r = w.poll();
    (w, s, r)
}

/// The poll asks for the factory's own pull requests by number, ten a
/// question, and the eleventh of them holds the issue it names.
#[test]
fn the_factory_s_own_pull_requests_are_asked_by_number() {
    let world = with_own(11, "Closes #7")
        .bodies_by_number()
        .change(90, "feature/issue-8", |c| {
            c.fork(true).author("mallory").body("Closes #8")
        })
        .change(91, "work-91", |c| c.author("mallory").body("Closes #8"));
    let (w, s, r) = polled(world, "own-parts", |f| f);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "8 ", "{}", r.out);
    has(&r.out, "skip #7: pull request ");
    assert_eq!(s.calls(CHANGES), 3, "the list, then eleven numbers");
}

/// Where the answer for ten is cut the poll asks for five and five, and
/// judges by all of them.
#[test]
fn a_cut_answer_for_ten_pull_requests_is_asked_for_in_halves() {
    use tehas_ports::fake::Fault;
    let world = with_own(10, "Closes #7").bodies_by_number();
    let (w, s, r) = polled(world, "own-halves", |f| {
        f.on(CHANGES, Fault::Cut).after(1).times(1)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "8 ", "{}", r.out);
    has(&r.out, "skip #7: pull request ");
    assert_eq!(s.calls(CHANGES), 4, "the list, ten numbers, five and five");
}

/// With no pull request of its own open the poll asks the list alone.
#[test]
fn a_poll_with_no_pull_request_of_its_own_asks_the_list_alone() {
    let world = ready_two().change(90, "work-90", |c| c.author("mallory").body("Closes #8"));
    let (w, s, r) = polled(world, "own-none", |f| f);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    assert_eq!(s.calls(CHANGES), 1);
}

/// A pull request closed between the list and the read of it holds nothing.
#[test]
fn a_pull_request_closed_between_the_reads_holds_nothing() {
    let (w, s, r) = polled(with_own(1, "Closes #7"), "own-closed", |f| {
        f.when(CHANGES, 2, |w| w.close_change(60))
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(s.calls(CHANGES), 2);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
}

/// Open pull requests that could not be read, any part of them,
/// start no cycle and write nothing, and the poll says why. One that is cut
/// where it is asked for alone is named.
#[test]
fn open_pull_requests_that_could_not_be_read_hold_every_start() {
    use tehas_ports::fake::Fault;
    for (fault, read) in [
        (Fault::Cut, 0),
        (Fault::Malformed, 0),
        (Fault::Inconsistent, 0),
        (Fault::TooLarge, 0),
        (Fault::Cut, 1),
        (Fault::Malformed, 1),
        (Fault::Inconsistent, 1),
        (Fault::TooLarge, 1),
    ] {
        let (w, s, r) = polled(with_own(1, "Words."), "own-unread", |f| {
            f.on(CHANGES, fault).after(read)
        });
        let named = match (fault, read) {
            (Fault::Cut | Fault::TooLarge, 1) => "#60: ",
            _ => "",
        };
        let hold = format!(
            "holding: the open pull requests could not be read ({named}{}): no cycle starts, since one of them may already close a ready issue",
            fault.outcome().line()
        );
        assert_eq!(r.rc, 0, "{fault:?} after {read}: {}", r.out);
        has(&r.out, &hold);
        assert_eq!(w.started(), "", "{fault:?} after {read}");
        assert!(s.writes().is_empty(), "{:?}", s.writes());
        let slice = w.dispatch_state();
        assert_eq!(slice["why"], "unreadable", "{slice}");
        assert_eq!(slice["hold"], hold.as_str(), "{slice}");
    }
}

/// A call for the pull requests that timed out holds every start as an
/// answer that could not be read does and is not asked again
/// in the same poll. The next poll asks, and starts.
#[test]
fn a_call_for_the_pull_requests_that_timed_out_holds_every_start() {
    use tehas_ports::fake::Fault;
    let hold = "holding: the open pull requests could not be read (the call timed out): no cycle starts, since one of them may already close a ready issue";
    for (fault, read) in [
        (Fault::Timeout, 0),
        (Fault::Timeout, 1),
        (Fault::TimeoutMaybe { applied: false }, 0),
    ] {
        let (w, s, r) = polled(with_own(1, "Words."), "own-late", |f| {
            f.on(CHANGES, fault).after(read).times(1)
        });
        assert_eq!(r.rc, 0, "{fault:?} after {read}: {}", r.out);
        has(&r.out, hold);
        assert_eq!(s.calls(CHANGES), read + 1, "{fault:?}");
        assert_eq!(w.started(), "", "{fault:?} after {read}");
        assert!(s.writes().is_empty(), "{:?}", s.writes());
        assert_eq!(w.dispatch_state()["why"], "unreadable");
        let r = w.poll();
        assert_eq!(r.rc, 0, "{}", r.out);
        assert_eq!(w.started(), "7 8 ", "{}", r.out);
    }
}

/// A refused or spent account, or a site that is away, is exit 1.
#[test]
fn a_call_for_the_pull_requests_the_site_does_not_answer_is_exit_1() {
    use tehas_ports::fake::Fault;
    for fault in [
        Fault::SignedOut,
        Fault::Forbidden,
        Fault::Spent {
            pool: tehas_ports::Pool::Priced,
            until: tehas_ports::At::new(tehas_core::time::now() + 600),
        },
        Fault::Unreachable,
    ] {
        for read in [0, 1] {
            let (w, s, r) = polled(with_own(1, "Words."), "own-away", |f| {
                f.on(CHANGES, fault).after(read)
            });
            assert_eq!(r.rc, 1, "{fault:?} after {read}: {}", r.out);
            has(
                &r.out,
                "ERROR: the open pull requests of the queue could not be read: ",
            );
            assert_eq!(w.started(), "");
            assert!(s.writes().is_empty(), "{:?}", s.writes());
        }
    }
}

/// Open issues that could not be read are exit 1, whatever the reason: no
/// start, no demand and no list of reasons is written of them.
#[test]
fn open_issues_that_could_not_be_read_are_exit_1() {
    use tehas_ports::fake::{BoardOp, Fault, Op};
    for fault in [Fault::Cut, Fault::Malformed, Fault::TooLarge] {
        let (w, s, r) = polled(ready_two(), "issues-unread", |f| {
            f.on(Op::Board(BoardOp::OpenWork), fault)
        });
        assert_eq!(r.rc, 1, "{fault:?}: {}", r.out);
        has(
            &r.out,
            "ERROR: the open work of the queue could not be read: ",
        );
        assert_eq!(w.started(), "");
        assert!(s.writes().is_empty(), "{:?}", s.writes());
        assert!(!Home::new(&w.home).state(State::Starts).exists());
        assert!(!w.dispatch_json().exists());
    }
}

/// The open issues are asked for once where the time of the call was over,
/// and once more where the site failed it.
#[test]
fn open_issues_whose_call_timed_out_are_asked_for_once() {
    use tehas_ports::fake::{BoardOp, Fault, Op};
    let work = Op::Board(BoardOp::OpenWork);
    for (fault, asks) in [(Fault::Timeout, 1), (Fault::Server { applied: false }, 2)] {
        let (w, s, r) = polled(ready_two(), "issues-late", |f| f.on(work, fault));
        assert_eq!(r.rc, 1, "{fault:?}: {}", r.out);
        assert_eq!(s.calls(work), asks, "{fault:?}");
        assert_eq!(w.started(), "");
    }
}

// One item that cannot be read holds that item: the poll decides the rest.

/// #7, #8 and #9 ready, each edited by alice after she applied the label, so
/// each start rests on the history of its edits.
fn ready_three_edited() -> tehas_ports::fake::World {
    let site = ready_two();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = site.ticket(9, |t| {
        t.title("Nine")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    });
    world.set_now(tehas_ports::At::new(tehas_core::time::now() - 30));
    for n in [7, 8, 9] {
        world.edit_elsewhere(&world.key(n), &common::with_spec("More words."), "alice");
    }
    world
}

const EDITS: tehas_ports::fake::Op =
    tehas_ports::fake::Op::Blueprints(tehas_ports::fake::BlueprintsOp::BodyEditsOf);

#[test]
fn an_edit_history_that_cannot_be_read_holds_its_issue_alone() {
    let world = ready_three_edited().unread_item(8);
    let (w, s, r) = polled(world, "edits-one", |f| f);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "7 9 ", "{}", r.out);
    has(&r.out, "skip #8: ");
    assert!(s.writes_on(8).is_empty(), "{:?}", s.writes_on(8));
    // The three together, then 7 alone, 8 with 9, 8 alone and 9 alone.
    assert_eq!(s.calls(EDITS), 5);
}

/// A site that does not answer for the edit histories is exit 1.
#[test]
fn a_site_that_does_not_answer_for_the_edit_histories_is_exit_1() {
    use tehas_ports::fake::Fault;
    let (w, s, r) = polled(ready_three_edited(), "edits-away", |f| {
        f.on(EDITS, Fault::Unreachable)
    });
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.started(), "");
    assert_eq!(s.calls(EDITS), 1);
}

/// `ready_two`, and #11 to #16 under the blocked label of alice, each with
/// the comment that names #12 as its blocker.
fn six_blocked() -> tehas_ports::fake::World {
    let site = ready_two();
    let blocked = tehas_ports::Mark::Act(tehas_ports::Act::Block);
    site.board_id(&blocked, BLOCK_PIN);
    let at = tehas_core::time::now() - 60;
    let asked = credited_mark(&site, blocked.clone(), "alice", at, BLOCK_PIN);
    (11..=16).fold(site, |w, n| {
        w.ticket(n, |t| {
            t.title("Later")
                .text(common::WORDS)
                .mark(blocked.clone())
                .seeded(asked.clone())
                .note(
                    n,
                    "alice",
                    tehas_ports::At::new(tehas_core::time::now() - 120),
                    &format!("<!-- {BLOCK_MARK} by=7 -->"),
                )
        })
    })
}

/// Six issues whose comments cannot be read are each held; the ready ones
/// start.
#[test]
fn six_issues_whose_comments_cannot_be_read_are_held_and_the_rest_start() {
    let world = (11..=16).fold(six_blocked(), |w, n| w.unread_item(n));
    let (w, s, r) = polled(world, "comments-six", |f| f);
    // The rest is decided, and the status says that a read was not made.
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.started(), "7 8 ", "{}", r.out);
    for n in 11..=16 {
        has(
            &r.out,
            &format!("skip #{n}: it could not be read this poll (unreadable comments of #{n}: "),
        );
        assert!(s.writes_on(n).is_empty(), "{:?}", s.writes_on(n));
    }
}

/// Six reads of comments the site fails are the site's, and exit 1.
#[test]
fn six_failures_of_the_site_are_exit_1() {
    let world = six_blocked();
    for n in 11..=16 {
        world.fail_comments(n);
    }
    let (w, s, r) = polled(world, "comments-away", |f| f);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(w.started(), "");
    assert!(s.writes().is_empty(), "{:?}", s.writes());
}
