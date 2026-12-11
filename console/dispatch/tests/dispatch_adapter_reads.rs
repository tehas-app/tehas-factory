//! A whole poll on the adapter branch: the operator's site served from the
//! ports' fake over the dispatcher's own caller socket, and no gh to run.
//! The gh first on the PATH is the harness's denied one, which records each
//! run and fails, and the App's token program records what it is asked.

mod common;

use common::{has, lacks, Run, World};
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State};
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
use tehas_ports::{Act, Mark, Site};

/// The name the fake's project has, which no case can change.
const PROJECT: &str = "fake/project";

/// One poll of `site` with `repo` as the setting, on the adapter branch.
/// The served site lives as long as the poll runs.
fn poll(site: Arc<dyn tehas_ports::Site>, repo: &str) -> (World, Run) {
    poll_after(site, repo, |_| {})
}

/// `poll`, with `seed` given the world first.
fn poll_after(
    site: Arc<dyn tehas_ports::Site>,
    repo: &str,
    seed: impl FnOnce(&World),
) -> (World, Run) {
    let w = World::new("adapter-reads");
    seed(&w);
    // No stub gh: the denied one is the first on the PATH.
    std::fs::remove_file(w.t().join("bin/gh")).unwrap();
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    let served = Served::temp(site).expect("the sockets bind");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    w.env(tehas_core::features::TEST_VAR, "adapter");
    w.env(tehas_core::features::GH_STUB_VAR, "");
    // The checkout is a clone of the setting, whatever the site names.
    let origin = format!("https://example.test/{repo}.git");
    let config = w.checkout().join(".git/config");
    let text = std::fs::read_to_string(&config).unwrap();
    let upstream = w.upstream().display().to_string();
    assert!(text.contains(&upstream), "{text}");
    std::fs::write(&config, text.replace(&upstream, &origin)).unwrap();
    w.slots(
        1,
        &[
            &format!("TEHAS_REPO={repo}"),
            &format!("TEHAS_WORK_REPO={}", w.checkout().display()),
        ],
    );
    let r = w.poll();
    drop(served);
    (w, r)
}

fn fake() -> Arc<dyn tehas_ports::Site> {
    Arc::new(FakeSite::new(&tehas_ports::fake::World::new()))
}

/// What the denied programs were asked, one run a line.
fn denied(w: &World) -> String {
    std::fs::read_to_string(w.t().join("denied")).unwrap_or_default()
}

/// No line of the denied programs is a run of gh.
fn no_gh_ran(w: &World) {
    let runs = denied(w);
    let ran = runs.lines().any(|l| l.starts_with("gh "));
    assert!(!ran, "gh ran: {runs}");
}

/// (a) and (b): a whole poll runs no gh and asks for no App token.
#[test]
fn a_poll_on_the_adapter_branch_runs_no_gh_and_asks_no_token() {
    let (w, r) = poll(fake(), PROJECT);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        !denied(&w).lines().any(|l| l.starts_with("gh ")),
        "gh was run: {}\n{}",
        denied(&w),
        r.out
    );
    lacks(&w.calls("tehasbot"), "github-token");
    lacks(&r.out, "the name of the repository could not be read");
}

/// (c): a name the code host cannot give stops the poll with the line of an
/// unreadable name.
#[test]
fn a_facts_read_that_fails_stops_the_poll_on_an_unreadable_name() {
    let site = Faulty::new(FakeSite::new(&tehas_ports::fake::World::new()))
        .on(Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable);
    let (w, r) = poll(Arc::new(site), PROJECT);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "ERROR: the name of the repository could not be read",
    );
    assert_eq!(w.started(), "");
    assert!(!denied(&w).lines().any(|l| l.starts_with("gh ")));
}

/// (d): a name that differs only in case is the same repository.
#[test]
fn a_name_that_differs_in_case_passes() {
    let (w, r) = poll(fake(), "Fake/Project");
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "is now");
    assert!(!denied(&w).lines().any(|l| l.starts_with("gh ")));
}

/// (e): a repository the code host names otherwise was renamed.
#[test]
fn a_renamed_repository_stops_the_poll_with_the_rename_line() {
    let (w, r) = poll(fake(), "acme/widget");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "ERROR: acme/widget is now fake/project on the code host: set TEHAS_REPO in ",
    );
    assert_eq!(w.started(), "");
    assert!(!denied(&w).lines().any(|l| l.starts_with("gh ")));
}

/// A 1.x write a dead poll left is read by the writer's own calls: on the
/// adapter branch they have no gh side, so the read runs nothing.
#[test]
fn a_journal_row_of_the_old_kind_is_settled_with_no_gh() {
    let (w, r) = poll_after(fake(), PROJECT, |w| {
        let at = w.row(&["poll-begin"])["at"].to_string();
        let at = at.trim_matches('"');
        let words = ["--kind", "label-add", "--issue", "7", "--args", "{}"];
        let rec = [
            &["journal-record", "--poll", at][..],
            &words,
            &["--before", at],
        ]
        .concat();
        assert_eq!(w.store(&rec).rc, 0);
        assert_eq!(w.store(&["journal-attempt", "--action", "1"]).rc, 0);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(&r.out, "the journal's action 1 (label-add on #7");
    // The line says why no read was made, not that a gh call failed.
    let why = "no gh where the site is the operator's (would read repos/fake/project/issues/7);";
    has(&r.out, why);
    lacks(&r.out, "issues/7 failed");
}

/// A push fault past its wait, with an issue to start: the probe would ask
/// the App for a cycle token, so on the adapter branch it is not run and
/// the fault holds as it is.
#[test]
fn an_aged_push_fault_is_held_and_no_probe_is_run() {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Count").marked(Mark::Act(Act::Approve), "alice")
    });
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let fault = format!(r#"{{"at":"{at}","login":"tehas-bot","line":"denied"}}"#);
    let file = |w: &World| Home::new(&w.home).state(State::PushFault);
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        std::fs::write(file(w), format!("{fault}\n")).unwrap();
        w.env("PI_ENSEMBLE_IMAGE", "tehas-sandbox:test");
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&w.calls("tehasbot"), "github-token");
    lacks(&w.calls(tehas_core::testing::DOCKER_BIN), "run");
    has(
        &r.out,
        "push probe: not run where the site is the operator's",
    );
    assert_eq!(w.started(), "");
    let kept = std::fs::read_to_string(file(&w)).unwrap();
    assert_eq!(kept.trim(), fault);
}

/// The poll's record counts, as its gh calls, the calls the operator's site
/// metered for the poll.
#[test]
fn the_record_counts_the_port_calls_of_the_poll() {
    let site = Arc::new(FakeSite::new(&tehas_ports::fake::World::new()));
    let (w, r) = poll(site.clone(), PROJECT);
    assert_eq!(r.rc, 0, "{}", r.out);
    let rows = site.meter();
    let polls = rows.iter().filter(|m| m.caller.as_str() == "poll");
    let n: u64 = polls.map(|m| u64::from(m.calls)).sum();
    assert!(n > 0, "{rows:?}");
    let shown: serde_json::Value = serde_json::from_str(&w.store(&["poll-show"]).out).unwrap();
    let gh = shown
        .pointer("/last/gh")
        .and_then(serde_json::Value::as_u64);
    assert_eq!(gh, Some(n), "{shown}");
}

/// A cycle's end fault due for the poll's own finish: its issue is read with
/// gh, which the adapter branch has not, so the record waits as it is and
/// nothing is finished or started.
#[test]
fn a_due_end_fault_waits_with_no_gh() {
    let rec = serde_json::json!({"issue": 7, "attempt": 1, "step": "push", "github": true,
        "host": true, "why": "a bad gateway", "at": tehas_core::time::now() - 60, "tries": [],
        "stopped": "", "said": false});
    let file = |w: &World| w.cycles_dir().join("7.end-failed.json");
    let (w, r) = poll_after(fake(), PROJECT, |w| {
        w.stub("fake-finish", "echo https://example.test/pull/90");
        w.env("TEHAS_FINISH_CMD", "fake-finish");
        w.t_ended(7, "alice", "approved", &[]);
        std::fs::create_dir_all(w.cycles_dir()).unwrap();
        std::fs::write(file(w), format!("{rec}\n")).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "auto-finish #7: waits: the issue could not be read");
    assert_eq!(w.calls("fake-finish"), "");
    assert_eq!(w.started(), "");
    let kept = std::fs::read_to_string(file(&w)).unwrap();
    assert_eq!(kept, format!("{rec}\n"));
    no_gh_ran(&w);
}

/// A name from the code host reaches the log with its control characters
/// cut, so it cannot forge a line of its own.
#[test]
fn a_name_with_control_characters_is_cut_in_the_rename_line() {
    let world = tehas_ports::fake::World::new().named("fake/x\n2026 INFO: forged\u{1b}[31m");
    let (_w, r) = poll(Arc::new(FakeSite::new(&world)), "acme/widget");
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "is now fake/x?2026 INFO: forged?[31m on the code host",
    );
    assert!(
        !r.out.lines().any(|l| l.starts_with("2026 INFO")),
        "{}",
        r.out
    );
    assert!(!r.out.contains('\u{1b}'), "{}", r.out);
}
