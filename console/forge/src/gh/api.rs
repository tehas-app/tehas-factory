//! `api`: the one path that is served, and the two that wait.

use super::line::{later, Flag, Given, Job, Line, Stop};
use crate::calls;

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
    let asked = given.about.strip_prefix("repos/")?;
    let (owner, name) = asked.split_once('/')?;
    let whole = !owner.is_empty() && !name.is_empty() && !name.contains(['/', '?', '#']);
    if !whole || given.value("--jq") != Some(".private") {
        return None;
    }
    let asked = asked.to_string();
    Some(Box::new(move |asks| {
        let facts = asks.ask(calls::facts())?;
        if !facts.name.as_str().eq_ignore_ascii_case(&asked) {
            return Err(Stop::Cannot(
                "refused",
                "it is not this container's project, and no other is served".to_string(),
            ));
        }
        Ok(format!("{}\n", !facts.public))
    }))
}
