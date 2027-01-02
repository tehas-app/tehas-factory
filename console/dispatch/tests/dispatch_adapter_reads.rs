//! A whole poll on the adapter branch: the operator's site served from the
//! ports' fake over the dispatcher's own caller socket, and no gh to run.
//! The gh first on the PATH is the harness's denied one, which records each
//! run and fails, and the App's token program records what it is asked.

mod common;

use common::{
    credited_mark, epoch, has, lacks, pin_ready, ready_mark, Run, World, READY_MARK, READY_PIN,
};
use std::sync::{Arc, Mutex};
use tehas_adapter_api::serve::Served;
use tehas_adapter_api::sockets::Socket;
use tehas_core::home::{Home, State};
use tehas_ports::fake::{BoardOp, CodeHostOp, FakeSite, Fault, Faulty, Op, TicketsOp};
use tehas_ports::{
    Act, Actor, Caller, ChangeHappened, ChangeNo, Choice, Mark, MarkName, Mergeable, NotMergeable,
    Refusal, Scope, Site, State as PState, Write,
};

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
    // Served with the table's words and the store's id shape, as the landed
    // served laws do: the poll spells the mark words and the pin ids
    // through the kept site.
    let site = Arc::new(common::CleanIds::new(site)) as Arc<dyn tehas_ports::Site>;
    poll_on(&Served::temp(site).expect("the sockets bind"), repo, seed)
}

/// `poll_after` on a host already served.
fn poll_on(served: &Served, repo: &str, seed: impl FnOnce(&World)) -> (World, Run) {
    let w = world_on(served.dir(), repo, seed);
    let r = w.poll();
    (w, r)
}

/// The world of a poll whose adapter host's sockets are in `dir`.
fn world_on(dir: &std::path::Path, repo: &str, seed: impl FnOnce(&World)) -> World {
    let w = World::new("adapter-reads");
    seed(&w);
    w.home_file("libexec/tehas-adapter", "");
    let token = w.home.join("bin/tehasbot");
    std::fs::create_dir_all(token.parent().unwrap()).unwrap();
    tehas_core::testing::write_exe(
        &token,
        "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
    )
    .unwrap();
    w.env(
        tehas_adapter_api::operator::SOCK_DIR,
        &dir.to_string_lossy(),
    );
    w.env(tehas_core::features::TEST_VAR, "adapter");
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
    // The ready label by the id the site names it with.
    common::pin_ready(&w);
    w
}

/// The poll takes no signal of its own, so a stop ends it in the middle of a
/// wait for the adapter host, however long that may be.
#[test]
fn a_stop_ends_a_poll_that_waits_for_the_adapter_host_at_once() {
    use std::time::{Duration, Instant};
    let site = Arc::new(common::CleanIds::new(fake())) as Arc<dyn tehas_ports::Site>;
    let served = Served::temp(site).expect("the sockets bind");
    let hung = tehas_adapter_api::serve::Hung::on(served, Socket::Dispatch, "facts").unwrap();
    let w = world_on(hung.dir(), PROJECT, |_| {});
    let mut poll = w.poll_begun();
    let until = Instant::now() + Duration::from_secs(60);
    while hung.asked() == 0 && poll.try_wait().unwrap().is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    let said = || std::fs::read_to_string(w.t().join("poll.out")).unwrap();
    assert_eq!(hung.asked(), 1, "{}", said());
    let told = Instant::now();
    let pid = poll.id().to_string();
    let kill = std::process::Command::new("kill")
        .args(["-TERM", &pid])
        .status();
    assert!(kill.unwrap().success());
    poll.wait().unwrap();
    let took = told.elapsed();
    assert!(took < Duration::from_secs(3), "{took:?}\n{}", said());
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

/// Polls that cannot read the queue leave the health file as the last good
/// one wrote it: `tehas status` says since when none read it, with nobody
/// running health by hand, and the first poll that reads it again takes the
/// line away.
#[test]
fn status_says_since_when_no_poll_has_read_the_queue() {
    let world = tehas_ports::fake::World::new();
    let site = Faulty::new(FakeSite::new(&world))
        .on(Op::Board(BoardOp::OpenWork), Fault::Cut)
        .after(1)
        .times(3);
    let site = Arc::new(common::CleanIds::new(Arc::new(site))) as Arc<dyn Site>;
    let served = Served::temp(site).expect("the sockets bind");
    let w = world_on(served.dir(), PROJECT, |w| w.real_health());
    let factory = || {
        let out = w.sh("\"$T/front/bin/tehas\" status").out;
        let line = out.lines().find(|l| l.starts_with("factory "));
        line.unwrap_or_else(|| panic!("no factory line: {out}"))
            .to_string()
    };
    assert_eq!(w.poll().rc, 0);
    let good = factory();
    lacks(&good, "no poll has read the queue");
    // That poll is six minutes old.
    let file = Home::new(&w.home).live(tehas_core::home::Live::Health);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut health: serde_json::Value = serde_json::from_str(&text).unwrap();
    health["time"] = tehas_core::time::iso(tehas_core::time::now() - 360).into();
    std::fs::write(&file, health.to_string()).unwrap();
    for _ in 0..3 {
        lacks(&factory(), "no poll has read the queue");
        let r = w.poll();
        assert_eq!(r.rc, 1, "{}", r.out);
        has(&r.out, "close the ones that are done with");
    }
    // The polls stamped their failed calls by the tests' clock, which leads
    // the host's; status counts none from its future.
    w.host_caught_up();
    let said = factory();
    has(&said, "factory   warn: no poll has read the queue since ");
    has(&said, "The reason is in logs/dispatch.log. Failed calls of the adapter in the last 10 min: 3, the last: the adapter's answer could not be read.");
    assert_eq!(w.poll().rc, 0);
    lacks(&factory(), "no poll has read the queue");
}

/// Behind an industry that does not know the question of the queue, one poll
/// is enough for `tehas status`: the poll's log and the status name the cause
/// and the cure, each once, and neither says that the site is down.
#[test]
fn a_poll_whose_question_the_industry_does_not_know_says_so_once() {
    const WORDS: &str = "industry does not know a question of this release: update industry first";
    let world = tehas_ports::fake::World::new();
    let site = tehas_adapter_api::serve::not_knowing(
        Faulty::new(FakeSite::new(&world)),
        Op::Board(BoardOp::OpenWork),
    )
    .after(1);
    let site = Arc::new(common::CleanIds::new(Arc::new(site))) as Arc<dyn Site>;
    let served = Served::temp(site).expect("the sockets bind");
    let w = world_on(served.dir(), PROJECT, |w| w.real_health());
    assert_eq!(w.poll().rc, 0);
    let file = Home::new(&w.home).live(tehas_core::home::Live::Health);
    let text = std::fs::read_to_string(&file).unwrap();
    let mut health: serde_json::Value = serde_json::from_str(&text).unwrap();
    health["time"] = tehas_core::time::iso(tehas_core::time::now() - 360).into();
    std::fs::write(&file, health.to_string()).unwrap();
    let record = Home::new(&w.home).state(State::AdapterFailures);
    let kept = || std::fs::read_to_string(&record).unwrap_or_default();
    let before = kept();
    let r = w.poll();
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "of the queue could not be read: industry does not know the question",
    );
    assert_eq!(r.out.matches(WORDS).count(), 1, "{}", r.out);
    lacks(&r.out, "could not be reached");
    let kept = kept()[before.len()..].to_string();
    assert_eq!(kept.lines().count(), 1, "{kept}");
    has(&kept, WORDS);
    let out = w.sh("\"$T/front/bin/tehas\" status").out;
    let line = out.lines().find(|l| l.starts_with("factory "));
    has(line.unwrap_or(&out), WORDS);
}

/// An industry that knows the question of every open issue and not the one by
/// label: the poll reads its queue by the older one, and says once what to
/// update. That one names no label, so an issue without any is read too: its
/// title is seen while the changed issues cannot be read.
#[test]
fn a_queue_the_industry_cannot_ask_for_by_label_is_read_whole() {
    const WORDS: &str = "industry does not know a question of this release: update industry first";
    let world = tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Seven")
            .text("Words.")
            .mark(Mark::Act(tehas_ports::Act::Refine))
    });
    let world = world.ticket(8, |t| t.title("EPIC: Eight"));
    let site = tehas_adapter_api::serve::not_knowing(
        Faulty::new(FakeSite::new(&world)),
        Op::Board(BoardOp::OpenWork),
    )
    .times(1)
    .on(Op::Tickets(TicketsOp::Delta), Fault::Forbidden);
    let asked = site.clone();
    let site = Arc::new(common::CleanIds::new(Arc::new(site))) as Arc<dyn Site>;
    let served = Served::temp(site).expect("the sockets bind");
    let (_w, r) = poll_on(&served, PROJECT, |_| {});
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out.matches(WORDS).count(), 1, "{}", r.out);
    lacks(&r.out, "of the queue could not be read");
    let work = Op::Board(BoardOp::OpenWork);
    let questions = asked.asked().iter().filter(|c| c.op == work).count();
    assert_eq!(questions, 2, "the one by label, and the older one");
    let wrote = format!("{:?}", world.wrote());
    assert!(wrote.contains("Epic"), "{wrote}\n{}", r.out);
}

/// A dry poll labels nothing, so it keeps no place among the titles: the next
/// poll that may label still finds them.
#[test]
fn a_dry_poll_leaves_the_titles_to_the_next_poll() {
    let site = Arc::new(common::CleanIds::new(fake())) as Arc<dyn Site>;
    let served = Served::temp(site).expect("the sockets bind");
    let w = world_on(served.dir(), PROJECT, |_| {});
    let place = Home::new(&w.home).state(State::TitlesRead);
    let dry = w.dispatch(&["--dry-run"]);
    assert_eq!(dry.rc, 0, "{}", dry.out);
    assert!(!place.exists(), "{}", dry.out);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(place.exists(), "{}", r.out);
}

/// The times the poll asked this host's token command: one ask serves all.
fn token_asks(w: &World) -> usize {
    w.calls("tehasbot")
        .lines()
        .filter(|l| l.contains("adapter-token"))
        .count()
}

/// (a) and (b): a whole poll runs no gh and mints no App token of its
/// own: the token command of this host is asked once, the holder keeps it.
#[test]
fn a_poll_on_the_adapter_branch_runs_no_gh_and_asks_the_token_command_once() {
    let (w, r) = poll(fake(), PROJECT);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        !denied(&w).lines().any(|l| l.starts_with("gh ")),
        "gh was run: {}\n{}",
        denied(&w),
        r.out
    );
    assert_eq!(
        token_asks(&w),
        1,
        "one ask serves the lends: {}",
        w.calls("tehasbot")
    );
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

/// No byte of the token is in what a failed poll prints or keeps, whatever
/// failed: a read of the site, or the token command itself, which here says
/// the token in its own words.
#[test]
fn a_failed_poll_neither_prints_nor_keeps_the_token() {
    let token = format!("ghs_{}", "Ab3dE6gH9jK2".repeat(3));
    let gives = format!("echo '{token}'");
    let warns = format!("echo 'WARN: the key {token} is old' >&2; echo '{token}'");
    let fails = format!("echo 'the ask of {token} was refused' >&2; exit 1");
    let odd = format!("echo '{token}'; echo '{token}'; echo 'two of {token}' >&2");
    for command in [&gives, &warns, &fails, &odd] {
        for (op, fault) in [
            (Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable),
            (Op::Board(BoardOp::OpenWork), Fault::Cut),
            (Op::Board(BoardOp::OpenWork), Fault::SignedOut),
        ] {
            let site = Faulty::new(FakeSite::new(&tehas_ports::fake::World::new())).on(op, fault);
            let site = Arc::new(common::CleanIds::new(Arc::new(site))) as Arc<dyn Site>;
            let served = Served::temp(site).expect("the sockets bind");
            let w = world_on(served.dir(), PROJECT, |w| w.real_health());
            let asked = "printf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"";
            tehas_core::testing::write_exe(
                w.home.join("bin/tehasbot"),
                format!("#!/bin/sh\n{asked}\n{command}\n"),
            )
            .unwrap();
            let r = w.poll();
            assert_eq!(r.rc, 1, "{}", r.out);
            assert!(token_asks(&w) > 0, "the token was asked for: {command}");
            // A half of it tells as much as the whole.
            let part = &token[4..24];
            lacks(&r.out, part);
            for file in kept_files(&w.home) {
                let text = std::fs::read(&file).unwrap();
                let held = String::from_utf8_lossy(&text).contains(part);
                assert!(!held, "{} has the token: {command}", file.display());
            }
        }
    }
}

/// The files of the factory's home, but for the command that has the token.
fn kept_files(home: &std::path::Path) -> Vec<std::path::PathBuf> {
    let (mut dirs, mut files) = (vec![home.to_path_buf()], Vec::new());
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let kind = std::fs::symlink_metadata(&path).unwrap().file_type();
            if kind.is_dir() {
                dirs.push(path);
            } else if kind.is_file() && !path.ends_with("bin/tehasbot") {
                files.push(path);
            }
        }
    }
    assert!(files.len() > 3, "the home was looked through: {files:?}");
    files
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

/// A 1.x write a dead poll left, with no write for a port to read, is left
/// open with its line: it gates nothing and asks the site nothing, and the
/// rules decide from the issue as it is now.
#[test]
fn a_journal_row_of_no_write_is_left_open_with_its_line() {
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
    // The row gates nothing: the poll runs on and starts nothing.
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(w.started(), "");
    no_gh_ran(&w);
    // Its line is said each poll, with the way out for a person.
    has(&r.out, "the journal's action 1 (issue-close on #7");
    has(
        &r.out,
        "could not be settled: it was written by 1.x and no read of 2.2 tells whether it landed",
    );
    has(&r.out, "journal-settle --action 1 --made`");
    // The row asks the site nothing: no read is made for it.
    lacks(&r.out, "would read");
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
            .seeded(common::approved_event())
            .seeded(common::taken_event())
    });
    common::ready_known(&world);
    let rec = serde_json::json!({"issue": 7, "attempt": 1, "step": "push", "adapter": true,
        "host": true, "why": "a bad gateway", "at": tehas_core::time::now() - 60, "tries": [],
        "stopped": "", "said": false});
    let file = |w: &World| w.cycles_dir().join("7.end-failed.json");
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        w.env("TEHAS_BOT_LOGIN", "tehas-bot");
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
    assert_eq!(
        token_asks(&w),
        1,
        "one ask serves the lends: {}",
        w.calls("tehasbot")
    );
}

/// A push fault past its wait, with an issue to start: the poll starts the push
/// probe's unit and no issue. It mints nothing of the App for it and asks the
/// sandbox nothing itself, and the record on disk stands for the probe to end
/// or renew.
#[test]
fn an_aged_push_fault_starts_the_probe_and_the_poll_asks_the_sandbox_nothing() {
    let site = tehas_ports::fake::World::new();
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = site.ticket(7, |t| {
        t.title("Count")
            .text(common::WORDS)
            .mark(ready)
            .seeded(asked)
    });
    let at = tehas_core::time::iso(tehas_core::time::now() - 3600);
    let fault = format!(r#"{{"at":"{at}","login":"tehas-bot","line":"denied"}}"#);
    let file = |w: &World| Home::new(&w.home).state(State::PushFault);
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        pin_ready(w);
        std::fs::write(file(w), format!("{fault}\n")).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        token_asks(&w),
        1,
        "one ask serves the lends: {}",
        w.calls("tehasbot")
    );
    // Nothing is run in the sandbox: no push, and no question of an image that
    // no start is made for.
    let docker = w.calls(tehas_core::testing::DOCKER_BIN);
    assert!(!docker.lines().any(|l| l.starts_with("run ")), "{docker}");
    has(&w.calls("systemd-run"), "--unit tehas-push-probe");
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
    // The whole folder is this rig's: a bind that fails takes it away,
    // and `Served`'s own `Drop` ends it with everything still in it.
    let served = Served::start_with(&dir, move |_| {
        let site = Arc::new(Faulty::new(FakeSite::new(&world)));
        keep.lock().unwrap().push(site.clone());
        // The table's words and the store's id shape, as the landed served
        // laws serve them: the poll spells the mark words and the pin ids
        // through the kept site.
        Arc::new(common::CleanIds::new(site as Arc<dyn Site>)) as Arc<dyn Site>
    })
    .unwrap_or_else(|e| {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("the sockets bind: {e}");
    });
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

/// What a poll with nothing to do asks of the site: the open work, the
/// closed issues that still say running, the marks, the open pull requests
/// and the project's facts. Each of two settings adds one call, and so does
/// the console's own tidy at the poll's end, where a stand-in asks nothing.
/// `host/docs/contract.md` tells adopters these numbers: a call more here is
/// a call more of every host at every poll. Open issues that ask for nothing
/// add none, past the 25 that the GitHub plugin asks for at a time too: its
/// pages are requests inside one call. The count is the poll's own record. The fake's is no measure of it: it answers the check of the branch
/// in two steps, the head and then its runs.
#[test]
fn an_idle_poll_makes_six_calls_and_its_tidy_one() {
    let check = "TEHAS_BRANCH_CHECK=verify";
    let types = "TEHAS_ISSUE_TYPES=improvement=Task";
    let cases: [(&str, u64, &[&str], bool, u64); 8] = [
        ("idle-bare", 0, &[], false, 6),
        ("idle-check", 0, &[check], false, 7),
        ("idle-types", 0, &[types], false, 7),
        ("idle-both", 0, &[check, types], false, 8),
        ("idle-tidy", 0, &[], true, 7),
        ("idle-all", 0, &[check, types], true, 9),
        ("idle-25-open", 25, &[], false, 6),
        ("idle-26-open", 26, &[], false, 6),
    ];
    for (name, open, more, own_tidy, calls) in cases {
        let site = (1..=open).fold(
            tehas_ports::fake::World::new().kind(tehas_ports::Kind::Task),
            |w, n| w.ticket(n, |t| t.title("Asks for nothing").text("Words.")),
        );
        let (served, _) = served(site, name);
        let w = world_on(served.dir(), PROJECT, |_| {});
        let work = format!("TEHAS_WORK_REPO={}", w.checkout().display());
        let repo = format!("TEHAS_REPO={PROJECT}");
        w.slots(1, &[&[repo.as_str(), work.as_str()], more].concat());
        if own_tidy {
            // Beside the dispatcher, as an install has it.
            let console = w.t().join("dispatch/libexec/console");
            if !console.exists() {
                std::os::unix::fs::symlink(w.console(), &console).unwrap();
            }
            w.env("TEHAS_TIDY_CMD", "");
        }
        let r = w.poll();
        assert_eq!(r.rc, 0, "{name}: {}", r.out);
        assert_eq!(recorded(&w), Some(calls), "{name}: {}", r.out);
    }
}

/// A poll asks the site for the name of a mark once for its two maps each, the
/// words to the marks and the marks to the words, and not once for each issue
/// that carries it: 40 issues cost as many questions as one.
#[test]
fn the_name_of_a_mark_is_asked_for_once_however_many_issues_carry_it() {
    let asked = |issues: u64| {
        let site = (1..=issues).fold(tehas_ports::fake::World::new(), |w, n| {
            w.ticket(n, |t| {
                t.title("Marked")
                    .text("Words.")
                    .mark(Mark::Epic)
                    .mark(Mark::State(PState::Proposal))
                    .mark(Mark::Project(MarkName::new("bug").unwrap()))
            })
        });
        let site = Arc::new(common::CleanIds::new(Arc::new(FakeSite::new(&site))));
        let served = Served::temp(site.clone() as Arc<dyn Site>).expect("the sockets bind");
        let (_w, r) = poll_on(&served, PROJECT, |_| {});
        assert_eq!(r.rc, 0, "{}", r.out);
        let names = site.names.lock().unwrap().clone();
        assert!(names.contains(&Mark::Epic), "{names:?}");
        for mark in &names {
            let n = names.iter().filter(|m| *m == mark).count();
            assert!(n <= 2, "{issues} issues: {mark:?} asked for {n} times");
        }
        names.len()
    };
    assert_eq!(asked(1), asked(40));
}

/// The approval event of `login` on the ready mark: the event carries the
/// id the board answers the mark by, as the landed served laws seed it, so
/// the pins judge the label and find it the pinned one; the site still
/// answers no id for the account, so the application counts for nothing.
fn ready_applied(world: &tehas_ports::fake::World, login: &str) -> tehas_ports::TicketEvent {
    let ready = common::ready_mark(world);
    let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(ready));
    e.by = Some(world.account(login, tehas_ports::Realm::CodeHost));
    e.at = Some(tehas_ports::At::new(tehas_core::time::now() - 60));
    e.mark_id = Some(tehas_ports::MarkId::new(common::READY_PIN));
    e.event_id = Some(tehas_ports::EventId::new(format!("E-{login}")));
    e
}

/// A link that reconnects between two port calls of one poll loses none of
/// them: the mark an account not allowed applied is taken off after the
/// slow slice read, on a new connection. The next poll's record counts its
/// own calls alone.
#[test]
fn the_record_counts_the_calls_on_both_sides_of_a_reconnect() {
    let world = tehas_ports::fake::World::new();
    let e = ready_applied(&world, "alice");
    let ready = Mark::Act(Act::Approve);
    world
        .clone()
        .ticket(7, |t| t.title("Count").mark(ready).seeded(e));
    let (served, made) = served(world, "reconnect");
    let (w, r) = poll_on(&served, PROJECT, |w| {
        w.touch("slice-slow");
        w.env("TEHAS_SLICE_WAIT", "40");
        let pins = [(READY_MARK.to_string(), "LA_act_approve".to_string())];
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
/// too, on both sides of a link reconnect: the clear's reads before the slow
/// slice read and the auto finish's issue after it, with every write of the
/// poll, and its --gh is the whole of them.
#[test]
fn the_record_counts_the_new_reads_across_a_reconnect() {
    let world = tehas_ports::fake::World::new();
    let applied = ready_applied(&world, "alice");
    world
        .clone()
        .ticket(7, |t| {
            t.title("Count")
                .mark(Mark::Act(Act::Approve))
                .seeded(applied)
        })
        .ticket(9, |t| {
            t.title("Finish")
                .marked(Mark::State(tehas_ports::State::NeedsPerson), "alice")
                .seeded(common::approved_event())
                .seeded(common::taken_event())
        });
    let (served, made) = served(world, "new-reads");
    let (w, r) = poll_on(&served, PROJECT, |w| {
        w.touch("slice-slow");
        w.env("TEHAS_SLICE_WAIT", "40");
        let pins = [(READY_MARK.to_string(), "LA_act_approve".to_string())];
        tehas_core::label_pins::save(&w.home, &pins.into()).unwrap();
        w.env("TEHAS_BOT_LOGIN", "tehas-bot");
        w.stub("fake-finish", "echo https://example.test/pull/90");
        w.env("TEHAS_FINISH_CMD", "fake-finish");
        w.t_ended(9, "alice", "approved", &[]);
        std::fs::create_dir_all(w.cycles_dir()).unwrap();
        let rec = serde_json::json!({"issue": 9, "attempt": 1, "step": "push",
            "adapter": true, "host": true, "why": "a bad gateway",
            "at": tehas_core::time::now() - 60, "tries": [], "stopped": "", "said": false});
        std::fs::write(w.cycles_dir().join("9.end-failed.json"), format!("{rec}\n")).unwrap();
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    has(
        &r.out,
        "auto-finish #9: opened https://example.test/pull/90",
    );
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
    let rec = serde_json::json!({"issue": 7, "attempt": 1, "step": "push", "adapter": true,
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

/// The world of the refresh laws: issue 7 waits for a merge of pull request
/// 50, the bot's, which conflicts with the branch. `marked` carries the
/// refreshing mark on the pull request, applied by alice.
fn refresh_site(marked: bool) -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    common::ready_known(&world);
    let world = world.ticket(7, |t| {
        t.title("Count")
            .text(common::WORDS)
            .seeded(common::approved_event())
            .seeded(common::taken_event())
            .marked(Mark::State(PState::AwaitingMerge), "alice")
    });
    let world = world.change(50, "work-50", |c| {
        let c = c
            .closes(7)
            .author("tehas-bot")
            .merge_state(Mergeable::No(NotMergeable::Conflict));
        if marked {
            // The site's own word map answers `tehas:refreshing` as this
            // project's mark, as `Marks::word` does when a site spells the
            // state mark otherwise: the writer of the clear takes the mark
            // back through that map, so the pull request carries both.
            c.mark(Mark::State(PState::Refreshing))
                .mark(Mark::Project(MarkName::new("tehas:refreshing").unwrap()))
                .event(
                    "tehas-bot",
                    ChangeHappened::Marked(Mark::State(PState::Refreshing)),
                )
                .event(
                    "alice",
                    ChangeHappened::Marked(Mark::Project(
                        MarkName::new("tehas:refreshing").unwrap(),
                    )),
                )
        } else {
            c
        }
    });
    world.user_ids(common::uid).apps(&["tehas-bot"])
}

/// The request that `tehasbot refresh` wrote for #7, asking for pull request
/// 50 as it stood at the world's head of `work-50`.
fn ask_refresh(w: &World, head: &str) {
    w.home_file(
        Home::new(&w.home).refresh_request(7),
        &format!(
            r#"{{"at":"2026-10-17T09:00:00Z","pr":50,"head_sha":"{head}","base_sha":"cccccccccccccccccccccccccccccccccccccccc"}}"#
        ),
    );
}

/// The sandbox image's capabilities, as the built-in world's docker stub
/// answers them: its pi-rukas takes --continue-pr.
fn caps(w: &World) {
    w.fx(
        "caps.json",
        r#"{"verbs":{"work":{"flags":["--json","--timeout","--restart","--continue-pr"]}},"features":{"continuePr":true}}"#,
    );
}

/// The seed that makes the refresh of #7 due: alice approved the last cycle,
/// and tehasbot asked for a refresh.
fn seed_refresh(w: &World, head: &str) {
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    caps(w);
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    ask_refresh(w, head);
}

/// (a): a refresh of a due issue reads its pull request through the ports
/// with no gh to run: the pull request the ports answer starts the cycle,
/// and the request goes.
#[test]
fn the_pull_of_a_due_refresh_is_read_from_the_ports_and_starts() {
    let world = refresh_site(false);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        seed_refresh(w, &head)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(&r.out, "start #7 (refresh by alice)");
    assert_eq!(w.started(), "7 ");
    assert!(!Home::new(&w.home)
        .state(State::Refreshes)
        .join("7.json")
        .exists());
}

/// A due refresh whose pull request cannot be read waits with its request:
/// the ready issue beside it starts.
#[test]
fn a_refresh_whose_pull_request_cannot_be_read_waits_and_the_rest_start() {
    let site = refresh_site(false);
    let ready = ready_mark(&site);
    let asked = credited_mark(
        &site,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    let world = site
        .ticket(8, |t| {
            t.title("Next")
                .text(common::WORDS)
                .mark(ready)
                .seeded(asked)
        })
        .unread_item(50);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        seed_refresh(w, &head);
        pin_ready(w);
        // #7 awaits its merge, and is counted once.
        w.env("TEHAS_MAX_AWAITING", "2");
    });
    // The rest is decided, and the status says that a read was not made.
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "skip #7: it could not be read this poll (unreadable pull request #50: ",
    );
    assert_eq!(w.started(), "8 ", "{}", r.out);
    assert!(Home::new(&w.home)
        .state(State::Refreshes)
        .join("7.json")
        .exists());
}

/// (a) continued: a pull request the ports answer carries the refreshing
/// mark, so the refresh waits on the word of that mark: no gh, and no
/// second cycle.
#[test]
fn a_pull_request_already_being_refreshed_holds_with_no_gh() {
    let world = refresh_site(true);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        seed_refresh(w, &head)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(&r.out, "wait #7: pull request #50 carries tehas:refreshing");
    assert_eq!(w.started(), "");
}

/// (a) continued: the list of marked pull requests is read through the
/// board port: when it cannot answer, the clean-up says so once and the
/// poll goes on with no gh.
#[test]
fn a_refreshing_list_the_ports_cannot_answer_is_said_once() {
    let world = refresh_site(true);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let site =
        Faulty::new(FakeSite::new(&world)).on(Op::Board(BoardOp::OpenChanges), Fault::Unreachable);
    let (w, r) = poll_after(Arc::new(site), PROJECT, |w| seed_refresh(w, &head));
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(
        &r.out,
        "WARN: the pull requests marked tehas:refreshing could not be read, so no pull request is cleared of tehas:refreshing this poll",
    );
    assert_eq!(w.started(), "");
}

/// (b): the label events of a refreshing pull request answer from the code
/// host port: the reaper takes the mark off the one a person put on, with
/// with no gh and no label call of any kind.
#[test]
fn the_label_events_of_a_refreshing_pull_request_are_read_from_the_ports() {
    let world = refresh_site(true);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        w.env("TEHAS_BOT_LOGIN", "tehas-bot");
        caps(w);
        w.past(7, "alice", "approved", "2026-09-30T00:00:00Z", &[]);
        w.t_approve(
            7,
            "alice",
            "refresh",
            epoch("2026-10-01T00:00:00Z"),
            &["--refresh-pr", "50", "--refresh-head", &head],
        );
        w.t_started(7, None, &[]);
        w.hold(7);
        let _ = &head;
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    has(
        &r.out,
        "clear pull request #50: tehas:refreshing off, it was applied by 'alice', not by tehas",
    );
    // The writer takes the mark off as the site's word map names it: the
    // served answer spells the state mark with the project's table word, so
    // it is the state mark itself that comes off.
    assert!(
        w.writes_of(50).contains(&Write::UnmarkChange {
            no: ChangeNo::new(50).unwrap(),
            mark: Mark::State(tehas_ports::State::Refreshing),
        }),
        "{:?}",
        w.writes_of(50)
    );
    w.release();
}

/// (b) continued: when the code host port cannot give those events, as on a
/// pull request of more events than one answer holds, the poll cannot tell
/// who put the mark on: one line, the mark stays, and the poll goes on to
/// what another issue left here.
#[test]
fn the_events_a_refreshing_pull_request_owes_keep_the_mark_when_the_ports_refuse() {
    let world = refresh_site(true).ticket(9, |t| t.closed(tehas_ports::CloseReason::Done));
    let head = world.head("work-50").unwrap().as_str().to_string();
    let site =
        Faulty::new(FakeSite::new(&world)).on(Op::CodeHost(CodeHostOp::Activity), Fault::Cut);
    let (w, r) = poll_after(Arc::new(site), PROJECT, |w| {
        w.env("TEHAS_BOT_LOGIN", "tehas-bot");
        caps(w);
        w.past(9, "alice", "approved", "2026-09-30T00:00:00Z", &[]);
        w.past(7, "alice", "approved", "2026-09-30T00:00:00Z", &[]);
        w.t_approve(
            7,
            "alice",
            "refresh",
            epoch("2026-10-01T00:00:00Z"),
            &["--refresh-pr", "50", "--refresh-head", &head],
        );
        w.t_started(7, None, &[]);
        w.hold(7);
        ask_refresh(w, &head);
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
    let line =
        "WARN: the label events of #50 could not be read, so its mark of a refresh stays this poll";
    assert_eq!(r.out.matches(line).count(), 1, "{}", r.out);
    assert!(w.writes_of(50).is_empty(), "{:?}", w.writes_of(50));
    w.release();
}

/// The behind laws read issue 50, whose number pull request 50 also holds:
/// its events reach the page as a refreshing pull request's, and the guard
/// reads the issue's own whole history beside the last start. The pull
/// request merges clean, so the waiting refresh of #7 holds and no write
/// of this poll races the read.
fn behind_site() -> tehas_ports::fake::World {
    tehas_ports::fake::World::new()
        .ticket(7, |t| {
            t.title("Count")
                .text(common::WORDS)
                .marked(Mark::State(PState::AwaitingMerge), "alice")
        })
        .ticket(50, |t| {
            t.title("Fifty")
                .text(common::WORDS)
                .marked(Mark::Act(Act::Approve), "alice")
                .marked(Mark::Choice(Choice::Lean), "alice")
        })
        .change(50, "work-50", |c| {
            c.closes(7)
                .author("tehas-bot")
                .merge_state(Mergeable::Yes)
                .mark(Mark::State(PState::Refreshing))
                .event(
                    "tehas-bot",
                    ChangeHappened::Marked(Mark::State(PState::Refreshing)),
                )
                .event("alice", ChangeHappened::Marked(Mark::Act(Act::Approve)))
        })
}

/// The seed of the behind laws: the refresh request makes the list read,
/// and the list's answer carries the events the guard then finds cut.
fn seed_behind(w: &World, head: &str) {
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    caps(w);
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    w.past(50, "alice", "approved", "2026-10-05T00:00:00Z", &[]);
    let pins = [
        (READY_MARK.to_string(), "LA_act_approve".to_string()),
        ("tehas:lean".to_string(), "LA_choice_lean".to_string()),
    ];
    tehas_core::label_pins::save(&w.home, &pins.into()).unwrap();
    ask_refresh(w, head);
}

/// (b) continued: the events of an issue whose last start used a label
/// older than the page says are read whole through the tickets port, with
/// no gh.
#[test]
fn the_behind_events_of_an_issue_are_read_from_the_ports() {
    let world = behind_site();
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (w, r) = poll_after(Arc::new(FakeSite::new(&world)), PROJECT, |w| {
        seed_behind(w, &head)
    });
    assert_eq!(r.rc, 0, "{}", r.out);
    no_gh_ran(&w);
}

/// (b) continued: when the tickets port refuses that history, the poll ends
/// on the line the read of an issue's events ends on today, with no gh.
#[test]
fn the_behind_events_an_issue_owes_stop_the_poll_when_the_ports_refuse() {
    let world = behind_site();
    let head = world.head("work-50").unwrap().as_str().to_string();
    let site =
        Faulty::new(FakeSite::new(&world)).on(Op::Tickets(TicketsOp::History), Fault::Unreachable);
    let (w, r) = poll_after(Arc::new(site), PROJECT, |w| seed_behind(w, &head));
    assert_eq!(r.rc, 1, "{}", r.out);
    no_gh_ran(&w);
    // The issue's own unreadable events hold it: the held line names the
    // read that failed, as the built-in branch says it.
    has(
        &r.out,
        "skip #50: it could not be read this poll (the label events of #50 could not be read)",
    );
}

/// (c): the poll's record counts, as its gh calls, the port calls of the
/// refresh reads: the pull, the list and the events of the start above.
#[test]
fn the_record_counts_the_refresh_reads_among_the_port_calls() {
    let world = refresh_site(false);
    let head = world.head("work-50").unwrap().as_str().to_string();
    let (served, made) = served(world, "refresh-count");
    let (w, r) = poll_on(&served, PROJECT, |w| seed_refresh(w, &head));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "start #7 (refresh by alice)");
    no_gh_ran(&w);
    let n = polled(&made).iter().sum::<u64>();
    assert!(n > 0);
    assert_eq!(recorded(&w), Some(n), "{:?}", polled(&made));
}

/// The world of the writer laws: issue 7 carries the ready mark with an
/// application by an account whose recorded id the site does not answer,
/// so the clear of the mark owes the writer two writes: the mark off and
/// the say's note.
fn stranger_world() -> tehas_ports::fake::World {
    let world = tehas_ports::fake::World::new();
    let applied = ready_applied(&world, "alice");
    world.clone().ticket(7, |t| {
        t.title("Go")
            .text("Body.")
            .mark(Mark::Act(Act::Approve))
            .seeded(applied)
    })
}

/// The seed of the writer laws: the pins spell the ready mark as the
/// approval's, so the board's answer reads issue 7 as ready.
fn seed_stranger(w: &World) {
    let pins = [(READY_MARK.to_string(), "LA_act_approve".to_string())];
    tehas_core::label_pins::save(&w.home, &pins.into()).unwrap();
}

/// The served poll asks its writer through the ports: the two writes the
/// clear of a stranger's mark owes answer from the fake, no process named
/// gh runs, and the token is had from the token command alone.
#[test]
fn the_writes_of_a_served_clear_answer_from_the_fake() {
    let (w, r) = poll_after(
        Arc::new(FakeSite::new(&stranger_world())),
        PROJECT,
        seed_stranger,
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    lacks(&r.out, "failed");
    no_gh_ran(&w);
    assert_eq!(
        token_asks(&w),
        1,
        "one ask serves the lends: {}",
        w.calls("tehasbot")
    );
    assert_eq!(
        w.notes(7),
        1,
        "the clear's say posted its note through the ports"
    );
}

/// The record of a served poll counts the writer's calls among its gh:
/// what the fake answered, the clear's mark read and the two writes of
/// the clear among them, and not the processes started.
#[test]
fn the_record_counts_the_writers_calls_among_the_port_calls() {
    let (served, made) = served(stranger_world(), "writer-count");
    let (w, r) = poll_on(&served, PROJECT, seed_stranger);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    no_gh_ran(&w);
    let n = polled(&made).iter().sum::<u64>();
    assert!(n > 0);
    assert_eq!(recorded(&w), Some(n), "{:?}", polled(&made));
    // The writer's two writes reached the fake as its own answered calls.
    let sites = made.lock().unwrap();
    let notes: u32 = sites
        .iter()
        .map(|s| s.calls(Op::Tickets(TicketsOp::Note)))
        .sum();
    let unmarks: u32 = sites
        .iter()
        .map(|s| s.calls(Op::Tickets(TicketsOp::Unmark)))
        .sum();
    assert_eq!(notes, 1);
    assert_eq!(unmarks, 1);
    // And the record names them as the poll's writes, by kind.
    let shown: serde_json::Value = serde_json::from_str(&w.store(&["poll-show"]).out).unwrap();
    assert_eq!(shown["last"]["writes"], 2, "{shown}");
    assert_eq!(shown["last"]["kinds"]["label"], 1, "{shown}");
    assert_eq!(shown["last"]["kinds"]["comment"], 1, "{shown}");
}

/// A write the operator's site refuses reads as the refusal it is today:
/// the poll says the comment failed and goes on, nothing runs gh, and the
/// poll's token is the kept answer of the one ask of the token command.
#[test]
fn a_write_the_site_refuses_is_said_as_the_refusal_it_is_today() {
    let site = Faulty::new(FakeSite::new(&stranger_world())).on(
        Op::Tickets(TicketsOp::Note),
        Fault::Refused(Refusal::Unsupported),
    );
    let (w, r) = poll_after(Arc::new(site), PROJECT, seed_stranger);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, &format!("clear #7: {READY_MARK} off"));
    has(&r.out, "WARN: comment on #7 failed");
    no_gh_ran(&w);
    assert_eq!(
        token_asks(&w),
        1,
        "one ask serves the lends: {}",
        w.calls("tehasbot")
    );
}

/// A write no read can settle waits for a person: a lost merge whose change
/// was merged into another base, and a lost comment an outsider copied.
/// Either command of the poll's own line, typed as it is printed, settles
/// the row, and the next poll says nothing of it.
#[test]
fn a_person_settles_a_row_with_the_command_the_poll_prints() {
    use tehas_ports::fake;
    let merge = || {
        let site = fake::World::new()
            .named("acme/widget")
            .change(9, "work", |c| c.title("work"));
        site.push("next", "the next minor", fake::FACTORY);
        let head = site.head("work").unwrap();
        site.move_base(9, "next");
        site.merge_change(9, fake::FACTORY);
        let write = tehas_ports::Write::MergeAs {
            no: tehas_ports::ChangeNo::new(9).unwrap(),
            head,
            base: tehas_ports::Branch::new("main").unwrap(),
            how: tehas_ports::MergeHow::Squash,
            subject: None,
            drop_head: false,
        };
        (site, write, "change-merge-as on #9")
    };
    let copy = || {
        let site = fake::World::new()
            .named("acme/widget")
            .with_account(
                "outsider",
                tehas_ports::AccountKind::Bot,
                tehas_ports::Standing::None,
            )
            .ticket(7, |t| t.title("work"));
        site.set_now(tehas_ports::At::new(tehas_core::time::now()));
        site.add_comment(7, "outsider", "One.").unwrap();
        let note = tehas_ports::Write::TicketNote {
            ticket: tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
            body: tehas_ports::Body::Text("One.".into()),
            markers: vec![],
        };
        let kept = tehas_core::journal::kept(&note).unwrap();
        (site, kept, "comment-post on #7")
    };
    let cases: [&dyn Fn() -> (fake::World, tehas_ports::Write, &'static str); 2] = [&merge, &copy];
    for (case, how) in cases
        .iter()
        .flat_map(|c| [(c, "--made"), (c, "--not-made")])
    {
        let (site, write, names) = case();
        let (w, served) = common::served_world(&site, "row-by-hand", 1);
        let at = tehas_core::time::now() - 2000;
        let write = serde_json::to_string(&write).unwrap();
        let (poll, args) = (at.to_string(), r#"{"repo":"acme/widget"}"#);
        for call in [
            &["poll-begin"][..],
            &[
                "journal-record",
                "--poll",
                &poll,
                "--write",
                &write,
                "--args",
                args,
                "--before",
                &poll,
            ],
            &["journal-attempt", "--action", "1"],
            &["journal-settle", "--action", "1", "--result", "unknown"],
        ] {
            assert_eq!(w.store_at(at, call).rc, 0, "{call:?}");
        }
        let r = w.poll();
        has(&r.out, &format!("the journal's action 1 ({names}"));
        has(&r.out, "waits for a person");
        let typed = r.out.split('`').find(|c| c.ends_with(&format!(" {how}")));
        let ran = std::process::Command::new("bash")
            .args(["-c", typed.expect("the command")])
            .env_remove("TEHAS_HOME")
            .output()
            .unwrap();
        assert!(ran.status.success(), "{ran:?}");
        let r = w.poll();
        lacks(&r.out, "action 1 (");
        let open = w.store_ok(&["journal-open"]);
        assert_eq!(open["actions"], serde_json::json!([]));
        drop(served);
    }
}
