//! A runner that answers each call from the adapter's recordings of the
//! fixture projects, under `tests/recorded/`: `<item>/<read>.json` is gh's
//! answer and `<item>/<read>.fail` the reason the call failed, with
//! `<item>/<read>.answer.json` beside it what gh printed as it failed. A
//! call with no recording fails. The question of the repository's name,
//! asked before a write, is answered from
//! `tests/synthetic/repository/here/name.json`. The repository's own read,
//! the probe of #4083, answers as a visible repository from
//! `tests/synthetic/repository/here/rest.json`: the recordings predate the
//! probe and every one was made against a repository that existed. That
//! file is made by hand, not a recording; the live re-record is owed, said
//! in full in the synthetic answers README. It counts the calls it was
//! asked.
//!
//! The parents' question is answered slot by slot from each asked
//! issue's `parent.json`, the answer of the one question that asked them
//! all, each number under an alias of its own, renamed to the slots
//! (`slots`). A number no recording holds panics: an answer is never made
//! from another question's. The closers' question is a slot question too,
//! answered from the recording of its first number, renamed the same way.
//! A question's states, labels, milestone and item types are its
//! variables, read from its fields; the recordings are named by them as
//! they were when the question's text held them.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tehas_core::forge::{Failed, GhRunner};
use tehas_github::GitHub;

#[path = "../answers/mod.rs"]
mod answers;
#[path = "../slots/mod.rs"]
mod slots;

/// The fixture project the recordings were made against.
pub const PROJECT: &str = "acme/widget";

pub struct Replay {
    repo: String,
    asked: Arc<Count>,
}

/// The count of the calls a replay was asked.
#[derive(Default)]
pub struct Count(AtomicUsize);

impl Count {
    pub fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// The parents' question, which asks each number in a slot.
fn is_parents(query: &str) -> bool {
    query.starts_with("query IssueParents(")
}

/// The closers' question, which asks each number in a slot.
fn is_closers(query: &str) -> bool {
    query.starts_with("query IssuesWithClosers(")
}

/// The items of the list `key` of the fields gh is given, in order.
fn list<'a>(args: &[&'a str], key: &str) -> Vec<&'a str> {
    let key = format!("{key}[]=");
    args.windows(2)
        .filter(|w| w[0] == "-f")
        .filter_map(|w| w[1].strip_prefix(key.as_str()))
        .collect()
}

/// The recording a question is answered from: its directory and its name.
fn question(repo: &str, args: &[&str]) -> (String, String) {
    let field = |name: &str| args.iter().find_map(|a| a.strip_prefix(name));
    let query = field("query=").unwrap_or_default();
    let back = query.contains("last: 100, before");
    // The parents' question never comes here: `run` routes it to
    // `parents()` before reaching `question`.
    let (dir, mut name) = if query.contains("search(type: ISSUE") {
        // The search's questions, named for the words they ask; the
        // figure alone is a `count`.
        let words: String = field("q=")
            .unwrap_or_default()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        (
            "search".to_string(),
            format!(
                "{}-{}",
                if query.contains("first: 0") {
                    "count"
                } else {
                    "recent"
                },
                words.trim_matches('-')
            ),
        )
    } else if is_closers(query) {
        let first = slots::asked(args)[0];
        ("closers".to_string(), format!("several-{first}"))
    } else if query.contains("since: $since") {
        let day = field("since=")
            .unwrap_or_default()
            .get(..10)
            .unwrap_or_default();
        ("closed".to_string(), format!("since-{day}"))
    } else if query.contains("issues(first:") {
        let mut name = "list".to_string();
        let states = list(args, "states");
        if states == ["OPEN"] {
            name.push_str("-open");
        }
        if states == ["CLOSED"] {
            name.push_str("-closed");
        }
        for label in list(args, "labels") {
            name.push('-');
            name.push_str(&label.replace(':', "_"));
        }
        if let Some(no) = field("milestone=") {
            name.push_str(&format!("-m{no}"));
        }
        let dir = match repo {
            PROJECT => "list",
            other => other.split('/').next_back().unwrap_or_default(),
        };
        (dir.to_string(), name)
    } else {
        let dir = format!("issue-{}", field("number=").unwrap_or_default());
        let name = if query.contains("closes:") {
            match (query.contains("events:"), back) {
                (false, _) => "ticket-cut".to_string(),
                (true, false) => "ticket".to_string(),
                (true, true) => "ticket-back".to_string(),
            }
        } else if query.contains("events:") {
            let types = list(args, "types");
            let mut name = "history".to_string();
            if types.len() != 14 {
                name.push('-');
                name.push_str(&types.join("+").to_ascii_lowercase());
            }
            if back {
                name.push_str("-back");
            }
            name
        } else if query.contains("mentions:") {
            "mentions".to_string()
        } else if query.contains("blockedBy(") {
            "blockers".to_string()
        } else if query.contains("subIssues") {
            "parts".to_string()
        } else if query.contains("parent {") {
            "parent".to_string()
        } else {
            "exists".to_string()
        };
        (dir, name)
    };
    if let Some(cursor) = field("cursor=") {
        name.push('-');
        name.push_str(cursor);
    }
    (dir, name)
}

impl Replay {
    /// The parents' question: the answer recorded for each asked number,
    /// slot by slot. A number whose recording holds no node for it
    /// panics: an answer is never made from another question's.
    fn parents(&self, args: &[&str]) -> Result<String, String> {
        let asked = slots::asked(args);
        let mut whole = None;
        let mut held: Vec<u64> = Vec::new();
        for no in &asked {
            let at = answers::find(&format!("issue-{no}"), "parent.json")
                .unwrap_or_else(|| panic!("no recording of the parents' question of {no}"));
            let text =
                std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            held.extend(
                asked
                    .iter()
                    .copied()
                    .filter(|n| text.contains(&format!("\"n{n}\""))),
            );
            whole = Some(text);
        }
        // Every asked alias must be held by some recording. The kit holds
        // the whole question in each, so nothing legitimate changes.
        if let Some(no) = asked.iter().find(|n| !held.contains(n)) {
            panic!("no recording of the parents' question of {no}");
        }
        Ok(slots::reslot(&whole.unwrap_or_default(), &asked, |n| {
            format!("n{n}")
        }))
    }
}

impl GhRunner for Replay {
    /// `run`, and beside a `.fail` what gh printed as it failed, from
    /// `<read>.answer.json` where there is one.
    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.run(args).map_err(|why| {
            let answer = match args {
                ["api", "graphql", ..] => {
                    let (dir, name) = question(&self.repo, args);
                    let at = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("tests/recorded")
                        .join(dir)
                        .join(format!("{name}.answer.json"));
                    std::fs::read_to_string(at)
                        .ok()
                        .map(|out| reslotted(args, out))
                }
                _ => None,
            };
            Failed { why, answer }
        })
    }

    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.asked.0.store(self.asked.get() + 1, Ordering::SeqCst);
        let none = || format!("no recording of {args:?}");
        if args
            .last()
            .is_some_and(|q| q.ends_with("{ databaseId nameWithOwner } }"))
        {
            let at = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests/synthetic/repository/here/name.json");
            return std::fs::read_to_string(at).map_err(|_| none());
        }
        let query = args
            .iter()
            .find_map(|a| a.strip_prefix("query="))
            .unwrap_or_default();
        if is_parents(query) {
            return self.parents(args);
        }
        let (dir, name) = match args {
            ["api", "graphql", ..] => question(&self.repo, args),
            ["api", path] if *path == format!("repos/{}", self.repo) => {
                let at = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("tests/synthetic/repository/here/rest.json");
                return std::fs::read_to_string(at).map_err(|_| none());
            }
            ["api", "-X", "DELETE", path] => {
                let rest = path
                    .strip_prefix(&format!("repos/{}/issues/", self.repo))
                    .ok_or_else(none)?;
                let issue = rest.split('/').next().unwrap_or_default();
                (format!("issue-{issue}"), "unmark".to_string())
            }
            ["api", path, ..] => {
                let rest = path
                    .strip_prefix(&format!("repos/{}/issues/", self.repo))
                    .ok_or_else(none)?;
                match rest.split_once('/') {
                    Some((n, "events?per_page=100")) => {
                        (format!("issue-{n}"), "events".to_string())
                    }
                    None => (format!("issue-{rest}"), "issue".to_string()),
                    Some(_) => return Err(none()),
                }
            }
            _ => return Err(none()),
        };
        if let Some(at) = answers::find(&dir, &format!("{name}.json")) {
            let out =
                std::fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            return Ok(reslotted(args, out));
        }
        match answers::find(&dir, &format!("{name}.fail")) {
            Some(at) => {
                let why = std::fs::read_to_string(&at)
                    .unwrap_or_else(|e| panic!("{}: {e}", at.display()));
                Err(why.trim_end().to_string())
            }
            None => panic!("no recording {name} of {args:?}"),
        }
    }
}

/// A recorded answer of a question by number aliases, as its slot
/// question is answered: the closers' aliases are `i<n>`. Any other
/// answer as recorded.
fn reslotted(args: &[&str], out: String) -> String {
    let query = args
        .iter()
        .find_map(|a| a.strip_prefix("query="))
        .unwrap_or_default();
    match is_closers(query) {
        true => slots::reslot(&out, &slots::asked(args), |n| format!("i{n}")),
        false => out,
    }
}

/// The time the replay's clock reads: a spent budget answers it as `until`.
fn replay_now() -> i64 {
    1_767_225_600
}

/// The adapter of a fixture project over its recordings, and the count of
/// the calls it made.
pub fn adapter_of(repo: &str) -> (GitHub, Arc<Count>) {
    let asked = Arc::new(Count::default());
    let replay = Replay {
        repo: repo.to_string(),
        asked: Arc::clone(&asked),
    };
    (
        GitHub::new(repo, Box::new(replay)).on_clock(replay_now),
        asked,
    )
}
