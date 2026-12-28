//! The facts of a route: those of its tool, by the same function, and only
//! when they are what api/ promises.

use super::refusal::{Refusal, Source};
use super::routes::{Asked, Route};
use super::schema;
use crate::error::{Fault, ReadError, SourceFile};
use crate::tools::{self, Dirs, Output};
use serde_json::{json, Value};
use tehas_core::time::from_iso;

/// The body of the answer, whole.
pub(crate) fn answer(dirs: &Dirs, asked: &Asked) -> Result<Vec<u8>, Refusal> {
    let route = asked.route();
    // To the tools, a folder of logs that is away is one with no log yet.
    if route.source() == Source::Logs {
        std::fs::read_dir(&dirs.logs).map_err(|_| Refusal::NoSource(Source::Logs))?;
    }
    let mut facts = match tools::answer(dirs, asked.call()) {
        Ok((Output::Json(facts), _)) => facts,
        Ok((Output::Blob { .. }, _)) => return Err(Refusal::NoSource(route.source())),
        // The dispatcher writes its log at its first poll.
        Err(why) if route == Route::Decisions && is_no_log_yet(&why) => {
            json!({"api": 1, "decisions": [], "whole": true})
        }
        Err(why) => return Err(why.into()),
    };
    if route == Route::Status {
        own_up(dirs, &mut facts);
    }
    if !schema::of(route).fits(&facts) {
        return Err(Refusal::NoSource(route.source()));
    }
    Ok(facts.to_string().into_bytes())
}

/// Say in a status what could not be read, as api/ promises it. The tool
/// compares the times that are there alone, and the health run writes an empty
/// list of cycles also when it could not read which run.
fn own_up(dirs: &Dirs, status: &mut Value) {
    let is_time = |v: &Value| v.as_str().and_then(from_iso).is_some();
    if !is_time(&status["queue"]["time"]) || !is_time(&status["generatedAt"]) {
        status["stale"] = true.into();
    }
    let is_known = match tools::read(&dirs.live, "running.json") {
        Ok(view) => view.is_object(),
        // No cycle has run yet.
        Err(ReadError::Source(bad)) => bad.fault == Fault::Missing,
        Err(_) => false,
    };
    if let (false, Some(fields)) = (is_known, status.as_object_mut()) {
        fields.remove("cycles");
    }
}

fn is_no_log_yet(why: &ReadError) -> bool {
    matches!(why, ReadError::Source(bad)
        if bad.fault == Fault::Missing && matches!(bad.file, SourceFile::Log(_)))
}
