//! The connections: 16 that wait at the socket of the part on the host
//! (`tehas_core::read_front`), and a thread for each client that has come.
//! Every read and write has the time that is left, whatever the client does.

use super::places::Places;
use super::refusal::Refusal;
use super::respond::{respond, Answer, Factory};
use super::tls::Certificate;
use crate::http::{write_time, IO_TIMEOUT, MAX_HEAD};
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustls::{ServerConnection, StreamOwned};
use std::collections::HashMap;
use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tehas_core::read_access::Seen;
use tehas_core::read_front::{Caller, GONE_AFTER, LINE, SPARES};
use tehas_core::time::now;

/// From the connection to a good key, the answer to a refused one included.
const TO_A_KEY: Duration = Duration::from_secs(5);
/// The part on the host writes its line in one piece.
const FOR_THE_LINE: Duration = Duration::from_secs(1);
/// How long apart the socket is tried when it is away.
const APART: Duration = Duration::from_millis(100);

pub struct Server {
    factory: Factory,
    certificate: Certificate,
    table: Mutex<Table>,
    to_a_key: Duration,
    to_send: Duration,
}

/// The places, and the connection of each.
#[derive(Default)]
struct Table {
    places: Places,
    open: HashMap<u64, Arc<UnixStream>>,
}

/// A place, given back when its thread ends, a panic included.
struct Seat {
    server: Arc<Server>,
    ticket: u64,
}

impl Drop for Seat {
    fn drop(&mut self) {
        let mut table = self.server.table();
        table.places.leave(self.ticket);
        table.open.remove(&self.ticket);
    }
}

impl Server {
    pub fn new(factory: Factory, certificate: Certificate) -> Server {
        Server {
            factory,
            certificate,
            table: Mutex::default(),
            to_a_key: TO_A_KEY,
            to_send: IO_TIMEOUT,
        }
    }

    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Serves until the socket at `front` has been away for [`GONE_AFTER`].
    pub fn run(self: Arc<Server>, front: &Path) {
        let mut waiting: Vec<UnixStream> = Vec::with_capacity(SPARES);
        let mut away: Option<Instant> = None;
        loop {
            while waiting.len() < SPARES {
                match UnixStream::connect(front) {
                    Ok(stream) => {
                        waiting.push(stream);
                        away = None;
                    }
                    Err(_) => {
                        away.get_or_insert_with(Instant::now);
                        break;
                    }
                }
            }
            if away.is_some_and(|since| since.elapsed() >= GONE_AFTER) {
                return;
            }
            let Some(at) = spoken(&waiting, away.is_some()) else {
                continue;
            };
            // The oldest first, so no client waits behind those after it.
            let come = waiting.remove(at);
            // First a new one in its place, then room for the client.
            if let Ok(stream) = UnixStream::connect(front) {
                waiting.push(stream);
            }
            if !self.take(come) {
                // The part on the host has closed it. That is no reason to
                // connect without a pause.
                std::thread::sleep(APART);
            }
        }
    }

    /// Starts the thread of a client. False when none has come.
    fn take(self: &Arc<Server>, stream: UnixStream) -> bool {
        let until = Instant::now() + self.to_a_key;
        let mut line = [0; LINE];
        let read = Timed {
            stream: &stream,
            until: Instant::now() + FOR_THE_LINE,
        }
        .read_exact(&mut line);
        let Some(caller) = read.ok().and_then(|()| Caller::read(&line).ok()) else {
            return false;
        };
        let stream = Arc::new(stream);
        let ticket = {
            let mut table = self.table();
            let (ticket, out) = table.places.enter(caller.network());
            if let Some(out) = out.and_then(|out| table.open.remove(&out)) {
                let _ = out.shutdown(Shutdown::Both);
            }
            table.open.insert(ticket, Arc::clone(&stream));
            ticket
        };
        let seat = Seat {
            server: Arc::clone(self),
            ticket,
        };
        // A thread that cannot start drops its closure, and the seat with it.
        let _ = std::thread::Builder::new().spawn(move || {
            let _ = seat.server.exchange(&stream, seat.ticket, until);
        });
        true
    }

    /// One request and its answer. An error is a client that has not kept to
    /// TLS, to HTTP's head or to the time: it is closed with no answer.
    fn exchange(&self, stream: &UnixStream, ticket: u64, until: Instant) -> io::Result<()> {
        let mut seen = None;
        let done = self.answered(stream, ticket, until, &mut seen);
        match seen {
            Some((seen, since)) => self.factory.access.add(seen, since.elapsed()),
            None => self.factory.access.closed(),
        }
        done
    }

    /// [`Server::exchange`]. `seen` is what the access log says of the request
    /// and when it was there, once there is an answer to it.
    fn answered(
        &self,
        stream: &UnixStream,
        ticket: u64,
        until: Instant,
        seen: &mut Option<(Seen, Instant)>,
    ) -> io::Result<()> {
        let tls = ServerConnection::new(self.certificate.now()).map_err(io::Error::other)?;
        let mut tls = StreamOwned::new(tls, Timed { stream, until });
        let head = read_head(&mut tls)?;
        let since = Instant::now();
        // Not before: a key may end while its request is on its way.
        let at = now();
        let (mut answer, place) = match head {
            Some(head) => respond(&self.factory, &head, at, |id| {
                self.table().places.admit(ticket, id)
            }),
            None => (Answer::from(Refusal::HeadTooLarge), None),
        };
        *seen = Some((std::mem::take(&mut answer.seen), since));
        let (bytes, held) = answer.bytes(at);
        // Only a good key gives more time.
        if place.is_some() {
            tls.sock.until = Instant::now() + write_time(self.to_send, bytes.len());
        }
        tls.write_all(&bytes)?;
        tls.conn.send_close_notify();
        tls.flush()?;
        // All is sent: a client that is slow to end holds no memory.
        drop((bytes, held));
        // This end is done. The client has the time that is left to take it
        // all: closed whole now, a slow one would lose the rest.
        stream.shutdown(Shutdown::Write)?;
        let mut rest = [0; 4096];
        while tls.sock.read(&mut rest)? > 0 {}
        Ok(())
    }
}

/// The first of `waiting` with something to read or closed by the other end.
/// None after a while, a short one when the socket is away.
fn spoken(waiting: &[UnixStream], is_away: bool) -> Option<usize> {
    let mut fds: Vec<PollFd> = waiting
        .iter()
        .map(|s| PollFd::new(s, PollFlags::IN))
        .collect();
    let longest = if is_away { APART } else { GONE_AFTER };
    let longest = Timespec {
        tv_sec: longest.as_secs() as i64,
        tv_nsec: longest.subsec_nanos().into(),
    };
    if poll(&mut fds, Some(&longest)).is_err() {
        std::thread::sleep(APART);
    }
    fds.iter().position(|fd| !fd.revents().is_empty())
}

/// The head up to its blank line, without it. None for one that is too long.
/// What comes after it is no part of the request: one with a body is refused
/// by its head.
fn read_head(from: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0; 2048];
    loop {
        let read = from.read(&mut chunk)?;
        if read == 0 {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        // The blank line may have begun with the last bytes of before.
        let start = head.len().saturating_sub(3);
        head.extend_from_slice(&chunk[..read]);
        let end = head[start..].windows(4).position(|w| w == b"\r\n\r\n");
        // Without an end the last three bytes may be the first of it.
        let len = end.map_or(head.len().saturating_sub(3), |end| start + end);
        if len > MAX_HEAD {
            return Ok(None);
        }
        if end.is_some() {
            head.truncate(len);
            return Ok(Some(head));
        }
    }
}

/// The connection with an end in time for all that is read and written.
struct Timed<'a> {
    stream: &'a UnixStream,
    until: Instant,
}

impl Timed<'_> {
    fn left(&self) -> io::Result<Option<Duration>> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        Ok(Some(left))
    }
}

/// The kernel says of a time that is over that it would block.
fn over(e: io::Error) -> io::Error {
    match e.kind() {
        ErrorKind::WouldBlock => ErrorKind::TimedOut.into(),
        _ => e,
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(self.left()?)?;
        self.stream.read(buf).map_err(over)
    }
}

impl Write for Timed<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(self.left()?)?;
        self.stream.write(buf).map_err(over)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
