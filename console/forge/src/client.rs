//! The client of forge.sock: one connection for a run, the frames of its
//! calls in order, and the reply to each. The one place that connects.
//!
//! A call goes out as `wire::encode` writes it and its end comes back
//! through `wire::read_reply`. What does not come whole, or does not read
//! as the method's own type, is no answer.

use std::io::{self, ErrorKind, Read, Write};
use std::marker::PhantomData;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::Serialize;
use tehas_adapter_api::typed::{decode, encode};
use tehas_forge_supervise::wire::{self, Reply, FORGE_MAX};
use tehas_ports::{Got, Outcome, Passing, Sent};

use crate::exit::{End, Form, Kind, NoForge};
use crate::limit::within;
use crate::words::Call;

/// A call ready to send, and the type its answer is read as.
pub struct Ask<T> {
    pub call: Call,
    frame: Vec<u8>,
    /// Whether the port answers `T` itself, with no outcome of its own.
    bare: bool,
    answer: PhantomData<T>,
}

impl<T> Ask<T> {
    /// `call` with `args`, the tuple the supervisor reads for its method.
    /// The error says why no frame holds them.
    pub fn new(call: Call, args: &impl Serialize) -> Result<Ask<T>, String> {
        let frame = wire::encode(&wire::Ask {
            port: call.port,
            method: call.method.to_string(),
            args: encode(args)?,
        });
        let len = frame.len().saturating_sub(4);
        if len > FORGE_MAX {
            return Err(too_large(len));
        }
        Ok(Ask {
            call,
            frame,
            bare: false,
            answer: PhantomData,
        })
    }

    /// The same of a method that answers `T` and no outcome of its own.
    pub fn bare(self) -> Ask<T> {
        Ask { bare: true, ..self }
    }
}

/// Why a call of at least `len` bytes is not sent.
pub fn too_large(len: usize) -> String {
    format!("the input is too large: {len} bytes or more, and a call takes {FORGE_MAX}")
}

/// How long a run asks its reads again where the host is out of reach or its
/// places are all taken: the cycles of an instance share a few of them.
pub const AGAIN: Duration = Duration::from_secs(20);

/// The first pause before a read is asked again, and the longest.
const PAUSE: Duration = Duration::from_millis(100);
const PAUSE_MOST: Duration = Duration::from_secs(2);

/// The connection of one run.
pub struct Client {
    stream: UnixStream,
    wait: Duration,
    made: Instant,
    /// The end of the run's time for [`AGAIN`], from the first read that was
    /// not sent, and the next pause.
    again: Option<Instant>,
    pause: Duration,
}

impl Client {
    /// Connects to `socket`, to wait at most `wait` for that and for each
    /// frame. A connection that comes too late is closed with nothing sent:
    /// the thread that waits for it holds no frame.
    pub fn connect(socket: &Path, wait: Duration) -> Result<Client, End> {
        let socket = socket.to_path_buf();
        let at = socket.clone();
        match within(wait, move || UnixStream::connect(at)) {
            Some(Ok(stream)) => Ok(Client {
                stream,
                wait,
                made: Instant::now(),
                again: None,
                pause: PAUSE,
            }),
            None => Err(End::NotConnected { socket }),
            // No thread to wait with, or no room in the queue.
            Some(Err(why)) if why.kind() == ErrorKind::WouldBlock => {
                Err(End::NotConnected { socket })
            }
            Some(Err(why)) => Err(End::NoForge {
                why: match why.kind() {
                    ErrorKind::NotFound | ErrorKind::NotADirectory => NoForge::Missing,
                    ErrorKind::PermissionDenied => NoForge::NoRight,
                    _ => NoForge::Silent,
                },
                socket,
            }),
        }
    }

    /// The answer of one call, or how else it ended.
    pub fn ask<T: DeserializeOwned>(&mut self, ask: &Ask<T>) -> Result<T, End> {
        loop {
            match self.end(ask, None) {
                Err(end) if self.waits(ask.call.kind(), &end) => {}
                end => return end,
            }
        }
    }

    /// Whether the call that ended so is asked again, once a pause has passed:
    /// a read whose answer says that nothing was sent because the host could
    /// not be reached, within the run's time. A write never is: the same answer
    /// may come after it was counted and its row was made.
    fn waits(&mut self, kind: Kind, end: &End) -> bool {
        let unreached = End::Outcome {
            outcome: Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            },
            cause: None,
            form: Form::Frame,
        };
        if kind != Kind::Read || *end != unreached {
            return false;
        }
        let now = Instant::now();
        let by = *self.again.get_or_insert(now + AGAIN.min(self.wait));
        // A part of the pause that differs from run to run, so that lines
        // which were turned away at once do not come back at once.
        let spread = self.pause * (self.made.elapsed().subsec_nanos() % 100) / 100;
        let pause = self.pause + spread;
        if now + pause >= by {
            return false;
        }
        sleep(pause);
        self.pause = (self.pause * 2).min(PAUSE_MOST);
        true
    }

    /// What one call streams, at most `most` bytes, once it ended well: of a
    /// stream that broke off or was too long there is nothing.
    pub fn stream(&mut self, ask: &Ask<()>, most: usize) -> Result<Vec<u8>, End> {
        loop {
            let mut bytes = Vec::new();
            match self.end(ask, Some((&mut bytes, most))) {
                Ok(()) => return Ok(bytes),
                Err(end) if self.waits(ask.call.kind(), &end) => {}
                Err(end) => return Err(end),
            }
        }
    }

    fn end<T: DeserializeOwned>(
        &mut self,
        ask: &Ask<T>,
        mut into: Option<(&mut Vec<u8>, usize)>,
    ) -> Result<T, End> {
        let mut timed = Timed::new(&self.stream, self.wait);
        if timed.write_all(&ask.frame).is_err() {
            return Err(timed.failed(ask.call.kind()));
        }
        let (reply, timed) = loop {
            let mut timed = Timed::new(&self.stream, self.wait);
            match (wire::read_reply(&mut timed), &mut into) {
                (Ok(Reply::Chunk(part)), Some((bytes, most)))
                    if part.len() <= most.saturating_sub(bytes.len()) =>
                {
                    bytes.extend_from_slice(&part);
                }
                (reply, _) => break (reply, timed),
            }
        };
        match reply {
            Ok(Reply::Answer(item)) => {
                let read = match ask.bare {
                    true => decode::<T>(&item).map(Ok),
                    false => decode::<Got<T>>(&item),
                };
                match read {
                    Ok(got) => got.map_err(|outcome| End::Outcome {
                        outcome,
                        cause: None,
                        form: Form::Typed,
                    }),
                    Err(_) => Err(End::NoReply),
                }
            }
            Ok(Reply::Outcome(outcome, cause)) => Err(End::Outcome {
                outcome,
                cause,
                form: Form::Frame,
            }),
            // More than was asked for, or of a call that has no stream.
            Ok(Reply::Chunk(_)) => Err(End::NoReply),
            Err(_) => Err(timed.failed(ask.call.kind())),
        }
    }
}

/// The stream until a time, which one frame has to pass whole by.
struct Timed<'a> {
    stream: &'a UnixStream,
    by: Instant,
    late: bool,
}

impl<'a> Timed<'a> {
    fn new(stream: &'a UnixStream, wait: Duration) -> Timed<'a> {
        Timed {
            stream,
            by: Instant::now() + wait,
            late: false,
        }
    }

    fn left(&mut self) -> io::Result<Duration> {
        let left = self.by.saturating_duration_since(Instant::now());
        self.late |= left.is_zero();
        if self.late {
            return Err(ErrorKind::TimedOut.into());
        }
        Ok(left)
    }

    fn seen(&mut self, moved: io::Result<usize>) -> io::Result<usize> {
        if let Err(why) = &moved {
            self.late |= matches!(why.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut);
        }
        moved
    }

    /// How a call of `kind` ended whose frame did not pass whole. A read
    /// that ran out of time may be asked again; a write may be made.
    fn failed(&self, kind: Kind) -> End {
        if !self.late {
            return End::NoReply;
        }
        End::Outcome {
            outcome: Outcome::Unavailable {
                why: Passing::Timeout,
                sent: match kind {
                    Kind::Read => Sent::No,
                    Kind::Write | Kind::Unlisted => Sent::Maybe,
                },
            },
            cause: None,
            form: Form::Frame,
        }
    }
}

impl Read for Timed<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.left()?;
        self.stream.set_read_timeout(Some(left))?;
        let mut stream = self.stream;
        let moved = stream.read(buf);
        self.seen(moved)
    }
}

impl Write for Timed<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let left = self.left()?;
        self.stream.set_write_timeout(Some(left))?;
        let mut stream = self.stream;
        let moved = stream.write(buf);
        self.seen(moved)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
