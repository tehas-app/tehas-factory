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
/// The ask that a plugin's kept files go for good ([`Forget`]). An operator
/// from before it answers that this is no ask the door carries.
pub const KIND_FORGET: u8 = 3;

// What an ask may carry behind its records: a list of additions, each a
// tag, the length of its value in two bytes and the value. The tags rise,
// so each stands at most once, and a tag that the reader does not know
// refuses the ask. An ask with none ends at its records. Tag 2 is kept for
// an ask that takes the files a run leaves.

/// The address of the plugin's repository ([`Ask::repo`]).
const ADDED_REPO: u8 = 1;

/// The fixed head of a door frame: version, kind, key, call id and body
/// length, eighteen bytes, the numbers little endian.
const HEAD_LEN: usize = 18;

/// What the body bound gives the ask's every other part beside the code
/// and the modules: the ctx, the paths, the grants and the names never
/// fill a mebibyte.
const BODY_HEAD: usize = 1 << 20;

/// The most bytes a door frame's body may hold for a component cap: the
/// whole code and the whole module set, each held to the cap, beside
/// [`BODY_HEAD`] for everything else. An ask the parts' own bounds let
/// through always fits it, and the door refuses a frame whose head claims
/// more before it reads a byte of its body.
pub const fn body_max(component_max: usize) -> usize {
    component_max.saturating_mul(2).saturating_add(BODY_HEAD)
}

/// The body bound of the default component cap.
const BODY_MAX: usize = body_max(COMPONENT_MAX);

/// The largest component the door compiles when the instance names no
/// other: the default of `TEHAS_PLUGIN_COMPONENT_MAX`. Past the cap the
/// ask is refused. A 12 MB componentize-js driver leaves room under
/// 32 MiB that 16 MiB did not (the probes of 2026-12-16).
pub const COMPONENT_MAX: usize = 32 << 20;

/// The least and the greatest `TEHAS_PLUGIN_COMPONENT_MAX` may name. The
/// least is a run's own module bound; the greatest is what the vetting
/// of a dist module holds a component to (`tehas_ops::plugin`), so the
/// door never caps lower than the factory already does above it.
pub const COMPONENT_MAX_MIN: usize = 1 << 20;
pub const COMPONENT_MAX_MAX: usize = 64 << 20;

/// The component cap the setting's text names: `Some` a whole number of
/// mebibytes within [`COMPONENT_MAX_MIN`] and [`COMPONENT_MAX_MAX`],
/// `None` for text that names no cap. The empty text is the instance
/// leaving the setting out: the default, not a refusal.
pub fn component_max_of(text: &str) -> Option<usize> {
    if text.is_empty() {
        return Some(COMPONENT_MAX);
    }
    // Digits alone, no sign and no leading zero: the grammar of "a
    // whole number". The parse below would take "+33554432" and
    // "033554432" as the same number written otherwise; the setting
    // names one grammar, and anything else names no cap.
    if text.starts_with('0') || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let bytes = text.parse::<usize>().ok()?;
    ((COMPONENT_MAX_MIN..=COMPONENT_MAX_MAX).contains(&bytes)
        && bytes.is_multiple_of(COMPONENT_MAX_MIN))
    .then_some(bytes)
}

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

/// The largest body an answer of the door can make: the widest answer
/// there is, a stored one — its tag, the returned bytes at their cap,
/// and an entry's name and sha beside them. The reader of answers
/// holds a head to this before it allocates a byte of body: what a
/// head claims is no room to reserve, and no answer is wider than
/// this even when it lies.
pub const ANSWER_BODY_MAX: usize = 1 + 4 + ANSWER_MAX_BYTES + 2 + ENTRY_NAME_MAX + 2 + SHA256_HEX;

/// The longest reason an answer may carry for the asker's log.
const REASON_MAX: usize = 1 << 10;

/// The door's bound on one cold compile, apart from any run's time:
/// the asker waits this long for the door's [`Answer::Started`] that
/// says the component is ready, and the run's own limit starts from
/// that word (spec part 1, the start-up caches). A ~43 MB
/// componentize-js component compiles in about six minutes on a quiet
/// host; fifteen is room with an end, so a component that never comes
/// is held as the Late no answer, and never recompiled ask after ask
/// with the record lost each time.
pub const COMPILE_MAX: Duration = Duration::from_secs(15 * 60);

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
    /// `run.module` runs only a program carried here. A gate component
    /// ask carries the entry's bytes as its code, not as a module: the
    /// one module the door compiles rides once.
    pub modules: Vec<ModuleBytes>,
    /// The records of this component's cache entries, which core keeps
    /// where the operator's user cannot write (H5): every name the
    /// record holds for these bytes, at most [`ENTRY_NAMES_MAX`]. The
    /// operator deserializes only the record whose compatibility tag
    /// is its own engine's, checking that entry's bytes against it; no
    /// record matching, or an entry that does not match its record, is
    /// dropped and the component is compiled again from the audited
    /// bytes. Every name rides because the record keeps every name:
    /// after an engine rebuild the old tag's name stands beside the
    /// new one's, and a single carried name that is not the engine's
    /// would cost every ask a compile (H4). An ask of JavaScript
    /// carries none: only a compiled component has an entry.
    pub cache: Vec<CacheEntry>,
    /// Whether this ask was written in the new shape: the asker wrote
    /// the record's tail, empty or not. Only such an ask is answered
    /// with the door's record reports (`Stored`, and the report that
    /// says the compile is done); an ask from before the tail decodes
    /// as one that takes none, and is answered as it was answered
    /// before the reports existed, so a door and an asker of different
    /// releases meet as silence and old answers, never as an answer the
    /// older decoder refuses. The door's decoder sets it from the wire:
    /// the tail says it, and a body ending at the modules does not.
    pub takes_reports: bool,
    /// The address of the plugin's repository, as the settings pin it: with
    /// the plugin's name it names the folder of `/state`. Core sets it from
    /// its own settings and never from what the plugin says. The operator
    /// refuses an ask that grants `keep` and has none: it does not guess
    /// whose folder it would be. It is an addition to the ask.
    pub repo: Option<String>,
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
    /// modules together the ask's component cap at most.
    pub bytes: Vec<u8>,
}

/// The record of one compile the operator's cache kept (spec 10.8 H5):
/// the entry's name in the operator's cache, and the sha256 of the
/// entry's bytes. The operator reports it in its answer when it stores
/// a new entry; core keeps the record where the operator's user cannot
/// write, and carries it on the next ask of the same bytes so the
/// operator can check the entry against it before it deserializes. A
/// shape beyond these two texts is no record: the door's decoder
/// refuses it, and an entry the record does not vouch for is dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CacheEntry {
    /// The entry's name: the sha256 of the audited bytes, the engine's
    /// compatibility tag, and the `.cwasm` ending, as
    /// `tehas_operator::compile` writes it.
    pub name: String,
    /// The sha256 of the entry's bytes, sixty-four lowercase hex.
    pub sha256: String,
}

/// The longest entry name the wire carries: the name itself is
/// sixty-four hex, a dash, sixteen hex and `.cwasm`; the bound leaves
/// room for a longer compatibility tag should the engine's grow.
pub const ENTRY_NAME_MAX: usize = 256;

/// The most entry names one component's record set may hold: one per
/// engine build kept. The record of one component's bytes is whole
/// within it: [`cache`](super::cache) refuses a fresh name past the
/// cap rather than move a name that stands, and the door reads no ask
/// that carries more records than it.
pub const ENTRY_NAMES_MAX: usize = 4;

/// The length of a sha256 in hex text.
pub const SHA256_HEX: usize = 64;

/// Whether `bytes` are exactly `len` lowercase hex digits.
fn is_hex(bytes: &[u8], len: usize) -> bool {
    bytes.len() == len
        && bytes
            .iter()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Whether `name` is the shape of a cache entry's name: sixty-four
/// lowercase hex, a dash, sixteen lowercase hex, and `.cwasm`.
///
/// The parts are cut on bytes and never as text: an entry's name is
/// text the operator side answers with, and its decoder reads it as
/// text the wire allows up to [`ENTRY_NAME_MAX`] bytes. A name of
/// eighty-seven bytes with a multi-byte character across one of the
/// part bounds is no entry's name whatever it is, and cutting it as
/// text at a byte that is no character boundary would panic the reader
/// — core's asker among them — on the one frame of a hostile door.
/// Bytes answer the shape; text is never cut.
pub fn entry_shape(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 87
        && is_hex(&b[..64], 64)
        && b[64] == b'-'
        && is_hex(&b[65..81], 16)
        && &b[81..] == b".cwasm"
}

/// Whether `text` reads as the sha256 of an entry's bytes.
pub fn sha_shape(text: &str) -> bool {
    is_hex(text.as_bytes(), SHA256_HEX)
}

/// What the asker got back from one ask: the run's answer bytes, and
/// the record of a compile the door newly stored, if the answer named
/// one (H5): the asker's reader records it where the operator's user
/// cannot write, and the next ask of these bytes carries it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    /// The bytes the run returned.
    pub bytes: Vec<u8>,
    /// The entry the door says it newly stored, or none.
    pub entry: Option<CacheEntry>,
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
    /// The bytes of code it carries, which the ask's component cap holds.
    pub fn bytes(&self) -> usize {
        match self {
            Code::Component(bytes) => bytes.len(),
            Code::Script { files, .. } => files.iter().map(|(_, text)| text.len()).sum(),
        }
    }

    fn encode(&self, body: &mut Vec<u8>, component_max: usize) -> Result<(), &'static str> {
        match self {
            Code::Component(bytes) => {
                body.push(0);
                bounded32(body, bytes, component_max)
            }
            Code::Script { entry, files } => {
                body.push(1);
                bounded(body, entry, PATH_MAX)?;
                if files.len() > FILES_MAX {
                    return Err(DOOR_REFUSALS[0]);
                }
                body.extend_from_slice(&(files.len() as u16).to_le_bytes());
                let mut left = component_max;
                for (path, text) in files {
                    bounded(body, path, PATH_MAX)?;
                    bounded32(body, text.as_bytes(), left)?;
                    left -= text.len();
                }
                Ok(())
            }
        }
    }

    fn decode(r: &mut Reader<'_>, component_max: usize) -> Result<Code, &'static str> {
        match r.u8()? {
            0 => Ok(Code::Component(r.bytes(component_max)?)),
            1 => {
                let entry = r.text(PATH_MAX)?;
                let count = r.count(FILES_MAX)?;
                let mut files = Vec::with_capacity(count);
                let mut left = component_max;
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
            cache: Vec::new(),
            // An ask built by this codec reads the door's record
            // reports and says so on the wire.
            takes_reports: true,
            repo: None,
        }
    }

    /// The bytes of this ask as one door frame, at the default component
    /// cap.
    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        self.encode_at(COMPONENT_MAX)
    }

    /// The bytes of this ask as one door frame, at the ask's component
    /// cap: every length is read against the cap before a byte of it is
    /// written, and the whole body against [`body_max`] of the cap, so
    /// the asker never sends bytes the door would refuse before reading
    /// them. Asker and door read the same instance setting,
    /// `TEHAS_PLUGIN_COMPONENT_MAX`, so an ask the parts' bounds let
    /// through always reaches the door whole.
    pub fn encode_at(&self, component_max: usize) -> Result<Vec<u8>, &'static str> {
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
        self.code.encode(&mut body, component_max)?;
        // The modules ride whole: the count is read against its cap and
        // every size against its cap and what the total leaves, before
        // a byte of any of them is taken.
        if self.modules.len() > MODULES_MAX {
            return Err(DOOR_REFUSALS[0]);
        }
        body.extend_from_slice(&(self.modules.len() as u16).to_le_bytes());
        let mut left = component_max;
        for module in &self.modules {
            bounded(&mut body, &module.name, NAME_MAX)?;
            bounded32(&mut body, &module.bytes, MODULE_BYTES_MAX.min(left))?;
            left -= module.bytes.len();
        }
        // The records of these bytes, when core holds any (H5). They
        // ride behind the modules, and a frame without them reads as
        // "no record": the field is added at the tail, so the shape
        // every asker wrote before it stands decodes as it did. An
        // asker that reads the door's record reports always writes
        // the tail, a bare `0` when it holds no record: the report is
        // sent only to an ask that showed the new shape, so a decoder
        // from before it never meets an answer it cannot read. One
        // record rides in the one-record shape exactly as it did
        // before the set (H4, expand before contract): a door from
        // before the set still reads a one-record ask. Two or more —
        // every name the record holds for these bytes, at most
        // [`ENTRY_NAMES_MAX`] — ride under a `2` with their count, a
        // shape only a door that knows the set is asked to read.
        if self.cache.len() > 1 {
            if self.cache.len() > ENTRY_NAMES_MAX {
                return Err(DOOR_REFUSALS[0]);
            }
            body.push(2);
            body.extend_from_slice(&(self.cache.len() as u16).to_le_bytes());
            for entry in &self.cache {
                bounded(&mut body, &entry.name, ENTRY_NAME_MAX)?;
                bounded(&mut body, &entry.sha256, SHA256_HEX)?;
            }
        } else if let Some(entry) = self.cache.first() {
            body.push(1);
            bounded(&mut body, &entry.name, ENTRY_NAME_MAX)?;
            bounded(&mut body, &entry.sha256, SHA256_HEX)?;
        } else if self.takes_reports {
            body.push(0);
        }
        let mut added: Vec<(u8, &[u8])> = Vec::new();
        if let Some(repo) = &self.repo {
            added.push((ADDED_REPO, repo.as_bytes()));
        }
        // Behind an ask that ends at its modules they would read as records.
        if !added.is_empty() && !self.takes_reports {
            return Err(DOOR_REFUSALS[0]);
        }
        for (tag, value) in added {
            body.push(tag);
            bounded16(&mut body, value, PATH_MAX)?;
        }
        // The body's own bound is the door's reading bound: the code and
        // the modules, each held to the cap, always fit it, so a frame
        // that passes the parts' bounds passes this one too.
        if body.len() > body_max(component_max) {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(frame(KIND_ASK, self.key, self.id, &body))
    }

    /// The ask of one door frame's body at the default component cap.
    pub fn decode(body: &[u8]) -> Result<Ask, &'static str> {
        Ask::decode_at(body, COMPONENT_MAX)
    }

    /// The ask of one door frame's body at the door's component cap,
    /// every length read against its cap before a byte of it is taken:
    /// a claimed length past the cap is refused with the bytes never
    /// read, so a frame never makes the door allocate past the cap.
    pub fn decode_at(body: &[u8], component_max: usize) -> Result<Ask, &'static str> {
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
        let code = Code::decode(&mut r, component_max)?;
        let count = r.count(MODULES_MAX)?;
        let mut modules = Vec::with_capacity(count);
        let mut left = component_max;
        for _ in 0..count {
            let name = r.text(NAME_MAX)?;
            let bytes = r.bytes(MODULE_BYTES_MAX.min(left))?;
            left -= bytes.len();
            modules.push(ModuleBytes { name, bytes });
        }
        // The records behind the modules, when the asker has any:
        // their shapes are the wire's own, and a record of another
        // shape is no ask. A body that ends at the modules is the old
        // shape: no record, and no reading of the door's reports
        // either. A bare `0` is the new shape with no record held: the
        // ask took the tail, so the door may answer it with a report.
        // A `1` is the one-record shape, read as it was before the
        // set; a `2` carries the count of a record set, every name the
        // record holds for these bytes, at most [`ENTRY_NAMES_MAX`].
        let (cache, takes_reports) = if r.at_end() {
            (Vec::new(), false)
        } else {
            match r.u8()? {
                0 => (Vec::new(), true),
                1 => {
                    let name = r.text(ENTRY_NAME_MAX)?;
                    let sha256 = r.text(SHA256_HEX)?;
                    if !entry_shape(&name) || !sha_shape(&sha256) {
                        return Err(DOOR_REFUSALS[0]);
                    }
                    (vec![CacheEntry { name, sha256 }], true)
                }
                2 => {
                    // A set counts at least two — one record rides in
                    // the one-record shape — and never past the cap of
                    // one key's set.
                    let count = r.count(ENTRY_NAMES_MAX)?;
                    if count < 2 {
                        return Err(DOOR_REFUSALS[0]);
                    }
                    let mut records = Vec::with_capacity(count);
                    for _ in 0..count {
                        let name = r.text(ENTRY_NAME_MAX)?;
                        let sha256 = r.text(SHA256_HEX)?;
                        if !entry_shape(&name) || !sha_shape(&sha256) {
                            return Err(DOOR_REFUSALS[0]);
                        }
                        records.push(CacheEntry { name, sha256 });
                    }
                    (records, true)
                }
                _ => return Err(DOOR_REFUSALS[0]),
            }
        };
        let mut repo = None;
        let mut last = 0;
        while !r.at_end() {
            let tag = r.u8()?;
            let len = r.count(PATH_MAX)?;
            let value = r.take(len)?;
            match tag {
                _ if tag <= last => return Err(DOOR_REFUSALS[0]),
                ADDED_REPO => repo = Some(address(value)?),
                _ => return Err(DOOR_REFUSALS[0]),
            }
            last = tag;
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
            cache,
            takes_reports,
            repo,
        })
    }
}

/// The ask that the operator deletes what one plugin of one repository kept
/// in `/state`. It names no folder: the operator makes the folder's name from
/// these two, as it does for a run, so nothing else can be asked away.
///
/// The answer is [`Answer::Returned`] with no bytes once nothing is left,
/// also where there was nothing; [`Answer::Full`] while a run of the plugin
/// goes on; and [`Answer::Failed`] when something is left, with why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forget {
    pub key: u64,
    pub id: u32,
    pub plugin: String,
    /// The address of the plugin's repository, as the settings pin it.
    pub repo: String,
}

/// The largest body of a [`Forget`].
pub const FORGET_BODY_MAX: usize = 2 + NAME_MAX + 2 + PATH_MAX;

impl Forget {
    pub fn encode(&self) -> Result<Vec<u8>, &'static str> {
        let mut body = Vec::new();
        bounded(&mut body, &self.plugin, NAME_MAX)?;
        bounded(&mut body, &self.repo, PATH_MAX)?;
        Ok(frame(KIND_FORGET, self.key, self.id, &body))
    }

    /// The ask of one frame's body, its key and id those of the head.
    pub fn decode(key: u64, id: u32, body: &[u8]) -> Result<Forget, &'static str> {
        let mut r = Reader::new(body);
        let plugin = r.text(NAME_MAX)?;
        let repo = r.address()?;
        if !r.at_end() {
            return Err(DOOR_REFUSALS[0]);
        }
        Ok(Forget {
            key,
            id,
            plugin,
            repo,
        })
    }
}

/// Asks the door that a plugin's kept files go. Ok: the operator says that
/// nothing of them is left. Every other end, silence past `limit` among
/// them, is Err: they may still be there.
pub fn forget(stream: &mut UnixStream, f: &Forget, limit: Duration) -> Result<(), Stopped> {
    let deadline = Instant::now() + limit;
    let bytes = f.encode().map_err(Stopped::Refused)?;
    let sent = stream
        .set_write_timeout(Some(limit))
        .and_then(|()| write_frame(stream, &bytes));
    if let Err(e) = sent {
        return Err(refusal_left(stream, &e, deadline).unwrap_or(Stopped::Crashed));
    }
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Stopped::Late);
        }
        if stream.set_read_timeout(Some(left)).is_err() {
            return Err(Stopped::Crashed);
        }
        let answer = match read_answer(stream)? {
            (key, id, answer) if (key, id) == (f.key, f.id) => answer,
            (0, 0, answer @ (Answer::Peer(_) | Answer::Refused(_))) => answer,
            _ => continue,
        };
        return match mapped(answer)? {
            r if r.bytes.is_empty() && r.entry.is_none() => Ok(()),
            _ => Err(Stopped::Crashed),
        };
    }
}

/// The door's answer of one ask. Every answer echoes its ask's `key` and
/// `id`: the asker reads an answer only when both match its ask, so a
/// reply left by an earlier ask is dropped, never kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The run returned these bytes.
    Returned(Vec<u8>),
    /// The run returned these bytes, and the door says it kept a new
    /// compile in its cache (spec 10.8 H5): the entry's name and the
    /// sha256 of its bytes. The asker's reader records the entry where
    /// the operator's user cannot write; the next ask of these bytes
    /// carries it, and the door checks its entry against it before it
    /// deserializes.
    Stored {
        returned: Vec<u8>,
        entry: CacheEntry,
    },
    /// The door's word that the ask's component is ready and the run
    /// has started: the asker's own bound on the run begins with this
    /// frame, so the door's cold compile — bounded by [`COMPILE_MAX`],
    /// and the door's, not the run's — stands outside the run's time.
    /// The entry the door stored for the component, if it stored one,
    /// rides with the word: the asker then holds the record even when
    /// the run itself afterwards fails, passes its time or crashes,
    /// for what the record vouches for is the compile. Sent only to an
    /// ask that took reports, and read by no other decoder.
    Started { entry: Option<CacheEntry> },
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
            Answer::Stored { returned, entry } => {
                body.push(6);
                bounded32(&mut body, returned, ANSWER_MAX_BYTES)?;
                bounded(&mut body, &entry.name, ENTRY_NAME_MAX)?;
                bounded(&mut body, &entry.sha256, SHA256_HEX)?;
            }
            Answer::Started { entry } => {
                body.push(7);
                match entry {
                    None => body.push(0),
                    Some(entry) => {
                        body.push(1);
                        bounded(&mut body, &entry.name, ENTRY_NAME_MAX)?;
                        bounded(&mut body, &entry.sha256, SHA256_HEX)?;
                    }
                }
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
            6 => {
                let returned = r.bytes(ANSWER_MAX_BYTES)?;
                let name = r.text(ENTRY_NAME_MAX)?;
                let sha256 = r.text(SHA256_HEX)?;
                if !entry_shape(&name) || !sha_shape(&sha256) {
                    return Err(DOOR_REFUSALS[0]);
                }
                Answer::Stored {
                    returned,
                    entry: CacheEntry { name, sha256 },
                }
            }
            7 => {
                let entry = match r.u8()? {
                    0 => None,
                    1 => {
                        let name = r.text(ENTRY_NAME_MAX)?;
                        let sha256 = r.text(SHA256_HEX)?;
                        if !entry_shape(&name) || !sha_shape(&sha256) {
                            return Err(DOOR_REFUSALS[0]);
                        }
                        Some(CacheEntry { name, sha256 })
                    }
                    _ => return Err(DOOR_REFUSALS[0]),
                };
                Answer::Started { entry }
            }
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

/// The head of the next frame: its version, kind, key, id and body, at
/// the default body bound.
pub fn read_head(stream: &mut UnixStream) -> Result<(u8, u64, u32, usize), Bad> {
    read_head_at(stream, BODY_MAX)
}

/// The head of the next frame, with the body bound the reader's component
/// cap gives: a head whose length claims more than the bound is refused
/// before a byte of the body is read.
pub fn read_head_at(stream: &mut UnixStream, bound: usize) -> Result<(u8, u64, u32, usize), Bad> {
    let mut head = [0u8; HEAD_LEN];
    read_exact(stream, &mut head)?;
    if head[0] != VERSION {
        return Err(Bad::Shape);
    }
    let key = u64::from_le_bytes(head[2..10].try_into().expect("eight bytes"));
    let id = u32::from_le_bytes(head[10..14].try_into().expect("four bytes"));
    let len = u32::from_le_bytes(head[14..18].try_into().expect("four bytes")) as usize;
    if len > bound {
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
    // The bound is the answer's own, not the ask's: a head claiming a
    // body wider than any answer can be is refused here, before a byte
    // is read and before a byte is allocated for the claim.
    let (kind, key, id, len) = read_head_at(stream, ANSWER_BODY_MAX)?;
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

/// The asker's whole ask out, as one door frame at the default component
/// cap. The run's channel follows it as a gift of the same stream, gifted
/// by the asker itself.
pub fn write_ask(stream: &mut UnixStream, ask: &Ask) -> io::Result<()> {
    write_ask_at(stream, ask, COMPONENT_MAX)
}

/// The asker's whole ask out at its component cap, as one door frame.
pub fn write_ask_at(stream: &mut UnixStream, ask: &Ask, component_max: usize) -> io::Result<()> {
    write_frame(
        stream,
        &ask.encode_at(component_max).map_err(io::Error::other)?,
    )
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

/// The address of a repository, as a pin of the settings may write it.
fn address(value: &[u8]) -> Result<String, &'static str> {
    let text = std::str::from_utf8(value).map_err(|_| DOOR_REFUSALS[0])?;
    match super::repo_spelling(text) {
        Some(_) => Ok(text.to_string()),
        None => Err(DOOR_REFUSALS[0]),
    }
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

    /// A bounded [`address`].
    fn address(&mut self) -> Result<String, &'static str> {
        let len = self.count(PATH_MAX)?;
        address(self.take(len)?)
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
fn mapped(answer: Answer) -> Result<Receipt, Stopped> {
    match answer {
        Answer::Returned(bytes) => Ok(Receipt { bytes, entry: None }),
        Answer::Stored { returned, entry } => Ok(Receipt {
            bytes: returned,
            entry: Some(entry),
        }),
        Answer::Peer(why) => Err(Stopped::Peer(why)),
        Answer::Refused(why) => Err(Stopped::Refused(why)),
        Answer::Full => Err(Stopped::Ended(Ended::Full)),
        Answer::Trapped(cause) => Err(Stopped::Ended(Ended::Trapped(cause))),
        Answer::Failed(reason) => Err(Stopped::Ended(Ended::Failed(reason))),
        // The word that the component is ready is not an answer: the
        // asker that reads it absorbs it and keeps asking (above). A
        // reader that cannot absorb it has no ending but silence.
        Answer::Started { .. } => Err(Stopped::Ended(Ended::Failed(
            "the door's word came where no answer stands".to_string(),
        ))),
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
    ask_at(stream, a, channel, limit, COMPONENT_MAX)
}

/// [`ask`] with the asker's component cap: the cap the setting names, so
/// the frame the asker writes is the frame the door of the same instance
/// reads. The door's report of a newly stored entry, if any, is dropped:
/// an asker that keeps records asks with [`ask_receipt_at`].
pub fn ask_at(
    stream: &mut UnixStream,
    a: &Ask,
    channel: &UnixStream,
    limit: Duration,
    component_max: usize,
) -> Result<Vec<u8>, Stopped> {
    ask_receipt_at(stream, a, channel, limit, component_max).map(|r| r.bytes)
}

/// [`ask_at`] keeping the door's report: the answer's bytes and the
/// record of a compile the door newly stored, if its answer named one.
/// The asker records it where the operator's user cannot write, and the
/// next ask of these bytes carries it (H5).
pub fn ask_receipt_at(
    stream: &mut UnixStream,
    a: &Ask,
    channel: &UnixStream,
    limit: Duration,
    component_max: usize,
) -> Result<Receipt, Stopped> {
    ask_report_at(stream, a, channel, limit, component_max, None).0
}

/// The whole ask out, and after it the channel, which `gift` sends. A write
/// or a send that fails or stalls ends the ask at once: with the refusal of
/// a door that answered and closed before the ask was whole, or else with
/// the ending a failed read of the same stream answers.
fn send_whole(
    stream: &mut UnixStream,
    a: &Ask,
    limit: Duration,
    deadline: Instant,
    component_max: usize,
    gift: impl FnOnce(&UnixStream) -> io::Result<()>,
) -> Result<(), Stopped> {
    let sent = stream
        .set_write_timeout(Some(limit))
        .and_then(|()| write_ask_at(stream, a, component_max))
        .and_then(|()| gift(stream));
    sent.map_err(|e| refusal_left(stream, &e, deadline).unwrap_or(Stopped::Crashed))
}

/// The longest an asker whose send failed waits for the refusal the door
/// may have left.
const REFUSAL_WAIT: Duration = Duration::from_secs(1);

/// The refusal a door left on a connection it closed before the ask was
/// whole, `e` being the error the asker's send met. Only the two answers a
/// door gives an ask it never read are taken, at key 0 and id 0: no answer
/// of a run can belong to an ask that was not sent. A send that only
/// stalled is not followed by a read, so it ends at its own bound. A door
/// that is gone has left all it wrote and the read does not wait; one that
/// shut only its reading side could be silent, so the read has a bound of
/// its own, [`REFUSAL_WAIT`], within the ask's.
fn refusal_left(stream: &mut UnixStream, e: &io::Error, deadline: Instant) -> Option<Stopped> {
    if !matches!(
        e.kind(),
        io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset
    ) {
        return None;
    }
    let left = deadline
        .saturating_duration_since(Instant::now())
        .min(REFUSAL_WAIT);
    if left.is_zero() || stream.set_read_timeout(Some(left)).is_err() {
        return None;
    }
    match read_answer(stream) {
        Ok((0, 0, answer @ (Answer::Peer(_) | Answer::Refused(_)))) => mapped(answer).err(),
        _ => None,
    }
}

/// [`ask_receipt_at`] with the compile given its own bound: a
/// component ask of an asker that takes reports is answered with the
/// door's [`Answer::Started`] once the component is ready — a cold
/// compile and all — and the run's `limit` starts from that word, not
/// from the ask. The wait for the word is bounded by `compile_bound`:
/// none, and the ask keeps the single bound it always had and lets no
/// word reset it. The answer comes back as it would from
/// [`ask_receipt_at`], and beside it the entry the door reported when
/// it stored one — seen even when the run itself then failed, passed
/// its time or crashed, so the asker can still record what the door
/// kept: the record is the compile's, not the run's.
pub fn ask_report_at(
    stream: &mut UnixStream,
    a: &Ask,
    channel: &UnixStream,
    limit: Duration,
    component_max: usize,
    compile_bound: Option<Duration>,
) -> (Result<Receipt, Stopped>, Option<CacheEntry>) {
    // The compile phase stands for a component ask of an asker that
    // takes reports alone: the door sends the word to no other, and a
    // script ask has no compile to wait on. The compile's bound is the
    // patience of that phase only: an ask that can never receive the
    // word is timed out by the run's own limit, or a silent door would
    // hold a script ask for the compile's quarter of an hour on the
    // strength of a bound that was never its ask's to wait.
    let two_phase =
        compile_bound.is_some() && a.takes_reports && matches!(a.code, Code::Component(_));
    let mut deadline = Instant::now()
        + match (two_phase, compile_bound) {
            (true, Some(bound)) => bound,
            _ => limit,
        };
    // The ask and its channel go out whole, and within the ask's own
    // bound: a door that accepts and never reads its backlog holds the
    // write, and that is the door's silence, not the asker's endless wait.
    let gift = |s: &UnixStream| send_channel(s, channel);
    if let Err(stopped) = send_whole(stream, a, limit, deadline, component_max, gift) {
        return (Err(stopped), None);
    }
    // Every entry the door reports is bound to this ask before core
    // keeps it: the name's hash part must be the sha256 of the very
    // component bytes this ask sent, taken here from what core holds,
    // never from the name the operator wrote. A report naming another
    // component's hash is the shape of a rotation aimed at core's
    // record — a name core never vouched for, under an ask that
    // compiled nothing of it — so it is refused and said on the log,
    // and its entry reaches no record.
    let asked_sha: Option<String> = match &a.code {
        Code::Component(bytes) => Some(crate::sum::sha256_hex(bytes)),
        Code::Script { .. } => None,
    };
    let binds = |entry: &CacheEntry| match &asked_sha {
        Some(sha) => entry_shape(&entry.name) && entry.name.starts_with(sha.as_str()),
        // A script ask has no compile and no entry: whatever it names,
        // no report of it binds to what this ask sent.
        None => false,
    };
    let refused = |entry: &CacheEntry| {
        eprintln!(
            "tehas: the door reported {} for an ask of another component's bytes; the entry was dropped",
            entry.name
        );
    };
    let mut stored: Option<CacheEntry> = None;
    let mut started = false;
    loop {
        // The bound is the ask's whole life, not each read's: what is
        // left of it bounds the next read, and when nothing is left the
        // answer that never came is `Late`, however lively the frames
        // that passed were. The two-phase ask has two such lives: the
        // compile's, and the run's, which begins at the door's word.
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return (Err(Stopped::Late), stored);
        }
        if stream.set_read_timeout(Some(left)).is_err() {
            return (Err(Stopped::Crashed), stored);
        }
        match read_answer(stream) {
            // The door's word that the component is ready: its entry,
            // if it named one, is the asker's to keep, and the run's
            // time starts here — once. A second word changes nothing.
            Ok((key, id, Answer::Started { entry })) if key == a.key && id == a.id => {
                // The word stands whatever its entry says: a report of
                // another component's name is refused, but the door's
                // word that the component is ready is the door's own.
                let entry = match entry {
                    Some(entry) if binds(&entry) => Some(entry),
                    Some(entry) => {
                        refused(&entry);
                        None
                    }
                    None => None,
                };
                if entry.is_some() && stored.is_none() {
                    stored = entry;
                }
                if two_phase && !started {
                    started = true;
                    deadline = Instant::now() + limit;
                }
                continue;
            }
            Ok((key, id, answer)) if key == a.key && id == a.id => {
                let seen = stored.clone();
                return (
                    mapped(answer).map(|mut r| {
                        if let Some(entry) = &r.entry {
                            if !binds(entry) {
                                refused(entry);
                                r.entry = None;
                            }
                        }
                        if r.entry.is_none() {
                            r.entry = seen.clone();
                        }
                        r
                    }),
                    seen,
                );
            }
            // The door's own refusal of a peer or an ask it never read:
            // the door cannot know this ask's key when it answers, so it
            // answers at key 0 and id 0. Only the two answers it can
            // write before reading an ask — a peer refusal and a door
            // refusal — stand unkeyed; any other is a reply of some run
            // and must carry its ask's key, or it is dropped like any
            // other. A refusal read early can only harden the ending,
            // never soften it, so it is taken.
            Ok((0, 0, answer)) if matches!(answer, Answer::Peer(_) | Answer::Refused(_)) => {
                return (mapped(answer), stored)
            }
            // A reply of another ask, whole or left from before a
            // restart: dropped, and the read goes on (the rule of
            // #4219).
            Ok(_) => continue,
            Err(stopped) => return (Err(stopped), stored),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ask, ask_receipt_at, ask_report_at, component_max_of, connect, door_sock_path, entry_shape,
        gate_of, read_answer, read_answer_at, read_head, send_whole, sha_shape, write_ask, Answer,
        Ask, Bad, CacheEntry, Cause, Code, Ended, Forget, ModuleBytes, Stopped, ANSWER_BODY_MAX,
        BODY_MAX, COMPONENT_MAX, COMPONENT_MAX_MIN, DOOR_REFUSALS, DOOR_SOCKET, ENTRY_NAMES_MAX,
        FORGET_BODY_MAX, HEAD_LEN, KIND_ANSWER, KIND_ASK, KIND_FORGET, MODULES_MAX,
        MODULE_BYTES_MAX, NAME_MAX, PATH_MAX, REFUSALS, VERSION,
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

    /// A gate's ask, which names no repository, and its answer keep their
    /// bytes: written out here, so a change of either is seen.
    #[test]
    fn a_gate_ask_and_its_answer_are_the_bytes_they_were() {
        let mut want: Vec<u8> = vec![2, 1, 42, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 60, 0, 0, 0];
        want.extend(b"\x03\x00law\x00\x00\x30\x75\x00\x00\x00\x00\x00\x00");
        want.extend(b"\x12\x00\x00\x00{\"trigger\":\"gate\"}");
        want.extend(b"\x00\x00\x00\x00\x00\x0b\x00\x00\x00(component)\x00\x00\x00");
        assert_eq!(law_ask(42).encode().expect("a frame"), want);
        let answer = Answer::Returned(b"yes".to_vec()).encode(42, 1);
        assert_eq!(
            answer.expect("a frame"),
            b"\x02\x02\x2a\0\0\0\0\0\0\0\x01\0\0\0\x08\0\0\0\0\x03\0\0\0yes"
        );
    }

    /// An ask carries the address of the plugin's repository, and reads
    /// back with it. A text that is no address of the settings is no ask, and
    /// neither is an address where the records' tail is missing.
    #[test]
    fn an_ask_carries_the_repository_of_its_plugin() {
        let url = "https://github.com/acme/map".to_string();
        let mut a = law_ask(5);
        assert_eq!(
            Ask::decode(&a.encode().unwrap()[HEAD_LEN..]).unwrap().repo,
            None
        );
        a.repo = Some(url.clone());
        let frame = a.encode().expect("a frame");
        let back = Ask::decode(&frame[HEAD_LEN..]).expect("it reads back");
        assert_eq!(back.repo, Some(url));
        assert_eq!(back.takes_reports, a.takes_reports);
        for bad in ["", "map", "https://github.com", "https://github.com/a/../b"] {
            a.repo = Some(bad.to_string());
            let frame = a.encode().expect("a frame");
            assert!(Ask::decode(&frame[HEAD_LEN..]).is_err(), "{bad:?}");
        }
        a.repo = Some("https://github.com/acme/map".to_string());
        a.takes_reports = false;
        assert!(a.encode().is_err());
    }

    /// The bytes of the additions: each once, by rising tag, each whole, and
    /// none that this wire does not know.
    #[test]
    fn an_asks_additions_are_known_once_and_in_order() {
        let plain = law_ask(5).encode().expect("a frame")[HEAD_LEN..].to_vec();
        let mut a = law_ask(5);
        a.repo = Some("https://h/x".to_string());
        let one: &[u8] = b"\x01\x0b\x00https://h/x";
        let whole = a.encode().expect("a frame");
        assert_eq!(whole[HEAD_LEN..], [&plain, one].concat());
        let reads = |add: &[u8]| Ask::decode(&[&plain, add].concat()).is_ok();
        assert!(reads(b"") && reads(one));
        for bad in [
            &b"\x00\x00\x00"[..],
            b"\x02\x00\x00",
            b"\xff\x00\x00",
            b"\x01",
            b"\x01\x0b",
            b"\x01\x0c\x00https://h/x",
            b"\x01\x0a\x00https://h/x",
        ] {
            assert!(!reads(bad), "{bad:?}");
            assert!(!reads(&[one, bad].concat()), "{bad:?} behind the address");
        }
        assert!(!reads(&[one, one].concat()));
    }

    /// The ask to forget rides whole within its own bound, and nothing but a
    /// name and an address is one.
    #[test]
    fn a_forget_rides_whole_and_names_no_folder() {
        let path = "p".repeat(PATH_MAX - "https://h/".len());
        let f = Forget {
            key: 9,
            id: 3,
            plugin: "n".repeat(NAME_MAX),
            repo: format!("https://h/{path}"),
        };
        let frame = f.encode().expect("a frame");
        assert_eq!(frame[1], KIND_FORGET);
        assert_eq!(frame.len() - HEAD_LEN, FORGET_BODY_MAX);
        let body = &frame[HEAD_LEN..];
        assert_eq!(Forget::decode(9, 3, body), Ok(f.clone()));
        assert!(Forget::decode(9, 3, &body[..body.len() - 1]).is_err());
        assert!(Forget::decode(9, 3, &[body, b"x"].concat()).is_err());
        for bad in ["", "../state", "/var/lib/x", "https://h/a/../b"] {
            let f = Forget {
                repo: bad.to_string(),
                ..f.clone()
            };
            let frame = f.encode().expect("a frame");
            assert!(Forget::decode(9, 3, &frame[HEAD_LEN..]).is_err(), "{bad:?}");
        }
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

    /// The files of a script share the one cap of the ask's code: two that
    /// fill it together go out and read back, and one byte more is refused,
    /// though each file fits alone.
    #[test]
    fn a_scripts_files_share_the_component_cap() {
        let max = COMPONENT_MAX_MIN;
        let of = |second: usize| {
            let mut a = law_ask(42);
            a.code = Code::Script {
                entry: "dist/a.js".to_string(),
                files: vec![
                    ("dist/a.js".to_string(), "a".repeat(max / 2)),
                    ("dist/b.js".to_string(), "b".repeat(second)),
                ],
            };
            a
        };
        let full = of(max - max / 2);
        let frame = full.encode_at(max).expect("the files that fill the cap");
        let back = Ask::decode_at(&frame[HEAD_LEN..], max).expect("they read back");
        assert_eq!(back.code, full.code);
        assert_eq!(
            of(max - max / 2 + 1).encode_at(max),
            Err(DOOR_REFUSALS[0]),
            "one byte past the cap they share"
        );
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
        // A frame of no modules, written in the old shape, ends with
        // its zero count: the laws build on that head and append the
        // shape they speak of.
        let head = |a: &Ask| -> Vec<u8> {
            let mut plain = a.clone();
            plain.takes_reports = false;
            let mut body = plain.encode().expect("an ask frames")[HEAD_LEN..].to_vec();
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
        // Modules that pass their own bounds but not the shared one:
        // each fits 8 MiB, enough of them fill the total exactly, and
        // the next name cannot draw from an empty total.
        let whole = COMPONENT_MAX / MODULE_BYTES_MAX;
        let mut body = head(&a);
        body.extend_from_slice(&((whole + 1) as u16).to_le_bytes());
        for _ in 0..whole {
            body.extend_from_slice(&text("m"));
            body.extend_from_slice(&((MODULE_BYTES_MAX) as u32).to_le_bytes());
            body.extend_from_slice(&vec![0u8; MODULE_BYTES_MAX]);
        }
        body.extend_from_slice(&text("last"));
        body.extend_from_slice(&1u32.to_le_bytes());
        body.push(0);
        assert!(
            Ask::decode(&body).is_err(),
            "a set past the {COMPONENT_MAX} total is refused as the next is read"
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
    /// wire, and the body bound rides on the component cap. The largest
    /// ask the parts' own bounds allow: the code at the cap and modules
    /// filling it too, always fits the body bound, so the asker never
    /// sends whole a frame the door would refuse before reading it.
    #[test]
    fn the_largest_ask_the_caps_allow_fits_the_body_bound() {
        let mut a = law_ask(9);
        a.code = Code::Component(vec![0u8; COMPONENT_MAX]);
        a.modules = (0..COMPONENT_MAX / MODULE_BYTES_MAX)
            .map(|at| ModuleBytes {
                name: at.to_string(),
                bytes: vec![0u8; MODULE_BYTES_MAX],
            })
            .collect();
        let frame = a
            .encode()
            .expect("the code and the modules, each at the cap, fit the body bound");
        assert!(
            frame.len() - HEAD_LEN <= BODY_MAX,
            "the largest allowed ask is {} bytes, over the bound of {BODY_MAX}",
            frame.len() - HEAD_LEN
        );
        // And the door's reading bound is the same one: a head claiming
        // one byte past it is refused before the body is read. Only the
        // head goes onto the wire: the bound must stop a claim, not
        // wait for the body a claim would carry.
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let over = {
            let mut head = frame[..HEAD_LEN].to_vec();
            head[14..18].copy_from_slice(&((BODY_MAX + 1) as u32).to_le_bytes());
            asker.write_all(&head).expect("the head goes out");
            read_head(&mut door_end)
        };
        assert!(
            matches!(over, Err(Bad::Shape)),
            "a body one byte past the bound is read, not refused: {over:?}"
        );
    }

    /// The cap of the setting on the wire: an ask whose component is
    /// exactly at the cap writes and reads back whole; one byte past it
    /// is refused on the way out, and a frame claiming one byte past it
    /// is refused on the way in before a byte of the claim is taken.
    #[test]
    fn an_ask_at_the_cap_round_trips_and_one_past_is_refused() {
        let mut a = law_ask(3);
        a.code = Code::Component(vec![7u8; COMPONENT_MAX]);
        let frame = a.encode().expect("the cap itself is carried");
        let back = Ask::decode(&frame[HEAD_LEN..]).expect("the ask at the cap reads back");
        assert_eq!(back.code, a.code, "the component at the cap rode wrong");
        let mut over = law_ask(3);
        over.code = Code::Component(vec![7u8; COMPONENT_MAX + 1]);
        assert!(
            over.encode().is_err(),
            "one byte past the cap is no ask on the way out"
        );
        // On the way in: the claim is read against the cap, not the
        // bytes, so the door never allocates past the cap for a claim.
        // The old shape: the body ends at the module count, which the
        // claim is written over.
        let mut plain = law_ask(3);
        plain.takes_reports = false;
        let mut body = plain.encode().expect("an ask frames")[HEAD_LEN..].to_vec();
        // The code stands where the last zero-length component stood:
        // rewrite its kind and length as a claim one past the cap.
        let claim = {
            let at = body.len() - 2; // before the zero module count
                                     // walk back over the component: kind, length, bytes are the
                                     // ask's tail before the count; rewrite the kind to a
                                     // component claim of COMPONENT_MAX + 1 bytes.
            body.truncate(at);
            body.push(0);
            ((COMPONENT_MAX + 1) as u32).to_le_bytes().to_vec()
        };
        body.extend_from_slice(&claim);
        assert!(
            Ask::decode(&body).is_err(),
            "a component claim one byte past the cap is refused before it allocates"
        );
    }

    /// The setting changes the cap: a component the default would carry
    /// is refused at a smaller one, on both sides of the wire, and the
    /// reading of the setting's text holds the shape the load's rule
    /// holds it to.
    #[test]
    fn the_setting_changes_the_cap() {
        let small = COMPONENT_MAX_MIN;
        let mut a = law_ask(4);
        a.code = Code::Component(vec![9u8; small]);
        let frame = a
            .encode_at(small)
            .expect("a component at the small cap frames");
        assert!(
            Ask::decode_at(&frame[HEAD_LEN..], small).is_ok(),
            "the small cap reads its own ask"
        );
        let mut over = law_ask(4);
        over.code = Code::Component(vec![9u8; small + 1]);
        assert!(
            over.encode_at(small).is_err(),
            "one byte past the small cap is no ask"
        );
        // The same bytes pass at the default: it is the cap that speaks,
        // not the codec.
        assert!(
            Ask::decode_at(&frame[HEAD_LEN..], COMPONENT_MAX).is_ok(),
            "the default cap must read what a smaller cap wrote"
        );
        // The setting's text, as the load's rule reads it too.
        for (text, want) in [
            ("", Some(COMPONENT_MAX)),
            ("33554432", Some(32 << 20)),
            ("1048576", Some(1 << 20)),
            ("67108864", Some(64 << 20)),
            ("1048575", None),
            ("524288", None),
            ("0", None),
            ("786432", None),
            ("1048577", None),
            ("70254592", None),
            ("12mib", None),
            ("-1", None),
            ("+33554432", None),
            ("033554432", None),
            (" 33554432", None),
            ("33554432 ", None),
        ] {
            assert_eq!(
                component_max_of(text),
                want,
                "the text {text:?} reads wrong"
            );
        }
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

    /// A door that refuses and closes before the ask is whole has still
    /// said why: the asker's send fails, and the refusal left on the
    /// connection is the ending. Nothing else left there is: an answer of
    /// a run, a refusal under a key and a door that left nothing all end
    /// `Crashed`, at once.
    #[test]
    fn a_refusal_left_by_a_closed_door_ends_the_ask_and_no_other_answer_does() {
        let refusals = [
            (0, 0, Some(Answer::Peer(REFUSALS[1]))),
            (0, 0, Some(Answer::Refused(DOOR_REFUSALS[0]))),
        ];
        let others = [
            (0, 0, Some(Answer::Returned(b"{}".to_vec()))),
            (42, 1, Some(Answer::Returned(b"{}".to_vec()))),
            (0, 0, Some(Answer::Full)),
            (42, 1, Some(Answer::Refused(DOOR_REFUSALS[0]))),
            (0, 0, None),
        ];
        for (key, id, left) in refusals.into_iter().chain(others) {
            let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
            if let Some(answer) = &left {
                let frame = answer.encode(key, id).expect("a frame");
                door_end.write_all(&frame).expect("the answer goes out");
            }
            drop(door_end);
            let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
            let at = Instant::now();
            let stopped = ask(&mut asker, &law_ask(42), &ours, Duration::from_secs(30))
                .expect_err("an ask that never went out has no answer");
            assert!(
                at.elapsed() < Duration::from_secs(10),
                "the ask waited {:?} on a door that is gone",
                at.elapsed()
            );
            match (key, &left, &stopped) {
                (0, Some(Answer::Peer(want)), Stopped::Peer(got)) => assert_eq!(got, want),
                (0, Some(Answer::Refused(want)), Stopped::Refused(got)) => assert_eq!(got, want),
                (0, Some(Answer::Peer(_) | Answer::Refused(_)), s) => {
                    panic!("the refusal {left:?} read as {s:?}")
                }
                (_, _, Stopped::Crashed) => {}
                (_, _, s) => panic!("{left:?} at key {key} read as {s:?}"),
            }
        }
    }

    /// The door reads the whole ask, refuses it and closes, and only then
    /// does the asker send its channel: that send fails, and the refusal is
    /// still the ending.
    #[test]
    fn a_refusal_that_beats_the_channel_ends_the_ask() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let door = thread::spawn(move || {
            let (_, _, _, len) = read_head(&mut door_end).expect("a head reads");
            door_end
                .read_exact(&mut vec![0u8; len])
                .expect("the body reads");
            let refusal = Answer::Refused(DOOR_REFUSALS[0]).encode(0, 0);
            door_end
                .write_all(&refusal.expect("a frame"))
                .expect("the refusal goes out");
        });
        let limit = Duration::from_secs(30);
        let deadline = Instant::now() + limit;
        let sent = send_whole(
            &mut asker,
            &law_ask(42),
            limit,
            deadline,
            COMPONENT_MAX,
            |s| {
                door.join().expect("the door answered and closed");
                super::send_channel(s, &ours)
            },
        );
        assert!(
            matches!(sent, Err(Stopped::Refused(why)) if why == DOOR_REFUSALS[0]),
            "the refusal read as {sent:?}"
        );
    }

    /// A door that shut only its reading side breaks the asker's send too,
    /// and may say nothing more: the wait for its refusal ends long before
    /// the ask's own time, as `Crashed`.
    #[test]
    fn a_door_that_stops_reading_and_says_nothing_ends_the_ask_soon() {
        let (mut asker, door_end) = UnixStream::pair().expect("a connection");
        door_end
            .shutdown(std::net::Shutdown::Read)
            .expect("the door reads no more");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let at = Instant::now();
        let answer = ask(&mut asker, &law_ask(42), &ours, Duration::from_secs(60));
        assert!(
            matches!(answer, Err(Stopped::Crashed)),
            "a silent door read as {answer:?}"
        );
        assert!(
            at.elapsed() < Duration::from_secs(30),
            "the ask waited {:?}",
            at.elapsed()
        );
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

    /// A record of a stored entry rides the ask whole, and the shapes
    /// without one still read (H5, expand before contract): a new
    /// asker writes the tail as a bare `0` and reads as taking the
    /// door's reports; the frame an asker wrote before the tail stood
    /// ends at the modules, reads as no record, and reads as taking no
    /// reports either.
    #[test]
    fn an_ask_carries_its_record_and_the_old_shape_still_reads() {
        let mut a = law_ask(11);
        a.cache = vec![CacheEntry {
            name: entry_name(),
            sha256: "b".repeat(64),
        }];
        let frame = a.encode().expect("an ask with a record frames");
        let back = Ask::decode(&frame[HEAD_LEN..]).expect("the ask reads back");
        assert_eq!(back.cache, a.cache, "the record rode wrong");
        assert!(
            back.takes_reports,
            "an ask carrying a record read as not taking reports"
        );
        // The new shape with no record: the tail stands as a bare `0`.
        let plain = law_ask(11);
        let frame = plain.encode().expect("an ask without a record frames");
        assert_eq!(
            *frame.last().expect("the tail byte"),
            0,
            "an asker that takes reports must write the empty tail"
        );
        let back = Ask::decode(&frame[HEAD_LEN..]).expect("the empty tail reads");
        assert!(back.cache.is_empty(), "an absent record read as one");
        assert!(
            back.takes_reports,
            "the empty tail did not say the new shape"
        );
        // The old shape: no trailing byte at all. The record stands
        // behind the modules, so what a former asker wrote simply ends
        // at the module count and reads as no record — and as an asker
        // that understands no report.
        let old =
            Ask::decode(&frame[HEAD_LEN..frame.len() - 1]).expect("the old shape still reads");
        assert!(old.cache.is_empty(), "the old shape read a record");
        assert!(
            !old.takes_reports,
            "the old shape read as taking the door's reports"
        );
    }

    /// Every record core holds for the ask's bytes rides with the ask
    /// (H4), and the shapes stay readable both ways (R9): a set of
    /// names frames whole and reads back whole in the order it rode, a
    /// single record is still written in the one-record shape so a
    /// door from before the set reads it, and a set of no names, of
    /// one name, or past the cap of one key's set is no ask.
    #[test]
    fn an_ask_carries_every_record_of_its_bytes() {
        let entries = |count: usize| -> Vec<CacheEntry> {
            (0..count)
                .map(|i| CacheEntry {
                    name: format!(
                        "{}-{:016x}.cwasm",
                        crate::sum::sha256_hex(b"(component)"),
                        0xabcd_u64 + i as u64,
                    ),
                    sha256: "b".repeat(64),
                })
                .collect()
        };
        let mut a = law_ask(11);
        a.cache = entries(ENTRY_NAMES_MAX);
        let back = Ask::decode(&a.encode().expect("an ask with a set frames")[HEAD_LEN..])
            .expect("the set reads back");
        assert_eq!(back.cache, a.cache, "a record set rode wrong");
        assert!(back.takes_reports, "a set read as taking no reports");
        // The one-record shape stands: a single record is written as
        // it was before the set, so a door that knows no `2` still
        // reads a one-record ask whole.
        let mut one = law_ask(11);
        one.takes_reports = false;
        one.cache = entries(1);
        let body = one.encode().expect("a single record frames")[HEAD_LEN..].to_vec();
        let mut bare = law_ask(11);
        bare.takes_reports = false;
        let bare = bare.encode().expect("a plain ask frames")[HEAD_LEN..].to_vec();
        assert_eq!(
            body[bare.len()],
            1,
            "a single record did not ride the one-record shape"
        );
        // The set shape by hand: a `2` with its count, read at the
        // bounds of one key's set and refused past them.
        let text = |s: &str| -> Vec<u8> {
            let mut out = (s.len() as u16).to_le_bytes().to_vec();
            out.extend_from_slice(s.as_bytes());
            out
        };
        let set_body = |names: &[CacheEntry]| -> Vec<u8> {
            let mut body = bare.clone();
            body.push(2);
            body.extend_from_slice(&(names.len() as u16).to_le_bytes());
            for entry in names {
                body.extend_from_slice(&text(&entry.name));
                body.extend_from_slice(&text(&entry.sha256));
            }
            body
        };
        assert_eq!(
            Ask::decode(&set_body(&entries(2)))
                .expect("a two-name set reads")
                .cache
                .len(),
            2,
            "the set shape read otherwise"
        );
        assert!(
            Ask::decode(&set_body(&entries(0))).is_err(),
            "a set of no names read as an ask"
        );
        assert!(
            Ask::decode(&set_body(&entries(1))).is_err(),
            "a one-name set read where the one-record shape stands"
        );
        assert!(
            Ask::decode(&set_body(&entries(ENTRY_NAMES_MAX + 1))).is_err(),
            "a set past the cap of one key read as an ask"
        );
        // The encoder keeps the cap too: no over-cap set frames.
        let mut over = law_ask(11);
        over.cache = entries(ENTRY_NAMES_MAX + 1);
        assert!(over.encode().is_err(), "an over-cap set framed");
    }

    /// A record of a shape the wire does not name is refused on the way
    /// in: a name that is no entry's, and a sha of other than sixty-four
    /// lowercase hex, are no record and no ask.
    #[test]
    fn a_record_of_another_shape_is_refused() {
        let text = |s: &str| -> Vec<u8> {
            let mut out = (s.len() as u16).to_le_bytes().to_vec();
            out.extend_from_slice(s.as_bytes());
            out
        };
        let body_of = |name: &str, sha: &str| -> Vec<u8> {
            // The old-shape body, ending at the module count: the
            // record tail is appended by hand onto it.
            let mut plain = law_ask(1);
            plain.takes_reports = false;
            let mut body = plain.encode().expect("an ask frames")[HEAD_LEN..].to_vec();
            body.push(1);
            body.extend_from_slice(&text(name));
            body.extend_from_slice(&text(sha));
            body
        };
        assert_eq!(
            Ask::decode(&body_of(&entry_name(), &"b".repeat(64)))
                .expect("a whole record reads")
                .cache
                .first()
                .expect("the record reads back")
                .name,
            entry_name()
        );
        assert!(
            Ask::decode(&body_of("nope.cwasm", &"b".repeat(64))).is_err(),
            "a name of no entry's shape was taken"
        );
        assert!(
            Ask::decode(&body_of(&entry_name(), &"B".repeat(64))).is_err(),
            "uppercase hex read as a sha"
        );
        assert!(
            Ask::decode(&body_of(&entry_name(), &"b".repeat(63))).is_err(),
            "a short sha read as one"
        );
    }

    /// The door's report of a newly stored entry rides the answer whole
    /// and comes back to the asker's reader: `ask_receipt_at` keeps the
    /// entry the door named, and the plain reader of the same frame sees
    /// the run's bytes (H5).
    #[test]
    fn the_doors_report_of_a_stored_entry_reaches_the_asks_reader() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let entry = CacheEntry {
            name: entry_name(),
            sha256: "c".repeat(64),
        };
        let frame = Answer::Stored {
            returned: b"allow".to_vec(),
            entry: entry.clone(),
        }
        .encode(42, 1)
        .expect("a stored answer frames");
        door_end.write_all(&frame).expect("the answer goes out");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let receipt = ask_receipt_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_secs(10),
            COMPONENT_MAX,
        )
        .expect("the ask got its answer");
        assert_eq!(receipt.bytes, b"allow", "the run's bytes came back");
        assert_eq!(receipt.entry, Some(entry), "the report was lost");
    }

    /// A report that names another component's hash is refused where
    /// the asker reads it: the name's hash part must be the sha256 of
    /// the very bytes this ask sent, computed from what core holds and
    /// never from the name the operator wrote. Neither the word's
    /// entry nor a stored answer's entry survives under an alien name,
    /// and the ask's own ending is answered whole — the record of bytes
    /// this ask never compiled reaches no record.
    #[test]
    fn an_entry_named_for_another_component_is_refused_and_lost() {
        let alien = CacheEntry {
            name: format!("{}-{:016x}.cwasm", "a".repeat(64), 0xabcd_u64),
            sha256: "d".repeat(64),
        };
        // The word's entry: the door's word stands, its alien entry
        // does not.
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let word = Answer::Started {
            entry: Some(alien.clone()),
        }
        .encode(42, 1)
        .expect("the word frames");
        door_end.write_all(&word).expect("the word goes out");
        let frame = Answer::Returned(b"allow".to_vec())
            .encode(42, 1)
            .expect("an answer frames");
        door_end.write_all(&frame).expect("the answer goes out");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let (receipt, stored) = ask_report_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_secs(10),
            COMPONENT_MAX,
            Some(Duration::from_secs(30)),
        );
        let receipt = receipt.expect("the ask is answered on its own bytes");
        assert_eq!(receipt.bytes, b"allow", "the answer was lost");
        assert!(receipt.entry.is_none(), "the alien entry rode the receipt");
        assert!(stored.is_none(), "the alien entry was kept for a record");
        // The stored answer's entry: the run's bytes stand, the report
        // does not.
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let stored_frame = Answer::Stored {
            returned: b"allow".to_vec(),
            entry: alien.clone(),
        }
        .encode(42, 1)
        .expect("a stored answer frames");
        door_end
            .write_all(&stored_frame)
            .expect("the answer goes out");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let receipt = ask_receipt_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_secs(10),
            COMPONENT_MAX,
        )
        .expect("the ask is answered");
        assert_eq!(receipt.bytes, b"allow", "the stored answer was lost");
        assert!(
            receipt.entry.is_none(),
            "a report of another component's entry landed"
        );
    }

    /// The answer's reader bounds the claim of the head, not the other
    /// way round: a head of an answer claiming a body wider than the
    /// widest answer there is is refused as `Shape` at the head, before
    /// a byte of body is read for it. Before the bound stood, the claim
    /// was taken as room to lay out, and the read of an unanswered
    /// claim ended as `Closed` only after the bytes were reserved.
    #[test]
    fn an_answer_head_past_the_answer_cap_is_refused_as_shape() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let mut head = [0u8; HEAD_LEN];
        head[0] = VERSION;
        head[1] = KIND_ANSWER;
        head[2..10].copy_from_slice(&42u64.to_le_bytes());
        head[10..14].copy_from_slice(&1u32.to_le_bytes());
        let claim = (ANSWER_BODY_MAX + 1) as u32;
        head[14..18].copy_from_slice(&claim.to_le_bytes());
        door_end.write_all(&head).expect("the head goes");
        drop(door_end);
        assert!(
            matches!(read_answer_at(&mut asker), Err(Bad::Shape)),
            "the over-long claim was not refused as shape"
        );
    }

    /// A cold compile longer than the run's time is not too long for a
    /// two-phase ask: the door writes its word that the component is
    /// ready, and the run's limit starts from that word, not from the
    /// ask. A door that compiles past the run's limit and then answers
    /// is answered, its reported entry kept — not left `Late` while the
    /// compile was still its own bound's business.
    #[test]
    fn the_run_time_starts_at_the_doors_word_that_the_component_is_ready() {
        let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
        let entry = CacheEntry {
            name: entry_name(),
            sha256: "d".repeat(64),
        };
        let slow = thread::spawn(move || {
            // Past the run's limit, as a cold compile may well be: the
            // word, and the answer the run then gives.
            thread::sleep(Duration::from_millis(400));
            let word = Answer::Started { entry: Some(entry) }
                .encode(42, 1)
                .expect("the word frames");
            door_end.write_all(&word).expect("the word goes out");
            let frame = Answer::Returned(b"allow".to_vec())
                .encode(42, 1)
                .expect("an answer frames");
            door_end.write_all(&frame).expect("the answer goes out");
        });
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let (receipt, stored) = ask_report_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_millis(300),
            COMPONENT_MAX,
            Some(Duration::from_secs(30)),
        );
        slow.join().expect("the slow door ends");
        let receipt = receipt.expect("the compile's own bound, not the run's, held the ask");
        assert_eq!(receipt.bytes, b"allow", "the slow compile lost the answer");
        assert_eq!(
            stored.as_ref().map(|e| &e.sha256),
            Some(&"d".repeat(64)),
            "the word's entry was lost"
        );
    }

    /// The compile's bound is no ask's to wait who can never receive
    /// its word: a script ask has no compile, and a quiet door ends it
    /// at the run's own limit, not at the compile's patience. A door
    /// that answers nothing must hold a script ask no longer than the
    /// run's time and its patience, however long a bound the asker
    /// carried for a component it never asked with.
    #[test]
    fn a_script_ask_of_a_quiet_door_gives_up_at_the_runs_own_time() {
        let (mut asker, door_end) = UnixStream::pair().expect("a connection");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let mut a = law_ask(42);
        a.code = Code::Script {
            entry: "dist/hook/main.js".to_string(),
            files: vec![(
                "dist/hook/main.js".to_string(),
                "export function run(ctx) { return ctx; }".to_string(),
            )],
        };
        let at = Instant::now();
        let (receipt, stored) = ask_report_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_millis(300),
            COMPONENT_MAX,
            Some(Duration::from_secs(30)),
        );
        drop(door_end);
        assert!(
            matches!(receipt, Err(Stopped::Late)),
            "the quiet door ends the script ask Late, got {receipt:?}"
        );
        assert!(stored.is_none(), "a quiet door reported an entry");
        assert!(
            at.elapsed() < Duration::from_secs(5),
            "the script ask waited the compile's bound, not the run's limit: {:?}",
            at.elapsed()
        );
    }

    /// The compile bound expiring is an ending, not a wait without one:
    /// a two-phase ask of a quiet door is `Late` with nothing beside it
    /// when the word never comes in the compile's own time, and the
    /// bound of that time is kept by the ask, not by the door's
    /// liveliness. The margin is seconds-wide: a loaded runner is no
    /// reason to blame the bound for its own slowness.
    #[test]
    fn a_word_past_the_compile_bound_ends_the_ask_late_with_nothing() {
        let (mut asker, door_end) = UnixStream::pair().expect("a connection");
        let (ours, _theirs) = UnixStream::pair().expect("the run's channel");
        let a = law_ask(42);
        let at = Instant::now();
        let (receipt, stored) = ask_report_at(
            &mut asker,
            &a,
            &ours,
            Duration::from_secs(30),
            COMPONENT_MAX,
            Some(Duration::from_millis(300)),
        );
        drop(door_end);
        assert!(
            matches!(receipt, Err(Stopped::Late)),
            "the bound ends the ask Late, got {receipt:?}"
        );
        assert!(stored.is_none(), "a quiet door reported an entry");
        assert!(
            at.elapsed() < Duration::from_secs(5),
            "the compile's bound, not the run's thirty seconds, ended the ask: {:?}",
            at.elapsed()
        );
    }

    /// The two shapes the record vouches for, tested at their owner: an
    /// entry's name and a sha's hex, and nothing beside them.
    #[test]
    fn the_record_shapes_are_theirs_alone() {
        assert!(entry_shape(&entry_name()));
        assert!(
            !entry_shape(&entry_name().to_uppercase()),
            "hex must be lowercase"
        );
        assert!(!entry_shape(&entry_name().replace('-', "_")));
        assert!(!entry_shape(&entry_name().replace(".cwasm", ".wat")));
        assert!(sha_shape(&"0".repeat(64)));
        assert!(!sha_shape(&"0".repeat(65)));
        assert!(!sha_shape(""));
    }

    /// The name is the operator side's text, and no name of it may
    /// cut core down: an entry name of eighty-seven bytes with a
    /// two-byte character across one of the part bounds — the byte 64
    /// where the hash part was cut, the byte 81 where the ending was
    /// — reads as no entry's shape and panics nothing, and the answer
    /// that names it is refused with a word. Before the checks went
    /// to bytes, the one such frame from the operator side panicked
    /// the asker's thread: a name was cut as text at a byte that is
    /// no character boundary.
    #[test]
    fn an_entry_name_of_a_wide_character_is_refused_and_cuts_nothing() {
        // Sixty-three hex, then a two-byte character across the byte
        // the hash part was cut at, then the fill of an entry name.
        let mut across_64 = "a".repeat(63);
        across_64.push('é');
        across_64.push_str(&"0".repeat(22));
        assert_eq!(across_64.len(), 87, "the name fills an entry's bytes");
        // The other part: sixty-four hex, the dash, fifteen hex, and a
        // two-byte character across the byte the ending was cut at.
        let mut across_81 = "a".repeat(64);
        across_81.push('-');
        across_81.push_str(&"0".repeat(15));
        across_81.push('é');
        across_81.push_str(&"0".repeat(5));
        assert_eq!(across_81.len(), 87, "the name fills an entry's bytes");
        for name in [&across_64, &across_81] {
            assert!(
                !entry_shape(name),
                "a name of a wide character read as an entry's: {name}"
            );
            // The answer that names it is refused with a word, and
            // nothing of the read panics: this reader is core's asker
            // itself, and no frame of a hostile door is to reach
            // core's thread with a panic.
            let (mut asker, mut door_end) = UnixStream::pair().expect("a connection");
            let frame = Answer::Started {
                entry: Some(CacheEntry {
                    name: name.clone(),
                    sha256: "b".repeat(64),
                }),
            }
            .encode(42, 1)
            .expect("the word frames");
            door_end.write_all(&frame).expect("the word goes out");
            assert!(
                read_answer(&mut asker).is_err(),
                "the wide entry name was read as an answer: {name}"
            );
        }
        // The sha is judged the same way: sixty-four bytes are not
        // sixty-four hex when one of them opens a character.
        let mut wide_sha = "0".repeat(62);
        wide_sha.push('é');
        assert_eq!(wide_sha.len(), 64);
        assert!(!sha_shape(&wide_sha), "a wide byte read as a hex digit");
    }

    /// The name of a law's own entry: the sha256 of the bytes a law's
    /// ask carries, the compatibility tag's sixteen hex, and the
    /// ending, as `compile` writes it. The asker binds every report to
    /// the bytes of the ask that produced it, so a law's entry must be
    /// named by what its own ask sent.
    fn entry_name() -> String {
        format!(
            "{}-{:016x}.cwasm",
            crate::sum::sha256_hex(b"(component)"),
            0xabcd_u64
        )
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
