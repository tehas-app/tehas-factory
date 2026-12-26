//! release-notes: the text of a release's page, from CHANGELOG.md.
//! scripts/release-notes.sh execs it; its header is the usage and the exit
//! statuses, and `--help` prints it.
//!
//! A tag with a section of its own gets that section. A release vX.Y.Z
//! without one gets nothing: scripts/tag-release.sh names the section in its
//! changelog pull request, so a release without one was tagged by hand. A
//! prerelease without one gets what is new since the tag before it: the items
//! of Unreleased at the tag that Unreleased at the previous tag did not have,
//! both read with git. Never the whole Unreleased section: it holds every
//! prerelease's changes since the last release, and grows with each.
//!
//! The page of a tag is short: one over [`PAGE_MAX_BYTES`] is its Adopter
//! action, whole, its known issues when they fit beside it, and a line that
//! names the changelog at the tag.

use crate::changelog::{collect, list, Refusal};
use crate::tag::section;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tehas_core::version::{self, Stage};

/// The arguments of the task: the name and the changelog, `-` for stdin.
#[derive(Debug, PartialEq)]
pub struct Args {
    pub name: String,
    pub file: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Parsed {
    Help,
    Run(Args),
}

pub const USAGE: &str = "usage: release-notes.sh <tag> [<file>]";

/// The arguments; an error ends 64.
pub fn parse(args: &[String]) -> Result<Parsed, String> {
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        return Ok(Parsed::Help);
    }
    let (name, file) = match args {
        [name] => (name, None),
        [name, file] => (name, Some(file.clone())),
        _ => return Err(USAGE.into()),
    };
    if !version::is_tag(name) && name != "Unreleased" {
        return Err(format!(
            "the tag must be vX.Y.Z, vX.Y.Z-alpha.N, -beta.N, -rc.N or Unreleased, got: {name}"
        ));
    }
    Ok(Parsed::Run(Args {
        name: name.clone(),
        file,
    }))
}

/// The order of tags: by version, a prerelease before its release, alpha
/// before beta before rc, N as a number. None for a name that is no tag.
pub fn key(tag: &str) -> Option<(u64, u64, u64, u8, u64)> {
    if !version::is_tag(tag) {
        return None;
    }
    let (base, rank, n) = match version::prerelease(tag) {
        Some((base, stage, n)) => {
            let rank = match stage {
                Stage::Alpha => 0,
                Stage::Beta => 1,
                Stage::Rc => 2,
            };
            (base, rank, n.parse().ok()?)
        }
        None => (tag, 3, 0),
    };
    let mut p = base[1..].split('.').map(|p| p.parse::<u64>().ok());
    Some((p.next()??, p.next()??, p.next()??, rank, n))
}

/// The tag before `tag`: the highest among `ancestors` (the tags its commit
/// reaches) that sorts below it.
pub fn previous<'a>(tag: &str, ancestors: &[&'a str]) -> Option<&'a str> {
    let at = key(tag)?;
    ancestors
        .iter()
        .filter_map(|t| key(t).map(|k| (k, *t)))
        .filter(|(k, _)| *k < at)
        .max()
        .map(|(_, t)| t)
}

/// A `### ` heading of a section and its items, in order. The lines before
/// the first heading have the heading "".
#[derive(Debug, PartialEq)]
pub struct Block {
    pub heading: String,
    pub items: Vec<String>,
}

const ACTION: &str = "### Adopter action";
const KNOWN: &str = "### Known issues";

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// The fence a line opens: its character and length.
fn fence(line: &str) -> Option<(char, usize)> {
    let rest = line.trim_start();
    let c = rest.chars().next().filter(|c| *c == '`' || *c == '~')?;
    let n = rest.len() - rest.trim_start_matches(c).len();
    (n >= 3).then_some((c, n))
}

/// The items of a section. Under "### Adopter action" an item is a
/// paragraph; under any other heading it is a bullet with its continuation
/// lines. A line that is indented, or in a fenced code block, continues the
/// item it follows, blank lines between included. A lone "None." is no item.
pub fn blocks(section: &str) -> Vec<Block> {
    let mut out = vec![Block {
        heading: String::new(),
        items: Vec::new(),
    }];
    let mut cur: Vec<&str> = Vec::new();
    let mut blanks = 0;
    let mut open: Option<(char, usize)> = None;
    let flush = |cur: &mut Vec<&str>, out: &mut Vec<Block>| {
        let block = out.last_mut().expect("a block");
        let text = item_text(cur);
        if !text.is_empty() && !(block.heading == ACTION && text == "None.") {
            block.items.push(text);
        }
        cur.clear();
    };
    for line in section.lines() {
        if open.is_some() {
            cur.extend(std::iter::repeat_n("", blanks));
            blanks = 0;
            cur.push(line);
            open = block_after(open, line);
            continue;
        }
        if line.starts_with("### ") {
            flush(&mut cur, &mut out);
            out.push(Block {
                heading: line.trim_end().to_string(),
                items: Vec::new(),
            });
            blanks = 0;
            continue;
        }
        if blank(line) {
            blanks += 1;
            continue;
        }
        let indented = line.starts_with([' ', '\t']);
        let bullet = line.starts_with("- ") || line.starts_with("* ");
        let action = out.last().is_some_and(|b| b.heading == ACTION);
        let starts = !indented && (blanks > 0 || (bullet && !action));
        if cur.is_empty() || starts {
            flush(&mut cur, &mut out);
        } else {
            cur.extend(std::iter::repeat_n("", blanks));
        }
        blanks = 0;
        cur.push(line);
        open = block_after(None, line);
    }
    flush(&mut cur, &mut out);
    out
}

/// An item's lines, each without trailing space: what two versions of a
/// changelog are compared by.
fn item_text(lines: &[&str]) -> String {
    let v: Vec<&str> = lines.iter().map(|l| l.trim_end()).collect();
    v.join("\n").trim_matches('\n').to_string()
}

/// The page of a prerelease: the items of `now` (its Unreleased section)
/// that `before` (Unreleased at the previous tag) did not have, under their
/// headings in order, empty headings left out, and "None." under an Adopter
/// action with nothing new. The first line names the tag before.
pub fn delta(now: &str, before: &str, since: &str) -> String {
    let old: HashSet<String> = blocks(before).into_iter().flat_map(|b| b.items).collect();
    let mut parts = vec![format!("New since {since}.")];
    let mut action = false;
    for b in blocks(now) {
        let new: Vec<&String> = b.items.iter().filter(|i| !old.contains(*i)).collect();
        let is_action = b.heading == ACTION;
        action |= is_action;
        if new.is_empty() && !is_action {
            continue;
        }
        if !b.heading.is_empty() {
            parts.push(b.heading.clone());
        }
        if new.is_empty() {
            parts.push("None.".into());
            continue;
        }
        let bullet = |i: &str| i.starts_with("- ") || i.starts_with("* ");
        let mut body = String::new();
        for (k, item) in new.iter().enumerate() {
            if k > 0 {
                let list = !is_action && bullet(item) && bullet(new[k - 1]);
                body += if list { "\n" } else { "\n\n" };
            }
            body += item;
        }
        parts.push(body);
    }
    if !action {
        parts.push(ACTION.into());
        parts.push("None.".into());
    }
    let links = targets(now, &parts.join("\n\n"));
    parts.extend(links);
    parts.join("\n\n")
}

/// The most bytes the page of a tag has, unless its Adopter action alone is
/// longer.
pub const PAGE_MAX_BYTES: usize = 12_000;

/// The text under each `heading` of a section, as it stands there, below one
/// heading; None when there is none. Only a code block that opened under the
/// heading hides a "### " line, so a block left open never cuts an action.
fn under(section: &str, heading: &str) -> Option<String> {
    let mut found: Vec<Vec<&str>> = Vec::new();
    let mut inside = false;
    let mut open: Option<(char, usize)> = None;
    for line in section.lines() {
        if open.is_none() && line.starts_with("### ") {
            inside = line.trim_end() == heading;
            if inside {
                found.push(Vec::new());
            }
            continue;
        }
        if !inside {
            continue;
        }
        open = block_after(open, line);
        found.last_mut().expect("a heading").push(line);
    }
    let mut parts = vec![heading.to_string()];
    let texts = found.iter().map(|lines| lines.join("\n"));
    parts.extend(texts.map(|t| t.trim_matches('\n').to_string()));
    parts.retain(|text| !text.is_empty());
    (parts.len() > 1).then(|| parts.join("\n\n"))
}

/// The code block that is open after `line`, when `open` was before it. Only a
/// line of the fence alone closes one, and a line that ends its own backquotes
/// opens none.
fn block_after(open: Option<(char, usize)>, line: &str) -> Option<(char, usize)> {
    let Some((c, n)) = fence(line) else {
        return open;
    };
    let after = line.trim().trim_start_matches(c);
    match open {
        Some((d, m)) if c == d && n >= m && after.is_empty() => None,
        None if c == '~' || !after.contains(c) => Some((c, n)),
        still => still,
    }
}

/// Which lines of a section are in a code block, its fences too. A block that
/// is left open hides nothing. It would run on to the end of the section, or to
/// the fence of a later block and show that one's lines as headings: so once one
/// is open at the end, no line is in a block, and a fence with a word after it,
/// "```sh", begins a block of its own.
fn in_blocks(section: &str) -> Vec<bool> {
    let lines: Vec<&str> = section.lines().collect();
    let mut hidden = vec![false; lines.len()];
    let mut open: Option<((char, usize), usize)> = None;
    for (i, line) in lines.iter().enumerate() {
        let begun = block_after(None, line);
        open = match open {
            None => begun.map(|f| (f, i)),
            Some((f, from)) if block_after(Some(f), line).is_none() => {
                hidden[from..=i].fill(true);
                None
            }
            Some(((c, n), _)) if begun.is_some_and(|(d, m)| c == d && m >= n) => {
                begun.map(|f| (f, i))
            }
            still => still,
        };
    }
    if open.is_some() {
        hidden.fill(false);
    }
    hidden
}

/// The name of the target that a line gives, "[name]: where", as it is compared.
fn target(line: &str) -> Option<String> {
    let rest = line.trim_start().strip_prefix('[')?;
    let (name, _) = rest.split_once("]:")?;
    (!name.is_empty() && !name.contains(['[', ']'])).then(|| name.to_lowercase())
}

/// The lines of `whole` that give the target of a link in `text` which `text`
/// itself does not: without them the link is no link there.
fn targets(whole: &str, text: &str) -> Option<String> {
    let given: HashSet<String> = text.lines().filter_map(target).collect();
    let text = text.to_lowercase();
    let mut seen = HashSet::new();
    let lines = whole.lines().filter(|line| {
        target(line).is_some_and(|name| {
            !given.contains(&name) && text.contains(&format!("[{name}]")) && seen.insert(name)
        })
    });
    let lines: Vec<&str> = lines.map(str::trim).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// The first heading of a section that has "adopter" in it, in any case, and is
/// not exactly "### Adopter action": what stands under it would be left off a
/// short page. A line that begins with "#" counts whatever its depth, and so
/// does one that is underlined; a line in a code block does not ([`in_blocks`]).
pub fn misnamed(section: &str) -> Option<&str> {
    let hidden = in_blocks(section);
    let mut lines = section.lines().zip(hidden).peekable();
    while let Some((line, hidden)) = lines.next() {
        if hidden || line.trim_end() == ACTION {
            continue;
        }
        let underlined = lines.peek().is_some_and(|(next, _)| {
            let next = next.trim();
            !next.is_empty() && (next.chars().all(|c| c == '=') || next.chars().all(|c| c == '-'))
        });
        let heading = line.trim_start().starts_with('#') || underlined;
        if heading && line.to_lowercase().contains("adopter") {
            return Some(line.trim());
        }
    }
    None
}

/// Why a section with the heading `line` makes no page.
pub fn misnamed_why(line: &str) -> String {
    format!("the heading \"{line}\": an Adopter action stands under \"{ACTION}\", written exactly so, or it could be left off the page")
}

/// The page of `tag` whose whole text is `full`: that text, or when it is too
/// long the Adopter action, never cut, the known issues when the page keeps
/// within the limit with them, the targets of their links that stand elsewhere
/// in the text, and where the full notes are.
pub fn page(full: String, tag: &str) -> String {
    if full.len() <= PAGE_MAX_BYTES {
        return full;
    }
    let action = under(&full, ACTION);
    let known = under(&full, KNOWN);
    let with = |known: Option<&str>, says: &str| {
        let link = format!(
            "The full notes of {tag}{says} are in https://github.com/{}/blob/{tag}/CHANGELOG.md",
            tehas_core::release::pinned_repo()
        );
        let kept: Vec<&str> = [action.as_deref(), known].into_iter().flatten().collect();
        let links = targets(&full, &kept.join("\n\n"));
        let parts = kept
            .into_iter()
            .chain(links.as_deref())
            .chain([link.as_str()]);
        parts.collect::<Vec<_>>().join("\n\n")
    };
    let Some(known) = known else {
        return with(None, "");
    };
    let page = with(Some(&known), "");
    if page.len() <= PAGE_MAX_BYTES {
        return page;
    }
    with(None, ", with the known issues,")
}

/// Whether a page is an Adopter action and nothing beside it but the line that
/// `page` ends it with: then only the action can make it long.
pub fn action_alone(page: &str) -> bool {
    under(page, ACTION).as_deref() == Some(page)
}

/// Why a page cannot be made: said after "release-notes: ", exit 1.
#[derive(Debug, PartialEq)]
pub struct Fail(pub String);

/// What git says in `dir`, None when it fails.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let o = Command::new("git")
        .current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    o.status
        .success()
        .then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// The tag before `tag` in the repository at `dir`, None when it has none.
pub fn previous_tag(dir: &Path, tag: &str) -> Result<Option<String>, Fail> {
    let merged = git(dir, &["tag", "--list", "v*", "--merged", tag])
        .ok_or_else(|| Fail(format!("cannot list the tags {tag} reaches")))?;
    let tags: Vec<&str> = merged.lines().collect();
    Ok(previous(tag, &tags).map(str::to_string))
}

/// The Unreleased section of the changelog `name` (a path git reads from
/// `dir`, such as ./CHANGELOG.md) at `rev`.
fn unreleased_at(dir: &Path, rev: &str, name: &str) -> Result<String, Fail> {
    let text = git(dir, &["show", &format!("{rev}:{name}")])
        .ok_or_else(|| Fail(format!("cannot read {name} at {rev}")))?;
    section(&text, "Unreleased")
        .ok_or_else(|| Fail(format!("{name} at {rev} has no Unreleased section")))
}

/// What is new in the prerelease `tag` since the tag before it, read with
/// git from the repository at `dir`, the changelog being `name` there.
pub fn since_previous(dir: &Path, tag: &str, name: &str) -> Result<String, Fail> {
    let now = unreleased_at(dir, tag, name)?;
    let before = match previous_tag(dir, tag)? {
        Some(prev) => {
            let text = unreleased_at(dir, &prev, name)?;
            Some((prev, text))
        }
        None => None,
    };
    Ok(new_since(&now, before.as_ref()))
}

/// What `now` has that Unreleased at the tag before, named with its text, did
/// not; everything when there is no tag before.
pub fn new_since(now: &str, before: Option<&(String, String)>) -> String {
    match before {
        Some((tag, text)) => delta(now, text, tag),
        None => delta(now, "", "the start"),
    }
}

/// What is printed for `a`: the page of a tag, or Unreleased whole. `default`
/// is the changelog when no file is given.
pub fn notes(a: &Args, default: &Path) -> Result<String, Fail> {
    let full = whole(a, default)?;
    if let Some(line) = misnamed(&full) {
        let why = misnamed_why(line);
        return Err(Fail(format!("the notes of {} have {why}", a.name)));
    }
    Ok(if a.name == "Unreleased" {
        full
    } else {
        page(full, &a.name)
    })
}

/// The whole text for `a`, however long.
fn whole(a: &Args, default: &Path) -> Result<String, Fail> {
    let stdin = a.file.as_deref() == Some("-");
    let file = a
        .file
        .as_ref()
        .map_or_else(|| default.to_path_buf(), PathBuf::from);
    let (where_, text) = if stdin {
        let mut t = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)
            .map_err(|_| Fail("cannot read standard input".into()))?;
        ("standard input".to_string(), t)
    } else {
        let t = std::fs::read_to_string(&file)
            .map_err(|_| Fail(format!("cannot read {}", file.display())))?;
        (file.display().to_string(), t)
    };
    let dir = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let text = if a.name == "Unreleased" && !stdin {
        with_fragments(&text, &dir)?
    } else {
        text
    };
    if let Some(s) = section(&text, &a.name) {
        return Ok(s);
    }
    let missing = format!("no section for {} in {where_}", a.name);
    if !version::is_prerelease(&a.name) {
        let fix = if a.name == "Unreleased" {
            String::new()
        } else {
            format!(
                "; a release's page is its own section, \"## {} (YYYY-MM-DD)\", which scripts/tag-release.sh names in its changelog pull request",
                a.name
            )
        };
        return Err(Fail(format!("{missing}{fix}")));
    }
    if stdin {
        return Err(Fail(format!(
            "{missing}, and what is new since the tag before it is read with git, not from standard input"
        )));
    }
    let name = format!(
        "./{}",
        file.file_name().unwrap_or_default().to_string_lossy()
    );
    since_previous(&dir, &a.name, &name).map_err(|Fail(m)| {
        Fail(format!(
            "{missing}, and what is new since the tag before it cannot be made: {m}"
        ))
    })
}

/// The changelog with the fragments of changelog.d/ in `dir` collected into
/// its Unreleased section.
fn with_fragments(text: &str, dir: &Path) -> Result<String, Fail> {
    let paths = list(&dir.join("changelog.d")).map_err(Fail)?;
    let mut fragments = Vec::new();
    for (name, path) in paths {
        let t = std::fs::read_to_string(&path).map_err(|_| Fail(format!("cannot read {name}")))?;
        fragments.push((name, t));
    }
    if fragments.is_empty() {
        return Ok(text.to_string());
    }
    match collect(text, "Unreleased", &fragments) {
        Ok(t) => Ok(t),
        Err(Refusal::NoSection) => Ok(text.to_string()),
        Err(Refusal::Fragment(m)) => Err(Fail(m)),
    }
}

/// The task: prints the page, says a failure; the exit status.
pub fn run(a: &Args, default: &Path) -> u8 {
    match notes(a, default) {
        Ok(s) => {
            if a.name != "Unreleased" && s.len() > PAGE_MAX_BYTES {
                eprintln!(
                    "release-notes: the page of {} is {} bytes, over {PAGE_MAX_BYTES}: its Adopter action is never cut",
                    a.name,
                    s.len()
                );
            }
            if !s.is_empty() {
                tehas_core::outln!("{s}");
            }
            0
        }
        Err(Fail(m)) => {
            eprintln!("release-notes: {m}");
            1
        }
    }
}

#[cfg(test)]
mod tests;
