//! tehas refresh --pr N, or tehasbot refresh: one of the factory's own pull
//! requests that conflicts with the branch, asked of the dispatcher in a
//! file under state/refresh. It reads the pull request through the code host
//! port and the issue it closes through the board, on the site its wiring
//! holds: the command builds no site of its own and runs no provider, so a
//! run whose wiring kept none stops with 78. What a run does and its
//! statuses are in src/usage/refresh.txt, this command's --help.

use crate::clock::iso_now;
use crate::decide::refresh_why;
use crate::read::board;
use crate::snapshot::{hex40, pull_read};
use serde_json::{json, Value};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tehas_core::refresh::put;
use tehas_ports::{
    Actor, BoardAsk, Caller, ChangeNo, ChangeStates, Depth, Mark, OpenWork, Outcome, Ref, Scope,
    Site, TicketKey, Whole, Window, WorkItem, ALL_MAX,
};

fn usage() -> &'static str {
    include_str!("usage/refresh.txt").trim_end_matches('\n')
}

#[derive(Debug, PartialEq)]
struct Conflict {
    issue: u64,
    pr: u64,
    head: String,
    base: String,
}

/// The time a request keeps: its own, when it is for the same pull request at
/// the same head.
fn kept_at(request: &str, pr: u64, head: &str) -> Option<String> {
    let v: Value = serde_json::from_str(request).ok()?;
    if v.get("pr").and_then(Value::as_u64) != Some(pr)
        || v.get("head_sha").and_then(Value::as_str) != Some(head)
    {
        return None;
    }
    let at = v.get("at")?.as_str()?;
    (!at.is_empty()).then(|| at.to_string())
}

/// The request `--pr` writes.
fn request(at: &str, c: &Conflict) -> String {
    tehas_core::refresh::Request {
        pr: c.pr,
        head: c.head.clone(),
        base: c.base.clone(),
    }
    .text(at)
}

/// What the refresh rule makes of the pull request asked for: the request
/// to write, or why there is none. UNKNOWN is written, as the dispatcher
/// waits on it: the site computes the state lazily.
fn asked(node: &Value, bot: &str, repo: &str) -> Result<Conflict, String> {
    if node.get("state").and_then(Value::as_str) != Some("OPEN") {
        return Err("it is not open".into());
    }
    let why = refresh_why(&pull_read(node), bot, repo);
    if !why.is_empty() {
        return Err(why);
    }
    let (head, base) = (node.get("headRefOid"), node.get("baseRefOid"));
    let number = |v: Option<&Value>| v.and_then(Value::as_u64);
    let (Some(issue), Some(pr)) = (
        number(node.pointer("/closingIssuesReferences/nodes/0/number")),
        number(node.get("number")),
    ) else {
        return Err("it names no issue it closes".into());
    };
    if !hex40(head) || !hex40(base) {
        return Err("its head or base is no sha".into());
    }
    match node.get("mergeable").and_then(Value::as_str) {
        Some("CONFLICTING" | "UNKNOWN") => Ok(Conflict {
            issue,
            pr,
            head: head.and_then(Value::as_str).unwrap_or("").to_string(),
            base: base.and_then(Value::as_str).unwrap_or("").to_string(),
        }),
        state => Err(format!(
            "it does not conflict: GitHub says {}",
            state.unwrap_or("nothing")
        )),
    }
}

/// The pull request of `--pr N` or `--pr N --json`, when that is all the
/// arguments say: N a whole number above 0, written without a leading 0.
pub fn asked_pr(args: &[&str]) -> Option<u64> {
    let (flag, n) = match args {
        [flag, n] | [flag, n, "--json"] => (flag, n),
        _ => return None,
    };
    let number = !n.is_empty() && !n.starts_with('0') && n.bytes().all(|b| b.is_ascii_digit());
    (*flag == "--pr" && number)
        .then(|| n.parse().ok())
        .flatten()
}

/// What `--pr N --json` prints: whether a request was written, and why not
/// when it was not. The issue and head are null when the site did not say.
fn said(pr: u64, issue: Option<u64>, head: Option<&str>, why: Option<&str>) -> String {
    format!(
        "{{\"api\":1,\"asked\":{},\"pr\":{pr},\"issue\":{},\"headSha\":{},\"why\":{}}}",
        why.is_none(),
        json!(issue),
        json!(head),
        json!(why)
    )
}

/// The issue and head of a pull request the site answered for, as far as it
/// says.
fn named(node: &Value) -> (Option<u64>, Option<&str>) {
    (
        node.pointer("/closingIssuesReferences/nodes/0/number")
            .and_then(Value::as_u64),
        node.get("headRefOid").and_then(Value::as_str),
    )
}

struct Run {
    dir: PathBuf,
    log: PathBuf,
    repo: String,
    bot: String,
    site: Arc<dyn Site>,
}

impl Run {
    fn line(&self, text: &str) {
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
        {
            let _ = writeln!(f, "{} {text}", iso_now());
        }
    }

    fn fail(&self, why: &str) -> i32 {
        eprintln!("{} ERROR: {why}", iso_now());
        self.line(&format!("ERROR: {why}"));
        1
    }

    /// The why of a pull request the site could not answer for.
    fn said_no_answer(&self, pr: u64) -> String {
        format!(
            "GitHub did not answer for pull request #{pr} of {}",
            self.repo
        )
    }

    /// `--pr N`: one pull request, now. With `--json` one object on standard
    /// output says how it went, for 0, 3 and 1. The pull request comes as
    /// the two ports answer it: the one change from the code host, then the
    /// open work item of each issue it closes from the board, then the node
    /// the refresh rule reads. A change the code host does not hold is no
    /// answer, as is one whose closing list cannot be trusted; any other
    /// outcome of a read is no answer with its own line.
    fn one(&self, pr: u64, json: bool) -> i32 {
        let print = |text: String| {
            if json {
                tehas_core::outln!("{text}");
            }
        };
        let _ = fs::create_dir_all(&self.dir);
        if let Some(logs) = self.log.parent() {
            let _ = fs::create_dir_all(logs);
        }
        if self.bot.is_empty() {
            let why = "the bot's own login could not be read";
            print(said(pr, None, None, Some(why)));
            return self.fail(why);
        }
        let stop = |why: String| {
            print(said(pr, None, None, Some(&why)));
            self.fail(&why)
        };
        let (by, caller) = (Actor::Ours(Scope::Full), Caller::new("refresh"));
        let Some(no) = ChangeNo::new(pr) else {
            return stop(self.said_no_answer(pr));
        };
        let digest = {
            let mut host = match self.site.code_host(&by, caller) {
                Ok(host) => host,
                Err(o) => return stop(tehas_adapter_api::caller::said_briefly(&o).to_string()),
            };
            match host.change(no, ALL_MAX) {
                Ok(ch) => ch.digest,
                Err(Outcome::NotFound) => return stop(self.said_no_answer(pr)),
                Err(o) => return stop(tehas_adapter_api::caller::said_briefly(&o).to_string()),
            }
        };
        let mut open_work = match self.site.board(&by, caller) {
            Ok(board) => board,
            Err(o) => return stop(tehas_adapter_api::caller::said_briefly(&o).to_string()),
        };
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.changes = Some((ChangeStates::Open, Window::Whole(ALL_MAX)));
        let mut items: Vec<(TicketKey, tehas_ports::Got<WorkItem>)> = Vec::new();
        for r in &digest.closes {
            let Ref::Here(no) = r else { continue };
            let key = TicketKey::Number(
                std::num::NonZeroU64::new(no.get()).expect("a blueprint number is above 0"),
            );
            match open_work.work_item(&key, &ask) {
                Ok(item) => items.push((key, Ok(item))),
                // An issue the board holds no item for is closed, as the
                // open page reads every issue it does not name.
                Err(Outcome::NotFound) => {}
                Err(o) => items.push((key, Err(o))),
            }
        }
        let mut work = OpenWork::default();
        work.items = Whole::new(items);
        let mark = |m: &Mark| self.site.mark_name(m);
        let node = board::pull(
            &digest,
            &work,
            &board::Words {
                repo: &self.repo,
                mark: &mark,
                who: &crate::read::who::Who::app(&self.bot),
            },
        );
        if node.get("failed").is_some() {
            return stop(self.said_no_answer(pr));
        }
        let c = match asked(&node, &self.bot, &self.repo) {
            Ok(c) => c,
            Err(why) => {
                let (issue, head) = named(&node);
                print(said(pr, issue, head, Some(&why)));
                eprintln!("tehas refresh: pull request #{pr} is not refreshed: {why}");
                self.line(&format!(
                    "asked for pull request #{pr}: not refreshed: {why}"
                ));
                return i32::from(tehas_core::exit::NO);
            }
        };
        let path = self.dir.join(format!("{}.json", c.issue));
        let at = fs::read_to_string(&path)
            .ok()
            .and_then(|old| kept_at(&old, c.pr, &c.head))
            .unwrap_or_else(iso_now);
        if put(&path, &request(&at, &c)).is_err() {
            let why = format!("could not write {}", path.display());
            print(said(pr, Some(c.issue), Some(&c.head), Some(&why)));
            return self.fail(&why);
        }
        self.line(&format!(
            "asked for pull request #{pr}: wrote the request of #{}",
            c.issue
        ));
        print(said(pr, Some(c.issue), Some(&c.head), None));
        0
    }
}

/// Why the wiring kept no site, and what a person does about it. With the
/// adapter's program installed it is the shell that names no socket
/// directory, as one that never read env.sh; without it, the install.
fn no_site(get: &dyn Fn(&str) -> Option<String>, home: &Path) -> String {
    let home_said = home.display();
    if tehas_core::features::adapter_installed_in(get, Some(home)) {
        format!(
            "{} is not set in this shell, so the adapter host cannot be asked: run . {home_said}/env.sh and ask again. Where it is still not set, root's step is owed: sudo bootstrap.sh plugins, which tehas adapter check spells out",
            tehas_core::features::ADAPTER_SOCK_VAR
        )
    } else {
        format!(
            "the adapter program is not installed at {home_said}/libexec/tehas-adapter: run the install.sh of the tree this host runs"
        )
    }
}

/// `tehas-dispatch refresh [argument...]`, with the settings `console run`
/// loads in the environment and the site its wiring holds: the pull request
/// and the issue it closes are read through the code host and the board of
/// that site, so a run whose wiring kept none stops with 78 and its own
/// line, before any read and before any write. Returns the exit status.
pub fn main(args: &[&str], site: Option<Arc<dyn Site>>) -> i32 {
    if let Some(&"-h" | &"--help") = args.first() {
        tehas_core::outln!("{}", usage());
        return 0;
    }
    let Some(pr) = asked_pr(args) else {
        let why = match args.first() {
            None | Some(&"--pr") => "--pr takes the number of one pull request".to_string(),
            Some(a) => format!("unknown argument: {a}"),
        };
        eprintln!("tehas refresh: {why}\n{}", usage());
        return 64;
    };
    let set = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
    let (Some(home), Some(log), Some(repo)) = (
        set("TEHAS_HOME"),
        set("TEHAS_REFRESH_LOG"),
        set("TEHAS_REPO"),
    ) else {
        eprintln!(
            "tehas-dispatch: refresh needs the settings tehas refresh loads (lib/config.sh, tehas_load)"
        );
        return 78;
    };
    let Some(site) = site else {
        let get = tehas_core::features::env_lookup;
        eprintln!(
            "tehas-dispatch: refresh has no site: {}",
            no_site(&get, Path::new(&home))
        );
        return 78;
    };
    let home = PathBuf::from(home);
    let run = Run {
        dir: tehas_core::home::Home::new(&home).state(tehas_core::home::State::Refreshes),
        log: PathBuf::from(log),
        repo,
        bot: set("TEHAS_BOT_LOGIN").unwrap_or_default(),
        site,
    };
    run.one(pr, args.last() == Some(&"--json"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::home::{Home, State};
    use tehas_core::testdir::TestDir;
    use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op, TicketSpec, World};
    use tehas_ports::{ChangeState, CloseReason, Mark, Mergeable, NotMergeable, State as PState};

    const HEAD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    const BASE: &str = "cccccccccccccccccccccccccccccccccccccccc";
    const REPO: &str = "acme/widget";

    fn scratch(name: &str) -> TestDir {
        TestDir::new(&format!("refresh-{name}"))
    }

    /// One of the bot's open pull requests that qualifies and conflicts,
    /// with the draft state the case asks for: none at all when `draft`
    /// is None.
    fn pull(pr: u64, issue: u64, draft: Option<bool>) -> Value {
        json!({"number": pr, "state": "OPEN", "isDraft": draft, "isCrossRepository": false,
            "headRefOid": HEAD, "baseRefOid": BASE, "mergeable": "CONFLICTING",
            "author": {"login": "bot"}, "headRepository": {"nameWithOwner": "a/b"},
            "closingIssuesReferences": {"totalCount": 1, "nodes": [{
                "number": issue, "state": "OPEN",
                "labels": {"nodes": [{"name": "tehas:awaiting-merge"}]},
                "closedByPullRequestsReferences": {"nodes": [{"number": pr, "state": "OPEN"}]}}]}})
    }

    fn ask(p: &Value) -> Result<Conflict, String> {
        asked(p, "bot[bot]", "a/b")
    }

    /// Issue 7 waiting for a merge, and pull request 50 the bot's, closing
    /// it and conflicting with main.
    fn world() -> World {
        World::new()
            .ticket(7, |t| {
                t.title("Count")
                    .text("Words.")
                    .marked(Mark::State(PState::AwaitingMerge), "alice")
            })
            .change(50, "work-50", |c| {
                c.closes(7)
                    .author("tehas-bot")
                    .merge_state(Mergeable::No(NotMergeable::Conflict))
            })
    }

    /// The words of `host/labels.tsv` for a mark, as the operator's host
    /// answers `mark-name`: the fake's own words spell `state:awaitingmerge`
    /// where the host table spells `tehas:awaiting-merge`, and the rule
    /// reads the host's words.
    const THE_TABLE: &str = include_str!("../../../host/labels.tsv");

    fn table_mark_name(m: &Mark) -> String {
        let word = match m {
            Mark::Act(a) => format!("Act::{a:?}"),
            Mark::State(s) => format!("State::{s:?}"),
            Mark::Choice(c) => format!("Choice::{c:?}"),
            Mark::Epic => "Mark::Epic".to_string(),
            Mark::Project(name) => return name.as_str().to_string(),
            _ => return String::new(),
        };
        THE_TABLE
            .lines()
            .find_map(|l| {
                let cols: Vec<&str> = l.split('\t').collect();
                (cols.last() == Some(&word.as_str())).then(|| cols[0].to_string())
            })
            .unwrap_or_default()
    }

    /// A site that answers `mark-name` from the host's table and every read
    /// from the fake beside it: what the dispatcher's wiring holds on a
    /// tehas host.
    struct TableSite {
        inner: Arc<dyn Site>,
    }

    impl Site for TableSite {
        fn configure_instance(&self, words: &tehas_ports::InstanceWords) {
            self.inner.configure_instance(words);
        }
        fn realms(&self) -> &[tehas_ports::Realm] {
            self.inner.realms()
        }
        fn tickets(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Tickets + Send>> {
            self.inner.tickets(by, caller)
        }
        fn ticket_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::TicketWrites + Send>> {
            self.inner.ticket_writes(by, caller)
        }
        fn blueprints(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Blueprints + Send>> {
            self.inner.blueprints(by, caller)
        }
        fn blueprint_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites + Send>> {
            self.inner.blueprint_writes(by, caller)
        }
        fn code_host(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
            self.inner.code_host(by, caller)
        }
        fn code_host_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHostWrites + Send>> {
            self.inner.code_host_writes(by, caller)
        }
        fn identity(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>> {
            self.inner.identity(by, caller)
        }
        fn board(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
            self.inner.board(by, caller)
        }
        fn meter(&self) -> Vec<tehas_ports::MeterRow> {
            self.inner.meter()
        }
        fn mark_name(&self, mark: &Mark) -> String {
            let text = table_mark_name(mark);
            if text.is_empty() {
                self.inner.mark_name(mark)
            } else {
                text
            }
        }
        fn read_names(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Named>> {
            self.inner.read_names(text)
        }
        fn read_page(
            &self,
            page: &tehas_ports::SitePage,
        ) -> tehas_ports::Got<Option<tehas_ports::WebLink>> {
            self.inner.read_page(page)
        }
        fn until(&self, until: tehas_ports::At) -> Arc<dyn Site> {
            Arc::new(Self {
                inner: self.inner.until(until),
            })
        }
    }

    fn site(world: &World) -> Arc<dyn Site> {
        Arc::new(TableSite {
            inner: Arc::new(FakeSite::new(&world.clone().apps(&["tehas-bot"]))),
        }) as Arc<dyn Site>
    }

    fn run_in(d: &TestDir, world: &World) -> Run {
        Run {
            dir: Home::new(&**d).state(State::Refreshes),
            log: d.join("logs/refresh.log"),
            repo: REPO.into(),
            bot: "tehas-bot".into(),
            site: site(world),
        }
    }

    fn read_request(d: &TestDir, n: u64) -> String {
        let dir = Home::new(&**d).state(State::Refreshes);
        fs::read_to_string(dir.join(format!("{n}.json"))).unwrap()
    }

    fn request_held(d: &TestDir, n: u64) -> bool {
        Home::new(&**d)
            .state(State::Refreshes)
            .join(format!("{n}.json"))
            .exists()
    }

    fn log_of(d: &TestDir) -> String {
        fs::read_to_string(d.join("logs/refresh.log")).unwrap_or_default()
    }

    #[test]
    fn the_pull_request_and_its_ticket_come_from_the_site() {
        let d = scratch("site");
        let world = world();
        let head = world
            .head("work-50")
            .expect("the branch of pull request 50")
            .as_str()
            .to_string();
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), 0);
        let v: Value = serde_json::from_str(&read_request(&d, 7)).unwrap();
        assert_eq!(v["pr"], json!(50));
        assert_eq!(v["head_sha"], json!(head));
        assert_eq!(v["asked"], json!("pr"));
        assert!(
            hex40(v.get("base_sha")) && hex40(v.get("head_sha")),
            "both shas are of the shape the rule reads: {v}"
        );
        assert!(
            log_of(&d).contains("asked for pull request #50: wrote the request of #7"),
            "{}",
            log_of(&d)
        );
    }

    #[test]
    fn a_change_the_site_does_not_hold_says_github_did_not_answer() {
        let d = scratch("no-change");
        let world = World::new().ticket(7, |t| {
            t.title("Count")
                .text("Words.")
                .marked(Mark::State(PState::AwaitingMerge), "alice")
        });
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), 1);
        let log = log_of(&d);
        assert!(
            log.contains("ERROR: GitHub did not answer for pull request #50 of acme/widget"),
            "{log}"
        );
        assert!(!request_held(&d, 7));
    }

    #[test]
    fn a_refused_read_fails_with_the_outcome_s_own_line() {
        let d = scratch("refused");
        let world = world();
        let faulty = Faulty::new(FakeSite::new(&world))
            .on(Op::CodeHost(CodeHostOp::Change), Fault::Forbidden);
        let run = Run {
            dir: Home::new(&*d).state(State::Refreshes),
            log: d.join("logs/refresh.log"),
            repo: REPO.into(),
            bot: "tehas-bot".into(),
            site: Arc::new(faulty) as Arc<dyn Site>,
        };
        assert_eq!(run.one(50, false), 1);
        let log = log_of(&d);
        assert!(log.contains("ERROR: this actor may not do this"), "{log}");
        assert!(
            !log.contains("did not answer"),
            "the refusal says its own line: {log}"
        );
    }

    #[test]
    fn a_closed_issue_is_read_as_closed_and_a_missing_one_too() {
        let closed = scratch("closed-issue");
        let world = World::new()
            .ticket(7, |t| {
                t.title("Count")
                    .text("Words.")
                    .marked(Mark::State(PState::AwaitingMerge), "alice")
            })
            .change(50, "work-50", |c| {
                c.closes(7)
                    .author("tehas-bot")
                    .merge_state(Mergeable::No(NotMergeable::Conflict))
            })
            .ticket(7, |t| t.closed(CloseReason::Done));
        let run = run_in(&closed, &world);
        assert_eq!(run.one(50, false), i32::from(tehas_core::exit::NO));
        assert!(log_of(&closed).contains("not refreshed: #7 is not open"));

        let gone = scratch("no-issue");
        let world = World::new().change(50, "work-50", |c| {
            c.closes(7)
                .author("tehas-bot")
                .merge_state(Mergeable::No(NotMergeable::Conflict))
        });
        let run = run_in(&gone, &world);
        assert_eq!(run.one(50, false), i32::from(tehas_core::exit::NO));
        assert!(log_of(&gone).contains("not refreshed: #7 is not open"));
    }

    #[test]
    fn a_conflict_that_the_site_says_is_resolved_is_declined() {
        let d = scratch("resolved");
        let world = World::new()
            .ticket(7, |t| {
                t.title("Count")
                    .text("Words.")
                    .marked(Mark::State(PState::AwaitingMerge), "alice")
            })
            .change(50, "work-50", |c| {
                c.closes(7).author("tehas-bot").merge_state(Mergeable::Yes)
            });
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), i32::from(tehas_core::exit::NO));
        assert!(
            log_of(&d).contains("not refreshed: it does not conflict: GitHub says MERGEABLE"),
            "{}",
            log_of(&d)
        );
        assert!(!request_held(&d, 7));
    }

    #[test]
    fn a_fork_and_another_author_and_a_second_open_pull_are_declined() {
        let base_issue = |t: TicketSpec| {
            t.title("Count")
                .text("Words.")
                .marked(Mark::State(PState::AwaitingMerge), "alice")
        };
        let conflict = |c: tehas_ports::fake::ChangeSpec| {
            c.author("tehas-bot")
                .merge_state(Mergeable::No(NotMergeable::Conflict))
        };
        // The rule's own words for the running mark, as the host's table
        // spells them: the law pins the line the rule answers, and names
        // the mark by its port word.
        let running = format!(
            "#7 carries {}",
            table_mark_name(&Mark::State(PState::Running))
        );
        let cases: [(String, World); 5] = [
            (
                "its branch is not in acme/widget".into(),
                World::new()
                    .ticket(7, base_issue)
                    .change(50, "work-50", |c| conflict(c.closes(7).fork(true))),
            ),
            (
                "it is not the bot's".into(),
                World::new()
                    .ticket(7, base_issue)
                    .change(50, "work-50", |c| {
                        c.closes(7)
                            .author("alice")
                            .merge_state(Mergeable::No(NotMergeable::Conflict))
                    }),
            ),
            (
                "it is not the one open pull request that closes #7".into(),
                World::new()
                    .ticket(7, base_issue)
                    .change(50, "work-50", |c| conflict(c.closes(7)))
                    .change(51, "other-51", |c| {
                        conflict(c.closes(7)).state(ChangeState::Open)
                    }),
            ),
            (
                running,
                World::new()
                    .ticket(7, |t| {
                        t.title("Count")
                            .text("Words.")
                            .marked(Mark::State(PState::AwaitingMerge), "alice")
                            .mark(Mark::State(PState::Running))
                    })
                    .change(50, "work-50", |c| conflict(c.closes(7))),
            ),
            (
                "it does not close exactly one issue".into(),
                World::new()
                    .ticket(7, base_issue)
                    .ticket(9, |t| t.title("Nine").text("Words."))
                    .change(50, "work-50", |c| conflict(c.closes(7).closes(9))),
            ),
        ];
        for (why, world) in cases {
            let d = scratch("declined");
            let run = run_in(&d, &world);
            assert_eq!(run.one(50, false), i32::from(tehas_core::exit::NO), "{why}");
            assert!(
                log_of(&d).contains(&format!("not refreshed: {why}")),
                "{why}: {}",
                log_of(&d)
            );
            assert!(!request_held(&d, 7), "{why}");
        }
    }

    #[test]
    fn a_run_that_names_no_bot_login_fails_before_any_read() {
        let d = scratch("no-bot");
        let world = world();
        let mut run = run_in(&d, &world);
        run.bot = String::new();
        assert_eq!(run.one(50, false), 1);
        let log = log_of(&d);
        assert!(
            log.contains("ERROR: the bot's own login could not be read"),
            "{log}"
        );
        assert!(!request_held(&d, 7));
    }

    #[test]
    fn a_handed_off_issue_s_pull_request_is_written_too() {
        let d = scratch("handed-off");
        let world = World::new()
            .ticket(7, |t| {
                t.title("Count")
                    .text("Words.")
                    .marked(Mark::State(PState::NeedsPerson), "alice")
            })
            .change(50, "work-50", |c| {
                c.closes(7)
                    .author("tehas-bot")
                    .merge_state(Mergeable::No(NotMergeable::Conflict))
            });
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), 0);
        let v: Value = serde_json::from_str(&read_request(&d, 7)).unwrap();
        assert_eq!(v["asked"], json!("pr"));
    }

    #[test]
    fn an_unknown_conflict_is_written_as_the_dispatcher_waits_on_it() {
        let d = scratch("unknown");
        let world = World::new()
            .ticket(7, |t| {
                t.title("Count")
                    .text("Words.")
                    .marked(Mark::State(PState::AwaitingMerge), "alice")
            })
            .change(50, "work-50", |c| {
                c.closes(7)
                    .author("tehas-bot")
                    .merge_state(Mergeable::Unknown)
            });
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), 0);
        let v: Value = serde_json::from_str(&read_request(&d, 7)).unwrap();
        assert_eq!(v["asked"], json!("pr"));
    }

    #[test]
    fn a_request_keeps_its_time_only_for_the_same_pull_request_at_the_same_head() {
        let old = request(
            "2026-01-01T00:00:00Z",
            &ask(&pull(50, 7, Some(false))).unwrap(),
        );
        assert_eq!(
            kept_at(&old, 50, HEAD).as_deref(),
            Some("2026-01-01T00:00:00Z")
        );
        assert_eq!(kept_at(&old, 51, HEAD), None);
        assert_eq!(kept_at(&old, 50, BASE), None);
        assert_eq!(kept_at("not json", 50, HEAD), None);
        assert_eq!(kept_at("{}", 50, HEAD), None);
        let empty = json!({"at": "", "pr": 50, "head_sha": HEAD}).to_string();
        assert_eq!(kept_at(&empty, 50, HEAD), None);
        let number = json!({"at": 5, "pr": 50, "head_sha": HEAD}).to_string();
        assert_eq!(kept_at(&number, 50, HEAD), None);
    }

    #[test]
    fn a_moved_head_gets_a_new_time_and_a_written_head_keeps_its_own() {
        let d = scratch("kept-head");
        let world = world();
        let head = world
            .head("work-50")
            .expect("the branch of pull request 50")
            .as_str()
            .to_string();
        let dir = Home::new(&*d).state(State::Refreshes);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("7.json"),
            json!({"at": "2026-01-01T00:00:00Z", "pr": 50, "head_sha": "b".repeat(40),
                    "base_sha": "x"})
            .to_string(),
        )
        .unwrap();
        let run = run_in(&d, &world);
        assert_eq!(run.one(50, false), 0);
        let v: Value = serde_json::from_str(&read_request(&d, 7)).unwrap();
        assert_eq!(v["head_sha"], json!(head));
        assert_ne!(v["at"], json!("2026-01-01T00:00:00Z"), "the head moved");
        assert_eq!(run.one(50, false), 0);
        let again: Value = serde_json::from_str(&read_request(&d, 7)).unwrap();
        assert_eq!(again["at"], v["at"], "the same head keeps its time");
    }

    #[test]
    fn a_rewrite_replaces_the_request_and_leaves_no_new_file() {
        let d = scratch("put");
        let path = d.join("7.json");
        fs::write(&path, "old").unwrap();
        put(&path, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::read_dir(&d).unwrap().count(), 1);
        let held = d.join("8.json");
        fs::create_dir(&held).unwrap();
        assert!(put(&held, "new").is_err());
        assert!(!d.join("8.json.new").exists());
    }

    #[test]
    fn a_request_keeps_its_field_order_with_asked_last() {
        let text = request(
            "2026-01-01T00:00:00Z",
            &ask(&pull(50, 7, Some(false))).unwrap(),
        );
        assert_eq!(
            text,
            format!(
                "{{\n  \"at\": \"2026-01-01T00:00:00Z\",\n  \"pr\": 50,\n  \"head_sha\": \"{HEAD}\",\n  \"base_sha\": \"{BASE}\",\n  \"asked\": \"pr\"\n}}\n"
            )
        );
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["asked"], json!("pr"));
    }

    #[test]
    fn one_pull_request_asked_for_follows_the_refresh_rule() {
        let c = ask(&pull(50, 7, Some(false))).unwrap();
        assert_eq!(
            c,
            Conflict {
                issue: 7,
                pr: 50,
                head: HEAD.into(),
                base: BASE.into()
            }
        );
        let mut unknown = pull(50, 7, Some(false));
        unknown["mergeable"] = json!("UNKNOWN");
        assert_eq!(ask(&unknown).unwrap().issue, 7);
        let mut clean = pull(50, 7, Some(false));
        clean["mergeable"] = json!("MERGEABLE");
        assert_eq!(
            ask(&clean).unwrap_err(),
            "it does not conflict: GitHub says MERGEABLE"
        );
        let mut gone = pull(50, 7, Some(false));
        gone["mergeable"] = Value::Null;
        assert_eq!(
            ask(&gone).unwrap_err(),
            "it does not conflict: GitHub says nothing"
        );
        let mut foreign = pull(50, 7, Some(false));
        foreign["author"]["login"] = json!("alice");
        assert_eq!(ask(&foreign).unwrap_err(), "it is not the bot's");
        let mut fork = pull(50, 7, Some(false));
        fork["isCrossRepository"] = json!(true);
        assert!(ask(&fork).is_err());
        // The old control number is kept like any other issue: a pull that
        // closes it qualifies now.
        assert!(
            ask(&pull(50, 1, Some(false))).is_ok(),
            "the control issue is work"
        );
        let mut merged = pull(50, 7, Some(false));
        merged["state"] = json!("MERGED");
        assert_eq!(ask(&merged).unwrap_err(), "it is not open");
        assert_eq!(ask(&json!(null)).unwrap_err(), "it is not open");
        // A draft is kept too, as the retry rule keeps it; a pull request
        // with no draft state is not.
        let draft = pull(50, 7, Some(true));
        assert_eq!(ask(&draft).unwrap().issue, 7);
        let nodraft = pull(50, 7, None);
        assert_eq!(ask(&nodraft).unwrap_err(), "its draft state cannot be read");
        // Two issues closed are not exactly one.
        let mut two = pull(50, 7, Some(false));
        two["closingIssuesReferences"]["totalCount"] = json!(2);
        two["closingIssuesReferences"]["nodes"]
            .as_array_mut()
            .unwrap()
            .push(pull(50, 9, Some(false))["closingIssuesReferences"]["nodes"][0].clone());
        assert_eq!(
            ask(&two).unwrap_err(),
            "it does not close exactly one issue"
        );
    }

    #[test]
    fn a_head_or_base_that_is_no_sha_is_refused_even_when_unknown() {
        for field in ["headRefOid", "baseRefOid"] {
            for state in ["CONFLICTING", "UNKNOWN"] {
                let mut p = pull(50, 7, Some(false));
                p["mergeable"] = json!(state);
                p[field] = json!("abc");
                assert_eq!(
                    ask(&p).unwrap_err(),
                    "its head or base is no sha",
                    "{field} {state}"
                );
            }
        }
    }

    #[test]
    fn only_pr_and_a_whole_number_above_zero_ask_for_one() {
        assert_eq!(asked_pr(&["--pr", "50"]), Some(50));
        assert_eq!(asked_pr(&["--pr", "50", "--json"]), Some(50));
        for bad in [
            &["--pr"][..],
            &["--pr", "50", "--jsn"],
            &["--json", "--pr", "50"],
            &["--pr", "--json"],
            &["--pr", "0", "--json"],
            &["--pr", "50", "--json", "--json"],
            &["--pr", "0"],
            &["--pr", "x"],
            &["--pr", "07"],
            &["--pr", ""],
            &["--pr", "-1"],
            &["--pr", "50", "51"],
            &["--now", "50"],
            &["--pr", "99999999999999999999999"],
            &[],
        ] {
            assert_eq!(asked_pr(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn no_argument_and_an_unknown_one_are_refused_before_any_setting() {
        assert_eq!(main(&[], None), 64);
        assert_eq!(main(&["--now"], None), 64);
        assert_eq!(main(&["--pr", "0"], None), 64);
    }

    #[test]
    fn the_words_for_no_site_name_what_is_missing() {
        let d = scratch("no-site-words");
        let get = |_: &str| None;
        let bare = no_site(&get, d.path());
        assert!(
            bare.contains("install.sh") && !bare.contains("env.sh"),
            "{bare}"
        );
        fs::create_dir_all(d.join("libexec")).unwrap();
        fs::write(d.join("libexec/tehas-adapter"), "").unwrap();
        let shell = no_site(&get, d.path());
        let env = format!(". {}/env.sh", d.path().display());
        assert!(
            shell.contains(&env) && !shell.contains("install.sh"),
            "{shell}"
        );
        assert!(shell.contains("TEHAS_ADAPTER_SOCK_DIR"), "{shell}");
    }

    #[test]
    fn no_site_is_78_with_the_wiring_s_own_line() {
        // A pull request asked for, the settings all set, and the wiring
        // holding no site: the refused outcome the other steps stop on, and
        // 78 before any read.
        let d = scratch("no-site");
        let _serial = ENV.lock().unwrap();
        let held: Vec<(String, Option<String>)> = [
            "TEHAS_HOME",
            "TEHAS_REFRESH_LOG",
            "TEHAS_REPO",
            "TEHAS_BOT_LOGIN",
        ]
        .into_iter()
        .map(|k| (k.to_string(), std::env::var(k).ok()))
        .collect();
        std::env::set_var("TEHAS_HOME", d.path());
        std::env::set_var("TEHAS_REFRESH_LOG", d.join("logs/refresh.log"));
        std::env::set_var("TEHAS_REPO", REPO);
        std::env::set_var("TEHAS_BOT_LOGIN", "tehas-bot");
        let rc = main(&["--pr", "50"], None);
        for (k, v) in held {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
        assert_eq!(rc, 78);
        assert!(!request_held(&d, 7), "nothing written");
    }

    #[test]
    fn the_json_of_one_ask_says_whether_it_was_asked_and_why_not() {
        assert_eq!(
            said(50, Some(7), Some(HEAD), None),
            format!(r#"{{"api":1,"asked":true,"pr":50,"issue":7,"headSha":"{HEAD}","why":null}}"#)
        );
        assert_eq!(
            said(50, None, None, Some("it is \"not\" open")),
            r#"{"api":1,"asked":false,"pr":50,"issue":null,"headSha":null,"why":"it is \"not\" open"}"#
        );
        let mut p = pull(50, 7, Some(false));
        assert_eq!(named(&p), (Some(7), Some(HEAD)));
        p["closingIssuesReferences"]["nodes"] = json!([]);
        p["headRefOid"] = json!(null);
        assert_eq!(named(&p), (None, None));
    }

    #[test]
    fn the_help_is_the_wrappers_header() {
        let text = usage();
        assert!(text
            .starts_with("Ask the dispatcher to refresh one of the factory's own pull requests"));
        assert!(text.contains("\n\nUsage:\n  tehas refresh "));
        assert!(text.ends_with("written."));
    }

    /// The laws that must set the process environment of the command take it
    /// one at a time and put it back.
    static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
}
