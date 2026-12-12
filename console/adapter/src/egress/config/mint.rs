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
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use http_body_util::Full;
use hyper::body::Bytes;
use hyper::header::{HeaderName, HeaderValue};
use hyper::{Method, Request, Uri, Version};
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
        let request = mint_head(inner, ask, (inner.clock)())?;
        let addresses = super::send::resolved_addresses(inner, ask.resolved)?;
        let answered = super::send::answered(inner, request, ask.deadline, ask.answer, addresses)
            .map_err(|why| match why {
                // An answer past the cap is no answer at all: it leaves
                // the mint's own named cause, as any other refused
                // answer does, and no bytes of it are kept.
                Fault::TooLarge => Fault::Upstream(Sent::Maybe, Cause::MintFailed),
                why => why,
            })?;
        // The request went out and an answer came: anything refused
        // after it is `Sent::Maybe`.
        check(inner, &answered, ask).map_err(|cause| Fault::Upstream(Sent::Maybe, cause))
    }
}

/// The mint's request: the same name, authority, deadline header and
/// header order as any other request of this client, its own path and
/// its `Tehas-Permissions` of the bound asked. No `Authorization`, no
/// `Idempotency-Key`, no port method: the mint is the host's own
/// request, not a port call, and nothing in it crosses further.
fn mint_head(
    inner: &Inner,
    ask: &Mint<'_>,
    now: SystemTime,
) -> Result<Request<Full<Bytes>>, Fault> {
    let unformed = || Fault::Upstream(Sent::No, Cause::Unformed);
    let uri: Uri = "/v1/mint/cycle".parse().map_err(|_| unformed())?;
    let id = ask.request.ok_or_else(unformed)?;
    let secs = ask
        .until
        .duration_since(UNIX_EPOCH)
        .map_err(|_| unformed())?
        .as_secs();
    if UNIX_EPOCH + Duration::from_secs(secs) <= now {
        return Err(Fault::Timeout(Sent::No));
    }
    // The bound goes out as the client's own formatter reads it: an
    // ill-formed name or level, or a name that came twice, refuses the
    // request before a socket opens, so no header is ever made from
    // text that could carry one.
    let bound = super::send::permissions(Some(ask.bound)).ok_or_else(unformed)?;
    let value = |text: &str| HeaderValue::from_str(text).map_err(|_| unformed());
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .version(Version::HTTP_11)
        .body(Full::new(Bytes::new()))
        .map_err(|_| unformed())?;
    let headers = request.headers_mut();
    for (name, v) in [
        ("host", value(&inner.authority)?),
        ("tehas-request-id", value(&super::hex(&id))?),
        (
            "tehas-deadline",
            value(&tehas_core::time::iso(secs as i64))?,
        ),
        ("tehas-permissions", value(&bound)?),
    ] {
        headers.append(HeaderName::from_static(name), v);
    }
    headers.append(
        hyper::header::USER_AGENT,
        HeaderValue::from_static(super::send::AGENT),
    );
    headers.append(
        hyper::header::ACCEPT_ENCODING,
        HeaderValue::from_static("gzip"),
    );
    headers.append(hyper::header::CONNECTION, HeaderValue::from_static("close"));
    headers.append(hyper::header::CONTENT_LENGTH, HeaderValue::from(0));
    Ok(request)
}

/// The answer read to a token, or the cause it leaves. An error header
/// names the cause on any status; past it, anything but a 200, and any
/// body that is not the contract's exact answer, is `MintFailed`.
fn check(inner: &Inner, answered: &Incoming, ask: &Mint<'_>) -> Result<Token, Cause> {
    if let Some(cause) = Cause::named(&answered.headers) {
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

/// The answer's shape, kept as it came: an object by its entries in
/// order, duplicates and all. The answer is read by [`read`] alone, the
/// host having no JSON library of its own to keep the last of a name
/// that came twice and read such an answer as a whole one. The shape is
/// no `Debug` either: the bytes of a body read as this reach no line,
/// and a refused answer names only the host's own cause.
enum Word {
    Object(Vec<(String, Word)>),
    Array(Vec<Word>),
    Text(String),
    Number(Number),
    /// A JSON `true` or `false`: no part of the contract's answer is a
    /// bool, so which one came makes no difference and is not kept.
    Bool,
    Null,
}

/// A JSON number as the contract takes one: the `id` is a positive
/// integer, and nothing else a number can be is anyone's id, token or
/// level.
enum Number {
    Pos(u64),
    Other,
}

/// The deepest nesting an answer may reach: past it the reader gives
/// up rather than recurse, so no body spends the host's stack.
const DEPTH_MAX: usize = 32;

/// Read the whole body as one answer, or nothing: bytes that do not
/// read whole, that trail, that nest past [`DEPTH_MAX`], that carry an
/// unescaped control byte or a cut escape are no answer at all.
fn read(body: &[u8]) -> Option<Word> {
    let mut at = Reading { body, at: 0 };
    let value = at.value(0)?;
    at.spaces();
    (at.at == at.body.len()).then_some(value)
}

struct Reading<'a> {
    body: &'a [u8],
    at: usize,
}

impl Reading<'_> {
    fn spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn peek(&self) -> Option<u8> {
        self.body.get(self.at).copied()
    }

    /// Whether the bytes here are `text` exactly: a literal's word, a
    /// brace, a bracket, a colon. The reading moves past them when they
    /// are, and nowhere when they are not.
    fn word(&mut self, text: &str) -> Option<()> {
        self.body.get(self.at..self.at + text.len())?;
        if self.body[self.at..self.at + text.len()] != *text.as_bytes() {
            return None;
        }
        self.at += text.len();
        Some(())
    }

    fn value(&mut self, depth: usize) -> Option<Word> {
        if depth > DEPTH_MAX {
            return None;
        }
        self.spaces();
        match self.peek()? {
            b'{' => self.items(true, depth),
            b'[' => self.items(false, depth),
            b'"' => self.string().map(Word::Text),
            b't' => {
                self.word("true")?;
                Some(Word::Bool)
            }
            b'f' => {
                self.word("false")?;
                Some(Word::Bool)
            }
            b'n' => {
                self.word("null")?;
                Some(Word::Null)
            }
            b'-' | b'0'..=b'9' => self.number(),
            _ => None,
        }
    }

    /// An object's or an array's items: an object's entries are kept in
    /// the order they came, a name that comes twice and all, which is
    /// what makes a duplicate refuse rather than read as the one it
    /// repeats.
    fn items(&mut self, object: bool, depth: usize) -> Option<Word> {
        self.word(if object { "{" } else { "[" })?;
        self.spaces();
        if self.peek() == Some(if object { b'}' } else { b']' }) {
            self.at += 1;
            return Some(if object {
                Word::Object(Vec::new())
            } else {
                Word::Array(Vec::new())
            });
        }
        let mut entries: Vec<(String, Word)> = Vec::new();
        let mut items: Vec<Word> = Vec::new();
        loop {
            self.spaces();
            let (key, value);
            if object {
                key = Some(self.string()?);
                self.spaces();
                self.word(":")?;
            } else {
                key = None;
            }
            value = self.value(depth + 1)?;
            match key {
                Some(key) => entries.push((key, value)),
                None => items.push(value),
            }
            self.spaces();
            match self.peek()? {
                b',' => self.at += 1,
                end if Some(end) == Some(if object { b'}' } else { b']' }) => {
                    self.at += 1;
                    return Some(if object {
                        Word::Object(entries)
                    } else {
                        Word::Array(items)
                    });
                }
                _ => return None,
            }
        }
    }

    /// A string: quotes, escapes read, no unescaped control byte, and
    /// the bytes between whole UTF-8 or nothing at all.
    fn string(&mut self) -> Option<String> {
        self.word("\"")?;
        let mut text = String::new();
        loop {
            let b = self.peek()?;
            self.at += 1;
            match b {
                b'"' => return Some(text),
                b'\\' => {
                    let mark = self.peek()?;
                    self.at += 1;
                    match mark {
                        b'"' | b'\\' | b'/' => text.push(mark as char),
                        b'b' => text.push('\u{8}'),
                        b'f' => text.push('\u{c}'),
                        b'n' => text.push('\n'),
                        b'r' => text.push('\r'),
                        b't' => text.push('\t'),
                        b'u' => text.push(self.escaped()?),
                        _ => return None,
                    }
                }
                _ if b < 0x20 => return None,
                _ => {
                    self.at -= 1;
                    let start = self.at;
                    while matches!(self.peek(), Some(b) if b != b'"' && b != b'\\' && b >= 0x20) {
                        self.at += 1;
                    }
                    text.push_str(std::str::from_utf8(&self.body[start..self.at]).ok()?);
                }
            }
        }
    }

    /// A `\uXXXX`, and a low surrogate beside a high one: a lone
    /// surrogate is no character, and an answer that carries one is no
    /// answer.
    fn escaped(&mut self) -> Option<char> {
        let high = self.hex4()?;
        if !(0xD800..=0xDBFF).contains(&high) {
            return char::from_u32(high as u32);
        }
        self.word("\\u")?;
        let low = self.hex4()?;
        if !(0xDC00..=0xDFFF).contains(&low) {
            return None;
        }
        char::from_u32(0x1_0000 + ((high as u32 - 0xD800) << 10) + (low as u32 - 0xDC00))
    }

    fn hex4(&mut self) -> Option<u16> {
        let part = self.body.get(self.at..self.at + 4)?;
        let mut value: u16 = 0;
        for &b in part {
            let digit = match b {
                b'0'..=b'9' => b - b'0',
                b'a'..=b'f' => b - b'a' + 10,
                b'A'..=b'F' => b - b'A' + 10,
                _ => return None,
            };
            value = value * 16 + u16::from(digit);
        }
        self.at += 4;
        Some(value)
    }

    /// A number, read by its grammar: `0` or a digit run without a
    /// leading zero, an optional fraction and an optional exponent. A
    /// number with neither is the contract's `id` when it is positive
    /// and fits; any other number is `Other`, which is no id.
    fn number(&mut self) -> Option<Word> {
        let start = self.at;
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        match self.peek()? {
            b'0' => self.at += 1,
            b'1'..=b'9' => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.at += 1;
                }
            }
            _ => return None,
        }
        let mut whole = self.body[start..self.at].iter().all(u8::is_ascii_digit);
        if self.peek() == Some(b'.') {
            self.at += 1;
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            // A marker with no digit after it is no number at all, and
            // a number with a fraction is no whole one: neither reads
            // as the contract's `id`.
            if self.at == digits {
                return None;
            }
            whole = false;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            let digits = self.at;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.at += 1;
            }
            if self.at == digits {
                return None;
            }
            whole = false;
        }
        let text = std::str::from_utf8(&self.body[start..self.at]).ok()?;
        match (whole, text.parse::<u64>()) {
            (true, Ok(value)) if value > 0 => Some(Word::Number(Number::Pos(value))),
            _ => Some(Word::Number(Number::Other)),
        }
    }
}
