//! The door's wire: the frame every ask of a plugin run rides, its
//! answer's frame, and the asker's side of the door (plugin spec 10.5
//! and 10.10, floating part 1.2). The door itself — the peer check, the
//! cap, the run — stands in `tehas-operator`; the wire stands here,
//! beside the gate whose readings its endings map to, the way
//! [`channel`](super::channel) owns the codec of a run's core channel.
//! Nothing here reaches wasmtime: the run's own endings arrive from the
//! operator as this module's [`Ended`], and every one of them, with the
//! door's own, is a gate's
//! [`NoAnswer`](crate::plugin::gate::NoAnswer), never an answer.
//!
//! A frame is the fixed head of [`HEAD_LEN`] bytes — version, kind, key,
//! call id and body length, the numbers little endian — and a body whose
//! every length is read against its cap before a byte of it is taken.
//! The reply carries the `key` and the call id of its ask, so a reply
//! left over from an earlier ask can never be read as this ask's answer
//! (#4219): [`ask`] reads an answer only when both match, and drops
//! every other.

use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::plugin::gate::{self, Gated, NoAnswer, Reply};

/// The one version of the door's own frame. A frame of any other is
/// refused.
const VERSION: u8 = 2;

/// The two frames of the door: the ask in, the answer out.
pub const KIND_ASK: u8 = 1;
pub const KIND_ANSWER: u8 = 2;

/// The fixed head of a door frame: version, kind, key, call id and body
/// length, eighteen bytes, the numbers little endian.
const HEAD_LEN: usize = 18;

/// The most bytes a door frame's body may hold: a whole component with
/// room for the ask's every other part.
const BODY_MAX: usize = 24 << 20;

/// The largest component the door compiles. Past it the ask is refused:
/// a dist module is held to its own bytes by the vetting, and 16 MiB
/// leaves room past every vetted plugin.
pub const COMPONENT_MAX: usize = 16 << 20;

/// The most files of a script one ask carries.
pub const FILES_MAX: usize = 1024;

/// The most modules one ask carries: the run's module budget of part 1.1,
/// so an ask never carries more than a run could load.
pub const MODULES_MAX: usize = 16;

/// The largest one module's bytes: part 1.1 holds each module to 8 MiB.
pub const MODULE_BYTES_MAX: usize = 8 << 20;

/// The longest plugin name and grant word.
pub const NAME_MAX: usize = 64;

/// The most grants one ask may carry: the manifest's whole asks list.
pub const GRANTS_MAX: usize = 32;

/// The longest ctx text: the schema's own room for the item's fields.
pub const CTX_MAX: usize = 64 << 10;

/// The longest path one ask names.
pub const PATH_MAX: usize = 1024;

/// The most bytes of a run's returned answer. A whole gate answer is
/// under 1 KiB (`tehas_core::plugin::gate`); past this the run failed.
pub const ANSWER_MAX_BYTES: usize = 64 << 10;

/// The longest reason an answer may carry for the asker's log.
const REASON_MAX: usize = 1 << 10;

/// The name of the door's socket in its directory, the one name the asker
/// and the operator's socket unit read.
pub const DOOR_SOCKET: &str = "op.sock";

/// The door's socket path: [`DOOR_SOCKET`] in `dir`, which
/// [`supervise::door_socket`](crate::plugin::supervise::door_socket) finds
/// for an instance.
pub fn door_sock_path(dir: &Path) -> PathBuf {
    dir.join(DOOR_SOCKET)
}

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

/// The limit a trapped run passed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Memory,
    Time,
    Fuel,
}

impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Cause::Memory => "memory",
            Cause::Time => "time",
            Cause::Fuel => "fuel",
        })
    }
}

/// How a run ended other than with its answer, as the door tells it. The
/// operator's own endings arrive as these: a failed run rides the wire
/// as its words, and nothing here names wasmtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Every slot was taken; the run did not start.
    Full,
    /// The run passed a limit and was trapped.
    Trapped(Cause),
    /// The run failed on its own, told in words.
    Failed(String),
}

impl Ended {
    /// The way a gate asking this run got no answer: each ending holds the
    /// gate (part 1.2), and none reads as an answer.
    pub fn no_answer(&self) -> NoAnswer {
        match self {
            Ended::Full => NoAnswer::Busy,
            Ended::Trapped(_) => NoAnswer::Trapped,
            Ended::Failed(_) => NoAnswer::Failed,
        }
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
    pub fn no_answer(&self) -> NoAnswer {
        match self {
            Stopped::Peer(_) => NoAnswer::Down,
            Stopped::Refused(_) => NoAnswer::Down,
            Stopped::Ended(ended) => ended.no_answer(),
            Stopped::Down => NoAnswer::Down,
            Stopped::Crashed => NoAnswer::Crashed,
            Stopped::Late => NoAnswer::Late,
        }
    }
}

/// The eight ways a run's typed grants ride the wire. The words are the
/// wire's own; the operator judges the names they carry when it turns
/// them back into its typed grants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Grant {
    Product,
    History,
    Keep,
    /// `model:<tokens>`, the run's token budget.
    Model {
        tokens: u32,
    },
    /// `feed:<name>`, as the manifest spells it.
    Feed(String),
    /// The index of the run's `live:<name>` in the closed list.
    Live(u8),
    /// `files:<n>`: the given files of at most `issues` issues a run.
    Files {
        issues: u32,
    },
    /// A WebAssembly module the manifest lists, for `wasm.load`.
    Module(String),
}

/// The wire word of each grant's kind.
const G_PRODUCT: u8 = 0;
const G_HISTORY: u8 = 1;
const G_KEEP: u8 = 2;
const G_MODEL: u8 = 3;
const G_FEED: u8 = 4;
const G_LIVE: u8 = 5;
const G_FILES: u8 = 6;
const G_MODULE: u8 = 7;

/// The words of the eight kinds, in kind order.
const G_WORDS: [u8; 8] = [
    G_PRODUCT, G_HISTORY, G_KEEP, G_MODEL, G_FEED, G_LIVE, G_FILES, G_MODULE,
];

impl Grant {
    /// The word that names this grant's kind on the wire.
    pub fn to_word(&self) -> u8 {
        match self {
            Grant::Product => G_PRODUCT,
            Grant::History => G_HISTORY,
            Grant::Keep => G_KEEP,
            Grant::Model { .. } => G_MODEL,
            Grant::Feed(..) => G_FEED,
            Grant::Live(..) => G_LIVE,
            Grant::Files { .. } => G_FILES,
            Grant::Module(..) => G_MODULE,
        }
    }

    /// The kind a wire word names, as its index among the eight: none
    /// where the word names no kind.
    pub fn from_word(word: u8) -> Option<usize> {
        G_WORDS.iter().position(|w| *w == word)
    }

    /// This grant on the wire: its word, then its payload.
    fn encode(&self, body: &mut Vec<u8>) -> Result<(), &'static str> {
        body.push(self.to_word());
        match self {
            Grant::Product | Grant::History | Grant::Keep => {}
            Grant::Model { tokens } => body.extend_from_slice(&tokens.to_le_bytes()),
            Grant::Feed(name) => bounded(body, name, NAME_MAX)?,
            Grant::Live(at) => body.push(*at),
            Grant::Files { issues } => body.extend_from_slice(&issues.to_le_bytes()),
            Grant::Module(name) => bounded(body, name, NAME_MAX)?,
        }
        Ok(())
    }

    /// The grant a frame's body opens with: its word, then its payload,
    /// every length read against its cap before a byte of it is taken.
    /// The names a `feed` or a `module` carries ride as text; the
    /// operator judges them when it turns the grant back into its own.
    fn decode(r: &mut Reader<'_>) -> Result<Grant, &'static str> {
        let at = Grant::from_word(r.u8()?).ok_or(DOOR_REFUSALS[0])?;
        match at {
            0 => Ok(Grant::Product),
            1 => Ok(Grant::History),
            2 => Ok(Grant::Keep),
            3 => Ok(Grant::Model { tokens: r.u32()? }),
            4 => Ok(Grant::Feed(r.text(NAME_MAX)?)),
            5 => Ok(Grant::Live(r.u8()?)),
            6 => Ok(Grant::Files { issues: r.u32()? }),
            7 => Ok(Grant::Module(r.text(NAME_MAX)?)),
            _ => Err(DOOR_REFUSALS[0]),
        }
    }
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
    pub plugin: String,
    /// The run's grants, as the wire carries them.
    pub grants: Vec<Grant>,
    /// The run's time, in milliseconds, as the manifest's `timeout`.
    pub timeout_ms: u64,
    /// The run's ctx, as api/plugin-ctx.schema.json gives it.
    pub ctx: String,
    /// The narrow view core prepared, given by the asker or none.
    pub product: Option<PathBuf>,
    /// The directory of the run's feed files, given by the asker or none.
    pub feed: Option<PathBuf>,
    /// The directory of the live files core serves, or none.
    pub live: Option<PathBuf>,
    /// The directory of the given files, one per issue, or none.
    pub given: Option<PathBuf>,
    /// What the run runs.
    pub code: Code,
    /// The core modules the manifest lists, which the ask carries:
    /// `wasm.load` answers a module only for a name carried here, and
    /// `run.module` runs only a program carried here. A compiled
    /// component's ask carries none: a component loads no other module.
    pub modules: Vec<ModuleBytes>,
}

/// One core module the ask carries: the name the manifest gives it, and
/// its bytes. The operator reads no repository: `wasm.load` and
/// `run.module` answer only the modules the ask carried, so a JavaScript
/// plugin can run what its manifest lists (part 1.1). The gate reads
/// these at the pinned commit and draws their bytes from the same budget
/// as the script, so an ask never holds more than the door could carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleBytes {
    /// The name the manifest's `wasm` table gives the module.
    pub name: String,
    /// The module's bytes: [`MODULE_BYTES_MAX`] at most, and the ask's
    /// modules together [`COMPONENT_MAX`] at most.
    pub bytes: Vec<u8>,
}

/// The code of one run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Code {
    /// A compiled component of the plugin world.
    Component(Vec<u8>),
    /// JavaScript, which the operator joins and loads into its engine: the
    /// entry's path in `dist/`, and each file it may import by its path.
    Script {
        entry: String,
        files: Vec<(String, String)>,
    },
}

impl From<Vec<u8>> for Code {
    fn from(component: Vec<u8>) -> Code {
        Code::Component(component)
    }
}

impl Code {
    /// The bytes of code it carries, which [`COMPONENT_MAX`] holds.
    pub fn bytes(&self) -> usize {
        match self {
            Code::Component(bytes) => bytes.len(),
            Code::Script { files, .. } => files.iter().map(|(_, text)| text.len()).sum(),
        }
    }

    fn encode(&self, body: &mut Vec<u8>) -> Result<(), &'static str> {
        match self {
            Code::Component(bytes) => {
                body.push(0);
                bounded32(body, bytes, COMPONENT_MAX)
            }
            Code::Script { entry, files } => {
                body.push(1);
                bounded(body, entry, PATH_MAX)?;
                if files.len() > FILES_MAX {
                    return Err(DOOR_REFUSALS[0]);
                }
                body.extend_from_slice(&(files.len() as u16).to_le_bytes());
                let mut left = COMPONENT_MAX;
                for (path, text) in files {
                    bounded(body, path, PATH_MAX)?;
                    bounded32(body, text.as_bytes(), left)?;
                    left -= text.len();
                }
                Ok(())
            }
        }
    }

    fn decode(r: &mut Reader<'_>) -> Result<Code, &'static str> {
        match r.u8()? {
            0 => Ok(Code::Component(r.bytes(COMPONENT_MAX)?)),
            1 => {
                let entry = r.text(PATH_MAX)?;
                let count = r.count(FILES_MAX)?;
                let mut files = Vec::with_capacity(count);
                let mut left = COMPONENT_MAX;
                for _ in 0..count {
                    let path = r.text(PATH_MAX)?;
                    let text = String::from_utf8(r.bytes(left)?).map_err(|_| DOOR_REFUSALS[0])?;
                    left -= text.len();
                    files.push((path, text));
                }
                Ok(Code::Script { entry, files })
            }
            _ => Err(DOOR_REFUSALS[0]),
        }
    }
}

impl Ask {
    /// One ask whole: the plugin's name, the run's grants, time and
    /// ctx, and the code to run. The asker's four roots ride
    /// as its own fields: the run's `out`, `work` and `state` are the
    /// door's own and are not sent. The asker sets `key` and `id` on the
    /// ask itself: they tie its answer.
    pub fn new(
        plugin: String,
        grants: Vec<Grant>,
        timeout_ms: u64,
        ctx: String,
        code: impl Into<Code>,
    ) -> Ask {
        Ask {
            key: 0,
            id: 0,
            plugin,
            grants,
            timeout_ms,
            ctx,
            product: None,
            feed: None,
            live: None,
            given: None,
            code: code.into(),
            modules: Vec::new(),
        }
    }

    /// The bytes of this ask as one door frame.
    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        let mut body = Vec::new();
        bounded(&mut body, &self.plugin, NAME_MAX)?;
        if self.grants.len() > GRANTS_MAX {
            return Err(DOOR_REFUSALS[0]);
        }
        body.extend_from_slice(&(self.grants.len() as u16).to_le_bytes());
        for grant in &self.grants {
            grant.encode(&mut body)?;
        }
        body.extend_from_slice(&self.timeout_ms.to_le_bytes());
        bounded32(&mut body, self.ctx.as_bytes(), CTX_MAX)?;
        // The asker's roots give only product, feed, live and given: the
        // run's /out and /work are built by the door and the plugin's
        // kept files are the door's to keep, so those three leave the
        // wire and no ask can name them.
        opt_path(&mut body, self.product.as_deref())?;
        opt_path(&mut body, self.feed.as_deref())?;
        opt_path(&mut body, self.live.as_deref())?;
        opt_path(&mut body, self.given.as_deref())?;
        self.code.encode(&mut body)?;
        // The modules ride whole: the count is read against its cap and
        // every size against its cap and what the total leaves, before
        // a byte of any of them is taken.
        if self.modules.len() > MODULES_MAX {
            return Err(DOOR_REFUSALS[0]);
        }
        body.extend_from_slice(&(self.modules.len() as u16).to_le_bytes());
        let mut left = COMPONENT_MAX;
        for module in &self.modules {
            bounded(&mut body, &module.name, NAME_MAX)?;
            bounded32(&mut body, &module.bytes, MODULE_BYTES_MAX.min(left))?;
            left -= module.bytes.len();
        }
        // The body's own bound is the door's reading bound: an ask whose
        // parts sum past it is no ask, and the asker never sends bytes
        // the door would refuse before reading them.
        if body.len() > BODY_MAX {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(frame(KIND_ASK, self.key, self.id, &body))
    }

    /// The ask of one door frame's body, every length read against its
    /// cap before a byte of it is taken.
    pub fn decode(body: &[u8]) -> Result<Ask, &'static str> {
        let mut r = Reader::new(body);
        let plugin = r.text(NAME_MAX)?;
        let count = r.count(GRANTS_MAX)?;
        let mut grants = Vec::with_capacity(count);
        for _ in 0..count {
            grants.push(Grant::decode(&mut r)?);
        }
        let timeout_ms = r.u64()?;
        let ctx = String::from_utf8(r.bytes(CTX_MAX)?).map_err(|_| DOOR_REFUSALS[0])?;
        // The wire carries only the asker's four roots: the door builds
        // the run's /out and /work and keeps the plugin's /state, so an
        // ask names none of them and none of them reads back.
        let product = r.path()?;
        let feed = r.path()?;
        let live = r.path()?;
        let given = r.path()?;
        let code = Code::decode(&mut r)?;
        let count = r.count(MODULES_MAX)?;
        let mut modules = Vec::with_capacity(count);
        let mut left = COMPONENT_MAX;
        for _ in 0..count {
            let name = r.text(NAME_MAX)?;
            let bytes = r.bytes(MODULE_BYTES_MAX.min(left))?;
            left -= bytes.len();
            modules.push(ModuleBytes { name, bytes });
        }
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
            product,
            feed,
            live,
            given,
            code,
            modules,
        })
    }
}

/// The door's answer of one ask. Every answer echoes its ask's `key` and
/// `id`: the asker reads an answer only when both match its ask, so a
/// reply left by an earlier ask is dropped, never kept.
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub fn of(stopped: &Stopped) -> Answer {
        match stopped {
            Stopped::Peer(why) => Answer::Peer(why),
            Stopped::Refused(why) => Answer::Refused(why),
            Stopped::Ended(Ended::Full) => Answer::Full,
            Stopped::Ended(Ended::Trapped(cause)) => Answer::Trapped(*cause),
            Stopped::Ended(Ended::Failed(reason)) => Answer::Failed(reason.clone()),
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

/// Why reading a door frame ended: the peer is gone, the peer is quiet
/// past its deadline, or the bytes are no frame of the door. None of the
/// three ever reads as an answer.
#[derive(Debug)]
pub enum Bad {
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
pub fn read_head(stream: &mut UnixStream) -> Result<(u8, u64, u32, usize), Bad> {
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
pub fn read_exact(stream: &mut UnixStream, buf: &mut [u8]) -> Result<(), Bad> {
    match stream.read_exact(buf) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Err(Bad::Closed),
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => Err(Bad::Wait),
        Err(_) => Err(Bad::Closed),
    }
}

/// The whole answer of the next frame: its ask's key and id, and the
/// answer. Err(Wait) says nothing came in time; Err(Shape) says what came
/// is no answer of the door, and Err(Closed) that the stream ended before
/// one came. An answer always carries its key and id: there is no answer
/// without them, so nothing here reads as `None`.
pub fn read_answer_at(stream: &mut UnixStream) -> Result<(u64, u32, Answer), Bad> {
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
pub fn write_frame(stream: &mut UnixStream, bytes: &[u8]) -> io::Result<()> {
    stream.write_all(bytes)?;
    stream.flush()
}

/// The asker's whole ask out, as one door frame. The run's channel
/// follows it as a gift of the same stream, gifted by the asker itself.
pub fn write_ask(stream: &mut UnixStream, ask: &Ask) -> io::Result<()> {
    write_frame(stream, &ask.encode().map_err(io::Error::other)?)
}

/// The asker's read endings, as `read_answer` reports them: gone, quiet,
/// or unreadable. Each is no answer, and the asker names which.
fn stopped_of(bad: Bad) -> Stopped {
    match bad {
        Bad::Closed | Bad::Shape => Stopped::Crashed,
        Bad::Wait => Stopped::Late,
    }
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

fn opt_path(body: &mut Vec<u8>, path: Option<&Path>) -> Result<(), &'static str> {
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

    fn path(&mut self) -> Result<Option<PathBuf>, &'static str> {
        match self.u8()? {
            0 => Ok(None),
            1 => Ok(Some(PathBuf::from(self.text(PATH_MAX)?))),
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

/// The run's channel gifted over the asker's stream: one `SCM_RIGHTS`
/// hop. The byte is there so the message that carries the descriptor
/// carries something; the asker gives away one end of the pair and
/// answers on the other. The door takes the byte and the descriptor
/// together in one message, after its ask frame and before it runs.
fn send_channel(stream: &UnixStream, channel: &UnixStream) -> io::Result<()> {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
    let data = [0u8; 1];
    let iov = [std::io::IoSlice::new(&data)];
    let fds = [channel.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmRights(&fds)) {
        return Err(io::Error::other("no room for the channel's descriptor"));
    }
    rustix::net::sendmsg(stream, &iov, &mut control, SendFlags::empty())
        .map_err(io::Error::from)
        .map(|_| ())
}

/// The asker's own bound on opening the door: a socket that stands there
/// with a backlog full of asks its door will not read must not stand in
/// the asker's way forever. A connection the kernel will not hand over in
/// this time is as gone as a socket that was never there: `Down`.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

/// Open the door: the asker's connection to the door's socket, bound by
/// [`CONNECT_TIMEOUT`]. Err names it `Down`: nobody is listening where the
/// door should be, and a door that cannot be reached in its own time
/// answers none, which is no answer (part 1.2), never a pass. The dial
/// rides the same host the credentialed send rides: the socket is opened
/// nonblocking, a pending dial is waited for with poll only to the bound,
/// and the kernel's own verdict on the dial — refused, or a backlog full
/// of asks the door will not read — lands as `Down`, never as a wait
/// without one.
pub fn connect(path: &Path) -> Result<UnixStream, Stopped> {
    use rustix::event::{poll, PollFd, PollFlags, Timespec};
    use rustix::io::Errno;
    use rustix::net::sockopt::socket_error;
    use rustix::net::{
        connect as dial, socket_with, AddressFamily, SocketAddrUnix, SocketFlags, SocketType,
    };

    let at = SocketAddrUnix::new(path).map_err(|_| Stopped::Down)?;
    let sock = socket_with(
        AddressFamily::UNIX,
        SocketType::STREAM,
        SocketFlags::NONBLOCK | SocketFlags::CLOEXEC,
        None,
    )
    .map_err(|_| Stopped::Down)?;
    match dial(&sock, &at) {
        Ok(()) | Err(Errno::ISCONN) => {}
        // A unix dial against a listening socket usually lands on the
        // first call; a pending one — the kernel is waiting out a full
        // backlog — rides poll, never a blocking wait of its own.
        Err(Errno::INPROGRESS) | Err(Errno::INTR) | Err(Errno::AGAIN) => {
            let until = Instant::now() + CONNECT_TIMEOUT;
            loop {
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(Stopped::Down);
                }
                let timeout = Timespec {
                    tv_sec: left.as_secs() as _,
                    tv_nsec: left.subsec_nanos() as _,
                };
                let mut fds = [PollFd::new(&sock, PollFlags::OUT)];
                match poll(&mut fds, Some(&timeout)) {
                    Ok(0) => return Err(Stopped::Down),
                    Ok(_) => break,
                    // A handled signal only interrupts the wait; the bound
                    // lives in the clock above, so the poll starts again.
                    Err(Errno::INTR) => continue,
                    Err(_) => return Err(Stopped::Down),
                }
            }
        }
        Err(_) => return Err(Stopped::Down),
    }
    // Writable can carry the kernel's verdict too: a refused dial and a
    // dial through a full backlog both surface here as the socket's own
    // error, and both mean the same thing to the asker as a socket that
    // was never there.
    socket_error(&sock)
        .map_err(|_| Stopped::Down)?
        .map_err(|_| Stopped::Down)?;
    // The asker reads and writes the stream in its own time, with its own
    // timeouts: the dial's nonblocking goes away with the dial.
    let stream = UnixStream::from(sock);
    stream.set_nonblocking(false).map_err(|_| Stopped::Down)?;
    Ok(stream)
}

/// How a gate reads one ask of the operator: the bytes of an answer that
/// came back, or the way the ask ended with none. Only bytes that read as
/// an allow of this api allow (part 1.2); every way of no answer, the
/// door's own included, holds the act, whatever the grant's policy.
pub fn gate_of(answer: Result<&[u8], &Stopped>) -> Gated {
    match answer {
        Ok(bytes) => gate::gated(Reply::Returned(bytes)),
        Err(stopped) => gate::gated(Reply::NoAnswer(stopped.no_answer())),
    }
}

/// The door's own answer of one ask, for the asker: mapped from the
/// door's frame to the asker's endings. The one mapping, kept here where
/// the asker reads, so no caller shapes the hold on its own.
fn mapped(answer: Answer) -> Result<Vec<u8>, Stopped> {
    match answer {
        Answer::Returned(bytes) => Ok(bytes),
        Answer::Peer(why) => Err(Stopped::Peer(why)),
        Answer::Refused(why) => Err(Stopped::Refused(why)),
        Answer::Full => Err(Stopped::Ended(Ended::Full)),
        Answer::Trapped(cause) => Err(Stopped::Ended(Ended::Trapped(cause))),
        Answer::Failed(reason) => Err(Stopped::Ended(Ended::Failed(reason))),
    }
}

/// One ask of the door, on a connection of its own, and the run's channel
/// to carry with it: the asker keeps the other end of `channel` and
/// answers its frames as core does (the git rows and the model row). An
/// answer is read only when it carries this ask's `key` and its id: any
/// other is dropped and the read goes on. The connection ending before a
/// matching answer, or an answer that comes cut, is `Crashed`; silence
/// past `limit` is `Late`; the answer's own bytes come back as `Ok`.
///
/// `limit` bounds the whole ask, every part of it: the write of the ask
/// and its channel shares the bound, so a door that accepts and never
/// reads cannot hold the asker's bytes in its buffer forever; and the
/// reads share one bound too, so a door that dribbles frames the asker
/// must drop can hold the read no longer than `limit` all told, however
/// many frames it sends.
pub fn ask(
    stream: &mut UnixStream,
    a: &Ask,
    channel: &UnixStream,
    limit: Duration,
) -> Result<Vec<u8>, Stopped> {
    let deadline = Instant::now() + limit;
    stream
        .set_read_timeout(Some(limit))
        .map_err(|_| Stopped::Crashed)?;
    // The ask and its channel go out whole, and within the ask's own
    // bound: a door that accepts and never reads its backlog holds the
    // write, and that is the door's silence, not the asker's endless wait.
    // A write or a send that fails or stalls ends the ask at once, with
    // the ending a failed read of the same stream answers: nothing went
    // out, so nothing waits.
    stream
        .set_write_timeout(Some(limit))
        .map_err(|_| Stopped::Crashed)?;
    write_ask(stream, a).map_err(|_| Stopped::Crashed)?;
    send_channel(stream, channel).map_err(|_| Stopped::Crashed)?;
    loop {
        // The bound is the ask's whole life, not each read's: what is
        // left of it bounds the next read, and when nothing is left the
        // answer that never came is `Late`, however lively the frames
        // that passed were.
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Stopped::Late);
        }
        stream
            .set_read_timeout(Some(left))
            .map_err(|_| Stopped::Crashed)?;
        match read_answer(stream) {
            Ok((key, id, answer)) if key == a.key && id == a.id => return mapped(answer),
            // The door's own refusal of a peer or an ask it never read:
            // the door cannot know this ask's key when it answers, so it
            // answers at key 0 and id 0. Only the two answers it can
            // write before reading an ask — a peer refusal and a door
            // refusal — stand unkeyed; any other is a reply of some run
            // and must carry its ask's key, or it is dropped like any
            // other. A refusal read early can only harden the ending,
            // never soften it, so it is taken.
            Ok((0, 0, answer)) if matches!(answer, Answer::Peer(_) | Answer::Refused(_)) => {
                return mapped(answer)
            }
            // A reply of another ask, whole or left from before a
            // restart: dropped, and the read goes on (the rule of
            // #4219).
            Ok(_) => continue,
            Err(stopped) => return Err(stopped),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ask, connect, door_sock_path, gate_of, read_answer, read_head, write_ask, Answer, Ask,
        Cause, Code, Ended, ModuleBytes, Stopped, BODY_MAX, COMPONENT_MAX, DOOR_REFUSALS,
        DOOR_SOCKET, HEAD_LEN, KIND_ASK, MODULES_MAX, MODULE_BYTES_MAX, REFUSALS,
    };
    use crate::plugin::gate::{Gated, NoAnswer};
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};
    use std::thread;
    use std::time::{Duration, Instant};

    fn law_ask(key: u64) -> Ask {
        let mut a = Ask::new(
            "law".to_string(),
            vec![],
            30_000,
            r#"{"trigger":"gate"}"#.to_string(),
            b"(component)".to_vec(),
        );
        a.key = key;
        a.id = 1;
        a
    }

    /// The door's own frame round trip: an ask written whole reads back
    /// as the same ask, and an answer written at its key and id reads
    /// back as that answer at that key and id.
    #[test]
    fn a_door_frame_round_trips_an_ask_and_its_answer() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let a = law_ask(42);
        write_ask(&mut asker, &a).expect("the ask goes out");
        let (kind, key, id, len) = read_head(&mut door_end).expect("a head reads");
        assert_eq!(
            (kind, key, id),
            (KIND_ASK, 42, 1),
            "the head echoes its ask"
        );
        let mut body = vec![0u8; len];
        door_end.read_exact(&mut body).expect("the body reads");
        let back = Ask::decode(&body).expect("the ask reads back");
        assert_eq!(back.plugin, a.plugin, "the plugin rode wrong");
        assert_eq!(back.timeout_ms, a.timeout_ms, "the time rode wrong");
        assert_eq!(back.ctx, a.ctx, "the ctx rode wrong");
        assert_eq!(back.code, a.code, "the component rode wrong");
        // The answer goes back the same way, keyed to its ask.
        let frame = Answer::Returned(b"answer".to_vec())
            .encode(42, 1)
            .expect("an answer frames");
        door_end.write_all(&frame).expect("the answer goes out");
        let (key, id, answer) = read_answer(&mut asker).expect("the answer reads");
        assert_eq!((key, id), (42, 1), "the answer does not echo its ask");
        assert_eq!(answer, Answer::Returned(b"answer".to_vec()));
    }

    /// The modules of an ask ride whole (part 1.1, #3298): the operator
    /// reads no repository, so what the gate read at the pin is what the
    /// run can load. An ask with modules writes and reads back the same
    /// ask, the modules among it.
    #[test]
    fn the_ask_carries_its_modules_whole() {
        let mut a = law_ask(42);
        a.code = Code::Script {
            entry: "dist/hook/before.js".to_string(),
            files: vec![(
                "dist/hook/before.js".to_string(),
                "export function run() {}".to_string(),
            )],
        };
        a.modules = vec![
            ModuleBytes {
                name: "score".to_string(),
                bytes: b"(module)".to_vec(),
            },
            ModuleBytes {
                name: "map".to_string(),
                bytes: vec![0u8; 4096],
            },
        ];
        let frame = a.encode().expect("an ask with modules frames");
        let back = Ask::decode(&frame[HEAD_LEN..]).expect("the ask reads back");
        assert_eq!(back.modules, a.modules, "the modules rode wrong");
        assert_eq!(back.code, a.code, "the script rode wrong beside them");
    }

    /// Every over-cap shape of the modules is refused on the way out:
    /// more modules than the run could load, one module past its own
    /// bytes, and a set that fits each alone but not within the total
    /// the door could carry.
    #[test]
    fn an_ask_past_the_module_caps_is_refused() {
        let mut a = law_ask(1);
        a.modules = (0..=MODULES_MAX)
            .map(|at| ModuleBytes {
                name: at.to_string(),
                bytes: vec![0u8],
            })
            .collect();
        assert!(
            a.encode().is_err(),
            "more than {MODULES_MAX} modules is no ask"
        );
        let mut a = law_ask(1);
        a.modules = vec![ModuleBytes {
            name: "big".to_string(),
            bytes: vec![0u8; MODULE_BYTES_MAX + 1],
        }];
        assert!(
            a.encode().is_err(),
            "one module past {MODULE_BYTES_MAX} bytes is no ask"
        );
        // Each module fits its own bound; together they pass what the door
        // could ever carry: the total is checked as the bytes are written.
        let mut a = law_ask(1);
        a.modules = (0..MODULES_MAX)
            .map(|at| ModuleBytes {
                name: at.to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            })
            .collect();
        assert!(
            a.encode().is_err(),
            "a module total past {COMPONENT_MAX} bytes is no ask"
        );
        // The bounds themselves fit: two modules of eight MiB each, and
        // nothing further.
        let mut a = law_ask(1);
        a.modules = vec![
            ModuleBytes {
                name: "one".to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            },
            ModuleBytes {
                name: "two".to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            },
        ];
        assert!(
            a.encode().is_ok(),
            "two modules of the own bound must fit the total"
        );
    }

    /// The same caps hold on the way in, before anything is allocated:
    /// a claimed count past the cap and a claimed length past the module
    /// bound or past what the total leaves are refused with the bytes
    /// never taken.
    #[test]
    fn a_module_frame_past_its_caps_is_refused_before_it_allocates() {
        // A frame of no modules ends with its zero count: the laws build
        // on that head and append the shape they speak of.
        let head = |a: &Ask| -> Vec<u8> {
            let mut body = a.encode().expect("an ask frames")[HEAD_LEN..].to_vec();
            body.truncate(body.len() - 2);
            body
        };
        let text = |s: &str| -> Vec<u8> {
            let mut out = (s.len() as u16).to_le_bytes().to_vec();
            out.extend_from_slice(s.as_bytes());
            out
        };
        let a = law_ask(1);
        let mut body = head(&a);
        body.extend_from_slice(&((MODULES_MAX + 1) as u16).to_le_bytes());
        assert!(
            Ask::decode(&body).is_err(),
            "a count past {MODULES_MAX} is refused before anything is reserved"
        );
        // One module claiming more than its own bound, with the body
        // carrying no such bytes: the length is read against the cap,
        // not the other way around.
        let mut body = head(&a);
        body.extend_from_slice(&1u16.to_le_bytes());
        body.extend_from_slice(&text("one"));
        body.extend_from_slice(&((MODULE_BYTES_MAX + 1) as u32).to_le_bytes());
        assert!(
            Ask::decode(&body).is_err(),
            "one module past {MODULE_BYTES_MAX} bytes is refused on the way in"
        );
        // Two modules that pass their own bounds but not the shared one:
        // each fits 8 MiB, and the third name cannot draw from an empty
        // total.
        let mut body = head(&a);
        body.extend_from_slice(&3u16.to_le_bytes());
        for _ in 0..2 {
            body.extend_from_slice(&text("m"));
            body.extend_from_slice(&((MODULE_BYTES_MAX) as u32).to_le_bytes());
            body.extend_from_slice(&vec![0u8; MODULE_BYTES_MAX]);
        }
        body.extend_from_slice(&text("last"));
        body.extend_from_slice(&1u32.to_le_bytes());
        body.push(0);
        assert!(
            Ask::decode(&body).is_err(),
            "a set past the {COMPONENT_MAX} total is refused as the third is read"
        );
    }

    /// Every way a door's ask ends with no answer names its way, and none
    /// of them reads as an answer: the endings stand without wasmtime.
    #[test]
    fn every_door_ending_reads_as_no_answer() {
        let ends: [(Stopped, NoAnswer); 10] = [
            (Stopped::Peer("peer"), NoAnswer::Down),
            (Stopped::Refused("ask"), NoAnswer::Down),
            (Stopped::Ended(Ended::Full), NoAnswer::Busy),
            (
                Stopped::Ended(Ended::Trapped(Cause::Memory)),
                NoAnswer::Trapped,
            ),
            (
                Stopped::Ended(Ended::Trapped(Cause::Time)),
                NoAnswer::Trapped,
            ),
            (
                Stopped::Ended(Ended::Trapped(Cause::Fuel)),
                NoAnswer::Trapped,
            ),
            (
                Stopped::Ended(Ended::Failed("the run failed".into())),
                NoAnswer::Failed,
            ),
            (Stopped::Down, NoAnswer::Down),
            (Stopped::Crashed, NoAnswer::Crashed),
            (Stopped::Late, NoAnswer::Late),
        ];
        for (stopped, no) in ends {
            assert_eq!(stopped.no_answer(), no, "{stopped:?}");
        }
    }

    /// The rule of #4219 on the door's own wire: an answer is read only
    /// when it carries this ask's key and call id. Answers of another
    /// key, of another id and a returned answer keyed at zero are
    /// dropped, and only the answer that matches comes back.
    #[test]
    fn a_door_answer_of_another_key_or_id_is_not_mine() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        for (key, id, bytes) in [
            (99u64, 1u32, &b"stale key"[..]),
            (42u64, 8u32, &b"stale id"[..]),
            (0u64, 0u32, &b"zero trap"[..]),
        ] {
            let frame = Answer::Returned(bytes.to_vec())
                .encode(key, id)
                .expect("a frame");
            door_end
                .write_all(&frame)
                .expect("the stale answer goes out");
        }
        let fresh = Answer::Returned(b"fresh".to_vec())
            .encode(42, 1)
            .expect("a frame");
        door_end.write_all(&fresh).expect("the answer goes out");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
        assert_eq!(answer.expect("the ask got its own answer"), b"fresh");
    }

    /// A part 1.4 tie: the door's code is one codec on both sides of the
    /// wire, and the body bound is its own. An ask whose code and modules
    /// together sum past the body bound is no ask: the asker never sends
    /// whole a frame the door would refuse before reading it.
    #[test]
    fn an_ask_whose_code_and_modules_sum_past_the_body_bound_is_no_ask() {
        let mut a = law_ask(9);
        a.code = Code::Component(vec![0u8; COMPONENT_MAX]);
        a.modules = vec![
            ModuleBytes {
                name: "m1".to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            },
            ModuleBytes {
                name: "m2".to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            },
        ];
        assert!(
            a.encode().is_err(),
            "a body past {BODY_MAX} bytes is no ask: it would be refused before it reads"
        );
    }

    /// The rule of #4219, told from the other side: an answer that is no
    /// run's is no ask's ending. The door answers at key 0 and id 0 only
    /// before it has read an ask — a refusal of a peer, a refusal of the
    /// ask — so those two endings and those only may stand unkeyed. A
    /// trapped or failed run, or a full door, is the ending of an ask it
    /// read, and must carry that ask's key: unkeyed, it is dropped like
    /// any other, and the ask is answered only by what follows that does
    /// answer it.
    #[test]
    fn only_the_doors_pre_ask_endings_stand_at_key_zero() {
        for (key, id, answer) in [
            (0u64, 0u32, Answer::Full),
            (0, 0, Answer::Trapped(Cause::Fuel)),
            (0, 0, Answer::Failed("another run's failure".to_string())),
            (7, 0, Answer::Trapped(Cause::Time)),
            (0, 3, Answer::Full),
        ] {
            let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
            let frame = answer.encode(key, id).expect("a frame");
            door_end
                .write_all(&frame)
                .expect("the unkeyed run ending goes out");
            let fresh = Answer::Returned(b"the ask's own answer".to_vec())
                .encode(42, 1)
                .expect("a frame");
            door_end
                .write_all(&fresh)
                .expect("the real answer goes out");
            let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
            let a = law_ask(42);
            let answer = ask(&mut asker, &a, &ours, Duration::from_secs(10));
            assert_eq!(
                answer.expect("the ask got its own answer, not a stranger's ending"),
                b"the ask's own answer",
                "an unkeyed run ending at ({key}, {id}) read as this ask's answer"
            );
        }
    }

    /// And the two endings the door can really answer with before it has
    /// read an ask are taken at key 0 and id 0: a peer refusal read early
    /// hardens the ask to `Peer`, a door refusal to `Refused`, neither
    /// waits for a keying it could never carry.
    #[test]
    fn the_doors_own_refusals_are_taken_at_key_zero() {
        for answer in [Answer::Peer(REFUSALS[1]), Answer::Refused(DOOR_REFUSALS[0])] {
            let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
            let frame = answer.encode(0, 0).expect("a frame");
            door_end.write_all(&frame).expect("the refusal goes out");
            let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
            let a = law_ask(42);
            let stopped = ask(&mut asker, &a, &ours, Duration::from_secs(10))
                .expect_err("the refusal ends the ask");
            match (&answer, &stopped) {
                (Answer::Peer(want), Stopped::Peer(got)) => assert_eq!(got, want),
                (Answer::Refused(want), Stopped::Refused(got)) => assert_eq!(got, want),
                (a, s) => panic!("the door's refusal read as {s:?} from {a:?}"),
            }
        }
    }

    /// A gate reading a stopped ask holds the act: the stopped ask maps
    /// to `Gated::Unavailable` without wasmtime anywhere on the way.
    #[test]
    fn the_gate_of_a_stopped_ask_holds() {
        let stopped = Stopped::Ended(Ended::Failed("the run failed".into()));
        let gate = gate_of(Err(&stopped));
        assert_eq!(gate, Gated::Unavailable(NoAnswer::Failed));
        assert!(gate.holds(), "no answer must hold the act");
        assert!(!gate.refused(), "no answer is no refusal");
        let back = gate_of(Ok(br#"{"api":1,"answer":"allow"}"#));
        assert_eq!(back, Gated::Allow, "an answer that came back is read whole");
        assert!(!back.holds(), "an allow does not hold the act");
    }

    /// The door names its socket once, so the asker and the unit cannot
    /// drift.
    #[test]
    fn the_door_socket_is_op_sock_in_its_directory() {
        assert_eq!(DOOR_SOCKET, "op.sock", "the door's socket has one name");
        let path = door_sock_path(Path::new("/var/lib/tehas/0a1b2c3d/door"));
        assert_eq!(
            path,
            PathBuf::from("/var/lib/tehas/0a1b2c3d/door/op.sock"),
            "the door's path is its name in its directory"
        );
    }

    /// The bound of an ask is its whole life, not each read's (part 1.2):
    /// a door that keeps the connection lively with frames the asker must
    /// drop — an answer of another key, one after another — can hold the
    /// read no longer than `limit` all told, however many frames it sends.
    /// The silence past the bound reads as `Late`, as the quietest door's
    /// does: a busy wire is no answer either.
    #[test]
    fn a_dribbling_door_is_answered_late_at_the_asks_own_bound() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let dribble = thread::spawn(move || {
            let mut n = 0u64;
            loop {
                let frame = Answer::Returned(b"dribble".to_vec())
                    .encode(99 + n, 1)
                    .expect("a frame");
                if door_end.write_all(&frame).is_err() {
                    return;
                }
                n += 1;
                if n.is_multiple_of(64) {
                    thread::sleep(Duration::from_millis(1));
                }
            }
        });
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let at = Instant::now();
        let answer = ask(&mut asker, &a, &ours, Duration::from_millis(300));
        assert!(
            matches!(answer, Err(Stopped::Late)),
            "the dribbling door ends the ask as Late, got {answer:?}"
        );
        assert!(
            at.elapsed() < Duration::from_secs(30),
            "the bound, not the door's liveliness, ended the ask: {:?}",
            at.elapsed()
        );
        drop(asker);
        dribble
            .join()
            .expect("the dribbling ends with its connection");
    }

    /// The bound shares its time with the way out, not only the way in:
    /// a door that takes the connection and never reads its backlog
    /// cannot hold the asker's bytes in its buffer for good. The ask of a
    /// fat component against such a door ends at the bound as `Crashed`,
    /// in the ask's own time, instead of standing in the write forever.
    #[test]
    fn a_door_that_never_reads_is_answered_crashed_at_the_asks_bound() {
        let keep = crate::testdir::TestDir::new("door-never-reads");
        let path = keep.path().join(DOOR_SOCKET);
        let _listener = UnixListener::bind(&path).expect("a door that will not read");
        let mut asker = UnixStream::connect(&path).expect("the connection is taken");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let mut a = law_ask(42);
        // More bytes than any socket buffer holds: the write must stand.
        a.code = vec![0u8; 8 << 20].into();
        let at = Instant::now();
        let answer = ask(&mut asker, &a, &ours, Duration::from_millis(500));
        assert!(
            matches!(answer, Err(Stopped::Crashed)),
            "the unread ask ends as Crashed, got {answer:?}"
        );
        assert!(
            at.elapsed() < Duration::from_secs(30),
            "the bound, not the backlog, ended the write: {:?}",
            at.elapsed()
        );
    }

    /// A door that is not there is `Down`, and so is a plain file where
    /// the door should stand: the asker's way to the door answers the
    /// absence as no answer, in its own time, never standing in it.
    #[test]
    fn a_door_that_is_not_there_or_is_no_socket_is_down() {
        let keep = crate::testdir::TestDir::new("door-absent");
        let missing = keep.path().join("gone.sock");
        let not_socket = keep.path().join("not-a-sock");
        std::fs::write(&not_socket, b"no socket here").expect("a plain file stands");
        let gone = connect(&missing);
        assert!(
            matches!(gone, Err(Stopped::Down)),
            "no socket where the door stands is Down, got {gone:?}"
        );
        let file = connect(&not_socket);
        assert!(
            matches!(file, Err(Stopped::Down)),
            "a file that is no socket is Down, got {file:?}"
        );
    }
}
