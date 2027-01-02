//! `tehas-read front`: the part of the read interface on the host
//! (docs/specs/2026-12-24-read-interface.md, "The part on the host").
//!
//!   tehas-read front --listen <address:port> --folder <dir> --parent <pid>
//!
//! It listens on the port and on one unix socket in `<dir>`, which the read
//! server's container has read only, and copies bytes between the two. The
//! server connects from inside, one connection for each client that it is
//! ready to serve. What both ends agree on is `tehas_core::read_front`.
//!
//! The container is taken for lost here: whoever is in it has the other end of
//! the socket. So no descriptor goes over the socket, none that comes is
//! taken, the process is closed to tracing before it opens a socket, and what
//! the container can make this part hold has a bound.
//!
//! One thread and one `poll` loop. `--parent` is who started it: it ends with
//! that process, so that no port stays open that nobody watches.
//!
//! It logs that the port is open, one line of counts a minute, and why it
//! ends. Never an address.
//!
//! Exit: 1 the server is gone, or a call failed; 78 an argument, the folder or
//! the port cannot be used, which a new start does not mend.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{self, ErrorKind, Read, Write};
use std::net::{IpAddr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::net::{sockopt, AddressFamily, SocketFlags, SocketType};
use rustix::process::{self, DumpableBehavior, Pid, Signal};

use tehas_core::read_front::{
    Caller, CLOSE_WITHIN, FOLDER_MODE, FRONT_PLACES, LINE, SOCKET, WAITING_MOST,
};

/// The bytes held for a connection, each way.
const BUFFER: usize = 64 * 1024;
/// The most new connections taken in one round, of the server and of clients.
const SERVER_ROUND: usize = 32;
const CLIENT_ROUND: usize = 16;
/// How long the port stays open with no connection of the server left. Not at
/// once: clients that come and go together can use up the waiting ones for a
/// moment, and must not end the server with that.
const NOBODY_FOR: Duration = Duration::from_secs(1);
/// How long no connection is taken after the system refused one, for want of
/// descriptors or memory.
const REST: Duration = Duration::from_millis(100);
/// How long the kernel may offer the last bytes to a client that takes none,
/// once both directions have ended and its place is given back. At most the
/// age of the connection longer.
const LAST_BYTES: Duration = Duration::from_secs(10);
const MINUTE: Duration = Duration::from_secs(60);
const BACKLOG: i32 = 128;

const USAGE: &str = "usage: tehas-read front --listen <address:port> --folder <dir> --parent <pid>";

/// Why the front ended, with the exit status.
#[derive(Debug)]
pub struct Ended {
    pub status: u8,
    pub why: String,
}

/// A new start does not mend it.
fn unusable(why: impl fmt::Display) -> Ended {
    Ended {
        status: 78,
        why: why.to_string(),
    }
}

fn failed(why: impl fmt::Display) -> Ended {
    Ended {
        status: 1,
        why: why.to_string(),
    }
}

/// `eprintln` panics on a standard error that is closed.
fn say(line: &str) {
    let _ = writeln!(io::stderr(), "tehas-read front: {line}");
}

pub fn main(args: &[String]) -> u8 {
    let ended = start(args);
    say(&ended.why);
    ended.status
}

struct Words {
    listen: SocketAddr,
    folder: PathBuf,
    parent: Pid,
}

fn words(args: &[String]) -> Option<Words> {
    let (mut listen, mut folder, mut parent) = (None, None, None);
    for pair in args.chunks(2) {
        let [name, value] = pair else { return None };
        match name.as_str() {
            "--listen" => listen = Some(value.parse().ok()?),
            "--folder" => folder = Some(PathBuf::from(value)),
            "--parent" => parent = Some(Pid::from_raw(value.parse().ok()?)?),
            _ => return None,
        }
    }
    Some(Words {
        listen: listen?,
        folder: folder?,
        parent: parent?,
    })
}

fn start(args: &[String]) -> Ended {
    let Some(words) = words(args) else {
        return unusable(USAGE);
    };
    match open(&words) {
        Ok(front) => front.run(),
        Err(ended) => ended,
    }
}

fn open(words: &Words) -> Result<Front, Ended> {
    // Before any socket is open: whoever is connected to one can ask the
    // kernel for a handle on this process, and with it for its descriptors.
    process::set_dumpable_behavior(DumpableBehavior::NotDumpable)
        .map_err(|e| failed(format!("could not close itself to tracing: {e}")))?;
    process::set_parent_process_death_signal(Some(Signal::KILL))
        .map_err(|e| failed(format!("could not ask to end with its parent: {e}")))?;
    // It may have ended before the kernel was asked.
    if process::getppid() != Some(words.parent) {
        return Err(failed("the process that started it is gone"));
    }
    let port = bind_port(words.listen)?;
    let door = bind_socket(&words.folder)?;
    Ok(Front::new(door, port, process::geteuid().as_raw()))
}

/// The port, taken but not open: nobody can connect before `listen`.
pub fn bind_port(at: SocketAddr) -> Result<OwnedFd, Ended> {
    let family = match at {
        SocketAddr::V4(_) => AddressFamily::INET,
        SocketAddr::V6(_) => AddressFamily::INET6,
    };
    let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let port = rustix::net::socket_with(family, SocketType::STREAM, flags, None).map_err(failed)?;
    sockopt::set_socket_reuseaddr(&port, true).map_err(failed)?;
    // An accepted connection has these too. The kernel would else size them
    // itself, up to some MiB for one slow client.
    sockopt::set_socket_send_buffer_size(&port, BUFFER).map_err(failed)?;
    sockopt::set_socket_recv_buffer_size(&port, BUFFER).map_err(failed)?;
    rustix::net::bind(&port, &at).map_err(|e| no_port(at, e.into()))?;
    Ok(port)
}

fn no_port(at: SocketAddr, e: io::Error) -> Ended {
    let why = format!("could not take port {}: {e}", at.port());
    match e.kind() {
        ErrorKind::AddrInUse | ErrorKind::PermissionDenied => unusable(why),
        // An address of a network that is not up yet comes later.
        _ => failed(why),
    }
}

/// The socket in its folder, which is this account's alone and empty.
pub fn bind_socket(folder: &Path) -> Result<UnixListener, Ended> {
    let named = |why: &str| unusable(format!("{}: {why}", folder.display()));
    let found = fs::symlink_metadata(folder).map_err(|e| named(&e.to_string()))?;
    if !found.is_dir() {
        return Err(named("it is not a folder"));
    }
    if found.uid() != process::geteuid().as_raw() {
        return Err(named("it belongs to another account"));
    }
    if found.permissions().mode() & 0o7777 != FOLDER_MODE {
        return Err(named("its mode must be 0700"));
    }
    if let Some(entry) = fs::read_dir(folder)
        .map_err(|e| named(&e.to_string()))?
        .next()
    {
        let name = entry.map_err(|e| named(&e.to_string()))?.file_name();
        return Err(named(&format!(
            "it must be empty and holds {}",
            name.display()
        )));
    }
    let door =
        UnixListener::bind(folder.join(SOCKET)).map_err(|e| named(&format!("no socket: {e}")))?;
    door.set_nonblocking(true).map_err(failed)?;
    Ok(door)
}

/// Bytes on their way in one direction.
struct Bytes {
    held: Vec<u8>,
    from: usize,
    to: usize,
}

impl Bytes {
    fn new() -> Bytes {
        Bytes {
            // The kernel gives a page only when it is written.
            held: vec![0; BUFFER],
            from: 0,
            to: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.from == self.to
    }

    fn has_room(&self) -> bool {
        self.to - self.from < BUFFER
    }

    fn drop_all(&mut self) {
        (self.from, self.to) = (0, 0);
    }

    /// Whether the source has ended. `read` and never `recvmsg`: a descriptor
    /// that comes with the bytes is closed by the kernel.
    fn fill(&mut self, source: &mut impl Read) -> bool {
        self.held.copy_within(self.from..self.to, 0);
        (self.from, self.to) = (0, self.to - self.from);
        match source.read(&mut self.held[self.to..]) {
            Ok(0) => true,
            Ok(n) => {
                self.to += n;
                false
            }
            Err(e) => !is_later(&e),
        }
    }

    /// Whether the target takes nothing any more.
    fn drain(&mut self, target: &mut impl Write) -> bool {
        if self.is_empty() {
            return false;
        }
        match target.write(&self.held[self.from..self.to]) {
            Ok(n) => {
                self.from += n;
                false
            }
            Err(e) => !is_later(&e),
        }
    }
}

fn is_later(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted)
}

/// How a connection is over.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Over {
    /// Both sides have ended their direction, and all has gone out.
    Whole,
    /// The client is gone.
    Broken,
    /// The server closed it, and the client had its time to take the rest.
    Late,
}

/// A client and the server's connection that serves it.
struct Pair {
    server: UnixStream,
    client: TcpStream,
    network: IpAddr,
    since: Instant,
    question: Bytes,
    answer: Bytes,
    /// The client ended its direction. The server is not told, or its own
    /// close could not be told from this: its time limit alone decides.
    client_ended: bool,
    /// The server ended its direction.
    answer_ended: bool,
    /// The client was told that the answer has ended.
    told: bool,
    /// Both directions of the client have ended, and what it sent is thrown away.
    unasked: bool,
    /// Since when the server's end is closed whole.
    closed: Option<Instant>,
}

impl Pair {
    /// What to wait for on the server's side. None once it is closed and there
    /// is no room: `poll` would tell the close again and again.
    fn of_server(&self) -> Option<PollFlags> {
        let mut wanted = PollFlags::empty();
        if !self.answer_ended && self.answer.has_room() {
            wanted |= PollFlags::IN;
        }
        if self.closed.is_none() && !self.question.is_empty() {
            wanted |= PollFlags::OUT;
        }
        // With nothing wanted it still tells the close, also while the client
        // takes nothing.
        (self.closed.is_none() || !wanted.is_empty()).then_some(wanted)
    }

    fn of_client(&self) -> PollFlags {
        let mut wanted = PollFlags::empty();
        let is_asked = self.closed.is_none() && !self.unasked;
        if !self.client_ended && (self.question.is_empty() || !is_asked) {
            wanted |= PollFlags::IN;
        }
        if !self.answer.is_empty() {
            wanted |= PollFlags::OUT;
        }
        wanted
    }

    /// Copy what can be copied, and whether the connection is over.
    fn step(&mut self, server: PollFlags, client: PollFlags, now: Instant) -> Option<Over> {
        let gone = PollFlags::HUP | PollFlags::ERR;
        if client.intersects(PollFlags::ERR | PollFlags::NVAL) {
            return Some(Over::Broken);
        }
        if client.contains(PollFlags::IN) && !self.client_ended {
            self.client_ended = self.question.fill(&mut self.client);
        }
        if server.contains(PollFlags::IN) && !self.answer_ended && self.answer.has_room() {
            self.answer_ended = self.answer.fill(&mut self.server);
        }
        if server.intersects(gone) {
            self.closed.get_or_insert(now);
        }
        // Read and thrown away once nobody asks for it: a close with bytes
        // unread makes the kernel drop what the client has not taken yet.
        // One that has ended both ways is told of at every look, and what it
        // still asks is of no use to a server that has answered.
        self.unasked |= self.told && client.contains(PollFlags::HUP);
        if self.closed.is_some() || self.unasked || self.question.drain(&mut self.server) {
            self.question.drop_all();
        }
        if self.answer.drain(&mut self.client) {
            return Some(Over::Broken);
        }
        if self.answer_ended && self.answer.is_empty() && !self.told {
            if self.client.shutdown(Shutdown::Write).is_err() {
                return Some(Over::Broken);
            }
            self.told = true;
        }
        if self.told && self.client_ended {
            return Some(Over::Whole);
        }
        self.closed
            .is_some_and(|at| now.duration_since(at) >= CLOSE_WITHIN)
            .then_some(Over::Late)
    }

    /// Close it, and leave the kernel nothing that has no bound in time.
    fn end(self, over: Over) {
        let _ = match over {
            Over::Whole => {
                // The kernel may count from when the client first had no room,
                // also for one that has read all the time since.
                let within = self.since.elapsed() + LAST_BYTES;
                let within = u32::try_from(within.as_millis()).unwrap_or(u32::MAX);
                sockopt::set_tcp_user_timeout(&self.client, within)
            }
            Over::Broken | Over::Late => {
                sockopt::set_socket_linger(&self.client, Some(Duration::ZERO))
            }
        };
    }
}

/// The counts of a minute.
#[derive(Default)]
struct Counts {
    taken: u64,
    ended: u64,
    late: u64,
    nobody_waited: u64,
    closing_out: u64,
    address_out: u64,
    foreign: u64,
    too_many: u64,
    refused: u64,
    most: usize,
}

pub struct Front {
    door: UnixListener,
    /// Taken and not open yet, until the server is there.
    port: Option<OwnedFd>,
    listener: Option<TcpListener>,
    /// The only account whose connections are taken at the door.
    account: u32,
    waiting: Vec<UnixStream>,
    pairs: Vec<Pair>,
    counts: Counts,
    counted: Instant,
    rest_until: Option<Instant>,
    nobody_since: Option<Instant>,
}

impl Front {
    pub fn new(door: UnixListener, port: OwnedFd, account: u32) -> Front {
        Front {
            door,
            port: Some(port),
            listener: None,
            account,
            waiting: Vec::new(),
            pairs: Vec::new(),
            counts: Counts::default(),
            counted: Instant::now(),
            rest_until: None,
            nobody_since: None,
        }
    }

    pub fn run(mut self) -> Ended {
        loop {
            if let Err(ended) = self.round() {
                return ended;
            }
        }
    }

    fn round(&mut self) -> Result<(), Ended> {
        self.wait_and_copy()?;
        // The server's side before the clients', so that a new client finds
        // the connection that the server has made for it.
        self.take_servers();
        self.open_port()?;
        self.take_clients();
        self.counts.most = self.counts.most.max(self.pairs.len());
        self.is_served()?;
        if self.counted.elapsed() >= MINUTE {
            self.count();
        }
        Ok(())
    }

    fn rests(&self) -> bool {
        self.rest_until.is_some_and(|until| Instant::now() < until)
    }

    /// How long a round may wait when nothing comes.
    fn at_most(&self) -> Timespec {
        let now = Instant::now();
        let ends = self
            .pairs
            .iter()
            .filter_map(|pair| pair.closed)
            .map(|at| at + CLOSE_WITHIN);
        let next = ends
            .chain(self.rest_until.filter(|until| *until > now))
            .chain(self.nobody_since.map(|at| at + NOBODY_FOR))
            .chain([self.counted + MINUTE])
            .min()
            .map_or(Duration::ZERO, |at| at.saturating_duration_since(now));
        // Up to the next millisecond, or the last one is spent in a circle.
        let next = next + Duration::from_millis(1);
        Timespec {
            tv_sec: next.as_secs() as i64,
            tv_nsec: next.subsec_nanos().into(),
        }
    }

    fn wait_and_copy(&mut self) -> Result<(), Ended> {
        let limit = self.at_most();
        let mut asked = Vec::with_capacity(2 + self.waiting.len() + 2 * self.pairs.len());
        for stream in &self.waiting {
            asked.push(PollFd::new(stream, PollFlags::IN | PollFlags::RDHUP));
        }
        for pair in &self.pairs {
            asked.push(PollFd::new(&pair.client, pair.of_client()));
            if let Some(wanted) = pair.of_server() {
                asked.push(PollFd::new(&pair.server, wanted));
            }
        }
        if !self.rests() {
            asked.push(PollFd::new(&self.door, PollFlags::IN));
            if let Some(listener) = &self.listener {
                asked.push(PollFd::new(listener, PollFlags::IN));
            }
        }
        match poll(&mut asked, Some(&limit)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(e) => return Err(failed(format!("could not wait: {e}"))),
        }
        let mut told = asked
            .iter()
            .map(PollFd::revents)
            .collect::<Vec<_>>()
            .into_iter();
        drop(asked);
        let mut next = || told.next().unwrap_or(PollFlags::empty());
        // One that waits says nothing before it has a client. It is gone, or
        // it is no server of ours.
        self.waiting.retain(|_| next().is_empty());
        let now = Instant::now();
        let mut kept = Vec::with_capacity(self.pairs.len());
        for mut pair in self.pairs.drain(..) {
            let client = next();
            let server = pair.of_server().map_or(PollFlags::empty(), |_| next());
            match pair.step(server, client, now) {
                None => kept.push(pair),
                Some(over) => {
                    self.counts.ended += 1;
                    self.counts.late += u64::from(over == Over::Late);
                    pair.end(over);
                }
            }
        }
        self.pairs = kept;
        Ok(())
    }

    /// An accept that did not give a connection: None to go on with the next.
    fn not_taken(&mut self, e: &io::Error) -> Option<()> {
        match e.kind() {
            ErrorKind::WouldBlock => Some(()),
            ErrorKind::Interrupted | ErrorKind::ConnectionAborted => None,
            // The connection stays in the queue, so `poll` would tell it again
            // at once.
            _ => {
                self.counts.refused += 1;
                self.rest_until = Some(Instant::now() + REST);
                Some(())
            }
        }
    }

    fn take_servers(&mut self) {
        if self.rests() {
            return;
        }
        for _ in 0..SERVER_ROUND {
            let stream = match self.door.accept() {
                Ok((stream, _)) => stream,
                Err(e) => match self.not_taken(&e) {
                    Some(()) => return,
                    None => continue,
                },
            };
            let account = sockopt::socket_peercred(&stream).map(|peer| peer.uid.as_raw());
            if account != Ok(self.account) {
                self.counts.foreign += 1;
            } else if self.waiting.len() >= WAITING_MOST {
                self.counts.too_many += 1;
            } else if stream.set_nonblocking(true).is_ok() {
                self.waiting.push(stream);
            }
        }
    }

    /// Only once the server is there, so nobody is let in to wait for it.
    fn open_port(&mut self) -> Result<(), Ended> {
        if self.waiting.is_empty() {
            return Ok(());
        }
        let Some(port) = self.port.take() else {
            return Ok(());
        };
        rustix::net::listen(&port, BACKLOG).map_err(|e| {
            let e = io::Error::from(e);
            let status = if e.kind() == ErrorKind::AddrInUse {
                78
            } else {
                1
            };
            Ended {
                status,
                why: format!("could not open the port: {e}"),
            }
        })?;
        let listener = TcpListener::from(port);
        let port = listener.local_addr().map_err(failed)?.port();
        self.listener = Some(listener);
        say(&format!("port {port} is open"));
        Ok(())
    }

    fn take_clients(&mut self) {
        for _ in 0..CLIENT_ROUND {
            if self.rests() {
                return;
            }
            let Some(listener) = &self.listener else {
                return;
            };
            match listener.accept() {
                Ok((client, from)) => self.take_client(client, Caller::new(from.ip())),
                Err(e) => {
                    if self.not_taken(&e).is_some() {
                        return;
                    }
                }
            }
        }
    }

    fn take_client(&mut self, client: TcpStream, caller: Caller) {
        // Without the second a small answer waits for the client's word that
        // it has the part before.
        if client.set_nonblocking(true).is_err() || client.set_nodelay(true).is_err() {
            return;
        }
        let Some(server) = self.server_for(caller) else {
            self.counts.nobody_waited += 1;
            return;
        };
        if self.pairs.len() >= FRONT_PLACES {
            self.make_room();
        }
        self.counts.taken += 1;
        self.pairs.push(Pair {
            server,
            client,
            network: caller.network(),
            since: Instant::now(),
            question: Bytes::new(),
            answer: Bytes::new(),
            client_ended: false,
            answer_ended: false,
            told: false,
            unasked: false,
            closed: None,
        });
    }

    /// The connection that has waited longest, told who the client is.
    fn server_for(&mut self, caller: Caller) -> Option<UnixStream> {
        // The server's may have come after this round looked at the door.
        if self.waiting.is_empty() {
            self.take_servers();
        }
        while !self.waiting.is_empty() {
            let mut server = self.waiting.remove(0);
            // Nothing was written to it yet, so the line fits whole.
            if matches!(server.write(&caller.line()), Ok(LINE)) {
                return Some(server);
            }
        }
        None
    }

    /// One goes: of those the server has closed the first, else the oldest of
    /// the network that holds the most.
    fn make_room(&mut self) {
        let closed = (0..self.pairs.len())
            .filter(|at| self.pairs[*at].closed.is_some())
            .min_by_key(|at| self.pairs[*at].closed);
        let out = closed.or_else(|| {
            let mut held: HashMap<IpAddr, usize> = HashMap::new();
            for pair in &self.pairs {
                *held.entry(pair.network).or_default() += 1;
            }
            (0..self.pairs.len()).min_by_key(|at| {
                let pair = &self.pairs[*at];
                (std::cmp::Reverse(held[&pair.network]), pair.since)
            })
        });
        let Some(out) = out else { return };
        if closed.is_some() {
            self.counts.closing_out += 1;
        } else {
            self.counts.address_out += 1;
        }
        self.counts.ended += 1;
        self.pairs.remove(out).end(Over::Late);
    }

    /// An error once the port has been open for a while with no connection of
    /// the server behind it. Those it has closed are none.
    fn is_served(&mut self) -> Result<(), Ended> {
        let served = self.listener.is_none()
            || !self.waiting.is_empty()
            || self.pairs.iter().any(|pair| pair.closed.is_none());
        if served {
            self.nobody_since = None;
            return Ok(());
        }
        if self.nobody_since.get_or_insert_with(Instant::now).elapsed() < NOBODY_FOR {
            return Ok(());
        }
        Err(failed("no connection of the server is left"))
    }

    fn count(&mut self) {
        let counts = std::mem::take(&mut self.counts);
        self.counted = Instant::now();
        say(&counts.line(self.pairs.len(), self.waiting.len()));
    }
}

impl Counts {
    fn line(&self, open: usize, waiting: usize) -> String {
        format!(
            "open={open} most={} waiting={waiting} taken={} ended={} late={} nobody-waited={} closing-out={} address-out={} foreign-account={} too-many-waiting={} not-accepted={}",
            self.most,
            self.taken,
            self.ended,
            self.late,
            self.nobody_waited,
            self.closing_out,
            self.address_out,
            self.foreign,
            self.too_many,
            self.refused,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tehas_core::testdir::TestDir;

    fn caller(text: &str) -> Caller {
        Caller::new(text.parse().unwrap())
    }

    /// The folder of its door, and a front with nothing behind it.
    fn front(name: &str) -> (TestDir, Front) {
        let dir = TestDir::new(name);
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(FOLDER_MODE)).unwrap();
        let door = bind_socket(dir.path()).unwrap();
        let port = bind_port(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), 0)).unwrap();
        let account = process::geteuid().as_raw();
        (dir, Front::new(door, port, account))
    }

    /// The two ends of a client's connection.
    fn client() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let far = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        (far, listener.accept().unwrap().0)
    }

    /// The harm: a client is turned away though the server has made a
    /// connection for it, because that came a moment after the look at the door.
    #[test]
    fn a_client_finds_a_connection_that_came_after_the_look_at_the_door() {
        let (dir, mut front) = front("front-door");
        let _server = UnixStream::connect(dir.join(SOCKET)).unwrap();
        let (_far, near) = client();
        front.take_client(near, caller("192.0.2.7"));
        assert_eq!(front.pairs.len(), 1);
    }

    /// The harm: a small answer waits 40 ms for the client's word that it has
    /// the part before.
    #[test]
    fn a_clients_small_parts_are_sent_at_once() {
        let (dir, mut front) = front("front-nodelay");
        let _server = UnixStream::connect(dir.join(SOCKET)).unwrap();
        let (_far, near) = client();
        assert!(!near.nodelay().unwrap());
        front.take_client(near, caller("192.0.2.7"));
        assert!(front.pairs[0].client.nodelay().unwrap());
    }

    /// The harm: one machine with a /64 counts as many.
    #[test]
    fn an_ipv6_address_counts_by_its_64() {
        let of = |text: &str| caller(text).network();
        assert_eq!(of("2001:db8:1:2:3:4:5:6"), of("2001:db8:1:2::9"));
        assert_ne!(of("2001:db8:1:2::9"), of("2001:db8:1:3::9"));
        assert_ne!(of("192.0.2.7"), of("192.0.2.8"));
        assert_eq!(of("::ffff:192.0.2.7"), of("192.0.2.7"));
    }

    /// The harm: one machine takes an address of its /64 for each connection and
    /// pushes the others out of a full front.
    #[test]
    fn a_full_front_takes_the_place_from_the_64_with_the_most() {
        let (dir, mut front) = front("front-net64");
        let mut ends = Vec::new();
        for from in ["2001:db8:1:3::9", "2001:db8:1:2::1", "2001:db8:1:2::2"] {
            let server = UnixStream::connect(dir.join(SOCKET)).unwrap();
            let (far, near) = client();
            front.take_client(near, caller(from));
            ends.push((server, far));
        }
        front.make_room();
        let left: Vec<IpAddr> = front.pairs.iter().map(|pair| pair.network).collect();
        let of = |text: &str| caller(text).network();
        assert_eq!(left, [of("2001:db8:1:3::9"), of("2001:db8:1:2::2")]);
    }

    /// The harm: the port takes clients for longer with nobody behind it, or a
    /// moment without a waiting connection ends the server.
    #[test]
    fn the_port_shuts_one_second_after_the_last_connection_of_the_server() {
        let (dir, mut front) = front("front-nobody");
        let server = UnixStream::connect(dir.join(SOCKET)).unwrap();
        front.take_servers();
        front.open_port().unwrap();
        front.waiting.clear();
        drop(server);
        let since = |ago: u64| Instant::now().checked_sub(Duration::from_millis(ago));
        front.nobody_since = since(700);
        assert!(front.is_served().is_ok());
        front.nobody_since = since(1000);
        assert_eq!(front.is_served().unwrap_err().status, 1);
    }

    #[test]
    fn a_minutes_line_holds_counts_and_nothing_else() {
        let line = Counts::default().line(2, 16);
        let names: Vec<&str> = line
            .split(' ')
            .map(|word| {
                let (name, count) = word.split_once('=').unwrap();
                count.parse::<u64>().unwrap();
                name
            })
            .collect();
        assert_eq!(names.len(), 12, "{line}");
        assert!(line.starts_with("open=2 most=0 waiting=16 "), "{line}");
    }
}
