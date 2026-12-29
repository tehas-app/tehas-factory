//! api/plugins-default of a patch beside that of each final of its minor before
//! it. A patch may change it, for a plugin can need one, and the release then
//! says so: an industry passes on the questions, routes, origins, token shapes
//! and the address of git of the release that it carries, any of those finals,
//! and takes no factory to a patch whose plugin has others. So a patch that goes
//! back to an earlier plugin changes the lists too.

use crate::notes;
use crate::requires::{self, No};
use std::collections::BTreeSet;
use std::path::Path;
use tehas_core::features::PLUGINS_DEFAULT;
use tehas_core::plugin::vetted::{parse_defaults, Defaults, Entry};

fn read(text: Option<&str>, at: &str) -> Result<Defaults, String> {
    let text = text.ok_or(format!("{at} has no {PLUGINS_DEFAULT}"))?;
    parse_defaults(text.as_bytes()).map_err(|e| format!("{PLUGINS_DEFAULT} of {at}: {e}"))
}

/// The entries of the plugin `name`.
fn of<'a>(all: &'a Defaults, name: &str) -> Vec<&'a Entry> {
    let its = all.entries.iter().filter(|e| e.plugin == name);
    its.map(|e| &e.entry).collect()
}

/// The lists that an industry compares and that `now` has otherwise than `then`.
/// Only an adapter's entry has them.
fn lists(then: &[&Entry], now: &[&Entry]) -> Vec<&'static str> {
    fn other<T: PartialEq>(
        then: &[&Entry],
        now: &[&Entry],
        of: impl Fn(&Entry) -> Option<&T>,
    ) -> bool {
        !then
            .iter()
            .filter_map(|e| of(e))
            .eq(now.iter().filter_map(|e| of(e)))
    }
    [
        ("operations", other(then, now, |e| e.operations.as_ref())),
        ("reach", other(then, now, |e| e.reach.as_ref())),
        ("origins", other(then, now, |e| e.origins.as_ref())),
        (
            "token_shapes",
            other(then, now, |e| e.token_shapes.as_ref()),
        ),
        ("git_root", other(then, now, |e| e.git_root.as_ref())),
    ]
    .into_iter()
    .filter_map(|(name, differs)| differs.then_some(name))
    .collect()
}

/// A release and the text of its entries.
type Text = (String, Option<String>);

/// A sentence for each plugin whose entry the patch `tag` has otherwise than one
/// of `finals`, those of its minor before it.
fn told(tag: &str, text: Option<&str>, finals: &[Text]) -> Result<Vec<String>, String> {
    let now = read(text, tag)?;
    let read = |(at, text): &Text| Ok((at.clone(), read(text.as_deref(), at)?));
    let finals: Vec<(String, Defaults)> = finals.iter().map(read).collect::<Result<_, String>>()?;
    let all = finals.iter().map(|(_, d)| d).chain([&now]);
    let names: BTreeSet<&str> = all
        .flat_map(|d| d.entries.iter().map(|e| e.plugin.as_str()))
        .collect();
    let mut out = Vec::new();
    for name in names {
        let new = of(&now, name);
        if finals.iter().all(|(_, then)| of(then, name) == new) {
            continue;
        }
        let versions: Vec<&str> = new.iter().map(|e| e.version.as_str()).collect();
        let start = match versions[..] {
            [] => format!("{PLUGINS_DEFAULT}: the plugin {name} is gone"),
            _ => format!(
                "{PLUGINS_DEFAULT}: the plugin {name}, version {}",
                versions.join(", ")
            ),
        };
        let other: Vec<String> = finals
            .iter()
            .map(|(at, then)| (at, lists(&of(then, name), &new)))
            .filter(|(_, lists)| !lists.is_empty())
            .map(|(at, lists)| format!("{at} (`{}`)", lists.join("`, `")))
            .collect();
        out.push(if other.is_empty() {
            format!("{start}, changed, and its lists are those of each final of the minor: for them no industry has to go first.")
        } else {
            format!("{start}, has other lists than {}: an industry that carries the lists of such a release is upgraded first. Say it in the changelog.", other.join(", "))
        });
    }
    Ok(out)
}

/// The finals of the minor of the patch `tag` before it, by the tags of the
/// checkout `root`, the first one first.
fn finals(root: &Path, tag: &str) -> Result<Vec<String>, No> {
    let unread = |why: &str| No::Unread(format!("{why}; nothing is known of the release"));
    let (x, y, z, ..) = notes::key(tag).ok_or(unread(&format!("{tag} is no release tag")))?;
    let listed = notes::git(root, &["tag", "--list", &format!("v{x}.{y}.*")])
        .ok_or(unread("git cannot list the tags"))?;
    let before = |t: &&str| notes::key(t).is_some_and(|(.., n, stage, _)| stage == 3 && n < z);
    let mut all: Vec<&str> = listed.lines().filter(before).collect();
    all.sort_by_key(|t| notes::key(t));
    Ok(all.into_iter().map(str::to_string).collect())
}

/// [`told`] for `tag`, whose entries are read at `rev` of the checkout `root`.
/// Nothing for the first final of a minor and what stands before it.
pub fn told_at(root: &Path, tag: &str, rev: &str) -> Result<Vec<String>, No> {
    let finals = finals(root, tag)?;
    if finals.is_empty() {
        return Ok(Vec::new());
    }
    let read = |rev: &str| requires::text_at(root, rev, PLUGINS_DEFAULT);
    let text = |at: String| Ok((at.clone(), read(&format!("refs/tags/{at}"))?));
    let texts: Vec<Text> = finals.into_iter().map(text).collect::<Result<_, No>>()?;
    told(tag, read(rev)?.as_deref(), &texts).map_err(No::Refused)
}

#[cfg(test)]
mod tests;
