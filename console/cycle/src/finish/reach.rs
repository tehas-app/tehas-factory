//! What a kept workspace's `.git` leads to, looked at before git reads it.
//!
//! The cycle's container wrote that folder, and git follows what stands in it:
//! a link, an alternates file or a common directory brings the objects and the
//! branches of another repository of this host, which the run would then push.
//! So a `.git` that leads out is a refusal and not a fetch.
//!
//! The look follows nothing. It holds while nobody else writes the folder: the
//! run asks first whether a container still has the workspace mounted, and
//! looks once more after the fetch, before anything that came is used.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// The files with which git takes objects or the whole repository from
/// somewhere else. None belongs in a cycle's workspace.
const LEADS: [&str; 3] = [
    "commondir",
    "objects/info/alternates",
    "objects/info/http-alternates",
];

/// The folder of `.git` that a fetch from it neither reads nor runs. A
/// project's own tools may put links there, so the look passes it by.
const HOOKS: &str = "hooks";

/// The most names one look reads. A `.git` with more is refused, as one that
/// could not be read whole.
const MOST: usize = 1_000_000;

/// Why the workspace's `.git` is not fetched from, if it is not.
pub fn leads_out(workspace: &Path) -> Option<String> {
    let git = workspace.join(".git");
    match fs::symlink_metadata(&git) {
        Ok(m) if m.is_dir() => {}
        Ok(_) => return Some("its .git is no plain folder".to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            return Some(format!("{} is no git repository", workspace.display()))
        }
        Err(e) => return Some(format!("its .git could not be looked at: {e}")),
    }
    for lead in LEADS {
        // A name that cannot be looked at is met by the walk below.
        if fs::symlink_metadata(git.join(lead)).is_ok() {
            return Some(format!("its .git leads out of the workspace: {lead}"));
        }
    }
    let mut seen = 0;
    let mut folders = vec![git.clone()];
    while let Some(folder) = folders.pop() {
        let unread = |e| format!("{} could not be looked at: {e}", shown(&git, &folder));
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) => return Some(unread(e)),
        };
        for entry in entries {
            seen += 1;
            if seen > MOST {
                return Some(format!("its .git holds more than {MOST} names"));
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => return Some(unread(e)),
            };
            if folder == git && entry.file_name() == HOOKS {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(entry.path()),
                Ok(t) if t.is_file() => {}
                Ok(_) => {
                    return Some(format!(
                        "its .git may lead out of the workspace: {} is a link or no plain file",
                        shown(&git, &entry.path())
                    ))
                }
                Err(e) => return Some(unread(e)),
            }
        }
    }
    None
}

/// A name below `.git` for the log and the issue: the container chose it, so
/// only plain characters of it are shown, and not many.
fn shown(git: &Path, path: &Path) -> String {
    let below = path.strip_prefix(git).unwrap_or(path);
    let plain = |c: char| match c {
        'a'..='z' | 'A'..='Z' | '0'..='9' | '/' | '.' | '-' | '_' => c,
        _ => '?',
    };
    let name: String = below.to_string_lossy().chars().map(plain).collect();
    let short: String = name.chars().take(100).collect();
    format!(".git/{short}")
}
