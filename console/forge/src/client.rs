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

/// The connection of one run.
pub struct Client {
    stream: UnixStream,
    wait: Duration,
}

impl Client {
    /// Connects to `socket`, to wait at most `wait` for that and for each
    /// frame. A connection that comes too late is closed with nothing sent:
    /// the thread that waits for it holds no frame.
    pub fn connect(socket: &Path, wait: Duration) -> Result<Client, End> {
        let socket = socket.to_path_buf();
        let at = socket.clone();
        match within(wait, move || UnixStream::connect(at)) {
            Some(Ok(stream)) => Ok(Client { stream, wait }),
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
        self.end(ask, None)
    }

    /// What one call streams, at most `most` bytes, once it ended well: of a
    /// stream that broke off or was too long there is nothing.
    pub fn stream(&mut self, ask: &Ask<()>, most: usize) -> Result<Vec<u8>, End> {
        let mut bytes = Vec::new();
        self.end(ask, Some((&mut bytes, most)))?;
        Ok(bytes)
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
