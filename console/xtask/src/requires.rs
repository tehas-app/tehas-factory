//! requires: api/requires.json, the lowest industry that a release needs
//! (tehas-app/tehas-factory#6073). An industry reads it out of the package
//! before it drains a factory, so a release without it, or with one that
//! says the wrong thing, is neither tagged nor built.

use crate::notes;
use serde::Deserialize;
use std::path::Path;

pub const FILE: &str = "api/requires.json";

/// The first minor whose releases hold the file, and the list of [`crate::relied`].
pub const SINCE: (u64, u64) = (2, 4);
/// What an industry reads of the file at the most.
const MOST: usize = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Requires {
    api: u64,
    industry: String,
}

/// The industry that the text of the file names, one way to write each.
fn industry(text: &str) -> Result<String, String> {
    if text.len() > MOST {
        return Err(format!("{FILE} is over {MOST} bytes"));
    }
    let read: Requires = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
    if read.api != 1 {
        return Err(format!("{FILE}: its api is {} and not 1", read.api));
    }
    let numbers = read.industry.trim_start_matches('v').split(['.', '-']);
    let zero_first = |n: &str| n.len() > 1 && n.starts_with('0');
    if notes::key(&read.industry).is_none() || numbers.into_iter().any(zero_first) {
        return Err(format!("{FILE}: {:?} is no release tag", read.industry));
    }
    Ok(read.industry)
}

/// The industry that the release `tag` needs, by the `text` of its file, and
/// for a patch `first`, the text that vX.Y.0 had. None: `tag` is of a minor
/// from before the file. Err: why it is no release.
pub fn held(tag: &str, text: Option<&str>, first: Option<&str>) -> Result<Option<String>, String> {
    let (x, y, z, stage, _) = notes::key(tag).ok_or(format!("{tag} is no release tag"))?;
    if (x, y) < SINCE {
        return Ok(None);
    }
    let named = industry(text.ok_or(format!("{tag} has no {FILE}"))?)?;
    let of = |t: &str| notes::key(t).expect("industry() gives a tag");
    let (a, b, _, named_stage, _) = of(&named);
    if (a, b) != (x, y) {
        return Err(format!(
            "{FILE} names industry {named}, and a release of v{x}.{y} needs one of v{x}.{y}"
        ));
    }
    if stage == 3 && named_stage != 3 {
        return Err(format!("{FILE} names the prerelease {named} of industry, and a final needs a final: set it to v{x}.{y}.0, or to the later release that it needs"));
    }
    if z > 0 {
        let zero = format!("v{x}.{y}.0");
        let was = industry(first.ok_or(format!("{zero} has no {FILE} to hold {tag} to"))?)
            .map_err(|e| format!("at {zero}, {e}"))?;
        if of(&named) < of(&was) {
            return Err(format!(
                "{FILE} names industry {named}, lower than the {was} of {zero}"
            ));
        }
    }
    Ok(Some(named))
}

/// Why a release does not go out.
#[derive(Debug, PartialEq, Eq)]
pub enum No {
    /// The release is not as it has to be.
    Refused(String),
    /// Nothing is known of it: the checkout or git cannot say.
    Unread(String),
}

impl std::fmt::Display for No {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            No::Refused(why) | No::Unread(why) => f.write_str(why),
        }
    }
}

/// The text of `file` as `rev` has it, by the objects as they were made. None:
/// `rev` has no such file.
pub fn text_at(root: &Path, rev: &str, file: &str) -> Result<Option<String>, No> {
    let git = |args: &[&str]| {
        let out = crate::tag::git_quiet(root).args(args).output();
        out.ok().filter(|o| o.status.success()).map(|o| o.stdout)
    };
    let unread = |why: String| No::Unread(format!("{why}; nothing is known of the release"));
    let named = rev.strip_prefix("refs/tags/").unwrap_or(rev);
    git(&[
        "rev-parse",
        "--verify",
        "--quiet",
        &format!("{rev}^{{commit}}"),
    ])
    .ok_or_else(|| unread(format!("this checkout has no {named}: fetch the tags")))?;
    let cannot = || unread(format!("git cannot read {file} of {named}"));
    let listed = git(&["ls-tree", "--name-only", rev, "--", file]).ok_or_else(cannot)?;
    if listed.is_empty() {
        return Ok(None);
    }
    let bytes = git(&["cat-file", "blob", &format!("{rev}:{file}")]).ok_or_else(cannot)?;
    let text = String::from_utf8(bytes);
    text.map(Some)
        .map_err(|_| No::Refused(format!("{file} of {named} is not UTF-8")))
}

/// A file of a release, and for a patch the one that vX.Y.0 had.
pub struct Texts {
    pub own: Option<String>,
    pub first: Option<String>,
}

/// `file` of the release `tag`, read at `rev`. None: `tag` is of a minor from
/// before [`SINCE`].
pub fn texts(root: &Path, tag: &str, rev: &str, file: &str) -> Result<Option<Texts>, No> {
    let key = notes::key(tag).ok_or(No::Unread(format!("{tag} is no release tag")))?;
    let (x, y, z, ..) = key;
    if (x, y) < SINCE {
        return Ok(None);
    }
    let first = match z {
        0 => None,
        _ => text_at(root, &format!("refs/tags/v{x}.{y}.0"), file)?,
    };
    let own = text_at(root, rev, file)?;
    Ok(Some(Texts { own, first }))
}

/// [`held`] for `tag`, whose file is read at `rev` of the checkout `root`.
pub fn held_at(root: &Path, tag: &str, rev: &str) -> Result<Option<String>, No> {
    let Some(of) = texts(root, tag, rev, FILE)? else {
        return Ok(None);
    };
    held(tag, of.own.as_deref(), of.first.as_deref()).map_err(No::Refused)
}

#[cfg(test)]
mod tests;
