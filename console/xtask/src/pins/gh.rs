//! The pins' anonymous reads of the code host, as plain `gh` calls of
//! this program's own making: the same shape as the World runs curl, the
//! program a field of the wiring, `gh` by default, so a law hands it a
//! scripted fake by its path.
//!
//! The handle answers `releases` and `tags` and nothing else: every
//! other method, and the report and cite duties, answer the ports'
//! refusal of no support with no child started, and nothing else reaches
//! the site through it. The reads are anonymous: no token of any kind is
//! added to the child's environment, and the token variables of the
//! person's account are taken off it, so a pins read carries no
//! credential whoever runs the task.
//!
//! The budget is kept per run: each named project gets at most one
//! releases read and one tags read, however many pinned tools name it. A
//! second asking for the same project is served from what the first read
//! brought, with no second child.

use serde_json::Value;
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::process::Command;
use std::sync::{Arc, Mutex};
use tehas_ports::{
    Access, At, Bound, Branch, Change, ChangeDelta, ChangeDigest, ChangeEvent, ChangeFilter,
    ChangeNo, ChangedFile, Checks, Cite, Cites, CodeHost, CommitId, Cursor, Did, Facts, FileName,
    Got, Outcome, Passing, Refusal, Release, ReleaseFile, ReleaseId, Remote, RepoPath, Report,
    Reports, Rev, Sent, Tag, TagName, Took, Unread, WebLink, Whole, Window,
};

use super::AnonHost;

/// Why one gh read did not bring its answer: our words for the task's
/// stderr, and the outcome the ports' road carries.
pub(super) struct GhRead {
    pub(super) said: String,
    pub(super) outcome: Outcome,
}

impl GhRead {
    /// A read that did not answer: the full words go to the task's
    /// stderr, the one place a person running it sees, since the ports'
    /// road carries only the outcome's fixed line.
    fn say(said: String, outcome: Outcome) -> GhRead {
        let read = GhRead { said, outcome };
        eprintln!("xtask: pins: {}", read.said);
        read
    }
}

/// The token variables gh itself reads. None is ever set for a pins
/// read, and each is taken off the child's environment, so the task
/// forwards no credential of the person's account even where their shell
/// exports one.
const TOKEN_VARS: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// What a run has read of one named project: what its one read of each
/// kind brought, or the outcome that stopped it. A second asking is
/// served from here, with no second child.
#[derive(Default, Clone)]
struct Read {
    releases: Option<Got<Vec<Release>>>,
    tags: Option<Got<Vec<Tag>>>,
}

/// The pins' anonymous code host wiring: the plain `gh` reads behind the
/// handle maker. Clone it freely: every clone serves from the same
/// budget, the run's.
#[derive(Clone, Default)]
pub struct Gh {
    /// The gh program to run: `gh` on the PATH, or a law's scripted fake
    /// by its path, as the pins World names its curl.
    pub gh: String,
    /// What this run has read of each named project.
    read: Arc<Mutex<HashMap<String, Read>>>,
}

impl Gh {
    /// The wiring of a release run: the plain `gh` the PATH gives.
    pub fn on_path() -> Gh {
        Gh::at("gh")
    }

    /// The wiring running `program` for every read, as the pins World
    /// names its curl: a law's scripted fake is run by its path.
    pub fn at(program: &str) -> Gh {
        Gh {
            gh: program.to_string(),
            read: Arc::default(),
        }
    }

    /// The anonymous handle maker the pins World is given: a handle of
    /// `repo` per asking, all serving from this run's budget.
    pub fn anon(&self) -> Box<AnonHost> {
        let gh = self.clone();
        Box::new(move |repo: &str| {
            Ok(Box::new(Host {
                gh: gh.clone(),
                repo: repo.to_string(),
            }) as Box<dyn CodeHost + Send>)
        })
    }

    /// The project's releases, whole, once per run: the first asking runs
    /// the gh call, every later asking is served from what it brought.
    fn releases(&self, repo: &str, bound: Bound) -> Got<Vec<Release>> {
        let mut held = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let read = held.entry(repo.to_string()).or_default();
        if let Some(got) = read.releases.clone() {
            return got;
        }
        let path = format!("repos/{repo}/releases?per_page={}", bound.get());
        let got = gh_array(&self.gh, &path)
            .map_err(|b| b.outcome)
            .and_then(|items| items.iter().map(to_release).collect());
        read.releases = Some(got.clone());
        got
    }

    /// The project's tags, whole, once per run, as `releases` is.
    fn tags(&self, repo: &str, bound: Bound) -> Got<Vec<Tag>> {
        let mut held = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let read = held.entry(repo.to_string()).or_default();
        if let Some(got) = read.tags.clone() {
            return got;
        }
        let path = format!("repos/{repo}/tags?per_page={}", bound.get());
        let got = gh_array(&self.gh, &path)
            .map_err(|b| b.outcome)
            .and_then(|items| items.iter().map(to_tag).collect());
        read.tags = Some(got.clone());
        got
    }
}

/// One project's anonymous handle: its reads run through `gh`, the
/// budget serving them from the run.
struct Host {
    gh: Gh,
    repo: String,
}

/// The JSON array one gh read brings, or why it did not. A program that
/// cannot start is a `cannot run` line naming the program; a read the
/// site did not grant is a `cannot get` line naming the project through
/// its endpoint; an answer that is not a JSON array does not read.
pub(super) fn gh_array(gh: &str, path: &str) -> Result<Vec<Value>, GhRead> {
    let mut cmd = Command::new(gh);
    cmd.args(["api", "--hostname", "github.com", "--paginate", path]);
    for var in TOKEN_VARS {
        cmd.env_remove(var);
    }
    let out = cmd.output().map_err(|e| {
        GhRead::say(
            format!("cannot run {gh}: {e}"),
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        )
    })?;
    if !out.status.success() {
        let code = out
            .status
            .code()
            .map_or_else(|| "a signal".to_string(), |c| c.to_string());
        return Err(GhRead::say(
            format!("cannot get {path}: gh failed with status {code}"),
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe,
            },
        ));
    }
    serde_json::from_slice::<Value>(&out.stdout)
        .ok()
        .and_then(|v| v.as_array().cloned())
        .ok_or_else(|| {
            GhRead::say(
                format!("cannot get {path}: the answer does not read"),
                Outcome::Unread(Unread::Malformed),
            )
        })
}

/// One release as the list gives it, into the ports' shape; an item that
/// does not read fails the read closed.
fn to_release(v: &Value) -> Got<Release> {
    let mal = || Outcome::Unread(Unread::Malformed);
    let id = v["id"].as_u64().ok_or_else(mal)?;
    let tag = TagName::new(v["tag_name"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    let link = WebLink::new(v["html_url"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    let mut r = Release::new(ReleaseId::new(id.to_string()), tag, link);
    r.title = text(v, "name")?;
    r.draft = v["draft"].as_bool().ok_or_else(mal)?;
    r.prerelease = v["prerelease"].as_bool().ok_or_else(mal)?;
    r.published = match &v["published_at"] {
        Value::Null => None,
        Value::String(t) => Some(At::new(tehas_core::time::from_iso(t).ok_or_else(mal)?)),
        _ => return Err(mal()),
    };
    r.notes = text(v, "body")?;
    r.files = v["assets"]
        .as_array()
        .ok_or_else(mal)?
        .iter()
        .map(|a| {
            Ok(ReleaseFile::new(
                FileName::new(a["name"].as_str().ok_or_else(mal)?).map_err(|_| mal())?,
                a["size"].as_u64().ok_or_else(mal)?,
            ))
        })
        .collect::<Got<Vec<_>>>()?;
    Ok(r)
}

/// A list field that is text or not there: absent and null read as the
/// empty text the ports' field holds for it; anything else does not read.
fn text(v: &Value, field: &str) -> Got<String> {
    match &v[field] {
        Value::String(s) => Ok(s.clone()),
        Value::Null => Ok(String::new()),
        _ => Err(Outcome::Unread(Unread::Malformed)),
    }
}

/// One tag as the list gives it, into the ports' shape. The list names
/// no tag's time and no annotation, so `at` stays None and `annotated`
/// false; its commit is peeled, as the list gives it.
fn to_tag(v: &Value) -> Got<Tag> {
    let mal = || Outcome::Unread(Unread::Malformed);
    let name = TagName::new(v["name"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    let commit = CommitId::new(v["commit"]["sha"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    Ok(Tag::new(name, commit))
}

/// What no anonymous pins handle does, said as an unserved method is
/// said elsewhere in this workspace.
fn unsupported() -> Outcome {
    Outcome::Refused(Refusal::Unsupported)
}

/// Past the bound the whole list is not given, as any whole read is.
fn whole<T>(items: Vec<T>, bound: Bound) -> Got<Whole<T>> {
    if items.len() > bound.get() as usize {
        return Err(Outcome::Unread(Unread::Cut));
    }
    Ok(Whole::new(items))
}

impl Reports for Host {
    /// The pins reads keep no reports: they ask no account and hold no
    /// health to say.
    fn take_reports(&mut self) -> Vec<Report> {
        Vec::new()
    }
}

impl Cites for Host {
    /// An anonymous pins handle cites nothing and links nothing: it is
    /// no handle of an account on a project.
    fn cite(&self, _: &Cite) -> String {
        String::new()
    }

    fn link(&self, _: &Cite) -> Option<WebLink> {
        None
    }
}

impl CodeHost for Host {
    fn facts(&mut self) -> Got<Facts> {
        Err(unsupported())
    }

    fn branch(&mut self, _: &Branch) -> Got<Option<CommitId>> {
        Err(unsupported())
    }

    fn file(&mut self, _: &RepoPath, _: &Rev, _: u64) -> Got<Vec<u8>> {
        Err(unsupported())
    }

    fn changes(&mut self, _: &ChangeFilter, _: Bound) -> Got<Whole<ChangeDigest>> {
        Err(unsupported())
    }

    fn change(&mut self, _: ChangeNo, _: Bound) -> Got<Change> {
        Err(unsupported())
    }

    fn changed_files(&mut self, _: ChangeNo, _: Bound) -> Got<Whole<ChangedFile>> {
        Err(unsupported())
    }

    fn activity(&mut self, _: ChangeNo, _: Window) -> Got<Took<ChangeEvent>> {
        Err(unsupported())
    }

    fn checks(&mut self, _: &CommitId, _: Option<&str>) -> Got<Checks> {
        Err(unsupported())
    }

    /// The tags of the project, from the one gh read of the run, whole
    /// within the bound.
    fn tags(&mut self, bound: Bound) -> Got<Whole<Tag>> {
        let items = self.gh.tags(&self.repo, bound)?;
        whole(items, bound)
    }

    fn recent_tags(&mut self, _: NonZeroU32) -> Got<Took<Tag>> {
        Err(unsupported())
    }

    fn resolve_tag(&mut self, _: &TagName) -> Got<CommitId> {
        Err(unsupported())
    }

    /// The releases of the project, drafts among them, from the one gh
    /// read of the run, whole within the bound.
    fn releases(&mut self, bound: Bound) -> Got<Whole<Release>> {
        let items = self.gh.releases(&self.repo, bound)?;
        whole(items, bound)
    }

    fn recent_releases(&mut self, _: NonZeroU32) -> Got<Took<Release>> {
        Err(unsupported())
    }

    fn latest_release(&mut self) -> Got<Option<Release>> {
        Err(unsupported())
    }

    fn release(&mut self, _: &TagName) -> Got<Release> {
        Err(unsupported())
    }

    fn download(&mut self, _: &TagName, _: &FileName, _: u64, _: &mut dyn std::io::Write) -> Did {
        Err(unsupported())
    }

    fn archive(&mut self, _: &CommitId, _: u64, _: &mut dyn std::io::Write) -> Did {
        Err(unsupported())
    }

    fn delta(&mut self, _: Option<&Cursor>, _: Bound) -> Got<ChangeDelta> {
        Err(unsupported())
    }

    fn remote(&mut self, _: Access) -> Got<Remote> {
        Err(unsupported())
    }
}
