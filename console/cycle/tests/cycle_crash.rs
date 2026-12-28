//! A cycle whose runner died and wrote no result. Its step comes from the
//! step-started lines of its run log, its pull request from the code host,
//! and the report is a handoff whose review did not finish, not a park that
//! offers a clean retry. The runner's own status is named, not tehas work's.
//! The report's writes are read on the ports' fake; the cycles that ran are
//! launched on the same fake served, with no gh on the PATH.

mod common;

use common::{has, lacks, World};
use serde_json::Value;
use std::fs;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{CodeHostOp, FakeSite, Faulty, Op, World as FakeWorld};
use tehas_ports::{Body, Mark, State, TicketKey, Write};

/// The branch of #7 as pi-rukas names it: the step right after commit-pr in
/// the log of a run that reached it.
const BRANCH: &str = "feature/issue-7-install-sh-checks-instance-env";

/// The steps of a run that died after its push.
fn died_pushed(w: &World, more: &[&str]) {
    let mut words = vec!["explore", "plan", "develop", "commit-pr", BRANCH];
    words.extend_from_slice(more);
    w.died(&words);
}

/// What one launched run is given: the fake world the served site answers
/// from, the faulty site in front of it for the asked log, and the sockets
/// themselves, held so they stay open for the run.
pub struct Stand {
    world: FakeWorld,
    site: Arc<Faulty<FakeSite>>,
    _served: Served,
}

/// #7 as the site holds it: running, with a change of the bot on `branch`
/// and another of its own. The site's clock reads ahead of the host's, so a
/// change that ended counts as ended while a cycle ran.
fn stand(w: &mut World, branch: &str) -> Stand {
    let at = tehas_ports::At::new(tehas_core::time::now() + 1200);
    let world = FakeWorld::new()
        .on_clock(tehas_ports::fake::Clock::new(at))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
        .change(9, branch, |c| c.body("Fixes #7"))
        .change(347, "feature/issue-7-b", |c| c.body("Fixes #7"));
    let site = Arc::new(Faulty::new(FakeSite::new(&world)));
    let served = Served::temp(site.clone()).expect("the sockets bind");
    // The runs take the operator's ports rather than the gh on the PATH:
    // the stub is gone, the recorder of a denial stands in its place, the
    // adapter feature is on and the home holds its sentinel.
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    Stand {
        world,
        site,
        _served: served,
    }
}

impl Stand {
    /// The denied recorder holds no line.
    fn denied_nothing(&self, w: &World) {
        let text = fs::read_to_string(w.t().join("denied")).unwrap_or_default();
        assert!(text.is_empty(), "no stub stands in for:\n{text}");
    }

    /// How many times the site was asked to list a branch's changes.
    fn change_asks(&self) -> usize {
        self.site
            .asked()
            .iter()
            .filter(|a| matches!(a.op, Op::CodeHost(CodeHostOp::Changes)))
            .count()
    }

    /// The bodies of the notes the site took on issue 7, oldest first.
    fn notes(&self) -> String {
        self.world
            .wrote()
            .into_iter()
            .filter_map(|x| match x.what {
                Write::TicketNote {
                    ticket: TicketKey::Number(n),
                    body: Body::Text(t),
                    ..
                } if n.get() == 7 => Some(t),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[test]
fn a_merged_pull_request_of_the_bot_on_that_branch_ends_the_cycle_as_merged_not_as_a_handoff() {
    let w = World::new("crash-merged");
    died_pushed(&w, &[]);
    w.merged_pr();
    let said = w.report_said();
    has(&said, "Tehas cycle ended: its pull request https://fake.test/acme/widget/c/9 was merged while the cycle ran");
    lacks(&said, "review unfinished");
}

#[test]
fn a_closed_pull_request_of_the_bot_on_that_branch_is_said_as_one_that_was_closed() {
    let w = World::new("crash-closed");
    died_pushed(&w, &[]);
    w.fx("pr.txt", "https://fake.test/acme/widget/c/347\n");
    w.fx("pr-state", "CLOSED\n");
    let said = w.report_said();
    has(&said, "was closed without being merged");
    lacks(&said, "review unfinished");
}

#[test]
fn a_step_after_commit_pr_that_is_no_branch_of_this_issue_asks_the_code_host_nothing() {
    // A step name of any other shape than a branch of this issue is a step.
    let (w, stand, r) = launched("crash-nobranch", |w| {
        w.died(&["explore", "plan", "develop", "commit-pr", "lens-review"])
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    stand.denied_nothing(&w);
    has(&stand.notes(), "Tehas cycle stopped without a pull request");
}

#[test]
fn a_runner_that_died_before_commit_pr_asks_github_about_no_branch_and_is_parked() {
    let (w, stand, r) = launched("crash-early", |w| w.died(&["explore", "plan", "develop"]));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    stand.denied_nothing(&w);
    let said = stand.notes();
    has(&said, "Tehas cycle stopped without a pull request");
    has(&said, "last step `develop` read from its run log");
}

#[test]
fn a_pull_request_of_the_bot_that_names_another_issue_is_said_not_taken_as_this_cycles() {
    let w = World::new("crash-other");
    died_pushed(&w, &[]);
    // A branch other than the one asked for, and a body that names another
    // issue: the bot's, on this branch, but of #8.
    w.fx("pr-body-issue", "8\n");
    w.fx(
        "pr.json",
        &serde_json::from_str::<Value>(
            include_str!("fixtures/templates/pr-another-branch.json").trim_end(),
        )
        .unwrap()
        .to_string(),
    );
    let said = w.report_said();
    has(&said, "does not name this issue");
    has(&said, "Tehas cycle stopped without a pull request");
    lacks(&said, "review unfinished");
}

#[test]
fn a_run_whose_steps_stop_at_commit_pr_names_no_branch() {
    let (w, stand, r) = launched("crash-atpush", |w| {
        // The push is the step after commit-pr: nothing was pushed.
        w.died(&["explore", "plan", "develop", "commit-pr"]);
        w.open_pr("");
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    stand.denied_nothing(&w);
    has(&stand.notes(), "Tehas cycle stopped without a pull request");
}

#[test]
fn a_run_whose_tehas_work_wrote_nothing_at_all_is_read_as_a_cycle_that_started_no_container() {
    let (w, stand, r) = launched("crash-nothing", |w| {
        died_pushed(w, &[]);
        // No runner_exit and no progress: tehas work stopped before it watched a
        // container, so the log of an earlier run is not read for this one.
        w.work(
            r#"mkdir -p "$TEHAS_HOME/logs"
: >"$TEHAS_HOME/logs/work-7-261017-012100.jsonl"
printf '{"v":1,"kind":"step-started","issue":7,"event":{"step":"lied-step"}}\n' \
  >>"$TEHAS_HOME/logs/work-7-261017-012100.jsonl"
exit 2"#,
        );
        w.open_pr("");
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    stand.denied_nothing(&w);
    let said = stand.notes();
    lacks(&said, "lied-step");
    lacks(&said, "read from its run log");
    has(&said, "Tehas cycle stopped without a pull request");
}

#[test]
fn a_result_that_was_written_names_the_step_nothing_of_a_log_is_read_for_it() {
    let w = World::new("crash-result");
    w.ended(
        "handoff",
        "commit-pr",
        "feature/issue-7-x",
        "review-incomplete",
    );
    w.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
    w.work(
        r#"echo "{\"v\":1,\"kind\":\"step-started\",\"event\":{\"step\":\"lied-step\"}}" >"$TEHAS_HOME/logs/work-7-261018-012100.jsonl"; exit 2"#,
    );
    let said = w.report_said();
    has(&said, "Tehas cycle");
    lacks(&said, "lied-step");
    lacks(&said, "read from its run log");
}

#[test]
fn a_runner_killed_after_commit_pr_is_reported_with_its_pull_request_as_any_other_that_died() {
    let w = World::new("crash-killed-late");
    died_pushed(&w, &["rc=137", "status=killed"]);
    w.open_pr("");
    let said = w.report_said();
    has(
        &said,
        "Tehas cycle handed off with its pull request open and its review unfinished",
    );
    has(&said, "killed");
    lacks(&said, "Retry with the issue text only");
}

#[test]
fn the_runners_own_status_file_is_not_left_for_the_next_cycle_of_the_issue() {
    let (w, stand, _r) = launched("crash-cleared", |w| {
        died_pushed(w, &["rc=134", "work=2"]);
        w.open_pr("");
    });
    stand.denied_nothing(&w);
    assert!(!w.state().join("7.runner_exit").exists());
    assert!(!w.state().join("7.status").exists());
}

#[test]
fn a_step_name_over_the_bound_of_100_characters_is_no_step_of_a_run() {
    let long = "x".repeat(101);
    let (w, stand, r) = launched("crash-long", |w| {
        w.died(&["commit-pr", &long]);
        w.open_pr("");
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    stand.denied_nothing(&w);
    let said = stand.notes();
    lacks(&said, &long);
    has(&said, "Tehas cycle stopped without a pull request");
}

#[test]
fn the_step_tehas_work_saw_in_flight_is_said_as_its_own_word_not_the_runners() {
    let w = World::new("crash-timed");
    w.died(&[
        "explore",
        "plan",
        "develop",
        "timed-step",
        "rc=2",
        "work=2",
        "status=-",
    ]);
    w.work(
        r#"mkdir -p "$T_CYCLES" "$TEHAS_HOME/logs"
: >"$T_CYCLES/7.result.json"
echo '{"roles":[],"reason":"","reviewHeld":false}' >"$T_CYCLES/7.progress.json"
printf '3600 runner timed-step\n' >"$T_CYCLES/7.timed"
printf '%s\n' '3600' >"$T_CYCLES/7.runner_exit"
log=$TEHAS_HOME/logs/work-7-$(date -u +%y%m%d-%H%M%S).jsonl
printf '{"v":1,"kind":"step-started","event":{"step":"a-later-step"}}\n' >"$log"
exit 2"#,
    );
    let said = w.report_said();
    has(&said, "last step `timed-step` tehas work saw in flight");
    lacks(&said, "read from its run log");
    lacks(&said, "a-later-step");
}

#[test]
fn the_step_of_a_stalled_cycle_is_said_as_what_tehas_work_saw() {
    let w = World::new("crash-stalled");
    w.work(
        r#"mkdir -p "$T_CYCLES" "$TEHAS_HOME/logs"
: >"$T_CYCLES/7.result.json"
echo '{"roles":[],"reason":"","reviewHeld":false}' >"$T_CYCLES/7.progress.json"
printf '%s\n%s\n' 1800 stall-step >"$T_CYCLES/7.stalled"
printf '%s\n' '3600' >"$T_CYCLES/7.runner_exit"
exit 2"#,
    );
    let said = w.report_said();
    has(&said, "last step `stall-step` tehas work saw in flight");
    lacks(&said, "read from its run log");
}

#[test]
fn a_run_log_past_the_200_kb_tehas_reads_is_not_taken_for_a_clean_handoff() {
    let w = World::new("crash-big");
    // The commit-pr line of a big run may have gone at the cut, so such a
    // cycle is parked with the pull request named.
    died_pushed(&w, &[]);
    w.open_pr("");
    w.work(
        r#"mkdir -p "$T_CYCLES" "$TEHAS_HOME/logs"
: >"$T_CYCLES/7.result.json"
echo '{"roles":[],"reason":"","reviewHeld":false}' >"$T_CYCLES/7.progress.json"
printf '%s\n' '134' >"$T_CYCLES/7.runner_exit"
log=$TEHAS_HOME/logs/work-7-$(date -u +%y%m%d-%H%M%S).jsonl
head -c 210000 /dev/zero | tr '\0' 'y' | fold -w 100 | sed 's/.*/{"v":1,"kind":"log","message":"&"}/' >"$log"
for step in explore plan develop commit-pr feature/issue-7-installed; do
  printf '{"v":1,"kind":"step-started","event":{"step":"%s"}}\n' "$step" >>"$log"
done
exit 2"#,
    );
    let said = w.report_said();
    has(&said, "Tehas cycle stopped with pull request #347 open");
    has(
        &said,
        "Its branch has an open pull request: https://fake.test/acme/widget/c/347",
    );
    lacks(&said, "handed off with its pull request open");
    lacks(&said, "its review unfinished");
}

#[test]
fn the_table_of_a_run_whose_result_carries_no_usage_totals_the_rows_it_did_write() {
    let w = World::new("crash-rows");
    w.ended_no_usage_with_rows();
    w.open_pr("");
    let said = w.report_said();
    has(&said, "| planner | 2 | 3 | 7 | 1 | 0 |");
    has(&said, "| **total, all dispatches** | 3 | 5 | 10 | 5 | 5 |");
}

#[test]
fn a_row_with_a_word_in_place_of_one_of_its_counts_is_not_summed_into_the_totals() {
    let w = World::new("crash-sly");
    w.ended_no_usage_with_a_sly_row();
    w.open_pr("");
    let said = w.report_said();
    has(&said, "| planner | 2 | 0 | 7 | 0 | 0 |");
    has(&said, "| **total, all dispatches** | 0 | 0 | 0 | 0 | 0 |");
}

/// A run log of #7 named for `ago` seconds before now, of these steps.
fn run_log(w: &World, ago: i64, steps: &[&str]) {
    let iso = tehas_core::time::iso(tehas_core::time::now() - ago);
    // 2026-10-19T01:21:00Z is 261019-012100 in the name of a log.
    let digits: String = iso.chars().filter(char::is_ascii_digit).collect();
    let name = format!("work-7-{}-{}.jsonl", &digits[2..8], &digits[8..14]);
    let text: String = steps
        .iter()
        .map(|s| format!("{{\"v\":1,\"kind\":\"step-started\",\"issue\":7,\"event\":{{\"step\":\"{s}\"}}}}\n"))
        .collect();
    fs::write(w.home.join("logs").join(name), text).unwrap();
}

#[test]
fn a_runner_exit_and_a_status_of_an_earlier_cycle_are_not_this_cycles_end() {
    const DAY: i64 = 86400;
    let (w, stand, r) = launched("crash-earlier", |w| {
        // What a cycle killed outright before its report left: the notes go
        // when the next one takes the lock, before tehas work starts.
        let s = w.state();
        fs::create_dir_all(&s).unwrap();
        fs::write(s.join("7.runner_exit"), "134\n").unwrap();
        fs::write(s.join("7.status"), "killed\n").unwrap();
        fs::write(s.join("7.result.json"), "").unwrap();
        fs::write(
            s.join("7.progress.json"),
            "{\"roles\":[],\"reason\":\"\",\"reviewHeld\":false}\n",
        )
        .unwrap();
        run_log(w, 2 * DAY, &["lied-step", "commit-pr", BRANCH]);
        fs::create_dir_all(w.workdir()).unwrap();
        // This cycle's tehas work leaves no note of its own.
        w.touch("no-progress");
        w.work(r#"ls "$T_CYCLES" >"$T/calls/notes""#);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    stand.denied_nothing(&w);
    assert_eq!(stand.change_asks(), 0, "the list of a branch was asked");
    let said = stand.notes();
    has(&said, "Tehas cycle");
    lacks(&said, "lied-step");
    lacks(&said, "read from its run log");
    lacks(&said, "(runner exit 134)");
    lacks(&said, "handed off with its pull request open");
    let seen = w.calls("notes");
    for note in ["runner_exit", "status", "result.json", "progress.json"] {
        lacks(&seen, &format!("7.{note}"));
        assert!(!w.state().join(format!("7.{note}")).exists(), "{note}");
    }
}

#[test]
fn of_several_run_logs_of_the_issue_only_the_newest_is_read() {
    let (w, stand, r) = launched("crash-newest", |w| {
        died_pushed(w, &[]);
        // Two earlier logs, one a day old and one two days: the newest name
        // decides, and no step of the others is said.
        run_log(w, 86400, &["lied-step"]);
        run_log(w, 2 * 86400, &["another-lied-step"]);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    stand.denied_nothing(&w);
    assert!(
        stand.change_asks() > 0,
        "the branch's changes were not read"
    );
    let said = stand.notes();
    lacks(&said, "lied-step");
    // The one word of it that the record has too.
    has(
        &said,
        "last step `featureissue-7-install-sh-checks-instanc` read from its run log",
    );
    has(&said, "handed off with its pull request open");
}

/// A cycle of #7 launched on the ports' fake served: the setup first, then
/// the stand, then the run. What the report wrote is read off the world the
/// served site answered from, and every call it made is in its asked log.
fn launched(name: &str, setup: impl FnOnce(&mut World)) -> (World, Stand, common::Run) {
    let mut w = World::new(name);
    setup(&mut w);
    let stand = stand(&mut w, BRANCH);
    let r = w.run7();
    (w, stand, r)
}
