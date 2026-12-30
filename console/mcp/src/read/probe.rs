//! `tehas-read probe`: whether the read server answers, for the health run.
//!
//!   tehas-read probe --home <dir> --at <address:port>
//!
//! It asks with no key. The one answer that shows the server is a 401 from who
//! shows the certificate of `<dir>/read/current.pem` and has its private key.
//! Another program on the port, an older certificate and a front with nobody
//! behind it are none.
//!
//! Exit: 0 it answers, 1 it does not, and standard output says why in one line, 78
//! an argument.

use super::program::BAD_CONFIG;
use super::refusal::Refusal;
use super::{say, tls};
use rustls::{ClientConnection, StreamOwned};
use std::io::{self, ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tehas_core::home::Home;
use tehas_core::read_folder::ReadFolder;

const USAGE: &str = "usage: tehas-read probe --home <dir> --at <address:port>";
/// For all of it, from the connection to the first line of the answer.
const WITHIN: Duration = Duration::from_secs(2);
const ASKED: &[u8] = b"GET /v1/status HTTP/1.1\r\nHost: tehas-read\r\n\r\n";
/// The front of the answer, up to its status.
const FRONT: usize = "HTTP/1.1 401".len();

/// The connection, each step of it within what is left of the time.
struct Bounded {
    stream: TcpStream,
    until: Instant,
}

impl Bounded {
    fn left(&self) -> io::Result<Option<Duration>> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(ErrorKind::TimedOut.into());
        }
        Ok(Some(left))
    }
}

impl Read for Bounded {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        self.stream.set_read_timeout(self.left()?)?;
        self.stream.read(into)
    }
}

impl Write for Bounded {
    fn write(&mut self, from: &[u8]) -> io::Result<usize> {
        self.stream.set_write_timeout(self.left()?)?;
        self.stream.write(from)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

fn given(args: &[String]) -> Option<(PathBuf, SocketAddr)> {
    match args {
        [home, dir, at, address] if home == "--home" && at == "--at" => {
            Some((PathBuf::from(dir), address.parse().ok()?))
        }
        _ => None,
    }
}

/// In fixed words, for the health file that anyone is served has them. What the system
/// or the TLS library says goes to standard error, for a person who runs the probe: the
/// health run drops it.
fn why_of(e: &io::Error) -> String {
    match e.kind() {
        ErrorKind::WouldBlock | ErrorKind::TimedOut => {
            format!("no answer within {} s", WITHIN.as_secs())
        }
        ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset => {
            "the connection ended with no answer".to_string()
        }
        ErrorKind::ConnectionRefused => "nobody listens there".to_string(),
        ErrorKind::InvalidData => {
            say(&e.to_string());
            "who answers has not this factory's certificate and its key".to_string()
        }
        _ => {
            say(&e.to_string());
            "it cannot be reached".to_string()
        }
    }
}

/// The status it answers with.
fn asked(folder: &ReadFolder, at: SocketAddr, within: Duration) -> Result<String, String> {
    let config = tls::pinned(folder)
        .ok_or("read/current.pem is missing or cannot be used, so the server cannot be known")?;
    let until = Instant::now() + within;
    let ask = || {
        let stream = TcpStream::connect_timeout(&at, within)?;
        let name = at.ip().into();
        let client = ClientConnection::new(config, name).map_err(io::Error::other)?;
        let mut tls = StreamOwned::new(client, Bounded { stream, until });
        tls.write_all(ASKED)?;
        tls.flush()?;
        let mut front = [0; FRONT];
        tls.read_exact(&mut front)?;
        Ok(front)
    };
    let front: [u8; FRONT] = ask().map_err(|e: io::Error| why_of(&e))?;
    let status = front.strip_prefix(b"HTTP/1.1 ").unwrap_or_default();
    Ok(String::from_utf8_lossy(status).into_owned())
}

pub fn main(args: &[String]) -> u8 {
    let Some((home, at)) = given(args) else {
        say(USAGE);
        return BAD_CONFIG;
    };
    let why = match asked(&ReadFolder::of(&Home::new(home)), at, WITHIN) {
        Ok(status) if status == Refusal::NoKey.status().to_string() => return 0,
        Ok(_) => "it answers a request with no key as no read server does".to_string(),
        Err(why) => why,
    };
    let _ = writeln!(io::stdout(), "{why}");
    1
}

#[cfg(test)]
mod tests {
    use super::{given, why_of};
    use std::io::ErrorKind;

    /// What the health file says of a server that gave no good answer, in fixed words.
    #[test]
    fn each_way_to_get_no_answer_has_its_words() {
        for (kind, words) in [
            (ErrorKind::TimedOut, "no answer within 2 s"),
            (ErrorKind::WouldBlock, "no answer within 2 s"),
            (
                ErrorKind::UnexpectedEof,
                "the connection ended with no answer",
            ),
            (
                ErrorKind::ConnectionReset,
                "the connection ended with no answer",
            ),
            (ErrorKind::ConnectionRefused, "nobody listens there"),
            (
                ErrorKind::InvalidData,
                "who answers has not this factory's certificate and its key",
            ),
            (ErrorKind::PermissionDenied, "it cannot be reached"),
        ] {
            assert_eq!(why_of(&kind.into()), words, "{kind:?}");
        }
    }

    /// The harm: a word that is not known is passed over, and another question is asked
    /// than the caller meant.
    #[test]
    fn its_two_arguments_are_taken_by_their_names_alone() {
        let of = |words: [&str; 4]| given(&words.map(String::from));
        let (dir, at) = ("/srv/f", "127.0.0.1:443");
        let is = of(["--home", dir, "--at", at]).unwrap();
        assert_eq!(is, (dir.into(), at.parse().unwrap()));
        for wrong in [
            ["--hom", dir, "--at", at],
            ["--home", dir, "--to", at],
            ["--at", at, "--home", dir],
            ["--home", dir, "--at", "nowhere"],
        ] {
            assert_eq!(of(wrong), None, "{wrong:?}");
        }
        assert_eq!(given(&[]), None);
    }
}
