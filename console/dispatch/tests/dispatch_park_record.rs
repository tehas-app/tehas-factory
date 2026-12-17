//! A retry tick that is not taken, and a question on record that this host
//! does not know or cannot read: what the poll writes to GitHub and the
//! store. The decisions are fixtures in tests/fixtures/park.json; the
//! answers of the site are the ports' fake, served as the operator's site.
//!
//! A ticked box is served as it reads after #2782: the question comment
//! with no box ticked, and the reply of the account naming the choice it
//! ticked, as `common::replies::as_reply` turns one into the other.

mod common;

use common::{
    has, lacks, no_pinned_tool_ran, park_body, patched_of, said_of, served_world, World, PLAN_PIN,
};
use std::fs;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tehas_core::testing::{copy_exe, write_exe};
use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{At, CloseReason, Mark, State};

/// A child holding #7's cycle lock, as a running cycle would.
fn hold_cycle(w: &World) -> std::process::Child {
    std::fs::create_dir_all(w.cycles_dir()).unwrap();
    let lock = w.cycles_dir().join("7.lock");
    std::process::Command::new("flock")
        .arg(&lock)
        .arg("sleep")
        .arg("120")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("the lock holder runs")
}

fn started(w: &World) -> String {
    w.calls("fake-start").trim_end().to_string()
}

/// jq -r of `filter` over `input`.
fn jqr(filter: &str, input: &str) -> String {
    use std::io::Write;
    let mut c = Command::new("jq")
        .args(["-r", filter])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    let out = c.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

/// t_row: a read verb of the store through a jq filter.
fn row(w: &World, args: &[&str], filter: &str) -> String {
    jqr(filter, &w.row(args).to_string())
}

fn now() -> i64 {
    tehas_core::time::now()
}

/// The usual host: served over the fake, the bot known by its login alone,
/// the plan pin saved.
fn host(world: &tehas_ports::fake::World, name: &str) -> (World, tehas_adapter_api::serve::Served) {
    let (w, served) = served_world(world, name, 1);
    common::bot_by_login(&w);
    common::pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    (w, served)
}

/// #7 stopped, its park question 4001 asked with no box ticked, its clean
/// retry answered by alice: what `retry_ticked` handed the fake gh.
fn park_site() -> tehas_ports::fake::World {
    park_site_by("alice", "retry")
}

/// The same, the reply of `who` naming the choice `words`.
fn park_site_by(who: &str, words: &str) -> tehas_ports::fake::World {
    park_site_extra(|t| t, who, words)
}

/// The same, `more` built on the ticket: extra marks, parts, a closed one.
fn park_site_extra(
    more: impl FnOnce(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
    who: &str,
    words: &str,
) -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(7, |t| {
        let t = t
            .title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(
                4001,
                "tehas-bot",
                At::new(now() - 60),
                &park_body(&[" ", " "]),
            )
            .note(4002, who, At::new(now() - 30), words);
        more(t)
    })
}

/// #7 stopped on record: its last cycle, on alice's approval, ended parked
/// with its question 4001 asked. The store half of `World::parked`.
fn record_park(w: &World) {
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
}

/// #7 as an epic with 13 sub-issues, `done` of them closed: what the
/// `work-7.json` of the fixture gave with its sub_issues_summary.
fn epic_site(done: u64) -> tehas_ports::fake::World {
    let world = park_site();
    for i in 8..21 {
        let closed = i - 8 < done;
        let _ = world.clone().ticket(i, move |t| {
            let t = t.title("Sub-issue");
            if closed {
                t.closed(CloseReason::Done)
            } else {
                t
            }
        });
    }
    let keys: Vec<_> = (8..21).map(|i| world.key(i)).collect();
    world
        .clone()
        .ticket(7, move |t| keys.into_iter().fold(t, |t, k| t.part(k)))
}

/// `served_world` with every mark of a ticket refused: what `edit-fails-on`
/// did to the fake gh.
fn served_mark_fails(
    world: &tehas_ports::fake::World,
    name: &str,
) -> (World, tehas_adapter_api::serve::Served) {
    let faulty =
        Faulty::new(FakeSite::new(world)).on(Op::Tickets(TicketsOp::Mark), Fault::Forbidden);
    let site = Arc::new(common::CleanIds::new(
        Arc::new(faulty) as Arc<dyn tehas_ports::Site>
    ));
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let w = World::new(name);
    common::bot_by_login(&w);
    // No stub gh: the denied one is the first on the PATH.
    std::fs::remove_file(w.t().join("bin/gh")).expect("the stub gh is gone");
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
    w.env(tehas_core::features::GH_STUB_VAR, "");
    // The checkout is a clone of the setting, whatever the site names.
    let repo = world.project().as_str().to_string();
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    std::fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    w.slots(
        1,
        &[
            &format!("TEHAS_REPO={repo}"),
            &format!("TEHAS_WORK_REPO={}", w.checkout().display()),
        ],
    );
    (w, served)
}

/// Whether a note the served fake took on issue `n` begins with `text`.
fn said_on(world: &tehas_ports::fake::World, n: u64, text: &str) -> bool {
    said_of(world, n).iter().any(|b| b.starts_with(text))
}

#[test]
fn a_retry_tick_on_an_issue_whose_cycle_was_an_epic_starts_nothing_and_the_tick_stays() {
    let world = epic_site(0);
    let (w, served) = host(&world, "record-epic");
    record_park(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "skip #7: it is an epic with 13 sub-issues open, and an epic is never started",
    );
    // No label of tehas's on it is theirs to take, and the tick stays for a
    // person to deal with.
    assert_eq!(w.marks(Some(7)), 0);
    assert_eq!(w.notes(7), 0);
    assert_eq!(w.park_q(7), "4001");
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn and_a_dry_run_of_that_tick_says_the_same_and_changes_nothing() {
    let world = epic_site(0);
    let (w, served) = host(&world, "record-epic-dry");
    record_park(&w);
    let r = w.dispatch(&["--dry-run"]);
    drop(served);
    has(
        &r.out,
        "skip #7: it is an epic with 13 sub-issues open, and an epic is never started",
    );
    lacks(&r.out, "would run a cycle");
    assert_eq!(w.marks(None), 0);
    assert_eq!(w.park_q(7), "4001");
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_retry_answered_is_used_up_once_the_issue_is_marked() {
    let world = park_site();
    let (w, served) = host(&world, "record-used-up");
    record_park(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
    // Nothing edits the question: the start took it off the record.
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    assert_eq!(w.park_q(7), "none");
    no_pinned_tool_ran(&w);
}

#[test]
fn when_the_issue_cannot_be_marked_the_tick_stays_and_the_next_poll_starts_the_retry() {
    let world = park_site();
    let (w, served) = served_mark_fails(&world, "record-mark-fails");
    record_park(&w);
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "ERROR: could not mark #7 as running, not starting a cycle",
    );
    assert_eq!(started(&w), "");
    assert_eq!(w.park_q(7), "4001");
    drop(served);
    // The site as it was: the refused mark wrote nothing, so the tick is
    // there to take again.
    let served2 = common::re_serve(&w, &world);
    w.clear_calls();
    let r = w.poll();
    drop(served2);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_start_whose_question_cannot_be_taken_off_the_record_starts_nothing_and_its_tick_and_question_stay(
) {
    let world = park_site();
    let (w, served) = host(&world, "record-withdraw-refused");
    record_park(&w);
    w.store_refuses(
        "question-answered 7 --id 4001 --withdraw",
        1,
        "store: busy #7: the database is locked",
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "ERROR: #7: the question of its park could not be taken off the record (busy), not starting a cycle");
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(Some(7)), 0);
    assert_eq!(w.park_q(7), "4001");
    assert_eq!(row(&w, &["approval-current", "7"], ".approval"), "null");
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_withdraw_that_timed_out_after_it_was_done_puts_the_question_back_and_the_next_poll_starts_the_retry(
) {
    let world = park_site();
    let (w, served) = host(&world, "record-withdraw-timeout");
    record_park(&w);
    let bin = w.home.join("libexec/store");
    let store = w.t().join("store-bin");
    fs::remove_file(&bin).unwrap();
    write_exe(
        &bin,
        format!(
            "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>'{calls}'\nif [ \"${{1:-}}\" = question-answered ]; then\n  '{s}' \"$@\" >/dev/null 2>&1; exit 124\nfi\nexec '{s}' \"$@\"\n",
            calls = w.t().join("calls/store").display(),
            s = store.display()
        ),
    )
    .unwrap();
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not be taken off the record (timeout)");
    assert_eq!(started(&w), "");
    assert_eq!(w.park_q(7), "4001");
    fs::remove_file(&bin).unwrap();
    w.clear_calls();
    copy_exe(&store, &bin).unwrap();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7");
}

#[test]
fn a_retry_the_store_would_not_spend_once_the_issue_is_marked_is_a_warning_and_the_cycle_starts() {
    let world = park_site();
    let (w, served) = host(&world, "record-spend-refused");
    record_park(&w);
    w.store_refuses("park-retry 7", 1, "store: busy #7: the database is locked");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "WARN: #7: the retry of its park could not be spent (busy)",
    );
    assert_eq!(started(&w), "7");
    assert_eq!(w.park_q(7), "none");
}

#[test]
fn a_retry_ticked_on_an_issue_that_is_not_parked_starts_nothing() {
    for (have, marks) in [
        ("tehas:question", vec![Mark::State(State::Question)]),
        (
            "needs-human-attention tehas:question tehas:running",
            vec![
                Mark::State(State::NeedsPerson),
                Mark::State(State::Question),
                Mark::State(State::Running),
            ],
        ),
        (
            "needs-human-attention tehas:question tehas:awaiting-merge",
            vec![
                Mark::State(State::NeedsPerson),
                Mark::State(State::Question),
                Mark::State(State::AwaitingMerge),
            ],
        ),
    ] {
        // What the fixture's not_parked did: the issue carries exactly the
        // labels named, the question 4001 asked and its retry answered.
        let site = tehas_ports::fake::World::new();
        let world = site.ticket(7, |t| {
            let t = t
                .title("Faster search")
                .text("Make it fast.")
                .note(
                    4001,
                    "tehas-bot",
                    At::new(now() - 60),
                    &park_body(&[" ", " "]),
                )
                .note(4002, "alice", At::new(now() - 30), "retry");
            marks.into_iter().fold(t, |t, m| t.mark(m))
        });
        let (w, served) = host(&world, "record-not-parked");
        record_park(&w);
        // An issue marked tehas:running with no lock is swept as lost, which
        // is another law. The cycle that stopped it still holds its lock here,
        // as it did in the fixture world.
        let mut holder = have.contains("tehas:running").then(|| hold_cycle(&w));
        let r = w.poll();
        if let Some(h) = holder.as_mut() {
            let _ = h.kill();
        }
        drop(served);
        assert_eq!(started(&w), "", "{have}: {}", r.out);
        assert_eq!(w.marks(None), 0, "{have}: {:?}", w.writes_of(7));
        // The note answers the reply, so a later poll reads it no more.
        assert!(
            said_on(
                &world,
                7,
                "Retry was asked for, but this issue is not parked, so nothing was started."
            ),
            "{:?}",
            said_of(&world, 7)
        );
        has(
            &r.out,
            "skip #7: a retry was answered but the issue is not parked",
        );
        assert_eq!(w.park_q(7), "4001", "{have}");
        no_pinned_tool_ran(&w);
    }
}

#[test]
fn a_retry_tick_on_an_issue_closed_since_its_cycle_stopped_starts_nothing() {
    let world = park_site_extra(|t| t.closed(CloseReason::Done), "alice", "retry");
    let (w, served) = host(&world, "record-closed");
    record_park(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(Some(7)), 0);
    assert_eq!(w.park_q(7), "4001");
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    no_pinned_tool_ran(&w);
}

// A question is the factory's only if this host has its id on record. The
// agent in a container holds the bot's token: it can post a comment with a
// marker and apply labels, but it cannot write the host's state directory.
/// Issue 9, never parked by this host, made to look parked.
fn unrecorded_site() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    world.ticket(9, |t| {
        t.title("Nine")
            .text("Words.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(
                4001,
                "tehas-bot",
                At::new(now() - 60),
                "Please confirm you have seen this.\n\n- [ ] Retry from a clean start\n\n<!-- tehas:question kind=park issue=3 turn=1 -->",
            )
            .note(4002, "alice", At::new(now() - 30), "retry")
    })
}

#[test]
fn a_bot_comment_with_a_park_marker_that_the_host_has_no_record_of_starts_nothing() {
    let world = unrecorded_site();
    let (w, served) = host(&world, "record-unrecorded");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    assert!(
        said_on(
            &world,
            9,
            "This question is not one the factory is waiting on. To retry, apply `tehas:ready`."
        ),
        "{:?}",
        said_of(&world, 9)
    );
    assert_eq!(w.park_q(9), "none");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_question_on_record_of_another_issue_is_no_record_for_this_one() {
    // 4001 is the question of #7's park. The tick on #9 is in a comment of
    // that id.
    let world = unrecorded_site().ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(
                4001,
                "tehas-bot",
                At::new(now() - 60),
                &park_body(&[" ", " "]),
            )
    });
    let (w, served) = host(&world, "record-other-issue");
    record_park(&w);
    w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    assert!(
        said_on(
            &world,
            9,
            "This question is not one the factory is waiting on."
        ),
        "{:?}",
        said_of(&world, 9)
    );
    assert_eq!(w.park_q(7), "4001");
    no_pinned_tool_ran(&w);
}

#[test]
fn a_tick_in_a_question_taken_off_the_record_starts_nothing() {
    // As the cycle leaves it when the label tehas:question could not be added.
    let world = park_site();
    let (w, served) = host(&world, "record-withdrawn");
    record_park(&w);
    w.store_ok(&["question-answered", "7", "--id", "4001", "--withdraw"]);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "skip #7: a choice was made in a question this host has no record of",
    );
    assert!(
        said_on(
            &world,
            7,
            "This question is not one the factory is waiting on."
        ),
        "{:?}",
        said_of(&world, 7)
    );
    no_pinned_tool_ran(&w);
}

#[test]
fn a_question_of_an_earlier_attempt_is_not_honoured_after_a_new_start() {
    let world = park_site();
    let (w, served) = host(&world, "record-earlier");
    record_park(&w);
    // A later cycle of #7, by hand, that ended without a park.
    w.t_ended(7, "-", "", &[]);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "skip #7: a choice was made in a question this host has no record of",
    );
    assert_eq!(
        row(
            &w,
            &["question-known", "7", "--id", "4001"],
            "[.known, .recorded] | tostring"
        ),
        "[false,true]"
    );
}

#[test]
fn a_question_on_record_that_could_not_be_read_skips_the_issue_no_tick_counts_and_none_is_undone() {
    for refused in ["park-show 7", "question-known 7"] {
        // A stranger's tick, which a poll that read the record would undo.
        let world = park_site_by("mallory", "retry");
        let (w, served) = host(&world, "record-unreadable");
        record_park(&w);
        w.store_refuses(refused, 1, "store: busy #7: the database is locked");
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{refused}: {}", r.out);
        assert_eq!(started(&w), "", "{refused}");
        has(
            &r.out,
            "skip #7: its question on record could not be read (busy)",
        );
        assert!(patched_of(&world, 7).is_empty(), "{refused}: edited");
        assert_eq!(w.notes_any(), 0, "{refused}");
        no_pinned_tool_ran(&w);
    }
}

#[test]
fn a_store_that_cannot_be_used_for_the_question_on_record_stops_the_poll_at_78_and_nothing_is_undone(
) {
    let world = park_site_by("mallory", "retry");
    let (w, served) = host(&world, "record-corrupt");
    record_park(&w);
    w.store_refuses(
        "park-show 7",
        78,
        "store: corrupt: the file is not a database",
    );
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "ERROR: the state store cannot be used: store: corrupt",
    );
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
}

/// A park comment whose leave box comes first, both boxes unticked: which
/// line the tick stood on shows in the reply the host took from it.
fn swapped() -> String {
    "Tehas cycle stopped.\n\n- [ ] Leave it parked\n- [ ] Retry from a clean start\n\nTick one box.\n\n<!-- tehas:question kind=park issue=7 turn=1 -->".to_string()
}

/// #7 parked, its question with the leave box first, and `words` as the
/// reply that names the choice ticked.
fn swapped_world(words: &str) -> tehas_ports::fake::World {
    tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(State::Question))
            .mark(Mark::State(State::NeedsPerson))
            .note(4001, "tehas-bot", At::new(now() - 60), &swapped())
            .note(4002, "alice", At::new(now() - 30), words)
    })
}

#[test]
fn retry_is_the_ticked_lines_text_not_its_place() {
    // The leave box comes first and was the one ticked: the reply names the
    // leave, not the place.
    let world = swapped_world("park");
    let (w, served) = host(&world, "record-swapped-leave");
    record_park(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "", "{}", r.out);
    assert!(
        w.off(7, Mark::State(State::Question)),
        "{:?}",
        w.writes_of(7)
    );

    // The retry box, in the second place, ticked: the cycle starts.
    let world = swapped_world("retry");
    let (w, served) = host(&world, "record-swapped-retry");
    record_park(&w);
    let r = w.poll();
    drop(served);
    assert_eq!(started(&w), "7", "{}", r.out);
}
