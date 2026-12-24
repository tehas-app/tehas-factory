//! What `label` writes.

use tehas_ports::{Colour, MarkSpec};

use super::issue_writes::mark_name;
use super::line::{Flag, Given, Job, Line, Stop};
use crate::calls;

pub(super) const LINES: &[Line] = &[Line {
    id: "label-create",
    words: &["label", "create"],
    about: true,
    flags: &[
        Flag::must("--color"),
        Flag::with("--description"),
        Flag::bare("--force"),
    ],
    read: Some(create),
}];

/// gh prints nothing where no terminal is. Without `--force` it fails on a
/// label that is there and changes nothing: the port's one call would change
/// it, and its list of marks leaves names out, so the line is refused.
fn create(given: &Given<'_>) -> Option<Job> {
    let (name, colour) = (given.about.to_string(), given.value("--color")?);
    let colour = colour.strip_prefix('#').unwrap_or(colour).to_string();
    // gh leaves a label's text as it is where it is given an empty one.
    let about = given.value("--description").filter(|d| !d.is_empty());
    let about = about.map(str::to_string);
    let force = given.value("--force").is_some();
    Some(Box::new(move |asks| {
        if !force {
            let why = "without --force a label that is there stays as it is, and the adapter's interface cannot hold to that";
            return Err(Stop::Unsupported(why));
        }
        let name = mark_name(&name)?;
        let colour = Colour::new(&colour).map_err(|_| {
            let why = "the color is not six hex digits".to_string();
            Stop::Cannot("refused invalid", why)
        })?;
        asks.ask(calls::ensure_mark(&MarkSpec {
            name,
            colour: Some(colour),
            about,
        }))?;
        Ok(String::new())
    }))
}
