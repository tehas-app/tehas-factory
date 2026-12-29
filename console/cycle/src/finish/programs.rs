//! The programs that the host's own git config starts for a file by an
//! attribute: a filter, which rewrites the file, and a merge driver. A run starts
//! none of them, and the check of a refresh ([`crate::conflict`]) neither.
//!
//! The attributes themselves count, since line ends, a union merge and git-lfs
//! are said there as well. What a run takes away is the program behind each name
//! the config holds: a filter passes its bytes on, and a driver is git's own
//! merge. The names are read anew before each call, since a condition of the
//! config (`includeIf`) can hold for one call and not for another. They are
//! written to a file that git includes last, because a name may hold a `=`, at
//! which a `-c` would cut it.
//!
//! One filter stays, in the read of the workspace's files alone: `lfs`, which
//! makes the pointer of a file there, so a large file is not read as work that
//! was never committed. That way asks no server. Its other way, which fetches, is
//! never started.
//!
//! A name of a branch that the config does not hold starts nothing: git then
//! passes the bytes on and merges by lines. git starts a text conversion or a
//! diff program only where it shows a diff, and no call of a run does.

use super::cmd::{Done, KEPT};
use std::collections::BTreeSet;
use std::path::Path;

/// What stops a call whose config cannot be read whole.
const UNREAD: &str = "the programs in the host's config of git could not be read";

/// A filter that passes its bytes on.
const OFF: &str = "clean =\nsmudge =\nprocess =\nrequired = false\n";

/// git's own merge of three files with `flags`, as the command of a driver. git
/// takes 1 for a conflict and 129 for a driver that broke. A merge that says how
/// many conflicts there are, or that the file is no text, is a conflict; one that
/// ended before it was done, as one that met its memory, is none.
fn merge(flags: &str) -> String {
    format!("driver = \"git merge-file{flags} %A %O %B; r=$?; test $r -lt 128 || test $r -eq 255 || exit 129; test $r -eq 0 || exit 1\"\n")
}

/// The words that keep the host's own programs out of one call, in the repository
/// whose names of the config `ask` reads ([`crate::host_git::Read::Names`]). They
/// name `file`, which is written here. With `lfs` the filter of that name stays.
pub(crate) fn off(
    ask: impl FnOnce(&[&str]) -> Done,
    file: &Path,
    lfs: bool,
) -> Result<Vec<String>, String> {
    let read = ask(&[r"^(filter|merge)\."]);
    // git ends with 1 and says nothing when no name is there.
    if !(read.ok() || read.status == Some(1) && read.err.trim().is_empty()) {
        return Err(why(&read));
    }
    let text = text(&read.out, lfs).ok_or_else(|| UNREAD.to_string())?;
    std::fs::write(file, text).map_err(|e| format!("{UNREAD}: {e}"))?;
    Ok(vec![
        "-c".to_string(),
        format!("include.path={}", file.display()),
    ])
}

fn why(read: &Done) -> String {
    match read.said() {
        Some(said) => format!("{UNREAD}: {said}"),
        None => UNREAD.to_string(),
    }
}

/// The config that takes the programs of `keys` away. None for an answer that
/// was cut, or that holds a name this cannot write back as it is.
fn text(keys: &str, lfs: bool) -> Option<String> {
    if keys.len() as u64 >= KEPT || keys.contains('\u{fffd}') {
        return None;
    }
    let names: BTreeSet<(&str, &str)> = keys
        .split('\0')
        .filter_map(|key| {
            let (of, key) = key.split_once('.')?;
            // A key of the section itself, such as merge.conflictStyle, has no name.
            Some((of, key.rsplit_once('.')?.0))
        })
        .collect();
    // No upkeep of the repository goes on behind a call that has ended.
    let mut out = String::from("[gc]\nauto = 0\n[maintenance]\nauto = false\n");
    for (of, name) in names {
        let set = match (of, name) {
            ("filter", "lfs") if lfs => continue,
            ("filter", _) => OFF.to_string(),
            // The names git has a merge of its own for keep it.
            (_, "union") => merge(" --union"),
            (_, "binary") => "driver = exit 1\n".to_string(),
            _ => merge(""),
        };
        let name = name.replace('\\', "\\\\").replace('"', "\\\"");
        out.push_str(&format!("[{of} \"{name}\"]\n{set}"));
    }
    if lfs {
        out.push_str("[lfs]\nurl = file:///dev/null\n");
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testing::{write_exe, GIT_BIN};

    /// What git is told of each end of the merge that a driver makes.
    #[test]
    fn a_merge_that_was_not_done_is_no_conflict() {
        let d = tehas_core::testdir::TestDir::new("driver");
        let line = merge("");
        let command = line.trim().strip_prefix("driver = \"").unwrap();
        let command = command.strip_suffix('"').unwrap();
        for (end, told) in [
            ("exit 0", 0),
            ("exit 3", 1),
            ("exit 127", 1),
            ("exit 255", 1),
            ("exit 128", 129),
            ("kill -KILL $$", 129),
        ] {
            write_exe(d.join(GIT_BIN), format!("#!/bin/sh\n{end}\n")).unwrap();
            let path = format!("{}:/usr/bin:/bin", d.display());
            let mut sh = std::process::Command::new("sh");
            let rc = sh.args(["-c", command]).env("PATH", path).status().unwrap();
            assert_eq!(rc.code(), Some(told), "{end}");
        }
    }

    #[test]
    fn each_name_is_written_back_as_the_config_holds_it() {
        let keys = "filter.a=b.clean\0filter.a=b.smudge\0filter.q\"\\.x.process\0filter..clean\0merge.conflictstyle\0merge.m.driver\0merge.union.name\0filter.lfs.clean\0";
        let all = text(keys, false).unwrap();
        for name in ["", "a=b", "lfs", "q\\\"\\\\.x"] {
            assert!(
                all.contains(&format!("[filter \"{name}\"]\n{OFF}")),
                "{all}"
            );
        }
        assert!(all.contains(&format!("[merge \"m\"]\n{}", merge(""))));
        assert!(all.contains(&format!("[merge \"union\"]\n{}", merge(" --union"))));
        assert!(!all.contains("conflictstyle"), "{all}");
        let read = text(keys, true).unwrap();
        assert!(!read.contains("\"lfs\""), "{read}");
        assert!(read.contains("[lfs]\nurl = file:///dev/null\n"), "{read}");
        assert!(!text("", false).unwrap().contains("filter"));
        // A name that is no text, and an answer as long as a call keeps.
        assert_eq!(text("filter.\u{fffd}.clean\0", false), None);
        assert_eq!(text(&"x".repeat(KEPT as usize), false), None);
    }
}
