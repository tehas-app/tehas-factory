//! The fake's runs port, over the world: read only. Its calls go
//! through `Handle::run`, the handle's own, not `Runs::run`.

use super::site::{whole, Handle};
use crate::{Bound, Got, Outcome, Pool, Run, RunFilter, RunId, Runs, Whole};

impl Runs for Handle {
    /// The world's runs the filter takes, the last given first.
    fn runs(&mut self, filter: &RunFilter, bound: Bound) -> Got<Whole<Run>> {
        Handle::run(self, Pool::Calls, |s, _| {
            let taken = s.runs.iter().rev().filter(|r| filter.takes(r));
            whole(taken.cloned().collect(), bound)
        })
    }

    fn run(&mut self, id: RunId) -> Got<Run> {
        Handle::run(self, Pool::Calls, |s, _| {
            s.runs
                .iter()
                .find(|r| r.id == id)
                .cloned()
                .ok_or(Outcome::NotFound)
        })
    }
}
