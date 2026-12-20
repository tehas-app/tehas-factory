//! The host's own App question out through the upstream
//! (tehas-app/tehas-industry #3100): `GET /v2/app`, no body and no
//! credential, standing beside the mint's; the head, dials and cap are
//! the client's, owned beside `mint_answer`. This file owns the answer:
//! read whole by the ports' reader of the form, held to the host's own
//! repository, each refusal its own kind, each failure its own cause
//! for the desk to record; the bytes of a refused answer reach none.

use std::net::IpAddr;
use std::time::{Instant, SystemTime};

use tehas_adapter_api::http::wire::{Cause, Fault, Incoming};
use tehas_ports::{self as p, Sent};

use super::Upstream;

/// What the host asks the upstream for: the App's own facts, of the
/// call's stamp. `repository` is the host's own: an answer naming
/// another is none, and None refuses every answer.
pub(crate) struct App<'a> {
    pub(crate) request: Option<[u8; 16]>,
    pub(crate) resolved: &'a [(String, Vec<IpAddr>)],
    pub(crate) until: SystemTime,
    pub(crate) deadline: Instant,
    pub(crate) answer: u32,
    pub(crate) repository: Option<&'a str>,
}

/// What the answer came back as, before the caller's end is made of
/// it; no kind keeps the bytes of a refused answer.
#[derive(Debug)]
pub(crate) enum Reply {
    /// A whole answer of the form, installed or not.
    Facts(p::AppFacts),
    /// The site will not take the App's key.
    SignedOut,
    /// The budget is spent; the refusal kept its time.
    Spent(p::At),
    /// The gateway does not answer this yet: the industry beside the
    /// host must be upgraded. Never the word for a site that is down.
    NotYet,
    /// No answer came, or it named a failure of the way out.
    Unreachable(Sent, Cause),
    /// An answer that did not read whole, refused and kept by nothing.
    Unread,
}

impl Reply {
    /// The cause of a failure of this answer, for the desk to record
    /// as the mint records its own; a contract kind is no failure.
    pub(crate) fn cause(&self) -> Option<Cause> {
        match self {
            Reply::Facts(_) | Reply::SignedOut | Reply::Spent(_) => None,
            Reply::NotYet => Some(Cause::NotServed),
            Reply::Unreachable(_, cause) => Some(*cause),
            Reply::Unread => Some(Cause::Other),
        }
    }
}

impl Upstream {
    pub(crate) fn app(&self, ask: &App<'_>) -> Reply {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Reply::Unreachable(Sent::No, Cause::CertificateExpired);
        }
        let answered = match super::send::app_answer(inner, ask) {
            Ok(answered) => answered,
            // Past the cap, or bytes that cannot be read: no answer at
            // all, and no bytes kept.
            Err(Fault::TooLarge) | Err(Fault::Upstream(_, Cause::Other)) => return Reply::Unread,
            Err(Fault::Upstream(_, Cause::NotServed)) => return Reply::NotYet,
            Err(Fault::Upstream(sent, cause)) => return Reply::Unreachable(sent, cause),
            Err(Fault::Timeout(sent)) | Err(Fault::Unavailable(sent)) => {
                return Reply::Unreachable(sent, Cause::Down)
            }
        };
        check(&answered, ask.repository)
    }
}

/// The answer as one of the kinds, the head came: every fault from
/// here is `Sent::Maybe`. The error header names the cause on any
/// status, this route's refusals are read here in the contract's own
/// words, and every other word is a failure of the way out. Past the
/// header a status that is not a 200 is no answer; a 200 is read
/// whole by the ports' reader of the form.
fn check(answered: &Incoming, own: Option<&str>) -> Reply {
    let came = Sent::Maybe;
    let Some(own) = own else {
        return Reply::Unread;
    };
    let word = answered
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("tehas-upstream-error"))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    if let Some(word) = word {
        if word == p::APP_REFUSAL_SIGNED_OUT {
            return Reply::SignedOut;
        }
        if word == p::APP_REFUSAL_SPENT {
            return p::read_app_spent(&answered.body).map_or(Reply::Unread, Reply::Spent);
        }
        if word == p::APP_REFUSAL_NOT_YET {
            return Reply::NotYet;
        }
        let cause = Cause::named(&answered.headers).unwrap_or(Cause::Other);
        return Reply::Unreachable(came, cause);
    }
    if answered.status != 200 {
        return Reply::Unreachable(came, Cause::Other);
    }
    p::read_app(&answered.body, own).map_or(Reply::Unread, Reply::Facts)
}
