//! What a branch keeps beside git with git-lfs. The commits hold a pointer for
//! each such file and the file itself is on a server of its own, so a draft can
//! name a file that nobody can get.
//!
//! A run sends no such file and asks no server for one. So a branch that brings a pointer which the
//! remote's default branch does not hold is not finished. An older version of a
//! file, which that branch held before at the same path, was sent with it then and
//! may come back. The refusal names the files, and a person sends them and opens
//! the pull request.

use super::look::Look;
use super::run::Why;
use crate::conflict::quoted;
use crate::host_git::Read;
use std::collections::{BTreeMap, BTreeSet};

/// How much of a file git-lfs reads to know a pointer. What is behind it does not
/// make it another file: a pointer with a long tail of blanks is one.
pub(super) const POINTER: usize = 1024;

/// The most files a refusal names.
const NAMED: usize = 5;

/// The refusal of the branch at `kept` when it brings files kept with git-lfs.
/// `onto` is the remote's default branch in the run's repository.
pub(super) fn none_new(look: &Look, onto: &str, kept: &str) -> Result<(), Why> {
    let new = unsent(look, onto, kept)?;
    if new.is_empty() {
        return Ok(());
    }
    let mut names: Vec<String> = new.iter().take(NAMED).map(|p| quoted(p)).collect();
    if new.len() > NAMED {
        names.push(format!("{} more", new.len() - NAMED));
    }
    Err(Why::new(format!(
        "the branch brings {} new file(s) kept with git-lfs: {}. tehas sends no such file, so a person has to send them and open the pull request by hand. The workspace stays",
        new.len(),
        names.join(", ")
    )))
}

/// The files that nothing here shows the server to have: a path of each pointer
/// in the commits of `kept` that neither `onto` holds nor, at that path, a commit
/// before it. A pointer is known by its bytes, as git-lfs knows one too.
pub(crate) fn unsent(look: &Look, onto: &str, kept: &str) -> Result<BTreeSet<String>, Why> {
    let unread = || Why::new("the files of the branch could not be read for git-lfs");
    let words = [
        "--objects",
        "--filter=object:type=blob",
        kept,
        "--not",
        onto,
    ];
    let listed = look.says(Read::Commits, &words, None)?.ok_or_else(unread)?;
    let listed = String::from_utf8_lossy(&listed);
    // A commit has no path behind it.
    let files: Vec<(&str, &str)> = listed.lines().filter_map(|l| l.split_once(' ')).collect();
    let mut found = BTreeMap::new();
    for some in files.chunks(1000) {
        let ids: Vec<&str> = some.iter().map(|(id, _)| *id).collect();
        let starts = look.starts(&ids, POINTER)?.ok_or_else(unread)?;
        for (start, (id, path)) in starts.iter().zip(some) {
            if pointer(start) {
                found.insert(*id, *path);
            }
        }
    }
    let before = held_before(look, onto, &found)?;
    found.retain(|id, _| !before.contains(*id));
    Ok(found.into_values().map(str::to_string).collect())
}

/// The most files whose history is read.
const LOOKED_UP: usize = 1000;

/// The files of `found`, by their ids, that a commit of `onto` held at the path of
/// any of them, as far back as the run's repository goes. Each id has one path there,
/// the one that git names first, so files of the same content are taken together or
/// not at all. A path is read by its history
/// alone, so a long one costs little. None of more than [`LOOKED_UP`].
fn held_before(
    look: &Look,
    onto: &str,
    found: &BTreeMap<&str, &str>,
) -> Result<BTreeSet<String>, Why> {
    if found.is_empty() || found.len() > LOOKED_UP {
        return Ok(BTreeSet::new());
    }
    let paths: Vec<&str> = found.values().copied().collect();
    let asked = format!("{onto}\n--\n{}\n", paths.join("\n"));
    let words = [
        "--objects",
        "--filter=object:type=blob",
        "--full-history",
        "--stdin",
    ];
    let first = ["--literal-pathspecs"];
    let said = look.read(&first, Read::Commits, &words, Some(&asked))?;
    let said = String::from_utf8_lossy(&said.unwrap_or_default()).into_owned();
    let ids = said.lines().filter_map(|l| l.split_once(' '));
    Ok(ids.map(|(id, _)| id.to_string()).collect())
}

/// Whether git-lfs could take a file for a pointer that begins with `start`. Its
/// own rule has an order of the lines and a form for each value; this one takes
/// the lines in any order and with any value, so it errs to the side of a pointer.
fn pointer(start: &[u8]) -> bool {
    // git-lfs reads bytes, so a line of them that is no text hides no pointer.
    let text = String::from_utf8_lossy(start);
    let mut lines: Vec<&str> = text.split(['\n', '\r']).map(str::trim).collect();
    lines.retain(|l| !l.is_empty());
    let known = |l: &str| {
        ["version", "oid", "size", "ext-"]
            .iter()
            .any(|k| l.starts_with(k))
    };
    let names = ["git-lfs", "hawser", "git-media"];
    let version = |l: &str| l.starts_with("version") && names.iter().any(|n| l.contains(n));
    lines.iter().all(|l| known(l))
        && lines.iter().any(|l| version(l))
        && lines.iter().any(|l| l.starts_with("oid"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(text: &[u8]) -> bool {
        pointer(&text[..text.len().min(POINTER)])
    }

    /// Each text that git-lfs 3.4.1 or 3.8.1 took for a pointer, when it wrote a
    /// file out or when it sent one, and some that it did not.
    #[test]
    fn a_pointer_is_known_as_git_lfs_knows_it() {
        let id = "4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393";
        let version = "version https://git-lfs.github.com/spec/v1\n";
        let oid = format!("oid sha256:{id}\n");
        let ext = format!("ext-0-foo sha256:{id}\n");
        let size = "size 12\n";
        let plain = format!("{version}{oid}{size}");
        let long = |n: usize| {
            let name = "x".repeat(n - plain.len() - format!("ext-0- sha256:{id}\n").len());
            format!("{version}ext-0-{name} sha256:{id}\n{oid}{size}")
        };
        let padded = |n: usize| plain.clone() + &"\n".repeat(n - plain.len());
        let yes = [
            plain.clone(),
            plain.replace('\n', "\r\n"),
            plain.trim_end().to_string(),
            format!("{version}{ext}{oid}{size}"),
            format!("{ext}{version}{oid}{size}"),
            format!("{version}{oid}{ext}{size}"),
            format!("{version}ext-0-foo sha256:{}\n{oid}{size}", "b".repeat(64)),
            format!("{version}ext-0-a\roid sha256:{id}\n{oid}{size}"),
            format!("{version}ext-0-a\u{2028}b sha256:{id}\n{oid}{size}"),
            format!("\n\n  {plain}"),
            format!("\u{85}{plain}"),
            format!("\u{a0}{plain}"),
            format!("\u{b}\u{c}{plain}"),
            format!("{version}\n{oid}\n{size}"),
            plain.replace("git-lfs.github", "hawser.github"),
            format!("version http://git-media.io/v/2\n{oid}{size}"),
            format!("{version}{oid}size +12\n"),
            format!("{version}{oid}size 012\n"),
            format!("{version}{oid}size 12 \n\n"),
            long(1000),
            long(1022),
            long(1023),
            padded(1023),
            padded(1024),
            padded(1025),
            padded(1100),
            padded(5000) + "and more",
            // In any order, and with a value that git-lfs does not take.
            format!("{size}{oid}{version}"),
            plain.replace(id, &id.to_uppercase()),
        ];
        for text in &yes {
            assert!(is(text.as_bytes()), "{text:?}");
        }
        for text in [
            &[
                version.as_bytes(),
                b"ext-0-x\xff sha256:00\n",
                oid.as_bytes(),
            ]
            .concat(),
            &[b"ext-0-x\xff sha256:00\n", plain.as_bytes()].concat(),
        ] {
            assert!(is(text), "{text:?}");
        }
        for no in [
            "",
            "version 2\noid sha256:1\n",
            version,
            &oid,
            &format!("The text\n{plain}"),
            &format!("{plain}and more\n"),
            &(padded(1020) + "and more"),
        ] {
            assert!(!is(no.as_bytes()), "{no:?}");
        }
        assert!(!is(b"\xff\xfe"));
    }
}
