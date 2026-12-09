//! `http.request`, the host function an adapter reaches the network by
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.3 and 10.4). The
//! gate holds the credential and sends a request only to a granted origin,
//! on a route of the port call in flight, within the call's deadline, its
//! paging limit, its writes and the pass's request budget. It records every
//! request, refused ones too, while the pass's requests it answers without
//! sending keep their cap (`Limits::unsent`): past it each is answered
//! `cut`, and only the first of those is recorded, as held.
//!
//! On a graphql route the adapter sends no document: its body is one JSON
//! object of an `operation`, the name of a persisted operation one of the
//! call's routes sends, and its `variables`. The host sends the text it
//! holds for that name, with the variables it fills (the repository)
//! beside the adapter's, and refuses any other body before its first
//! byte: a batch, a document, a name the call does not send, a
//! variable the host fills or named like a repository's locator, or a
//! search string that asks more than the route's repository. A body
//! past the cap of every route it may name is refused before it is read.
//!
//! - `grant`: the granted origins, a port call's routes and the caps.
//! - `rules`: the path, value and header rules, pure.
//! - `wire`: the gate's edges, the wire and the keys, and its records.
//!
//! What the gate leaves to its callers: the egress connection, its address
//! checks and core's name resolution (10.5, 5.2); the route table read
//! from `routes.json` and the signed entry, `dist/operations.json` among
//! them; streamed downloads; the records' store.

pub mod grant;
mod rules;
pub mod wire;

use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tehas_ports::{Sent, Token};
use url::Url;

use crate::bindings::tehas::adapter::http::{Answer, Error, Host, Outbound, Rule};
use crate::bindings::tehas::adapter::outcome as w;
use grant::{Body, Call, Credential, Grant, Limits, Route, Var};
use wire::{Decision, Fault, Keys, Outgoing, Record, Wire};

/// The request gate of one adapter instance, for one pass.
pub struct Gate<W, K> {
    plugin: String,
    instance: String,
    grant: Grant,
    limits: Limits,
    wire: W,
    keys: K,
    /// What is left of the pass's request budget.
    left: u32,
    call: Option<InFlight>,
    records: Vec<Record>,
    /// The requests of the pass answered without being sent.
    unsent: u32,
}

/// The port call in flight, and what it has spent.
struct InFlight {
    call: Call,
    deadline: Instant,
    person: Option<Token>,
    factory: Option<Token>,
    made: u32,
    writes: u32,
    /// The routes, by index, whose last write came back `Sent::Maybe`.
    maybe: BTreeSet<usize>,
}

/// Every route of the call in flight that names one request's filled
/// path, by index, and the class they share: the class the request is
/// charged as, whichever route the adapter asked by name. `begin` refuses
/// routes of one origin and method that can name one path and differ in
/// class, so they agree.
struct Hit {
    routes: Vec<usize>,
    write: bool,
    idempotent: bool,
}

impl Hit {
    /// The routes of `routes` on `origin` with `method` that name `path`,
    /// or None where none does or two of them differ in class.
    fn of(routes: &[Route], origin: &str, method: &str, path: &str) -> Option<Hit> {
        let named: Vec<(usize, &Route)> = routes
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                r.origin == origin && r.method == method && rules::overlap(&r.path, path)
            })
            .collect();
        let (_, one) = named.first()?;
        let (write, idempotent) = (one.write, one.idempotent);
        named
            .iter()
            .all(|(_, r)| r.write == write && r.idempotent == idempotent)
            .then(|| Hit {
                routes: named.iter().map(|(i, _)| *i).collect(),
                write,
                idempotent,
            })
    }

    /// Whether a write on these routes is past the call's writes, or
    /// follows a write on any of them that may have gone out while
    /// sending twice is not sending once.
    fn held(&self, f: &InFlight) -> bool {
        self.write
            && (f.writes >= f.call.writes
                || (!self.idempotent && self.routes.iter().any(|r| f.maybe.contains(r))))
    }
}

/// Why a port call could not begin.
#[derive(Debug, PartialEq, Eq)]
pub enum Begin {
    /// Another is in flight.
    InFlight,
    /// The call breaks a rule of its routes, or a person's call came with
    /// no token.
    Invalid(String),
    /// The pass's budget cannot hold the call's writes.
    Spent,
}

/// A request the gate let through, built.
struct Built {
    hit: Hit,
    url: Url,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
}

const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];

/// The graphql route of `routes` a request's `body` names, and the body
/// the host sends for it: the route's operation, its text and name, and
/// the adapter's variables with the route's own beside them. The adapter's
/// body is one JSON object of `operation`, a string, and `variables`, an
/// object, which may be left out. `Body` for any other: none, an array (a
/// batch), a document, a field besides those two, a variable the host
/// fills or one named like a repository's locator, or a search string
/// ([`searched`]) that is not [`one_repository`] of the route's `owner`
/// and `name`. `Route` for a name no route of `routes` sends.
fn operation_body<'a>(
    mut routes: impl Iterator<Item = &'a Route>,
    body: Option<&[u8]>,
) -> Result<(&'a Route, Vec<u8>), Rule> {
    use serde_json::Value;
    let Some(Value::Object(mut top)) = body.and_then(|b| serde_json::from_slice(b).ok()) else {
        return Err(Rule::Body);
    };
    let Some(Value::String(name)) = top.remove("operation") else {
        return Err(Rule::Body);
    };
    let mut vars = match top.remove("variables") {
        None => serde_json::Map::new(),
        Some(Value::Object(vars)) => vars,
        Some(_) => return Err(Rule::Body),
    };
    if !top.is_empty() {
        return Err(Rule::Body);
    }
    let Some((r, op)) = routes.find_map(|r| {
        r.persisted
            .as_ref()
            .filter(|o| o.name == name)
            .map(|o| (r, o))
    }) else {
        return Err(Rule::Route);
    };
    if vars
        .keys()
        .any(|k| locator(k) || r.vars.iter().any(|(v, _)| v == k))
    {
        return Err(Rule::Body);
    }
    let searches = searched(&op.text);
    if !searches.is_empty() {
        let held = |k: &str| {
            r.vars.iter().find_map(|(v, s)| match s {
                Var::Instance(s) if v == k => Some(s.as_str()),
                _ => None,
            })
        };
        let (Some(owner), Some(repo)) = (held("owner"), held("name")) else {
            return Err(Rule::Body);
        };
        for k in &searches {
            match vars.get(k) {
                Some(Value::String(q)) if one_repository(q, owner, repo) => {}
                _ => return Err(Rule::Body),
            }
        }
    }
    for (k, v) in &r.vars {
        let Var::Instance(v) = v else {
            return Err(Rule::Body);
        };
        vars.insert(k.clone(), Value::String(v.clone()));
    }
    let sent = serde_json::json!({
        "query": op.text,
        "operationName": op.name,
        "variables": vars,
    });
    serde_json::to_vec(&sent)
        .map(|b| (r, b))
        .map_err(|_| Rule::Body)
}

/// The variables operation `text` passes as the `query` of a `search`
/// field: its search strings, which the adapter fills.
fn searched(text: &str) -> Vec<String> {
    #[derive(PartialEq)]
    enum T {
        Word(String),
        Var(String),
        Mark(char),
    }
    let chars: Vec<char> = text.chars().collect();
    let word = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        // Strings as `grant::defines` reads them, which vetted the text.
        if c == '"' {
            let at = |i: usize, s: &str| {
                s.chars()
                    .enumerate()
                    .all(|(k, c)| chars.get(i + k) == Some(&c))
            };
            if at(i, "\"\"\"") {
                i += 3;
                while i < chars.len() && !at(i, "\"\"\"") {
                    i += if at(i, "\\\"\"\"") { 4 } else { 1 };
                }
                i += 3;
            } else {
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    i += if chars[i] == '\\' { 2 } else { 1 };
                }
                i += 1;
            }
            continue;
        }
        if word(&c) || c == '$' {
            let start = i + usize::from(c == '$');
            i = start;
            while chars.get(i).is_some_and(word) {
                i += 1;
            }
            let w: String = chars[start..i].iter().collect();
            tokens.push(if c == '$' { T::Var(w) } else { T::Word(w) });
            continue;
        }
        if !c.is_whitespace() && c != ',' {
            tokens.push(T::Mark(c));
        }
        i += 1;
    }
    let mut found = Vec::new();
    for (n, t) in tokens.iter().enumerate() {
        if *t != T::Word("search".into()) || tokens.get(n + 1) != Some(&T::Mark('(')) {
            continue;
        }
        let mut depth = 0;
        for (k, t) in tokens[n + 1..].iter().enumerate() {
            match t {
                T::Mark('(' | '[' | '{') => depth += 1,
                T::Mark(')' | ']' | '}') => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            let at = n + 1 + k;
            if depth == 1
                && *t == T::Word("query".into())
                && tokens.get(at + 1) == Some(&T::Mark(':'))
            {
                if let Some(T::Var(v)) = tokens.get(at + 2) {
                    found.push(v.clone());
                }
            }
        }
    }
    found
}

/// The qualifiers a search string may hold beside its one `repo:`: none
/// of them scopes a search to a repository or an account.
const QUALIFIERS: [&str; 9] = [
    "is", "label", "sort", "closed", "created", "updated", "in", "state", "no",
];

/// Whether search string `q` asks the issues of `owner/name` alone: one
/// `repo:` qualifier of it, in any case, spelt plain and not negated,
/// and beside it only the qualifiers of [`QUALIFIERS`], plain words and
/// quoted phrases, split by spaces. A backslash, a control character,
/// a quote that does not close, a boolean word, a bracket, `+`, `%` or
/// any character outside printable ASCII outside quotes is text the host
/// does not read, and is refused with the rest.
fn one_repository(q: &str, owner: &str, name: &str) -> bool {
    let mut terms: Vec<String> = vec![String::new()];
    let mut quoted = false;
    for c in q.chars() {
        if c == '\\' || c.is_control() {
            return false;
        }
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => {
                terms.push(String::new());
                continue;
            }
            '(' | ')' | '+' | '%' if !quoted => return false,
            '!'..='~' => {}
            _ if !quoted => return false,
            _ => {}
        }
        if let Some(t) = terms.last_mut() {
            t.push(c);
        }
    }
    if quoted {
        return false;
    }
    let mut repos = 0;
    for term in terms.iter().filter(|t| !t.is_empty()) {
        // The colons outside quotes: the first ends the qualifier's name.
        let mut quoted = false;
        let colons: Vec<usize> = term
            .char_indices()
            .filter(|(_, c)| {
                quoted ^= *c == '"';
                *c == ':' && !quoted
            })
            .map(|(i, _)| i)
            .collect();
        let Some(&at) = colons.first() else {
            if ["OR", "AND", "NOT"]
                .iter()
                .any(|w| term.eq_ignore_ascii_case(w))
            {
                return false;
            }
            continue;
        };
        let (key, value) = (&term[..at], &term[at + 1..]);
        if key == "repo" {
            let plain = value.split('/').count() == 2
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
            if !plain || !value.eq_ignore_ascii_case(&format!("{owner}/{name}")) {
                return false;
            }
            repos += 1;
            continue;
        }
        let key = key.strip_prefix('-').unwrap_or(key);
        let dated = matches!(key, "closed" | "created" | "updated");
        if !QUALIFIERS.contains(&key) || (colons.len() > 1 && !dated) {
            return false;
        }
    }
    repos == 1
}

/// Whether a variable is named like a repository's locator, case and `_`
/// aside: `owner`, `name`, `nameWithOwner`, or a name that starts `repo`.
fn locator(key: &str) -> bool {
    let key: String = key
        .chars()
        .filter(|c| *c != '_')
        .flat_map(char::to_lowercase)
        .collect();
    matches!(key.as_str(), "owner" | "name" | "namewithowner") || key.starts_with("repo")
}

impl<W: Wire, K: Keys> Gate<W, K> {
    pub fn new(
        plugin: &str,
        instance: &str,
        grant: Grant,
        limits: Limits,
        wire: W,
        keys: K,
    ) -> Gate<W, K> {
        Gate {
            plugin: plugin.to_string(),
            instance: instance.to_string(),
            grant,
            left: limits.pass,
            limits,
            wire,
            keys,
            call: None,
            records: Vec::new(),
            unsent: 0,
        }
    }

    /// Opens `call`, to end by `deadline`. A write call reserves its writes
    /// from the pass's budget here, or is refused whole. `person` is the
    /// token of the person a `Credential::Person` call serves, valid until
    /// the call ends.
    pub fn begin(
        &mut self,
        call: Call,
        deadline: Instant,
        person: Option<Token>,
    ) -> Result<(), Begin> {
        if self.call.is_some() {
            return Err(Begin::InFlight);
        }
        call.check(&self.grant).map_err(Begin::Invalid)?;
        if (call.credential == Credential::Person) != person.is_some() {
            return Err(Begin::Invalid(format!(
                "{}: a person's token goes with a person's call alone",
                call.method
            )));
        }
        if call.writes > self.left {
            return Err(Begin::Spent);
        }
        self.left -= call.writes;
        self.call = Some(InFlight {
            call,
            deadline,
            person,
            factory: None,
            made: 0,
            writes: 0,
            maybe: BTreeSet::new(),
        });
        Ok(())
    }

    /// Ends the call in flight: its tokens are dropped, and the writes it
    /// reserved and did not make go back to the pass. Neither count can
    /// pass its bounds.
    pub fn end(&mut self) {
        if let Some(f) = self.call.take() {
            let unmade = f.call.writes.saturating_sub(f.writes);
            self.left = self.left.saturating_add(unmade);
        }
    }

    /// What is left of the pass's request budget.
    pub fn left(&self) -> u32 {
        self.left
    }

    /// Every request so far, oldest first.
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn wire(&self) -> &W {
        &self.wire
    }

    pub fn wire_mut(&mut self) -> &mut W {
        &mut self.wire
    }

    pub fn keys(&self) -> &K {
        &self.keys
    }

    /// `req` held to the grant and the call in flight, and built.
    fn check(&self, req: &Outbound) -> Result<Built, Error> {
        let refused = |r| Err(Error::Refused(r));
        let Some(f) = &self.call else {
            return refused(Rule::NoCall);
        };
        let Some(origin) = self.grant.origin(&req.origin) else {
            return refused(Rule::Origin);
        };
        if !origin.methods.contains(&req.method) {
            return refused(Rule::Method);
        }
        let named =
            |r: &&Route| r.origin == req.origin && r.method == req.method && r.path == req.path;
        let Some(route) = f.call.routes.iter().find(named) else {
            return refused(Rule::Route);
        };
        let origin_cap = match origin.body {
            Body::None => 0,
            Body::Bounded(n) => n,
        };
        let cap = |r: &Route| r.body.map(|n| n.min(origin_cap).min(self.limits.body));
        // A graphql path is named by the call's graphql routes alone
        // (`Call::check`): the operation the body names picks the route.
        let (route, body) = match &route.persisted {
            None => (route, req.body.clone()),
            Some(_) => {
                // No body is read past the cap of every route it may name.
                let most = f.call.routes.iter().filter(named).filter_map(cap).max();
                let len = req.body.as_ref().map_or(0, Vec::len);
                if !most.is_some_and(|c| len <= c as usize) {
                    return refused(Rule::Body);
                }
                let routes = f.call.routes.iter().filter(named);
                match operation_body(routes, req.body.as_deref()) {
                    Ok((route, body)) => (route, Some(body)),
                    Err(rule) => return refused(rule),
                }
            }
        };
        let Ok(path) = rules::fill(&route.path, &route.vars, &req.args) else {
            return refused(Rule::Path);
        };
        if !rules::path_ok(&path) {
            return refused(Rule::Path);
        }
        for (n, (k, v)) in req.query.iter().enumerate() {
            let ty = route.query.iter().find(|(q, _)| q == k).map(|(_, t)| *t);
            let twice = req.query[..n].iter().any(|(j, _)| j == k);
            if twice || !ty.is_some_and(|t| rules::typed(v, t)) {
                return refused(Rule::Query);
            }
        }
        for (n, (k, v)) in req.headers.iter().enumerate() {
            let twice = req.headers[..n]
                .iter()
                .any(|(j, _)| j.eq_ignore_ascii_case(k));
            if twice || !rules::sent(k, v, self.grant.sent()) {
                return refused(Rule::Header);
            }
        }
        if let Some(b) = &body {
            if !cap(route).is_some_and(|c| b.len() <= c as usize) {
                return refused(Rule::Body);
            }
        }
        // The request is charged to every route its filled path names, not
        // to the one the adapter asked by name.
        let Some(hit) = Hit::of(&f.call.routes, &req.origin, &req.method, &path) else {
            return refused(Rule::Route);
        };
        if hit.held(f) {
            return refused(Rule::Writes);
        }
        let mut url = origin.url().clone();
        url.set_path(&path);
        if req.query.is_empty() {
            url.set_query(None);
        } else {
            url.query_pairs_mut().clear().extend_pairs(&req.query);
        }
        let again = Url::parse(url.as_str()).ok();
        if !again.is_some_and(|u| origin.holds(&u) && u.path() == path) {
            return refused(Rule::Path);
        }
        Ok(Built {
            hit,
            url,
            headers: req.headers.clone(),
            body,
        })
    }

    /// Records one request of the call in flight.
    fn note(&mut self, req: &Outbound, path: &str, decision: Decision, started: Instant) {
        self.records.push(Record {
            at: SystemTime::now(),
            plugin: self.plugin.clone(),
            instance: self.instance.clone(),
            call: self
                .call
                .as_ref()
                .map(|f| f.call.method.clone())
                .unwrap_or_default(),
            origin: req.origin.clone(),
            method: req.method.clone(),
            path: path.to_string(),
            peer: None,
            decision,
            status: None,
            sent: 0,
            got: 0,
            took: started.elapsed(),
        });
    }

    /// Sends `b` and follows its redirects. Each hop is a request of its
    /// own: it counts against the call and the pass, and is recorded.
    /// Every hop, the first included, is charged to the routes its path
    /// names, a write to the call's writes and a read to the pass's budget;
    /// a redirect never changes that class. Once a hop went out, no exit
    /// says that nothing was sent.
    fn send(&mut self, req: &Outbound, b: Built, started: Instant) -> Result<Answer, Error> {
        let first = req.origin.clone();
        let mut url = b.url;
        let mut method = req.method.clone();
        let mut body = b.body;
        let write = b.hit.write;
        let mut hit = b.hit;
        let mut hops = 0;
        loop {
            let path = url.path().to_string();
            let Some(f) = self.call.as_mut() else {
                return Err(self.refusal(req, &path, hops, Rule::NoCall, started));
            };
            let held = if f.made >= self.limits.call {
                Some((Error::Cut, Rule::Paging))
            } else if !write && self.left == 0 {
                Some((Error::Spent, Rule::Budget))
            } else {
                None
            };
            if let Some((e, rule)) = held {
                // Past the first hop a request already left: the limit
                // refuses what came back, it does not say nothing went.
                if hops > 0 {
                    return Err(self.refusal(req, &path, hops, rule, started));
                }
                return Err(self.unsent(req, &path, Decision::Held, started, e));
            }
            // The first hop was held to the call's writes before it left;
            // each redirect hop onto a write route is held to them again,
            // and to the last maybe of every route its path names, and one
            // past them is not sent.
            if hops > 0 && hit.held(f) {
                return Err(self.refusal(req, &path, hops, Rule::Writes, started));
            }
            let now = Instant::now();
            let end = f
                .deadline
                .checked_sub(self.limits.margin)
                .unwrap_or(f.deadline)
                .min(started + self.limits.request);
            if end <= now {
                let e = Error::Timeout(after(Sent::No, hops));
                return Err(self.held(req, &path, hops, started, e));
            }
            let Some(origin) = self.grant.origin_of(&url) else {
                return Err(self.refusal(req, &path, hops, Rule::Redirect, started));
            };
            let origin_id = origin.id.clone();
            let attach = origin.credential && origin_id == first;
            let kind = if attach {
                f.call.credential
            } else {
                Credential::None
            };
            if kind == Credential::Factory {
                let renew = self.limits.renew.as_secs() as i64;
                let fresh = |t: &Token| t.until.secs() - secs() >= renew;
                if !f.factory.as_ref().is_some_and(fresh) {
                    f.factory = self.keys.factory(&f.call.method);
                }
            }
            let credential = match kind {
                Credential::None => None,
                Credential::Person => f.person.as_ref(),
                Credential::Factory => f.factory.as_ref(),
            }
            .filter(|t| t.until.secs() > secs());
            if kind != Credential::None && credential.is_none() {
                let e = Error::Unavailable(after(Sent::No, hops));
                return Err(self.held(req, &path, hops, started, e));
            }
            let out = Outgoing {
                origin: &origin_id,
                method: &method,
                url: &url,
                headers: &b.headers,
                credential,
                body: body.as_deref(),
                deadline: end,
                answer: self.limits.answer,
            };
            let sent = body.as_ref().map_or(0, |b| b.len() as u64);
            let got = self.wire.send(&out);
            f.made += 1;
            if write {
                f.writes += 1;
            } else {
                self.left -= 1;
            }
            let incoming = match got {
                Err(fault) => {
                    let maybe = matches!(
                        fault,
                        Fault::Timeout(Sent::Maybe) | Fault::Unavailable(Sent::Maybe)
                    );
                    if maybe && write && !hit.idempotent {
                        f.maybe.extend(hit.routes.iter().copied());
                    }
                    self.note(req, &path, Decision::Failed(fault), started);
                    return Err(match fault {
                        Fault::Timeout(s) => Error::Timeout(after(s, hops)),
                        Fault::Unavailable(s) => Error::Unavailable(after(s, hops)),
                        Fault::TooLarge => Error::TooLarge,
                    });
                }
                Ok(i) => i,
            };
            self.note(req, &path, Decision::Answered, started);
            if let Some(r) = self.records.last_mut() {
                r.peer = incoming.peer;
                r.status = Some(incoming.status);
                r.sent = sent;
                r.got = incoming.body.len() as u64;
            }
            if REDIRECTS.contains(&incoming.status) {
                hops += 1;
                let next = (hops <= self.limits.redirects
                    && matches!(method.as_str(), "GET" | "HEAD"))
                .then(|| self.redirect(&url, &method, &incoming.headers, write))
                .flatten();
                let Some((next, to)) = next else {
                    self.refuse_last(Rule::Redirect);
                    return Err(Error::RefusedAfterSend(Rule::Redirect));
                };
                hit = to;
                url = next;
                method = if method == "HEAD" {
                    method
                } else {
                    "GET".to_string()
                };
                body = None;
                continue;
            }
            if incoming.body.len() > self.limits.answer as usize {
                return Err(Error::TooLarge);
            }
            if self.holds_secret(&incoming) {
                self.refuse_last(Rule::Secret);
                return Err(Error::RefusedAfterSend(Rule::Secret));
            }
            let headers = incoming
                .headers
                .into_iter()
                .filter(|(k, _)| rules::read(k, self.grant.read()))
                .collect();
            return Ok(Answer {
                status: incoming.status,
                headers,
                body: incoming.body,
            });
        }
    }

    /// Where a redirect from `url` goes, and the routes its path names, if
    /// it may: `https`, a granted origin, the path rules, and a path named
    /// by routes of the call in flight for `method` whose class is `write`.
    /// A path that a route of the other class also names is refused: a
    /// redirect never changes what a request is charged to. One of those
    /// routes must also hold the target as it holds a request: its path
    /// filled by the fill rules (the host's values equal, the adapter's
    /// typed) and its query on the route's keys, typed, each once. The hop
    /// goes out with the query rebuilt from the pairs checked, encoded as
    /// the host encodes a request's, never as the server wrote it: text the
    /// decoded check does not see, such as a raw `;`, never reaches the
    /// wire.
    fn redirect(
        &self,
        url: &Url,
        method: &str,
        headers: &[(String, String)],
        write: bool,
    ) -> Option<(Url, Hit)> {
        let to = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("location"))?;
        let mut next = url.join(&to.1).ok()?;
        let origin = self.grant.origin_of(&next)?;
        let f = self.call.as_ref()?;
        let hit = Hit::of(&f.call.routes, &origin.id, method, next.path())?;
        let query: Vec<(String, String)> = next.query_pairs().into_owned().collect();
        let filled = hit.routes.iter().map(|i| &f.call.routes[*i]).any(|r| {
            rules::fits(&r.path, &r.vars, next.path()) && rules::query_ok(&r.query, &query)
        });
        let ok = next.scheme() == "https"
            && next.username().is_empty()
            && next.password().is_none()
            && rules::path_ok(next.path())
            && hit.write == write
            && filled;
        if query.is_empty() {
            next.set_query(None);
        } else {
            next.query_pairs_mut().clear().extend_pairs(&query);
        }
        ok.then_some((next, hit))
    }

    /// A request answered `e` without being sent, at its hop `hops`: one
    /// of the pass's unsent while nothing has left the host, and recorded
    /// as held either way while that count keeps its cap.
    fn held(&mut self, req: &Outbound, path: &str, hops: u32, started: Instant, e: Error) -> Error {
        if hops == 0 {
            return self.unsent(req, path, Decision::Held, started, e);
        }
        self.note(req, path, Decision::Held, started);
        e
    }

    /// A request the gate answers without sending it, refused or held
    /// before its first byte. Each costs one from the pass's count of
    /// those, `Limits::unsent`: within it the request is recorded as
    /// `decision` and answered `e`; past it, every one is answered `cut`,
    /// and only the first is recorded, as held, so the records never grow
    /// without bound.
    fn unsent(
        &mut self,
        req: &Outbound,
        path: &str,
        decision: Decision,
        started: Instant,
        e: Error,
    ) -> Error {
        self.unsent = self.unsent.saturating_add(1);
        if self.unsent <= self.limits.unsent {
            self.note(req, path, decision, started);
            return e;
        }
        if self.unsent - 1 == self.limits.unsent {
            self.note(req, path, Decision::Held, started);
        }
        Error::Cut
    }

    /// Marks the last record, a request that went out, as refused after
    /// it was sent.
    fn refuse_last(&mut self, rule: Rule) {
        if let Some(r) = self.records.last_mut() {
            r.decision = Decision::RefusedAfterSend(rule);
        }
    }

    /// The refusal of a request at its hop `hops`: `refused` while nothing
    /// has left the host, `refused-after-send` once a hop went out.
    fn refusal(
        &mut self,
        req: &Outbound,
        path: &str,
        hops: u32,
        rule: Rule,
        started: Instant,
    ) -> Error {
        if hops == 0 {
            self.unsent(
                req,
                path,
                Decision::Refused(rule),
                started,
                Error::Refused(rule),
            )
        } else {
            self.refuse_last(rule);
            Error::RefusedAfterSend(rule)
        }
    }

    /// Whether an answer holds a token the gate holds, or a secret the
    /// keys know of.
    fn holds_secret(&self, a: &wire::Incoming) -> bool {
        let tokens = self
            .call
            .as_ref()
            .map(|f| [f.person.as_ref(), f.factory.as_ref()])
            .into_iter()
            .flatten()
            .flatten();
        let mut texts: Vec<&[u8]> = vec![&a.body];
        texts.extend(a.headers.iter().map(|(_, v)| v.as_bytes()));
        tokens
            .map(|t| t.secret.expose().as_bytes())
            .filter(|s| !s.is_empty())
            .any(|s| texts.iter().any(|t| t.windows(s.len()).any(|w| w == s)))
            || texts.iter().any(|t| self.keys.secret_in(t))
    }
}

fn secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// What the adapter is told of a request's sending, at its hop `hops`:
/// once a hop went out, never that nothing did.
fn after(s: Sent, hops: u32) -> w::Sent {
    match s {
        Sent::No if hops == 0 => w::Sent::No,
        _ => w::Sent::Maybe,
    }
}

impl<W: Wire, K: Keys> Host for Gate<W, K> {
    fn request(&mut self, req: Outbound) -> Result<Answer, Error> {
        let started = Instant::now();
        match self.check(&req) {
            Ok(b) => self.send(&req, b, started),
            Err(e) => {
                let rule = match e {
                    Error::Refused(r) => r,
                    _ => Rule::Unknown,
                };
                let path = req.path.clone();
                Err(self.unsent(&req, &path, Decision::Refused(rule), started, e))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoWire;

    impl Wire for NoWire {
        fn send(&mut self, _: &Outgoing<'_>) -> Result<wire::Incoming, Fault> {
            Err(Fault::Unavailable(Sent::No))
        }
    }

    struct NoKeys;

    impl Keys for NoKeys {
        fn factory(&mut self, _: &str) -> Option<Token> {
            None
        }
        fn secret_in(&self, _: &[u8]) -> bool {
            false
        }
    }

    fn in_flight(reserved: u32, made: u32) -> InFlight {
        InFlight {
            call: Call {
                method: "m".to_string(),
                credential: Credential::None,
                routes: vec![],
                writes: reserved,
            },
            deadline: Instant::now(),
            person: None,
            factory: None,
            made,
            writes: made,
            maybe: BTreeSet::new(),
        }
    }

    #[test]
    fn end_never_passes_the_bounds_of_its_counts() {
        let limits = Limits {
            pass: 5,
            ..Limits::default()
        };
        let grant = Grant::new(vec![], &[], &[]).unwrap();
        let mut g = Gate::new("p", "i", grant, limits, NoWire, NoKeys);
        g.call = Some(in_flight(1, 3));
        g.end();
        assert_eq!(g.left(), 5, "more writes made than reserved give back none");
        g.left = u32::MAX - 1;
        g.call = Some(in_flight(4, 0));
        g.end();
        assert_eq!(g.left(), u32::MAX);
    }
}
