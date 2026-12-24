//! gh's `mergeStateStatus`. A driver merges on CLEAN, so CLEAN is said only
//! of a head whose own checks were read, and that was still the head after.

use tehas_ports::{ChangeDigest, ChangeNo, ChangeState, Checks, Mergeable, NotMergeable, Overall};

use super::change;
use super::line::{Asks, Stop};
use crate::calls;

/// How often a head that moves is read again.
const TRIES: usize = 3;

/// The change `no`, and what gh says of merging it. The checks are of the
/// very head commit the change is printed with. A head that keeps moving, or
/// a read of the checks or of the change after them that failed, is UNKNOWN.
pub(super) fn told(
    no: ChangeNo,
    bodies: bool,
    asks: &mut Asks<'_, '_>,
) -> Result<(ChangeDigest, &'static str), Stop> {
    let mut c = change::one(no, bodies, asks)?;
    for _ in 0..TRIES {
        if let Some(said) = without_checks(&c) {
            return Ok((c, said));
        }
        let Ok(checks) = asks.ask(calls::checks(&c.head_commit)) else {
            return Ok((c, UNKNOWN));
        };
        let Ok(after) = change::one(no, bodies, asks) else {
            return Ok((c, UNKNOWN));
        };
        let same = after.head_commit == c.head_commit;
        c = after;
        if same && without_checks(&c).is_none() {
            return Ok((c, of(&checks)));
        }
    }
    let said = without_checks(&c).unwrap_or(UNKNOWN);
    Ok((c, said))
}

const UNKNOWN: &str = "UNKNOWN";

/// The state where the checks do not decide it. The port has one word, that
/// it can merge, for a change whose checks passed and for one whose checks
/// run or failed while none is required: for those it is None.
fn without_checks(c: &ChangeDigest) -> Option<&'static str> {
    if c.state != ChangeState::Open {
        return Some(UNKNOWN);
    }
    match c.merge_state {
        Mergeable::Yes if c.draft => Some("DRAFT"),
        Mergeable::Yes => None,
        Mergeable::Unknown => Some(UNKNOWN),
        Mergeable::No(why) => Some(match why {
            NotMergeable::Conflict => "DIRTY",
            NotMergeable::Behind => "BEHIND",
            NotMergeable::Draft => "DRAFT",
            NotMergeable::Blocked | NotMergeable::ChecksFailing | NotMergeable::ReviewWanted => {
                "BLOCKED"
            }
            _ => UNKNOWN,
        }),
    }
}

/// The state by the checks of the head. Their sum has to be the sum of the
/// checks that came with it.
fn of(checks: &Checks) -> &'static str {
    if checks.overall != Overall::of(&checks.runs) {
        return UNKNOWN;
    }
    match checks.overall {
        Overall::Pass | Overall::None => "CLEAN",
        Overall::Fail | Overall::Pending | Overall::Unknown => "UNSTABLE",
    }
}
