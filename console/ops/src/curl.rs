//! What a failed curl call comes to, as one of the ports' named outcomes, so
//! an error tehas prints is its own context and `Outcome::line()`, never
//! curl's or the site's words (the ports spec, Decided 69, B7b).

use tehas_ports::{Outcome, Passing, Pool, Refusal, Sent, Unread};

/// The outcome of a curl run that did not end 0: `code` is its exit status,
/// `said` its standard error, read for the status `-f` names and nothing
/// else. `sent` is whether a request that went out and got no answer may
/// have reached the site: `Sent::Maybe` for a write. `now` is the whole
/// second the answer is read at: the 429 names no time of its own, and
/// `tehas_core::retry` holds it from there for its floor.
pub fn failed(code: Option<i32>, said: &str, sent: Sent, now: i64) -> Outcome {
    let status = said
        .rsplit_once("returned error: ")
        .and_then(|(_, s)| s.get(..3))
        .and_then(|s| s.parse::<u16>().ok());
    match (status, code) {
        (Some(401), _) => Outcome::SignedOut,
        (Some(403), _) => Outcome::Forbidden,
        (Some(404 | 410), _) => Outcome::NotFound,
        // A limit that named no reset time: core's floor holds it, so the
        // budget is not asked again at once.
        (Some(429), _) => tehas_core::retry::spent(Pool::Unknown, now, None),
        (Some(400..=499), _) => Outcome::Refused(Refusal::Unknown),
        (Some(500..=599), _) => Outcome::Unavailable {
            why: Passing::Server,
            sent,
        },
        // Timed out.
        (_, Some(28)) => Outcome::Unavailable {
            why: Passing::Timeout,
            sent,
        },
        // No proxy, no host, no connection, or no TLS: nothing went out.
        (_, Some(5 | 6 | 7 | 35 | 51 | 58 | 59 | 60)) => Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        },
        // The connection broke, or an empty answer, after the request went.
        (_, Some(52 | 55 | 56)) => Outcome::Unavailable {
            why: Passing::Server,
            sent,
        },
        // Cut off in transit.
        (_, Some(18)) => Outcome::Unread(Unread::Malformed),
        _ => Outcome::Unread(Unread::Unknown),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(n: u16) -> String {
        format!("curl: (22) The requested URL returned error: {n}\n")
    }

    /// The whole second every case reads an answer at.
    const NOW: i64 = 1_800_000_000;

    #[test]
    fn a_429_holds_its_budget_for_the_core_floor() {
        // An answer that says a limit and no reset time must hold it out for
        // a real time, not from before the epoch: the floor is core's
        // number, asked of core, never copied here.
        match failed(Some(22), &status(429), Sent::No, NOW) {
            Outcome::Spent { until, .. } => assert!(
                until.secs() >= NOW + tehas_core::retry::SPENT_FLOOR,
                "the budget was held only to {}",
                until.secs()
            ),
            o => panic!("{o:?} is no spent budget"),
        }
    }

    #[test]
    fn a_status_is_its_outcome() {
        let read = |n| failed(Some(22), &status(n), Sent::No, NOW);
        assert_eq!(read(401), Outcome::SignedOut);
        assert_eq!(read(403), Outcome::Forbidden);
        assert_eq!(read(404), Outcome::NotFound);
        assert_eq!(read(410), Outcome::NotFound);
        assert!(matches!(read(429), Outcome::Spent { .. }));
        assert_eq!(read(422), Outcome::Refused(Refusal::Unknown));
        assert_eq!(
            read(502),
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::No
            }
        );
        assert_eq!(
            failed(Some(22), &status(500), Sent::Maybe, NOW).line(),
            "the site failed; it may have been sent"
        );
    }

    #[test]
    fn curl_s_own_failures_are_outcomes_and_its_words_are_not_kept() {
        let host = "curl: (6) Could not resolve host: api.example.test";
        let out = failed(Some(6), host, Sent::Maybe, NOW);
        assert_eq!(
            out,
            Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No
            }
        );
        assert!(!out.line().contains("example"), "{}", out.line());
        assert_eq!(
            failed(Some(28), "curl: (28) Operation timed out", Sent::Maybe, NOW),
            Outcome::Unavailable {
                why: Passing::Timeout,
                sent: Sent::Maybe
            }
        );
        assert_eq!(
            failed(Some(56), "curl: (56) Recv failure", Sent::No, NOW),
            Outcome::Unavailable {
                why: Passing::Server,
                sent: Sent::No
            }
        );
        assert_eq!(
            failed(Some(18), "curl: (18) transfer closed", Sent::No, NOW),
            Outcome::Unread(Unread::Malformed)
        );
        assert_eq!(
            failed(Some(2), "curl: (2) Failed initialization", Sent::No, NOW),
            Outcome::Unread(Unread::Unknown)
        );
        assert_eq!(
            failed(None, "", Sent::No, NOW),
            Outcome::Unread(Unread::Unknown)
        );
    }
}
