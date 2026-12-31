//! The workspace a cycle left: the sentence on it and what is tidied.

use super::Action;
use crate::facts::Facts;

/// `path` as a comment shows it.
fn short(f: &Facts, path: &str) -> String {
    let below = path.strip_prefix(&format!("{}/", f.home));
    let rest = below.filter(|_| !f.home.is_empty());
    rest.map_or(format!("`{path}`"), |rest| format!("`~/{rest}`"))
}

/// The trees that starts of the issue set aside, None without one.
fn aside(f: &Facts) -> Option<String> {
    let all: Vec<String> = f.aside.iter().map(|p| short(f, p)).collect();
    (!all.is_empty()).then(|| all.join(", "))
}

/// The trees set aside as a sentence after another, for an end that removes the
/// workspace. Nothing without one.
pub(super) fn beside(f: &Facts) -> String {
    aside(f).map_or(String::new(), |all| {
        format!(" What earlier cycles left is at {all}.")
    })
}

/// What stands as a sentence after another, for a start that never took the place of
/// the cycle before. Nothing where nothing does.
pub(super) fn standing(f: &Facts) -> String {
    match f.workdir_dir {
        true => format!(" {}.", kept(f)),
        false => beside(f),
    }
}

/// Where the workspace is kept, and where each tree is that a start set aside, as a
/// sentence with no full stop.
pub(super) fn kept(f: &Facts) -> String {
    let own = match f.workdir_dir {
        true => format!("The workspace is kept at {}", short(f, &f.workdir)),
        false => "This cycle left no workspace on this host".to_string(),
    };
    match aside(f) {
        None => own,
        Some(all) => format!("{own}, and what earlier cycles left at {all}"),
    }
}

/// The workspace removed, or the warning where its directory is not one tehas
/// work marked.
pub(super) fn tidy(f: &Facts) -> Action {
    let parent = f
        .workdir
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default();
    // A cycle that ran elsewhere has no workspace here to remove or warn of.
    Action::Tidy {
        remove: if f.workspaces_marked {
            vec![f.workdir.clone()]
        } else {
            vec![]
        },
        warn: if f.workspaces_marked || f.workdir.is_empty() {
            String::new()
        } else {
            format!(
                "WARN: {parent} is not marked by tehas work, leaving the workspace {}",
                f.workdir
            )
        },
    }
}
