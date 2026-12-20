//! The pins' anonymous reads of the code host, as plain `curl` calls of
//! this program's own making: the same family as the World runs curl, `-q`
//! first so the person's curl file is never read, the program a field of
//! the wiring, `curl` by default, so a law hands it a scripted fake by its
//! path.
//!
//! The handle answers `releases` and `tags` and nothing else: every other
//! method, and the report and cite duties, answer the ports' refusal of no
//! support with no child started, and nothing else reaches the site through
//! it. The reads are anonymous: no token of any kind is added to the
//! child's environment, the token variables of the person's account are
//! taken off it, and no authorization header and no netrc flag ever stands
//! in the arguments, so a pins read carries no credential whoever runs the
//! task.
//!
//! Each read asks one page of the site's list, never a paginated one. A
//! page that comes back full cannot say the list ends there: it is a
//! bounded read, said as the ports say a read cut past its bound, never
//! vouched whole and never answered as none, asked at the page's own
//! count or past it alike. A page with room left is the whole list within
//! the bound: the handle keeps that strict answer for the ports' road.
//! The pins' consumer does not ride it: it takes the one page with its
//! full flag, and a pin older than a full page is refused in the
//! consumer's own words, never said absent.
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

use super::LIMIT_OUT;

/// Why one curl read did not bring its answer: our words for the task's
/// stderr, and the outcome the ports' road carries.
pub(super) struct CurlRead {
    pub(super) said: String,
    pub(super) outcome: Outcome,
}

impl CurlRead {
    /// A read that did not answer: the full words go to the task's
    /// stderr, the one place a person running it sees, since the ports'
    /// road carries only the outcome's fixed line.
    fn say(said: String, outcome: Outcome) -> CurlRead {
        let read = CurlRead { said, outcome };
        eprintln!("xtask: pins: {}", read.said);
        read
    }
}

/// The token variables the person's account exports. None is ever set for
/// a pins read, and each is taken off the child's environment, so the task
/// forwards no credential of the person's account even where their shell
/// exports one.
const TOKEN_VARS: [&str; 4] = [
    "GH_TOKEN",
    "GITHUB_TOKEN",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// The one page size every read asks for. The site answers at most this
/// many items in one call; a read is one page, never a paginated list.
pub const PAGE: u32 = 100;

/// The one page as the pins' consumer reads it: the items it brought
/// and the flag that says the page came back full, meaning the list may
/// continue past what was read.
#[derive(Debug)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub full: bool,
}

impl<T> Page<T> {
    /// The page of a list's answer, as far as the one read reaches.
    pub fn of(items: Vec<T>) -> Page<T> {
        let full = items.len() >= PAGE as usize;
        Page {
            items: items.into_iter().take(PAGE as usize).collect(),
            full,
        }
    }
}

/// One project's anonymous handle made on demand: the shape the strict
/// road of the ports is asked in. The consumer's readers below are the
/// road the task rides; the maker stands for the laws that vouch the
/// handle's strictness.
#[cfg(test)]
pub type AnonHost = dyn Fn(&str) -> Got<Box<dyn CodeHost + Send>> + Send + Sync;

/// The consumer's reader of one project's releases: its page, with its
/// full flag.
pub type AnonReleases = dyn Fn(&str) -> Got<Page<Release>> + Send + Sync;

/// The consumer's reader of one project's tags, as the releases reader.
pub type AnonTags = dyn Fn(&str) -> Got<Page<Tag>> + Send + Sync;

/// The consumer's two readers of a run, as the wiring hands them over.
pub type Pages = (Box<AnonReleases>, Box<AnonTags>);

/// The read url of one project's `what` (`releases` or `tags`): the public
/// API of GitHub, asked anonymously, one page.
pub(super) fn read_url(repo: &str, what: &str) -> String {
    format!("https://api.github.com/repos/{repo}/{what}?per_page={PAGE}")
}

/// What a run has read of one named project: what its one read of each
/// kind brought, or the outcome that stopped it. A second asking is
/// served from here, with no second child.
#[derive(Default, Clone)]
struct Read {
    releases: Option<Got<Vec<Release>>>,
    tags: Option<Got<Vec<Tag>>>,
}

/// The pins' anonymous code host wiring: the plain anonymous `curl` reads
/// behind the handle maker. Clone it freely: every clone serves from the
/// same budget, the run's.
#[derive(Clone)]
pub struct AnonCurl {
    /// The curl to run: `curl` on the PATH, or a law's scripted fake by
    /// its path, as the pins World names its curl.
    pub curl: String,
    /// What this run has read of each named project.
    read: Arc<Mutex<HashMap<String, Read>>>,
}

impl AnonCurl {
    /// The wiring of a release run: the plain `curl` the PATH gives.
    pub fn on_path() -> AnonCurl {
        AnonCurl::at("curl")
    }

    /// The wiring running `program` for every read, as the pins World
    /// names its curl: a law's scripted fake is run by its path.
    pub fn at(program: &str) -> AnonCurl {
        AnonCurl {
            curl: program.to_string(),
            read: Arc::default(),
        }
    }

    /// The anonymous handle maker of the ports' road: a handle of
    /// `repo` per asking, all serving from this run's budget. The
    /// handle answers a full page as a read cut past its bound, at any
    /// asking; the laws vouch that strictness, and the consumer's page
    /// readers are the road the task rides.
    #[cfg(test)]
    pub fn anon(&self) -> Box<AnonHost> {
        let curl = self.clone();
        Box::new(move |repo: &str| {
            Ok(Box::new(Host {
                curl: curl.clone(),
                repo: repo.to_string(),
            }) as Box<dyn CodeHost + Send>)
        })
    }

    /// The consumer's page readers of this run: each takes the run's
    /// one read of the project and keeps the page with its full flag.
    /// The consumer does not ride the strict handle above: a full page
    /// is its answer, not a cut.
    pub fn pages(&self) -> Pages {
        let releases = {
            let curl = self.clone();
            Box::new(move |repo: &str| {
                let host = Host {
                    curl: curl.clone(),
                    repo: repo.to_string(),
                };
                Ok(Page::of(host.read_releases()?))
            }) as Box<AnonReleases>
        };
        let tags = {
            let curl = self.clone();
            Box::new(move |repo: &str| {
                let host = Host {
                    curl: curl.clone(),
                    repo: repo.to_string(),
                };
                Ok(Page::of(host.read_tags()?))
            }) as Box<AnonTags>
        };
        (releases, tags)
    }

    /// The project's releases, once per run: the first asking runs the
    /// curl call, every later asking is served from what it brought. The
    /// page it brought is no list yet: the handle says what it answers.
    fn releases(&self, repo: &str) -> Got<Vec<Release>> {
        let mut held = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let read = held.entry(repo.to_string()).or_default();
        if let Some(got) = read.releases.clone() {
            return got;
        }
        let url = read_url(repo, "releases");
        let got = read_array(&self.curl, &url)
            .map_err(|b| b.outcome)
            .and_then(|items| items.iter().map(to_release).collect());
        read.releases = Some(got.clone());
        got
    }

    /// The project's tags, once per run, as `releases` is.
    fn tags(&self, repo: &str) -> Got<Vec<Tag>> {
        let mut held = self.read.lock().unwrap_or_else(|p| p.into_inner());
        let read = held.entry(repo.to_string()).or_default();
        if let Some(got) = read.tags.clone() {
            return got;
        }
        let url = read_url(repo, "tags");
        let got = read_array(&self.curl, &url)
            .map_err(|b| b.outcome)
            .and_then(|items| items.iter().map(to_tag).collect());
        read.tags = Some(got.clone());
        got
    }
}

/// One project's anonymous handle: its reads run through `curl`, the
/// budget serving them from the run.
struct Host {
    curl: AnonCurl,
    repo: String,
}

impl Host {
    /// The run's one releases read of this project, as items: the
    /// consumer's road, which takes the full page as its answer.
    fn read_releases(&self) -> Got<Vec<Release>> {
        self.curl.releases(&self.repo)
    }

    /// The run's one tags read of this project, as items.
    fn read_tags(&self) -> Got<Vec<Tag>> {
        self.curl.tags(&self.repo)
    }
}

/// One item of a list's JSON answer, read by serde: the small private
/// shape the reads take in place of a bare value.
#[derive(Debug)]
pub(super) struct Item {
    doc: serde_json::Value,
}

/// The JSON array one curl read brings, or why it did not. The call is the
/// family the pins World runs its curl by, `-q` first so the person's curl
/// file is never read, with nothing that names a credential and the netrc
/// never asked for. A program that cannot start is a `cannot run` line
/// naming the program; a read the site did not grant is a `cannot get`
/// line naming the project through its url, said as the operations library
/// says a failed curl; an answer that is not a JSON array does not read.
pub(super) fn read_array(program: &str, url: &str) -> Result<Vec<Item>, CurlRead> {
    let mut cmd = Command::new(program);
    cmd.args([
        "-q",
        "-fsSL",
        "--max-time",
        "600",
        "--retry",
        "3",
        "-A",
        "tehas-pins",
        "-w",
        LIMIT_OUT,
        "-K",
        "-",
        url,
    ]);
    for var in TOKEN_VARS {
        cmd.env_remove(var);
    }
    let out = cmd.output().map_err(|e| {
        CurlRead::say(
            format!("cannot run {program}: {e}"),
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
        )
    })?;
    if !out.status.success() {
        let why = tehas_ops::curl::failed(
            out.status.code(),
            &String::from_utf8_lossy(&out.stderr),
            Sent::No,
            tehas_core::time::now(),
        );
        return Err(CurlRead::say(
            format!("cannot get {url}: {}", why.line()),
            why,
        ));
    }
    serde_json::from_slice::<Vec<serde_json::Value>>(&out.stdout)
        .map(|docs| docs.into_iter().map(|doc| Item { doc }).collect())
        .map_err(|_| {
            CurlRead::say(
                format!("cannot get {url}: the answer does not read"),
                Outcome::Unread(Unread::Malformed),
            )
        })
}

/// One release as the list gives it, into the ports' shape; an item that
/// does not read fails the read closed.
fn to_release(item: &Item) -> Got<Release> {
    let v = &item.doc;
    let mal = || Outcome::Unread(Unread::Malformed);
    let id = v["id"].as_u64().ok_or_else(mal)?;
    let tag = TagName::new(v["tag_name"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    let link = WebLink::new(v["html_url"].as_str().ok_or_else(mal)?).map_err(|_| mal())?;
    let mut r = Release::new(ReleaseId::new(id.to_string()), tag, link);
    r.title = text(item, "name")?;
    r.draft = v["draft"].as_bool().ok_or_else(mal)?;
    r.prerelease = v["prerelease"].as_bool().ok_or_else(mal)?;
    r.published = match &v["published_at"] {
        Value::Null => None,
        Value::String(t) => Some(At::new(tehas_core::time::from_iso(t).ok_or_else(mal)?)),
        _ => return Err(mal()),
    };
    r.notes = text(item, "body")?;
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
fn text(item: &Item, field: &str) -> Got<String> {
    match &item.doc[field] {
        Value::String(s) => Ok(s.clone()),
        Value::Null => Ok(String::new()),
        _ => Err(Outcome::Unread(Unread::Malformed)),
    }
}

/// One tag as the list gives it, into the ports' shape. The list names
/// no tag's time and no annotation, so `at` stays None and `annotated`
/// false; its commit is peeled, as the list gives it.
fn to_tag(item: &Item) -> Got<Tag> {
    let v = &item.doc;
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

/// The one page as the ports answer a read of a list. The bound rule
/// stands as the first take kept it: more than the bound is a read cut
/// past its bound, never whole and never none. The one page adds its
/// ceiling: a page full of `PAGE` items cannot say the list ends there,
/// and is a bounded read said with the same cut words, asked at the
/// page's own count or past it alike. A page with room left is the whole
/// list within the bound.
fn page<T>(items: Vec<T>, bound: Bound) -> Got<Whole<T>> {
    if items.len() >= PAGE as usize || items.len() > bound.get() as usize {
        return Err(Outcome::Unread(Unread::Cut));
    }
    Ok(Whole::new(items))
}

impl Reports for Host {
    /// The pins reads keep no reports: they ask no account and hold no
    /// health to say.
    fn take_reports(&mut self) -> Got<Vec<Report>> {
        Ok(Vec::new())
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

    /// The tags of the project, from the one curl read of the run, as the
    /// page is answered: whole within the bound, a bounded read when the
    /// page comes back full.
    fn tags(&mut self, bound: Bound) -> Got<Whole<Tag>> {
        let items = self.curl.tags(&self.repo)?;
        page(items, bound)
    }

    fn recent_tags(&mut self, _: NonZeroU32) -> Got<Took<Tag>> {
        Err(unsupported())
    }

    fn resolve_tag(&mut self, _: &TagName) -> Got<CommitId> {
        Err(unsupported())
    }

    /// The releases of the project, drafts among them, from the one curl
    /// read of the run, as the page is answered: whole within the bound,
    /// a bounded read when the page comes back full.
    fn releases(&mut self, bound: Bound) -> Got<Whole<Release>> {
        let items = self.curl.releases(&self.repo)?;
        page(items, bound)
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
