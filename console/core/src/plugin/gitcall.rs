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
//! the clone itself, no config of the host or the system,
//! `safe.directory` the clone alone, no replaced objects, and pinned over
//! the clone's own config: no hook, pager, editor, prompt, credential
//! helper, signature check, file system monitor, attributes file outside
//! the clone, external diff or transport, and no lazy fetch), with no
//! external diff and no text conversion, with literal pathspecs, and
//! with no optional lock, so an answer writes nothing to the clone.
//! `git.status`, the one row that reads the work tree, also turns off
//! every filter driver the clone's config defines, by name, so
//! no clean or process filter runs whatever attributes name it. The laws
//! hold that no program the clone's own config names runs for any row.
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
        // The model row is no git call: one that reached here runs no
        // git.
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
/// which can move while the run reads; the left-out ones never listed. A
/// file the clone does not track is never listed. A run's commit that is
/// no full hash is answered unavailable, one the clone does not hold
/// missing, and neither falls back to HEAD. A clone with no work tree is
/// answered missing: its git directory is not read as one. No filter
/// driver of the clone's config runs: each is turned off by name.
fn status(clone: &Path, run: &str, rules: &Rules) -> Result<Answer, Reply> {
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
    let off = drivers_off(clone)?;
    let mut args: Vec<&str> = off.iter().map(String::as_str).collect();
    args.extend([
        "--no-optional-locks",
        "diff",
        "--no-ext-diff",
        "--no-textconv",
        "--no-relative",
        "--name-status",
        "-z",
        "--no-renames",
        "--ignore-submodules=all",
        &run,
        "--",
    ]);
    let out = ask(clone, &args)?.ok_or_else(no_work_tree)?;
    let fields: Vec<&[u8]> = out.split(|b| *b == 0).collect();
    let fields = match fields.split_last() {
        Some(([], rest)) => rest,
        _ => return Err(unavailable("git.status: git wrote no status")),
    };
    if fields.len() % 2 != 0 {
        return Err(unavailable("git.status: git wrote no status"));
    }
    let mut changes = Vec::new();
    for pair in fields.chunks(2) {
        let Some(&mark) = pair[0].first().filter(|_| !pair[1].is_empty()) else {
            return Err(unavailable("git.status: git wrote no status"));
        };
        let Some(path) = text(pair[1]) else {
            continue;
        };
        let kind = match mark {
            b'A' => ChangeKind::Added,
            b'M' | b'T' => ChangeKind::Modified,
            b'D' => ChangeKind::Deleted,
            b'R' => ChangeKind::Renamed,
            _ => ChangeKind::Other,
        };
        if shown(rules, path) {
            changes.push(Change {
                path: path.to_string(),
                kind,
            });
        }
    }
    Ok(Answer::Changes(changes))
}

/// The `-c` settings that turn off every filter driver the clone's
/// config defines, an included file's too: an attribute of any
/// source names a driver only by the name config gives it, and a `-c`
/// wins over every file. A name git cannot be given in a `-c` (one with
/// a `=`, or not UTF-8) is refused, and so is a config git cannot list.
fn drivers_off(clone: &Path) -> Result<Vec<String>, Reply> {
    let listed = ask(clone, &["config", "--list", "--name-only", "-z"])?
        .ok_or_else(|| unavailable("git.status: git could not read the clone's config"))?;
    let mut off = Vec::new();
    let refused =
        || unavailable("git.status: the clone's config names a filter git cannot turn off");
    for key in listed.split(|b| *b == 0) {
        let Some(rest) = key.strip_prefix(b"filter.") else {
            continue;
        };
        let Some((name, _)) = text(rest).and_then(|rest| rest.rsplit_once('.')) else {
            return Err(refused());
        };
        if name.contains('=') {
            return Err(refused());
        }
        for (var, value) in [
            ("clean", ""),
            ("smudge", ""),
            ("process", ""),
            ("required", "false"),
        ] {
            let set = format!("filter.{name}.{var}={value}");
            if !off.contains(&set) {
                off.extend(["-c".to_string(), set]);
            }
        }
    }
    Ok(off)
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
    fn raw_records_pair_a_meta_with_its_path() {
        let out = b"\n:000000 100644 0 1 A\0.env\0:000000 100644 0 2 A\0a b\0";
        let records = raw_records(out).expect("records");
        assert_eq!(records.len(), 2);
        assert_eq!(records[1].1, "a b");
        assert!(raw_records(b"no meta\0x\0").is_err());
        assert!(raw_records(b":meta").is_err());
    }
}
