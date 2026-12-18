//! The typed rules a read's budget rests on: when a pool is spent and until
//! when, which failures a read is asked again on, and the bounds one caller
//! pays. No case of them runs a process or sleeps: the waits are held as
//! numbers, and the answers are the ports' own names.

use tehas_ports::Sent;

/// How many times one call is made: itself and the one retry it is owed. A
/// caller that must state the bound it hit reads this rather than its own
/// copy.
pub const ATTEMPTS_PER_CALL: u32 = 2;

/// How many retries one `Budget` holds: the seventh ask is refused rather
/// than made, and the budget stops it rather than the adapter.
pub const RETRIES_PER_CALLS: u32 = 6;

/// Where a lower-case line names an HTTP status: `"http "` and the three
/// digits after it, with nothing glued around them. A byte that is a further
/// digit (`"http 5022"`) or a letter (`"0http 502"`) is no status: only a bare
/// three-digit run of gh's own says what a call got, so a body that merely
/// carries `"502"` is no server failure and a malformed run is not read as
/// one. Whether the number is a status at all is `class_of`'s question, not
/// this one. The scan is the one `console/core/src/forge.rs`'s `find_http`
/// makes and `read/run.rs`'s `gh_why` reports, and
/// `status_agrees_with_what_the_poll_logs` pins the two reads against each
/// other so the rule cannot drift from what the poll logs. Promoting the one
/// reader into `tehas_core` is #943's, and the glued-token cases below are what
/// it carries with it.
fn http_of(line: &str) -> Option<u32> {
    let b = line.as_bytes();
    let head = b"http ";
    let mut i = 0;
    while i + head.len() + 3 <= b.len() {
        let glued_before = i > 0 && b[i - 1].is_ascii_alphanumeric();
        let glued_after = i + head.len() + 3 < b.len() && b[i + 8].is_ascii_digit();
        if b[i..i + head.len()] == head[..]
            && b[i + 5..i + 8].iter().all(u8::is_ascii_digit)
            && !glued_before
            && !glued_after
        {
            let d = &b[i + 5..i + 8];
            return Some(
                u32::from(d[0] - b'0') * 100 + u32::from(d[1] - b'0') * 10 + u32::from(d[2] - b'0'),
            );
        }
        i += 1;
    }
    None
}

/// What a status says the answer is. The classes are the rule's, not the
/// numbers': a 5xx is a class, and a number outside the band of a real status
/// is no class at all. The order is the weight the rule gives them, highest
/// first, and is the answer to "which line wins when one answer names two":
/// see `owed_a_retry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    /// A number no status is: `"http 052"`, `"http 999"`. It explains nothing
    /// and decides nothing, as no status does.
    Nothing,
    /// A 403 that says no limit: the one 4xx that names neither a state of the
    /// object nor a fault, and the one a retry is owed.
    Unknown403,
    /// A server's own failure: a 5xx.
    Server,
    /// A state of the object asked for: a 404, a 422.
    State,
    /// A limit, plain or secondary: gh's own words, or a bare 429 without them.
    Limit,
}

/// The class of one status. The order of `Class` is the weight the rule gives
/// each, so which class wins when one answer names two is that list read from
/// the top: a limit above a state, a state above a server failure, and a bare
/// 403 above nothing but a number no status is. A limit outranks everything
/// because an answer that says "rate limit" has already explained why it
/// failed; a state outranks a server failure because an answer that knows the
/// object is no fault, whichever line carried which. The 403 is the one 4xx
/// that names no state, since a refusal for a policy can be transient; it does
/// say a limit when the answer says the words, and is then a limit as a 429 is,
/// as `host/sandbox/gh-shim` reads it.
fn class_of(code: u32, limited: bool) -> Class {
    if code == 429 || (limited && code == 403) {
        Class::Limit
    } else if code == 403 {
        Class::Unknown403
    } else if (400..=499).contains(&code) {
        Class::State
    } else if (500..=599).contains(&code) {
        Class::Server
    } else {
        Class::Nothing
    }
}

/// What one reading of an error stream said.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Said {
    /// The class of the answer: the highest its lines named. This is what the
    /// rule decides on.
    class: Class,
    /// The first status the answer named; None when no line named one, and none
    /// when no line named a number a status is. A word for the log and for a
    /// case that wants to see the number was read, never a second decision:
    /// only `owed_a_retry` names a number, the 403.
    code: Option<u32>,
}

/// What an error stream says of a call, read from one lower-cased copy of it
/// and in one pass, so the words that decide a class and the number that
/// decides it come off the same reading. `host/sandbox/gh-shim` reads the same
/// stream whole: its `case` is `*http\ 429*` or `*http\ 403*rate\ limit*` over
/// the lower-cased answer, so the limit words and the number of a 403 are read
/// together there and here, whichever line each came on.
///
/// The class of the answer is the highest its lines name, not the first of
/// them: a 404 on any line holds a 5xx on another, and a limit anywhere holds
/// both.
fn read_of(err: &str) -> Said {
    let low = err.to_ascii_lowercase();
    // The words gh prints for a limit need no status line of their own: an
    // answer that says them is a limit whether or not it named a number, which
    // is the whole-stream `case` of the shim read the same way.
    let limited = crate::forge::limit_said(&low).is_some();
    let mut class = if limited {
        Class::Limit
    } else {
        Class::Nothing
    };
    let mut code = None;
    for line in low.lines() {
        let Some(s) = http_of(line) else {
            continue;
        };
        let said = class_of(s, limited);
        // A number no status is names nothing and carries no word: an answer
        // that says "http 052" has said nothing about itself.
        if said == Class::Nothing {
            continue;
        }
        // The first status of gh's own is the number kept, whatever class its
        // line named; a later line can raise the class of the answer and never
        // replace it. So the order gh printed its lines in decides nothing.
        code = code.or(Some(s));
        class = class.max(said);
    }
    Said { class, code }
}

/// Whether a failed write or push was GitHub's fault (#1726): a 5xx, a 429 or
/// a 403 that names a limit, as gh or git said it, or a timeout or a
/// connection error. A 4xx that names a state or no limit is the request's
/// own, and wins over a 5xx on another line, as `owed_a_retry` reads it. A
/// failure that says none of these is not GitHub's. The text is read to a
/// ports outcome and the named question [`tehas_ports::Outcome::sites_fault`]
/// answers it: this file turns words into names, and whose-fault-it-was is
/// decided once, on the ports.
pub fn githubs_fault(err: &str) -> bool {
    outcome_of(err, Sent::No, 0).sites_fault()
}

/// The words of a call that took too long, and of one whose connection
/// failed, as gh and git say them.
const SLOW: [&str; 3] = ["timed out", "timeout", "time out"];
const DOWN: [&str; 6] = [
    "connection reset",
    "connection refused",
    "connection closed",
    "could not resolve host",
    "no such host",
    "unexpected eof",
];

/// The kind of failure an error names, as the classes above read it: what
/// the health check's fixed line is chosen by (`github_fails`). It decides
/// no retry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// A rate limit, plain or secondary.
    Limit,
    /// A server's own failure.
    Server,
    /// A 4xx: GitHub would not do it.
    Refused,
    /// No answer in time.
    Slow,
    /// No connection, or one that broke.
    Down,
    /// An answer that could not be read.
    Unread,
    /// None of these.
    Other,
}

/// The kind of failure `err` names, as gh or git said it. A status
/// outranks the words.
pub fn fault_of(err: &str) -> Fault {
    // git says its status as `The requested URL returned error: 502`.
    let low = err
        .to_ascii_lowercase()
        .replace("returned error: ", "http ");
    let has = |words: &[&str]| words.iter().any(|w| low.contains(w));
    match read_of(&low).class {
        Class::Limit => Fault::Limit,
        Class::Server => Fault::Server,
        Class::State | Class::Unknown403 => Fault::Refused,
        Class::Nothing if has(&SLOW) => Fault::Slow,
        Class::Nothing if has(&DOWN) => Fault::Down,
        Class::Nothing if low.contains("could not be read") => Fault::Unread,
        Class::Nothing => Fault::Other,
    }
}

/// The whole seconds a limit that named no reset time holds its budget out.
/// An `until` not ahead of now holds nothing at all: the pool reads healthy
/// again at once and a limited host asks again. A minute is the span the
/// sandbox's limiter resets on, the same span `host/sandbox/gh-shim` waits
/// out of its own: a hold shorter than that clears nothing it waits for,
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

/// The ports' outcome of a failed gh or git call, from what it said, so the
/// line a command prints is its own context and `Outcome::line()`, never gh's
/// words (the ports spec, Decided 69, B7a). `sent` is whether a request that
/// got no answer may have reached the site: `Sent::Maybe` for a write. `now`
/// is the whole second the answer is read at: gh names no time of a limit's
/// own, and [`spent`] holds it from there.
pub fn outcome_of(err: &str, sent: Sent, now: i64) -> tehas_ports::Outcome {
    use tehas_ports::{Outcome, Passing, Pool, Refusal, Unread};
    let low = err
        .to_ascii_lowercase()
        .replace("returned error: ", "http ");
    let said = read_of(&low);
    match (said.class, said.code) {
        // The answer said a limit and named no time: the floor holds the
        // budget out, so the pool is not asked again at once.
        (Class::Limit, _) => spent(Pool::Unknown, now, None),
        (_, Some(401)) => Outcome::SignedOut,
        (Class::Unknown403, _) => Outcome::Forbidden,
        (_, Some(404 | 410)) => Outcome::NotFound,
        (Class::State, _) => Outcome::Refused(Refusal::Unknown),
        (Class::Server, _) => Outcome::Unavailable {
            why: Passing::Server,
            sent,
        },
        (Class::Nothing, _) => match fault_of(err) {
            Fault::Slow => Outcome::Unavailable {
                why: Passing::Timeout,
                sent,
            },
            Fault::Down => Outcome::Unavailable {
                why: Passing::Unreachable,
                sent,
            },
            Fault::Unread => Outcome::Unread(Unread::Malformed),
            _ => Outcome::Unread(Unread::Unknown),
        },
    }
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
        use tehas_ports::{At, Outcome, Passing, Pool, Refusal, Unread};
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

    // gh's own form of a status is read by `read_of`, whose cases are below;
    // these give git's, which reads the same.
    #[test]
    fn a_failed_call_is_an_outcome_in_our_words() {
        use tehas_ports::{Outcome, Passing, Refusal, Unread};
        let status = |n: u32| format!("fatal: The requested URL returned error: {n}");
        let read = |n| outcome_of(&status(n), Sent::No, NOW);
        assert_eq!(read(401), Outcome::SignedOut);
        assert_eq!(read(403), Outcome::Forbidden);
        assert_eq!(read(404), Outcome::NotFound);
        assert_eq!(read(422), Outcome::Refused(Refusal::Unknown));
        assert!(matches!(read(429), Outcome::Spent { .. }));
        assert!(matches!(
            outcome_of("API rate limit exceeded for 203.0.113.5", Sent::No, NOW),
            Outcome::Spent { .. }
        ));
        assert_eq!(
            outcome_of(&status(502), Sent::Maybe, NOW),
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::Maybe
            }
        );
        assert_eq!(
            outcome_of(
                "Post \"https://api.example.test\": i/o timeout",
                Sent::No,
                NOW
            ),
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::No
            }
        );
        let down = outcome_of(
            "dial tcp: lookup api.example.test: no such host",
            Sent::No,
            NOW,
        );
        assert_eq!(
            down,
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No
            }
        );
        assert!(!down.line().contains("example"));
        assert_eq!(
            outcome_of("something else", Sent::No, NOW),
            Outcome::Unread(Unread::Unknown)
        );
        assert_eq!(
            outcome_of("", Sent::No, NOW),
            Outcome::Unread(Unread::Unknown)
        );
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
    fn a_limit_that_names_no_reset_holds_for_the_floor() {
        // An answer that said a limit and no reset time used to be spent
        // from before the epoch: a hold of no time, and the limited host
        // asked again at once. Such an answer now waits at least the floor.
        for err in [
            "API rate limit exceeded for user",
            "error: API Secondary Rate Limit exceeded",
            // The limit whose status line is not a refusal's: the answer
            // still said a limit and named no time, so the floor holds.
            "HTTP 200: rate limit remaining 0",
        ] {
            assert!(
                held_until(outcome_of(err, Sent::No, NOW)) >= NOW + SPENT_FLOOR,
                "{err:?} held the budget for less than the floor"
            );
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

    #[test]
    fn only_the_digits_of_an_http_line_are_a_status() {
        // The digits are read where "http " says they are, so a gateway
        // failure whose body carries other numbers is no 404, and a line that
        // holds only the word is no status at all. `http_of` is the scan alone:
        // it gives the number, and `class_of` is what says whether one is a
        // status at all.
        assert_eq!(http_of("prefix http 503: service unavailable"), Some(503));
        assert_eq!(http_of("http 404: not found"), Some(404));
        assert_eq!(http_of("http 500"), Some(500));
        assert_eq!(http_of("502 of the 404 requests failed"), None);
        assert_eq!(http_of("http: no digits here"), None);
        assert_eq!(http_of(""), None);
        // A status is a whole token of gh's own: a longer run of digits, a
        // digit glued to it or a letter before the word is no answer of a
        // call, so an issue body echoed into stderr cannot forge one.
        assert_eq!(http_of("http 5022"), None);
        assert_eq!(http_of("0http 502"), None);
        assert_eq!(http_of("http%20502"), None);
        assert_eq!(http_of("http/1.1 502 bad gateway"), None);
        // Three digits are read as a number wherever `"http "` puts them, and a
        // number outside the band of a status is no class: it explains nothing
        // and decides nothing, and so carries no number either.
        assert_eq!(
            class_of(http_of("http 052").unwrap(), false),
            Class::Nothing
        );
        assert_eq!(
            class_of(http_of("http 999").unwrap(), false),
            Class::Nothing
        );
        assert_eq!(
            class_of(http_of("http 000").unwrap(), false),
            Class::Nothing
        );
        assert_eq!(class_of(http_of("http 452").unwrap(), false), Class::State);
        assert_eq!(class_of(http_of("http 502").unwrap(), false), Class::Server);
        assert_eq!(
            class_of(http_of("http 403").unwrap(), false),
            Class::Unknown403
        );
        assert_eq!(class_of(http_of("http 403").unwrap(), true), Class::Limit);
        assert_eq!(class_of(http_of("http 429").unwrap(), false), Class::Limit);
        // Nothing read, nothing classed. A number no status is carries no word
        // either: an answer that says it has said nothing about itself.
        assert_eq!(read_of("502 of the 404 requests failed").code, None);
        assert_eq!(
            read_of("http 052"),
            Said {
                class: Class::Nothing,
                code: None
            }
        );
        assert_eq!(read_of("http 999").code, None);
        assert_eq!(read_of("http 502").code, Some(502));
        assert_eq!(read_of("http 403").code, Some(403));
    }

    #[test]
    fn one_reading_gives_the_whole_verdict() {
        // The state, the server failure, the limit and nothing: one pass of
        // the answer gives all four, so the arm that decides and the words the
        // poll logs come off the same reading of the same string.
        assert_eq!(
            read_of("HTTP 429"),
            Said {
                class: Class::Limit,
                code: Some(429)
            }
        );
        assert_eq!(
            read_of("HTTP 403: Forbidden"),
            Said {
                class: Class::Unknown403,
                code: Some(403)
            }
        );
        assert_eq!(
            read_of("HTTP 502: Bad Gateway"),
            Said {
                class: Class::Server,
                code: Some(502)
            }
        );
        assert_eq!(
            read_of("no words of gh at all"),
            Said {
                class: Class::Nothing,
                code: None
            }
        );
        // The 403 is decided once, here: with the words it is a limit, without
        // them it is the class of its own, and no second place spells the
        // exception.
        assert_eq!(
            read_of("HTTP 403: Forbidden\nrate limit").class,
            Class::Limit
        );
        assert!(!read_of("HTTP 403: Forbidden").explained());
        assert!(read_of("HTTP 404: Not Found").explained());
        // The class of an answer is what decides, and the number is only a
        // word for the log: the first status the answer gave is the one kept,
        // whichever class its own line named, and the class is the highest of
        // them. So the 5xx gives way to the state and keeps its own number.
        assert_eq!(
            read_of("HTTP 502: Bad Gateway\nHTTP 404: Not Found"),
            Said {
                class: Class::State,
                code: Some(502)
            }
        );
        assert_eq!(
            read_of("HTTP 404: Not Found\nHTTP 502: Bad Gateway"),
            Said {
                class: Class::State,
                code: Some(404)
            }
        );
        assert!(read_of("HTTP 502: Bad Gateway\nHTTP 404: Not Found").explained());
        assert!(!read_of("HTTP 404: Not Found").failed_by_server());
        assert!(read_of("HTTP 502: Bad Gateway").failed_by_server());
    }

    #[test]
    fn status_agrees_with_what_the_poll_logs() {
        // The rule's read of a status and `gh_why`'s word for the same answer
        // are the same read: `forge/gh.rs`'s `find_http` locates the digits
        // that `why` reports, and `gh_why` is the poll's copy of it. If one
        // copy is corrected and the other is not, the poll retries a class of
        // answer it says it did not, so the two are pinned together here.
        // #943 promotes the one reader into `tehas_core`, and this case is what
        // keeps the two halves of the workspace honest until it does.
        for err in [
            "HTTP 502: Bad Gateway",
            "prefix HTTP 503: Service Unavailable",
            "HTTP 404: Not Found",
            "HTTP 429: Too Many Requests",
            "HTTP 403: Forbidden",
            "502 of the 404 requests failed",
            "HTTP: no digits here",
            // Out of band of a real status: neither read classes them, and
            // `gh_why` says nothing of them either, so an echoed body cannot
            // make the rule and the log disagree.
            "http 999",
            "http 000",
            // The glued forms: `gh_why`'s regex is not anchored the way this
            // read is, and says "http 502" of them. Neither classifies them, so
            // neither retries nor keeps the answer on their account - the one
            // place the two reads differ, held where a future shared reader
            // (#943) will have to settle it.
            "http 5022",
            "0http 502",
            "http%20502",
        ] {
            let said = read_of(err).class;
            let logged = crate::call::gh_why(err);
            if said == Class::Nothing {
                // A number no status is buys nothing from either read: the log
                // may name it as gh's word, but the rule gives the answer no
                // class, as it does for a line of no status at all.
                continue;
            }
            let word = format!(": HTTP {}", read_of(err).code.unwrap());
            assert_eq!(
                logged.rfind(": ").map(|i| &logged[i..]),
                Some(word.as_str()),
                "the rule and the log disagree over {err:?}: {logged:?} against {said:?}"
            );
        }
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
