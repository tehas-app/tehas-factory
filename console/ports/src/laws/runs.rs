//! Laws of the runs port. A list is whole, so its bound is the lists'
//! law, `lists::past_the_bound_is_unread`, over `Runs::runs`.

use super::{got, hold, Law};
use crate::{Bound, Outcome, RunFilter, RunId, Runs};

/// The runs the filter takes are the fixture's `want`, newest first,
/// each one the filter takes.
pub fn a_list_keeps_its_filter(h: &mut dyn Runs, filter: &RunFilter, want: &[RunId]) -> Law {
    const LAW: &str = "runs::a_list_keeps_its_filter";
    let bound =
        Bound::new(u32::try_from(want.len()).unwrap_or(u32::MAX).max(1)).unwrap_or(crate::ALL_MAX);
    let list = got(LAW, "the list", h.runs(filter, bound))?;
    let ids: Vec<RunId> = list.items().iter().map(|r| r.id).collect();
    hold(ids == want, LAW, || {
        format!("it listed {ids:?}, not {want:?}")
    })?;
    let stray: Vec<RunId> = (list.items().iter())
        .filter(|r| !filter.takes(r))
        .map(|r| r.id)
        .collect();
    hold(stray.is_empty(), LAW, || {
        format!("{stray:?} are not runs the filter takes")
    })
}

/// Each run of a list reads back by its number as the list gave it.
/// The fixture holds at least one run the filter takes.
pub fn a_listed_run_reads_back_the_same(h: &mut dyn Runs, filter: &RunFilter) -> Law {
    const LAW: &str = "runs::a_listed_run_reads_back_the_same";
    let list = got(LAW, "the list", h.runs(filter, crate::ALL_MAX))?;
    hold(!list.items().is_empty(), LAW, || {
        "the fixture lists no run".into()
    })?;
    for listed in list.items() {
        let one = got(LAW, "the run", h.run(listed.id))?;
        hold(one == *listed, LAW, || {
            format!("{:?} reads as {one:?}, listed as {listed:?}", listed.id)
        })?;
    }
    Ok(())
}

/// A number the project has no run of is `NotFound`, never another run.
/// `absent` is a number the fixture holds no run of.
pub fn an_unknown_run_is_not_found(h: &mut dyn Runs, absent: RunId) -> Law {
    const LAW: &str = "runs::an_unknown_run_is_not_found";
    let answer = h.run(absent);
    hold(answer == Err(Outcome::NotFound), LAW, || {
        format!("{absent:?} answered {answer:?}")
    })
}

/// A list the site could not read is an outcome, never an empty list: no
/// caller reads a failure as a branch with no run. `failing` is a handle
/// whose calls fail, as a site down or a credential gone.
pub fn a_failure_is_never_no_runs(failing: &mut dyn Runs) -> Law {
    const LAW: &str = "runs::a_failure_is_never_no_runs";
    let answer = failing.runs(&RunFilter::default(), crate::ALL_MAX);
    hold(answer.is_err(), LAW, || {
        format!("a failing handle answered {answer:?}")
    })
}
