//! The service door: every ask of a plugin run passes through it (plugin
//! spec 10.5 and 10.10, floating part 1.2). The door listens on the
//! socket it is given on its standard input, the way a systemd
//! `StandardInput=socket` unit hands one. Its unit starts the command;
//! with no socket on it the door stops on that setting and the unit stays
//! stopped. The dispatcher asks it before it starts a cycle that a plugin's
//! start hook gates. It
//! checks each peer before it reads a frame of its ask,
//! takes a run slot from the operator's own cap or refuses with `Full`,
//! links the run's four ports `fs`, `log`, `git` and `model`, and the
//! `wasm` and `run` rows of the module engine (`crate::module`), which
//! answer only the modules of the ask itself,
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

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock, PoisonError, Weak};
use std::thread;
use std::time::Duration;

#[cfg(any(test, feature = "testing"))]
pub use crate::compile::CompileHold;
use crate::compile::{Cache, Compile};
use tehas_core::plugin::apart;
use tehas_core::plugin::door::{self, KIND_ASK, KIND_FORGET};
use tehas_plugin_api::bindings::tehas::plugin::model::ChatRequest;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::ctx::Ctx;
use tehas_plugin_api::grant::{Grant, Grants, Live, Name as GrantName};
use tehas_plugin_api::host::Host;
use tehas_plugin_api::port::{Fs, Git, Log, Model};
use wasmtime::Engine;

use crate::channel::CoreChannel;
use crate::engine::{self, add_engine, Script};
use crate::files::Files;
use crate::hostfns::{add_fs, add_git, add_log, add_model};
use crate::imports::{interface, Imports};
use crate::limits::Limits;
use crate::lines::Lines;
use crate::module::{self, Entries};
use crate::run::{Exports, Operator, RUNS};
use crate::rundirs::{RunDirs, FORGOTTEN};

/// The door's wire — its ask and answer, frame readers and writer,
/// refusals and endings — stands in `tehas_core::plugin::door`; the
/// door re-exports it so the asker and the laws keep one reading of
/// it beside the peer check and the run wiring the door keeps here.
pub use tehas_core::plugin::door::{
    read_answer, read_answer_at, write_ask, write_frame, Answer, Ask, Bad, Code, ModuleBytes,
    Stopped, COMPONENT_MAX, CTX_MAX, DOOR_REFUSALS, GRANTS_MAX, MODULES_MAX, MODULE_BYTES_MAX,
    NAME_MAX, PATH_MAX, REFUSALS,
};

/// How long the door waits for a peer to write its whole ask before it
/// drops the connection: the asker connects first and writes its whole
/// ask as soon as it has connected, so only a peer that stopped talking
/// waits this long.
const ASK_WAIT: Duration = Duration::from_secs(30);

/// The door's words when a fresh compile ran past the door's own bound:
/// the ask timed out on the compile, not on the run. The asker's reader
/// has no ending softer than any failed run's, and the record follows
/// the compile whenever it lands.
const COMPILE_TIMEOUT: &str = "the door's compile passed its time";

/// The environment variable naming the instance's login user, which the
/// program that starts the door gives it. Without it the door cannot
/// check a peer's uid against anything, so it does not start.
const LOGIN_UID_ENV: &str = "TEHAS_OPERATOR_LOGIN_UID";

/// The environment naming the door's component cap, the instance setting
/// of the same name: the door reads every ask's frame at it, and the
/// poll writes them at it, from the same load.
const COMPONENT_MAX_ENV: &str = "TEHAS_PLUGIN_COMPONENT_MAX";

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

/// The whole ask of the next connection, head and body, at the default
/// component cap. Err says why there is none: the peer closed, went
/// quiet, or wrote no ask of the door. The fuzz surface reads asks this
/// way; the door itself reads them at its own cap through `read_asked`.
#[cfg(any(feature = "fuzzing", test))]
pub(crate) fn read_ask(stream: &mut UnixStream) -> Result<Ask, Bad> {
    match read_asked(stream, COMPONENT_MAX)? {
        Asked::Run(ask) => Ok(*ask),
        Asked::Forget(_) => Err(Bad::Shape),
    }
}

/// What a connection asks: a run, or that a plugin's kept files go.
enum Asked {
    Run(Box<Ask>),
    Forget(door::Forget),
}

/// The ask of the next connection at the door's component cap: the head's
/// length is read against the body bound of the cap, and every length of
/// the body against the cap, before a byte of it is taken.
fn read_asked(stream: &mut UnixStream, component_max: usize) -> Result<Asked, Bad> {
    let (kind, key, id, len) = door::read_head_at(stream, door::body_max(component_max))?;
    if kind == KIND_FORGET && len <= door::FORGET_BODY_MAX {
        let mut body = vec![0u8; len];
        door::read_exact(stream, &mut body)?;
        return door::Forget::decode(key, id, &body)
            .map(Asked::Forget)
            .map_err(|_| Bad::Shape);
    }
    if kind != KIND_ASK {
        return Err(Bad::Shape);
    }
    // The body is laid out as it is read, [`READ_CHUNK`] bytes at a
    // time: a head that claims the whole bound of the cap makes the
    // door hold the claim's bytes and nothing more, so an unanswered
    // claim is never an allocation.
    let mut body = Vec::new();
    let mut chunk = [0u8; READ_CHUNK];
    while body.len() < len {
        let want = (len - body.len()).min(READ_CHUNK);
        door::read_exact(stream, &mut chunk[..want])?;
        body.extend_from_slice(&chunk[..want]);
    }
    let mut ask = Ask::decode_at(&body, component_max).map_err(|_| Bad::Shape)?;
    ask.key = key;
    ask.id = id;
    Ok(Asked::Run(Box::new(ask)))
}

/// The most bytes of a claimed body taken at a time: see
/// [`read_asked`].
const READ_CHUNK: usize = 64 << 10;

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
    door::write_frame(stream, &answer.encode(key, id).map_err(io::Error::other)?)
}

/// A fresh set of run directories under the operator's directory `op`,
/// named by the door's own run count. A name that stands was left by an
/// earlier door that died mid-run: it is tried again with the next
/// number, a bounded few times, and never entered. The door's start
/// sweep has usually taken such leftovers already, so the first name is
/// free. Public for the laws, which drive the next ask's name the way
/// the door's run start does.
pub fn made_dirs(made: &AtomicU64, op: &Path, plugin: &str) -> Result<RunDirs, crate::run::Ended> {
    for _ in 0..8 {
        let run = made.fetch_add(1, Ordering::Relaxed);
        match RunDirs::fresh(op, plugin, run, false) {
            Ok(dirs) => return Ok(dirs),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(crate::run::Ended::Failed(e.into())),
        }
    }
    Err(crate::run::Ended::Failed(wasmtime::Error::msg(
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
    // Held as long as a call of the run may still write to `/state`: see
    // [`Service::kept_by`].
    _kept: Arc<()>,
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

/// The one script of an ask's files (`tehas_core::plugin::dist::link`),
/// joined in a process apart: code that ends its parser ends this ask and
/// not the door.
fn joined(entry: &str, files: &[(String, String)], within: Duration) -> Result<String, String> {
    let driver = interface("driver").unwrap_or_default();
    let (package, version) = driver
        .split_once("/driver@")
        .ok_or("the world names no package")?;
    let file = |path: &str| {
        files
            .iter()
            .find(|(at, _)| at == path)
            .map(|(_, text)| text.clone())
    };
    apart::link(entry, package, version, &file, within)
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
    /// The runs that passed the door and started: only the laws read
    /// it, so it stands only where the laws run.
    #[cfg(any(test, feature = "testing"))]
    started: AtomicUsize,
    /// The connections the accept loop is serving now: only the laws'
    /// keeper reads it, so it stands only where the laws run.
    #[cfg(any(test, feature = "testing"))]
    served: AtomicUsize,
    running: Mutex<BTreeSet<String>>,
    /// The plugins whose ports to their kept files still stand, by name.
    kept: Mutex<BTreeMap<String, Weak<()>>>,
    /// The look this process takes at its own protections before each run.
    /// It does not come back where they are not in force. The program's door
    /// has it from [`door_from_env`]; a door of the laws has none.
    before_run: Box<dyn Fn() + Send + Sync>,
    /// The JavaScript engine, or why there is none. Unset while it is
    /// being compiled.
    script: Arc<OnceLock<Result<Script, String>>>,
    /// The door's component cap, as the instance's setting gives it: the
    /// frame bound of every ask this door reads, and the cap its decoder
    /// never allocates past.
    component_max: usize,
    /// The operator's cache of compiled components, standing in its own
    /// directory: the second ask of one component deserializes.
    compiles: Cache,
    /// The door's own bound on one fresh compile, nanoseconds: while a
    /// compile stands within it the plugin's place at the door stands
    /// held, as it always did; a compile that runs past it finishes on
    /// its thread alone, and the plugin's place is freed at the bound.
    /// The default is the asker's own compile bound: the door is no
    /// less patient of its own than the asker is of the door. Only a
    /// law moves it from that bound, so the cell stands only where the
    /// laws run; elsewhere [`Service::compile_wait`] is the constant.
    #[cfg(any(test, feature = "testing"))]
    compile_wait: AtomicU64,
}

impl Service {
    /// A door for one instance: the operator that runs the runs, the
    /// peer every ask's connection must show, the `/etc/group` text read
    /// once at the door's start for that check, and the operator's own
    /// directory `op`, where each run's directories are built and its
    /// kept files stand. The door of an instance comes from
    /// [`door_from_env`] at its own cap; only the laws ask for one this
    /// way.
    #[cfg(any(test, feature = "testing"))]
    pub fn new(
        operator: Operator,
        peer: Peer,
        group_text: String,
        op: std::path::PathBuf,
    ) -> Service {
        Service::new_at(operator, peer, group_text, op, COMPONENT_MAX)
    }

    /// A door at the component cap its instance names: the cap the
    /// asker's frame is written at and this door reads at, so the two
    /// sides of the wire hold the same number.
    pub fn new_at(
        operator: Operator,
        peer: Peer,
        group_text: String,
        op: std::path::PathBuf,
        component_max: usize,
    ) -> Service {
        let compiles = Cache::new(operator.engine(), &op);
        Service {
            operator,
            peer,
            group_text,
            op,
            made: AtomicU64::new(0),
            #[cfg(any(test, feature = "testing"))]
            started: AtomicUsize::new(0),
            #[cfg(any(test, feature = "testing"))]
            served: AtomicUsize::new(0),
            running: Mutex::new(BTreeSet::new()),
            kept: Mutex::new(BTreeMap::new()),
            before_run: Box::new(|| {}),
            script: Arc::new(OnceLock::new()),
            component_max,
            compiles,
            #[cfg(any(test, feature = "testing"))]
            compile_wait: AtomicU64::new(door::COMPILE_MAX.as_nanos() as u64),
        }
    }

    /// The component cap this door reads asks at: the number a law
    /// checks the door kept, beside the cap its asker wrote at.
    #[cfg(any(test, feature = "testing"))]
    pub fn component_max(&self) -> usize {
        self.component_max
    }

    /// How many components this door has compiled rather than read from
    /// its cache. A law drives one component twice and reads this
    /// between the asks to see the second one deserialized.
    #[cfg(any(test, feature = "testing"))]
    pub fn compiles(&self) -> usize {
        self.compiles.compiled()
    }

    /// How many compiles this door has in flight now, held or
    /// abandoned — the number the laws of the compile caps read to see
    /// it never pass the bounds of `crate::compile`.
    #[cfg(any(test, feature = "testing"))]
    pub fn compiling(&self) -> usize {
        self.compiles.compiling()
    }

    /// How many entries this door has stored and not yet reported: the
    /// list the next ask of those bytes carries home.
    #[cfg(any(test, feature = "testing"))]
    pub fn late(&self) -> usize {
        self.compiles.late_len()
    }

    /// How many compiles this door has begun, refused ones among them:
    /// the number the laws read to see a failing component compiled
    /// once and the asks since then compiled nothing.
    #[cfg(any(test, feature = "testing"))]
    pub fn attempts(&self) -> usize {
        self.compiles.tried()
    }

    /// How many failed compiles this door remembers: the bound the law
    /// of the failure memory reads.
    #[cfg(any(test, feature = "testing"))]
    pub fn failures(&self) -> usize {
        self.compiles.failed_len()
    }

    /// The law's slow-compile stand-in: every fresh compile of this
    /// door's cache waits `at` first, so a law can stand a compile
    /// longer than a run's time and read what the ask does around it.
    /// The door of an instance never sets it.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_compile_delay(&self, at: Duration) {
        self.compiles.set_delay(at);
    }

    /// Holds every fresh compile of this door until the returned
    /// [`CompileHold`] is dropped, so a law reads what the door does
    /// while one runs, and needs no clock to land inside it. The door of
    /// an instance never holds one.
    #[cfg(any(test, feature = "testing"))]
    pub fn hold_compiles(&self) -> CompileHold {
        self.compiles.hold()
    }

    /// The look before each run, for a law: the door of an instance gets it
    /// from [`door_from_env`].
    #[cfg(any(test, feature = "testing"))]
    pub fn set_before_run(&mut self, look: Box<dyn Fn() + Send + Sync>) {
        self.before_run = look;
    }

    /// The law's bound on one fresh compile: within it the plugin's
    /// place at the door stands held and the answer follows the
    /// compile; past it the place is freed, the ask answered as timed
    /// out, and the compile finished on its thread alone — still
    /// storing its entry, still saying the door's word if the asker
    /// can hear it. The law that stands a slow compile sets it; the
    /// door of an instance waits the asker's compile bound, the
    /// constant below.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_compile_wait(&self, at: Duration) {
        self.compile_wait
            .store(at.as_nanos() as u64, Ordering::Relaxed);
    }

    /// The door's own bound on one fresh compile: the asker's compile
    /// bound, which a law of the cold compile may move (see
    /// [`Service::set_compile_wait`]).
    fn compile_wait(&self) -> Duration {
        #[cfg(any(test, feature = "testing"))]
        {
            Duration::from_nanos(self.compile_wait.load(Ordering::Relaxed))
        }
        #[cfg(not(any(test, feature = "testing")))]
        {
            door::COMPILE_MAX
        }
    }

    /// Opens the JavaScript engine at `path` and compiles it. Asks of a
    /// component are answered meanwhile, so a caller does this beside the
    /// door's loop. The answer says why there is no engine.
    pub fn open_engine(&self, path: &Path) -> Result<(), String> {
        let opened = self
            .script
            .get_or_init(|| Script::open(&self.operator, path));
        opened.as_ref().map(|_| ()).map_err(String::clone)
    }

    /// The engine a script runs in.
    fn script(&self) -> Result<&Script, Stopped> {
        let why = match self.script.get() {
            Some(Ok(script)) => return Ok(script),
            Some(Err(why)) => why.as_str(),
            None => "the JavaScript engine is not ready",
        };
        Err(failed(wasmtime::Error::msg(why.to_string())))
    }

    /// The engine a component is compiled with.
    fn engine(&self) -> &Engine {
        self.operator.engine()
    }

    /// The runs the operator holds right now: the door keeps no count of
    /// its own, the cap has one owner. The number the laws read to see a
    /// held run go when its place frees.
    #[cfg(any(test, feature = "testing"))]
    pub fn running(&self) -> usize {
        self.operator.running()
    }

    /// The plugins that hold their place at this door now, whether or
    /// not a run of theirs has a slot yet: a compile holds it up to the
    /// door's bound.
    #[cfg(any(test, feature = "testing"))]
    pub fn plugins_held(&self) -> usize {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }

    /// The law's step for the engine's steady clock, for every run this
    /// door starts from here on: what `now` moves on by at each read and
    /// `resolution` answers, where production moves by
    /// [`STEP`](crate::engine::STEP). The law of the stepped clock lowers
    /// it to hold the step past its knee, as the L43 and L44 laws of
    /// `tools/engine/laws.mjs` do for the harness's own face.
    #[cfg(any(test, feature = "testing"))]
    pub fn set_steady_step(&self, step: u64) {
        self.operator.set_steady_step(step);
    }

    /// The bytes the last finished run's memory limiter had counted: the
    /// peak of linear memory the run's own limiter saw, which the law of
    /// the stepped clock reads after the run's ask (a linear memory never
    /// shrinks, so the count at the end is the peak).
    #[cfg(any(test, feature = "testing"))]
    pub fn run_memory_peak(&self) -> usize {
        self.operator.run_memory_peak()
    }

    /// The runs that passed the door and started: the number the laws
    /// read to see a run start once, or both of two asks.
    #[cfg(any(test, feature = "testing"))]
    pub fn started(&self) -> usize {
        self.started.load(Ordering::Relaxed)
    }

    /// The connections the door's accept loop is serving right now: the
    /// number the laws' keeper reads to see every door thread done
    /// writing under the operator's directory, before it removes one.
    /// Acquire, so the reading that sees the fall to none also sees
    /// what each counted connection wrote before it gave its count
    /// back.
    #[cfg(any(test, feature = "testing"))]
    pub fn served(&self) -> usize {
        self.served.load(Ordering::Acquire)
    }

    /// Count one run that passed the door and started, for the laws.
    fn note_started(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.started.fetch_add(1, Ordering::Relaxed);
    }

    /// Count one accepted connection as standing at the door, and give
    /// back the count when the returned guard is dropped: the door
    /// writes under the operator's directory through the whole of a
    /// connection, so a law standing on that directory's removal waits
    /// for this count to fall to none. The count is taken in the accept
    /// loop, before the connection's thread is spawned, and the guard
    /// gives it back on every way out of the handling, a panic among
    /// them. With the testing feature off there is no count and the
    /// guard is nothing.
    fn stand_connection(&self) -> Standing<'_> {
        #[cfg(any(test, feature = "testing"))]
        {
            self.served.fetch_add(1, Ordering::Relaxed);
            Standing { service: self }
        }
        #[cfg(not(any(test, feature = "testing")))]
        {
            Standing {
                door: std::marker::PhantomData,
            }
        }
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

    /// A hold on the kept files of `plugin`, which its run's ports carry. A
    /// host call that passed its deadline goes on after its run has ended
    /// and given its place back, and could write a file of a plugin that was
    /// just forgotten.
    fn kept_by(&self, plugin: &str) -> Arc<()> {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        kept.retain(|_, held| held.strong_count() > 0);
        if let Some(held) = kept.get(plugin).and_then(Weak::upgrade) {
            return held;
        }
        let held = Arc::new(());
        kept.insert(plugin.to_string(), Arc::downgrade(&held));
        held
    }

    /// The answer to an ask that a plugin's kept files go. It has the
    /// plugin's place at the door meanwhile, so no run of it starts, and it
    /// does not wait for one that goes on.
    fn forget(&self, f: &door::Forget) -> Answer {
        let Some(_place) = self.take_plugin(&f.plugin) else {
            return Answer::Full;
        };
        let held = {
            let kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
            kept.get(&f.plugin).is_some_and(|k| k.strong_count() > 0)
        };
        if held {
            return Answer::Full;
        }
        match RunDirs::forget_state(&self.op, &f.plugin, &f.repo) {
            Ok(()) => Answer::Returned(Vec::new()),
            Err(e) => Answer::Failed(e.to_string()),
        }
    }

    /// One plugin run, from this ask to the body's answer: the plugin's
    /// one place, the component compiled, the four ports linked once and
    /// the module engine's rows with them, and the run through the operator's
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
        ready: impl FnOnce(Option<door::CacheEntry>),
        word_stream: Option<UnixStream>,
        body: impl FnOnce(&mut Exports<'_, Host<Bundle>>) -> wasmtime::Result<R>,
    ) -> Result<(R, Option<door::CacheEntry>), Stopped> {
        let mut held = Some(
            self.take_plugin(&ask.plugin)
                .ok_or(Stopped::Ended(door::Ended::Full))?,
        );
        let grants = Grants::new(
            ask.grants
                .iter()
                .map(door_grant)
                .collect::<Result<Vec<_>, _>>()
                .map_err(Stopped::Refused)?,
        );
        let ctx = Ctx::read(&ask.ctx).map_err(|why| {
            failed(wasmtime::Error::msg(format!(
                "the ctx is no ctx of this api: {why}"
            )))
        })?;
        // What the ask grants is not all a run may have: one that holds a
        // login has no `keep` and no `model`.
        let grants = grants.for_ctx(&ctx);
        if grants.keeps() && ask.repo.is_none() {
            return Err(failed(wasmtime::Error::msg(
                "the ask grants keep and does not name the plugin's repository, so its files have no folder",
            )));
        }
        let compiled;
        let mut stored = None;
        let mut wasi = None;
        let (component, script) = match &ask.code {
            Code::Component(bytes) => {
                // Part 1.1's audit stands before the compile, as it
                // stands before every other compile of plugin bytes:
                // what the door runs is a component the one audit
                // keeps, never bytes it merely tries.
                let whys = module::audit(bytes, true);
                if !whys.is_empty() {
                    return Err(failed(wasmtime::Error::msg(format!(
                        "the plugin's gate module is refused by the audit: {}",
                        whys.join("; ")
                    ))));
                }
                // The word of a compile that outlived its ask goes
                // first, before anything else of this ask: an entry
                // stored after its ask was answered stands on the
                // list of entries stored and not yet reported, and the
                // next ask of those bytes reports it with the door's
                // word — the record the abandoned compile could not
                // deliver itself. The asker binds it to this ask's
                // bytes as it binds every report (G2), and the next
                // ask of them carries it. The entry goes with the word
                // into the cache call below (J2): this ask carries no
                // record of it — core has not heard of it yet — and an
                // entry this operator itself stored and has only just
                // reported is neither deleted nor compiled again.
                let late = word_stream
                    .as_ref()
                    .and_then(|s| s.try_clone().ok())
                    .and_then(|mut words| {
                        let late = self.compiles.take_late(bytes)?;
                        let _ = write_answer(
                            &mut words,
                            ask.key,
                            ask.id,
                            &Answer::Started {
                                entry: Some(late.clone()),
                            },
                        );
                        Some(late)
                    });
                // The compile cache of the operator's own directory
                // answers the second ask of these bytes, and only with
                // the record core carries (H5): the file there is
                // deserialized only when its bytes match it, and an ask
                // whose compile stores a new entry carries its record
                // back to core in the answer.
                //
                // The caps on compiles in flight (H2, and the polls'
                // side of G3): at most one compile of one component's
                // bytes, one of one plugin's, and two in all. A
                // component the compile refused answers its next ask
                // from the cache's failure memory at once, with no
                // place and nothing compiled, so plugins of failing
                // components cannot hold the cache busy for the rest.
                // A compile whose place is taken
                // says so at once, from its thread, as the ask's thread
                // is barely started: the ask is answered busy, the gate
                // holds as it holds on a taken place, fails closed, and
                // asks again next poll — no poll waits a full compile
                // bound on bytes some earlier ask is already
                // compiling, and the abandoned compiles of abandoned
                // asks cannot stack past the caps. A busy ask keeps no
                // place and the deserializing road needs none.
                //
                // The compile goes on a thread of its own, waited on to
                // the door's own bound. Within the bound all is as it
                // was: the plugin's place at the door stands held and
                // the answer follows the compile. Past it the compile
                // keeps only its thread: the plugin's place is freed at
                // the bound and the ask ends timed out on the compile,
                // while the compile itself runs out on its thread
                // (wasmtime cannot be interrupted), still storing its
                // entry, and still saying the door's word — before the
                // answer — if the asker can hear it. What it stored
                // past the answer goes on the list for the next ask of
                // these bytes, and its place in the caps frees when it
                // ends. The connection thread waits the compile out all
                // the same, but holds nothing of the door's while it
                // does.
                let bound = self.compile_wait();
                let (tx, rx) = mpsc::channel();
                let overrun = Arc::new(AtomicBool::new(false));
                let (entry_component, report) = thread::scope(|scope| {
                    let said = overrun.clone();
                    let compiles = &self.compiles;
                    let engine = self.engine();
                    let records = ask.cache.as_slice();
                    let late_entry = late.as_ref();
                    let plugin = ask.plugin.as_str();
                    scope.spawn(move || {
                        let made = compiles.component(engine, plugin, bytes, records, late_entry);
                        if said.load(Ordering::SeqCst) {
                            if let Ok((_, Some(entry))) = &made {
                                // Stored past its ask's answer: keep
                                // the entry for the next ask of these
                                // bytes to report, and say the word
                                // still, for the asker that is
                                // reading past its bound.
                                compiles.note_late(bytes, entry);
                                if let Some(mut stream) = word_stream {
                                    let _ = write_answer(
                                        &mut stream,
                                        ask.key,
                                        ask.id,
                                        &Answer::Started {
                                            entry: Some(entry.clone()),
                                        },
                                    );
                                }
                            }
                        }
                        let _ = tx.send(made);
                    });
                    match rx.recv_timeout(bound) {
                        Ok(Ok(made)) => Ok(made),
                        // The place was taken: the fast busy answer,
                        // the gate holds and asks again next poll.
                        Ok(Err(Compile::Busy)) => Err(Stopped::Ended(door::Ended::Full)),
                        Ok(Err(Compile::Failed(why))) => Err(failed(wasmtime::Error::msg(why))),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            // Past the door's patience: the plugin's
                            // place goes, the compile keeps its thread.
                            overrun.store(true, Ordering::SeqCst);
                            held.take();
                            Err(Stopped::Ended(door::Ended::Failed(
                                COMPILE_TIMEOUT.to_string(),
                            )))
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => Err(failed(
                            wasmtime::Error::msg("the door's compile ended without a component"),
                        )),
                    }
                })?;
                compiled = entry_component;
                stored = report;
                // The component is ready: the run's own time begins
                // here, and the door says so with the entry it stored,
                // if it stored one. The asker holds the record from
                // this word on, whatever the run then does.
                ready(stored.clone());
                (&compiled, None)
            }
            Code::Script { entry, files } => {
                let within = Duration::from_millis(ask.timeout_ms).min(apart::WITHIN);
                let source = joined(entry, files, within)
                    .map_err(|why| failed(wasmtime::Error::msg(why)))?;
                (self.script()?.component(), Some((entry.as_str(), source)))
            }
        };
        let budget = Budget::new(&grants);
        let mut imports = Imports::new(&self.operator);
        add_fs(&mut imports).map_err(failed)?;
        add_log(&mut imports).map_err(failed)?;
        add_git(&mut imports).map_err(failed)?;
        add_model(&mut imports).map_err(failed)?;
        if script.is_some() {
            add_engine(&mut imports).map_err(failed)?;
        } else {
            // The component asks get the hand-linked WASI of part 1's
            // start caches: clocks, random and the streams, nothing
            // else. The script's component is the engine's own and
            // brings its imports with it, under add_engine above.
            let sink = module::Sink::new();
            crate::wasi::add_wasi(&mut imports, sink.clone()).map_err(failed)?;
            wasi = Some(sink);
        }
        // The module engine answers only the modules of this ask: the
        // gate read them at the pin and the asker carried them, script
        // hook or component alike. Any other name is refused.
        let entries = Entries::of(&ask.modules);
        module::add_wasm(&mut imports, entries.clone()).map_err(failed)?;
        module::add_run(&mut imports, entries).map_err(failed)?;
        let limits = Limits::for_timeout(Duration::from_millis(ask.timeout_ms));
        // Here and not at the ask: a compile may take minutes.
        (self.before_run)();
        self.note_started();
        let op = self.op.clone();
        let plugin = ask.plugin.clone();
        let feed = ask.feed.clone();
        let product = ask.product.clone();
        let live = ask.live.clone();
        let given = ask.given.clone();
        let repo = ask.repo.clone();
        let made = &self.made;
        self.operator
            .run_made(
                component,
                &imports,
                limits,
                || -> Result<Host<Bundle>, crate::run::Ended> {
                    let mut dirs = made_dirs(made, &op, &plugin)?;
                    if let Some(source) = feed.as_deref() {
                        dirs.place_feeds(source, &grants)
                            .map_err(|e| crate::run::Ended::Failed(e.into()))?;
                    }
                    let mut roots = dirs.roots();
                    roots.product = product;
                    roots.live = live;
                    roots.given = given;
                    roots.state = repo
                        .map(|repo| RunDirs::plugin_state(&op, &plugin, &repo))
                        .transpose()
                        .map_err(|e| crate::run::Ended::Failed(e.into()))?;
                    let bundle = Bundle {
                        files: Files::new(roots, budget.clone()),
                        chan: CoreChannel::new(channel),
                        lines: Lines::new(),
                        _dirs: Arc::new(dirs),
                        _kept: self.kept_by(&plugin),
                    };
                    Ok(Host::with_budget(grants.clone(), bundle, budget.clone()))
                },
                |exports| {
                    if let Some((entry, source)) = &script {
                        engine::load(exports, entry, source)?.map_err(wasmtime::Error::msg)?;
                    }
                    let answer = body(exports);
                    // Whatever the driver's call ended with, the lines
                    // the run wrote to its streams go to the log now,
                    // as a module row drains its own sink.
                    if let Some(sink) = &wasi {
                        module::flush(sink, exports.data_mut());
                    }
                    answer
                },
            )
            .map(|answer| (answer, stored))
            .map_err(stopped_of_ended)
    }

    /// One ask as the asker's `drive` asks it: the run of the ask's
    /// component, its driver called with its ctx, and the answer's
    /// bytes. An answer past `ANSWER_MAX_BYTES` is a run that failed.
    fn run(
        &self,
        ask: &Ask,
        channel: UnixStream,
        ready: impl FnOnce(Option<door::CacheEntry>),
        word_stream: Option<UnixStream>,
    ) -> Result<(Vec<u8>, Option<door::CacheEntry>), Stopped> {
        let (answer, stored) = self.run_with(ask, channel, ready, word_stream, |exports| {
            let ctx = Ctx::read(&ask.ctx).expect("run_with read the same ctx first");
            exports.drive(&ctx)
        })?;
        match answer {
            Ok(text) if text.len() <= door::ANSWER_MAX_BYTES => Ok((text.into_bytes(), stored)),
            Ok(_) => Err(failed(wasmtime::Error::msg(
                "the run's answer is past its bytes",
            ))),
            Err(e) => Err(failed(wasmtime::Error::msg(format!(
                "the driver answered its own error: {e:?}"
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
        let ask = match read_asked(stream, self.component_max) {
            Ok(Asked::Run(ask)) => *ask,
            Ok(Asked::Forget(f)) => {
                let _ = write_answer(stream, f.key, f.id, &self.forget(&f));
                return;
            }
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
        // The door's word that the component is ready rides the ask's
        // own connection when the asker reads reports: the run's time
        // starts there, not at the ask, and the entry the compile
        // stored rides with the word — so a run that then fails, passes
        // its time or crashes has still brought core the record of its
        // compile, and the next ask of these bytes will not compile
        // them again. A compile that outlasts the door's own bound
        // speaks from its own thread, on a handle of its own to this
        // same connection: the word of a late entry still reaches an
        // asker that is waiting, before the answer of the timeout.
        let word_stream = if ask.takes_reports {
            stream.try_clone().ok()
        } else {
            None
        };
        let ready = |entry: Option<door::CacheEntry>| {
            if ask.takes_reports {
                let _ = write_answer(stream, key, id, &Answer::Started { entry });
            }
        };
        // A record report rides only an ask that showed the new shape:
        // an asker from before the tail would refuse the answer it
        // cannot decode, so the door answers it as it answered before
        // the reports existed — and keeps the entry all the same, for
        // an ask of the new shape to carry later.
        let out = match self.run(&ask, channel, ready, word_stream) {
            Ok((bytes, Some(entry))) if ask.takes_reports => Answer::Stored {
                returned: bytes,
                entry,
            },
            Ok((bytes, _)) => Answer::Returned(bytes),
            Err(stopped) => Answer::of(&stopped),
        };
        let _ = write_answer(stream, key, id, &out);
    }

    /// One connection of the accept loop's thread: `handle` runs whole
    /// inside `standing`'s count, and gives it back on every way out,
    /// a panic among them, as the guard drops with the thread.
    fn handle_connection(&self, mut stream: UnixStream, _standing: Standing<'_>) {
        self.handle(&mut stream);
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
                        // The connection stands from the accept, not
                        // from its thread's first line: the count is
                        // taken here, before the spawn, so the keeper
                        // never reads "none served" while a connection
                        // stands. The guard rides into the thread and
                        // gives the count back on every way out.
                        let standing = service.stand_connection();
                        scope.spawn(move || {
                            service.handle_connection(stream, standing);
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

/// One connection's standing at the door: the count of
/// [`Service::stand_connection`], held from the accept loop's spawn to
/// the guard's drop, so it covers the whole handling, a panic among
/// the ways out. With the testing feature off there is no count and
/// the guard is nothing.
struct Standing<'a> {
    #[cfg(any(test, feature = "testing"))]
    service: &'a Service,
    #[cfg(not(any(test, feature = "testing")))]
    door: std::marker::PhantomData<&'a Service>,
}

impl Drop for Standing<'_> {
    fn drop(&mut self) {
        // Release, so the keeper whose Acquire read sees this fall
        // sees the writing the connection did before it.
        #[cfg(any(test, feature = "testing"))]
        self.service.served.fetch_sub(1, Ordering::Release);
    }
}

/// The operator's endings of a run, as the door's wire tells them: a
/// failed run rides the wire as its words, the one place a wasmtime
/// error becomes text on the door's side of it.
fn ended_of(e: crate::run::Ended) -> door::Ended {
    match e {
        crate::run::Ended::Full => door::Ended::Full,
        crate::run::Ended::Trapped(cause) => door::Ended::Trapped(cause),
        crate::run::Ended::Failed(e) => door::Ended::Failed(format!("{e}")),
    }
}

/// The ending a run that never came back with its answer deserves.
fn stopped_of_ended(e: crate::run::Ended) -> Stopped {
    Stopped::Ended(ended_of(e))
}

fn failed(e: wasmtime::Error) -> Stopped {
    stopped_of_ended(crate::run::Ended::Failed(e))
}

/// The operator's typed grant a wire grant carries: the one turning,
/// which judges the names the wire carries as text. A name no grant
/// spells is an ask the door does not carry.
fn door_grant(g: &door::Grant) -> Result<Grant, &'static str> {
    match g {
        door::Grant::Product => Ok(Grant::Product),
        door::Grant::History => Ok(Grant::History),
        door::Grant::Keep => Ok(Grant::Keep),
        door::Grant::Model { tokens } => Ok(Grant::Model { tokens: *tokens }),
        door::Grant::Feed(name) => Ok(Grant::Feed(
            GrantName::parse(name).map_err(|_| DOOR_REFUSALS[0])?,
        )),
        door::Grant::Live(at) => Live::ALL
            .get(usize::from(*at))
            .copied()
            .map(Grant::Live)
            .ok_or(DOOR_REFUSALS[0]),
        door::Grant::Files { issues } => Ok(Grant::Files { issues: *issues }),
        door::Grant::Module(name) => Ok(Grant::Module(
            GrantName::parse(name).map_err(|_| DOOR_REFUSALS[0])?,
        )),
    }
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
/// stands at `<var>/door/op.sock`, so the operator's place is the `op`
/// directory beside `door`. No environment name is needed: the socket
/// says where the instance's var is.
fn operator_dir(listener: &UnixListener) -> Result<std::path::PathBuf, String> {
    let path = bound_path(listener)?;
    let var = path
        .parent()
        .and_then(|door| door.parent())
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
/// standard input's. `before_run` is the look the process takes at itself
/// before each run.
pub fn door_from_env(
    before_run: Box<dyn Fn() + Send + Sync>,
) -> Result<(Service, UnixListener), String> {
    let listener = listener_from_stdin()?;
    let group_gid = instance_group(&listener)?;
    // The operator's own directory comes from the socket: the door builds
    // and cleans each run's directories under it, so it must stand as the
    // instance's bootstrap made it before the door takes its first ask.
    let op = operator_dir(&listener)?;
    check_operator_dir(&op)?;
    let var = |key: &str| std::env::var(key).ok();
    // The component cap, the one the asker's poll reads from the same
    // instance settings: text that names no cap stops the door before it
    // listens, as every unreadable setting does (hard rule 2), because a
    // door that reads asks at another cap than the asker writes them is
    // a door that answers its instance's asks with refusals.
    let component_max = door::component_max_of(&var(COMPONENT_MAX_ENV).unwrap_or_default())
        .ok_or_else(|| format!("{COMPONENT_MAX_ENV} names no component cap: the door would read asks at a bound its asker does not write"))?;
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
    // So does what a stop left of a plugin that was forgotten.
    let forgotten =
        crate::rundirs::sweep_stale_sets(&op.join(FORGOTTEN), &mut |why| reports.push(why));
    for why in reports {
        eprintln!("tehas-operator: {why}");
    }
    if swept > 0 {
        eprintln!(
            "tehas-operator: the sweep took {swept} stale run sets from the operator's runs directory"
        );
    }
    if forgotten > 0 {
        eprintln!("tehas-operator: the sweep deleted what {forgotten} forgotten plugins had kept");
    }
    let operator = Operator::new(RUNS).map_err(|e| format!("the operator: {e}"))?;
    let mut service = Service::new_at(
        operator,
        Peer::new(login_uid, login_name, group, group_gid),
        group_text,
        op,
        component_max,
    );
    service.before_run = before_run;
    Ok((service, listener))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::os::fd::{AsFd, BorrowedFd};
    use std::os::unix::fs::PermissionsExt;
    use std::time::Instant;

    /// The laws' clock of memory: the largest single allocation made
    /// while a law holds the gate on, counted on that thread alone. The
    /// cells are const-initialised, so the counting asks no allocation
    /// of its own and never recurses into itself.
    mod counted {
        use std::alloc::{GlobalAlloc, Layout, System};
        use std::cell::Cell;

        thread_local! {
            static ON: Cell<bool> = const { Cell::new(false) };
            static MAX_SINGLE: Cell<usize> = const { Cell::new(0) };
        }

        pub struct Counted;

        unsafe impl GlobalAlloc for Counted {
            unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
                ON.with(|on| {
                    if on.get() {
                        MAX_SINGLE.with(|m| m.set(m.get().max(layout.size())));
                    }
                });
                // SAFETY: the layout is the caller's, passed on unchanged.
                unsafe { System.alloc(layout) }
            }

            unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
                // SAFETY: `ptr` was given by `alloc` above with this layout.
                unsafe { System.dealloc(ptr, layout) }
            }
        }

        /// Runs `f` with the gate on, and answers the largest single
        /// allocation it made.
        pub fn measured(f: impl FnOnce()) -> usize {
            MAX_SINGLE.with(|m| m.set(0));
            ON.with(|on| on.set(true));
            f();
            ON.with(|on| on.set(false));
            MAX_SINGLE.with(|m| m.get())
        }
    }

    #[global_allocator]
    static COUNTED: counted::Counted = counted::Counted;

    /// A head that claims the whole body bound of the cap, and four
    /// body bytes behind it, is refused as ended — and the claim is
    /// never an allocation: the reader lays out only the bytes that
    /// come, chunk by chunk, so an unanswered claim costs nothing of
    /// the door's memory.
    #[test]
    fn a_head_claiming_the_whole_body_never_allocates_the_claim() {
        let (ours, mut theirs) = UnixStream::pair().expect("the ask's connection");
        let mut ours = ours;
        ours.set_read_timeout(Some(Duration::from_millis(500)))
            .expect("a bounded reader");
        // The door's wire head: version 2 (`VERSION` in `door.rs`), the
        // ask kind, key and id of none, and the claimed length.
        let mut head = [0u8; 18];
        head[0] = 2;
        head[1] = KIND_ASK;
        let claim = door::body_max(COMPONENT_MAX) as u32;
        head[14..18].copy_from_slice(&claim.to_le_bytes());
        theirs.write_all(&head).expect("the head goes");
        theirs.write_all(b"body").expect("four bytes follow");
        drop(theirs);
        let largest = counted::measured(|| {
            assert!(
                matches!(read_ask(&mut ours), Err(Bad::Closed)),
                "the claim was not refused as ended"
            );
        });
        assert!(
            largest < 1 << 20,
            "the reader laid out the claim: {largest} bytes in one allocation"
        );
    }

    /// The answer's reader holds its own bound, not the ask's: a head
    /// of an answer claiming sixty-four mebibytes behind it is refused
    /// as shape at the head — no answer is that wide, whatever the
    /// head claims — and the claim is never an allocation either: the
    /// reader reserves for answers, not for claims.
    #[test]
    fn a_head_claiming_past_the_answer_cap_is_refused_before_it_allocates() {
        let (ours, mut theirs) = UnixStream::pair().expect("the answer's connection");
        let mut ours = ours;
        ours.set_read_timeout(Some(Duration::from_millis(500)))
            .expect("a bounded reader");
        // The door's wire head: version 2, the answer kind, key 7, id
        // 3, and a claim past any answer there is.
        let mut head = [0u8; 18];
        head[0] = 2;
        head[1] = tehas_core::plugin::door::KIND_ANSWER;
        head[2..10].copy_from_slice(&7u64.to_le_bytes());
        head[10..14].copy_from_slice(&3u32.to_le_bytes());
        let claim = 64u32 << 20;
        head[14..18].copy_from_slice(&claim.to_le_bytes());
        theirs.write_all(&head).expect("the head goes");
        drop(theirs);
        let largest = counted::measured(|| {
            assert!(
                matches!(read_answer_at(&mut ours), Err(Bad::Shape)),
                "the over-long claim was not refused as shape"
            );
        });
        assert!(
            largest < 1 << 20,
            "the reader laid out the claim: {largest} bytes in one allocation"
        );
    }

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

    /// The ask to forget `law` of one repository, as the door reads it.
    fn law_forget() -> door::Forget {
        door::Forget {
            key: 7,
            id: 1,
            plugin: "law".to_string(),
            repo: "https://code.example.org/acme/law".to_string(),
        }
    }

    /// A run has its plugin's place before it opens the kept files, so the
    /// place alone holds a forget back.
    #[test]
    fn a_run_that_has_opened_nothing_yet_holds_the_forget_back() {
        let (service, _keep) = law_service();
        let f = law_forget();
        let kept = RunDirs::plugin_state(&service.op, &f.plugin, &f.repo).expect("it opens");
        let place = service.take_plugin("law").expect("the place is free");
        assert!(matches!(service.forget(&f), Answer::Full));
        assert!(kept.exists());
        let _other = service.take_plugin("other").expect("another plugin's");
        drop(place);
        assert!(matches!(service.forget(&f), Answer::Returned(b) if b.is_empty()));
        assert!(!kept.exists());
        assert!(service.take_plugin("law").is_some(), "the place is back");
    }

    /// While a forget is at work no run of the plugin gets its place: it would
    /// find a part of its files, or lose what it writes.
    #[test]
    fn a_forget_at_work_has_the_plugins_place() {
        let (service, _keep) = law_service();
        let f = law_forget();
        let kept = RunDirs::plugin_state(&service.op, &f.plugin, &f.repo).expect("it opens");
        // Enough of them that the deleting is seen at work.
        for n in 0..4000 {
            fs::write(kept.join(n.to_string()), b"").expect("a file");
        }
        let aside = service
            .op
            .join(FORGOTTEN)
            .join(kept.file_name().expect("its name"));
        let refused = std::thread::scope(|s| {
            let work = s.spawn(|| service.forget(&f));
            let mut refused = 0;
            while !work.is_finished() {
                if !aside.exists() {
                    continue;
                }
                match service.take_plugin("law") {
                    None => refused += 1,
                    // The forget may have ended since the look above.
                    Some(_place) => assert!(!aside.exists(), "a run would start under it"),
                }
            }
            let done = work.join().expect("the forget ends");
            assert!(matches!(done, Answer::Returned(b) if b.is_empty()));
            refused
        });
        assert!(refused > 0, "the forget was never seen at work");
        assert!(!kept.exists() && !aside.exists());
        assert!(service.take_plugin("law").is_some(), "the place is back");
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
        // One loop that ends within the pause shows it asked for none: a
        // busy machine can hold up any one, and a pause would be in each.
        let ended_at_once = (0..50).any(|_| {
            let mut calls = 0usize;
            let mut accept = || -> io::Result<UnixStream> {
                calls += 1;
                Err(io::Error::from_raw_os_error(
                    rustix::io::Errno::ACCESS.raw_os_error(),
                ))
            };
            let start = Instant::now();
            let err = service
                .serve_accepts(&mut accept)
                .expect_err("an accept error off the list ends the loop");
            let took = start.elapsed();
            assert_eq!(
                err.raw_os_error(),
                Some(rustix::io::Errno::ACCESS.raw_os_error()),
                "the loop ended on something else: {err}"
            );
            assert_eq!(
                calls, 1,
                "the loop asked again after an accept error off the list"
            );
            took < ACCEPT_BACKOFF
        });
        assert!(
            ended_at_once,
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

    /// The socket at `<var>/door/op.sock` names the operator's place
    /// `<var>/op`, read from the listener's own bound path.
    #[test]
    fn the_socket_names_the_operators_directory_beside_its_own() {
        let keep = tempfile::tempdir().expect("a place for the socket");
        let door = keep.path().join("door");
        fs::create_dir_all(&door).expect("the door's directory");
        let listener = UnixListener::bind(door.join("op.sock")).expect("the door's socket");
        let op = operator_dir(&listener).expect("the socket names the operator's place");
        assert_eq!(
            op,
            keep.path().join("op"),
            "the socket at <var>/door/op.sock must name <var>/op"
        );
    }
}
