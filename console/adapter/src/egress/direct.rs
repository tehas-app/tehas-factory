//! The way out when the host's settings name no upstream (spec 10.4):
//! the direct wire. It dials the peer's address itself, holds the
//! handshake to the trust roots compiled into this binary, and refuses
//! every address of the refused ranges (`egress::addr`) before any
//! socket opens. Only the hosts of the vetted release entry may be
//! dialled, so the request's URL cannot aim the wire anywhere else.
//!
//! Every part of a request is checked before the socket opens, so no
//! refusal ever leaves a byte behind: it answers `Sent::No` alone, up
//! to the first byte of the request on the connection, after which a
//! fault may say `Sent::Maybe` as the shared client's does. There is no
//! upstream to blame for a fault, so every fault of the exchange reads
//! as the service being unavailable.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

use http_body_util::Full;
use hyper::body::Bytes;
use hyper::header::HeaderValue;
use hyper::{Method, Request, Uri, Version};
use rustls::client::Resumption;
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, RootCertStore};
use tehas_adapter_api::http::grant::Credential;
use tehas_adapter_api::http::wire::{dns_name, Fault, Incoming, Outgoing, Wire};
use tehas_core::plugin::vetted::{self, AcceptedRecord, Entry, Now, Origin, TakeCase, TakeRefusal};
use tehas_ports::reach::row_holds_path;
use tehas_ports::{Class, Sent};

use super::addr;
use super::config;
use super::config::send::{self, Dial};

/// The most origins of one entry: past this the entry is read wrong,
/// and the adapter is held rather than given a wire of a large table.
const ORIGINS_MAX: usize = 8;

/// The port the direct wire dials, and the only port a request's URL
/// may name.
const HTTPS_PORT: u16 = 443;

/// The direct wire: the hosts of one vetted entry, each knowing whether
/// it takes a credential, and the client that holds every handshake to
/// the compiled-in roots.
#[derive(Clone)]
pub struct Direct(Arc<Inner>);

struct Inner {
    /// The entry's hosts: host to whether it takes a credential. The
    /// origins of the vetted entry, nothing else.
    hosts: BTreeMap<String, bool>,
    /// The paths a factory token may ride out on, by host: the exact
    /// rows of class factory on origins of no credential, `GET`, with
    /// no key and no body, taken from the same vetted entry as the
    /// hosts. The entry of the release alone fills them; every other
    /// wire of this type keeps them empty, so a token never rides a
    /// host of its own making (tehas-app/tehas-factory#5515).
    rows: BTreeMap<String, Vec<String>>,
    /// The client that holds. `None` only of the wire that dials
    /// nothing, which holds no host a request could name.
    tls: Option<Arc<ClientConfig>>,
    /// The port of the shared client's local TLS server, held by the
    /// law's wire alone: a law that runs a whole streamed exchange
    /// through [`Wire::send_into`] dials the server of the laws of the
    /// shared client, which stands on a port of its own. Every other
    /// wire of this type dials the one port, as `packed` locks.
    #[cfg(test)]
    law_port: Option<u16>,
}

impl Direct {
    /// The direct wire of one entry's origins: Err, and the adapter is
    /// held, of no origin, of more than [`ORIGINS_MAX`] of them, of one
    /// host named twice, or of a host that is no name a handshake can
    /// show.
    pub fn new(origins: &[Origin]) -> Result<Direct, String> {
        Direct::with_rows(origins, BTreeMap::new())
    }

    /// The wire of one entry's origins and its factory rows. The rows
    /// come from the vetted entry alone, so every caller but
    /// [`Direct::from_release`] passes none.
    fn with_rows(
        origins: &[Origin],
        rows: BTreeMap<String, Vec<String>>,
    ) -> Result<Direct, String> {
        if origins.is_empty() {
            return Err("the direct wire was given no origin to dial".to_string());
        }
        if origins.len() > ORIGINS_MAX {
            return Err(format!(
                "the entry names {} origins, more than the {ORIGINS_MAX} the direct wire dials",
                origins.len()
            ));
        }
        let mut hosts = BTreeMap::new();
        for origin in origins {
            if !dns_name(&origin.host) {
                return Err(format!(
                    "the entry's origin {} names a host no handshake can show",
                    origin.id
                ));
            }
            if hosts
                .insert(origin.host.clone(), origin.credential)
                .is_some()
            {
                return Err(format!("the entry names its host {} twice", origin.host));
            }
        }
        Ok(Direct(Arc::new(Inner {
            hosts,
            rows,
            tls: Some(Arc::new(tls()?)),
            #[cfg(test)]
            law_port: None,
        })))
    }

    /// The wire of one law: the hosts as given, the client as the law
    /// builds it, and the port of the shared client's local TLS server,
    /// so a law of the streamed road runs a whole exchange through
    /// [`Wire::send_into`] on this very wire. Every lock of `packed`
    /// stands untouched; only the dial port and the trust of the
    /// handshake come from the law, the server holding its certificate
    /// by pinned keys no shipped root store carries
    /// (tehas-app/tehas-factory#5526).
    #[cfg(test)]
    pub(crate) fn for_laws(hosts: &[(&str, bool)], tls: ClientConfig, port: u16) -> Direct {
        let mut map = BTreeMap::new();
        for (host, takes) in hosts {
            map.insert(host.to_string(), *takes);
        }
        Direct(Arc::new(Inner {
            hosts: map,
            rows: BTreeMap::new(),
            tls: Some(Arc::new(tls)),
            law_port: Some(port),
        }))
    }

    /// The direct wire of the release's own default entry, taken through
    /// the vetted list's acceptance path as the route table takes it
    /// (`host::table`): Err, and the adapter is held, when the entry
    /// cannot be taken or names no host the wire could dial. The taken
    /// entry must be the entry at the release's pin commit and carry the
    /// adapter's policy world: the take takes the newest entry of the
    /// name, so a second legitimate entry of the plugin elsewhere is
    /// refused here rather than steered onto the wire.
    pub fn from_release(plugin: &str, pin_commit: &str, defaults: &[u8]) -> Result<Direct, String> {
        let read = vetted::parse_defaults(defaults)
            .map_err(|why| format!("the release's default entries do not read: {why}"))?;
        let port = vetted::ReleaseDefaultVerifier::new(&read, plugin);
        let taken = vetted::take_release_default(
            &port,
            &TakeCase {
                defaults: &read,
                plugin,
                bundle: &[],
                allowed: &[],
                accepted: &AcceptedRecord::initial(),
                now: Now(0),
            },
        )
        .map_err(|why| match why {
            TakeRefusal::NoEntry =>
                "the release's default entries name no entry of the adapter's plugin".to_string(),
            TakeRefusal::AllRevoked =>
                "the release's default entry of the adapter's plugin is revoked: no entry is left to run"
                    .to_string(),
            TakeRefusal::Discard(d) =>
                format!("the release's default entry is refused from the vetted list: {d}"),
        })?;
        if taken.entry.commit != pin_commit {
            return Err(format!(
                "the release's default entry of the adapter's plugin is not the entry at the pin's commit: the taken entry stands at {}, the pin at {pin_commit}",
                taken.entry.commit
            ));
        }
        if !vetted::policy_is_adapter(&taken.entry.policy) {
            return Err(
                "the release's default entry of the adapter's plugin does not carry the adapter's policy world: the wire holds"
                    .to_string(),
            );
        }
        let origins = taken.entry.origins.as_deref().unwrap_or(&[]);
        Direct::with_rows(origins, factory_rows(&taken.entry))
    }

    /// The wire of a pass that was given none: it dials nothing, for it
    /// holds no host a request could name. Where no table is loaded the
    /// gate grants no origin and asks this wire nothing anyway.
    pub(crate) fn empty() -> Direct {
        Direct(Arc::new(Inner {
            hosts: BTreeMap::new(),
            rows: BTreeMap::new(),
            tls: None,
            #[cfg(test)]
            law_port: None,
        }))
    }

    /// Whether the entry's rows ask for this request's token: the
    /// factory's hop alone, by the reach's one template fit. The row
    /// paths stand whole as the entry gave them: no second matcher
    /// reads a path here, and the literal comparison of the instance
    /// words the braces name is the gate's work and stays there.
    fn row_asks(&self, out: &Outgoing<'_>, host: &str) -> bool {
        out.class == Credential::Factory
            && out.method == "GET"
            && out.url.query().is_none()
            && self
                .0
                .rows
                .get(host)
                .is_some_and(|rows| rows.iter().any(|row| row_holds_path(row, out.url.path())))
    }
}

impl Wire for Direct {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let (dial, request, addresses) = packed(self, out, false)?;
        // One connection, one exchange, the connection dropped with it;
        // redirects come back for the gate to follow or refuse.
        send::answered(&dial, request, out.deadline, out.answer, addresses).map_err(gone_of)
    }

    /// A sink's request: the very locks of `send`, then the shared
    /// streamed read both wires run. The package a release update
    /// downloads is far past the answer cap the whole read holds itself
    /// to, so the direct road streams: the body of a 200 goes into the
    /// caller's writer as its frames come, bounded by the `limit` the
    /// caller names, which is the size the row expects, beside the
    /// silence bound and the call's deadline on the read. The request of
    /// a sink asks identity encoding, as the upstream's sink request
    /// does; a peer that gzips anyway is read whole and inflated under
    /// the answer cap, never under the caller's limit.
    fn send_into(
        &mut self,
        out: &Outgoing<'_>,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<Incoming, Fault> {
        let (dial, request, addresses) = packed(self, out, true)?;
        // The streamed road is judged in the road's own faults: no
        // translation through the plain road's wire errors stands here.
        send::streamed_to(
            &dial,
            request,
            out.deadline,
            out.answer,
            limit,
            addresses,
            into,
        )
    }

    fn upstream(&self) -> bool {
        false
    }
}

/// Nothing of a direct request can be blamed on an upstream that never
/// spoke: every fault of the exchange reads as the service unavailable.
fn gone_of(why: Fault) -> Fault {
    match why {
        Fault::Upstream(sent, _) => Fault::Unavailable(sent),
        why => why,
    }
}

/// What the locks hand the exchange once they hold: the dial, the formed
/// request and the addresses to try, named once so the law of the type
/// stays readable.
type Packed = (Dial, Request<Full<Bytes>>, Vec<IpAddr>);

/// Every lock of one request, run before a socket opens, and what the
/// exchange needs once they hold: the dial, the formed request and the
/// addresses to try. `send` and `send_into` lock alike through here, so
/// no sink's request slips past a lock the plain one meets. `sink`
/// forms the request as a streamed download wants it: the bytes it is
/// given asked for plain, so the stream that reaches the writer is the
/// file's own.
fn packed(direct: &Direct, out: &Outgoing<'_>, sink: bool) -> Result<Packed, Fault> {
    // The URL: https, the one port, no user, no fragment, and a
    // host of the entry. The gate has matched it to a granted
    // origin; this is the entry's own second lock.
    let gone = || Fault::Unavailable(Sent::No);
    let url = out.url;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || !matches!(url.port(), None | Some(HTTPS_PORT))
    {
        return Err(gone());
    }
    let host = url.host_str().ok_or_else(gone)?;
    let Some(&takes) = direct.0.hosts.get(host) else {
        return Err(gone());
    };
    // A credential goes to a host of the entry that takes one, and
    // to no other. The one road onto a host that takes none is the
    // factory's hop on a row of the entry itself: the gate has
    // decided the call and the row beside it, the wire asks the
    // same shape as its own second lock, the literal comparison of
    // the instance words the braces name being the gate's work and
    // staying there, and everything else is gone, with nothing sent
    // (tehas-app/tehas-factory#5515).
    if out.credential.is_some() && !takes && !direct.row_asks(out, host) {
        return Err(gone());
    }
    // The addresses are the ones the call brought for this very
    // name, none of the refused. The host never looks up a name. A
    // law that names the shared client's local TLS server by its law
    // port is the one exception to the refused ranges, for that
    // server stands on loopback, which no peer address of a call of
    // the real world is; every other lock, the URL, the entry host,
    // the credential and the Host header, stands tried either way.
    #[cfg(test)]
    let addresses = if direct.0.law_port.is_some() {
        send::dialed(out.resolved, host)
    } else {
        dial_list(out.resolved, host)
    };
    #[cfg(not(test))]
    let addresses = dial_list(out.resolved, host);
    if addresses.is_empty() {
        return Err(gone());
    }
    let name = ServerName::try_from(host.to_owned()).map_err(|_| gone())?;
    let tls = direct.0.tls.as_ref().ok_or_else(gone)?;
    let request = head(out, host, sink)?;
    // The one port, save where a law of the streamed road dials the
    // shared client's local TLS server in its stead.
    #[cfg(test)]
    let port = direct.0.law_port.unwrap_or(HTTPS_PORT);
    #[cfg(not(test))]
    let port = HTTPS_PORT;
    let dial = Dial {
        name,
        port,
        tls: tls.clone(),
    };
    Ok((dial, request, addresses))
}

/// The rows a factory token may ride out on, from the same vetted
/// entry and nothing else of the reach: what this table keeps is only
/// what the ride may not cross. A row of a credentialed origin is none
/// of this table's business: that origin takes the token by its flag
/// alone.
fn factory_rows(entry: &Entry) -> BTreeMap<String, Vec<String>> {
    let mut rows = BTreeMap::new();
    let Some(reach) = &entry.reach else {
        return rows;
    };
    let origins = entry.origins.as_deref().unwrap_or(&[]);
    for row in &reach.exact {
        if row.credential != Class::Factory
            || row.method != "GET"
            || !row.keys.is_empty()
            || row.body.is_some()
        {
            continue;
        }
        let Some(origin) = origins.iter().find(|o| o.id == row.origin) else {
            continue;
        };
        if origin.credential {
            continue;
        }
        rows.entry(origin.host.clone())
            .or_default()
            .push(row.path.clone());
    }
    rows
}

/// The dial list of one call: the addresses the call brought for this
/// very name, in canonical form, with none of the refused ranges left
/// in. What is empty here is never dialled, and a name is never looked
/// up to fill it.
fn dial_list(resolved: &[(String, Vec<IpAddr>)], host: &str) -> Vec<IpAddr> {
    send::dialed(resolved, host)
        .into_iter()
        .filter(|a| !addr::refused(*a))
        .collect()
}

/// The client that holds: TLS 1.3 or 1.2 in the suites the upstream
/// client names, over aws-lc's provider, the roots compiled into this
/// binary and never the system's, ALPN http/1.1, no resumption, no
/// early data, no client certificate.
fn tls() -> Result<ClientConfig, String> {
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut tls = ClientConfig::builder_with_provider(Arc::new(config::provider()))
        .with_protocol_versions(&[&rustls::version::TLS13, &rustls::version::TLS12])
        .map_err(|_| "the direct client's TLS versions do not build".to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![config::ALPN.to_vec()];
    tls.resumption = Resumption::disabled();
    tls.enable_early_data = false;
    Ok(tls)
}

/// The request as the peer takes it: the path and query as they came,
/// the gate's headers that the shared client's refusal list lets
/// through, the host, the encodings taken, the adapter's own agent where
/// none was named, and the credential of a host that takes one, marked
/// sensitive. Nothing of the upstream's framing goes out: no
/// `Tehas-*` header, no class and no wrapped target.
fn head(out: &Outgoing<'_>, host: &str, sink: bool) -> Result<Request<Full<Bytes>>, Fault> {
    let gone = || Fault::Unavailable(Sent::No);
    let method = match out.method {
        "GET" => Method::GET,
        "HEAD" => Method::HEAD,
        "POST" => Method::POST,
        "PUT" => Method::PUT,
        "PATCH" => Method::PATCH,
        "DELETE" => Method::DELETE,
        _ => return Err(gone()),
    };
    let url = out.url;
    let path = url.path();
    if !path.starts_with('/') || !path.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(gone());
    }
    let mut target = path.to_string();
    if let Some(query) = url.query() {
        target.push('?');
        target.push_str(query);
    }
    let uri: Uri = target.parse().map_err(|_| gone())?;
    let body = out.body.unwrap_or_default();
    if body.len() > config::REQUEST_MAX {
        return Err(gone());
    }
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .version(Version::HTTP_11)
        .body(Full::new(Bytes::copy_from_slice(body)))
        .map_err(|_| gone())?;
    let headers = request.headers_mut();
    let value = |text: &str| HeaderValue::from_str(text).map_err(|_| gone());
    let mut agent = false;
    for (name, text) in out.headers {
        let name = send::adapter_header(name).ok_or_else(gone)?;
        if text.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0 | 0x7f)) {
            return Err(gone());
        }
        agent |= name == hyper::header::USER_AGENT;
        headers.append(name, value(text)?);
    }
    headers.append(hyper::header::HOST, value(host)?);
    // A sink asks for the bytes it is given plain, as the upstream's
    // sink request does: the stream that reaches the writer is then the
    // file's own. A plain request takes gzip, as ever.
    headers.append(
        hyper::header::ACCEPT_ENCODING,
        HeaderValue::from_static(if sink { "identity" } else { "gzip" }),
    );
    if !agent {
        headers.append(
            hyper::header::USER_AGENT,
            HeaderValue::from_static("tehas-adapter"),
        );
    }
    headers.append(hyper::header::CONNECTION, HeaderValue::from_static("close"));
    if let Some(token) = out.credential {
        let token = token.secret.expose();
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(gone());
        }
        let mut bearer = value(&format!("Bearer {token}"))?;
        bearer.set_sensitive(true);
        headers.append(hyper::header::AUTHORIZATION, bearer);
    }
    Ok(request)
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};
    use std::time::Instant;

    use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Host, Outbound, Sent as Told};
    use tehas_adapter_api::http::grant::{
        Body, Call, Credential, Grant, Limits, Origin as Granted, Route, Type, Var,
    };
    use tehas_adapter_api::http::wire::{Cause, Decision, Keys, Stamp};
    use tehas_adapter_api::http::Gate;
    use tehas_ports::{At, Secret, Token};
    use url::Url;

    use super::*;

    /// An origin of the entry, as the vetted list gives one.
    fn origin(id: &str, host: &str, credential: bool) -> Origin {
        Origin {
            id: id.to_string(),
            host: host.to_string(),
            credential,
        }
    }

    /// The call a law hands the wire: the parts the gate fills beside
    /// the route it matched, on the given method, credential, class and
    /// hour. `call` and `call_as` hand it to `send`; the laws that read
    /// the request the dialing takes and the wire's own row lock hold
    /// the very same shape in their hands.
    fn outgoing<'a>(
        method: &'a str,
        url: &'a Url,
        credential: Option<&'a Token>,
        class: Credential,
        deadline: Instant,
        resolved: &'a [(String, Vec<IpAddr>)],
    ) -> Outgoing<'a> {
        Outgoing {
            origin: "o",
            method,
            url,
            headers: &[],
            credential,
            body: None,
            deadline,
            answer: 1024,
            class,
            call: "adapter.test",
            until: std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(4 << 30),
            request: None,
            bound: None,
            narrower: None,
            resolved,
        }
    }

    /// A call to `host` over the given credential, carrying the given
    /// addresses as its own resolved ones.
    fn call(
        wire: &Direct,
        url: &str,
        credential: Option<&Token>,
        resolved: &[(&str, &[IpAddr])],
    ) -> Result<Incoming, Fault> {
        call_as(
            wire,
            "GET",
            url,
            credential,
            if credential.is_some() {
                Credential::Person
            } else {
                Credential::None
            },
            Instant::now() + std::time::Duration::from_secs(9),
            resolved,
        )
    }

    fn at(text: &str) -> IpAddr {
        text.parse().expect("an address")
    }

    /// The refused addresses are made from their numbers, so no file
    /// holds one written out (the generic lint's rule, as `egress::addr`
    /// keeps it).
    fn v4(a: u8, b: u8, c: u8, d: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(a, b, c, d))
    }

    fn v6(segments: [u16; 8]) -> IpAddr {
        IpAddr::V6(Ipv6Addr::from(segments))
    }

    fn token() -> Token {
        Token::new(Secret::new("a-token"), At::new(i64::MAX / 2))
    }

    /// A token of no text: the wire refuses it on the request line
    /// alone, past the lock and before any byte leaves.
    fn empty_token() -> Token {
        Token::new(Secret::new(""), At::new(i64::MAX / 2))
    }

    /// A call as `call` makes it, on the given method, class and
    /// hour: for the laws that ask a hop the wire must not take. The
    /// hour is spent: a hop the locks refuse answers at once with
    /// nothing sent, while a hop the locks had let through would reach
    /// the dialing and its answer would read Timeout, so the refused
    /// laws can tell the lock's refusal from a lost one.
    fn call_as(
        wire: &Direct,
        method: &str,
        url: &str,
        credential: Option<&Token>,
        class: Credential,
        deadline: Instant,
        resolved: &[(&str, &[IpAddr])],
    ) -> Result<Incoming, Fault> {
        let url = Url::parse(url).expect("a url");
        let resolved: Vec<(String, Vec<IpAddr>)> = resolved
            .iter()
            .map(|(name, at)| (name.to_string(), at.to_vec()))
            .collect();
        let out = outgoing(method, &url, credential, class, deadline, &resolved);
        let mut wire = wire.clone();
        wire.send(&out)
    }

    /// The hour the refused laws judge by: already spent, so a lost
    /// lock would answer Timeout and this answer is the lock's alone.
    fn spent() -> Instant {
        Instant::now()
    }

    /// The addresses the laws bring for a name they let reach the
    /// dial: the example host's own, none of the refused.
    fn dialed_at() -> &'static [IpAddr] {
        const AT: [IpAddr; 1] = [IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))];
        &AT
    }

    /// `call_as` on the sink's road: the very request handed to
    /// `send_into`, under a row's size, into a writer the law reads
    /// back. A refusal before the socket answers alike on both roads;
    /// the laws below hold the two to the same answers shape for shape.
    fn call_into(
        wire: &Direct,
        method: &str,
        url: &str,
        credential: Option<&Token>,
        class: Credential,
        deadline: Instant,
        resolved: &[(&str, &[IpAddr])],
    ) -> Result<Incoming, Fault> {
        let url = Url::parse(url).expect("a url");
        let resolved: Vec<(String, Vec<IpAddr>)> = resolved
            .iter()
            .map(|(name, at)| (name.to_string(), at.to_vec()))
            .collect();
        let out = outgoing(method, &url, credential, class, deadline, &resolved);
        let mut wire = wire.clone();
        let mut into: Vec<u8> = Vec::new();
        wire.send_into(&out, 1 << 20, &mut into)
    }

    /// The sink's road meets the plain road's locks alike: every shape
    /// that sends nothing and answers `Sent::No` on the plain road
    /// answers so on the sink's, with the writer left empty, so no
    /// streamed request slips a token past the row lock (5515, 5526).
    #[test]
    fn the_sink_road_meets_the_plain_road_locks_alike() {
        let wire = rows_wire();
        let gone = Some(Fault::Unavailable(Sent::No));
        let shapes: [(&str, &str); 4] = [
            ("GET", "https://web.example/user-attachments/assets/7?x=1"),
            ("POST", "https://web.example/user-attachments/assets/7"),
            ("GET", "https://mirror.example/user-attachments/assets/7"),
            ("GET", "https://web.example/user-attachments/assets/7/extra"),
        ];
        for (method, url) in shapes {
            let host = url
                .split('/')
                .nth(2)
                .expect("the law's urls name their host")
                .to_string();
            let sink = call_into(
                &wire,
                method,
                url,
                Some(&token()),
                Credential::Factory,
                spent(),
                &[(host.as_str(), dialed_at())],
            )
            .err();
            let plain = call_as(
                &wire,
                method,
                url,
                Some(&token()),
                Credential::Factory,
                spent(),
                &[(host.as_str(), dialed_at())],
            )
            .err();
            assert_eq!(sink, gone, "{method} {url}: the sink road must refuse");
            assert_eq!(sink, plain, "{method} {url}: the two roads refuse alike");
        }
    }

    /// The release's pin commit, another commit, and a digest of the
    /// shape the entry keeps: written from their digits so no name of a
    /// real object stands in this file.
    const PIN: &str = "00000000000000000000000000000000000000aa";
    const OTHER: &str = "00000000000000000000000000000000000000bb";
    const HASH: &str = "00000000000000000000000000000000000000000000000000000000000000ab";

    /// The reach of the token-row laws, as the manifest of the plugin
    /// names it: the one root of the credentialed origin and the four
    /// factory rows of the origin of no credential, whole as the
    /// manifest spells them, with the instance words of the two paths
    /// it fills from the repository.
    const ROWS: &str = "\"reach\":{\"roots\":[{\"origin\":\"api\",\"path\":\"/repos/{owner}/{repo}\",\"barred\":[\"repos\",\"networks\"]}],\"exact\":[\
{\"origin\":\"web\",\"method\":\"GET\",\"path\":\"/user-attachments/assets/{id}\",\"vars\":{\"id\":{\"ty\":\"tag\",\"source\":\"adapter\"}},\"keys\":{},\"credential\":\"factory\",\"methods\":[\"blueprints.fetch\"]},\
{\"origin\":\"web\",\"method\":\"GET\",\"path\":\"/user-attachments/files/{no}/{file}\",\"vars\":{\"file\":{\"ty\":\"tag\",\"source\":\"adapter\"},\"no\":{\"ty\":\"bigid\",\"source\":\"adapter\"}},\"keys\":{},\"credential\":\"factory\",\"methods\":[\"blueprints.fetch\"]},\
{\"origin\":\"web\",\"method\":\"GET\",\"path\":\"/{owner}/{name}/assets/{no}/{id}\",\"vars\":{\"id\":{\"ty\":\"tag\",\"source\":\"adapter\"},\"name\":{\"ty\":\"tag\",\"source\":\"instance\"},\"no\":{\"ty\":\"bigid\",\"source\":\"adapter\"},\"owner\":{\"ty\":\"login\",\"source\":\"instance\"}},\"keys\":{},\"credential\":\"factory\",\"methods\":[\"blueprints.fetch\"]},\
{\"origin\":\"web\",\"method\":\"GET\",\"path\":\"/{owner}/{name}/files/{no}/{file}\",\"vars\":{\"file\":{\"ty\":\"tag\",\"source\":\"adapter\"},\"name\":{\"ty\":\"tag\",\"source\":\"instance\"},\"no\":{\"ty\":\"bigid\",\"source\":\"adapter\"},\"owner\":{\"ty\":\"login\",\"source\":\"instance\"}},\"keys\":{},\"credential\":\"factory\",\"methods\":[\"blueprints.fetch\"]}],\"headers\":{}}";

    /// The release's default entries as bytes, of the given entries.
    fn defaults_bytes(entries: &[String]) -> Vec<u8> {
        format!("{{\"api\":1,\"entries\":[{}]}}", entries.join(",")).into_bytes()
    }

    /// One default entry of the adapter's plugin at `commit`, made at
    /// `at`, carrying the adapter's world or the plugin's, standing or
    /// revoked. The world words come from the vetting module, never
    /// spelled beside their owner. With `rows` the adapter's entry
    /// also carries the origins and reach of the token-row laws: the
    /// four factory rows of the manifest on the origin of no
    /// credential.
    fn entry_json(commit: &str, adapter: bool, at: &str, revoked: bool, rows: bool) -> String {
        let policy = if adapter {
            format!("{}@2.0.0", vetted::WORLD_ADAPTER)
        } else {
            format!("{}@2.0.0", vetted::WORLD_PLUGIN)
        };
        let routes = if adapter {
            format!(",\"routes_sha256\":\"{HASH}\"")
        } else {
            String::new()
        };
        let origins = if adapter {
            if rows {
                "\"origins\":[{\"id\":\"api\",\"host\":\"api.example\",\"credential\":true},\
                 {\"id\":\"web\",\"host\":\"web.example\",\"credential\":false},\
                 {\"id\":\"mirror\",\"host\":\"mirror.example\",\"credential\":false}],"
            } else {
                "\"origins\":[{\"id\":\"api\",\"host\":\"api.example\",\"credential\":true}],\
                 "
            }
        } else {
            ""
        };
        let reach = if rows {
            format!("{ROWS},")
        } else {
            String::new()
        };
        let state = if revoked { "revoked" } else { "vetted" };
        format!(
            "{{\"plugin\":\"github\",\"list_serial\":1,\"entry\":{{\
             \"repo\":\"tehas-app/tehas-plugin-github\",\"commit\":\"{commit}\",\"version\":\"2.0.0\",\
             \"dist_sha256\":\"{HASH}\",\"manifest_sha256\":\"{HASH}\"{routes},\
             \"vendor\":{{\"serde_json\":{{\"version\":\"1.0\",\"upstream\":\"github.com/serde-rs/json\",\"matches\":true}}}},\
             \"wasm\":{{\"dist/wasm/adapter.wasm\":{{\"sha256\":\"{HASH}\",\"rebuilt\":true}}}},\
             {origins}{reach}\"grants\":[\"http\"],\"policy\":\"{policy}\",\
             \"tests\":\"passed\",\"blessed\":false,\"state\":\"{state}\",\
             \"at\":\"{at}T00:00:00Z\",\"by\":\"vet.yml\"}}}}"
        )
    }

    /// The release wire of the token-row laws: its entry stands at the
    /// pin with the four factory rows of the manifest on the origin of
    /// no credential.
    fn rows_wire() -> Direct {
        let bytes = defaults_bytes(&[entry_json(PIN, true, "2026-12-01", false, true)]);
        Direct::from_release("github", PIN, &bytes).expect("the entry with its rows is taken")
    }

    /// The single entry at the pin's commit, of the adapter's world, is
    /// the wire's own: its hosts stand and nothing else can be dialled.
    #[test]
    fn the_release_wire_dials_the_entry_at_the_pin() {
        let bytes = defaults_bytes(&[entry_json(PIN, true, "2026-12-01", false, false)]);
        let wire =
            Direct::from_release("github", PIN, &bytes).expect("the entry at the pin is taken");
        let hosts: Vec<&str> = wire.0.hosts.keys().map(String::as_str).collect();
        assert_eq!(hosts, ["api.example"]);
    }

    /// A second legitimate entry of the plugin elsewhere is file
    /// material, not a wheel: the take reaches the newest by name, and
    /// the pin refuses it, so the wire never dials the other entry's
    /// origins and no token leaves for its hosts.
    #[test]
    fn the_release_wire_holds_when_a_newer_entry_of_the_name_stands_elsewhere() {
        let bytes = defaults_bytes(&[
            entry_json(PIN, true, "2026-12-01", false, false),
            entry_json(OTHER, true, "2026-12-02", false, false),
        ]);
        let why = Direct::from_release("github", PIN, &bytes)
            .err()
            .expect("a newer entry elsewhere is not the entry at the pin");
        assert!(why.contains("not the entry at the pin's commit"), "{why}");
    }

    /// Even the single entry at the pin's commit fails the take when it
    /// names another world: the wire dials the adapter's entry alone.
    #[test]
    fn the_release_wire_holds_when_the_taken_entry_names_another_world() {
        let bytes = defaults_bytes(&[entry_json(PIN, false, "2026-12-01", false, false)]);
        let why = Direct::from_release("github", PIN, &bytes)
            .err()
            .expect("an entry of another world is not the adapter's entry");
        assert!(
            why.contains("does not carry the adapter's policy world"),
            "{why}"
        );
    }

    /// Every refusal of the entry names itself: no entry at all, the
    /// entry revoked, and bytes that read as no list.
    #[test]
    fn the_release_wire_names_every_refusal_of_the_entry() {
        let why = Direct::from_release("github", PIN, &defaults_bytes(&[]))
            .err()
            .expect("no entry to take");
        assert!(
            why.contains("name no entry of the adapter's plugin"),
            "{why}"
        );
        let why = Direct::from_release(
            "github",
            PIN,
            &defaults_bytes(&[entry_json(PIN, true, "2026-12-01", true, false)]),
        )
        .err()
        .expect("no entry left to run");
        assert!(why.contains("is revoked: no entry is left to run"), "{why}");
        let why = Direct::from_release("github", PIN, b"{")
            .err()
            .expect("no list at all");
        assert!(
            why.contains("the release's default entries do not read"),
            "{why}"
        );
    }

    /// The entry's hosts alone may be dialled: another host of the same
    /// shape is refused with nothing sent, and the entry's own host
    /// with an address is refused for want of an address the call
    /// brought, never for want of a lookup.
    #[test]
    fn the_wire_dials_the_entrys_hosts_alone() {
        let wire = Direct::new(&[
            origin("api", "api.example", true),
            origin("files", "files.example", false),
        ])
        .expect("two hosts");
        assert!(!wire.upstream(), "the direct wire is no upstream");
        assert_eq!(
            call(&wire, "https://other.example/x", None, &[]).err(),
            Some(Fault::Unavailable(Sent::No)),
            "a host the entry does not name is refused"
        );
        assert_eq!(
            call(
                &wire,
                "http://api.example/x",
                None,
                &[("api.example", &[at("93.184.216.34")])]
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "plain http is refused"
        );
        assert_eq!(
            call(&wire, "https://api.example:8443/x", None, &[]).err(),
            Some(Fault::Unavailable(Sent::No)),
            "another port is refused"
        );
        assert_eq!(
            call(&wire, "https://api.example/x#a", None, &[]).err(),
            Some(Fault::Unavailable(Sent::No)),
            "a fragment is refused"
        );
        assert_eq!(
            call(&wire, "https://api.example/x", None, &[]).err(),
            Some(Fault::Unavailable(Sent::No)),
            "no address brought is no address dialled"
        );
    }

    /// The dial list keeps only what may be dialled: the addresses the
    /// call brought for this very name, in canonical form, with none of
    /// the refused ranges left in. A name the call did not bring is no
    /// list at all, and a list of refused addresses is empty, so the
    /// wire refuses with `Sent::No`: no socket of any refused address
    /// ever opens.
    #[test]
    fn an_internal_address_is_never_dialled() {
        let named = |list: Vec<IpAddr>| {
            let resolved = vec![("api.example".to_string(), list)];
            dial_list(&resolved, "api.example")
        };
        assert_eq!(
            named(vec![
                at("::ffff:93.184.216.34"),
                at("140.82.112.3"),
                v4(127, 0, 0, 1),
                v4(10, 1, 2, 3)
            ]),
            vec![at("93.184.216.34"), at("140.82.112.3")],
            "the refused ones are gone, the rest keeps the call's order and its canonical form"
        );
        assert!(
            named(vec![v4(169, 254, 169, 254)])
                .into_iter()
                .chain(named(vec![v4(172, 16, 0, 9)]))
                .chain(named(vec![v4(192, 168, 1, 1)]))
                .chain(named(vec![v4(100, 64, 0, 1)]))
                .chain(named(vec![v6([0, 0, 0, 0, 0, 0, 0, 1])]))
                .chain(named(vec![v6([0xfe80, 0, 0, 0, 0, 0, 0, 1])]))
                .chain(named(vec![v6([0, 0, 0, 0, 0, 0xffff, 0x7f00, 1])]))
                .chain(named(vec![v6([0xfd00, 0, 0, 0, 0, 0, 0, 1])]))
                .chain(named(vec![v6([0xff02, 0, 0, 0, 0, 0, 0, 1])]))
                .next()
                .is_none(),
            "none of the refused ranges is ever kept"
        );
        assert!(
            dial_list(
                &[("other.example".to_string(), vec![at("93.184.216.34")])],
                "api.example"
            )
            .is_empty(),
            "the addresses brought for another name are no list for this one"
        );
        // And the wire says so before any socket opens.
        let wire = Direct::new(&[origin("api", "api.example", false)]).expect("one host");
        assert_eq!(
            call(
                &wire,
                "https://api.example/x",
                None,
                &[("api.example", &[at("127.0.0.1")])]
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "a refused address alone leaves nothing to dial, with nothing sent"
        );
    }

    /// A token goes to a host of the entry that takes one alone: to a
    /// file host it is refused before any socket opens, with nothing
    /// sent.
    #[test]
    fn the_token_is_put_on_a_credentialed_origin_alone() {
        let wire = Direct::new(&[
            origin("api", "api.example", true),
            origin("files", "files.example", false),
        ])
        .expect("two hosts");
        assert_eq!(
            call(
                &wire,
                "https://files.example/x",
                Some(&token()),
                &[("files.example", &[at("93.184.216.34")])]
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "a token never leaves for a host that takes none"
        );
    }

    /// The rows the wire may put a factory token on come from the same
    /// vetted entry and nothing else: the four factory rows of the
    /// manifest, whole, on the host of the origin of no credential,
    /// with nothing of another origin, class, method, key or body
    /// among them.
    #[test]
    fn the_release_wire_keeps_the_entrys_factory_rows() {
        let wire = rows_wire();
        let hosts: Vec<&str> = wire.0.rows.keys().map(String::as_str).collect();
        assert_eq!(
            hosts,
            ["web.example"],
            "only the origin of no credential has rows"
        );
        let mut paths: Vec<&str> = wire.0.rows["web.example"]
            .iter()
            .map(String::as_str)
            .collect();
        paths.sort_unstable();
        assert_eq!(
            paths,
            [
                "/user-attachments/assets/{id}",
                "/user-attachments/files/{no}/{file}",
                "/{owner}/{name}/assets/{no}/{id}",
                "/{owner}/{name}/files/{no}/{file}",
            ],
            "the four rows stand as the manifest names them"
        );
    }

    /// One law through the real wire, up to the dial: the wire's own
    /// second lock takes the factory's call on a row of the entry, and
    /// the request that lock hands the dialing carries the token; the
    /// stranger's answers stand beside it. Nothing is dialled: the
    /// refusals answer before the socket opens, and the riding proof
    /// stands in the request the dialing takes, read here at its
    /// building and by the header law below.
    #[test]
    fn a_factory_call_on_a_row_reaches_the_dial_with_its_token() {
        let wire = rows_wire();
        let row = Url::parse("https://web.example/acme/widget/assets/7/abc").expect("a url");
        let t = token();
        let none: Vec<(String, Vec<IpAddr>)> = Vec::new();
        let riding = outgoing("GET", &row, Some(&t), Credential::Factory, spent(), &none);
        assert!(
            wire.row_asks(&riding, "web.example"),
            "the wire's second lock takes the factory's row call"
        );
        let stranger = outgoing("GET", &row, Some(&t), Credential::Person, spent(), &none);
        assert!(
            !wire.row_asks(&stranger, "web.example"),
            "a stranger holding a token rides no row"
        );
        // The refusals of the riding shape, through the real `send`,
        // with the hour spent: a lost lock would have reached the
        // dialing and answered Timeout.
        let resolved = [("web.example", dialed_at())];
        assert_eq!(
            call_as(
                &wire,
                "GET",
                "https://web.example/acme/widget/assets/7/abc",
                Some(&token()),
                Credential::Person,
                spent(),
                &resolved
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "a stranger holding a token never reaches the dialing with it"
        );
        assert_eq!(
            call_as(
                &wire,
                "GET",
                "https://web.example/acme/widget/assets/7/abc",
                Some(&empty_token()),
                Credential::Factory,
                spent(),
                &resolved
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "a token of no text dies on the request line, past the lock and before the socket"
        );
    }

    /// The header law: the request the dialing takes. The riding call's
    /// carries the token as `Authorization: Bearer`, marked sensitive;
    /// a shape that may not ride a token carries no `Authorization` at
    /// all, and a token that tries such a shape never stands on any
    /// request: the four refusal laws turn those calls away at the
    /// lock with nothing sent, the spent hour proving a lost lock would
    /// have answered Timeout, and the header is written in one place
    /// alone, past the lock.
    #[test]
    fn the_riding_request_wears_the_token_and_the_refused_shapes_wear_nothing() {
        let row = Url::parse("https://web.example/acme/widget/assets/7/abc").expect("a url");
        let t = token();
        let none: Vec<(String, Vec<IpAddr>)> = Vec::new();
        let riding = outgoing("GET", &row, Some(&t), Credential::Factory, spent(), &none);
        let request = head(&riding, "web.example", false).expect("the riding request builds");
        let auth = request
            .headers()
            .get(hyper::header::AUTHORIZATION)
            .expect("the token rides the request the dialing takes");
        assert_eq!(
            auth.to_str().expect("bearer text"),
            "Bearer a-token",
            "Bearer and the token, on the riding request"
        );
        assert!(auth.is_sensitive(), "the token leaves marked sensitive");
        let wire = rows_wire();
        for (method, url, host) in [
            (
                "GET",
                "https://web.example/user-attachments/asset/7",
                "web.example",
            ),
            (
                "GET",
                "https://web.example/user-attachments/assets/7?x=1",
                "web.example",
            ),
            (
                "POST",
                "https://web.example/user-attachments/assets/7",
                "web.example",
            ),
            (
                "GET",
                "https://mirror.example/user-attachments/assets/7",
                "mirror.example",
            ),
        ] {
            let url = Url::parse(url).expect("a url");
            let bare = outgoing(method, &url, None, Credential::None, spent(), &none);
            let request = head(&bare, host, false).expect("the bare shape of the row builds");
            assert!(
                request
                    .headers()
                    .get(hyper::header::AUTHORIZATION)
                    .is_none(),
                "no Authorization on the bare shape of {url}"
            );
            // The same shape with a held credential, sent through the
            // gate: the lock is the only thing between the token and
            // the writer, so its refusal is the claim, and a spent
            // hour tells a lost lock (Timeout) from the lock's own.
            assert_eq!(
                call_as(
                    &wire,
                    method,
                    url.as_str(),
                    Some(&t),
                    Credential::None,
                    spent(),
                    &[(host, dialed_at())]
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "the held token never reaches the header writer through {url}"
            );
        }
    }

    /// The law over the shipped entry itself: the release's own
    /// defaults, read from the shipped bytes, not from the laws'
    /// fixture entry. On each of the four factory rows of the shipped
    /// entry, on the host its own origin names, the request the
    /// dialing takes carries the token; on each of its three download
    /// hosts the token never stands on any request: the call carrying
    /// one dies before the socket, and the bare request of the same
    /// row wears no `Authorization`. Rows and hosts are read from the
    /// shipped bytes and guarded by count alone, so the law falls when
    /// the shipped entry drifts and never rests on a row the release
    /// does not ship.
    #[test]
    fn the_shipped_entry_sends_the_token_on_its_rows_and_bare_on_the_downloads() {
        const DEFAULTS: &[u8] = include_bytes!("../../../../api/plugins-default");
        let all: serde_json::Value =
            serde_json::from_slice(DEFAULTS).expect("the shipped defaults are JSON");
        let entry = &all["entries"][0]["entry"];
        let commit = entry["commit"]
            .as_str()
            .expect("the shipped entry names its commit");
        let wire =
            Direct::from_release("github", commit, DEFAULTS).expect("the shipped entry is taken");
        let origins = entry["origins"].as_array().expect("the shipped origins");
        let host_of = |origin: &str| -> String {
            origins
                .iter()
                .find(|o| o["id"].as_str() == Some(origin))
                .and_then(|o| o["host"].as_str())
                .expect("the shipped entry names the origin of every row")
                .to_string()
        };
        let exact = entry["reach"]["exact"]
            .as_array()
            .expect("the shipped exact rows");
        let rows_holding = |word: &str, fetch_only: bool| -> Vec<(String, String)> {
            let mut rows = exact
                .iter()
                .filter(|r| {
                    r["credential"].as_str() == Some(word)
                        && (!fetch_only
                            || r["methods"].as_array().is_some_and(|m| {
                                m.iter().any(|x| x.as_str() == Some("blueprints.fetch"))
                            }))
                })
                .map(|r| {
                    (
                        host_of(r["origin"].as_str().expect("a row origin")),
                        r["path"].as_str().expect("a row path").to_string(),
                    )
                })
                .collect::<Vec<_>>();
            rows.sort();
            rows
        };
        let web_host = host_of("web");
        assert_eq!(web_host, "github.com", "the web origin is the site");
        let factory_rows: Vec<(String, String)> = rows_holding("factory", false)
            .into_iter()
            .filter(|(host, _)| *host == web_host)
            .collect();
        assert_eq!(
            factory_rows.len(),
            4,
            "the shipped entry holds four factory rows on the site host"
        );
        let downloads = rows_holding("none", true);
        assert_eq!(
            downloads.len(),
            3,
            "the shipped entry holds three download rows"
        );
        let fill = |template: &str| -> String {
            template
                .replace("{owner}", "acme")
                .replace("{name}", "widget")
                .replace("{uid}", "uid7")
                .replace("{no}", "7")
                .replace("{at}", "abc")
                .replace("{file}", "ship.txt")
                .replace("{id}", "abc")
        };
        let none: Vec<(String, Vec<IpAddr>)> = Vec::new();
        let t = token();
        for (host, template) in &factory_rows {
            let url = Url::parse(&format!("https://{host}{}", fill(template)))
                .expect("the shipped row fills to a url");
            let riding = outgoing("GET", &url, Some(&t), Credential::Factory, spent(), &none);
            assert!(
                wire.row_asks(&riding, host),
                "the shipped row takes the token for the factory's call"
            );
            let request = head(&riding, host, false).expect("the shipped row's request builds");
            let auth = request
                .headers()
                .get(hyper::header::AUTHORIZATION)
                .expect("the token rides the shipped row");
            assert_eq!(auth.to_str().expect("bearer text"), "Bearer a-token");
            assert!(
                auth.is_sensitive(),
                "the riding token leaves marked sensitive"
            );
        }
        for (host, template) in &downloads {
            let url = format!("https://{host}{}", fill(template));
            assert_eq!(
                call_as(
                    &wire,
                    "GET",
                    &url,
                    Some(&token()),
                    Credential::Factory,
                    spent(),
                    &[(host.as_str(), dialed_at())]
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "the token never leaves for the download host of {template}"
            );
            // And bare of class: the lock owes the token its road only
            // to the factory's hop, so a held token that claims no
            // class dies at the same lock, with nothing sent.
            assert_eq!(
                call_as(
                    &wire,
                    "GET",
                    &url,
                    Some(&token()),
                    Credential::None,
                    spent(),
                    &[(host.as_str(), dialed_at())]
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "the token never leaves for the download host of {template}, bare of class as much as claiming the factory's call"
            );
            let parsed = Url::parse(&url).expect("the download row fills to a url");
            let bare = outgoing("GET", &parsed, None, Credential::None, spent(), &none);
            let request = head(&bare, host, false).expect("the bare download request builds");
            assert!(
                request
                    .headers()
                    .get(hyper::header::AUTHORIZATION)
                    .is_none(),
                "no Authorization on the bare shape of the download row {template}"
            );
        }
    }

    /// A factory token on a path that is no row is refused before any
    /// socket opens, with nothing sent: another literal where a
    /// literal stands, one segment past a row, one segment short, and
    /// a row's shape with a literal where its brace stands are all
    /// neighbours of the rows, not rows.
    #[test]
    fn a_factory_token_on_a_neighbour_path_is_refused() {
        let wire = rows_wire();
        let resolved = [("web.example", dialed_at())];
        for path in [
            "/user-attachments/asset/7",
            "/user-attachments/assets/7/extra",
            "/user-attachments/files/7",
            "/acme/widget/asset/7/abc",
        ] {
            assert_eq!(
                call_as(
                    &wire,
                    "GET",
                    &format!("https://web.example{path}"),
                    Some(&token()),
                    Credential::Factory,
                    spent(),
                    &resolved
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "no token rides the neighbour {path}"
            );
        }
    }

    /// The row's path with a query is no row: a factory token that
    /// asks a query is refused with nothing sent, whichever spelling
    /// the query has, empty among them.
    #[test]
    fn a_factory_token_asking_a_query_is_refused() {
        let wire = rows_wire();
        let resolved = [("web.example", dialed_at())];
        for url in [
            "https://web.example/user-attachments/assets/7?x=1",
            "https://web.example/user-attachments/assets/7?",
        ] {
            assert_eq!(
                call_as(
                    &wire,
                    "GET",
                    url,
                    Some(&token()),
                    Credential::Factory,
                    spent(),
                    &resolved
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "a query is no row: {url}"
            );
        }
    }

    /// The row's path under another method is no row: a factory token
    /// that asks a write, a head or anything else of a row's path on a
    /// host of no credential is refused with nothing sent.
    #[test]
    fn a_factory_token_on_another_method_is_refused() {
        let wire = rows_wire();
        let resolved = [("web.example", dialed_at())];
        for method in ["POST", "PUT", "PATCH", "DELETE", "HEAD"] {
            assert_eq!(
                call_as(
                    &wire,
                    method,
                    "https://web.example/user-attachments/assets/7",
                    Some(&token()),
                    Credential::Factory,
                    spent(),
                    &resolved
                )
                .err(),
                Some(Fault::Unavailable(Sent::No)),
                "no token rides a {method} of the row's path"
            );
        }
    }

    /// A row belongs to its host alone: the very path of a row asked
    /// of the other host of no credential, the one whose origin stands
    /// under no row, is refused with nothing sent, though the entry
    /// dials that host as freely as the first.
    #[test]
    fn a_factory_token_for_another_host_of_the_rows_path_is_refused() {
        let wire = rows_wire();
        let resolved = [("mirror.example", dialed_at())];
        assert_eq!(
            call_as(
                &wire,
                "GET",
                "https://mirror.example/user-attachments/assets/7",
                Some(&token()),
                Credential::Factory,
                spent(),
                &resolved
            )
            .err(),
            Some(Fault::Unavailable(Sent::No)),
            "the row belongs to its host alone"
        );
    }

    /// The keys of the both-locks law: they answer the gate's one
    /// question and count how often it comes.
    struct Ledger {
        mints: usize,
    }

    impl Keys for Ledger {
        fn factory(&mut self, _call: &str, _by: Instant) -> Option<Token> {
            self.mints += 1;
            Some(token())
        }
        fn secret_in(&self, _bytes: &[u8]) -> bool {
            true
        }
        fn longest_secret(&self) -> usize {
            usize::MAX
        } // any bytes are a secret here: the hold-back never sums this
          // length, it only takes one from it and the smaller of that and
          // the bytes in hand, so nothing overflows the stream
        fn stamp(&self) -> Stamp {
            Stamp {
                request: None,
                port: None,
                scope: None,
                resolved: Vec::new(),
            }
        }
        fn failed(&mut self, _cause: Cause) {}
    }

    /// The real wire behind a witness: what the gate handed it, so the
    /// law can read the very call the gate made and put it before the
    /// wire's own lock and before the request the dialing takes.
    struct Witness {
        saw: Vec<(String, String, Credential, Option<String>)>,
        wire: Direct,
    }

    impl Wire for Witness {
        fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
            self.saw.push((
                out.method.to_string(),
                out.url.as_str().to_string(),
                out.class,
                out.credential.map(|t| t.secret.expose().to_string()),
            ));
            self.wire.send(out)
        }
        fn upstream(&self) -> bool {
            self.wire.upstream()
        }
    }

    /// Both locks on one call, the gate first and then the real wire,
    /// over the rows of one entry: the gate reads the very reach the
    /// entry carries, asks the key once and puts the minted token on
    /// the row's hop; the real Direct's own lock judges the same call
    /// and takes it, and the request it builds wears the token.
    /// Nothing dials: the stamp brings no address, so the wire answers
    /// with nothing sent. The row and its route were read as one, by
    /// kind and by source, before either lock moved.
    #[test]
    fn the_gate_and_the_real_direct_judge_the_same_row_call() {
        let bytes = defaults_bytes(&[entry_json(PIN, true, "2026-12-01", false, true)]);
        let wire = Direct::from_release("github", PIN, &bytes).expect("the entry with its rows");
        let read = vetted::parse_defaults(&bytes).expect("the defaults read");
        let reach = read.entries[0]
            .entry
            .reach
            .clone()
            .expect("the entry carries its reach");
        let grant = Grant::with_reach(
            vec![
                Granted::new("api", "https://api.example", true, &["GET"], Body::None)
                    .expect("the credentialed origin"),
                Granted::new("web", "https://web.example", false, &["GET"], Body::None)
                    .expect("the origin of no credential"),
            ],
            &[],
            &[],
            reach,
        )
        .expect("the grant is made");
        let mut gate = Gate::new(
            "adapter",
            "tehas-tehas",
            None,
            grant,
            Limits::default(),
            Witness {
                saw: Vec::new(),
                wire,
            },
            Ledger { mints: 0 },
        );
        gate.begin(
            Call {
                method: "blueprints.fetch".to_string(),
                credential: Credential::Factory,
                routes: vec![Route {
                    origin: "web".to_string(),
                    method: "GET".to_string(),
                    path: "/user-attachments/assets/{id}".to_string(),
                    vars: vec![("id".to_string(), Var::Adapter(Type::Tag))],
                    query: Vec::new(),
                    body: None,
                    write: false,
                    idempotent: true,
                    persisted: None,
                }],
                writes: 0,
            },
            Instant::now() + std::time::Duration::from_secs(30),
            None,
        )
        .expect("the call begins");
        let _ = gate.request(Outbound {
            origin: "web".to_string(),
            method: "GET".to_string(),
            path: "/user-attachments/assets/{id}".to_string(),
            args: vec![("id".to_string(), "abc".to_string())],
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        });
        // The gate judged first: it minted once and put the token on
        // the row's hop, in the factory's class.
        assert_eq!(
            gate.keys().mints,
            1,
            "the key is asked once for the row's hop"
        );
        let saw = &gate.wire().saw;
        assert_eq!(saw.len(), 1, "one hop went to the wire");
        assert_eq!(
            saw[0],
            (
                "GET".to_string(),
                "https://web.example/user-attachments/assets/abc".to_string(),
                Credential::Factory,
                Some("a-token".to_string()),
            ),
            "the gate sent the row's hop out with the minted token"
        );
        // Then the real wire judged the very call: its own lock takes
        // it and the request it builds wears the token; the answer says
        // nothing was sent, for no address stands to be dialled.
        let wire = gate.wire().wire.clone();
        let url =
            Url::parse("https://web.example/user-attachments/assets/abc").expect("a filled url");
        let t = token();
        let none: Vec<(String, Vec<IpAddr>)> = Vec::new();
        let out = outgoing("GET", &url, Some(&t), Credential::Factory, spent(), &none);
        assert!(
            wire.row_asks(&out, "web.example"),
            "the wire's own lock takes the call the gate sent"
        );
        let request = head(&out, "web.example", false)
            .expect("the wire builds the request the dialing takes");
        assert_eq!(
            request
                .headers()
                .get(hyper::header::AUTHORIZATION)
                .map(|v| v.to_str().expect("bearer text").to_string()),
            Some("Bearer a-token".to_string()),
            "the request the dialing takes carries the token the gate minted"
        );
        assert_eq!(
            gate.records().last().map(|r| r.decision),
            Some(Decision::Failed(Fault::Unavailable(Sent::No))),
            "nothing went out: the stamp brings no address, so nothing is dialled"
        );
    }

    /// The addresses the wire would dial for one hop, or its refusal.
    type Hop = Result<Vec<IpAddr>, Fault>;

    /// A supplier that answers its first request with a redirect, before
    /// the real wire's own locks: every hop is put before [`packed`], the
    /// one road to a socket, and what it gives is kept. A hop it lets
    /// through is answered here, so the law opens no socket; a hop it
    /// refuses goes on to the real wire, whose own answer stands.
    struct Redirecting {
        to: String,
        hops: Vec<Hop>,
        wire: Direct,
    }

    impl Wire for Redirecting {
        fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
            let dialled = packed(&self.wire, out, false).map(|(_, _, addresses)| addresses);
            let first = self.hops.is_empty();
            let refused = dialled.is_err();
            self.hops.push(dialled);
            if refused {
                return self.wire.send(out);
            }
            let (status, headers) = match first {
                true => (302, vec![("location".to_string(), self.to.clone())]),
                false => (200, Vec::new()),
            };
            Ok(Incoming {
                status,
                headers,
                body: Vec::new(),
                peer: None,
            })
        }
        fn upstream(&self) -> bool {
            false
        }
    }

    /// The two granted hosts of the redirect law, the second one at `at`:
    /// what the wire made of each hop, and what the caller was told.
    fn redirected_to(at: &[IpAddr]) -> (Vec<Hop>, Result<u16, Error>) {
        let route = |origin: &str| Route {
            origin: origin.to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            vars: Vec::new(),
            query: Vec::new(),
            body: None,
            write: false,
            idempotent: true,
            persisted: None,
        };
        let granted = |id: &str| {
            Granted::new(
                id,
                &format!("https://{id}.example"),
                false,
                &["GET"],
                Body::None,
            )
            .expect("a granted origin")
        };
        let mut gate = Gate::new(
            "adapter",
            "tehas-tehas",
            None,
            Grant::new(vec![granted("api"), granted("files")], &[], &[]).expect("the grant"),
            Limits::default(),
            Redirecting {
                to: "https://files.example/items".to_string(),
                hops: Vec::new(),
                wire: Direct::new(&[
                    origin("api", "api.example", false),
                    origin("files", "files.example", false),
                ])
                .expect("two hosts"),
            },
            Resolved(vec![
                ("api.example".to_string(), dialed_at().to_vec()),
                ("files.example".to_string(), at.to_vec()),
            ]),
        );
        gate.begin(
            Call {
                method: "tickets.list".to_string(),
                credential: Credential::None,
                routes: vec![route("api"), route("files")],
                writes: 0,
            },
            Instant::now() + std::time::Duration::from_secs(30),
            None,
        )
        .expect("the call begins");
        let got = gate.request(Outbound {
            origin: "api".to_string(),
            method: "GET".to_string(),
            path: "/items".to_string(),
            args: Vec::new(),
            query: Vec::new(),
            headers: Vec::new(),
            body: None,
        });
        let hops = std::mem::take(&mut gate.wire_mut().hops);
        (hops, got.map(|answer| answer.status))
    }

    /// The keys of the redirect law: no credential, and the addresses
    /// core resolved for the call.
    struct Resolved(Vec<(String, Vec<IpAddr>)>);

    impl Keys for Resolved {
        fn factory(&mut self, _call: &str, _by: Instant) -> Option<Token> {
            None
        }
        fn secret_in(&self, _bytes: &[u8]) -> bool {
            false
        }
        fn longest_secret(&self) -> usize {
            0
        }
        fn stamp(&self) -> Stamp {
            Stamp {
                request: None,
                port: None,
                scope: None,
                resolved: self.0.clone(),
            }
        }
        fn failed(&mut self, _cause: Cause) {}
    }

    /// A redirect onto a granted host and a route of the call is no way
    /// round the refused ranges: the gate follows it, and the wire holds
    /// the second hop to the same lock as the first, so a host whose
    /// address is internal is refused before a socket opens, with nothing
    /// sent on that hop. The same redirect to a public address passes the
    /// lock, so it is the address that is refused and not the redirect.
    #[test]
    fn a_redirect_onto_a_granted_host_at_an_internal_address_sends_nothing() {
        let first = || Ok(dialed_at().to_vec());
        assert_eq!(
            redirected_to(&[at("140.82.112.3")]),
            (vec![first(), Ok(vec![at("140.82.112.3")])], Ok(200)),
            "a public address passes the lock on the second hop"
        );
        for internal in [
            v4(127, 0, 0, 1),
            v4(10, 1, 2, 3),
            v4(172, 16, 0, 9),
            v4(192, 168, 1, 1),
            v4(100, 64, 0, 1),
            v4(169, 254, 169, 254),
            v6([0, 0, 0, 0, 0, 0, 0, 1]),
            v6([0xfd00, 0, 0, 0, 0, 0, 0, 1]),
            v6([0, 0, 0, 0, 0, 0xffff, 0x0a01, 0x0203]),
        ] {
            assert_eq!(
                redirected_to(&[internal]),
                (
                    vec![first(), Err(Fault::Unavailable(Sent::No))],
                    // The first hop went out, so the caller is told so of
                    // the request as a whole.
                    Err(Error::Unavailable(Told::Maybe))
                ),
                "{internal}: the second hop is refused with nothing sent"
            );
        }
    }

    /// The wire the entry cannot give is no wire: no origin, more than
    /// the most of them, a host that is no name, and a host named
    /// twice all hold the adapter instead.
    #[test]
    fn an_entry_the_wire_cannot_read_holds_it() {
        assert!(Direct::new(&[]).is_err(), "no origin is no wire");
        let many: Vec<Origin> = (0..9)
            .map(|n| origin(&format!("o{n}"), &format!("h{n}.example"), false))
            .collect();
        assert!(Direct::new(&many).is_err(), "nine hosts is a misread");
        assert!(
            Direct::new(&[origin("o", "not a name", false)]).is_err(),
            "a host no handshake can show"
        );
        assert!(
            Direct::new(&[origin("o", "192.0.2.7", false)]).is_err(),
            "an address is no name"
        );
        assert!(
            Direct::new(&[
                origin("a", "api.example", true),
                origin("b", "api.example", false),
            ])
            .is_err(),
            "one host named twice answers two ways"
        );
        assert!(
            Direct::new(&[origin("o", "api.example", true)]).is_ok(),
            "one credentialed host makes a wire"
        );
    }

    /// The wire of no entry dials nothing at all, and says so: it is no
    /// upstream either way.
    #[test]
    fn the_wire_of_no_entry_dials_nothing() {
        let wire = Direct::empty();
        assert!(!wire.upstream());
        assert_eq!(
            call(&wire, "https://api.example/x", None, &[]).err(),
            Some(Fault::Unavailable(Sent::No)),
            "a wire of no host dials nothing"
        );
    }
}
