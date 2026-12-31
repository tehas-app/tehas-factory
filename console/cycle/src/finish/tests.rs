//! `tehas-cycle finish` against real git repositories in a scratch directory and
//! the ports' fake code host: the case says what the remote holds and what the
//! code host answers, and reads what the run did to the branch, to the remote,
//! to the tree beside it, to the calls of the host and to the fake's writes. No
//! case reaches GitHub, a token or the network.

use super::plan::{body, title, Plan};
use super::run::{has_commits, issue_branch_of, Why, REFUSED_REMOTE};
use super::scratch::Scratch;
use super::sender::{plain, Sandbox};
use super::{finish, Finished, Ports};
use crate::finish::cmd::{asked, asked_of_git, missing, stoppable, within, Done, Live, GROWN};
use crate::finish::Host;
use crate::host_git::{Call, Limit, Read, Room};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tehas_core::accounts::Accounts;
use tehas_core::broken_off;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{write_exe, GIT_BIN};
use tehas_ports::fake::{
    ChangeSpec, CodeHostOp, FakeSite, Fault, Faulty, Op, World as FakeWorld, FACTORY,
};
use tehas_ports::{
    Actor, Body, Bound, Caller, ChangeFilter, ChangeStates, NewChange, Refusal, Scope, Site, Write,
};

mod memory;

/// The call that most cases of a host make.
const REFS: Call = Call::Reads(Read::Refs);
mod reach;
mod real;

/// The scratch root of one case.
fn root(name: &str) -> TestDir {
    TestDir::new(&format!("finish-{name}"))
}

/// What every git call of a case is given: one author, so a commit needs no
/// setting of the host, and one default branch, whatever the host prefers.
const WHO: [&str; 6] = [
    "-c",
    "user.email=tehas@invalid",
    "-c",
    "user.name=tehas",
    "-c",
    "init.defaultBranch=main",
];

/// The git of a case, with nothing to read and none of the machine's settings:
/// a filter that they name, git-lfs in the sandbox image, would run on its files.
fn git_command() -> Command {
    let mut git = tehas_core::testing::git();
    git.args(WHO).stdin(Stdio::null());
    git
}

fn git(args: &[&str]) -> String {
    git_s(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>())
}

fn git_in(dir: &Path, args: &[&str]) -> String {
    let all: Vec<String> = std::iter::once("-C".to_string())
        .chain(std::iter::once(dir.display().to_string()))
        .chain(args.iter().map(|s| s.to_string()))
        .collect();
    git_s(&all)
}

/// The same ask of git, given owned words, for a caller that built them.
fn git_s(args: &[String]) -> String {
    let out = git_command()
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("git {args:?}: {e}"));
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// The world of a case: the bare origin, the clone that makes the origin's
/// branches, the home, the kept workspace of issue 7, and the fake code host.
struct World {
    dir: TestDir,
    origin: PathBuf,
    seed: PathBuf,
    home: PathBuf,
    work_dir: PathBuf,
    workspace: PathBuf,
    site: FakeWorld,
}

impl World {
    /// `<dir>/origin.git` with one commit on `main`, `<dir>/seed` beside it, and
    /// `<dir>/home/work/` for the workspace.
    fn new(name: &str) -> World {
        let dir = root(name);
        let origin = dir.join("origin.git");
        let seed = dir.join("seed");
        let home = dir.join("home");
        fs::create_dir_all(&home).unwrap();
        git(&["init", "--quiet", "--bare", &origin.display().to_string()]);
        // A bare `init` of the default branch names a ref that does not exist
        // yet, and `git clone` of such a remote fetches nothing: the HEAD of the
        // remote is pointed at `main` once the seed has made that commit, which
        // is what a remote with history answers with.
        git(&[
            "--git-dir",
            &origin.display().to_string(),
            "symbolic-ref",
            "HEAD",
            "refs/heads/main",
        ]);
        git(&["init", "--quiet", "-b", "main", &seed.display().to_string()]);
        fs::write(seed.join("readme.md"), "one\n").unwrap();
        git_in(&seed, &["add", "-A"]);
        git_in(&seed, &["commit", "--quiet", "-m", "one"]);
        // The origin is filled by fetch and never by push: a bare repository
        // takes objects and refs from a fetch of the seed, which is the
        // repository the case makes its branches in.
        git(&[
            "--git-dir",
            &origin.display().to_string(),
            "fetch",
            "--quiet",
            &seed.display().to_string(),
            "+refs/heads/main:refs/heads/main",
        ]);
        git_in(
            &seed,
            &["remote", "add", "origin", &origin.display().to_string()],
        );
        let work_dir = home.join("work/widget");
        fs::create_dir_all(&work_dir).unwrap();
        World {
            workspace: home.join("work/widget-7"),
            site: pushed_site(),
            origin,
            seed,
            work_dir,
            home,
            dir,
        }
    }

    /// The kept workspace: a clone of the origin with the issue's branch, whose
    /// one commit sits on `main`. The branch is given whole, so a case can name
    /// another issue's branch or a name of its own.
    fn kept(&self, branch: &str, files: &[(&str, &str)]) {
        let _ = fs::remove_dir_all(&self.workspace);
        let ws = self.dir.join("ws");
        git(&[
            "clone",
            "--quiet",
            &self.origin.display().to_string(),
            &ws.display().to_string(),
        ]);
        git_in(&ws, &["checkout", "--quiet", "-b", branch, "origin/main"]);
        for (name, text) in files {
            fs::write(ws.join(name), text).unwrap();
        }
        git_in(&ws, &["add", "-A"]);
        git_in(&ws, &["commit", "--quiet", "-m", "the change"]);
        fs::rename(&ws, &self.workspace).unwrap();
    }

    /// The workspace's own branch, fetched into the seed and into the remote
    /// under the same name. The objects of a case's branch are the workspace's,
    /// so the seed is filled from the workspace and the remote from the seed, and
    /// the case makes a ref of the remote without a push anywhere.
    fn share_branch_with_the_remote(&self, branch: &str) {
        let from = format!("{}", self.workspace.display());
        for store in [&self.seed, &self.origin] {
            // A bare repository is asked of its own directory; the seed is a
            // working repository and is asked of the checkout, which is where
            // its objects live.
            let where_ = if store == &self.origin {
                "--git-dir".to_string()
            } else {
                "-C".to_string()
            };
            git(&[
                &where_,
                &store.display().to_string(),
                "fetch",
                "--quiet",
                &from,
                &format!("+refs/heads/{branch}:refs/heads/{branch}"),
            ]);
        }
    }

    /// A commit of the case's own, on the seed under `branch`, and that branch
    /// fetched into the remote under the same name. The seed is where the case's
    /// objects are made; the remote takes them by fetch, which is how a bare
    /// repository is filled without a push anywhere.
    fn seed_commit(&self, branch: &str, name: &str, text: &str, subject: &str) {
        git_in(&self.seed, &["checkout", "--quiet", "-B", branch, "main"]);
        fs::write(self.seed.join(name), text).unwrap();
        git_in(&self.seed, &["add", "-A"]);
        git_in(&self.seed, &["commit", "--quiet", "-m", subject]);
        let from = format!("{}", self.seed.display());
        git(&[
            "--git-dir",
            &self.origin.display().to_string(),
            "fetch",
            "--quiet",
            &from,
            &format!("+refs/heads/{branch}:refs/heads/{branch}"),
        ]);
        git_in(&self.seed, &["checkout", "--quiet", "main"]);
    }

    /// A commit of the case's own on the remote's default branch.
    fn remote_commit(&self, name: &str, text: &str, subject: &str) {
        self.seed_commit("main", name, text, subject);
    }

    /// The remote's default branch taken to the commit `sha`, whose objects the
    /// workspace holds: a case uses it to ask what happens when the issue's
    /// branch has nothing over the default branch, and the remote's `main` and
    /// that branch become one commit. `sha` is the commit of a branch the case
    /// shares with the seed and the remote, so the name git is asked for is a
    /// name that exists, and not a number written out by the case.
    fn remote_main_at(&self, sha: &str) {
        let name = self.name_at(sha);
        assert!(!name.is_empty(), "{sha} is no branch of the workspace");
        git_in(&self.seed, &["update-ref", "refs/heads/main", &name]);
        let from = format!("{}", self.seed.display());
        git(&[
            "--git-dir",
            &self.origin.display().to_string(),
            "fetch",
            "--quiet",
            &from,
            "+refs/heads/main:refs/heads/main",
        ]);
    }

    /// The name of a branch of the workspace that stands at `sha`, or nothing
    /// when the case shared no such branch. The workspace is a clone and its
    /// refs are its own, so the ask is made of it and not of the seed.
    fn name_at(&self, sha: &str) -> String {
        let out = git_command()
            .args(["-C"])
            .arg(&self.workspace)
            .args(["for-each-ref", "--format=%(objectname) %(refname:short)"])
            .arg("refs/heads/")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        text.lines()
            .find(|l| l.starts_with(sha))
            .and_then(|l| l.split_whitespace().nth(1))
            .map(str::to_string)
            .unwrap_or_default()
    }

    /// Whether the remote holds a branch.
    fn remote_has(&self, branch: &str) -> bool {
        git_command()
            .args(["--git-dir"])
            .arg(&self.origin)
            .args(["rev-parse", "--verify", "--quiet"])
            .arg(format!("refs/heads/{branch}"))
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// The subjects of a branch of the remote, oldest first.
    fn remote_log(&self, branch: &str) -> Vec<String> {
        let out = git_command()
            .args(["--git-dir"])
            .arg(&self.origin)
            .args(["log", "--format=%s", "--reverse"])
            .arg(branch)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// The subject the workspace's own branch stands at, or nothing when it is
    /// gone: what a run must never change.
    fn head_of(&self, branch: &str) -> Option<String> {
        let out = git_command()
            .args(["-C"])
            .arg(&self.workspace)
            .args(["log", "-1", "--format=%s"])
            .arg(branch)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// The names beside the workspace that hold a run's tree: what a run that
    /// finished leaves none of.
    fn left(&self) -> Vec<String> {
        fs::read_dir(self.plan().scratch_parent())
            .map(|d| {
                d.flatten()
                    .filter_map(|e| e.file_name().to_str().map(str::to_string))
                    .filter(|n| n.contains(".finish"))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The run's words.
    fn plan(&self) -> Plan {
        Plan {
            issue: 7,
            repo: "acme/widget".to_string(),
            home: self.home.clone(),
            work_dir: self.work_dir.clone(),
            default: "main".to_string(),
            reason: "a flaky test in a file this change does not touch".to_string(),
            remote: Some(self.origin.display().to_string()),
            bot: "tehas-bot[bot]".to_string(),
            allowed: vec!["alice".to_string(), "bob".to_string()],
        }
    }

    /// The ports of a run over the case's fake code host, acting as the
    /// factory. `alice` and `bob` are allowed, with no recorded id.
    fn ports(&self) -> Ports {
        ports_of(&FakeSite::new(&self.site))
    }

    /// The same ports, with every call of `op` answered by `fault`.
    fn faulty(&self, op: Op, fault: Fault) -> Ports {
        ports_of(&Faulty::new(FakeSite::new(&self.site)).on(op, fault))
    }

    /// An open change of the fake code host.
    fn change(&self, n: u64, head: &str, f: impl FnOnce(ChangeSpec) -> ChangeSpec) {
        let _ = self.site.clone().change(n, head, f);
    }

    /// The drafts the run opened on the code host, in the order it opened them.
    fn drafts(&self) -> Vec<NewChange> {
        self.site
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                Write::OpenChange(new) => Some(new),
                _ => None,
            })
            .collect()
    }

    /// Where a person opens the open change of `finish/issue-7` on the code host.
    fn draft_link(&self) -> String {
        self.draft_link_of("finish/issue-7")
    }

    /// Where a person opens the open change of `head` on the code host.
    fn draft_link_of(&self, head: &str) -> String {
        let mut ports = self.ports();
        let all = ports
            .code_host
            .changes(
                &ChangeFilter {
                    states: ChangeStates::Open,
                    ..Default::default()
                },
                Bound::new(1000).unwrap(),
            )
            .unwrap();
        all.items()
            .iter()
            .find(|c| c.head.as_str() == head)
            .map(|c| c.link.as_str().to_string())
            .unwrap_or_default()
    }

    /// A hook of the kept workspace, as an agent that wrote the tree leaves one:
    /// under `<workspace>/.git/hooks`, named for the command that runs it, said
    /// to have run by the file it touches and refused by the status it ends with.
    /// The pins of a call of git are what keeps it from running.
    fn plant(&self, name: &str, touch: &str, status: i32) {
        let dir = self.workspace.join(".git/hooks");
        fs::create_dir_all(&dir).unwrap();
        let hook = dir.join(name);
        write_exe(
            &hook,
            format!("#!/bin/sh\ntouch '{touch}'\nexit {status}\n"),
        )
        .unwrap();
    }

    /// The host of a case: the host's git, and no gh.
    fn host(&self) -> Case {
        Case {
            git: git_program(),
            calls: Vec::new(),
            held: nobody(),
            sender: plain(),
            ended: 0,
            after_fetch: None,
        }
    }

    /// The host a run is really given, aimed at the host's git, or at `git`:
    /// the run asks no other program.
    fn live(&self, git: &Path) -> Live {
        live(git)
    }
}

/// The fake code host of a case. The run pushes to the case's own bare
/// repository and not to the fake, so the fake is given the branch the run
/// pushes, `finish/issue-7`, up front: it opens a change only from a branch it
/// holds.
fn pushed_site() -> FakeWorld {
    let site = FakeWorld::new();
    site.push("finish/issue-7", "the change", FACTORY);
    site
}

/// A finish's ports from `site`, acting as the factory.
fn ports_of(site: &dyn Site) -> Ports {
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("finish"));
    Ports {
        code_host: site.code_host(&by, c).unwrap(),
        writes: site.code_host_writes(&by, c).unwrap(),
        accounts: Accounts::new(vec!["alice".into(), "bob".into()], BTreeMap::new()),
        bot_id: Some(1),
    }
}

/// What docker says of a workspace that no container has.
fn nobody() -> Done {
    Done {
        status: Some(0),
        out: String::new(),
        err: String::new(),
        ours: None,
    }
}

/// The container of a run, for a host that is given another one or none.
fn reader() -> Sandbox {
    Sandbox {
        image: "case-image".into(),
        user: "1000:1000".into(),
        name: "tehas-finish-7-41".into(),
        build: "/h/sandbox/build.sh".into(),
    }
}

/// Where the host's git stands.
fn git_program() -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| Path::new(d).join("git"))
        .find(|p| p.is_file())
        .map(|p| p.display().to_string())
        .expect("git is on PATH")
}

/// The host of a case: the real git, and every call it was asked, program and
/// words. The run asks the name `git` and the host decides where it is.
struct Case {
    git: String,
    calls: Vec<(String, Vec<String>)>,
    /// What docker says of who has the workspace.
    held: Done,
    /// How git starts its sending side.
    sender: String,
    /// How often the run had its sending side ended.
    ended: u32,
    /// What happens to the workspace once it was fetched from.
    after_fetch: Option<Box<dyn FnOnce()>>,
}

impl Case {
    /// Whether a call of git had `word` among its words. A run asks no other
    /// program.
    fn asked_git(&self, word: &str) -> bool {
        self.calls
            .iter()
            .any(|(p, args)| p == "git" && args.iter().any(|a| a == word))
    }
}

impl Host for Case {
    fn run(&mut self, program: &str, args: &[String], dir: &Path, call: Call) -> Done {
        assert!(call.is_of(args), "{args:?}");
        self.calls.push((program.to_string(), args.to_vec()));
        // The pins are part of the ask and not of the host, so a case reads them
        // the way the host does and answers a git call made without them the way
        // `Live` does. A rule that built one is a rule that would let the
        // workspace's own hooks run on a host.
        if program == "git" && !asked_of_git(args) {
            return Done {
                status: None,
                out: String::new(),
                err: "a call of git was asked without the pins".to_string(),
                ours: None,
            };
        }
        let program = match program {
            "git" => &self.git,
            other => {
                return Done {
                    status: None,
                    out: String::new(),
                    err: format!("{other} is no program of a case"),
                    ours: None,
                }
            }
        };
        // A run asks nothing of a tree that holds no repository: the command
        // refuses one before it calls anything, so a case that reached here that
        // way is a case that skipped a rule. A directory of the run's own scratch
        // is not a repository either, so the ask is made of git itself.
        if !dir.is_dir() {
            return Done {
                status: Some(0),
                out: String::new(),
                err: format!("{} is no directory", dir.display()),
                ours: None,
            };
        }
        if program == "git"
            && !args.iter().any(|a| a == "init")
            && !git_command()
                .args(["rev-parse", "--git-dir"])
                .current_dir(dir)
                .stdin(Stdio::null())
                .output()
                .is_ok_and(|o| o.status.success())
        {
            return Done {
                status: Some(0),
                out: String::new(),
                err: format!("{} holds no repository", dir.display()),
                ours: None,
            };
        }
        let out = Command::new(program)
            .args(args)
            .current_dir(dir)
            .stdin(Stdio::null())
            .env_remove("GIT_CONFIG_GLOBAL")
            .env_remove("GIT_CONFIG_SYSTEM")
            // The host's git has no name: who commits is the run's to say.
            .env_remove("GIT_COMMITTER_NAME")
            .env_remove("GIT_COMMITTER_EMAIL")
            .env_remove("EMAIL")
            .env_remove("XDG_CONFIG_HOME")
            .env("HOME", "/nonexistent")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            // A remote the code host names is a URL of a site: git refuses
            // its transport rather than reach the network.
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env_remove("GH_TOKEN")
            .env_remove("GITHUB_TOKEN")
            .output()
            .expect("the program runs");
        if args.iter().any(|a| a == "--update-shallow") {
            if let Some(then) = self.after_fetch.take() {
                then();
            }
        }
        Done {
            status: out.status.code(),
            out: String::from_utf8_lossy(&out.stdout).into_owned(),
            err: String::from_utf8_lossy(&out.stderr).into_owned(),
            ours: None,
        }
    }

    fn holders(&mut self, _workspace: &Path) -> Done {
        self.held.clone()
    }

    fn unready(&mut self) -> Option<String> {
        None
    }

    fn sender(&self, _workspace: &Path) -> String {
        self.sender.clone()
    }

    fn end_sender(&mut self) {
        self.ended += 1;
    }

    fn clean(&mut self, dir: &Path) {
        if dir.exists() {
            let _ = fs::remove_dir_all(dir);
        }
    }

    fn stop(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        std::sync::Arc::default()
    }
}

#[test]
fn the_work_a_stopped_cycle_left_is_pushed_and_opened_as_a_draft() {
    let w = World::new("draft");
    w.kept("feature/issue-7-default", &[("a.txt", "the change\n")]);
    // The remote moved on while the cycle stopped: the rebase is what makes the
    // draft something a reviewer can merge.
    w.remote_commit("other.md", "later\n", "later");
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert_eq!(got.url, w.draft_link());
    // The new branch holds the cycle's commit over the remote's main; the
    // cycle's own branch stands where the cycle left it.
    assert_eq!(
        w.remote_log("finish/issue-7"),
        vec!["one", "later", "the change"]
    );
    assert_eq!(
        w.head_of("feature/issue-7-default").as_deref(),
        Some("the change")
    );
    assert_eq!(w.left(), Vec::<String>::new(), "the run left a tree behind");
    // One draft, of the pushed branch into the default branch, that closes
    // the issue, with the run's own title and body. No gh is asked.
    let drafts = w.drafts();
    assert_eq!(drafts.len(), 1, "{drafts:?}");
    let d = &drafts[0];
    assert!(d.draft);
    assert_eq!(d.head.as_str(), "finish/issue-7");
    assert_eq!(d.base.as_str(), "main");
    assert_eq!(
        d.closes.iter().map(|n| n.get()).collect::<Vec<_>>(),
        vec![7]
    );
    assert_eq!(d.title, title(7));
    let Body::Text(body) = &d.body else {
        panic!("the body is no text: {:?}", d.body)
    };
    assert!(body.contains("Fixes #7."), "{body}");
    assert!(
        body.contains("a flaky test"),
        "the reason is the asker's: {body}"
    );
    assert!(
        body.contains(
            "Nothing here is vouched for by the cycle's gate: the finish rebased this branch onto"
        ),
        "{body}"
    );
    assert!(!body.contains("did not pass"), "{body}");
    assert!(!got.url.is_empty());
    assert!(!h.calls.iter().any(|(p, _)| p == "gh"), "{:?}", h.calls);
}

/// A directory holding `git` and nothing else, as a `PATH`: the path a case
/// asks the finish's lookups with when the tool is meant not to stand.
fn toolless_path(dir: &Path) -> String {
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).unwrap();
    std::os::unix::fs::symlink(git_program(), bin.join(GIT_BIN)).unwrap();
    bin.display().to_string()
}

/// Served, the finish builds its host and asks its ports with the tool not
/// on the path: the rebase, the count of the open pull requests and the
/// draft all cross, and the tool runs nowhere.
#[test]
fn a_served_finish_builds_its_host_and_asks_its_ports_without_the_tool() {
    let w = World::new("served-no-tool");
    w.kept("feature/issue-7-default", &[("a.txt", "the change\n")]);
    let mut host = Live::on_path(&toolless_path(&w.dir), reader())
        .expect("served, the tool's absence is no refusal")
        .with_no_container();
    let mut ports = w.ports();
    let got = finish(&w.plan(), &mut host, &mut ports);
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert_eq!(got.url, w.draft_link(), "the draft did not cross the ports");
    assert!(w.remote_has("finish/issue-7"), "the branch was not pushed");
    assert_eq!(w.drafts().len(), 1, "{:?}", w.drafts());
}

/// No lookup of the tool is made on any path: the host is built whether the
/// tool stands on the path or not, and is aimed at no program of it. git is
/// wanted all the same: it runs every step of a run.
#[test]
fn the_host_is_built_whether_the_tool_stands_or_not_and_git_is_wanted() {
    let w = World::new("lookups");
    Live::on_path(&toolless_path(&w.dir), reader()).expect("built with the tool not on the path");
    tehas_core::testing::stub_gh(w.dir.join("bin"), "exit 0").unwrap();
    Live::on_path(&w.dir.join("bin").display().to_string(), reader())
        .expect("built with the tool on the path too");
    let bare = w.dir.join("bare");
    fs::create_dir_all(&bare).unwrap();
    let why = Live::on_path(&bare.display().to_string(), reader()).expect_err("git is wanted");
    assert_eq!(why, "git is not on PATH");
}

#[test]
fn a_shallow_workspace_is_rebased_onto_a_default_branch_that_moved_past_its_depth() {
    let w = World::new("shallow");
    for n in 0..4 {
        w.remote_commit(&format!("old-{n}.md"), "old\n", &format!("old {n}"));
    }
    // The workspace as a cycle's is made: the default branch alone, two
    // commits of its history.
    let ws = w.dir.join("ws");
    git(&["init", "--quiet", "-b", "main", &ws.display().to_string()]);
    let origin = w.origin.display().to_string();
    git_in(&ws, &["remote", "add", "origin", &origin]);
    git_in(
        &ws,
        &[
            "fetch",
            "--quiet",
            "--depth=2",
            &origin,
            "+refs/heads/main:refs/remotes/origin/main",
        ],
    );
    git_in(
        &ws,
        &[
            "checkout",
            "--quiet",
            "-b",
            "feature/issue-7",
            "origin/main",
        ],
    );
    fs::write(ws.join("a.txt"), "the change\n").unwrap();
    git_in(&ws, &["add", "-A"]);
    git_in(&ws, &["commit", "--quiet", "-m", "the change"]);
    assert_eq!(
        git_in(&ws, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    fs::rename(&ws, &w.workspace).unwrap();
    // The default branch moves on by more than the workspace's depth.
    for n in 0..5 {
        w.remote_commit(&format!("new-{n}.md"), "new\n", &format!("new {n}"));
    }
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    let mut want = vec!["one".to_string()];
    want.extend((0..4).map(|n| format!("old {n}")));
    want.extend((0..5).map(|n| format!("new {n}")));
    want.push("the change".to_string());
    assert_eq!(w.remote_log("finish/issue-7"), want);
    assert_eq!(w.left(), Vec::<String>::new(), "the run left a tree behind");
}

#[test]
fn a_workspace_that_is_not_there_is_refused() {
    let w = World::new("no-workspace");
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.url, "");
    assert!(got.why.contains("is not a directory"), "{}", got.why);
    assert!(w.left().is_empty());
    assert_eq!(w.site.sent(), 0, "nothing was asked of the code host");
}

#[test]
fn a_workspace_of_no_repository_is_refused() {
    let w = World::new("not-a-repository");
    fs::create_dir_all(&w.workspace).unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.contains("no git repository"), "{}", got.why);
}

#[test]
fn a_workspace_that_holds_no_branch_of_the_issue_is_refused() {
    let w = World::new("no-branch");
    // A clone of main, which holds no branch of the issue at all.
    let _ = fs::remove_dir_all(&w.workspace);
    git(&[
        "clone",
        "--quiet",
        &w.origin.display().to_string(),
        &w.workspace.display().to_string(),
    ]);
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("holds no branch of issue #7"),
        "{}",
        got.why
    );
    assert!(w.left().is_empty());
}

#[test]
fn a_branch_of_another_issue_is_not_this_issue_s_branch() {
    let w = World::new("wrong-issue");
    w.kept("feature/issue-8-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("holds no branch of issue #7"),
        "{}",
        got.why
    );
    assert!(!w.remote_has("finish/issue-7"));
}

#[test]
fn a_branch_named_without_a_slug_is_still_the_issue_s() {
    let w = World::new("no-slug");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "{}", got.why);
    assert!(w.remote_has("finish/issue-7"));
}

/// A stopped lean cycle left its work on `lean/issue-<n>`, the one name lean
/// gives a branch.
#[test]
fn the_work_of_a_lean_cycle_is_finished_from_its_own_branch() {
    let w = World::new("lean");
    w.kept("lean/issue-7", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "{}", got.why);
    assert!(w.remote_has("finish/issue-7"));

    let w = World::new("lean-other");
    w.kept("lean/issue-70", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("holds no branch of issue #7"),
        "{}",
        got.why
    );
    assert!(!w.remote_has("finish/issue-7"));
}

#[test]
fn work_that_was_never_committed_is_refused() {
    let w = World::new("uncommitted");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    fs::write(w.workspace.join("unseen.txt"), "nobody looked at this\n").unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("never committed"),
        "uncommitted work is refused: {}",
        got.why
    );
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
    assert!(w.left().is_empty());
}

#[test]
fn a_branch_with_no_commit_over_the_default_branch_is_refused() {
    let w = World::new("nothing-over");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    // The remote's main is the branch's own commit: there is nothing to open.
    // The branch's objects go to the seed and the remote first, by name.
    w.share_branch_with_the_remote("feature/issue-7-default");
    let head = git_in(&w.workspace, &["rev-parse", "feature/issue-7-default"]);
    w.remote_main_at(head.trim());
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("no commit over"),
        "a branch of nothing is refused: {}",
        got.why
    );
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
}

#[test]
fn an_issue_that_already_has_an_open_pull_request_is_refused() {
    // Each change is the factory's own, the fake's account of ours. An allowed
    // account's change counts only with its recorded id, which the fake's
    // accounts cannot carry: core's `own_change` tests hold that case.
    for (what, n, head, text) in [
        (
            "its-head-is-the-issue-s-branch",
            9,
            "feature/issue-7-default",
            "",
        ),
        (
            "its-body-closes-the-issue",
            10,
            "someone-else",
            "Closes #7 and nothing else.",
        ),
        (
            "its-head-is-the-branch-this-run-would-push",
            12,
            "finish/issue-7",
            "",
        ),
    ] {
        let w = World::new(what);
        w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
        w.change(n, head, |c| c.body(text));
        let link = w.draft_link_of(head);
        assert!(!link.is_empty(), "{what}");
        let mut h = w.host();
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        assert_eq!(
            got.why,
            format!("the issue already has an open pull request, {link}"),
            "{what}"
        );
        assert!(!w.remote_has("finish/issue-7"), "{what}");
        assert!(w.drafts().is_empty(), "{what}");
        assert!(w.left().is_empty(), "{what}");
    }
}

#[test]
fn the_finish_reads_the_open_pull_requests_whole_past_a_thousand() {
    // The change that closes the issue stands at 1001: a finish that read
    // only ten pages of the open pull requests would miss it and open a
    // draft beside it. The bound is the poll's.
    let w = World::new("closer-past-a-thousand");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    for n in 1..=1000 {
        w.change(n, &format!("idle-{n}x"), |c| c.body(""));
    }
    w.change(1001, "someone-else", |c| {
        c.body("Closes #7 and nothing else.")
    });
    let mut ports = w.ports();
    let all = ports
        .code_host
        .changes(
            &ChangeFilter {
                states: ChangeStates::Open,
                bodies: true,
                ..Default::default()
            },
            Bound::new(100 * tehas_ports::OPEN_PULLS_PAGES_MAX).unwrap(),
        )
        .unwrap();
    let link = all
        .items()
        .iter()
        .find(|c| c.head.as_str() == "someone-else")
        .map(|c| c.link.as_str().to_string())
        .unwrap_or_default();
    assert!(!link.is_empty(), "the closer is read whole");
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(
        got.why,
        format!("the issue already has an open pull request, {link}")
    );
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
    assert!(w.left().is_empty());
}

#[test]
fn a_pull_request_that_names_nothing_is_not_the_issue_s() {
    let w = World::new("other-pr");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    // `#70` and `#7x` name no issue, and a head of the wrong number names none.
    w.change(11, "feature/issue-70-x", |c| {
        c.body("see issue #70 and fix #7x")
    });
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "{}", got.why);
    assert!(w.remote_has("finish/issue-7"));
}

#[test]
fn a_pull_request_the_factory_did_not_open_does_not_stop_the_run() {
    // An outsider's change on a branch of the repository, naming the issue by
    // its head and its body. Forks, a missing author and an allowed login
    // without its recorded id are `own_change`'s, tested in core.
    let w = World::new("outsider-named");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    w.change(20, "feature/issue-7-default", |c| {
        c.body("Fixes #7.").author("mallory")
    });
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "{}", got.why);
    assert!(w.remote_has("finish/issue-7"));
    assert_eq!(w.drafts().len(), 1);
    // An outsider's change whose head is the name the run pushes, and an
    // allowed login's that names the issue with no recorded id: neither stops
    // the push. The fake then refuses a second open change of one head.
    let w = World::new("outsider-pushed");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    w.change(21, "finish/issue-7", |c| c.author("mallory"));
    w.change(22, "other", |c| c.body("Fixes #7.").author("alice"));
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        !got.why.contains("already has an open pull request"),
        "{}",
        got.why
    );
    assert!(w.remote_has("finish/issue-7"));
}

#[test]
fn a_list_that_cannot_be_read_is_a_refusal() {
    // Every failure of the list but a cut one is the one refusal, and the log
    // keeps the code host's line. Paging, and an answer that does not parse
    // or that says more pages follow and names none, are the adapter's: they
    // reach the run as one of these.
    for fault in [
        Fault::Unreachable,
        Fault::Timeout,
        Fault::SignedOut,
        Fault::Malformed,
        Fault::Inconsistent,
    ] {
        let w = World::new(&format!("list-fails-{fault:?}"));
        w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
        let mut h = w.host();
        let mut ports = w.faulty(Op::CodeHost(CodeHostOp::Changes), fault);
        let got = finish(&w.plan(), &mut h, &mut ports);
        assert_eq!(
            got.why, "the open pull requests could not be read",
            "{fault:?}"
        );
        assert_eq!(got.said, fault.outcome().line(), "{fault:?}");
        assert!(!w.remote_has("finish/issue-7"), "{fault:?}");
        assert!(w.drafts().is_empty(), "{fault:?}");
        assert!(w.left().is_empty(), "{fault:?}");
    }
}

#[test]
fn the_issues_pull_request_past_the_first_hundred_is_found() {
    // A hundred changes of other names before the issue's: the code host gives
    // the list whole, its pages being the adapter's.
    let w = World::new("list-long");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    for n in 100..200 {
        w.change(n, &format!("other-{n}"), |c| c);
    }
    w.change(300, "x", |c| c.body("Fixes #7."));
    let link = w.draft_link_of("x");
    assert!(!link.is_empty());
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.ends_with(&link), "{}", got.why);
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
}

/// The list is read first, and then the factory's own pull requests by
/// number: the one of the pushed name and the one that names the issue each
/// stop the run.
#[test]
fn the_factory_s_own_pull_requests_are_asked_by_number() {
    for (own, text) in [("finish/issue-7", "Words."), ("work-60", "Closes #7")] {
        let w = World::new(&format!("own-parts-{own}").replace('/', "-"));
        w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
        let _ = w.site.clone().bodies_by_number();
        w.change(50, "work-50", |c| {
            c.fork(true).author("mallory").body("Closes #7")
        });
        w.change(60, own, |c| c.body(text));
        let mut h = w.host();
        let got = finish(&w.plan(), &mut h, &mut w.ports());
        let link = w.draft_link_of(own);
        assert_eq!(
            got.why,
            format!("the issue already has an open pull request, {link}")
        );
        assert!(!w.remote_has("finish/issue-7"));
        assert!(w.drafts().is_empty(), "a draft was opened");
    }
}

/// A part that cannot be read refuses the run as the list does.
#[test]
fn a_part_that_cannot_be_read_is_a_refusal() {
    let w = World::new("part-fails");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    w.change(60, "work-60", |c| c.body("Words."));
    let mut h = w.host();
    let site = Faulty::new(FakeSite::new(&w.site))
        .on(Op::CodeHost(CodeHostOp::Changes), Fault::Malformed)
        .after(1);
    let got = finish(&w.plan(), &mut h, &mut ports_of(&site));
    assert_eq!(got.why, "the open pull requests could not be read");
    assert_eq!(got.said, Fault::Malformed.outcome().line());
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty());
}

#[test]
fn a_list_not_read_whole_is_a_refusal() {
    let w = World::new("list-cut");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::Changes), Fault::Cut);
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert_eq!(got.why, "the open pull requests could not be read whole");
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
}

#[test]
fn a_name_already_on_the_remote_is_refused() {
    let w = World::new("already-pushed");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    w.seed_commit(
        "finish/issue-7",
        "already.txt",
        "the name is taken\n",
        "a branch of that name",
    );
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        got.why.contains("already a branch of the remote"),
        "{}",
        got.why
    );
    assert!(w.drafts().is_empty(), "a draft was opened");
    assert!(w.left().is_empty());
}

#[test]
fn a_rebase_that_conflicts_leaves_no_tree_and_no_branch() {
    let w = World::new("conflict");
    w.kept(
        "feature/issue-7-default",
        &[("a.txt", "the cycle's line\n")],
    );
    // The same line, changed on both sides: the rebase cannot settle it.
    w.remote_commit("a.txt", "the remote's line\n", "other side");
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "the rebase onto origin/main conflicts");
    // git quotes the cycle's commit subject: neither the rule nor the log keeps it.
    assert_eq!(got.said, broken_off::NOT_SHOWN);
    assert_eq!(got.url, "");
    assert!(!w.remote_has("finish/issue-7"), "nothing was pushed");
    assert_eq!(
        w.head_of("feature/issue-7-default").as_deref(),
        Some("the change"),
        "the workspace's branch moved"
    );
    assert_eq!(w.left(), Vec::<String>::new(), "the tree was left behind");
    // git's own record of the worktree went with the tree: the workspace names
    // only itself.
    let listed = git_in(&w.workspace, &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
    assert!(w.drafts().is_empty(), "a draft was opened");
}

#[test]
fn a_push_the_remote_refuses_is_not_tried_again() {
    let w = World::new("push-fails");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    // The remote's own answer to a push, its hook: the run cannot know why.
    let hook = w.origin.join("hooks/pre-receive");
    write_exe(&hook, "#!/bin/sh\nexit 1\n").unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(got.why.contains("could not be pushed"), "{}", got.why);
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty(), "a draft was opened");
    assert_eq!(w.left(), Vec::<String>::new());
}

#[test]
fn a_draft_that_cannot_be_opened_keeps_its_branch_for_the_next_ask() {
    let w = World::new("create-fails");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let fault = Fault::Unreachable;
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::OpenChange), fault);
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert!(
        got.why.contains("pull request could not be opened"),
        "{}",
        got.why
    );
    assert_eq!(got.said, fault.outcome().line());
    assert_eq!(got.url, "");
    assert!(w.drafts().is_empty());
    // The push is the half that cannot be undone here and it stands: the branch is
    // there for a reviewer, and nothing is left in the work directory.
    assert!(w.remote_has("finish/issue-7"));
    assert_eq!(w.left(), Vec::<String>::new());
    // The refusal says so, because the next ask is refused by that branch: it
    // names the branch and what clears it.
    assert!(
        got.why
            .contains("finish/issue-7 was pushed and stands on the remote"),
        "{}",
        got.why
    );
    assert!(got.why.contains("delete the branch"), "{}", got.why);
    // The next ask finds the name on the remote and refuses rather than pushing
    // the same commits a second time.
    let mut h = w.host();
    let again = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        again.why.contains("already a branch of the remote"),
        "{}",
        again.why
    );
}

#[test]
fn a_draft_whose_answer_was_lost_but_was_opened_is_found_on_its_head() {
    // The answer was lost after the ask went out and the code host opened it:
    // one list of the pushed head finds it, and the run reports its link.
    let w = World::new("answer-lost-opened");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let fault = Fault::TimeoutMaybe { applied: true };
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::OpenChange), fault);
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert_eq!(got.why, "");
    assert_eq!(w.drafts().len(), 1);
    assert!(got.url.ends_with("/1"), "{}", got.url);
    assert!(w.remote_has("finish/issue-7"));
    assert_eq!(w.left(), Vec::<String>::new());
}

#[test]
fn a_draft_whose_answer_was_lost_and_is_not_there_may_have_been_opened() {
    // The list of the head finds none: the run cannot say the open failed,
    // only that it may have been opened, and the branch stands.
    let w = World::new("answer-lost");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let fault = Fault::TimeoutMaybe { applied: false };
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::OpenChange), fault);
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert!(
        got.why
            .starts_with("the pull request may have been opened; finish/issue-7 was pushed and stands on the remote"),
        "{}",
        got.why
    );
    assert_eq!(got.said, fault.outcome().line());
    assert_eq!(got.url, "");
    assert!(w.drafts().is_empty());
    assert!(w.remote_has("finish/issue-7"));
    let mut h = w.host();
    let again = finish(&w.plan(), &mut h, &mut w.ports());
    assert!(
        again.why.contains("already a branch of the remote"),
        "{}",
        again.why
    );
}

#[test]
fn a_finish_with_no_bot_id_refuses_before_it_reads_anything() {
    // With no recorded id, no change counts as the factory's own: an open
    // draft of the issue would go unseen and a second one opened.
    let w = World::new("no-bot-id");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    let mut ports = Ports {
        bot_id: None,
        ..w.ports()
    };
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert_eq!(
        got.why,
        "the factory's own pull requests cannot be told: \
         no user id is recorded for the bot's account in state/account-ids"
    );
    assert!(h.calls.is_empty(), "{:?}", h.calls);
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty());
}

#[test]
fn a_finish_whose_account_ids_cannot_be_read_refuses_before_it_reads_anything() {
    let w = World::new("ids-unread");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let u = tehas_core::accounts::parse_bytes(b"alice 5\nAlice 99\n").unwrap_err();
    let accounts = Accounts::unreadable(vec!["alice".into()], &u);
    let line = accounts.unread().unwrap().to_string();
    let mut h = w.host();
    let mut ports = Ports {
        accounts,
        ..w.ports()
    };
    let got = finish(&w.plan(), &mut h, &mut ports);
    assert_eq!(
        got.why,
        format!("the factory's own pull requests cannot be told: {line}")
    );
    assert!(h.calls.is_empty(), "{:?}", h.calls);
    assert!(!w.remote_has("finish/issue-7"));
    assert!(w.drafts().is_empty());
}

/// Harm: the reason of a refusal is told on the issue, and it held what stood in
/// TEHAS_BRANCH, which any word can be. What git says of it is no part of the reason.
#[test]
fn a_branch_the_remote_has_not_is_named_by_its_setting() {
    for (branch, says) in [
        (
            "hunter2hunter",
            "the branch of TEHAS_BRANCH could not be fetched",
        ),
        (
            "hunter2..hunter",
            "what TEHAS_BRANCH holds is no branch name",
        ),
        ("none", "origin/none could not be fetched"),
    ] {
        let w = World::new("no-such-branch");
        w.kept("feature/issue-7", &[("a.txt", "x\n")]);
        let plan = Plan {
            default: branch.to_string(),
            ..w.plan()
        };
        let got = finish(&plan, &mut w.host(), &mut w.ports());
        assert!(got.why.contains(says), "{branch}: {}", got.why);
        assert!(!got.why.contains("hunter2"), "{}", got.why);
        assert!(!w.remote_has("finish/issue-7"));
    }
}

#[test]
fn a_plan_with_no_remote_pushes_to_the_code_host_s_remote() {
    let w = World::new("host-remote");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let plan = Plan {
        remote: None,
        ..w.plan()
    };
    let want = w
        .ports()
        .code_host
        .remote(tehas_ports::Access::Push)
        .unwrap()
        .url
        .as_str()
        .to_string();
    let mut h = w.host();
    let got = finish(&plan, &mut h, &mut w.ports());
    // The case's git may not reach a site, so the fetch of that remote fails:
    // what matters is that it was the one named.
    assert!(
        got.why.contains("origin/main could not be fetched"),
        "{}",
        got.why
    );
    assert!(
        h.calls.iter().any(|(_, a)| a.ends_with(&[
            "remote".into(),
            "add".into(),
            "origin".into(),
            want.clone()
        ])),
        "{:?}",
        h.calls
    );
    assert!(!w.remote_has("finish/issue-7"));
}

#[test]
fn a_code_host_that_names_no_remote_stops_the_run_before_a_push() {
    let w = World::new("no-remote");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let plan = Plan {
        remote: None,
        ..w.plan()
    };
    let before = git(&[
        "--git-dir",
        &w.origin.display().to_string(),
        "for-each-ref",
        "refs/heads/",
    ]);
    let mut h = w.host();
    let fault = Fault::Forbidden;
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::Remote), fault);
    let got = finish(&plan, &mut h, &mut ports);
    assert_eq!(got.why, "the remote could not be named");
    assert_eq!(got.said, fault.outcome().line());
    assert_eq!(got.url, "");
    let after = git(&[
        "--git-dir",
        &w.origin.display().to_string(),
        "for-each-ref",
        "refs/heads/",
    ]);
    assert_eq!(before, after);
    assert!(!h.asked_git("push"), "{:?}", h.calls);
    assert!(!h.asked_git("remote"), "{:?}", h.calls);
    assert!(w.drafts().is_empty());
    assert!(w.left().is_empty());
}

/// A remote the code host refused carries the word the verb makes the
/// configuration error of, and the run stops as it does on a remote it
/// cannot give: nothing is fetched, named or pushed.
#[test]
fn a_refused_remote_stops_the_run_before_a_push() {
    let w = World::new("refused-remote");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let plan = Plan {
        remote: None,
        ..w.plan()
    };
    let before = git(&[
        "--git-dir",
        &w.origin.display().to_string(),
        "for-each-ref",
        "refs/heads/",
    ]);
    let mut h = w.host();
    let fault = Fault::Refused(Refusal::Invalid);
    let mut ports = w.faulty(Op::CodeHost(CodeHostOp::Remote), fault);
    let got = finish(&plan, &mut h, &mut ports);
    assert_eq!(got.why, REFUSED_REMOTE);
    assert_eq!(got.said, fault.outcome().line());
    assert_eq!(got.url, "");
    let after = git(&[
        "--git-dir",
        &w.origin.display().to_string(),
        "for-each-ref",
        "refs/heads/",
    ]);
    assert_eq!(before, after);
    assert!(!h.asked_git("push"), "{:?}", h.calls);
    assert!(!h.asked_git("remote"), "{:?}", h.calls);
    assert!(w.drafts().is_empty());
    assert!(w.left().is_empty());
}

#[test]
fn a_word_that_is_no_word_stops_the_run_before_a_call() {
    let w = World::new("bad-words");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let bad = |why: Plan, what: &str| {
        let mut h = w.host();
        let got = finish(&why, &mut h, &mut w.ports());
        assert!(got.why.contains(what), "{what} was not named: {}", got.why);
        assert!(!w.remote_has("finish/issue-7"), "{what} pushed");
    };
    let p = w.plan();
    bad(
        Plan {
            repo: "widget".into(),
            ..p.clone()
        },
        "owner/name",
    );
    bad(
        Plan {
            repo: "acme/widget/extra".into(),
            ..p.clone()
        },
        "owner/name",
    );
    bad(
        Plan {
            home: PathBuf::from("home"),
            ..p.clone()
        },
        "absolute",
    );
    bad(
        Plan {
            work_dir: PathBuf::from("work/widget"),
            ..p.clone()
        },
        "absolute",
    );
    bad(
        Plan {
            work_dir: PathBuf::from("/home/t/work/a b"),
            ..p.clone()
        },
        "workspace name",
    );
    bad(
        Plan {
            default: "a b".into(),
            ..p.clone()
        },
        "branch name",
    );
    bad(
        Plan {
            reason: "   ".into(),
            ..p.clone()
        },
        "reason",
    );
    bad(
        Plan {
            allowed: vec![],
            ..p.clone()
        },
        "TEHAS_ALLOWED_LABELERS",
    );
    bad(Plan { issue: 0, ..p }, "issue number");
}

#[test]
fn the_words_of_a_run_name_its_workspace_its_scratch_and_its_branch() {
    let p = Plan {
        issue: 7,
        repo: "acme/widget".to_string(),
        home: PathBuf::from("/home/t/tehas"),
        work_dir: PathBuf::from("/home/t/tehas/work/widget"),
        default: "main".to_string(),
        reason: "the gate's time bound".to_string(),
        remote: None,
        bot: String::new(),
        allowed: vec!["alice".to_string()],
    };
    assert_eq!(p.check(), Ok(()));
    assert_eq!(p.workspace(), PathBuf::from("/home/t/tehas/work/widget-7"));
    assert_eq!(p.scratch_parent(), PathBuf::from("/home/t/tehas/work"));
    assert_eq!(p.branch(), "finish/issue-7");
    assert_eq!(p.workspace_name(), "widget");
}

/// A finish counts accounts by the ids recorded under its own `--home`, not
/// the environment's, and a plan that allows no account is refused before
/// any handle, the millwright set or not.
#[test]
fn a_finish_counts_accounts_by_the_ids_of_its_own_home() {
    use super::plan::accounts_of;
    use tehas_core::home::{Home, State};
    let home = root("own-home");
    let ids = Home::new(home.to_path_buf()).state(State::AccountIds);
    fs::create_dir_all(ids.parent().unwrap()).unwrap();
    fs::write(&ids, "code-host alice 1001\n").unwrap();
    let p = Plan {
        issue: 7,
        repo: "acme/widget".to_string(),
        home: home.to_path_buf(),
        work_dir: home.join("work/widget"),
        default: "main".to_string(),
        reason: "the gate's time bound".to_string(),
        remote: None,
        bot: String::new(),
        allowed: vec!["alice".to_string()],
    };
    let a = accounts_of(&p, "").unwrap();
    let alice = |l: &str| l == "alice";
    assert!(a.own_change(&change_by("alice", "1001"), alice));
    assert!(!a.own_change(&change_by("alice", "1002"), alice));
    for millwright in ["", "mill"] {
        let none = Plan {
            allowed: vec![],
            ..p.clone()
        };
        let Err(why) = accounts_of(&none, millwright) else {
            panic!("a plan of no allowed account must be refused");
        };
        assert_eq!(why, "TEHAS_ALLOWED_LABELERS names no account");
    }
}

/// An open change of this project by a person `login` carrying `id`.
fn change_by(login: &str, id: &str) -> tehas_ports::ChangeDigest {
    use tehas_ports::{
        Account, AccountId, AccountKind, At, Branch, ChangeDigest, ChangeNo, ChangeState, CommitId,
        Login, Realm, WebLink,
    };
    let mut c = ChangeDigest::new(
        ChangeNo::new(9).unwrap(),
        ChangeState::Open,
        Branch::new("feature/issue-7-a").unwrap(),
        CommitId::new("a".repeat(40)).unwrap(),
        Branch::new("main").unwrap(),
        CommitId::new("b".repeat(40)).unwrap(),
        At::new(1),
        At::new(1),
        WebLink::new("https://site.example/c/9").unwrap(),
    );
    let mut a = Account::new(Realm::CodeHost, Login::new(login), AccountKind::Person);
    a.id = Some(AccountId::new(id));
    c.author = Some(a);
    c
}

#[test]
fn the_issue_s_branch_among_the_names_git_answers() {
    let names = "main\nfeature/issue-70-default\nfeature/issue-7-default\nfinish/issue-7\n";
    assert_eq!(
        issue_branch_of(names, 7).as_deref(),
        Some("feature/issue-7-default")
    );
    assert_eq!(issue_branch_of("main\nnext\n", 7), None);
    assert_eq!(
        issue_branch_of("feature/issue-7\n", 7).as_deref(),
        Some("feature/issue-7")
    );
    // A name ending in a dash is no name git can hold: a ref of that shape is
    // rejected by the `check-ref-format` rules src/finish/plan.rs follows, so the
    // filter is proven against the one name that carries the issue's number and
    // fails the grammar.
    assert_eq!(
        issue_branch_of("feature/issue-7-\n", 7),
        None,
        "a name ending in a dash is no branch name"
    );
    assert_eq!(issue_branch_of("", 7), None);
    let lean = "lean/issue-70\nlean/issue-7-x\nx/lean/issue-7\n";
    assert_eq!(issue_branch_of(lean, 7), None);
    assert_eq!(
        issue_branch_of(&format!("{lean}lean/issue-7\nmain\n"), 7).as_deref(),
        Some("lean/issue-7")
    );
}

#[test]
fn a_count_of_commits_names_commits_and_nothing_else() {
    assert!(has_commits("1"));
    assert!(has_commits("12"));
    for no in ["", "0", "0x1", "many", " 1"] {
        assert!(!has_commits(no), "{no:?}");
    }
}

/// The issue is told the rule, and the log what a person may read of the command: neither
/// has its words. Whether the code host failed is decided by them as they came.
#[test]
fn a_refusal_names_the_rule_and_none_of_what_the_command_said() {
    let said = |err: &str, out: &str| Done {
        status: Some(1),
        out: out.to_string(),
        err: err.to_string(),
        ours: None,
    };
    assert_eq!(said("", " \n").said(), None);
    let quiet = said("", "  \nonly output\n");
    assert_eq!(quiet.said().as_deref(), Some(broken_off::NOT_SHOWN));
    let why = Why::new("finish/issue-7 could not be pushed").said(&said(
        "@alice error: The requested URL returned error: 502\n",
        "",
    ));
    assert_eq!(
        why.why,
        "finish/issue-7 could not be pushed (returned error: 502)"
    );
    assert_eq!(why.said, "returned error: 502 (rest hidden)");
    // Words that are not on the fixed list still say that the code host failed.
    let limit = Why::new("no").said(&said("You have hit a secondary rate limit\n", ""));
    assert_eq!(limit.why, "no (secondary rate limit)");
    assert_eq!(limit.said, broken_off::NOT_SHOWN);
    let plain = Why::new("the rebase onto origin/main conflicts")
        .said(&said("error: could not apply 1a2b... @alice", ""));
    assert_eq!(plain.why, "the rebase onto origin/main conflicts");
    assert_eq!(plain.said, broken_off::NOT_SHOWN);
}

/// However a call ended, and also where its words have every sign of being whole. What they
/// decide goes by all that came.
#[test]
fn a_call_is_told_by_the_run_or_by_our_own_words() {
    let dir = root("told");
    let moment = std::time::Duration::from_secs(20);
    let of = |line: &str| within("sh", &["-c".into(), line.into()], &dir, moment, moment);
    let named = Some("Connection refused (rest hidden)".to_string());
    for end in [
        "exit 1",
        "exit 124",
        "kill -KILL $$",
        "printf half >&2; exit 1",
    ] {
        let got = of(&format!("echo 'first: Connection refused' >&2; {end}"));
        assert_eq!(got.said(), named, "{end}");
        assert!(got.err.starts_with("first: "), "{end}: {}", got.err);
    }
    let soon = std::time::Duration::from_millis(300);
    let slow = ["-c", "echo madeUp01 >&2; exec sleep 60"].map(String::from);
    let late = within("sh", &slow, &dir, soon, moment);
    let line = "sh did not end within 0 s and was stopped";
    assert_eq!(late.said().as_deref(), Some(line));
    // A program that says a line of the run's is not taken for the run.
    for own in [GROWN, "git did not end within 9 s and was stopped"] {
        let says = of(&format!("echo '{own}' >&2; kill -KILL $$"));
        assert_eq!((says.status, says.late(), &says.ours), (None, None, &None));
        assert_eq!(says.said().as_deref(), Some(broken_off::NOT_SHOWN));
    }
}

/// The asker's reason is masked in the draft, a marker in it broken and its
/// mentions as they came.
#[test]
fn a_secret_in_the_reason_is_not_in_the_draft() {
    let secret = format!("ghp_{}", "Q".repeat(36));
    let b = body(
        7,
        &format!("for @alice: {secret} was refused"),
        "main",
        true,
    );
    assert!(b.contains("for @alice: ghp_*** was refused"), "{b}");
}

#[test]
fn the_draft_s_words_name_the_issue_the_stopped_cycle_and_the_gate() {
    let text = |whole| {
        body(
            7,
            "  a flaky test the change does not touch  ",
            "main",
            whole,
        )
    };
    let (b, less) = (text(true), text(false));
    assert!(
        b.contains("rebased and pushed as it stood. So the cap,"),
        "{b}"
    );
    assert!(!less.contains("as it stood"), "{less}");
    assert!(
        less.contains("whose change `main` has already. So the cap,"),
        "{less}"
    );
    assert!(b.starts_with("Fixes #7."), "{b}");
    assert!(b.contains("a flaky test"), "{b}");
    assert!(
        b.contains(
            "Nothing here is vouched for by the cycle's gate: the finish rebased this branch onto"
        ),
        "{b}"
    );
    assert!(!b.contains("did not pass"), "{b}");
    assert!(b.contains("cycle that stopped"), "{b}");
    assert!(b.contains("`main`"), "it names what it rebased onto: {b}");
    assert!(b.contains("cap"), "{b}");
    assert!(b.contains("failing checks"), "{b}");
    assert_eq!(title(7), "Finish issue #7 from a stopped cycle");
}

#[test]
fn the_pins_of_a_call_are_its_own_words_and_no_call_of_git_goes_without_them() {
    // The pins answer the tree's config, so they are part of the words of git
    // and not of the environment of the host: `asked` is the one place a call of
    // git is built, the host reads them back, and a rule that built one bare is
    // refused rather than run.
    let dir = root("pins");
    assert!(asked_of_git(&asked(vec!["status".to_string()])));
    // The words of git stand after the pins, so a call built bare is no call,
    // and one that opens with a `-c` of its own is no call either.
    assert!(!asked_of_git(&["status".to_string()]));
    assert!(!asked_of_git(&["-c".to_string(), "x=y".to_string()]));
    let says = dir.join("says");
    write_exe(&says, "#!/bin/sh\nprintf 'x\\n'\n").unwrap();
    let mut h = live(&says);
    // A call without them prints nothing and is not run: a run cannot decide
    // from an empty stream, and a git of the workspace run that way would
    // honour the tree's own hooks. The two cases below are what show the
    // difference, each planting a hook that must not run -- one under the
    // workspace's `.git`, one in a directory outside the tree the tree's config
    // names.
    let bare = h.run("git", &["for-each-ref".to_string()], &dir, REFS);
    assert_eq!(bare.status, None, "{bare:?}");
    assert!(bare.err.contains("without the pins"), "{bare:?}");
    assert_eq!(bare.out, "", "a refused call reads nothing: {bare:?}");
}

#[test]
fn the_scratch_of_a_run_is_its_own_directory() {
    let dir = root("scratch");
    let s = Scratch::new(dir.to_path_buf(), "widget-7".to_string());
    let tree = s.dir().unwrap().path;
    assert!(tree.is_dir());
    assert!(tree
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with("widget-7.finish."));
}

#[test]
fn a_run_that_refused_left_nothing_and_a_run_that_finished_left_nothing() {
    // Both paths of the run end the same way for the work directory: the tree
    // of the run is gone, and the workspace is untouched.
    let w = World::new("clean-both");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let mut h = w.host();
    assert_eq!(
        finish(&w.plan(), &mut h, &mut w.ports()),
        Finished {
            url: w.draft_link_of("finish/issue-7"),
            why: String::new(),
            said: String::new(),
        }
    );
    assert_eq!(w.left(), Vec::<String>::new());
    let listed = git_in(&w.workspace, &["worktree", "list"]);
    assert_eq!(listed.lines().count(), 1, "{listed}");
}

/// The host of a rule that runs a program of the host for real: the same
/// [`Live`] a run is given, aimed at the case's own `git`. A rule is decided
/// from what the program printed, so this is the only host a case can read
/// the printed words back through.
fn live(git: &Path) -> Live {
    Live::aimed_at(git)
}

/// The host's git as a host has it whose account and system say nothing: no name,
/// no mail address and no setting.
fn nameless_git(dir: &Path) -> PathBuf {
    let script = dir.join("git");
    let text = format!(
        "#!/bin/sh\nunset EMAIL XDG_CONFIG_HOME GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL\nexport HOME='{}' GIT_CONFIG_NOSYSTEM=1\nexec '{}' \"$@\"\n",
        dir.join("no-home").display(),
        git_program()
    );
    write_exe(&script, text).unwrap();
    script
}

/// Who commits is the account's own name, and the factory's bot where git holds
/// none or half of one. The author of a commit stays.
#[test]
fn the_name_of_the_account_commits_and_else_the_bot() {
    let bot = "tehas-bot[bot] <1+tehas-bot[bot]@users.noreply.github.com>";
    for (settings, who) in [
        (None, bot),
        (Some("[user]\nname = Ada\n"), bot),
        (Some("[user]\nemail = ada@invalid\n"), bot),
        (
            Some("[user]\nname = Ada L\nemail = ada@invalid\n"),
            "Ada L <ada@invalid>",
        ),
    ] {
        let w = World::new("who");
        w.kept("feature/issue-7", &[("a.txt", "x\n")]);
        w.remote_commit("other.md", "later\n", "later");
        let git = nameless_git(&w.dir);
        if let Some(text) = settings {
            fs::create_dir(w.dir.join("no-home")).unwrap();
            fs::write(w.dir.join("no-home/.gitconfig"), text).unwrap();
        }
        let got = finish(&w.plan(), &mut w.live(&git), &mut w.ports());
        assert_eq!(got.why, "", "{settings:?}");
        let format = "--format=%an <%ae> by %cn <%ce>";
        let said = git_in(&w.origin, &["log", "-1", format, "finish/issue-7"]);
        assert_eq!(said, format!("tehas <tehas@invalid> by {who}"));
    }
}

/// Where the account's settings ask for signed commits, no signer is asked: one that
/// needs a person would end the run.
#[test]
fn a_finish_signs_nothing_whatever_the_settings_of_the_account_say() {
    let w = World::new("signs");
    w.kept("feature/issue-7", &[("a.txt", "x\n")]);
    w.remote_commit("other.md", "later\n", "later");
    let git = nameless_git(&w.dir);
    let (signer, asked) = (w.dir.join("signer"), w.dir.join("asked"));
    let text = format!("#!/bin/sh\ntouch '{}'\nexit 1\n", asked.display());
    write_exe(&signer, text).unwrap();
    let settings = format!(
        "[commit]\ngpgSign = true\n[tag]\ngpgSign = true\n[gpg]\nprogram = {}\n",
        signer.display()
    );
    fs::create_dir(w.dir.join("no-home")).unwrap();
    fs::write(w.dir.join("no-home/.gitconfig"), settings).unwrap();
    let got = finish(&w.plan(), &mut w.live(&git), &mut w.ports());
    assert_eq!(got.why, "");
    assert!(!asked.exists(), "the signer was asked");
    assert_eq!(
        w.remote_log("finish/issue-7"),
        vec!["one", "later", "the change"]
    );
}

/// A call that was ended at its time is no word on what it was asked.
#[test]
fn a_call_that_ran_out_of_its_time_says_so() {
    let (at, moment) = (std::env::temp_dir(), std::time::Duration::from_millis(100));
    let slow = within("sleep", &["60".into()], &at, moment, moment);
    let why = Why::new("the rebase onto origin/main failed")
        .said(&slow)
        .why;
    let want = "the rebase onto origin/main failed: sleep did not end within 0 s and was stopped";
    assert_eq!(why, want);
    // What a program says itself is no such word.
    let own = Done {
        status: Some(1),
        ours: None,
        ..slow
    };
    let why = Why::new("the branch could not be checked out")
        .said(&own)
        .why;
    assert_eq!(why, "the branch could not be checked out");
}

#[test]
fn a_call_carries_what_the_program_printed_on_both_its_streams() {
    // A run decides from what a program printed: the name of a branch, a count of
    // commits, the URL of a pull request. A host that handed back the exit status
    // alone would answer every rule with nothing, and the first rule that reads a
    // name, the branch of the issue, would refuse a workspace that holds one.
    // The words are asked of the streams of the real command, so a call whose
    // streams were not taken from the child prints nothing and this refuses.
    let dir = root("streams");
    let says = dir.join("says");
    write_exe(
        &says,
        "#!/bin/sh\n# One call of the case: what it prints on each stream and the\n# status it ends with, all three from the words it was given.\nprintf 'feature/issue-7-flaky\\n'\nprintf 'a word of its own\\n' >&2\nexit 0\n",
    ).unwrap();
    let mut h = live(&says);
    let got = h.run("git", &asked(vec!["for-each-ref".to_string()]), &dir, REFS);
    assert_eq!(got.status, Some(0), "{got:?}");
    assert_eq!(got.out, "feature/issue-7-flaky\n", "{got:?}");
    assert_eq!(got.err, "a word of its own\n", "{got:?}");
    // And the rule reads the name it was given: the branch of the issue is the
    // one the program printed, and no name of its own is made up for a program
    // that printed something else.
    assert_eq!(
        issue_branch_of(&got.out, 7),
        Some("feature/issue-7-flaky".to_string()),
        "the name the program printed is the issue's branch"
    );
    let quiet = dir.join("quiet");
    write_exe(&quiet, "#!/bin/sh\nprintf 'nothing of an issue\\n'\n").unwrap();
    let mut h = live(&quiet);
    let said = h.run("git", &asked(vec!["for-each-ref".to_string()]), &dir, REFS);
    assert_eq!(said.out, "nothing of an issue\n", "{said:?}");
    assert_eq!(
        issue_branch_of(&said.out, 7),
        None,
        "a name that is no branch of the issue is no branch"
    );
}

/// Stops the process a stub left behind, by the pid it wrote.
fn stop_left(pid_file: &Path) {
    if let Ok(pid) = fs::read_to_string(pid_file) {
        let _ = Command::new("kill")
            .args(["-KILL", pid.trim()])
            .stderr(Stdio::null())
            .status();
    }
}

#[test]
fn a_call_that_ended_is_not_held_by_a_process_it_left_with_its_output() {
    // A program can leave a process behind that keeps its streams open. The call
    // has ended and said what it had to say; the run reads that and goes on
    // instead of waiting for the process that was left.
    let dir = root("left");
    let pid = dir.join("pid");
    let stub = dir.join("stub");
    write_exe(
        &stub,
        format!(
            "#!/bin/sh
printf 'https://example.invalid/pull/1\\n'
sleep 300 &
echo $! > '{}'
exit 0
",
            pid.display()
        ),
    )
    .unwrap();
    let began = std::time::Instant::now();
    let got = within(
        stub.to_str().unwrap(),
        &[],
        &dir,
        std::time::Duration::from_secs(120),
        std::time::Duration::from_secs(1),
    );
    let took = began.elapsed();
    stop_left(&pid);
    assert!(took.as_secs() < 60, "the call waited {took:?}: {got:?}");
    assert_eq!(got.status, Some(0), "{got:?}");
    assert_eq!(got.out, "https://example.invalid/pull/1\n", "{got:?}");
    assert!(
        got.err
            .contains("stub left a process that held its output open"),
        "{got:?}"
    );
}

#[test]
fn a_call_past_its_bound_is_not_held_by_a_process_outside_its_group_and_says_so() {
    // The group is signalled when a call outlives its bound, but a process that
    // left the group is not reached and still holds the streams. The run is not
    // held by it, and the line a refusal quotes names the call that was stopped.
    let dir = root("outlived");
    let pid = dir.join("pid");
    let stub = dir.join("stub");
    write_exe(
        &stub,
        format!(
            "#!/bin/sh
printf 'a word before\\n' >&2
setsid sleep 300 &
echo $! > '{}'
sleep 300
",
            pid.display()
        ),
    )
    .unwrap();
    let began = std::time::Instant::now();
    let got = within(
        stub.to_str().unwrap(),
        &[],
        &dir,
        // Time for the stub to say its word and leave its process.
        std::time::Duration::from_secs(3),
        std::time::Duration::from_secs(1),
    );
    let took = began.elapsed();
    stop_left(&pid);
    assert!(took.as_secs() < 60, "the call waited {took:?}: {got:?}");
    assert_eq!(got.status, None, "{got:?}");
    assert_eq!(
        got.said().as_deref(),
        Some("stub did not end within 3 s and was stopped"),
        "{got:?}"
    );
    assert!(got.err.contains("a word before"), "{got:?}");
}

#[test]
fn a_call_killed_by_a_signal_before_its_bound_does_not_say_it_was_stopped() {
    // A program that dies of a signal has no exit code either, but it ended on
    // its own and long before the bound, and nothing claims the run stopped it.
    let dir = root("signalled");
    let stub = dir.join("stub");
    write_exe(
        &stub,
        "#!/bin/sh
printf 'fatal: the last word\\n' >&2
kill -KILL $$
",
    )
    .unwrap();
    let began = std::time::Instant::now();
    let got = within(
        stub.to_str().unwrap(),
        &[],
        &dir,
        std::time::Duration::from_secs(120),
        std::time::Duration::from_secs(1),
    );
    let took = began.elapsed();
    assert!(took.as_secs() < 60, "the call waited {took:?}: {got:?}");
    assert_eq!(got.status, None, "{got:?}");
    assert_eq!(got.err, "fatal: the last word\n");
    assert_eq!(got.said().as_deref(), Some(broken_off::NOT_SHOWN));
    assert!(!got.err.contains("did not end within"), "{got:?}");
}

#[test]
fn a_stream_past_what_is_kept_is_read_to_its_end_and_cut() {
    // A program that prints more than a run keeps is still read to its end, so it
    // never stops on a full pipe, and the run keeps only the first of it.
    let dir = root("long");
    let stub = dir.join("stub");
    write_exe(
        &stub,
        "#!/bin/sh
head -c 300000 /dev/zero | tr '\\0' a
exit 3
",
    )
    .unwrap();
    let got = within(
        stub.to_str().unwrap(),
        &[],
        &dir,
        std::time::Duration::from_secs(30),
        std::time::Duration::from_secs(1),
    );
    assert_eq!(got.status, Some(3), "{got:?}");
    assert_eq!(got.out.len(), 1 << 16);
    assert!(got.out.bytes().all(|b| b == b'a'));
    assert_eq!(got.err, "");
}

#[test]
fn a_hook_of_the_workspace_outside_the_tree_is_not_run_either() {
    // The workspace is a directory a cycle's container wrote, and an agent can
    // write anything into the tree it works in, hooks and git configuration
    // included. The factory pushes the cycle's commits and not the scripts
    // somebody left beside them, so a hook of the tree runs for nobody: not the
    // one a checkout calls, nor the one a push does, nor the one the tree's own
    // config points at a program of the host's outside the tree.
    let w = World::new("workspace-hooks");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    w.plant(
        "post-checkout",
        &w.dir.join("ran-checkout").display().to_string(),
        0,
    );
    w.plant("pre-push", &w.dir.join("ran-push").display().to_string(), 1);
    // Hooks of the tree's own config, in a directory of the host's outside the
    // tree: `core.hooksPath` moves every hook git runs, so the pin of the path
    // is what answers it and not where the hooks happen to stand.
    let outside = w.dir.join("outside-hooks");
    fs::create_dir_all(&outside).unwrap();
    write_exe(
        outside.join("post-checkout"),
        format!("#!/bin/sh\ntouch '{}'\n", w.dir.join("ran-path").display()),
    )
    .unwrap();
    git_in(
        &w.workspace,
        &["config", "core.hooksPath", &outside.display().to_string()],
    );
    let git = PathBuf::from(git_program());
    let mut h = w.live(&git);
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert_eq!(got.url, w.draft_link());
    assert!(
        w.remote_has("finish/issue-7"),
        "a hook of the workspace stopped the push"
    );
    for name in ["ran-checkout", "ran-push", "ran-path"] {
        assert!(
            !w.dir.join(name).exists(),
            "a hook of the workspace ran: {name}"
        );
    }
    assert_eq!(w.left(), Vec::<String>::new(), "the tree was left");
}

#[test]
fn the_hooks_of_the_workspace_are_asked_of_nobody_and_the_push_goes() {
    // The kept workspace of a real host is a clone, so the hooks git would run
    // for it live under its own `.git`, as the cleaner's case plants its
    // `core.fsmonitor` (`console/tests/clean_workspaces.rs`): the file is container-writable,
    // so anything of the tree's git settings is. A `pre-push` of the workspace
    // that refuses is the shape that matters most, because it lets a script
    // somebody left answer for whether the factory's push goes through. The
    // case's own host is the host of every other case here and runs the real
    // git, so the pins are what stands between the tree and a program of it.
    let w = World::new("live-host-hooks");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let ran = w.dir.join("ran-push").display().to_string();
    w.plant("pre-push", &ran, 1);
    // The tree's own config, pointed at a program of it as well: the default
    // path of the hooks and the path the config gives are two different doors.
    git_in(&w.workspace, &["config", "core.hooksPath", ".git/hooks"]);
    let git = PathBuf::from(git_program());
    let mut h = w.live(&git);
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert_eq!(got.url, w.draft_link());
    assert!(
        w.remote_has("finish/issue-7"),
        "a hook of the workspace stopped the push"
    );
    assert!(!w.dir.join("ran-push").exists(), "the hook was run");
}

#[test]
fn a_run_asks_its_programs_by_their_names_and_the_host_decides_where_they_are() {
    // The one name a run gives a host is `git` and never a path, so the host
    // alone chooses which program answers: a case puts its own script where
    // git stands, and a run that named a path could reach past that choice.
    // The tool of the command line client is answered by no program: a call
    // that names it is the refusal, and the host's own program is not run.
    let dir = root("names");
    let seen = dir.join("asked");
    let says = dir.join("says");
    let script = format!(
        "#!/bin/sh\ncase \" $* \" in *' --version '*) echo git version 2.53.0; exit;; esac\nprintf '%s %s\\n' \"$0\" \"$*\" >>\"{}\"\n",
        seen.display()
    );
    write_exe(&says, script).unwrap();
    let mut h = live(&says);
    let limit = Limit::new(&dir, Room::OWN);
    let status = asked(vec!["status".to_string()]);
    // One that writes is not asked as one that reads.
    let refused = h.run("git", &status, &dir, REFS);
    assert!(refused.err.contains("asked as one that reads"));
    assert!(!seen.exists());
    h.run("git", &status, &dir, Call::Writes(&limit));
    let names = fs::read_to_string(&seen).unwrap_or_default();
    // The host answers the name with a program of its own, and the program
    // the run reached is the one the host was given.
    let lines: Vec<&str> = names.lines().collect();
    assert_eq!(lines.len(), 1, "{names}");
    assert!(
        lines[0].contains("says"),
        "the host's own program answers the call: {names}"
    );
    assert!(lines[0].ends_with("status"), "{names}");
    let gh = h.run("gh", &["pr".to_string(), "list".to_string()], &dir, REFS);
    assert_eq!(gh.status, None, "{gh:?}");
    assert!(gh.err.contains("gh is not on PATH"), "{gh:?}");
    assert_eq!(gh.out, "", "a refused call reads nothing: {gh:?}");
    let names = fs::read_to_string(&seen).unwrap_or_default();
    assert_eq!(
        names.lines().count(),
        1,
        "a call that names the tool ran the host's program: {names}"
    );
}

#[test]
fn a_program_busy_under_a_writer_is_asked_again_and_is_run() {
    // The kernel refuses the exec of a file another process holds open for
    // writing, and a run does write programs to disk: a stub of `gh`, and the
    // body of the draft. The refusal clears when the writer closes, so a call
    // that is told the program is busy asks again rather than answering that the
    // program could not be run. The case holds the program busy the way the host
    // does: a child forked while the write descriptor was open, still alive with
    // its copy of it. The run must still read what the program printed.
    let dir = root("busy");
    let says = dir.join("says");
    write_exe(&says, "#!/bin/sh\nprintf 'feature/issue-7-flaky\\n'\n").unwrap();
    // A copy of the write descriptor, handed to a child by the fork alone: the
    // child is the writer that outlives the write, as the test harness does to
    // its children. The exec below is refused until the child leaves.
    let busy = fs::OpenOptions::new().write(true).open(&says).unwrap();
    let mut holder = Command::new("sleep")
        .arg("0.3")
        .stdin(Stdio::null())
        .stdout(Stdio::from(busy))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut h = live(&says);
    let got = h.run("git", &asked(vec!["for-each-ref".to_string()]), &dir, REFS);
    assert_eq!(
        got.status,
        Some(0),
        "the busy program was never run: {got:?}"
    );
    assert_eq!(got.out, "feature/issue-7-flaky\n", "{got:?}");
    let _ = holder.wait();
}

#[test]
fn a_program_busy_past_its_bound_is_a_call_that_could_not_be_run() {
    // The asks are bounded, as everything else of a call is: a program held for
    // writing by a process that never closes is a hung host, and a run that
    // waited on it would be a step of the poll that stopped reporting. The answer
    // is the one a missing program already gets, so no rule reads an empty stream
    // as a name, a count or a URL.
    let dir = root("busy-forever");
    let says = dir.join("says");
    write_exe(&says, "#!/bin/sh\nprintf 'x\\n'\n").unwrap();
    let held = fs::OpenOptions::new().write(true).open(&says).unwrap();
    // No child is forked, so this process itself is the writer and stays one for
    // the whole call: the asks run out and the call is refused.
    let mut h = live(&says);
    let got = h.run("git", &asked(vec!["for-each-ref".to_string()]), &dir, REFS);
    assert_eq!(got.status, None, "{got:?}");
    assert!(got.err.contains("could not be run"), "{got:?}");
    assert_eq!(got.out, "", "a refused call reads nothing: {got:?}");
    drop(held);
}

#[test]
fn a_run_of_the_real_host_finishes_a_repository_of_its_own() {
    // One run through the host a run is really given, over the World's own
    // repositories and the host's identified git: the case that reaches the
    // draft has read a branch's name, a count of commits and a URL out of the
    // streams of real commands. A case that goes only through a host of its
    // own cannot show that, and a rule that reads nothing decides from nothing.
    let w = World::new("live-host");
    w.kept("feature/issue-7-default", &[("a.txt", "the change\n")]);
    w.remote_commit("other.md", "later\n", "later");
    let git = nameless_git(&w.dir);
    let mut h = w.live(&git);
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert_eq!(got.url, w.draft_link());
    // The branch the run pushed stands on the remote over the remote's own main,
    // and the cycle's branch did not move.
    assert!(w.remote_has("finish/issue-7"));
    assert_eq!(
        w.remote_log("finish/issue-7"),
        vec![
            "one".to_string(),
            "later".to_string(),
            "the change".to_string()
        ]
    );
    assert_eq!(w.left(), Vec::<String>::new());
}

#[test]
fn the_workspace_s_git_config_runs_nothing_on_the_host_and_names_no_remote() {
    // The container wrote the workspace's `.git/config`. Every key below names
    // a program git would run, or a place it would push, in a command run in
    // that repository. The run asks no git of the workspace, so none runs and
    // the push goes to the plan's remote.
    let w = World::new("workspace-config");
    w.kept("feature/issue-7-default", &[("a.txt", "the change\n")]);
    // A rebase that rewrites a commit, so a signing program would be asked.
    w.remote_commit("other.md", "later\n", "later");
    let mark = |name: &str| w.dir.join(name).display().to_string();
    let prog = w.dir.join("prog");
    write_exe(
        &prog,
        format!("#!/bin/sh\ntouch '{}'\nexit 1\n", mark("ran-prog")),
    )
    .unwrap();
    let p = prog.display().to_string();
    let decoy = w.dir.join("decoy.git");
    git(&["init", "--quiet", "--bare", &decoy.display().to_string()]);
    let d = decoy.display().to_string();
    for (k, v) in [
        ("filter.x.smudge", p.as_str()),
        ("filter.x.clean", p.as_str()),
        ("filter.x.process", p.as_str()),
        ("commit.gpgSign", "true"),
        ("gpg.program", p.as_str()),
        ("credential.helper", &format!("!{p}")),
        ("core.sshCommand", p.as_str()),
        ("core.askPass", p.as_str()),
        ("core.pager", p.as_str()),
        ("remote.origin.uploadpack", p.as_str()),
        ("remote.origin.receivepack", p.as_str()),
        ("remote.origin.url", d.as_str()),
        ("remote.origin.pushurl", d.as_str()),
    ] {
        git_in(&w.workspace, &["config", k, v]);
    }
    fs::create_dir_all(w.workspace.join(".git/info")).unwrap();
    fs::write(w.workspace.join(".git/info/attributes"), "* filter=x\n").unwrap();
    let git = nameless_git(&w.dir);
    let mut h = w.live(&git);
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
    assert!(
        !w.dir.join("ran-prog").exists(),
        "a program of the workspace ran"
    );
    assert!(
        w.remote_has("finish/issue-7"),
        "the plan's remote has no branch"
    );
    assert_eq!(
        w.remote_log("finish/issue-7"),
        vec!["one", "later", "the change"]
    );
    let on_decoy = git_command()
        .args(["--git-dir", &d, "rev-parse", "--verify", "--quiet"])
        .arg("refs/heads/finish/issue-7")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    assert!(!on_decoy, "the push went to a remote the workspace named");
    assert_eq!(w.left(), Vec::<String>::new());
}

#[test]
fn a_file_the_workspace_excludes_is_not_uncommitted_work() {
    // The cycle's own scratch, kept out of git by the workspace's
    // `info/exclude`: the run copies that file's text and reads the tree with it.
    let w = World::new("exclude");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    fs::create_dir_all(w.workspace.join(".git/info")).unwrap();
    fs::write(w.workspace.join(".git/info/exclude"), "scratch.log\n").unwrap();
    fs::write(w.workspace.join("scratch.log"), "noise\n").unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    assert_eq!(got.why, "", "the run refused: {}", got.why);
}

#[test]
fn an_exclude_that_is_a_link_is_not_followed() {
    // A link the container planted is not read: what it would have kept out is
    // uncommitted work.
    let w = World::new("exclude-link");
    w.kept("feature/issue-7-default", &[("a.txt", "x\n")]);
    let elsewhere = w.dir.join("elsewhere");
    fs::write(&elsewhere, "scratch.log\n").unwrap();
    fs::create_dir_all(w.workspace.join(".git/info")).unwrap();
    let _ = fs::remove_file(w.workspace.join(".git/info/exclude"));
    std::os::unix::fs::symlink(&elsewhere, w.workspace.join(".git/info/exclude")).unwrap();
    fs::write(w.workspace.join("scratch.log"), "noise\n").unwrap();
    let mut h = w.host();
    let got = finish(&w.plan(), &mut h, &mut w.ports());
    let why = "holds work that was never committed";
    assert!(got.why.contains(why), "{}", got.why);
}

#[test]
fn a_byte_that_is_not_utf8_does_not_empty_what_a_program_printed() {
    // A stream read as text alone loses all of itself to one such byte, and a
    // rule would then decide from an empty answer the program never gave.
    let dir = root("lossy");
    let says = dir.join("says");
    write_exe(&says, "#!/bin/sh\nprintf 'main\\377\\n'\n").unwrap();
    let mut h = live(&says);
    let got = h.run(
        GIT_BIN,
        &asked(vec!["for-each-ref".to_string()]),
        &dir,
        REFS,
    );
    assert_eq!(got.status, Some(0), "{got:?}");
    assert_eq!(got.out, "main\u{fffd}\n", "{got:?}");
}

/// A program can end as one that prlimit could not start, and say what it likes behind it.
#[test]
fn the_words_of_a_program_that_did_not_start_are_not_the_runs_own() {
    let dir = root("notstarted");
    let moment = std::time::Duration::from_secs(20);
    for rc in [126, 127] {
        let line = format!("printf 'prlimit: failed to execute x\\nfatal: no https://robot:madeUp01@git.example\\n' >&2; exit {rc}");
        let got = within("sh", &["-c".into(), line], &dir, moment, moment);
        let ours = format!("sh could not be run: {}", broken_off::NOT_SHOWN);
        assert_eq!(got.said().as_deref(), Some(&*ours), "{rc}");
        assert!(!format!("{got:?}").contains("madeUp"), "{got:?}");
    }
}

/// What it left behind is the run's own line only where the program itself said nothing, and
/// it is no call that ended at its bound.
#[test]
fn a_program_that_said_nothing_and_left_a_process_is_told_by_the_runs_own_line() {
    let dir = root("leftbehind");
    let moment = std::time::Duration::from_secs(20);
    let grace = std::time::Duration::from_millis(500);
    let ask = |line: &str| within("sh", &["-c".into(), line.into()], &dir, moment, grace);
    let left = "sh left a process that held its output open; it was not waited for";
    // It holds both of its streams, or one of them.
    for held in ["", ">/dev/null", "2>/dev/null"] {
        let got = ask(&format!("setsid sleep 5 {held} & exit 1"));
        assert_eq!((got.status, got.late()), (Some(1), None), "{held}");
        assert_eq!(got.said().as_deref(), Some(left), "{held}");
    }
    for says in ["echo madeUp01", "echo madeUp01 >&2"] {
        let got = ask(&format!("setsid sleep 5 & {says}; exit 1"));
        assert_eq!(got.said().as_deref(), Some(broken_off::NOT_SHOWN), "{says}");
    }
}

/// The two faults of docker that a person meets most, as docker says them.
#[test]
fn a_docker_that_does_not_answer_or_let_in_is_named() {
    let of = |err: &str| Done {
        status: Some(1),
        out: String::new(),
        err: err.into(),
        ours: None,
    };
    let away = of("Cannot connect to the Docker daemon at unix:///madeUp01.sock. Is it running?");
    let shut = of("docker: permission denied while trying to connect to /madeUp01.sock");
    assert_eq!(
        away.said().unwrap(),
        "connect to the Docker daemon (rest hidden)"
    );
    assert_eq!(shut.said().unwrap(), "permission denied (rest hidden)");
}

/// The run's own line names a program by its path, and a folder can have a value in its name.
#[test]
fn the_runs_own_line_is_masked() {
    let token = format!("ghs_{}", "madeUp01".repeat(5));
    let done = missing(&format!("/h/{token}/git could not be run: x"));
    let said = done.said().unwrap();
    assert!(
        said.contains("could not be run") && !said.contains(&token),
        "{said}"
    );
}

/// A call that is under way when the run stops, and one that is not begun.
#[test]
fn a_call_of_a_run_that_stops_says_so() {
    let dir = root("stopped");
    let stop = std::sync::atomic::AtomicBool::new(false);
    let moment = std::time::Duration::from_secs(20);
    let ask = || {
        stoppable(
            "sh",
            &["-c".into(), "echo madeUp01; sleep 60".into()],
            &dir,
            moment,
            &stop,
        )
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(500));
            stop.store(true, std::sync::atomic::Ordering::SeqCst);
        });
        let got = ask();
        assert_eq!(
            (got.status, got.said().as_deref()),
            (None, Some("the finish was stopped"))
        );
        assert_eq!(got.late(), None);
    });
    assert_eq!(ask().said().as_deref(), Some("the finish was stopped"));
}

/// What a branch may bring: the attributes, the sizes and the pointers in it.
mod branch;
