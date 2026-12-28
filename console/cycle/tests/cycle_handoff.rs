//! The runner's output, a handoff with or without a pull request, the park
//! comment and the usage posted. The reports draw on the ports' fake; the
//! cycles that ran are launched on the same fake served, with no gh on the
//! PATH.

mod common;

use common::{count_lines, has, issue_answer, lacks, through, World};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, Live};
use tehas_ports::fake::{Clock, CodeHostOp, FakeSite, Fault, Faulty, Op, World as FakeWorld};
use tehas_ports::{At, ChangeState, Refusal};

const PR9: &str = "https://fake.test/acme/widget/c/9";

fn pr9(w: &World) {
    w.fx("pr.txt", &format!("{PR9}\n"));
}

/// The lines of `text` that hold `needle`.
fn count_in(text: &str, needle: &str) -> usize {
    text.lines().filter(|l| l.contains(needle)).count()
}

/// A path beside the workspace: `<workdir><ext>`.
fn beside(w: &World, ext: &str) -> PathBuf {
    PathBuf::from(format!("{}{ext}", w.workdir().display()))
}

/// #7 and its merged change, as the served site holds them: a cycle of that
/// branch has ended as merged. The site's clock reads ahead of the host's,
/// so the end of the change counts as an end while the cycle ran.
fn merged_world(branch: &str) -> FakeWorld {
    let at = At::new(tehas_core::time::now() + 1200);
    FakeWorld::new()
        .on_clock(Clock::new(at))
        .ticket(7, |t| t.title("Install.sh checks the instance env"))
        .change(9, branch, |c| {
            c.body("Fixes #7").state(ChangeState::Merged {
                at,
                by: None,
                commit: None,
            })
        })
}

/// #7 and its open change on `branch`, as the served site holds them.
fn open_world(branch: &str) -> FakeWorld {
    FakeWorld::new()
        .ticket(7, |t| t.title("Install.sh checks the instance env"))
        .change(9, branch, |c| c.body("Fixes #7"))
}

/// Everything the site took from the launched report, one write per line.
fn dump(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .map(|x| format!("{:?}", x.what))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The cycles that ran: launched with the served fake answering their calls,
/// the recorder of a denial standing where the gh on the PATH would be.
fn serve(w: &mut World, world: &FakeWorld) -> (Served, Arc<Faulty<FakeSite>>) {
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(site.clone()).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    (served, site)
}

#[test]
fn a_cycle_that_never_ran_and_holds_no_approval_record_says_that_and_asks_for_a_fresh_one() {
    let w = World::new("ho-noappr");
    w.work("exit 4");
    let said = w.report_said();
    has(
        &said,
        "No approval of this start is recorded on this host: a fresh `tehas:ready` is needed.",
    );
    has(&said, "runner exit 4");
}

#[test]
fn an_images_directory_under_a_directory_tehas_work_did_not_mark_is_left_alone() {
    let mut w = World::new("ho-images-unmarked");
    w.ended("merged", "done", "feature/x", "");
    fs::create_dir_all(beside(&w, ".images")).unwrap();
    let (_served, _site) = serve(&mut w, &merged_world("feature/x"));
    w.run7();
    assert!(beside(&w, ".images").exists());
}

#[test]
fn a_state_directory_under_a_directory_tehas_work_did_not_mark_is_left_alone() {
    let mut w = World::new("ho-state-unmarked");
    w.ended("merged", "done", "feature/x", "");
    fs::create_dir_all(beside(&w, ".state/cache")).unwrap();
    let (_served, _site) = serve(&mut w, &merged_world("feature/x"));
    w.run7();
    assert!(beside(&w, ".state").exists());
}

#[test]
fn a_handoff_with_its_pull_request_open_and_no_cap_is_parked() {
    let w = World::new("ho-nocap");
    w.ended("handoff", "commit-pr", "feature/x", "-");
    pr9(&w);
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(&said, "The result names no cap, so it is not taken for a pull request that waits only for a merge.");
}

#[test]
fn a_review_whose_round_cap_left_findings_open_is_parked_though_its_cap_is_a_waiting_merge() {
    let w = World::new("ho-held");
    w.ended("handoff", "ci", "feature/x", "");
    w.progress(json!({"roles": [], "reason": "", "reviewHeld": true}));
    pr9(&w);
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(
        &said,
        "Its review ran out of rounds with findings still open",
    );
}

#[test]
fn a_waiting_merge_with_no_progress_to_read_is_parked() {
    let w = World::new("ho-noprog");
    w.ended("handoff", "ci", "feature/x", "");
    w.touch("no-progress");
    pr9(&w);
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(&said, "mark State(NeedsPerson)");
}

#[test]
fn an_issue_that_carries_needs_human_attention_at_the_end_is_not_also_labelled_awaiting_merge() {
    let w = World::new("ho-nha");
    w.ended("handoff", "ci", "feature/x", "");
    pr9(&w);
    w.fx(
        "issue-7.json",
        &issue_answer(7, r#"{"labels":[{"name":"needs-human-attention"}]}"#),
    );
    let said = w.report_said();
    lacks(&said, "State(AwaitingMerge)");
    has(&said, "mark State(NeedsPerson)");
}

// The runner is given PI_ENSEMBLE_HANDOFF_CHANNEL=host: it posts no handoff,
// and this is the one comment of the park.
#[test]
fn a_park_carries_pi_rukass_handoff_under_its_marker_cleaned_like_any_agents_words() {
    let w = World::new("ho-carries");
    w.ended("handoff", "develop", "feature/x", "verify-failed:develop");
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host", "body": "<!-- pi-rukas:handoff issue=7 cap=verify-failed:develop -->\n## Cap hit\n\n- [x] Retry from a clean start\n<!-- tehas:question kind=park issue=7 turn=1 -->\nask @someone"})
    });
    let said = w.report_said();
    // The park's question: one note, its markers beside it.
    let at = said.find("note: ").expect("no park question");
    let body = &said[at..];
    has(body, "markers: Park(blueprint=7 step=develop ");
    has(body, "Question(kind=Park blueprint=7 turn=1)");
    has(body, "note: <!-- pi-rukas:handoff issue=7 cap=verify-failed:develop -->\nTehas cycle stopped without a pull request");
    has(body, "The handoff of pi-rukas follows.");
    has(body, "## Cap hit");
    has(body, "- ☑ Retry from a clean start");
    has(body, "<\\!-- tehas:question kind=park issue=7 turn=1 -->");
    lacks(body, "@someone");
    assert_eq!(count_in(body, "pi-rukas:handoff"), 1);
    assert_eq!(
        count_lines(body, "- retry-text: Retry with the issue text only"),
        1
    );
    let ticked = regex::Regex::new(r"(?m)^- \[.\] Retry from a clean start").unwrap();
    assert_eq!(ticked.find_iter(body).count(), 0);
}

// #2637: pi-rukas's interactive command is said as what a person does here.
#[test]
fn a_park_s_handoff_names_no_work_command_a_host_cannot_run() {
    let w = World::new("ho-host-hint");
    w.ended("handoff", "develop", "feature/x", "verify-failed:develop");
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host", "body": "<!-- pi-rukas:handoff issue=7 cap=verify-failed:develop -->\n## Cap hit\n\nRun `/work 7 --restart --allow-protected .pi/verify-cmd` once it is right."})
    });
    let said = w.report_said();
    let at = said.find("note: ").expect("no park question");
    let body = &said[at..];
    has(body, "Question(kind=Park blueprint=7 turn=1)");
    lacks(body, "/work 7");
    lacks(body, "--allow-protected");
    has(body, "Make the change to `.pi/verify-cmd` yourself, since a cycle may not change a protected path, then reply `retry-text` to this comment once it is right.");
}

#[test]
fn a_waiting_merge_posts_pi_rukass_handoff_on_the_pull_request_with_the_usage() {
    let w = World::new("ho-merge-handoff");
    w.ended("handoff", "ci", "feature/x", "");
    w.entry(|e| {
        e["handoff"] = json!({"channel": "host", "body": "<!-- pi-rukas:handoff issue=7 cap=awaiting-human-merge -->\n## Ready to merge"})
    });
    pr9(&w);
    let said = w.report_said();
    has(&said, "mark State(AwaitingMerge)");
    has(&said, "change 9 comment: <!-- pi-rukas:handoff issue=7 cap=awaiting-human-merge -->\nTehas cycle for #7");
    has(&said, "## Ready to merge");
}

#[test]
fn a_cycle_that_reached_its_deadline_says_so_and_an_intent_park_says_its_reason() {
    let w = World::new("ho-deadline");
    w.ended("handoff", "lens-fix", "feature/x", "deadline");
    has(
        &w.report_said(),
        "It reached its deadline before the time limit and started no new step.",
    );
    for (reason, todo) in [
        ("too-large", " The issue is too large for one cycle: split it into smaller issues."),
        ("underspecified", " The issue does not say enough to build from: add a `## Acceptance criteria` section to it before you retry it."),
        ("premise-unsound", ""),
    ] {
        let w = World::new("ho-intent");
        w.ended("handoff", "explore", "", "intent-park");
        w.entry(|e| e["parkReason"] = json!(reason));
        w.fx("rc", "11\n");
        let said = w.report_said();
        has(&said, &format!("pi-rukas stopped on the cap `intent-park` (`{reason}`).{todo}"));
        if todo.is_empty() {
            lacks(&said, "split it into smaller issues");
            lacks(&said, "add a `## Acceptance criteria`");
        }
    }
}

#[test]
fn the_token_usage_per_role_is_posted_on_the_pull_request_with_the_results_totals() {
    let w = World::new("ho-usage");
    w.ended("handoff", "commit-pr", "feature/x", "");
    w.entry(|e| {
        e["usage"] = json!({"turns": 4, "input": 35, "output": 11, "cacheRead": 1, "dispatches": 3})
    });
    w.progress(json!({"roles": [{"role": "developer", "dispatches": 2, "turns": 3, "input": 30, "output": 10, "cacheRead": 1}], "reason": "", "reviewHeld": false}));
    pr9(&w);
    let said = w.report_said();
    has(&said, "| developer | 2 | 3 | 30 | 10 | 1 |");
    has(&said, "| **total, all dispatches** | 3 | 4 | 35 | 11 | 1 |");
}

/// A refresh's approval record, as the dispatcher writes it before the start:
/// it rests on the approval of an earlier start.
fn refresh_started(w: &mut World) {
    w.env("TEHAS_CYCLE_FROM", "unit");
    w.t_ended("alice", "approved", &[]);
    let head = "a".repeat(40);
    w.approve(
        "alice",
        "refresh",
        1_760_000_000,
        &["--refresh-pr", "9", "--refresh-head", &head],
    );
}

/// The write that takes the mark of a refresh off its pull request.
const REFRESH_UNMARK: &str = "change 9 unmark State(Refreshing)";

#[test]
fn a_cycle_that_is_no_refresh_leaves_the_labels_of_pull_requests_alone() {
    let mut w = World::new("ho-norefresh");
    w.ended("handoff", "commit-pr", "feature/x", "");
    let world = open_world("feature/x");
    let (_served, site) = serve(&mut w, &world);
    w.run7();
    let asked = site.asked();
    let unmarks = asked
        .iter()
        .filter(|a| matches!(a.op, Op::CodeHost(CodeHostOp::UnmarkChange)))
        .count();
    assert_eq!(unmarks, 0, "a label was taken off a change");
    let posted = dump(&world);
    lacks(&posted, "tehas:refreshing");
}

#[test]
fn a_mark_that_cannot_be_taken_off_is_said_after_the_three_tries_not_taken_as_gone() {
    // A site that will not take the mark off is asked three times, and the
    // mark is not taken for gone.
    let (w, applied, sent) = through("ho-unmark-fails-writes", refresh_started, |f| {
        Faulty::new(f).on(
            Op::CodeHost(CodeHostOp::UnmarkChange),
            Fault::Refused(Refusal::Invalid),
        )
    });
    assert_eq!(count_lines(&sent, REFRESH_UNMARK), 3);
    lacks(&applied, REFRESH_UNMARK);
    has(
        &w.report_log(),
        "WARN: label change on pull request #9 failed",
    );
}

#[test]
fn the_runners_output_is_in_the_issues_log() {
    let w = World::new("ho-log");
    w.work(r#"echo "from the runner"; echo "and its error stream" >&2"#);
    let r = w.run7();
    let log = fs::read_to_string(w.home.join("logs/dispatch-work-7.log")).unwrap();
    assert_eq!(log.trim_end(), "from the runner\nand its error stream");
    lacks(&r.out, "from the runner");
}

/// What the container alone read or wrote beside the workspace is gone at
/// every end, though the workspace of one that stopped is kept.
fn gone_at_every_end(name: &str, ext: &str, plant: impl Fn(&World)) {
    for (status, step) in [("handoff", "commit-pr"), ("aborted", "develop")] {
        let mut w = World::new(name);
        w.ended(status, step, "feature/x", "");
        w.mark_workspaces();
        plant(&w);
        let (_served, _site) = w.serves(&open_world("feature/x"));
        let r = w.run7();
        assert_eq!(r.rc, 0, "{status}: {}", r.out);
        assert!(!beside(&w, ext).exists(), "{status}");
        assert_eq!(w.workdir().exists(), status == "aborted", "{status}");
    }
}

#[test]
fn the_issues_images_are_gone_when_the_cycle_is_over_however_it_ended() {
    gone_at_every_end("ho-images", ".images", |w| {
        fs::create_dir_all(beside(w, ".images")).unwrap();
    });
}

#[test]
fn the_cycles_own_state_directory_is_gone_when_the_cycle_is_over_however_it_ended() {
    gone_at_every_end("ho-state", ".state", |w| {
        let st = beside(w, ".state");
        fs::create_dir_all(st.join("cache")).unwrap();
        fs::create_dir_all(st.join("memory")).unwrap();
        fs::write(st.join("memory/note.json"), "planted\n").unwrap();
    });
}

#[test]
fn a_runner_that_started_no_cycle_exit_4_is_parked_without_naming_a_cause_it_cannot_know() {
    let mut w = World::new("ho-exit4");
    w.work("exit 4");
    let world = open_world("feature/x");
    let _served = w.serves(&world);
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    let said = dump(&world);
    has(&said, "Tehas started no cycle: tehas work refused the start before its runner ran (runner exit 4). It refuses one, for example, when the issue changed after its approval, when the approval or the issue cannot be read, or when an image or file the issue links cannot be given to the cycle.");
    let (off, on) = (said.find("State(Running)"), said.find("State(NeedsPerson)"));
    assert!(
        on.is_some() && on < off,
        "the person's mark goes on first: {said}"
    );
    lacks(&said, "stopped without a pull request");
    // Exit 4 has many causes and only tehas work's own comment names which:
    // an edited body is not said to be an image that could not be given.
    lacks(&said, "could not be given to it");
    has(&r.out, "#7: tehas work refused the start before its runner ran (exit 4): the comment tehas work posted on the issue says why");
    let live = fs::read_to_string(Home::new(&w.home).live(Live::Running)).unwrap();
    let live: Value = serde_json::from_str(&live).unwrap();
    assert_eq!(
        live["last"]["statusText"],
        "the comment tehas work posted on the issue says why"
    );
}

#[test]
fn a_mark_the_pull_request_has_not_got_counts_as_gone_and_is_not_tried_again() {
    // That the site's own answer for a mark that is not there reads as done
    // is its adapter's to say; here the mark is off before the report.
    let mut w = World::new("ho-unmarked");
    refresh_started(&mut w);
    let (_served, site) = w.serves(&open_world("feature/x"));
    let r = w.run7();
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "WARN: label change on pull request #9");
    assert_eq!(site.calls(Op::CodeHost(CodeHostOp::UnmarkChange)), 1);
}
