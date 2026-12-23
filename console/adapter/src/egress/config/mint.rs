//! The cycle mint out through the upstream (tehas-factory #4421 G2a):
//! a request the host makes of its own, `POST /v2/mint/<scope>`
//! with no body, the asked scope riding the path (tehas-industry #1773
//! part c). It carries no credential and no idempotency key, dials only
//! the addresses core resolved, follows nothing, and hands back a token
//! only when the answer is exactly the four keys the contract gives it.
//!
//! The reading is strict and fails closed. A duplicate key anywhere
//! refuses the answer, which is why it is read by [`Word`] and not by
//! the map `serde_json` gives: that one quietly keeps the last of a
//! name that came twice. A body that fails any check gives no token and
//! the host's own cause; its bytes reach no fault, no line and no
//! `Debug`, as no token's do.
//!
//! Two roads read this one answer: the host's own mint takes a token or
//! a fault, and the credential desk's mint (tehas-app/tehas-factory
//! #5589) keeps the contract's three refusals as their own kinds, as
//! the App's road beside it gives them.

use std::net::IpAddr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::http::wire::{Cause, Fault, Incoming};
use tehas_ports::{
    read_app_spent, At, Secret, Sent, Token, APP_REFUSAL_NOT_YET, APP_REFUSAL_SIGNED_OUT,
    APP_REFUSAL_SPENT,
};

use super::{Inner, Upstream};

/// What the host asks the upstream to mint: the cycle's token, bound as
/// the caller's table gives it. The bound is the one source of the
/// request's permissions and of the answer's ceiling; `repository` is
/// the factory's own repository, the one the answer may name.
pub(crate) struct Mint<'a> {
    /// The request id of the core call behind the mint, as the frame
    /// carried it. None sends no request header, and the mint then asks
    /// nothing of the upstream.
    pub(crate) request: Option<[u8; 16]>,
    /// The bound asked of the answer: `name:level` pairs, each name of
    /// lower case letters and underscores once, each level read or
    /// write, as the caller's table gives them. The fixed table of the
    /// client gives this bound its one scope word, which rides the
    /// path and is the only scope the answer may name; a bound the
    /// table does not name is refused before a socket opens.
    pub(crate) bound: &'a [(String, String)],
    /// The addresses core resolved, by name: the only ones dialled.
    pub(crate) resolved: &'a [(String, Vec<IpAddr>)],
    /// The time the request must leave by, as the frame named it or as
    /// the host's own limit gives it. Its `Tehas-Deadline` header.
    pub(crate) until: SystemTime,
    /// The instant the request stops waiting at.
    pub(crate) deadline: Instant,
    /// The answer's cap in bytes, the host's own limit.
    pub(crate) answer: u32,
    /// The factory's own repository, `owner/name`: the answer names this
    /// repository and no other, in any case. None refuses every answer.
    pub(crate) repository: Option<&'a str>,
}

/// What a whole answer gives: the token, and the project the answer
/// named it for, the id and the name as they came. A caller whose end
/// names no project drops these; the credential desk keeps them
/// (tehas-app/tehas-factory#5589). The token prints as the `Secret`'s
/// own `Debug` has it: no `Given` tells a token's bytes.
#[derive(Debug)]
pub(crate) struct Given {
    pub(crate) token: Token,
    pub(crate) project_id: String,
    pub(crate) project_name: String,
}

/// The mint's answer as one of the kinds the head came in with: the
/// contract's four keys are a token; the three refusals the contract
/// keeps its own words for are each a kind of itself, read as the
/// App's road reads them beside this one (tehas-app/tehas-factory#5589);
/// everything else is a cause. No kind keeps the bytes of a refused
/// answer.
#[derive(Debug)]
pub(crate) enum Answer {
    /// A whole answer of the contract: the token, and the project the
    /// answer named it for.
    Given(Given),
    /// The site will not take the App's key.
    SignedOut,
    /// The budget is spent; the refusal kept its time.
    Spent(At),
    /// The gateway does not answer this yet: the industry beside the
    /// host must be upgraded. Never the word for a site that is down.
    NotYet,
    /// An answer refused, with the cause the host reads from it.
    Bad(Cause),
}

/// The credential desk's kinds of the mint's answer: the token beside
/// the three refusals of the contract, each its own kind. The causes of
/// a refused answer are faults of the way and never come back this way
/// (tehas-app/tehas-factory#5589).
#[derive(Debug)]
pub(crate) enum DeskAnswer {
    /// A whole answer of the contract: the token, and the project the
    /// answer named it for.
    Given(Given),
    /// The site will not take the App's key.
    SignedOut,
    /// The budget is spent; the refusal kept its time.
    Spent(At),
    /// The gateway does not answer this yet.
    NotYet,
}

/// The mint's one request and its answer in. Every check before a
/// socket opens is `Sent::No`; after the request's first byte left,
/// every fault is `Sent::Maybe`. The answer's bytes reach no fault text
/// and no `Debug`: a refused answer leaves the host's own
/// `Cause::MintFailed`, or the cause its error header named.
fn answered(inner: &Inner, ask: &Mint<'_>) -> Result<Incoming, Fault> {
    if !inner.in_dates() {
        return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
    }
    super::send::mint_answer(inner, ask).map_err(|why| match why {
        // An answer past the cap is no answer at all: it leaves the
        // mint's own named cause, as any other refused answer does,
        // and no bytes of it are kept.
        Fault::TooLarge => Fault::Upstream(Sent::Maybe, Cause::MintFailed),
        // An answer whose bytes cannot be read is no answer either:
        // a gzip body that does not inflate, a coding the host does
        // not know, framing that does not hold, and a body that breaks
        // or ends short after its head all come here as the host's
        // catch-all `Other`, which is the mint's own cause for a mint
        // the upstream did not give. An answer that carried an error
        // header named its cause where it broke, and that named cause
        // comes back as it is: the header names the cause on any status.
        Fault::Upstream(Sent::Maybe, Cause::Other) => {
            Fault::Upstream(Sent::Maybe, Cause::MintFailed)
        }
        why => why,
    })
}

impl Upstream {
    /// The host's own mint of its cycle's token: the direct road,
    /// which sees the answer as it ever did, one token or a fault.
    pub(crate) fn mint(&self, ask: &Mint<'_>) -> Result<Given, Fault> {
        let inner = &*self.0;
        let answered = answered(inner, ask)?;
        // The request went out and an answer came: anything refused
        // after it is `Sent::Maybe`. The contract's three refusals
        // fold here as they ever did on this road: the not-served
        // names itself, and the other two are the host's word for an
        // answer it cannot read.
        match read_answer(inner, &answered, ask) {
            Answer::Given(given) => Ok(given),
            Answer::NotYet => Err(Fault::Upstream(Sent::Maybe, Cause::NotServed)),
            Answer::SignedOut | Answer::Spent(_) => Err(Fault::Upstream(Sent::Maybe, Cause::Other)),
            Answer::Bad(cause) => Err(Fault::Upstream(Sent::Maybe, cause)),
        }
    }

    /// The credential desk's mint road (tehas-app/tehas-factory#5589):
    /// the one request and the same strict reading, and the contract's
    /// refusals come back as their own kinds, as the App's road gives
    /// them, so the desk answers its caller with the kind it is. A
    /// refused answer is a fault here, never a kind of its own.
    pub(crate) fn mint_credential(&self, ask: &Mint<'_>) -> Result<DeskAnswer, Fault> {
        let inner = &*self.0;
        let answered = answered(inner, ask)?;
        match read_answer(inner, &answered, ask) {
            Answer::Given(given) => Ok(DeskAnswer::Given(given)),
            Answer::SignedOut => Ok(DeskAnswer::SignedOut),
            Answer::Spent(until) => Ok(DeskAnswer::Spent(until)),
            Answer::NotYet => Ok(DeskAnswer::NotYet),
            Answer::Bad(cause) => Err(Fault::Upstream(Sent::Maybe, cause)),
        }
    }
}

/// The answer read to a token, a refusal of the contract, or the cause
/// it leaves. The contract's own refusal words are read first, in their
/// own words, as the App's road reads them; an error header names any
/// other cause on any status; past it, anything but a 200, and any body
/// that is not the contract's exact answer, is `MintFailed`.
fn read_answer(inner: &Inner, answered: &Incoming, ask: &Mint<'_>) -> Answer {
    match refusal_word(&answered.headers).as_deref() {
        Some(APP_REFUSAL_SIGNED_OUT) => return Answer::SignedOut,
        Some(APP_REFUSAL_SPENT) => {
            // The spent refusal is only a spent refusal with its time:
            // one that names none is no answer, as none the App's road
            // can read is.
            return read_app_spent(&answered.body)
                .map_or(Answer::Bad(Cause::MintFailed), Answer::Spent);
        }
        Some(APP_REFUSAL_NOT_YET) => return Answer::NotYet,
        _ => {}
    }
    if let Some(cause) = answer_cause(&answered.headers) {
        return Answer::Bad(cause);
    }
    if answered.status != 200 {
        return Answer::Bad(Cause::MintFailed);
    }
    let Some(Word::Object(top)) = read(&answered.body) else {
        return Answer::Bad(Cause::MintFailed);
    };
    // Exactly the contract's four keys, each once: a fifth, a missing
    // one or a duplicate refuses, whatever else the answer holds.
    let wanted = ["expires_at", "project", "scope", "token"];
    if !named_as(&keys_of(&top), &wanted) {
        return Answer::Bad(Cause::MintFailed);
    }
    let got = |name: &str| top.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let Some(token) = token_of(inner, got("token"), got("expires_at")) else {
        return Answer::Bad(Cause::MintFailed);
    };
    // The scope is the one the asked bound stands for in the fixed
    // table: the very word the request carried on its path, and no
    // other. The bound passed the table before the socket opened, so
    // its word is one the table names.
    let Some(asked) = super::send::scope_of(Some(ask.bound)) else {
        return Answer::Bad(Cause::MintFailed);
    };
    match got("scope") {
        Some(Word::Text(word)) if word == asked => {}
        _ => return Answer::Bad(Cause::MintFailed),
    }
    let Some((project_id, project_name)) = (match got("project") {
        Some(Word::Object(project)) => named_project(project, ask.repository),
        _ => None,
    }) else {
        return Answer::Bad(Cause::MintFailed);
    };
    Answer::Given(Given {
        token,
        project_id,
        project_name,
    })
}

/// The cause the answer's error header names, on this route alone read
/// in the contract's own words beside the shared table: `mint` is the
/// word for an answer the supplier did not give, so it names the
/// mint's own cause here. The refusals of this route are the site's
/// refusals, not a mint that failed: `absent` names the App's absence
/// from the project, and `permissions`, `scope` and `code` name an ask
/// the site will not carry, each kept whole in its own sentence. The
/// shared table says what these four words mean, and this route reads
/// them through it. Everything else, `signin` and `own-app` among
/// them, folds through the same table as any word it knows or does
/// not, and a call that mints nothing is never told of a mint. The
/// header is the wire's, read here as the gate's edge reads it.
fn answer_cause(headers: &[(String, String)]) -> Option<Cause> {
    match refusal_word(headers).as_deref() {
        Some("mint") => Some(Cause::MintFailed),
        _ => Cause::named(headers),
    }
}

/// The word of an answer's error header, trimmed and in lower case, as
/// every road of the host's own reads it before its body.
pub(super) fn refusal_word(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("tehas-upstream-error"))
        .map(|(_, v)| v.trim().to_ascii_lowercase())
}

/// The token an answer gives under its two keys, or none: a text of
/// visible ASCII, and an end of the contract's form ahead of the
/// client's clock.
pub(super) fn token_of(inner: &Inner, token: Option<&Word>, end: Option<&Word>) -> Option<Token> {
    let (Some(Word::Text(secret)), Some(Word::Text(end))) = (token, end) else {
        return None;
    };
    let now = (inner.clock)().duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let until = expiry(end).filter(|secs| *secs > now)?;
    is_token(secret).then(|| Token::new(Secret::new(secret.clone()), At::new(until)))
}

/// The keys of an object, as they came: the checks beside [`keys_of`]
/// are what a duplicate does not survive.
pub(super) fn keys_of(object: &[(String, Word)]) -> Vec<&str> {
    object.iter().map(|(k, _)| k.as_str()).collect()
}

/// Whether `keys` are exactly `wanted`, each once: a fifth key, a
/// missing one or a name that came twice answers false.
pub(super) fn named_as(keys: &[&str], wanted: &[&str]) -> bool {
    keys.len() == wanted.len() && wanted.iter().all(|w| keys.iter().any(|k| k == w))
}

/// Whether a token's text is one: not empty, and visible ASCII beside
/// it, so no space, no CR, no LF and no non-ASCII byte ever crosses the
/// socket as a token.
fn is_token(secret: &str) -> bool {
    is_visible(secret)
}

/// The seconds of a `YYYY-MM-DDTHH:MM:SSZ`, its parts read as the
/// calendar takes them; None for any other text.
fn expiry(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    // The form is twenty bytes or it is no expiry, read before any
    // byte: a shorter text names nothing and indexes nothing, so no
    // answer can panic the check.
    if b.len() != 20 {
        return None;
    }
    let shape = b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b'Z';
    let digits = (0..19)
        .filter(|i| !matches!(i, 4 | 7 | 10 | 13 | 16))
        .all(|i| b[i].is_ascii_digit());
    if !shape || !digits {
        return None;
    }
    let part = |a: usize, z: usize| text[a..z].parse::<u32>().ok();
    let (year, month, day, hour, minute, second) = (
        part(0, 4)?,
        part(5, 7)?,
        part(8, 10)?,
        part(11, 13)?,
        part(14, 16)?,
        part(17, 19)?,
    );
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60 {
        Some(
            days_from_civil(year, month, day) * 86400 + (hour * 3600 + minute * 60 + second) as i64,
        )
    } else {
        None
    }
}

/// Days since the epoch of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: u32, month: u32, day: u32) -> i64 {
    let year = if month <= 2 {
        year as i64 - 1
    } else {
        year as i64
    };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = (year - era * 400) as u32;
    let month_of_era = (month + 9) % 12;
    let day_of_year = (153 * month_of_era + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146097 + day_of_era as i64 - 719468
}

/// Whether the answer's project is the factory's own and nothing else:
/// of exactly `id` and `name`, the id visible ASCII text (a JSON
/// number is no id), and the name the factory's own repository in any
/// case. A host that knows no repository can be told none. Some keeps
/// the id and the name as they came, for the end that names its
/// project (tehas-app/tehas-factory#5589).
fn named_project(project: &[(String, Word)], repository: Option<&str>) -> Option<(String, String)> {
    let wanted = ["id", "name"];
    if !named_as(&keys_of(project), &wanted) {
        return None;
    }
    let got = |name: &str| project.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let (id, name) = match (got("id"), got("name")) {
        (Some(Word::Text(id)), Some(Word::Text(name))) => (id, name),
        _ => return None,
    };
    let repository = repository.filter(|r| !r.is_empty())?;
    (is_visible(id) && name.eq_ignore_ascii_case(repository)).then(|| (id.clone(), name.clone()))
}

/// Whether `text` is visible ASCII: not empty, and every byte printable
/// ASCII beside it, so no space, no CR, no LF and no non-ASCII byte
/// ever crosses the socket as one of the answer's parts.
fn is_visible(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

/// The strict JSON reader, shared with the credential edge: it moved to
/// the ports whole, so the mint and [`tehas_ports::reach::edge`] read an
/// answer by one hand. A key twice, a lone surrogate or a trailing byte
/// refuses the whole answer. The mint's path and the host's answer path
/// both read through this name.
pub(crate) use tehas_ports::json::{read, Number, Word};
