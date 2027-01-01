//! The limit tehas limit writes, as the turns it lets run are started. The
//! rules are in tests/fixtures/limit.json; the answers of the site are the
//! ports' fake, served as the operator's site.

use crate::common;

use common::{credited_mark, park_body, pins_saved, plan_body, plan_mark, served_world, PLAN_PIN};
use serde_json::json;
use tehas_core::home::{Home, State};
use tehas_ports::{Mark, State as PState};

#[test]
fn limit_planning_off_holds_a_new_planning_session_not_an_answer() {
    // The first served round is the issue that asked for planning with no
    // session yet: the original built that state with to_plan.
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    });
    let (w, served) = served_world(&world, "limit", 1);
    // The bot known by its login: the fake's account ids are text, no user
    // id, so the record of ids must hold no pair of the bot's.
    common::bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    w.limit(3, false, "", "");
    let r = w.poll();
    // Planning is off: no new session runs, and no mark of planning goes on.
    assert_eq!(w.plan_calls(), "", "{}", r.out);
    assert!(
        !w.on(7, Mark::State(PState::Planning)),
        "{:?}",
        w.writes_of(7)
    );
    drop(served);
    // The second served round is the open session whose question an allowed
    // account answered: the original built that state with planning and a
    // reply comment. The answer runs with planning off, as it is not a new
    // session.
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .mark(Mark::State(PState::Question))
            .note(
                4001,
                "tehas-bot",
                tehas_ports::At::new(tehas_core::time::now() - 60),
                &plan_body(" ", " ", " ", 1, ""),
            )
            // The reply of an allowed account that chose the second option,
            // numbered after the question it answers.
            .note(
                4002,
                "alice",
                tehas_ports::At::new(tehas_core::time::now() - 30),
                "2",
            )
            .seeded(asked)
    });
    let served = common::re_serve(&w, &world);
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
            "pending": false, "failed": false, "comment": 4001}),
    );
    w.clear_calls();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    // The keep directory of the turn carries the site's own project name.
    let slug = world
        .project()
        .as_str()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    let keep = w.home.join(format!("work/{slug}-plan-7.keep"));
    common::has(
        &w.plan_calls(),
        &format!("--session abc-123 --answer {}/answer.md", keep.display()),
    );
}

#[test]
fn limit_cycles_0_holds_a_retry_tick_planning_on_lets_a_session_start() {
    let site = tehas_ports::fake::World::new();
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(Mark::State(PState::Question))
            .mark(Mark::State(PState::NeedsPerson))
            .note(
                4001,
                "tehas-bot",
                tehas_ports::At::new(tehas_core::time::now() - 60),
                &park_body(&[" ", " "]),
            )
            // The reply that chose the clean retry, numbered after it.
            .note(
                4002,
                "alice",
                tehas_ports::At::new(tehas_core::time::now() - 30),
                "retry",
            )
    });
    let (w, served) = served_world(&world, "limit", 1);
    common::bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
    w.limit(0, true, "", "");
    let r = w.poll();
    // The retry is no cycle start.
    assert_eq!(w.started(), "", "{}", r.out);
    drop(served);
    // The turn of planning comes on with alice's credit for it: the next
    // served round sees the mark and starts the session.
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .mark(Mark::State(PState::Question))
            .mark(Mark::State(PState::NeedsPerson))
            .note(
                4001,
                "tehas-bot",
                tehas_ports::At::new(tehas_core::time::now() - 60),
                &park_body(&[" ", " "]),
            )
            .comment("alice", "retry")
            .seeded(asked)
    });
    let served = common::re_serve(&w, &world);
    w.clear_calls();
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    common::has(
        &w.plan_calls(),
        &format!("7 --out {}.out", w.record().display()),
    );
    common::lacks(&w.started(), "7");
}

#[test]
fn limit_expired_unreadable_or_of_another_version_nothing_starts_and_the_hold_says_why() {
    let expired = "holding: the limit expired at 2020-01-01T00:00:00Z: nothing starts";
    let unreadable = "holding: the limit cannot be read: nothing starts until it is set again or cleared (tehas limit)";
    for (kind, file, hold) in [
        ("expired", "", expired),
        ("unreadable", "not a limit\n", unreadable),
        (
            "version",
            "{\"v\":2,\"cycles\":3,\"plan\":true,\"until\":null}\n",
            unreadable,
        ),
    ] {
        let world = tehas_ports::fake::World::new().ticket(7, |t| {
            t.title("Seven")
                .text(common::WORDS)
                .mark(tehas_ports::Mark::Act(tehas_ports::Act::Approve))
        });
        let (w, served) = served_world(&world, "limit", 2);
        if file.is_empty() {
            w.limit(3, true, "2020-01-01T00:00:00Z", "");
        } else {
            w.home_file(Home::new(&w.home).state(State::Limit), file);
        }
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{kind}: {}", r.out);
        assert_eq!(w.started(), "", "{kind}: a cycle started");
        let d = w.dispatch_state();
        assert_eq!(d["why"], json!("limit"), "{kind}");
        common::has(d["hold"].as_str().unwrap_or_default(), hold);
        // Anyone is served this file, so it names no folder of the host.
        common::lacks(&d.to_string(), &w.home.display().to_string());
    }
}

#[test]
fn limit_with_or_without_its_set_holds_the_same() {
    for (kind, file) in [
        (
            "1.4",
            "{\"v\":1,\"cycles\":0,\"plan\":true,\"until\":null,\"reason\":\"r\"}\n",
        ),
        (
            "set",
            "{\"v\":1,\"cycles\":0,\"plan\":true,\"until\":null,\"reason\":\"r\",\"set\":\"2026-10-17T14:00:20Z\"}\n",
        ),
    ] {
        let world = tehas_ports::fake::World::new().ticket(7, |t| {
            t.title("Seven").text(common::WORDS).mark(tehas_ports::Mark::Act(tehas_ports::Act::Approve))
        });
        let (w, served) = served_world(&world, "limit", 2);
        std::fs::create_dir_all(w.limit_file().parent().unwrap()).unwrap();
        std::fs::write(w.limit_file(), file).unwrap();
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{kind}: {}", r.out);
        assert_eq!(w.started(), "", "{kind}: a cycle started");
        let d = w.dispatch_state();
        assert_eq!(d["why"], json!("limit"), "{kind}");
        assert_eq!(
            d["hold"],
            json!("holding: the limit allows 0 cycles at once and 0 are running: r"),
            "{kind}"
        );
    }
}

/// A poll with no room still says a factory with no label pins has none:
/// the line is the poll's own, said before the rules weigh the room.
#[test]
fn a_poll_with_no_room_says_there_are_no_label_pins() {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Seven")
            .text(common::WORDS)
            .mark(tehas_ports::Mark::Act(tehas_ports::Act::Approve))
    });
    let (w, served) = served_world(&world, "limit-no-pins", 2);
    let _ = std::fs::remove_file(Home::new(&w.home).state(State::LabelPins));
    w.limit(0, true, "", "r");
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "", "a cycle started");
    assert_eq!(w.dispatch_state()["why"], json!("limit"), "{}", r.out);
    assert_eq!(
        r.out
            .matches("WARN: no label pins in state/labels: run tehas labels")
            .count(),
        1,
        "{}",
        r.out
    );
}

/// Health runs once the poll has published its own report, so the slice
/// line `tehas status` prints is this poll's: the first poll after a clear
/// says no drain (tehas-app/tehas-factory#5735).
#[test]
fn health_reads_the_report_of_its_own_poll() {
    let world = tehas_ports::fake::World::new();
    let (w, served) = served_world(&world, "limit-health", 1);
    w.limit(0, false, "", "draining");
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    common::has(
        w.dispatch_state()["hold"].as_str().unwrap_or_default(),
        "draining",
    );
    std::fs::remove_file(w.limit_file()).unwrap();
    let saw = w.t().join("calls/health-saw");
    let health = w.t().join("health-saw");
    tehas_core::testing::write_exe(
        &health,
        format!(
            "#!/bin/sh\ncp '{}' '{}'\n",
            w.dispatch_json().display(),
            saw.display()
        ),
    )
    .unwrap();
    w.env_always("TEHAS_HEALTH_CMD", &health.to_string_lossy());
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    let seen = std::fs::read_to_string(&saw).unwrap_or_default();
    assert_eq!(
        seen,
        std::fs::read_to_string(w.dispatch_json()).unwrap(),
        "health read the report of the poll before: {}",
        r.out
    );
    common::lacks(&seen, "draining");
}
