//! The report a cycle leaves with GitHub, the poll it starts, and what it
//! puts on record when it ends.

mod common;

use common::{has, lacks, World};
use serde_json::{json, Value};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::State;
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, Mark, State as PState};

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
        .on_clock(Clock::new(At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(PState::Running))
        })
        .change(9, "feature/issue-7-a", |c| c.body("Fixes #7"))
        .change(347, "feature/issue-7-b", |c| c.body("Fixes #7"))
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
    w.fx("pr.txt", "https://github.com/acme/widget/pull/9\n");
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
    let w = World::new("rec-olddone");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.done"), "closed\n").unwrap();
    let said = w.report_said();
    has(&said, "mark State(NeedsPerson)");
    lacks(&said, "this issue was closed");
}

#[test]
fn a_cycle_that_left_a_pull_request_says_the_count_too() {
    let w = World::new("rec-prcount");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.fx("pr.txt", "https://github.com/acme/widget/pull/9\n");
    w.work(r#"echo 2 >"$T_CYCLES/7.oom""#);
    let said = w.report_said();
    has(&said, "Pull request waiting for a human: https://github.com/acme/widget/pull/9 2 processes were killed for memory in its container.");
    has(&said, "mark State(AwaitingMerge)");
}
