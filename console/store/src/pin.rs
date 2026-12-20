//! The project's id setup records (#3437): the one writer of the row
//! `project_id` of `meta`.
//!
//!   store project-pin <id>
//!     Records the project's own id on its site, as the code host's facts
//!     give it, where none is on record. The same id again stands, and the
//!     answer says nothing changed; another id is refused, exit 1, and the
//!     id on record stays: the project reached is not the one setup
//!     recorded. A write handle is pinned to the id on record.
//!   store project-pin --show
//!     The id on record, null for none. Read from a store `migrate` has not
//!     brought forward yet as well: `tehas update` asks it before the
//!     migration, also after an update that was cut between the two.
//!
//! The answer is the id on record after the call and whether the call
//! changed it.

use crate::verbs::{j, line, Args, Fail, Kind, Q};
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

/// The verb's name.
const VERB: &str = "project-pin";

/// The most bytes an id holds.
const MOST: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum Call {
    /// Record the id, or find it on record.
    Pin(String),
    /// The id on record.
    Show,
}

pub fn parse(name: &str, rest: &[String]) -> Option<Result<Call, String>> {
    (name == VERB).then(|| args(rest))
}

/// An id as the store keeps it: not empty, at most `MOST` bytes, and no
/// white space or control character, so it stands on one line as given.
fn id(s: &str) -> Option<String> {
    let fits = !s.is_empty() && s.len() <= MOST;
    let plain = s.chars().all(|c| !c.is_whitespace() && !c.is_control());
    (fits && plain).then(|| s.to_string())
}

fn args(rest: &[String]) -> Result<Call, String> {
    let a = Args::parse(VERB, rest, &[("--show", Kind::Switch)], true)?;
    match (a.issue.as_deref(), a.has("--show")) {
        (Some(_), true) => Err(a.usage("--show", "is not taken with <id>")),
        (None, true) => Ok(Call::Show),
        (None, false) => Err(a.usage("<id>", "or --show is required")),
        (Some(given), false) => id(given).map(Call::Pin).ok_or_else(|| {
            a.usage(
                "<id>",
                "is not an id: one word of at most 128 bytes, no control character",
            )
        }),
    }
}

pub fn run(home: &Path, call: &Call) -> Result<String, Fail> {
    match call {
        Call::Pin(given) => crate::verbs::write(home, |c| pin(c, given)),
        Call::Show => crate::verbs::look_before_migrate(home, |c| {
            let held = on_record(c)?;
            Ok(line(VERB, &[("id", j(held)), ("changed", j(false))]))
        }),
    }
}

/// The id on record.
fn on_record(c: &Connection) -> Result<Option<String>, Fail> {
    c.query_row("SELECT value FROM meta WHERE key = 'project_id'", [], |r| {
        r.get(0)
    })
    .optional()
    .q()
}

fn pin(c: &Connection, given: &str) -> Result<String, Fail> {
    let changed = match on_record(c)? {
        Some(held) if held == given => false,
        Some(_) => {
            return Err((
                1,
                format!(
                    "{VERB}: the project reached is not the one setup recorded; its id differs from the id on record"
                ),
            ))
        }
        None => {
            c.execute(
                "INSERT INTO meta (key, value) VALUES ('project_id', ?1)",
                params![given],
            )
            .q()?;
            true
        }
    };
    Ok(line(VERB, &[("id", j(given)), ("changed", j(changed))]))
}
