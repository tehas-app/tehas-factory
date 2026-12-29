//! The facts of a route: those of its tool, by the same function and under the
//! route's own names, and only when they are what api/ promises.

use super::refusal::{Refusal, Source};
use super::routes::{Asked, Route};
use super::schema;
use crate::error::{Fault, ReadError, SourceFile};
use crate::tools::{self, Dirs, Output};
use serde_json::json;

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
    if let Some((tools, own)) = route.renames() {
        if let Some(named) = facts.as_object_mut().and_then(|all| all.remove(tools)) {
            facts[own] = named;
        }
    }
    if !schema::of(route).fits(&facts) {
        return Err(Refusal::NoSource(route.source()));
    }
    Ok(facts.to_string().into_bytes())
}

fn is_no_log_yet(why: &ReadError) -> bool {
    matches!(why, ReadError::Source(bad)
        if bad.fault == Fault::Missing && matches!(bad.file, SourceFile::Log(_)))
}
