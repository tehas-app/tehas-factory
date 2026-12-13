//! The `git.*` host functions of the operator, each run as a plugin runs:
//! a WAT component (`tests/git_laws/probe.wat`) calls the world's imports
//! through the canonical ABI into `tehas_operator::add_git`, onto the
//! run's channel to core (`tehas_operator::CoreChannel`). Core's end is
//! either the core's own (`tehas_core::plugin::channel::serve` over
//! `tehas_core::plugin::gitcall::respond`, on a clone made here) or a
//! scripted one that records every frame it is sent and answers as a law
//! asks, a hostile one too. One law for each row forwarded and answered,
//! for each of the seven named errors, for the deadline, for a channel
//! the core breaks, and for the left-out rules at every commit; a call
//! the rules stop is never written to the channel.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tehas_core::plugin::channel::{
    read_frame, serve, Answer, Broken, Call, ErrorName, Frame, Reply, Request, LOG_MAX,
};
use tehas_core::plugin::gitcall;
use tehas_core::plugin::narrow::Rules;
use tehas_core::testing::GIT_BIN;
use tehas_operator::{
    add_git, CoreChannel, Ended, Exports, Imports, Limits, Operator, GIT_CALL, HOST_CALLS,
};
use tehas_plugin_api::bindings::tehas::plugin::git::{
    Change, ChangeKind, Commit, ObjectKind, TreeEntry,
};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grant, Grants};
use tehas_plugin_api::host::Host;
use wasmtime::component::Component;

#[path = "git_laws/programs.rs"]
mod programs;
#[path = "git_laws/status.rs"]
mod status_laws;

/// The bytes of every left-out file of the clone: never in an answer.
const SECRET: &str = "OUTSIDE-SECRET";

/// A hash of the right shape that names nothing in particular.
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

type Probe<'a> = Exports<'a, Host<CoreChannel>>;

/// One run of the probe over this channel and these grants.
fn run<R>(
    channel: CoreChannel,
    grants: Vec<Grant>,
    limits: Limits,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let grants = Grants::new(grants);
    let budget = Budget::new(&grants);
    run_with(channel, grants, budget, limits, body)
}

/// One run of the probe over this channel, its host made from these
/// grants and this budget.
fn run_with<R>(
    channel: CoreChannel,
    grants: Grants,
    budget: Budget,
    limits: Limits,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> Result<R, Ended> {
    let operator = Operator::new(1).expect("an operator");
    let component = Component::new(operator.engine(), include_str!("git_laws/probe.wat"))
        .expect("the probe compiles");
    let mut imports = Imports::new(&operator);
    add_git(&mut imports).expect("the git functions link");
    operator.run(
        &component,
        &imports,
        limits,
        Host::with_budget(grants, channel, budget),
        body,
    )
}

/// One law with a run that ends well, under `history`.
fn law<R>(channel: CoreChannel, body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>) -> R {
    run(channel, vec![Grant::History], limits(), body).expect("the run ends well")
}

/// One law with a run that ends well, under `history` and a read pool
/// of its own making.
fn law_pool<R>(
    channel: CoreChannel,
    pool: Budget,
    body: impl FnOnce(&mut Probe<'_>) -> wasmtime::Result<R>,
) -> R {
    let grants = Grants::new(vec![Grant::History]);
    run_with(channel, grants, pool, limits(), body).expect("the run ends well")
}

fn limits() -> Limits {
    Limits::for_timeout(Duration::from_secs(60))
}

fn head(e: &mut Probe<'_>) -> Result<String, Error> {
    e.call::<(), (Result<String, Error>,)>("git-head", ())
        .expect("the call answers")
        .0
}

fn default_branch(e: &mut Probe<'_>) -> Result<String, Error> {
    e.call::<(), (Result<String, Error>,)>("git-default-branch", ())
        .expect("the call answers")
        .0
}

fn diff(e: &mut Probe<'_>, base: &str, at: &str) -> Result<String, Error> {
    e.call::<_, (Result<String, Error>,)>("git-diff", (base, at))
        .expect("the call answers")
        .0
}

fn show(e: &mut Probe<'_>, rev: &str, path: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("git-show", (rev, path))
        .expect("the call answers")
        .0
}

fn tree(e: &mut Probe<'_>, rev: &str, path: &str) -> Result<Vec<TreeEntry>, Error> {
    e.call::<_, (Result<Vec<TreeEntry>, Error>,)>("git-tree", (rev, path))
        .expect("the call answers")
        .0
}

fn blob(e: &mut Probe<'_>, sha: &str) -> Result<Vec<u8>, Error> {
    e.call::<_, (Result<Vec<u8>, Error>,)>("git-blob", (sha,))
        .expect("the call answers")
        .0
}

fn is_ancestor(e: &mut Probe<'_>, ancestor: &str, rev: &str) -> Result<bool, Error> {
    e.call::<_, (Result<bool, Error>,)>("git-is-ancestor", (ancestor, rev))
        .expect("the call answers")
        .0
}

fn status(e: &mut Probe<'_>) -> Result<Vec<Change>, Error> {
    e.call::<(), (Result<Vec<Change>, Error>,)>("git-status", ())
        .expect("the call answers")
        .0
}

fn log(e: &mut Probe<'_>, rev: &str, path: Option<&str>, max: u32) -> Result<Vec<Commit>, Error> {
    e.call::<_, (Result<Vec<Commit>, Error>,)>("git-log", (rev, path, max))
        .expect("the call answers")
        .0
}

fn files(e: &mut Probe<'_>, rev: &str) -> Result<Vec<String>, Error> {
    e.call::<_, (Result<Vec<String>, Error>,)>("git-files", (rev,))
        .expect("the call answers")
        .0
}

fn after(e: &mut Probe<'_>) -> i32 {
    e.call::<(), (i32,)>("after", ())
        .expect("the call answers")
        .0
}

/// The name of an error, as the world names it.
fn named<T: std::fmt::Debug>(answer: &Result<T, Error>) -> &'static str {
    match answer {
        Err(Error::NotGranted(_)) => "not-granted",
        Err(Error::Refused(_)) => "refused",
        Err(Error::Missing(_)) => "missing",
        Err(Error::Budget(_)) => "budget",
        Err(Error::TooLarge(_)) => "too-large",
        Err(Error::Timeout(_)) => "timeout",
        Err(Error::Unavailable(_)) => "unavailable",
        Ok(_) => "ok",
    }
}

/// Every one of the ten rows, called once with ordinary arguments, by
/// name: what a law that stops each row before the channel walks.
fn every_row(e: &mut Probe<'_>) -> Vec<(&'static str, &'static str)> {
    vec![
        ("git.head", named(&head(e))),
        ("git.default-branch", named(&default_branch(e))),
        ("git.diff", named(&diff(e, "HEAD~1", "HEAD"))),
        ("git.show", named(&show(e, "HEAD", "README"))),
        ("git.tree", named(&tree(e, "HEAD", ""))),
        ("git.blob", named(&blob(e, SHA))),
        ("git.is-ancestor", named(&is_ancestor(e, "HEAD~1", "HEAD"))),
        ("git.status", named(&status(e))),
        ("git.log", named(&log(e, "HEAD", None, 5))),
        ("git.files", named(&files(e, "HEAD"))),
    ]
}

// The scripted core.

/// The bytes a hostile core writes, made from the frame it answers.
type Make = Box<dyn Fn(&Frame) -> Vec<u8> + Send>;

/// What the scripted core does with the next frame it is sent.
enum Out {
    /// Answers it with this reply, under its call and id.
    Reply(Reply),
    /// Writes these bytes, made from the frame it answers.
    Raw(Make),
    /// Closes the channel without an answer.
    Close,
    /// Writes these bytes and closes the channel: the answer is cut
    /// short, as a core that dies mid-answer leaves it.
    Cut(Vec<u8>),
    /// Holds the frame this long, answering nothing.
    Hang(Duration),
}

/// The frames the scripted core was sent.
#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<Frame>>>);

impl Seen {
    fn frames(&self) -> MutexGuard<'_, Vec<Frame>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn requests(&self) -> Vec<Request> {
        self.frames()
            .iter()
            .map(|f| Request::decode(f.call, &f.body).expect("the operator sent a request"))
            .collect()
    }
}

/// A channel whose core answers by `outs`, in order, and records every
/// frame it is sent; past the script it records and answers nothing.
fn scripted(outs: Vec<Out>) -> (CoreChannel, Seen) {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let seen = Seen::default();
    let record = seen.clone();
    thread::spawn(move || {
        let mut outs = outs.into_iter();
        while let Ok(frame) = read_frame(&mut theirs) {
            record.frames().push(frame.clone());
            match outs.next() {
                Some(Out::Reply(reply)) => {
                    let body = reply.encode(frame.call).expect("the script's reply");
                    let answer = Frame {
                        call: frame.call,
                        id: frame.id,
                        body,
                    };
                    let _ = theirs.write_all(&answer.encode().expect("a frame"));
                }
                Some(Out::Raw(make)) => {
                    let _ = theirs.write_all(&make(&frame));
                }
                Some(Out::Close) => return,
                Some(Out::Cut(bytes)) => {
                    let _ = theirs.write_all(&bytes);
                    return;
                }
                Some(Out::Hang(time)) => thread::sleep(time),
                None => {}
            }
        }
    });
    (CoreChannel::new(ours), seen)
}

fn answer_frame(call: Call, id: u32, body: Vec<u8>) -> Vec<u8> {
    Frame { call, id, body }.encode().expect("a frame")
}

// The core's own end, on a clone.

/// A clone of two commits. The first holds `.env` and `credentials.json`,
/// both left out of every view; the second removes `.env` and keeps the
/// other; the work tree changes `README` and `credentials.json` after it.
struct Clone {
    dir: tempfile::TempDir,
    first: String,
    second: String,
    /// The blob of `.env` at the first commit.
    secret: String,
    /// The blob of `README` at the second commit.
    readme: String,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "Law Author")
        .env("GIT_AUTHOR_EMAIL", "law@example.invalid")
        .env("GIT_COMMITTER_NAME", "Law Author")
        .env("GIT_COMMITTER_EMAIL", "law@example.invalid")
        .env("GIT_AUTHOR_DATE", "1765000000 +0000")
        .env("GIT_COMMITTER_DATE", "1765000000 +0000")
        .output()
        .expect("the git program runs");
    assert!(out.status.success(), "{args:?}: {out:?}");
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .to_string()
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("a directory");
    std::fs::write(path, text).expect("a file");
}

fn clone() -> Clone {
    let dir = tempfile::tempdir().expect("a directory");
    let at = dir.path();
    git(at, &["init", "-q", "-b", "main"]);
    write(at, "README", "hello\n");
    write(at, "src/a.rs", "fn a() {}\n");
    write(at, ".env", &format!("{SECRET} token=1\n"));
    write(
        at,
        "credentials.json",
        &format!("{{\"k\": \"{SECRET}\"}}\n"),
    );
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The first"]);
    let first = git(at, &["rev-parse", "HEAD"]);
    let secret = git(at, &["rev-parse", "HEAD:.env"]);
    std::fs::remove_file(at.join(".env")).expect("removed");
    write(at, "README", "hello again\n");
    write(at, "docs/b.md", "# B\n");
    write(
        at,
        "credentials.json",
        &format!("{{\"k\": \"{SECRET} 2\"}}\n"),
    );
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The second"]);
    let second = git(at, &["rev-parse", "HEAD"]);
    let readme = git(at, &["rev-parse", "HEAD:README"]);
    git(at, &["update-ref", "refs/remotes/origin/main", &second]);
    git(
        at,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    write(at, "README", "hello, changed\n");
    write(at, "credentials.json", &format!("{SECRET} changed\n"));
    Clone {
        dir,
        first,
        second,
        secret,
        readme,
    }
}

/// A channel whose end is the core's own, over `clone` under the default
/// left-out rules, for a run that reads the clone's second commit.
fn core(clone: &Clone) -> CoreChannel {
    core_at(clone, &clone.second)
}

/// A channel whose end is the core's own, over `clone` under the default
/// left-out rules, for a run that reads the commit `run`.
fn core_at(clone: &Clone, run: &str) -> CoreChannel {
    core_ruled(clone, run, &[])
}

/// A channel whose end is the core's own, over `clone` under the default
/// left-out rules and `added`, for a run that reads the commit `run`.
fn core_ruled(clone: &Clone, run: &str, added: &[&str]) -> CoreChannel {
    core_on(clone.dir.path(), run, added)
}

/// A channel whose end is the core's own, over the clone at `path`.
fn core_on(path: &Path, run: &str, added: &[&str]) -> CoreChannel {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let path = path.to_path_buf();
    let run = run.to_string();
    let added: Vec<String> = added.iter().map(|a| a.to_string()).collect();
    thread::spawn(move || {
        let rules = Rules::new(&added).expect("the rules");
        let _ = serve(&mut theirs, |request| {
            gitcall::respond(&path, &run, &rules, request)
        });
    });
    CoreChannel::new(ours)
}

/// Whether any byte of an answer is a left-out file's, or names one.
fn leaks(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.contains(SECRET) || text.contains(".env") || text.contains("credentials.json")
}

/// Law: each of the ten rows is forwarded to the core and answered from
/// its clone, as the world shapes the answer.
#[test]
fn each_git_row_is_forwarded_to_the_core_and_answered_from_its_clone() {
    let c = clone();
    law(core(&c), |e| {
        assert_eq!(head(e), Ok(c.second.clone()));
        assert_eq!(default_branch(e), Ok("main".to_string()));
        let changed = diff(e, &c.first, &c.second).expect("a diff");
        assert!(changed.contains("+hello again"), "{changed}");
        assert!(changed.contains("docs/b.md"), "{changed}");
        assert_eq!(show(e, &c.second, "README"), Ok(b"hello again\n".to_vec()));
        assert_eq!(show(e, "main~1", "src/a.rs"), Ok(b"fn a() {}\n".to_vec()));
        let root = tree(e, &c.second, "").expect("a tree");
        let names: Vec<(&str, ObjectKind)> =
            root.iter().map(|t| (t.path.as_str(), t.kind)).collect();
        assert_eq!(
            names,
            [
                ("README", ObjectKind::Blob),
                ("docs", ObjectKind::Tree),
                ("src", ObjectKind::Tree)
            ]
        );
        let docs = tree(e, &c.second, "docs").expect("a directory");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].path, "docs/b.md");
        assert_eq!(blob(e, &c.readme), Ok(b"hello again\n".to_vec()));
        assert_eq!(is_ancestor(e, &c.first, &c.second), Ok(true));
        assert_eq!(is_ancestor(e, &c.second, &c.first), Ok(false));
        assert_eq!(is_ancestor(e, "main", "main"), Ok(true));
        let changes = status(e).expect("the changes");
        assert_eq!(changes.len(), 1, "{changes:?}");
        assert_eq!(changes[0].path, "README");
        assert!(matches!(changes[0].kind, ChangeKind::Modified));
        let commits = log(e, "main", None, 10).expect("a log");
        let shas: Vec<&str> = commits.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, [c.second.as_str(), c.first.as_str()]);
        assert_eq!(commits[0].subject, "The second");
        assert_eq!(commits[0].author, "Law Author");
        assert_eq!(commits[0].time, 1_765_000_000.0);
        assert_eq!(commits[0].paths, ["README", "docs/b.md"]);
        assert_eq!(commits[1].paths, ["README", "src/a.rs"]);
        let touching = log(e, "main", Some("docs"), 10).expect("a log of a path");
        assert_eq!(touching.len(), 1);
        assert_eq!(log(e, "main", None, 1).expect("one commit").len(), 1);
        assert_eq!(log(e, "main", None, 0), Ok(Vec::new()));
        assert_eq!(
            files(e, &c.second),
            Ok(vec![
                "README".to_string(),
                "docs/b.md".to_string(),
                "src/a.rs".to_string()
            ])
        );
        Ok(())
    });
}

/// Law: `git.head` answers the run's commit, the commit the run reads,
/// and not the clone's HEAD, which can move while the run reads: with
/// the clone's HEAD moved away, the head is still the run's commit. A
/// run's commit the clone does not hold, or one that is not a hash, is
/// never answered with the clone's HEAD in its place.
#[test]
fn git_head_answers_the_runs_commit_though_the_clones_head_moved() {
    let c = clone();
    git(
        c.dir.path(),
        &["update-ref", "--no-deref", "HEAD", &c.first],
    );
    assert_eq!(git(c.dir.path(), &["rev-parse", "HEAD"]), c.first);
    law(core(&c), |e| {
        assert_eq!(head(e), Ok(c.second.clone()));
        Ok(())
    });
    law(core_at(&c, &c.first), |e| {
        assert_eq!(head(e), Ok(c.first.clone()));
        Ok(())
    });
    git(
        c.dir.path(),
        &["update-ref", "--no-deref", "HEAD", &c.second],
    );
    law(core_at(&c, &"e".repeat(40)), |e| {
        assert_eq!(named(&head(e)), "missing");
        Ok(())
    });
    for run in ["HEAD", "main", "", &c.second[..12]] {
        law(core_at(&c, run), |e| {
            assert_eq!(named(&head(e)), "unavailable", "{run:?}");
            Ok(())
        });
    }
}

// `HEAD` in every call: the run's commit.

/// A clone whose HEAD is moved back to its first commit, away from the
/// second, the commit the run reads.
fn moved_clone() -> Clone {
    let c = clone();
    git(
        c.dir.path(),
        &["update-ref", "--no-deref", "HEAD", &c.first],
    );
    assert_eq!(git(c.dir.path(), &["rev-parse", "HEAD"]), c.first);
    c
}

/// What `call` answers, by name, when the run's commit is no hash
/// (`unavailable`) and when the clone does not hold it (`missing`): never
/// the answer at the clone's HEAD in its place.
fn without_the_runs_commit(c: &Clone, call: impl Fn(&mut Probe<'_>) -> &'static str) {
    for (run, expect) in [("main", "unavailable"), (&"e".repeat(40)[..], "missing")] {
        let got = law(core_at(c, run), |e| Ok(call(e)));
        assert_eq!(got, expect, "{run:?}");
    }
}

/// Law: `git.diff` reads `HEAD`, and each revision read through it, as
/// the run's commit, though the clone's HEAD moved away.
#[test]
fn git_diff_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        let at_run = diff(e, &c.first, &c.second).expect("a diff");
        assert!(at_run.contains("+hello again"), "{at_run}");
        assert_eq!(diff(e, &c.first, "HEAD"), Ok(at_run.clone()));
        assert_eq!(diff(e, "HEAD~1", "HEAD"), Ok(at_run.clone()));
        assert_eq!(diff(e, "HEAD^", "HEAD~0"), Ok(at_run));
        assert_eq!(diff(e, &c.second, "HEAD^0"), Ok(String::new()));
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&diff(e, &c.first, "HEAD")));
}

/// Law: `git.show` reads `HEAD`, and each revision read through it, as
/// the run's commit, though the clone's HEAD moved away.
#[test]
fn git_show_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        assert_eq!(show(e, "HEAD", "README"), Ok(b"hello again\n".to_vec()));
        assert_eq!(show(e, "HEAD^0", "docs/b.md"), Ok(b"# B\n".to_vec()));
        assert_eq!(show(e, "HEAD~1", "README"), Ok(b"hello\n".to_vec()));
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&show(e, "HEAD", "README")));
}

/// Law: `git.tree` reads `HEAD`, and each revision read through it, as
/// the run's commit, though the clone's HEAD moved away.
#[test]
fn git_tree_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        let at_run = tree(e, &c.second, "").expect("a tree");
        assert_eq!(tree(e, "HEAD", ""), Ok(at_run));
        let docs = tree(e, "HEAD", "docs").expect("a directory");
        assert_eq!(docs.len(), 1);
        assert_eq!(docs[0].path, "docs/b.md");
        let before = tree(e, &c.first, "").expect("a tree");
        assert_eq!(tree(e, "HEAD~1", ""), Ok(before));
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&tree(e, "HEAD", "")));
}

/// Law: `git.is-ancestor` reads `HEAD`, and each revision read through
/// it, as the run's commit, on either side, though the clone's HEAD moved
/// away.
#[test]
fn git_is_ancestor_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        assert_eq!(is_ancestor(e, &c.second, "HEAD"), Ok(true));
        assert_eq!(is_ancestor(e, "HEAD", &c.first), Ok(false));
        assert_eq!(is_ancestor(e, "HEAD~1", "HEAD"), Ok(true));
        assert_eq!(is_ancestor(e, "HEAD", "HEAD^"), Ok(false));
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&is_ancestor(e, &c.first, "HEAD")));
}

/// Law: `git.log` reads `HEAD`, and each revision read through it, as
/// the run's commit, though the clone's HEAD moved away.
#[test]
fn git_log_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        let commits = log(e, "HEAD", None, 10).expect("a log");
        let shas: Vec<&str> = commits.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, [c.second.as_str(), c.first.as_str()]);
        let touching = log(e, "HEAD", Some("docs"), 10).expect("a log of a path");
        assert_eq!(touching.len(), 1);
        assert_eq!(touching[0].sha, c.second);
        let back = log(e, "HEAD~1", None, 10).expect("a log");
        let shas: Vec<&str> = back.iter().map(|c| c.sha.as_str()).collect();
        assert_eq!(shas, [c.first.as_str()]);
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&log(e, "HEAD", None, 10)));
}

/// Law: `git.files` reads `HEAD`, and each revision read through it, as
/// the run's commit, though the clone's HEAD moved away.
#[test]
fn git_files_reads_head_as_the_runs_commit() {
    let c = moved_clone();
    law(core(&c), |e| {
        let at_run = files(e, &c.second).expect("the files");
        assert!(at_run.contains(&"docs/b.md".to_string()), "{at_run:?}");
        assert_eq!(files(e, "HEAD"), Ok(at_run));
        assert_eq!(
            files(e, "HEAD~1"),
            Ok(vec!["README".to_string(), "src/a.rs".to_string()])
        );
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&files(e, "HEAD")));
}

/// Law: `git.status` lists the clone's tracked changes only: a file the
/// clone does not track is never listed, whatever its name.
#[test]
fn git_status_lists_tracked_changes_only() {
    let c = clone();
    write(c.dir.path(), "notes.txt", "not tracked\n");
    write(c.dir.path(), "new/dir/file.rs", "fn b() {}\n");
    law(core(&c), |e| {
        let changes = status(e).expect("the changes");
        let paths: Vec<&str> = changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, ["README"], "{changes:?}");
        Ok(())
    });
}

/// Law: `git.status` lists the work tree's tracked changes against the
/// run's commit, the commit the run reads, and not against the clone's
/// HEAD, which can move while the run reads: with the clone's HEAD moved
/// back to its first commit, the changes are still those against the
/// run's second; a run that reads the first lists the changes against
/// the first. A run's commit that is no hash, or one the clone does not
/// hold, is never answered with the changes against the clone's HEAD.
#[test]
fn git_status_compares_against_the_runs_commit_not_the_clones_head() {
    let c = moved_clone();
    let listed = |e: &mut Probe<'_>| -> Vec<(String, &'static str)> {
        status(e)
            .expect("the changes")
            .into_iter()
            .map(|change| {
                let kind = match change.kind {
                    ChangeKind::Added => "added",
                    ChangeKind::Modified => "modified",
                    ChangeKind::Deleted => "deleted",
                    ChangeKind::Renamed => "renamed",
                    ChangeKind::Other => "other",
                };
                (change.path, kind)
            })
            .collect()
    };
    law(core(&c), |e| {
        assert_eq!(listed(e), [("README".to_string(), "modified")]);
        Ok(())
    });
    git(
        c.dir.path(),
        &["update-ref", "--no-deref", "HEAD", &c.second],
    );
    law(core_at(&c, &c.first), |e| {
        assert_eq!(
            listed(e),
            [
                ("README".to_string(), "modified"),
                ("docs/b.md".to_string(), "added")
            ]
        );
        Ok(())
    });
    without_the_runs_commit(&c, |e| named(&status(e)));
}

/// Law: `git.default-branch` answers the branch the clone's origin names
/// as its own, and only that: with no origin's HEAD it answers
/// `unavailable`, and never the branch the clone's HEAD is on, which is
/// the clone's and not the product's.
#[test]
fn git_default_branch_is_the_origins_or_unavailable() {
    let c = clone();
    let at = c.dir.path();
    git(at, &["checkout", "-q", "-b", "topic"]);
    law(core(&c), |e| {
        assert_eq!(default_branch(e), Ok("main".to_string()));
        Ok(())
    });
    git(
        at,
        &["symbolic-ref", "--delete", "refs/remotes/origin/HEAD"],
    );
    assert_eq!(git(at, &["symbolic-ref", "--short", "HEAD"]), "topic");
    law(core(&c), |e| {
        assert_eq!(named(&default_branch(e)), "unavailable");
        Ok(())
    });
    git(at, &["checkout", "-q", "--detach"]);
    law(core(&c), |e| {
        assert_eq!(named(&default_branch(e)), "unavailable");
        Ok(())
    });
}

/// Law: `git.blob` answers `missing` for a blob in the clone's objects
/// that no commit shows at any path: an object no commit shows is not the
/// product's, though git holds it.
#[test]
fn a_blob_no_commit_shows_is_missing() {
    let c = clone();
    write(c.dir.path(), "loose.txt", "written, never committed\n");
    let loose = git(c.dir.path(), &["hash-object", "-w", "loose.txt"]);
    assert_eq!(git(c.dir.path(), &["cat-file", "-t", &loose]), "blob");
    law(core(&c), |e| {
        assert_eq!(named(&blob(e, &loose)), "missing");
        assert_eq!(blob(e, &c.readme), Ok(b"hello again\n".to_vec()));
        Ok(())
    });
}

/// Law: a repository path the channel cannot carry (a pathspec magic, a
/// control character) is dropped from every listing, `git.tree`,
/// `git.files`, `git.log`'s paths and `git.status`, and the paths beside
/// it are still listed.
#[test]
fn a_path_the_channel_cannot_carry_is_dropped_from_listings() {
    let c = clone();
    let at = c.dir.path();
    let odd = [":magic", "tab\there", "line\nbreak"];
    for path in odd {
        write(at, path, "odd\n");
    }
    write(at, "plain.txt", "plain\n");
    git(
        at,
        &[
            "add",
            "--",
            ":(literal):magic",
            "tab\there",
            "line\nbreak",
            "plain.txt",
        ],
    );
    git(at, &["commit", "-q", "-m", "The third"]);
    let third = git(at, &["rev-parse", "HEAD"]);
    let held = git(at, &["ls-tree", "-z", "--name-only", &third]);
    for path in odd {
        assert!(held.split('\0').any(|p| p == path), "{path:?} is committed");
    }
    for path in odd {
        write(at, path, "odd, changed\n");
    }
    write(at, "plain.txt", "plain, changed\n");
    let odd_named = |path: &str| odd.iter().any(|o| path.contains(o));
    law(core_at(&c, &third), |e| {
        let root: Vec<String> = tree(e, &third, "")
            .expect("a tree")
            .into_iter()
            .map(|t| t.path)
            .collect();
        assert!(root.iter().all(|p| !odd_named(p)), "{root:?}");
        assert!(root.iter().any(|p| p == "plain.txt"), "{root:?}");
        let listed = files(e, &third).expect("the files");
        assert!(listed.iter().all(|p| !odd_named(p)), "{listed:?}");
        assert!(listed.iter().any(|p| p == "plain.txt"), "{listed:?}");
        let commits = log(e, &third, None, 1).expect("a log");
        assert_eq!(commits[0].paths, ["plain.txt"]);
        let changes = status(e).expect("the changes");
        assert!(changes.iter().all(|c| !odd_named(&c.path)), "{changes:?}");
        assert!(changes.iter().any(|c| c.path == "plain.txt"), "{changes:?}");
        Ok(())
    });
}

/// Law: what is not in the clone is `missing`, from the core.
#[test]
fn what_the_clone_does_not_hold_is_missing() {
    let c = clone();
    law(core(&c), |e| {
        assert_eq!(named(&show(e, "main", "no/such")), "missing");
        assert_eq!(named(&show(e, "no-such-branch", "README")), "missing");
        assert_eq!(named(&tree(e, "main", "no-such-dir")), "missing");
        assert_eq!(named(&tree(e, "main", "README")), "refused");
        assert_eq!(named(&blob(e, &"e".repeat(40))), "missing");
        assert_eq!(named(&log(e, "no-such-branch", None, 3)), "missing");
        assert_eq!(named(&files(e, "no-such-branch")), "missing");
        assert_eq!(named(&diff(e, "main", "no-such-branch")), "missing");
        assert_eq!(named(&is_ancestor(e, "no-such-branch", "main")), "missing");
        Ok(())
    });
}

/// Law: the left-out files are absent from every answer at every commit:
/// never listed, diffed or logged, refused when asked for by path at the
/// commit that holds them, and refused by the hash of their blob though
/// the head no longer holds it.
#[test]
fn the_left_out_files_are_absent_from_every_answer_at_every_commit() {
    let c = clone();
    law(core(&c), |e| {
        for at in [&c.first, &c.second] {
            for entry in tree(e, at, "").expect("a tree") {
                assert!(!leaks(entry.path.as_bytes()), "{at}: {entry:?}");
            }
            for path in files(e, at).expect("the files") {
                assert!(!leaks(path.as_bytes()), "{at}: {path}");
            }
            for commit in log(e, at, None, 10).expect("a log") {
                for path in &commit.paths {
                    assert!(!leaks(path.as_bytes()), "{at}: {path}");
                }
            }
        }
        for (base, at) in [(&c.first, &c.second), (&c.second, &c.first)] {
            let changed = diff(e, base, at).expect("a diff");
            assert!(!leaks(changed.as_bytes()), "{changed}");
        }
        for change in status(e).expect("the changes") {
            assert!(!leaks(change.path.as_bytes()), "{change:?}");
        }
        assert_eq!(named(&show(e, &c.first, ".env")), "refused");
        assert_eq!(named(&show(e, &c.second, "credentials.json")), "refused");
        assert_eq!(named(&tree(e, &c.first, ".env")), "refused");
        assert_eq!(named(&log(e, "main", Some(".env"), 5)), "refused");
        match blob(e, &c.secret) {
            Err(Error::Refused(why)) => assert!(!why.contains(SECRET), "{why}"),
            other => panic!("the removed secret's blob answered {other:?}"),
        }
        Ok(())
    });
}

/// The clone with its work tree as its second commit holds it.
fn clean_clone() -> Clone {
    let c = clone();
    git(c.dir.path(), &["checkout", "-q", "--", "."]);
    c
}

/// Law: `git.diff` keeps whole the section of a file no rule leaves out,
/// though a line of its hunks reads like a header: a removed line
/// `-- create users` that git prints `--- create users`, and an added
/// line `++ x` that git prints `+++ x`. Lines that end in a carriage
/// return keep it, byte for byte.
#[test]
fn git_diff_keeps_a_section_whose_hunk_lines_read_like_headers() {
    let c = clean_clone();
    let at = c.dir.path();
    write(at, "m.sql", "-- create users\nselect 1;\n");
    write(at, "crlf.txt", "one\r\ntwo\r\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The sql"]);
    let before = git(at, &["rev-parse", "HEAD"]);
    write(at, "m.sql", "select 1;\n++ x\n");
    write(at, "crlf.txt", "one\r\nthree\r\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The sql changed"]);
    let after = git(at, &["rev-parse", "HEAD"]);
    law(core_at(&c, &after), |e| {
        let changed = diff(e, &before, &after).expect("a diff");
        assert!(
            changed.contains("diff --git a/m.sql b/m.sql\n"),
            "{changed}"
        );
        assert!(changed.contains("\n--- create users\n"), "{changed}");
        assert!(changed.contains("\n+++ x\n"), "{changed}");
        assert!(changed.contains("\n-two\r\n+three\r\n"), "{changed:?}");
        Ok(())
    });
}

/// Law: `git.diff` keeps the section of a file whose name git would
/// quote, a name that is not ASCII or holds a `"`, and still leaves out
/// a left-out file of such a name, a name with a `\` (no listing shows
/// one) and a name that is not UTF-8.
#[test]
fn git_diff_keeps_a_section_whose_name_git_quotes() {
    use std::os::unix::ffi::OsStrExt;
    let c = clean_clone();
    let at = c.dir.path();
    let names = ["café.txt", "say \"hi\".txt", "back\\slash.txt", "clé.pem"];
    let bad = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
    for name in names {
        write(at, name, "one\n");
    }
    std::fs::write(at.join(bad), "one\n").expect("a file");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The names"]);
    let before = git(at, &["rev-parse", "HEAD"]);
    for name in names {
        write(at, name, &format!("{SECRET} two\n"));
    }
    std::fs::write(at.join(bad), format!("{SECRET} two\n")).expect("a file");
    write(at, "plain.txt", "two\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The names changed"]);
    let after = git(at, &["rev-parse", "HEAD"]);
    law(core_at(&c, &after), |e| {
        let changed = diff(e, &before, &after).expect("a diff");
        for kept in &names[..2] {
            let header = format!("--- a/{kept}");
            let quoted = format!("--- \"a/{}\"", kept.replace('"', "\\\""));
            assert!(
                changed.contains(&header) || changed.contains(&quoted),
                "{kept}: {changed}"
            );
        }
        assert!(
            changed.contains("diff --git a/plain.txt b/plain.txt\n"),
            "{changed}"
        );
        assert_eq!(changed.matches(SECRET).count(), 2, "{changed}");
        for gone in ["pem", "bad", "slash"] {
            assert!(!changed.contains(gone), "{gone}: {changed}");
        }
        Ok(())
    });
}

/// The rules the laws of the clone's diff settings add: a left-out file
/// `secrets/k` and a left-out submodule `lockbox`, which git diffs right
/// after the kept `kept.txt`.
const DIFF_RULES: [&str; 2] = ["secrets/k", "lockbox"];

/// A clone whose last commit changes a kept file, the left-out file
/// `secrets/k` and the left-out submodule `lockbox`, with the clone's own
/// `settings` in its config: the clone, the commit before and the last.
fn diff_clone(settings: &[(&str, &str)]) -> (Clone, String, String) {
    let c = clean_clone();
    let at = c.dir.path();
    let lockbox = at.join("lockbox");
    std::fs::create_dir(&lockbox).expect("a directory");
    git(&lockbox, &["init", "-q", "-b", "main"]);
    write(&lockbox, "v", "one\n");
    git(&lockbox, &["add", "-A"]);
    git(&lockbox, &["commit", "-q", "-m", "The lockbox"]);
    write(at, "secrets/k", "one\n");
    write(at, "kept.txt", "one\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The lockbox added"]);
    let before = git(at, &["rev-parse", "HEAD"]);
    write(&lockbox, "v", "two\n");
    git(
        &lockbox,
        &["commit", "-q", "-a", "-m", &format!("{SECRET} subject")],
    );
    write(at, "secrets/k", &format!("{SECRET} two\n"));
    write(at, "kept.txt", "two\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The lockbox changed"]);
    let after = git(at, &["rev-parse", "HEAD"]);
    for (key, value) in settings {
        git(at, &["config", key, value]);
    }
    (c, before, after)
}

/// `git.diff` of the last commit of `diff_clone(settings)`.
fn diff_under(settings: &[(&str, &str)]) -> String {
    let (c, before, after) = diff_clone(settings);
    law(core_ruled(&c, &after, &DIFF_RULES), |e| {
        Ok(diff(e, &before, &after).expect("a diff"))
    })
}

/// Whether a diff answers anything of the left-out file or submodule.
fn diff_leaks(changed: &str) -> bool {
    changed.contains(SECRET)
        || changed.contains("secrets")
        || changed.contains("lockbox")
        || changed.contains("Submodule")
}

/// Law: with the clone's own `diff.srcPrefix` and `diff.dstPrefix` set
/// to `a/x/` and `b/x/`, a left-out file's section is still left out,
/// and the answer is the one of a clone with no such settings.
#[test]
fn git_diff_leaves_out_a_section_whatever_prefixes_the_clone_sets() {
    let plain = diff_under(&[]);
    assert!(
        plain.contains("diff --git a/kept.txt b/kept.txt\n"),
        "{plain}"
    );
    assert!(!diff_leaks(&plain), "{plain}");
    let changed = diff_under(&[("diff.srcPrefix", "a/x/"), ("diff.dstPrefix", "b/x/")]);
    assert!(!diff_leaks(&changed), "{changed}");
    assert_eq!(changed, plain);
}

/// Law: with the clone's own `diff.noprefix` set, the sections no rule
/// leaves out are still kept.
#[test]
fn git_diff_keeps_its_sections_though_the_clone_sets_no_prefix() {
    let changed = diff_under(&[("diff.noprefix", "true")]);
    assert!(
        changed.contains("diff --git a/kept.txt b/kept.txt\n"),
        "{changed}"
    );
    assert_eq!(changed, diff_under(&[]));
}

/// Law: with the clone's own `diff.submodule` set to `log`, nothing of
/// a left-out submodule is answered, its commits' subjects neither.
#[test]
fn git_diff_answers_nothing_of_a_left_out_submodule_whatever_the_clone_sets() {
    let changed = diff_under(&[("diff.submodule", "log")]);
    assert!(!diff_leaks(&changed), "{changed}");
    assert_eq!(changed, diff_under(&[]));
}

/// Law: no other diff or colour setting of the clone changes the lines
/// `git.diff` reads its sections from: the answer is the one of a clone
/// with no settings.
#[test]
fn git_diff_answers_the_same_whatever_else_the_clone_sets() {
    let plain = diff_under(&[]);
    let settings = [
        ("diff.mnemonicPrefix", "true"),
        ("diff.submodule", "diff"),
        ("diff.renames", "copies"),
        ("diff.external", "false"),
        ("diff.relative", "true"),
        ("diff.ignoreSubmodules", "all"),
        ("color.ui", "always"),
        ("color.diff", "always"),
    ];
    for setting in settings {
        let changed = diff_under(&[setting]);
        assert!(!diff_leaks(&changed), "{setting:?}: {changed}");
        assert_eq!(changed, plain, "{setting:?}");
    }
}

/// A clone at `<dir>/c` whose own config moves its work tree up to
/// `<dir>`, so git would start in the directory `c/` of it, and sets
/// `diff.relative`. Its two commits change the kept `c/kept.txt` and
/// `top.txt` and the left-out `c/secrets/k`; its work tree changes all
/// three after the last. `linked` makes the clone a linked work tree
/// whose `.git` is a file, the settings in its own `config.worktree`.
struct MovedTree {
    dir: tempfile::TempDir,
    before: String,
    after: String,
    /// The blob of `c/secrets/k` at the last commit.
    secret: String,
}

impl MovedTree {
    fn clone(&self) -> std::path::PathBuf {
        self.dir.path().join("c")
    }
}

fn moved_tree(linked: bool) -> MovedTree {
    let dir = tempfile::tempdir().expect("a directory");
    let repo = dir.path().join(if linked { "main" } else { "c" });
    std::fs::create_dir(&repo).expect("a directory");
    git(&repo, &["init", "-q", "-b", "main"]);
    for text in ["one\n".to_string(), format!("{SECRET} two\n")] {
        write(&repo, "c/secrets/k", &text);
        write(&repo, "c/kept.txt", &text.replace(SECRET, "kept"));
        write(&repo, "top.txt", &text.replace(SECRET, "top"));
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-q", "-m", "A commit"]);
    }
    let before = git(&repo, &["rev-parse", "HEAD~1"]);
    let after = git(&repo, &["rev-parse", "HEAD"]);
    let secret = git(&repo, &["rev-parse", "HEAD:c/secrets/k"]);
    let clone = dir.path().join("c");
    let scope = if linked {
        let at = clone.display().to_string();
        git(&repo, &["worktree", "add", "-q", "--detach", &at, &after]);
        git(&clone, &["config", "extensions.worktreeConfig", "true"]);
        "--worktree"
    } else {
        "--local"
    };
    for path in ["c/secrets/k", "c/kept.txt", "top.txt"] {
        write(&clone, path, &format!("{SECRET} three\n"));
    }
    let up = dir.path().display().to_string();
    git(&clone, &["config", scope, "core.worktree", &up]);
    git(&clone, &["config", scope, "diff.relative", "true"]);
    MovedTree {
        dir,
        before,
        after,
        secret,
    }
}

/// Every row over a [`moved_tree`]: the left-out `c/secrets/k` is absent
/// from each answer, and the kept paths are named by their full path
/// from the top of the clone, as a clone with no such settings names
/// them.
fn moved_tree_holds(m: &MovedTree) {
    law(core_on(&m.clone(), &m.after, &["c/secrets/k"]), |e| {
        let changed = diff(e, &m.before, &m.after).expect("a diff");
        assert!(!changed.contains(SECRET), "{changed}");
        assert!(!changed.contains("secrets"), "{changed}");
        assert!(
            changed.contains("diff --git a/c/kept.txt b/c/kept.txt\n"),
            "{changed}"
        );
        assert!(changed.contains("diff --git a/top.txt b/top.txt\n"));
        assert_eq!(
            files(e, &m.after).expect("the files"),
            ["c/kept.txt", "top.txt"]
        );
        let top: Vec<String> = tree(e, &m.after, "")
            .expect("a tree")
            .into_iter()
            .map(|t| t.path)
            .collect();
        assert_eq!(top, ["c", "top.txt"]);
        let inside: Vec<String> = tree(e, &m.after, "c")
            .expect("a tree")
            .into_iter()
            .map(|t| t.path)
            .collect();
        assert!(inside.iter().any(|p| p == "c/kept.txt"), "{inside:?}");
        assert!(
            !inside.iter().any(|p| p.ends_with("secrets/k")),
            "{inside:?}"
        );
        let changes: Vec<(String, bool)> = status(e)
            .expect("the changes")
            .into_iter()
            .map(|c| (c.path, matches!(c.kind, ChangeKind::Modified)))
            .collect();
        assert_eq!(
            changes,
            [
                ("c/kept.txt".to_string(), true),
                ("top.txt".to_string(), true)
            ]
        );
        let commits = log(e, &m.after, None, 10).expect("a log");
        assert_eq!(commits.len(), 2);
        for commit in &commits {
            assert_eq!(commit.paths, ["c/kept.txt", "top.txt"], "{commit:?}");
        }
        assert_eq!(named(&log(e, &m.after, Some("c/secrets/k"), 5)), "refused");
        assert_eq!(named(&show(e, &m.after, "c/secrets/k")), "refused");
        assert_eq!(show(e, &m.after, "c/kept.txt"), Ok(b"kept two\n".to_vec()));
        match blob(e, &m.secret) {
            Err(Error::Refused(why)) => assert!(!why.contains(SECRET), "{why}"),
            other => panic!("the left-out blob answered {other:?}"),
        }
        Ok(())
    });
}

/// Law: a clone whose own `core.worktree` names the directory above it
/// and whose own `diff.relative` is set moves no path of any row: a
/// left-out `c/secrets/k` is answered by no `git.diff`, `git.files`,
/// `git.tree`, `git.status`, `git.log`, `git.show` or `git.blob`, and the
/// kept paths are named by their full path from the clone's top.
#[test]
fn no_row_moves_its_paths_whatever_work_tree_the_clone_names() {
    moved_tree_holds(&moved_tree(false));
}

/// Law: the same for a clone that is a linked work tree, its `.git` a
/// file, with `core.worktree` and `diff.relative` in its own
/// `config.worktree`.
#[test]
fn no_row_moves_its_paths_whatever_work_tree_a_linked_clone_names() {
    moved_tree_holds(&moved_tree(true));
}

/// Law: a revision that names a `HEAD` other than the leading `HEAD`
/// read as the run's commit (the main work tree's `main-worktree/HEAD`,
/// another work tree's `worktrees/<name>/HEAD`, a pseudo-ref such as
/// `ORIG_HEAD` or `FETCH_HEAD`, the origin's `origin/HEAD`), with or
/// without a `~` or `^` after it, is refused by every row that takes a
/// revision, and git never reads the clone's HEAD for it.
#[test]
fn a_revision_naming_another_head_is_refused() {
    let c = moved_clone();
    let at = c.dir.path();
    git(at, &["update-ref", "ORIG_HEAD", &c.first]);
    let fetched = format!("{}\t\tbranch 'main' of origin\n", c.first);
    std::fs::write(at.join(".git/FETCH_HEAD"), fetched).expect("a fetch head");
    assert_eq!(git(at, &["rev-parse", "FETCH_HEAD"]), c.first);
    let outside = tempfile::tempdir().expect("a directory");
    let other = outside.path().join("w");
    git(
        at,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            other.to_str().expect("text"),
            &c.first,
        ],
    );
    assert_eq!(git(at, &["rev-parse", "main-worktree/HEAD"]), c.first);
    assert_eq!(git(at, &["rev-parse", "worktrees/w/HEAD"]), c.first);
    law(core(&c), |e| {
        for rev in [
            "main-worktree/HEAD",
            "main-worktree/HEAD~0",
            "main-worktree/HEAD^1",
            "main-worktree/ORIG_HEAD",
            "worktrees/w/HEAD",
            "worktrees/w/HEAD~1",
            "ORIG_HEAD",
            "FETCH_HEAD",
            "MERGE_HEAD",
            "origin/HEAD",
            "refs/remotes/origin/HEAD",
            "HEAD/x",
            "head",
        ] {
            assert_eq!(named(&diff(e, &c.first, rev)), "refused", "{rev:?}");
            assert_eq!(named(&show(e, rev, "README")), "refused", "{rev:?}");
            assert_eq!(named(&tree(e, rev, "")), "refused", "{rev:?}");
            assert_eq!(named(&is_ancestor(e, rev, "HEAD")), "refused", "{rev:?}");
            assert_eq!(named(&log(e, rev, None, 1)), "refused", "{rev:?}");
            assert_eq!(named(&files(e, rev)), "refused", "{rev:?}");
        }
        assert_eq!(show(e, "HEAD", "README"), Ok(b"hello again\n".to_vec()));
        assert_eq!(show(e, "main", "README"), Ok(b"hello again\n".to_vec()));
        Ok(())
    });
}

/// Law: a path whose bytes are not UTF-8 is dropped from every listing,
/// `git.tree`, `git.files`, `git.log`'s paths and `git.status`, and the
/// paths beside it are still listed.
#[test]
fn a_path_that_is_not_utf8_is_dropped_from_listings() {
    use std::os::unix::ffi::OsStrExt;
    let c = clean_clone();
    let at = c.dir.path();
    let bad = std::ffi::OsStr::from_bytes(b"bad\xff.txt");
    std::fs::write(at.join(bad), "bad\n").expect("a file");
    write(at, "plain.txt", "plain\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The third"]);
    let third = git(at, &["rev-parse", "HEAD"]);
    std::fs::write(at.join(bad), "bad, changed\n").expect("a file");
    write(at, "plain.txt", "plain, changed\n");
    let odd = |path: &str| path.starts_with("bad");
    law(core_at(&c, &third), |e| {
        let root: Vec<String> = tree(e, &third, "")
            .expect("a tree")
            .into_iter()
            .map(|t| t.path)
            .collect();
        assert!(root.iter().all(|p| !odd(p)), "{root:?}");
        assert!(root.iter().any(|p| p == "plain.txt"), "{root:?}");
        let listed = files(e, &third).expect("the files");
        assert!(listed.iter().all(|p| !odd(p)), "{listed:?}");
        assert!(listed.iter().any(|p| p == "plain.txt"), "{listed:?}");
        let commits = log(e, &third, None, 1).expect("a log");
        assert_eq!(commits[0].paths, ["plain.txt"]);
        let changes = status(e).expect("the changes");
        assert!(changes.iter().all(|c| !odd(&c.path)), "{changes:?}");
        assert!(changes.iter().any(|c| c.path == "plain.txt"), "{changes:?}");
        Ok(())
    });
}

/// Law: `git.blob` reads a blob that only a merge commit shows, a
/// conflict's resolution in the run's own tree, and refuses one that a
/// merge shows only at a left-out path, whatever form of merge diff the
/// clone's own settings ask for.
#[test]
fn a_blob_only_a_merge_shows_is_answered_and_left_out_by_its_path() {
    let c = clean_clone();
    let at = c.dir.path();
    git(at, &["config", "log.diffMerges", "off"]);
    git(at, &["checkout", "-q", "-b", "side", &c.first]);
    write(at, "README", "side\n");
    git(at, &["commit", "-q", "-a", "-m", "The side"]);
    git(at, &["checkout", "-q", "main"]);
    write(at, "README", "main\n");
    git(at, &["commit", "-q", "-a", "-m", "The main"]);
    git(at, &["merge", "-q", "--no-commit", "-s", "ours", "side"]);
    write(at, "README", "resolved\n");
    write(at, ".env", &format!("{SECRET} merged\n"));
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The merge"]);
    let merge = git(at, &["rev-parse", "HEAD"]);
    let resolved = git(at, &["rev-parse", "HEAD:README"]);
    let merged = git(at, &["rev-parse", "HEAD:.env"]);
    law(core_at(&c, &merge), |e| {
        let root = tree(e, "HEAD", "").expect("a tree");
        assert!(root.iter().any(|t| t.sha == resolved), "{root:?}");
        assert_eq!(blob(e, &resolved), Ok(b"resolved\n".to_vec()));
        assert_eq!(named(&blob(e, &merged)), "refused");
        Ok(())
    });
}

/// Law: a `git.*` call the grants do not cover answers `not-granted`, and
/// nothing is written to the channel.
#[test]
fn a_git_call_the_grants_do_not_cover_is_not_granted_and_sends_nothing() {
    for grants in [vec![], vec![Grant::Model { tokens: 10 }, Grant::Keep]] {
        let (channel, seen) = scripted(Vec::new());
        let answers = run(channel, grants, limits(), |e| Ok(every_row(e))).expect("a run");
        for (row, name) in answers {
            assert_eq!(name, "not-granted", "{row}");
        }
        assert!(
            seen.frames().is_empty(),
            "an ungranted call reached the core"
        );
    }
}

/// Law: an argument a row does not take is refused before the channel: a
/// revision that is an option, a range or a reflog, a path that leaves
/// the tree or is a pathspec magic, a hash that is not one. Nothing is
/// written.
#[test]
fn an_argument_of_no_shape_is_refused_and_sends_nothing() {
    let (channel, seen) = scripted(Vec::new());
    law(channel, |e| {
        for rev in [
            "--output=/tmp/pwn",
            "-x",
            "a..b",
            "HEAD@{1}",
            "HEAD:README",
            "",
        ] {
            assert_eq!(named(&diff(e, rev, "HEAD")), "refused", "{rev:?}");
            assert_eq!(named(&show(e, rev, "README")), "refused", "{rev:?}");
            assert_eq!(named(&is_ancestor(e, "HEAD", rev)), "refused", "{rev:?}");
            assert_eq!(named(&log(e, rev, None, 1)), "refused", "{rev:?}");
            assert_eq!(named(&files(e, rev)), "refused", "{rev:?}");
        }
        for path in [
            ":(exclude)src",
            ":/README",
            ":!x",
            "../x",
            "/etc/passwd",
            "a//b",
        ] {
            assert_eq!(named(&show(e, "HEAD", path)), "refused", "{path:?}");
            assert_eq!(named(&tree(e, "HEAD", path)), "refused", "{path:?}");
            assert_eq!(named(&log(e, "HEAD", Some(path), 1)), "refused", "{path:?}");
        }
        for sha in ["HEAD", "ABCDEF0123456789ABCDEF0123456789ABCDEF01", "abc"] {
            assert_eq!(named(&blob(e, sha)), "refused", "{sha:?}");
        }
        Ok(())
    });
    assert!(seen.frames().is_empty(), "a refused call reached the core");
}

/// Law: each of the seven named errors the core answers comes back to the
/// plugin as that error, its reason with it.
#[test]
fn each_named_error_the_core_answers_comes_back_as_that_error() {
    let outs = ErrorName::ALL
        .iter()
        .map(|error| {
            Out::Reply(Reply::Failure(
                *error,
                format!("core said {}", error.name()),
            ))
        })
        .collect();
    let (channel, seen) = scripted(outs);
    let answers = law(channel, |e| {
        Ok((0..ErrorName::ALL.len())
            .map(|_| head(e))
            .collect::<Vec<_>>())
    });
    for (error, answer) in ErrorName::ALL.iter().zip(&answers) {
        assert_eq!(named(answer), error.name());
        let reason = match answer {
            Err(
                Error::NotGranted(r)
                | Error::Refused(r)
                | Error::Missing(r)
                | Error::Budget(r)
                | Error::TooLarge(r)
                | Error::Timeout(r)
                | Error::Unavailable(r),
            ) => r.clone(),
            Ok(_) => String::new(),
        };
        assert_eq!(reason, format!("core said {}", error.name()));
    }
    assert_eq!(seen.frames().len(), ErrorName::ALL.len());
}

/// Law: a row's request is the one call it names, with its arguments, and
/// a `git.log` asks at most `LOG_MAX` commits whatever it names.
#[test]
fn each_row_sends_its_one_request_and_a_log_at_most_its_cap() {
    let replies = vec![
        Answer::Text(SHA.to_string()),
        Answer::Text("main".into()),
        Answer::Text(String::new()),
        Answer::Bytes(b"x".to_vec()),
        Answer::Tree(Vec::new()),
        Answer::Bytes(b"y".to_vec()),
        Answer::Yes(true),
        Answer::Changes(Vec::new()),
        Answer::Commits(Vec::new()),
        Answer::Paths(Vec::new()),
        Answer::Commits(Vec::new()),
    ];
    let (channel, seen) = scripted(
        replies
            .into_iter()
            .map(|a| Out::Reply(Reply::Answer(a)))
            .collect(),
    );
    let (rows, capped) = law(channel, |e| {
        Ok((every_row(e), named(&log(e, "HEAD", Some("src"), u32::MAX))))
    });
    for (row, name) in rows {
        assert_eq!(name, "ok", "{row}");
    }
    assert_eq!(capped, "ok");
    let requests = seen.requests();
    let calls: Vec<&str> = requests.iter().map(|r| r.call().name()).collect();
    assert_eq!(
        calls,
        [
            "git.head",
            "git.default-branch",
            "git.diff",
            "git.show",
            "git.tree",
            "git.blob",
            "git.is-ancestor",
            "git.status",
            "git.log",
            "git.files",
            "git.log"
        ]
    );
    assert_eq!(
        requests[2],
        Request::Diff {
            base: "HEAD~1".into(),
            head: "HEAD".into()
        }
    );
    assert_eq!(
        requests[10],
        Request::Log {
            rev: "HEAD".into(),
            path: Some("src".into()),
            max: LOG_MAX
        }
    );
}

/// Law: an answer that breaks the channel's rules (a frame of another
/// version, an answer to another call or another id, an answer of
/// another shape, bytes past an answer's shape) is `unavailable`, and
/// the channel stays broken: the next call is `unavailable` too and
/// writes nothing.
#[test]
fn an_answer_that_breaks_the_channel_is_unavailable_and_breaks_it_for_good() {
    let good = |f: &Frame| {
        Reply::Answer(Answer::Text(SHA.into()))
            .encode(f.call)
            .unwrap()
    };
    let hostile: Vec<(&str, Make)> = vec![
        (
            "another version",
            Box::new(move |f: &Frame| {
                let mut bytes = answer_frame(f.call, f.id, good(f));
                bytes[0] = 2;
                bytes
            }),
        ),
        (
            "another id",
            Box::new(move |f: &Frame| answer_frame(f.call, f.id + 1, good(f))),
        ),
        (
            "another call",
            Box::new(move |f: &Frame| answer_frame(Call::Files, f.id, good(f))),
        ),
        (
            "another shape",
            Box::new(|f: &Frame| {
                let body = Reply::Answer(Answer::Text("main".into()))
                    .encode(Call::DefaultBranch)
                    .unwrap();
                answer_frame(f.call, f.id, body)
            }),
        ),
        (
            "bytes past the shape",
            Box::new(move |f: &Frame| {
                let mut body = good(f);
                body.push(0);
                answer_frame(f.call, f.id, body)
            }),
        ),
        (
            "a body length past the cap",
            Box::new(|f: &Frame| {
                let mut bytes = answer_frame(f.call, f.id, Vec::new());
                bytes[6..10].copy_from_slice(&u32::MAX.to_le_bytes());
                bytes
            }),
        ),
    ];
    for (what, make) in hostile {
        let (channel, seen) = scripted(vec![Out::Raw(make)]);
        let (first, second) = law(channel, |e| Ok((head(e), head(e))));
        assert_eq!(named(&first), "unavailable", "{what}: {first:?}");
        assert_eq!(named(&second), "unavailable", "{what}: {second:?}");
        assert_eq!(
            seen.frames().len(),
            1,
            "{what}: a broken channel was written"
        );
    }
}

/// Law: a core that closes the channel before it answers ends the call
/// `unavailable`, and the run goes on.
#[test]
fn a_core_that_closes_before_it_answers_is_unavailable() {
    let (channel, _seen) = scripted(vec![Out::Close]);
    let (answer, then, went_on) = law(channel, |e| Ok((status(e), files(e, "HEAD"), after(e))));
    assert_eq!(named(&answer), "unavailable");
    assert_eq!(named(&then), "unavailable");
    assert_eq!(went_on, 7);
}

/// The head of a frame is ten bytes: version, call, id and length. The
/// laws cut frames at halves of it and into the body.
const FRAME_HEAD: usize = 10;

/// The whole bytes of a head answer of the first call: the bytes a core
/// that dies mid-answer leaves half-written.
fn head_answer() -> Vec<u8> {
    let body = Reply::Answer(Answer::Text(
        "0123456789abcdef0123456789abcdef01234567".to_string(),
    ))
    .encode(Call::Head)
    .expect("the script's reply");
    Frame {
        call: Call::Head,
        id: 1,
        body,
    }
    .encode()
    .expect("a frame")
}

/// Law: half a header from a core that dies mid-answer: no header read
/// is no answer, the call answers `unavailable` and the run goes on.
#[test]
fn a_core_that_dies_halfway_through_a_header_is_unavailable() {
    let part = head_answer()[..FRAME_HEAD / 2].to_vec();
    let (channel, _seen) = scripted(vec![Out::Cut(part)]);
    let (answer, went_on) = law(channel, |e| Ok((head(e), after(e))));
    assert_eq!(named(&answer), "unavailable");
    assert_eq!(went_on, 7);
}

/// Law: a whole header and the first bytes of an answer, then the socket
/// is gone: the cut never reads as the answer its bytes were.
#[test]
fn a_core_that_dies_halfway_through_an_answer_is_unavailable() {
    let part = head_answer()[..FRAME_HEAD + 4].to_vec();
    let (channel, _seen) = scripted(vec![Out::Cut(part)]);
    let (answer, went_on) = law(channel, |e| Ok((head(e), after(e))));
    assert_eq!(named(&answer), "unavailable");
    assert_eq!(went_on, 7);
}

/// Law: every `git.*` row has the deadline of part 1.4, and a call the
/// core does not answer within it is `timeout` at it; the run goes on.
#[test]
fn a_git_call_past_its_deadline_is_timeout_at_it_and_the_run_goes_on() {
    let rows: Vec<&str> = HOST_CALLS
        .iter()
        .filter(|(name, _)| name.starts_with("git."))
        .map(|(name, deadline)| {
            assert_eq!(*deadline, GIT_CALL, "{name}");
            *name
        })
        .collect();
    let calls: Vec<&str> = Call::ALL
        .iter()
        .filter(|c| **c != Call::Chat)
        .map(|c| c.name())
        .collect();
    assert_eq!(
        rows, calls,
        "the channel carries every git row of the world"
    );
    let (channel, seen) = scripted(vec![Out::Hang(GIT_CALL + Duration::from_secs(3))]);
    let start = Instant::now();
    let (answer, went_on) = law(channel, |e| Ok((log(e, "HEAD", None, 3), after(e))));
    let took = start.elapsed();
    assert_eq!(named(&answer), "timeout", "{answer:?}");
    assert_eq!(went_on, 7);
    assert!(took >= GIT_CALL, "early: {took:?}");
    assert!(
        took < GIT_CALL + Duration::from_secs(3),
        "waited past it: {took:?}"
    );
    assert_eq!(seen.frames().len(), 1);
}

/// Law: the stream of the core's end refuses a frame that is not one and
/// answers nothing for it (`tehas_core::plugin::channel::serve`).
#[test]
fn the_cores_end_answers_nothing_for_a_frame_that_is_not_one() {
    let c = clone();
    let (mut ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let path = c.dir.path().to_path_buf();
    let run = c.second.clone();
    let core = thread::spawn(move || {
        let rules = Rules::new(&[]).expect("the default rules");
        serve(&mut theirs, |request| {
            gitcall::respond(&path, &run, &rules, request)
        })
    });
    ours.write_all(&[9, 0, 1, 0, 0, 0, 0, 0, 0, 0])
        .expect("written");
    let ended = core.join().expect("the core's end ends");
    assert!(matches!(ended, Err(Broken::Bad(_))), "{ended:?}");
    assert!(matches!(read_frame(&mut ours), Err(Broken::Closed)));
}

/// Law: the bytes of every `git.*` answer are charged to the run's read
/// pool before the plugin sees the answer: a `git.show` of a file larger
/// than the pool answers `budget` every time and the run goes on, and
/// the answers that fit leave the pool short by exactly their bytes.
#[test]
fn every_git_answer_is_charged_to_the_runs_read_pool() {
    let c = clone();
    write(c.dir.path(), "big", &"x".repeat(4096));
    git(c.dir.path(), &["add", "big"]);
    git(c.dir.path(), &["commit", "-q", "-m", "The big file"]);
    let at = git(c.dir.path(), &["rev-parse", "HEAD"]);
    let pool = Budget::with_read_cap(8);
    let (first, second, third, went_on) = law_pool(core_at(&c, &at), pool.clone(), |e| {
        Ok((
            show(e, &at, "big"),
            show(e, &at, "big"),
            show(e, &at, "big"),
            after(e),
        ))
    });
    for answer in [&first, &second, &third] {
        assert_eq!(named(answer), "budget", "{answer:?}");
    }
    assert_eq!(went_on, 7, "a spent pool failed the call, not the run");
    let small = clone();
    let pool = Budget::with_read_cap(8);
    law_pool(core(&small), pool.clone(), |e| {
        // `git.show` of `docs/b.md` (4 bytes) and `git.is-ancestor` (1).
        assert_eq!(show(e, "HEAD", "docs/b.md"), Ok(b"# B\n".to_vec()));
        assert_eq!(is_ancestor(e, "HEAD~1", "HEAD"), Ok(true));
        Ok(())
    });
    assert_eq!(pool.read_left(), 8 - 4 - 1, "short by the answers' bytes");
}
