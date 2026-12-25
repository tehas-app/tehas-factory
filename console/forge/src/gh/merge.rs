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
/// a read of the checks or of the change after them that failed, is UNKNOWN,
/// and standard error says why: a driver that waits for CLEAN would wait for
/// ever and not know for what. The site's own unknown passes, and is not said.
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
        let checks = match read(&c, asks) {
            Ok(checks) => checks,
            Err(why) => {
                let what = match why.forbidden() {
                    true => "the checks may not be read here",
                    false => "the checks could not be read",
                };
                unknown(asks, &format!("{what}: {}", why.said()));
                return Ok((c, UNKNOWN));
            }
        };
        let after = match change::one(no, bodies, asks) {
            Ok(after) => after,
            Err(why) => {
                let what = "the pull request could not be read again after its checks";
                unknown(asks, &format!("{what}: {}", why.said()));
                return Ok((c, UNKNOWN));
            }
        };
        let same = after.head_commit == c.head_commit;
        c = after;
        if same && without_checks(&c).is_none() {
            return Ok((c, of(&checks)));
        }
    }
    let said = without_checks(&c).unwrap_or_else(|| {
        unknown(asks, MOVED);
        UNKNOWN
    });
    Ok((c, said))
}

/// Says why the state is not known, where it is not the site that does not
/// know.
fn unknown(asks: &mut Asks<'_, '_>, why: &str) {
    let note = format!("mergeStateStatus is UNKNOWN: {why}");
    asks.notes.push(note);
}

const MOVED: &str = "the head of the pull request moved each time its checks were read";

/// The checks of the head of `c`. Their sum has to be the sum of the checks
/// that came with it.
fn read(c: &ChangeDigest, asks: &mut Asks<'_, '_>) -> Result<Checks, Stop> {
    let (checks, call) = asks.told(calls::checks(&c.head_commit))?;
    match checks.overall == Overall::of(&checks.runs) {
        true => Ok(checks),
        false => Err(Stop::inconsistent(call)),
    }
}

/// The change `no` and the checks of its head, which did not move while they
/// were read.
pub(super) fn checks(
    no: ChangeNo,
    asks: &mut Asks<'_, '_>,
) -> Result<(ChangeDigest, Checks), Stop> {
    let mut c = change::one(no, false, asks)?;
    for _ in 0..TRIES {
        let checks = read(&c, asks)?;
        let after = change::one(no, false, asks)?;
        if after.head_commit == c.head_commit {
            return Ok((after, checks));
        }
        c = after;
    }
    Err(Stop::unread(MOVED))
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

/// The state by the checks of the head.
fn of(checks: &Checks) -> &'static str {
    match checks.overall {
        Overall::Pass | Overall::None => "CLEAN",
        Overall::Fail | Overall::Pending | Overall::Unknown => "UNSTABLE",
    }
}
