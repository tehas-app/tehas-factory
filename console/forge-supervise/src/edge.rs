//! The edge of forge.sock: the accept loop, each container connection's
//! reads, and the calls the supervisor asks of the adapter host on its
//! behalf (`tehas_adapter_api::caller`).
//!
//! A container's frame is read within a bound from its first byte, so a
//! slow writer holds a connection no longer than that. Each admitted call
//! is asked on a connection of the supervisor's own to the host, through a
//! handle the supervisor opened on it: a container names no handle, and
//! every handle of its connection is let go when it goes. The host's
//! questions inside a call (a token's renewal) are answered here, from the
//! lender, and reach the container never; the container is given a
//! stream's bytes as they come, and the call's end.
//!
//! The host holds a few live connections across all its sockets, so the
//! supervisor's own to it are bounded by [`MAX_UPSTREAM`], one count for
//! every container connection it serves: an ask past the bound is
//! answered unavailable and unsent, and a host connection quiet for the
//! site's own limit ([`HOLD`]) is given up, its place with it, before the
//! host closes it. A call is never written on a connection that quiet.
//!
//! A cycle's writes are held to the relay's rules (`crate::rules`): its
//! one state, shared by every connection of the cycle, is held from a
//! write's permit through its make, and a write's calls end
//! [`rules::ANSWER_BY`] after its frame arrived.
//!
//! Every write is held to the project pin (#3437) as the caller's site
//! holds the relay's (`tehas_adapter_api::site`): the adapter host pins
//! nothing of its own, so the first write on a host connection asks the
//! project's facts on it first, and goes on only where their id is the
//! one on record; another id, or a record that could not be read, is
//! refused `Unread(Inconsistent)` with nothing written. A new connection
//! asks again. Reads are held to nothing.

use std::cell::Cell;
use std::io::{self, ErrorKind, Read, Write};
use std::num::NonZeroU64;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::caller::{Connection, End, StreamBound, CALL_WAIT, QUIET};
use tehas_adapter_api::frame::{Item, Kind};
use tehas_adapter_api::lend::{handle_item, person_item};
use tehas_adapter_api::site::stamp_args;
use tehas_adapter_api::sockets::{Port, Serve, Socket, MAX_CYCLE};
use tehas_adapter_api::typed::encode;
use tehas_adapter_api::words::scope_word;
use tehas_ports::{At, Caller, Facts, Got, Outcome, Passing, ProjectId, Refusal, Sent, Unread};

use crate::args::{self, Call};
use crate::lend::{choose, decide, Lender, Lent, Source, Who};
use crate::rules::{self, Rules, Writer};
use crate::wire::{self, Ask, Reply};

/// The container connections served at once: past it a connection is
/// closed on sight.
pub const MAX_CONNECTIONS: usize = 16;

/// The live connections to the host the supervisor holds at once, for
/// all its container connections together: under the host's bound of
/// the cycles' socket ([`MAX_CYCLE`]), the one socket it rides
/// ([`RIDES`]). One supervisor's bound is under [`MAX_CYCLE`] (checked
/// below, as the build is made), so a busy supervisor leaves its cycle a
/// place for the cycle's own calls: its status pass and its checker,
/// marked onto the cycles' socket. A planning turn's and a dev session's
/// supervisors ride the same socket under the same bound. Any two busy
/// supervisors, of cycles, turns or sessions, fill the cycles' bound
/// between them, and a further call of any of them, a cycle's status pass
/// and checker included, is refused unsent until a place frees, never
/// left to hang. The host keeps the places of
/// its other callers, the dispatcher's, the console's and MCP's, itself:
/// no number of busy supervisors takes those. Two, as small as lets a
/// container stream an answer while it asks another, and so one busy
/// supervisor and its cycle's own calls fit in the cycles' bound.
pub const MAX_UPSTREAM: usize = 2;

const _: () = assert!(MAX_UPSTREAM < MAX_CYCLE);

/// The one socket of the host the supervisor rides: the cycles', which
/// holds no kept place and counts under the cycles' bound. An edge set
/// on any other, the console's and the others that keep a place of the
/// host among them, asks the host nothing: its accept loop refuses to
/// start, and a container's ask is answered unsent.
pub const RIDES: Serve = Serve::Caller(Socket::Cycle);

/// How long a host connection may stay quiet and still carry the next
/// call: the site's own rule, the host's wait for a caller less one quiet
/// limit. Quieter than that it is given up, never written on.
pub const HOLD: Duration = CALL_WAIT.saturating_sub(QUIET);

/// How long a container connection may say nothing between two frames.
pub const IDLE: Duration = Duration::from_secs(20);

/// How long one frame may take to arrive whole from its first byte.
pub const FRAME_WAIT: Duration = Duration::from_secs(5);

/// The bound of one call upstream: it ends inside the 120 seconds a
/// container's client waits.
pub const CALL_BOUND: Duration = Duration::from_secs(110);

/// The most bytes of a stream passed to the container.
pub const STREAM_MAX: u64 = 64 << 20;

/// The longest secret the supervisor lends: past it its own members would
/// not keep to [`wire::OWN_MAX`].
pub const SECRET_MAX: usize = 4 << 10;

/// How often a wait looks whether the supervisor was told to stop.
const LOOK: Duration = Duration::from_millis(100);

/// One forge.sock's settings: the host it asks, whose session it serves,
/// and where the tokens come from.
pub struct Edge {
    /// The adapter host's socket folder.
    pub sock_dir: PathBuf,
    /// The host's socket the calls ride: [`RIDES`], and an edge set on
    /// any other asks the host nothing.
    pub socket: Serve,
    pub who: Who,
    pub lender: Arc<dyn Lender>,
    /// The caller's name each handle is opened with.
    pub caller: Caller,
    /// The factory's own account id on record, carried by each open.
    pub bot: Option<NonZeroU64>,
    /// The bound of one call upstream, [`CALL_BOUND`] on a host.
    pub bound: Duration,
    /// The host connections held, of [`MAX_UPSTREAM`]: one count for
    /// every container connection served with this edge, and for those
    /// of every other edge of the same supervisor given the same count.
    pub held: Arc<Held>,
    /// A cycle's rules, one for every edge of the cycle. A cycle's session
    /// with none writes nothing.
    pub rules: Option<Arc<Rules>>,
    /// The project's id on record (#3437) each write is held to, as the
    /// program read it: Ok(None) pins nothing, and Err, a record that
    /// could not be read, refuses every write.
    pub pin: Result<Option<ProjectId>, String>,
}

/// The count of the host connections an [`Edge`] holds.
#[derive(Debug, Default)]
pub struct Held(AtomicUsize);

impl Held {
    /// The host connections held now.
    pub fn now(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }

    /// One place, where one of [`MAX_UPSTREAM`] is free.
    fn take(&self) -> Option<Place<'_>> {
        if self.0.fetch_add(1, Ordering::SeqCst) >= MAX_UPSTREAM {
            self.0.fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(Place(self))
    }
}

/// One of the places of [`Held`], given back when dropped.
struct Place<'h>(&'h Held);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        (self.0).0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Serve `listener` until `stop` is set: each container connection on a
/// thread of its own, at most [`MAX_CONNECTIONS`] at once. An edge set
/// on any socket but [`RIDES`] is refused before a connection is taken.
pub fn serve(listener: &UnixListener, edge: &Arc<Edge>, stop: &Arc<AtomicBool>) -> io::Result<()> {
    if edge.socket != RIDES {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "the supervisor rides {} alone, not {}",
                RIDES.name(),
                edge.socket.name()
            ),
        ));
    }
    listener.set_nonblocking(true)?;
    let live = Arc::new(AtomicUsize::new(0));
    while !stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                if live.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    live.fetch_sub(1, Ordering::SeqCst);
                    continue;
                }
                let (edge, stop, live) = (edge.clone(), stop.clone(), live.clone());
                std::thread::spawn(move || {
                    if stream.set_nonblocking(false).is_ok() {
                        serve_one(stream, &edge, &stop);
                    }
                    live.fetch_sub(1, Ordering::SeqCst);
                });
            }
            Err(why) if why.kind() == ErrorKind::WouldBlock => std::thread::sleep(LOOK),
            Err(why) if why.kind() == ErrorKind::Interrupted => {}
            Err(why) => return Err(why),
        }
    }
    Ok(())
}

/// Serve one container connection until it closes, breaks a frame, idles
/// past [`IDLE`] or `stop` is set; then let every handle of it go.
pub fn serve_one(stream: UnixStream, edge: &Edge, stop: &AtomicBool) {
    let mut up = Upstream::new(edge);
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let _ = out.set_write_timeout(Some(FRAME_WAIT));
    loop {
        match next(&stream, stop, &mut up) {
            Ok(Some(ask)) => {
                let end = up.ask(&ask, now_secs(), &mut out);
                if out.write_all(&wire::reply(&end)).is_err() {
                    break;
                }
            }
            Ok(None) => break,
            Err(_) => {
                let refused = Reply::Outcome(Outcome::Refused(Refusal::Invalid), None);
                let _ = out.write_all(&wire::reply(&refused));
                break;
            }
        }
    }
    up.let_go();
}

/// The next frame of a connection: None where it closed, idled past
/// [`IDLE`] or `stop` was set before its first byte. While the container
/// says nothing, a host connection quiet past [`HOLD`] is given up.
fn next(
    stream: &UnixStream,
    stop: &AtomicBool,
    up: &mut Upstream<'_>,
) -> Result<Option<Ask>, wire::Refused> {
    let idle = Instant::now() + IDLE;
    let mut first = [0u8; 1];
    loop {
        if stop.load(Ordering::SeqCst) {
            return Ok(None);
        }
        up.rest();
        let left = idle.saturating_duration_since(Instant::now());
        if left.is_zero() || stream.set_read_timeout(Some(left.min(LOOK))).is_err() {
            return Ok(None);
        }
        match (&mut &*stream).read(&mut first) {
            Ok(0) => return Ok(None),
            Ok(_) => break,
            Err(why)
                if matches!(
                    why.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) => {}
            Err(_) => return Ok(None),
        }
    }
    // The first byte came: the rest of the frame within its own bound.
    let timed = Timed {
        stream,
        by: Instant::now() + FRAME_WAIT,
    };
    let mut frame = (&first[..]).chain(timed);
    wire::read_ask(&mut frame).map(Some)
}

/// A stream read by a time: each read waits no longer than what is left.
struct Timed<'a> {
    stream: &'a UnixStream,
    by: Instant,
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.by.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(left))?;
        let mut stream: &UnixStream = self.stream;
        stream.read(buf)
    }
}

/// A stream's bytes on their way to the container, each write one chunk
/// frame.
struct Chunks<'a> {
    out: &'a mut dyn Write,
}

impl Write for Chunks<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.out
            .write_all(&wire::reply(&Reply::Chunk(data.to_vec())))?;
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

/// The supervisor's connection to the host for one container connection,
/// and the handles it opened on it, by port.
struct Upstream<'e> {
    edge: &'e Edge,
    conn: Option<Live<'e>>,
    /// The count of host connections made, the live one's its number.
    generation: u64,
    /// The connection whose facts gave the id on record.
    confirmed: Option<u64>,
    handles: Vec<(Port, u64)>,
    /// The id of the next token handle lent on this connection.
    lent: Cell<u64>,
    /// The time the calls of a cycle's write in hand end by.
    until: Option<i64>,
}

/// A connection to the host, its place of [`MAX_UPSTREAM`], and when a
/// call on it last ended.
struct Live<'e> {
    conn: Connection,
    last: Instant,
    _place: Place<'e>,
}

/// Why a call ends unanswered: its outcome, and the supervisor's own cause
/// where a rule of the cycle forbade it.
struct Denied(Outcome, Option<wire::Cause>);

impl From<Outcome> for Denied {
    fn from(outcome: Outcome) -> Denied {
        Denied(outcome, None)
    }
}

impl From<rules::Why> for Denied {
    fn from(why: rules::Why) -> Denied {
        Denied(why.outcome(), why.cause())
    }
}

/// The unsent answer of a refusal or a host out of reach.
fn unsent(why: Passing) -> Outcome {
    Outcome::Unavailable {
        why,
        sent: Sent::No,
    }
}

impl<'e> Upstream<'e> {
    fn new(edge: &'e Edge) -> Upstream<'e> {
        Upstream {
            edge,
            conn: None,
            generation: 0,
            confirmed: None,
            handles: Vec::new(),
            lent: Cell::new(0),
            until: None,
        }
    }

    /// One container ask that arrived at `arrived`, answered: the reply
    /// that ends it. A stream's bytes went to `out` before it.
    fn ask(&mut self, ask: &Ask, arrived: i64, out: &mut dyn Write) -> Reply {
        match self.answer(ask, arrived, out) {
            Ok(End::Answer(item)) => Reply::Answer(item),
            // The host's diagnostic is dropped here: only the supervisor's
            // own cause rides.
            Ok(End::Outcome(outcome, _)) => Reply::Outcome(outcome, None),
            Err(Denied(outcome, cause)) => Reply::Outcome(outcome, cause),
        }
    }

    fn answer(&mut self, ask: &Ask, arrived: i64, out: &mut dyn Write) -> Result<End, Denied> {
        let lent = decide(&self.edge.who, ask.port, &ask.method).map_err(|_| Outcome::Forbidden)?;
        let call = args::retyped(ask.port, &ask.method, &ask.args)
            .map_err(|_| Outcome::Refused(Refusal::Invalid))?;
        // A write of a cycle: the method's own row is on a write port, not
        // its read port's.
        let write = crate::allow::row_of(ask.port, &ask.method)
            .is_some_and(|row| rules::writes_on(row.port));
        if write && rules::ruled(self.edge.who.scope()) {
            return self.ruled(ask, call, &lent, arrived);
        }
        let handle = self.handle(ask.port, &lent)?;
        let sent = match call {
            Call::Args(item) => item,
            Call::EditAt { no, title, body } => {
                let read = args::revision_read(no).map_err(|_| invalid())?;
                let since = match self.call(ask.port, "blueprint", handle, read, &lent, None)? {
                    End::Answer(item) => args::revision_of(&item).ok_or(Outcome::NotFound)?,
                    End::Outcome(outcome, _) => return Err(outcome.into()),
                };
                args::edit_at(no, title.as_deref(), body.as_deref(), &since)
                    .map_err(|_| invalid())?
            }
        };
        if sent_len(&sent) > wire::FORGE_MAX {
            return Err(Outcome::Unread(Unread::TooLarge).into());
        }
        let stream = crate::allow::streams(ask.port, &ask.method);
        let mut chunks = Chunks { out };
        let into: Option<&mut dyn Write> = if wire::passes(Kind::Chunk, stream) {
            Some(&mut chunks)
        } else {
            None
        };
        let bound = StreamBound {
            max_bytes: if into.is_some() { STREAM_MAX } else { 0 },
            into,
        };
        Ok(self.call(ask.port, &ask.method, handle, sent, &lent, Some(bound))?)
    }

    /// A cycle's write, held to its rules: planned, then, with the cycle's
    /// state held, admitted, counted and made.
    fn ruled(&mut self, ask: &Ask, call: Call, lent: &Lent, arrived: i64) -> Result<End, Denied> {
        let held = self.edge.rules.clone().ok_or(Outcome::Forbidden)?;
        let until = rules::ends_by(arrived, now_secs());
        let planned = match (ask.port, call) {
            (Port::BlueprintWrites, call) => {
                Ok(rules::plan_blueprint(&ask.method, &call).map_err(rules::Why::outcome)?)
            }
            (Port::CodeHostWrites, Call::Args(item)) => {
                Err(rules::posted_change(&ask.method, &item).map_err(rules::Why::outcome)?)
            }
            (_, Call::Args(item)) => Err(item),
            (_, Call::EditAt { .. }) => return Err(invalid().into()),
        };
        let op = planned.as_ref().map_or(rules::Op::Other, rules::Write::op);
        let mut state = held.hold()?;
        // Opened once the state is held: a wait for it leaves no handle
        // on a host connection gone quiet.
        let handle = self.handle(ask.port, lent)?;
        state.admit(op, held.read_only(), until, now_secs())?;
        self.until = Some(until);
        let end = match planned {
            Ok(write) => {
                let mut up = Upward {
                    up: self,
                    handle,
                    lent,
                };
                let made = rules::make(&mut up, &write, &mut state, now_secs());
                made.item().map(End::Answer).ok_or_else(unread)
            }
            Err(item) => self.call(ask.port, &ask.method, handle, item, lent, None),
        };
        self.until = None;
        Ok(end?)
    }

    /// The live connection, made anew where there is none, the last
    /// broke or it was quiet past [`HOLD`]; a new one holds no handle of
    /// the old, and each is opened again on it as its call comes. Where
    /// the supervisor holds [`MAX_UPSTREAM`] already the call is answered
    /// unsent.
    fn conn(&mut self) -> Result<&mut Connection, Outcome> {
        if self
            .conn
            .as_ref()
            .is_some_and(|live| live.conn.is_broken() || live.last.elapsed() >= HOLD)
        {
            self.give_up();
        }
        if self.conn.is_none() {
            self.handles.clear();
            if self.edge.socket != RIDES {
                return Err(unsent(Passing::Unreachable));
            }
            let place = self
                .edge
                .held
                .take()
                .ok_or_else(|| unsent(Passing::Unreachable))?;
            let conn = Connection::connect(&self.edge.sock_dir, self.edge.socket)
                .map_err(|_| unsent(Passing::Unreachable))?;
            self.generation = self.generation.wrapping_add(1);
            self.conn = Some(Live {
                conn,
                last: Instant::now(),
                _place: place,
            });
        }
        self.conn
            .as_mut()
            .map(|live| &mut live.conn)
            .ok_or_else(|| unsent(Passing::Unreachable))
    }

    /// A host connection quiet past [`HOLD`] given up, and its place
    /// given back, while the container says nothing.
    fn rest(&mut self) {
        if self
            .conn
            .as_ref()
            .is_some_and(|live| live.last.elapsed() >= HOLD)
        {
            self.give_up();
        }
    }

    /// The host connection closed and its place given back: its handles
    /// go with it on the host, so none is let go on a connection the
    /// host may have closed already.
    fn give_up(&mut self) {
        self.conn = None;
        self.handles.clear();
    }

    /// The handle on `port` this connection opened, opened now where it
    /// has none: as the lend's actor, with its token.
    fn handle(&mut self, port: Port, lent: &Lent) -> Result<u64, Outcome> {
        self.conn()?;
        if let Some((_, n)) = self.handles.iter().find(|(p, _)| *p == port) {
            return Ok(*n);
        }
        let by = encode(&lent.by).map_err(|_| invalid())?;
        let mut args = vec![
            ("by".to_string(), by),
            (
                "caller".to_string(),
                Item::Text(self.edge.caller.as_str().to_string()),
            ),
        ];
        if let Some(bot) = self.edge.bot.and_then(|b| i64::try_from(b.get()).ok()) {
            args.push(("bot".to_string(), Item::Int(bot)));
        }
        match self.ride(port, "open", args, lent, None)? {
            End::Answer(Item::Int(n)) if n >= 0 => {
                let n = u64::try_from(n).map_err(|_| unread())?;
                self.handles.push((port, n));
                Ok(n)
            }
            End::Answer(_) => Err(unread()),
            End::Outcome(outcome, _) => Err(outcome),
        }
    }

    /// One call of `method` on the handle `handle`, its arguments `args`;
    /// a write held to the pin first, on the connection it is sent on.
    fn call(
        &mut self,
        port: Port,
        method: &str,
        handle: u64,
        args: Item,
        lent: &Lent,
        bound: Option<StreamBound<'_>>,
    ) -> Result<End, Outcome> {
        if crate::allow::row_of(port, method).is_some_and(|row| rules::writes_on(row.port)) {
            let on = self.generation;
            self.confirm()?;
            if self.generation != on || self.conn.is_none() {
                // The connection the handle was opened on is gone: the
                // new one holds no handle of it, and the write is not sent.
                return Err(Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                });
            }
        }
        let handle = i64::try_from(handle).map_err(|_| unread())?;
        let members = vec![
            ("args".to_string(), args),
            ("handle".to_string(), Item::Int(handle)),
        ];
        self.ride(port, method, members, lent, bound)
    }

    /// The pin before a write, as the caller's site holds it
    /// (`tehas_adapter_api::site`): the first write on a host connection
    /// asks the project's facts on it, through a code host handle of the
    /// session's own, and goes on only where their id is the one on
    /// record; another id is refused, nothing sent, and the next write
    /// asks again. Nothing on record pins nothing; a record that could not
    /// be read refuses before anything is asked.
    fn confirm(&mut self) -> Result<(), Outcome> {
        let edge = self.edge;
        let id: &ProjectId = match &edge.pin {
            Ok(None) => return Ok(()),
            Ok(Some(id)) => id,
            Err(_) => return Err(tehas_adapter_api::PIN_REFUSED),
        };
        self.conn()?;
        if self.confirmed == Some(self.generation) {
            return Ok(());
        }
        let lent = choose(&self.edge.who, Port::CodeHost);
        let handle = self.handle(Port::CodeHost, &lent)?;
        let on = self.generation;
        let args = encode(&()).map_err(|_| invalid())?;
        let facts = match self.call(Port::CodeHost, "facts", handle, args, &lent, None)? {
            End::Answer(item) => tehas_adapter_api::typed::decode::<Got<Facts>>(&item)
                .map_err(|_| Outcome::Unread(Unread::Malformed))??,
            End::Outcome(outcome, _) => return Err(outcome),
        };
        tehas_adapter_api::pin_holds(id, &facts)?;
        self.confirmed = Some(on);
        Ok(())
    }

    /// One frame upstream: `members` and the supervisor's own (the
    /// request id, the addresses, the scope, the token or the person's
    /// credential, the deadline), the host's renewal answered from the
    /// same source for the token of this call alone.
    fn ride(
        &mut self,
        port: Port,
        method: &str,
        mut members: Vec<(String, Item)>,
        lent: &Lent,
        bound: Option<StreamBound<'_>>,
    ) -> Result<End, Outcome> {
        let lender = self.edge.lender.clone();
        members.extend(stamp_args(lender.resolved()));
        if let Some(word) = self.edge.who.scope().and_then(scope_word) {
            members.push(("scope".to_string(), Item::Text(word.to_string())));
        }
        let from = lent.from;
        let mut current = None;
        if from == Source::Person {
            let person = lender.person().ok_or(Outcome::SignedOut)?;
            if person.token.secret.expose().len() > SECRET_MAX {
                return Err(Outcome::SignedOut);
            }
            let id = self.next_id();
            members.push((
                "person".to_string(),
                person_item(id, &person.token, &person.who),
            ));
        } else {
            let token = lender.token(from).ok_or(Outcome::SignedOut)?;
            if token.secret.expose().len() > SECRET_MAX {
                return Err(Outcome::SignedOut);
            }
            let id = self.next_id();
            current = Some(id);
            members.push(("token".to_string(), handle_item(id, &token)));
        }
        let lent_ids = &self.lent;
        let mut renew = |asked: u64| {
            // A person's credential is lent for its call alone, and only
            // this call's token is renewed.
            if current != Some(asked) {
                return None;
            }
            let token = lender.token(from)?;
            if token.secret.expose().len() > SECRET_MAX {
                return None;
            }
            let id = lent_ids.get();
            lent_ids.set(id.wrapping_add(1));
            current = Some(id);
            Some(handle_item(id, &token))
        };
        let latest =
            now_secs().saturating_add(i64::try_from(self.edge.bound.as_secs()).unwrap_or(i64::MAX));
        let deadline = Some(At::new(self.until.map_or(latest, |u| u.min(latest))));
        let bound = bound.or(Some(StreamBound {
            max_bytes: 0,
            into: None,
        }));
        let live = self
            .conn
            .as_mut()
            .ok_or_else(|| unsent(Passing::Unreachable))?;
        // The site's rule: a connection quiet past the limit carries no
        // call, so the host's close of it is never met mid-frame.
        if live.last.elapsed() >= HOLD {
            return Err(unsent(Passing::Unreachable));
        }
        let got = live
            .conn
            .stream(port, method, members, (None, deadline), &mut renew, bound)
            .map(|(end, _)| end);
        // Stamped when the answer ends, as the site stamps its link.
        live.last = Instant::now();
        got
    }

    fn next_id(&self) -> u64 {
        let id = self.lent.get();
        self.lent.set(id.wrapping_add(1));
        id
    }

    /// Every handle of this connection let go, on the connection it was
    /// opened on.
    fn let_go(&mut self) {
        if let Some(live) = self.conn.as_mut() {
            if live.last.elapsed() < HOLD {
                for (port, handle) in self.handles.drain(..) {
                    live.conn.let_go(port, handle);
                }
            }
        }
        self.give_up();
    }
}

/// A cycle's blueprint-writes handle on the host, as the rules make their
/// writes through it.
struct Upward<'u, 'e> {
    up: &'u mut Upstream<'e>,
    handle: u64,
    lent: &'u Lent,
}

impl Upward<'_, '_> {
    /// One call of the handle, its answer read as `T`.
    fn got<T: serde::de::DeserializeOwned>(
        &mut self,
        method: &str,
        args: Result<Item, Outcome>,
    ) -> tehas_ports::Got<T> {
        let args = args?;
        match self.up.call(
            Port::BlueprintWrites,
            method,
            self.handle,
            args,
            self.lent,
            None,
        )? {
            End::Answer(item) => tehas_adapter_api::typed::decode::<tehas_ports::Got<T>>(&item)
                .map_err(|_| unread())?,
            End::Outcome(outcome, _) => Err(outcome),
        }
    }
}

fn typed<T: serde::Serialize>(args: &T) -> Result<Item, Outcome> {
    encode(args).map_err(|_| invalid())
}

impl Writer for Upward<'_, '_> {
    fn open(
        &mut self,
        new: &tehas_ports::NewBlueprint,
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::BlueprintNo>> {
        self.got("open-blueprint", typed(&(new,)))
    }

    fn edit(
        &mut self,
        no: tehas_ports::BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
        since: &tehas_ports::Revision,
    ) -> tehas_ports::Got<tehas_ports::WebLink> {
        let args = args::edit_at(no, title, body, since).map_err(|_| invalid());
        self.got("edit", args)
    }

    fn comment(
        &mut self,
        no: tehas_ports::BlueprintNo,
        body: &str,
    ) -> tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> {
        let none: Vec<tehas_ports::Marker> = Vec::new();
        self.got("comment", typed(&(no, body, none)))
    }

    fn blueprint(
        &mut self,
        no: tehas_ports::BlueprintNo,
        depth: tehas_ports::Depth,
    ) -> tehas_ports::Got<tehas_ports::Blueprint> {
        self.got("blueprint", typed(&(no, depth)))
    }

    fn search(
        &mut self,
        title: &str,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::BlueprintHit>> {
        let args = typed(&(title, tehas_ports::Within::Titles, Some(true), first));
        self.got("search", args)
    }
}

/// The bytes of the arguments as the profile writes them.
fn sent_len(args: &Item) -> usize {
    tehas_adapter_api::frame::Body::item(args.clone())
        .encoded()
        .len()
}

fn invalid() -> Outcome {
    Outcome::Refused(Refusal::Invalid)
}

fn unread() -> Outcome {
    Outcome::Unread(Unread::Inconsistent)
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests;
