//! A listener of the tests' own in the place of the supervisor: it reads
//! each frame as the bytes that came, and answers what the case gives it.

use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use tehas_core::testdir::TestDir;

/// What the listener does once a frame came whole, or, for the last two, once
/// its first bytes came.
pub enum Then {
    /// Writes these bytes, and waits for the next frame.
    Say(Vec<u8>),
    /// Writes these bytes, and closes.
    Cut(Vec<u8>),
    /// Writes nothing, and keeps the connection.
    Hang,
    /// Writes these bytes one at a time, slowly, without an end.
    Drip(Vec<u8>),
    /// Takes no more of the frame, and closes.
    Part,
    /// Takes no more of the frame, and keeps the connection a while.
    Stall,
}

/// What came on the one connection.
pub struct Came {
    /// Each frame, its length before it.
    pub frames: Vec<Vec<u8>>,
    /// What came after the last frame that was answered.
    pub after: Vec<u8>,
}

pub struct Listener {
    pub sock: PathBuf,
    thread: JoinHandle<(UnixListener, Came)>,
    _dir: TestDir,
}

fn bound() -> (TestDir, PathBuf, UnixListener) {
    let dir = TestDir::short();
    let sock = dir.join("f.sock");
    let listener = UnixListener::bind(&sock).expect("binds");
    (dir, sock, listener)
}

/// A listener that takes one connection and follows `script`, a step for
/// each frame.
pub fn listen(script: Vec<Then>) -> Listener {
    listening(vec![script])
}

/// The same with a second connection, made after the first, that follows
/// `then`. What came is of both.
pub fn listen_again(script: Vec<Then>, then: Vec<Then>) -> Listener {
    listening(vec![script, then])
}

fn listening(scripts: Vec<Vec<Then>>) -> Listener {
    let (dir, sock, listener) = bound();
    let thread = std::thread::spawn(move || {
        let mut all = Came {
            frames: Vec::new(),
            after: Vec::new(),
        };
        for script in scripts {
            let stream = accepted(&listener);
            stream
                .set_nonblocking(false)
                .and_then(|()| stream.set_read_timeout(Some(Duration::from_secs(30))))
                .expect("a timeout");
            let mut came = follow(stream, script);
            all.frames.append(&mut came.frames);
            all.after.append(&mut came.after);
        }
        (listener, all)
    });
    Listener {
        sock,
        thread,
        _dir: dir,
    }
}

/// The connection that comes. One that never does fails the test, which would
/// else wait for it without an end.
fn accepted(listener: &UnixListener) -> UnixStream {
    listener.set_nonblocking(true).expect("set");
    let by = Instant::now() + Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((stream, _)) => return stream,
            Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < by => {
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(e) => panic!("no connection came: {e}"),
        }
    }
}

fn follow(mut stream: UnixStream, script: Vec<Then>) -> Came {
    let mut frames = Vec::new();
    for then in script {
        if matches!(then, Then::Part | Then::Stall) {
            let mut after = vec![0; 4096];
            stream.read_exact(&mut after).expect("a part");
            if matches!(then, Then::Stall) {
                std::thread::sleep(Duration::from_secs(1));
            }
            return Came { frames, after };
        }
        let mut frame = vec![0; 4];
        stream.read_exact(&mut frame).expect("a head");
        let len = u32::from_be_bytes([frame[0], frame[1], frame[2], frame[3]]);
        let mut body = vec![0; usize::try_from(len).expect("fits")];
        stream.read_exact(&mut body).expect("a body");
        frame.append(&mut body);
        frames.push(frame);
        match then {
            Then::Say(bytes) => stream.write_all(&bytes).expect("written"),
            Then::Cut(bytes) => {
                // The client may close first, on a reply it does not take.
                let _ = stream.write_all(&bytes);
                return Came {
                    frames,
                    after: Vec::new(),
                };
            }
            Then::Hang | Then::Part | Then::Stall => {}
            Then::Drip(bytes) => {
                for byte in bytes {
                    if stream.write_all(&[byte]).is_err() {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            }
        }
    }
    let mut after = Vec::new();
    let _ = stream.read_to_end(&mut after);
    Came { frames, after }
}

impl Listener {
    /// What came, once the client has gone. No second connection was made.
    pub fn came(self) -> Came {
        let (listener, came) = self.thread.join().expect("the listener ends");
        none_waits(&listener);
        came
    }
}

fn none_waits(listener: &UnixListener) {
    listener.set_nonblocking(true).expect("set");
    let next = listener.accept().map(|_| ()).map_err(|e| e.kind());
    assert_eq!(next, Err(ErrorKind::WouldBlock), "a connection waits");
}

/// A listener nobody accepts from, its queue full, so that a connect waits:
/// each connection in it is closed already.
pub struct Full {
    pub sock: PathBuf,
    listener: UnixListener,
    queued: usize,
    _dir: TestDir,
}

pub fn full() -> Full {
    let (dir, sock, listener) = bound();
    // std asks for the largest queue there is, and one more goes in.
    let most = std::fs::read_to_string("/proc/sys/net/core/somaxconn").expect("read");
    let queued = most.trim().parse::<usize>().expect("a number") + 1;
    for _ in 0..queued {
        UnixStream::connect(&sock).expect("a place in the queue");
    }
    Full {
        sock,
        listener,
        queued,
        _dir: dir,
    }
}

impl Full {
    /// The bytes that came on every connection, `late` of them made once the
    /// queue has room.
    pub fn came(self, late: usize) -> Vec<u8> {
        let mut all = Vec::new();
        for _ in 0..self.queued + late {
            let (mut stream, _) = self.listener.accept().expect("a connection");
            stream.read_to_end(&mut all).expect("read to its end");
        }
        none_waits(&self.listener);
        all
    }
}

/// Runs `with` on a socket that is listened on, and holds it to have made
/// no connection.
pub fn unasked(with: impl FnOnce(&Path)) {
    let (_dir, sock, listener) = bound();
    with(&sock);
    none_waits(&listener);
}
