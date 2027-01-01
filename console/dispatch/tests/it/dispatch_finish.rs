//! tehasbot dispatch without the test seams, filling the slots, stopping
//! finished cycles and the retry after a provider outage: the cases that
//! need the process. The issues, the bot's changes and the asking list
//! answer from the ports' fake, served as the operator's site: a poll of
//! these laws runs no gh.

use crate::common;

use common::*;
use std::fs;
use std::process::{Command, Stdio};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{CodeHostOp, FakeSite, Faulty, Op};
use tehas_ports::{At, ChangeState, Mark, State};

/// The site of a finish law: issue 7 ready by alice's event and issue 9
/// carrying the running mark, the two issues the laws run a poll over.
fn site_with(nine: bool) -> tehas_ports::fake::World {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let mut world = site.clone().ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    });
    if nine {
        world = world.ticket(9, |t| {
            t.title("Nine")
                .text(common::WORDS)
                .mark(Mark::State(State::Running))
        });
    }
    world
}

/// The laws' host: `world` served, one slot, the bot named, the ready pin
/// saved and the model endpoint answered. The last serve runs behind a
/// `Faulty`, so a law can count each port method the poll asks for: the
/// queue read is the one ask of the code host's changes that a poll always
/// makes, and the bot's own list for stopping a cycle is the ask the rules
/// make only when a cycle runs.
fn host(name: &str, world: &tehas_ports::fake::World) -> (World, Served, Arc<Faulty<FakeSite>>) {
    let (w, first) = served_world(world, name, 1);
    drop(first);
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    w.mesh_curl();
    pin_ready(&w);
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(Arc::new(CleanIds::new(site.clone()))).expect("the sockets bind");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    (w, served, site)
}

/// The bot's change `no` from issue 9's own branch, opened and last
/// updated at `at`, in `state`: as the code host's list gives it.
fn bot_pr(
    world: tehas_ports::fake::World,
    no: u64,
    state: ChangeState,
    at: &str,
) -> tehas_ports::fake::World {
    bot_pr_from(world, "lean/issue-9", no, state, at)
}

/// [`bot_pr`] from the branch `head`.
fn bot_pr_from(
    world: tehas_ports::fake::World,
    head: &str,
    no: u64,
    state: ChangeState,
    at: &str,
) -> tehas_ports::fake::World {
    world.set_now(At::new(epoch(at)));
    world.change(no, head, |c| {
        c.title("Work")
            .body("Fixes #9")
            .author("factory")
            .state(state)
    })
}

/// A running cycle of #9: its lock held, its start on record by hand, and
/// the stop it would be given recorded.
fn running_9(w: &World) {
    w.stub("fake-stop", "");
    w.env("TEHAS_CYCLE_STOP_CMD", "fake-stop");
    w.hold(9);
    let r = w.store(&["cycle-start", "9", "--by-hand"]);
    assert_eq!(r.rc, 0, "{}", r.out);
}

/// The one ask of the code host's changes that every queue read makes.
const QUEUE_READS: u32 = 1;

#[test]
fn an_older_merged_pull_request_does_not_stop_a_cycle_whose_newer_one_is_open() {
    let world = site_with(true);
    let (w, served, asked) = host("finish-merged", &world);
    running_9(&w);
    // The whole list, the newer open change made after the merged one, as
    // the code host pages it.
    let world = bot_pr(
        world,
        90,
        ChangeState::Merged {
            at: At::new(epoch("2099-01-01T00:00:00Z")),
            by: None,
            commit: None,
        },
        "2099-01-01T00:00:00Z",
    );
    bot_pr(world, 91, ChangeState::Open, "2099-02-01T00:00:00Z");
    let r = w.poll();
    drop(served);
    lacks(&r.out, "stop #9");
    assert_eq!(w.calls("fake-stop"), "");
    // The rules did reach the bot's list: beyond the queue read the poll
    // asked the code host for it, and with both changes before it the
    // cycle of #9 stood.
    assert!(
        asked.calls(Op::CodeHost(CodeHostOp::Changes)) > QUEUE_READS,
        "the bot's list was never asked for"
    );
}

/// A running cycle of an issue whose history of marks is past what the read
/// holds is stopped when its pull request is merged, as any other's: the
/// poll reads the issue from its labels (#5657).
#[test]
fn a_cycle_of_an_issue_past_the_history_read_is_stopped_for_its_merged_pull_request() {
    let past = 2 * (tehas_ports::ALL_MAX.get() + 1);
    let world = tehas_ports::fake::World::new().ticket(9, |t| {
        t.title("Nine")
            .text(common::WORDS)
            .mark(Mark::State(State::Running))
            .events(past, At::new(tehas_core::time::now() - 100_000))
    });
    let (w, served, _) = host("finish-past", &world);
    running_9(&w);
    bot_pr(
        world,
        90,
        ChangeState::Merged {
            at: At::new(epoch("2099-01-01T00:00:00Z")),
            by: None,
            commit: None,
        },
        "2099-01-01T00:00:00Z",
    );
    let r = w.poll();
    drop(served);
    has(&r.out, "the board could not read #9 whole");
    lacks(&r.out, "skip #9");
    has(&r.out, "stop #9: its pull request");
    assert_ne!(w.calls("fake-stop"), "", "{}", r.out);
}

/// A running refresh whose own pull request ends meanwhile. That one is older
/// than the refresh, and the rule counts the pull requests made since the cycle
/// began: its merge or its close stops nothing, and the refresh runs to its own
/// end. The issue that a merge closes stops it.
#[test]
fn a_running_refresh_is_stopped_by_its_closed_issue_and_not_by_its_ended_pull_request() {
    let now = tehas_core::time::now();
    let merged = || ChangeState::Merged {
        at: At::new(now),
        by: None,
        commit: None,
    };
    for (name, state, issue_closed) in [
        ("merged", merged(), false),
        ("closed", ChangeState::Closed { at: At::new(now) }, false),
        ("merged-and-done", merged(), true),
    ] {
        let world = tehas_ports::fake::World::new().ticket(9, |t| {
            let t = t
                .title("Nine")
                .text(common::WORDS)
                .mark(Mark::State(State::Running));
            match issue_closed {
                true => t.closed(tehas_ports::CloseReason::Done),
                false => t,
            }
        });
        let (w, served, _) = host(&format!("finish-refresh-{name}"), &world);
        w.stub("fake-stop", "");
        w.env("TEHAS_CYCLE_STOP_CMD", "fake-stop");
        let head = "a".repeat(40);
        let of = ["--refresh-pr", "90", "--refresh-head", &head];
        w.t_approve(9, "alice", "refresh", now - 600, &of);
        w.t_started(9, None, &[]);
        w.hold(9);
        let world = bot_pr(world, 90, state, "2026-10-01T00:00:00Z");
        world.set_now(At::new(now));
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        let stopped = r.out.contains("stop #9: its issue is closed");
        assert_eq!(stopped, issue_closed, "{name}: {}", r.out);
        assert_eq!(r.out.contains("stop #9"), stopped, "{name}: {}", r.out);
        assert_eq!(!w.calls("fake-stop").is_empty(), stopped, "{name}");
    }
}

/// A running cycle is stopped when the pull request of its branch,
/// `lean/issue-<n>` or the older `feature/issue-<n>-<slug>`, is merged or
/// closed, and not for that of another issue whose body closes this one too.
#[test]
fn a_lean_cycle_is_stopped_for_the_ended_pull_request_of_its_own_branch() {
    let at = "2099-01-01T00:00:00Z";
    let merged = || ChangeState::Merged {
        at: At::new(epoch(at)),
        by: None,
        commit: None,
    };
    let closed = || ChangeState::Closed {
        at: At::new(epoch(at)),
    };
    for (name, head, state, says) in [
        ("lean-merged", "lean/issue-9", merged(), "is merged"),
        (
            "lean-closed",
            "lean/issue-9",
            closed(),
            "was closed without a merge",
        ),
        ("older-name", "feature/issue-9-x", merged(), "is merged"),
        ("lean-other", "lean/issue-8", merged(), ""),
        ("lean-longer", "lean/issue-91", merged(), ""),
    ] {
        let world = site_with(true);
        let (w, served, _) = host(name, &world);
        running_9(&w);
        bot_pr_from(world, head, 90, state, at);
        let r = w.poll();
        drop(served);
        if says.is_empty() {
            lacks(&r.out, "stop #9");
            assert_eq!(w.calls("fake-stop"), "", "{name}: {}", r.out);
        } else {
            has(&r.out, "stop #9: its pull request");
            has(&r.out, says);
            assert_ne!(w.calls("fake-stop"), "", "{name}: {}", r.out);
        }
    }
}

/// A poll writes no mark on an issue whose cycle still holds its lock. The
/// poll stops the cycle for its merged pull request and, with `tehas:ready`
/// on the issue again, starts it anew in the same poll. A cycle that outlives
/// the stop still writes its own marks: the two look in the journal for each
/// other's open rows in one step and record their own in the next, so only
/// the lock keeps them apart.
#[test]
fn an_issue_whose_cycle_outlives_its_stop_is_not_marked_by_the_same_poll() {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = site.clone().ticket(9, |t| {
        t.title("Nine")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    });
    let (w, served, _) = host("finish-outlives", &world);
    // The stop answers and the lock stays held to the end of the poll.
    running_9(&w);
    bot_pr(
        world.clone(),
        90,
        ChangeState::Merged {
            at: At::new(epoch("2099-01-01T00:00:00Z")),
            by: None,
            commit: None,
        },
        "2099-01-01T00:00:00Z",
    );
    let r = w.poll();
    drop(served);
    has(&r.out, "stop #9: its pull request");
    has(
        &r.out,
        "WARN: the cycle for #9 still holds its lock after its stop",
    );
    let running: Vec<_> = world
        .wrote()
        .into_iter()
        .filter(|x| {
            matches!(&x.what, tehas_ports::Write::Mark { mark, .. }
                if *mark == Mark::State(State::Running))
        })
        .collect();
    assert!(
        running.is_empty(),
        "the poll marked #9 while its cycle held the lock: {running:?}\n{}",
        r.out
    );
}

#[test]
fn with_no_cycle_running_the_bot_s_pull_requests_are_not_asked_for() {
    let world = tehas_ports::fake::World::new();
    let (w, served, asked) = host("finish-noprs", &world);
    w.poll();
    // Only the queue read went out: with no cycle on record to stop, the
    // bot's own list was never asked for.
    assert_eq!(asked.calls(Op::CodeHost(CodeHostOp::Changes)), QUEUE_READS);
    drop(served);
}

// --- A cycle a provider outage parked ---------------------------------------

const MESH: &str = r#"{"data":[{"id":"test-model"}]}"#;

/// A verb of the store under the issue's lock.
fn store_locked(w: &World, n: u64, args: &[&str]) {
    fs::create_dir_all(w.cycles_dir()).unwrap();
    let out = Command::new("flock")
        .args(["-w", "5"])
        .arg(w.cycles_dir().join(format!("{n}.lock")))
        .arg(w.home.join("libexec/store"))
        .args(args)
        .env("TEHAS_HOME", &w.home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "store {args:?}: {out:?}");
}

/// Issue 7 was parked on `reason` after a cycle `by` started at 02:00 ("-"
/// for by hand), its question unticked, and the endpoint answers again.
/// The issue answers as the open issue it is, stopped on the site with its
/// question 4001 asked.
fn outage_parked(by: &str, reason: &str) -> (World, Served, tehas_ports::fake::World) {
    outage_parked_on(common::WORDS, by, reason)
}

/// [`outage_parked`] on an issue whose text is `text`, as it was approved.
fn outage_parked_on(
    text: &str,
    by: &str,
    reason: &str,
) -> (World, Served, tehas_ports::fake::World) {
    let site = tehas_ports::fake::World::new();
    let ready = common::ready_mark(&site);
    common::ready_known(&site);
    let s = epoch("2026-01-01T02:00:00Z");
    let mut given = common::credited_mark(&site, ready, "alice", s - 60, common::READY_PIN);
    given.event_id = Some(tehas_ports::EventId::new("LE_1"));
    let mut taken = common::taken_event();
    taken.at = Some(At::new(s));
    let world = site.ticket(7, |t| {
        t.title("Seven")
            .text(text)
            .seeded(given)
            .seeded(taken)
            .mark(Mark::State(State::NeedsPerson))
            .mark(Mark::State(State::Question))
            .note(4001, "tehas-bot", At::new(s + 60), &park_body(&[" ", " "]))
    });
    let (w, served) = served_world(&world, "finish-outage", 1);
    // The bot is known by its login alone, so the park question of the
    // bot's own note counts as asked.
    bot_by_login(&w);
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    common::pin_ready(&w);
    w.mesh_curl();
    w.mesh(Some(MESH));
    if by == "-" {
        w.t_started(7, Some(s), &["--by-hand"]);
    } else {
        let sum = tehas_core::sum::sha256_hex(text.as_bytes());
        w.t_approve(7, by, "approved", s - 60, &["--body-sha", &sum]);
        w.t_started(7, Some(s), &[]);
    }
    store_locked(
        &w,
        7,
        &[
            "cycle-end",
            "7",
            "--attempt",
            "1",
            "--status",
            "handoff",
            "--cap",
            "step-failed:adversarial",
            "--provider",
            "--parked",
        ],
    );
    w.t_park(7, reason, "4001", &[]);
    (w, served, world)
}

/// A retry that waits for its container is not spent, and holds no other issue back.
#[test]
fn a_retry_after_an_outage_that_waits_for_a_container_gives_its_place_to_the_next() {
    for folder in ["widget-7", "/other/work/widget-7"] {
        let (w, _served, world) = outage_parked("alice", "provider-outage");
        let (ready, asked) = common::ready_credit(&world);
        world.ticket(8, |t| {
            t.title("Eight")
                .text(common::WORDS)
                .mark(ready)
                .seeded(asked)
        });
        common::docker_with(&w, &[("tehas-work-7", folder)]);
        fs::write(w.t().join("stays"), "").unwrap();
        let r = w.poll();
        assert_eq!(w.started(), "8 ", "{}", r.out);
        assert_eq!(park_is(&w, ".retries"), "0");
        fs::write(w.t().join("left"), "").unwrap();
        w.clear_calls();
        let r = w.poll();
        assert_eq!(w.started(), "7 ", "{}", r.out);
    }
}

/// So with one that the gate holds: it is spent when it starts, once.
#[test]
fn a_retry_after_an_outage_that_the_gate_holds_gives_its_place_to_the_next() {
    let (w, _served, world) = outage_parked("alice", "provider-outage");
    let world = eight_ready(&world);
    gate_unasked(&w, &world);
    lifted(&w, 8);
    let r = w.poll();
    assert_eq!(w.started(), "8 ", "{}", r.out);
    assert_eq!(park_is(&w, ".retries"), "0");
    lifted(&w, 7);
    for starts in ["7 ", ""] {
        w.clear_calls();
        let r = w.poll();
        assert_eq!(w.started(), starts, "{}", r.out);
    }
}

/// An approval given before 2.4 names no driver, and the retry after an
/// outage needs the block a new start does.
#[test]
fn a_retry_after_an_outage_on_an_approval_that_names_no_driver_needs_the_block() {
    for (text, starts) in [
        ("Make it fast, with no block.", false),
        (common::WORDS, true),
    ] {
        let (w, _served, world) = outage_parked_on(text, "alice", "provider-outage");
        let r = w.poll();
        let want = if starts { "7 " } else { "" };
        assert_eq!((r.rc, w.started().as_str()), (0, want), "{}", r.out);
        if starts {
            assert_eq!(w.approval(".driver", 7), "lean");
            continue;
        }
        assert_eq!(park_is(&w, ".retries"), "1", "{}", r.out);
        let why = "its text holds no `pi-spec v1` block for the lean driver to read";
        has(
            &r.out,
            &format!("skip #7: its retry after a provider outage is not started: {why}"),
        );
        let said = said_of(&world, 7);
        assert_eq!(said.len(), 1, "{said:?}");
        has(
            &said[0],
            &format!("Tehas did not start this issue again after the provider outage: {why}"),
        );
        has(&said[0], &format!("applies `{READY_MARK}` again."));
    }
}

fn park_is(w: &World, filter: &str) -> String {
    jq(filter, &w.park_of().to_string())
}

#[test]
fn an_outage_park_of_a_cycle_started_by_hand_asks_for_no_retry_nothing_starts_nothing_is_said() {
    let (w, served, world) = outage_parked("-", "provider-outage");
    let r = w.poll();
    drop(served);
    assert_eq!(w.calls("fake-start"), "");
    // Nothing was said or changed on the site: no note of the ports, no
    // edit, and the rules touched no mark.
    assert!(said_of(&world, 7).is_empty(), "{:?}", said_of(&world, 7));
    assert!(
        patched_of(&world, 7).is_empty(),
        "the issue text was edited"
    );
    assert_eq!(w.marks(None), 0);
    lacks(&r.out, "provider outage");
    assert_eq!(park_is(&w, "[.automatic, .retries]"), "[false,0]");
}
