//! The service door: every ask of a plugin run passes through it (plugin
//! spec 10.5 and 10.10, floating part 1.2). The door listens on the
//! socket it is given on its standard input, the way a systemd
//! `StandardInput=socket` unit hands one. Its unit starts the command;
//! until an instance's socket hands the door its standard input, the door
//! stops on that setting and the unit stays stopped. No host program
//! asks the door yet. It
//! checks each peer before it reads a frame of its ask,
//! takes a run slot from the operator's own cap or refuses with `Full`,
//! links the run's four ports `fs`, `log`, `git` and `model`, and the
//! standing-in rows of the other two of the six the world imports,
//! `wasm` and `run`,
//! runs the plugin through the operator's own path, and answers keyed: the
//! reply carries the `key` and the call id of its ask, so a reply left over
//! from an earlier ask can never be read as this ask's answer (#4219).
//!
//! The door keeps no secret. The run's `git` and `model` ports are the
//! socketpair the asker passes in with its ask: one end is the run's
//! `CoreChannel`, the other belongs to the asker, which answers it with
//! core's own responders and the model's key. Nothing of the key, the
//! clone or the instance's files crosses into the operator: the door runs
//! the component and forwards the calls, and the asker holds everything
//! else, as `crate::channel` already spells out for the socket.
//!
//! The peer is who the kernel says, not who a file says: `SO_PEERCRED`
//! names the uid, the gid and the pid of the process holding the other
//! end. The group is held to the way the adapter host's audited check
//! holds it, copied here in shape: the peer's gid is the instance's, or
//! `/etc/group` gives the login user that group, which is what the
//! instance's bootstrap does for it. The door reads `/etc/passwd` and
//! `/etc/group` once, when it starts: the peer it admits is fixed for
//! the life of the process, and a restart is what lets a changed
//! account file in.

use std::collections::BTreeSet;
use std::io::{self, Read, Write};
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

use tehas_core::plugin::gate;
use tehas_plugin_api::bindings::tehas::plugin::model::ChatRequest;
use tehas_plugin_api::bindings::tehas::plugin::run::Exit;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::ctx::Ctx;
use tehas_plugin_api::grant::{Grant, Grants, Live, Name as GrantName};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Git, Log, Model};
use wasmtime::component::Component;
use wasmtime::Engine;

use crate::channel::CoreChannel;
use crate::files::{Files, Roots};
use crate::hostfns::{add_fs, add_git, add_log, add_model};
use crate::imports::Imports;
use crate::limits::{Cause, Limits};
use crate::lines::Lines;
use crate::run::{Ended, Exports, Operator, RUNS};
use crate::rundirs::RunDirs;

/// The one version of the door's own frame. A frame of any other is
/// refused.
const VERSION: u8 = 1;

/// The two frames of the door: the ask in, the answer out.
const KIND_ASK: u8 = 1;
const KIND_ANSWER: u8 = 2;

/// The fixed head of a door frame: version, kind, key, call id and body
/// length, eighteen bytes, the numbers little endian.
const HEAD_LEN: usize = 18;

/// The most bytes a door frame's body may hold: a whole component with
/// room for the ask's every other part.
const BODY_MAX: usize = 24 << 20;

/// The largest component the door compiles. Past it the ask is refused:
/// a dist module is held to its own bytes by the vetting, and 16 MiB
/// leaves room past every vetted plugin.
pub(crate) const COMPONENT_MAX: usize = 16 << 20;

/// The longest plugin name and grant word.
pub(crate) const NAME_MAX: usize = 64;

/// The most grants one ask may carry: the manifest's whole asks list.
pub(crate) const GRANTS_MAX: usize = 32;

/// The longest ctx text: the schema's own room for the item's fields.
pub(crate) const CTX_MAX: usize = 64 << 10;

/// The longest path one ask names.
pub(crate) const PATH_MAX: usize = 1024;

/// The most bytes of a run's returned answer. A whole gate answer is
/// under 1 KiB (`tehas_core::plugin::gate`); past this the run failed.
const ANSWER_MAX_BYTES: usize = 64 << 10;

/// The longest reason an answer may carry for the asker's log.
const REASON_MAX: usize = 1 << 10;

/// How long the door waits for a peer to write its whole ask before it
/// drops the connection: the asker connects first and writes its whole
/// ask as soon as it has connected, so only a peer that stopped talking
/// waits this long.
const ASK_WAIT: Duration = Duration::from_secs(30);

/// The environment variable naming the instance's login user, which the
/// program that starts the door gives it. Without it the door cannot
/// check a peer's uid against anything, so it does not start.
const LOGIN_UID_ENV: &str = "TEHAS_OPERATOR_LOGIN_UID";

/// The reasons the peer check answers, each with its index on the wire.
/// The words are for the asker's log and the operator's own; no reason
/// ever reads as an answer.
pub const REFUSALS: [&str; 4] = [
    "the socket's peer names no process",
    "the socket's peer is not the instance's login user",
    "the socket's peer does not hold the instance's group",
    "the socket's peer: the operator could not read its credentials",
];

/// The reasons the door answers an ask it never took, each with its index
/// on the wire.
pub const DOOR_REFUSALS: [&str; 4] = [
    "the ask is not one the door carries",
    "the door could not read the ask",
    "the ask carried no channel for its calls",
    "the ask's channel gift is no unix stream socket",
];

/// Who the peer of an ask's connection must be: the instance's login
/// user, holding the instance's group. The uid is what the door's
/// environment names it and the group's gid is the group of the socket
/// the door listens on; the names are what the account files call them,
/// read once when the door starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peer {
    /// The instance's login user, by uid.
    login_uid: u32,
    /// That user's name, as `/etc/passwd` gives it.
    login_name: String,
    /// The instance's group, by the name its one row in `/etc/group`
    /// carries.
    group: String,
    /// The instance's group, by gid: the group of the socket the door
    /// listens on.
    group_gid: u32,
}

impl Peer {
    /// The peer one door admits: the login user by uid and name, the
    /// instance's group by name and gid.
    pub fn new(login_uid: u32, login_name: String, group: String, group_gid: u32) -> Peer {
        Peer {
            login_uid,
            login_name,
            group,
            group_gid,
        }
    }
}

/// What the kernel reports of the peer of a connection: the process
/// holding its other end, by uid, gid and pid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cred {
    /// The peer's real uid.
    pub uid: u32,
    /// The peer's gid.
    pub gid: u32,
    /// The peer's process id.
    pub pid: u32,
}

/// Whether `/etc/group` text `group_text` gives the user `user` the group
/// `group` of id `gid`: the one row of that name, its id as given, and
/// the user among its members. A row that is missing, doubled, malformed
/// or of another id holds nobody: read fails closed. This is the same
/// rule as the adapter host's peer check (`tehas-adapter`, its peer
/// module), copied in shape so the door keeps no dependency on it.
fn holds(group_text: &str, group: &str, gid: u32, user: &str) -> bool {
    let rows: Vec<&str> = group_text
        .lines()
        .filter(|line| line.split(':').next() == Some(group))
        .collect();
    let [row] = rows.as_slice() else {
        return false;
    };
    let cells: Vec<&str> = row.split(':').collect();
    let Some(want) = cells.get(2).and_then(|g| g.parse::<u32>().ok()) else {
        return false;
    };
    want == gid && cells.len() >= 4 && cells[3..].join(":").split(',').any(|member| member == user)
}

/// Whether `cred` is the peer `want` names: the login user, with the
/// instance's group as its gid or as one the group file gives the login
/// user. This is the same rule as the adapter host's peer check
/// (`tehas-adapter`, its peer module), copied in shape: it says in code
/// what the socket file's own mode keeps, and catches the peer that
/// reached the file another way. Err names why the peer is not the
/// instance's; it refuses on every other answer, and nothing refused
/// reads as an answer.
pub fn accepts(cred: &Cred, want: &Peer, group_text: &str) -> Result<(), &'static str> {
    if cred.pid == 0 {
        return Err(REFUSALS[0]);
    }
    if cred.uid != want.login_uid {
        return Err(REFUSALS[1]);
    }
    if cred.gid == want.group_gid
        || holds(group_text, &want.group, want.group_gid, &want.login_name)
    {
        return Ok(());
    }
    Err(REFUSALS[2])
}

/// The credentials of the process holding the other end of `stream`, from
/// the kernel: `SO_PEERCRED` for the uid, the gid and the pid. Nothing
/// here asks any file who holds what.
pub fn cred_of(stream: &UnixStream) -> io::Result<Cred> {
    let cred = rustix::net::sockopt::socket_peercred(stream)?;
    Ok(Cred {
        uid: cred.uid.as_raw(),
        gid: cred.gid.as_raw(),
        pid: cred.pid.as_raw_pid() as u32,
    })
}

/// The name of the uid's row in `/etc/passwd` text: the shape of the
/// reader the adapter host's settings use for the same file.
fn user_of(passwd: &str, uid: u32) -> Option<String> {
    for line in passwd.lines() {
        let cells: Vec<&str> = line.split(':').collect();
        if cells.get(2).and_then(|c| c.parse::<u32>().ok()) == Some(uid) {
            return cells.first().map(|name| name.to_string());
        }
    }
    None
}

/// The name of the one row of `/etc/group` text whose id is `gid`: none
/// where no row or two rows carry that id, so an ambiguous file fails
/// closed.
fn group_of(group_text: &str, gid: u32) -> Option<String> {
    let mut name: Option<String> = None;
    for line in group_text.lines() {
        let cells: Vec<&str> = line.split(':').collect();
        if cells.get(2).and_then(|g| g.parse::<u32>().ok()) == Some(gid) {
            if name.is_some() {
                return None;
            }
            name = cells.first().map(|n| n.to_string());
        }
    }
    name
}

/// One ask of the door: everything the door needs to run one plugin once,
/// and nothing of the answer's content. `key` and `id` tie the answer to
/// this ask: the door echoes both, and the asker reads an answer only
/// when both match.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The asker's own key for this ask: it ties the answer to the ask,
    /// across an operator restart, so a reply left by an earlier ask
    /// never reads as this ask's answer. The asker compares it, so it
    /// stands where the asker can read it.
    pub key: u64,
    /// The call id within the ask: together with `key` it ties an answer
    /// to this ask and no other, and the asker compares it likewise.
    pub id: u32,
    /// The plugin's name: the name its one run at a time is kept to.
    pub(crate) plugin: String,
    /// The run's grants, as the typed values core hands a run.
    pub(crate) grants: Vec<Grant>,
    /// The run's time, in milliseconds, as the manifest's `timeout`.
    timeout_ms: u64,
    /// The run's ctx, as api/plugin-ctx.schema.json gives it.
    pub(crate) ctx: String,
    /// The roots the asker gives: the narrow view core prepared, the
    /// feed, the live files and the given files. The run's `/out` and
    /// `/work` are built by the door and the plugin's kept files are the
    /// door's to keep: none of them rides the wire.
    pub(crate) roots: Roots,
    /// The plugin's compiled component.
    pub(crate) component: Vec<u8>,
}

impl Ask {
    /// One ask whole: the plugin's name, the run's grants, time and
    /// ctx, the asker's roots, and the component bytes to run. The
    /// run's `out`, `work` and `state` are the door's own and are not
    /// sent: the fields of the asker's roots that the wire drops are
    /// ignored. The asker sets `key` and `id` on the ask itself: they
    /// tie its answer.
    pub fn new(
        plugin: String,
        grants: Vec<Grant>,
        timeout_ms: u64,
        ctx: String,
        roots: Roots,
        component: Vec<u8>,
    ) -> Ask {
        Ask {
            key: 0,
            id: 0,
            plugin,
            grants,
            timeout_ms,
            ctx,
            roots,
            component,
        }
    }

    /// The bytes of this ask as one door frame.
    pub(crate) fn encode(&self) -> Result<Vec<u8>, &'static str> {
        let mut body = Vec::new();
        bounded(&mut body, &self.plugin, NAME_MAX)?;
        if self.grants.len() > GRANTS_MAX {
            return Err(DOOR_REFUSALS[0]);
        }
        body.extend_from_slice(&(self.grants.len() as u16).to_le_bytes());
        for grant in &self.grants {
            encode_grant(&mut body, grant)?;
        }
        body.extend_from_slice(&self.timeout_ms.to_le_bytes());
        bounded32(&mut body, self.ctx.as_bytes(), CTX_MAX)?;
        // The asker's roots give only product, feed, live and given: the
        // run's /out and /work are built by the door and the plugin's
        // kept files are the door's to keep, so those three leave the
        // wire and no ask can name them.
        opt_path(&mut body, self.roots.product.as_deref())?;
        opt_path(&mut body, self.roots.feed.as_deref())?;
        opt_path(&mut body, self.roots.live.as_deref())?;
        opt_path(&mut body, self.roots.given.as_deref())?;
        bounded32(&mut body, &self.component, COMPONENT_MAX)?;
        Ok(frame(KIND_ASK, self.key, self.id, &body))
    }

    /// The ask of one door frame's body, every length read against its
    /// cap before a byte of it is taken.
    pub(crate) fn decode(body: &[u8]) -> Result<Ask, &'static str> {
        let mut r = Reader::new(body);
        let plugin = r.text(NAME_MAX)?;
        let count = r.count(GRANTS_MAX)?;
        let mut grants = Vec::with_capacity(count);
        for _ in 0..count {
            grants.push(decode_grant(&mut r)?);
        }
        let timeout_ms = r.u64()?;
        let ctx = String::from_utf8(r.bytes(CTX_MAX)?).map_err(|_| DOOR_REFUSALS[0])?;
        // The wire carries only the asker's four roots: the door builds
        // the run's /out and /work and keeps the plugin's /state, so an
        // ask names none of them and none of them reads back.
        let roots = Roots {
            product: r.path()?,
            out: std::path::PathBuf::new(),
            work: None,
            state: None,
            feed: r.path()?,
            live: r.path()?,
            given: r.path()?,
        };
        let component = r.bytes(COMPONENT_MAX)?;
        if !r.at_end() {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(Ask {
            key: 0,
            id: 0,
            plugin,
            grants,
            timeout_ms,
            ctx,
            roots,
            component,
        })
    }
}

/// The eight ways a run's typed grants ride the wire.
const G_PRODUCT: u8 = 0;
const G_HISTORY: u8 = 1;
const G_KEEP: u8 = 2;
const G_MODEL: u8 = 3;
const G_FEED: u8 = 4;
const G_LIVE: u8 = 5;
const G_FILES: u8 = 6;
const G_MODULE: u8 = 7;

fn encode_grant(body: &mut Vec<u8>, grant: &Grant) -> Result<(), &'static str> {
    match grant {
        Grant::Product => body.push(G_PRODUCT),
        Grant::History => body.push(G_HISTORY),
        Grant::Keep => body.push(G_KEEP),
        Grant::Model { tokens } => {
            body.push(G_MODEL);
            body.extend_from_slice(&tokens.to_le_bytes());
        }
        Grant::Feed(name) => {
            body.push(G_FEED);
            bounded(body, name.as_str(), NAME_MAX)?;
        }
        Grant::Live(live) => {
            body.push(G_LIVE);
            let at = Live::ALL
                .iter()
                .position(|l| l == live)
                .ok_or(DOOR_REFUSALS[0])?;
            body.push(at as u8);
        }
        Grant::Files { issues } => {
            body.push(G_FILES);
            body.extend_from_slice(&issues.to_le_bytes());
        }
        Grant::Module(name) => {
            body.push(G_MODULE);
            bounded(body, name.as_str(), NAME_MAX)?;
        }
    }
    Ok(())
}

fn decode_grant(r: &mut Reader<'_>) -> Result<Grant, &'static str> {
    let tag = r.u8()?;
    let value = |r: &mut Reader<'_>| {
        r.text(NAME_MAX)
            .and_then(|name| GrantName::parse(&name).map_err(|_| DOOR_REFUSALS[0]))
    };
    match tag {
        G_PRODUCT => Ok(Grant::Product),
        G_HISTORY => Ok(Grant::History),
        G_KEEP => Ok(Grant::Keep),
        G_MODEL => Ok(Grant::Model { tokens: r.u32()? }),
        G_FEED => Ok(Grant::Feed(value(r)?)),
        G_LIVE => {
            let at = r.u8()?;
            let Some(live) = Live::ALL.get(usize::from(at)).copied() else {
                return Err(DOOR_REFUSALS[0]);
            };
            Ok(Grant::Live(live))
        }
        G_FILES => Ok(Grant::Files { issues: r.u32()? }),
        G_MODULE => Ok(Grant::Module(value(r)?)),
        _ => Err(DOOR_REFUSALS[0]),
    }
}

/// The door's answer of one ask. Every answer echoes its ask's `key` and
/// `id`: the asker reads an answer only when both match its ask, so a
/// reply left by an earlier ask is dropped, never kept.
#[derive(Clone, Debug)]
pub enum Answer {
    /// The run returned these bytes.
    Returned(Vec<u8>),
    /// The peer is not the instance's. The reason is one of `REFUSALS`.
    Peer(&'static str),
    /// The door never took the ask. The reason is one of `DOOR_REFUSALS`.
    Refused(&'static str),
    /// Every run slot was taken, or the plugin already runs: the run did
    /// not start.
    Full,
    /// The run passed its memory, time or fuel limit.
    Trapped(Cause),
    /// The run failed on its own: it did not compile, link or instantiate,
    /// its driver answered an error, or its answer was past its bytes.
    Failed(String),
}

impl Answer {
    /// The answer a stopped run deserves.
    fn of(stopped: &Stopped) -> Answer {
        match stopped {
            Stopped::Peer(why) => Answer::Peer(why),
            Stopped::Refused(why) => Answer::Refused(why),
            Stopped::Ended(Ended::Full) => Answer::Full,
            Stopped::Ended(Ended::Trapped(cause)) => Answer::Trapped(*cause),
            Stopped::Ended(Ended::Failed(e)) => Answer::Failed(format!("{e}")),
            Stopped::Down => Answer::Refused(DOOR_REFUSALS[0]),
            Stopped::Crashed => Answer::Refused(DOOR_REFUSALS[0]),
            Stopped::Late => Answer::Refused(DOOR_REFUSALS[0]),
        }
    }

    /// The bytes of this answer as one door frame of its ask.
    pub fn encode(&self, key: u64, id: u32) -> Result<Vec<u8>, &'static str> {
        let mut body = Vec::new();
        match self {
            Answer::Returned(bytes) => {
                body.push(0);
                bounded32(&mut body, bytes, ANSWER_MAX_BYTES)?;
            }
            Answer::Peer(why) => {
                body.push(1);
                body.push(index(&REFUSALS, why)?);
            }
            Answer::Refused(why) => {
                body.push(2);
                body.push(index(&DOOR_REFUSALS, why)?);
            }
            Answer::Full => body.push(3),
            Answer::Trapped(cause) => {
                body.push(4);
                body.push(match cause {
                    Cause::Memory => 0,
                    Cause::Time => 1,
                    Cause::Fuel => 2,
                });
            }
            Answer::Failed(reason) => {
                body.push(5);
                bounded(&mut body, reason, REASON_MAX)?;
            }
        }
        Ok(frame(KIND_ANSWER, key, id, &body))
    }

    /// The answer of one door frame's body.
    fn decode(body: &[u8]) -> Result<Answer, &'static str> {
        let mut r = Reader::new(body);
        let answer = match r.u8()? {
            0 => Answer::Returned(r.bytes(ANSWER_MAX_BYTES)?),
            1 => Answer::Peer(r.at(&REFUSALS)?),
            2 => Answer::Refused(r.at(&DOOR_REFUSALS)?),
            3 => Answer::Full,
            4 => Answer::Trapped(match r.u8()? {
                0 => Cause::Memory,
                1 => Cause::Time,
                2 => Cause::Fuel,
                _ => return Err(DOOR_REFUSALS[0]),
            }),
            5 => Answer::Failed(r.text(REASON_MAX)?),
            _ => return Err(DOOR_REFUSALS[0]),
        };
        if !r.at_end() {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(answer)
    }
}

/// Why a run of the door never came back with its answer: the door's own
/// endings beside the chain's. Every one of them holds the gate; none of
/// them reads as an answer.
#[derive(Debug)]
pub enum Stopped {
    /// The socket's peer is not the instance's (part 10.5). The reason
    /// names why it is not.
    Peer(&'static str),
    /// The door took the connection and would not take the ask. The
    /// reason says why.
    Refused(&'static str),
    /// The run ended other than with its answer (the chain's endings).
    Ended(Ended),
    /// The operator is not running: its socket is not there and nobody
    /// is listening.
    Down,
    /// The operator stopped while the ask was asked: the connection
    /// ended before a matching answer came, or an answer came cut short.
    Crashed,
    /// No answer came in the asker's time.
    Late,
}

impl Stopped {
    /// How a gate asking this run got no answer. Each way holds the act
    /// (part 1.2, decisions 30 and 32); none reads as an answer.
    pub fn no_answer(&self) -> gate::NoAnswer {
        match self {
            Stopped::Peer(_) => gate::NoAnswer::Down,
            Stopped::Refused(_) => gate::NoAnswer::Down,
            Stopped::Ended(ended) => ended.no_answer(),
            Stopped::Down => gate::NoAnswer::Down,
            Stopped::Crashed => gate::NoAnswer::Crashed,
            Stopped::Late => gate::NoAnswer::Late,
        }
    }
}

/// Why reading a door frame ended: the peer is gone, the peer is quiet
/// past its deadline, or the bytes are no frame of the door. None of the
/// three ever reads as an answer.
#[derive(Debug)]
pub(crate) enum Bad {
    Closed,
    Wait,
    Shape,
}

/// One door frame's head and body, written whole.
fn frame(kind: u8, key: u64, id: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEAD_LEN + body.len());
    out.push(VERSION);
    out.push(kind);
    out.extend_from_slice(&key.to_le_bytes());
    out.extend_from_slice(&id.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// The head of the next frame: its version, kind, key, id and body.
fn read_head(stream: &mut UnixStream) -> Result<(u8, u64, u32, usize), Bad> {
    let mut head = [0u8; HEAD_LEN];
    read_exact(stream, &mut head)?;
    if head[0] != VERSION {
        return Err(Bad::Shape);
    }
    let key = u64::from_le_bytes(head[2..10].try_into().expect("eight bytes"));
    let id = u32::from_le_bytes(head[10..14].try_into().expect("four bytes"));
    let len = u32::from_le_bytes(head[14..18].try_into().expect("four bytes")) as usize;
    if len > BODY_MAX {
        return Err(Bad::Shape);
    }
    Ok((head[1], key, id, len))
}

/// `buf` filled, or why the read ended: cut short, quiet, or faulting.
fn read_exact(stream: &mut UnixStream, buf: &mut [u8]) -> Result<(), Bad> {
    match stream.read_exact(buf) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(Bad::Closed),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(Bad::Wait),
        Err(_) => Err(Bad::Closed),
    }
}

/// The whole ask of the next connection, head and body. Err says why
/// there is none: the peer closed, went quiet, or wrote no ask of the
/// door.
pub(crate) fn read_ask(stream: &mut UnixStream) -> Result<Ask, Bad> {
    let (kind, key, id, len) = read_head(stream)?;
    if kind != KIND_ASK {
        return Err(Bad::Shape);
    }
    let mut body = vec![0u8; len];
    read_exact(stream, &mut body)?;
    let mut ask = Ask::decode(&body).map_err(|_| Bad::Shape)?;
    ask.key = key;
    ask.id = id;
    Ok(ask)
}

/// The whole answer of the next frame: its ask's key and id, and the
/// answer. Err(Wait) says nothing came in time; Err(Shape) says what came
/// is no answer of the door, and Err(Closed) that the stream ended before
/// one came. An answer always carries its key and id: there is no answer
/// without them, so nothing here reads as `None`.
fn read_answer_at(stream: &mut UnixStream) -> Result<(u64, u32, Answer), Bad> {
    let (kind, key, id, len) = read_head(stream)?;
    if kind != KIND_ANSWER {
        return Err(Bad::Shape);
    }
    let mut body = vec![0u8; len];
    read_exact(stream, &mut body)?;
    let answer = Answer::decode(&body).map_err(|_| Bad::Shape)?;
    Ok((key, id, answer))
}

/// The whole answer of the next frame, told as the asker's endings: what
/// ended, went quiet or came unreadable is no answer, and none of the
/// three ever reads as one.
pub fn read_answer(stream: &mut UnixStream) -> Result<(u64, u32, Answer), Stopped> {
    read_answer_at(stream).map_err(stopped_of)
}

/// One frame out, whole.
fn write_frame(stream: &mut UnixStream, bytes: &[u8]) -> io::Result<()> {
    stream.write_all(bytes)?;
    stream.flush()
}

/// The asker's whole ask out, as one door frame. The run's channel
/// follows it as a gift of the same stream, gifted by the asker itself.
pub(crate) fn write_ask(stream: &mut UnixStream, ask: &Ask) -> io::Result<()> {
    write_frame(stream, &ask.encode().map_err(io::Error::other)?)
}

/// The channel an ask gifted: the descriptor that rode with the byte.
/// Ok(None) says the peer closed before the gift, or sent the byte and
/// no descriptor; neither is a channel, and neither is ever a run. The
/// kernel is asked to hand the descriptor close-on-exec, so a gift can
/// never survive an exec of anything the door starts.
fn recv_channel(stream: &UnixStream) -> io::Result<Option<OwnedFd>> {
    use rustix::net::{RecvAncillaryBuffer, RecvFlags};
    let mut data = [0u8; 1];
    let mut iov = [std::io::IoSliceMut::new(&mut data)];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = RecvAncillaryBuffer::new(&mut space);
    let msg = rustix::net::recvmsg(stream, &mut iov, &mut control, RecvFlags::CMSG_CLOEXEC)?;
    if msg.bytes == 0 {
        return Ok(None);
    }
    for cmsg in control.drain() {
        if let rustix::net::RecvAncillaryMessage::ScmRights(mut fds) = cmsg {
            if let Some(fd) = fds.next() {
                return Ok(Some(fd));
            }
        }
    }
    Ok(None)
}

/// The gift's kind, judged as `listener_from_stdin` judges the door's own
/// listener: a unix stream socket, nothing else. The door runs the ask's
/// calls over it, and a pipe or a datagram answers none, so the door
/// refuses the ask by name.
fn channel_kind(fd: &OwnedFd) -> Result<(), &'static str> {
    let family = rustix::net::sockopt::socket_domain(fd).map_err(|_| DOOR_REFUSALS[3])?;
    if family != rustix::net::AddressFamily::UNIX {
        return Err(DOOR_REFUSALS[3]);
    }
    let kind = rustix::net::sockopt::socket_type(fd).map_err(|_| DOOR_REFUSALS[3])?;
    // `getsockopt(SO_TYPE)` answers the socket's kind alone: the kernel
    // keeps `SOCK_CLOEXEC` and `SOCK_NONBLOCK` as flags of the open file,
    // never in that kind.
    if kind != rustix::net::SocketType::STREAM {
        return Err(DOOR_REFUSALS[3]);
    }
    Ok(())
}

/// The door's whole answer out, echoing its ask's key and id.
fn write_answer(stream: &mut UnixStream, key: u64, id: u32, answer: &Answer) -> io::Result<()> {
    write_frame(stream, &answer.encode(key, id).map_err(io::Error::other)?)
}

/// The bytes of one bounded text.
fn bounded(body: &mut Vec<u8>, text: &str, max: usize) -> Result<(), &'static str> {
    bounded16(body, text.as_bytes(), max)
}

fn bounded16(body: &mut Vec<u8>, bytes: &[u8], max: usize) -> Result<(), &'static str> {
    if bytes.len() > max || bytes.len() > u16::MAX as usize {
        return Err(DOOR_REFUSALS[0]);
    }
    body.extend_from_slice(&(bytes.len() as u16).to_le_bytes());
    body.extend_from_slice(bytes);
    Ok(())
}

fn bounded32(body: &mut Vec<u8>, bytes: &[u8], max: usize) -> Result<(), &'static str> {
    if bytes.len() > max {
        return Err(DOOR_REFUSALS[0]);
    }
    body.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    body.extend_from_slice(bytes);
    Ok(())
}

fn opt_path(body: &mut Vec<u8>, path: Option<&std::path::Path>) -> Result<(), &'static str> {
    match path {
        None => {
            body.push(0);
            Ok(())
        }
        Some(path) => {
            body.push(1);
            bounded(body, &path.to_string_lossy(), PATH_MAX)
        }
    }
}

fn index<const N: usize>(names: &[&'static str; N], why: &'static str) -> Result<u8, &'static str> {
    names
        .iter()
        .position(|n| *n == why)
        .map(|at| at as u8)
        .ok_or(DOOR_REFUSALS[0])
}

/// A body being read, every length checked against its cap before a byte
/// of it is taken.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8], &'static str> {
        let end = self.at.checked_add(len).ok_or(DOOR_REFUSALS[0])?;
        let slice = self.bytes.get(self.at..end).ok_or(DOOR_REFUSALS[0])?;
        self.at = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, &'static str> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, &'static str> {
        let four = self.take(2)?;
        Ok(u16::from_le_bytes([four[0], four[1]]))
    }

    fn u32(&mut self) -> Result<u32, &'static str> {
        let bytes: [u8; 4] = self.take(4)?.try_into().map_err(|_| DOOR_REFUSALS[0])?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Result<u64, &'static str> {
        let bytes: [u8; 8] = self.take(8)?.try_into().map_err(|_| DOOR_REFUSALS[0])?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// A count over its cap is refused before anything is reserved.
    fn count(&mut self, max: usize) -> Result<usize, &'static str> {
        let at = self.u16()? as usize;
        if at > max {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(at)
    }

    fn bytes(&mut self, max: usize) -> Result<Vec<u8>, &'static str> {
        let len = self.u32()? as usize;
        if len > max {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(self.take(len)?.to_vec())
    }

    fn text(&mut self, max: usize) -> Result<String, &'static str> {
        let len = self.u16()? as usize;
        if len > max {
            return Err(DOOR_REFUSALS[0]);
        }
        String::from_utf8(self.take(len)?.to_vec()).map_err(|_| DOOR_REFUSALS[0])
    }

    fn path(&mut self) -> Result<Option<std::path::PathBuf>, &'static str> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(std::path::PathBuf::from(self.text(PATH_MAX)?))),
            _ => Err(DOOR_REFUSALS[0]),
        }
    }

    fn at(&mut self, names: &[&'static str]) -> Result<&'static str, &'static str> {
        let at = self.u8()? as usize;
        names.get(at).copied().ok_or(DOOR_REFUSALS[0])
    }

    fn at_end(&self) -> bool {
        self.at == self.bytes.len()
    }
}

/// A fresh set of run directories under the operator's directory `op`,
/// named by the door's own run count. A name that stands was left by an
/// earlier door that died mid-run: it is tried again with the next
/// number, a bounded few times, and never entered. The door's start
/// sweep has usually taken such leftovers already, so the first name is
/// free. Public for the laws, which drive the next ask's name the way
/// the door's run start does.
pub fn made_dirs(made: &AtomicU64, op: &Path, plugin: &str) -> Result<RunDirs, Ended> {
    for _ in 0..8 {
        let run = made.fetch_add(1, Ordering::Relaxed);
        match RunDirs::fresh(op, plugin, run, false) {
            Ok(dirs) => return Ok(dirs),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(Ended::Failed(e.into())),
        }
    }
    Err(Ended::Failed(wasmtime::Error::msg(
        "the operator's runs directory holds no free name for a run",
    )))
}

/// The run's ports, made whole for one run once: the `fs` of
/// `crate::files` over the run's roots, the `log` of `crate::lines`, and
/// the `git` and `model` of the run's one channel to its asker. The
/// `wasm` and `run` rows are not ports of the door: they link as stand
/// ins that refuse, naming the engines they wait on. The set of
/// directories the run stands in rides with the ports on one handle:
/// that handle's drop, after the bundle's last clone ends, is what
/// cleans them, which is when the invocation returns on every path it
/// ends by.
#[derive(Clone)]
struct Bundle {
    files: Files,
    chan: CoreChannel,
    lines: Lines,
    // The run's set of directories, held by handle. No code reads it:
    // the cleaning is this handle's own drop once every clone of the
    // bundle has ended, and nothing else ends the set.
    _dirs: Arc<RunDirs>,
}

impl Fs for Bundle {
    fn read(&mut self, path: &tehas_plugin_api::grant::RunPath) -> Result<Vec<u8>, Error> {
        self.files.read(path)
    }

    fn list(
        &mut self,
        path: &tehas_plugin_api::grant::RunPath,
        recursive: bool,
    ) -> Result<Vec<tehas_plugin_api::bindings::tehas::plugin::fs::Entry>, Error> {
        self.files.list(path, recursive)
    }

    fn stat(
        &mut self,
        path: &tehas_plugin_api::grant::RunPath,
    ) -> Result<tehas_plugin_api::bindings::tehas::plugin::fs::FileStat, Error> {
        self.files.stat(path)
    }

    fn write(
        &mut self,
        path: &tehas_plugin_api::grant::RunPath,
        data: Vec<u8>,
    ) -> Result<(), Error> {
        self.files.write(path, data)
    }

    fn remove(&mut self, path: &tehas_plugin_api::grant::RunPath) -> Result<(), Error> {
        self.files.remove(path)
    }

    fn is_link(&mut self, path: &tehas_plugin_api::grant::RunPath) -> Result<bool, Error> {
        self.files.is_link(path)
    }
}

impl Git for Bundle {
    fn head(&mut self) -> Result<String, Error> {
        self.chan.head()
    }

    fn default_branch(&mut self) -> Result<String, Error> {
        self.chan.default_branch()
    }

    fn diff(
        &mut self,
        base: &tehas_plugin_api::grant::Rev,
        head: &tehas_plugin_api::grant::Rev,
    ) -> Result<String, Error> {
        self.chan.diff(base, head)
    }

    fn show(
        &mut self,
        rev: &tehas_plugin_api::grant::Rev,
        path: &tehas_plugin_api::grant::RepoPath,
    ) -> Result<Vec<u8>, Error> {
        self.chan.show(rev, path)
    }

    fn tree(
        &mut self,
        rev: &tehas_plugin_api::grant::Rev,
        path: &tehas_plugin_api::grant::RepoPath,
    ) -> Result<Vec<tehas_plugin_api::bindings::tehas::plugin::git::TreeEntry>, Error> {
        self.chan.tree(rev, path)
    }

    fn blob(&mut self, sha: &tehas_plugin_api::grant::Sha) -> Result<Vec<u8>, Error> {
        self.chan.blob(sha)
    }

    fn is_ancestor(
        &mut self,
        ancestor: &tehas_plugin_api::grant::Rev,
        rev: &tehas_plugin_api::grant::Rev,
    ) -> Result<bool, Error> {
        self.chan.is_ancestor(ancestor, rev)
    }

    fn status(
        &mut self,
    ) -> Result<Vec<tehas_plugin_api::bindings::tehas::plugin::git::Change>, Error> {
        self.chan.status()
    }

    fn log(
        &mut self,
        rev: &tehas_plugin_api::grant::Rev,
        path: Option<&tehas_plugin_api::grant::RepoPath>,
        max: u32,
    ) -> Result<Vec<tehas_plugin_api::bindings::tehas::plugin::git::Commit>, Error> {
        self.chan.log(rev, path, max)
    }

    fn files(&mut self, rev: &tehas_plugin_api::grant::Rev) -> Result<Vec<String>, Error> {
        self.chan.files(rev)
    }
}

impl Log for Bundle {
    fn log(&mut self, line: String) {
        self.lines.log(line);
    }
}

impl Model for Bundle {
    fn chat(
        &mut self,
        request: ChatRequest,
    ) -> Result<tehas_plugin_api::bindings::tehas::plugin::model::ChatAnswer, Error> {
        self.chan.chat(request)
    }
}

/// The rows of `wasm` and `run` the door links itself: each answers the
/// named `unavailable`, naming the engine it waits on, and the run goes
/// on (part 1.2: a row the host cannot serve fails the call, not the
/// run). `wasm.load` and `run.module` are the rows a plugin can reach;
/// the module's own calls follow no handle, because no load hands one
/// out. `wasm.load`'s success case would carry the module's handle as a
/// number; no refusal of the door ever answers one.
pub(crate) fn add_wasm_standin<T: 'static>(imports: &mut Imports<T>) -> wasmtime::Result<()> {
    imports.func("wasm.load", |_data, (_name,): (String,)| {
        Ok((
            || -> Result<u32, Error> {
                Err(Error::Unavailable(
                    "wasm.load: the module engine of part 1.1 is not linked into the door yet"
                        .to_string(),
                ))
            },
            || (),
        ))
    })
}

/// `run.module`: the JavaScript engine's row, standing in and naming the
/// engine it waits on (issue #4200).
pub(crate) fn add_run_standin<T: 'static>(imports: &mut Imports<T>) -> wasmtime::Result<()> {
    imports.func(
        "run.module",
        |_data, (_entry, _argv, _env): (String, Vec<String>, Vec<(String, String)>)| {
            Ok((
                || -> Result<Exit, Error> {
                    Err(Error::Unavailable(
                        "run.module: the JavaScript engine is not linked into the door yet"
                            .to_string(),
                    ))
                },
                || (),
            ))
        },
    )
}

/// The door: the operator behind it, the peer every connection must
/// show, the `/etc/group` text that check reads, the operator's own
/// directory that run directories are built and cleaned under, and the
/// plugins running right now, one at most each.
pub struct Service {
    operator: Operator,
    peer: Peer,
    group_text: String,
    /// The operator's own directory, as the door's socket names it and
    /// [`check_operator_dir`] judges it.
    op: std::path::PathBuf,
    /// The number the next run's directories are named by.
    made: AtomicU64,
    started: AtomicUsize,
    running: Mutex<BTreeSet<String>>,
}

impl Service {
    /// A door for one instance: the operator that runs the runs, the
    /// peer every ask's connection must show, the `/etc/group` text read
    /// once at the door's start for that check, and the operator's own
    /// directory `op`, where each run's directories are built and its
    /// kept files stand.
    pub fn new(
        operator: Operator,
        peer: Peer,
        group_text: String,
        op: std::path::PathBuf,
    ) -> Service {
        Service {
            operator,
            peer,
            group_text,
            op,
            made: AtomicU64::new(0),
            started: AtomicUsize::new(0),
            running: Mutex::new(BTreeSet::new()),
        }
    }

    /// The engine a component is compiled with.
    fn engine(&self) -> &Engine {
        self.operator.engine()
    }

    /// The runs the operator holds right now: the door keeps no count of
    /// its own, the cap has one owner.
    pub fn running(&self) -> usize {
        self.operator.running()
    }

    /// The runs that passed the door and started.
    pub fn started(&self) -> usize {
        self.started.load(Ordering::Relaxed)
    }

    /// The peer check of one accepted connection, before any frame of its
    /// ask is read. The credentials come from the kernel: unreadable ones
    /// refuse, as nothing about a peer one cannot read is ever an answer.
    fn peer_check(&self, stream: &UnixStream) -> Result<(), &'static str> {
        let cred = cred_of(stream).map_err(|_| REFUSALS[3])?;
        accepts(&cred, &self.peer, &self.group_text)
    }

    /// One place at the door of one plugin: its name while its run
    /// lasts, so a second run of one plugin never runs beside the first.
    fn take_plugin(&self, plugin: &str) -> Option<PluginGuard<'_>> {
        let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
        if running.contains(plugin) {
            return None;
        }
        running.insert(plugin.to_string());
        Some(PluginGuard {
            service: self,
            plugin: plugin.to_string(),
        })
    }

    /// One plugin run, from this ask to the body's answer: the plugin's
    /// one place, the component compiled, the four ports linked once and
    /// the standing-in rows with them, and the run through the operator's
    /// own path. The run's channel goes whole to the run's `git` and
    /// `model` ports; its asker keeps its own end.
    ///
    /// The run's `/out` and `/work` are built fresh under the operator's
    /// own directory, and only once the cap gives a place: the
    /// directories are made inside the run's own data, so a run refused
    /// `Full` makes none, and they go with the data on every end path.
    /// The asker's roots give only product, given, feed and live; the
    /// feed is copied into the run's set, and the run keeps its files in
    /// the plugin's own directory, which no run's cleaning takes.
    fn run_with<R>(
        &self,
        ask: &Ask,
        channel: UnixStream,
        body: impl FnOnce(&mut Exports<'_, Host<Bundle>>) -> wasmtime::Result<R>,
    ) -> Result<R, Stopped> {
        let _held = self
            .take_plugin(&ask.plugin)
            .ok_or(Stopped::Ended(Ended::Full))?;
        let grants = Grants::new(ask.grants.iter().cloned());
        let _ctx = Ctx::read(&ask.ctx).map_err(|why| {
            Stopped::Ended(Ended::Failed(wasmtime::Error::msg(format!(
                "the ctx is no ctx of this api: {why}"
            ))))
        })?;
        let component = Component::new(self.engine(), &ask.component)
            .map_err(|e| Stopped::Ended(Ended::Failed(e)))?;
        let budget = Budget::new(&grants);
        let mut imports = Imports::new(&self.operator);
        add_fs(&mut imports).map_err(failed)?;
        add_log(&mut imports).map_err(failed)?;
        add_git(&mut imports).map_err(failed)?;
        add_model(&mut imports).map_err(failed)?;
        add_wasm_standin(&mut imports).map_err(failed)?;
        add_run_standin(&mut imports).map_err(failed)?;
        let limits = Limits::for_timeout(Duration::from_millis(ask.timeout_ms));
        self.started.fetch_add(1, Ordering::Relaxed);
        let op = self.op.clone();
        let plugin = ask.plugin.clone();
        let feed = ask.roots.feed.clone();
        let product = ask.roots.product.clone();
        let live = ask.roots.live.clone();
        let given = ask.roots.given.clone();
        let made = &self.made;
        self.operator
            .run_made(
                &component,
                &imports,
                limits,
                || -> Result<Host<Bundle>, Ended> {
                    let mut dirs = made_dirs(made, &op, &plugin)?;
                    if let Some(source) = feed.as_deref() {
                        dirs.place_feeds(source, &grants)
                            .map_err(|e| Ended::Failed(e.into()))?;
                    }
                    let mut roots = dirs.roots();
                    roots.product = product;
                    roots.live = live;
                    roots.given = given;
                    roots.state = Some(
                        RunDirs::plugin_state(&op, &plugin).map_err(|e| Ended::Failed(e.into()))?,
                    );
                    let bundle = Bundle {
                        files: Files::new(roots, budget.clone()),
                        chan: CoreChannel::new(channel),
                        lines: Lines::new(),
                        _dirs: Arc::new(dirs),
                    };
                    Ok(Host::with_budget(grants.clone(), bundle, budget.clone()))
                },
                body,
            )
            .map_err(Stopped::Ended)
    }

    /// One ask as the asker's `drive` asks it: the run of the ask's
    /// component, its driver called with its ctx, and the answer's
    /// bytes. An answer past `ANSWER_MAX_BYTES` is a run that failed.
    fn run(&self, ask: &Ask, channel: UnixStream) -> Result<Vec<u8>, Stopped> {
        let answer = self.run_with(ask, channel, |exports| {
            let ctx = Ctx::read(&ask.ctx).expect("run_with read the same ctx first");
            exports.drive(&ctx)
        })?;
        match answer {
            Ok(text) if text.len() <= ANSWER_MAX_BYTES => Ok(text.into_bytes()),
            Ok(_) => Err(Stopped::Ended(Ended::Failed(wasmtime::Error::msg(
                "the run's answer is past its bytes",
            )))),
            Err(e) => Err(Stopped::Ended(Ended::Failed(wasmtime::Error::msg(
                format!("the driver answered its own error: {e:?}"),
            )))),
        }
    }

    /// One connection from the peer's first byte to its answer: the
    /// check before anything is read of its ask, the ask, the channel it
    /// carries, the run, and the keyed answer. The connection is the
    /// ask's: one ask, one answer, then it is done.
    pub fn handle(&self, stream: &mut UnixStream) {
        let _ = stream.set_read_timeout(Some(ASK_WAIT));
        if let Err(why) = self.peer_check(stream) {
            let _ = write_answer(stream, 0, 0, &Answer::Peer(why));
            return;
        }
        let ask = match read_ask(stream) {
            Ok(ask) => ask,
            Err(Bad::Shape) => {
                let _ = write_answer(stream, 0, 0, &Answer::Refused(DOOR_REFUSALS[0]));
                return;
            }
            Err(_) => return,
        };
        let (key, id) = (ask.key, ask.id);
        let channel = match recv_channel(stream) {
            Ok(Some(fd)) => match channel_kind(&fd) {
                Ok(()) => UnixStream::from(fd),
                Err(why) => {
                    drop(fd);
                    let _ = write_answer(stream, key, id, &Answer::Refused(why));
                    return;
                }
            },
            Ok(None) | Err(_) => {
                let _ = write_answer(stream, key, id, &Answer::Refused(DOOR_REFUSALS[2]));
                return;
            }
        };
        let out = match self.run(&ask, channel) {
            Ok(bytes) => Answer::Returned(bytes),
            Err(stopped) => Answer::of(&stopped),
        };
        let _ = write_answer(stream, key, id, &out);
    }

    /// The accept loop: every connection gets a thread of its own, and
    /// nothing of one connection passes to another. The cap holds the
    /// runs; the threads only wait.
    pub fn serve(&self, listener: &UnixListener) -> io::Result<()> {
        let mut accept = || listener.accept().map(|(stream, _)| stream);
        self.serve_accepts(&mut accept)
    }

    /// The accept loop apart from the listener it accepts on: `serve`
    /// hands it the listener's own accepts, and a law hands it its own,
    /// so a failed accept can be made to answer what a busy host answers.
    fn serve_accepts(&self, accept: &mut dyn FnMut() -> io::Result<UnixStream>) -> io::Result<()> {
        thread::scope(|scope| -> io::Result<()> {
            loop {
                match accept() {
                    Ok(stream) => {
                        let service = self;
                        scope.spawn(move || {
                            let mut stream = stream;
                            service.handle(&mut stream);
                        });
                    }
                    Err(e) => {
                        let Some((name, pauses)) = accept_pass(&e) else {
                            return Err(e);
                        };
                        eprintln!("the door's accept answered {name}: the door goes on listening");
                        if pauses {
                            thread::sleep(ACCEPT_BACKOFF);
                        }
                    }
                }
            }
        })
    }
}

/// The accept errors the door passes with a word and goes on listening:
/// a connection gone before it was taken, a wait a signal took, and the
/// shortages of descriptors and buffers a busy host answers with. The
/// two shortages of descriptors get a short pause, since their supply
/// frees when other processes close, and a hot loop would only shout.
/// Any other accept error ends the loop as it always did.
const ACCEPT_PASSES: [(rustix::io::Errno, &str, bool); 6] = [
    (rustix::io::Errno::CONNABORTED, "ECONNABORTED", false),
    (rustix::io::Errno::INTR, "EINTR", false),
    (rustix::io::Errno::MFILE, "EMFILE", true),
    (rustix::io::Errno::NFILE, "ENFILE", true),
    (rustix::io::Errno::NOBUFS, "ENOBUFS", false),
    (rustix::io::Errno::NOMEM, "ENOMEM", false),
];

/// The pause after a shortage of descriptors, before the door accepts
/// again.
const ACCEPT_BACKOFF: Duration = Duration::from_millis(50);

/// The named pass of one accept error: its name on the host's list, and
/// whether the loop pauses before it goes on. None ends the loop.
fn accept_pass(e: &io::Error) -> Option<(&'static str, bool)> {
    let code = e.raw_os_error()?;
    ACCEPT_PASSES
        .iter()
        .find(|(errno, _, _)| errno.raw_os_error() == code)
        .map(|(_, name, pauses)| (*name, *pauses))
}

/// A plugin's place at the door, held while its run lasts.
struct PluginGuard<'a> {
    service: &'a Service,
    plugin: String,
}

impl Drop for PluginGuard<'_> {
    fn drop(&mut self) {
        let mut running = self
            .service
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        running.remove(&self.plugin);
    }
}

fn failed(e: wasmtime::Error) -> Stopped {
    Stopped::Ended(Ended::Failed(e))
}

/// The door's listener: the socket opened for it and handed as this
/// process's standard input, the way a systemd `StandardInput=socket`
/// unit hands one. The door clones it so it owns the descriptor it
/// accepts on, and keeps it only if the kernel says standard input is
/// what a door listens on: a unix stream socket someone is listening
/// on. Err names why it is not, and the door starts on nothing else.
fn listener_from_stdin() -> Result<UnixListener, String> {
    let given = std::io::stdin()
        .as_fd()
        .try_clone_to_owned()
        .map_err(|e| format!("the door's standard input does not keep: {e}"))?;
    let family = rustix::net::sockopt::socket_domain(&given)
        .map_err(|e| format!("the door's standard input is no socket: {e}"))?;
    if family != rustix::net::AddressFamily::UNIX {
        return Err(format!(
            "the door's standard input is a socket of no unix family: {family:?}"
        ));
    }
    let kind = rustix::net::sockopt::socket_type(&given)
        .map_err(|e| format!("the door's standard input is no socket: {e}"))?;
    // `getsockopt(SO_TYPE)` answers the socket's kind alone: the kernel
    // keeps `SOCK_CLOEXEC` and `SOCK_NONBLOCK` as flags of the open file,
    // never in that kind.
    if kind != rustix::net::SocketType::STREAM {
        return Err(format!(
            "the door's standard input is no stream socket: {kind:?}"
        ));
    }
    if !rustix::net::sockopt::socket_acceptconn(&given)
        .map_err(|e| format!("the door's standard input does not answer: {e}"))?
    {
        return Err("the door's standard input is a socket no one listens on".to_string());
    }
    Ok(UnixListener::from(given))
}

/// The path the door's listener is bound to, as the kernel gives it. An
/// abstract or unnamed address answers none: a door stands on a path.
fn bound_path(listener: &UnixListener) -> Result<std::path::PathBuf, String> {
    let any = rustix::net::getsockname(listener)
        .map_err(|e| format!("the door's socket does not name itself: {e}"))?;
    let addr = rustix::net::SocketAddrUnix::try_from(any)
        .map_err(|_| "the door's socket is no unix socket".to_string())?;
    let Some(path) = addr.path() else {
        return Err(
            "the door's socket answers no path: an abstract or unnamed address is no socket file"
                .to_string(),
        );
    };
    // The kernel's bytes name the path: what `path` gave is a C string
    // of them, and the trailing NUL is the C in it.
    Ok(std::path::PathBuf::from(
        <std::ffi::OsStr as std::os::unix::ffi::OsStrExt>::from_bytes(path.to_bytes()),
    ))
}

/// The instance's group: the group of the socket FILE the door listens
/// on. On a socket descriptor `fstat` answers the creating process's
/// group, not the one the host's socket settings gave the file, so the
/// door reads its own bound path and judges that file with the link not
/// followed: it must be a socket, and its group is the instance's. An
/// abstract or unnamed address is a refusal: a door stands on a path.
pub fn instance_group(listener: &UnixListener) -> Result<u32, String> {
    let path = bound_path(listener)?;
    let shown = path.display();
    let stat = rustix::fs::statat(
        rustix::fs::CWD,
        &path,
        rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
    )
    .map_err(|e| format!("the door's socket file {shown} does not read: {e}"))?;
    if rustix::fs::FileType::from_raw_mode(stat.st_mode) != rustix::fs::FileType::Socket {
        return Err(format!("the door's socket path {shown} is no socket file"));
    }
    Ok(stat.st_gid)
}

/// The operator's own directory, read from the door's socket: the socket
/// stands at `<var>/sock/op.sock`, so the operator's place is the `op`
/// directory beside `sock`. No environment name is needed: the socket
/// says where the instance's var is.
fn operator_dir(listener: &UnixListener) -> Result<std::path::PathBuf, String> {
    let path = bound_path(listener)?;
    let var = path
        .parent()
        .and_then(|sock_dir| sock_dir.parent())
        .ok_or_else(|| {
            format!(
                "the door's socket path {} stands too shallow",
                path.display()
            )
        })?;
    Ok(var.join("op"))
}

/// Whether `dir` is the operator's own directory as the instance's
/// bootstrap makes it: a directory owned by this door's own uid, standing
/// at 0700, judged with the link not followed. Err names why it is not;
/// the door starts on nothing else.
fn check_operator_dir(dir: &std::path::Path) -> Result<(), String> {
    let shown = dir.display();
    let stat = rustix::fs::statat(rustix::fs::CWD, dir, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
        .map_err(|e| format!("the operator's directory {shown} does not read: {e}"))?;
    let kind = rustix::fs::FileType::from_raw_mode(stat.st_mode);
    if kind != rustix::fs::FileType::Directory {
        return Err(format!(
            "the operator's directory {shown} is no directory: {kind:?}"
        ));
    }
    if stat.st_uid != rustix::process::getuid().as_raw() {
        return Err(format!(
            "the operator's directory {shown} is not this door's own"
        ));
    }
    let mode = stat.st_mode & 0o7777;
    if mode != 0o700 {
        return Err(format!(
            "the operator's directory {shown} stands at {mode:o}, not 0700"
        ));
    }
    Ok(())
}

/// The door as its command starts it: the socket it is given on standard
/// input, the group of that socket's file as the instance's group, and
/// the login user named to it. Err is the door's settings failing, each
/// word a reason the person can act on, and the first words are always
/// standard input's.
pub fn door_from_env() -> Result<(Service, UnixListener), String> {
    let listener = listener_from_stdin()?;
    let group_gid = instance_group(&listener)?;
    // The operator's own directory comes from the socket: the door builds
    // and cleans each run's directories under it, so it must stand as the
    // instance's bootstrap made it before the door takes its first ask.
    let op = operator_dir(&listener)?;
    check_operator_dir(&op)?;
    let var = |key: &str| std::env::var(key).ok();
    let login = var(LOGIN_UID_ENV).ok_or(format!("{LOGIN_UID_ENV} is not set"))?;
    let login_uid = login
        .parse::<u32>()
        .map_err(|_| format!("{LOGIN_UID_ENV} is no uid: {login}"))?;
    // The account files, read once for the life of the process: the peer
    // the unit admits is fixed with the socket, and the unit's restart is
    // what lets a changed file in.
    let passwd = std::fs::read_to_string("/etc/passwd")
        .map_err(|e| format!("the account file does not read: {e}"))?;
    let group_text =
        std::fs::read_to_string("/etc/group").map_err(|e| format!("the group file: {e}"))?;
    let login_name = user_of(&passwd, login_uid)
        .ok_or_else(|| format!("{LOGIN_UID_ENV} names no account in the passwd"))?;
    let group = group_of(&group_text, group_gid).ok_or_else(|| {
        format!(
            "the door socket's group {} is no one row in the group file",
            group_gid
        )
    })?;
    // The sets a killed or crashed run left under runs/ go now, once,
    // before the door takes its first ask: a stale set must not squat
    // on the operator's disk, and its name must not keep a later ask of
    // that plugin from a free name, since the door's name counter
    // starts again at zero with it. A set the sweep cannot take is
    // reported the way the cleaning reports and stands: the door starts
    // either way.
    let mut reports = Vec::new();
    let swept = crate::rundirs::sweep_stale_sets(&op.join("runs"), &mut |why| reports.push(why));
    for why in reports {
        eprintln!("tehas-operator: {why}");
    }
    if swept > 0 {
        eprintln!(
            "tehas-operator: the sweep took {swept} stale run sets from the operator's runs directory"
        );
    }
    let operator = Operator::new(RUNS).map_err(|e| format!("the operator: {e}"))?;
    Ok((
        Service::new(
            operator,
            Peer::new(login_uid, login_name, group, group_gid),
            group_text,
            op,
        ),
        listener,
    ))
}

/// The asker's read endings, as `read_answer` reports them: gone, quiet,
/// or unreadable. Each is no answer, and the asker names which.
fn stopped_of(bad: Bad) -> Stopped {
    match bad {
        Bad::Closed | Bad::Shape => Stopped::Crashed,
        Bad::Wait => Stopped::Late,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::fd::{AsFd, BorrowedFd};
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    /// A door of one's own, with its operator's directory standing under
    /// a kept temporary place at 0700 as the instance's bootstrap makes
    /// it, and its peer this process itself.
    fn law_service() -> (Service, tempfile::TempDir) {
        let keep = tempfile::tempdir().expect("the door's place");
        let op = keep.path().join("op");
        fs::create_dir_all(&op).expect("the operator's directory");
        fs::set_permissions(&op, fs::Permissions::from_mode(0o700)).expect("the door's own 0700");
        let uid = rustix::process::getuid().as_raw();
        let gid = rustix::process::getgid().as_raw();
        let service = Service::new(
            Operator::new(4).expect("an operator"),
            Peer::new(uid, "law".to_string(), "lawgrp".to_string(), gid),
            String::new(),
            op,
        );
        (service, keep)
    }

    /// The byte and the descriptor of a gift out, the way an asker sends
    /// its channel: one data byte with the descriptor as `SCM_RIGHTS`.
    fn gift(stream: &UnixStream, fd: BorrowedFd<'_>) {
        use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
        let data = [1u8];
        let iov = [std::io::IoSlice::new(&data)];
        let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
        let mut cmsg = SendAncillaryBuffer::new(&mut space);
        let fds = [fd];
        assert!(
            cmsg.push(SendAncillaryMessage::ScmRights(&fds)),
            "the gift of one descriptor does not fit"
        );
        rustix::net::sendmsg(stream, &iov, &mut cmsg, SendFlags::empty())
            .expect("the gift goes out");
    }

    #[test]
    fn the_accept_pass_list_names_its_errors_and_no_other() {
        for (errno, name, pauses) in ACCEPT_PASSES {
            let got = accept_pass(&io::Error::from_raw_os_error(errno.raw_os_error()));
            assert_eq!(
                got.map(|(n, _)| n),
                Some(name),
                "the accept error {} is not named {name}",
                errno.raw_os_error()
            );
            let (_, listed) = got.expect("the pass is on the list");
            assert_eq!(listed, pauses, "the pause of {name} reads wrong");
        }
        assert!(
            accept_pass(&io::Error::from_raw_os_error(
                rustix::io::Errno::ACCESS.raw_os_error()
            ))
            .is_none(),
            "an accept error off the list passed"
        );
        assert!(
            accept_pass(&io::Error::other("no errno at all")).is_none(),
            "an error of no errno passed"
        );
    }

    #[test]
    fn the_accept_loop_passes_its_named_errors_and_ends_on_no_other() {
        let (service, _keep) = law_service();
        let events = Arc::new(Mutex::new(Vec::new()));
        let queue = [
            (rustix::io::Errno::INTR, "EINTR"),
            (rustix::io::Errno::MFILE, "EMFILE"),
            (rustix::io::Errno::CONNABORTED, "ECONNABORTED"),
        ];
        let mut at = 0usize;
        let mut took = false;
        let mut accept = || -> io::Result<UnixStream> {
            if at < queue.len() {
                let (errno, name) = queue[at];
                events.lock().unwrap().push(name.to_string());
                at += 1;
                return Err(io::Error::from_raw_os_error(errno.raw_os_error()));
            }
            if !took {
                took = true;
                events.lock().unwrap().push("took a connection".to_string());
                let (asker, door_end) = UnixStream::pair().expect("a connection");
                drop(asker);
                return Ok(door_end);
            }
            events
                .lock()
                .unwrap()
                .push("EACCES ends the loop".to_string());
            Err(io::Error::from_raw_os_error(
                rustix::io::Errno::ACCESS.raw_os_error(),
            ))
        };
        let start = Instant::now();
        let err = service
            .serve_accepts(&mut accept)
            .expect_err("the loop ends on the error off the list");
        assert_eq!(
            err.raw_os_error(),
            Some(rustix::io::Errno::ACCESS.raw_os_error()),
            "the loop ended on something else: {err}"
        );
        assert_eq!(
            *events.lock().unwrap(),
            vec![
                "EINTR",
                "EMFILE",
                "ECONNABORTED",
                "took a connection",
                "EACCES ends the loop"
            ],
            "the accept loop did not pass its named errors and take its connection"
        );
        let waited = start.elapsed();
        assert!(
            waited >= ACCEPT_BACKOFF,
            "the shortage of descriptors took no pause: {waited:?}"
        );
        assert!(
            waited < ACCEPT_BACKOFF * 20,
            "the pause of a shortage is no short one: {waited:?}"
        );
    }

    #[test]
    fn an_accept_error_off_the_pass_list_ends_the_loop_at_once() {
        let (service, _keep) = law_service();
        let calls = Arc::new(Mutex::new(0usize));
        let counter = calls.clone();
        let mut accept = || -> io::Result<UnixStream> {
            *counter.lock().unwrap() += 1;
            Err(io::Error::from_raw_os_error(
                rustix::io::Errno::ACCESS.raw_os_error(),
            ))
        };
        let start = Instant::now();
        let err = service
            .serve_accepts(&mut accept)
            .expect_err("an accept error off the list ends the loop");
        assert_eq!(
            err.raw_os_error(),
            Some(rustix::io::Errno::ACCESS.raw_os_error()),
            "the loop ended on something else: {err}"
        );
        assert_eq!(
            *calls.lock().unwrap(),
            1,
            "the loop asked again after an accept error off the list"
        );
        assert!(
            start.elapsed() < ACCEPT_BACKOFF,
            "an accept error that asks no pause was paused on"
        );
    }

    #[test]
    fn a_channel_gift_arrives_close_on_exec() {
        let (asker, door_end) = UnixStream::pair().expect("the ask's connection");
        let (_ours, theirs) = UnixStream::pair().expect("the run's channel");
        gift(&asker, theirs.as_fd());
        drop(theirs);
        let fd = recv_channel(&door_end)
            .expect("the gift reads")
            .expect("a descriptor rides with the byte");
        let flags = rustix::io::fcntl_getfd(&fd).expect("the descriptor's flags");
        assert!(
            flags.contains(rustix::io::FdFlags::CLOEXEC),
            "the gifted channel is not close-on-exec"
        );
        assert!(
            channel_kind(&fd).is_ok(),
            "a unix stream gift answered as no channel"
        );
    }

    #[test]
    fn a_pipe_gift_is_refused_by_name() {
        let (asker, door_end) = UnixStream::pair().expect("the ask's connection");
        let (reader, writer) = rustix::pipe::pipe().expect("a pipe");
        gift(&asker, reader.as_fd());
        drop((reader, writer));
        let fd = recv_channel(&door_end)
            .expect("the gift reads")
            .expect("a descriptor rides with the byte");
        assert_eq!(
            channel_kind(&fd),
            Err(DOOR_REFUSALS[3]),
            "a pipe answered as the run's channel"
        );
    }

    #[test]
    fn a_datagram_gift_is_refused_by_name() {
        let (asker, door_end) = UnixStream::pair().expect("the ask's connection");
        let (_kept, gift_end) = rustix::net::socketpair(
            rustix::net::AddressFamily::UNIX,
            rustix::net::SocketType::DGRAM,
            rustix::net::SocketFlags::empty(),
            None,
        )
        .expect("a datagram pair");
        gift(&asker, gift_end.as_fd());
        drop((_kept, gift_end));
        let fd = recv_channel(&door_end)
            .expect("the gift reads")
            .expect("a descriptor rides with the byte");
        assert_eq!(
            channel_kind(&fd),
            Err(DOOR_REFUSALS[3]),
            "a datagram answered as the run's channel"
        );
    }

    /// The operator's directory the door starts on: this uid's own,
    /// standing at 0700, judged with the link not followed. Each law
    /// names the refusal it expects, not only that there is one.
    #[test]
    fn a_missing_operators_directory_is_refused_by_name() {
        let keep = tempfile::tempdir().expect("a place beside the directory");
        let gone = keep.path().join("op");
        let why = check_operator_dir(&gone).expect_err("a directory that is not there is refused");
        assert!(
            why.contains("does not read"),
            "the refusal of a missing directory does not name it: {why}"
        );
    }

    #[test]
    fn a_link_for_the_operators_directory_is_refused_without_follow() {
        let keep = tempfile::tempdir().expect("a place for the directory and its link");
        let good = keep.path().join("op");
        fs::create_dir_all(&good).expect("the good directory");
        fs::set_permissions(&good, fs::Permissions::from_mode(0o700)).expect("the good mode");
        let link = keep.path().join("op-link");
        std::os::unix::fs::symlink(&good, &link).expect("the link to the good directory");
        let why = check_operator_dir(&link).expect_err("a link is no operator's directory");
        assert!(
            why.contains("is no directory"),
            "the refusal of a link does not name it: {why}"
        );
        assert!(
            good.exists(),
            "the check read through the link to the directory behind it"
        );
    }

    #[test]
    fn an_operators_directory_of_the_wrong_mode_is_refused_by_name() {
        for mode in [0o755u32, 0o770] {
            let keep = tempfile::tempdir().expect("a place for the directory");
            let dir = keep.path().join("op");
            fs::create_dir_all(&dir).expect("the directory");
            fs::set_permissions(&dir, fs::Permissions::from_mode(mode))
                .expect("the wrong mode stands");
            let why = check_operator_dir(&dir).expect_err(
                "a directory of the wrong mode is refused: the mode must be exactly 0700",
            );
            assert!(
                why.contains("not 0700"),
                "the refusal of mode {mode:o} does not name the mode: {why}"
            );
        }
    }

    #[test]
    fn an_operators_directory_of_another_uid_is_refused_by_name() {
        if rustix::process::getuid().as_raw() == 0 {
            eprintln!(
                "skipped: the law runs as root, where no directory is another uid's own; \
                 the refusal stands for every other door"
            );
            return;
        }
        // A directory that exists and belongs to root, the one such
        // place every host has.
        let why = check_operator_dir(Path::new("/"))
            .expect_err("the door may not start on another uid's directory");
        assert!(
            why.contains("not this door's own"),
            "the refusal of another uid does not name it: {why}"
        );
    }

    #[test]
    fn the_door_starts_on_its_own_0700_operators_directory() {
        let keep = tempfile::tempdir().expect("a place for the directory");
        let dir = keep.path().join("op");
        fs::create_dir_all(&dir).expect("the directory");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).expect("the door's own mode");
        check_operator_dir(&dir).expect("the door's own 0700 directory is accepted");
    }

    /// One ask of the door through its own path, with a gift that is
    /// no stream socket: the whole ask frame goes out first, then the
    /// gift as `SCM_RIGHTS`, and the door's keyed answer comes back.
    fn answer_to_gift(fd: BorrowedFd<'_>) -> Answer {
        let (service, _keep) = law_service();
        let (mut asker, mut door_end) = UnixStream::pair().expect("the ask's connection");
        let mut ask = Ask::new(
            "law".to_string(),
            Vec::new(),
            30_000,
            r#"{"trigger":"gate"}"#.to_string(),
            Roots::new(""),
            Vec::new(),
        );
        ask.key = 7;
        ask.id = 3;
        write_ask(&mut asker, &ask).expect("the ask goes out");
        gift(&asker, fd);
        service.handle(&mut door_end);
        // The door answers on the connection it read the ask from: the
        // answer arrives on the asker's end, which stays open for it.
        let (key, id, answer) = read_answer_at(&mut asker).expect("an answer comes back");
        assert_eq!((key, id), (7, 3), "the answer does not echo its ask");
        answer
    }

    /// The door judges the gift on its own ask path, not only at the
    /// read: a pipe and a datagram are each refused by name before the
    /// run is attempted.
    #[test]
    fn the_ask_path_refuses_a_pipe_gift_by_name() {
        let (reader, writer) = rustix::pipe::pipe().expect("a pipe");
        let answer = answer_to_gift(reader.as_fd());
        match answer {
            Answer::Refused(why) => assert_eq!(
                why, DOOR_REFUSALS[3],
                "the door refused the pipe gift for another reason"
            ),
            other => panic!("the door took a pipe gift as the run's channel: {other:?}"),
        }
        drop((reader, writer));
    }

    #[test]
    fn the_ask_path_refuses_a_datagram_gift_by_name() {
        let (_kept, gift_end) = rustix::net::socketpair(
            rustix::net::AddressFamily::UNIX,
            rustix::net::SocketType::DGRAM,
            rustix::net::SocketFlags::empty(),
            None,
        )
        .expect("a datagram pair");
        let answer = answer_to_gift(gift_end.as_fd());
        match answer {
            Answer::Refused(why) => assert_eq!(
                why, DOOR_REFUSALS[3],
                "the door refused the datagram gift for another reason"
            ),
            other => panic!("the door took a datagram gift as the run's channel: {other:?}"),
        }
        drop((_kept, gift_end));
    }

    /// The socket at `<var>/sock/op.sock` names the operator's place
    /// `<var>/op`, read from the listener's own bound path.
    #[test]
    fn the_socket_names_the_operators_directory_beside_the_sock() {
        let keep = tempfile::tempdir().expect("a place for the socket");
        let sock_dir = keep.path().join("sock");
        fs::create_dir_all(&sock_dir).expect("the sock directory");
        let listener = UnixListener::bind(sock_dir.join("op.sock")).expect("the door's socket");
        let op = operator_dir(&listener).expect("the socket names the operator's place");
        assert_eq!(
            op,
            keep.path().join("op"),
            "the socket at <var>/sock/op.sock must name <var>/op"
        );
    }
}
