//! The cycle mint out through the upstream (tehas-factory #4421 G2a):
//! the one request the host makes of its own, `POST /v1/mint/cycle`
//! (tehas-industry #1773 part c). It carries no credential and no
//! idempotency key, dials only the addresses core resolved, follows
//! nothing, and hands back a token only when the answer is exactly the
//! four keys the contract gives it.
//!
//! The reading is strict and fails closed. A duplicate key anywhere
//! refuses the answer, which is why it is read by [`Word`] and not by
//! the map `serde_json` gives: that one quietly keeps the last of a
//! name that came twice. A body that fails any check gives no token and
//! the host's own cause; its bytes reach no fault, no line and no
//! `Debug`, as no token's do.

use std::net::IpAddr;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::http::wire::{Cause, Fault, Incoming};
use tehas_ports::{At, Secret, Sent, Token};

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
    /// write, as the caller's table gives them.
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

/// The mint's one request and its answer, read whole or not at all.
/// Every check before a socket opens is `Sent::No`; after the request's
/// first byte left, every fault is `Sent::Maybe`. The answer's bytes
/// reach no fault text and no `Debug`: a refused answer leaves the
/// host's own `Cause::MintFailed`, or the cause its error header named.
impl Upstream {
    pub(crate) fn mint(&self, ask: &Mint<'_>) -> Result<Token, Fault> {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
        }
        let answered = super::send::mint_answer(inner, ask).map_err(|why| match why {
            // An answer past the cap is no answer at all: it leaves the
            // mint's own named cause, as any other refused answer
            // does, and no bytes of it are kept.
            Fault::TooLarge => Fault::Upstream(Sent::Maybe, Cause::MintFailed),
            // An answer whose bytes cannot be read is no answer either:
            // a gzip body that does not inflate, a coding the host does
            // not know, framing that does not hold, and a body that
            // breaks or ends short after its head all come here as the
            // host's catch-all `Other`, which is the mint's own cause
            // for a mint the upstream did not give. An answer that
            // carried an error header named its cause where it broke,
            // and that named cause comes back as it is: the header
            // names the cause on any status.
            Fault::Upstream(Sent::Maybe, Cause::Other) => {
                Fault::Upstream(Sent::Maybe, Cause::MintFailed)
            }
            why => why,
        })?;
        // The request went out and an answer came: anything refused
        // after it is `Sent::Maybe`.
        check(inner, &answered, ask).map_err(|cause| Fault::Upstream(Sent::Maybe, cause))
    }
}

/// The answer read to a token, or the cause it leaves. An error header
/// names the cause on any status; past it, anything but a 200, and any
/// body that is not the contract's exact answer, is `MintFailed`.
fn check(inner: &Inner, answered: &Incoming, ask: &Mint<'_>) -> Result<Token, Cause> {
    if let Some(cause) = answer_cause(&answered.headers) {
        return Err(cause);
    }
    if answered.status != 200 {
        return Err(Cause::MintFailed);
    }
    let answer = read(&answered.body).ok_or(Cause::MintFailed)?;
    let Word::Object(top) = answer else {
        return Err(Cause::MintFailed);
    };
    // Exactly the contract's four keys, each once: a fifth, a missing
    // one or a duplicate refuses, whatever else the answer holds.
    let wanted = ["expires_at", "permissions", "repositories", "token"];
    if !named_as(&keys_of(&top), &wanted) {
        return Err(Cause::MintFailed);
    }
    let got = |name: &str| top.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let secret = match got("token") {
        Some(Word::Text(secret)) if is_token(secret) => secret.clone(),
        _ => return Err(Cause::MintFailed),
    };
    let now = (inner.clock)()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Cause::MintFailed)?
        .as_secs() as i64;
    let until = match got("expires_at") {
        Some(Word::Text(text)) => expiry(text).filter(|secs| *secs > now),
        _ => None,
    }
    .ok_or(Cause::MintFailed)?;
    match got("permissions") {
        Some(Word::Object(perms)) if within(perms, ask.bound) => {}
        _ => return Err(Cause::MintFailed),
    }
    match got("repositories") {
        Some(Word::Array(list)) if is_repository(list, ask.repository) => {}
        _ => return Err(Cause::MintFailed),
    }
    Ok(Token::new(Secret::new(secret), At::new(until)))
}

/// The cause the answer's error header names, on this route alone read
/// in the contract's own words beside the shared table: `mint` is the
/// word for an answer the supplier did not give and `permissions` the
/// word for a bound asked wider than the route takes, so each names
/// the mint's own cause here. Anywhere else the shared table reads
/// them as any word it does not know, and a call that mints nothing
/// is never told of a mint. The header is the wire's, read here as the
/// gate's edge reads it; these two words are the mint contract's, and
/// are owned here.
fn answer_cause(headers: &[(String, String)]) -> Option<Cause> {
    let word = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("tehas-upstream-error"))
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    match word.as_deref() {
        Some("mint") | Some("permissions") => Some(Cause::MintFailed),
        _ => Cause::named(headers),
    }
}

/// The keys of an object, as they came: the checks beside [`keys_of`]
/// are what a duplicate does not survive.
fn keys_of(object: &[(String, Word)]) -> Vec<&str> {
    object.iter().map(|(k, _)| k.as_str()).collect()
}

/// Whether `keys` are exactly `wanted`, each once: a fifth key, a
/// missing one or a name that came twice answers false.
fn named_as(keys: &[&str], wanted: &[&str]) -> bool {
    keys.len() == wanted.len() && wanted.iter().all(|w| keys.iter().any(|k| k == w))
}

/// Whether a token's text is one: not empty, and every byte printable
/// ASCII beside it, so no space, no CR, no LF and no non-ASCII byte
/// ever crosses the socket as a token.
fn is_token(secret: &str) -> bool {
    !secret.is_empty() && secret.bytes().all(|b| (0x21..=0x7e).contains(&b))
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

/// Whether the answer's permissions ask no more than the bound asked:
/// each name one the bound holds at that level or lower, or `metadata`
/// at read beside it. `metadata` is the upstream's own addition, and it
/// is taken at read alone: a write, an unasked name or a level the
/// bound's table does not know (`admin`, a number, a null) refuses.
fn within(perms: &[(String, Word)], bound: &[(String, String)]) -> bool {
    let rank = |level: &str| match level {
        "read" => 1,
        "write" => 2,
        _ => 0,
    };
    let names = keys_of(perms);
    !perms.is_empty()
        && names.len() == names.iter().collect::<std::collections::HashSet<_>>().len()
        && perms.iter().all(|(name, level)| {
            let Word::Text(level) = level else {
                return false;
            };
            match bound.iter().find(|(asked, _)| asked == name) {
                Some((_, asked)) => {
                    let (level, asked) = (rank(level), rank(asked));
                    level != 0 && asked != 0 && level <= asked
                }
                None => name == "metadata" && level == "read",
            }
        })
}

/// Whether the answer's repositories name the factory's own repository
/// and nothing else: one entry, of exactly `id`, `name` and `full_name`,
/// the id a positive number, and the full name this name under one
/// owner, equal to the factory's own repository in any case.
fn is_repository(list: &[Word], repository: Option<&str>) -> bool {
    let Some(Word::Object(entry)) = list.first().filter(|_| list.len() == 1) else {
        return false;
    };
    let wanted = ["full_name", "id", "name"];
    if !named_as(&keys_of(entry), &wanted) {
        return false;
    }
    let got = |name: &str| entry.iter().find(|(k, _)| k == name).map(|(_, v)| v);
    let (id, name, full) = match (got("id"), got("name"), got("full_name")) {
        (Some(Word::Number(Number::Pos(id))), Some(Word::Text(name)), Some(Word::Text(full))) => {
            (Some(*id), name, full)
        }
        _ => return false,
    };
    let Some(repository) = repository.filter(|r| !r.is_empty()) else {
        return false;
    };
    id.is_some_and(|id| id > 0)
        && full.matches('/').count() == 1
        && full
            .rsplit_once('/')
            .is_some_and(|(owner, tail)| !owner.is_empty() && tail == name)
        && full.eq_ignore_ascii_case(repository)
}


/// The strict JSON reader, shared with the credential edge: it moved to
/// the ports whole, so the mint and [`tehas_ports::reach::edge`] read an
/// answer by one hand. A key twice, a lone surrogate or a trailing byte
/// refuses the whole answer. The mint's path and the host's answer path
/// both read through this name.
pub(crate) use tehas_ports::json::{read, Number, Word};
