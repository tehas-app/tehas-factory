//! The rules of the plugins' gate of the views, whose program is
//! ../plugin-gate. A plugin is someone else's code: what it is given is in
//! docs/specs/2026-11-21-plugins-security.md, and each part here keeps one
//! rule of it.

pub mod gate;
// The fuzz bodies of #3352, for the workspace in ../../fuzz, and the
// fixed corpora that run as unit tests at the foot of src/fuzz.rs. A
// build for shipping leaves them out.
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;

// One connection's reads and writes, each held to a deadline: the gate's TCP
// connections. Private here so the gate sees them and nothing outside the
// crate does.

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// A stream whose reads and writes can be given a time limit.
trait Conn: Read + Write {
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

// A unix pair stands in for a connection in the tests below.
#[cfg(test)]
impl Conn for std::os::unix::net::UnixStream {
    fn read_limit(&self, d: Duration) -> io::Result<()> {
        self.set_read_timeout(Some(d))
    }
    fn write_limit(&self, d: Duration) -> io::Result<()> {
        self.set_write_timeout(Some(d))
    }
}

/// One read that ends by the deadline: the bytes read, or None at the end of
/// the stream, an error or the deadline.
fn read_by(stream: &mut impl Conn, deadline: Instant, buf: &mut [u8]) -> Option<usize> {
    let left = deadline.checked_duration_since(Instant::now())?;
    stream.read_limit(left.max(Duration::from_millis(1))).ok()?;
    match stream.read(buf) {
        Ok(0) | Err(_) => None,
        Ok(n) => Some(n),
    }
}

/// The head up to its blank line, and whatever of the body came with it.
/// Err is the status to answer: 431 for a head past `max` bytes, 408 when it
/// did not come by the deadline.
fn read_head(
    stream: &mut impl Conn,
    deadline: Instant,
    max: usize,
) -> Result<(Vec<u8>, Vec<u8>), u16> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            if end > max {
                return Err(431);
            }
            let body = buf.split_off(end + 4);
            buf.truncate(end);
            return Ok((buf, body));
        }
        // Up to three bytes can be the start of the blank line. Wait for
        // the rest before deciding that the head is too long.
        if buf.len() > max.saturating_add(3) {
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
fn send(stream: &mut impl Conn, mut bytes: &[u8], deadline: Instant) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::os::unix::net::UnixStream;

    struct Pieces {
        pieces: VecDeque<Vec<u8>>,
        reads: usize,
    }

    impl Pieces {
        fn new(pieces: Vec<Vec<u8>>) -> Self {
            Self {
                pieces: pieces.into(),
                reads: 0,
            }
        }
    }

    impl Read for Pieces {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.reads += 1;
            let Some(piece) = self.pieces.pop_front() else {
                return Ok(0);
            };
            assert!(piece.len() <= buf.len());
            buf[..piece.len()].copy_from_slice(&piece);
            Ok(piece.len())
        }
    }

    impl Write for Pieces {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            Ok(buf.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    impl Conn for Pieces {
        fn read_limit(&self, _d: Duration) -> io::Result<()> {
            Ok(())
        }

        fn write_limit(&self, _d: Duration) -> io::Result<()> {
            Ok(())
        }
    }

    fn split_head(len: usize, split: usize) -> Pieces {
        let mut raw = vec![b'a'; len];
        raw.extend_from_slice(b"\r\n\r\nbody");
        let split = len + split;
        Pieces::new(vec![raw[..split].to_vec(), raw[split..].to_vec()])
    }

    fn head_of(len: usize) -> Result<(Vec<u8>, Vec<u8>), u16> {
        let (mut a, mut b) = UnixStream::pair().unwrap();
        let mut raw = vec![b'a'; len];
        raw.extend_from_slice(b"\r\n\r\nbody");
        a.write_all(&raw).unwrap();
        read_head(&mut b, Instant::now() + Duration::from_secs(5), 64)
    }

    #[test]
    fn a_head_of_exactly_the_limit_is_read_and_one_byte_more_is_431() {
        let (head, body) = head_of(64).unwrap();
        assert_eq!((head.len(), body.as_slice()), (64, &b"body"[..]));
        assert_eq!(head_of(65), Err(431));
    }

    #[test]
    fn a_head_with_a_split_blank_line_is_read_with_its_body() {
        for len in 62..=64 {
            for split in 1..=3 {
                let mut stream = split_head(len, split);
                let (head, body) =
                    read_head(&mut stream, Instant::now() + Duration::from_secs(5), 64).unwrap();
                assert_eq!(head, vec![b'a'; len]);
                assert_eq!(body.as_slice(), b"body");
                assert_eq!(stream.reads, 2);
            }
        }
    }

    #[test]
    fn a_head_one_byte_past_the_limit_is_431_for_every_split() {
        for split in 0..=4 {
            let mut stream = split_head(65, split);
            assert_eq!(
                read_head(&mut stream, Instant::now() + Duration::from_secs(5), 64,),
                Err(431)
            );
        }
    }

    #[test]
    fn four_bytes_past_the_limit_without_a_blank_line_need_no_more_read() {
        let mut stream = Pieces::new(vec![vec![b'a'; 68], b"more".to_vec()]);
        assert_eq!(
            read_head(&mut stream, Instant::now() + Duration::from_secs(5), 64,),
            Err(431)
        );
        assert_eq!(stream.reads, 1);
        assert_eq!(stream.pieces.len(), 1);
    }

    #[test]
    fn one_to_three_bytes_past_the_limit_without_a_blank_line_wait() {
        for len in 65..=67 {
            let mut stream = Pieces::new(vec![vec![b'a'; len]]);
            assert_eq!(
                read_head(&mut stream, Instant::now() + Duration::from_secs(5), 64,),
                Err(408)
            );
            assert_eq!(stream.reads, 2);
        }
    }
}
