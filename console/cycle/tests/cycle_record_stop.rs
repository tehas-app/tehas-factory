//! A cycle stopped at a limit or by a person: the time limit, the stall, the
//! signal, the caps it parks under, and the notes it reads. The cycles run on
//! the ports' fake provider served, with no gh on the PATH.

mod common;

use common::{has, lacks, World};
use serde_json::{json, Value};
use std::fs;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, Mark, State};

/// Whether a note of the cycle's state is gone.
fn gone(w: &World, name: &str) -> bool {
    !w.state().join(name).exists()
}

fn now() -> i64 {
    tehas_core::time::now()
}

/// The cycles run with the served fake answering their calls, the recorder
/// of a denial standing where the gh on the PATH would be.
fn serve(w: &mut World, world: &FakeWorld) -> Served {
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(site).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    served
}

/// #7 as the site holds it: running, its branch carrying no change of the bot.
fn plain_world() -> FakeWorld {
    FakeWorld::new()
        .named("acme/widget")
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
}

/// These fields of the first row of #7's history, as JSON text.
fn hist(w: &World, keys: &[&str]) -> String {
    let h = w.history0();
    json!(keys.iter().map(|k| &h[*k]).collect::<Vec<_>>()).to_string()
}

fn sc(w: &World) -> String {
    hist(w, &["status", "step", "cap"])
}

/// A log of the run with nothing stable in it, then `rest`.
fn logged(rest: &str) -> String {
    format!(r#"echo "{{}}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; {rest}"#)
}

fn lines(v: &[impl std::fmt::Display]) -> String {
    v.iter().map(|l| format!("{l}\n")).collect()
}

/// What the report wrote to the site, all of it, one write per line.
fn dump(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .map(|x| format!("{:?}", x.what))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_runner_tehas_stopped_past_its_time_limit_is_reported_as_a_timeout_and_parked() {
    let mut w = World::new("rs-past");
    w.ended("interrupted", "develop", "", "");
    w.work(r#"echo 21600 >"$T_CYCLES/7.timed"; exit 2"#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(&said, "status `timeout`, last step `develop`");
    has(
        &said,
        "It ran past its time limit of 360 min at step `develop`",
    );
    has(&said, "State(NeedsPerson)");
    assert!(gone(&w, "7.timed"));
}

#[test]
fn a_name_that_is_not_one_a_comment_can_carry_is_cut_and_the_stop_is_still_said() {
    let mut w = World::new("rs-marker-noname");
    w.ended("interrupted", "develop", "", "");
    // A marker of one word: the cycle says the stop without a name rather
    // than saying none.
    w.fx("marker-line", &format!("{}\n", now()));
    w.work(r#"cat "$T/fx/marker-line" >"$T_CYCLES/7.stopped"; echo {} >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; exit 2"#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(
        &said,
        "A person stopped it with `tehas stop` (name not recorded, at ",
    );
    assert!(gone(&w, "7.stopped"));
}

#[test]
fn a_cycle_tehas_stopped_at_its_time_limit_with_no_cap_from_the_runner_is_on_record_as_wall_clock()
{
    let mut w = World::new("rs-wall");
    w.ended("running", "develop", "-", "");
    w.fx("progress.json", "{}\n");
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host", "body": "<!-- pi-rukas:handoff issue=7 cap=none -->\n## Cap hit"})
    });
    w.work(&logged(
        r#"echo 21600 tehas develop >"$T_CYCLES/7.timed"; exit 2"#,
    ));
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(w.park()["reason"], "wall-clock");
    has(&said, "cap `wall-clock`");
    has(&said, "pi-rukas:handoff issue=7 cap=wall-clock -->");
    assert_eq!(
        sc(&w),
        json!(["timeout", "develop", "wall-clock"]).to_string()
    );
}

#[test]
fn a_cycle_pi_rukas_ended_at_a_childs_run_bound_is_on_record_with_the_childs_cap() {
    let mut w = World::new("rs-child");
    w.ended(
        "aborted",
        "develop",
        "feature/issue-7-x",
        "child-timeout:develop",
    );
    w.work(&logged("exit 20"));
    w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["status", "step", "rc", "cap"]),
        json!(["aborted", "develop", 20, "child-timeout:develop"]).to_string()
    );
}

#[test]
fn a_cycle_a_signal_stopped_inside_a_gate_is_on_record_with_the_cap_signal_and_its_gate_closed() {
    let mut w = World::new("rs-signal");
    w.ended("interrupted", "develop", "", "");
    w.fx("progress.json", "{}\n");
    // The stream and the note as tehas work leaves them for a TERM in the gate
    // of step develop: the gate's start, the line that closes it, and the signal.
    let stream = [
        json!({"v": 1, "kind": "verify-started", "issue": 7, "event": {"kind": "verify-started", "step": "develop", "command": "make test"}}),
        json!({"v": 1, "kind": "verify-aborted", "issue": 7, "by": "tehas", "event": {"kind": "verify-aborted", "step": "develop", "command": "make test", "status": "aborted", "signal": "TERM"}}),
    ];
    w.fx("stream", &lines(&stream));
    w.work(r#"cp "$T/fx/stream" "$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; echo TERM develop >"$T_CYCLES/7.signal"; exit 21"#);
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(
        sc(&w),
        json!(["interrupted", "develop", "signal"]).to_string()
    );
    has(&said, "tehas stopped the cycle: the cap `signal`.");
    // The note is read once and gone.
    assert!(gone(&w, "7.signal"));
}

#[test]
fn a_container_killed_after_its_pull_request_opened_is_on_record_as_container_killed_with_its_memory_kills_and_its_pull_request(
) {
    // A driver that names its branch in an event after commit-pr, not as a
    // step, and a container killed out of memory in lens-fix, with no result.
    let step = |s: &str| json!({"v": 1, "kind": "step-started", "issue": 7, "event": {"kind": "step-started", "step": s}});
    let mut stream: Vec<Value> = ["explore", "develop", "commit-pr", "lens-review"]
        .into_iter()
        .map(step)
        .collect();
    stream.push(json!({"v": 1, "kind": "lens-residuals-posted", "issue": 7, "unstable": true,
        "event": {"kind": "lens-residuals-posted", "prNumber": 347, "branch": "feature/issue-7-checks"}}));
    stream.push(step("lens-fix"));
    let mut w = World::new("rs-killed");
    w.fx("stream", &lines(&stream));
    w.work(
        r#"s=$T_CYCLES
: >"$s/7.result.json"
echo killed >"$s/7.status"
echo 137 >"$s/7.runner_exit"
echo 4 >"$s/7.oom"
cp "$T/fx/stream" "$TEHAS_HOME/logs/work-7-261011-120000.jsonl"
cp "$T/fx/stream" "$TEHAS_HOME/logs/dispatch-work-7.log"
exit 137"#,
    );
    // Two changes of the bot name the issue: the one of the branch the event
    // named is this cycle's, so it is that branch the site was asked for.
    let world = plain_world()
        .change(346, "feature/issue-7-other", |c| c.body("Fixes #7"))
        .change(347, "feature/issue-7-checks", |c| c.body("Fixes #7"))
        .change(348, "feature/issue-7-more", |c| c.body("Fixes #7"));
    let (_, said) = w.run_on(&world);
    assert_eq!(
        hist(&w, &["status", "step", "cap", "pr"]),
        json!(["handoff", "lens-fix", "container-killed", 347]).to_string()
    );
    assert_eq!(w.row(&["cycle-show", "7"])["cycle"]["oom_kills"], 4);
    has(&said, "https://fake.test/acme/widget/c/347");
    lacks(&said, "https://fake.test/acme/widget/c/346");
    lacks(&said, "https://fake.test/acme/widget/c/348");
}

#[test]
fn a_runner_that_stopped_itself_at_the_time_limit_with_no_result_is_on_record_as_wall_clock_at_the_step_it_was_in_not_running(
) {
    let mut w = World::new("rs-runner-timed");
    w.work(&logged(
        r#"echo 21600 runner adversarial >"$T_CYCLES/7.timed"; exit 2"#,
    ));
    let (r, said) = w.run_on(&plain_world());
    has(&r.out, "status=timeout step=adversarial");
    has(
        &said,
        "It reached its time limit of 360 min at step `adversarial`, and the runner stopped there.",
    );
    lacks(&said, "did not stop on its own");
    assert_eq!(
        sc(&w),
        json!(["timeout", "adversarial", "wall-clock"]).to_string()
    );
}

#[test]
fn a_runner_that_stopped_itself_at_the_time_limit_with_a_result_that_names_no_end_is_on_record_as_wall_clock(
) {
    let mut w = World::new("rs-runner-noend");
    w.ended("running", "commit-pr", "-", "");
    w.work(&logged(
        r#"echo 21600 runner commit-pr >"$T_CYCLES/7.timed"; exit 30"#,
    ));
    w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["status", "step", "cap", "rc"]),
        json!(["timeout", "commit-pr", "wall-clock", 30]).to_string()
    );
    assert_eq!(w.park()["reason"], "wall-clock");
}

#[test]
fn the_step_in_the_time_limits_file_is_read_as_a_word() {
    let mut w = World::new("rs-timed-word");
    w.work(r#"echo "21600 runner \`rm\`;x" >"$T_CYCLES/7.timed"; exit 2"#);
    let (r, _) = w.run_on(&plain_world());
    has(&r.out, "status=timeout step=- ");
}

#[test]
fn a_stop_at_the_time_limit_names_the_step_tehas_work_saw_in_flight_when_the_result_names_none() {
    let mut w = World::new("rs-inflight");
    w.ended("running", "-", "", "");
    w.work(&logged(
        r#"echo "21600 tehas adversarial" >"$T_CYCLES/7.timed"; exit 2"#,
    ));
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(
        sc(&w),
        json!(["timeout", "adversarial", "wall-clock"]).to_string()
    );
    has(
        &said,
        "It ran past its time limit of 360 min at step `adversarial`",
    );
    assert!(gone(&w, "7.timed"));
}

#[test]
fn a_runner_stopped_mid_step_at_the_time_limit_is_on_record_with_tehass_cap_its_own_last_cap_in_the_reason(
) {
    let mut w = World::new("rs-midstep");
    w.ended("interrupted", "develop", "-", "verify-failed:develop");
    w.fx("progress.json", r#"{"reason": "fence violated"}"#);
    w.work(&logged(
        r#"echo "21600 tehas develop" >"$T_CYCLES/7.timed"; exit 2"#,
    ));
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(
        sc(&w),
        json!(["timeout", "develop", "wall-clock"]).to_string()
    );
    assert_eq!(w.park()["reason"], "wall-clock");
    has(&said, "tehas stopped the cycle: the cap `wall-clock`.");
    lacks(&said, "pi-rukas stopped on the cap");
}

/// A cycle whose runner aborted at develop, with the stop file `left` by
/// `snippet`, whose first word is no count of seconds: no stop, no step.
fn no_count_of_seconds(name: &str, snippet: &str, file: &str, not: [&str; 3]) {
    let mut w = World::new(name);
    w.ended("aborted", "develop", "", "");
    w.work(&logged(&format!("{snippet}; exit 2")));
    let (r, said) = w.run_on(&plain_world());
    assert_eq!(sc(&w), json!(["aborted", "develop", null]).to_string());
    let [status, step, stop] = not;
    lacks(&r.out, status);
    has(&said, "Tehas cycle stopped");
    lacks(&said, step);
    lacks(&said, stop);
    assert!(gone(&w, file));
}

#[test]
fn a_stop_file_of_no_count_of_seconds_is_no_stalled_status_and_no_stalled_step() {
    no_count_of_seconds(
        "rs-stall-nope",
        r#"printf "nope\nstall-step\n" >"$T_CYCLES/7.stalled""#,
        "7.stalled",
        ["status=stalled", "stall-step", "None of its logs changed"],
    );
}

#[test]
fn a_stop_file_of_no_count_of_seconds_is_no_timeout_and_no_step_of_the_time_limit() {
    no_count_of_seconds(
        "rs-timed-nope",
        r#"echo "nope tehas timed-step" >"$T_CYCLES/7.timed""#,
        "7.timed",
        ["status=timeout", "timed-step", "its time limit of"],
    );
}

#[test]
fn a_stall_names_the_step_in_flight_and_is_tehass_cap_over_a_runners_mid_step_cap() {
    let mut w = World::new("rs-stall");
    w.ended("interrupted", "-", "-", "step-failed:lens-fix");
    w.work(&logged(
        r#"printf "3600\nlens-fix\n" >"$T_CYCLES/7.stalled"; exit 2"#,
    ));
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(sc(&w), json!(["stalled", "lens-fix", "stall"]).to_string());
    has(
        &said,
        "None of its logs changed for 60 min at step `lens-fix`",
    );
}

#[test]
fn a_cap_the_runner_named_is_kept_when_tehas_also_stopped_the_cycle() {
    let mut w = World::new("rs-cap-kept");
    w.ended("handoff", "develop", "feature/x", "deadline");
    w.work(r#"echo 21600 >"$T_CYCLES/7.timed"; exit 2"#);
    let (_, said) = w.run_on(&plain_world().change(9, "feature/x", |c| c.body("Fixes #7")));
    assert_eq!(w.park()["reason"], "deadline");
    has(&said, "pi-rukas stopped on the cap `deadline`.");
}

#[test]
fn a_stall_file_beside_a_state_that_names_an_end_leaves_the_end_as_it_is() {
    let mut w = World::new("rs-stall-end");
    w.ended("aborted", "develop", "", "");
    w.work(r#"echo 3600 >"$T_CYCLES/7.stalled"; exit 1"#);
    let (r, _) = w.run_on(&plain_world());
    has(&r.out, "status=aborted");
}

// The marker tehas stop leaves: one line of seconds and an account. No new
// cap: the stop is no end tehas work gives a cap or a status for.
#[test]
fn a_cycle_a_person_stopped_is_on_record_with_the_stop_in_its_reason_and_no_cap_of_its_own() {
    let mut w = World::new("rs-person");
    w.ended("interrupted", "develop", "-", "deadline");
    w.fx("progress.json", r#"{"reason": "waiting on the fence"}"#);
    w.work(&logged(&format!(
        r#"echo "{} alice" >"$T_CYCLES/7.stopped"; exit 2"#,
        now()
    )));
    let (_, said) = w.run_on(&plain_world());
    // The cap of the runner is kept: a person's stop is not a cap.
    assert_eq!(
        sc(&w),
        json!(["interrupted", "develop", "deadline"]).to_string()
    );
    has(&said, "A person stopped it with `tehas stop` (alice, at ");
    has(&said, "pi-rukas stopped on the cap `deadline`.");
    // The marker is this cycle's name: it is read once and gone.
    assert!(gone(&w, "7.stopped"));
}

#[test]
fn a_persons_stop_with_no_cap_of_its_own_says_the_stop_in_the_reason_and_leaves_the_cap_empty() {
    let mut w = World::new("rs-person-nocap");
    w.ended("interrupted", "develop", "", "");
    // The marker is written from a file of the case, so no quoting of the case
    // reaches the bytes the cycle reads.
    w.fx("marker-line", &format!("{} bob.smith_1-2\n", now()));
    w.work(&logged(
        r#"cat "$T/fx/marker-line" >"$T_CYCLES/7.stopped"; exit 137"#,
    ));
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(sc(&w), json!(["interrupted", "develop", null]).to_string());
    has(&said, "(bob.smith_1-2, at ");
    assert!(gone(&w, "7.stopped"));
}

#[test]
fn the_marker_says_nothing_beside_a_time_limit_or_a_stall_tehass_own_cap_stands() {
    let mut w = World::new("rs-marker-timed");
    w.ended("running", "develop", "-", "");
    w.fx("progress.json", "{}\n");
    w.work(&logged(&format!(
        r#"echo 21600 tehas develop >"$T_CYCLES/7.timed"; echo "{} alice" >"$T_CYCLES/7.stopped"; exit 2"#,
        now()
    )));
    w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["status", "cap"]),
        json!(["timeout", "wall-clock"]).to_string()
    );
}

#[test]
fn a_marker_that_holds_no_line_or_one_of_the_two_fields_is_no_marker_and_is_gone() {
    let mut w = World::new("rs-marker-bad");
    w.ended("running", "develop", "", "");
    fs::create_dir_all(w.state()).unwrap();
    for bad in [
        "",
        "not-a-time alice",
        "1792000000",
        "   ",
        "1792000000 alice extra",
    ] {
        fs::write(w.state().join("7.stopped"), format!("{bad}\n")).unwrap();
        let (_, said) = w.run_on(&plain_world());
        assert!(gone(&w, "7.stopped"), "{bad:?}");
        has(&said, "Tehas cycle stopped");
        lacks(&said, "A person stopped it");
    }
}

#[test]
fn a_marker_that_is_a_directory_or_a_link_is_not_read_and_the_cycle_is_reported_as_it_is() {
    // Each kind as an earlier cycle left it, and as it came while this ran.
    let link = r#"ln -s "$T/elsewhere" "$T_CYCLES/7.stopped""#;
    let dir = r#"mkdir -p "$T_CYCLES/7.stopped""#;
    for (earlier, make) in [(true, dir), (false, dir), (true, link), (false, link)] {
        let mut w = World::new("rs-marker-kind");
        w.ended("interrupted", "develop", "", "");
        fs::create_dir_all(w.state()).unwrap();
        fs::write(w.t().join("elsewhere"), format!("{} alice\n", now())).unwrap();
        let marker = w.state().join("7.stopped");
        if !earlier {
            w.work(make);
        } else if make == dir {
            fs::create_dir(&marker).unwrap();
        } else {
            std::os::unix::fs::symlink(w.t().join("elsewhere"), &marker).unwrap();
        }
        let (r, said) = w.run_on(&plain_world());
        has(&said, "Tehas cycle stopped");
        lacks(&said, "A person stopped it");
        has(&r.out, "status=interrupted");
        assert!(w.t().join("elsewhere").exists());
    }
}

#[test]
fn a_stall_file_left_by_an_earlier_cycle_is_not_this_cycles() {
    let mut w = World::new("rs-stall-old");
    w.ended("running", "develop", "", "");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.stalled"), "3600\n").unwrap();
    let (r, said) = w.run_on(&plain_world());
    has(&r.out, "status=running");
    has(&said, "Tehas cycle stopped");
    lacks(&said, "None of its logs changed");
}
