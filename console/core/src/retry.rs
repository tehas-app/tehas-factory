//! The typed rules a read's budget rests on: when a pool is spent and until
//! when, which failures a read is asked again on, and the bounds one caller
//! pays. No case of them runs a process or sleeps: the waits are held as
//! numbers, and the answers are the ports' own names. The words of a failed
//! call decide nothing here: the sites' answers come to these rules typed,
//! as the ports give them.

/// How many times one call is made: itself and the one retry it is owed. A
/// caller that must state the bound it hit reads this rather than its own
/// copy.
pub const ATTEMPTS_PER_CALL: u32 = 2;

/// How many retries one `Budget` holds: the seventh ask is refused rather
/// than made, and the budget stops it rather than the adapter.
pub const RETRIES_PER_CALLS: u32 = 6;

/// The whole seconds a limit that named no reset time holds its budget out.
/// An `until` not ahead of now holds nothing at all: the pool reads healthy
/// again at once and a limited host asks again. A minute is the span the
/// sandbox's limiter resets on, the same span the gh of the plugin's kit
/// waits out of its own: a hold shorter than that clears nothing it waits for,
/// and a longer one idles on no word the answer gave. The one owner of the
/// number: the readers of a limit answer ask [`spent`] - here and
/// `console/ops/src/curl.rs` - and the adapter's cap of a far reset is its
/// own (`console/github/src/rate.rs`).
pub const SPENT_FLOOR: i64 = 60;

/// `pool` spent at `now`: out until `until` - the reset time the answer
/// named, or a `retry-after` count of seconds past `now` - and until
/// [`SPENT_FLOOR`] past `now` when it named none or one already past. No
/// limit holds a budget for less than the floor; a cap on a named time far
/// off is the adapter's to add, over the value this gives.
pub fn spent(pool: tehas_ports::Pool, now: i64, until: Option<i64>) -> tehas_ports::Outcome {
    let until = until
        .filter(|&u| u > now)
        .unwrap_or_else(|| now.saturating_add(SPENT_FLOOR));
    tehas_ports::Outcome::Spent {
        pool,
        until: tehas_ports::At::new(until),
    }
}

/// Whether the rate headers of an answer say a limit, and until when: the one
/// owner of how a header says it. None is no limit. `Some(until)` is a limit
/// that holds until the reset time when `remaining` is "0" and `reset`
/// parses, else `now` plus a `retry-after` count of seconds that parses, else
/// None, which [`spent`]'s floor holds. A `remaining` of "0" says a limit,
/// and so does any `retry-after` given, even an empty one or a date. A
/// reader that cannot tell an absent header from an empty one (curl's
/// `%header{}`) passes None for an empty field. The floor and the hold stay
/// [`spent`]'s; the cap on a far reset stays the adapter's.
pub fn header_limit(
    remaining: Option<&str>,
    reset: Option<&str>,
    after: Option<&str>,
    now: i64,
) -> Option<Option<i64>> {
    let out = remaining == Some("0");
    if !out && after.is_none() {
        return None;
    }
    let reset = reset.and_then(|v| v.parse::<i64>().ok()).filter(|_| out);
    let after = after.and_then(|v| v.parse::<i64>().ok());
    Some(reset.or_else(|| after.map(|a| now.saturating_add(a))))
}

/// A read owed one more ask: a passing failure, never a refusal or a spent
/// pool. The ports' words for the bad minute a read is asked again on.
pub fn passing(o: &tehas_ports::Outcome) -> bool {
    matches!(
        o,
        tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Server | tehas_ports::Passing::Timeout,
            ..
        }
    )
}

/// Ask, and once more where the first failure is passing. Reads only: a
/// caller asks a read again, never a write.
pub fn again<T>(mut ask: impl FnMut() -> tehas_ports::Got<T>) -> tehas_ports::Got<T> {
    let first = ask();
    match &first {
        Err(o) if passing(o) => ask(),
        _ => first,
    }
}

/// As [`again`], for a read that may need the whole time of its call: one
/// that timed out is not asked a second time, which would take as long again.
/// The next run asks.
pub fn again_in_time<T>(mut ask: impl FnMut() -> tehas_ports::Got<T>) -> tehas_ports::Got<T> {
    let first = ask();
    match &first {
        Err(tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Server,
            ..
        }) => ask(),
        _ => first,
    }
}

/// Why a run of asks stopped: the answer it kept, or the bound, the clock or
/// the budget that refused the retry a rule asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// The answer the rule kept: nothing more was owed the call.
    Answered,
    /// A retry was asked for and the call had already made its
    /// `ATTEMPTS_PER_CALL` attempts.
    AtCap,
    /// A retry was asked for and no clock could measure the wait for it.
    NoClock,
    /// A retry was asked for and the `Budget` of the poll was spent.
    NoBudget,
}

/// The retries one run pays for, whatever the order of its asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    left: u32,
}

impl Default for Budget {
    fn default() -> Budget {
        Budget::new()
    }
}

impl Budget {
    /// The whole budget of one `Calls`.
    pub fn new() -> Budget {
        Budget {
            left: RETRIES_PER_CALLS,
        }
    }

    /// The retries this budget has left, which is what a test reads and a log
    /// line may want.
    pub fn left(&self) -> u32 {
        self.left
    }

    /// Spend one retry, giving whether the budget had it to give. A call told
    /// no retry keeps the answer of the attempt already made.
    pub fn spend(&mut self) -> bool {
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_headers_of_an_answer_say_a_limit_and_until_when() {
        let reset = (NOW + 600).to_string();
        let said = |r, t, a| header_limit(r, t, a, NOW);
        assert_eq!(said(Some("0"), Some(&*reset), None), Some(Some(NOW + 600)));
        assert_eq!(said(Some("0"), None, None), Some(None));
        assert_eq!(said(Some("0"), Some("soon"), None), Some(None));
        assert_eq!(said(None, None, Some("30")), Some(Some(NOW + 30)));
        let date = "Wed, 21 Oct 2026 07:28:00 GMT";
        assert_eq!(said(None, None, Some(date)), Some(None));
        assert_eq!(said(None, None, Some("")), Some(None));
        assert_eq!(
            said(Some("0"), Some(&*reset), Some("30")),
            Some(Some(NOW + 600))
        );
        assert_eq!(said(Some("57"), Some(&*reset), None), None);
        assert_eq!(said(None, None, None), None);
    }

    /// The rule the poll's reads ask: a passing failure is asked once more,
    /// and a refusal, a spent pool, an unreachable host and an unread answer
    /// are not.
    #[test]
    fn a_passing_read_is_asked_once_more_and_a_refusal_never() {
        use tehas_ports::{At, Outcome, Passing, Pool, Refusal, Sent, Unread};
        let passing = [
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::No,
            },
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No,
            },
        ];
        let held = [
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
            Outcome::Refused(Refusal::Unknown),
            Outcome::Spent {
                pool: Pool::Calls,
                until: At::new(NOW),
            },
            Outcome::Unread(Unread::Malformed),
        ];
        for o in &passing {
            let mut outs = vec![Some(o.clone()), None].into_iter();
            let mut asks = 0;
            let got: tehas_ports::Got<u32> = again(|| {
                asks += 1;
                match outs.next().flatten() {
                    Some(o) => Err(o),
                    None => Ok(7),
                }
            });
            assert_eq!(asks, 2, "{o:?} owed no second ask");
            assert_eq!(got, Ok(7));
        }
        for o in &held {
            let mut outs = vec![Some(o.clone()), Some(o.clone())].into_iter();
            let mut asks = 0;
            let got: tehas_ports::Got<u32> = again(|| {
                asks += 1;
                match outs.next().flatten() {
                    Some(o) => Err(o),
                    None => Ok(7),
                }
            });
            assert_eq!(asks, 1, "{o:?} was asked again");
            assert_eq!(got, Err(o.clone()));
        }
    }

    /// A read that may need its call's whole time is asked once more where
    /// the site failed it, and not where its time was over.
    #[test]
    fn a_long_read_that_timed_out_is_asked_once() {
        use tehas_ports::{Outcome, Passing, Sent};
        for (why, most) in [
            (Passing::Server, 2),
            (Passing::Timeout, 1),
            (Passing::Unreachable, 1),
        ] {
            let mut asks = 0;
            let failed = Outcome::Unavailable {
                why,
                sent: Sent::No,
            };
            let got: tehas_ports::Got<u32> = again_in_time(|| {
                asks += 1;
                Err(failed.clone())
            });
            assert_eq!((asks, got), (most, Err(failed)));
        }
    }

    /// The whole second every case reads an answer at: a spent budget's
    /// `until` is held from here.
    const NOW: i64 = 1_800_000_000;

    /// The `until` a spent outcome holds, the case's fail on anything else.
    fn held_until(o: tehas_ports::Outcome) -> i64 {
        match o {
            tehas_ports::Outcome::Spent { until, .. } => until.secs(),
            o => panic!("{o:?} is no spent budget"),
        }
    }

    #[test]
    fn a_reset_the_answer_named_is_kept_and_the_floor_holds_what_named_none() {
        // The one rule every reader of a limit asks of `spent`: a reset
        // ahead of now stands as the answer gave it, and only a none or one
        // already past takes the floor. The adapter's cap of a far reset is
        // its own, held in its rate.rs and pinned there.
        assert_eq!(
            held_until(spent(tehas_ports::Pool::Calls, NOW, Some(NOW + 600))),
            NOW + 600
        );
        assert_eq!(
            held_until(spent(tehas_ports::Pool::Calls, NOW, Some(NOW + 5))),
            NOW + 5,
            "a short real reset stays short"
        );
        assert_eq!(
            held_until(spent(tehas_ports::Pool::Calls, NOW, None)),
            NOW + SPENT_FLOOR
        );
        for past in [NOW, NOW - 5, 0, i64::MIN] {
            assert_eq!(
                held_until(spent(tehas_ports::Pool::Calls, NOW, Some(past))),
                NOW + SPENT_FLOOR,
                "a reset at {past} holds nothing of itself"
            );
        }
    }

    #[test]
    fn a_default_budget_is_the_whole_budget() {
        assert_eq!(Budget::default(), Budget::new());
        assert_eq!(Budget::default().left(), RETRIES_PER_CALLS);
    }
}

/// The bound of a `Budget`: no spending underflows it and none pays out what
/// it does not hold.
#[cfg(kani)]
mod proofs {
    use super::*;

    /// A budget with any number left neither underflows nor pays more than
    /// it holds.
    #[kani::proof]
    fn spend_takes_one_retry_or_refuses() {
        let left: u32 = kani::any();
        let mut b = Budget { left };
        let paid = b.spend();
        assert_eq!(paid, left > 0);
        assert_eq!(b.left(), if paid { left - 1 } else { 0 });
        kani::cover!(paid);
        kani::cover!(!paid);
    }
}
