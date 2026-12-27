//! What the lines that read a change and those that write one share: its
//! number, its state, the read of one change, and which change is the current
//! branch's.

use tehas_ports::{
    ChangeDigest, ChangeFilter, ChangeNo, ChangeState, ChangeStates, Outcome, ALL_MAX,
};

use super::line::{Asks, Given, Stop};
use crate::calls;
use crate::words::one_line;

/// The number of the change the line is about.
pub(super) fn number(given: &Given<'_>) -> Option<ChangeNo> {
    ChangeNo::new(given.number()?)
}

pub(super) fn state(state: &ChangeState) -> &'static str {
    match state {
        ChangeState::Open => "OPEN",
        ChangeState::Merged { .. } => "MERGED",
        ChangeState::Closed { .. } => "CLOSED",
    }
}

/// The change `no`, with its body where `bodies` asks for it. It is asked for
/// as a list of one: the read of a change alone takes its files, reviews and
/// comments too, and fails where one of those is too long.
pub(super) fn one(
    no: ChangeNo,
    bodies: bool,
    asks: &mut Asks<'_, '_>,
) -> Result<ChangeDigest, Stop> {
    let filter = ChangeFilter {
        states: ChangeStates::All,
        numbers: vec![no],
        bodies,
        ..ChangeFilter::default()
    };
    let (found, call) = asks.told(calls::changes(&filter, ALL_MAX))?;
    let mut found = found.into_items();
    match (found.pop(), found.is_empty()) {
        (None, _) => Err(Stop::outcome(call, Outcome::NotFound)),
        (Some(change), true) if change.no == no => Ok(change),
        _ => Err(Stop::inconsistent(call)),
    }
}

/// The change of the branch that is checked out, as gh picks it: from this
/// project and not from a fork whose branch has the same name, an open one
/// before the others, then the newest. A merged or closed one of the default
/// branch is nobody's.
///
/// The local branch's name is taken for the name at the code host. gh reads
/// the branch's upstream from git's settings too.
pub(super) fn current(asks: &mut Asks<'_, '_>) -> Result<ChangeDigest, Stop> {
    let branch = asks.branch()?;
    let filter = ChangeFilter {
        states: ChangeStates::All,
        head: Some(branch.clone()),
        ..ChangeFilter::default()
    };
    let (found, call) = asks.told(calls::changes(&filter, ALL_MAX))?;
    if found.items().iter().any(|c| c.head != branch) {
        return Err(Stop::inconsistent(call));
    }
    let open = |c: &ChangeDigest| c.state == ChangeState::Open;
    let own = found.into_items().into_iter().filter(|c| !c.from_fork);
    match own.max_by_key(|c| (open(c), c.created.secs(), c.no.get())) {
        Some(change) if open(&change) => Ok(change),
        Some(change) if asks.ask(calls::facts())?.default_branch != branch => Ok(change),
        _ => Err(Stop::Cannot(
            "not-found",
            format!(
                "no pull requests found for branch \"{}\"",
                one_line(branch.as_str())
            ),
        )),
    }
}
