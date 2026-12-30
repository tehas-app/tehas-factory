//! relied: console/xtask/relied-on.json, what an industry of a minor relies
//! on besides the public names and the schemas (tehas-app/tehas-factory#6073).
//! It takes a factory to a later patch of the minor that it carries, without
//! a patch of its own, so a patch changes nothing of the list.
//!
//! The list follows the code until vX.Y.0: a pull request that changes a fact
//! changes the file too, which this module's tests hold in every commit. They
//! hold most kinds both ways. Of the places, the names, the files that an
//! industry reads by their path, the programs that the pack lays in and the
//! columns of the labels they know only what a person wrote in a table: they see
//! one that is gone, and not one that is missing.
//!
//! From vX.Y.0 on it is frozen: a patch whose file says another thing than that of
//! vX.Y.0 is neither tagged nor built. One kind may grow, what the package holds:
//! a fix can need a new program on the same day. And pi-rukas may move within its
//! major. The release then names what is new, and a changed api/plugins-default
//! too ([`plugins`]).
//!
//! What belongs to a feature that is still being built is not in the list: nobody
//! relies on it yet. It comes in with the change that ships the feature.

use crate::notes;
use crate::requires::{self, No, SINCE};
use serde_json::{Map, Value};
use std::path::Path;

mod plugins;

pub const FILE: &str = "console/xtask/relied-on.json";

type List = Map<String, Value>;

/// The kind that a patch may add to.
const GROWS: &str = "package";
/// The kind that a patch may move within its major: what PI_RUKAS_FOLLOW of
/// host/versions.env follows.
const MOVES: &str = "pi-rukas";

fn read(text: Option<&str>, at: &str) -> Result<List, String> {
    let text = text.ok_or(format!("{at} has no {FILE}"))?;
    serde_json::from_str(text).map_err(|e| format!("{FILE} of {at} does not read: {e}"))
}

/// What `now` says otherwise than `then`, a line for each entry of a kind.
fn changes(then: &List, now: &List) -> Vec<String> {
    let entries = |list: &List, kind: &str| match list.get(kind) {
        Some(Value::Array(all)) => all.clone(),
        Some(one) => vec![one.clone()],
        None => Vec::new(),
    };
    let word = |v: &Value| v.as_str().map_or(v.to_string(), str::to_string);
    let mut kinds: Vec<&String> = then.keys().chain(now.keys()).collect();
    kinds.sort();
    kinds.dedup();
    let mut out = Vec::new();
    for kind in kinds {
        let (old, new, before) = (entries(then, kind), entries(now, kind), out.len());
        let gone = old.iter().filter(|e| !new.contains(e));
        let come = new.iter().filter(|e| !old.contains(e));
        out.extend(gone.map(|e| format!("{kind}: `{}` is gone", word(e))));
        out.extend(come.map(|e| format!("{kind}: `{}` is new", word(e))));
        if then.contains_key(kind) != now.contains_key(kind) {
            out.push(format!("{kind}: the whole kind is new or gone"));
        } else if out.len() == before && then.get(kind) != now.get(kind) {
            out.push(format!("{kind}: the entries stand in another way"));
        }
    }
    out
}

/// Takes out of `now` what [`GROWS`] has that `then` has not.
fn growth(then: &List, now: &mut List) -> Vec<String> {
    let old = then.get(GROWS).and_then(Value::as_array);
    let new = now.get_mut(GROWS).and_then(Value::as_array_mut);
    let (Some(old), Some(new)) = (old, new) else {
        return Vec::new();
    };
    let grown = new.iter().filter(|e| !old.contains(e));
    let grown = grown
        .filter_map(|e| e.as_str().map(str::to_string))
        .collect();
    // What is no text is no file: it stays in, and is told as a change.
    new.retain(|e| old.contains(e) || !e.is_string());
    grown
}

/// Gives `now` the release of pi-rukas that `then` follows, when both are of one
/// major. The two, where they differ.
fn moved(then: &List, now: &mut List) -> Option<(String, String)> {
    let of = |list: &List| list.get(MOVES).and_then(Value::as_str).map(str::to_string);
    let major = |s: &str| {
        let number = s.strip_prefix("release:")?.split('.').next()?;
        number.parse::<u64>().ok()
    };
    let (was, is) = (of(then)?, of(now)?);
    let one = major(&was).is_some() && major(&was) == major(&is);
    if was == is || !one {
        return None;
    }
    now.insert(MOVES.to_string(), Value::from(was.clone()));
    Some((was, is))
}

/// Whether the release `tag` may go out with the list `text`, and for a patch
/// with `first`, the list of vX.Y.0. Ok: a sentence for each thing that the patch
/// may change and does. Err: what it may not.
pub fn held(tag: &str, text: Option<&str>, first: Option<&str>) -> Result<Vec<String>, String> {
    let (x, y, z, ..) = notes::key(tag).ok_or(format!("{tag} is no release tag"))?;
    if (x, y) < SINCE {
        return Ok(Vec::new());
    }
    let mut now = read(text, tag)?;
    if z == 0 {
        return Ok(Vec::new());
    }
    let zero = format!("v{x}.{y}.0");
    let then = read(first, &zero)?;
    let grown = growth(&then, &mut now).into_iter();
    let mut told: Vec<String> = grown
        .map(|file| format!("New in the package since {zero}: `{file}`."))
        .collect();
    if let Some((was, is)) = moved(&then, &mut now) {
        told.push(format!("pi-rukas goes from {was} to {is}: look whether a cycle still works in `.worktrees/lean-<n>` and still writes the word `pi-rukas:handoff`."));
    }
    let changed = changes(&then, &now);
    if changed.is_empty() {
        return Ok(told);
    }
    Err(format!(
        "an industry of v{x}.{y} takes a factory to {tag} without a patch of its own, and {tag} changes what it relies on since {zero}: {}",
        changed.join("; ")
    ))
}

/// [`held`] for `tag`, whose list is read at `rev` of the checkout `root`, and
/// what a patch changes of the plugins' entries.
pub fn held_at(root: &Path, tag: &str, rev: &str) -> Result<Vec<String>, No> {
    let Some(of) = requires::texts(root, tag, rev, FILE)? else {
        return Ok(Vec::new());
    };
    let mut told = held(tag, of.own.as_deref(), of.first.as_deref()).map_err(No::Refused)?;
    told.extend(plugins::told_at(root, tag, rev)?);
    Ok(told)
}

#[cfg(test)]
mod tests;
