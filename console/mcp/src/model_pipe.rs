//! `tehas-mcp model-pipe`: what stands in the container that resolves a
//! conflict between Pi, which speaks TCP alone, and the socket to the host.
//! It listens on the container's own loopback, starts the program it is given,
//! copies bytes both ways and ends with the program's status. It judges
//! nothing and holds nothing: the host's end of the socket does
//! (console/cycle/src/model_port.rs).
//!
//! It shares this binary for the egress proxy's reason (`egress`): the binary
//! is static and installed already.

use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

/// The wait after an accept that failed.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// The socket and the program of `--socket <path> -- <program> [<argument>]...`.
pub fn parse(args: &[String]) -> Option<(PathBuf, &[String])> {
    match args {
        [flag, socket, dashes, program @ ..]
            if flag == "--socket" && dashes == "--" && !program.is_empty() =>
        {
            Some((PathBuf::from(socket), program))
        }
        _ => None,
    }
}

/// Run `program` with `listener` leading to `socket`; its status, as a shell
/// says it.
pub fn run(listener: TcpListener, socket: &Path, program: &[String]) -> io::Result<i32> {
    // The listener stands before the program starts, so no first request is early.
    let mut child = Command::new(&program[0]).args(&program[1..]).spawn()?;
    let socket = socket.to_path_buf();
    thread::spawn(move || loop {
        match listener.accept() {
            Ok((client, _)) => {
                let socket = socket.clone();
                thread::spawn(move || lead(client, &socket));
            }
            Err(_) => thread::sleep(ACCEPT_PAUSE),
        }
    });
    let status = child.wait()?;
    let signal = status.signal().unwrap_or(0);
    Ok(status.code().unwrap_or(128 + signal))
}

/// One connection, both ways, until the host's side ends it. No socket, no
/// answer: the connection closes.
fn lead(client: TcpStream, socket: &Path) -> Option<()> {
    let host = UnixStream::connect(socket).ok()?;
    let (up_from, up_to) = (client.try_clone().ok()?, host.try_clone().ok()?);
    let up = thread::spawn(move || {
        copy(up_from, &up_to);
        let _ = up_to.shutdown(Shutdown::Write);
    });
    copy(&host, &client);
    let _ = client.shutdown(Shutdown::Both);
    let _ = host.shutdown(Shutdown::Both);
    up.join().ok()
}

fn copy(mut from: impl Read, mut to: impl Write) {
    let _ = io::copy(&mut from, &mut to);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use tehas_core::testdir::TestDir;

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn the_arguments_are_a_socket_and_a_program() {
        let args = words(&["--socket", "/s", "--", "pi", "--print"]);
        let (socket, program) = parse(&args).unwrap();
        assert_eq!((socket.as_path(), program), (Path::new("/s"), &args[3..]));
        for bad in [
            &["--socket", "/s", "--"][..],
            &["--socket", "/s", "pi"],
            &["--other", "/s", "--", "pi"],
            &[],
        ] {
            assert!(parse(&words(bad)).is_none(), "{bad:?}");
        }
    }

    #[test]
    fn a_program_s_request_reaches_the_socket_and_its_status_comes_back() {
        let d = TestDir::short();
        let socket = d.join("s");
        let host = UnixListener::bind(&socket).unwrap();
        let served = thread::spawn(move || {
            let (mut c, _) = host.accept().unwrap();
            let mut asked = Vec::new();
            let mut byte = [0];
            while !asked.ends_with(b"\r\n\r\n") {
                c.read_exact(&mut byte).unwrap();
                asked.push(byte[0]);
            }
            // The connection ends with this end of it, not with the client's.
            c.write_all(b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nanswered")
                .unwrap();
            String::from_utf8(asked).unwrap()
        });
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let out = d.join("out");
        let ask = format!(
            "curl -q -sS --noproxy '*' -m 20 -o '{}' http://{at}/a; exit 7",
            out.display()
        );
        let rc = run(listener, &socket, &words(&["sh", "-c", &ask])).unwrap();
        assert_eq!(rc, 7);
        assert_eq!(std::fs::read_to_string(out).unwrap(), "answered");
        assert!(served.join().unwrap().starts_with("GET /a HTTP/1.1\r\n"));
    }

    #[test]
    fn a_program_that_a_signal_ended_and_one_that_is_not_there_are_told() {
        let d = TestDir::short();
        let ran = |program: &[&str]| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            run(listener, &d.join("none"), &words(program))
        };
        assert_eq!(ran(&["sh", "-c", "kill -9 $$"]).unwrap(), 137);
        assert!(ran(&["/nonexistent/pi"]).is_err());
    }
}
