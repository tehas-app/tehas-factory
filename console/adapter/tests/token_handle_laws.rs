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

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::{Duration, Instant};

use tehas_adapter::host;
use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Host as _, Outbound, Rule};
use tehas_adapter_api::bindings::tehas::adapter::outcome::Sent as WSent;
use tehas_adapter_api::frame::{self, Body as Payload, Frame, Item, Kind};
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route};
use tehas_adapter_api::http::wire::{Cause, Fault, Incoming, Keys, Outgoing, Stamp, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::operator;
use tehas_adapter_api::site::{AdapterSite, Lender};
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, At, Secret, Site, Token};

use common::{full, secs, temp, test_config, C};

/// A gate's answer to one request, and the credentials its wire saw
/// for it.
type Asked = (Result<(), Error>, Vec<Option<String>>);

/// A gate kept begun past its call, asked once more when it is run.
type Stale = Box<dyn FnOnce() -> Asked + Send>;

/// What the desk gave, and what the last call's gate sent, once the
/// connection ended, on the thread that served it.
type Gone = (Option<String>, Option<Asked>);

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
    /// How long the gate took over its one request.
    took: Option<Duration>,
    /// The answer of the last call's gate, still begun, asked once more
    /// from inside this call, and the credentials its wire saw for it.
    stale: Option<Asked>,
    /// The answer to a second request of the call, after the shape's
    /// pause.
    again: Option<Asked>,
}

/// Keys over a desk that answer the gate's two questions and nothing
/// more: what another program's keys over a desk may be.
struct Wrap(Desk);

impl Keys for Wrap {
    fn factory(&mut self, call: &str, by: Instant) -> Option<Token> {
        self.0.factory(call, by)
    }
    fn secret_in(&self, bytes: &[u8]) -> bool {
        self.0.secret_in(bytes)
    }
    fn longest_secret(&self) -> usize {
        self.0.longest_secret()
    }
    fn stamp(&self) -> Stamp {
        self.0.stamp()
    }
    fn failed(&mut self, cause: Cause) {
        self.0.failed(cause);
    }
}

/// A wire that answers every request with `body`, and keeps the
/// credential each carried.
struct Rec {
    seen: Vec<Option<String>>,
    body: Vec<u8>,
}

impl Wire for Rec {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.seen
            .push(out.credential.map(|t| t.secret.expose().to_string()));
        Ok(Incoming {
            status: 200,
            headers: Vec::new(),
            body: self.body.clone(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        false
    }
}

/// What the probes of a law do in each call.
#[derive(Clone)]
struct Shape {
    /// Where the first connection's probe waits, twice, as its call
    /// begins, while the law looks on.
    hold: Option<Arc<Barrier>>,
    /// The time the gate's call has from its begin.
    deadline: Duration,
    /// Whether the probe asks the desk for the call's token itself
    /// before the gate does.
    peek: bool,
    /// Whether the probe only asks the desk, with no time left.
    spent: bool,
    /// Whether each call leaves its gate begun, for the next call to ask
    /// through it first.
    stale: bool,
    /// The body of every answer the wire gives.
    answer: &'static [u8],
    /// Whether the gate's keys are a `Wrap` over the desk.
    wrap: bool,
    /// The pause before a second request of the same call, if any.
    again: Option<Duration>,
}

impl Default for Shape {
    fn default() -> Shape {
        Shape {
            hold: None,
            deadline: Duration::from_secs(30),
            peek: true,
            spent: false,
            stale: false,
            answer: b"",
            wrap: false,
            again: None,
        }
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
    shape: Shape,
    /// The last call's gate, where the shape keeps it begun.
    kept: Mutex<Option<Stale>>,
    /// What the desk gave and the last call's gate sent when the probe
    /// went, after its connection ended, on the thread that served it.
    gone: Arc<Mutex<Vec<Gone>>>,
}

impl Drop for Probe {
    fn drop(&mut self) {
        let left = self
            .desk
            .factory("tickets.open", Instant::now() + Duration::from_secs(30))
            .map(|t| t.secret.expose().to_string());
        let stale = self.kept.lock().expect("one lock").take().map(|ask| ask());
        self.gone.lock().expect("one lock").push((left, stale));
    }
}

/// One request through `gate`, and the credentials its wire saw for it.
fn ask<K: Keys>(gate: &mut Gate<Rec, K>) -> Asked {
    let before = gate.wire().seen.len();
    let sent = gate.request(outbound()).map(|_| ());
    (sent, gate.wire().seen[before..].to_vec())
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
        persisted: None,
    }
}

fn outbound() -> Outbound {
    Outbound {
        origin: "up".to_string(),
        method: "GET".to_string(),
        path: "/items".to_string(),
        args: Vec::new(),
        query: Vec::new(),
        headers: Vec::new(),
        body: None,
    }
}

impl Probe {
    fn look(&self) {
        if let Some(hold) = &self.shape.hold {
            hold.wait();
            hold.wait();
        }
        let secret = |t: Token| t.secret.expose().to_string();
        let soon = || Instant::now() + Duration::from_secs(30);
        let mut desk = self.desk.clone();
        let read = |t: Token| (t.secret.expose().to_string(), t.until.secs());
        if self.shape.spent {
            let token = desk.factory("tickets.open", Instant::now()).map(read);
            self.log.lock().expect("one lock").push(Saw {
                token,
                ..Saw::default()
            });
            return;
        }
        let stale = self.kept.lock().expect("one lock").take().map(|ask| ask());
        let token = self
            .shape
            .peek
            .then(|| desk.factory("tickets.open", soon()))
            .flatten()
            .map(read);
        let foreign = self
            .foreign
            .clone()
            .and_then(|mut d| d.factory("tickets.open", soon()))
            .map(secret);
        let (sent, took, wire, again) = if self.shape.wrap {
            self.run(Wrap(self.desk.clone()))
        } else {
            self.run(self.desk.clone())
        };
        self.log.lock().expect("one lock").push(Saw {
            token,
            foreign,
            sent: Some(sent),
            wire,
            took: Some(took),
            stale,
            again,
        });
    }

    /// The call's gate over `keys`: its one request, how long it took,
    /// what its wire saw, and the second request where the shape makes
    /// one. The gate is ended, or kept begun where the shape keeps it.
    fn run<K: Keys + Send + 'static>(
        &self,
        keys: K,
    ) -> (
        Result<(), Error>,
        Duration,
        Vec<Option<String>>,
        Option<Asked>,
    ) {
        let origin = Origin::new("up", "https://up.example", true, &["GET"], Body::None)
            .expect("the origin is exact");
        let grant = Grant::new(vec![origin], &[], &[]).expect("the grant is kept");
        let wire = Rec {
            seen: Vec::new(),
            body: self.shape.answer.to_vec(),
        };
        let mut gate = Gate::new("p", "i", None, grant, Limits::default(), wire, keys);
        let call = Call {
            method: "tickets.open".to_string(),
            credential: Credential::Factory,
            routes: vec![route()],
            writes: 0,
        };
        gate.begin(call, Instant::now() + self.shape.deadline, None)
            .expect("the call begins");
        let at = Instant::now();
        let sent = gate.request(outbound()).map(|_| ());
        let took = at.elapsed();
        let wire = gate.wire().seen.clone();
        let again = self.shape.again.map(|pause| {
            std::thread::sleep(pause);
            ask(&mut gate)
        });
        if self.shape.stale {
            let stale: Stale = Box::new(move || ask(&mut gate));
            *self.kept.lock().expect("one lock") = Some(stale);
        } else {
            gate.end();
        }
        (sent, took, wire, again)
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
        // A call that opens no handle: a law may make many on one
        // connection.
        self.look();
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
        // The laws' calls carry no deadline; a view would be a probe
        // without the connection's desk.
        unreachable!("the laws' callers set no deadline")
    }
}

/// A lender that lends its tokens in order, then none, and counts what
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

impl Lender for Lends {
    fn lend(&self) -> Option<Token> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let mut tokens = self.tokens.lock().expect("one lock");
        (!tokens.is_empty()).then(|| {
            let (secret, until) = tokens.remove(0);
            Token::new(Secret::new(secret), At::new(until))
        })
    }
}

/// The host of a law: its sockets served from probes of `shape`, one per
/// connection in the order they connect, the first held where the shape
/// holds, and each later one asking the first's desk.
struct Rig {
    sock: common::Temp,
    log: Arc<Mutex<Vec<Saw>>>,
    desks: Arc<Mutex<Vec<Desk>>>,
    gone: Arc<Mutex<Vec<Gone>>>,
}

impl Rig {
    fn start() -> Rig {
        Rig::with(Shape::default())
    }

    fn with(shape: Shape) -> Rig {
        let sock = temp();
        let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
        let fake = Arc::new(FakeSite::new(&World::same_item()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let desks: Arc<Mutex<Vec<Desk>>> = Arc::new(Mutex::new(Vec::new()));
        let gone = Arc::new(Mutex::new(Vec::new()));
        let make = {
            let (log, desks, gone) = (log.clone(), desks.clone(), gone.clone());
            move |desk: &Desk| {
                let mut known = desks.lock().expect("one lock");
                let first = known.is_empty();
                let probe = Probe {
                    fake: fake.clone(),
                    desk: desk.clone(),
                    log: log.clone(),
                    foreign: known.first().cloned(),
                    shape: Shape {
                        hold: shape.hold.clone().filter(|_| first),
                        ..shape.clone()
                    },
                    kept: Mutex::new(None),
                    gone: gone.clone(),
                };
                known.push(desk.clone());
                Arc::new(probe) as Arc<dyn Site>
            }
        };
        let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
        Rig {
            sock,
            log,
            desks,
            gone,
        }
    }

    fn caller(&self, socket: Socket, keys: &Arc<Lends>) -> AdapterSite {
        AdapterSite::connect_lending(
            &self.sock,
            socket,
            Ok(None),
            keys.clone() as Arc<dyn Lender>,
        )
        .expect("the caller connects")
    }

    fn saw(&self) -> Vec<Saw> {
        self.log.lock().expect("one lock").clone()
    }

    fn desk(&self, n: usize) -> Desk {
        self.desks.lock().expect("one lock")[n].clone()
    }

    /// What the probes saw as they went, once `n` of them went.
    fn gone(&self, n: usize) -> Vec<Gone> {
        let at = Instant::now();
        while self.gone.lock().expect("one lock").len() < n && at.elapsed() < Duration::from_secs(5)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        self.gone.lock().expect("one lock").clone()
    }
}

fn opens(site: &dyn Site) {
    site.tickets(&full(), C).expect("the handle opens");
}

#[test]
fn a_token_reaches_the_host_as_a_handle_with_its_expiry_on_each_port_call() {
    let rig = Rig::start();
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
    let bare = operator::site_at(&rig.sock, Socket::Cycle, Ok(None));
    opens(bare.as_ref());
    let saw = rig.saw();
    assert_eq!(saw[2].token, None);
    assert_eq!(saw[2].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[2].wire.is_empty());
}

#[test]
fn a_token_near_its_end_is_renewed_inside_its_call_over_its_callers_socket() {
    let rig = Rig::start();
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
    let rig = Rig::start();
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
        desk.factory("tickets.open", Instant::now() + Duration::from_secs(30))
            .is_none(),
        "no call is in flight, so no token and no renewal"
    );
    assert_eq!(keys.asked(), asked, "the caller was asked nothing");
    // The connection is in step: its next call lends and is seen.
    opens(&caller);
    assert_eq!(rig.saw()[1].token, Some(("tok-3".to_string(), now + 3600)));
    // After the connection ends, on the very thread that served it, the
    // desk has nothing to give either.
    let asked = keys.asked();
    drop(caller);
    assert_eq!(rig.gone(1), [(None, None)]);
    assert_eq!(keys.asked(), asked, "and asked the caller nothing");
}

#[test]
fn renewal_over_another_callers_socket_is_refused() {
    let hold = Arc::new(Barrier::new(2));
    let rig = Rig::with(Shape {
        hold: Some(hold.clone()),
        ..Shape::default()
    });
    let now = secs();
    // The dispatcher's token is short: a renewal of it is due, and its
    // lender has a second one to give.
    let dispatch = Lends::of(&[("d-1", now + 120), ("d-2", now + 3600)]);
    let mcp = Lends::of(&[("m-1", now + 3600)]);
    let first = rig.caller(Socket::Dispatch, &dispatch);
    let second = rig.caller(Socket::Mcp, &mcp);
    let held = std::thread::spawn(move || opens(&first));
    // The dispatcher's call is in flight, its short token live on its
    // desk and not yet renewed.
    hold.wait();
    opens(&second);
    // A renewal question on the dispatcher's socket is answered from its
    // lender for the handle of its call in flight, which is the one the
    // dispatcher's desk would ask of: a question that reached it would
    // have lent d-2.
    assert_eq!(
        dispatch.asked(),
        1,
        "no renewal question reached the dispatcher"
    );
    hold.wait();
    held.join().expect("the held call ends");
    let saw = rig.saw();
    assert_eq!(saw[0].token, Some(("m-1".to_string(), now + 3600)));
    assert_eq!(
        saw[0].foreign, None,
        "the MCP server's call gets nothing of the dispatcher's"
    );
    // The dispatcher's own call renews over its own socket.
    assert_eq!(saw[1].token, Some(("d-2".to_string(), now + 3600)));
    assert_eq!(dispatch.asked(), 2);
}

#[test]
fn the_handle_is_gone_when_its_call_ends_and_a_later_use_sends_nothing() {
    // Each call leaves its gate begun: the gate a call used is asked once
    // more from inside the next call, and the last one's once the
    // connection ended, on the thread that serves both.
    let rig = Rig::with(Shape {
        stale: true,
        ..Shape::default()
    });
    let now = secs();
    let keys = Lends::of(&[("tok-1", now + 3600), ("tok-2", now + 3600)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    assert_eq!(rig.saw()[0].wire, [Some("tok-1".to_string())]);
    // The next call lends tok-2: the old handle is not used for it,
    // neither by the desk nor by the gate that held it.
    opens(&caller);
    let saw = rig.saw();
    let tok1 = Some("tok-1".to_string());
    assert_eq!(saw[1].token, Some(("tok-2".to_string(), now + 3600)));
    let stale = saw[1].stale.clone().expect("the old gate was asked");
    assert!(
        !stale.1.contains(&tok1),
        "the old gate sent tok-1: {stale:?}"
    );
    assert_eq!(saw[1].wire, [Some("tok-2".to_string())]);
    // Once the connection ended the desk gives nothing, and the last
    // call's gate sends nothing: the handle was dropped as its call
    // ended.
    drop(caller);
    assert_eq!(
        rig.gone(1),
        [(None, Some((Err(Error::Unavailable(WSent::No)), Vec::new())))]
    );
    // The token's secret is still watched for while it is valid.
    assert!(rig.desk(0).secret_in(b"tok-1"));
}

#[test]
fn keys_over_the_desk_that_answer_only_its_two_questions_send_nothing_from_a_stale_gate() {
    // The gate's keys forward the token and the watch to the desk, and
    // nothing else: the gate keeps no token of its own past the request.
    let rig = Rig::with(Shape {
        stale: true,
        wrap: true,
        ..Shape::default()
    });
    let now = secs();
    let keys = Lends::of(&[("tok-1", now + 3600)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    assert_eq!(rig.saw()[0].wire, [Some("tok-1".to_string())]);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(
        saw[1].stale,
        Some((Err(Error::Unavailable(WSent::No)), Vec::new())),
        "the gate of the ended call sends nothing"
    );
    assert!(saw[1].wire.is_empty(), "nothing was sent");
}

#[test]
fn a_full_watch_set_lends_nothing_rather_than_forget_a_valid_token() {
    // 65 calls on one connection, each lending a token of its own, all
    // valid for an hour.
    let rig = Rig::start();
    let now = secs();
    let mut raw = Raw::connect(&rig);
    for n in 0..65 {
        let token = handle(n, &format!("watched-{n:02}"), now + 3600);
        raw.meter(token);
        let end = raw.recv().expect("the call is answered");
        assert_eq!(end.kind, Kind::End);
    }
    let saw = rig.saw();
    assert_eq!(saw[63].wire, [Some("watched-63".to_string())]);
    // Every token lent before is still valid and watched for: the 65th
    // is not taken, and nothing that needs it is sent.
    assert_eq!(saw[64].token, None);
    assert_eq!(saw[64].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[64].wire.is_empty());
    assert!(rig.desk(0).secret_in(b"watched-00"));
}

#[test]
fn a_renewal_taken_at_the_window_does_not_serve_a_later_request_of_its_call() {
    // The renewal brings a token with the window and one second left: a
    // few seconds on, in the same call, it no longer clears, and the call
    // has had its renewal.
    let rig = Rig::with(Shape {
        again: Some(Duration::from_secs(3)),
        ..Shape::default()
    });
    let now = secs();
    let keys = Lends::of(&[
        ("short", now + 120),
        ("edge", now + 541),
        ("third", now + 3600),
    ]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[0].wire, [Some("edge".to_string())]);
    assert_eq!(
        saw[0].again,
        Some((Err(Error::Unavailable(WSent::No)), Vec::new())),
        "nothing went on the second request"
    );
    assert_eq!(keys.asked(), 2, "lent once, renewed once");
}

#[test]
fn a_renewal_that_does_not_clear_the_renewal_window_is_refused_and_asked_once() {
    let rig = Rig::start();
    let now = secs();
    let keys = Lends::of(&[
        ("short", now + 120),
        ("still-short", now + 300),
        ("spare", now + 3600),
    ]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[0].token, None, "a token that is due again is no token");
    assert_eq!(saw[0].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[0].wire.is_empty());
    assert_eq!(keys.asked(), 2, "lent once, asked to renew once");
}

#[test]
fn an_answer_carrying_the_token_a_renewal_replaced_is_refused() {
    let rig = Rig::with(Shape {
        answer: b"{\"leak\":\"old-secret-1\"}",
        ..Shape::default()
    });
    let now = secs();
    let keys = Lends::of(&[("old-secret-1", now + 120), ("new-secret-2", now + 3600)]);
    let caller = rig.caller(Socket::Dispatch, &keys);
    opens(&caller);
    let saw = rig.saw();
    assert_eq!(saw[0].wire, [Some("new-secret-2".to_string())]);
    assert_eq!(
        saw[0].sent,
        Some(Err(Error::RefusedAfterSend(Rule::Secret))),
        "the replaced token is watched for as the live one is"
    );
}

/// A caller written by hand, frame by frame: what a caller that breaks
/// the profile sends.
struct Raw {
    stream: UnixStream,
    seq: u64,
}

impl Raw {
    fn connect(rig: &Rig) -> Raw {
        let stream = UnixStream::connect(rig.sock.join(Socket::Dispatch.name()))
            .expect("the socket answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .expect("a clock on the read");
        Raw { stream, seq: 0 }
    }

    fn send(&mut self, kind: Kind, call: u64, body: Payload) {
        let bytes = self.encode(kind, call, body);
        self.stream.write_all(&bytes).expect("the frame goes");
    }

    /// The next frame's bytes, numbered in turn.
    fn encode(&mut self, kind: Kind, call: u64, body: Payload) -> Vec<u8> {
        let frame = Frame {
            v: frame::PROTOCOL_V,
            seq: self.seq,
            call,
            kind,
            body,
        };
        self.seq += 1;
        frame::encode(&frame)
    }

    /// The next frame, or None where the host closed the connection.
    fn recv(&mut self) -> Option<Frame> {
        let mut head = [0u8; 4];
        self.stream.read_exact(&mut head).ok()?;
        let len = u32::from_be_bytes(head) as usize;
        let mut buffer = vec![0u8; 4 + len];
        buffer[..4].copy_from_slice(&head);
        self.stream.read_exact(&mut buffer[4..]).ok()?;
        frame::decode(&buffer).ok()
    }

    /// The site's `meter`, lending `token`: a call that opens no handle.
    fn meter(&mut self, token: Item) {
        self.send(
            Kind::Call,
            0,
            Payload::map(vec![
                ("port".to_string(), Item::Text("site".to_string())),
                ("method".to_string(), Item::Text("meter".to_string())),
                ("token".to_string(), token),
            ]),
        );
    }

    /// An `open` of the tickets port lending `token`.
    fn open(&mut self, token: Item) {
        let by = tehas_adapter_api::typed::encode(&full()).expect("the actor encodes");
        self.send(
            Kind::Call,
            0,
            Payload::map(vec![
                ("port".to_string(), Item::Text("tickets".to_string())),
                ("method".to_string(), Item::Text("open".to_string())),
                ("by".to_string(), by),
                ("caller".to_string(), Item::Text(C.as_str().to_string())),
                ("token".to_string(), token),
            ]),
        );
    }
}

fn handle(id: i64, secret: &str, until: i64) -> Item {
    Item::Map(vec![
        ("id".to_string(), Item::Int(id)),
        ("secret".to_string(), Item::Text(secret.to_string())),
        ("until".to_string(), Item::Int(until)),
    ])
}

#[test]
fn a_token_that_does_not_read_refuses_its_call_before_anything_runs() {
    let rig = Rig::start();
    let mut raw = Raw::connect(&rig);
    raw.open(Item::Map(vec![(
        "id".to_string(),
        Item::Text("one".to_string()),
    )]));
    let end = raw.recv().expect("the call is answered");
    assert_eq!(end.kind, Kind::End);
    assert_eq!(end.body.text("outcome"), Some("refused"));
    assert_eq!(end.body.text("why"), Some("invalid"));
    assert!(rig.saw().is_empty(), "the site was never asked");
}

#[test]
fn a_renewal_answered_out_of_step_closes_the_connection_and_sends_nothing() {
    let rig = Rig::start();
    let mut raw = Raw::connect(&rig);
    raw.open(handle(0, "short", secs() + 120));
    let ask = raw.recv().expect("the host asks for a renewal");
    assert_eq!(ask.kind, Kind::Callback);
    assert_eq!(ask.body.text("why"), Some("token"));
    assert_eq!(ask.body.int("id"), Some(0));
    // An ack where the renewal's answer belongs.
    raw.send(Kind::Ack, 0, Payload::empty());
    assert!(
        raw.recv().is_none(),
        "the host closed, and answered nothing"
    );
    let saw = rig.saw();
    assert_eq!(saw[0].token, None);
    assert_eq!(saw[0].sent, Some(Err(Error::Unavailable(WSent::No))));
    assert!(saw[0].wire.is_empty(), "nothing went with the short token");
}

#[test]
fn a_renewal_answered_past_the_margin_sends_nothing_and_keeps_the_connection() {
    // The gate's call has 2.5 s: its request must leave within 1.5 s, the
    // one second margin kept. The caller answers the renewal after 3 s,
    // within the time a callback is given.
    let rig = Rig::with(Shape {
        deadline: Duration::from_millis(2500),
        peek: false,
        ..Shape::default()
    });
    let mut raw = Raw::connect(&rig);
    raw.open(handle(0, "short", secs() + 120));
    let ask = raw.recv().expect("the host asks for a renewal");
    assert_eq!(ask.kind, Kind::Callback);
    std::thread::sleep(Duration::from_secs(3));
    raw.send(
        Kind::Callback,
        0,
        Payload::item(handle(1, "fresh", secs() + 3600)),
    );
    let end = raw.recv().expect("the call is answered");
    assert_eq!(end.kind, Kind::End);
    let saw = rig.saw();
    assert_eq!(saw[0].sent, Some(Err(Error::Timeout(WSent::No))));
    assert!(saw[0].wire.is_empty(), "nothing left past the margin");
    let took = saw[0].took.expect("the gate was asked");
    assert!(
        took < Duration::from_millis(2500),
        "the renewal waited no longer than the request had: {took:?}"
    );
    // The late answer was read and put aside: the connection is in step.
    raw.open(handle(2, "next", secs() + 3600));
    let end = raw.recv().expect("the next call is answered");
    assert_eq!(end.kind, Kind::End);
    assert_eq!(rig.saw()[1].wire, [Some("next".to_string())]);
}

#[test]
fn a_renewal_answer_that_came_in_time_is_read_though_its_call_ends_after_it_was_due() {
    // The gate's call has 2.5 s; the caller answers the renewal after 3 s,
    // within the time a callback is given, and the call pages on until
    // about 6.5 s, past when that answer was due.
    let rig = Rig::with(Shape {
        deadline: Duration::from_millis(2500),
        peek: false,
        again: Some(Duration::from_secs(5)),
        ..Shape::default()
    });
    let mut raw = Raw::connect(&rig);
    let at = Instant::now();
    raw.open(handle(0, "short", secs() + 120));
    let ask = raw.recv().expect("the host asks for a renewal");
    assert_eq!(ask.kind, Kind::Callback);
    std::thread::sleep(Duration::from_secs(3));
    raw.send(
        Kind::Callback,
        0,
        Payload::item(handle(1, "fresh", secs() + 3600)),
    );
    let end = raw.recv().expect("the call is answered");
    assert_eq!(end.kind, Kind::End);
    assert!(at.elapsed() > Duration::from_secs(6), "{:?}", at.elapsed());
    let saw = rig.saw();
    assert_eq!(saw[0].sent, Some(Err(Error::Timeout(WSent::No))));
    assert!(saw[0].wire.is_empty(), "nothing left past the margin");
    assert_eq!(
        saw[0].again,
        Some((Err(Error::Timeout(WSent::No)), Vec::new())),
        "the call's time had gone: nothing left"
    );
    raw.open(handle(2, "next", secs() + 3600));
    let end = raw.recv().expect("the next call is answered");
    assert_eq!(end.kind, Kind::End);
    assert_eq!(rig.saw()[1].wire, [Some("next".to_string())]);
}

#[test]
fn a_renewal_answer_that_never_comes_closes_the_connection_with_no_end() {
    // The gate's call has 2.5 s; the caller never answers the renewal.
    let rig = Rig::with(Shape {
        deadline: Duration::from_millis(2500),
        peek: false,
        ..Shape::default()
    });
    let mut raw = Raw::connect(&rig);
    raw.open(handle(0, "short", secs() + 120));
    let ask = raw.recv().expect("the host asks for a renewal");
    assert_eq!(ask.kind, Kind::Callback);
    assert!(
        raw.recv().is_none(),
        "the host closed, and answered nothing"
    );
    let saw = rig.saw();
    assert_eq!(saw[0].sent, Some(Err(Error::Timeout(WSent::No))));
    assert!(saw[0].wire.is_empty(), "nothing was sent");
}

#[test]
fn a_renewal_answer_trickled_past_its_time_is_unanswered() {
    // The request must leave within a second; the caller sends its
    // answer a byte at a time, one every 300 ms.
    let rig = Rig::with(Shape {
        deadline: Duration::from_secs(2),
        peek: false,
        ..Shape::default()
    });
    let mut raw = Raw::connect(&rig);
    raw.open(handle(0, "short", secs() + 120));
    let ask = raw.recv().expect("the host asks for a renewal");
    assert_eq!(ask.kind, Kind::Callback);
    let bytes = raw.encode(
        Kind::Callback,
        0,
        Payload::item(handle(1, "fresh", secs() + 3600)),
    );
    for b in bytes {
        if raw.stream.write_all(&[b]).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    assert!(
        raw.recv().is_none(),
        "the answer came too late: the host closed, and answered nothing"
    );
    let saw = rig.saw();
    assert!(saw[0].wire.is_empty(), "nothing left with the late token");
    let took = saw[0].took.expect("the gate was asked");
    assert!(
        took < Duration::from_secs(2),
        "the renewal waited no longer than the request had: {took:?}"
    );
}

#[test]
fn a_renewal_with_no_time_left_asks_the_caller_nothing() {
    let rig = Rig::with(Shape {
        spent: true,
        ..Shape::default()
    });
    let mut raw = Raw::connect(&rig);
    raw.open(handle(0, "short", secs() + 120));
    let first = raw.recv().expect("the call is answered");
    assert_eq!(first.kind, Kind::End, "no renewal was asked first");
    assert_eq!(rig.saw()[0].token, None);
}
