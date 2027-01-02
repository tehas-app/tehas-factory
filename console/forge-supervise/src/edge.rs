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
//! The supervisor rides one socket of the host, by whose session it
//! serves ([`rides`]): the cycles', and for a person's session the
//! console's, the one that serves a person's credential.
//!
//! The host holds a few live connections across all its sockets, so the
//! supervisor's own to it are bounded by [`MAX_UPSTREAM`], one count for
//! every container connection it serves: an ask past the bound is
//! answered unavailable and unsent, and a person's session holds
//! [`PERSON_UPSTREAM`], let go as soon as its call has ended. A host
//! connection quiet for the site's own limit ([`HOLD`]) is given up, its
//! place with it, before the host closes it. A call is never written on a connection that quiet.
//!
//! A cycle's writes are held to the relay's rules (`crate::rules`): its
//! one state, shared by every connection of the cycle, is held from a
//! write's permit through its make, and a write's calls end
//! [`rules::ANSWER_BY`] after its frame arrived. A planning turn's and an App
//! session's have their texts masked (`rules::told`); a person's own go out as
//! they are.
//!
//! A merge goes through the factory's journal ([`crate::merges`]): its row
//! stands before the call, and the call's end is the container's answer
//! whatever becomes of the row. With no journal no merge is sent.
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
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter_api::caller::{Connection, End, StreamBound, CALL_WAIT, QUIET};
use tehas_adapter_api::frame::{Item, Kind};
use tehas_adapter_api::lend::{handle_item, person_item};
use tehas_adapter_api::site::stamp_args;
use tehas_adapter_api::sockets::{Port, Serve, Socket, MAX_CYCLE};
use tehas_adapter_api::typed::encode;
use tehas_adapter_api::words::{self, scope_word};
use tehas_core::text::{masked, posted};
use tehas_ports::{
    Act, Actor, At, BlueprintNo, Caller, ChangeDigest, ChangeFilter, ChangeStates, Facts, Got,
    Mark, Outcome, Passing, ProjectId, Refusal, Sent, Unread,
};

use crate::args::{self, Call};
use crate::lend::{choose, decide, scope_of, Lender, Lent, Source, Who};
use crate::merges::{self, Kept, Merges};
use crate::person::{self, Judged, Own};
use crate::rules::{self, Rules, Writer};
use crate::wire::{self, Ask, Cause, Reply};

/// The container connections served at once: past it a connection is
/// closed on sight.
pub const MAX_CONNECTIONS: usize = 16;

/// The live connections to the host the supervisor holds at once, for
/// all its container connections together: under the host's bound of
/// the cycles' socket ([`MAX_CYCLE`]), the one socket it rides for any
/// session but a person's ([`rides`]). One supervisor's bound is under
/// [`MAX_CYCLE`] (checked below, as the build is made), so a busy
/// supervisor leaves its cycle a place for the cycle's own calls: its status pass and its checker,
/// marked onto the cycles' socket. A planning turn's supervisor and that
/// of a dev session on the App's token ride the same socket under the same
/// bound. Any two busy supervisors, of cycles, turns or sessions, fill the cycles' bound
/// between them, and a further call of any of them, a cycle's status pass
/// and checker included, is refused unsent until a place frees, never
/// left to hang. The host keeps the places of
/// its other callers, the dispatcher's, the console's and MCP's, itself:
/// no number of busy supervisors takes those. Two, as small as lets a
/// container stream an answer while it asks another, and so one busy
/// supervisor and its cycle's own calls fit in the cycles' bound.
pub const MAX_UPSTREAM: usize = 2;

const _: () = assert!(MAX_UPSTREAM < MAX_CYCLE);

/// The live connections to the host the supervisor of a person's session
/// holds at once: one, and only while a call of its container waits. It
/// rides the console's socket, whose one kept place is there for a
/// person's own commands.
pub const PERSON_UPSTREAM: usize = 1;

/// How long an ask of a person's session waits for that one connection
/// while another ask of the session has it: past it the ask is answered
/// unavailable and unsent.
pub const PLACE_WAIT: Duration = Duration::from_secs(5);

/// The one socket of the host the supervisor of `who` rides. A person's
/// session rides the console's, the only one on which the host serves a
/// person's credential. Every other rides the cycles', which holds no kept
/// place and counts under the cycles' bound. An edge set on any other asks
/// the host nothing: its accept loop refuses to start, and a container's
/// ask is answered unsent.
pub const fn rides(who: &Who) -> Serve {
    Serve::Caller(match who {
        Who::Person(_) => Socket::Console,
        Who::Cycle | Who::Turn => Socket::Cycle,
    })
}

/// Whether `who` holds a host connection only while a call waits.
fn holds_for_a_call(who: &Who) -> bool {
    matches!(who, Who::Person(_))
}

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

/// How long an answer of the site itself is waited for, in seconds.
const SITE_BOUND: i64 = 10;

/// How often a wait looks whether the supervisor was told to stop.
const LOOK: Duration = Duration::from_millis(100);

/// One forge.sock's settings: the host it asks, whose session it serves,
/// and where the tokens come from.
pub struct Edge {
    /// The adapter host's socket folder.
    pub sock_dir: PathBuf,
    /// The host's socket the calls ride: what [`rides`] says of `who`, and
    /// an edge set on any other asks the host nothing.
    pub socket: Serve,
    pub who: Who,
    pub lender: Arc<dyn Lender>,
    /// The caller's name each handle is opened with.
    pub caller: Caller,
    /// The factory's own account id on record, carried by each open.
    pub bot: Option<NonZeroU64>,
    /// The bound of one call upstream, [`CALL_BOUND`] on a host.
    pub bound: Duration,
    /// The host connections held, of [`MAX_UPSTREAM`], or of
    /// [`PERSON_UPSTREAM`] for a person's session: one count for
    /// every container connection served with this edge, and for those
    /// of every other edge of the same supervisor given the same count.
    pub held: Arc<Held>,
    /// A cycle's rules, one for every edge of the cycle. A cycle's session
    /// with none writes nothing.
    pub rules: Option<Arc<Rules>>,
    /// The journal every merge of the session goes through; none, and no
    /// merge is sent.
    pub merges: Option<Arc<dyn Merges>>,
    /// The project's id on record (#3437) each write is held to, as the
    /// program read it: Ok(None) pins nothing, and Err, a record that
    /// could not be read, refuses every write.
    pub pin: Result<Option<ProjectId>, String>,
    /// What a person's session holds beside its lend: its logs, and the
    /// names the instance gives the factory's marks. Empty for any other.
    pub own: Arc<Own>,
    /// Whether the instance writes nothing (`TEHAS_READ_ONLY`). It holds
    /// the writes of a person's session, whose token writes all the same;
    /// every other session is lent a token, or behind an upstream named by a
    /// word, that does not write then, and a cycle's rules hold its own.
    pub read_only: bool,
}

/// The count of the host connections an [`Edge`] holds.
#[derive(Debug, Default)]
pub struct Held {
    count: Mutex<usize>,
    freed: Condvar,
}

impl Held {
    /// The host connections held now.
    pub fn now(&self) -> usize {
        *self.count()
    }

    fn count(&self) -> MutexGuard<'_, usize> {
        self.count.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// One place for `who`: one of [`MAX_UPSTREAM`] where one is free now,
    /// or the one of a person's session, waited for up to [`PLACE_WAIT`].
    fn take(&self, who: &Who) -> Option<Place<'_>> {
        let (most, wait) = if holds_for_a_call(who) {
            (PERSON_UPSTREAM, PLACE_WAIT)
        } else {
            (MAX_UPSTREAM, Duration::ZERO)
        };
        let (mut count, _) = self
            .freed
            .wait_timeout_while(self.count(), wait, |held| *held >= most)
            .unwrap_or_else(PoisonError::into_inner);
        if *count >= most {
            return None;
        }
        *count += 1;
        drop(count);
        Some(Place(self))
    }
}

/// One of the places of [`Held`], given back when dropped.
struct Place<'h>(&'h Held);

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.count() -= 1;
        self.0.freed.notify_one();
    }
}

/// Serve `listener` until `stop` is set: each container connection on a
/// thread of its own, at most [`MAX_CONNECTIONS`] at once. An edge set
/// on any socket but its session's ([`rides`]) is refused before a
/// connection is taken.
pub fn serve(listener: &UnixListener, edge: &Arc<Edge>, stop: &Arc<AtomicBool>) -> io::Result<()> {
    let rides = rides(&edge.who);
    if edge.socket != rides {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!(
                "the supervisor rides {} alone, not {}",
                rides.name(),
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
                // Before the end is written, so a container slow to read an
                // end holds no place of the host with it. A diff's pieces
                // went out while the place was held, for as long as the
                // call may take and no longer.
                if holds_for_a_call(&edge.who) {
                    up.give_up();
                }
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
/// and the handles it opened on it, by port and by who asks.
struct Upstream<'e> {
    edge: &'e Edge,
    conn: Option<Live<'e>>,
    /// The count of host connections made, the live one's its number.
    generation: u64,
    /// The connection whose facts gave the id on record.
    confirmed: Option<u64>,
    handles: Vec<(Port, Actor, u64)>,
    /// The id of the next token handle lent on this connection.
    lent: Cell<u64>,
    /// The time the calls of a cycle's write in hand end by.
    until: Option<i64>,
    /// Whether the host said, of a call for the ask in hand, that the
    /// upstream does not know its scope word yet.
    unserved: bool,
    /// Whether the last call of [`Upstream::call`] was written to the host.
    rode: bool,
}

/// A connection to the host, its place of [`MAX_UPSTREAM`], and when a
/// call on it last ended.
struct Live<'e> {
    conn: Connection,
    last: Instant,
    _place: Place<'e>,
}

/// Why a call ends unanswered: its outcome, and the supervisor's own cause
/// where a rule of its own forbade it.
struct Denied(Outcome, Option<wire::Cause>);

impl From<Outcome> for Denied {
    fn from(outcome: Outcome) -> Denied {
        Denied(outcome, None)
    }
}

impl From<Cause> for Denied {
    fn from(cause: Cause) -> Denied {
        Denied(Outcome::Forbidden, Some(cause))
    }
}

impl From<rules::Why> for Denied {
    fn from(why: rules::Why) -> Denied {
        Denied(why.outcome(), why.cause())
    }
}

/// How an edit ends whose read before it failed so: as the read did, but
/// for a read that was never answered. The edit itself never left then, so
/// it is unsent, whether the read was or not.
fn unwritten(read: Outcome) -> Outcome {
    match read {
        Outcome::Unavailable { why, .. } => unsent(why),
        other => other,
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
            unserved: false,
            rode: false,
        }
    }

    /// One container ask that arrived at `arrived`, answered: the reply
    /// that ends it. A stream's bytes went to `out` before it.
    fn ask(&mut self, ask: &Ask, arrived: i64, out: &mut dyn Write) -> Reply {
        self.unserved = false;
        let reply = match self.answer(ask, arrived, out) {
            Ok(End::Answer(item)) => Reply::Answer(item),
            // The host's diagnostic is dropped here: only the supervisor's
            // own cause rides.
            Ok(End::Outcome(outcome, _)) => Reply::Outcome(outcome, None),
            Err(Denied(outcome, cause)) => Reply::Outcome(outcome, cause),
        };
        match reply {
            Reply::Outcome(Outcome::Forbidden, None) if self.unserved => {
                Reply::Outcome(Outcome::Forbidden, Some(wire::Cause::NotServed))
            }
            reply => reply,
        }
    }

    fn answer(&mut self, ask: &Ask, arrived: i64, out: &mut dyn Write) -> Result<End, Denied> {
        let lent = decide(&self.edge.who, ask.port, &ask.method).map_err(|why| why.outcome())?;
        let call = args::retyped(ask.port, &ask.method, &ask.args)
            .map_err(|_| Outcome::Refused(Refusal::Invalid))?;
        // A write of a cycle: the method's own row is on a write port, not
        // its read port's.
        let write = crate::allow::row_of(ask.port, &ask.method)
            .is_some_and(|row| rules::writes_on(row.port));
        if write && rules::ruled(self.edge.who.scope()) {
            return self.ruled(ask, call, &lent, arrived);
        }
        if let (true, Who::Person(login)) = (write, &self.edge.who) {
            return self.persons(ask, call, &lent, login.as_str(), arrived);
        }
        let sent = match call {
            Call::Args(item) => item,
            // No session comes here today: a cycle's edit is its rules', a
            // person's is refused above, and no other opens this port. The
            // unit that serves a person's edit takes it from here.
            Call::EditAt { no, title, body } => {
                self.edit_at(ask.port, &lent, no, title.as_deref(), body.as_deref())?
            }
        };
        // What a planning turn and an App session write goes out under the
        // App's name as a cycle's does: masked, and held to nothing else.
        let sent = match write {
            true => rules::told(&ask.method, &sent, masked).map_err(rules::Why::outcome)?,
            false => sent,
        };
        if sent_len(&sent) > wire::FORGE_MAX {
            return Err(Outcome::Unread(Unread::TooLarge).into());
        }
        if ask.port == Port::Site {
            return Ok(self.ask_site(&ask.method, sent)?);
        }
        let handle = self.handle(ask.port, &lent)?;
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

    /// The arguments of a blueprint's edit at the revision read now, or how
    /// that read failed, the edit itself unsent.
    fn edit_at(
        &mut self,
        port: Port,
        lent: &Lent,
        no: BlueprintNo,
        title: Option<&str>,
        body: Option<&str>,
    ) -> Result<Item, Outcome> {
        let read = args::revision_read(no).map_err(|_| invalid())?;
        // A person's token serves the read on its own port alone.
        let on = match self.edge.who {
            Who::Person(_) => Port::Blueprints,
            _ => port,
        };
        let handle = self.handle(on, lent).map_err(unwritten)?;
        let read = self.call(on, "blueprint", handle, read, lent, None);
        let since = match read.map_err(unwritten)? {
            End::Answer(item) => args::revision_of(&item).map_err(unwritten)?,
            End::Outcome(outcome, _) => return Err(unwritten(outcome)),
        };
        args::edit_at(no, title, body, &since).map_err(|_| invalid())
    }

    /// A write of a person's session, held to what such a session may send
    /// ([`crate::person`]) before anything of it is, and its line left once
    /// it was sent.
    fn persons(
        &mut self,
        ask: &Ask,
        call: Call,
        lent: &Lent,
        login: &str,
        arrived: i64,
    ) -> Result<End, Denied> {
        // An issue's edit is not served to a person yet, by name and not
        // because the read before it happens to fail. The dispatcher takes
        // an edit in the person's name for the person's own, so on an issue
        // that carries tehas's ready or blocked label it changes what the
        // approval starts, and on a parked one it ends the hold. Before it
        // is served, settle that, and a label set between the read and the
        // edit.
        let Call::Args(item) = call else {
            return Err(Outcome::Refused(Refusal::Unsupported).into());
        };
        let own = self.edge.own.clone();
        if self.edge.read_only {
            own.held_back(&ask.method);
            return Err(Outcome::Refused(Refusal::ReadOnly).into());
        }
        match person::judged(&ask.method, &item) {
            None => return Err(Outcome::Refused(Refusal::Unsupported).into()),
            Some(Judged::Free) => {}
            Some(Judged::Comment(text)) => {
                if let Some(cause) = person::comment_refused(&text) {
                    return Err(cause.into());
                }
            }
            Some(Judged::Mark(mark)) => {
                let may = match person::may_mark(&mark) {
                    Ok(may) => may,
                    Err(name) => own.may_name(name, |mark| self.mark_name(mark))?,
                };
                if !may {
                    return Err(Cause::PersonMark.into());
                }
            }
        }
        if sent_len(&item) > wire::FORGE_MAX {
            return Err(Outcome::Unread(Unread::TooLarge).into());
        }
        let handle = self.handle(ask.port, lent)?;
        self.rode = false;
        if merges::is_merge(ask.port, &ask.method) {
            let until = rules::ends_by(arrived, now_secs());
            let (end, cause) = self.merge(ask, item.clone(), lent, until);
            if self.rode {
                own.sent(login, &ask.method, &item, &end);
            }
            return end.map_err(|outcome| Denied(outcome, cause));
        }
        let end = self.call(ask.port, &ask.method, handle, item.clone(), lent, None);
        if self.rode {
            own.sent(login, &ask.method, &item, &end);
        }
        Ok(end?)
    }

    /// A merge whose calls end by `until`, through the journal: recorded,
    /// sent, settled. The site's end of it is kept here, beside the journal,
    /// and is the answer wherever there is one; only where there is none was
    /// nothing sent, and then the cause says why. Whether a frame of the
    /// merge was written is left in `rode`.
    fn merge(
        &mut self,
        ask: &Ask,
        args: Item,
        lent: &Lent,
        until: i64,
    ) -> (Result<End, Outcome>, Option<Cause>) {
        self.rode = false;
        let Some(write) = merges::write_of(&args) else {
            return (Err(invalid()), None);
        };
        let by = merges::record_by(until, now_secs());
        let mut answered = None;
        let kept = match self.edge.merges.clone() {
            None => Kept::Unrecorded,
            Some(journal) => journal.merge(
                &write,
                by,
                Box::new(|| {
                    // The journal was late: its row would take the time of
                    // the send and the settle.
                    if Instant::now() > by {
                        return Err(unsent(Passing::Timeout));
                    }
                    // From here a failure is the call's own, never "not
                    // recorded".
                    let got = self.send_merge(ask, args, lent);
                    let told = merges::receipt(&got, self.rode);
                    answered = Some(got);
                    told
                }),
            ),
        };
        match answered {
            Some(got) => (got, None),
            None => {
                let (outcome, cause) = kept.refused();
                (Err(outcome), Some(cause))
            }
        }
    }

    /// That the head branch of the change a merge names is the one of the
    /// cycle's issue, in this project, asked of the site right before: the
    /// number says who opened the change, not whose work it merges. A read
    /// that does not name the change says no branch, so it refuses, and so does
    /// one that does not read; one that failed ends the merge as it did, unsent.
    fn own_branch(&mut self, issue: u64, args: &Item) -> Result<(), Denied> {
        const NOT: rules::Why = rules::Why::MergeOwn;
        let Some(tehas_ports::Write::MergeAs { no, .. }) = merges::write_of(args) else {
            return Err(rules::Why::Unread.into());
        };
        // `Unread` would tell of a merge that may have been made.
        let failed = |why| match why {
            Outcome::Unread(_) => Denied::from(NOT),
            why => unwritten(why).into(),
        };
        let lent = choose(&self.edge.who, Port::CodeHost);
        // One number of the listing, without its text: a whole change may be
        // more than a frame holds.
        let filter = ChangeFilter {
            states: ChangeStates::All,
            numbers: vec![no],
            ..ChangeFilter::default()
        };
        let ask = encode(&(&filter, tehas_ports::ALL_MAX)).map_err(|_| NOT)?;
        let got = self
            .handle(Port::CodeHost, &lent)
            .and_then(|on| self.call(Port::CodeHost, "changes", on, ask, &lent, None));
        let item = match got {
            Ok(End::Answer(item)) => item,
            Ok(End::Outcome(why, _)) | Err(why) => return Err(failed(why)),
        };
        type Listed = Got<tehas_ports::Whole<ChangeDigest>>;
        let found = match tehas_adapter_api::typed::decode::<Listed>(&item) {
            Ok(Ok(found)) => found,
            Ok(Err(why)) => return Err(failed(why)),
            Err(_) => return Err(NOT.into()),
        };
        match found.items() {
            [one]
                if one.no == no
                    && !one.from_fork
                    && rules::branch_of_cycle(issue, one.head.as_str()) =>
            {
                Ok(())
            }
            _ => Err(NOT.into()),
        }
    }

    /// The merge's one call, its handle opened again where the journal took
    /// so long that the host connection went.
    fn send_merge(&mut self, ask: &Ask, args: Item, lent: &Lent) -> Result<End, Outcome> {
        let until = self.until.replace(merges::send_by(now_secs()));
        let got = match self.handle(ask.port, lent) {
            Ok(handle) => {
                self.rode = false;
                self.call(ask.port, &ask.method, handle, args, lent, None)
            }
            Err(outcome) => {
                self.rode = false;
                Err(outcome)
            }
        };
        self.until = until;
        got
    }

    /// The name the instance gives `mark`, as its adapter spells it: asked
    /// with no credential, and nothing is sent to the code host for it.
    fn mark_name(&mut self, mark: &Mark) -> Result<String, Outcome> {
        let args = encode(&(mark,)).map_err(|_| invalid())?;
        match self.ask_site("mark-name", args).map_err(unwritten)? {
            // An adapter that cannot name the approval names nothing: no
            // label is judged on that.
            End::Answer(Item::Text(name))
                if name.trim().is_empty() && *mark == Mark::Act(Act::Approve) =>
            {
                Err(unsent(Passing::Unreachable))
            }
            End::Answer(Item::Text(name)) => Ok(name),
            End::Outcome(outcome, _) => Err(unwritten(outcome)),
            _ => Err(unsent(Passing::Unreachable)),
        }
    }

    /// A question to the site itself, which has no handle: asked with no
    /// credential and no scope, for nothing of it leaves the host.
    fn ask_site(&mut self, method: &str, args: Item) -> Result<End, Outcome> {
        let deadline = Some(At::new(now_secs().saturating_add(SITE_BOUND)));
        let members = vec![("args".to_string(), args)];
        let bound = StreamBound {
            max_bytes: 0,
            into: None,
        };
        let got = self.conn()?.stream(
            Port::Site,
            method,
            members,
            (None, deadline),
            &mut |_| None,
            Some(bound),
        );
        if let Some(live) = self.conn.as_mut() {
            live.last = Instant::now();
        }
        got.map(|(end, _)| end).map_err(|why| self.turned_away(why))
    }

    /// A cycle's write, held to its rules: planned, then, with the cycle's
    /// state held, admitted, counted and made.
    fn ruled(&mut self, ask: &Ask, call: Call, lent: &Lent, arrived: i64) -> Result<End, Denied> {
        let held = self.edge.rules.clone().ok_or(Outcome::Forbidden)?;
        // Not even its handle is opened under the grant.
        if held.read_only() && merges::is_merge(ask.port, &ask.method) {
            return Err(rules::Why::ReadOnly.into());
        }
        let until = rules::ends_by(arrived, now_secs());
        let planned = match (ask.port, call) {
            (Port::BlueprintWrites, call) => {
                Ok(rules::plan_blueprint(&ask.method, &call).map_err(rules::Why::outcome)?)
            }
            (_, Call::Args(item)) => {
                Err(rules::told(&ask.method, &item, posted).map_err(rules::Why::outcome)?)
            }
            (_, Call::EditAt { .. }) => return Err(invalid().into()),
        };
        let op = planned.as_ref().map_or(rules::Op::Other, rules::Write::op);
        let mut state = held.hold()?;
        // Before the handle: a merge that is not allowed asks the host nothing.
        if let Err(item) = &planned {
            if merges::is_merge(ask.port, &ask.method) {
                held.may_merge(&state, item)?;
            }
        }
        // Opened once the state is held: a wait for it leaves no handle
        // on a host connection gone quiet.
        let handle = self.handle(ask.port, lent)?;
        if let Err(why) = state.admit(op, held.read_only(), until, now_secs()) {
            if let (rules::Why::ReadOnly, "open-change", Err(item)) =
                (why, ask.method.as_str(), &planned)
            {
                self.edge.own.would_open(state.own, item);
            }
            return Err(why.into());
        }
        self.until = Some(until);
        if let (true, Err(item)) = (merges::is_merge(ask.port, &ask.method), &planned) {
            // It leaves the row a second: a slow read ends as a read.
            self.until = Some(until - rules::LEAST - 1);
            let own = self.own_branch(state.own, item);
            self.until = Some(until);
            if let Err(denied) = own {
                self.until = None;
                // The limit is of writes, and the read is asked without one:
                // a site out of reach takes none of them.
                if self.unserved || matches!(denied.0, Outcome::Unavailable { .. }) {
                    state.uncount();
                }
                return Err(denied);
            }
        }
        let mut cause = None;
        let end = match planned {
            Ok(write) => {
                let mut up = Upward {
                    up: self,
                    handle,
                    lent,
                };
                let made = rules::make(&mut up, &write, &mut state, now_secs());
                match made.failed() {
                    // Any other failure stays what it is: a write the site
                    // may have taken, or one an earlier open holds.
                    Some(Outcome::Forbidden) if self.unserved => Err(Outcome::Forbidden),
                    _ => made.item().map(End::Answer).ok_or_else(unread),
                }
            }
            Err(item) if merges::is_merge(ask.port, &ask.method) => {
                let (end, why) = self.merge(ask, item, lent, until);
                cause = why;
                end
            }
            Err(item) => self.call(ask.port, &ask.method, handle, item, lent, None),
        };
        self.until = None;
        // The upstream does not know the write's word, so none was made:
        // it is not one of the cycle's count, which the relay shares.
        let refused = matches!(
            end,
            Ok(End::Outcome(Outcome::Forbidden, _)) | Err(Outcome::Forbidden)
        );
        if self.unserved && refused {
            state.uncount();
        }
        if (ask.port, ask.method.as_str()) == (Port::CodeHostWrites, "open-change") {
            if let Ok(End::Answer(item)) = &end {
                type Opened = Got<tehas_ports::Posted<tehas_ports::ChangeNo>>;
                if let Ok(Ok(opened)) = tehas_adapter_api::typed::decode::<Opened>(item) {
                    state.changes.insert(opened.id.get());
                    self.edge.own.opened(state.own, opened.id.get());
                }
            }
        }
        end.map_err(|outcome| Denied(outcome, cause))
    }

    /// The live connection, made anew where there is none, the last
    /// broke or it was quiet past [`HOLD`]; a new one holds no handle of
    /// the old, and each is opened again on it as its call comes. Where
    /// the supervisor holds all it may already ([`Held`]) the call is
    /// answered unsent.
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
            if self.edge.socket != rides(&self.edge.who) {
                return Err(unsent(Passing::Unreachable));
            }
            let place = self
                .edge
                .held
                .take(&self.edge.who)
                .ok_or_else(|| unsent(Passing::Unreachable))?;
            // The container reads one frame, so a longer answer is cut by the
            // host, in its own word.
            let conn = Connection::connect(&self.edge.sock_dir, self.edge.socket)
                .map_err(|_| unsent(Passing::Unreachable))?
                .within_a_frame();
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

    /// The handle on `port` this connection opened as the lend's actor, opened
    /// now where it has none, with the lend's token: a cycle's merge and its
    /// other writes share none.
    fn handle(&mut self, port: Port, lent: &Lent) -> Result<u64, Outcome> {
        self.conn()?;
        let mut own = self.handles.iter();
        if let Some((_, _, n)) = own.find(|(p, by, _)| *p == port && *by == lent.by) {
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
        let opened = self.ride(port, "open", args, lent, None);
        match opened.map_err(|why| self.turned_away(why))? {
            End::Answer(Item::Int(n)) if n >= 0 => {
                let n = u64::try_from(n).map_err(|_| unread())?;
                self.handles.push((port, lent.by.clone(), n));
                Ok(n)
            }
            End::Answer(_) => Err(unread()),
            End::Outcome(outcome, _) => Err(outcome),
        }
    }

    /// How the first frame of a host connection ended: a connection closed
    /// before a byte came back is one the host did not take, as one does whose
    /// places are all taken. That frame asked for a handle or an address, so
    /// nothing was sent to the code host, and the end says so.
    fn turned_away(&self, why: Outcome) -> Outcome {
        let heard = self.conn.as_ref().is_some_and(|live| live.conn.heard());
        match why {
            Outcome::Unavailable {
                why: Passing::Broken,
                ..
            } if !heard => unsent(Passing::Unreachable),
            why => why,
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
            let confirmed = self.confirm();
            // What went for the pin is not the write.
            self.rode = false;
            confirmed?;
            if self.generation != on || self.conn.is_none() {
                // The connection the handle was opened on is gone: the
                // new one holds no handle of it, and the write is not sent.
                return Err(Outcome::Unavailable {
                    why: Passing::Broken,
                    sent: Sent::No,
                });
            }
        }
        self.rode = false;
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
    /// same source for the token of this call alone. On the upstream path
    /// the lender's scope word goes in place of the token. A call that is
    /// lent nothing sends nothing, so it carries none of these but the
    /// deadline, and the lender is not asked: a token or an address asked
    /// for it could cost a request.
    fn ride(
        &mut self,
        port: Port,
        method: &str,
        mut members: Vec<(String, Item)>,
        lent: &Lent,
        bound: Option<StreamBound<'_>>,
    ) -> Result<End, Outcome> {
        let lender = self.edge.lender.clone();
        let from = lent.from;
        let mut stamped = None;
        if from.is_some() {
            members.extend(stamp_args(lender.resolved()));
            stamped = lender.stamped(&lent.by);
            let scope = stamped.or_else(|| scope_of(&lent.by));
            if let Some(word) = scope.and_then(scope_word) {
                members.push(("scope".to_string(), Item::Text(word.to_string())));
            }
        }
        let mut current = None;
        if from == Some(Source::Person) {
            let person = lender.person().ok_or(Outcome::SignedOut)?;
            if person.token.secret.expose().len() > SECRET_MAX {
                return Err(Outcome::SignedOut);
            }
            let id = self.next_id();
            members.push((
                "person".to_string(),
                person_item(id, &person.token, &person.who),
            ));
        } else if let (Some(from), None) = (from, stamped) {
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
            let token = lender.token(from?)?;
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
        self.rode = true;
        let got = live
            .conn
            .stream(port, method, members, (None, deadline), &mut renew, bound)
            .map(|(end, _)| end);
        // Stamped when the answer ends, as the site stamps its link.
        live.last = Instant::now();
        if let Ok(End::Outcome(Outcome::Forbidden, Some(cause))) = &got {
            self.unserved |= *cause == words::Cause::ScopeNotServed.to_string();
        }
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
                for (port, _, handle) in self.handles.drain(..) {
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
