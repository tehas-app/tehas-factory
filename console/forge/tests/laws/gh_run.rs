//! The lines of the compatible face that read checks and runs.

use tehas_adapter_api::sockets::Port;
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::fake::World;
use tehas_ports::{self as p, CheckStatus, Conclusion, Mergeable, Outcome, Overall, Refusal, Took};

use crate::asks::{bad, good};
use crate::common::run_gh;
use crate::gh::{first, prints, stops, told, web};
use crate::gh_change::{branch, list};
use crate::gh_merge::{at, checks, one, summed, A, B, FAILED, PASSED};
use crate::listener::unasked;
use crate::served::Forge;

const CHANGES: &str = "code-host.changes";
const CHECKS: &str = "code-host.checks";
const RUNS: &str = "runs.recent";
const INCONSISTENT: &str = "unread inconsistent: the answer does not agree with itself";

const CANCELLED: CheckStatus = CheckStatus::Done(Conclusion::Cancelled);
const SKIPPED: CheckStatus = CheckStatus::Done(Conclusion::Skipped);
const UNKNOWN: CheckStatus = CheckStatus::Done(Conclusion::Unknown);

/// The status and the lines for these checks, and what is said beside them.
fn plain(all: &[CheckStatus]) -> (u8, String) {
    let answers = vec![one(at(A)), checks(all), one(at(A))];
    let (_, status, out, err) = told(&["pr", "checks", "7"], answers);
    let why = "the time, the address and the description of each check";
    assert_eq!(
        err,
        format!("gh: pr checks 7: left out: {why} (tehas-forge)\n")
    );
    (status, out)
}

#[test]
fn a_failed_check_ends_1_and_a_pending_one_8() {
    for (all, status, out) in [
        (&[PASSED, SKIPPED][..], 0, "c0\tpass\nc1\tskipping\n"),
        (&[PASSED, FAILED], 1, "c1\tfail\nc0\tpass\n"),
        (&[CheckStatus::Queued, FAILED], 1, "c1\tfail\nc0\tpending\n"),
        (&[PASSED, CheckStatus::Queued], 8, "c1\tpending\nc0\tpass\n"),
        (&[CheckStatus::Running], 8, "c0\tpending\n"),
        (&[PASSED, UNKNOWN], 8, "c1\tpending\nc0\tpass\n"),
        // gh tells a cancelled one as failed, and ends 0 for it.
        (&[CANCELLED], 0, "c0\tfail\n"),
    ] {
        assert_eq!(plain(all), (status, out.to_string()), "{all:?}");
    }
}

/// A read whose call the host does not serve ends 10 and prints nothing,
/// wherever in the line it comes: 1 and 8 are for checks that were read.
#[test]
fn a_read_that_is_not_served_ends_10() {
    let no = || Outcome::Refused(Refusal::Unsupported);
    let frame = || wire::reply(&Reply::Outcome(no(), None));
    for line in [
        "pr view 7 --json state",
        "pr view 7 --json comments",
        "pr view 7 --json reviews",
        "pr list --limit 5 --json number",
        "pr diff 7",
        "pr checks 7",
        "pr checks 7 --json bucket",
        "run list --branch b --limit 1 --json status",
        "run view 7 --json status",
        "issue view 7",
        "issue list --limit 5 --json number",
        "repo view --json nameWithOwner",
        "label list --limit 5 --json name",
    ] {
        let mut ends = vec![vec![frame()], vec![bad(no())]];
        if line.starts_with("pr checks") {
            ends.push(vec![one(at(A)), bad(no())]);
            ends.push(vec![one(at(A)), checks(&[FAILED]), bad(no())]);
        }
        for answers in ends {
            let args: Vec<&str> = line.split(' ').collect();
            let (_, status, out, err) = told(&args, answers);
            assert_eq!((status, out.as_str()), (10, ""), "{err}");
            let said =
                format!("gh: {line}: refused unsupported: not served by this host's adapter");
            assert!(err.starts_with(&said) && err.lines().count() == 1, "{err}");
        }
    }
}

#[test]
fn checks_as_json_have_ghs_words_and_end_0() {
    for (check, bucket, state) in [
        (PASSED, "pass", "SUCCESS"),
        (FAILED, "fail", "FAILURE"),
        (CANCELLED, "cancel", "CANCELLED"),
        (SKIPPED, "skipping", "SKIPPED"),
        (CheckStatus::Queued, "pending", "QUEUED"),
        (CheckStatus::Running, "pending", "IN_PROGRESS"),
    ] {
        prints(
            "pr checks 7 --json name,state,bucket",
            vec![one(at(A)), checks(&[check]), one(at(A))],
            &[CHANGES, CHECKS, CHANGES],
            &format!("[{{\"bucket\":\"{bucket}\",\"name\":\"c0\",\"state\":\"{state}\"}}]\n"),
        );
    }
    let args = ["pr", "checks", "7", "--json", "state,bucket"];
    let answers = vec![one(at(A)), checks(&[UNKNOWN]), one(at(A))];
    let (_, status, out, err) = told(&args, answers);
    assert_eq!((status, out.as_str()), (0, "[{\"bucket\":\"pending\"}]\n"));
    assert!(err.contains(": left out: the state of a check "), "{err}");
}

#[test]
fn checks_are_the_ones_of_the_head_or_none() {
    let line = "pr checks 7 --json bucket";
    prints(
        line,
        vec![
            one(at(A)),
            checks(&[PASSED]),
            one(at(B)),
            checks(&[FAILED]),
            one(at(B)),
        ],
        &[CHANGES, CHECKS, CHANGES, CHECKS, CHANGES],
        "[{\"bucket\":\"fail\"}]\n",
    );
    let mut moving = vec![one(at(A))];
    for head in [B, A, B] {
        moving.extend([checks(&[PASSED]), one(at(head))]);
    }
    let why = "unread: the head of the pull request moved each time its checks were read";
    stops(line, moving, why);
    let none = "not-found: no checks reported on the 'fix/x' branch";
    for line in [line, "pr checks 7"] {
        stops(line, vec![one(at(A)), checks(&[]), one(at(A))], none);
    }
    stops(
        line,
        vec![one(at(A)), summed(&[FAILED], Overall::Pass)],
        INCONSISTENT,
    );
    let gone = "not-found: not found, or not visible to this actor";
    stops(line, vec![one(at(A)), bad(Outcome::NotFound)], gone);
    stops(
        line,
        vec![one(at(A)), checks(&[PASSED]), list(vec![])],
        gone,
    );
}

#[test]
fn a_checks_name_makes_no_line_of_its_own() {
    let mut said = p::Checks::default();
    said.runs = vec![p::Check::new("a\nb\tpass\u{1b}[1m".to_string(), FAILED)];
    said.overall = Overall::Fail;
    let answers = vec![one(at(A)), good(said), one(at(A))];
    let (_, status, out, _) = told(&["pr", "checks", "7"], answers);
    assert_eq!(
        (status, out.as_str()),
        (1, "a\\nb\\tpass\\u{1b}[1m\tfail\n")
    );
}

fn run(id: u64, status: CheckStatus) -> p::Run {
    let commit = p::CommitId::new(A).unwrap();
    let mut run = p::Run::new(p::RunId::new(id).unwrap(), status, commit);
    run.branch = Some(branch("main"));
    run.link = Some(web(id));
    run
}

fn took(items: Vec<p::Run>, more: bool) -> Vec<u8> {
    let mut took = Took::default();
    (took.items, took.more) = (items, more);
    good(took)
}

const LIST: &str = "run list --branch main --limit 1 --json status,conclusion,databaseId,url";

#[test]
fn a_run_has_githubs_words() {
    for (status, said, end) in [
        (CheckStatus::Queued, "queued", ""),
        (CheckStatus::Running, "in_progress", ""),
        (PASSED, "completed", "success"),
        (FAILED, "completed", "failure"),
        (CANCELLED, "completed", "cancelled"),
        (SKIPPED, "completed", "skipped"),
    ] {
        prints(
            LIST,
            vec![took(vec![run(9, status)], true)],
            &[RUNS],
            &format!(
                "[{{\"conclusion\":\"{end}\",\"databaseId\":9,\"status\":\"{said}\",\"url\":\"https://example.test/9\"}}]\n"
            ),
        );
        prints(
            "run view 9 --json status,conclusion",
            vec![good(run(9, status))],
            &["runs.run"],
            &format!("{{\"conclusion\":\"{end}\",\"status\":\"{said}\"}}\n"),
        );
    }
    prints(LIST, vec![took(vec![], false)], &[RUNS], "[]\n");
}

/// Never told as a success, nor as one that has not ended.
#[test]
fn a_run_with_an_unknown_end_says_so() {
    let mut odd = run(9, UNKNOWN);
    odd.link = None;
    let args: Vec<&str> = LIST.split(' ').collect();
    let (_, status, out, err) = told(&args, vec![took(vec![odd], false)]);
    assert_eq!(
        (status, out.as_str()),
        (0, "[{\"databaseId\":9,\"status\":\"completed\"}]\n")
    );
    let why = "the conclusion of a run that the adapter has no word for; url, where the adapter gives no address of a run";
    assert!(
        err.ends_with(&format!(": left out: {why} (tehas-forge)\n")),
        "{err}"
    );
}

#[test]
fn the_runs_asked_are_the_branchs_newest_and_no_others_are_told() {
    let filter = p::RunFilter {
        branch: Some(branch("main")),
        ..p::RunFilter::default()
    };
    let args: Vec<&str> = LIST.split(' ').collect();
    let sent = (Port::Runs, "recent", (filter, std::num::NonZeroU32::MIN));
    first(&args, took(vec![], false), sent);
    let mut other = run(9, PASSED);
    other.branch = Some(branch("other"));
    let two = vec![run(9, PASSED), run(8, PASSED)];
    for answer in [
        took(vec![other], false),
        took(two, true),
        took(vec![], true),
    ] {
        stops(LIST, vec![answer], INCONSISTENT);
    }
    let line = "run view 9 --json status";
    stops(line, vec![good(run(8, PASSED))], INCONSISTENT);
}

#[test]
fn a_line_beside_the_checks_and_runs_is_refused() {
    for line in [
        "pr checks",
        "pr checks 7 --watch",
        "pr checks 7 --required",
        "pr checks 7 --json name,link",
        "run list --limit 1 --json status",
        "run list --branch main --json status",
        "run list --branch main --limit 2 --json status",
        "run list --branch main --limit 1",
        "run list --branch a..b --limit 1 --json status",
        "run list --branch main --limit 1 --json headSha",
        "run view 9",
        "run view 0 --json status",
        "run view 9 --json url",
        "run view 9 --log-failed",
    ] {
        let args: Vec<&str> = line.split(' ').collect();
        unasked(|sock| {
            let (status, out, _) = run_gh(sock, &args);
            assert_eq!((status, out.as_str()), (64, ""), "{line}");
        });
    }
}

#[test]
fn checks_and_runs_through_a_supervisor() {
    let world = World::new()
        .named("acme/widget")
        .change(7, "fix/x", |c| c.merge_state(Mergeable::Yes));
    let head = world.head("fix/x").unwrap();
    let world = world
        .check(&head, p::Check::new("ci".to_string(), CheckStatus::Running))
        .workflow_run(run(9, FAILED));
    let forge = Forge::on(&world);
    let (status, out, _) = run_gh(&forge.sock, &["pr", "checks", "7"]);
    assert_eq!((status, out.as_str()), (8, "ci\tpending\n"));
    let args: Vec<&str> = LIST.split(' ').collect();
    let rows: serde_json::Value = serde_json::from_str(&forge.gh(&args)).unwrap();
    assert_eq!(rows[0]["databaseId"], 9);
    let view = forge.gh(&["run", "view", "9", "--json", "conclusion"]);
    assert_eq!(view, "{\"conclusion\":\"failure\"}\n");
}
