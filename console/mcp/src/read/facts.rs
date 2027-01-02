//! The facts of a route: those of its tool, by the same function and under the
//! route's own names, and only when they are what api/ promises.

use super::refusal::{Refusal, Source};
use super::routes::{Asked, Route};
use super::schema;
use crate::error::{Fault, ReadError, SourceFile};
use crate::logs::{self, LogArgs};
use crate::tools::{self, Call, Dirs, Output};
use serde_json::json;

/// The body of the answer, whole. `turn` gives the turn to read and mask the
/// log that was found, and is asked for the log route alone. `turn_for_size` gives
/// one for the size of a log, and is asked for a run alone.
pub(crate) fn answer<T, S>(
    dirs: &Dirs,
    asked: &Asked,
    turn: impl FnOnce(&logs::Log) -> Result<T, Refusal>,
    turn_for_size: impl FnMut() -> Result<S, Refusal>,
) -> Result<Vec<u8>, Refusal> {
    let route = asked.route();
    // To the tools, a folder of logs that is away is one with no log yet.
    if route.source() == Source::Logs {
        std::fs::read_dir(&dirs.logs).map_err(|_| Refusal::NoSource(Source::Logs))?;
    }
    let output = match asked.call() {
        Call::Log(log) => log_of(dirs, log, turn)?,
        run @ Call::ReadSession(_) => tools::answer_in_turn(dirs, run, turn_for_size)?.0,
        call => match tools::answer(dirs, call) {
            Ok((output, _)) => output,
            // The dispatcher writes its log at its first poll.
            Err(why) if route == Route::Decisions && is_no_log_yet(&why) => {
                Output::Json(json!({"api": 1, "decisions": [], "whole": true}))
            }
            Err(why) => return Err(why.into()),
        },
    };
    let Output::Json(mut facts) = output else {
        return Err(Refusal::NoSource(route.source()));
    };
    if let Some((tools, own)) = route.renames() {
        if let Some(named) = facts.as_object_mut().and_then(|all| all.remove(tools)) {
            if route.keeps_the_tools_name() {
                facts[tools] = named.clone();
            }
            facts[own] = named;
        }
    }
    if !schema::of(route).fits(&facts) {
        return Err(Refusal::NoSource(route.source()));
    }
    Ok(facts.to_string().into_bytes())
}

/// The log is found first: one that is not there waits for no turn. The turn
/// ends with the masking, before the answer is written and sent.
fn log_of<T>(
    dirs: &Dirs,
    asked: &LogArgs,
    turn: impl FnOnce(&logs::Log) -> Result<T, Refusal>,
) -> Result<Output, Refusal> {
    let log = logs::find(dirs, asked)?;
    let _turn = turn(&log)?;
    Ok(log.read()?)
}

fn is_no_log_yet(why: &ReadError) -> bool {
    matches!(why, ReadError::Source(bad)
        if bad.fault == Fault::Missing && matches!(bad.file, SourceFile::Log(_)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::world::{World, ERR};
    use std::path::PathBuf;

    /// A turn that puts another text into the log when it is given back.
    struct Turn(PathBuf);

    impl Drop for Turn {
        fn drop(&mut self) {
            std::fs::write(&self.0, "read after the turn\n").unwrap();
        }
    }

    /// The harm: a log is read and masked after its turn, so the keys do not go in
    /// turns, and a read waits without an end.
    #[test]
    fn a_log_is_read_within_its_turn() {
        let world = World::new("in-turn");
        let dirs = &world.factory.dirs;
        let at = dirs.logs.join(ERR);
        std::fs::write(&at, "read within the turn\n").unwrap();
        let args = json!({"id": "work-7-1792485967", "file": "err"});
        let Ok(Call::Log(asked)) = Call::read("factory_log", &args.into()) else {
            panic!("it is no call for a log");
        };
        let Ok(Output::Json(got)) = log_of(dirs, &asked, |_| Ok(Turn(at.clone()))) else {
            panic!("no log");
        };
        assert_eq!(got["text"], "read within the turn\n");
        // And it is given back.
        assert_eq!(
            std::fs::read_to_string(&at).unwrap(),
            "read after the turn\n"
        );
    }
}
