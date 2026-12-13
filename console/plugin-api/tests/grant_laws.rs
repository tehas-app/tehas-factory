//! The laws of what a plugin can reach (the floating file's part 5, the
//! normative part 5 for `git.*`), one test a rule, run through the world's
//! imports on a stub of every port. The stub answers everything and writes
//! down each call, so a law can say a refused call reached no port.

use tehas_core::plugin::channel::Allowed;
use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Host as _, Kind};
use tehas_plugin_api::bindings::tehas::plugin::git::{Change, Commit, Host as GitHost, TreeEntry};
use tehas_plugin_api::bindings::tehas::plugin::log::Host as LogHost;
use tehas_plugin_api::bindings::tehas::plugin::model::{
    ChatAnswer, ChatRequest, Host as _, Message, Role,
};
use tehas_plugin_api::bindings::tehas::plugin::run::{Exit, Host as _};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::bindings::tehas::plugin::wasm::{Host as _, HostModule as _};
use tehas_plugin_api::budget::{Budget, MODULES};
use tehas_plugin_api::ctx::{Ctx, Trigger};
use tehas_plugin_api::grant::{
    Access, EntryPath, Grant, Grants, Live, Name, RepoPath, Rev, RunPath, Sha,
};
use tehas_plugin_api::host::{open_path, Host, MESSAGES_MAX, PROMPT_MAX};
use tehas_plugin_api::port::{Fs, Git, Log, Model, Run, Wasm};

use std::sync::Barrier;
use std::thread;
use std::time::Duration;

/// Every port, answering each call and writing it down. `is_link` is a
/// question, not work, so it is not written down.
#[derive(Default)]
struct Stub {
    calls: Vec<String>,
    links: Vec<String>,
    /// Paths whose link check fails, as a disk error would.
    unreadable: Vec<String>,
    tokens_per_answer: u32,
    /// The budget each `run.module` was handed, for its child instance.
    budgets: Vec<Budget>,
    /// How long a `wasm.load` takes, so loads at once overlap.
    load_takes: Duration,
}

impl Stub {
    fn did(&mut self, call: impl Into<String>) {
        self.calls.push(call.into());
    }
}

impl Fs for Stub {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        self.did(format!("fs.read {path}"));
        Ok(Vec::new())
    }
    fn list(&mut self, path: &RunPath, _recursive: bool) -> Result<Vec<Entry>, Error> {
        self.did(format!("fs.list {path}"));
        let entry = |path: &str| Entry {
            path: path.to_string(),
            kind: Kind::File,
        };
        Ok(match path.as_str() {
            "/live" => Live::ALL
                .iter()
                .map(|l| entry(&format!("/live/{}.json", l.word())))
                .collect(),
            "/feed" => vec![entry("/feed/mesh.json"), entry("/feed/advisories.json")],
            _ => Vec::new(),
        })
    }
    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        self.did(format!("fs.stat {path}"));
        Ok(FileStat {
            kind: Kind::File,
            size: 0.0,
            mtime_ms: 0.0,
        })
    }
    fn write(&mut self, path: &RunPath, _data: Vec<u8>) -> Result<(), Error> {
        self.did(format!("fs.write {path}"));
        Ok(())
    }
    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        self.did(format!("fs.remove {path}"));
        Ok(())
    }
    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        if self.unreadable.iter().any(|l| l == path.as_str()) {
            return Err(Error::Unavailable(format!(
                "{path}: the disk did not answer"
            )));
        }
        Ok(self.links.iter().any(|l| l == path.as_str()))
    }
}

impl Git for Stub {
    fn head(&mut self) -> Result<String, Error> {
        self.did("git.head");
        Ok("abc".into())
    }
    fn default_branch(&mut self) -> Result<String, Error> {
        self.did("git.default-branch");
        Ok("main".into())
    }
    fn diff(&mut self, base: &Rev, head: &Rev) -> Result<String, Error> {
        self.did(format!("git.diff {} {}", base.as_str(), head.as_str()));
        Ok(String::new())
    }
    fn show(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<u8>, Error> {
        self.did(format!(
            "git.show {} {}",
            rev.as_str(),
            path.as_rel().joined()
        ));
        Ok(Vec::new())
    }
    fn tree(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<TreeEntry>, Error> {
        self.did(format!(
            "git.tree {} {}",
            rev.as_str(),
            path.as_rel().joined()
        ));
        Ok(Vec::new())
    }
    fn blob(&mut self, sha: &Sha) -> Result<Vec<u8>, Error> {
        self.did(format!("git.blob {}", sha.as_str()));
        Ok(Vec::new())
    }
    fn is_ancestor(&mut self, ancestor: &Rev, rev: &Rev) -> Result<bool, Error> {
        self.did(format!(
            "git.is-ancestor {} {}",
            ancestor.as_str(),
            rev.as_str()
        ));
        Ok(true)
    }
    fn status(&mut self) -> Result<Vec<Change>, Error> {
        self.did("git.status");
        Ok(Vec::new())
    }
    fn log(
        &mut self,
        rev: &Rev,
        _path: Option<&RepoPath>,
        _max: u32,
    ) -> Result<Vec<Commit>, Error> {
        self.did(format!("git.log {}", rev.as_str()));
        Ok(Vec::new())
    }
    fn files(&mut self, rev: &Rev) -> Result<Vec<String>, Error> {
        self.did(format!("git.files {}", rev.as_str()));
        Ok(Vec::new())
    }
}

impl Model for Stub {
    fn chat(&mut self, req: ChatRequest) -> Result<ChatAnswer, Error> {
        self.did(format!("model.chat {}", req.max_tokens));
        Ok(ChatAnswer {
            text: "ok".into(),
            tokens: self.tokens_per_answer,
        })
    }
}

impl Run for Stub {
    fn module(
        &mut self,
        entry: &EntryPath,
        _argv: Vec<String>,
        _env: Vec<(String, String)>,
        budget: &Budget,
    ) -> Result<Exit, Error> {
        self.did(format!("run.module {}", entry.as_rel().joined()));
        self.budgets.push(budget.clone());
        Ok(Exit {
            stdout: String::new(),
            code: 0,
        })
    }
}

impl Wasm for Stub {
    type Instance = String;

    fn load(&mut self, name: &Name) -> Result<String, Error> {
        self.did(format!("wasm.load {}", name.as_str()));
        std::thread::sleep(self.load_takes);
        Ok(name.as_str().to_string())
    }
    fn call(
        &mut self,
        instance: &mut String,
        name: &str,
        args: Vec<f64>,
    ) -> Result<Vec<f64>, Error> {
        self.did(format!("wasm.call {instance} {name}"));
        Ok(args)
    }
    fn copy_in(&mut self, instance: &mut String, offset: u32, _data: Vec<u8>) -> Result<(), Error> {
        self.did(format!("wasm.copy-in {instance} {offset}"));
        Ok(())
    }
    fn copy_out(&mut self, instance: &mut String, offset: u32, len: u32) -> Result<Vec<u8>, Error> {
        self.did(format!("wasm.copy-out {instance} {offset}"));
        Ok(vec![0; len as usize])
    }
}

impl Log for Stub {
    fn log(&mut self, line: String) {
        self.did(format!("log {line}"));
    }
}

fn host(grants: impl IntoIterator<Item = Grant>) -> Host<Stub> {
    Host::new(Grants::new(grants), Stub::default())
}

fn name(s: &str) -> Name {
    Name::parse(s).expect("a name")
}

/// Every grant a run can hold, one of each.
fn every_grant() -> Vec<Grant> {
    let mut all = vec![
        Grant::Product,
        Grant::History,
        Grant::Keep,
        Grant::Model { tokens: 100 },
        Grant::Feed(name("mesh")),
        Grant::Feed(name("advisories")),
        Grant::Files { issues: 1 },
        Grant::Module(name("calc")),
    ];
    all.extend(Live::ALL.map(Grant::Live));
    all
}

fn answer<T>(call: wasmtime::Result<Result<T, Error>>) -> Result<T, Error> {
    call.expect("the call does not trap")
}

fn is_not_granted<T>(r: &Result<T, Error>) -> bool {
    matches!(r, Err(Error::NotGranted(_)))
}

fn is_refused<T>(r: &Result<T, Error>) -> bool {
    matches!(r, Err(Error::Refused(_)))
}

/// Each `fs.*` call on `path`, as the engine makes it.
fn every_fs_call(h: &mut Host<Stub>, path: &str) -> Vec<Result<(), Error>> {
    let p = || path.to_string();
    vec![
        answer(h.read(p())).map(drop),
        answer(h.list(p(), false)).map(drop),
        answer(h.stat(p())).map(drop),
        answer(h.write(p(), b"x".to_vec())),
        answer(h.remove(p())),
    ]
}

/// Each call that needs a grant, with arguments that are otherwise fine.
fn every_granted_call(h: &mut Host<Stub>) -> Vec<(&'static str, Result<(), Error>)> {
    let sha = "a".repeat(40);
    vec![
        (
            "fs.read /product",
            answer(h.read("/product/a".into())).map(drop),
        ),
        (
            "fs.read /state",
            answer(h.read("/state/a".into())).map(drop),
        ),
        (
            "fs.write /state",
            answer(h.write("/state/a".into(), Vec::new())),
        ),
        (
            "fs.read /feed",
            answer(h.read("/feed/mesh.json".into())).map(drop),
        ),
        (
            "fs.list /feed",
            answer(h.list("/feed".into(), false)).map(drop),
        ),
        (
            "fs.read /live",
            answer(h.read("/live/status.json".into())).map(drop),
        ),
        (
            "fs.list /live",
            answer(h.list("/live".into(), false)).map(drop),
        ),
        (
            "fs.read /given",
            answer(h.read("/given/7/manifest.json".into())).map(drop),
        ),
        ("git.head", answer(h.head()).map(drop)),
        ("git.default-branch", answer(h.default_branch()).map(drop)),
        (
            "git.diff",
            answer(h.diff("main".into(), "HEAD".into())).map(drop),
        ),
        (
            "git.show",
            answer(h.show("HEAD".into(), "a.rs".into())).map(drop),
        ),
        (
            "git.tree",
            answer(h.tree("HEAD".into(), String::new())).map(drop),
        ),
        ("git.blob", answer(h.blob(sha)).map(drop)),
        (
            "git.is-ancestor",
            answer(h.is_ancestor("main".into(), "HEAD".into())).map(drop),
        ),
        ("git.status", answer(h.status()).map(drop)),
        (
            "git.log",
            answer(GitHost::log(h, "HEAD".into(), None, 5)).map(drop),
        ),
        ("git.files", answer(h.files("HEAD".into())).map(drop)),
        ("model.chat", answer(h.chat(chat(10))).map(drop)),
        ("wasm.load", answer(h.load("calc".into())).map(drop)),
    ]
}

fn chat(max_tokens: u32) -> ChatRequest {
    ChatRequest {
        messages: vec![Message {
            role: Role::User,
            content: "hi".into(),
        }],
        max_tokens,
    }
}

/// Law: an ungranted call fails not-granted before any work. With no
/// grants, every call that needs one is refused so and no port is asked.
#[test]
fn an_ungranted_call_fails_not_granted_before_any_work() {
    let mut h = host([]);
    for (call, result) in every_granted_call(&mut h) {
        assert!(is_not_granted(&result), "{call}: {result:?}");
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());

    // The counter-assertion: with every grant, each reaches its port.
    let mut h = host(every_grant());
    for (call, result) in every_granted_call(&mut h) {
        assert_eq!(result, Ok(()), "{call}");
    }
    assert_eq!(h.ports().calls.len(), 20, "{:?}", h.ports().calls);
}

/// Law: `fs.write` to `/state` without `keep` is refused, and so is every
/// other `fs.*` call there; with `keep` it lands in `/state`.
#[test]
fn state_needs_keep() {
    let all_but_keep: Vec<Grant> = every_grant()
        .into_iter()
        .filter(|g| *g != Grant::Keep)
        .collect();
    let mut h = host(all_but_keep);
    for result in every_fs_call(&mut h, "/state/notes.json") {
        assert!(is_not_granted(&result), "{result:?}");
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());

    let mut h = host([Grant::Keep]);
    assert_eq!(
        answer(h.write("/state/notes.json".into(), b"x".to_vec())),
        Ok(())
    );
    assert_eq!(h.ports().calls, ["fs.write /state/notes.json"]);
}

/// Law: a path with `.` or `..` in it is refused, whatever the grants, in
/// `fs.*`, in `git.*` and in `run.module`, and reaches no port.
#[test]
fn dot_and_dot_dot_are_refused() {
    let mut h = host(every_grant());
    for path in [
        "/out/../state/x",
        "/out/a/../../product/x",
        "/product/..",
        "/out/./a",
        "/given/7/../8/a",
    ] {
        for result in every_fs_call(&mut h, path) {
            assert!(is_refused(&result), "{path}: {result:?}");
        }
    }
    for path in ["..", "a/../b", "./a", "a/."] {
        assert!(
            is_refused(&answer(h.show("HEAD".into(), path.into()))),
            "{path}"
        );
        assert!(
            is_refused(&answer(h.tree("HEAD".into(), path.into()))),
            "{path}"
        );
        assert!(
            is_refused(&answer(GitHost::log(
                &mut h,
                "HEAD".into(),
                Some(path.into()),
                1
            ))),
            "{path}"
        );
        assert!(
            is_refused(&answer(h.module(path.into(), Vec::new(), Vec::new()))),
            "{path}"
        );
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
}

/// Law: a path through a link is refused before the call, at any depth
/// below its root.
#[test]
fn a_path_through_a_link_is_refused() {
    let mut h = host(every_grant());
    h.ports_mut().links = vec!["/out/l".into(), "/product/src/key".into()];
    for path in [
        "/out/l",
        "/out/l/x",
        "/product/src/key",
        "/product/src/key/a",
    ] {
        for result in every_fs_call(&mut h, path) {
            assert!(is_refused(&result), "{path}: {result:?}");
        }
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
    assert_eq!(answer(h.write("/out/m".into(), Vec::new())), Ok(()));
}

/// Law: a link check the port cannot answer stops the call with the
/// port's error before the call: the check fails closed.
#[test]
fn a_link_check_that_fails_stops_the_call() {
    let mut h = host(every_grant());
    h.ports_mut().unreadable = vec!["/out/dark".into()];
    for path in ["/out/dark", "/out/dark/x"] {
        for result in every_fs_call(&mut h, path) {
            assert!(
                matches!(result, Err(Error::Unavailable(_))),
                "{path}: {result:?}"
            );
        }
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
}

/// Law: each 1.x root reads with its own grant and with no other, and `/out`
/// and `/work` with none at all.
#[test]
fn each_root_is_tied_to_its_grant() {
    let roots = [
        ("/product/README.md", Grant::Product),
        ("/state/notes.json", Grant::Keep),
        ("/feed/mesh.json", Grant::Feed(name("mesh"))),
        ("/feed/advisories.json", Grant::Feed(name("advisories"))),
        ("/live/status.json", Grant::Live(Live::Status)),
        ("/live/plugins.json", Grant::Live(Live::Plugins)),
        ("/given/7/manifest.json", Grant::Files { issues: 1 }),
    ];
    for (path, grant) in &roots {
        let mut h = host([grant.clone()]);
        assert_eq!(answer(h.read(path.to_string())).map(drop), Ok(()), "{path}");
        let others: Vec<Grant> = every_grant().into_iter().filter(|g| g != grant).collect();
        let mut h = host(others);
        let result = answer(h.read(path.to_string()));
        assert!(
            is_not_granted(&result),
            "{path} without {grant:?}: {result:?}"
        );
    }
    let mut h = host([]);
    for path in ["/out/page.html", "/work/scratch/a"] {
        for result in every_fs_call(&mut h, path) {
            assert_eq!(result, Ok(()), "{path}");
        }
    }
}

/// Law: a feed is read at `/feed/<name>.json` with its grant and at no
/// other path, and that path holds nothing else: a product file named
/// `feed/<name>.json` is the product's, never the feed (#3372).
#[test]
fn a_feed_is_read_only_at_its_own_path() {
    let mut h = host([Grant::Feed(name("host"))]);
    assert_eq!(answer(h.read("/feed/host.json".into())).map(drop), Ok(()));
    for path in ["/product/feed/host.json", "/state/feed/host.json"] {
        let result = answer(h.read(path.into()));
        assert!(is_not_granted(&result), "{path}: {result:?}");
    }
    assert!(is_not_granted(&answer(h.read("/feed/mesh.json".into()))));
    assert!(is_refused(&answer(
        h.write("/feed/host.json".into(), Vec::new())
    )));
    let mut h = host([Grant::Product]);
    assert_eq!(
        answer(h.read("/product/feed/host.json".into())).map(drop),
        Ok(())
    );
    assert!(is_not_granted(&answer(h.read("/feed/host.json".into()))));
}

/// Law: only `/out`, `/work` and `/state` take writes. The read-only roots refuse
/// them even with their grant.
#[test]
fn read_only_roots_refuse_writes() {
    let mut h = host(every_grant());
    for path in [
        "/product/a",
        "/feed/mesh.json",
        "/live/status.json",
        "/given/7/manifest.json",
    ] {
        assert!(
            is_refused(&answer(h.write(path.into(), Vec::new()))),
            "{path}"
        );
        assert!(is_refused(&answer(h.remove(path.into()))), "{path}");
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
}

/// Law: a path outside the run's roots is refused, as is one that is not
/// absolute or has an empty part.
#[test]
fn a_path_outside_the_roots_is_refused() {
    let mut h = host(every_grant());
    for path in [
        "",
        "/",
        "out/a",
        "/etc/passwd",
        "/workshop/a",
        "/run/tehas/model.sock",
        "//out/a",
        "/out//a",
        "/out/a/",
        "/feed/mesh",
        "/feed/mesh.json/x",
        "/feed/.json",
        "/live/secrets.json",
        "/given/x/a",
        "/given/07/a",
        "/out/a\u{0}b",
    ] {
        for result in every_fs_call(&mut h, path) {
            assert!(is_refused(&result), "{path:?}: {result:?}");
        }
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
}

/// Law: `fs.list("/live")` lists only the granted names, and so does
/// `/feed`.
#[test]
fn listing_live_and_feed_shows_only_granted_names() {
    let mut h = host([Grant::Live(Live::Status), Grant::Feed(name("advisories"))]);
    let paths = |r: Result<Vec<Entry>, Error>| {
        r.expect("granted")
            .into_iter()
            .map(|e| e.path)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        paths(answer(h.list("/live".into(), false))),
        ["/live/status.json"]
    );
    assert_eq!(
        paths(answer(h.list("/feed".into(), false))),
        ["/feed/advisories.json"]
    );
}

/// Law: `files:<n>` reads the given files of at most `n` issues a run.
#[test]
fn given_files_count_issues() {
    let mut h = host([Grant::Files { issues: 1 }]);
    assert_eq!(
        answer(h.read("/given/7/manifest.json".into())).map(drop),
        Ok(())
    );
    assert_eq!(
        answer(h.read("/given/7/files/a.png".into())).map(drop),
        Ok(())
    );
    let second = answer(h.read("/given/8/manifest.json".into()));
    assert!(matches!(second, Err(Error::Budget(_))), "{second:?}");
    assert_eq!(h.ports().calls.len(), 2);
}

/// Law: calls that passed the rules together, before any spent an issue,
/// still read at most the issues of `files:<n>`: the issue is checked and
/// spent in one step, as the operator's call threads spend it.
#[test]
fn calls_at_once_cannot_pass_the_issue_budget() {
    let grants = Grants::new([Grant::Files { issues: 3 }]);
    let h = Host::new(grants, Stub::default());
    let calls = 12;
    let paths: Vec<RunPath> = (0..calls)
        .map(|n| {
            h.path_rules(&format!("/given/{}/manifest.json", n + 1), Access::Read)
                .expect("no issue is spent yet")
        })
        .collect();
    let at_once = Barrier::new(calls);
    let through = thread::scope(|s| {
        let runs: Vec<_> = paths
            .iter()
            .map(|path| {
                let (budget, at_once) = (h.budget(), &at_once);
                s.spawn(move || {
                    at_once.wait();
                    open_path(&mut Stub::default(), &budget, path)
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("the call ends"))
            .collect::<Vec<_>>()
    });
    assert_eq!(through.iter().filter(|r| r.is_ok()).count(), 3);
    assert!(through
        .iter()
        .all(|r| r.is_ok() || matches!(r, Err(Error::Budget(_)))));
}

/// Law: loads at once, in a run and its `run.module` children, load at
/// most the run's modules, and a load past the cap asks no port.
#[test]
fn loads_at_once_cannot_pass_the_module_cap() {
    let grants = || Grants::new([Grant::Module(name("calc"))]);
    let budget = Budget::new(&grants());
    let loads = 2 * MODULES as usize;
    let at_once = Barrier::new(loads);
    let asked: Vec<(bool, usize)> = thread::scope(|s| {
        let runs: Vec<_> = (0..loads)
            .map(|_| {
                let (budget, at_once, grants) = (budget.clone(), &at_once, grants());
                s.spawn(move || {
                    let stub = Stub {
                        load_takes: Duration::from_millis(20),
                        ..Stub::default()
                    };
                    let mut child = Host::with_budget(grants, stub, budget);
                    at_once.wait();
                    let loaded = answer(child.load("calc".into())).is_ok();
                    (loaded, child.ports().calls.len())
                })
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().expect("the load ends"))
            .collect()
    });
    assert_eq!(
        asked.iter().filter(|(loaded, _)| *loaded).count(),
        MODULES as usize
    );
    assert!(asked
        .iter()
        .all(|&(loaded, calls)| calls == usize::from(loaded)));
}

/// Law: each model answer counts against `model:<tokens>`; the ask is
/// sent whole and the whole call is held before the model is asked, so
/// once an answer has spent the run's tokens the next call fails budget
/// before the model is asked.
#[test]
fn model_answers_count_against_the_budget() {
    let mut h = host([Grant::Model { tokens: 100 }]);
    h.ports_mut().tokens_per_answer = 60;
    // "hi" is two bytes: each call holds one token of prompt and its ask.
    assert!(answer(h.chat(chat(60))).is_ok());
    assert_eq!(h.tokens_left(), 40);
    assert!(answer(h.chat(chat(39))).is_ok());
    assert_eq!(h.tokens_left(), 0);
    let spent = answer(h.chat(chat(10)));
    assert!(matches!(spent, Err(Error::Budget(_))), "{spent:?}");
    assert_eq!(h.ports().calls, ["model.chat 60", "model.chat 39"]);
}

/// Law: a `run.module` child draws from the run's budgets: it sees only
/// the tokens and issues the parent left, and what it spends the parent
/// no longer has.
#[test]
fn a_run_module_child_sees_only_what_the_parent_left() {
    let grants = [Grant::Model { tokens: 100 }, Grant::Files { issues: 1 }];
    let mut parent = host(grants.clone());
    parent.ports_mut().tokens_per_answer = 60;
    // Each call holds one token of prompt ("hi") and its ask.
    assert!(answer(parent.chat(chat(60))).is_ok());
    assert_eq!(
        answer(parent.read("/given/7/manifest.json".into())).map(drop),
        Ok(())
    );
    assert!(answer(parent.module("bin/tool.js".into(), Vec::new(), Vec::new())).is_ok());
    let budget = parent.ports_mut().budgets.pop().expect("handed a budget");

    let mut child = Host::with_budget(Grants::new(grants), Stub::default(), budget);
    child.ports_mut().tokens_per_answer = 30;
    assert_eq!(child.tokens_left(), 40);
    let other = answer(child.read("/given/8/manifest.json".into()));
    assert!(matches!(other, Err(Error::Budget(_))), "{other:?}");
    assert_eq!(
        answer(child.read("/given/7/files/a.png".into())).map(drop),
        Ok(())
    );
    assert!(answer(child.chat(chat(39))).is_ok());
    assert_eq!(
        child.ports().calls,
        ["fs.read /given/7/files/a.png", "model.chat 39"]
    );

    assert_eq!(parent.tokens_left(), 10);
    assert!(answer(parent.chat(chat(9))).is_ok());
    let spent = answer(parent.chat(chat(10)));
    assert!(matches!(spent, Err(Error::Budget(_))), "{spent:?}");
    assert_eq!(parent.tokens_left(), 0);
}

/// Law: a revision is never an option, a range, a path or a reflog, and a
/// blob is named by its hash only.
#[test]
fn revisions_and_hashes_are_plain() {
    let mut h = host([Grant::History]);
    for rev in [
        "",
        "-o",
        "--output=/out/x",
        "a..b",
        "HEAD:.env",
        "HEAD@{1}",
        "a b",
        "a//b",
    ] {
        assert!(is_refused(&answer(h.files(rev.into()))), "{rev:?}");
        assert!(
            is_refused(&answer(h.diff(rev.into(), "HEAD".into()))),
            "{rev:?}"
        );
    }
    for sha in ["HEAD", "abc", &"A".repeat(40), &"a".repeat(41)] {
        assert!(is_refused(&answer(h.blob(sha.to_string()))), "{sha}");
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
    for rev in [
        "HEAD",
        "HEAD~2",
        "main^",
        "origin/main",
        "v2.1.0",
        &"0".repeat(40),
    ] {
        assert_eq!(answer(h.files(rev.to_string())).map(drop), Ok(()), "{rev}");
    }
}

/// Law: `wasm.load` loads only a module the manifest lists, and its
/// instance is the port's until the guest drops it.
/// Law: a path of `git.*` is never a pathspec magic: a leading `:` is
/// refused before any port is asked, so git reads every path as the path
/// it is (the #3599 note).
#[test]
fn a_git_path_is_never_a_pathspec_magic() {
    let mut h = host([Grant::History]);
    for path in [":(exclude)src", ":(glob)**", ":/README", ":!x", ":^x", ":"] {
        assert!(RepoPath::parse(path).is_err(), "{path:?}");
        assert!(
            is_refused(&answer(h.show("HEAD".into(), path.into()))),
            "{path:?}"
        );
        assert!(
            is_refused(&answer(GitHost::log(
                &mut h,
                "HEAD".into(),
                Some(path.into()),
                1
            ))),
            "{path:?}"
        );
    }
    assert_eq!(h.ports().calls, Vec::<String>::new());
    for path in ["a:b", "docs/:x", "README"] {
        assert!(RepoPath::parse(path).is_ok(), "{path:?}");
    }
}

/// Law: a prompt is bounded (the #3599 note): more than `MESSAGES_MAX`
/// messages, or more than `PROMPT_MAX` bytes of them together, fails
/// too-large; no message, no token asked, or a token ask over 16384
/// fails refused, the last one naming the bound. The model is not asked
/// and no token is spent.
#[test]
fn a_prompt_past_its_bounds_is_refused_before_the_model() {
    // Enough for the whole of a prompt at the byte cap: its bytes over
    // three, rounded up, plus the ten tokens asked.
    let tokens = (PROMPT_MAX.div_ceil(3) + 10) as u32;
    let mut h = host([Grant::Model { tokens }]);
    let message = |content: &str| Message {
        role: Role::User,
        content: content.into(),
    };
    let half = "y".repeat(PROMPT_MAX / 2 + 1);
    let split = ChatRequest {
        messages: vec![message(&half), message(&half)],
        max_tokens: 10,
    };
    assert!(matches!(answer(h.chat(split)), Err(Error::TooLarge(_))));
    let many = ChatRequest {
        messages: (0..=MESSAGES_MAX).map(|_| message("x")).collect(),
        max_tokens: 10,
    };
    assert!(matches!(answer(h.chat(many)), Err(Error::TooLarge(_))));
    let none = ChatRequest {
        messages: Vec::new(),
        max_tokens: 10,
    };
    assert!(is_refused(&answer(h.chat(none))));
    assert!(is_refused(&answer(h.chat(chat(0)))));
    let past = answer(h.chat(chat(16385)));
    assert!(
        matches!(&past, Err(Error::Refused(why)) if why.contains("16384")),
        "{past:?}"
    );
    assert_eq!(h.ports().calls, Vec::<String>::new());
    assert_eq!(h.tokens_left(), tokens);
    let at_cap = ChatRequest {
        messages: vec![message(&"z".repeat(PROMPT_MAX))],
        max_tokens: 10,
    };
    assert!(answer(h.chat(at_cap)).is_ok());
}

/// Law: a model call holds the whole of itself before the model is
/// asked: the prompt's bytes over three, rounded up, plus `max_tokens`,
/// so calls that run at once cannot pass `model:<tokens>`; the ask is
/// sent whole, a call over what is left is refused with nothing
/// reserved, one exactly at it is let through, and the end gives back
/// what the answer did not use, an answer that used none giving back all
/// of it.
#[test]
fn a_model_call_reserves_its_ask_and_gives_back_what_it_did_not_use() {
    let h = host([Grant::Model { tokens: 100 }]);
    let budget = h.budget();
    // "hi" is two bytes: the call holds one token of prompt and the ask.
    let (first, reserved) = h.chat_rules(&chat(70)).expect("let through");
    assert_eq!((first.max_tokens, reserved), (70, 71), "the ask was cut");
    assert_eq!(h.tokens_left(), 29);
    let over = h.chat_rules(&chat(29));
    assert!(matches!(over, Err(Error::Budget(_))), "{over:?}");
    assert_eq!(h.tokens_left(), 29, "a refused call reserved");
    budget.settle_tokens(reserved, 20);
    assert_eq!(h.tokens_left(), 80);
    let (exactly, held) = h.chat_rules(&chat(79)).expect("exactly what is left");
    assert_eq!((exactly.max_tokens, held), (79, 80));
    assert_eq!(h.tokens_left(), 0);
    budget.settle_tokens(held, 0);
    assert_eq!(h.tokens_left(), 80, "an answer of none gave back none");
}

/// Law: the prompt's tokens are held before the call is sent, beside the
/// ask: a run granted `model:100` cannot send a prompt of `PROMPT_MAX`
/// bytes with an ask of one token. The call answers `budget` before the
/// model is asked, asks no one and reserves nothing.
#[test]
fn a_prompt_beyond_the_run_is_budget_and_asks_no_one() {
    let mut h = host([Grant::Model { tokens: 100 }]);
    let big = ChatRequest {
        messages: vec![Message {
            role: Role::User,
            content: "z".repeat(PROMPT_MAX),
        }],
        max_tokens: 1,
    };
    let call = answer(h.chat(big));
    assert!(matches!(call, Err(Error::Budget(_))), "{call:?}");
    assert_eq!(h.ports().calls, Vec::<String>::new());
    assert_eq!(h.tokens_left(), 100, "the refused call reserved");
}

#[test]
fn wasm_loads_only_listed_modules() {
    let mut h = host([Grant::Module(name("calc"))]);
    assert!(is_not_granted(&answer(h.load("other".into())).map(drop)));
    assert!(is_refused(&answer(h.load("../calc".into())).map(drop)));
    assert_eq!(h.ports().calls, Vec::<String>::new());
    let module = answer(h.load("calc".into())).expect("listed");
    let rep = module.rep();
    let again = wasmtime::component::Resource::new_borrow(rep);
    assert_eq!(
        answer(h.call(again, "add".into(), vec![1.0, 2.0])),
        Ok(vec![1.0, 2.0])
    );
    h.drop(module).expect("drops");
    assert!(h
        .call(
            wasmtime::component::Resource::new_borrow(rep),
            "add".into(),
            Vec::new()
        )
        .is_err());
    assert_eq!(h.ports().calls, ["wasm.load calc", "wasm.call calc add"]);
}

/// Law: a run loads at most `MODULES` modules, 16, its `run.module`
/// children with it; a dropped handle gives no place back, and the load
/// past the cap answers `budget` without asking the port.
#[test]
fn a_run_loads_at_most_its_modules() {
    assert_eq!(MODULES, 16);
    let mut h = host([Grant::Module(name("calc"))]);
    for n in 0..MODULES {
        let module = answer(h.load("calc".into())).expect("within the cap");
        if n % 2 == 0 {
            h.drop(module).expect("drops");
        }
    }
    let past = answer(h.load("calc".into())).map(drop);
    assert!(matches!(past, Err(Error::Budget(_))), "{past:?}");
    assert_eq!(h.ports().calls.len(), MODULES as usize);
    let mut child = Host::with_budget(
        Grants::new([Grant::Module(name("calc"))]),
        Stub::default(),
        h.budget(),
    );
    let past = answer(child.load("calc".into())).map(drop);
    assert!(matches!(past, Err(Error::Budget(_))), "{past:?}");
    assert_eq!(child.ports().calls, Vec::<String>::new());
}

/// Law: `log` and `run.module` are always granted, and `run.module` runs
/// an entry of `dist/` only.
#[test]
fn log_and_run_need_no_grant() {
    let mut h = host([]);
    LogHost::log(&mut h, "hello".into()).expect("logs");
    assert!(answer(h.module("bin/tool.js".into(), Vec::new(), Vec::new())).is_ok());
    assert!(is_refused(&answer(h.module(
        "/bin/tool.js".into(),
        Vec::new(),
        Vec::new()
    ))));
    assert!(is_refused(&answer(h.module(
        String::new(),
        Vec::new(),
        Vec::new()
    ))));
    assert_eq!(h.ports().calls, ["log hello", "run.module bin/tool.js"]);
}

/// Law: a run with `ctx.viewer` has no `keep` and no `model`, whatever
/// the plugin is granted (floating 6.2), so nothing that holds the login
/// is kept or sent to a model. `fs.read` and `fs.write` of `/state` and
/// `model.chat` fail not-granted before any work, and the Stub records no
/// call for them. A press with no viewer keeps them, and every other
/// grant is unchanged.
#[test]
fn a_viewer_run_has_no_keep_and_no_model() {
    let withheld = ["fs.read /state", "fs.write /state", "model.chat"];
    let viewer = Ctx::pressed("octocat", true).expect("a pressed ctx");
    let mut h = Host::new(Grants::new(every_grant()).for_ctx(&viewer), Stub::default());
    assert_eq!(h.grants().tokens(), None);
    assert_eq!(h.tokens_left(), 0);
    let mut reached = 0;
    for (call, result) in every_granted_call(&mut h) {
        if withheld.contains(&call) {
            assert!(is_not_granted(&result), "{call}: {result:?}");
        } else {
            assert_eq!(result, Ok(()), "{call}");
            reached += 1;
        }
    }
    assert_eq!(reached, 17);
    let calls = &h.ports().calls;
    assert_eq!(calls.len(), 17, "{calls:?}");
    assert!(
        calls
            .iter()
            .all(|c| !c.contains("/state") && !c.starts_with("model.")),
        "{calls:?}"
    );
    for result in every_fs_call(&mut h, "/state/notes.json") {
        assert!(is_not_granted(&result), "{result:?}");
    }
    assert_eq!(h.ports().calls.len(), 17);

    // The counter-assertions: a press with no viewer, and a run of any
    // other trigger, keep every grant.
    for ctx in [
        Ctx::pressed("octocat", false).expect("a pressed ctx"),
        Ctx::new(Trigger::Press),
        Ctx::new(Trigger::Clock),
    ] {
        let mut h = Host::new(Grants::new(every_grant()).for_ctx(&ctx), Stub::default());
        assert_eq!(h.grants().tokens(), Some(100), "{ctx:?}");
        for (call, result) in every_granted_call(&mut h) {
            assert_eq!(result, Ok(()), "{ctx:?} {call}");
        }
        assert_eq!(h.ports().calls.len(), 20, "{ctx:?}");
    }
}

/// Law: a run's grants read across to core's own check of the frame:
/// `git` when `product` or `history` is granted, the token budget when
/// `model:` is; and the viewer half is `for_ctx` followed by the
/// conversion: a run narrowed for a viewer converts with no model
/// whatever it was granted, the narrowing being the one thing that
/// holds the context rule.
#[test]
fn grants_read_across_and_for_ctx_narrows_the_viewer_first() {
    assert_eq!(
        Allowed::from(&Grants::new([])),
        Allowed {
            git: false,
            tokens: None,
        }
    );
    assert_eq!(
        Allowed::from(&Grants::new([Grant::History])),
        Allowed {
            git: true,
            tokens: None,
        }
    );
    assert_eq!(
        Allowed::from(&Grants::new([Grant::Product, Grant::Model { tokens: 100 }])),
        Allowed {
            git: true,
            tokens: Some(100),
        }
    );
    let viewer = Ctx::pressed("octocat", true).expect("a pressed ctx");
    let grants = Grants::new([Grant::Product, Grant::Model { tokens: 100 }]).for_ctx(&viewer);
    assert_eq!(
        Allowed::from(&grants),
        Allowed {
            git: true,
            tokens: None,
        },
        "a viewer kept its model"
    );
}
