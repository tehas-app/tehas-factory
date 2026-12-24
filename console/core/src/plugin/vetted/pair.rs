//! The two files of one release of the signed list, and which of the two a
//! host has stored is in force (tehas-app/tehas-factory#5911).
//!
//! A reader refuses the whole list for one field it does not know, so a
//! file never gets a field a released reader refuses: the file with that
//! field has the next number in its name. Hosts of 2.1 and 2.2 read
//! [`OLDER_LIST_FILE`], hosts from 2.3 on [`LIST_FILE`].
//!
//! Both files of a release carry one serial and name the same plugins. A
//! plugin whose entry the older readers refuse stands in the older file as
//! `building`, without an entry, or at an earlier commit they do read. So
//! a plugin the older file does not name was taken off, never left out, and
//! a host that took a newer older file while it was back on 2.2 learns of
//! that when it comes forward: [`in_force`]. [`check_release`] holds a
//! release to this before it is signed.

use super::{parse, same_repo, Entry, Plugin, Serial, VettedList, Word};
use serde_json::Value;
use std::collections::BTreeSet;

/// The list hosts from 2.3 on fetch. The number is the form's, not tehas'.
pub const LIST_FILE: &str = "plugins-v2.json";

/// The list hosts of 2.1 and 2.2 fetch, in the form of 2.1.
pub const OLDER_LIST_FILE: &str = "plugins.json";

/// The fields the entry reader of 2.1 knows. It refuses any other key, one
/// that holds null too. The reader of 2.2 knows all of these.
const FIELDS_OF_2_1: [&str; 17] = [
    "repo",
    "commit",
    "version",
    "dist_sha256",
    "manifest_sha256",
    "routes_sha256",
    "vendor",
    "wasm",
    "origins",
    "grants",
    "policy",
    "tests",
    "blessed",
    "state",
    "at",
    "by",
    "refusal",
];

/// The fields `e` holds that the reader of 2.1 does not know. The pattern
/// is whole: a new field of [`Entry`] does not compile until it is placed.
fn newer_fields(e: &Entry) -> Vec<&'static str> {
    let Entry {
        repo: _,
        commit: _,
        version: _,
        dist_sha256: _,
        manifest_sha256: _,
        routes_sha256: _,
        vendor: _,
        wasm: _,
        external,
        origins: _,
        label,
        operations,
        reach,
        docs,
        git_root,
        container_hosts,
        kit_sha256,
        kit_names,
        token_shapes,
        settle_seconds,
        grants: _,
        policy: _,
        tests: _,
        blessed: _,
        state: _,
        at: _,
        by: _,
        refusal: _,
    } = e;
    [
        ("external", external.is_some()),
        ("label", label.is_some()),
        ("operations", operations.is_some()),
        ("reach", reach.is_some()),
        ("docs", docs.is_some()),
        ("git_root", git_root.is_some()),
        ("container_hosts", container_hosts.is_some()),
        ("kit_sha256", kit_sha256.is_some()),
        ("kit_names", kit_names.is_some()),
        ("token_shapes", token_shapes.is_some()),
        ("settle_seconds", settle_seconds.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, held)| held.then_some(name))
    .collect()
}

/// Whether the older readers refuse the row for its entry.
fn is_newer(p: &Plugin) -> bool {
    p.vetted
        .as_ref()
        .is_some_and(|e| !newer_fields(e).is_empty())
}

fn is_blocked(p: &Plugin) -> bool {
    matches!(p.state, Word::Refused | Word::Revoked)
}

fn row<'a>(list: &'a VettedList, name: &str) -> Option<&'a Plugin> {
    list.plugins.iter().find(|p| p.name == name)
}

/// Whether `list` revokes the commit `e` is of, under any plugin's name.
fn revokes(list: &VettedList, e: &Entry) -> bool {
    list.plugins
        .iter()
        .filter(|p| p.state == Word::Revoked)
        .filter_map(|p| p.vetted.as_ref())
        .any(|r| r.commit == e.commit && same_repo(&r.repo, &e.repo))
}

/// The list in force on a host that has stored `list` and, from an older
/// tehas, `older`. That is `list`, unless `older` has the higher serial: the
/// host was back on an older tehas since. Then what either of them blocks or
/// does not name is held until a new list is accepted. A row the older
/// readers know is the newer file's; one they refuse stays `list`'s, for the
/// newer file can only name it. The serial stays the one of `list`.
pub fn in_force(list: VettedList, older: Option<&VettedList>) -> VettedList {
    let Some(newer) = older.filter(|o| o.serial > list.serial) else {
        return list;
    };
    let plugins = list
        .plugins
        .into_iter()
        .filter_map(|p| {
            if is_blocked(&p) {
                return Some(p);
            }
            let named = row(newer, &p.name)?;
            if is_blocked(named) || !is_newer(&p) {
                return Some(named.clone());
            }
            let revoked = p.vetted.as_ref().is_some_and(|e| revokes(newer, e));
            (!revoked).then_some(p)
        })
        .collect();
    VettedList { plugins, ..list }
}

/// The bytes of the two files of one release.
#[derive(Clone, Copy)]
pub struct Files<'a> {
    pub list: &'a [u8],
    pub older: &'a [u8],
}

struct Pair {
    list: VettedList,
    older: VettedList,
}

impl Pair {
    fn read(files: Files, whose: &str) -> Result<Pair, Vec<String>> {
        let named = |file: &str, bytes: &[u8]| {
            parse(bytes).map_err(|why| format!("{whose}{file} is refused: {why}"))
        };
        match (
            named(LIST_FILE, files.list),
            named(OLDER_LIST_FILE, files.older),
        ) {
            (Ok(list), Ok(older)) => Ok(Pair { list, older }),
            (list, older) => Err([list.err(), older.err()].into_iter().flatten().collect()),
        }
    }

    fn lists(&self) -> [(&'static str, &VettedList); 2] {
        [(LIST_FILE, &self.list), (OLDER_LIST_FILE, &self.older)]
    }
}

/// Holds the two files of a release about to be signed to each other and to
/// `last`, the two of the release before it, None for the first. Ok is their
/// serial, Err every reason against them.
pub fn check_release(files: Files, last: Option<Files>) -> Result<Serial, Vec<String>> {
    let now = Pair::read(files, "")?;
    let last = last
        .map(|l| Pair::read(l, "the last release's "))
        .transpose()?;
    let mut whys = Vec::new();
    unread_by_older(files.older, &mut whys);
    apart(&now, &mut whys);
    withdrawn(&now, last.as_ref(), &mut whys);
    serials(&now, last.as_ref(), &mut whys);
    if whys.is_empty() {
        Ok(now.list.serial)
    } else {
        Err(whys)
    }
}

/// The keys of the older file's entries that the reader of 2.1 refuses. The
/// bytes are read, not the parsed list, which no longer shows a null key.
/// Every other object of the list has the same keys in 2.1 as now.
fn unread_by_older(older: &[u8], whys: &mut Vec<String>) {
    let list: Value = serde_json::from_slice(older).unwrap_or_default();
    for p in list["plugins"].as_array().into_iter().flatten() {
        let keys = p["vetted"].as_object().into_iter().flat_map(|e| e.keys());
        for key in keys.filter(|k| !FIELDS_OF_2_1.contains(&k.as_str())) {
            whys.push(format!(
                "{OLDER_LIST_FILE}: the entry of {} has `{key}`, for which older hosts refuse the whole file",
                p["name"].as_str().unwrap_or_default()
            ));
        }
    }
}

/// Where the two files say different things of one plugin.
fn apart(now: &Pair, whys: &mut Vec<String>) {
    let names: BTreeSet<&str> = now
        .lists()
        .iter()
        .flat_map(|(_, l)| l.plugins.iter().map(|p| p.name.as_str()))
        .collect();
    for name in names {
        let one_alone = |there: bool| match there {
            true => (LIST_FILE, OLDER_LIST_FILE),
            false => (OLDER_LIST_FILE, LIST_FILE),
        };
        let (new, old) = match (row(&now.list, name), row(&now.older, name)) {
            (Some(new), Some(old)) => (new, old),
            (new, _) => {
                let (there, not) = one_alone(new.is_some());
                whys.push(format!("{name} is in {there} and not in {not}"));
                continue;
            }
        };
        if is_blocked(new) != is_blocked(old) {
            let (there, not) = one_alone(is_blocked(new));
            whys.push(format!("{name} is blocked in {there} and not in {not}"));
        } else if !is_newer(new) {
            if new != old {
                whys.push(format!(
                    "{name} differs between the files, and older hosts can read the row of {LIST_FILE}"
                ));
            }
        } else if let (Some(n), Some(o), false) = (&new.vetted, &old.vetted, is_blocked(new)) {
            if n.commit == o.commit {
                whys.push(format!(
                    "{name} has one commit in both files, and {OLDER_LIST_FILE} cannot hold its {}",
                    newer_fields(n).join(", ")
                ));
            }
        }
    }
}

/// What was withdrawn and is still, or again, in one of the files.
fn withdrawn(now: &Pair, last: Option<&Pair>, whys: &mut Vec<String>) {
    let all: Vec<&VettedList> = [Some(now), last]
        .into_iter()
        .flatten()
        .flat_map(|p| p.lists().map(|(_, l)| l))
        .collect();
    for (file, list) in now.lists() {
        for p in list.plugins.iter().filter(|p| p.state == Word::Vetted) {
            let Some(e) = &p.vetted else { continue };
            if all.iter().any(|l| revokes(l, e)) {
                whys.push(format!(
                    "{file}: {} is vetted at {}, which is revoked",
                    p.name, e.commit
                ));
            }
        }
    }
    // In the older file `building` also stands for an entry it cannot hold,
    // so a withdrawal said by that word would not reach a host.
    for p in &now.list.plugins {
        let was = last.and_then(|l| row(&l.list, &p.name));
        if p.state == Word::Building && was.is_some_and(|w| w.state != Word::Building) {
            whys.push(format!(
                "{} goes back to building: a plugin withdrawn is refused, revoked or in neither file",
                p.name
            ));
        }
    }
}

fn serials(now: &Pair, last: Option<&Pair>, whys: &mut Vec<String>) {
    let (new, old) = (now.list.serial, now.older.serial);
    if new != old {
        whys.push(format!(
            "the serials differ: {LIST_FILE} has {new}, {OLDER_LIST_FILE} has {old}"
        ));
    }
    let low = new.min(old);
    if let Some(was) = last.map(|l| l.list.serial.max(l.older.serial)) {
        if low <= was {
            whys.push(format!(
                "the serial {low} is not above {was}, the last release's"
            ));
        }
    }
}

#[cfg(test)]
mod tests;
