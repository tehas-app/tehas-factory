//! The core's answers to a run's `git.*` calls (plugin spec 2.0.0, part 5:
//! `git.*` is core's; the operator forwards each call over the run's
//! channel, `crate::plugin::channel`, and core answers it from its own
//! clone).
//!
//! Every git run here is fixed: its argv is constants, the revisions the
//! request named resolved first to the hashes of commits with a fixed
//! `rev-parse`, and only those hashes and a checked path ever reach git
//! after that, a path only behind `--` or after a hash and `:`. `HEAD`,
//! and every revision read through it (`HEAD~1`, `HEAD^2`), names the
//! run's commit in every call, never the clone's HEAD, which can move
//! while the run reads; a revision that names another `HEAD`
//! (`main-worktree/HEAD`, `ORIG_HEAD`) is refused. git runs
//! with the settings of `crate::plugin::exec::local_git` (the work tree
//! the clone itself, no config of the host or the system but a file the
//! clone's own config includes,
//! `safe.directory` the clone alone, no replaced objects, and pinned over
//! the clone's own config: no hook, pager, editor, prompt, credential
//! helper, signature check, file system monitor, attributes file the
//! config names, external diff or transport, and no lazy fetch), with no
//! external diff and no text conversion, with literal pathspecs, and
//! with no optional lock, so an answer writes nothing to the clone.
//! `git.status`, the one row that reads the work tree, trusts the stat
//! data the index holds, hashes any other file itself with no filter
//! and reads line ends and `$Id$` itself, so no filter runs whatever a
//! config or attributes name, a config that changes while it runs among
//! them. The laws hold that no program the clone's
//! own config names runs for any row, for each setting they name.
//! The pinned work tree and the argv (`--no-relative`, `--full-tree`) fix the
//! path lines the sections and listings are read from: each path from
//! the top of the clone, whatever `core.worktree` or `diff.relative` the
//! clone's own config sets. The request's shapes are checked again before
//! anything runs: a request the channel would refuse runs nothing.
//!
//! The left-out rules of `crate::plugin::narrow` hold for every answer at
//! every commit: a left-out path is refused when it is asked for, and
//! never listed, diffed or shown when it is not, and a blob that shows at
//! a left-out path of any commit is refused by its hash too. A path the
//! channel cannot carry (a control character, a pathspec magic, bytes
//! that are not UTF-8) is not listed either. git's own output is read up to `READ_MAX` bytes and no
//! further.

use std::io::Read;
use std::path::Path;
use std::process::Stdio;

use crate::plugin::channel::{
    carried, rev as plain_rev, sha as plain_sha, Answer, Change, ChangeKind, Commit, Entry,
    ErrorName, Kind, Reply, Request, ANSWER_MAX, LOG_MAX, TEXT_MAX,
};
use crate::plugin::exec::{command, local_git, Blobs};
use crate::plugin::narrow::Rules;

/// The most bytes of git's own output one answer reads, before the
/// left-out rules take their part of it: four of the channel's bodies.
const READ_MAX: usize = 4 * ANSWER_MAX;

/// The format of one commit of `git.log`: the hash, the time, the author
/// and the subject, apart by the unit separator.
const LOG_FORMAT: &str = "--format=%H%x1f%at%x1f%an%x1f%s";

/// One request, answered: the call's answer, or one of the seven named
/// errors. Never a panic, and never a git run the request chose. `run` is
/// the run's commit, the commit the run reads, as a full hash.
pub fn respond(clone: &Path, run: &str, rules: &Rules, request: &Request) -> Reply {
    if let Err(bad) = request.encode() {
        return failure(
            ErrorName::Refused,
            format!(
                "{}: not the arguments the call takes ({})",
                request.call().name(),
                bad.name()
            ),
        );
    }
    let answer = match request {
        Request::Head => head(clone, run),
        Request::DefaultBranch => default_branch(clone),
        Request::Diff { base, head } => diff(clone, run, rules, base, head),
        Request::Show { rev, path } => show(clone, run, rules, rev, path),
        Request::Tree { rev, path } => tree(clone, run, rules, rev, path),
        Request::Blob { sha } => blob(clone, rules, sha),
        Request::IsAncestor { ancestor, rev } => is_ancestor(clone, run, ancestor, rev),
        Request::Status => status(clone, run, rules),
        Request::Log { rev, path, max } => log(clone, run, rules, rev, path.as_deref(), *max),
        Request::Files { rev } => files(clone, run, rules, rev),
        // The model row is no git call: its frames go to `modelcall`,
        // and one that reached here runs no git.
        Request::Chat(_) => Err(failure(
            ErrorName::Refused,
            "model.chat is not a call of the git responder".to_string(),
        )),
    };
    match answer {
        Ok(answer) => Reply::Answer(answer),
        Err(failure) => failure,
    }
}

/// `git.head`: the run's commit, the commit the run reads, never the
/// clone's HEAD, which can move while the run reads. A run's commit that
/// is no full hash is a fault of core's own and is answered unavailable,
/// one the clone does not hold missing, and neither falls back to HEAD.
fn head(clone: &Path, run: &str) -> Result<Answer, Reply> {
    if !carried_sha(run) {
        return Err(unavailable("git.head: the run's commit is not a hash"));
    }
    match commit(clone, run, run)? {
        at if at == run => Ok(Answer::Text(at)),
        _ => Err(unavailable(
            "git.head: the run's commit is not a commit of the clone",
        )),
    }
}

/// `git.default-branch`: the branch the clone's origin names as its own,
/// and only that. A clone whose origin names none, or names one that is
/// no plain branch, is answered unavailable, and never with the branch
/// the clone's HEAD is on, which is the clone's and not the product's.
fn default_branch(clone: &Path) -> Result<Answer, Reply> {
    let named = ask(
        clone,
        &[
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ],
    )?;
    let name = named.map(|out| String::from_utf8_lossy(&out).trim().to_string());
    match name.as_deref().and_then(|n| n.strip_prefix("origin/")) {
        Some(branch) if plain_rev(branch).is_ok() => Ok(Answer::Text(branch.to_string())),
        _ => Err(unavailable(
            "git.default-branch: the clone's origin names no default branch",
        )),
    }
}

/// `git.diff`: the diff of two commits, each section held to the left-out
/// rules: a section that names a left-out path, or a path the rules
/// cannot read, goes whole. Names are written as they are, not as octal,
/// so a name that is not ASCII reads as itself. The argv and the pinned
/// work tree fix the header and path lines the sections are read from:
/// the `a/` and `b/` prefixes, each path from the top of the clone, and
/// a submodule as a section of its own. The laws cover the clone's own
/// prefixes, `diff.noprefix`, `diff.submodule`, `diff.relative` with and
/// without a `core.worktree` that moves the work tree, and a few more
/// diff and colour settings; a setting such as `diff.context` still
/// changes the hunks.
fn diff(clone: &Path, run: &str, rules: &Rules, base: &str, head: &str) -> Result<Answer, Reply> {
    let (base, head) = (commit(clone, run, base)?, commit(clone, run, head)?);
    let out = ask(
        clone,
        &[
            "-c",
            "core.quotePath=false",
            "diff",
            "--no-ext-diff",
            "--no-textconv",
            "--no-color",
            "--no-relative",
            "--no-renames",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--submodule=short",
            &base,
            &head,
        ],
    )?
    .ok_or_else(|| unavailable("git.diff: git did not diff the two commits"))?;
    let kept = kept_sections(&out, rules);
    if kept.len() > ANSWER_MAX {
        return Err(too_large("git.diff: the diff"));
    }
    Ok(Answer::Text(kept))
}

/// The sections of a diff that the left-out rules leave standing, each
/// line as git wrote it, its line end too.
fn kept_sections(out: &[u8], rules: &Rules) -> String {
    let mut kept = String::new();
    let mut section: Vec<&[u8]> = Vec::new();
    for line in out.split_inclusive(|b| *b == b'\n') {
        if line.starts_with(b"diff --git ") && !section.is_empty() {
            keep(&mut kept, &section, rules);
            section.clear();
        }
        section.push(line);
    }
    keep(&mut kept, &section, rules);
    kept
}

fn keep(kept: &mut String, section: &[&[u8]], rules: &Rules) {
    if !left_out_section(section, rules) {
        section
            .iter()
            .for_each(|line| kept.push_str(&String::from_utf8_lossy(line)));
    }
}

/// Whether a diff section names a left-out path, or a path that cannot
/// be read from its header for sure. Only the header is read, the lines
/// before the first `@@`: a hunk line such as `--- x` is the file's own.
/// A header line that is not UTF-8 names a path the channel cannot carry.
/// With no renames, `diff --git a/P b/P` names one path twice, so it is
/// split where its halves are equal and never at the first ` b/`; the
/// `---` and `+++` lines must name that path or `/dev/null`. A name git
/// quotes, one with a `"`, a `\` or a control character, is unquoted.
fn left_out_section(section: &[&[u8]], rules: &Rules) -> bool {
    let header: Option<Vec<&str>> = section
        .iter()
        .take_while(|line| !line.starts_with(b"@@"))
        .map(|line| std::str::from_utf8(line).ok())
        .collect();
    let Some((first, rest)) = header.as_deref().and_then(<[&str]>::split_first) else {
        return true;
    };
    let Some(path) = first
        .strip_prefix("diff --git ")
        .and_then(|names| one_path(names.strip_suffix('\n').unwrap_or(names)))
    else {
        return true;
    };
    if rules.left_out(&path) {
        return true;
    }
    for line in rest {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let Some(side) = line
            .strip_prefix("--- ")
            .or_else(|| line.strip_prefix("+++ "))
        else {
            continue;
        };
        let side = side.strip_suffix('\t').unwrap_or(side);
        if side == "/dev/null" {
            continue;
        }
        let side = match side.strip_prefix('"') {
            Some(quoted) => match unquote(quoted) {
                Some((name, "")) => name,
                _ => return true,
            },
            None => side.to_string(),
        };
        let named = side.strip_prefix("a/").or_else(|| side.strip_prefix("b/"));
        if named != Some(path.as_str()) {
            return true;
        }
    }
    false
}

/// The one path of `a/P b/P`, the two halves equal, or of
/// `"a/P" "b/P"` as git quotes it.
fn one_path(names: &str) -> Option<String> {
    if let Some(quoted) = names.strip_prefix('"') {
        let (a, rest) = unquote(quoted)?;
        let (b, rest) = unquote(rest.strip_prefix(" \"")?)?;
        let (a, b) = (a.strip_prefix("a/")?, b.strip_prefix("b/")?);
        return (rest.is_empty() && a == b).then(|| a.to_string());
    }
    let half = names.len().checked_sub(5).filter(|n| n % 2 == 0)? / 2;
    let a = names.strip_prefix("a/")?.get(..half)?;
    let b = names.get(2 + half..)?.strip_prefix(" b/")?;
    (a == b).then(|| a.to_string())
}

/// A name git quoted, read from after its opening `"` to its closing
/// one: the name, and the text after it. None when an escape is not
/// one git writes or the name is not UTF-8.
fn unquote(text: &str) -> Option<(String, &str)> {
    let bytes = text.as_bytes();
    let mut name = Vec::new();
    let mut at = 0;
    loop {
        match *bytes.get(at)? {
            b'"' => return Some((String::from_utf8(name).ok()?, text.get(at + 1..)?)),
            b'\\' => {
                let escaped = *bytes.get(at + 1)?;
                at += 2;
                name.push(match escaped {
                    b'a' => 7,
                    b'b' => 8,
                    b't' => b'\t',
                    b'n' => b'\n',
                    b'v' => 11,
                    b'f' => 12,
                    b'r' => b'\r',
                    b'"' | b'\\' => escaped,
                    b'0'..=b'3' => {
                        let rest = bytes.get(at..at + 2)?;
                        if !rest.iter().all(|d| (b'0'..=b'7').contains(d)) {
                            return None;
                        }
                        at += 2;
                        (escaped - b'0') * 64 + (rest[0] - b'0') * 8 + (rest[1] - b'0')
                    }
                    _ => return None,
                });
            }
            byte => {
                name.push(byte);
                at += 1;
            }
        }
    }
}

/// `git.show`: one file at one commit.
fn show(clone: &Path, run: &str, rules: &Rules, rev: &str, path: &str) -> Result<Answer, Reply> {
    let at = commit(clone, run, rev)?;
    if path.is_empty() {
        return Err(failure(
            ErrorName::Missing,
            format!("git.show: no file at the root of {rev}"),
        ));
    }
    if rules.left_out(path) {
        return Err(left_out(path));
    }
    let object = format!("{at}:{path}");
    let sha = ask(
        clone,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &object,
        ],
    )?
    .map(|out| String::from_utf8_lossy(&out).trim().to_string())
    .filter(|sha| carried_sha(sha))
    .ok_or_else(|| {
        failure(
            ErrorName::Missing,
            format!("git.show: no file {path} at {rev}"),
        )
    })?;
    read_blob(clone, &sha).map_err(|e| match e {
        Some(reply) => reply,
        None => failure(
            ErrorName::Missing,
            format!("git.show: no file {path} at {rev}"),
        ),
    })
}

/// `git.tree`: the entries of one directory at one commit, the left-out
/// ones never listed.
fn tree(clone: &Path, run: &str, rules: &Rules, rev: &str, path: &str) -> Result<Answer, Reply> {
    let at = commit(clone, run, rev)?;
    let target = if path.is_empty() {
        at
    } else {
        if rules.left_out(path) {
            return Err(left_out(path));
        }
        let object = format!("{at}:{path}");
        match ask(clone, &["cat-file", "-t", &object])? {
            Some(t) if String::from_utf8_lossy(&t).trim() == "tree" => object,
            Some(_) => {
                return Err(failure(
                    ErrorName::Refused,
                    format!("git.tree: {path} is not a directory"),
                ))
            }
            None => {
                return Err(failure(
                    ErrorName::Missing,
                    format!("git.tree: no directory {path} at {rev}"),
                ))
            }
        }
    };
    let out = ask(clone, &["ls-tree", "-z", "--full-tree", &target])?
        .ok_or_else(|| unavailable("git.tree: git listed no tree"))?;
    let mut entries = Vec::new();
    for record in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let tab = record
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(|| unavailable("git.tree: git listed no name"))?;
        let head = String::from_utf8_lossy(&record[..tab]);
        let Some(name) = text(&record[tab + 1..]) else {
            continue;
        };
        let words: Vec<&str> = head.split(' ').collect();
        let kind = match words.get(1) {
            Some(&"blob") => Kind::Blob,
            Some(&"tree") => Kind::Tree,
            Some(&"commit") => Kind::Commit,
            _ => return Err(unavailable("git.tree: git listed an object of no kind")),
        };
        let sha = words
            .get(2)
            .filter(|sha| carried_sha(sha))
            .ok_or_else(|| unavailable("git.tree: git listed no hash"))?;
        let full = match path.is_empty() {
            true => name.to_string(),
            false => format!("{path}/{name}"),
        };
        if shown(rules, &full) {
            entries.push(Entry {
                path: full,
                kind,
                sha: sha.to_string(),
            });
        }
    }
    Ok(Answer::Tree(entries))
}

/// `git.blob`: one blob by its hash. Answered only when the blob shows
/// at a path of some commit and at no left-out one: a secret committed
/// and then removed is left out by its hash as well, and an object no
/// commit shows is not the product's. A merge shows what it changed
/// against each of its parents, so a conflict's resolution is found:
/// `-m` asks for that on every git, and the setting keeps a clone's own
/// `log.diffMerges` from turning it into another form. The root commit
/// shows its paths whatever the clone's `log.showRoot`.
fn blob(clone: &Path, rules: &Rules, sha: &str) -> Result<Answer, Reply> {
    let find = format!("--find-object={sha}");
    let out = ask(
        clone,
        &[
            "-c",
            "log.diffMerges=separate",
            "log",
            "--no-show-signature",
            "--all",
            "--raw",
            "-m",
            "--no-relative",
            "--no-renames",
            "--no-abbrev",
            "--format=",
            "-z",
            &find,
        ],
    )?
    .ok_or_else(|| unavailable("git.blob: git did not search the history"))?;
    let records = raw_records(&out)?;
    let paths: Vec<&str> = records
        .iter()
        .filter(|(meta, _)| meta.split(' ').any(|word| word == sha))
        .map(|(_, path)| path.as_str())
        .collect();
    if let Some(path) = paths.iter().find(|path| rules.left_out(path)) {
        return Err(failure(
            ErrorName::Refused,
            format!("git.blob: the blob shows at {path}, which is left out of the view"),
        ));
    }
    let missing = || failure(ErrorName::Missing, format!("git.blob: no blob {sha}"));
    if paths.is_empty() {
        return Err(missing());
    }
    read_blob(clone, sha).map_err(|e| e.unwrap_or_else(missing))
}

/// The blob `sha`'s bytes. Err(None): no such blob.
fn read_blob(clone: &Path, sha: &str) -> Result<Answer, Option<Reply>> {
    let mut bytes = Vec::new();
    let mut blobs = Blobs::open(clone).map_err(|e| Some(unavailable(e)))?;
    match blobs.read(sha, ANSWER_MAX as u64, &mut bytes) {
        Ok(true) => Ok(Answer::Bytes(bytes)),
        Ok(false) => Err(Some(too_large("the blob"))),
        Err(_) => Err(None),
    }
}

/// `git.is-ancestor`: whether the first commit is an ancestor of the
/// second, a commit being its own.
fn is_ancestor(clone: &Path, run: &str, ancestor: &str, rev: &str) -> Result<Answer, Reply> {
    let (ancestor, rev) = (commit(clone, run, ancestor)?, commit(clone, run, rev)?);
    let code = command(&local_git(
        clone,
        &["merge-base", "--is-ancestor", &ancestor, &rev],
    ))
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .status()
    .map_err(|e| unavailable(format!("git did not answer: {e}")))?
    .code();
    match code {
        Some(0) => Ok(Answer::Yes(true)),
        Some(1) => Ok(Answer::Yes(false)),
        _ => Err(unavailable("git.is-ancestor: git could not tell")),
    }
}

/// `git.status`: the work tree's tracked changes against the run's
/// commit, the commit the run reads, and never against the clone's HEAD,
/// which can move while the run reads; the left-out ones never listed,
/// and never read. A file the clone does not track is never listed. A
/// run's commit that is no full hash is answered unavailable, one the
/// clone does not hold missing, and neither falls back to HEAD. A clone
/// with no work tree is answered missing: its git directory is not read
/// as one.
///
/// No filter runs and no config or attributes choose how a file is
/// read. A regular file whose stat data are those the index holds of it
/// (`ls-files --debug`), and whose entry is not racy, takes the index's
/// id. Any other is opened once, never through a symbolic link, read up
/// to [`READ_MAX`] and hashed here; one that is no regular file at the
/// open, or is over the cap, is changed and nothing of it is read. A
/// file whose hash is not the index's id is the index's blob when its
/// bytes are, or, when neither has a NUL in its first [`BINARY_PEEK`]
/// bytes, when the two read the same with each CRLF made LF and each
/// expanded `$Id: ...$` made `$Id$` on both sides. A symbolic link's
/// target is read here and compared with its blob. An entry the index
/// marks skip-worktree or assume-unchanged reads as the index holds it,
/// an unmerged one is other, and a submodule is not read.
fn status(clone: &Path, run: &str, rules: &Rules) -> Result<Answer, Reply> {
    use std::os::unix::fs::MetadataExt;
    if !carried_sha(run) {
        return Err(unavailable("git.status: the run's commit is not a hash"));
    }
    let run = commit(clone, run, run)?;
    let no_work_tree = || {
        failure(
            ErrorName::Missing,
            "git.status: the clone has no work tree".to_string(),
        )
    };
    let git_dir = ask(clone, &["rev-parse", "--absolute-git-dir"])?
        .map(|out| String::from_utf8_lossy(&out).trim_end().to_string())
        .ok_or_else(no_work_tree)?;
    match (
        std::fs::canonicalize(&git_dir),
        std::fs::canonicalize(clone),
    ) {
        (Ok(dir), Ok(top)) if dir != top => {}
        _ => return Err(no_work_tree()),
    }
    let no_status = || unavailable("git.status: git wrote no status");
    let tree = ask(clone, &["ls-tree", "-r", "-z", "--full-tree", &run])?.ok_or_else(no_status)?;
    // Read before the listing: an index written after it only makes
    // more entries racy.
    let since = std::fs::metadata(Path::new(&git_dir).join("index"))
        .ok()
        .map(|meta| (meta.mtime() as u32, meta.mtime_nsec() as u32));
    let index = ask(
        clone,
        &["ls-files", "--stage", "-v", "--debug", "-z", "--full-name"],
    )?
    .ok_or_else(no_status)?;
    let mut at_run = std::collections::BTreeMap::new();
    for (words, path) in listed(&tree, rules)? {
        if let [mode, _, id] = words[..] {
            if mode != GITLINK {
                at_run.insert(path, (mode, id));
            }
        }
    }
    let mut walk = Walk::open(clone)
        .map_err(|e| unavailable(format!("git.status: the work tree cannot be read: {e}")))?;
    let mut blobs = None;
    let mut work = std::collections::BTreeMap::new();
    for (words, path, stamp) in staged(&index, rules)? {
        let [tag, mode, id, stage] = words[..] else {
            return Err(no_status());
        };
        if mode == GITLINK {
            continue;
        }
        let seen = if stage != "0" {
            Seen::Unmerged
        } else if tag == "S" || tag.chars().all(|c| c.is_ascii_lowercase()) {
            Seen::Now(mode.to_string(), id.to_string())
        } else {
            match walk.look(path) {
                Look::Missing => Seen::Missing,
                Look::File(stat) if mode != LINK => {
                    let vouched = stamp.is_some_and(|stamp| {
                        stamp == Stamp::of(&stat) && since.is_some_and(|since| stamp.mtime < since)
                    });
                    let now = match vouched {
                        true => id.to_string(),
                        false => compared(clone, &mut blobs, walk.read(path), id)?,
                    };
                    let exec = stat.st_mode & 0o100 != 0;
                    Seen::Now(if exec { EXEC } else { FILE }.to_string(), now)
                }
                Look::Link(target) if mode == LINK => {
                    let same = stored(clone, &mut blobs, id)?.is_some_and(|b| b == target);
                    let now = if same { id.to_string() } else { String::new() };
                    Seen::Now(LINK.to_string(), now)
                }
                _ => Seen::Now(String::new(), String::new()),
            }
        };
        work.insert(path, seen);
    }
    let mut changes = Vec::new();
    let paths: std::collections::BTreeSet<&str> =
        at_run.keys().chain(work.keys()).copied().collect();
    for path in paths {
        let now = match work.get(path) {
            None | Some(Seen::Missing) => None,
            Some(Seen::Unmerged) => {
                changes.push(change(path, ChangeKind::Other));
                continue;
            }
            Some(Seen::Now(mode, id)) => Some((mode.as_str(), id.as_str())),
        };
        let kind = match (at_run.get(path), now) {
            (Some(_), None) => ChangeKind::Deleted,
            (None, Some(_)) => ChangeKind::Added,
            (Some(&was), Some(now)) if was != now => ChangeKind::Modified,
            _ => continue,
        };
        changes.push(change(path, kind));
    }
    Ok(Answer::Changes(changes))
}

/// The mode of a submodule, of a symbolic link, of an executable file
/// and of a plain one, as git lists them.
const GITLINK: &str = "160000";
const LINK: &str = "120000";
const EXEC: &str = "100755";
const FILE: &str = "100644";

/// How many bytes at the start of a file git reads to tell a binary one
/// by a NUL.
const BINARY_PEEK: usize = 8000;

/// One path of the index, as `git.status` sees it in the work tree.
enum Seen {
    /// Not in the work tree.
    Missing,
    /// Unmerged.
    Unmerged,
    /// In the work tree with this mode and id; both empty when it is of
    /// another kind than the index holds.
    Now(String, String),
}

/// The stat data the index holds of an entry, or a file's own, each
/// field cut to the 32 bits git keeps.
#[derive(Clone, Copy, PartialEq)]
struct Stamp {
    ctime: (u32, u32),
    mtime: (u32, u32),
    dev: u32,
    ino: u32,
    size: u32,
}

impl Stamp {
    /// The stat data of one entry's block of `ls-files --debug`.
    fn read(debug: &[u8]) -> Option<Stamp> {
        let words: Vec<&str> = text(debug)?.split_whitespace().collect();
        let field = |key: &str| {
            let at = words.iter().position(|word| *word == key)?;
            words.get(at + 1).copied()
        };
        let number = |key: &str| field(key)?.parse().ok();
        let time = |key: &str| {
            let (secs, nanos) = field(key)?.split_once(':')?;
            Some((secs.parse().ok()?, nanos.parse().ok()?))
        };
        Some(Stamp {
            ctime: time("ctime:")?,
            mtime: time("mtime:")?,
            dev: number("dev:")?,
            ino: number("ino:")?,
            size: number("size:")?,
        })
    }

    fn of(stat: &rustix::fs::Stat) -> Stamp {
        Stamp {
            ctime: (stat.st_ctime as u32, stat.st_ctime_nsec as u32),
            mtime: (stat.st_mtime as u32, stat.st_mtime_nsec as u32),
            dev: stat.st_dev as u32,
            ino: stat.st_ino as u32,
            size: stat.st_size as u32,
        }
    }
}

/// The records of a `-z` listing whose paths `git.status` reads: each
/// record's words before the tab, and its path.
fn listed<'a>(out: &'a [u8], rules: &Rules) -> Result<Vec<(Vec<&'a str>, &'a str)>, Reply> {
    let mut records = Vec::new();
    for record in out.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let tab = record
            .iter()
            .position(|b| *b == b'\t')
            .ok_or_else(|| unavailable("git.status: git listed no name"))?;
        let (Some(head), Some(path)) = (text(&record[..tab]), text(&record[tab + 1..])) else {
            continue;
        };
        if shown(rules, path) {
            records.push((head.split(' ').collect(), path));
        }
    }
    Ok(records)
}

/// The entries of `ls-files --stage -v --debug -z` whose paths
/// `git.status` reads: each one's words before the tab, its path, and
/// the stat data the index holds of it. Each entry's block of five stat
/// lines follows the NUL after its path.
type Staged<'a> = (Vec<&'a str>, &'a str, Option<Stamp>);

fn staged<'a>(out: &'a [u8], rules: &Rules) -> Result<Vec<Staged<'a>>, Reply> {
    let bad = || unavailable("git.status: git listed an entry of no shape");
    let mut chunks = out.split(|b| *b == 0);
    let mut head = chunks.next().unwrap_or_default();
    let mut entries = Vec::new();
    for chunk in chunks {
        let mut end = 0;
        for _ in 0..5 {
            end += chunk[end..]
                .iter()
                .position(|b| *b == b'\n')
                .ok_or_else(bad)?
                + 1;
        }
        let (debug, next) = chunk.split_at(end);
        let tab = head.iter().position(|b| *b == b'\t').ok_or_else(bad)?;
        if let (Some(words), Some(path)) = (text(&head[..tab]), text(&head[tab + 1..])) {
            if shown(rules, path) {
                entries.push((words.split(' ').collect(), path, Stamp::read(debug)));
            }
        }
        head = next;
    }
    if !head.is_empty() {
        return Err(bad());
    }
    Ok(entries)
}

/// What is at a path of the work tree, never read through a symbolic
/// link on the way to it.
enum Look {
    Missing,
    /// A regular file, and its stat data.
    File(rustix::fs::Stat),
    Link(Vec<u8>),
    /// A FIFO, a socket or a device.
    Other,
}

/// What the one open of a work tree file found.
#[derive(Debug, PartialEq)]
enum Opened {
    Bytes(Vec<u8>),
    /// A regular file over [`READ_MAX`].
    Over,
    /// No regular file at the open: nothing of it was read.
    Unread,
}

/// The work tree, walked from its top one part at a time, each opened
/// with no symbolic link followed. The directories of the last path stay
/// open for the next.
struct Walk {
    top: std::os::fd::OwnedFd,
    dirs: Vec<(String, std::os::fd::OwnedFd)>,
}

impl Walk {
    fn open(clone: &Path) -> std::io::Result<Walk> {
        use rustix::fs::{Mode, OFlags};
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        Ok(Walk {
            top: rustix::fs::open(clone, flags, Mode::empty())?,
            dirs: Vec::new(),
        })
    }

    /// The directory that holds `path`, and its name there. None when a
    /// part on the way is not a directory.
    fn parent<'p>(&mut self, path: &'p str) -> Option<(&std::os::fd::OwnedFd, &'p str)> {
        use rustix::fs::{Mode, OFlags};
        let (parts, name) = match path.rsplit_once('/') {
            Some((dirs, name)) => (dirs.split('/').collect(), name),
            None => (Vec::new(), path),
        };
        let kept = self
            .dirs
            .iter()
            .zip(&parts)
            .take_while(|((open, _), part)| open == *part)
            .count();
        self.dirs.truncate(kept);
        for part in &parts[kept..] {
            let at = self.dirs.last().map_or(&self.top, |(_, fd)| fd);
            let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
            let fd = rustix::fs::openat(at, *part, flags, Mode::empty()).ok()?;
            self.dirs.push((part.to_string(), fd));
        }
        Some((self.dirs.last().map_or(&self.top, |(_, fd)| fd), name))
    }

    fn look(&mut self, path: &str) -> Look {
        use rustix::fs::{AtFlags, FileType};
        let Some((dir, name)) = self.parent(path) else {
            return Look::Missing;
        };
        let Ok(stat) = rustix::fs::statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) else {
            return Look::Missing;
        };
        match FileType::from_raw_mode(stat.st_mode) {
            FileType::RegularFile => Look::File(stat),
            FileType::Symlink => match rustix::fs::readlinkat(dir, name, Vec::new()) {
                Ok(target) => Look::Link(target.into_bytes()),
                Err(_) => Look::Missing,
            },
            FileType::Directory => Look::Missing,
            _ => Look::Other,
        }
    }

    /// The bytes of the file at `path`, from one open of it that follows
    /// no symbolic link and waits on no FIFO, read only when that open is
    /// of a regular file.
    fn read(&mut self, path: &str) -> Opened {
        use rustix::fs::{FileType, Mode, OFlags};
        let Some((dir, name)) = self.parent(path) else {
            return Opened::Unread;
        };
        let flags =
            OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::NOCTTY | OFlags::CLOEXEC;
        let Ok(fd) = rustix::fs::openat(dir, name, flags, Mode::empty()) else {
            return Opened::Unread;
        };
        match rustix::fs::fstat(&fd) {
            Ok(stat) if FileType::from_raw_mode(stat.st_mode) == FileType::RegularFile => {}
            _ => return Opened::Unread,
        }
        let mut bytes = Vec::new();
        match std::fs::File::from(fd)
            .take(READ_MAX as u64 + 1)
            .read_to_end(&mut bytes)
        {
            Ok(_) if bytes.len() > READ_MAX => Opened::Over,
            Ok(_) => Opened::Bytes(bytes),
            Err(_) => Opened::Unread,
        }
    }
}

/// The id a work tree file reads as, against the index's `id`: that id
/// when its bytes are the blob's, or are the same text ([`same_text`]);
/// else the hash of its bytes; empty when nothing of it was read or it
/// is over the cap.
fn compared(
    clone: &Path,
    blobs: &mut Option<Blobs>,
    opened: Opened,
    id: &str,
) -> Result<String, Reply> {
    let Opened::Bytes(bytes) = opened else {
        return Ok(String::new());
    };
    let raw = blob_id(&bytes);
    if raw == id {
        return Ok(raw);
    }
    let Some(blob) = stored(clone, blobs, id)? else {
        return Ok(raw);
    };
    Ok(match blob == bytes || same_text(&bytes, &blob) {
        true => id.to_string(),
        false => raw,
    })
}

/// git's id of a blob of `bytes`: the SHA-1 of `blob <len>\0` and the
/// bytes. Empty for bytes that collide, which git refuses.
fn blob_id(bytes: &[u8]) -> String {
    let mut hasher = sha1dc::Hasher::default();
    hasher.update(format!("blob {}\0", bytes.len()).as_bytes());
    hasher.update(bytes);
    hasher
        .finalize()
        .map(|digest| format!("{digest:x}"))
        .unwrap_or_default()
}

/// The bytes of the blob `id`, through one blob reader for the call.
/// None when it is over [`READ_MAX`].
fn stored(clone: &Path, blobs: &mut Option<Blobs>, id: &str) -> Result<Option<Vec<u8>>, Reply> {
    let reader = match blobs {
        Some(reader) => reader,
        None => blobs.insert(Blobs::open(clone).map_err(unavailable)?),
    };
    let mut bytes = Vec::new();
    match reader.read(id, READ_MAX as u64, &mut bytes) {
        Ok(true) => Ok(Some(bytes)),
        Ok(false) => Ok(None),
        Err(e) => Err(unavailable(format!("git.status: {e}"))),
    }
}

/// Whether a file and a blob are the same text but for CRLF line ends
/// and expanded `$Id$`s, on either side. Never when either is binary.
fn same_text(file: &[u8], blob: &[u8]) -> bool {
    !binary(file) && !binary(blob) && text_form(file) == text_form(blob)
}

/// The bytes with each CRLF made LF, then each expanded `$Id$`
/// collapsed.
fn text_form(bytes: &[u8]) -> Vec<u8> {
    ids_collapsed(&crlf_to_lf(bytes))
}

/// Whether git calls the bytes binary: a NUL in the first
/// [`BINARY_PEEK`].
fn binary(bytes: &[u8]) -> bool {
    bytes[..bytes.len().min(BINARY_PEEK)].contains(&0)
}

/// The bytes with each CR before an LF taken out, as git cleans a text
/// file.
fn crlf_to_lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (at, byte) in bytes.iter().enumerate() {
        if !(*byte == b'\r' && bytes.get(at + 1) == Some(&b'\n')) {
            out.push(*byte);
        }
    }
    out
}

/// The bytes with each `$Id: ...$` that holds no line end made `$Id$`,
/// as git's `ident` cleans a file.
fn ids_collapsed(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(dollar) = bytes[at..].iter().position(|b| *b == b'$') {
        out.extend_from_slice(&bytes[at..=at + dollar]);
        at += dollar + 1;
        let rest = &bytes[at..];
        if rest.len() > 3 && rest.starts_with(b"Id:") {
            if let Some(end) = rest[3..].iter().position(|b| *b == b'$') {
                if !rest[3..3 + end].contains(&b'\n') {
                    out.extend_from_slice(b"Id$");
                    at += 3 + end + 1;
                }
            }
        }
    }
    out.extend_from_slice(&bytes[at..]);
    out
}

fn change(path: &str, kind: ChangeKind) -> Change {
    Change {
        path: path.to_string(),
        kind,
    }
}

/// `git.log`: at most `max` commits from `rev` back, those touching
/// `path` when given, each with the paths it changed that the left-out
/// rules leave standing, the root commit's too. A left-out `path` is
/// refused.
fn log(
    clone: &Path,
    run: &str,
    rules: &Rules,
    rev: &str,
    path: Option<&str>,
    max: u32,
) -> Result<Answer, Reply> {
    let at = commit(clone, run, rev)?;
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        if rules.left_out(path) {
            return Err(left_out(path));
        }
    }
    let max = max.min(LOG_MAX);
    if max == 0 {
        return Ok(Answer::Commits(Vec::new()));
    }
    let count = format!("--max-count={max}");
    let mut args = vec![
        "--literal-pathspecs",
        "log",
        "--no-show-signature",
        "--no-color",
        "--no-relative",
        "--no-renames",
        "--no-abbrev",
        "--raw",
        "-z",
        LOG_FORMAT,
        count.as_str(),
        at.as_str(),
    ];
    if let Some(path) = path.filter(|p| !p.is_empty()) {
        args.extend(["--", path]);
    }
    let out = ask(clone, &args)?.ok_or_else(|| unavailable("git.log: git wrote no log"))?;
    let mut commits: Vec<Commit> = Vec::new();
    let mut after_meta = false;
    for field in out.split(|b| *b == 0) {
        if after_meta {
            after_meta = false;
            let commit = commits
                .last_mut()
                .ok_or_else(|| unavailable("git.log: a path before any commit"))?;
            if let Some(path) = text(field).filter(|path| shown(rules, path)) {
                commit.paths.push(path.to_string());
            }
            continue;
        }
        let field = field.strip_prefix(b"\n").unwrap_or(field);
        if field.is_empty() {
            continue;
        }
        if field.starts_with(b":") {
            after_meta = true;
            continue;
        }
        commits.push(log_head(field)?);
    }
    Ok(Answer::Commits(commits))
}

/// One commit's head of [`LOG_FORMAT`].
fn log_head(field: &[u8]) -> Result<Commit, Reply> {
    let text = String::from_utf8_lossy(field);
    let parts: Vec<&str> = text.splitn(4, '\u{1f}').collect();
    let [sha, time, author, subject] = parts.as_slice() else {
        return Err(unavailable("git.log: git wrote a commit of no shape"));
    };
    let time: i64 = time
        .parse()
        .map_err(|_| unavailable("git.log: git wrote a commit of no time"))?;
    if !carried_sha(sha) {
        return Err(unavailable("git.log: git wrote a commit of no hash"));
    }
    Ok(Commit {
        sha: sha.to_string(),
        subject: cut(subject),
        author: cut(author),
        time,
        paths: Vec::new(),
    })
}

/// `git.files`: the tracked files at one commit, the left-out ones never
/// listed.
fn files(clone: &Path, run: &str, rules: &Rules, rev: &str) -> Result<Answer, Reply> {
    let at = commit(clone, run, rev)?;
    let out = ask(
        clone,
        &["ls-tree", "-r", "-z", "--name-only", "--full-tree", &at],
    )?
    .ok_or_else(|| unavailable("git.files: git listed no tree"))?;
    let paths = out
        .split(|b| *b == 0)
        .filter(|r| !r.is_empty())
        .filter_map(text)
        .filter(|path| shown(rules, path))
        .map(str::to_string)
        .collect();
    Ok(Answer::Paths(paths))
}

/// The records of a `--raw -z` output: each a `:modes hashes status`
/// field and the path field after it.
fn raw_records(out: &[u8]) -> Result<Vec<(String, String)>, Reply> {
    let mut records = Vec::new();
    let mut fields = out.split(|b| *b == 0);
    while let Some(field) = fields.next() {
        let field = field.strip_prefix(b"\n").unwrap_or(field);
        if field.is_empty() {
            continue;
        }
        if !field.starts_with(b":") {
            return Err(unavailable("git wrote a record of no shape"));
        }
        let path = fields
            .next()
            .ok_or_else(|| unavailable("git wrote a record of no path"))?;
        records.push((
            String::from_utf8_lossy(field).into_owned(),
            String::from_utf8_lossy(path).into_owned(),
        ));
    }
    Ok(records)
}

/// A name git listed, when its bytes are text: one that is not is no
/// path the channel can carry, and is never listed.
fn text(name: &[u8]) -> Option<&str> {
    std::str::from_utf8(name).ok()
}

/// Whether a listing names `path`: not left out, and a path the channel
/// carries.
fn shown(rules: &Rules, path: &str) -> bool {
    carried(path) && !rules.left_out(path)
}

/// The hash of the commit `rev` names in the clone, by a fixed
/// `rev-parse`: what every later run of an answer is given in its place.
/// `rev` is read with `HEAD` as the run's commit `run` ([`at_run`]).
fn commit(clone: &Path, run: &str, rev: &str) -> Result<String, Reply> {
    let object = format!("{}^{{commit}}", at_run(rev, run)?);
    ask(
        clone,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            &object,
        ],
    )?
    .map(|out| String::from_utf8_lossy(&out).trim().to_string())
    .filter(|sha| carried_sha(sha))
    .ok_or_else(|| failure(ErrorName::Missing, format!("no commit {rev} in the clone")))
}

/// `rev` with `HEAD` read as the run's commit: `HEAD`, and `HEAD` with
/// any `~` or `^` after it, has the run's commit put in the place of its
/// `HEAD`, so git never reads the clone's HEAD for a run. Any other
/// revision is as it was named (a name that only begins with `HEAD`,
/// such as `HEADER`, is a name of its own), unless it names another
/// `HEAD`, which is refused: git reads `main-worktree/HEAD`,
/// `worktrees/<name>/HEAD` and the pseudo-refs such as `ORIG_HEAD` from
/// the clone, never from the run. A run's commit that is no full hash
/// is a fault of core's own: a revision of `HEAD` is answered
/// unavailable, and never falls back to the clone's HEAD.
fn at_run(rev: &str, run: &str) -> Result<String, Reply> {
    let rest = match rev.strip_prefix("HEAD") {
        Some(rest) if rest.is_empty() || rest.starts_with(['~', '^']) => rest,
        _ if names_a_head(rev) => {
            return Err(failure(
                ErrorName::Refused,
                format!("{rev}: names a HEAD that is not the run's commit"),
            ))
        }
        _ => return Ok(rev.to_string()),
    };
    if !carried_sha(run) {
        return Err(unavailable(format!(
            "{rev}: the run's commit is not a hash"
        )));
    }
    Ok(format!("{run}{rest}"))
}

/// Whether a part of the name of `rev`, before any `~` or `^`, is `HEAD`
/// or ends in `_HEAD`, in any case: a ref of the clone's own state.
fn names_a_head(rev: &str) -> bool {
    let name = rev.split(['~', '^']).next().unwrap_or(rev);
    name.split('/').any(|part| {
        let part = part.to_ascii_uppercase();
        part == "HEAD" || part.ends_with("_HEAD")
    })
}

fn carried_sha(text: &str) -> bool {
    plain_sha(text).is_ok()
}

/// One fixed git run: Ok(Some(output)) when it said yes, Ok(None) when
/// its exit said no, Err when it did not run or wrote past [`READ_MAX`].
fn ask(clone: &Path, args: &[&str]) -> Result<Option<Vec<u8>>, Reply> {
    let mut child = command(&local_git(clone, args))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| unavailable(format!("git did not answer: {e}")))?;
    let mut out = Vec::new();
    let read = match child.stdout.take() {
        Some(stdout) => stdout
            .take(READ_MAX as u64 + 1)
            .read_to_end(&mut out)
            .map(drop),
        None => Ok(()),
    };
    if read.is_err() || out.len() > READ_MAX {
        let _ = child.kill();
        let _ = child.wait();
        return Err(match read {
            Err(e) => unavailable(format!("git did not answer: {e}")),
            Ok(()) => too_large("git's answer"),
        });
    }
    let status = child
        .wait()
        .map_err(|e| unavailable(format!("git did not answer: {e}")))?;
    Ok(status.success().then_some(out))
}

/// `text` cut to [`TEXT_MAX`] bytes, on a character's edge.
fn cut(text: &str) -> String {
    let mut at = text.len().min(TEXT_MAX);
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    text[..at].to_string()
}

fn failure(error: ErrorName, reason: String) -> Reply {
    Reply::Failure(error, reason)
}

fn left_out(path: &str) -> Reply {
    failure(
        ErrorName::Refused,
        format!("{path} is left out of the view"),
    )
}

fn too_large(what: &str) -> Reply {
    failure(
        ErrorName::TooLarge,
        format!("{what} is over the size one call may answer"),
    )
}

fn unavailable(why: impl Into<String>) -> Reply {
    failure(ErrorName::Unavailable, why.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::named_git;

    /// A run's commit, as a full hash.
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn rules() -> Rules {
        Rules::new(&[]).expect("the default rules")
    }

    fn kept(text: &str, rules: &Rules) -> String {
        kept_sections(text.as_bytes(), rules)
    }

    #[test]
    fn a_request_of_no_shape_is_refused_and_runs_nothing() {
        // No clone is there: a request that ran git would be unavailable.
        let nowhere = Path::new("/nonexistent/clone");
        for bad in [
            Request::Diff {
                base: "--output=/tmp/x".into(),
                head: "HEAD".into(),
            },
            Request::Show {
                rev: "HEAD".into(),
                path: "../secret".into(),
            },
            Request::Show {
                rev: "HEAD".into(),
                path: ":(exclude)src".into(),
            },
            Request::Log {
                rev: "HEAD".into(),
                path: Some(":(glob)**".into()),
                max: 1,
            },
            Request::Log {
                rev: "HEAD".into(),
                path: None,
                max: LOG_MAX + 1,
            },
            Request::Blob {
                sha: "not-a-hash".into(),
            },
            Request::IsAncestor {
                ancestor: "HEAD@{1}".into(),
                rev: "HEAD".into(),
            },
            Request::Files { rev: "a..b".into() },
        ] {
            match respond(nowhere, SHA, &rules(), &bad) {
                Reply::Failure(ErrorName::Refused, _) => {}
                other => panic!("{bad:?} answered {other:?}"),
            }
        }
    }

    #[test]
    fn head_and_what_is_read_through_it_is_the_runs_commit() {
        for (rev, at) in [
            ("HEAD", SHA.to_string()),
            ("HEAD~1", format!("{SHA}~1")),
            ("HEAD^2~3", format!("{SHA}^2~3")),
            ("HEAD^", format!("{SHA}^")),
        ] {
            assert_eq!(at_run(rev, SHA).ok(), Some(at), "{rev}");
        }
        for rev in ["main", "HEADER", "v1~2", SHA] {
            assert_eq!(at_run(rev, SHA).ok().as_deref(), Some(rev));
        }
        for run in ["main", "", "HEAD", &SHA[..12]] {
            match at_run("HEAD~1", run) {
                Err(Reply::Failure(ErrorName::Unavailable, _)) => {}
                other => panic!("{run:?} answered {other:?}"),
            }
        }
    }

    #[test]
    fn a_diff_section_of_a_left_out_or_unreadable_path_goes_whole() {
        let text = "diff --git a/.env b/.env\n--- a/.env\n+++ /dev/null\n-x=1\n\
                    diff --git a/ok b/ok\n--- a/ok\n+++ b/ok\n+2\n";
        assert_eq!(
            kept(text, &rules()),
            "diff --git a/ok b/ok\n--- a/ok\n+++ b/ok\n+2\n"
        );
        let unreadable = "diff --git weird other\n--- a/weird\n+++ b/other\n+x\n";
        assert_eq!(kept(unreadable, &rules()), "");
        let renamed = "diff --git a/.env b/x\n--- a/.env\n+++ b/x\n+x\n";
        assert_eq!(kept(renamed, &rules()), "");
        assert_eq!(kept("@@ -1 +1 @@\n-x\n", &rules()), "");
    }

    #[test]
    fn a_diff_section_of_a_quoted_name_is_read_and_kept_or_left_out() {
        let cafe = "diff --git \"a/caf\\303\\251.txt\" \"b/caf\\303\\251.txt\"\n\
                    index 1..2 100644\n--- \"a/caf\\303\\251.txt\"\n\
                    +++ \"b/caf\\303\\251.txt\"\n@@ -1 +1 @@\n-one\n+two\n";
        assert_eq!(kept(cafe, &rules()), cafe);
        let bare = "diff --git a/café.txt b/café.txt\n--- a/café.txt\n+++ b/café.txt\n+x\n";
        assert_eq!(kept(bare, &rules()), bare);
        let quote = "diff --git \"a/say \\\"hi\\\".txt\" \"b/say \\\"hi\\\".txt\"\n\
                     new file mode 100644\n--- /dev/null\n+++ \"b/say \\\"hi\\\".txt\"\t\n+x\n";
        assert_eq!(kept(quote, &rules()), quote);
        for gone in [
            "diff --git \"a/cl\\303\\251.pem\" \"b/cl\\303\\251.pem\"\n+x\n",
            "diff --git a/clé.pem b/clé.pem\n--- a/clé.pem\n+++ b/clé.pem\n+x\n",
            "diff --git \"a/x\\\"\" \"b/x\\\"\"\n--- \"a/x\\\"\"\n+++ \"b/cl\\303\\251.pem\"\n+x\n",
            "diff --git \"a/bad\\377\" \"b/bad\\377\"\n+x\n",
            "diff --git \"a/x\\q\" \"b/x\\q\"\n+x\n",
            "diff --git \"a/back\\\\slash\" \"b/back\\\\slash\"\n+x\n",
            "diff --git \"a/tab\\tx\" \"b/tab\\tx\"\n+x\n",
            "diff --git \"a/x\" \"b/y\"\n+x\n",
            "diff --git \"a/x\" \"b/x\" z\n+x\n",
        ] {
            assert_eq!(kept(gone, &rules()), "", "{gone}");
        }
        let raw = b"diff --git a/bad\xff b/bad\xff\n+x\ndiff --git a/ok b/ok\n+y\n";
        assert_eq!(kept_sections(raw, &rules()), "diff --git a/ok b/ok\n+y\n");
    }

    #[test]
    fn a_log_head_is_read_and_its_text_cut() {
        let sha = "a".repeat(40);
        let long = "s".repeat(TEXT_MAX + 10);
        let field = format!("{sha}\u{1f}17\u{1f}A B\u{1f}{long}");
        let commit = log_head(field.as_bytes()).expect("a head");
        assert_eq!(commit.time, 17);
        assert_eq!(commit.subject.len(), TEXT_MAX);
        assert!(log_head(b"nohash\x1f1\x1fa\x1fb").is_err());
        assert!(log_head(b"x").is_err());
    }

    #[test]
    fn a_hunk_line_that_reads_like_a_header_keeps_its_section() {
        let text = "diff --git a/m.sql b/m.sql\nindex 1..2 100644\n--- a/m.sql\n\
                    +++ b/m.sql\n@@ -1,2 +1,2 @@\n--- create users\n+++ x\r\n select 1;\n";
        assert_eq!(kept(text, &rules()), text);
        let secret = "diff --git a/s b/s\n--- a/s\n+++ b/s\n@@ -1 +1 @@\n--- a/.env\n";
        assert_eq!(kept(secret, &rules()), secret);
    }

    #[test]
    fn a_header_whose_path_splits_two_ways_goes_whole_when_left_out() {
        let anchored = Rules::new(&["x b/secret".to_string()]).expect("the rules");
        let binary = "diff --git a/x b/secret b/x b/secret\nnew file mode 100644\n\
                      index 0000000..85e8c90\nBinary files /dev/null and b/x b/secret differ\n";
        assert_eq!(kept(binary, &anchored), "");
        let mode = "diff --git a/x b/secret b/x b/secret\nold mode 100644\nnew mode 100755\n";
        assert_eq!(kept(mode, &anchored), "");
        let fine = "diff --git a/x b/ok b/x b/ok\nold mode 100644\nnew mode 100755\n";
        assert_eq!(kept(fine, &anchored), fine);
        let spaced = "diff --git a/x b/ok b/x b/ok\nindex 1..2 100644\n--- a/x b/ok\t\n\
                      +++ b/x b/ok\t\n@@ -1 +1 @@\n-a\n+b\n";
        assert_eq!(kept(spaced, &anchored), spaced);
        let uneven = "diff --git a/x b/y b/z\nold mode 100644\nnew mode 100755\n";
        assert_eq!(kept(uneven, &rules()), "");
    }

    #[test]
    fn a_revision_naming_another_head_is_refused_before_git() {
        for rev in [
            "main-worktree/HEAD",
            "main-worktree/HEAD~1",
            "main-worktree/HEAD^2",
            "worktrees/w/HEAD",
            "ORIG_HEAD",
            "FETCH_HEAD",
            "main-worktree/MERGE_HEAD",
            "origin/HEAD",
            "refs/remotes/origin/HEAD",
            "HEAD/x",
            "head",
            "Head~1",
        ] {
            match at_run(rev, SHA) {
                Err(Reply::Failure(ErrorName::Refused, _)) => {}
                other => panic!("{rev:?} answered {other:?}"),
            }
        }
        for rev in ["HEADER", "ahead", "go-ahead~1", "main", "headroom"] {
            assert_eq!(at_run(rev, SHA).ok().as_deref(), Some(rev));
        }
    }

    #[test]
    fn a_text_file_is_read_with_lf_ends_and_each_id_collapsed() {
        assert_eq!(crlf_to_lf(b"a\r\nb\rc\r\n"), b"a\nb\rc\n");
        assert_eq!(ids_collapsed(b"x $Id: 0123 $ y"), b"x $Id$ y");
        assert_eq!(
            ids_collapsed(b"$Id$ $Id: a\n$ $Id: b"),
            b"$Id$ $Id: a\n$ $Id: b"
        );
        assert_eq!(ids_collapsed(b"$$Id: z $$"), b"$$Id$$");
        assert!(binary(b"a\0b"));
        assert!(!binary(&[&[b'a'; BINARY_PEEK][..], b"\0"].concat()));
    }

    #[test]
    fn a_blob_id_is_the_one_git_gives() {
        assert_eq!(blob_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(
            blob_id(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }

    /// A file swapped after the look for a FIFO, a symbolic link to
    /// `/dev/zero` or one to a left-out file is not read, and the read
    /// does not wait: the look runs and its answer is held, then the swap,
    /// then the open, in the order status runs them.
    #[test]
    fn a_file_swapped_after_the_look_is_never_read() {
        for swap in ["fifo", "zero", "left-out"] {
            let dir = crate::testdir::TestDir::new("swap");
            std::fs::write(dir.join(".env"), "same\n").expect("a file");
            std::fs::create_dir(dir.join("d")).expect("a directory");
            let file = dir.join("d/f");
            std::fs::write(&file, "same\n").expect("a file");
            let mut walk = Walk::open(&dir).expect("the work tree");
            assert!(matches!(walk.look("d/f"), Look::File(_)));
            std::fs::remove_file(&file).expect("removed");
            match swap {
                "fifo" => {
                    let made = std::process::Command::new("mkfifo").arg(&file).status();
                    assert!(made.expect("mkfifo runs").success());
                }
                "zero" => std::os::unix::fs::symlink("/dev/zero", &file).expect("a link"),
                _ => std::os::unix::fs::symlink("../.env", &file).expect("a link"),
            }
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || tx.send(walk.read("d/f")));
            let read = rx.recv_timeout(std::time::Duration::from_secs(10));
            assert_eq!(read.ok(), Some(Opened::Unread), "{swap}");
        }
    }

    #[test]
    fn raw_records_pair_a_meta_with_its_path() {
        let out = b"\n:000000 100644 0 1 A\0.env\0:000000 100644 0 2 A\0a b\0";
        let records = raw_records(out).expect("records");
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].1, "a b");
        assert!(raw_records(b"no meta\0x\0").is_err());
        assert!(raw_records(b":meta").is_err());
    }

    /// A clone of three commits: the first holds `README.md`,
    /// `tehas.toml`, `notes/public.md`, `.env` and, under trees a root
    /// `tehas.toml` leaves out, `secrets/keys.txt` and
    /// `notes/private/plan.md`; the second rewrites both left out files;
    /// the third rewrites the README. The directory and the three
    /// commits, oldest first.
    fn tables_clone(t: &crate::testdir::TestDir) -> (std::path::PathBuf, Vec<String>) {
        let repo = t.join("tables");
        std::fs::create_dir_all(&repo).expect("a directory");
        let put = |rel: &str, text: &str| {
            let p = repo.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        named_git(&repo, &["init", "--quiet", "-b", "main"]);
        put("README.md", "one\n");
        put("notes/public.md", "pub\n");
        put("notes/private/plan.md", "p1\n");
        put("secrets/keys.txt", "k1\n");
        put(".env", "S=1\n");
        put(
            "tehas.toml",
            "[plugin]\nleft-out = [\"secrets\", \"notes/private\"]\n",
        );
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "one"]);
        let first = named_git(&repo, &["rev-parse", "HEAD"]);
        put("secrets/keys.txt", "k2\n");
        put("notes/private/plan.md", "p2\n");
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "two"]);
        let second = named_git(&repo, &["rev-parse", "HEAD"]);
        put("README.md", "two\n");
        named_git(&repo, &["add", "-A"]);
        named_git(&repo, &["commit", "--quiet", "-m", "three"]);
        let third = named_git(&repo, &["rev-parse", "HEAD"]);
        (repo, vec![first, second, third])
    }

    /// The one blob behind a path of one commit, as a hash.
    fn blob_of(clone: &Path, at: &str, path: &str) -> String {
        let out = ask(clone, &["rev-parse", &format!("{at}:{path}")])
            .expect("git answers")
            .expect("the path is there");
        String::from_utf8(out).expect("text").trim().to_string()
    }

    /// A run's commit that names an annotated tag is a full hash and leads
    /// to a commit, and is still not the commit the run reads.
    #[test]
    fn a_runs_commit_that_is_a_tag_is_not_answered_as_the_head() {
        let t = crate::testdir::TestDir::new("gitcall-tag");
        let (clone, at) = tables_clone(&t);
        let run = at[2].as_str();
        named_git(&clone, &["tag", "-a", "-m", "one", "v1", run]);
        let tag = named_git(&clone, &["rev-parse", "v1"]);
        assert_ne!(tag, run, "the tag is an object of its own");
        match respond(&clone, run, &rules(), &Request::Head) {
            Reply::Answer(Answer::Text(head)) => assert_eq!(head, run),
            other => panic!("the commit answered {other:?}"),
        }
        match respond(&clone, &tag, &rules(), &Request::Head) {
            Reply::Failure(ErrorName::Unavailable, _) => {}
            other => panic!("the tag answered {other:?}"),
        }
    }

    /// Git takes a branch name the channel does not, and an origin that
    /// names one as its own is answered unavailable.
    #[test]
    fn a_default_branch_of_no_plain_name_is_unavailable() {
        let t = crate::testdir::TestDir::new("gitcall-branch");
        let (clone, _) = tables_clone(&t);
        let named = |branch: &str| {
            let to = format!("refs/remotes/origin/{branch}");
            named_git(&clone, &["update-ref", &to, "HEAD"]);
            named_git(&clone, &["symbolic-ref", "refs/remotes/origin/HEAD", &to]);
            respond(&clone, SHA, &rules(), &Request::DefaultBranch)
        };
        match named("main") {
            Reply::Answer(Answer::Text(branch)) => assert_eq!(branch, "main"),
            other => panic!("main answered {other:?}"),
        }
        match named("a\"b") {
            Reply::Failure(ErrorName::Unavailable, _) => {}
            other => panic!("a name with a quote answered {other:?}"),
        }
    }

    /// A diff the read takes and one answer cannot carry is refused as too
    /// large, by name, and is never cut.
    #[test]
    fn a_diff_past_one_answer_is_too_large() {
        let t = crate::testdir::TestDir::new("gitcall-large");
        let (clone, at) = tables_clone(&t);
        let line = format!("{}\n", "x".repeat(1023));
        std::fs::write(clone.join("big.txt"), line.repeat(ANSWER_MAX / 1024 + 64)).unwrap();
        named_git(&clone, &["add", "-A"]);
        named_git(&clone, &["commit", "--quiet", "-m", "big"]);
        let run = named_git(&clone, &["rev-parse", "HEAD"]);
        let request = Request::Diff {
            base: at[2].clone(),
            head: run.clone(),
        };
        match respond(&clone, &run, &rules(), &request) {
            Reply::Failure(ErrorName::TooLarge, why) => {
                assert!(why.contains("git.diff: the diff"), "{why}")
            }
            Reply::Failure(name, why) => panic!("{name:?}: {why}"),
            Reply::Answer(_) => panic!("a diff past the cap was answered"),
        }
    }

    #[test]
    fn the_tables_paths_are_absent_from_every_answer_at_every_commit() {
        let t = crate::testdir::TestDir::new("gitcall-tables");
        let (clone, at) = tables_clone(&t);
        let (first, second, run) = (at[0].clone(), at[1].clone(), at[2].clone());
        let rules = crate::plugin::narrow::repository_rules(&clone, &run).expect("the table");
        assert_eq!(
            rules.key(),
            Rules::new(&["secrets".to_string(), "notes/private".to_string()])
                .expect("the same rules")
                .key()
        );
        for rev in [run.as_str(), second.as_str(), first.as_str()] {
            match respond(
                &clone,
                &run,
                &rules,
                &Request::Files {
                    rev: rev.to_string(),
                },
            ) {
                Reply::Answer(Answer::Paths(paths)) => {
                    assert!(paths.iter().any(|p| p == "README.md"), "{rev}: {paths:?}");
                    assert!(paths.iter().any(|p| p == "tehas.toml"), "{rev}: {paths:?}");
                    assert!(
                        paths.iter().any(|p| p == "notes/public.md"),
                        "{rev}: {paths:?}"
                    );
                    assert!(
                        !paths.iter().any(|p| p.starts_with("secrets/")
                            || p.starts_with("notes/private/")
                            || p == ".env"),
                        "{rev}: {paths:?}"
                    );
                }
                other => panic!("git.files at {rev} answered {other:?}"),
            }
        }
        for (path, gone, kept) in [
            ("", "secrets", "notes"),
            ("notes", "notes/private", "notes/public.md"),
        ] {
            let request = Request::Tree {
                rev: "HEAD".into(),
                path: path.into(),
            };
            match respond(&clone, &run, &rules, &request) {
                Reply::Answer(Answer::Tree(entries)) => {
                    let paths: Vec<&str> = entries.iter().map(|e| e.path.as_str()).collect();
                    assert!(!paths.contains(&gone), "git.tree {path:?}: {paths:?}");
                    assert!(paths.contains(&kept), "git.tree {path:?}: {paths:?}");
                }
                other => panic!("git.tree {path:?} answered {other:?}"),
            }
        }
        for path in ["secrets/keys.txt", "notes/private/plan.md"] {
            let request = Request::Show {
                rev: "HEAD".into(),
                path: path.into(),
            };
            match respond(&clone, &run, &rules, &request) {
                Reply::Failure(ErrorName::Refused, _) => {}
                other => panic!("git.show {path} answered {other:?}"),
            }
        }
        let secret = blob_of(&clone, &first, "secrets/keys.txt");
        match respond(&clone, &run, &rules, &Request::Blob { sha: secret }) {
            Reply::Failure(ErrorName::Refused, _) => {}
            other => panic!("git.blob of the secret answered {other:?}"),
        }
        let read_me = blob_of(&clone, &first, "README.md");
        assert!(matches!(
            respond(&clone, &run, &rules, &Request::Blob { sha: read_me }),
            Reply::Answer(_)
        ));
        let request = Request::Diff {
            base: first.clone(),
            head: second.clone(),
        };
        match respond(&clone, &run, &rules, &request) {
            Reply::Answer(Answer::Text(text)) => {
                assert!(text.is_empty(), "the diff of two left out files: {text:?}");
            }
            other => panic!("git.diff of the secret answered {other:?}"),
        }
        let request = Request::Diff {
            base: first.clone(),
            head: run.clone(),
        };
        match respond(&clone, &run, &rules, &request) {
            Reply::Answer(Answer::Text(text)) => {
                assert!(text.contains("README.md"), "{text:?}");
                assert!(
                    !text.contains("secrets") && !text.contains("notes/private"),
                    "{text:?}"
                );
            }
            other => panic!("git.diff to the run answered {other:?}"),
        }
        let request = Request::Log {
            rev: "HEAD".into(),
            path: Some("secrets/keys.txt".into()),
            max: 5,
        };
        match respond(&clone, &run, &rules, &request) {
            Reply::Failure(ErrorName::Refused, _) => {}
            other => panic!("git.log of the secret answered {other:?}"),
        }
        let request = Request::Log {
            rev: "HEAD".into(),
            path: None,
            max: 10,
        };
        match respond(&clone, &run, &rules, &request) {
            Reply::Answer(Answer::Commits(commits)) => {
                for c in &commits {
                    assert!(
                        !c.paths
                            .iter()
                            .any(|p| p.starts_with("secrets/") || p.starts_with("notes/private/")),
                        "{:?}",
                        c.paths
                    );
                }
                assert!(commits
                    .iter()
                    .any(|c| c.paths.iter().any(|p| p == "README.md")));
            }
            other => panic!("git.log answered {other:?}"),
        }
    }
}
