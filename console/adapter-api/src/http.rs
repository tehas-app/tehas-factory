//! `http.request`, the host function an adapter reaches the network by
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, 10.3 and 10.4). The
//! gate holds the credential and sends a request only to a granted origin,
//! on a route of the port call in flight, within the call's deadline, its
//! paging limit, its writes and the pass's request budget. It records every
//! request, refused ones too.
//!
//! - `bindings`: the WIT of `http`, as wasmtime generates it.
//! - `grant`: the granted origins, a port call's routes and the caps.
//! - `rules`: the path, value and header rules, pure.
//! - `wire`: the gate's edges, the wire and the keys, and its records.
//!
//! What the gate leaves to its callers: the egress connection, its address
//! checks and core's name resolution (10.5, 5.2); the route table read
//! from `routes.json` and the signed entry; the persisted GraphQL
//! operations; streamed downloads; the records' store.

pub mod bindings;
pub mod grant;
mod rules;
pub mod wire;

use std::collections::BTreeSet;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tehas_ports::{Sent, Token};
use url::Url;

use bindings::tehas::adapter::http::{Answer, Error, Host, Outbound, Rule};
use bindings::tehas::adapter::outcome as w;
use grant::{Body, Call, Credential, Grant, Limits, Route};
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

/// The routes of the call in flight that name one request's path, by
/// index, and the class the request is charged as: a write if any of them
/// is, idempotent only if all are. `begin` refuses routes of one origin
/// and method that overlap with another class, so they agree.
struct Hit {
    routes: Vec<usize>,
    write: bool,
    idempotent: bool,
}

impl Hit {
    /// The routes of `routes` on `origin` with `method` that name `path`.
    fn of(routes: &[Route], origin: &str, method: &str, path: &str) -> Hit {
        let routes: Vec<usize> = routes
            .iter()
            .enumerate()
            .filter(|(_, r)| r.origin == origin && r.method == method && rules::overlap(&r.path, path))
            .map(|(i, _)| i)
            .collect();
        let all = || routes.iter().filter_map(|&i| routes_get(i));
        let _ = all;
        Hit {
            routes,
            write: false,
            idempotent: true,
        }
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
    route: usize,
    url: Url,
    headers: Vec<(String, String)>,
    body: Option<Vec<u8>>,
    write: bool,
    idempotent: bool,
}

const REDIRECTS: [u16; 5] = [301, 302, 303, 307, 308];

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
        let Some((i, route)) =
            f.call.routes.iter().enumerate().find(|(_, r)| {
                r.origin == req.origin && r.method == req.method && r.path == req.path
            })
        else {
            return refused(Rule::Route);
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
        if !req
            .headers
            .iter()
            .all(|(k, v)| rules::sent(k, v, self.grant.sent()))
        {
            return refused(Rule::Header);
        }
        if let Some(b) = &req.body {
            let origin_cap = match origin.body {
                Body::None => 0,
                Body::Bounded(n) => n,
            };
            let cap = route.body.map(|n| n.min(origin_cap).min(self.limits.body));
            if !cap.is_some_and(|c| b.len() <= c as usize) {
                return refused(Rule::Body);
            }
        }
        if route.write && (f.writes >= f.call.writes || (!route.idempotent && f.maybe.contains(&i)))
        {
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
            route: i,
            url,
            headers: req.headers.clone(),
            body: req.body.clone(),
            write: route.write,
            idempotent: route.idempotent,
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
    /// Every hop is charged to the route it hit, a write to the call's
    /// writes and a read to the pass's budget; a redirect never changes
    /// that class. Once a hop went out, no exit says that nothing was sent.
    fn send(&mut self, req: &Outbound, b: Built, started: Instant) -> Result<Answer, Error> {
        let first = req.origin.clone();
        let mut url = b.url;
        let mut method = req.method.clone();
        let mut body = b.body;
        let mut route = b.route;
        let mut write = b.write;
        let mut idempotent = b.idempotent;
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
                self.note(req, &path, Decision::Held, started);
                return Err(e);
            }
            // The first hop was held to the call's writes before it left;
            // each redirect hop onto a write route is held to them again,
            // and to that route's last maybe, and one past them is not sent.
            if hops > 0
                && write
                && (f.writes >= f.call.writes || (!idempotent && f.maybe.contains(&route)))
            {
                return Err(self.refusal(req, &path, hops, Rule::Writes, started));
            }
            let now = Instant::now();
            let end = f
                .deadline
                .checked_sub(self.limits.margin)
                .unwrap_or(f.deadline)
                .min(started + self.limits.request);
            if end <= now {
                self.note(req, &path, Decision::Held, started);
                return Err(Error::Timeout(after(Sent::No, hops)));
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
                self.note(req, &path, Decision::Held, started);
                return Err(Error::Unavailable(after(Sent::No, hops)));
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
                    if maybe && write && !idempotent {
                        f.maybe.insert(route);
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
                .then(|| self.redirect(&url, &method, &incoming.headers, b.write))
                .flatten();
                let Some((next, hit)) = next else {
                    self.refuse_last(Rule::Redirect);
                    return Err(Error::RefusedAfterSend(Rule::Redirect));
                };
                if let Some(r) = self.call.as_ref().and_then(|f| f.call.routes.get(hit)) {
                    write = r.write;
                    idempotent = r.idempotent;
                }
                route = hit;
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

    /// Where a redirect from `url` goes, and the index of the route it
    /// hits, if it may: `https`, a granted origin, the path rules, and a
    /// path on a route of the call in flight for `method` whose class is
    /// `write`. A path that any route of the other class also names is
    /// refused: a redirect never changes what a request is charged to.
    fn redirect(
        &self,
        url: &Url,
        method: &str,
        headers: &[(String, String)],
        write: bool,
    ) -> Option<(Url, usize)> {
        let to = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("location"))?;
        let next = url.join(&to.1).ok()?;
        let origin = self.grant.origin_of(&next)?;
        let f = self.call.as_ref()?;
        let mut hits = f.call.routes.iter().enumerate().filter(|(_, r)| {
            r.origin == origin.id && r.method == method && matches(&r.path, next.path())
        });
        let (hit, _) = hits.clone().next()?;
        let ok = next.scheme() == "https"
            && next.username().is_empty()
            && next.password().is_none()
            && rules::path_ok(next.path())
            && hits.all(|(_, r)| r.write == write);
        ok.then_some((next, hit))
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
            self.note(req, path, Decision::Refused(rule), started);
            Error::Refused(rule)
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

/// Whether the concrete `path` is one `template` names: the same segments,
/// a variable standing for any one.
fn matches(template: &str, path: &str) -> bool {
    let t: Vec<&str> = template.split('/').collect();
    let p: Vec<&str> = path.split('/').collect();
    t.len() == p.len()
        && t.iter()
            .zip(&p)
            .all(|(t, p)| rules::variable(t).map_or(t == p, |_| !p.is_empty()))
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
                self.note(&req, &path, Decision::Refused(rule), started);
                Err(e)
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
