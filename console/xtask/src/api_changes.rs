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

use crate::notes;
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
/// 0 nothing forbidden or nothing before it, 1 a public name is not kept, 2
/// the list, git or the tool cannot say. `published` is the names of the
/// published releases, one a line; without it any older tag counts, and the
/// first line says so. A published name whose tag is not here is a 2.
pub fn check(root: &Path, tag: &str, published: Option<&str>) -> (u8, String) {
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
        let line = format!("{tag} has no older {what} of v{x}.{y}: no API changes to compare.\n");
        return (0, format!("{note}{line}"));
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
