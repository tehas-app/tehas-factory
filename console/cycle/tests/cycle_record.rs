//! The report a cycle leaves with GitHub, the poll it starts, and what it
//! puts on record when it ends.

mod common;

use common::{has, lacks, World};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State};
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, ChangeState, Mark, State as PState};

/// The cycles that ran: launched with the served fake answering their calls,
/// the recorder of a denial standing where the gh on the PATH would be.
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

/// #7 as the site holds it: running, with a change of the bot and another of
/// its own, neither on the branch of a run that pushed nothing.
fn plain_world() -> FakeWorld {
    FakeWorld::new()
        .named("acme/widget")
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(PState::Running))
        })
        .change(346, "feature/issue-7-a", |c| c.body("Fixes #7"))
        .change(347, "feature/issue-7-b", |c| c.body("Fixes #7"))
}

/// The bot's change 9 on `feature/x` beside them, open.
fn open_world() -> FakeWorld {
    plain_world().change(9, "feature/x", |c| c.body("Fixes #7"))
}

/// The same change, merged while the cycle ran. The site's clock reads ahead
/// of the host's, so this start is the one that opened it.
fn merged_world() -> FakeWorld {
    let at = At::new(tehas_core::time::now() + 1200);
    plain_world()
        .on_clock(Clock::new(at))
        .change(9, "feature/x", |c| {
            c.body("Fixes #7").state(ChangeState::Merged {
                at,
                by: None,
                commit: None,
            })
        })
}

/// The bodies of the notes the site took on issue 7, oldest first.
fn notes(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .filter_map(|x| match x.what {
            tehas_ports::Write::TicketNote {
                ticket: tehas_ports::TicketKey::Number(n),
                body: tehas_ports::Body::Text(t),
                ..
            } if n.get() == 7 => Some(t),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

const RUKAS: &str = "0123456789abcdef0123456789abcdef01234567";
const LOG: &str = r#"echo "{}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl""#;
/// The program a poll is asked of, and the words of that call.
const SYSTEMD: &str = "systemctl";
const POLL: &str = "--user start --no-block tehas-dispatch.service";
const PR9: &str = "https://fake.test/acme/widget/c/9";

fn gone(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err()
}

fn image_id() -> String {
    format!("sha256:{}", "e".repeat(64))
}

/// What tehas work puts on the cycle's record as the container starts.
fn image_work(w: &World, image: &str, rukas: &str) {
    let rukas = if rukas.is_empty() {
        String::new()
    } else {
        format!(" --rukas {rukas}")
    };
    w.work(&format!(
        "{LOG}\n\"$T/store-bin\" cycle-image 7 --attempt \"$TEHAS_CYCLE_ATTEMPT\" --image {image}{rukas} >/dev/null; exit 2"
    ));
}

/// These fields of the first row of #7's history, as JSON text.
fn hist(w: &World, keys: &[&str]) -> String {
    let h = w.history0();
    json!(keys.iter().map(|k| &h[*k]).collect::<Vec<_>>()).to_string()
}

/// The marks the report took off or put on, in their order.
fn marks(said: &str) -> String {
    said.lines()
        .filter(|l| l.starts_with("mark ") || l.starts_with("unmark "))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The request for a poll the path unit watches for.
fn again(w: &World) -> std::path::PathBuf {
    Home::new(&w.home).state(State::DispatchAgain)
}

fn cycle(w: &World) -> Value {
    w.row(&["cycle-show", "7"])["cycle"].clone()
}

/// A note of a runner that never started, with a run log and an exit of 2.
fn never_started(w: &World, more: &str) {
    let _ = fs::remove_file(w.fx.join("result.json"));
    w.work(&format!(
        "mkdir -p \"$T_CYCLES\" \"$TEHAS_HOME/logs\"; {LOG}; cat \"$T/fx/nostart\" >\"$T_CYCLES/7.nostart\"; {more}exit 2"
    ));
}

#[test]
fn an_earlier_cycles_image_is_not_this_cycles() {
    let mut w = World::new("rec-oldimage");
    w.fx("image.label", &"c".repeat(40));
    image_work(&w, &image_id(), RUKAS);
    let _served = serve(&mut w, &plain_world());
    w.run7();
    w.work(&format!("{LOG}; exit 2"));
    w.run7();
    let c = cycle(&w);
    assert_eq!(json!([c["attempt"], c["image"]]), json!([2, null]));
}

#[test]
fn an_image_that_is_no_image_id_is_not_on_record() {
    let mut w = World::new("rec-badimage");
    w.fx("image.label", &"c".repeat(40));
    image_work(&w, "sha256:short", "");
    let _served = serve(&mut w, &plain_world());
    w.run7();
    assert_eq!(cycle(&w)["image"], Value::Null);
}

#[test]
fn runner_exit_137_with_a_state_that_still_says_running_is_killed_too() {
    let w = World::new("rec-137run");
    w.ended("running", "develop", "", "");
    w.work("exit 137");
    let said = w.report_said();
    has(&said, "status `killed`, last step `develop`");
    has(&said, "mark State(NeedsPerson)");
}

#[test]
fn runner_exit_137_with_a_state_that_names_an_end_keeps_that_status_and_is_still_parked() {
    let w = World::new("rec-137end");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    w.work("exit 137");
    let said = w.report_said();
    has(&said, "status `handoff`");
    lacks(&said, "status `killed`");
    has(&said, "mark State(NeedsPerson)");
    lacks(&said, "State(AwaitingMerge)");
}

// The three cases below are the shape of the two cycles of tehas-org/tehas#110:
// a container that ended with nothing in its record, no step and no cap.

#[test]
fn the_memory_kills_of_a_runner_that_never_started_are_said_once_from_the_oom_file() {
    let mut w = World::new("rec-nostart-oom");
    w.nostart("1");
    never_started(&w, r#"echo 3 >"$T_CYCLES/7.oom"; "#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = notes(&world);
    has(
        &said,
        "3 processes were killed for memory in its container.",
    );
    lacks(&said, "processes in its container were killed for memory");
    assert!(gone(&w.state().join("7.nostart")));
    assert!(gone(&w.state().join("7.oom")));
}

#[test]
fn the_path_unit_watches_for_the_file_the_cycle_leaves_and_starts_a_poll() {
    let unit = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../host/systemd/tehas-dispatch.path"
    );
    let text = fs::read_to_string(unit).unwrap();
    let value =
        |key: &str| -> Vec<&str> { text.lines().filter_map(|l| l.strip_prefix(key)).collect() };
    let again = format!("%h/tehas/{}", State::DispatchAgain.relative());
    assert_eq!(value("PathExists="), [again.as_str()]);
    assert_eq!(value("Unit="), ["tehas-dispatch.service"]);
}

#[test]
fn a_reason_the_dispatcher_left_for_an_earlier_cycle_is_not_this_cycles() {
    let mut w = World::new("rec-olddone");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.done"), "closed\n").unwrap();
    let said = w.run_on(&plain_world()).1;
    has(&said, "mark State(NeedsPerson)");
    lacks(&said, "this issue was closed");
}

#[test]
fn a_cycle_that_left_a_pull_request_says_the_count_too() {
    let w = World::new("rec-prcount");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    w.work(r#"echo 2 >"$T_CYCLES/7.oom""#);
    let said = w.report_said();
    has(&said, "Pull request waiting for a human: https://fake.test/acme/widget/c/9 2 processes were killed for memory in its container.");
    has(&said, "mark State(AwaitingMerge)");
}

// The cycles below run on the site served, and what the site took is what a
// person reads.

#[test]
fn a_cycle_that_ended_is_on_record_with_its_end() {
    let mut w = World::new("rec-ended");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.work(r#"echo "{\"type\":\"agent_start\"}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; exit 0"#);
    let (r, _) = w.run_on(&open_world());
    assert_eq!(r.rc, 0);
    assert_eq!(
        hist(&w, &["status", "step", "rc", "pr"]),
        json!(["handoff", "commit-pr", 0, 9]).to_string()
    );
    assert_eq!(w.calls("fake-status").lines().count(), 1);
}

#[test]
fn the_record_names_the_image_and_the_pi_rukas_commit_tehas_work_saw_as_the_container_started() {
    let mut w = World::new("rec-image");
    w.fx("image.label", &"c".repeat(40));
    image_work(&w, &image_id(), RUKAS);
    w.run_on(&plain_world());
    assert_eq!(cycle(&w)["image"], json!(image_id()));
    assert_eq!(cycle(&w)["rukas_commit"], RUKAS);
}

#[test]
fn the_record_names_the_runners_exit_when_there_is_no_pull_request() {
    let mut w = World::new("rec-exit");
    w.work(&format!("{LOG}; exit 2"));
    w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["status", "rc", "pr"]),
        json!(["unknown", 2, null]).to_string()
    );
}

#[test]
fn runner_exit_137_with_no_end_state_is_status_killed_in_the_comment_and_the_record() {
    let mut w = World::new("rec-137");
    w.work(&format!("{LOG}; exit 137"));
    let (r, said) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    has(&said, "mark State(NeedsPerson)\nunmark State(Running)");
    has(
        &said,
        "Tehas cycle stopped without a pull request: status `killed`",
    );
    has(&said, "(runner exit 137)");
    lacks(&said, "killed for memory");
    has(&r.out, "done #7 rc=137 status=killed");
    assert_eq!(
        hist(&w, &["status", "rc", "pr"]),
        json!(["killed", 137, null]).to_string()
    );
}

#[test]
fn another_exit_with_no_end_state_is_not_called_killed() {
    let mut w = World::new("rec-exit2");
    w.work("exit 2");
    let (r, said) = w.run_on(&plain_world());
    has(&said, "Tehas cycle stopped");
    lacks(&said, "killed");
    has(&r.out, "status=unknown");
}

#[test]
fn the_oom_count_file_is_read_as_digits_said_in_the_comment_put_in_the_record_and_removed() {
    let mut w = World::new("rec-oom");
    w.work(&format!(r#"{LOG}; echo 3 >"$T_CYCLES/7.oom"; exit 137"#));
    let (r, said) = w.run_on(&plain_world());
    has(
        &said,
        "3 processes were killed for memory in its container.",
    );
    has(&r.out, "oom_kills=3");
    assert_eq!(
        hist(&w, &["status", "rc"]),
        json!(["killed", 137]).to_string()
    );
    assert_eq!(cycle(&w)["oom_kills"], 3);
    assert!(gone(&w.state().join("7.oom")));
}

#[test]
fn a_stalled_cycle_is_reported_as_stalled_with_how_long_nothing_moved_parked_and_the_file_removed()
{
    let mut w = World::new("rec-stall");
    w.ended("running", "lens-fix", "", "");
    w.work(&format!(
        r#"{LOG}; echo 3600 >"$T_CYCLES/7.stalled"; exit 2"#
    ));
    let (r, said) = w.run_on(&plain_world());
    has(&r.out, "status=stalled");
    has(
        &said,
        "None of its logs changed for 60 min at step `lens-fix`",
    );
    has(&said, "mark State(NeedsPerson)");
    assert_eq!(
        hist(&w, &["status", "rc"]),
        json!(["stalled", 2]).to_string()
    );
    assert_eq!(w.park()["reason"], "stall");
    has(&said, "cap `stall`");
    assert!(gone(&w.state().join("7.stalled")));
}

#[test]
fn a_container_that_ended_before_the_driver_wrote_an_event_is_on_record_as_runner_never_started_with_its_exit_status_and_no_step(
) {
    let mut w = World::new("rec-nostart");
    w.nostart("1");
    never_started(&w, "");
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["status", "step", "cap"]),
        json!(["unknown", "no-step", "runner-never-started"]).to_string()
    );
    assert_eq!(w.park()["reason"], "runner-never-started");
    has(
        &said,
        "tehas stopped the cycle: the cap `runner-never-started`.",
    );
    has(
        &said,
        "no step started, the container of the cycle ended before the driver wrote an event",
    );
    assert!(gone(&w.state().join("7.nostart")));
}

#[test]
fn the_note_of_a_runner_that_never_started_is_read_for_nothing_when_the_cycle_wrote_a_result_and_one_of_an_earlier_cycle_is_not_this_cycles(
) {
    let mut w = World::new("rec-nostart-old");
    w.ended("handoff", "commit-pr", "feature/x", "");
    // The note of an earlier cycle: it is gone before the report reads
    // anything, and this cycle's result has the last word.
    fs::create_dir_all(w.state()).unwrap();
    w.nostart("1");
    fs::copy(w.fx.join("nostart"), w.state().join("7.nostart")).unwrap();
    w.work(&format!("{LOG}; exit 10"));
    w.run_on(&open_world());
    assert_eq!(
        hist(&w, &["status", "step", "cap"]),
        json!(["handoff", "commit-pr", "awaiting-human-merge"]).to_string()
    );
    assert!(gone(&w.state().join("7.nostart")));
}

#[test]
fn a_note_that_holds_a_bad_value_is_no_note_the_cycle_is_reported_as_one_that_died_part_way_through(
) {
    // A note the reader cannot believe is no note: the step is read from the
    // run log of a watched run, and no word of the cap.
    for note in ["", "x", "0", "-1", "1000", "01"] {
        let mut w = World::new("rec-badnote");
        w.nostart(note);
        w.died(&["explore"]);
        w.work_more(r#"cat "$T/fx/nostart" >"$T_CYCLES/7.nostart"; exit 2"#);
        let (r, said) = w.run_on(&plain_world());
        assert_eq!(
            hist(&w, &["step", "cap"]),
            json!(["explore", null]).to_string(),
            "{note:?}: {}",
            r.out
        );
        has(&said, "Tehas cycle stopped");
        lacks(&said, "runner-never-started");
        assert!(gone(&w.state().join("7.nostart")));
    }
}

#[test]
fn a_second_field_of_the_note_is_read_for_nothing_the_cap_stands_and_the_count_of_the_oom_file_is_the_one_said(
) {
    let mut w = World::new("rec-note2");
    w.nostart("1 007");
    never_started(&w, r#"echo 3 >"$T_CYCLES/7.oom"; "#);
    let (_, said) = w.run_on(&plain_world());
    assert_eq!(
        hist(&w, &["step", "cap"]),
        json!(["no-step", "runner-never-started"]).to_string()
    );
    has(
        &said,
        "3 processes were killed for memory in its container.",
    );
}

#[test]
fn a_note_that_is_a_link_is_not_read() {
    // The link of an earlier cycle, and one made while this cycle ran.
    for (earlier, more) in [
        (true, ""),
        (false, r#"; ln -s "$T/elsewhere" "$T_CYCLES/7.nostart""#),
    ] {
        let mut w = World::new("rec-notelink");
        fs::write(w.t().join("elsewhere"), "1\n").unwrap();
        if earlier {
            fs::create_dir_all(w.state()).unwrap();
            let note = w.state().join("7.nostart");
            std::os::unix::fs::symlink(w.t().join("elsewhere"), note).unwrap();
        }
        w.work(&format!("{LOG}{more}; exit 2"));
        let (_, said) = w.run_on(&plain_world());
        assert_eq!(hist(&w, &["step", "cap"]), json!(["-", null]).to_string());
        has(&said, "Tehas cycle stopped");
        lacks(&said, "runner-never-started");
        assert_eq!(fs::read_to_string(w.t().join("elsewhere")).unwrap(), "1\n");
    }
}

#[test]
fn the_pi_rukas_a_cycle_starts_with_is_on_its_record_and_nothing_writes_state_rukas_proven() {
    let mut w = World::new("rec-rukas");
    let rukas = "c".repeat(40);
    w.fx("image.label", &format!("{rukas}\n"));
    w.ended("merged", "commit-pr", "feature/x", "");
    // On record before tehas work runs.
    w.work(r#""$T/store-bin" cycle-show 7 | jq -r .cycle.rukas_commit >"$T/calls/rukas.at-work""#);
    w.run_on(&merged_world());
    assert_eq!(w.calls("rukas.at-work").trim(), rukas);
    assert_eq!(cycle(&w)["rukas_commit"], json!(rukas));
    let proven = Home::new(&w.home).state_dir().join("rukas-proven");
    assert!(gone(&proven));
    fs::remove_file(w.fx.join("work.sh")).unwrap();
    w.ended("handoff", "commit-pr", "feature/x", "");
    let (_, said) = w.run_on(&open_world());
    has(&said, "Pull request waiting for a human");
    assert!(gone(&proven));
}

#[test]
fn an_end_the_store_will_not_take_is_an_error_with_its_arguments_the_cycle_is_still_reported_and_the_next_start_replaces_the_open_row(
) {
    let mut w = World::new("rec-busy");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.store_answers("cycle-end", 1, "store: busy #7: the database is locked", 0);
    let (r, said) = w.run_on(&plain_world());
    // An end the store did not take is exit 70: the unit did not succeed.
    assert_eq!(r.rc, 70);
    has(&r.out, "ERROR: the end of #7 is not on record (busy: store: busy #7: the database is locked): cycle-end 7 --attempt 1 --status handoff");
    assert_eq!(w.store_answered(), 5);
    has(&said, "Tehas cycle stopped");
    assert_eq!(w.calls("fake-status").lines().count(), 1);
    let c = cycle(&w);
    assert_eq!(json!([c["attempt"], c["ended_at"]]), json!([1, null]));
    w.store_answers_off();
    let (r, _) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    let c = cycle(&w);
    assert_eq!(c["attempt"], 2);
    assert!(!c["ended_at"].is_null());
}

#[test]
fn the_end_of_a_cycle_starts_one_poll_of_the_dispatcher_and_leaves_the_request_for_the_path_unit() {
    let mut w = World::new("rec-poll");
    let _ = fs::remove_file(again(&w));
    w.run_on(&plain_world());
    assert_eq!(w.calls(SYSTEMD).trim_end(), POLL);
    assert!(again(&w).exists());
}

#[test]
fn a_poll_that_cannot_be_started_is_a_warning_and_the_cycle_is_still_reported() {
    let mut w = World::new("rec-nopoll");
    w.stub(SYSTEMD, "exit 1");
    let (r, said) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    has(&r.out, "WARN: could not start a poll of the dispatcher");
    has(&r.out, "done #7");
    has(&said, "Tehas cycle stopped");
}

#[test]
fn a_step_longer_than_one_argument_may_be_stops_nothing_that_follows_the_end() {
    let mut w = World::new("rec-long");
    w.ended("failed", "develop", "", "");
    w.entry(|e| e["failedStep"] = json!("x".repeat(200_000)));
    let (r, _) = w.run_on(&plain_world());
    let kept: Value =
        serde_json::from_str(&fs::read_to_string(w.fx.join("result.json")).unwrap()).unwrap();
    assert_eq!(
        kept["issues"][0]["failedStep"].as_str().unwrap().len(),
        200_000
    );
    lacks(&r.out, "did not run");
    assert_eq!(w.calls(SYSTEMD).trim_end(), POLL);
    assert!(again(&w).exists());
}

#[test]
fn a_handoff_whose_pull_request_merged_before_the_cycle_ended_is_reported_with_it() {
    let mut w = World::new("rec-merged");
    w.ended("handoff", "handoff", "feature/x", "");
    let (r, said) = w.run_on(&merged_world());
    assert_eq!(marks(&said), "unmark State(Running)");
    has(&said, PR9);
    has(&r.out, "status=merged");
    has(&r.out, &format!("pr={PR9}"));
}

#[test]
fn a_cycle_the_dispatcher_stopped_because_its_issue_was_closed_only_loses_its_running_label() {
    let mut w = World::new("rec-closed");
    w.ended("running", "adversarial", "feature/x", "");
    w.work(r#"echo closed >"$T_CYCLES/7.done"; exit 2"#);
    let (r, said) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    assert_eq!(marks(&said), "unmark State(Running)");
    has(
        &said,
        "Tehas stopped the cycle: this issue was closed while it ran",
    );
    lacks(&said, "NeedsPerson");
    // No question: a note with no marker beside it.
    lacks(&said, "markers: ");
    has(&r.out, "status=closed");
    assert!(gone(&w.state().join("7.done")));
}

#[test]
fn a_cycle_the_dispatcher_stopped_for_being_quiet_names_that_stop_in_its_comment_and_its_record() {
    let mut w = World::new("rec-quiet");
    w.ended("running", "adversarial", "feature/x", "");
    w.work(r#"echo quiet >"$T_CYCLES/7.done"; exit 2"#);
    let (r, said) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    has(&said, "The dispatcher stopped it");
    assert_eq!(w.history0()["park_reason"], "quiet");
    assert!(gone(&w.state().join("7.done")));
}

#[test]
fn a_merged_pull_request_wins_over_a_closed_issue() {
    let mut w = World::new("rec-mergedclosed");
    w.ended("running", "adversarial", "feature/x", "");
    w.work(r#"echo closed >"$T_CYCLES/7.done"; exit 2"#);
    let (r, said) = w.run_on(&merged_world());
    has(&said, "was merged while the cycle ran");
    has(&r.out, "status=merged");
}

#[test]
fn a_cycle_leaves_nothing_under_tmp() {
    fn files(d: &Path) -> usize {
        fs::read_dir(d)
            .map(|it| {
                it.map(|e| {
                    let p = e.unwrap().path();
                    if p.is_dir() {
                        files(&p)
                    } else {
                        1
                    }
                })
                .sum()
            })
            .unwrap_or(0)
    }
    let mut w = World::new("rec-tmp");
    w.work(LOG);
    // The analytics' facts are the one file a cycle writes there.
    w.stub_analytics(r#"[ "$1" != run ] || cp "$4" "$T/calls/facts""#);
    let (r, _) = w.run_on(&plain_world());
    assert_eq!(r.rc, 0);
    has(&w.calls("facts"), "\"attempt\":1");
    assert_eq!(files(&w.home.join("tmp")), 0);
}
