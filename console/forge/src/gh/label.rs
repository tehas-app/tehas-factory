//! What `label` reads.

use serde_json::json;
use tehas_ports::{LabelLeftOut, LabelUnfit, ALL_MAX};

use super::line::{Flag, Given, Job, Line, Object};
use crate::calls;
use crate::exit;
use crate::words::json_line;

pub(super) const LINES: &[Line] = &[Line {
    id: "label-list",
    words: &["label", "list"],
    about: false,
    flags: &[Flag::must("--limit"), Flag::must("--json")],
    read: Some(list),
}];

/// The first names of the project's labels. All of them are asked for: the
/// port gives no first few, and says of the whole list what it leaves out.
fn list(given: &Given<'_>) -> Option<Job> {
    let limit = usize::try_from(given.limit()?.get()).ok()?;
    given.fields(&["name"])?;
    Some(Box::new(move |asks| {
        let read = asks.ask(calls::label_names(ALL_MAX))?;
        if !read.left_out.is_empty() {
            let rows = left_out(&read.left_out);
            asks.notes.push(format!("left out: {rows}"));
            asks.ends = exit::UNREAD;
        }
        let names = read.names.iter().take(limit);
        let rows: Vec<Object> = names
            .map(|name| Object::from([("name", json!(name.as_str()))]))
            .collect();
        Ok(json_line(&rows))
    }))
}

/// The labels that are not printed, counted by reason.
fn left_out(all: &[LabelLeftOut]) -> String {
    let said = all.iter().map(|l| {
        let labels = if l.count == 1 { "label" } else { "labels" };
        let why = match l.why {
            LabelUnfit::Empty => "with no name",
            LabelUnfit::TooLong => "with a name that is too long",
            LabelUnfit::Control => "with a control character in the name",
            _ => "for a reason that this program does not know",
        };
        format!("{} {labels} {why}", l.count)
    });
    said.collect::<Vec<_>>().join(", ")
}
