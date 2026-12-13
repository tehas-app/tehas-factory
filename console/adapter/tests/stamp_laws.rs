//! The laws of what core sends with a port call beside its token (plugin
//! spec 5.2, 5.4, 10.4 and 10.5), over the host's own sockets and accept
//! loop: the call's request id, the calling socket's permission bound and
//! the addresses core resolved reach the gate of that call on its own
//! thread and no other, and are gone when the call ends. A stamp that does
//! not read refuses its call, and a write level on a socket of reads is
//! forbidden, before anything runs.
//!
//! The site the host serves here is a probe over the ports' fake: as a
//! handle opens, it reads the connection's desk and makes one request
//! through a gate over that desk, on a wire of the laws' own that sends
//! through an upstream.

pub mod common;

use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{aws_lc_rs, WebPkiSupportedAlgorithms};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, DigitallySignedStruct, ServerConfig, ServerConnection, SignatureScheme,
    StreamOwned,
};
use sha2::{Digest, Sha256};
use tehas_adapter::egress::config::Upstream;
use tehas_adapter::host;
use tehas_adapter_api::bindings::tehas::adapter::http::{Error, Host as _, Outbound};
use tehas_adapter_api::caller::{Connection, End};
use tehas_adapter_api::frame::Item;
use tehas_adapter_api::http::grant::{Body, Call, Credential, Grant, Limits, Origin, Route};
use tehas_adapter_api::http::held::Held;
use tehas_adapter_api::http::wire::{
    dns_name, Cause, Decision, Fault, Incoming, Keys, Outgoing, Stamp, Wire,
};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::lend::Desk;
use tehas_adapter_api::site::AdapterSite;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_adapter_api::stamp::Stamped;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, At, Site};

use common::{full, temp, test_config, C};

/// What one request carried to the wire: the call's request id, the
/// bound and the addresses.
type Carried = (
    Option<[u8; 16]>,
    Option<Vec<(String, String)>>,
    Vec<(String, Vec<IpAddr>)>,
);

/// What one call of a law does in the probe.
#[derive(Clone, Copy, Debug, Default)]
struct Turn {
    /// Whether the wire fails the request before its first byte, its
    /// upstream's key none of the pinned set.
    wire_fails: bool,
    /// Whether the handle answers unavailable rather than open.
    unavailable: bool,
    /// The word the upstream names its own error by, on an answer of the
    /// wire: the wire answers with it rather than failing.
    word: Option<&'static str>,
    /// Whether the handle answers the deadline passing rather than open.
    late: bool,
    /// Whether the gate sends through the host's own upstream client
    /// rather than the laws' wire of their own.
    real: bool,
    /// How long the call of this turn lives: the deadline its `begin`
    /// is given, thirty seconds where the law sets none.
    deadline: Option<Duration>,
}

/// What the probe saw in one port call.
#[derive(Clone, Debug)]
struct Look {
    /// The desk's stamp, asked on the call's thread.
    stamp: Stamp,
    /// The desk's stamp, asked on another thread during the call.
    elsewhere: Stamp,
    /// What the gate's one request carried to the wire, if it went.
    wire: Vec<Carried>,
    /// The gate's answer to it.
    sent: Result<(), Error>,
    /// The gate's own record of the request: how it ended.
    decision: Option<Decision>,
}

/// A wire through an upstream that answers, or fails before the first
/// byte, and keeps what each request carried.
struct Up {
    fails: bool,
    word: Option<&'static str>,
    seen: Arc<Mutex<Vec<Carried>>>,
}

/// The status of the wire's answers: the upstream's word decides them.
const FINE: u16 = 200;
/// The status the upstream names its own errors on.
const UNSERVED: u16 = 503;

impl Wire for Up {
    fn send(&mut self, out: &Outgoing<'_>) -> Result<Incoming, Fault> {
        self.seen.lock().expect("one lock").push((
            out.request.copied(),
            out.bound.map(<[(String, String)]>::to_vec),
            out.resolved.to_vec(),
        ));
        if self.fails {
            return Err(Fault::Upstream(p::Sent::No, Cause::KeyMismatch));
        }
        if let Some(word) = self.word {
            return Ok(Incoming {
                status: UNSERVED,
                headers: vec![("tehas-upstream-error".to_string(), word.to_string())],
                body: Vec::new(),
                peer: None,
            });
        }
        Ok(Incoming {
            status: FINE,
            headers: Vec::new(),
            body: Vec::new(),
            peer: None,
        })
    }
    fn upstream(&self) -> bool {
        true
    }
}

struct Probe {
    fake: Arc<FakeSite>,
    desk: Desk,
    log: Arc<Mutex<Vec<Look>>>,
    turns: Arc<Mutex<VecDeque<Turn>>>,
    /// The host's own upstream client, for the turn that sends through
    /// it rather than the laws' wire.
    upstream: Option<Upstream>,
    /// The instance this host is the adapter of, as its gate names it.
    instance: String,
    /// The formed ids the gate of this call holds stamps to.
    held: Arc<Held>,
}

impl Probe {
    /// The call's look, and whether its handle answers unavailable.
    fn look(&self) -> p::Got<()> {
        let turn = self
            .turns
            .lock()
            .expect("one lock")
            .pop_front()
            .unwrap_or_default();
        let look = if turn.real {
            let up = self
                .upstream
                .clone()
                .expect("the rig carries the upstream client");
            self.looked(turn, up, None)
        } else {
            let seen: Arc<Mutex<Vec<Carried>>> = Arc::new(Mutex::new(Vec::new()));
            self.looked(
                turn,
                Up {
                    fails: turn.wire_fails,
                    word: turn.word,
                    seen: seen.clone(),
                },
                Some(seen),
            )
        };
        self.log.lock().expect("one lock").push(look);
        if turn.late {
            return Err(LATE);
        }
        if turn.unavailable {
            return Err(p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::No,
            });
        }
        Ok(())
    }

    /// One call through a gate over the desk, on `wire`: what the desk
    /// gave the call, what the wire saw and how the gate ended it.
    fn looked<W: Wire>(&self, turn: Turn, wire: W, seen: Option<Arc<Mutex<Vec<Carried>>>>) -> Look {
        let stamp = self.desk.stamp();
        let desk = self.desk.clone();
        let elsewhere = std::thread::spawn(move || desk.stamp())
            .join()
            .expect("the other thread asks");
        let origin = Origin::new("up", "https://upstream.test", true, &["GET"], Body::None)
            .expect("the origin is exact");
        let grant = Grant::new(vec![origin], &[], &[]).expect("the grant is kept");
        let mut gate = Gate::new(
            "p",
            &self.instance,
            None,
            grant,
            Limits::default(),
            wire,
            self.desk.clone(),
        )
        .holding(self.held.clone());
        let call = Call {
            method: "tickets.open".to_string(),
            credential: Credential::None,
            routes: vec![Route {
                origin: "up".to_string(),
                method: "GET".to_string(),
                path: "/items".to_string(),
                vars: Vec::new(),
                query: Vec::new(),
                body: None,
                write: false,
                idempotent: true,
                persisted: None,
            }],
            writes: 0,
        };
        let life = turn.deadline.unwrap_or_else(|| Duration::from_secs(30));
        gate.begin(call, Instant::now() + life, None)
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
        let decision = gate.records().last().map(|r| r.decision);
        gate.end();
        Look {
            stamp,
            elsewhere,
            wire: seen
                .map(|seen| seen.lock().expect("one lock").clone())
                .unwrap_or_default(),
            sent,
            decision,
        }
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
    fn until(&self, _until: At) -> Arc<dyn Site> {
        unreachable!("the laws' callers set no deadline")
    }
}

/// The host of a law, its sockets served from probes that take their
/// turns from one script, and the desks it made, in order.
struct Rig {
    sock: common::Temp,
    log: Arc<Mutex<Vec<Look>>>,
    turns: Arc<Mutex<VecDeque<Turn>>>,
    desks: Arc<Mutex<Vec<Desk>>>,
}

impl Rig {
    fn start() -> Rig {
        Rig::started("i", None, Held::shared())
    }

    /// As [`Rig::start`], with the host sending upstream through
    /// `upstream` where a turn asks it to.
    fn start_with(upstream: Option<Upstream>) -> Rig {
        Rig::started("i", upstream, Held::shared())
    }

    /// A host of the instance `instance`, its gate holding formed ids in
    /// `held`: laws that run two instances side by side, or run the
    /// bound out, keep a table of their own.
    fn of(instance: &str, held: Arc<Held>) -> Rig {
        Rig::started(instance, None, held)
    }

    fn started(instance: &str, upstream: Option<Upstream>, held: Arc<Held>) -> Rig {
        let sock = temp();
        let mut cfg = test_config("stamped", &sock, sock.join("absent.wasm"));
        cfg.upstream = upstream;
        let fake = Arc::new(FakeSite::new(&World::same_item()));
        let log = Arc::new(Mutex::new(Vec::new()));
        let turns = Arc::new(Mutex::new(VecDeque::new()));
        let desks = Arc::new(Mutex::new(Vec::new()));
        let instance = instance.to_string();
        let make = {
            let (log, turns, desks) = (log.clone(), turns.clone(), desks.clone());
            let upstream = cfg.upstream.clone();
            let (instance, held) = (instance.clone(), held.clone());
            move |desk: &Desk| {
                desks.lock().expect("one lock").push(desk.clone());
                Arc::new(Probe {
                    fake: fake.clone(),
                    desk: desk.clone(),
                    log: log.clone(),
                    turns: turns.clone(),
                    upstream: upstream.clone(),
                    instance: instance.clone(),
                    held: held.clone(),
                }) as Arc<dyn Site>
            }
        };
        let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
        Rig {
            sock,
            log,
            turns,
            desks,
        }
    }

    fn connect(&self, socket: Socket) -> Connection {
        Connection::connect(&self.sock, socket).expect("the socket answers")
    }

    fn looks(&self) -> Vec<Look> {
        self.log.lock().expect("one lock").clone()
    }

    /// The next call's turn in the probe.
    fn turn(&self, turn: Turn) {
        self.turns.lock().expect("one lock").push_back(turn);
    }
}

/// One `open` of `port` on `conn`, with `stamp` among its entries.
fn open(conn: &mut Connection, port: Port, stamp: Vec<(&str, Item)>) -> End {
    try_open(conn, port, stamp).expect("the call is answered")
}

fn try_open(
    conn: &mut Connection,
    port: Port,
    stamp: Vec<(&str, Item)>,
) -> Result<End, p::Outcome> {
    let by = tehas_adapter_api::typed::encode(&full()).expect("the actor encodes");
    let mut args = vec![
        ("by".to_string(), by),
        ("caller".to_string(), Item::Text(C.as_str().to_string())),
    ];
    args.extend(stamp.into_iter().map(|(k, v)| (k.to_string(), v)));
    conn.call(port, "open", args, None, None, &mut |_| None)
}

fn text(v: &str) -> Item {
    Item::Text(v.to_string())
}

fn levels(pairs: &[(&str, &str)]) -> Item {
    Item::Map(
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), text(v)))
            .collect(),
    )
}

fn names(entries: &[(&str, &[&str])]) -> Item {
    Item::Map(
        entries
            .iter()
            .map(|(k, v)| {
                (
                    k.to_string(),
                    Item::List(v.iter().map(|a| text(a)).collect()),
                )
            })
            .collect(),
    )
}

fn opened(end: &End) -> bool {
    matches!(end, End::Answer(Item::Int(_)))
}

fn ip(v: &str) -> IpAddr {
    v.parse().expect("an address")
}

/// The lender of `socket` over a given name and resolver, made through
/// the settings seam of [`Stamped::of`]: the laws inject their resolver
/// where the system's would stand.
fn stamped(
    socket: Socket,
    host: &str,
    resolve: impl Fn(&str) -> Vec<IpAddr> + Send + Sync + 'static,
) -> Stamped {
    let url = format!("https://{host}");
    let lookup = move |name: &str| (name == "TEHAS_ADAPTER_UPSTREAM").then(|| url.clone());
    Stamped::of(socket, &lookup, Some(Arc::new(resolve)))
        .unwrap_or_else(|| panic!("{host}: a name that reads"))
}

#[test]
fn the_frames_stamp_reaches_the_gate_on_its_thread_alone_and_is_gone_at_the_next_call() {
    let rig = Rig::start();
    let mut conn = rig.connect(Socket::Dispatch);
    let end = open(
        &mut conn,
        Port::Tickets,
        vec![
            ("request", Item::Bytes(vec![3; 16])),
            (
                "permissions",
                levels(&[("issues", "write"), ("contents", "read")]),
            ),
            (
                "resolved",
                names(&[
                    ("up.example", &["192.0.2.7", "::1"]),
                    ("other.example", &["198.51.100.4", "127.0.0.1"]),
                ]),
            ),
        ],
    );
    assert!(opened(&end), "{end:?}");
    let end = open(&mut conn, Port::Tickets, Vec::new());
    assert!(opened(&end), "{end:?}");
    let looks = rig.looks();
    assert_eq!(looks.len(), 2);
    let resolved = vec![
        ("up.example".to_string(), vec![ip("192.0.2.7"), ip("::1")]),
        (
            "other.example".to_string(),
            vec![ip("198.51.100.4"), ip("127.0.0.1")],
        ),
    ];
    assert_eq!(
        looks[0].stamp,
        Stamp {
            request: Some([3; 16]),
            bound: Some(vec![
                ("issues".to_string(), "write".to_string()),
                ("contents".to_string(), "read".to_string()),
            ]),
            resolved: resolved.clone(),
        }
    );
    assert_eq!(
        looks[0].elsewhere,
        Stamp::default(),
        "another thread sees none"
    );
    assert_eq!(looks[0].sent, Ok(()));
    assert_eq!(
        looks[0].wire,
        [(Some([3; 16]), None, resolved)],
        "the gate's request carries the call's id and addresses, and no bound in the class none"
    );
    // The next call brought none: nothing of the last is left, and its
    // request is held for want of an address.
    assert_eq!(looks[1].stamp, Stamp::default());
    assert!(looks[1].wire.is_empty());
    assert_eq!(
        looks[1].sent,
        Err(Error::Unavailable(
            tehas_adapter_api::bindings::tehas::adapter::outcome::Sent::No
        ))
    );
    drop(conn);
    let desk = rig.desks.lock().expect("one lock")[0].clone();
    assert_eq!(
        desk.stamp(),
        Stamp::default(),
        "outside a call there is none"
    );
}

#[test]
fn a_write_bound_on_a_read_socket_is_forbidden_before_anything_runs() {
    let rig = Rig::start();
    let write = || {
        vec![(
            "permissions",
            levels(&[("contents", "read"), ("issues", "write")]),
        )]
    };
    let read = || {
        vec![(
            "permissions",
            levels(&[("contents", "read"), ("issues", "read")]),
        )]
    };
    for (socket, port) in [
        (Socket::Mcp, Port::Tickets),
        (Socket::PluginGate, Port::Identity),
    ] {
        let mut conn = rig.connect(socket);
        let before = rig.looks().len();
        let end = open(&mut conn, port, write());
        assert_eq!(
            end,
            End::Outcome(p::Outcome::Forbidden, None),
            "{socket:?}: a write level on a socket of reads"
        );
        assert_eq!(rig.looks().len(), before, "{socket:?}: nothing ran");
        let end = open(&mut conn, port, read());
        assert!(opened(&end), "{socket:?}: reads are taken: {end:?}");
        assert_eq!(rig.looks().len(), before + 1);
    }
    for socket in [Socket::Dispatch, Socket::Cycle, Socket::Console] {
        let mut conn = rig.connect(socket);
        let end = open(&mut conn, Port::Tickets, write());
        assert!(
            opened(&end),
            "{socket:?}: a socket of writes takes it: {end:?}"
        );
    }
}

#[test]
fn a_stamp_that_does_not_read_refuses_the_call() {
    let rig = Rig::start();
    let many_levels: Vec<(String, Item)> = (0..17)
        .map(|n| (format!("perm_{}", char::from(b'a' + n)), text("read")))
        .collect();
    let many_names: Vec<(String, Item)> = (0..9)
        .map(|n| (format!("n{n}.example"), Item::List(vec![text("192.0.2.1")])))
        .collect();
    let many_addresses: Vec<Item> = (0..17).map(|n| text(&format!("192.0.2.{n}"))).collect();
    let long = format!("{}.example", "a".repeat(250));
    let bad: Vec<(&str, Vec<(&str, Item)>)> = vec![
        ("15 bytes", vec![("request", Item::Bytes(vec![1; 15]))]),
        ("17 bytes", vec![("request", Item::Bytes(vec![1; 17]))]),
        ("an id of text", vec![("request", text("sixteen letters!"))]),
        (
            "level admin",
            vec![("permissions", levels(&[("issues", "admin")]))],
        ),
        (
            "level in capitals",
            vec![("permissions", levels(&[("issues", "READ")]))],
        ),
        (
            "a name in capitals",
            vec![("permissions", levels(&[("Issues", "read")]))],
        ),
        (
            "an empty name",
            vec![("permissions", levels(&[("", "read")]))],
        ),
        (
            "a name of 41",
            vec![("permissions", levels(&[(&"a".repeat(41), "read")]))],
        ),
        (
            "a level not text",
            vec![(
                "permissions",
                Item::Map(vec![("issues".to_string(), Item::Int(1))]),
            )],
        ),
        (
            "a bound not a map",
            vec![("permissions", text("issues:read"))],
        ),
        (
            "a permission twice",
            vec![(
                "permissions",
                levels(&[("issues", "read"), ("issues", "read")]),
            )],
        ),
        (
            "past 16 permissions",
            vec![("permissions", Item::Map(many_levels))],
        ),
        (
            "not an address",
            vec![("resolved", names(&[("up.example", &["not-an-ip"])]))],
        ),
        (
            "unspecified",
            vec![("resolved", names(&[("up.example", &["0.0.0.0"])]))],
        ),
        (
            "unspecified six",
            vec![("resolved", names(&[("up.example", &["::"])]))],
        ),
        (
            "multicast",
            vec![("resolved", names(&[("up.example", &["224.0.0.1"])]))],
        ),
        (
            "multicast six",
            vec![("resolved", names(&[("up.example", &["ff02::1"])]))],
        ),
        (
            "broadcast",
            vec![("resolved", names(&[("up.example", &["255.255.255.255"])]))],
        ),
        (
            "an address with a port",
            vec![("resolved", names(&[("up.example", &["192.0.2.1:443"])]))],
        ),
        (
            "a name twice",
            vec![(
                "resolved",
                names(&[
                    ("up.example", &["192.0.2.1"]),
                    ("up.example", &["192.0.2.2"]),
                ]),
            )],
        ),
        (
            "a name in capitals",
            vec![("resolved", names(&[("Up.example", &["192.0.2.1"])]))],
        ),
        (
            "an empty name",
            vec![("resolved", names(&[("", &["192.0.2.1"])]))],
        ),
        (
            "a name past 253",
            vec![("resolved", names(&[(&long, &["192.0.2.1"])]))],
        ),
        (
            "no address",
            vec![("resolved", names(&[("up.example", &[])]))],
        ),
        ("past 8 names", vec![("resolved", Item::Map(many_names))]),
        (
            "past 16 addresses",
            vec![(
                "resolved",
                Item::Map(vec![("up.example".to_string(), Item::List(many_addresses))]),
            )],
        ),
        (
            "addresses not a list",
            vec![(
                "resolved",
                Item::Map(vec![("up.example".to_string(), text("192.0.2.1"))]),
            )],
        ),
        (
            "an address not text",
            vec![(
                "resolved",
                Item::Map(vec![(
                    "up.example".to_string(),
                    Item::List(vec![Item::Bytes(vec![192, 0, 2, 1])]),
                )]),
            )],
        ),
        (
            "an empty bound",
            vec![("permissions", Item::Map(Vec::new()))],
        ),
        ("no names", vec![("resolved", Item::Map(Vec::new()))]),
        (
            "addresses not a map",
            vec![("resolved", Item::List(vec![text("192.0.2.1")]))],
        ),
    ];
    for (what, stamp) in bad {
        let mut conn = rig.connect(Socket::Dispatch);
        let got = try_open(&mut conn, Port::Tickets, stamp);
        if what.ends_with("twice") {
            // The profile reads no map with a key twice: the host closes
            // the connection, the call unanswered.
            assert!(got.is_err() && conn.is_broken(), "{what}: {got:?}");
        } else {
            assert_eq!(
                got,
                Ok(End::Outcome(p::Outcome::Refused(p::Refusal::Invalid), None)),
                "{what}"
            );
        }
    }
    assert!(rig.looks().is_empty(), "the site was never asked");
    let mut conn = rig.connect(Socket::Dispatch);
    // At the bounds, the call is taken.
    let sixteen: Vec<(String, Item)> = (0..16)
        .map(|n| (format!("perm_{}", char::from(b'a' + n)), text("write")))
        .collect();
    let eight: Vec<(String, Item)> = (0..8)
        .map(|n| {
            let all = (0..16).map(|k| text(&format!("192.0.2.{k}"))).collect();
            (format!("n{n}.example"), Item::List(all))
        })
        .collect();
    // 253 bytes, each label within its 63.
    let edge = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(61)
    );
    let end = open(
        &mut conn,
        Port::Tickets,
        vec![
            ("request", Item::Bytes(vec![0; 16])),
            ("permissions", Item::Map(sixteen)),
            ("resolved", Item::Map(eight)),
        ],
    );
    assert!(opened(&end), "{end:?}");
    let end = open(
        &mut conn,
        Port::Tickets,
        vec![("resolved", names(&[(&edge, &["192.0.2.1"])]))],
    );
    assert!(opened(&end), "{end:?}");
    assert_eq!(rig.looks().len(), 2);
}

/// What lets a call's request leave through the upstream: an id and an
/// address.
fn sendable() -> Vec<(&'static str, Item)> {
    vec![
        ("request", Item::Bytes(vec![5; 16])),
        ("resolved", names(&[("up.example", &["192.0.2.7"])])),
    ]
}

const UNREACHED: p::Outcome = p::Outcome::Unavailable {
    why: p::Passing::Unreachable,
    sent: p::Sent::No,
};

/// The deadline passing, after the request may have gone.
const LATE: p::Outcome = p::Outcome::Unavailable {
    why: p::Passing::Timeout,
    sent: p::Sent::Maybe,
};

/// 10.7: the cause the upstream path failed for reaches the caller in
/// the call's end, in the host's own words.
#[test]
fn a_named_upstream_cause_rides_the_end_frame() {
    let rig = Rig::start();
    let mut conn = rig.connect(Socket::Dispatch);
    rig.turn(Turn {
        wire_fails: true,
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, sendable());
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream key mismatch".to_string()))
    );
    // A request held for want of an address says so.
    rig.turn(Turn {
        wire_fails: false,
        unavailable: true,
        ..Turn::default()
    });
    let end = open(
        &mut conn,
        Port::Tickets,
        vec![("request", Item::Bytes(vec![6; 16]))],
    );
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream address missing".to_string()))
    );
    let looks = rig.looks();
    assert_eq!(looks.len(), 2);
    assert_eq!(looks[0].wire.len(), 1, "the first went to the wire");
    assert!(looks[1].wire.is_empty(), "the second was held");
}

/// A cause belongs to its call's end alone: an answer carries none, and
/// the next call's end none of the last call's.
#[test]
fn no_cause_rides_an_answer_or_the_next_call() {
    let rig = Rig::start();
    let mut conn = rig.connect(Socket::Dispatch);
    rig.turn(Turn {
        wire_fails: true,
        unavailable: false,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, sendable());
    assert!(opened(&end), "{end:?}");
    rig.turn(Turn {
        wire_fails: false,
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, sendable());
    assert_eq!(end, End::Outcome(UNREACHED, None));
    // A failure of the call whose port is not served is no cause either.
    let mut gate = rig.connect(Socket::PluginGate);
    let end = open(&mut gate, Port::Tickets, sendable());
    assert_eq!(end, End::Outcome(p::Outcome::Forbidden, None));
    let looks = rig.looks();
    assert_eq!(looks.len(), 2);
    assert_eq!(looks[1].sent, Ok(()));
}

/// The address core resolved, read in its canonical form before it is
/// judged: an address of four written in six is the address of four, so
/// the unspecified, multicast and broadcast ones are refused in either
/// form, and the one taken reaches the stamp as four.
#[test]
fn a_mapped_address_reads_as_its_v4_form() {
    let rig = Rig::start();
    for mapped in [
        "::ffff:0.0.0.0",
        "::ffff:224.0.0.1",
        "::ffff:255.255.255.255",
    ] {
        let mut conn = rig.connect(Socket::Dispatch);
        let got = try_open(
            &mut conn,
            Port::Tickets,
            vec![("resolved", names(&[("up.example", &[mapped])]))],
        );
        assert_eq!(
            got,
            Ok(End::Outcome(p::Outcome::Refused(p::Refusal::Invalid), None)),
            "{mapped}"
        );
    }
    assert!(rig.looks().is_empty(), "the site was never asked");
    let mut conn = rig.connect(Socket::Dispatch);
    let end = open(
        &mut conn,
        Port::Tickets,
        vec![("resolved", names(&[("up.example", &["::ffff:127.0.0.1"])]))],
    );
    assert!(opened(&end), "{end:?}");
    assert_eq!(
        rig.looks()[0].stamp.resolved,
        vec![("up.example".to_string(), vec![ip("127.0.0.1")])]
    );
}

/// 10.7: a timeout's end names no cause of its own: the upstream's word
/// `deadline` is the deadline passing, which the host tells as a timeout
/// and no more, while an upstream that does not serve the call is told as
/// such. A call whose earlier request failed on the upstream path ends
/// with that cause, its last.
#[test]
fn a_timeout_end_names_no_cause_of_its_own() {
    let rig = Rig::start();
    let mut conn = rig.connect(Socket::Dispatch);
    rig.turn(Turn {
        word: Some("deadline"),
        late: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, sendable());
    assert_eq!(end, End::Outcome(LATE, None));
    rig.turn(Turn {
        word: Some("not-served"),
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, sendable());
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream does not serve it".to_string()))
    );
}

/// The names core resolves an address under keep the labels of a host
/// name: none empty, none past 63 bytes, none beginning or ending with a
/// hyphen, 253 bytes at most, and a last label that is not all digits
/// nor `0x` and hex digits only, so an address is no name. A single
/// label is a name.
#[test]
fn a_resolved_name_breaking_the_label_rules_refuses_the_call() {
    let rig = Rig::start();
    let long_label = format!("{}.example", "a".repeat(64));
    let long_name = format!(
        "{}.{}.{}.{}",
        "a".repeat(63),
        "b".repeat(63),
        "c".repeat(63),
        "d".repeat(62)
    );
    for name in [
        "a..b",
        ".a",
        "a.",
        "-a.b",
        "a-.b",
        "a.b-",
        long_label.as_str(),
        long_name.as_str(),
        "1.2.3.4",
        "192.0.2.1",
        "0x7f000001",
        "1.2.3.0x4",
        "192.0.2.0xfe",
        "0x",
    ] {
        let mut conn = rig.connect(Socket::Dispatch);
        let got = try_open(
            &mut conn,
            Port::Tickets,
            vec![("resolved", names(&[(name, &["192.0.2.1"])]))],
        );
        assert_eq!(
            got,
            Ok(End::Outcome(p::Outcome::Refused(p::Refusal::Invalid), None)),
            "{name}"
        );
    }
    assert!(rig.looks().is_empty(), "the site was never asked");
    let mut conn = rig.connect(Socket::Dispatch);
    for name in ["localhost", "upstream.test", "a-b.c1.example", "1a.example"] {
        let end = open(
            &mut conn,
            Port::Tickets,
            vec![("resolved", names(&[(name, &["192.0.2.1"])]))],
        );
        assert!(opened(&end), "{name}: {end:?}");
    }
}

/// A last label the URL host parser reads as a number of four is no
/// name: all digits, or `0x` and hex digits only, none included, as
/// `0x7f000001` is 127.0.0.1 and `0x` alone is 0.0.0.0. A label that
/// only starts so, or only looks so, stays a name.
#[test]
fn a_last_label_of_hex_after_0x_is_no_name() {
    for name in ["0x7f000001", "1.2.3.0x4", "192.0.2.0xfe", "0x", "a.0xff"] {
        assert!(!dns_name(name), "{name} is no name");
    }
    for name in ["0xg", "x0", "a.0xz", "ox7f", "0x7f.example"] {
        assert!(dns_name(name), "{name} is a name");
    }
}

/// The laws' own loopback upstream: the `tests/fixtures/upstream`
/// server on key a, asking the factory's client certificate, and the
/// bytes it reads off each connection.
mod loopback {
    use super::*;

    /// A fixture of `tests/fixtures/upstream`.
    pub(super) fn fixture(name: &str) -> Vec<u8> {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/upstream")
            .join(name);
        fs::read(&path).unwrap_or_else(|_| panic!("the fixture {name} reads"))
    }

    /// A fixture's pin, as the setting writes it: 64 lower case hex.
    pub(super) fn spki(name: &str) -> String {
        String::from_utf8(fixture(&format!("{name}.spki")))
            .expect("a pin is text")
            .trim()
            .to_string()
    }

    fn pin(name: &str) -> [u8; 32] {
        let text = spki(name);
        let mut pin = [0u8; 32];
        for (at, pair) in pin.iter_mut().zip(text.as_bytes().chunks(2)) {
            *at = u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("hex");
        }
        pin
    }

    /// The sha256 of the certificate's subject public key, as the pins
    /// are kept.
    fn sha_of(end_entity: &[u8]) -> Option<[u8; 32]> {
        use x509_cert::der::{Decode, Encode};
        let cert = x509_cert::Certificate::from_der(end_entity).ok()?;
        let der = cert.tbs_certificate.subject_public_key_info.to_der().ok()?;
        Some(Sha256::digest(der).into())
    }

    /// The upstream's verifier of the factory's client certificate: the
    /// pins of the two client fixtures, no root and no chain.
    #[derive(Debug)]
    struct ClientPins(Vec<[u8; 32]>, WebPkiSupportedAlgorithms);

    impl ClientCertVerifier for ClientPins {
        fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
            &[]
        }

        fn verify_client_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _now: UnixTime,
        ) -> Result<ClientCertVerified, rustls::Error> {
            match sha_of(end_entity.as_ref()) {
                Some(pin) if self.0.contains(&pin) => Ok(ClientCertVerified::assertion()),
                _ => Err(rustls::Error::InvalidCertificate(
                    CertificateError::ApplicationVerificationFailure,
                )),
            }
        }

        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(message, cert, dss, &self.1)
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(message, cert, dss, &self.1)
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.1.supported_schemes()
        }
    }

    /// The upstream on key a, taking the two client fixtures' keys,
    /// `http/1.1` alone.
    fn server() -> Arc<ServerConfig> {
        let provider = Arc::new(aws_lc_rs::default_provider());
        let chain = CertificateDer::pem_slice_iter(&fixture("upstream-a.pem"))
            .collect::<Result<Vec<_>, _>>()
            .expect("a certificate");
        let key = PrivateKeyDer::from_pem_slice(&fixture("upstream-a-key.pem")).expect("a key");
        let clients = Arc::new(ClientPins(
            vec![pin("client-long"), pin("client-short")],
            provider.signature_verification_algorithms,
        ));
        let mut tls = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("the versions")
            .with_client_cert_verifier(clients)
            .with_single_cert(chain, key)
            .expect("the server's certificate");
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        Arc::new(tls)
    }

    /// One answer: `200` with no body.
    const OK: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n";

    /// The client and the server together: the client the settings of a
    /// host name, and the loopback that reads its requests.
    pub(super) fn pair() -> (Upstream, Arc<Mutex<Vec<String>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listens");
        let port = listener.local_addr().expect("a port").port();
        let creds = temp();
        fs::write(creds.0.join("upstream-cert"), fixture("client-long.pem")).expect("a file");
        fs::write(creds.0.join("upstream-key"), fixture("client-long-key.pem")).expect("a file");
        let cfg = server();
        let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let reading = seen.clone();
        std::thread::spawn(move || {
            for taken in listener.incoming() {
                let Ok(tcp) = taken else { return };
                let stream = match ServerConnection::new(cfg.clone()) {
                    Ok(conn) => StreamOwned::new(conn, tcp),
                    Err(_) => return,
                };
                serve_one(stream, &reading);
            }
        });
        let up = tehas_adapter::egress::config::load(&|name| match name {
            "TEHAS_ADAPTER_UPSTREAM" => Some(format!("https://upstream.test:{port}")),
            "TEHAS_ADAPTER_UPSTREAM_SPKI" => Some(spki("upstream-a")),
            "CREDENTIALS_DIRECTORY" => Some(creds.0.display().to_string()),
            _ => None,
        })
        .expect("the settings build the client")
        .expect("an upstream is named");
        (up, seen)
    }

    /// One connection: read the request, answer, let go.
    fn serve_one(
        mut stream: StreamOwned<ServerConnection, TcpStream>,
        seen: &Arc<Mutex<Vec<String>>>,
    ) {
        let mut plain: Vec<u8> = Vec::new();
        let mut buf = [0u8; 16 << 10];
        loop {
            if plain.windows(4).any(|w| w == b"\r\n\r\n") {
                break;
            }
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => plain.extend_from_slice(&buf[..n]),
            }
        }
        seen.lock()
            .expect("one lock")
            .push(String::from_utf8_lossy(&plain).to_lowercase());
        let _ = stream.write_all(OK);
        stream.conn.send_close_notify();
        let _ = stream.flush();
    }
}

/// G1 (d): when the resolver answers nothing, the stamped call is held
/// on the host as an upstream whose address is missing, and no request
/// goes anywhere: the direct path is no fallback.
#[test]
fn a_resolver_that_answers_nothing_holds_the_call_and_sends_nothing() {
    let rig = Rig::start();
    rig.turn(Turn {
        unavailable: true,
        ..Turn::default()
    });
    let keys = Arc::new(stamped(Socket::Cycle, "up.example", |_| Vec::new()));
    let site = AdapterSite::connect_lending(&rig.sock.0, Socket::Cycle, Ok(None), keys)
        .expect("the host answers the preflight");
    let by = full();
    let got = site.tickets(&by, p::Caller::new("law.g1"));
    assert!(
        matches!(
            got,
            Err(p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::No
            })
        ),
        "the call comes back unreachable, not sent"
    );
    let looks = rig.looks();
    assert_eq!(looks.len(), 1);
    assert!(looks[0].wire.is_empty(), "no request went to the wire");
    assert_eq!(
        looks[0].decision,
        Some(Decision::Failed(Fault::Upstream(
            p::Sent::No,
            Cause::NoAddress
        ))),
        "held as an upstream whose address is missing"
    );
}

/// G1 (e): with an upstream named, a call stamped by the real lender
/// leaves the host through the upstream client: the loopback fixture
/// reads the request its stamp made possible, and no token rides with
/// it. The dormancy of PR-D's client ends here.
#[test]
fn a_stamped_call_leaves_through_the_upstream_client() {
    let (up, seen) = loopback::pair();
    let rig = Rig::start_with(Some(up));
    rig.turn(Turn {
        real: true,
        ..Turn::default()
    });
    let keys = Arc::new(stamped(Socket::Cycle, "upstream.test", |_| {
        vec![IpAddr::from([127, 0, 0, 1])]
    }));
    let site = AdapterSite::connect_lending(&rig.sock.0, Socket::Cycle, Ok(None), keys)
        .expect("the host answers the preflight");
    let by = full();
    let got = site.tickets(&by, p::Caller::new("law.g1"));
    assert!(got.is_ok(), "the call opened on the fake");
    let looks = rig.looks();
    assert_eq!(looks.len(), 1);
    assert_eq!(
        looks[0].sent,
        Ok(()),
        "the request went and an answer came: {:?}",
        looks[0].decision
    );
    assert_eq!(looks[0].decision, Some(Decision::Answered));
    // The loopback took its time to write what it saw.
    let at = Instant::now();
    let saw = loop {
        let saw = seen.lock().expect("one lock").clone();
        if !saw.is_empty() || at.elapsed() > Duration::from_secs(10) {
            break saw;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(saw.len(), 1, "one request crossed: {saw:?}");
    let saw = &saw[0];
    assert!(saw.starts_with("get /v1/none/upstream.test/items"), "{saw}");
    assert!(saw.contains("tehas-request-id:"), "{saw}");
    assert!(saw.contains("tehas-deadline:"), "{saw}");
    assert!(saw.contains("tehas-port-method: tickets.open"), "{saw}");
    assert!(!saw.contains("authorization"), "no token leaves: {saw}");
    assert!(
        !saw.contains("tehas-permissions"),
        "the class none stamps no bound: {saw}"
    );
}

/// A stamp a law's instance forms: an id and the addresses of one name.
fn held_stamp(id: [u8; 16]) -> Vec<(&'static str, Item)> {
    vec![
        ("request", Item::Bytes(id.to_vec())),
        ("resolved", names(&[("up.example", &["192.0.2.7"])])),
    ]
}

/// What one request of the law's wire carried: the id and the addresses,
/// no bound in the class none.
fn carried(id: Option<[u8; 16]>) -> Vec<Carried> {
    vec![(
        id,
        None,
        vec![("up.example".to_string(), vec![ip("192.0.2.7")])],
    )]
}

/// The gate holds every stamp to the instance that formed it: an id the
/// gate formed for one instance answers that instance alone. The witness
/// of the first instance stands before anything of the other exists; the
/// other's call is refused whole before the wire, and its end names the
/// cause in the host's own words.
#[test]
fn a_stamp_of_one_instance_answers_nothing_for_the_other() {
    let held = Arc::new(Held::new());
    let rig_a = Rig::of("held-own", held.clone());
    let mut conn = rig_a.connect(Socket::Dispatch);
    let end = open(&mut conn, Port::Tickets, held_stamp([9; 16]));
    assert!(opened(&end), "{end:?}");
    drop(conn);
    let looks = rig_a.looks();
    assert_eq!(looks.len(), 1);
    assert_eq!(looks[0].decision, Some(Decision::Answered));
    assert_eq!(looks[0].wire, carried(Some([9; 16])));
    // The other instance brings the very id: the call is refused, the
    // wire sees no byte of the id, and the end names the cause.
    let rig_b = Rig::of("held-other", held);
    let mut conn = rig_b.connect(Socket::Dispatch);
    let end = open(&mut conn, Port::Tickets, held_stamp([9; 16]));
    assert!(opened(&end), "the handle opens: {end:?}");
    let looks = rig_b.looks();
    assert_eq!(looks.len(), 1);
    assert_eq!(
        looks[0].decision,
        Some(Decision::Failed(Fault::Upstream(
            p::Sent::No,
            Cause::Unformed
        ))),
        "a stamp answers nothing for an instance that did not form its id"
    );
    assert!(looks[0].wire.is_empty(), "the wire saw no byte of the id");
    rig_b.turn(Turn {
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, held_stamp([9; 16]));
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream request unformed".to_string()))
    );
}

/// A genuine stamp of the instance is answered: a fresh id answers the
/// instance that formed it, and a further call of that instance answers
/// under the same id while its lifetime stands.
#[test]
fn a_genuine_stamp_of_the_instance_is_answered() {
    let held = Arc::new(Held::new());
    let rig = Rig::of("held-genuine", held);
    let mut conn = rig.connect(Socket::Dispatch);
    for _ in 0..2 {
        let end = open(&mut conn, Port::Tickets, held_stamp([11; 16]));
        assert!(opened(&end), "{end:?}");
    }
    let looks = rig.looks();
    assert_eq!(looks.len(), 2, "the instance keeps its own id");
    for look in &looks {
        assert_eq!(look.decision, Some(Decision::Answered));
        assert_eq!(look.wire, carried(Some([11; 16])));
    }
}

/// The bound is held: the set of [`Held::new`] keeps at most
/// [`Held::BOUND`] (4096) ids, which the set's own test runs out whole;
/// this law runs a bound of four out at the gate. Past the bound the
/// oldest id leaves the held set, and a stamp under it answers nothing
/// more, even to the instance that formed it.
#[test]
fn an_id_past_the_bound_answers_no_more() {
    let held = Arc::new(Held::bound(4));
    let rig = Rig::of("held-bound", held);
    let mut conn = rig.connect(Socket::Dispatch);
    for n in 0..5u8 {
        let end = open(&mut conn, Port::Tickets, held_stamp([40 + n; 16]));
        assert!(opened(&end), "id {n}: {end:?}");
    }
    // The oldest of the four has left the held set: a stamp under it is
    // refused before the wire, its own instance bringing it.
    rig.turn(Turn {
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, held_stamp([40; 16]));
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream request unformed".to_string()))
    );
    let looks = rig.looks();
    let last = looks.last().expect("the call ran");
    assert_eq!(
        last.decision,
        Some(Decision::Failed(Fault::Upstream(
            p::Sent::No,
            Cause::Unformed
        )))
    );
    assert!(last.wire.is_empty(), "the wire saw no byte of the id");
}

/// The id is held for its stamp's life alone: the call's deadline ends
/// the hold, and a stamp under the id after it answers nothing, even
/// from the instance that formed it.
#[test]
fn a_stamp_past_its_lifetime_is_no_longer_held() {
    let held = Arc::new(Held::new());
    let rig = Rig::of("held-life", held);
    let mut conn = rig.connect(Socket::Dispatch);
    rig.turn(Turn {
        deadline: Some(Duration::from_millis(1200)),
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, held_stamp([7; 16]));
    assert!(opened(&end), "{end:?}");
    let looks = rig.looks();
    assert_eq!(
        looks.last().expect("the call ran").decision,
        Some(Decision::Answered),
        "the forming instance is answered under its own id"
    );
    // The call's deadline has passed: the set no longer holds the id,
    // and a stamp under it is refused rather than answered.
    std::thread::sleep(Duration::from_millis(1400));
    rig.turn(Turn {
        unavailable: true,
        ..Turn::default()
    });
    let end = open(&mut conn, Port::Tickets, held_stamp([7; 16]));
    assert_eq!(
        end,
        End::Outcome(UNREACHED, Some("upstream request unformed".to_string()))
    );
    let looks = rig.looks();
    let last = looks.last().expect("the call ran");
    assert_eq!(
        last.decision,
        Some(Decision::Failed(Fault::Upstream(
            p::Sent::No,
            Cause::Unformed
        )))
    );
    assert!(last.wire.is_empty(), "the wire saw no byte of the id");
}
