//! One connection's reads and writes, each held to a deadline: the gate's TCP
//! connections and the model socket's unix ones.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};

/// The largest request head.
pub const MAX_HEAD: usize = 8192;

/// A stream whose reads and writes can be given a time limit.
pub trait Conn: Read + Write {
    fn read_limit(&self, d: Duration) -> io::Result<()>;
    fn write_limit(&self, d: Duration) -> io::Result<()>;
}

impl Conn for TcpStream {
    fn read_limit(&self, d: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(d))
    }
    fn write_limit(&self, d: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(d))
    }
}

impl Conn for UnixStream {
    fn read_limit(&self, d: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(d))
    }
    fn write_limit(&self, d: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(d))
    }
}

/// One read that ends by the deadline: the bytes read, or None at the end of
/// the stream, an error or the deadline.
pub fn read_by(stream: &mut impl Conn, deadline: Instant, buf: &mut [u8]) -> Option<usize> {
    let left = deadline.checked_duration_since(Instant::now())?;
    stream.read_limit(left.max(Duration::from_millis(1))).ok()?;
    match stream.read(buf) {
        Ok(0) | Err(_) => None,
        Ok(n) => Some(n),
    }
}

/// The head up to its blank line, and whatever of the body came with it.
/// Err is the status to answer: 431 for a head past [`MAX_HEAD`], 408 when it
/// did not come by the deadline.
pub fn read_head(stream: &mut impl Conn, deadline: Instant) -> Result<(Vec<u8>, Vec<u8>), u16> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if end > MAX_HEAD {
                return Err(431);
            }
            let body = buf.split_off(end + 4);
            buf.truncate(end);
            return Ok((buf, body));
        }
        if buf.len() > MAX_HEAD {
            return Err(431);
        }
        match read_by(stream, deadline, &mut chunk) {
            Some(n) => buf.extend_from_slice(&chunk[..n]),
            None => return Err(408),
        }
    }
}

/// Writes `bytes` by `deadline`; false when the deadline or an error came
/// first.
pub fn send(stream: &mut impl Conn, mut bytes: &[u8], deadline: Instant) -> bool {
    while !bytes.is_empty() {
        let Some(left) = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
        else {
            return false;
        };
        if stream.write_limit(left).is_err() {
            return false;
        }
        match stream.write(bytes) {
            Ok(0) => return false,
            Ok(n) => bytes = &bytes[n..],
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return false,
        }
    }
    true
}
