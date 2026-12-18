//! No new cycle while the check TEHAS_BRANCH_CHECK names failed on the head
//! commit of the branch: what the poll decides and writes when the site
//! answers red, answers nothing certain, or cannot be read. The decisions
//! are fixtures in tests/fixtures/red.json; the answers of the site are the
//! ports' fake, served as the operator's site.

mod common;

use common::{
    bot_by_login, credited_mark, has, pin_ready, pins_saved, plan_body, plan_mark, re_serve,
    ready_mark, served_world, slot_lines, PLAN_PIN, READY_PIN,
};
use serde_json::json;
use std::sync::Arc;
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
use tehas_ports::{At, Check, CheckStatus, Conclusion, Mark, State};

/// A run that ended with this conclusion.
fn done(c: Conclusion) -> CheckStatus {
    CheckStatus::Done(c)
}

/// The site with its branch `main` at one head commit carrying these runs
/// of the check, each of the App `actions` in its own suite (workflow):
/// (suite, name, status).
fn with_head(
    world: tehas_ports::fake::World,
    runs: &[(&str, &str, CheckStatus)],
) -> tehas_ports::fake::World {
    let head = world.push("main", "first", "alice");
    runs.iter().fold(world, |w, (suite, name, status)| {
        w.check_in(
            "actions",
            suite,
            &head,
            Check::new(name.to_string(), *status),
        )
    })
}

/// The twelve first characters of the site's head commit, as the poll
/// names the head in its lines.
fn short(world: &tehas_ports::fake::World) -> String {
    world.head("main").unwrap().as_str()[..12].to_string()
}

/// The issues `issues` of `world` ready by alice, with the event the credit
/// judge credits her for.
fn ready_by(world: tehas_ports::fake::World, issues: &[u64]) -> tehas_ports::fake::World {
    let ready = ready_mark(&world);
    issues.iter().enumerate().fold(world, |w, (k, n)| {
        let asked = credited_mark(
            &w,
            ready.clone(),
            "alice",
            tehas_core::time::now() - 60 - k as i64,
            READY_PIN,
        );
        w.ticket(*n, |t| {
            t.title(&format!("Issue {n}"))
                .text("Words.")
                .mark(ready.clone())
                .seeded(asked)
        })
    })
}

/// The settings of the red laws: two slots and a branch check named verify.
fn red_instance(w: &common::World, world: &tehas_ports::fake::World) {
    let mut lines = slot_lines(world, w);
    lines.insert(0, "TEHAS_BRANCH_CHECK=verify".to_string());
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(2, &words);
}

/// The hold of an unknown conclusion, as the poll says it.
fn unknown_hold(world: &tehas_ports::fake::World) -> String {
    format!(
        "holding: the check \"verify\" on main at {} finished without saying it passed: cycles start",
        short(world)
    )
}

fn now() -> i64 {
    tehas_core::time::now()
}

/// The host of `world` served with the metered site kept: a `Faulty`
/// stands in front of the fake, so a case can ask it how often a read was
/// made and answer `faults` for the ops it names. `more` are the settings
/// beyond the two the served host always needs.
fn served_with(
    world: &tehas_ports::fake::World,
    name: &str,
    slots: u32,
    faults: Vec<(Op, Fault)>,
    more: &[&str],
) -> (
    common::World,
    tehas_adapter_api::serve::Served,
    Arc<Faulty<FakeSite>>,
) {
    let mut faulty = Faulty::new(FakeSite::new(world));
    for (op, fault) in faults {
        faulty = faulty.on(op, fault);
    }
    let faulty = Arc::new(faulty);
    let site = Arc::new(common::CleanIds::new(
        faulty.clone() as Arc<dyn tehas_ports::Site>
    ));
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let w = common::World::new(name);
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
    let owned = [
        format!("TEHAS_REPO={repo}"),
        format!("TEHAS_WORK_REPO={}", w.checkout().display()),
    ];
    let mut words: Vec<&str> = owned.iter().map(String::as_str).collect();
    words.extend_from_slice(more);
    w.slots(slots, &words);
    (w, served, faulty)
}

/// `served_with` with one code host read failing: the site answers `fault`
/// for every `op`, as a call that fails, hangs or answers nonsense.
fn served_faults(
    world: &tehas_ports::fake::World,
    name: &str,
    slots: u32,
    op: CodeHostOp,
    fault: Fault,
    more: &[&str],
) -> (common::World, tehas_adapter_api::serve::Served) {
    let (w, served, _) = served_with(world, name, slots, vec![(Op::CodeHost(op), fault)], more);
    (w, served)
}

#[test]
fn red_a_failed_check_on_the_head_starts_nothing_and_says_so() {
    let world = with_head(
        ready_by(tehas_ports::fake::World::new(), &[7, 8]),
        &[("ci", "verify", done(Conclusion::Failed))],
    );
    let (w, served) = served_world(&world, "red-failed", 2);
    pin_ready(&w);
    red_instance(&w, &world);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-start"), "");
    let d = w.dispatch_state();
    assert_eq!(d["why"], "red");
    let hold = format!("holding: main is red at {}", short(&world));
    assert_eq!(d["hold"], hold);
    has(&r.out, &hold);
    // The hold stops the start: no running mark goes on anywhere.
    assert!(
        !w.on(7, Mark::State(State::Running)),
        "{:?}",
        w.writes_of(7)
    );
    assert_eq!(w.marks(None), 0, "a mark changed",);
    common::no_pinned_tool_ran(&w);
}

/// Two workflows' jobs of one name on the head: the failed one is not hidden
/// behind the newer pass of the other, and the poll holds (Decided 129).
#[test]
fn red_two_workflows_jobs_of_one_name_are_both_read_and_the_failed_one_holds() {
    let world = with_head(
        ready_by(tehas_ports::fake::World::new(), &[7, 8]),
        &[
            ("nightly", "verify", done(Conclusion::Passed)),
            ("ci", "verify", done(Conclusion::Failed)),
        ],
    );
    let (w, served) = served_world(&world, "red-two-workflows", 2);
    pin_ready(&w);
    red_instance(&w, &world);
    let r = w.poll();
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.calls("fake-start"), "");
    assert_eq!(w.dispatch_state()["why"], "red");
    common::no_pinned_tool_ran(&w);
}

#[test]
fn red_said_on_every_poll_while_a_runs_conclusion_says_nothing_at_the_cost_of_one_read() {
    let world = with_head(
        ready_by(tehas_ports::fake::World::new(), &[7, 8]),
        &[("ci", "verify", done(Conclusion::Cancelled))],
    );
    let (w, served, site) = served_with(
        &world,
        "red-unknown-cost",
        2,
        vec![],
        &["TEHAS_BRANCH_CHECK=verify"],
    );
    pin_ready(&w);
    w.poll();
    w.clear_calls();
    let before = site.calls(Op::CodeHost(CodeHostOp::Checks));
    let r = w.poll();
    drop(served);
    has(&r.out, &unknown_hold(&world));
    assert_eq!(w.dispatch_state()["why"], "unknown-gate");
    // A poll held by an unknown conclusion is an idle poll: nothing starts,
    // and the check is asked once. More than one read is the signal to keep
    // the answer by head commit.
    assert_eq!(w.started(), "");
    assert_eq!(
        site.calls(Op::CodeHost(CodeHostOp::Checks)) - before,
        1,
        "the idle poll asked the check more than once"
    );
    let cost = w.store_at(now(), &["poll-show"]);
    let v: serde_json::Value = serde_json::from_str(&cost.out).unwrap();
    assert_eq!(v["last"]["starts"], json!(0), "{}", cost.out);
    common::no_pinned_tool_ran(&w);
}

#[test]
fn red_a_call_that_fails_hangs_or_answers_nonsense_starts_cycles_and_says_why() {
    // A failed run that names no id (the badsha of the gh stub) folds in the
    // code host adapter alone: its recorded tests pin it, not the poll.
    for (kind, fault) in [
        ("fails", Fault::Unreachable),
        ("hangs", Fault::Timeout),
        ("nonsense", Fault::Malformed),
    ] {
        let world = with_head(
            ready_by(tehas_ports::fake::World::new(), &[7]),
            &[("ci", "verify", done(Conclusion::Failed))],
        );
        let (w, served) = served_faults(
            &world,
            "red-unreadable",
            2,
            CodeHostOp::Checks,
            fault,
            &["TEHAS_BRANCH_CHECK=verify"],
        );
        pin_ready(&w);
        w.env("TEHAS_CHECK_WAIT", "1");
        let r = w.poll();
        drop(served);
        assert_eq!(r.rc, 0, "{kind}: {}", r.out);
        assert_eq!(w.started(), "7 ", "{kind}");
        assert!(
            r.out
                .contains("the check verify on main could not be read: cycles start"),
            "{kind}: the log does not say why: {}",
            r.out
        );
        // A read that failed but was not refused keeps its own line alone.
        common::lacks(&r.out, "the code host refused");
        common::no_pinned_tool_ran(&w);
    }
}

/// The code host refusing the read, of the branch's head as of the checks
/// on it: the check is unreadable, never the pass the runs would read as,
/// and the poll says once, of the branch, that the factory's account may
/// lack a permission and where the setup page says which.
#[test]
fn red_a_refused_read_is_unreadable_and_says_the_permission_once() {
    let line = "the code host refused to say the checks of main; the factory's account may lack a permission (host/docs/adapter-app.md#the-permission-to-read-the-checks)";
    for (refused, op) in [
        ("head-refused", CodeHostOp::Branch),
        ("checks-refused", CodeHostOp::Checks),
    ] {
        // The runs would read as a pass; the refusal is never that pass.
        let world = with_head(
            ready_by(tehas_ports::fake::World::new(), &[7, 8]),
            &[("ci", "verify", done(Conclusion::Passed))],
        );
        let (w, served) = served_faults(
            &world,
            "red-refused",
            2,
            op,
            Fault::Forbidden,
            &["TEHAS_BRANCH_CHECK=verify"],
        );
        pin_ready(&w);
        let r = w.poll();
        assert_eq!(r.rc, 0, "{refused}: {}", r.out);
        assert_eq!(r.out.matches(line).count(), 1, "{refused}: {}", r.out);
        has(
            &r.out,
            "the check verify on main could not be read: cycles start",
        );
        assert_ne!(w.dispatch_state()["why"], "red");
        // The next poll says it again, once: once for each poll and branch.
        let again = w.poll();
        assert_eq!(
            again.out.matches(line).count(),
            1,
            "{refused}: {}",
            again.out
        );
        drop(served);
        common::no_pinned_tool_ran(&w);
    }
}

#[test]
fn red_no_check_named_github_is_not_asked() {
    let world = with_head(
        ready_by(tehas_ports::fake::World::new(), &[7]),
        &[("ci", "verify", done(Conclusion::Failed))],
    );
    let (w, served, site) = served_with(&world, "red-unnamed", 2, vec![], &[]);
    pin_ready(&w);
    w.poll();
    drop(served);
    assert_eq!(w.started(), "7 ");
    // With no check named the poll never asks the site for its checks: the
    // site's own count of the read is the count the gh log once gave.
    assert_eq!(site.calls(Op::CodeHost(CodeHostOp::Checks)), 0);
    common::no_pinned_tool_ran(&w);
}

#[test]
fn red_a_planning_session_still_starts_and_an_answer_still_runs_a_turn() {
    // The site's issue 7, planned by alice.
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let site = site.ticket(7, |t| {
        t.title("Faster search")
            .text("Make it fast.")
            .mark(plan)
            .seeded(asked)
    });
    let world = with_head(site, &[("ci", "verify", done(Conclusion::Failed))]);
    let (w, served) = served_world(&world, "red-planning", 2);
    bot_by_login(&w);
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    red_instance(&w, &world);
    w.poll();
    has(
        &w.plan_calls(),
        &format!("7 --out {}.out", w.record().display()),
    );
    // The session open and its question asked, its second option chosen by
    // a reply of alice after the question: the turn runs while the branch
    // is still red. The record of the round above goes; the session is
    // seeded again, and the site of the round is served afresh.
    let _ = w.store(&["plan-end", "7", "--close"]);
    w.t_plan(
        7,
        json!({"session": "abc-123", "turns": 1, "options": ["Adopt all", "Change some"],
            "pending": false, "failed": false, "comment": 4001}),
    );
    let site2 = tehas_ports::fake::World::new();
    let world2 = with_head(
        site2.ticket(7, |t| {
            t.title("Faster search")
                .text("Make it fast.")
                .mark(Mark::State(State::Question))
                .note(
                    4001,
                    "tehas-bot",
                    At::new(tehas_core::time::now() - 120),
                    &plan_body(" ", " ", " ", 1, ""),
                )
                .note(4002, "alice", At::new(tehas_core::time::now() - 60), "2")
        }),
        &[("ci", "verify", done(Conclusion::Failed))],
    );
    let served2 = re_serve(&w, &world2);
    w.clear_calls();
    let r = w.poll();
    drop(served2);
    drop(served);
    assert_eq!(r.rc, 0, "{}", r.out);
    let slug = world2
        .project()
        .as_str()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    let keep = w.home.join(format!("work/{slug}-plan-7.keep"));
    has(
        &w.plan_calls(),
        &format!("--session abc-123 --answer {}/answer.md", keep.display()),
    );
    common::no_pinned_tool_ran(&w);
}
