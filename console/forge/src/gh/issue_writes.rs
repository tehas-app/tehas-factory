//! What `issue` writes: an issue, its text, a comment and its labels. Each
//! line makes one write, and makes it once.

use tehas_ports::{BlueprintNo, Mark, MarkName};

use super::issue::key;
use super::line::{Flag, Given, Job, Line, Stop};
use crate::calls;
use crate::words::one_line;

pub(super) const LINES: &[Line] = &[
    Line {
        id: "issue-create",
        words: &["issue", "create"],
        about: false,
        flags: &[
            Flag::must("--title"),
            Flag::must("--body-file"),
            Flag {
                many: true,
                ..Flag::with("--label")
            },
        ],
        read: Some(create),
    },
    Line {
        id: "issue-edit",
        words: &["issue", "edit"],
        about: true,
        flags: &[
            Flag::with("--body-file"),
            Flag::with("--add-label"),
            Flag::with("--remove-label"),
        ],
        read: Some(edit),
    },
    Line {
        id: "issue-comment",
        words: &["issue", "comment"],
        about: true,
        flags: &[Flag::must("--body-file")],
        read: Some(comment),
    },
];

/// With a label it is refused before anything is asked: the port opens an
/// issue without one, and a label set by a second write could fail with the
/// issue already open.
fn create(given: &Given<'_>) -> Option<Job> {
    let title = given.value("--title")?.to_string();
    let path = given.value("--body-file")?.to_string();
    if given.value("--label").is_some() {
        let why = "the adapter's interface opens an issue without labels";
        return Some(Box::new(move |_| Err(Stop::Unsupported(why))));
    }
    Some(Box::new(move |asks| {
        if title.is_empty() {
            return Err(Stop::Cannot("usage", "title can't be blank".to_string()));
        }
        let body = asks.body(&path)?;
        let posted = asks.ask(calls::open_blueprint(&title, body))?;
        Ok(address(posted.link.as_str()))
    }))
}

/// One change a line, as the subset has it.
fn edit(given: &Given<'_>) -> Option<Job> {
    let no = BlueprintNo::new(given.number()?)?;
    let said = |flag| given.value(flag).map(str::to_string);
    let (put, taken) = (said("--add-label"), said("--remove-label"));
    match (said("--body-file"), put, taken) {
        (Some(path), None, None) => Some(Box::new(move |asks| {
            let body = asks.body(&path)?;
            let link = asks.ask(calls::edit(no, &body))?;
            Ok(address(link.as_str()))
        })),
        (None, Some(name), None) => Some(label(no, name, true)),
        (None, None, Some(name)) => Some(label(no, name, false)),
        _ => None,
    }
}

/// Puts a label on an issue, or takes it off. gh prints the issue's address,
/// which the port does not answer the write with: it is asked for first, so
/// that nothing can fail once the write is made. A cycle's label changes are
/// refused by its host.
fn label(no: BlueprintNo, name: String, on: bool) -> Job {
    Box::new(move |asks| {
        let mark = Mark::Project(mark_name(&name)?);
        let link = asks.ask(calls::link(no))?;
        asks.ask(calls::set_mark(&key(no), &mark, on))?;
        Ok(match link {
            Some(link) => address(link.as_str()),
            None => {
                asks.leave_out("the address, where the adapter gives none of an issue");
                String::new()
            }
        })
    })
}

/// A label's name as the port takes one. gh reads a comma as the end of a
/// name, and no name here has one.
pub(super) fn mark_name(name: &str) -> Result<MarkName, Stop> {
    let why = "the adapter's interface takes a label's name of letters, digits, spaces and - _ : . / alone, 50 at most";
    MarkName::new(name).map_err(|_| Stop::Unsupported(why))
}

fn comment(given: &Given<'_>) -> Option<Job> {
    let no = BlueprintNo::new(given.number()?)?;
    let path = given.value("--body-file")?.to_string();
    Some(Box::new(move |asks| {
        let body = asks.body(&path)?;
        let posted = asks.ask(calls::comment(no, &body))?;
        Ok(address(posted.link.as_str()))
    }))
}

/// What gh prints of a write: where a person opens what it made.
pub(super) fn address(link: &str) -> String {
    format!("{}\n", one_line(link))
}
