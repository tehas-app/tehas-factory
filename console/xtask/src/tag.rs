//! tag-release: tag the head of the remote's default branch as the next
//! release, or with `--branch` an alpha or a beta on the head of the branch
//! its minor is made on (`prerelease_branch`). scripts/tag-release.sh execs it; its header is the usage, the
//! order of the steps and the exit statuses, and `--help` prints it.
//!
//! The steps run in the order the script has always run them, with the same
//! lines on stderr and the tag alone on stdout. The code host, its pull
//! requests and the upstream work of a polyfill are asked through the ports,
//! as the operator, on the code host the program's wiring gives ([`CodeHost`]).
//! git, gh for the release gate's runs, docker, the console's
//! `rukas`, scripts/polyfills.sh, scripts/verify.sh and
//! the head's scripts/collect-changelog.sh are still the programs that do
//! the work; what moved here is what decides between them: the next version, the remote's head, the changelog's
//! section and its Adopter action with the head's changelog fragments
//! counted (src/changelog.rs), the name of a release's section, which
//! polyfills still stand in for work upstream is doing, and the pull
//! requests' text.
//!
//! Every command runs in the checkout the script lives in, as the script ran
//! them after its `cd`; the gate and the commits of a pull request run in a
//! worktree of the head, removed when the task ends.

use crate::changelog::{collect, name_release, order, records, sections, Refusal};
use crate::notes::{action_alone, misnamed, misnamed_why, new_since, page, PAGE_MAX_BYTES};
use crate::pack::{is_exec, logical, Stage};
use serde_json::Value;
use std::fs::File;
use std::num::NonZeroU64;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;
use tehas_core::version::{self, Stage as Pre};
use tehas_ports::{At, Body, Branch, ChangeNo, ChangeState, NewChange, Release, WebLink, ALL_MAX};

thread_local! {
    /// The lines a test listens for, kept in place of stderr.
    static HEARD: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// A line on stderr, or kept for the test that listens on this thread.
fn said(line: String) {
    HEARD.with(|h| match h.borrow_mut().as_mut() {
        Some(kept) => {
            kept.push_str(&line);
            kept.push('\n');
        }
        None => eprintln!("{line}"),
    })
}

/// `eprintln!` through [`said`].
macro_rules! say {
    ($($arg:tt)*) => {
        said(format!($($arg)*))
    };
}

/// From now on this thread's lines are kept, not printed.
#[cfg(test)]
fn listen() {
    HEARD.with(|h| *h.borrow_mut() = Some(String::new()));
}

/// The lines kept since [`listen`], taken.
#[cfg(test)]
fn heard() -> String {
    HEARD.with(|h| {
        h.borrow_mut()
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    })
}

/// The code hosts tag-release asks, as the program's wiring makes them.
pub trait CodeHost {
    /// The project `owner/name` a git remote names; None when it names no
    /// project of the code host.
    fn project_of(&self, url: &str) -> Option<String>;

    fn open_pulls(&self, project: &str) -> Result<Vec<(Branch, WebLink)>, String>;

    /// The state of one pull request; None when it cannot be found.
    fn pull_state(&self, project: &str, no: ChangeNo) -> Option<ChangeState>;

    fn has_issue(&self, project: &str, number: NonZeroU64) -> bool;

    fn open_pull(&self, project: &str, new: &NewChange) -> Result<WebLink, String>;

    /// The tags of the published finals: no draft and no prerelease.
    fn finals(&self, project: &str) -> Result<Vec<String>, String>;

    /// Every published release of the project, prereleases too, as the public
    /// list has them.
    fn listed(&self, project: &str) -> Result<Vec<Release>, String>;
}

/// gh's own name for the branch a pull request merges from.
const HEAD: &str = "headRefName";

/// The bound of one call of the operator's gh.
const ASK_BOUND: Duration = Duration::from_secs(30);

/// Every question is the operator's own, as the gh of the operator's shell
/// asked them.
pub struct Operator;

impl Operator {
    /// One call of gh of the operator's PATH, in [`ASK_BOUND`]: its
    /// standard output, or why it failed.
    fn ask(&self, args: &[&str], input: Option<&str>) -> Result<String, String> {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        answer(tehas_core::call::run_input("gh", &args, input, ASK_BOUND))
    }

    /// The `fields` of what `gh <noun> list` lists of a project with `only`.
    fn list(
        &self,
        noun: &str,
        project: &str,
        only: &[&str],
        fields: &str,
    ) -> Result<String, String> {
        let args = listing(noun, project, only, fields);
        self.ask(&args.iter().map(String::as_str).collect::<Vec<_>>(), None)
    }
}

/// The arguments of gh that list all of a project's `noun` that `only` takes.
fn listing(noun: &str, project: &str, only: &[&str], fields: &str) -> Vec<String> {
    let limit = ALL_MAX.get().to_string();
    let mut args = vec![noun, "list", "--repo", project, "--limit", &limit];
    args.extend(["--json", fields]);
    args.extend(only);
    args.into_iter().map(str::to_string).collect()
}

/// The published finals of the project whose releases `list` lists by the
/// arguments and the fields it is given.
fn finals_by(
    list: impl Fn(&[&str], &str) -> Result<String, String>,
) -> Result<Vec<String>, String> {
    let out = list(&["--exclude-drafts", "--exclude-pre-releases"], "tagName")?;
    read_finals(&out).ok_or("gh's answer is not a list of releases".to_string())
}

/// What a call of gh printed, or the first line it said of its failure: the
/// terminal is the operator's own.
fn answer(ran: tehas_core::call::Ran) -> Result<String, String> {
    if ran.ok() && !ran.unread {
        return Ok(ran.out);
    }
    let said = ran.err.lines().map(str::trim).find(|l| !l.is_empty());
    Err(match (said, ran.status) {
        (Some(line), _) => line.to_string(),
        (None, None | Some(0) | Some(137)) => "gh gave no answer".to_string(),
        (None, Some(n)) => format!("gh exited {n}"),
    })
}

/// The project of the answer to `gh repo view --json url`, host taken off.
fn read_project(out: &str) -> Option<String> {
    let v: Value = serde_json::from_str(out.trim()).ok()?;
    let path = v.get("url")?.as_str()?;
    project_from_url(path)
}

/// The project `owner/name` a remote line names on its own: host, owner and
/// repository standing in the line, the https form and the scp-like ssh form
/// `[user@]host:owner/name`, each with or without a trailing `.git` or slash.
/// None when the line's shape is not one of these; the caller asks the code
/// host's view then.
fn project_from_url(url: &str) -> Option<String> {
    let line = url.trim();
    let line = line.strip_suffix('/').unwrap_or(line);
    if let Some(path) = strip_folded(line, "https://") {
        let (_, path) = path.split_once('/')?;
        return named(path);
    }
    // The scp-like ssh form: the colon that separates host from path comes
    // before any slash. A form with a scheme of its own, ssh:// or the like,
    // keeps a slashed path after its colon and is left to the code host's
    // view.
    let (host, path) = line.split_once(':')?;
    if host.is_empty() || host.contains('/') || path.is_empty() || path.starts_with('/') {
        return None;
    }
    named(path)
}

/// `owner/name` of a repository, `.git` off the back.
fn named(path: &str) -> Option<String> {
    let path = match path.len().checked_sub(4) {
        Some(at) if path.is_char_boundary(at) && path[at..].eq_ignore_ascii_case(".git") => {
            &path[..at]
        }
        _ => path,
    };
    let (owner, name) = parts(path)?;
    Some(format!("{owner}/{name}"))
}

/// `text` after `prefix`, the prefix's ASCII case folded.
fn strip_folded<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &text[prefix.len()..])
}

/// `owner` and `name` of a repository a code host could hold, or None.
fn parts(repo: &str) -> Option<(&str, &str)> {
    let (owner, name) = repo.split_once('/')?;
    let owner_ok = !owner.is_empty()
        && owner.len() <= 39
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && !owner.contains("--");
    let name_ok = !name.is_empty()
        && name.len() <= 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !name.starts_with('-')
        && name != "."
        && name != ".."
        && !name.to_ascii_lowercase().ends_with(".git");
    (owner_ok && name_ok).then_some((owner, name))
}

/// The open pull requests of a `gh pr list --json` answer, or None.
fn read_pulls(out: &str) -> Option<Vec<(Branch, WebLink)>> {
    let v: Value = serde_json::from_str(out.trim()).ok()?;
    let mut pulls = Vec::new();
    for r in v.as_array()? {
        let text = |k: &str| r.get(k).and_then(Value::as_str);
        let head = Branch::new(text(HEAD)?).ok()?;
        let link = WebLink::new(text("url")?).ok()?;
        pulls.push((head, link));
    }
    Some(pulls)
}

/// The tags of the answer to `gh release list` with their names alone. None when
/// the text is not a list of them.
fn read_finals(out: &str) -> Option<Vec<String>> {
    let v: Value = serde_json::from_str(out).ok()?;
    let tag = |r: &Value| Some(r.get("tagName")?.as_str()?.to_string());
    v.as_array()?.iter().map(tag).collect()
}

/// When a state the answer does not date happened.
fn dated_now() -> At {
    tehas_ports::At::new(tehas_core::time::now())
}

impl CodeHost for Operator {
    fn project_of(&self, url: &str) -> Option<String> {
        let out = self
            .ask(&["repo", "view", url, "--json", "url"], None)
            .ok()?;
        read_project(&out)
    }

    fn open_pulls(&self, project: &str) -> Result<Vec<(Branch, WebLink)>, String> {
        let out = self.list("pr", project, &["--state", "open"], &format!("url,{HEAD}"))?;
        read_pulls(&out).ok_or("gh's answer is not a list of pull requests".to_string())
    }

    fn pull_state(&self, project: &str, no: ChangeNo) -> Option<ChangeState> {
        let out = self
            .ask(
                &[
                    "pr",
                    "view",
                    &no.get().to_string(),
                    "--repo",
                    project,
                    "--json",
                    "state",
                ],
                None,
            )
            .ok()?;
        let v: Value = serde_json::from_str(out.trim()).ok()?;
        let text = |k: &str| v.get(k).and_then(Value::as_str);
        let state = match text("state")? {
            "OPEN" => ChangeState::Open,
            "MERGED" => ChangeState::Merged {
                // the tag reads which state a pull request is in, not when.
                at: dated_now(),
                by: None,
                commit: None,
            },
            "CLOSED" => ChangeState::Closed {
                // nor by whom, nor which commit closed it.
                at: dated_now(),
            },
            _ => return None,
        };
        Some(state)
    }

    fn has_issue(&self, project: &str, number: NonZeroU64) -> bool {
        self.ask(
            &[
                "issue",
                "view",
                &number.get().to_string(),
                "--repo",
                project,
            ],
            None,
        )
        .is_ok()
    }

    fn open_pull(&self, project: &str, new: &NewChange) -> Result<WebLink, String> {
        if new.draft || !new.closes.is_empty() {
            return Err("this runner opens plain pull requests only".to_string());
        }
        let Body::Text(body) = &new.body else {
            return Err("this runner sends the body as text".to_string());
        };
        let head = new.head.as_str();
        let base = new.base.as_str();
        let out = self.ask(
            &[
                "pr",
                "create",
                "--repo",
                project,
                "--head",
                head,
                "--base",
                base,
                "--title",
                &new.title,
                "--body-file",
                "-",
            ],
            Some(body),
        )?;
        WebLink::new(out.lines().next().unwrap_or_default()).map_err(|e| e.to_string())
    }

    fn finals(&self, project: &str) -> Result<Vec<String>, String> {
        finals_by(|only, fields| self.list("release", project, only, fields))
    }

    fn listed(&self, project: &str) -> Result<Vec<Release>, String> {
        let args = pages::asked(project);
        let out = self.ask(&args.iter().map(String::as_str).collect::<Vec<_>>(), None)?;
        pages::read(&out).ok_or("gh's answer is not a list of releases".to_string())
    }
}

/// What the operator's environment names that the task runs, read by the
/// wiring: TEHAS_CONSOLE, the console whose `rukas` is asked (None: the
/// head's own, built with cargo), and the PATH its programs are found on
/// (None: the task's own).
#[derive(Default)]
pub struct Programs {
    pub console: Option<std::ffi::OsString>,
    pub path: Option<std::ffi::OsString>,
}

/// The state of an upstream pull request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upstream {
    Open,
    Merged,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Patch,
    Minor,
    Major,
}

#[derive(Debug, PartialEq)]
pub struct Args {
    pub part: Part,
    /// The release to make, named by --version, instead of a raised part.
    pub version: Option<String>,
    /// A prerelease of the next version, at this stage, instead of the release.
    pub pre: Option<Pre>,
    pub dry: bool,
    /// The check here before a pull request it opens. Without it no tag is made.
    pub verify: bool,
    /// The tag's message; empty takes the head's subject.
    pub message: String,
    pub remote: String,
    /// The --capabilities answer, absolute, when --rukas-caps gave one.
    pub rukas_caps: Option<PathBuf>,
    pub pins: bool,
    /// The minutes tag-release waits for the release gate.
    pub gate_wait: u64,
    /// The branch whose head is tagged, named by --branch, instead of the
    /// remote's default branch: an alpha, a beta or a patch.
    pub branch: Option<String>,
    /// Who lets the tag go on over the size of the list of releases, and why.
    pub over_list: Option<String>,
}

impl Default for Args {
    fn default() -> Args {
        Args {
            part: Part::Patch,
            version: None,
            pre: None,
            dry: false,
            verify: true,
            message: String::new(),
            remote: "origin".into(),
            rukas_caps: None,
            pins: true,
            gate_wait: 90,
            branch: None,
            over_list: None,
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum Parsed {
    Help,
    Run(Args),
}

/// The one branch besides the default the release workflow takes an alpha, a
/// beta or a patch of `release` (vX.Y.Z) from (.github/workflows/release.yml, its
/// first step): the branch where that minor is made, named vX.Y after it.
/// 2.2 alone is made on a branch of another name.
pub fn prerelease_branch(release: &str) -> &str {
    match release.rsplit_once('.').map_or(release, |(line, _)| line) {
        "v2.2" => "v22_riphub",
        line => line,
    }
}

/// The minor that is made on `branch`, named vX.Y: `prerelease_branch` read
/// the other way.
pub fn minor_made_on(branch: &str) -> &str {
    match branch {
        "v22_riphub" => "v2.2",
        line => line,
    }
}

/// The first of `tags`, the ones a commit holds, that is of a higher minor than
/// `release` (vX.Y.Z), compared as numbers, at whatever stage: a pre-alpha is
/// work of that minor as its final is. A commit with one gets no tag of
/// `release`, as the release workflow has it.
pub fn later_minor<'a>(tags: &'a str, release: &str) -> Option<&'a str> {
    let own = minor_of(release)?;
    tags.lines().find(|t| {
        let (base, stage) = t.split_once('-').unwrap_or((t, "final"));
        version::is_release(base) && !stage.is_empty() && minor_of(base).is_some_and(|m| m > own)
    })
}

/// The newest final of each older minor of the major of `next` that is not among
/// `held`, the tags a commit holds: `tags` has the newest first. A patch that was
/// made on its branch and not merged here is one.
pub fn lacked<'a>(tags: &'a str, held: &str, next: &str) -> Vec<&'a str> {
    let Some(own) = minor_of(next) else {
        return Vec::new();
    };
    let mut seen = Vec::new();
    let finals = tags.lines().filter(|t| version::is_release(t));
    let last = finals.filter(|t| {
        let older = minor_of(t).filter(|m| m.0 == own.0 && m.1 < own.1 && !seen.contains(m));
        seen.extend(older);
        older.is_some()
    });
    last.filter(|t| !held.lines().any(|h| h == *t)).collect()
}

/// The major and the minor of vX.Y.Z or vX.Y, as numbers.
fn minor_of(tag: &str) -> Option<(u64, u64)> {
    let mut parts = tag.strip_prefix('v')?.split('.').map(|p| p.parse().ok());
    Some((parts.next()??, parts.next()??))
}

/// A tag among `tags` of a minor that is open: later than the one of `last`,
/// the newest final (None: none is out), and earlier than the one of `next`.
/// A tag of `next` on the default branch would leave its final no place there.
pub fn open_minor<'a>(tags: &'a str, last: Option<&str>, next: &str) -> Option<&'a str> {
    let next = minor_of(next)?;
    let last = last.and_then(minor_of);
    tags.lines().find(|t| {
        t.split_once('-').is_some_and(|(base, stage)| {
            version::is_release(base)
                && !stage.is_empty()
                && minor_of(base).is_some_and(|m| m < next && last.is_none_or(|l| m > l))
        })
    })
}

/// The first of `files` (paths of a commit) that holds the frozen names of a
/// later minor than `release`, api/surface-X.Y.txt: the commit has the work of
/// that minor, whether or not it has a tag of it.
pub fn later_surface<'a>(files: &'a str, release: &str) -> Option<&'a str> {
    let own = minor_of(release)?;
    files.lines().find(|f| {
        f.strip_prefix("api/surface-")
            .and_then(|f| f.strip_suffix(".txt"))
            .and_then(|minor| minor_of(&format!("v{minor}")))
            .is_some_and(|m| m > own)
    })
}

/// The most bytes a release's notes may have as they are sent (`as_sent`).
/// The release workflow sends them to GitHub as one argument, which Linux
/// refuses above 131071 bytes, and GitHub takes at most 125000 characters. Its
/// release job stops above the same number, so tag-release refuses such a
/// page before it tags.
pub const NOTES_MAX_BYTES: usize = 125_000;

/// The bytes of a release's notes as the release workflow weighs and sends
/// them, `jq -Rs . | wc -c`: one JSON string and its line end, in which a
/// quote, a backslash and a line end are two bytes each and another control
/// character is six.
pub fn as_sent(notes: &str) -> usize {
    let bytes = notes.chars().map(|c| match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        '\0'..='\u{1f}' | '\u{7f}' => 6,
        c => c.len_utf8(),
    });
    bytes.sum::<usize>() + "\"\"\n".len()
}

/// What there is to say of the size of a page as `notes::page` made it: nothing
/// within `PAGE_MAX_BYTES`, a line when its Adopter action alone, which is never
/// cut, takes it over that, and an error when it is not to be published.
fn weighed(page: &str) -> Result<Option<String>, String> {
    let sent = as_sent(page);
    if sent > NOTES_MAX_BYTES {
        return Err(format!("is {sent} bytes as a release sends it, where a quote and a line end are two each, over the {NOTES_MAX_BYTES} byte limit for a release's notes: the release workflow sends them as one argument, which Linux refuses above 131071 bytes, and GitHub takes at most 125000 characters"));
    }
    let len = page.len();
    if len <= PAGE_MAX_BYTES {
        return Ok(None);
    }
    let over = format!("is {len} bytes, over the {PAGE_MAX_BYTES} of a page");
    if action_alone(page) {
        Ok(Some(format!("{over}: its Adopter action is never cut")))
    } else {
        Err(format!("{over}, and not by its Adopter action alone"))
    }
}

/// Why no tag is made without a run of the release gate, said after the option
/// or the setting that asked for one.
const GATE_WHY: &str = "leads to no tag: the release workflow publishes only a commit that has a green run of the release gate, started from the branch it is tagged on";

/// std4 §7's reason.
const PROOFS_WHY: &str = "std4 §7 tags a release candidate or a final only on a release gate run in which every Kani proof passed, and no option of the tagging tool skips them, the local gate included";

/// The refusal of an option that skips the proofs, said for a release
/// candidate or a final.
fn skip_refused(opt: &str) -> String {
    format!("{opt} is refused for a release candidate or a final: {PROOFS_WHY}. For an alpha or a beta it skips the check before a pull request, and leads to no tag.")
}

/// The arguments, as the script's loop read them: the first error in their
/// order, or --help wherever it comes before one. An error is said after
/// "tag-release: " and ends 64. A relative --rukas-caps is read from `pwd`.
pub fn parse(args: &[String], pwd: &Path) -> Result<Parsed, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--patch" => a.part = Part::Patch,
            "--minor" => a.part = Part::Minor,
            "--major" => a.part = Part::Major,
            "--version" => {
                a.version = Some(
                    it.next()
                        .filter(|v| version::is_release(v))
                        .ok_or("--version needs a release, vX.Y.Z")?
                        .clone(),
                )
            }
            "--pre" => {
                a.pre = Some(
                    it.next()
                        .and_then(|v| Pre::parse(v))
                        .ok_or("--pre needs alpha, beta or rc")?,
                )
            }
            "--dry-run" => a.dry = true,
            "--no-verify" => a.verify = false,
            "--no-pins" => a.pins = false,
            "--local-gate" => return Err(format!("--local-gate {GATE_WHY}")),
            "--gate-wait" => {
                a.gate_wait = it
                    .next()
                    .and_then(|v| v.parse().ok())
                    .ok_or("--gate-wait needs a number of minutes")?
            }
            "--message" => a.message = it.next().ok_or("--message needs a text")?.clone(),
            "--remote" => a.remote = it.next().ok_or("--remote needs a name")?.clone(),
            "--branch" => {
                a.branch = Some(
                    it.next()
                        .filter(|v| Branch::new(v.as_str()).is_ok() && !v.starts_with('-'))
                        .ok_or("--branch needs a branch name")?
                        .clone(),
                );
            }
            "--over-list" => {
                let plain = |v: &&String| !v.trim().is_empty() && !v.contains(char::is_control);
                a.over_list = Some(
                    it.next()
                        .filter(plain)
                        .ok_or("--over-list needs one line: who lets the tag go on, and why")?
                        .clone(),
                );
            }
            "--rukas-caps" => match it.next() {
                Some(v) if pwd.join(v).is_file() => a.rukas_caps = Some(caps_path(pwd, v)),
                _ => return Err("--rukas-caps needs a file".into()),
            },
            "-h" | "--help" => return Ok(Parsed::Help),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    // std4 §7: no option skips the proofs of a release candidate or a final.
    // The refusal lands here, where the options are read: nothing of the tag
    // task has run yet, no gate, no network, no write.
    if needs_proofs(a.pre) && !a.verify {
        return Err(skip_refused("--no-verify"));
    }
    // An rc and a final are cut from the default branch, the one the release
    // workflow holds them to; an alpha and a beta may come from the branch
    // where the next minor is made. A patch may stand on its minor's branch
    // from the day the first final of that minor is published.
    if a.branch.is_some() && needs_proofs(a.pre) && !is_patch(&a) {
        return Err("--branch is for an alpha, a beta or a patch: any other release candidate or final is tagged on the default branch".into());
    }
    Ok(Parsed::Run(a))
}

/// Whether the arguments ask for a patch, vX.Y.Z with Z above 0, or a
/// prerelease of one.
fn is_patch(a: &Args) -> bool {
    match &a.version {
        Some(v) => !v.ends_with(".0"),
        None => a.part == Part::Patch,
    }
}

/// `$(cd "$(dirname "$v")" && pwd)/$(basename "$v")`.
fn caps_path(pwd: &Path, v: &str) -> PathBuf {
    let p = Path::new(v);
    let dir = p.parent().filter(|d| !d.as_os_str().is_empty());
    let dir = logical(pwd, dir.unwrap_or(Path::new(".")));
    match p.file_name() {
        Some(name) => dir.join(name),
        None => dir,
    }
}

/// The commit of `branch`, from `git ls-remote <remote> refs/heads/<branch>`:
/// the line that names exactly that ref.
pub fn branch_head(text: &str, branch: &str) -> Option<String> {
    let want = format!("refs/heads/{branch}");
    text.lines().find_map(|line| {
        let mut f = line.split_whitespace();
        match (f.next(), f.next(), f.next()) {
            (Some(sha), Some(r), None) if r == want && !sha.is_empty() => Some(sha.to_string()),
            _ => None,
        }
    })
}

/// The commit of a tag, from `git show-ref --verify --dereference
/// refs/tags/<tag>`: a tag with an object of its own has it on a second line.
fn tag_commit(text: &str) -> Option<String> {
    let sha = text.lines().last()?.split_whitespace().next()?;
    Some(sha.to_string())
}

/// The default branch and its commit, from `git ls-remote --symref <remote>
/// HEAD`: the first line names the branch, the second its commit.
pub fn remote_head(text: &str) -> Option<(String, String)> {
    let mut branch = None;
    let mut head = None;
    for line in text.lines() {
        if branch.is_none() {
            if let Some(rest) = line.strip_prefix("ref: refs/heads/") {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                if rest[end..].trim_start() == "HEAD" {
                    branch = Some(rest[..end].to_string());
                }
            }
        }
        let mut f = line.split_whitespace();
        if let (Some(first), Some("HEAD")) = (f.next(), f.next()) {
            if first != "ref:" && head.is_none() {
                head = Some(first.to_string());
            }
        }
    }
    match (branch, head) {
        (Some(b), Some(h)) if !b.is_empty() => Some((b, h)),
        _ => None,
    }
}

/// The newest release among tags `git tag --sort=-v:refname` listed, newest
/// first: the first that is vX.Y.Z, no prerelease.
pub fn newest(tags: &str) -> Option<String> {
    tags.lines()
        .find(|t| version::is_release(t))
        .map(str::to_string)
}

/// The next prerelease of `base` at `stage`, N one past the highest of that
/// stage among `tags`, and that highest one, if any. A stage does not go
/// back: no alpha once a beta of `base` is out.
pub fn next_prerelease(
    tags: &str,
    base: &str,
    stage: Pre,
) -> Result<(String, Option<String>), String> {
    let mut highest: Option<(Pre, u64, &str)> = None;
    let mut same: Option<(u64, &str)> = None;
    for tag in tags.lines().filter(|t| version::is_prerelease(t)) {
        let Some((b, st, n)) = version::prerelease(tag) else {
            continue;
        };
        let Ok(n) = n.parse::<u64>() else {
            continue;
        };
        if b != base {
            continue;
        }
        if highest.is_none_or(|(hs, hn, _)| (st, n) > (hs, hn)) {
            highest = Some((st, n, tag));
        }
        if st == stage && same.is_none_or(|(sn, _)| n > sn) {
            same = Some((n, tag));
        }
    }
    if let Some((_, _, tag)) = highest.filter(|(hs, _, _)| *hs > stage) {
        let an = if stage == Pre::Alpha { "an" } else { "a" };
        return Err(format!(
            "{tag} is out; {an} {} of {base} cannot come after it",
            stage.name()
        ));
    }
    let n = same.map_or(1, |(n, _)| n + 1);
    Ok((
        format!("{base}-{}.{n}", stage.name()),
        same.map(|(_, t)| t.to_string()),
    ))
}

/// The tag after `latest` (none: v0.0.0), with `part` raised and the parts
/// below it reset.
pub fn next_version(latest: Option<&str>, part: Part) -> String {
    let parts: Vec<u64> = latest
        .and_then(|l| l.strip_prefix('v'))
        .map(|l| l.split('.').map(|p| p.parse().unwrap_or(0)).collect())
        .unwrap_or_default();
    let n = |i: usize| parts.get(i).copied().unwrap_or(0);
    let (major, minor, patch) = (n(0), n(1), n(2));
    match part {
        Part::Major => format!("v{}.0.0", major + 1),
        Part::Minor => format!("v{major}.{}.0", minor + 1),
        Part::Patch => format!("v{major}.{minor}.{}", patch + 1),
    }
}

/// The release to make: `exact` when it comes after `latest`, else the tag
/// after `latest` with `part` raised. A version may skip releases, never go
/// back or repeat one.
pub fn chosen_version(
    latest: Option<&str>,
    part: Part,
    exact: Option<&str>,
) -> Result<String, String> {
    let Some(v) = exact else {
        return Ok(next_version(latest, part));
    };
    let key = |t: &str| -> Vec<u64> {
        t.trim_start_matches('v')
            .split('.')
            .map(|p| p.parse().unwrap_or(0))
            .collect()
    };
    match latest {
        Some(l) if key(v) <= key(l) => Err(format!("{v} does not come after {l}")),
        _ => Ok(v.to_string()),
    }
}

/// The section of a changelog for one release, as scripts/release-notes.sh
/// prints it: the lines after "## <name>" (alone, or followed by a space and
/// anything) up to the next heading of a section ([`sections`]), blank lines at
/// either end taken off. None when the text has no such heading.
pub fn section(text: &str, name: &str) -> Option<String> {
    let mut found = false;
    let mut lines = Vec::new();
    let text = records(text);
    for (line, names) in text.iter().zip(sections(&text)) {
        if names {
            if found {
                break;
            }
            let rest = &line.as_bytes()[3..];
            found = rest.starts_with(name.as_bytes())
                && (rest.len() == name.len() || rest[name.len()] == b' ');
            continue;
        }
        if found {
            lines.push(*line);
        }
    }
    if !found {
        return None;
    }
    let first = lines.iter().position(|l| !l.is_empty());
    let last = lines.iter().rposition(|l| !l.is_empty());
    Some(match (first, last) {
        (Some(f), Some(l)) => lines[f..=l].join("\n"),
        _ => String::new(),
    })
}

/// A character of `[[:space:]]`.
fn space(c: char) -> bool {
    c == ' ' || ('\t'..='\r').contains(&c)
}

/// Whether the section has an "### Adopter action" heading with a line under
/// it, before the next heading.
pub fn adopter_action(section: &str) -> bool {
    lines_under(section, "### Adopter action")
}

/// Whether the section has a "### Changes" heading with a line under it,
/// before the next heading: a release whose section names no change has a
/// page that describes nothing, however its Adopter action reads.
pub fn changes(section: &str) -> bool {
    lines_under(section, "### Changes")
}

/// Whether the section has the heading, alone on its line, with a line that
/// is not blank under it before the next heading.
fn lines_under(section: &str, heading: &str) -> bool {
    let mut inside = false;
    for line in records(section) {
        if line
            .strip_prefix(heading)
            .is_some_and(|r| r.chars().all(space))
        {
            inside = true;
            continue;
        }
        if line.starts_with("##") {
            inside = false;
        }
        if inside && !line.trim_matches([' ', '\t']).is_empty() {
            return true;
        }
    }
    false
}

/// A polyfill the head carries, as `polyfills.sh list` names it: the feature,
/// the upstream issue and the upstream pull request, as owner/repo#N.
#[derive(Debug, PartialEq)]
pub struct Carried {
    pub feature: String,
    pub issue: String,
    pub pr: String,
}

/// The lines of `polyfills.sh list`, read as `read -r feature issue pr`.
pub fn carried(text: &str) -> Vec<Carried> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches([' ', '\t']);
        let (feature, rest) = word(line);
        if feature.is_empty() {
            continue;
        }
        let (issue, rest) = word(rest);
        out.push(Carried {
            feature: feature.into(),
            issue: issue.into(),
            pr: rest.trim_matches([' ', '\t']).into(),
        });
    }
    out
}

fn word(s: &str) -> (&str, &str) {
    let end = s.find([' ', '\t']).unwrap_or(s.len());
    (&s[..end], s[end..].trim_start_matches([' ', '\t']))
}

/// owner/repo#N as gh takes it: the repository before the last '#', the
/// number after the first.
pub fn split_ref(r: &str) -> (&str, &str) {
    let repo = r.rfind('#').map_or(r, |i| &r[..i]);
    let num = r.find('#').map_or(r, |i| &r[i + 1..]);
    (repo, num)
}

/// `owner/repo#N` as its project and number; None when the number is none.
fn split_number(r: &str) -> Option<(&str, NonZeroU64)> {
    let (repo, num) = split_ref(r);
    Some((repo, num.parse().ok().and_then(NonZeroU64::new)?))
}

/// What the kept polyfills' upstream work says: the lines said for a merged
/// pull request whose feature is not set, in order, and the lines of each
/// polyfill that stands in for no work upstream is doing. `issue_found`
/// says whether an issue is there; `pr_state` gives a pull request's state,
/// None when it cannot be found.
pub fn upstream(
    carried: &[Carried],
    expired: &[&str],
    rukas: &str,
    mut issue_found: impl FnMut(&str) -> bool,
    mut pr_state: impl FnMut(&str) -> Option<Upstream>,
) -> (Vec<String>, Vec<String>) {
    let mut merged = Vec::new();
    let mut untracked = Vec::new();
    for c in carried {
        if expired.contains(&c.feature.as_str()) {
            continue;
        }
        if c.issue.is_empty() || !issue_found(&c.issue) {
            let issue = if c.issue.is_empty() {
                "is not named"
            } else {
                &c.issue
            };
            untracked.push(format!(
                "    {}: its upstream issue {issue} cannot be found",
                c.feature
            ));
            continue;
        }
        let state = if c.pr.is_empty() {
            None
        } else {
            pr_state(&c.pr)
        };
        match state {
            Some(Upstream::Open) => {}
            Some(Upstream::Merged) => merged.push(format!(
                "tag-release: {} is merged, but {rukas} does not set features.{}: its polyfill stays until a release has it; check the feature's name",
                c.pr, c.feature
            )),
            Some(Upstream::Closed) => untracked.push(format!(
                "    {}: its upstream pull request {} was closed without a merge",
                c.feature, c.pr
            )),
            None => {
                let pr = if c.pr.is_empty() { "is not named" } else { &c.pr };
                untracked.push(format!(
                    "    {}: its upstream pull request {pr} cannot be found",
                    c.feature
                ));
            }
        }
    }
    (merged, untracked)
}

/// The body of the pull request that removes the expired polyfills.
pub fn polyfill_body(rukas: &str, carried: &[Carried], expired: &[&str], next: &str) -> String {
    let mut body = format!(
        "{rukas} sets these features in its --capabilities answer, so tehas no longer needs its own polyfills of them:\n\n"
    );
    for c in carried
        .iter()
        .filter(|c| expired.contains(&c.feature.as_str()))
    {
        body += &format!(
            "- features.{}, upstream {} and {}\n",
            c.feature, c.issue, c.pr
        );
    }
    body + &format!("\nOpened by scripts/tag-release.sh, which tags {next} once this is merged.")
}

/// The body of the pull request that moves the pinned tools, one line of
/// `moved` each.
pub fn pins_body(moved: &[&str], next: &str) -> String {
    let list = |kept: bool| {
        moved
            .iter()
            .filter(|m| m.starts_with("kept ") == kept)
            .map(|m| format!("- {m}"))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let kept = list(true);
    let kept = if kept.is_empty() {
        kept
    } else {
        format!("These Solid pins stay where they are. A newer release of their major needs a version of another Solid package that this move does not take:\n\n{kept}\n\n")
    };
    format!(
        "Each pinned tool at the newest release of the major version it has, with its checksum, digest or lockfile:\n\n{}\n\nA held tool has a new major version out; moving to it is a person's call. CHANGELOG.md names both.\n\n{kept}Opened by scripts/tag-release.sh, which tags {next} once this is merged.",
        list(false)
    )
}

/// `${s:0:7}`.
fn short(s: &str) -> &str {
    s.get(..7).unwrap_or(s)
}

/// What `$(...)` keeps of a command's stdout: the text, trailing newlines
/// taken off, and whether it ended 0. stderr is the task's.
fn capture(cmd: &mut Command) -> (String, bool) {
    match cmd
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .output()
    {
        Ok(o) => {
            let text = String::from_utf8_lossy(&o.stdout);
            (text.trim_end_matches('\n').to_string(), o.status.success())
        }
        Err(e) => {
            say!("tag-release: {}: {e}", cmd.get_program().to_string_lossy());
            (String::new(), false)
        }
    }
}

/// The stdout of a command that ended 0.
fn ok_out(cmd: &mut Command) -> Option<String> {
    let (out, ok) = capture(cmd);
    ok.then_some(out)
}

/// Whether a command ran and ended 0, its stdout on stderr when `quiet_out`
/// is false and nowhere when true.
fn runs(cmd: &mut Command, quiet_out: bool) -> bool {
    let out = if quiet_out {
        Stdio::null()
    } else {
        Stdio::from(std::io::stderr())
    };
    ends_0(cmd.stdout(out))
}

/// Whether the branches and the tags of the remote were fetched.
fn fetched(mut git: Command, remote: &str) -> bool {
    runs(
        git.args(["fetch", "--quiet", "--tags", "--force", remote]),
        false,
    )
}

/// Whether a command ran and ended 0, its stdout where it was set.
fn ends_0(cmd: &mut Command) -> bool {
    match cmd.status() {
        Ok(s) => s.success(),
        Err(e) => {
            say!("tag-release: {}: {e}", cmd.get_program().to_string_lossy());
            false
        }
    }
}

/// The head checked out for the polyfills and the gate, in a scratch
/// directory; the worktree is removed and the directory with it on drop.
struct Scratch {
    root: PathBuf,
    tree: PathBuf,
    dir: Stage,
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = Command::new("git")
            .current_dir(&self.root)
            .args(["worktree", "remove", "--force"])
            .arg(&self.tree)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// The task: `root` is the checkout the script lives in. Returns the exit
/// status; every line it says is on stderr, the tag on stdout.
pub fn run(
    a: &Args,
    root: &Path,
    code_host: &dyn CodeHost,
    programs: &Programs,
    pins_world: &dyn crate::pins::World,
) -> u8 {
    let git = || {
        let mut c = Command::new("git");
        c.current_dir(root);
        if let Some(path) = &programs.path {
            c.env("PATH", path);
        }
        as_made(c)
    };
    let remote = a.remote.as_str();
    if !fetched(git(), remote) {
        say!("tag-release: git fetch --tags --force from {remote} failed");
        return 1;
    }
    let default_head = || {
        let Some(listing) = ok_out(git().args(["ls-remote", "--symref", remote, "HEAD"])) else {
            say!("tag-release: cannot read HEAD of {remote}");
            return None;
        };
        let pair = remote_head(&listing);
        if pair.is_none() {
            say!("tag-release: {remote} did not name its default branch");
        }
        pair
    };
    let (branch, head) = if let Some(named) = &a.branch {
        let want = format!("refs/heads/{named}");
        let Some(listing) = ok_out(git().args(["ls-remote", remote, &want])) else {
            say!("tag-release: cannot read {named} of {remote}");
            return 1;
        };
        let Some(head) = branch_head(&listing, named) else {
            say!("tag-release: {remote} has no branch {named}");
            return 1;
        };
        (named.clone(), head)
    } else {
        let Some(pair) = default_head() else {
            return 1;
        };
        pair
    };

    let (tags, _) = capture(git().args(["tag", "--list", "v*", "--sort=-v:refname"]));
    // A patch on a branch, its prereleases too, is one of that branch's minor:
    // it is numbered after the newest final of it, whatever later minor is out.
    let patch_on = a.branch.as_deref().filter(|_| is_patch(a));
    let latest = match patch_on {
        Some(named) => {
            let own = |t: &&str| version::is_release(t) && prerelease_branch(t) == named;
            let Some(last) = tags.lines().find(own) else {
                say!("tag-release: no final of a minor made on {named} is out: its first one is tagged on the default branch, and an alpha or a beta of that one is asked for with --version; nothing was tagged");
                return 1;
            };
            Some(last.to_string())
        }
        None => newest(&tags),
    };
    if let Some(latest) = &latest {
        let rev = format!("{latest}^{{commit}}");
        let Some(latest_commit) = ok_out(git().args(["rev-parse", "--verify", "--quiet", &rev]))
        else {
            say!("tag-release: {latest} names no commit");
            return 1;
        };
        // A prerelease of the next version may sit on the newest release.
        if latest_commit == head && a.pre.is_none() {
            say!(
                "tag-release: {branch} at {} is already {latest}",
                short(&head)
            );
            tehas_core::outln!("{latest}");
            return 0;
        }
        // The head holds the newest final. For a patch on a branch it is the
        // last published one, as the release workflow asks it: a tag whose
        // release was stopped has a number and holds nothing up.
        let (last, last_commit) = if patch_on.is_some() {
            let project = match project_of(git(), remote, code_host) {
                Ok(project) => project,
                Err(code) => return code,
            };
            let finals = match code_host.finals(&project) {
                Ok(finals) => finals,
                Err(why) => {
                    say!(
                        "tag-release: cannot list the published releases: {why}; nothing was tagged"
                    );
                    return 1;
                }
            };
            let own = |t: &String| version::is_release(t) && prerelease_branch(t) == branch;
            let after = |a: &str, b: &str| chosen_version(Some(a), Part::Patch, Some(b)).is_ok();
            let last = finals.into_iter().filter(own);
            let Some(last) = last.reduce(|a, b| if after(&a, &b) { b } else { a }) else {
                say!("tag-release: no final of the minor made on {branch} is published, and its newest tag is {latest}: publish the release of one first, the release workflow takes no patch before it; nothing was tagged");
                return 1;
            };
            // show-ref takes the full name alone: the tag has to be there by that
            // very name. The commit is on the last line.
            let named = format!("refs/tags/{last}");
            let at = ok_out(git().args(["show-ref", "--verify", "--dereference", &named]));
            let Some(commit) = at.as_deref().and_then(tag_commit) else {
                say!("tag-release: {last} is published and there is no tag of it: the release workflow takes no patch that does not hold it; nothing was tagged");
                return 1;
            };
            (last, commit)
        } else {
            (latest.clone(), latest_commit)
        };
        if !runs(
            git().args(["merge-base", "--is-ancestor", &last_commit, &head]),
            false,
        ) {
            if patch_on.is_some() {
                let main = default_head().map_or("the default branch".into(), |(main, _)| main);
                say!("tag-release: {last} is not on {branch}: merge the tag {last} into {branch} first, not {main}: a branch that holds a tag of a later minor gets no tag of its own any more; nothing was tagged");
            } else if a.branch.is_some() {
                let first = format!("{}.0", minor_made_on(&branch));
                if later_minor(latest, &first).is_some() {
                    say!("tag-release: {latest} is out, a later minor than the one made on {branch}: only a patch is tagged there now, with --patch --branch {branch}, its alphas and betas too; nothing was tagged");
                } else {
                    say!("tag-release: {latest} is not on {branch}: merge the tag {latest} into {branch} first; nothing was tagged");
                }
            } else {
                // A hand-made tag carries no pi-rukas line, which the release
                // refuses: the way through is the merge, not a hand tag. The
                // branch of its minor may not hold it either.
                say!("tag-release: {latest} is not on {branch}: merge the tag {latest} into {branch} first; nothing was tagged");
            }
            return 1;
        }
    }
    let mut next = match chosen_version(latest.as_deref(), a.part, a.version.as_deref()) {
        Ok(v) => v,
        Err(m) => {
            say!("tag-release: {m}; nothing was tagged");
            return 1;
        }
    };
    // A tag on any other branch would be pushed and then refused by the
    // release workflow.
    if let Some(named) = &a.branch {
        let line = prerelease_branch(&next);
        if named != line {
            say!("tag-release: an alpha, a beta or a patch of {next} is tagged on {line}, the branch the release workflow takes it from, not on {named}; nothing was tagged");
            return 1;
        }
    }
    let held = |rev: &str| ok_out(git().args(["tag", "--merged", rev]));
    let Some(own) = held(&head) else {
        say!(
            "tag-release: cannot read the tags that {} holds; nothing was tagged",
            short(&head)
        );
        return 1;
    };
    if let Some(over) = later_minor(&own, &next) {
        let line = prerelease_branch(&next);
        let way = if a.branch.is_some() {
            format!("a later minor was merged into {branch}, and no tag of {next} stands on it any more. Make {branch} again from the last tag before that merge, and bring over the commits that are its own")
        } else if next.ends_with(".0") {
            format!("a later minor was merged into {branch} before the final of this one")
        } else {
            format!("a patch of the older one is tagged on {line}, with --patch --branch {line}")
        };
        say!("tag-release: {branch} at {} holds {over}, of a later minor than {next}: {way}; nothing was tagged", short(&head));
        return 1;
    }
    // A branch that was squashed into this one left its tags behind: the file
    // of its frozen names still says that its work is here.
    let names = ok_out(git().args(["ls-tree", "--name-only", &head, "api/"]));
    let Some(names) = names else {
        say!(
            "tag-release: cannot read the files of api/ at {}; nothing was tagged",
            short(&head)
        );
        return 1;
    };
    if let Some(file) = later_surface(&names, &next) {
        let line = prerelease_branch(&next);
        let way = if a.branch.is_some() {
            format!("Make {branch} again from its last tag before that work came in, and bring over the commits that are its own")
        } else if next.ends_with(".0") {
            format!("it came into {branch} before the final of this one")
        } else {
            format!("a patch of the older one is tagged on {line}, with --patch --branch {line}")
        };
        say!("tag-release: {branch} at {} has {file}, the work of a later minor than {next}: {way}; nothing was tagged", short(&head));
        return 1;
    }
    if let Some(open) = open_minor(&tags, latest.as_deref(), &next) {
        let first = open.split_once('-').map_or(open, |(base, _)| base);
        if a.branch.is_some() {
            // The head of a branch may be a commit that the default branch holds.
            let Some((main, at)) = default_head() else {
                return 1;
            };
            let on_main = git()
                .args(["merge-base", "--is-ancestor", &head, &at])
                .stderr(Stdio::null())
                .status();
            match on_main.ok().and_then(|s| s.code()) {
                Some(1) => {}
                Some(0) => {
                    say!("tag-release: {open} is out and its final {first} is not, and {main} holds the head of {branch}: with a tag of {next} there, {first} could not be tagged on {main} any more. An alpha or a beta of {next} is tagged on a commit of {branch} that {main} does not hold; nothing was tagged");
                    return 1;
                }
                _ => {
                    say!("tag-release: cannot tell whether {main} holds the head of {branch}; nothing was tagged");
                    return 1;
                }
            }
        } else {
            let line = prerelease_branch(&next);
            say!("tag-release: {open} is out and its final {first} is not: with a tag of {next} on {branch}, {first} could not be tagged there any more. Until {first} is tagged, an alpha or a beta of {next} is tagged on {line}, with --branch {line}. A minor that is given up keeps its number: the next release of {branch} takes it, with --version {first}; nothing was tagged");
            return 1;
        }
    }
    if let Some(stage) = a.pre {
        let (pre, same) = match next_prerelease(&tags, &next, stage) {
            Ok(found) => found,
            Err(m) => {
                say!("tag-release: {m}; nothing was tagged");
                return 1;
            }
        };
        if let Some(same) = same {
            let rev = format!("{same}^{{commit}}");
            if ok_out(git().args(["rev-parse", "--verify", "--quiet", &rev])).as_deref()
                == Some(head.as_str())
            {
                say!(
                    "tag-release: {branch} at {} is already {same}",
                    short(&head)
                );
                tehas_core::outln!("{same}");
                return 0;
            }
        }
        next = pre;
    }

    // An adopter reads what to do after an update from the release's section
    // of CHANGELOG.md, read from the commit that is tagged.
    let show = git()
        .args(["show", &format!("{head}:CHANGELOG.md")])
        .stdin(Stdio::inherit())
        .stderr(Stdio::null())
        .output();
    let changelog = match show {
        Ok(o) if o.status.success() => o.stdout,
        _ => {
            say!(
                "tag-release: {} has no CHANGELOG.md; nothing was tagged",
                short(&head)
            );
            return 1;
        }
    };
    let changelog = match String::from_utf8(changelog) {
        Ok(text) => text,
        Err(e) => {
            // The place of the first bad byte, both counted from 1.
            let good = &e.as_bytes()[..e.utf8_error().valid_up_to()];
            let line = good.split(|b| *b == b'\n').count();
            let byte = good.iter().rev().take_while(|b| **b != b'\n').count() + 1;
            say!("tag-release: CHANGELOG.md is not UTF-8 at line {line}, byte {byte}; nothing was tagged");
            return 1;
        }
    };
    // The head's changelog fragments count as lines of the section they will
    // be collected into.
    let Some(fragments) = head_fragments(root, &head) else {
        say!(
            "tag-release: cannot read the changelog fragments of {}; nothing was tagged",
            short(&head)
        );
        return 1;
    };
    let found = [next.as_str(), "Unreleased"]
        .into_iter()
        .find(|name| section(&changelog, name).is_some());
    let collected = match found {
        Some(name) if !fragments.is_empty() => match collect(&changelog, name, &fragments) {
            Ok(c) => Some((name, c)),
            Err(Refusal::Fragment(m)) => {
                say!("tag-release: {m}; nothing was tagged");
                return 1;
            }
            Err(Refusal::NoSection) => None,
        },
        Some(name) => Some((name, changelog.clone())),
        None => None,
    };
    let (name, text) = match collected.and_then(|(n, c)| section(&c, n).map(|t| (n, t))) {
        Some((name, text)) if !text.is_empty() => (name, text),
        _ => {
            say!("tag-release: CHANGELOG.md has no section for {next} or Unreleased; nothing was tagged");
            return 1;
        }
    };
    if let Some(line) = misnamed(&text) {
        let why = misnamed_why(line);
        say!("tag-release: the {name} section of CHANGELOG.md has {why}; nothing was tagged");
        return 1;
    }
    if !adopter_action(&text) {
        say!("tag-release: the {name} section of CHANGELOG.md needs an \"### Adopter action\" heading with a line under it (\"None.\" will do); nothing was tagged");
        return 1;
    }
    if !changes(&text) {
        say!("tag-release: the {name} section of CHANGELOG.md lists no changes: it needs a \"### Changes\" heading with a line under it; nothing was tagged");
        return 1;
    }
    // The page that will be published, made by the code of the release-notes
    // task, is weighed as the release workflow weighs it, before the tag and in
    // the dry run as well. A release's is its own section: Unreleased is named
    // for it in the changelog pull request. A prerelease's without a section is
    // what is new since the tag before it, which needs that tag's Unreleased.
    let full = if a.pre.is_some() && name == "Unreleased" {
        match tag_before(root, &head, &next) {
            Ok(before) => new_since(&text, before.as_ref()),
            Err(m) => {
                say!(
                    "tag-release: the release notes of {next} cannot be made: {m}; nothing was tagged"
                );
                return 1;
            }
        }
    } else {
        text.clone()
    };
    let page = page(full, &next);
    match weighed(&page) {
        Ok(None) => {}
        Ok(Some(told)) => say!("tag-release: the page of {next} {told}"),
        Err(why) => {
            say!("tag-release: the page of {next} {why}; nothing was tagged");
            return 1;
        }
    }
    // The release carries its plugin lists inside its tarball, and a chain
    // run of another repository reads the adapter's default entries and the
    // blessed list from a release alone, so a head that cannot carry both is
    // not tagged; a dry run checks them the same way.
    let defaults = head_file(root, &head, "api/plugins-default");
    let blessed = match head_file(root, &head, "api/plugins-blessed") {
        Some(b) => {
            match String::from_utf8(b) {
                Ok(t) => Some(t),
                Err(_) => {
                    say!("tag-release: api/plugins-blessed at the head is not UTF-8; nothing was tagged");
                    return 1;
                }
            }
        }
        None => None,
    };
    if let Err(m) = plugin_lists(defaults.as_deref(), blessed.as_deref()) {
        say!("tag-release: {m}; nothing was tagged");
        return 1;
    }
    // An industry reads from the package which industry it needs, so a head
    // that does not say it, or says it wrongly for this tag, is not tagged.
    // Nor is a patch that changes what an industry of its minor relies on.
    let industrys = crate::requires::held_at(root, &next, &head)
        .and_then(|_| crate::relied::held_at(root, &next, &head));
    match industrys {
        Ok(told) => {
            for line in told {
                say!("tag-release: {line}");
            }
        }
        Err(m) => {
            say!("tag-release: {m}; nothing was tagged");
            return 1;
        }
    }
    // A release candidate and a final never stand on the plugin's alpha:
    // its alphas move the plugin's interface freely and only its beta
    // freezes it, and a core release is held to the plugin release it
    // ships. Asked of every rc-or-final head before anything is written;
    // an alpha and a beta of the core may stand on the plugin's alpha, so
    // the gate is the proofs' own question. A final stands on a final of the
    // plugin alone.
    if needs_proofs(a.pre) {
        if let Err(m) = plugin_release_is_frozen(root, &head, a.pre.is_none()) {
            say!("tag-release: {m}; nothing was tagged");
            return 1;
        }
    }
    // The plan's release measures gate the tag itself, read from the head's
    // tree alone: a beta asks the fixture proof and the complete live
    // ledger, the kinds the proofs bind ask the rest, among it the head's
    // own counter run on the head, and an alpha asks nothing. A dry run
    // refuses the same head.
    let date = tehas_core::time::iso(tehas_core::time::now())[..10].to_string();
    let whys = riphub::measure_whys(
        |path| head_file(root, &head, path),
        |script| head_count(root, &head, programs, script),
        &date,
        a.pre,
    );
    if !whys.is_empty() {
        say!("tag-release: the head does not hold the release measures of the plan; nothing was tagged:");
        for w in whys {
            say!("    {w}");
        }
        return 1;
    }
    // The page joins the list of releases that every installed host reads.
    let over_list = match listed_free(&git, remote, code_host, latest.is_some(), &next, &page) {
        Ok(free) => {
            let least = pages::LIST_FREE;
            let told = format!(
                "with the page of {next} the public list of releases leaves {free} bytes free, and {least} are to stay free"
            );
            match &a.over_list {
                _ if free >= least as i64 => {
                    say!("tag-release: {told}");
                    None
                }
                Some(who) => {
                    say!("tag-release: {told}: this tag goes on over it, by --over-list: {who}");
                    Some(format!(
                        "over the list of releases, {free} bytes free: {who}"
                    ))
                }
                None => {
                    say!("tag-release: {told}: shorten the pages of old releases, or ask the release's manager for an exception, which --over-list names; nothing was tagged");
                    return 1;
                }
            }
        }
        Err(code) => return code,
    };
    let rename = a.pre.is_none() && name == "Unreleased";

    let range = match &latest {
        Some(l) => format!("{l}..{head}"),
        None => head.clone(),
    };
    let (count, _) = capture(git().args(["rev-list", "--count", &range]));
    let since = latest.as_deref().unwrap_or("the start");
    if a.branch.is_none() {
        for last in lacked(&tags, &own, &next) {
            say!("tag-release: {last} is not on {branch}, so {next} may lack what it cures: merge the tag {last} into {branch} first, unless its cures are there in another way");
        }
    }
    if a.dry {
        if !fragments.is_empty() {
            say!(
                "tag-release: would collect {} changelog fragments into the {name} section of CHANGELOG.md:",
                fragments.len()
            );
            for line in text.split('\n') {
                say!("    {line}");
            }
        }
        if rename {
            say!("tag-release: would name the Unreleased section of CHANGELOG.md {next} ({date}) in a pull request, with a new empty Unreleased above it");
        }
        // The polyfills and the pinned tools can still stop a real run; a
        // dry run asks neither the script nor the pins module, so it says
        // that plainly.
        if head_exec(root, &head, "scripts/polyfills.sh") {
            say!("tag-release: the dry run does not check the polyfills: a real run may stop there; nothing was tagged");
        }
        if a.pins && crate::pins::carries(|p| head_file(root, &head, p).is_some()) {
            say!("tag-release: the dry run does not check the pinned tools: a real run may stop there; nothing was tagged");
        }
        say!(
            "tag-release: would tag {branch} at {} as {next} ({count} commits since {since})",
            short(&head)
        );
        tehas_core::outln!("{next}");
        return 0;
    }

    let Ok(dir) = Stage::new("tag-release") else {
        say!("tag-release: cannot make a scratch directory");
        return 1;
    };
    let scratch = Scratch {
        root: root.to_path_buf(),
        tree: dir.0.join("tree"),
        dir,
    };
    let tree = scratch.tree.as_path();
    if !runs(
        git()
            .args(["worktree", "add", "--quiet", "--detach"])
            .arg(tree)
            .arg(&head),
        false,
    ) {
        say!("tag-release: cannot check out {}", short(&head));
        return 1;
    }
    let ctx = Ctx {
        root,
        tree,
        remote,
        branch: &branch,
        verify: a.verify,
        code_host,
        programs,
        pins_world,
    };

    if let Some(code) = polyfills(&ctx, a, &scratch.dir.0, &head, &next) {
        return code;
    }
    if !fragments.is_empty() || rename {
        let named = rename.then_some(date.as_str());
        return fragments_pr(&ctx, name, &next, &head, !fragments.is_empty(), named);
    }
    if a.pins {
        if let Some(code) = pins(&ctx, &next) {
            return code;
        }
    }

    if !a.verify {
        say!("tag-release: --no-verify {GATE_WHY}; nothing was tagged");
        return 1;
    }

    // The pi-rukas a release pins is the one the gate built against: named
    // before the gate starts, asked again after it, and written in the tag,
    // where the release workflow reads it.
    let rukas_before = ctx.rukas_pin();
    if let Some(Some((_, what))) = &rukas_before {
        if let Some(why) = ctx.rukas_unpublished(what) {
            say!("tag-release: {why}; nothing was tagged");
            return 1;
        }
    }

    if !ctx.release_gate(&head, a.gate_wait, needs_proofs(a.pre)) {
        return 1;
    }

    let message = if a.message.is_empty() {
        capture(git().args(["log", "-1", "--format=%s", &head])).0
    } else {
        a.message.clone()
    };
    let pin = match settle(rukas_before, ctx.rukas_pin()) {
        Ok(pin) => pin,
        Err(m) => {
            say!("tag-release: {m}; nothing was tagged");
            return 1;
        }
    };
    let mut note = format!("Release {next} - {message}");
    if let Some(over) = over_list {
        note += &format!("\n\n{over}");
    }
    if let Some((commit, what)) = &pin {
        note += &format!("\n\npi-rukas {commit} {what}");
    }
    if !runs(git().args(["tag", "-a", &next, "-m", &note, &head]), false) {
        say!("tag-release: cannot create {next}");
        return 1;
    }
    if !runs(
        git().args(["push", "--quiet", remote, &format!("refs/tags/{next}")]),
        false,
    ) {
        runs(git().args(["tag", "-d", &next]), true);
        say!("tag-release: pushing {next} to {remote} failed; the local tag is removed");
        return 1;
    }
    say!(
        "tag-release: tagged {branch} at {} as {next} ({count} commits since {since})",
        short(&head)
    );
    // A patch from its branch: the default branch needs its cures too.
    if patch_on.is_some() && a.pre.is_none() {
        let main = default_head();
        let on_main = |at: &str| {
            git()
                .args(["merge-base", "--is-ancestor", &head, at])
                .status()
        };
        if !main
            .as_ref()
            .is_some_and(|(_, at)| on_main(at).is_ok_and(|s| s.success()))
        {
            let main = main.map_or("the default branch".into(), |(main, _)| main);
            say!("tag-release: {main} does not hold {next}: merge the tag {next} into {main} once it is published, or the next release from {main} lacks what it cures");
        }
    }
    tehas_core::outln!("{next}");
    0
}

/// Whether the release gate must run the Kani proofs and the property tests
/// at their larger number: for every release but an alpha or a beta.
fn needs_proofs(pre: Option<Pre>) -> bool {
    !matches!(pre, Some(Pre::Alpha | Pre::Beta))
}

/// The bytes that the list of releases leaves free with the page of `next` on it,
/// or the status to end with: a list that cannot be read is no yes, nor is an
/// empty one once a final is tagged.
fn listed_free(
    git: &dyn Fn() -> Command,
    remote: &str,
    code_host: &dyn CodeHost,
    released: bool,
    next: &str,
    page: &str,
) -> Result<i64, u8> {
    let project = project_of(git(), remote, code_host)?;
    let list = code_host.listed(&project).and_then(|list| {
        let none = released && list.is_empty();
        (!none).then_some(list).ok_or("it is empty".into())
    });
    list.and_then(|list| pages::free(list, &project, next, page))
        .map_err(|why| {
            say!(
                "tag-release: cannot weigh the public list of releases: {why}; nothing was tagged"
            );
            1
        })
}

/// The checkout's own project, as its remote names it: the line alone when it
/// names the project plainly, the code host's view otherwise. A remote that
/// names no project of the code host stops the task, 78.
fn project_of(mut git: Command, remote: &str, code_host: &dyn CodeHost) -> Result<String, u8> {
    let url = ok_out(git.args(["remote", "get-url", remote])).unwrap_or_default();
    if let Some(project) = project_from_url(&url) {
        return Ok(project);
    }
    code_host.project_of(&url).ok_or_else(|| {
        say!("tag-release: the remote {remote} names no project of the code host; nothing was tagged");
        78
    })
}

struct Ctx<'a> {
    root: &'a Path,
    tree: &'a Path,
    remote: &'a str,
    branch: &'a str,
    verify: bool,
    code_host: &'a dyn CodeHost,
    programs: &'a Programs,
    /// The world the pins move reads through, handed in by the caller: the
    /// plain anonymous curl reads for a shipped run, a rig's answers for a
    /// law that runs the move in process.
    pins_world: &'a dyn crate::pins::World,
}

impl Ctx<'_> {
    /// A command of the checkout, run there.
    fn cmd(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut c = Command::new(program);
        c.current_dir(self.root);
        if let Some(path) = &self.programs.path {
            c.env("PATH", path);
        }
        c
    }

    /// A script of the head, run from the checkout.
    fn script(&self, name: &str) -> Command {
        self.cmd(self.tree.join("scripts").join(name))
    }

    /// The head's gate, run in the head, its output on stderr.
    fn gate(&self) -> bool {
        runs(self.script("verify.sh").current_dir(self.tree), false)
    }

    /// A green run of the release gate on `commit`, found, or started and
    /// waited for up to `minutes`. A failure is said.
    fn release_gate(&self, commit: &str, minutes: u64, proofs: bool) -> bool {
        if std::env::var_os("TEHAS_GATE_RUN").is_some_and(|id| !id.is_empty()) {
            say!("tag-release: TEHAS_GATE_RUN {GATE_WHY}; nothing was tagged");
            return false;
        }
        let gh = || {
            let mut c = self.cmd("gh");
            c.current_dir(self.tree);
            c
        };
        let list = || {
            let out = ok_out(gh().args([
                "run",
                "list",
                "--workflow",
                lane::WORKFLOW,
                "--event",
                "workflow_dispatch",
                "--limit",
                "100",
                "--json",
                lane::FIELDS,
            ]))?;
            lane::parse(&out)
        };
        let start = || {
            runs(
                gh().args(["workflow", "run", lane::WORKFLOW, "--ref", self.branch])
                    .args(["-f", &format!("commit={commit}")])
                    .args(["-f", &format!("proofs={proofs}")]),
                false,
            )
        };
        // A run ran the workflow file of its own commit. That commit may be
        // newer than the last fetch, so one that is not here is fetched.
        let path = format!(".github/workflows/{}", lane::WORKFLOW);
        let Some(own) = head_blob(self.root, commit, &path) else {
            say!(
                "tag-release: {} has no {path}; nothing was tagged",
                short(commit)
            );
            return false;
        };
        let same = |head: &str| {
            if head.len() != 40 || !head.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let blob = || head_blob(self.root, head, &path);
            let theirs = blob().or_else(|| {
                fetched(git_quiet(self.root), self.remote);
                blob()
            })?;
            Some(theirs == own)
        };
        // TEHAS_GATE_POLL: the seconds between looks, 30 by default.
        let poll = std::env::var("TEHAS_GATE_POLL")
            .ok()
            .and_then(|p| p.parse().ok())
            .unwrap_or(30);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(minutes * 60);
        let wait = || {
            let now = std::time::Instant::now();
            if now >= end {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_secs(poll).min(end - now));
            true
        };
        let c = short(commit);
        let say = |m: &str| say!("tag-release: {m}");
        let hint = "tag-release: no release of any kind is tagged without that run, and only a speedlane runner makes it";
        if !proofs {
            say("an alpha or a beta: the release gate runs without the Kani proofs and the property tests at their larger number");
        }
        // A run counts when it was started from the branch tagged, as the
        // run started here is, and ran the commit's own workflow file.
        let judge = |runs: &[lane::Run], after: u64| {
            lane::judge(runs, commit, after, proofs, self.branch, same)
        };
        match lane::gate(judge, list, start, wait, say) {
            lane::Outcome::Green(url) => {
                say!("tag-release: the release gate passed on {c}, {url}; no local gate");
                true
            }
            lane::Outcome::Red(url) => {
                say!("tag-release: the release gate failed on {c}, {url}; nothing was tagged");
                false
            }
            lane::Outcome::Other(url) => {
                say!("tag-release: {} has another {} by now than {c}, and the run started on it does not count: {url}. Run this again to tag the branch as it is now; nothing was tagged", self.branch, lane::WORKFLOW);
                false
            }
            lane::Outcome::Unread(url) => {
                say!("tag-release: not known whether {url} counts: the {} it ran cannot be read. Run this again; nothing was tagged", lane::WORKFLOW);
                false
            }
            lane::Outcome::TimedOut(url) => {
                let run = url.map(|u| format!(" ({u})")).unwrap_or_default();
                say!("tag-release: no green release gate on {c} within {minutes} minutes{run}; nothing was tagged");
                say!("tag-release: is a speedlane runner online? --gate-wait gives a longer bound");
                say!("{hint}");
                false
            }
            lane::Outcome::NoList => {
                say!(
                    "tag-release: cannot list the runs of {}; nothing was tagged",
                    lane::WORKFLOW
                );
                say!("{hint}");
                false
            }
            lane::Outcome::NoStart => {
                say!(
                    "tag-release: cannot start {} on {c}; nothing was tagged",
                    lane::WORKFLOW
                );
                say!("{hint}");
                false
            }
        }
    }

    fn project(&self) -> Result<String, u8> {
        project_of(self.cmd("git"), self.remote, self.code_host)
    }

    /// The link of an open pull request from a branch whose name starts with
    /// `prefix`, empty when there is none. A list that cannot be read is
    /// said, 1.
    fn open_pr(&self, prefix: &str) -> Result<String, u8> {
        let project = self.project()?;
        match self.code_host.open_pulls(&project) {
            Ok(open) => Ok(open
                .into_iter()
                .find(|(head, _)| head.as_str().starts_with(prefix))
                .map(|(_, link)| link.as_str().to_string())
                .unwrap_or_default()),
            Err(why) => {
                say!("tag-release: cannot list the open pull requests: {why}");
                Err(1)
            }
        }
    }

    /// Commit the tree's changes as `title` with `body`, push them as the
    /// branch `name` and open a pull request: its link. A failure is said.
    fn propose(&self, name: &str, title: &str, body: &str) -> Result<String, u8> {
        let project = self.project()?;
        let git = || {
            let mut c = Command::new("git");
            c.arg("-C").arg(self.tree).current_dir(self.root);
            c
        };
        if !runs(git().args(["add", "-A"]), false)
            || !runs(
                git().args(["commit", "--quiet", "-m", title, "-m", body]),
                false,
            )
            || !runs(
                git().args([
                    "push",
                    "--quiet",
                    self.remote,
                    &format!("HEAD:refs/heads/{name}"),
                ]),
                false,
            )
        {
            say!("tag-release: cannot commit or push {name}; nothing was tagged");
            return Err(1);
        }
        let opened = match (Branch::new(name), Branch::new(self.branch)) {
            (Ok(head), Ok(base)) => self
                .code_host
                .open_pull(
                    &project,
                    &NewChange {
                        head,
                        base,
                        title: title.to_string(),
                        body: Body::Text(body.to_string()),
                        draft: false,
                        closes: Vec::new(),
                    },
                )
                .map(|link| link.as_str().to_string()),
            _ => Err("a branch name the code host cannot take".to_string()),
        };
        opened.map_err(|why| {
            say!("tag-release: {name} is pushed, but no pull request could be opened for it ({why}); nothing was tagged");
            1
        })
    }

    /// The console's `rukas`: TEHAS_CONSOLE, or the head's own built with cargo.
    fn rukas(&self, args: &[&str]) -> Option<String> {
        let mut c = match self.programs.console.as_ref().filter(|c| !c.is_empty()) {
            Some(console) => self.cmd(console),
            None => {
                let mut c = self.cmd("cargo");
                c.args(["run", "--quiet", "--locked", "--manifest-path"])
                    .arg(self.tree.join("console/Cargo.toml"))
                    .args(["-p", "console", "--"]);
                c
            }
        };
        ok_out(c.arg("rukas").args(args))
    }

    /// The commit of the pi-rukas host/versions.env follows, and what it is:
    /// None when the file names no follow, Some(None) when there is no answer.
    fn rukas_pin(&self) -> Option<Option<(String, String)>> {
        let env = std::fs::read_to_string(self.tree.join("host/versions.env")).ok()?;
        let follow = tehas_core::env_file::value(&env, "PI_RUKAS_FOLLOW")?;
        let repo = tehas_core::env_file::value(&env, "PI_RUKAS_REPO").unwrap_or_default();
        let target = self.rukas(&["target", &follow, &repo]);
        Some(target.and_then(|t| {
            let line = t.lines().next()?.to_string();
            let (commit, what) = line.split_once(' ')?;
            tehas_core::grammar::commit_id(commit).then(|| (commit.to_string(), what.to_string()))
        }))
    }

    /// Why the release workflow would not take the release of pi-rukas that
    /// `what` names: the console goes by the tags, and a tag comes before its
    /// release. None when it is published, or when `what` names no release,
    /// which is refused beside it.
    fn rukas_unpublished(&self, what: &str) -> Option<String> {
        let tag = what.strip_prefix("release ")?;
        let env = std::fs::read_to_string(self.tree.join("host/versions.env")).ok()?;
        let repo = tehas_core::env_file::value(&env, "PI_RUKAS_REPO").unwrap_or_default();
        let project = project_from_url(&repo).or_else(|| self.code_host.project_of(&repo));
        let finals = project
            .ok_or("PI_RUKAS_REPO names no project of the code host".to_string())
            .and_then(|p| self.code_host.finals(&p));
        match finals {
            Ok(finals) if finals.iter().any(|t| t == tag) => None,
            Ok(_) => Some(format!("pi-rukas {tag} is tagged and its release is not published, and the release workflow takes a published one only: publish the release of pi-rukas {tag}, or wait until it is there, and run this again")),
            Err(why) => Some(format!("cannot list the published releases of pi-rukas: {why}")),
        }
    }

    /// The image of the pi-rukas host/versions.env follows, and what that
    /// commit is, as the console names them.
    fn followed(&self) -> Option<(String, String)> {
        let env = std::fs::read_to_string(self.tree.join("host/versions.env")).ok()?;
        let follow = tehas_core::env_file::value(&env, "PI_RUKAS_FOLLOW").unwrap_or_default();
        let repo = tehas_core::env_file::value(&env, "PI_RUKAS_REPO").unwrap_or_default();
        let target = self.rukas(&["target", &follow, &repo])?;
        let commit = target.split(' ').next().unwrap_or_default();
        let what = target.split_once(' ').map_or(target.as_str(), |(_, w)| w);
        let image = self.rukas(&["image", &repo, commit])?;
        let what = what.lines().next().unwrap_or_default().to_string();
        Some((image.lines().next().unwrap_or_default().to_string(), what))
    }
}

/// The pi-rukas a tag pins, from what PI_RUKAS_FOLLOW named before the gate
/// and after it: the same release both times, or nothing when versions.env
/// names no follow. Err says why there is no tag.
fn settle(
    before: Option<Option<(String, String)>>,
    after: Option<Option<(String, String)>>,
) -> Result<Option<(String, String)>, String> {
    match (before, after) {
        (None, None) => Ok(None),
        (Some(Some(b)), Some(Some(a))) if b.0 == a.0 && a.1.starts_with("release ") => Ok(Some(a)),
        (Some(Some(b)), Some(Some(a))) if b.0 == a.0 => Err(format!(
            "host/versions.env follows pi-rukas at {} ({}), and the release workflow takes only a release of pi-rukas",
            short(&a.0),
            a.1
        )),
        (Some(Some(b)), Some(Some(a))) => Err(format!(
            "pi-rukas moved from {} to {} ({}) while the gate ran; run again to gate it",
            short(&b.0),
            short(&a.0),
            a.1
        )),
        _ => Err("cannot ask which pi-rukas commit host/versions.env follows".to_string()),
    }
}

/// The two plugin lists a release ships, read at the head: `api/plugins-default`,
/// the release's default vetted entries, and `api/plugins-blessed`, its blessed
/// list. Both must be there, and each must parse as the vetted module reads it.
/// An absent file or a refusal says which one.
pub fn plugin_lists(defaults: Option<&[u8]>, blessed: Option<&str>) -> Result<(), String> {
    let defaults = defaults.ok_or("the head has no api/plugins-default")?;
    tehas_core::plugin::vetted::parse_defaults(defaults)
        .map_err(|e| format!("api/plugins-default: {e}"))?;
    let blessed = blessed.ok_or("the head has no api/plugins-blessed")?;
    tehas_core::plugin::vetted::Blessing::from_list(blessed)
        .map_err(|e| format!("api/plugins-blessed: {e}"))?;
    Ok(())
}

/// The adapter pin and the release's default entries, read at the head,
/// refused when either names a plugin alpha: a release candidate and a
/// final stand on a plugin release whose interface has stopped moving, and
/// the plugin's interface stops at its own beta — its alphas move it
/// freely, so a core release that shipped one would freeze an interface
/// still in motion. The pin's tag and every entry's version go through the
/// one version reader ([`version::prerelease`]). A pin the gate cannot
/// read is refused too: what it cannot read, it cannot hold to a release.
/// `is_final`: the tag is a final, patch or minor, and each of the two must
/// name a final of the plugin.
fn plugin_release_is_frozen(root: &Path, head: &str, is_final: bool) -> Result<(), String> {
    let pin = head_file(root, head, "api/adapter/component.pin")
        .ok_or("the head has no api/adapter/component.pin")?;
    let pin =
        String::from_utf8(pin).map_err(|_| "api/adapter/component.pin is not UTF-8".to_string())?;
    let pinned = tehas_core::features::AdapterPin::parse(&pin)
        .map_err(|e| format!("api/adapter/component.pin: {e}"))?;
    if matches!(version::prerelease(&pinned.tag), Some((_, Pre::Alpha, _))) {
        return Err(format!(
            "the head's adapter pin names the plugin alpha {}",
            pinned.tag
        ));
    }
    if is_final && !version::is_release(&pinned.tag) {
        return Err(not_a_final("api/adapter/component.pin", &pinned.tag));
    }
    let defaults = head_file(root, head, "api/plugins-default")
        .ok_or("the head has no api/plugins-default")?;
    let read = tehas_core::plugin::vetted::parse_defaults(&defaults)
        .map_err(|e| format!("api/plugins-default: {e}"))?;
    for d in read.entries {
        if matches!(
            version::prerelease(&d.entry.version),
            Some((_, Pre::Alpha, _))
        ) {
            return Err(format!(
                "the head's default entry of {:?} names the plugin alpha {}",
                d.plugin, d.entry.version
            ));
        }
        // An entry writes its version without the v of the tag.
        if is_final && !version::is_release(&format!("v{}", d.entry.version)) {
            return Err(not_a_final("api/plugins-default", &d.entry.version));
        }
    }
    Ok(())
}

/// Why a final is refused over the plugin release `named` in `file`.
fn not_a_final(file: &str, named: &str) -> String {
    format!("{file} names the plugin release {named}, which is not a final, and a final ships only a final of the plugin: publish the plugin's final and name it in api/adapter/component.pin and api/plugins-default first")
}

/// A git command in the checkout `root`, silent on stderr.
pub(crate) fn git_quiet(root: &Path) -> Command {
    let mut c = Command::new("git");
    c.current_dir(root).stderr(Stdio::null());
    as_made(c)
}

/// A git that goes by the commits as they were made: it takes no parent from
/// a replaced object, a graft or the commit graph of the checkout. The last
/// setting silences git's hint about the variable.
fn as_made(mut git: Command) -> Command {
    git.env("GIT_GRAFT_FILE", "/dev/null")
        .arg("--no-replace-objects")
        .args(["-c", "core.commitGraph=false"])
        .args(["-c", "advice.graftFileDeprecated=false"]);
    git
}

/// The blob of one path at a commit, read the way [`head_fragments`] does.
/// None when the commit has no regular file there: an absent path, a
/// symlink (mode 120000) and a tree all read as absent.
fn head_file(root: &Path, commit: &str, path: &str) -> Option<Vec<u8>> {
    let sha = head_blob(root, commit, path)?;
    let mut git = git_quiet(root);
    let o = git.args(["cat-file", "blob", &sha]).output().ok()?;
    if !o.status.success() {
        return None;
    }
    Some(o.stdout)
}

/// The hash of that blob, None as [`head_file`] says and when the checkout
/// has no such commit.
fn head_blob(root: &Path, commit: &str, path: &str) -> Option<String> {
    let mut git = git_quiet(root);
    let o = git.args(["ls-tree", "-z", commit, path]).output().ok()?;
    if !o.status.success() {
        return None;
    }
    let entry = o.stdout.split(|b| *b == 0).find(|e| !e.is_empty())?;
    let entry = String::from_utf8_lossy(entry);
    let (meta, name) = entry.split_once('\t')?;
    if name != path {
        return None;
    }
    let mut m = meta.split(' ');
    let (mode, kind, sha) = (m.next()?, m.next()?, m.next()?);
    if kind != "blob" || mode == "120000" {
        return None;
    }
    Some(sha.to_string())
}

/// How long the head's counter may take over the head: it reads every
/// tracked file once, under a minute on the factory's tree.
const COUNT_BOUND: std::time::Duration = std::time::Duration::from_secs(600);

/// The counter's text run as `python3 -I -` with `--gate` on the commit
/// `head` of the checkout `root`: python3 is found on the PATH the task
/// runs its programs on.
fn head_count(root: &Path, head: &str, programs: &Programs, script: &str) -> tehas_core::call::Ran {
    let repo = root.to_string_lossy();
    let args = ["-I", "-", "--repo", &repo, "--commit", head, "--gate"].map(String::from);
    let path = programs
        .path
        .as_ref()
        .map(|p| p.to_string_lossy().into_owned());
    let extra: Vec<(&str, &str)> = path.as_deref().map(|p| ("PATH", p)).into_iter().collect();
    tehas_core::call::run_full(
        "python3",
        &args,
        Some(script),
        COUNT_BOUND,
        tehas_core::call::GRACE,
        &extra,
    )
}

/// Whether the commit carries an executable regular file at `path`: what
/// makes the polyfills a step of a real run.
fn head_exec(root: &Path, commit: &str, path: &str) -> bool {
    let o = match git_quiet(root).args(["ls-tree", commit, path]).output() {
        Ok(o) if o.status.success() => o,
        _ => return false,
    };
    String::from_utf8_lossy(&o.stdout).lines().any(|entry| {
        entry.starts_with("100755 blob ") && entry.split('\t').next_back() == Some(path)
    })
}

/// The changelog fragments of a commit, (path, text) in the order they are
/// collected: the regular *.md files of its changelog.d/. None when git
/// cannot read them.
pub fn head_fragments(root: &Path, commit: &str) -> Option<Vec<(String, String)>> {
    let git = || git_quiet(root);
    let o = git()
        .args(["ls-tree", "-z", commit, "changelog.d/"])
        .output()
        .ok()?;
    if !o.status.success() {
        return None;
    }
    let mut blobs = Vec::new();
    for entry in o.stdout.split(|b| *b == 0).filter(|e| !e.is_empty()) {
        let entry = String::from_utf8_lossy(entry);
        let (meta, path) = entry.split_once('\t')?;
        let mut m = meta.split(' ');
        let (mode, kind, sha) = (m.next()?, m.next()?, m.next()?);
        let name = path.strip_prefix("changelog.d/")?;
        if kind != "blob" || mode == "120000" || name.starts_with('.') || !name.ends_with(".md") {
            continue;
        }
        blobs.push((name.to_string(), sha.to_string()));
    }
    let mut names: Vec<String> = blobs.iter().map(|(n, _)| n.clone()).collect();
    order(&mut names);
    let mut out = Vec::new();
    for n in names {
        let sha = &blobs.iter().find(|(b, _)| *b == n)?.1;
        let o = git().args(["cat-file", "blob", sha]).output().ok()?;
        if !o.status.success() {
            return None;
        }
        let Ok(text) = String::from_utf8(o.stdout) else {
            say!("tag-release: changelog.d/{n} is not UTF-8");
            return None;
        };
        out.push((format!("changelog.d/{n}"), text));
    }
    Some(out)
}

/// The tag before the prerelease `next` among the tags `head` reaches, and
/// the Unreleased section of its CHANGELOG.md, which the release notes of
/// `next` are read against. None when there is no tag before it.
fn tag_before(root: &Path, head: &str, next: &str) -> Result<Option<(String, String)>, String> {
    let git = || {
        let mut c = Command::new("git");
        c.current_dir(root)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        as_made(c)
    };
    let merged = git()
        .args(["tag", "--list", "v*", "--merged", head])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .ok_or("cannot list the tags of the head")?;
    let merged = String::from_utf8_lossy(&merged.stdout).into_owned();
    let tags: Vec<&str> = merged.lines().collect();
    let Some(prev) = crate::notes::previous(next, &tags) else {
        return Ok(None);
    };
    let shown = git()
        .args(["show", &format!("{prev}:CHANGELOG.md")])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned());
    match shown.and_then(|t| section(&t, "Unreleased")) {
        Some(text) => Ok(Some((prev.to_string(), text))),
        None => Err(format!(
            "CHANGELOG.md at {prev}, the tag before it, has no Unreleased section"
        )),
    }
}

/// The pull request that readies CHANGELOG.md for the tag; nothing is
/// tagged. The head's changelog fragments, when it has some, are moved into
/// the `name` section by the head's own scripts/collect-changelog.sh. For a
/// release, `named` is the date: Unreleased becomes "## <next> (<date>)",
/// with a new empty Unreleased above it. The status the task ends with.
fn fragments_pr(
    ctx: &Ctx,
    name: &str,
    next: &str,
    head: &str,
    has_fragments: bool,
    named: Option<&str>,
) -> u8 {
    let open = match ctx.open_pr("changelog-") {
        Ok(open) => open,
        Err(code) => return code,
    };
    if !open.is_empty() {
        say!("tag-release: {open} readies CHANGELOG.md for the release; merge it, then tag. Nothing was tagged");
        return 2;
    }
    let mut collected = String::new();
    if has_fragments {
        if !is_exec(&ctx.tree.join("scripts/collect-changelog.sh")) {
            say!("tag-release: {} has changelog fragments but no scripts/collect-changelog.sh to collect them; nothing was tagged", short(head));
            return 1;
        }
        let (out, ok) = capture(
            ctx.script("collect-changelog.sh")
                .args(["--section", name])
                .arg(ctx.tree.join("CHANGELOG.md")),
        );
        if !ok {
            say!("tag-release: the changelog fragments could not be collected; nothing was tagged");
            return 1;
        }
        collected = out;
    }
    if let Some(date) = named {
        let path = ctx.tree.join("CHANGELOG.md");
        let renamed = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| name_release(&t, next, date));
        if !renamed.is_some_and(|t| std::fs::write(&path, t).is_ok()) {
            say!("tag-release: cannot name the Unreleased section of CHANGELOG.md {next}; nothing was tagged");
            return 1;
        }
    }
    if ctx.verify && !ctx.gate() {
        say!("tag-release: the gate failed with CHANGELOG.md readied for the release; nothing was pushed or tagged");
        return 1;
    }
    let tree = format!("{}/", ctx.tree.display());
    let paths: Vec<&str> = collected
        .lines()
        .map(|p| p.strip_prefix(&tree).unwrap_or(p))
        .collect();
    let body = fragments_body(name, &paths, next, named);
    let title = match named {
        Some(_) => format!("Name the {next} section of CHANGELOG.md"),
        None => "Collect the changelog fragments into CHANGELOG.md".to_string(),
    };
    let url = match ctx.propose(&format!("changelog-{next}"), &title, &body) {
        Ok(url) => url,
        Err(code) => return code,
    };
    say!("tag-release: {url} readies CHANGELOG.md for {next}; merge it, then tag. Nothing was tagged");
    2
}

/// The body of the changelog pull request.
pub fn fragments_body(name: &str, paths: &[&str], next: &str, named: Option<&str>) -> String {
    let lines: Vec<String> = paths.iter().map(|p| format!("- {p}")).collect();
    let mut body = String::new();
    if let Some(date) = named {
        body += &format!("The {name} section of CHANGELOG.md, named {next} ({date}) for the release's notes, with a new empty Unreleased above it.\n\n");
    }
    if !paths.is_empty() {
        body += &format!(
            "The lines of the changelog fragments, moved into the {name} section of CHANGELOG.md, and the fragments deleted:\n\n{}\n\n",
            lines.join("\n")
        );
    }
    body + &format!("Opened by scripts/tag-release.sh, which tags {next} once this is merged.")
}

/// The polyfills the head carries: kept while upstream works on them, removed
/// in a pull request when that pi-rukas has their features. Some(status) ends
/// the task; None goes on to the pins.
fn polyfills(ctx: &Ctx, a: &Args, scratch: &Path, head: &str, next: &str) -> Option<u8> {
    if !is_exec(&ctx.tree.join("scripts/polyfills.sh")) {
        return None;
    }
    let polyfills = |args: &[&str]| {
        let mut c = ctx.script("polyfills.sh");
        c.arg("--root").arg(ctx.tree).args(args);
        c
    };
    let Some(list) = ok_out(&mut polyfills(&["list"])) else {
        say!("tag-release: cannot list the polyfills of {}", short(head));
        return Some(1);
    };
    if list.is_empty() {
        return None;
    }
    let carried = carried(&list);
    let (caps, rukas) = match &a.rukas_caps {
        Some(file) => (file.clone(), format!("the pi-rukas of {}", file.display())),
        None => {
            let caps = scratch.join("caps.json");
            let (image, what) = ctx.followed().unwrap_or_default();
            let asked = !image.is_empty()
                && runs(
                    ctx.cmd("docker")
                        .args(["pull", "-q", &image])
                        .stderr(Stdio::null()),
                    true,
                )
                && File::create(&caps).is_ok_and(|out| {
                    ends_0(
                        ctx.cmd("docker")
                            .args(["run", "--rm", "--init", &image])
                            .args(["/opt/pi-rukas/bin/pi-rukas-headless", "--capabilities"])
                            .stdout(out)
                            .stderr(Stdio::null()),
                    )
                });
            if !asked {
                let who = if image.is_empty() {
                    "the pi-rukas host/versions.env follows"
                } else {
                    &image
                };
                say!("tag-release: cannot ask {who} whether the polyfills of {} are still needed; nothing was tagged", short(head));
                say!("tag-release: --rukas-caps <file> gives its --capabilities answer");
                return Some(1);
            }
            (caps, format!("pi-rukas {what}"))
        }
    };
    let caps_arg = caps.to_string_lossy().into_owned();
    let Some(expired) = ok_out(&mut polyfills(&["expired", &caps_arg])) else {
        return Some(1);
    };
    let expired: Vec<&str> = expired.lines().collect();
    // An issue is there when the number names one; any failure to say is
    // "cannot be found", as gh's empty answer was.
    let issue_found =
        |i: &str| split_number(i).is_some_and(|(repo, n)| ctx.code_host.has_issue(repo, n));
    let pr_state = |p: &str| {
        let (repo, n) = split_number(p)?;
        let no = ChangeNo::new(n.get())?;
        let state = ctx.code_host.pull_state(repo, no)?;
        Some(match state {
            ChangeState::Open => Upstream::Open,
            ChangeState::Merged { .. } => Upstream::Merged,
            ChangeState::Closed { .. } => Upstream::Closed,
        })
    };
    let (merged, untracked) = upstream(&carried, &expired, &rukas, issue_found, pr_state);
    for line in merged {
        say!("{line}");
    }
    if !untracked.is_empty() {
        say!("tag-release: these polyfills stand in for no work upstream is doing; nothing was tagged:");
        for line in untracked {
            say!("{line}");
        }
        say!("tag-release: name the upstream issue and an open pull request in each, or remove it");
        return Some(1);
    }
    if expired.is_empty() {
        return None;
    }
    let open = match ctx.open_pr("remove-polyfills-") {
        Ok(open) => open,
        Err(code) => return Some(code),
    };
    if !open.is_empty() {
        say!("tag-release: {open} removes polyfills; merge it, then tag. Nothing was tagged");
        return Some(2);
    }
    let have: String = expired.iter().map(|f| format!("{f} ")).collect();
    say!("tag-release: {rukas} has {have}and no longer needs their polyfills");
    let (pruned, ok) = capture(&mut polyfills(&["prune", &caps_arg]));
    for line in pruned.lines() {
        say!("tag-release: removed from {line}");
    }
    if !ok {
        say!("tag-release: the polyfills could not be removed; nothing was pushed");
        return Some(1);
    }
    if ctx.verify && !ctx.gate() {
        say!(
            "tag-release: the gate failed with the polyfills removed; nothing was pushed or tagged"
        );
        return Some(1);
    }
    let body = polyfill_body(&rukas, &carried, &expired, next);
    let fix = format!("remove-polyfills-{next}");
    let title = "Remove the polyfills pi-rukas no longer needs";
    let url = match ctx.propose(&fix, title, &body) {
        Ok(url) => url,
        Err(code) => return Some(code),
    };
    say!("tag-release: {url} removes them; merge it, then tag. Nothing was tagged");
    Some(2)
}

/// The pinned tools moved to the newest of their major by this crate's own
/// pins module: when anything moved, a pull request. Some(status) ends the
/// task; None goes on to the gate. A head that carries no pinned tools is
/// skipped in the open, in one line.
fn pins(ctx: &Ctx, next: &str) -> Option<u8> {
    if !crate::pins::carries(|p| ctx.tree.join(p).is_file()) {
        say!("tag-release: the head carries no pinned tools to move; the pins step was skipped");
        return None;
    }
    let open = match ctx.open_pr("pins-") {
        Ok(open) => open,
        Err(code) => return Some(code),
    };
    if !open.is_empty() {
        say!("tag-release: {open} moves the pinned tools; merge it, then tag. Nothing was tagged");
        return Some(2);
    }
    let moves = match crate::pins::move_release(ctx.tree, next, ctx.pins_world) {
        Ok(moves) => moves,
        Err(e) => {
            say!("tag-release: pins: {e}");
            say!("tag-release: a pinned tool could not be moved; nothing was tagged");
            say!("tag-release: --no-pins tags without moving them");
            return Some(1);
        }
    };
    let moved: Vec<&str> = moves.iter().map(String::as_str).collect();
    if !moved.is_empty() {
        for m in &moved {
            say!("tag-release: {m}");
        }
    }
    let mut status = Command::new("git");
    status.arg("-C").arg(ctx.tree).current_dir(ctx.root);
    let (changes, _) = capture(status.args(["status", "--porcelain"]));
    if changes.is_empty() {
        return None;
    }
    if ctx.verify && !ctx.gate() {
        say!("tag-release: the gate failed with the pinned tools moved; nothing was pushed or tagged");
        return Some(1);
    }
    let body = pins_body(&moved, next);
    let title = "Move the pinned tools to the newest minor and patch";
    let url = match ctx.propose(&format!("pins-{next}"), title, &body) {
        Ok(url) => url,
        Err(code) => return Some(code),
    };
    say!("tag-release: {url} moves them; merge it, then tag. Nothing was tagged");
    Some(2)
}

pub mod lane;
mod pages;
mod riphub;

#[cfg(test)]
pub(crate) mod tests;
