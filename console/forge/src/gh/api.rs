//! `api`: the one path that is served, and the two that wait.

use super::line::{later, project, Flag, Given, Job, Line};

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
