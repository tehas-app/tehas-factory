//! A cycle whose runner died and wrote no result. Its step comes from the
//! step-started lines of its run log, its pull request from GitHub, and the
//! report is a handoff whose review did not finish, not a park that offers a
//! clean retry. The runner's own status is named, not tehas work's.

mod common;

use common::{has, lacks, twin, World, PRS_ASKED};
use serde_json::Value;

/// The branch of #7 as pi-rukas names it: the step right after commit-pr in
/// the log of a run that reached it.
const BRANCH: &str = "feature/issue-7-install-sh-checks-instance-env";

/// The steps of a run that died after its push.
fn died_pushed(w: &World, more: &[&str]) {
    let mut words = vec!["explore", "plan", "develop", "commit-pr", BRANCH];
    words.extend_from_slice(more);
    w.died(&words);
}

#[test]
fn a_merged_pull_request_of_the_bot_on_that_branch_ends_the_cycle_as_merged_not_as_a_handoff() {
    let (_, _, said) = twin("crash-merged", |w| {
        died_pushed(w, &[]);
        w.merged_pr();
    });
    has(&said, "Tehas cycle ended: its pull request https://github.com/acme/widget/pull/9 was merged while the cycle ran");
    lacks(&said, "review unfinished");
}

#[test]
fn a_closed_pull_request_of_the_bot_on_that_branch_is_said_as_one_that_was_closed() {
    let (_, _, said) = twin("crash-closed", |w| {
        died_pushed(w, &[]);
        w.fx("pr.txt", "https://github.com/acme/widget/pull/347\n");
        w.fx("pr-state", "CLOSED\n");
    });
    has(&said, "was closed without being merged");
    lacks(&said, "review unfinished");
}

#[test]
fn a_step_after_commit_pr_that_is_no_branch_of_this_issue_asks_github_nothing() {
    let (w, _, said) = twin("crash-nobranch", |w| {
        // A step name of any other shape than a branch of this issue is a step.
        w.died(&["explore", "plan", "develop", "commit-pr", "lens-review"]);
    });
    lacks(&w.gh(), PRS_ASKED);
    has(&said, "Tehas cycle stopped without a pull request");
}

#[test]
fn a_pull_request_of_the_bot_that_names_another_issue_is_said_not_taken_as_this_cycles() {
    let (_, _, said) = twin("crash-other", |w| {
        died_pushed(w, &[]);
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
    });
    has(&said, "does not name this issue");
    has(&said, "Tehas cycle stopped without a pull request");
    lacks(&said, "review unfinished");
}

#[test]
fn a_run_whose_steps_stop_at_commit_pr_names_no_branch() {
    let (w, _, said) = twin("crash-atpush", |w| {
        // The push is the step after commit-pr: nothing was pushed.
        w.died(&["explore", "plan", "develop", "commit-pr"]);
        w.open_pr("");
    });
    lacks(&w.gh(), PRS_ASKED);
    has(&said, "Tehas cycle stopped without a pull request");
}

#[test]
fn a_run_whose_tehas_work_wrote_nothing_at_all_is_read_as_a_cycle_that_started_no_container() {
    let (w, _, said) = twin("crash-nothing", |w| {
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
    lacks(&said, "lied-step");
    lacks(&said, "read from its run log");
    has(&said, "Tehas cycle stopped without a pull request");
    lacks(&w.gh(), PRS_ASKED);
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
    w.fx("pr.txt", "https://github.com/acme/widget/pull/9\n");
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
    let (_, _, said) = twin("crash-killed-late", |w| {
        died_pushed(w, &["rc=137", "status=killed"]);
        w.open_pr("");
    });
    has(
        &said,
        "Tehas cycle handed off with its pull request open and its review unfinished",
    );
    has(&said, "killed");
    lacks(&said, "Retry with the issue text only");
}

#[test]
fn the_runners_own_status_file_is_not_left_for_the_next_cycle_of_the_issue() {
    let w = World::new("crash-cleared");
    died_pushed(&w, &["rc=134", "work=2"]);
    w.open_pr("");
    w.run7();
    assert!(!w.state().join("7.runner_exit").exists());
    assert!(!w.state().join("7.status").exists());
}

#[test]
fn a_step_name_over_the_bound_of_100_characters_is_no_step_of_a_run() {
    let long = "x".repeat(101);
    let (w, _, said) = twin("crash-long", |w| {
        w.died(&["commit-pr", &long]);
        w.open_pr("");
    });
    lacks(&said, &long);
    lacks(&w.gh(), PRS_ASKED);
    has(&said, "Tehas cycle stopped without a pull request");
}

#[test]
fn the_step_tehas_work_saw_in_flight_is_said_as_its_own_word_not_the_runners() {
    let (_, _, said) = twin("crash-timed", |w| {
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
    });
    has(&said, "last step `timed-step` tehas work saw in flight");
    lacks(&said, "read from its run log");
    lacks(&said, "a-later-step");
}

#[test]
fn the_step_of_a_stalled_cycle_is_said_as_what_tehas_work_saw() {
    let (_, _, said) = twin("crash-stalled", |w| {
        w.work(
            r#"mkdir -p "$T_CYCLES" "$TEHAS_HOME/logs"
: >"$T_CYCLES/7.result.json"
echo '{"roles":[],"reason":"","reviewHeld":false}' >"$T_CYCLES/7.progress.json"
printf '%s\n%s\n' 1800 stall-step >"$T_CYCLES/7.stalled"
printf '%s\n' '3600' >"$T_CYCLES/7.runner_exit"
exit 2"#,
        );
    });
    has(&said, "last step `stall-step` tehas work saw in flight");
    lacks(&said, "read from its run log");
}

#[test]
fn a_run_log_past_the_200_kb_tehas_reads_is_not_taken_for_a_clean_handoff() {
    let (_, _, said) = twin("crash-big", |w| {
        // The commit-pr line of a big run may have gone at the cut, so such a
        // cycle is parked with the pull request named.
        died_pushed(w, &[]);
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
    });
    has(&said, "Tehas cycle stopped with pull request #347 open");
    has(
        &said,
        "Its branch has an open pull request: https://github.com/acme/widget/pull/347",
    );
    lacks(&said, "handed off with its pull request open");
    lacks(&said, "its review unfinished");
}

#[test]
fn the_table_of_a_run_whose_result_carries_no_usage_totals_the_rows_it_did_write() {
    let (_, _, said) = twin("crash-rows", |w| {
        w.ended_no_usage_with_rows();
        w.open_pr("");
    });
    has(&said, "| planner | 2 | 3 | 7 | 1 | 0 |");
    has(&said, "| **total, all dispatches** | 3 | 5 | 10 | 5 | 5 |");
}

#[test]
fn a_row_with_a_word_in_place_of_one_of_its_counts_is_not_summed_into_the_totals() {
    let (_, _, said) = twin("crash-sly", |w| {
        w.ended_no_usage_with_a_sly_row();
        w.open_pr("");
    });
    has(&said, "| planner | 2 | 0 | 7 | 0 | 0 |");
    has(&said, "| **total, all dispatches** | 0 | 0 | 0 | 0 | 0 |");
}
