//! The service door: every ask of a plugin run passes through it (plugin
//! spec 10.5 and 10.10, floating part 1.2). This file holds the shapes
//! the door answers with: the ask, the keyed answer, the peer and its
//! credentials read from the kernel, and the endings of a run that never
//! came back with its answer. The laws of `tests/service_laws.rs` say
//! what each part must hold; a part writes its work only against a law
//! that fails without it.

use std::collections::BTreeSet;
use std::io;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::atomic::AtomicUsize;
use std::sync::Mutex;
use std::time::Duration;

use tehas_core::plugin::gate;
use tehas_plugin_api::grant::Grant;
use wasmtime::Engine;

use crate::files::Roots;
use crate::limits::Cause;
use crate::run::{Ended, Operator};

/// How long the door waits for a peer to write its whole ask before it
/// drops the connection.
pub const ASK_WAIT: Duration = Duration::from_secs(30);

/// The environment variable naming the instance's login user, which the
/// unit gives the door. Without it the door cannot check a peer's uid
/// against anything, so it does not start.
pub const LOGIN_UID_ENV: &str = "TEHAS_OPERATOR_LOGIN_UID";

/// The first file descriptor systemd hands a socket-activated service.
pub const LISTEN_START: u32 = 3;

/// The reasons the peer check answers, each with its index on the wire.
pub const REFUSALS: [&str; 4] = [
    "the socket's peer names no process",
    "the socket's peer is not the instance's login user",
    "the socket's peer does not hold the instance's group",
    "the socket's peer: the operator could not read its credentials",
];

/// The reasons the door answers an ask it never took, each with its index
/// on the wire.
pub const DOOR_REFUSALS: [&str; 3] = [
    "the ask is not one the door carries",
    "the door could not read the ask",
    "the ask carried no channel for its calls",
];

/// Who the peer of an ask's connection must be: the instance's login
/// user, holding the instance's group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The instance's login user, by uid.
    pub login_uid: u32,
    /// The instance's group, by gid.
    pub group_gid: u32,
}

/// What the kernel reports of the peer of a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cred {
    /// The peer's real uid.
    pub uid: u32,
    /// The peer's gid.
    pub gid: u32,
    /// The peer's process id.
    pub pid: u32,
    /// The peer's live supplementary groups.
    pub groups: Vec<u32>,
}

/// The peer check, on credentials read from the socket.
pub fn accepts(cred: &Cred, want: &Peer) -> Result<(), &'static str> {
    let _ = (cred, want);
    todo!("the peer check the laws of a_wrong_user and a_peer_without name")
}

/// The credentials of the process holding the other end of `stream`, from
/// the kernel.
pub fn cred_of(stream: &UnixStream) -> io::Result<Cred> {
    let _ = stream;
    todo!("SO_PEERCRED and the peer's own /proc entry")
}

/// One ask of the door: everything the door needs to run one plugin
/// once, and nothing of the answer's content. `key` and `id` tie the
/// answer to this ask.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The asker's own key for this ask.
    pub key: u64,
    /// The call id within the ask.
    pub id: u32,
    /// The plugin's name.
    pub plugin: String,
    /// The run's grants.
    pub grants: Vec<Grant>,
    /// The run's time, in milliseconds.
    pub timeout_ms: u64,
    /// The run's ctx, as api/plugin-ctx.schema.json gives it.
    pub ctx: String,
    /// The run's directories.
    pub roots: Roots,
    /// The plugin's compiled component.
    pub component: Vec<u8>,
}

/// The door's answer of one ask. Every answer echoes its ask's `key` and
/// `id`: the asker reads an answer only when both match its ask.
#[derive(Clone, Debug)]
pub enum Answer {
    /// The run returned these bytes.
    Returned(Vec<u8>),
    /// The peer is not the instance's. The reason is one of `REFUSALS`.
    Peer(&'static str),
    /// The door never took the ask. The reason is one of `DOOR_REFUSALS`.
    Refused(&'static str),
    /// Every run slot was taken, or the plugin already runs.
    Full,
    /// The run passed its memory, time or fuel limit.
    Trapped(Cause),
    /// The run failed on its own.
    Failed(String),
}

impl Answer {
    /// The bytes of this answer as one door frame of its ask.
    pub fn encode(&self, key: u64, id: u32) -> Result<Vec<u8>, &'static str> {
        let _ = (self, key, id);
        todo!("the keyed answer frame the law of a_reply_left names")
    }
}

/// Why a run of the door never came back with its answer. Every one of
/// them holds the gate; none of them reads as an answer.
#[derive(Debug)]
pub enum Stopped {
    /// The socket's peer is not the instance's.
    Peer(&'static str),
    /// The door took the connection and would not take the ask.
    Refused(&'static str),
    /// The run ended other than with its answer.
    Ended(Ended),
    /// The operator is not running.
    Down,
    /// The operator stopped while the ask was asked.
    Crashed,
    /// No answer came in the asker's time.
    Late,
}

impl Stopped {
    /// How a gate asking this run got no answer.
    pub fn no_answer(&self) -> gate::NoAnswer {
        let _ = self;
        todo!("the reading of the gate's no-answer kinds, law by law")
    }
}

/// The asker's reading of one door frame: the keyed answer, or that the
/// stream ended before one came.
pub fn read_answer(stream: &mut UnixStream) -> Result<Option<(u64, u32, Answer)>, Stopped> {
    let _ = stream;
    todo!("the keyed read the law of a_reply_left names")
}

/// One ask out, whole.
pub fn write_ask(stream: &mut UnixStream, ask: &Ask) -> io::Result<()> {
    let _ = (stream, ask);
    todo!("the ask frame")
}

/// The run's channel, handed to the door beside the ask.
pub fn send_channel(stream: &UnixStream, channel: &UnixStream) -> io::Result<()> {
    let _ = (stream, channel);
    todo!("the descriptor gift beside the ask")
}

/// The door's own answer of one ask, for the asker.
pub fn mapped(answer: Answer) -> Result<Vec<u8>, Stopped> {
    let _ = answer;
    todo!("every answer of the door is no answer of the asker's")
}

/// The descriptor systemd says it opened for this service, or why it
/// opened none for this process.
pub fn listen_fd_from_env(_var: impl Fn(&str) -> Option<String>) -> Result<u32, String> {
    todo!("LISTEN_PID and LISTEN_FDS, read before anything else")
}

/// The door as the unit starts it.
pub fn door_from_env() -> Result<(Service, UnixListener), String> {
    todo!("the handed socket, its group, and the login user the unit names")
}

/// The door: the operator behind it, the peer every connection must show,
/// and the plugins running right now, one at most each.
pub struct Service {
    operator: Operator,
    peer: Peer,
    started: AtomicUsize,
    running: Mutex<BTreeSet<String>>,
}

impl Service {
    /// A door for one instance.
    pub fn new(operator: Operator, peer: Peer) -> Service {
        Service {
            operator,
            peer,
            started: AtomicUsize::new(0),
            running: Mutex::new(BTreeSet::new()),
        }
    }

    /// The engine a component is compiled with.
    pub fn engine(&self) -> &Engine {
        self.operator.engine()
    }

    /// The runs the operator holds right now.
    pub fn running(&self) -> usize {
        todo!("the operator's own count, the law of the cap holds")
    }

    /// The runs that passed the door and started.
    pub fn started(&self) -> usize {
        todo!("the count of runs the door started")
    }

    /// The peer check of one accepted connection, before any frame of
    /// its ask is read.
    pub fn peer_check(&self, stream: &UnixStream) -> Result<(), &'static str> {
        let _ = stream;
        todo!("the check before the read, law by law")
    }

    /// One ask, from the connection's first byte to its answer.
    pub fn handle(&self, stream: &mut UnixStream) {
        let _ = stream;
        todo!("check, ask, channel, run, keyed answer")
    }

    /// The door on its socket: one thread per connection.
    pub fn serve(&self, listener: &UnixListener) -> io::Result<()> {
        let _ = listener;
        todo!("the loop of accepted connections")
    }
}
