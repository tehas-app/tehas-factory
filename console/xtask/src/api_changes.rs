//! api-changes: whether the release of a tag keeps the public names of the
//! release before it (tehas-standard std5, contracts C3 and C15). The release
//! workflow runs it before anything is built.
//!
//! The release before is the nearest older published one of the same X.Y: a
//! tag that was stopped is none, so the next one still answers for the names
//! it lost. The workflow asks the code host which releases are published and
//! hands their names over in a file; the task itself has no network.
//!
//! It is never one of another minor: api/surface-X.Y.txt holds only the names
//! X.Y adds, so the lists of two minors do not compare. The comparison is the
//! standard's own tool, scripts/api_changes.py, a copy pinned in
//! .tehas/tehas.toml. A vX.Y.0 or a prerelease of it may only add; a patch
//! changes nothing. The kind is given as such: the tool's `--to` lets a
//! vX.0.0 remove a name between two of its prereleases, which C15 does not.
//!
//! The first published release of a minor has none of its own before it. It is
//! held to the last published final before it instead: each public name that is
//! gone since then is named, and stops the release unless the tag's section of
//! CHANGELOG.md says it ([`said`]).
//!
//! A release is held to its api/requires.json here too, for the same workflow
//! step runs before anything is built ([`requires`]), and a patch to what an
//! industry of its minor relies on ([`relied`]).

use crate::notes;
use crate::relied;
use crate::requires;
use crate::tag::section;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

pub const USAGE: &str = "xtask: usage: xtask api-changes <tag> [--published <file>]";

const NOT_LOOKED_UP: &str =
    "Compared with the nearest older tag; not looked up which releases are published.\n\n";

/// The name `tag` is compared with: the nearest older one of its X.Y.
pub fn before<'a>(tag: &str, tags: &[&'a str]) -> Option<&'a str> {
    let minor = |t: &str| notes::key(t).map(|(x, y, ..)| (x, y));
    let of = minor(tag)?;
    let same: Vec<&str> = tags
        .iter()
        .copied()
        .filter(|t| minor(t) == Some(of))
        .collect();
    notes::previous(tag, &same)
}

/// Whether `list` is whole: a name on each line, and the last line ended. The
/// repository has releases, so an empty list is no answer.
fn whole(list: &str) -> bool {
    let name = |l: &str| !l.is_empty() && !l.contains(char::is_whitespace);
    list.ends_with('\n') && list.lines().all(name)
}

/// What the task prints for `tag` in the checkout `root`, and its status:
/// that of the names ([`compared`]), 1 when the release does not say rightly
/// which industry it needs or, a patch, changes what one relies on, and 2 when
/// that cannot be read.
pub fn check(root: &Path, tag: &str, published: Option<&str>) -> (u8, String) {
    let (code, text) = compared(root, tag, published);
    if code == 2 {
        return (code, text);
    }
    if let Some(gone) = published.and_then(|list| without_tag(root, tag, list)) {
        eprintln!(
            "api-changes: {gone} is published and this checkout has no tag of it: fetch the tags"
        );
        return (2, String::new());
    }
    let rev = format!("refs/tags/{tag}");
    let said = requires::held_at(root, tag, &rev).and_then(|_| relied::held_at(root, tag, &rev));
    match said {
        Ok(told) if told.is_empty() => (code, text),
        Ok(told) => (code, format!("{text}\n- {}\n", told.join("\n- "))),
        Err(why) => {
            eprintln!("api-changes: {why}");
            match why {
                requires::No::Unread(_) => (2, String::new()),
                requires::No::Refused(why) => (1, format!("{text}\n**not allowed:** {why}\n")),
            }
        }
    }
}

/// A final of the minor of `tag` before it that `published` names and that has no
/// tag here: what an industry carries of it cannot be looked up.
fn without_tag<'a>(root: &Path, tag: &str, published: &'a str) -> Option<&'a str> {
    let (x, y, z, ..) = notes::key(tag)?;
    let tags = notes::git(root, &["tag", "--list", "v*"]).unwrap_or_default();
    published.lines().find(|t| {
        let before =
            notes::key(t).is_some_and(|(a, b, c, stage, _)| (a, b, stage) == (x, y, 3) && c < z);
        before && !tags.lines().any(|have| have == *t)
    })
}

/// What is said of the public names of `tag`, and the status:
/// 0 nothing forbidden or nothing before it, 1 a public name is not kept, 2
/// the list, git or the tool cannot say. `published` is the names of the
/// published releases, one a line; without it any older tag counts, and the
/// first line says so. A published name whose tag is not here is a 2.
fn compared(root: &Path, tag: &str, published: Option<&str>) -> (u8, String) {
    let unread = |why: String| {
        eprintln!("api-changes: {why}");
        (2, String::new())
    };
    let Some(listed) = notes::git(root, &["tag", "--list", "v*"]) else {
        return unread(format!("cannot list the tags of {}", root.display()));
    };
    let tags: Vec<&str> = listed.lines().collect();
    let Some((x, y, z, ..)) = notes::key(tag).filter(|_| tags.contains(&tag)) else {
        return unread(format!("{tag} is no release tag of {}", root.display()));
    };
    let (note, what, names) = match published {
        Some(list) if whole(list) => ("", "published release", list.lines().collect()),
        Some(_) => return unread("the list of published releases is empty or cut".into()),
        None => (NOT_LOOKED_UP, "tag", tags),
    };
    let Some(prev) = before(tag, &names) else {
        let line = format!("{tag} has no older {what} of v{x}.{y}: ");
        let final_before = |t: &&&str| {
            notes::key(t).is_some_and(|(a, b, _, stage, _)| (a, b) < (x, y) && stage == 3)
        };
        let Some(last) = names
            .iter()
            .filter(final_before)
            .max_by_key(|t| notes::key(t))
        else {
            return (0, format!("{note}{line}no API changes to compare.\n"));
        };
        return match first(root, tag, last) {
            Ok((code, text)) => (
                code,
                format!("{note}{line}its public names are held to those of {last}.\n{text}"),
            ),
            Err(why) => unread(format!("{last} and {tag} could not be compared: {why}")),
        };
    };
    let ran = Command::new("python3")
        .current_dir(root)
        .args(["-I", "scripts/api_changes.py", "--strict"])
        .args(["--base", &format!("refs/tags/{prev}")])
        .args(["--head", &format!("refs/tags/{tag}")])
        .args(["--kind", if z == 0 { "minor" } else { "patch" }])
        .args(["--title", &format!("API changes in {tag} since {prev}")])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output();
    let o = match ran {
        Ok(o) => o,
        Err(e) => return unread(format!("cannot run python3: {e}")),
    };
    let text = String::from_utf8_lossy(&o.stdout);
    match o.status.code() {
        Some(0) => (0, format!("{note}{text}")),
        Some(1) if !text.is_empty() => {
            eprintln!("api-changes: {tag} does not keep the public names of {prev}; each is marked \"not allowed\" in the list");
            (1, format!("{note}{text}"))
        }
        _ => unread(format!("{prev} and {tag} could not be compared")),
    }
}

/// The public names of a commit as its lists have them: the lines of every
/// api/surface-X.Y.txt, and the names of every api/frozen-<major>.x.txt, which
/// the product no longer has, each with its why.
struct Names {
    surface: BTreeSet<String>,
    frozen: BTreeMap<String, String>,
}

fn names_of(root: &Path, rev: &str) -> Result<Names, String> {
    let git =
        |args: &[&str]| notes::git(root, args).ok_or(format!("git cannot read api/ at {rev}"));
    let mut names = Names {
        surface: BTreeSet::new(),
        frozen: BTreeMap::new(),
    };
    for file in git(&["ls-tree", "--name-only", rev, "api/"])?.lines() {
        let list = file.strip_suffix(".txt").unwrap_or_default();
        let frozen = list.starts_with("api/frozen-") && list.ends_with(".x");
        if !frozen && !list.starts_with("api/surface-") {
            continue;
        }
        let text = git(&["show", &format!("{rev}:{file}")])?;
        for row in text
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (name, why) = row.split_once('\t').unwrap_or((row, ""));
            if frozen {
                names.frozen.insert(name.to_string(), why.to_string());
            } else {
                names.surface.insert(row.to_string());
            }
        }
    }
    Ok(names)
}

/// The commands and flags that are public at `last` and not at `tag`, by the
/// standard's tool, in the words of the lists.
fn commands_gone(root: &Path, tag: &str, last: &str) -> Result<Vec<String>, String> {
    let o = Command::new("python3")
        .current_dir(root)
        .args(["-I", "scripts/api_changes.py", "--format", "json"])
        .args(["--base", &format!("refs/tags/{last}")])
        .args(["--head", &format!("refs/tags/{tag}")])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cannot run python3: {e}"))?;
    let told: Option<serde_json::Value> = serde_json::from_slice(&o.stdout).ok();
    let told = told.filter(|_| o.status.success());
    let changes = told.as_ref().and_then(|t| t["changes"].as_array());
    let changes = changes.ok_or("scripts/api_changes.py gave no list")?;
    let gone = changes
        .iter()
        .filter(|c| c["where"] == "commands" && c["what"] == "removed")
        .map(|c| {
            let flag = c["detail"].as_str().is_some_and(|d| d.starts_with("flag"));
            let kind = if flag { "flag" } else { "command" };
            format!("{kind} {}", c["name"].as_str().unwrap_or_default())
        });
    Ok(gone.collect())
}

/// Whether the changelog's `section` says that `name` goes, a line of the lists
/// such as `command top`: a line of it has each word of the name, but for the
/// words of its kind, in a code span of its own. A span has a word when it
/// begins with it and nothing that could be a longer name follows; a command
/// and its flags stand there as they are typed. What the line says of the name
/// is not read.
fn said(section: &str, name: &str) -> bool {
    let (kind, rest) = name.split_once(' ').unwrap_or(("", name));
    let words: Vec<String> = match kind {
        "command" => vec![format!("tehas {rest}")],
        "flag" => {
            let (command, flag) = rest.rsplit_once(' ').unwrap_or(("", rest));
            vec![format!("tehas {command}"), flag.to_string()]
        }
        _ => rest
            .split(' ')
            .filter(|w| !["arg", "answer"].contains(w))
            .map(str::to_string)
            .collect(),
    };
    let ends = |after: &str| {
        let typed = [" -", " <", " ["].iter().any(|n| after.starts_with(n));
        after.is_empty() || typed || after.starts_with('=')
    };
    let has = |span: &str, word: &str| {
        span.strip_prefix(word).is_some_and(ends)
            || (word.starts_with("--")
                && span
                    .split(' ')
                    .any(|w| w.strip_prefix(word).is_some_and(ends)))
    };
    section.lines().any(|line| {
        let spans: Vec<&str> = line.split('`').skip(1).step_by(2).collect();
        words.iter().all(|w| spans.iter().any(|s| has(s, w)))
    })
}

/// The first published release `tag` of a minor against `last`, the last
/// published final before it: every public name that is gone, and 1 when the
/// changelog does not say one of them.
fn first(root: &Path, tag: &str, last: &str) -> Result<(u8, String), String> {
    let (rev, base) = (format!("refs/tags/{tag}"), format!("refs/tags/{last}"));
    let (now, was) = (names_of(root, &rev)?, names_of(root, &base)?);
    // Why each is gone. A name on the frozen list is no longer the product's,
    // and one on no list any more is lost without a word.
    let mut gone: BTreeMap<String, &str> = BTreeMap::new();
    for name in commands_gone(root, tag, last)? {
        gone.insert(name, "no public command or flag any more");
    }
    for name in now.frozen.keys().filter(|n| !was.frozen.contains_key(*n)) {
        gone.insert(
            name.clone(),
            "new on the frozen list: the name stays and does its work no more",
        );
    }
    for name in was.surface.iter().filter(|n| !now.surface.contains(*n)) {
        gone.insert(name.clone(), "in no list of public names any more");
    }
    for name in was.frozen.keys().filter(|n| !now.frozen.contains_key(*n)) {
        gone.insert(name.clone(), "taken off the frozen list");
    }
    let log = notes::git(root, &["show", &format!("{rev}:CHANGELOG.md")])
        .ok_or(format!("{tag} has no CHANGELOG.md"))?;
    let (at, text) = [tag, "Unreleased"]
        .into_iter()
        .find_map(|name| section(&log, name).map(|text| (name, text)))
        .ok_or(format!(
            "CHANGELOG.md has no section for {tag} or Unreleased"
        ))?;
    // The flag of a command that goes goes with it.
    let with_it = |name: &str| {
        let command = name.strip_prefix("flag ").and_then(|f| f.rsplit_once(' '));
        command
            .map(|(c, _)| format!("command {c}"))
            .filter(|c| gone.contains_key(c))
    };
    let mut out = format!("\n## Public names that are gone in {tag} since {last}\n\n");
    let mut unsaid = 0;
    for (name, why) in &gone {
        let told = said(&text, name) || with_it(name).is_some_and(|c| said(&text, &c));
        out += &format!("- `{name}`: {why}");
        if told {
            out += "; the changelog says it\n";
        } else {
            unsaid += 1;
            out += &format!(" **not said in the {at} section of CHANGELOG.md**\n");
            eprintln!("api-changes: {name} is gone since {last} ({why}), and the {at} section of CHANGELOG.md does not say it: write a line on it under \"### Changes\", in a file of changelog.d/, with the name in backquotes as a person types it, and tag the next version");
        }
    }
    if gone.is_empty() {
        out += "None.\n";
    }
    for (name, why) in &now.frozen {
        if was.frozen.get(name).is_some_and(|old| old != why) {
            out += &format!("- `{name}` stays on the frozen list with other words\n");
        }
    }
    Ok((u8::from(unsaid > 0), out))
}

/// `api-changes <tag> [--published <file>]`, in the checkout it is run in.
pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (tag, file) = match args[..] {
        ["-h" | "--help"] => {
            tehas_core::outln!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [tag] if notes::key(tag).is_some() => (tag, None),
        [tag, "--published", file] if notes::key(tag).is_some() => (tag, Some(file)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(64);
        }
    };
    let list = match file.map(std::fs::read_to_string).transpose() {
        Ok(list) => list,
        Err(e) => {
            eprintln!("api-changes: cannot read the list of published releases: {e}");
            return ExitCode::from(2);
        }
    };
    let (code, text) = check(Path::new("."), tag, list.as_deref());
    tehas_core::out!("{text}");
    ExitCode::from(code)
}

#[cfg(test)]
mod tests;
