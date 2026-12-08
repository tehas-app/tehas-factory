//! What the host lets an adapter reach (spec 10.1, 10.3 and 10.9): the
//! granted origins, the routes of one port call, and the caps. The caller
//! builds them from the manifest, the signed vetted entry and the route
//! table; each is checked when made, so the gate holds only kept rules.

use std::time::Duration;

use url::Url;

use super::rules;

/// What an origin takes as a request's body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    None,
    /// At most this many bytes.
    Bounded(u32),
}

/// One granted origin: in the manifest and in the signed entry, with the
/// same `credential` flag.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Origin {
    pub id: String,
    url: Url,
    /// Whether the host attaches the credential to its requests.
    pub credential: bool,
    pub methods: Vec<String>,
    pub body: Body,
}

impl Origin {
    /// An origin of `url`, which must be exact: `https`, a lowercase
    /// domain, no port, user, path, query or fragment.
    pub fn new(
        id: &str,
        url: &str,
        credential: bool,
        methods: &[&str],
        body: Body,
    ) -> Result<Origin, String> {
        let parsed = Url::parse(url).map_err(|_| format!("{id}: not a URL"))?;
        let exact = parsed.scheme() == "https"
            && matches!(parsed.host(), Some(url::Host::Domain(_)))
            && parsed.port().is_none()
            && parsed.username().is_empty()
            && parsed.password().is_none()
            && parsed.path() == "/"
            && parsed.query().is_none()
            && parsed.fragment().is_none()
            && url.trim_end_matches('/') == parsed.as_str().trim_end_matches('/')
            && parsed.host_str().is_some_and(|h| {
                !h.ends_with('.')
                    && h.bytes().all(|b| {
                        b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.'
                    })
            });
        if !exact {
            return Err(format!("{id}: not an exact https origin"));
        }
        let methods: Vec<String> = methods.iter().map(|m| m.to_string()).collect();
        if methods.is_empty() || !methods.iter().all(|m| method_ok(m)) {
            return Err(format!("{id}: methods are capitals, at least one"));
        }
        Ok(Origin {
            id: id.to_string(),
            url: parsed,
            credential,
            methods,
            body,
        })
    }

    /// The origin's URL, with the path `/`.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Whether `url` is on this origin: the same scheme, host and port.
    pub fn holds(&self, url: &Url) -> bool {
        url.scheme() == self.url.scheme()
            && url.host_str() == self.url.host_str()
            && url.port_or_known_default() == self.url.port_or_known_default()
    }
}

fn method_ok(m: &str) -> bool {
    !m.is_empty() && m.bytes().all(|b| b.is_ascii_uppercase())
}

/// What one adapter may reach: its granted origins, and the headers its
/// vetted entry adds to the lists of 10.3.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    origins: Vec<Origin>,
    sent: Vec<String>,
    read: Vec<String>,
}

impl Grant {
    /// A grant of `origins`, each id once, with the extra request headers
    /// `sent` and answer headers `read`. An extra on a refused list is a
    /// grant that is never made.
    pub fn new(origins: Vec<Origin>, sent: &[&str], read: &[&str]) -> Result<Grant, String> {
        for (i, o) in origins.iter().enumerate() {
            if origins[..i].iter().any(|p| p.id == o.id || p.url == o.url) {
                return Err(format!("{}: granted twice", o.id));
            }
        }
        if let Some(h) = sent.iter().find(|h| !rules::extra_sent_ok(h)) {
            return Err(format!("{h}: a request header no grant names"));
        }
        if let Some(h) = read.iter().find(|h| !rules::extra_read_ok(h)) {
            return Err(format!("{h}: an answer header no grant names"));
        }
        Ok(Grant {
            origins,
            sent: sent.iter().map(|h| h.to_string()).collect(),
            read: read.iter().map(|h| h.to_string()).collect(),
        })
    }

    pub fn origin(&self, id: &str) -> Option<&Origin> {
        self.origins.iter().find(|o| o.id == id)
    }

    /// The granted origin `url` is on.
    pub fn origin_of(&self, url: &Url) -> Option<&Origin> {
        self.origins.iter().find(|o| o.holds(url))
    }

    pub(crate) fn sent(&self) -> &[String] {
        &self.sent
    }

    pub(crate) fn read(&self) -> &[String] {
        &self.read
    }
}

/// A typed value of the route table (10.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    /// A decimal of at most 10 digits.
    Number,
    /// A decimal of at most 20 digits.
    BigId,
    /// 40 lowercase hex.
    Sha,
    /// A branch name under git's rules. Never a path segment.
    Ref,
    /// A tag name under git's rules, with no `/`.
    Tag,
    /// At most 50 bytes of letters, digits, `:`, `-` and `_`.
    Label,
    /// A supplier account name.
    Login,
    /// An RFC 3339 time in UTC with a `Z`, to the second.
    Datetime,
    /// At most this many bytes of UTF-8 with no control character. Never a
    /// path segment.
    Text(u32),
}

/// Where a template variable's value comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Var {
    /// The host's instance, such as its repository: the adapter may not
    /// name it.
    Instance(String),
    /// The port call's typed intent: what the adapter gives must equal it.
    Intent(String),
    /// The adapter, a value of this type.
    Adapter(Type),
}

/// One route of a port call: a method and a path template on an origin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    pub origin: String,
    pub method: String,
    /// Such as `/items/{item}/marks`.
    pub path: String,
    /// The source of each variable of `path`.
    pub vars: Vec<(String, Var)>,
    /// The query keys allowed, each with its type.
    pub query: Vec<(String, Type)>,
    /// The most bytes of its body; None takes no body.
    pub body: Option<u32>,
    /// Whether it changes what the supplier holds.
    pub write: bool,
    /// Whether sending it twice does what sending it once does.
    pub idempotent: bool,
}

/// Whose credential a port call's requests carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Credential {
    /// The factory's, minted by core for the call.
    Factory,
    /// The person's the call serves, handed in with it.
    Person,
    /// None.
    None,
}

/// One port call, as the route table maps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    /// The port method, such as `code-host-writes.mark_change`.
    pub method: String,
    pub credential: Credential,
    pub routes: Vec<Route>,
    /// The most writes it may make, a conditional one too.
    pub writes: u32,
}

impl Call {
    /// Whether every route keeps its rules against `grant`: a granted
    /// origin, one of its methods, a template of whole-segment variables
    /// each with a source, a segment type, no body on a read method, no
    /// write in a call of no writes, and no two routes of one origin and
    /// method of another class (write or idempotent) that can name one
    /// path, a trailing slash read as absent and a literal in any case, so
    /// a request is charged the same whichever route names it.
    pub fn check(&self, grant: &Grant) -> Result<(), String> {
        for (i, r) in self.routes.iter().enumerate() {
            let at = format!("{} {} {}", self.method, r.method, r.path);
            let Some(o) = grant.origin(&r.origin) else {
                return Err(format!("{at}: the origin is not granted"));
            };
            if !o.methods.contains(&r.method) {
                return Err(format!("{at}: not a method of the origin"));
            }
            if !rules::template_ok(&r.path) {
                return Err(format!("{at}: not a path template"));
            }
            let names: Vec<&str> = r.path.split('/').filter_map(rules::variable).collect();
            for n in &names {
                match r.vars.iter().find(|(k, _)| k == n).map(|(_, v)| v) {
                    None => return Err(format!("{at}: {n} has no source")),
                    Some(Var::Adapter(ty)) if !rules::segment_type(*ty) => {
                        return Err(format!("{at}: {n} is not a segment's type"))
                    }
                    Some(_) => {}
                }
            }
            if r.vars.iter().any(|(k, _)| !names.contains(&k.as_str())) {
                return Err(format!("{at}: a source of no variable"));
            }
            if r.body.is_some() && matches!(r.method.as_str(), "GET" | "HEAD") {
                return Err(format!("{at}: a read method takes no body"));
            }
            if r.body.is_some() && o.body == Body::None {
                return Err(format!("{at}: the origin takes no body"));
            }
            if r.write && self.writes == 0 {
                return Err(format!("{at}: a write in a call of no writes"));
            }
            let other = self.routes[..i].iter().find(|p| {
                p.origin == r.origin
                    && p.method == r.method
                    && (p.write, p.idempotent) != (r.write, r.idempotent)
                    && rules::overlap(&p.path, &r.path)
            });
            if let Some(p) = other {
                return Err(format!(
                    "{at}: names a path of {}, of another class",
                    p.path
                ));
            }
        }
        Ok(())
    }
}

/// The caps of 10.9, which tehas core and the plugins lead tune.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// One request, redirects in.
    pub request: Duration,
    /// Kept from the port call's deadline at each hop.
    pub margin: Duration,
    /// One answer's body.
    pub answer: u32,
    /// One request's body.
    pub body: u32,
    /// Requests of one port call: the paging limit.
    pub call: u32,
    /// Requests of one pass: the request budget.
    pub pass: u32,
    /// Redirects one request may follow.
    pub redirects: u32,
    /// Requests of one pass answered without being sent, refused or held
    /// before their first byte. Past it each is answered `cut`, and only
    /// the first of those is recorded.
    pub unsent: u32,
    /// A token with less than this left is renewed before it is sent.
    pub renew: Duration,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            request: Duration::from_secs(20),
            margin: Duration::from_secs(1),
            answer: 16 << 20,
            body: 8 << 20,
            call: 100,
            pass: 1000,
            redirects: 2,
            unsent: 100,
            renew: Duration::from_secs(600),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_origin_is_exact() {
        assert!(Origin::new("api", "https://api.example.com", true, &["GET"], Body::None).is_ok());
        for url in [
            "http://api.example.com",
            "https://api.example.com:8443",
            "https://u:p@api.example.com",
            "https://api.example.com/v3",
            "https://api.example.com?a",
            "https://192.0.2.1",
            "https://[2001:db8::1]",
            "https://api.example.com.",
            "https://API.example.com",
            "https://*.example.com",
            "api.example.com",
        ] {
            assert!(
                Origin::new("api", url, true, &["GET"], Body::None).is_err(),
                "{url}"
            );
        }
        assert!(Origin::new("api", "https://a.example", true, &[], Body::None).is_err());
        assert!(Origin::new("api", "https://a.example", true, &["get"], Body::None).is_err());
    }

    #[test]
    fn a_grant_names_no_refused_header_and_each_origin_once() {
        let o = || Origin::new("api", "https://a.example", false, &["GET"], Body::None).unwrap();
        assert!(Grant::new(vec![o()], &["X-Api-Version"], &["X-Request-Id"]).is_ok());
        assert!(Grant::new(vec![o(), o()], &[], &[]).is_err());
        assert!(Grant::new(vec![o()], &["Authorization"], &[]).is_err());
        assert!(Grant::new(vec![o()], &["X-Forwarded-Host"], &[]).is_err());
        assert!(Grant::new(vec![o()], &[], &["Set-Cookie"]).is_err());
    }

    #[test]
    fn a_call_keeps_the_route_rules() {
        let grant = Grant::new(
            vec![Origin::new(
                "api",
                "https://a.example",
                true,
                &["GET", "POST"],
                Body::Bounded(1024),
            )
            .unwrap()],
            &[],
            &[],
        )
        .unwrap();
        let route = Route {
            origin: "api".to_string(),
            method: "POST".to_string(),
            path: "/items/{item}/marks".to_string(),
            vars: vec![("item".to_string(), Var::Adapter(Type::Number))],
            query: vec![],
            body: Some(512),
            write: true,
            idempotent: true,
        };
        let call = |r: Route, writes| Call {
            method: "m".to_string(),
            credential: Credential::Factory,
            routes: vec![r],
            writes,
        };
        assert!(call(route.clone(), 1).check(&grant).is_ok());
        assert!(call(route.clone(), 0).check(&grant).is_err());
        let bad = [
            Route {
                origin: "other".to_string(),
                ..route.clone()
            },
            Route {
                method: "PUT".to_string(),
                ..route.clone()
            },
            Route {
                path: "/items/{nope}/marks".to_string(),
                ..route.clone()
            },
            Route {
                path: "/items//marks".to_string(),
                ..route.clone()
            },
            Route {
                vars: vec![("item".to_string(), Var::Adapter(Type::Text(10)))],
                ..route.clone()
            },
            Route {
                vars: vec![("item".to_string(), Var::Adapter(Type::Ref))],
                ..route.clone()
            },
            Route {
                vars: vec![
                    ("item".to_string(), Var::Adapter(Type::Number)),
                    ("extra".to_string(), Var::Adapter(Type::Number)),
                ],
                ..route.clone()
            },
            Route {
                method: "GET".to_string(),
                ..route.clone()
            },
        ];
        for r in bad {
            assert!(call(r.clone(), 1).check(&grant).is_err(), "{r:?}");
        }
    }
}
