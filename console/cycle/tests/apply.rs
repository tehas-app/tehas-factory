//! `tehas-cycle report <issue>` against a stub store and docker, with a
//! denied recorder standing where the gh on the PATH would be: the order of
//! its writes, its tries, and each try's row in the journal. The cases of
//! the report's words are the shell tests', run a second time with it on.

mod common;

use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tehas_adapter_api::names::TEST_RESOLVER;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{Clock, CodeHostOp, FakeSite, Faulty, Op, TicketsOp, World as FakeWorld};
use tehas_ports::{At, ChangeState, Mark, State as PState};

const STORE: &str = r#"#!/usr/bin/env bash
d=$(dirname "$0")
printf 'store %s\n' "$*" >>"$d/../calls.log"
if [ -f "$d/../store-fail" ] && [[ "$*" == $(cat "$d/../store-fail")* ]]; then
  echo "store: refused #7: not now" >&2
  exit 1
fi
case $1 in
  poll-begin) echo '{"api":1,"verb":"poll-begin","ok":true,"at":100}' ;;
  journal-open) echo '{"api":1,"verb":"journal-open","ok":true,"actions":[]}' ;;
  journal-record) n=$(($(cat "$d/../n" 2>/dev/null || echo 0) + 1)); echo "$n" >"$d/../n"
    echo "{\"api\":1,\"verb\":\"journal-record\",\"ok\":true,\"action\":$n}" ;;
  cycle-show) echo '{"api":1,"verb":"cycle-show","ok":true,"cycle":null}' ;;
  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":null}' ;;
  history-show) echo '{"api":1,"verb":"history-show","ok":true,"rows":[]}' ;;
  *) echo "{\"api\":1,\"verb\":\"$1\",\"ok\":true}" ;;
esac
"#;

// The recorder that stands where the gh on the PATH would be: a run that
// asks the code host leaves a line in `denied` and fails on the spot. No
// report of this suite may ask it anything.
const GH: &str = r#"#!/usr/bin/env bash
d=$(dirname "$0")
printf 'gh %s\n' "$*" >>"$d/../denied"
echo 'no stub stands in for it' >&2
exit 97
"#;

struct Host {
    dir: TestDir,
}

fn exe(p: &Path, text: &str) {
    tehas_core::testing::write_exe(p, text).unwrap();
}

impl Host {
    fn new(name: &str) -> Host {
        let dir = TestDir::new(&format!("apply-{name}"));
        for d in ["libexec", "bin", "logs", "work"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::create_dir_all(Home::new(dir.path()).cycles_dir()).unwrap();
        exe(&dir.join("libexec/store"), STORE);
        exe(&dir.join("bin/gh"), GH);
        // It has no container, and no image.
        exe(&dir.join("bin/docker"), "#!/bin/sh\n[ \"$1\" = ps ]\n");
        exe(&dir.join("bin/systemctl"), "#!/bin/sh\nexit 0\n");
        Host { dir }
    }

    /// The cycle's end as the runner left it.
    fn result(&self, status: &str, step: &str, branch: &str, cap: &str) {
        let r = json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": status,
            "failedStep": step, "branch": branch, "cap": cap}]});
        fs::write(
            Home::new(self.dir.path()).cycle_note(7, "result.json"),
            r.to_string(),
        )
        .unwrap();
        // As the progress summary writes it: its review held nothing.
        fs::write(
            Home::new(self.dir.path()).cycle_note(7, "progress.json"),
            r#"{"roles":[],"reason":"","reviewHeld":false}"#,
        )
        .unwrap();
    }

    /// The store answers that the approval of the start bound the lean driver.
    fn approve_lean(&self) {
        let store = self.dir.join("libexec/store");
        let body = fs::read_to_string(&store).unwrap().replace(
            r#"  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":null}' ;;"#,
            r#"  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":{"at":"900","how":"approved","input":{"driver":"lean"}}}' ;;"#,
        );
        exe(&store, &body);
    }

    fn report_cmd(&self, rc: i64, signalled: bool, status: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"));
        c.args(["report", "7", "--attempt", "1", "--rc", &rc.to_string()])
            .args(["--started", "1000", "--by", "alice", "--how", "approved"])
            .args(["--signalled", if signalled { "1" } else { "0" }])
            .args(["--approval-at", "900", "--requeued", "0", "--now", "1060"])
            .args(["--console", "true"])
            .args(status)
            .env(
                "PATH",
                format!(
                    "{}/bin:{}",
                    self.dir.display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env("TEHAS_HOME", self.dir.path())
            .env("HOME", self.dir.path())
            .env("TEHAS_REPO", "a/b")
            .env("TEHAS_WORK_DIR", self.dir.join("work/widget"))
            .env("TEHAS_CYCLE_RETRY_WAIT", "0")
            .env("TEHAS_CYCLE_STOP_GH_WAIT", "1")
            .env(TEST_RESOLVER, common::RESOLVER)
            .env("TEHAS_ANALYTICS", "off");
        c
    }

    /// The report of a cycle whose tehas work ended with `rc`, its ports
    /// answered by `world` served: its output.
    fn report_on(&self, world: &FakeWorld, rc: i64, status: &[&str]) -> Output {
        self.served(world, self.report_cmd(rc, false, status))
    }

    /// The same on a host that keeps the analytics: a stub program that
    /// takes every call, so the notes that only feed it are written.
    fn report_with_analytics(&self, rc: i64) -> Output {
        exe(&self.dir.join("libexec/analytics"), "#!/bin/sh\nexit 0\n");
        let mut c = self.report_cmd(rc, false, STATUS);
        c.env("TEHAS_ANALYTICS", "on");
        self.served(&ticket_world(), c)
    }

    /// `c` run to its end, its ports answered by `world` served on the
    /// sockets of its own, and no call past them.
    fn served(&self, world: &FakeWorld, mut c: Command) -> Output {
        let served = Served::temp(Arc::new(FakeSite::new(world))).expect("the sockets bind");
        let (name, dir) = served.env();
        fs::write(self.dir.join("libexec/tehas-adapter"), "").unwrap();
        let o = c
            .env(name, dir)
            .env(tehas_core::features::TEST_VAR, "adapter")
            .env(tehas_core::features::GH_STUB_VAR, "")
            .output()
            .unwrap();
        self.no_code_host_call();
        o
    }

    /// Where the first call that starts with `what` stands among the calls.
    fn at(&self, what: &str) -> usize {
        self.calls()
            .iter()
            .position(|c| c.starts_with(what))
            .unwrap_or_else(|| panic!("no call of {what}: {:#?}", self.calls()))
    }

    /// How many calls start with `what`.
    fn count(&self, what: &str) -> usize {
        self.calls().iter().filter(|c| c.starts_with(what)).count()
    }

    /// The path of a note of #7.
    fn note(&self, name: &str) -> std::path::PathBuf {
        Home::new(self.dir.path()).cycle_note(7, name)
    }

    /// The directory of the workspaces, marked as tehas work marks it.
    fn marked_work(&self) -> std::path::PathBuf {
        let work = self.dir.join("work");
        fs::write(work.join(".tehas-workspaces"), "").unwrap();
        work
    }

    /// The driver's record in the workspace of #7, of these steps.
    fn lean_state(&self, steps: &str) {
        let d = self.marked_work().join("widget-7/.pi/lean-state");
        fs::create_dir_all(&d).unwrap();
        fs::write(
            d.join("7.json"),
            format!(r#"{{"schema":1,"issue":7,"steps":[{steps}]}}"#),
        )
        .unwrap();
    }

    /// The record of a failed end is where a directory is: no write lands on
    /// it and no remove takes it, whoever runs the test.
    fn block_end_fault(&self) {
        fs::create_dir_all(self.note("end-failed.json").join("x")).unwrap();
    }

    /// `tehas-cycle after` as the cycle runs it, the words on its stdin.
    fn after(&self, words: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"));
        c.env(
            "PATH",
            format!(
                "{}/bin:{}",
                self.dir.display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("TEHAS_HOME", self.dir.path())
        .env("HOME", self.dir.path())
        .env("TEHAS_ANALYTICS", "on")
        .env("TEHAS_ANALYTICS_WAIT", "60");
        common::after(c, words)
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The recorder holds no line: no call reached the code host.
    fn no_code_host_call(&self) {
        let denied = fs::read_to_string(self.dir.join("denied")).unwrap_or_default();
        assert!(denied.is_empty(), "a call reached the code host:\n{denied}");
    }
}

/// The status command of a report that has none to run.
const STATUS: &[&str] = &["--status-cmd", "true"];

/// #7 of a/b, running, its branch carrying no change of the bot.
fn ticket_world() -> FakeWorld {
    // Every report here began at 1000: the site's clock reads after it, so
    // what it opened counts as this cycle's.
    FakeWorld::new()
        .named("a/b")
        .on_clock(Clock::new(At::new(1200)))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(PState::Running))
        })
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn a_cycle_whose_facts_name_no_repo_still_keeps_the_lean_record_and_ends_70() {
    let h = Host::new("lean-no-repo");
    h.result("handoff", "verify", "feature/issue-7-x", "build-blocked");
    let work = h.dir.join("work");
    fs::write(work.join(".tehas-workspaces"), "").unwrap();
    fs::create_dir_all(work.join("widget-7/.pi/lean-state")).unwrap();
    fs::write(
        work.join("widget-7/.pi/lean-state/7.json"),
        r#"{"schema":1,"issue":7,"steps":[{"state":"ready","startedAt":1}]}"#,
    )
    .unwrap();
    h.approve_lean();
    exe(&h.dir.join("libexec/analytics"), "#!/bin/sh\nexit 0\n");
    let o = h
        .report_cmd(10, false, &["--status-cmd", "true"])
        .env("TEHAS_ANALYTICS", "on")
        .env("TEHAS_REPO", "")
        .output()
        .unwrap();
    // The facts are refused, but only after the driver's record went with the
    // run: the copy comes before anything can refuse them.
    assert_eq!(o.status.code(), Some(70), "{}", out(&o));
    assert!(out(&o).contains("the facts name no repo"), "{}", out(&o));
    assert!(Home::new(h.dir.path())
        .cycle_note(7, "lean-state.json")
        .exists());
    h.no_code_host_call();
}

#[test]
fn a_report_not_named_its_programs_is_refused() {
    let h = Host::new("no-programs");
    let o = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
        .args(["report", "7", "--attempt", "1", "--console", "true"])
        .env("TEHAS_HOME", h.dir.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(64), "{}", out(&o));
    assert_eq!(h.calls().len(), 0);
    h.no_code_host_call();
}

#[test]
fn a_store_that_cannot_run_is_absent_and_is_not_asked_again() {
    let h = Host::new("no-store");
    let store = h.dir.join("libexec/store");
    fs::remove_file(&store).unwrap();
    let missing =
        tehas_cycle::host::store_try(&h.dir, 3, &tehas_core::verb::Verb::Publish { health: None })
            .unwrap_err();
    assert_eq!(missing.word, "absent", "{}", missing.line);
    assert!(missing.line.contains("is not an executable file"));
    fs::write(&store, "not a program").unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o644)).unwrap();
    let plain =
        tehas_cycle::host::store_try(&h.dir, 3, &tehas_core::verb::Verb::Publish { health: None })
            .unwrap_err();
    assert_eq!(plain.word, "absent", "{}", plain.line);
}

/// Every program the cycle starts at its end carries the cycle's mark,
/// its status pass first: the console's command that pass is and the
/// console's clean each find the cycles' socket's name under it, so a
/// command among them that would ride the console's socket rides the
/// cycles' and counts with the cycles'. A mark of another word the cycle
/// was started with is not passed on.
#[test]
fn every_program_the_cycle_starts_at_its_end_carries_its_mark() {
    use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
    let h = Host::new("marked");
    let seen = h.dir.join("marks");
    let record = format!(
        "#!/bin/sh\nprintf '%s=%s\\n' \"$(basename \"$0\")\" \"${{{mark}:-none}}\" >> '{seen}'\n",
        mark = CYCLE_MARK,
        seen = seen.display()
    );
    for name in ["status-pass", "console-cmd"] {
        exe(&h.dir.join("bin").join(name), &record);
    }
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"));
    c.env(
        "PATH",
        format!("{}/bin:{}", h.dir.display(), std::env::var("PATH").unwrap()),
    )
    .env("TEHAS_HOME", h.dir.path())
    .env("HOME", h.dir.path())
    .env(CYCLE_MARK, Socket::Console.name());
    let status = h.dir.join("bin/status-pass");
    let console = h.dir.join("bin/console-cmd");
    let work = h.dir.join("work/widget-7");
    let out = common::after(
        c,
        &[
            "--attempt",
            "1",
            "--started",
            "1000",
            "--rc",
            "0",
            "--status",
            "done",
            "--workdir",
            &work.to_string_lossy(),
            "--console",
            &console.to_string_lossy(),
            "--status-cmd",
            &status.to_string_lossy(),
        ],
    );
    assert!(out.status.success(), "{out:?}");
    let mut marks: Vec<String> = fs::read_to_string(&seen)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect();
    marks.sort();
    let cycle = Socket::Cycle.name();
    assert_eq!(
        marks,
        [
            format!("console-cmd={cycle}"),
            format!("status-pass={cycle}"),
        ],
        "every program the cycle started carried the cycles' socket's name"
    );
}

#[test]
fn a_history_line_of_200000_characters_goes_through_after_whole() {
    let h = Host::new("after-long");
    exe(
        &h.dir.join("libexec/analytics"),
        r#"#!/usr/bin/env bash
d=$(dirname "$0")
[ "$1" = run ] || exit 0
while [ $# -gt 1 ]; do
  [ "$1" = --facts ] && cp "$2" "$d/../facts.json"
  shift
done
"#,
    );
    let step = "x".repeat(200_000);
    let out = h.after(&[
        "--attempt",
        "1",
        "--started",
        "1000",
        "--rc",
        "2",
        "--status",
        "failed",
        "--step",
        &step,
        "--console",
        "true",
        "--status-cmd",
        "true",
    ]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!said.contains("WARN"), "{said}");
    let facts: Value =
        serde_json::from_str(&fs::read_to_string(h.dir.join("facts.json")).unwrap()).unwrap();
    assert_eq!(facts["line"]["step"].as_str(), Some(step.as_str()));
    assert!(Home::new(h.dir.path()).state(State::DispatchAgain).exists());
    h.no_code_host_call();
}

/// TEHAS_CYCLE_STOP_GH_WAIT bounds each call of a stopped cycle's report: a
/// label change the host hangs on is one try, given up after it and read
/// before anything else, and the calls after it have a bound of their own.
#[test]
fn after_a_stop_a_call_the_host_hangs_on_ends_at_the_setting_and_the_report_goes_on() {
    use tehas_adapter_api::{serve, sockets::Socket};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{Mark, State as PState};
    let h = Host::new("stop-hangs");
    h.result("handoff", "commit-pr", "feature/x", "");
    fs::write(h.dir.join("libexec/tehas-adapter"), "").unwrap();
    let world = World::new().ticket(7, |t| t.mark(Mark::State(PState::Running)));
    let site = std::sync::Arc::new(FakeSite::new(&world));
    let served = serve::Served::temp(site).unwrap();
    let hung = serve::Hung::on(served, Socket::Cycle, "unmark").unwrap();
    let began = std::time::Instant::now();
    let out = h
        .report_cmd(10, true, &["--status-cmd", "true"])
        .env(tehas_adapter_api::operator::SOCK_DIR, hung.dir())
        .env(tehas_core::features::TEST_VAR, "adapter")
        .env(tehas_core::features::GH_STUB_VAR, "")
        // Long enough for a slow machine to send the call at all, and the
        // ceiling below stays under what the default of 20 would take.
        .env("TEHAS_CYCLE_STOP_GH_WAIT", "5")
        // An upstream at an address in numbers: no true name is asked, and
        // the wait for one would count into the time of the call.
        .env("TEHAS_ADAPTER_UPSTREAM", "https://192.0.2.1")
        .output()
        .unwrap();
    let took = began.elapsed();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(took < std::time::Duration::from_secs(20), "{took:?}\n{err}");
    assert_eq!(hung.asked(), 1, "one try after a stop\n{err}");
    let wrote = world.wrote();
    assert!(
        wrote
            .iter()
            .any(|w| matches!(w.what, tehas_ports::Write::TicketNote { .. })),
        "the report went on: {wrote:?}\n{err}"
    );
}

/// The report of a stopped cycle on a factory that stands alone, where
/// each name takes `wait` milliseconds to answer and a call has `bound`
/// seconds: what the site was asked, what the report said, and how long it
/// took. A build without debug assertions has no resolver but the system's.
#[cfg(debug_assertions)]
fn stopped_report_with_slow_names(
    name: &str,
    wait: u32,
    bound: &str,
) -> (Vec<Op>, String, Duration) {
    let h = Host::new(name);
    h.result("running", "develop", "feature/x", "");
    fs::write(h.dir.join("libexec/tehas-adapter"), "").unwrap();
    let site = Arc::new(Faulty::new(FakeSite::new(&ticket_world())));
    let served = Served::temp(site.clone()).expect("the sockets bind");
    let (dir_name, dir) = served.env();
    let began = Instant::now();
    let o = h
        .report_cmd(10, true, STATUS)
        .env(dir_name, dir)
        .env(tehas_core::features::TEST_VAR, "adapter")
        .env(tehas_core::features::GH_STUB_VAR, "")
        .env("TEHAS_CYCLE_STOP_GH_WAIT", bound)
        .env(TEST_RESOLVER, format!("192.0.2.1 {wait}"))
        .output()
        .unwrap();
    let took = began.elapsed();
    h.no_code_host_call();
    let ops = site.asked().into_iter().map(|c| c.op).collect();
    (ops, out(&o), took)
}

/// A slow resolver takes no call from the report of a stopped cycle: the
/// names are asked once for the handles of a call and the call itself, so
/// each call of the list leaves within its time. Asked at each of those
/// eight questions, the names alone would take more than the time there is.
#[cfg(debug_assertions)]
#[test]
fn after_a_stop_a_slow_resolver_takes_no_call_of_the_report() {
    let (ops, said, _) = stopped_report_with_slow_names("names-slow", 1200, "6");
    let want = [
        Op::CodeHost(CodeHostOp::Changes),
        Op::Tickets(TicketsOp::Mark),
        Op::Tickets(TicketsOp::Note),
        Op::Tickets(TicketsOp::Unmark),
    ];
    assert_eq!(ops, want, "{said}");
}

/// Where the names take longer than a call has, nothing leaves, and each
/// wait ends at the time of its call. The report says that the list was not
/// read, and that its writes timed out before they were sent, so the next
/// poll tells the issue the end from the record.
#[cfg(debug_assertions)]
#[test]
fn after_a_stop_a_call_whose_names_never_answer_is_said_as_not_made() {
    let (ops, said, took) = stopped_report_with_slow_names("names-never", 60_000, "1");
    assert_eq!(ops, [], "{said}");
    // Two waits of at most two seconds each, where the resolver's own bound
    // would make them ten.
    assert!(took < Duration::from_secs(9), "{took:?}\n{said}");
    for line in [
        "WARN: the pull requests of feature/x could not be read",
        "WARN: #7 was not told how its cycle ended (timed out before sending): the next poll tells it from the record",
    ] {
        assert_eq!(common::count_having(&said, line), 1, "{line}\n{said}");
    }
}

#[test]
fn the_status_command_of_the_end_of_a_cycle_gets_its_arguments() {
    let h = Host::new("status-args");
    h.result("merged", "", "", "");
    let cmd = h.dir.join("status-cmd");
    let said = h.dir.join("status-said");
    exe(
        &cmd,
        &format!("#!/bin/sh\necho \"$*\" >>{}\n", said.display()),
    );
    let cmd = cmd.to_string_lossy().into_owned();
    let words = [
        "--status-cmd",
        &cmd,
        "--status-arg",
        "tehasbot",
        "--status-arg",
        "status",
    ];
    h.report_on(&ticket_world(), 0, &words);
    assert_eq!(fs::read_to_string(&said).unwrap(), "tehasbot status\n");
}

#[test]
fn an_end_the_store_will_not_take_is_exit_70_and_what_follows_still_runs() {
    let h = Host::new("end");
    h.result("aborted", "develop", "", "");
    fs::write(h.dir.join("store-fail"), "cycle-end").unwrap();
    let o = h.report_on(&ticket_world(), 20, STATUS);
    let said = out(&o);
    assert_eq!(o.status.code(), Some(70), "{said}");
    assert!(said.contains("ERROR: the end of #7 is not on record (refused: store: refused #7: not now): cycle-end 7 --attempt 1"), "{said}");
    assert_eq!(h.count("store publish"), 1);
    assert!(Home::new(h.dir.path()).state(State::DispatchAgain).exists());
}

#[test]
fn a_failed_end_whose_record_cannot_be_written_is_exit_70_and_says_why() {
    let h = Host::new("end-fault-unwritten");
    h.result("handoff", "commit-pr", "feature/issue-7-a", "");
    let r = json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": "handoff",
        "failedStep": "commit-pr", "branch": "feature/issue-7-a",
        "failure": {"step": "commit-pr", "message": "the push failed: The requested URL returned error: 502"}}]});
    fs::write(h.note("result.json"), r.to_string()).unwrap();
    h.block_end_fault();
    let o = h.report_on(&ticket_world(), 0, STATUS);
    let said = out(&o);
    assert_eq!(o.status.code(), Some(70), "{said}");
    assert!(
        said.contains("ERROR: the failed end of #7 is not on record: cannot rename it to "),
        "{said}"
    );
    // The rest of the end still ran.
    assert_eq!(h.count("store cycle-end"), 1);
    assert_eq!(h.count("store publish"), 1);
}

#[test]
fn a_clean_end_that_cannot_remove_an_earlier_record_is_exit_70_and_says_why() {
    let h = Host::new("end-fault-unremoved");
    h.result("aborted", "develop", "", "");
    h.block_end_fault();
    let o = h.report_on(&ticket_world(), 20, STATUS);
    let said = out(&o);
    assert_eq!(o.status.code(), Some(70), "{said}");
    assert!(
        said.contains(
            "ERROR: the failed end of an earlier cycle of #7 is still on record: cannot remove "
        ),
        "{said}"
    );
    // The same end with nothing in the way is a clean one.
    let h = Host::new("end-fault-none");
    h.result("aborted", "develop", "", "");
    let o = h.report_on(&ticket_world(), 20, STATUS);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
}

#[test]
fn the_park_of_a_parked_run_precedes_its_end_and_the_end_the_publish() {
    let h = Host::new("park-order");
    h.result("parked", "", "", "turns");
    // As the runner leaves it on a cap hit: parked, the park naming its reason.
    let r = json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": "parked",
        "failedStep": "", "branch": "", "cap": "turns", "parkReason": "quiet"}]});
    fs::write(h.note("result.json"), r.to_string()).unwrap();
    let o = h.report_on(&ticket_world(), 0, STATUS);
    assert_eq!(o.status.code(), Some(0), "{}", out(&o));
    let park = h.at("store park");
    let end = h.at("store cycle-end");
    let publish = h.at("store publish");
    assert!(
        park < end && end < publish,
        "park {park}, end {end}, publish {publish}: {:#?}",
        h.calls()
    );
}

/// The report by itself, while another holds the issue's lock: it is made, and the
/// folders stay for who holds it.
#[test]
fn a_report_without_the_lock_of_its_issue_removes_no_folder() {
    let h = Host::new("merged-unlocked");
    h.result("merged", "done", "feature/issue-7-x", "");
    let work = h.marked_work();
    for tree in ["widget-7", "widget-7.images"] {
        fs::create_dir_all(work.join(tree)).unwrap();
    }
    let world = ticket_world().change(9, "feature/issue-7-x", |c| {
        c.body("Fixes #7").state(ChangeState::Merged {
            at: At::new(1200),
            by: None,
            commit: None,
        })
    });
    let _held = tehas_core::lock::try_lock(&h.note("lock"))
        .unwrap()
        .unwrap();
    let o = h.report_on(&world, 0, STATUS);
    assert!(out(&o).contains("its lock is not held here"), "{}", out(&o));
    assert!(work.join("widget-7").exists() && work.join("widget-7.images").exists());
}

#[test]
fn a_merged_cycle_removes_its_workspace_and_its_notes() {
    let h = Host::new("merged");
    h.result("merged", "done", "feature/issue-7-x", "");
    let work = h.marked_work();
    fs::create_dir_all(work.join("widget-7/src")).unwrap();
    fs::write(work.join("widget-7/src/lib.rs"), "//\n").unwrap();
    fs::create_dir_all(work.join("widget-7.images")).unwrap();
    fs::write(h.note("oom"), "2\n").unwrap();
    fs::write(h.note("done"), "merged\n").unwrap();
    let world = ticket_world().change(9, "feature/issue-7-x", |c| {
        c.body("Fixes #7").state(ChangeState::Merged {
            at: At::new(1200),
            by: None,
            commit: None,
        })
    });
    let o = h.report_on(&world, 0, STATUS);
    assert!(o.status.success(), "{}", out(&o));
    assert!(!work.join("widget-7").exists());
    assert!(!work.join("widget-7.images").exists());
    assert!(!h.note("oom").exists());
    assert!(!h.note("done").exists());
    assert!(h.note("result.json").exists());
    let end = h.at("store cycle-end");
    assert!(h.calls()[end].contains("--oom 2"), "{}", h.calls()[end]);
    assert!(h.calls()[end].contains("--pr 9"), "{}", h.calls()[end]);
}

#[test]
fn a_lean_cycle_keeps_the_driver_record_before_it_clears_the_workspace() {
    let h = Host::new("lean-kept");
    h.result("handoff", "verify", "feature/issue-7-x", "build-blocked");
    h.lean_state(r#"{"state":"ready","startedAt":1}, {"state":"verify","startedAt":2}"#);
    let kept = h.note("lean-state.json");
    assert!(!kept.exists());
    h.approve_lean();
    let o = h.report_with_analytics(10);
    assert!(o.status.success(), "{}", out(&o));
    let held: Value = serde_json::from_str(&fs::read_to_string(&kept).unwrap()).unwrap();
    assert_eq!(held["steps"].as_array().unwrap().len(), 2);
    assert_eq!(
        fs::metadata(&kept).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn a_run_that_is_no_lean_run_keeps_no_lean_record_and_a_lean_one_of_no_file_is_no_warning() {
    // No row to read the driver from: no copy, whatever the workspace holds.
    let unnamed = Host::new("lean-none");
    unnamed.lean_state(r#"{"state":"ready","startedAt":1}"#);
    // Lean, but the driver wrote no record: nothing to keep.
    let no_file = Host::new("lean-no-file");
    fs::create_dir_all(no_file.marked_work().join("widget-7")).unwrap();
    no_file.approve_lean();
    for h in [unnamed, no_file] {
        h.result("handoff", "verify", "feature/issue-7-x", "build-blocked");
        let o = h.report_with_analytics(10);
        assert!(o.status.success(), "{}", out(&o));
        assert!(!h.note("lean-state.json").exists());
        assert!(!out(&o).contains("lean record"), "{}", out(&o));
    }
}

#[test]
fn a_lean_run_whose_record_cannot_be_kept_is_one_warning() {
    let h = Host::new("lean-blocked");
    h.lean_state(r#"{"state":"ready","startedAt":1}"#);
    h.approve_lean();
    // The notes directory cannot hold the copy.
    fs::remove_dir_all(Home::new(h.dir.path()).cycles_dir()).unwrap();
    fs::write(Home::new(h.dir.path()).cycles_dir(), "").unwrap();
    let o = h.report_with_analytics(10);
    let said = out(&o);
    assert!(o.status.success(), "{said}");
    assert_eq!(
        common::count_having(&said, "WARN: the lean record of #7 is not with its run"),
        1,
        "{said}"
    );
}
