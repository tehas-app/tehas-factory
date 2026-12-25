//! What `run` reads.

use std::num::NonZeroU32;

use serde_json::json;
use tehas_ports::{Branch, CheckStatus, Conclusion, Run, RunFilter, RunId};

use super::line::{later, Asks, Flag, Given, Job, Line, Object, Stop};
use crate::calls;
use crate::words::json_line;

pub(super) const LINES: &[Line] = &[
    Line {
        id: "run-list",
        words: &["run", "list"],
        about: false,
        flags: &[
            Flag::must("--branch"),
            Flag::must("--limit"),
            Flag::must("--json"),
        ],
        read: Some(list),
    },
    Line {
        id: "run-view",
        words: &["run", "view"],
        about: true,
        flags: &[Flag::must("--json")],
        read: Some(view),
    },
    later("run-view-log-failed"),
];

/// The newest run of a branch. No row of the subset asks for more than one.
fn list(given: &Given<'_>) -> Option<Job> {
    let fields = given.fields(&["conclusion", "databaseId", "status", "url"])?;
    let filter = RunFilter {
        branch: Some(Branch::new(given.value("--branch")?).ok()?),
        ..RunFilter::default()
    };
    let first = given.limit().filter(|n| *n == NonZeroU32::MIN)?;
    Some(Box::new(move |asks| {
        let (took, call) = asks.told(calls::runs(&filter, first))?;
        let cut = took.items.is_empty() && took.more;
        if took.items.len() > 1 || cut || took.items.iter().any(|run| !filter.takes(run)) {
            return Err(Stop::inconsistent(call));
        }
        let rows: Vec<Object> = took.items.iter().map(|r| cells(r, &fields, asks)).collect();
        Ok(json_line(&rows))
    }))
}

fn view(given: &Given<'_>) -> Option<Job> {
    let id = RunId::new(given.number()?)?;
    let fields = given.fields(&["conclusion", "status"])?;
    Some(Box::new(move |asks| {
        let (run, call) = asks.told(calls::run(id))?;
        if run.id != id {
            return Err(Stop::inconsistent(call));
        }
        Ok(json_line(&cells(&run, &fields, asks)))
    }))
}

/// The members of a run, in GitHub's words. A run that has not ended has an
/// empty conclusion, and one whose conclusion the port has no word for has
/// none.
fn cells(run: &Run, fields: &[&str], asks: &mut Asks<'_, '_>) -> Object {
    let (status, conclusion) = match run.status {
        CheckStatus::Queued => ("queued", Some("")),
        CheckStatus::Running => ("in_progress", Some("")),
        CheckStatus::Done(end) => (
            "completed",
            match end {
                Conclusion::Passed => Some("success"),
                Conclusion::Failed => Some("failure"),
                Conclusion::Cancelled => Some("cancelled"),
                Conclusion::Skipped => Some("skipped"),
                _ => None,
            },
        ),
    };
    let mut all = Object::from([
        ("databaseId", json!(run.id.get())),
        ("status", json!(status)),
    ]);
    match conclusion {
        Some(said) => drop(all.insert("conclusion", json!(said))),
        None if fields.contains(&"conclusion") => {
            asks.leave_out("the conclusion of a run that the adapter has no word for");
        }
        None => (),
    }
    match &run.link {
        Some(url) => drop(all.insert("url", json!(url.as_str()))),
        None if fields.contains(&"url") => {
            asks.leave_out("url, where the adapter gives no address of a run");
        }
        None => (),
    }
    all.retain(|name, _| fields.contains(name));
    all
}
