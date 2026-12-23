//! The chain the hostile laws run end to end in process: the caller
//! (standing for the plugin gate and the other sockets of 10.5), the
//! served adapter host, the host's gate of the instance, the real
//! upstream client of the egress, and the scripted fake supplier or
//! fake upstream of [`super::supplier`]. Two levels, both real code to
//! the last socket:
//!
//! - [`chain`] composes the gate over the real wire: the very
//!   [`Upstream`] client the host sends through, loaded from the host's
//!   own settings seam, and the very [`Gate`] rules that let a request
//!   out. A law that wants the supplier's bytes asks the fake.
//! - [`Rig`] serves the adapter host itself over its five sockets: peer
//!   check, socket classes, frames and the lending desk are the host's,
//!   and the site the laws hand it makes one request per call through
//!   a gate over that same client. The caller side is the api's own
//!   [`Connection`], so frames reach the host as core's do.

use std::collections::VecDeque;
use std::fs;
use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tehas_adapter::config::Config;
use tehas_adapter::egress::config::Upstream;
use tehas_adapter::host;
use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Outbound};

// The trait the kit's laws call `request` through, re-exported for them.
pub use tehas_adapter_api::bindings::tehas::adapter::http::Host;
use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route, Var};
use tehas_adapter_api::http::wire::{
    Cause, Decision, Fault, Incoming, Keys, Outgoing, Stamp, Wire,
};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, Actor, At, Caller, Scope, Secret, Site, Token};

use super::supplier::{self, Supplier};
use crate::common::{full, temp, test_config, Temp, C};

/// The upstream's name in the settings and in the call's addresses, as
/// core writes it.
pub const NAME: &str = "upstream.test";

/// The granted origin of the kit's requests.
pub const API: &str = "https://api.example.com";

/// The kit's instance names: one law of 11.4 names them both.
pub const INSTANCE_A: &str = "a1b2c3d4";
pub const INSTANCE_B: &str = "e5f6a7b8";

pub fn loopback() -> IpAddr {
    IpAddr::from([127, 0, 0, 1])
}

/// The credentials directory of the factory's client certificate, as
/// systemd's `LoadCredential=` lays it out.
fn credentials(cert: &str) -> Temp {
    let dir = temp();
    fs::write(
        dir.join("upstream-cert"),
        supplier::fixture(&format!("{cert}.pem")),
    )
    .expect("the certificate goes");
    fs::write(
        dir.join("upstream-key"),
        supplier::fixture(&format!("{cert}-key.pem")),
    )
    .expect("the key goes");
    dir
}

/// The host's own upstream client, loaded through the host's own
/// settings seam: `NAME` on the port, pinning the fixtures `pinned`,
/// with the client certificate `cert`.
pub fn client(port: u16, pinned: &[&str], cert: &str) -> Upstream {
    let creds = credentials(cert);
    let pins: Vec<String> = pinned.iter().map(|p| supplier::spki(p)).collect();
    tehas_adapter::egress::config::load(&|name| match name {
        "TEHAS_ADAPTER_UPSTREAM" => Some(format!("https://{NAME}:{port}")),
        "TEHAS_ADAPTER_UPSTREAM_SPKI" => Some(pins.join(" ")),
        "CREDENTIALS_DIRECTORY" => Some(creds.0.display().to_string()),
        _ => None,
    })
    .expect("the settings build the client")
    .expect("an upstream is named")
}

/// The keys of a kit chain: the stamp the call carries, the factory's
/// token where the class asks one, whether a body holds the host's
/// secret, and the upstream causes the gate told.
#[derive(Clone)]
pub struct KitKeys {
    stamp: Stamp,
    factory: Option<At>,
    secret: Option<Vec<u8>>,
    failed: Arc<Mutex<Vec<Cause>>>,
}

impl KitKeys {
    pub fn new(stamp: Stamp) -> KitKeys {
        KitKeys {
            stamp,
            factory: None,
            secret: None,
            failed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// The factory's token, valid until `until`: the direct path's
    /// class asks it of the keys at each hop.
    pub fn lending(self, until: At) -> KitKeys {
        KitKeys {
            factory: Some(until),
            ..self
        }
    }

    /// Bytes no answer may carry back.
    pub fn holding(self, secret: &[u8]) -> KitKeys {
        KitKeys {
            secret: Some(secret.to_vec()),
            ..self
        }
    }

    /// The upstream causes the gate told the keys of, oldest first.
    pub fn failed(&self) -> Vec<Cause> {
        self.failed.lock().expect("one lock").clone()
    }
}

impl Keys for KitKeys {
    fn factory(&mut self, _call: &str, _by: Instant) -> Option<Token> {
        self.factory
            .map(|until| Token::new(Secret::new("ghs_kit-factory-token"), until))
    }

    fn secret_in(&self, bytes: &[u8]) -> bool {
        self.secret
            .as_ref()
            .is_some_and(|s| bytes.windows(s.len()).any(|w| w == s.as_slice()))
    }

    fn longest_secret(&self) -> usize {
        self.secret.as_ref().map_or(0, |s| s.len())
    }

    fn stamp(&self) -> Stamp {
        self.stamp.clone()
    }

    fn failed(&mut self, cause: Cause) {
        self.failed.lock().expect("one lock").push(cause);
    }
}

/// The stamp of a stamped call: a request id, no scope (the class none
/// and the class person stamp none), and the upstream resolved to the
/// loopback the fake listens on.
pub fn stamp(request: [u8; 16]) -> Stamp {
    Stamp {
        request: Some(request),
        port: None,
        scope: None,
        resolved: vec![(NAME.to_string(), vec![loopback()])],
    }
}

/// The stamp of a factory call through the upstream: its scope word
/// comes with the frame, or the gate holds the request unsent. The
/// read word answers the pairs the laws check, from the one table.
pub fn stamped_bound(request: [u8; 16]) -> Stamp {
    Stamp {
        scope: Some(Scope::Read),
        ..stamp(request)
    }
}

/// The kit's granted origin: the supplier's API, a credential rides,
/// `GET` and `POST`, bodies to 4 KiB.
pub fn api_origin() -> Origin {
    Origin::new("api", API, true, &["GET", "POST"], Body::Bounded(4096)).expect("an exact origin")
}

/// The read route of `/items`.
pub fn read_route() -> Route {
    Route {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: "/items".to_string(),
        vars: Vec::new(),
        query: Vec::new(),
        body: None,
        write: false,
        idempotent: true,
        persisted: None,
    }
}

/// The write route of `/items`.
pub fn write_route() -> Route {
    Route {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: "/items".to_string(),
        vars: Vec::new(),
        query: Vec::new(),
        body: Some(1024),
        write: true,
        idempotent: false,
        persisted: None,
    }
}

/// The persisted route at the GraphQL endpoint: `GET` reads of `/items`
/// beside the `POST` of operation `op`, so a read can be shown to take
/// no document and a mutation no read route.
pub fn persisted_route(op: tehas_adapter_api::http::grant::Operation) -> Route {
    Route {
        origin: "api".to_string(),
        method: "POST".to_string(),
        path: "/graphql".to_string(),
        vars: vec![("owner".to_string(), Var::Instance("acme".to_string()))],
        query: Vec::new(),
        body: Some(4096),
        write: false,
        idempotent: true,
        persisted: Some(op),
    }
}

/// The plan of a kit chain: what its gate grants, its caps, the stamp
/// its calls carry and what its keys hold.
pub struct Plan {
    pub origins: Vec<Origin>,
    pub sent: Vec<String>,
    pub read: Vec<String>,
    pub limits: Limits,
    pub stamp: Stamp,
    pub instance: String,
    pub repository: Option<String>,
    pub keys: Option<KitKeys>,
    /// How far ahead of the gate's the client is told the deadline.
    pub ahead: Duration,
}

impl Default for Plan {
    fn default() -> Plan {
        Plan {
            origins: vec![api_origin()],
            sent: Vec::new(),
            read: Vec::new(),
            limits: Limits::default(),
            stamp: stamp([7; 16]),
            instance: "kit.hostile".to_string(),
            repository: Some("acme/widgets".to_string()),
            keys: None,
            ahead: Duration::ZERO,
        }
    }
}

impl Plan {
    /// A plan of a cap of one second on each request, whose client is
    /// told a deadline a minute on: the cap alone ends a request, and no
    /// turn of the wall clock's second does (see [`Told`]).
    pub fn quick() -> Plan {
        Plan {
            limits: Limits {
                request: Duration::from_secs(1),
                ..Default::default()
            },
            ahead: Duration::from_secs(60),
            ..Default::default()
        }
    }

    /// A plan of keys of the caller's own.
    pub fn keys(self, keys: KitKeys) -> Plan {
        Plan {
            keys: Some(keys),
            ..self
        }
    }
}

/// The real upstream client, told each request's wall clock deadline
/// `ahead` of the gate's. The client tells it in whole seconds and sends
/// nothing past it, so a gate of a one second cap is refused unsent
/// whenever the wall clock turns a second between the two. A law of a
/// short cap puts it ahead; the deadline the client waits by is the
/// gate's own either way.
pub struct Told {
    up: Upstream,
    ahead: Duration,
}

impl Told {
    fn told<'a>(&self, out: &Outgoing<'a>) -> Outgoing<'a> {
        Outgoing {
            until: out.until + self.ahead,
            ..*out
        }
    }
}

impl Wire for Told {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        let out = self.told(out);
        self.up.send(&out)
    }

    fn send_into(
        &mut self,
        out: &Outgoing<'_>,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> Result<Incoming, Fault> {
        let out = self.told(out);
        self.up.send_into(&out, limit, into)
    }

    fn upstream(&self) -> bool {
        self.up.upstream()
    }
}

/// One kit chain: the gate of an instance over the real upstream
/// client, toward one scripted fake.
pub struct Chain {
    pub gate: Gate<Told, KitKeys>,
    pub keys: KitKeys,
    pub supplier: Supplier,
}

impl Chain {
    /// The decision of the gate's last request.
    pub fn last(&self) -> Decision {
        self.gate.records().last().expect("a record").decision
    }

    /// The gate's records.
    pub fn records(&self) -> &[tehas_adapter_api::http::wire::Record] {
        self.gate.records()
    }
}

/// The chain of `plan` toward `supplier`: the client pins the fake's
/// key a, the factory's certificate is the long one, and the gate is
/// composed as the host composes its own.
pub fn chain(supplier: Supplier, plan: Plan) -> Chain {
    chain_as(supplier, plan, &["upstream-a"], "client-long")
}

/// As [`chain`], with the client pinning `pinned` and presenting `cert`
/// in the handshake: the impersonation laws stand a fake in another
/// fixture's certificate and ask what the pinned verifier does.
pub fn chain_as(supplier: Supplier, plan: Plan, pinned: &[&str], cert: &str) -> Chain {
    let up = Told {
        up: client(supplier.port, pinned, cert),
        ahead: plan.ahead,
    };
    let keys = plan
        .keys
        .clone()
        .unwrap_or_else(|| KitKeys::new(plan.stamp.clone()));
    let grant = Grant::new(
        plan.origins.clone(),
        &plan.sent.iter().map(String::as_str).collect::<Vec<_>>(),
        &plan.read.iter().map(String::as_str).collect::<Vec<_>>(),
    )
    .expect("the plan's grant is kept");
    let gate = Gate::new(
        "github",
        &plan.instance,
        plan.repository.as_deref(),
        grant,
        plan.limits,
        up,
        keys.clone(),
    );
    Chain {
        gate,
        keys,
        supplier,
    }
}

/// The chain of the one route pair the kit reads and writes: `/items`
/// as a read and as a write.
pub fn items(supplier: Supplier) -> Chain {
    let mut c = chain(supplier, Plan::default());
    begin(
        &mut c,
        "tickets.list",
        Credential::None,
        vec![read_route()],
        0,
    );
    c
}

/// Begins a call of the plan's stamp on `c`'s gate.
pub fn begin(c: &mut Chain, method: &str, credential: Credential, routes: Vec<Route>, writes: u32) {
    c.gate.end();
    c.gate
        .begin(
            Call {
                method: method.to_string(),
                credential,
                routes,
                writes,
            },
            Instant::now() + Duration::from_secs(30),
            None,
        )
        .expect("the call begins");
}

/// Begins a call and answers what `begin` says instead of unwrapping:
/// the refusal laws read the `Begin` itself.
pub fn try_begin(
    c: &mut Chain,
    method: &str,
    credential: Credential,
    routes: Vec<Route>,
    writes: u32,
) -> Result<(), tehas_adapter_api::http::Begin> {
    c.gate.end();
    c.gate.begin(
        Call {
            method: method.to_string(),
            credential,
            routes,
            writes,
        },
        Instant::now() + Duration::from_secs(30),
        None,
    )
}

/// The search rule of the reach the kit makes its operations under: the
/// words the corpus's searches qualify by, as the factory's corpus rule
/// spells them. `Operation::new` judges every text's search against the
/// vetted entry's rule; the kit's entry holds this one.
pub fn search_rule() -> p::Search {
    let words = |list: &[&str]| list.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    p::Search {
        scope: "repo".to_string(),
        plain: words(&["is", "label", "sort", "in", "state", "no"]),
        dated: words(&["closed", "created", "updated"]),
        refused: vec![],
        field: Some("search".to_string()),
        argument: Some("query".to_string()),
        key: Some("q".to_string()),
        order: None,
    }
}

/// The persisted operation of `name` and `kind`, held to the sha256 of
/// its own text and judged by the search rule `search`: the kit gives
/// the host what `dist/operations.json` would, and the laws ask what the
/// gate does with it.
pub fn operation(
    name: &str,
    kind: tehas_adapter_api::http::grant::Kind,
    text: &str,
    search: &p::Search,
) -> Result<tehas_adapter_api::http::grant::Operation, String> {
    use sha2::{Digest, Sha256};
    let sum: String = Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    tehas_adapter_api::http::grant::Operation::new(name, kind, &sum, text, search)
}

/// As [`begin`], with the person's token and without unwrapping: the
/// token laws answer what `begin` itself says.
pub fn begin_person(
    c: &mut Chain,
    method: &str,
    routes: Vec<Route>,
    person: Option<Token>,
) -> Result<(), tehas_adapter_api::http::Begin> {
    c.gate.end();
    c.gate.begin(
        Call {
            method: method.to_string(),
            credential: Credential::Person,
            routes,
            writes: 0,
        },
        Instant::now() + Duration::from_secs(30),
        person,
    )
}

/// The person's token, valid until `until`.
pub fn token(text: &str, until: At) -> Token {
    Token::new(Secret::new(text), until)
}

/// A `GET` of `/items` with no headers of the adapter's own.
pub fn get() -> Outbound {
    Outbound {
        origin: "api".to_string(),
        method: "GET".to_string(),
        path: "/items".to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    }
}

/// A `POST` of `/items` with a body of `{}`.
pub fn post() -> Outbound {
    Outbound {
        method: "POST".to_string(),
        body: Some(b"{}".to_vec()),
        ..get()
    }
}

/// A `POST` of the body `text` at the GraphQL endpoint.
pub fn graphql(text: &str) -> Outbound {
    Outbound {
        method: "POST".to_string(),
        path: "/graphql".to_string(),
        body: Some(text.as_bytes().to_vec()),
        ..get()
    }
}

/// The seconds from the epoch, `d` from now (negative `d` is past).
pub fn secs_in(d: i64) -> At {
    At::new(crate::common::secs() + d)
}

/// The seconds from the epoch now.
pub fn secs_now() -> i64 {
    crate::common::secs()
}

// The host chain: the served adapter host of 10.5 over its own sockets.

/// What the site of one call does when the caller opens it.
#[derive(Clone, Debug)]
pub struct Turn {
    /// The method the request asks.
    pub method: &'static str,
    /// The path it asks.
    pub path: &'static str,
    /// The headers of the adapter's own it asks with.
    pub headers: Vec<(String, String)>,
    /// The body it asks with.
    pub body: Option<Vec<u8>>,
    /// The class the call runs in.
    pub credential: Credential,
    /// The writes the call may make.
    pub writes: u32,
    /// The routes the call opens.
    pub routes: Vec<Route>,
    /// The caps of the call's gate.
    pub limits: Limits,
}

impl Default for Turn {
    fn default() -> Turn {
        Turn {
            method: "GET",
            path: "/items",
            headers: Vec::new(),
            body: None,
            credential: Credential::Factory,
            writes: 0,
            routes: vec![read_route()],
            limits: Limits::default(),
        }
    }
}

/// What one call of the rig saw: how the gate ended its request.
#[derive(Clone, Debug)]
pub struct Look {
    pub sent: Result<(), Error>,
    pub decision: Option<Decision>,
}

/// The site of the rig's connections: every port open asks one request
/// through a gate over the host's own upstream client, on the
/// connection's desk, as a pass of the host would.
struct Probe {
    fake: Arc<FakeSite>,
    desk: Desk,
    log: Arc<Mutex<Vec<Look>>>,
    turns: Arc<Mutex<VecDeque<Turn>>>,
    upstream: Option<Upstream>,
    instance: String,
}

impl Probe {
    fn look(&self) -> p::Got<()> {
        let turn = self
            .turns
            .lock()
            .expect("one lock")
            .pop_front()
            .unwrap_or_default();
        let up = self
            .upstream
            .clone()
            .expect("the rig carries the upstream client");
        let grant = Grant::new(vec![api_origin()], &[], &[]).expect("the grant is kept");
        let mut gate = Gate::new(
            "github",
            &self.instance,
            Some("acme/widgets"),
            grant,
            turn.limits,
            up,
            self.desk.clone(),
        );
        gate.begin(
            Call {
                method: "tickets.list".to_string(),
                credential: turn.credential,
                routes: turn.routes.clone(),
                writes: turn.writes,
            },
            Instant::now() + Duration::from_secs(30),
            None,
        )
        .expect("the call begins");
        let sent = gate
            .request(Outbound {
                origin: "api".to_string(),
                method: turn.method.to_string(),
                path: turn.path.to_string(),
                args: Vec::new(),
                query: Vec::new(),
                headers: turn.headers.clone(),
                body: turn.body.clone(),
            })
            .map(|_| ());
        let decision = gate.records().last().map(|r| r.decision);
        gate.end();
        self.log
            .lock()
            .expect("one lock")
            .push(Look { sent, decision });
        Ok(())
    }
}

impl Site for Probe {
    fn realms(&self) -> &[p::Realm] {
        self.fake.realms()
    }
    fn tickets(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Tickets + Send>> {
        self.look()?;
        self.fake.tickets(by, c)
    }
    fn ticket_writes(
        &self,
        by: &p::Actor,
        c: p::Caller,
    ) -> p::Got<Box<dyn p::TicketWrites + Send>> {
        self.look()?;
        self.fake.ticket_writes(by, c)
    }
    fn blueprints(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Blueprints + Send>> {
        self.fake.blueprints(by, c)
    }
    fn blueprint_writes(
        &self,
        by: &p::Actor,
        c: p::Caller,
    ) -> p::Got<Box<dyn p::BlueprintWrites + Send>> {
        self.look()?;
        self.fake.blueprint_writes(by, c)
    }
    fn code_host(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::CodeHost + Send>> {
        self.fake.code_host(by, c)
    }
    fn code_host_writes(
        &self,
        by: &p::Actor,
        c: p::Caller,
    ) -> p::Got<Box<dyn p::CodeHostWrites + Send>> {
        self.look()?;
        self.fake.code_host_writes(by, c)
    }
    fn identity(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Identity + Send>> {
        self.look()?;
        self.fake.identity(by, c)
    }
    fn board(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Board + Send>> {
        self.fake.board(by, c)
    }
    fn meter(&self) -> Vec<p::MeterRow> {
        self.fake.meter()
    }
    fn mark_name(&self, mark: &p::Mark) -> String {
        self.fake.mark_name(mark)
    }
    fn read_names(&self, text: &str) -> p::Got<Vec<p::Named>> {
        self.fake.read_names(text)
    }
    fn read_page(&self, page: &p::SitePage) -> p::Got<Option<p::WebLink>> {
        self.fake.read_page(page)
    }
    fn until(&self, _until: At) -> Arc<dyn Site> {
        unreachable!("the kit's callers set no deadline")
    }
}

/// The adapter host of a law: its five sockets served, its upstream
/// client the kit's own, and the turns of its probe's calls in order.
pub struct Rig {
    pub sock: Temp,
    log: Arc<Mutex<Vec<Look>>>,
    turns: Arc<Mutex<VecDeque<Turn>>>,
}

impl Rig {
    /// The host of instance `instance`, sending through `upstream`.
    pub fn start(instance: &str, upstream: Option<Upstream>) -> Rig {
        let sock = temp();
        let mut cfg: Config = test_config(instance, &sock, sock.join("absent.wasm"));
        cfg.upstream = upstream.clone();
        let fake = Arc::new(FakeSite::new(&World::same_item()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let turns = Arc::new(Mutex::new(VecDeque::new()));
        let make = {
            let (log, turns, upstream, instance) = (
                log.clone(),
                turns.clone(),
                upstream.clone(),
                instance.to_string(),
            );
            move |desk: &Desk| {
                Arc::new(Probe {
                    fake: fake.clone(),
                    desk: desk.clone(),
                    log: log.clone(),
                    turns: turns.clone(),
                    upstream: upstream.clone(),
                    instance: instance.clone(),
                }) as Arc<dyn Site>
            }
        };
        let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
        Rig { sock, log, turns }
    }

    /// The caller's side of `socket`, as core and the plugin gate hold
    /// theirs.
    pub fn connect(&self, socket: Socket) -> Connection {
        Connection::connect(&self.sock, socket).expect("the socket answers")
    }

    /// The next call's turn.
    pub fn turn(&self, turn: Turn) {
        self.turns.lock().expect("one lock").push_back(turn);
    }

    /// What the calls saw, oldest first.
    pub fn looks(&self) -> Vec<Look> {
        self.log.lock().expect("one lock").clone()
    }
}

/// Forms `request` for `instance` in the set the gates of this process
/// share, before a law presents it in an open: the gate holds every
/// stamp to the instance that formed it, so the instance that presents
/// a stamped call forms its id first, held for a lifetime inside the
/// rig call's own deadline.
pub fn form(instance: &str, request: [u8; 16]) {
    tehas_adapter_api::http::held::Held::shared().form(
        instance,
        request,
        Instant::now() + Duration::from_secs(30),
    );
}

/// The stamp entries of an open frame: the request id, and the
/// addresses read for the upstream's name.
pub fn stamp_entries(request: Option<[u8; 16]>) -> Vec<(&'static str, Item)> {
    let mut entries = Vec::new();
    if let Some(id) = request {
        entries.push(("request", Item::Bytes(id.to_vec())));
    }
    entries.push((
        "resolved",
        Item::Map(vec![(
            NAME.to_string(),
            Item::List(vec![Item::Text("127.0.0.1".to_string())]),
        )]),
    ));
    entries
}

/// One `open` of `port` on `conn`, with these stamp entries.
pub fn open(conn: &mut Connection, port: Port, stamp: Vec<(&str, Item)>) -> End {
    let by = tehas_adapter_api::typed::encode(&full()).expect("the actor encodes");
    let mut args = vec![
        ("by".to_string(), by),
        ("caller".to_string(), Item::Text(C.as_str().to_string())),
    ];
    args.extend(stamp.into_iter().map(|(k, v)| (k.to_string(), v)));
    conn.call(port, "open", args, None, None, &mut |_| None)
        .expect("the call is answered")
}

/// The actor of the full scope, as the laws ask their ports.
pub fn full_actor() -> Actor {
    Actor::Ours(Scope::Full)
}

/// The caller id the kit's opens name.
pub fn caller() -> Caller {
    C
}
