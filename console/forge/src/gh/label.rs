//! What `label` reads.

use super::line::{Flag, Given, Job, Line, Stop};

pub(super) const LINES: &[Line] = &[Line {
    id: "label-list",
    words: &["label", "list"],
    about: false,
    flags: &[Flag::must("--limit"), Flag::must("--json")],
    read: Some(list),
}];

/// Not answered yet, and nothing is asked: the port's list of marks has
/// tehas's own labels by what they mean and leaves out, without a word, each
/// one whose name no mark can have. Printed, a short list would look whole.
fn list(given: &Given<'_>) -> Option<Job> {
    given.limit()?;
    given.fields(&["name"])?;
    let why = "the adapter's interface does not give the labels' own names yet";
    Some(Box::new(move |_| Err(Stop::Unsupported(why))))
}
