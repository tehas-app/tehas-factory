//! The laws of the tokens a caller lends the adapter host (plugin spec
//! 10.4, tehas-factory #3338), over the host's own sockets and accept
//! loop: a token reaches the host as a handle with its expiry on each
//! port call, it is renewed only inside that call and over that caller's
//! own socket, and it is gone when the call ends, so a later use is
//! refused with nothing sent.
//!
//! The site the host serves here is a probe over the ports' fake: as a
//! handle opens, it asks the connection's desk for the call's token, and
//! makes one request through the gate the adapter's `http` import is, on
//! a wire of the laws' own, as the host's data does for a component.

pub mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

use tehas_adapter::host;
use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Host as _, Outbound};
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route};
use tehas_adapter_api::http::wire::{Fault, Incoming, Keys, Outgoing, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::operator;
use tehas_adapter_api::site::{AdapterSite, Keyring};
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, At, Secret, Site, Token};

use common::{full, secs, temp, test_config, C};

/// What the probe saw in one `open`, the port call it ran in.
#[derive(Clone, Debug, Default)]
struct Saw {
    /// The call's token, by secret and expiry, as the desk gave it.
    token: Option<(String, i64)>,
    /// What another connection's desk gave, asked from this call.
    foreign: Option<String>,
    /// The gate's answer to its one request.
    sent: Option<Result<(), Error>>,
    /// The credential of each request the wire saw.
    wire: Vec<Option<String>>,
}

/// A wire that answers every request, and keeps the credential each
/// carried.
#[derive(Default)]
struct Rec(Vec<Option<String>>);

impl Wire for Rec {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.0
            .push(out.credential.map(|t| t.secret.expose().to_string()));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })
    }
}

/// The probe of one connection: the fake's ports, and the desk the host
/// made for the connection.
struct Probe {
    fake: Arc<FakeSite>,
    desk: Desk,
    log: Arc<Mutex<Vec<Saw>>>,
    /// Another connection's desk, asked from inside this one's calls.
    foreign: Option<Desk>,
    /// Where the probe waits mid-call, twice, while the law looks on.
    hold: Option<Arc<Barrier>>,
}

fn route() -> Route {
    Route {
        origin: "up".to_string(),
        method: "GET".to_string(),
        path: "/items".to_string(),
        vars: Vec::new(),
        query: Vec::new(),
        body: None,
        write: false,
        idempotent: true,
    }
}

impl Probe {
    fn look(&self) {
        let secret = |t: Token| t.secret.expose().to_string();
        let mut desk = self.desk.clone();
        let token = desk
            .factory("tickets.open")
            .map(|t| (t.secret.expose().to_string(), t.until.secs()));
        let foreign = self
            .foreign
            .clone()
            .and_then(|mut d| d.factory("tickets.open"))
            .map(secret);
        let origin = Origin::new("up", "https://up.example", true, &["GET"], Body::None)
            .expect("the origin is exact");
        let grant = Grant::new(vec![origin], &[], &[]).expect("the grant is kept");
        let mut gate = Gate::new(
            "p",
            "i",
            grant,
            Limits::default(),
            Rec::default(),
            self.desk.clone(),
        );
        let call = Call {
            method: "tickets.open".to_string(),
            credential: Credential::Factory,
            routes: vec![route()],
            writes: 0,
        };
        gate.begin(call, Instant::now() + Duration::from_secs(30), None)
            .expect("the call begins");
        let sent = gate
            .request(Outbound {
                origin: "up".to_string(),
                method: "GET".to_string(),
                path: "/items".to_string(),
                args: Vec::new(),
                query: Vec::new(),
                headers: Vec::new(),
                body: None,
            })
            .map(|_| ());
        gate.end();
        self.log.lock().expect("one lock").push(Saw {
            token,
            foreign,
            sent: Some(sent),
            wire: gate.wire().0.clone(),
        });
        if let Some(hold) = &self.hold {
            hold.wait();
            hold.wait();
        }
    }
}

impl Site for Probe {
    fn realms(&self) -> &[p::Realm] {
        self.fake.realms()
    }
    fn tickets(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Tickets + Send>> {
        self.look();
        self.fake.tickets(by, c)
    }
    fn ticket_writes(
        &self,
        by: &p::Actor,
        c: p::Caller,
    ) -> p::Got<Box<dyn p::TicketWrites + Send>> {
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
        self.fake.code_host_writes(by, c)
    }
    fn identity(&self, by: &p::Actor, c: p::Caller) -> p::Got<Box<dyn p::Identity + Send>> {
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
    fn until(&self, _until: At) -> Arc<dyn Site> {
        // The laws' calls carry no deadline; a view would be a probe
        // without the connection's desk.
        unreachable!("the laws' callers set no deadline")
    }
}

/// A keyring that lends its tokens in order, then none, and counts what
/// it was asked.
struct Lends {
    tokens: Mutex<Vec<(&'static str, i64)>>,
    asked: AtomicU32,
}

impl Lends {
    fn of(tokens: &[(&'static str, i64)]) -> Arc<Lends> {
        Arc::new(Lends {
            tokens: Mutex::new(tokens.to_vec()),
            asked: AtomicU32::new(0),
        })
    }

    fn asked(&self) -> u32 {
        self.asked.load(Ordering::Relaxed)
    }
}

impl Keyring for Lends {
    fn lend(&self) -> Option<Token> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let mut tokens = self.tokens.lock().expect("one lock");
        (!tokens.is_empty()).then(|| {
            let (secret, until) = tokens.remove(0);
            Token::new(Secret::new(secret), At::new(until))
        })
    }
}

/// The host of a law: its sockets served from probes, one per connection
/// in the order they connect, the first held mid-call where `hold` is
/// given, and each later one asking the first's desk.
struct Rig {
    sock: common::Temp,
    log: Arc<Mutex<Vec<Saw>>>,
    desks: Arc<Mutex<Vec<Desk>>>,
}

impl Rig {
    fn start(hold: Option<Arc<Barrier>>) -> Rig {
        let sock = temp();
        let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
        let fake = Arc::new(FakeSite::new(&World::same_item()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let desks: Arc<Mutex<Vec<Desk>>> = Arc::new(Mutex::new(Vec::new()));
        let make = {
            let (log, desks) = (log.clone(), desks.clone());
            move |desk: &Desk| {
                let mut known = desks.lock().expect("one lock");
                let first = known.is_empty();
                let probe = Probe {
                    fake: fake.clone(),
                    desk: desk.clone(),
                    log: log.clone(),
                    foreign: known.first().cloned(),
                    hold: hold.clone().filter(|_| first),
                };
                known.push(desk.clone());
                Arc::new(probe) as Arc<dyn Site>
            }
        };
        let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
        Rig { sock, log, desks }
    }

    fn caller(&self, socket: Socket, keys: &Arc<Lends>) -> AdapterSite {
        AdapterSite::connect_lending(&self.sock, socket, keys.clone() as Arc<dyn Keyring>)
            .expect("the caller connects")
    }

    fn saw(&self) -> Vec<Saw> {
        self.log.lock().expect("one lock").clone()
    }

    fn desk(&self, n: usize) -> Desk {
        self.desks.lock().expect("one lock")[n].clone()
    }
}

fn opens(site: &dyn Site) {
    site.tickets(&full(), C).expect("the handle opens");
}

#[test]
fn a_token_reaches_the_host_as_a_handle_with_its_expiry_on_each_port_call() {
    let rig = Rig::start(None);
    let now = secs();
    let keys = Lends::of(&[("tok-1", now + 3600), ("tok-2", now + 3700)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw.len(), 2);
    assert_eq!(saw[0].token, Some(("tok-1".to_string(), now + 3600)));
    assert_eq!(saw[1].token, Some(("tok-2".to_string(), now + 3700)));
    assert_eq!(saw[0].wire, [Some("tok-1".to_string())]);
    assert_eq!(saw[1].wire, [Some("tok-2".to_string())]);
    // A caller that lends nothing: the call has no token, and the gate
    // sends nothing that needs one.
    let bare = operator::site_at(&rig.sock, Socket::Cycle);
    opens(bare.as_ref());
    let saw = rig.saw();
    assert_eq!(saw[2].token, None);
    assert_eq!(saw[2].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[2].wire.is_empty());
}

#[test]
fn a_token_near_its_end_is_renewed_inside_its_call_over_its_callers_socket() {
    let rig = Rig::start(None);
    let now = secs();
    let keys = Lends::of(&[("short", now + 120), ("fresh", now + 3600)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[0].token, Some(("fresh".to_string(), now + 3600)));
    assert_eq!(saw[0].wire, [Some("fresh".to_string())]);
    assert_eq!(keys.asked(), 2, "lent once, renewed once");
    // A renewal the caller refuses leaves the call without a token: the
    // short one is not sent.
    let keys = Lends::of(&[("short", now + 120)]);
    let caller = rig.caller(Socket::Console, &keys);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[1].token, None);
    assert_eq!(saw[1].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[1].wire.is_empty(), "nothing went with the short token");
}

#[test]
fn renewal_outside_a_live_call_is_refused_and_asks_the_caller_nothing() {
    let rig = Rig::start(None);
    let now = secs();
    let keys = Lends::of(&[
        ("tok-1", now + 120),
        ("tok-2", now + 3600),
        ("tok-3", now + 3600),
    ]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    let asked = keys.asked();
    let mut desk = rig.desk(0);
    assert!(
        desk.factory("tickets.open").is_none(),
        "no call is in flight, so no token and no renewal"
    );
    assert_eq!(keys.asked(), asked, "the caller was asked nothing");
    // The connection is in step: its next call lends and is seen.
    opens(&caller);
    assert_eq!(rig.saw()[1].token, Some(("tok-3".to_string(), now + 3600)));
}

#[test]
fn renewal_over_another_callers_socket_is_refused() {
    let hold = Arc::new(Barrier::new(2));
    let rig = Rig::start(Some(hold.clone()));
    let now = secs();
    let dispatch = Lends::of(&[("d-1", now + 3600)]);
    let mcp = Lends::of(&[("m-1", now + 3600)]);
    let first = rig.caller(Socket::Dispatch, &dispatch);
    let second = rig.caller(Socket::Mcp, &mcp);
    let held = std::thread::spawn(move || opens(&first));
    // The dispatcher's call is in flight, its token live on its desk.
    hold.wait();
    opens(&second);
    hold.wait();
    held.join().expect("the held call ends");
    let saw = rig.saw();
    assert_eq!(saw[0].token, Some(("d-1".to_string(), now + 3600)));
    assert_eq!(saw[1].token, Some(("m-1".to_string(), now + 3600)));
    assert_eq!(
        saw[1].foreign, None,
        "the MCP server's call gets nothing of the dispatcher's"
    );
    assert_eq!(dispatch.asked(), 1, "the dispatcher was asked nothing more");
}

#[test]
fn the_handle_is_gone_when_its_call_ends_and_a_later_use_sends_nothing() {
    let rig = Rig::start(None);
    let now = secs();
    let keys = Lends::of(&[("tok-1", now + 3600)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    assert_eq!(rig.saw()[0].wire, [Some("tok-1".to_string())]);
    let mut desk = rig.desk(0);
    assert!(desk.factory("tickets.open").is_none(), "the handle is gone");
    assert!(!desk.secret_in(b"tok-1"), "the desk holds nothing of it");
    // The next call lends nothing: the old handle is not used for it.
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[1].token, None);
    assert_eq!(saw[1].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[1].wire.is_empty(), "nothing was sent");
}
