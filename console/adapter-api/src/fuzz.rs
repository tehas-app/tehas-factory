//! The fuzz surface (#3352): the bodies the four adapter targets of the
//! workspace in ../../fuzz drive and the fixed-corpus tests at the foot of
//! this module run: the URL and path builder of the request gate, its
//! request and answer header filters, the origin reader and host name
//! check of the grants, and the frame codec of the wire profile. Each body
//! holds the property of its parser, so the
//! target, the corpus and the law have one owner. The default-off
//! `fuzzing` feature names this module for the fuzz workspace, and `test`
//! for the corpora: a build for shipping leaves it out.

use std::time::{Duration, Instant};

use serde::{de::DeserializeOwned, Serialize};
use tehas_ports::{Got, Sent, Step, Token};
use url::Url;

use crate::bindings::tehas::adapter::http::{Error, Host, Outbound, Rule};
use crate::frame::{self, Bad, Calls, Connection, Item, Kind, MAX_CHUNK, MAX_FRAME, PROTOCOL_V};
use crate::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route, Type, Var};
use crate::http::rules;
use crate::http::wire::{dns_name, Fault, Keys, Outgoing, Wire};
use crate::http::Gate;
use crate::typed;

/// The rules of 10.3 as the fuzz bodies name them: the lists and byte
/// rules restated here as the oracle the filters are held to, so a filter
/// that starts keeping what the spec refuses fails the corpus rather than
/// agreeing with itself. `http/rules.rs` stays their owner in the code.
const SENT: [&str; 3] = ["accept", "content-type", "if-none-match"];
const NEVER_SENT: [&str; 11] = [
    "host",
    "proxy-*",
    "forwarded",
    "x-forwarded-*",
    "connection",
    "transfer-encoding",
    "content-length",
    "authorization",
    "cookie",
    "tehas-*",
    "idempotency-key",
];
const READ: [&str; 6] = [
    "content-type",
    "content-length",
    "etag",
    "last-modified",
    "link",
    "retry-after",
];
const NEVER_READ: [&str; 3] = ["set-cookie", "www-authenticate", "location"];

/// The most bytes of one request header's value, as the gate holds it.
const VALUE_MAX: usize = 1024;

/// `p` percent-decoded, or None where a `%` is not followed by two hex
/// digits or the bytes are not UTF-8: the fuzz bodies' own decoder, so a
/// wrong decode alone bites in the corpus and not in both places at once.
fn decode(p: &str) -> Option<String> {
    let b = p.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Whether `name` is on `list`, a `*` ending a prefix entry, as the gate's
/// lists are read.
fn listed(name: &str, list: &[&str]) -> bool {
    let name = name.to_ascii_lowercase();
    list.iter().any(|l| match l.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => name == *l,
    })
}

/// Whether `name` is an HTTP header name (RFC 9110's token).
fn token(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"!#$&'*+-.^_`|~".contains(&b))
}

/// Whether `value` is an HTTP field value (RFC 9110, 5.5) of at most
/// `VALUE_MAX` bytes: visible ASCII, space and HTAB, no space or HTAB at
/// either end, and so no CR, LF, NUL, DEL or byte past ASCII anywhere.
fn field_value(value: &str) -> bool {
    let b = value.as_bytes();
    let blank = |c: &u8| *c == b' ' || *c == b'\t';
    b.len() <= VALUE_MAX
        && b.iter().all(|c| blank(c) || (b'!'..=b'~').contains(c))
        && !b.first().is_some_and(blank)
        && !b.last().is_some_and(blank)
}

/// The body of the `adapter_url` target: bytes as text through the URL and
/// path builder. The first byte chooses the mode (mod 4), the rest up to
/// the first NUL is the field: 0 the path rules of `path_ok`, 1 the
/// segment rules of `segment_of`, 2 the fill of a tag value into a fixed
/// template and its check by the gate, 3 the rebuild of a literal template
/// through the gate. None of them ever panics, and each claim below is
/// what the code of `http/rules.rs` and `http.rs` holds.
pub fn adapter_url(bytes: &[u8]) {
    let Some((mode, rest)) = bytes.split_first() else {
        return;
    };
    let field = rest.split(|b| *b == 0).next().unwrap_or(rest);
    let text = String::from_utf8_lossy(field);
    match mode % 4 {
        0 => paths(&text),
        1 => segments(&text),
        2 => tag_fill(&text),
        _ => rebuild(&text),
    }
}

/// What `path_ok` keeps holds the rules of 10.3, raw and decoded, and
/// overlaps itself; and the query rule answers a lone key of one type as
/// the type rule does.
fn paths(text: &str) {
    if rules::path_ok(text) {
        assert!(text.starts_with('/'), "{text:?} is not a path");
        assert!(
            text.bytes().all(|b| (b'!'..=b'~').contains(&b)),
            "{text:?} holds a byte outside the path rule"
        );
        let lower = text.to_ascii_lowercase();
        assert!(
            !lower.contains("%2f") && !lower.contains("%5c"),
            "{text:?} escapes a separator or a backslash"
        );
        let decoded = decode(text).expect("path_ok keeps only decodable text");
        for p in [text, decoded.as_str()] {
            assert!(!p.contains(['?', '#', '\\']), "{p:?} ends a path");
            assert!(!p.contains("//"), "{p:?} holds an empty segment");
            assert!(
                !p.split('/').any(|s| s == "." || s == ".."),
                "{p:?} holds a dot step"
            );
        }
        assert!(rules::overlap(text, text), "{text:?} overlaps no path");
    }
    // One query key of one type, answered the same as the type alone:
    // the pair rule of 10.3 over the same text.
    let keys = vec![("page".to_string(), Type::Number)];
    let query = vec![("page".to_string(), text.to_string())];
    assert_eq!(
        rules::query_ok(&keys, &query),
        rules::typed(text, Type::Number),
        "the query rule and the type rule disagree on {text:?}",
    );
}

/// What `segment_of` answers: None exactly for the values it refuses, and
/// otherwise one encoded segment that decodes back to the value. It
/// percent encodes the backslash, `?` and `#` that `path_ok` then refuses,
/// so a segment either passes the path rules or fails them only through
/// one of those three encodings: it is never claimed that it always
/// passes.
fn segments(text: &str) {
    let got = rules::segment_of(text);
    let refused = text.is_empty()
        || text == "."
        || text == ".."
        || text.contains(['/', '%'])
        || text.chars().any(char::is_control);
    assert_eq!(
        got.is_some(),
        !refused,
        "segment_of read {text:?} as {got:?}"
    );
    if let Some(s) = got {
        assert!(!s.is_empty(), "an empty segment from {text:?}");
        assert!(
            s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-._~%".contains(&b)),
            "{s:?} is not one encoded segment"
        );
        assert_eq!(
            decode(&s).as_deref(),
            Some(text),
            "{s:?} does not decode back to {text:?}"
        );
        if !rules::path_ok(&format!("/{s}")) {
            let lower = s.to_ascii_lowercase();
            assert!(
                lower.contains("%5c") || lower.contains("%3f") || lower.contains("%23"),
                "{s:?} of {text:?} fails the path rules for another reason",
            );
        }
    }
}

/// The template of the two gate modes: one tag variable the adapter fills.
const TAG_TEMPLATE: &str = "/r/{mark}";

/// A tag value filled into a fixed template: `fill` Ok means the path
/// `fits` its template, and the gate's own check is the final word on the
/// path rules (a `Tag` may hold `#`, which `fill` encodes and `path_ok`
/// refuses), so the gate refuses with `Rule::Path` exactly when the fill
/// failed, the filled path fails `path_ok`, or the rebuild changes it.
fn tag_fill(text: &str) {
    let vars = vec![("mark".to_string(), Var::Adapter(Type::Tag))];
    let args = vec![("mark".to_string(), text.to_string())];
    let filled = rules::fill(TAG_TEMPLATE, &vars, &args);
    if let Ok(path) = &filled {
        assert!(
            rules::fits(TAG_TEMPLATE, &vars, path),
            "{path:?} does not fit the template that filled it"
        );
        assert!(
            rules::typed(text, Type::Tag),
            "{text:?} filled a tag variable without being one",
        );
    }
    assert!(rules::segment_type(Type::Tag), "a tag fills no segment");
    let whole = filled
        .as_deref()
        .is_ok_and(|p| rules::path_ok(p) && rebuild_holds(p));
    let e = ask(TAG_TEMPLATE, vars, &args);
    assert_eq!(
        matches!(e, Error::Refused(Rule::Path)),
        !whole,
        "the gate answered {e:?} for the tag {text:?} filled to {filled:?}",
    );
}

/// A literal appended to a fixed template, checked whole by the gate: the
/// gate refuses with `Rule::Path` exactly when the path fails `path_ok` or
/// the rebuild at the origin changes it under `Url::set_path`. A template
/// the call cannot name is refused before the call, as `Rule::NoCall`.
fn rebuild(text: &str) {
    let template = format!("/p/{text}");
    let e = ask(&template, Vec::new(), &[]);
    if !rules::template_ok(&template) {
        assert!(
            matches!(e, Error::Refused(Rule::NoCall)),
            "a call that could not begin answered {e:?} for {template:?}",
        );
        return;
    }
    assert_eq!(
        matches!(e, Error::Refused(Rule::Path)),
        !(rules::path_ok(&template) && rebuild_holds(&template)),
        "the gate answered {e:?} for the template {template:?}",
    );
}

/// The fixed origin of the two gate modes.
fn fixed_origin() -> Origin {
    Origin::new("api", "https://api.example", false, &["GET"], Body::None)
        .expect("the fixed origin is exact")
}

/// Whether the rebuild of `http.rs` keeps `path` whole on the fixed
/// origin: the same steps of the gate's check, the set path, the second
/// parse and the holding.
fn rebuild_holds(path: &str) -> bool {
    let origin = fixed_origin();
    let mut url = origin.url().clone();
    url.set_path(path);
    url.set_query(None);
    Url::parse(url.as_str()).is_ok_and(|again| origin.holds(&again) && again.path() == path)
}

/// One GET of `template` through the gate of one granted origin and one
/// begun call, over a wire that never answers: the error the gate gives
/// before any byte, or the fault of the wire once it leaves. A call that
/// `begin` refused is answered `Rule::NoCall`, which is what a gate with
/// no call in flight must answer.
fn ask(template: &str, vars: Vec<(String, Var)>, args: &[(String, String)]) -> Error {
    let route = Route {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: template.to_string(),
        vars,
        query: Vec::new(),
        body: None,
        write: false,
        idempotent: true,
        persisted: None,
    };
    let call = Call {
        method: "m".to_string(),
        credential: Credential::None,
        routes: vec![route],
        writes: 0,
    };
    let limits = Limits {
        request: Duration::from_secs(5),
        margin: Duration::from_millis(1),
        answer: 4096,
        body: 4096,
        call: 1000,
        pass: 1000,
        redirects: 3,
        unsent: 1_000_000,
        renew: Duration::from_secs(1),
    };
    let grant = Grant::new(vec![fixed_origin()], &[], &[]).expect("the fixed grant is kept");
    let mut gate = Gate::new("p", "i", None, grant, limits, NoWire, NoKeys);
    let begun = gate
        .begin(call, Instant::now() + Duration::from_secs(30), None)
        .is_ok();
    let req = Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: template.to_string(),
        args: args.to_vec(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    };
    let e = match gate.request(req) {
        Ok(a) => panic!("a wire that never answers returned {}", a.status),
        Err(e) => e,
    };
    assert_eq!(
        begun,
        !matches!(e, Error::Refused(Rule::NoCall)),
        "begin and the gate disagree about the call of {template:?}",
    );
    e
}

/// The body of the `adapter_headers` target: bytes as a header name, its
/// value and up to four grant extras (the fields, split at NUL) through
/// the request filter `sent` and the answer filter `read`. A header the
/// filters keep is on its list, compared without case, with a token name
/// and, for a sent value, a field value that holds no CR, LF or NUL; a
/// header off the list is never kept, even one a grant names: each answer
/// equals what the lists say, both ways, and what a grant may name as an
/// extra is held to the same never lists.
pub fn adapter_headers(bytes: &[u8]) {
    let mut fields = bytes.split(|b| *b == 0);
    let name = String::from_utf8_lossy(fields.next().unwrap_or_default());
    let value = String::from_utf8_lossy(fields.next().unwrap_or_default());
    let extras: Vec<String> = fields
        .take(4)
        .map(|f| String::from_utf8_lossy(f).into_owned())
        .collect();
    let named =
        |list: &[&str]| listed(&name, list) || extras.iter().any(|e| e.eq_ignore_ascii_case(&name));
    let kept = rules::sent(&name, &value, &extras);
    assert_eq!(
        kept,
        named(&SENT) && token(&name) && !listed(&name, &NEVER_SENT) && field_value(&value),
        "sent answered {kept} for {name:?}: {value:?}",
    );
    if kept {
        assert!(
            !name.contains(['\r', '\n', '\0']) && !value.contains(['\r', '\n', '\0']),
            "{name:?}: {value:?} ends a header line",
        );
    }
    let read = rules::read(&name, &extras);
    assert_eq!(
        read,
        named(&READ) && !listed(&name, &NEVER_READ),
        "read answered {read} for {name:?}",
    );
    if read {
        assert!(
            !name.contains(['\r', '\n', '\0']),
            "{name:?} is read as a broken name",
        );
    }
    // The grant's own lists: what a grant may name as an extra, and no
    // more, holds for the filter's lists too.
    assert_eq!(
        rules::extra_sent_ok(&name),
        token(&name) && !listed(&name, &NEVER_SENT),
        "a grant named {name:?} as a sent extra against the filter",
    );
    assert_eq!(
        rules::extra_read_ok(&name),
        token(&name) && !listed(&name, &NEVER_READ),
        "a grant named {name:?} as a read extra against the filter",
    );
}

/// The body of the `adapter_origin` target: bytes as text through the
/// origin reader `Origin::new` and the name check `dns_name`, split at
/// NUL. What `Origin::new` accepts meets its own byte rules (10.1:
/// https only, a host of lowercase letters, digits, dots and hyphens, no
/// user information, no port, no path, query or fragment), and the URL
/// reader agrees where it parses. `dns_name` accepts any `xn--` label, so
/// its check is only that it never panics and never keeps a name the URL
/// reader reads as an address, where that reader succeeds.
pub fn adapter_origin(bytes: &[u8]) {
    let mut fields = bytes.split(|b| *b == 0);
    let text = String::from_utf8_lossy(fields.next().unwrap_or_default());
    let name = String::from_utf8_lossy(fields.next().unwrap_or_default());
    origins(&text);
    names(&name);
}

/// What `Origin::new` accepts is an exact https origin by its own rules,
/// and what it refuses is one of its own two refusals. That it accepts a
/// label beginning with a digit or ending with a hyphen, where vetting
/// refuses one, is a known gap of the adapter side (tehas-app/tehas-factory#3352):
/// it is not claimed here either way.
fn origins(text: &str) {
    let again = || Origin::new("api", text, false, &["GET"], Body::None);
    match again() {
        Ok(o) => {
            let trimmed = text.trim_end_matches('/');
            let host = trimmed
                .strip_prefix("https://")
                .expect("an accepted origin is https in its own words");
            assert!(
                !host.is_empty() && !host.contains(['/', '?', '#', '@', ':']),
                "{host:?} of {text:?} is no exact host",
            );
            assert!(!host.ends_with('.'), "{host:?} ends in a dot");
            assert!(
                host.bytes().all(|b| {
                    b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.'
                }),
                "{host:?} holds a byte no host of a grant holds",
            );
            assert_eq!(o.url().as_str(), format!("https://{host}/"), "{text:?}");
            assert!(o.holds(o.url()), "{text:?} does not hold its own origin");
            let parsed = Url::parse(text).expect("an accepted origin parses");
            assert!(
                matches!(parsed.host(), Some(url::Host::Domain(_))),
                "{text:?} reads as an address",
            );
            assert_eq!(parsed.host_str(), Some(host), "{text:?}");
            assert_eq!(parsed.path(), "/", "{text:?} holds a path");
            assert!(
                parsed.query().is_none() && parsed.fragment().is_none(),
                "{text:?} holds a query or a fragment",
            );
        }
        Err(why) => assert!(
            why.contains("not a URL") || why.contains("not an exact https origin"),
            "unknown refusal {why:?} for {text:?}",
        ),
    }
    assert_eq!(
        again().is_ok(),
        Origin::new("api", text, false, &["GET"], Body::None).is_ok(),
        "{text:?} answered twice two ways"
    );
}

/// What `dns_name` keeps, the URL reader never reads as an address where
/// it parses.
fn names(name: &str) {
    if dns_name(name) {
        if let Ok(u) = Url::parse(&format!("https://{name}")) {
            assert!(
                matches!(u.host(), Some(url::Host::Domain(_))),
                "{name:?} reads as an address",
            );
            assert_eq!(u.host_str(), Some(name), "{name:?} serializes otherwise");
        }
    }
}

/// The body of the `adapter_frame` target: the wire profile's three seams
/// over one stream of bytes. The first byte chooses the mode (mod 3): 0
/// the pure decoder `frame::decode`, 1 a stream of frames through
/// `Connection::take` and `Calls`, 2 the typed reader `typed::decode` of
/// a frame's body into two of the ports' own argument shapes. What the
/// subset cannot carry is refused, never bent: the decoder reads a float
/// head, a tag or an integer past `i64` as `Malformed` (`frame.rs`), and
/// the typed reader refuses the same shapes at the port boundary.
pub fn adapter_frame(bytes: &[u8]) {
    // The profile's two refusals, held to at this seam (typed.rs): what
    // it cannot carry is refused, never bent into a value it can carry.
    assert!(
        typed::encode(&1.5f64).is_err(),
        "a float crossed the profile",
    );
    assert!(
        typed::encode(&u64::MAX).is_err(),
        "an integer past i64 crossed the profile",
    );
    let Some((mode, rest)) = bytes.split_first() else {
        return;
    };
    match mode % 3 {
        0 => decoded(rest),
        1 => streamed(rest),
        _ => typed_body(rest),
    }
}

/// The decoder read whole: `TooLong` exactly for a frame naming more than
/// `MAX_FRAME` bytes, the reader's own two words never its answer (every
/// reader error maps to `Malformed`, `frame.rs`), and what it admits
/// survives its own encoder, names one of the six kinds, and carries a
/// version `take` knows or `take` refuses it.
fn decoded(bytes: &[u8]) {
    let declared = bytes
        .get(..4)
        .map(|h| u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as usize);
    let got = frame::decode(bytes);
    assert_eq!(
        matches!(got, Err(Bad::TooLong)),
        declared.is_some_and(|len| len > MAX_FRAME),
        "TooLong answered for a frame naming {declared:?} bytes",
    );
    if let Err(why) = &got {
        assert!(
            !matches!(why, Bad::Nesting | Bad::DuplicateKey),
            "decode answered {why:?}, a word its mapping never gives",
        );
    }
    if let Ok(f) = &got {
        assert_eq!(
            frame::decode(&frame::encode(f)),
            Ok(f.clone()),
            "a frame did not survive its own encoder",
        );
        assert_eq!(
            Kind::parse(f.kind.name()),
            Some(f.kind),
            "a frame names no kind of the six",
        );
        let mut conn = Connection::new();
        let mut calls = Calls::new();
        if conn.take(f, &mut calls).is_ok() {
            assert_eq!(f.v, PROTOCOL_V, "take admitted an unknown version");
        }
    }
}

/// The stream the callers hand the codec, frame after frame, each fed
/// through `Connection::take` and `Calls` as `caller.rs` does. Every frame
/// `take` admits continues the numbering, breaks no call rule, and holds a
/// bytes body within `MAX_CHUNK`. The size rule covers a `Value::Bytes`
/// body only (`frame.rs`): a list or map body passes at any size, a known
/// gap of the profile (tehas-app/tehas-factory#3352), not claimed either
/// way here.
fn streamed(bytes: &[u8]) {
    let mut conn = Connection::new();
    let mut calls = Calls::new();
    let mut expect: u64 = 0;
    let mut at = 0;
    while let Some(head) = bytes.get(at..at + 4) {
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(end) = at.checked_add(4).and_then(|a| a.checked_add(len)) else {
            return;
        };
        let Some(whole) = bytes.get(at..end) else {
            return;
        };
        let Ok(f) = frame::decode(whole) else { return };
        // What the rules must say before `take` speaks: a take that
        // started admitting what the profile refuses bites here.
        let was_open = calls.has(f.call);
        let chunk = match f.body.item_of() {
            Item::Bytes(b) => Some(b.len()),
            _ => None,
        };
        if conn.take(&f, &mut calls).is_err() {
            return; // the profile closes the connection on this frame
        }
        assert_eq!(f.seq, expect, "take admitted a frame out of order");
        expect += 1;
        match f.kind {
            Kind::Call => assert!(!was_open, "take opened one call twice"),
            Kind::End | Kind::Cancel => {
                assert!(was_open, "take passed a frame for no call in flight")
            }
            Kind::Chunk => {
                if let Some(size) = chunk {
                    assert!(size <= MAX_CHUNK, "a chunk of {size} bytes passed");
                }
            }
            Kind::Ack | Kind::Callback => {}
        }
        at = end;
    }
}

/// A frame's body through the typed reader, into two of the ports'
/// argument shapes: a value they hold comes back whole through their own
/// encoder, and one they cannot hold is refused, never bent.
fn typed_body(bytes: &[u8]) {
    let Ok(f) = frame::decode(bytes) else { return };
    let item = f.body.item_of();
    port_whole::<Step>(&item, "a step");
    port_whole::<Got<u64>>(&item, "an outcome");
}

/// One port shape over the body: what `typed::decode` admits, its own
/// `typed::encode` gives back the same value.
fn port_whole<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(
    item: &Item,
    what: &str,
) {
    if let Ok(x) = typed::decode::<T>(item) {
        let again = typed::encode(&x)
            .unwrap_or_else(|why| panic!("a decoded {what} cannot go back: {why}"));
        assert_eq!(
            typed::decode::<T>(&again),
            Ok(x),
            "a {what} bent through its own encoder",
        );
    }
}

/// A wire that answers nothing: the gate refuses its request or faults
/// with this, never answers it.
struct NoWire;

impl Wire for NoWire {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<crate::http::wire::Incoming, Fault> {
        Err(Fault::Unavailable(Sent::No))
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// Keys with nothing to give: no token, and no secret to find.
struct NoKeys;

impl Keys for NoKeys {
    fn factory(&mut self, _: &str, _: Instant) -> Option<Token> {
        None
    }
    fn secret_in(&self, _: &[u8]) -> bool {
        false
    }
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every file
    //! under `fuzz/corpora/<target>/` goes through the same body the
    //! cargo-fuzz target drives, so a parse that accepts what the spec
    //! refuses fails the gate without a campaign. The long nightly runs
    //! are the fuzz workspace's; this is the floor.

    use super::{adapter_frame, adapter_headers, adapter_origin, adapter_url};
    use std::path::PathBuf;

    /// Every file of one corpus, through one body.
    fn run(target: &str, body: impl Fn(&[u8])) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join(target);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of {target} must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of {target} holds nothing to run"
        );
        for file in files {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            body(&bytes);
        }
    }

    #[test]
    fn the_adapter_url_corpus_builds_only_whole_paths() {
        run("adapter_url", adapter_url);
    }

    #[test]
    fn the_adapter_headers_corpus_keeps_only_listed_headers() {
        run("adapter_headers", adapter_headers);
    }

    #[test]
    fn the_adapter_origin_corpus_reads_only_exact_origins() {
        run("adapter_origin", adapter_origin);
    }

    #[test]
    fn the_adapter_frame_corpus_reads_only_the_profiles_frames() {
        run("adapter_frame", adapter_frame);
    }
}
