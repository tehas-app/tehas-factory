//! The tokens core lends the adapter host with each port call (spec
//! 10.4): a handle with its expiry, carried in the call's frame as
//! `token`, live while its call is, renewed only inside that call over the
//! caller's own connection, and dropped when the call ends. A later call
//! never uses it.
//!
//! The desk is one served connection's: it holds the connection's frames
//! each way, so the renewal question rides the call's own connection and
//! no other, and the handle of the call in flight, which only the thread
//! serving that call may take. Outside a call it has no token and asks
//! nothing. Every doubt is no token: the gate then sends nothing that
//! needs one (10.7).

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::ThreadId;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tehas_ports::{At, Secret, Token};

use crate::caller::ANSWER_WAIT;
use crate::frame::{self, Body, Calls, Connection as Direction, Frame, Item, Kind};
use crate::http::wire::Keys;

/// One served connection's token desk: the gate's keys while a call of
/// the connection is in flight, and nothing outside one.
#[derive(Clone)]
pub struct Desk {
    inner: Arc<Inner>,
}

struct Inner {
    /// A token with less than this left is renewed before it is given.
    renew: Duration,
    live: Mutex<Option<Live>>,
    line: Mutex<Option<Line>>,
}

/// The handle of the call in flight.
struct Live {
    call: u64,
    id: u64,
    token: Token,
    /// The thread serving the call: the only one the handle is given to.
    thread: ThreadId,
}

/// One connection's frames each way.
pub(crate) struct Line {
    stream: UnixStream,
    out: Direction,
    in_bound: Direction,
    calls: Calls,
    /// A renewal left the connection out of step: it is closed after the
    /// call.
    broken: bool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// A handle as a frame carries it: its id, the token's secret and its
/// expiry. The caller writes it with the call and in a renewal's answer.
pub(crate) fn handle_item(id: u64, token: &Token) -> Item {
    Item::Map(vec![
        ("id".to_string(), Item::Int(i64::try_from(id).unwrap_or(-1))),
        (
            "secret".to_string(),
            Item::Text(token.secret.expose().to_string()),
        ),
        ("until".to_string(), Item::Int(token.until.secs())),
    ])
}

/// The handle `item` carries, or None where any part of it does not read.
pub(crate) fn handle_of(item: &Item) -> Option<(u64, Token)> {
    let id = u64::try_from(item.get("id")?.int()?).ok()?;
    let secret = item.get("secret")?.text()?;
    let until = item.get("until")?.int()?;
    (!secret.is_empty()).then(|| (id, Token::new(Secret::new(secret), At::new(until))))
}

impl Line {
    /// One frame in, waiting no longer than `wait` for its first byte.
    pub(crate) fn recv(&mut self, wait: Duration) -> Option<Frame> {
        self.stream.set_read_timeout(Some(wait)).ok()?;
        let mut head = [0u8; 4];
        self.stream.read_exact(&mut head).ok()?;
        let len = u32::from_be_bytes(head) as usize;
        if len > frame::MAX_FRAME {
            return None;
        }
        let mut buffer = vec![0u8; 4 + len];
        buffer[..4].copy_from_slice(&head);
        self.stream.read_exact(&mut buffer[4..]).ok()?;
        let frame = frame::decode(&buffer).ok()?;
        self.in_bound.take(&frame, &mut self.calls).ok()?;
        Some(frame)
    }

    pub(crate) fn send(&mut self, kind: Kind, call: u64, body: Body) -> Option<()> {
        let frame = Frame {
            v: frame::PROTOCOL_V,
            seq: self.out.next_seq(),
            call,
            kind,
            body,
        };
        self.out.take(&frame, &mut self.calls).ok()?;
        self.stream.write_all(&frame::encode(&frame)).ok()
    }

    /// The bytes of a stream as `chunk` frames, each within the profile's
    /// bound, waiting for the caller's `ack` when the credit is spent.
    pub(crate) fn stream(&mut self, call: u64, bytes: &[u8]) -> Option<()> {
        for chunk in bytes.chunks(frame::MAX_CHUNK) {
            while self.out.send_chunk(chunk.len()).is_err() {
                self.acked(call)?;
            }
            self.send(Kind::Chunk, call, Body::bytes(chunk.to_vec()))?;
        }
        // The last credit is owed before the end: every chunk is acked.
        while self.out.unacked() > 0 {
            self.acked(call)?;
        }
        Some(())
    }

    fn acked(&mut self, call: u64) -> Option<()> {
        let ack = self.recv(ANSWER_WAIT)?;
        if ack.kind != Kind::Ack || ack.call != call {
            return None;
        }
        self.out.ack();
        Some(())
    }

    /// The caller's fresh handle for the handle `id` of call `call`, asked
    /// on this connection: None where the caller refuses. An answer that
    /// is not the call's own callback leaves the connection out of step.
    fn renew(&mut self, call: u64, id: u64) -> Option<(u64, Token)> {
        let ask = Body::map(vec![
            ("why".to_string(), Item::Text("token".to_string())),
            ("id".to_string(), Item::Int(i64::try_from(id).ok()?)),
        ]);
        let answer = self
            .send(Kind::Callback, call, ask)
            .and_then(|()| self.recv(ANSWER_WAIT))
            .filter(|f| f.kind == Kind::Callback && f.call == call);
        let Some(answer) = answer else {
            self.broken = true;
            return None;
        };
        handle_of(&answer.body.item_of())
    }
}

impl Desk {
    /// The desk of one connection, renewing a token with less than
    /// `renew` left.
    pub fn new(renew: Duration) -> Desk {
        Desk {
            inner: Arc::new(Inner {
                renew,
                live: Mutex::new(None),
                line: Mutex::new(None),
            }),
        }
    }

    /// The connection this desk serves, from its first frame.
    pub(crate) fn attach(&self, stream: UnixStream) {
        *lock(&self.inner.line) = Some(Line {
            stream,
            out: Direction::new(),
            in_bound: Direction::new(),
            calls: Calls::new(),
            broken: false,
        });
    }

    /// The connection is over: its line is closed here.
    pub(crate) fn detach(&self) {
        *lock(&self.inner.line) = None;
    }

    /// `f` over the connection's line; None where none is attached.
    pub(crate) fn line<R>(&self, f: impl FnOnce(&mut Line) -> Option<R>) -> Option<R> {
        lock(&self.inner.line).as_mut().and_then(f)
    }

    /// Whether a renewal left the connection out of step.
    pub(crate) fn broken(&self) -> bool {
        lock(&self.inner.line).as_ref().is_some_and(|l| l.broken)
    }

    /// Call `call` is in flight on this thread, with the handle it lent.
    pub(crate) fn open(&self, call: u64, lent: Option<(u64, Token)>) {
        *lock(&self.inner.live) = lent.map(|(id, token)| Live {
            call,
            id,
            token,
            thread: std::thread::current().id(),
        });
    }

    /// The call in flight ended: its handle is dropped.
    pub(crate) fn close(&self) {
        *lock(&self.inner.live) = None;
    }
}

impl Keys for Desk {
    /// The token of the call in flight, renewed over its own connection
    /// first when less than the renewal time is left. None outside a call,
    /// on another thread than the call's, and where the renewal is refused
    /// or the token it brings has expired: the gate then sends nothing.
    fn factory(&mut self, _call: &str, _by: std::time::Instant) -> Option<Token> {
        let mut live = lock(&self.inner.live);
        let l = live.as_mut()?;
        if l.thread != std::thread::current().id() {
            return None;
        }
        let renew = i64::try_from(self.inner.renew.as_secs()).unwrap_or(i64::MAX);
        let now = now_secs();
        if l.token.until.secs().saturating_sub(now) >= renew {
            return Some(l.token.clone());
        }
        let (call, id) = (l.call, l.id);
        let fresh = self
            .line(|line| line.renew(call, id))
            .filter(|(_, token)| token.until.secs() > now);
        let Some((id, token)) = fresh else {
            // Refused, or no better than gone: the handle goes with it.
            *live = None;
            return None;
        };
        l.id = id;
        l.token = token.clone();
        Some(token)
    }

    fn secret_in(&self, bytes: &[u8]) -> bool {
        lock(&self.inner.live).as_ref().is_some_and(|l| {
            let secret = l.token.secret.expose().as_bytes();
            !secret.is_empty() && bytes.windows(secret.len()).any(|w| w == secret)
        })
    }
}
