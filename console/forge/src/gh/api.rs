//! `api`: the paths that are served, and the two that wait.

use super::line::{later, project, Flag, Given, Job, Line, Stop};

pub(super) const LINES: &[Line] = &[
    Line {
        id: "api-repo-private",
        words: &["api"],
        about: true,
        flags: &[Flag::must("--jq")],
        read: Some(private),
    },
    later("api-actions-run"),
    later("api-actions-jobs"),
    Line {
        id: "api-branch",
        words: &["api"],
        about: true,
        flags: &[],
        read: Some(|given| required(given, "branches/", "")),
    },
    Line {
        id: "api-branch-rules",
        words: &["api"],
        about: true,
        flags: &[],
        read: Some(|given| required(given, "rules/branches/", "?per_page=100")),
    },
];

/// Whether the project is private. The line names a project, and the port
/// answers for the container's own alone.
fn private(given: &Given<'_>) -> Option<Job> {
    let asked = project(given.about.strip_prefix("repos/")?)?.to_string();
    if given.value("--jq") != Some(".private") {
        return None;
    }
    Some(Box::new(move |asks| {
        Ok(format!("{}\n", !asks.own(&asked)?.public))
    }))
}

/// Refused until a port says what a branch requires. In a cycle the image's
/// switch gives the two lines to the plugin's gh (host/sandbox/forge-switch).
fn required(given: &Given<'_>, before: &str, after: &str) -> Option<Job> {
    let path = given.about.strip_prefix("repos/{owner}/{repo}/")?;
    let branch = path.strip_prefix(before)?.strip_suffix(after)?;
    if branch.is_empty() || branch.contains(['/', '?', '#']) {
        return None;
    }
    let why = "no port says yet what a branch requires of a pull request";
    Some(Box::new(move |_| Err(Stop::Unsupported(why))))
}
