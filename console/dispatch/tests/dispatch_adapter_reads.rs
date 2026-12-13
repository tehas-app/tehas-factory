//! A whole poll on the adapter branch: the operator's site served from the
//! ports' fake over the dispatcher's own caller socket, and no gh to run.
//! The gh first on the PATH is the harness's denied one, which records each
//! run and fails, and the App's token program records what it is asked.

mod common;

use common::{has, lacks, Run, World, READY_MARK};
use std::sync::{Arc, Mutex};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Socket;
use tehas_core::home::{Home, State};
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
use tehas_ports::{Act, Actor, Caller, Mark, Scope, Site};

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
    poll_on(&Served::temp(site).expect("the sockets bind"), repo, seed)
}

/// `poll_after` on a host already served.
fn poll_on(served: &Served, repo: &str, seed: impl FnOnce(&World)) -> (World, Run) {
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

/// A 1.x write a dead poll left, of a kind no port read answers, is read by
/// the writer's own calls: on the adapter branch they have no gh side, so
/// the read runs nothing and says only that.
#[test]
fn a_journal_row_of_no_port_kind_is_refused_with_no_gh() {
    let (w, r) = poll_after(fake(), PROJECT, |w| {
        let at = w.row(&["poll-begin"])["at"].to_string();
        let at = at.trim_matches('"');
        let words = ["--kind", "issue-close", "--issue", "7", "--args", "{}"];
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
    has(&r.out, "the journal's action 1 (issue-close on #7");
    // The line says why no read was made, not that a gh call failed.
    let why = "no gh where the site is the operator's (would read repos/fake/project/issues/7);";
    has(&r.out, why);
    lacks(&r.out, "issues/7 failed");
}

/// The due auto finish of a cycle that died on GitHub's side reads its issue
/// through the tickets port: the parked mark answers from the site, the
/// finish runs, and nothing named gh ran.
#[test]
fn a_due_auto_finish_reads_its_issue_through_the_tickets_port() {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Done")
            .marked(Mark::State(tehas_ports::State::NeedsPerson), "alice")
    });
    let rec = serde_json::json!({"issue": 7, "attempt": 1, "step": "push", "github": true,
        "host": true, "why": "a bad gateway", "at": tehas_core::time::now() - 60, "tries": [],
        "stopped": "", "said": false});
    let file = |w: &World| w.cycles_dir().join("7.end-failed.json");
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        w.stub("fake-finish", "echo https://example.test/pull/90");
        w.env("TEHAS_FINISH_CMD", "fake-finish");
        w.t_ended(7, "alice", "approved", &[]);
        std::fs::create_dir_all(w.cycles_dir()).unwrap();
        std::fs::write(file(w), format!("{rec}\n")).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "auto-finish #7: opened https://example.test/pull/90, try 1 of 3",
    );
    has(&w.calls("fake-finish"), "finish 7 ");
    assert!(!file(&w).exists(), "the record of a finished cycle is kept");
    lacks(&r.out, "the issue could not be read");
    no_gh_ran(&w);
    lacks(&w.calls("tehasbot"), "github-token");
}

/// A 1.x label row and a 1.x comment row of the journal settle from the
/// ports: the marks answer the label read and the notes the comment read,
/// with no gh run.
#[test]
fn a_label_row_and_a_comment_row_settle_through_the_ports() {
    let body = "the text this poll means to post";
    let sum = tehas_core::sum::sha256_hex(body.as_bytes());
    let note_at = tehas_ports::At::new(tehas_core::time::now());
    let world = tehas_ports::fake::World::new()
        .same_item_notes()
        .ticket(7, |t| {
            t.title("Seven")
                .mark(Mark::State(tehas_ports::State::Running))
                .note(81, "tehas-bot", note_at, body)
        });
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        let at = w.row(&["poll-begin"])["at"].to_string();
        let at = at.trim_matches('"');
        let words = [
            "--kind",
            "label-add",
            "--issue",
            "7",
            "--args",
            r#"{"gh":["issue","edit","7","--add-label","state:running"]}"#,
        ];
        let rec = [
            &["journal-record", "--poll", at][..],
            &words,
            &["--before", at],
        ]
        .concat();
        assert_eq!(w.store(&rec).rc, 0);
        assert_eq!(w.store(&["journal-attempt", "--action", "1"]).rc, 0);
        let words = [
            "--kind",
            "comment-post",
            "--issue",
            "7",
            "--args",
            &format!(r#"{{"input":{{"sha256":"{sum}"}}}}"#),
        ];
        let rec = [
            &["journal-record", "--poll", at][..],
            &words,
            &["--before", at],
        ]
        .concat();
        assert_eq!(w.store(&rec).rc, 0);
        assert_eq!(w.store(&["journal-attempt", "--action", "2"]).rc, 0);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(&r.out, "journal: action 1 (label-add on #7");
    has(&r.out, "journal: action 2 (comment-post on #7");
    lacks(&r.out, "could not be settled");
    lacks(&r.out, "did not happen");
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

/// The sites the host made, one a connection, as the adapter host does.
type Made = Arc<Mutex<Vec<Arc<Faulty<FakeSite>>>>>;

/// `world` served with a site for each connection, and the sites made.
fn served(world: tehas_ports::fake::World, name: &str) -> (Served, Made) {
    let made: Made = Arc::default();
    let dir = std::env::temp_dir().join(format!("ad-{}-{name}", std::process::id()));
    std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
        .create(&dir)
        .unwrap();
    let keep = made.clone();
    let served = Served::start_with(&dir, move |_| {
        let site = Arc::new(Faulty::new(FakeSite::new(&world)));
        keep.lock().unwrap().push(site.clone());
        site as Arc<dyn Site>
    })
    .unwrap();
    (served, made)
}

/// The port calls each site made took, one count a site. A call of the
/// host's board is one, however many reads its join makes.
fn polled(made: &Made) -> Vec<u64> {
    let sites = made.lock().unwrap();
    sites.iter().map(|s| u64::from(s.requests())).collect()
}

/// The gh count of the last poll's record.
fn recorded(w: &World) -> Option<u64> {
    let shown: serde_json::Value = serde_json::from_str(&w.store(&["poll-show"]).out).unwrap();
    shown
        .pointer("/last/gh")
        .and_then(serde_json::Value::as_u64)
}

/// The poll's record counts, as its gh calls, the port calls it made: the
/// hung slice read keeps the link quiet past its reconnect inside the
/// poll, and calls of the same caller before the poll are not its own.
#[test]
fn the_record_counts_the_port_calls_of_the_poll() {
    let (served, made) = served(tehas_ports::fake::World::new(), "count");
    let by = Actor::Ours(Scope::Full);
    let site = served.site(Socket::Dispatch);
    let mut host = site.code_host(&by, Caller::new("poll")).unwrap();
    for _ in 0..3 {
        host.facts().unwrap();
    }
    assert_eq!(polled(&made), [3]);
    let (w, r) = poll_on(&served, PROJECT, |w| {
        w.touch("slice-hangs");
        w.env("TEHAS_SLICE_WAIT", "40");
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    let n = polled(&made).iter().sum::<u64>() - 3;
    assert!(n > 0);
    assert_eq!(recorded(&w), Some(n));
}

/// A link that reconnects between two port calls of one poll loses none of
/// them: the mark an account not allowed applied is taken off after the
/// slow slice read, on a new connection. The next poll's record counts its
/// own calls alone.
#[test]
fn the_record_counts_the_calls_on_both_sides_of_a_reconnect() {
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Count").marked(Mark::Act(Act::Approve), "alice")
    });
    let (served, made) = served(world, "reconnect");
    let (w, r) = poll_on(&served, PROJECT, |w| {
        w.touch("slice-slow");
        w.env("TEHAS_SLICE_WAIT", "40");
        let pins = [(READY_MARK.to_string(), "LA_act:approve".to_string())];
        tehas_core::label_pins::save(&w.home, &pins.into()).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    let sites = polled(&made);
    assert!(sites.iter().filter(|n| **n > 0).count() > 1, "{sites:?}");
    let n = sites.iter().sum::<u64>();
    assert!(n > 0);
    assert_eq!(recorded(&w), Some(n), "{sites:?}");
    assert_eq!(w.poll().rc, 0);
    let next = polled(&made).iter().sum::<u64>() - n;
    assert!(next > 0);
    assert_eq!(recorded(&w), Some(next));
}

/// The record of one poll counts every port call it made for its new reads
/// too, on both sides of a link reconnect: the settle's rows before the slow
/// slice read and the auto finish's issue after it, with every write of the
/// poll, and its --gh is the whole of them.
#[test]
fn the_record_counts_the_new_reads_across_a_reconnect() {
    let body = "what the dead poll meant to post";
    let sum = tehas_core::sum::sha256_hex(body.as_bytes());
    let note_at = tehas_ports::At::new(tehas_core::time::now());
    let world = tehas_ports::fake::World::new()
        .same_item_notes()
        .ticket(7, |t| {
            t.title("Count").marked(Mark::Act(Act::Approve), "alice")
        })
        .ticket(8, |t| {
            t.title("Labels")
                .mark(Mark::State(tehas_ports::State::Running))
        })
        .ticket(9, |t| {
            t.title("Finish")
                .marked(Mark::State(tehas_ports::State::NeedsPerson), "alice")
                .note(91, "tehas-bot", note_at, body)
        });
    let (served, made) = served(world, "new-reads");
    let (w, r) = poll_on(&served, PROJECT, |w| {
        w.touch("slice-slow");
        w.env("TEHAS_SLICE_WAIT", "40");
        let pins = [(READY_MARK.to_string(), "LA_act:approve".to_string())];
        tehas_core::label_pins::save(&w.home, &pins.into()).unwrap();
        w.stub("fake-finish", "echo https://example.test/pull/90");
        w.env("TEHAS_FINISH_CMD", "fake-finish");
        w.t_ended(9, "alice", "approved", &[]);
        std::fs::create_dir_all(w.cycles_dir()).unwrap();
        let rec = serde_json::json!({"issue": 9, "attempt": 1, "step": "push",
            "github": true, "host": true, "why": "a bad gateway",
            "at": tehas_core::time::now() - 60, "tries": [], "stopped": "", "said": false});
        std::fs::write(w.cycles_dir().join("9.end-failed.json"), format!("{rec}\n")).unwrap();
        let at = w.row(&["poll-begin"])["at"].to_string();
        let at = at.trim_matches('"');
        let words = [
            "--kind",
            "label-add",
            "--issue",
            "8",
            "--args",
            r#"{"gh":["issue","edit","8","--add-label","state:running"]}"#,
        ];
        let rec = [
            &["journal-record", "--poll", at][..],
            &words,
            &["--before", at],
        ]
        .concat();
        assert_eq!(w.store(&rec).rc, 0);
        assert_eq!(w.store(&["journal-attempt", "--action", "1"]).rc, 0);
        let words = [
            "--kind",
            "comment-post",
            "--issue",
            "9",
            "--args",
            &format!(r#"{{"input":{{"sha256":"{sum}"}}}}"#),
        ];
        let rec = [
            &["journal-record", "--poll", at][..],
            &words,
            &["--before", at],
        ]
        .concat();
        assert_eq!(w.store(&rec).rc, 0);
        assert_eq!(w.store(&["journal-attempt", "--action", "2"]).rc, 0);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    has(
        &r.out,
        "auto-finish #9: opened https://example.test/pull/90",
    );
    has(&r.out, "journal: action 1 (label-add on #8");
    has(&r.out, "journal: action 2 (comment-post on #9");
    let sites = polled(&made);
    assert!(sites.iter().filter(|n| **n > 0).count() > 1, "{sites:?}");
    let n = sites.iter().sum::<u64>();
    assert!(n > 0);
    assert_eq!(recorded(&w), Some(n), "{sites:?}");
    no_gh_ran(&w);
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
