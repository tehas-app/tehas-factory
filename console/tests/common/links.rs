//! The host links a run holds, counted by a stand-in in front of the
//! served sockets: each socket file is moved aside and a listener of the
//! harness takes its name, passing every byte on to the served one. A link
//! is held from the run's connect until the run closes its side, so a link
//! the run leaves open while it opens the next is two at once. The harness
//! reads the counts through its `Stand`.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long a new link waits before it is counted: the close of the
/// run's link before it has been read, so a link closed and then another
/// opened is never taken for two at once.
const SETTLE: Duration = Duration::from_millis(100);

/// What the stand-in saw on each socket and on all of them together.
#[derive(Default)]
pub struct Seen {
    /// The links held now, by socket.
    live: HashMap<&'static str, usize>,
    /// The links opened, by socket.
    pub opened: HashMap<&'static str, usize>,
    /// The most links held at once, every socket together.
    pub most: usize,
}

/// Put the stand-in in front of every served socket in `dir`, counting
/// into `seen`.
pub fn count(dir: &Path, seen: &Arc<Mutex<Seen>>) {
    for name in tehas_adapter_api::sockets::NAMES {
        let path = dir.join(name);
        if !path.exists() {
            continue;
        }
        let real = dir.join(format!("{name}.served"));
        std::fs::rename(&path, &real).expect("the served socket moved aside");
        let listener = UnixListener::bind(&path).expect("the stand-in binds");
        let seen = Arc::clone(seen);
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let real = real.clone();
                let seen = Arc::clone(&seen);
                std::thread::spawn(move || pass(name, client, &real, &seen));
            }
        });
    }
}

/// One link: counted once it has settled, passed on both ways, and let go
/// of when the run closes its side.
fn pass(name: &'static str, client: UnixStream, real: &Path, seen: &Mutex<Seen>) {
    std::thread::sleep(SETTLE);
    {
        let mut seen = seen.lock().unwrap();
        *seen.live.entry(name).or_default() += 1;
        *seen.opened.entry(name).or_default() += 1;
        let all = seen.live.values().sum();
        seen.most = seen.most.max(all);
    }
    if let Ok(served) = UnixStream::connect(real) {
        if let (Ok(mut from), Ok(mut to)) = (served.try_clone(), client.try_clone()) {
            std::thread::spawn(move || {
                copy(&mut from, &mut to);
                let _ = to.shutdown(std::net::Shutdown::Write);
            });
        }
        let (mut from, mut to) = (client, served);
        copy(&mut from, &mut to);
        let _ = to.shutdown(std::net::Shutdown::Write);
    } else {
        let mut client = client;
        copy(&mut client, &mut std::io::sink());
    }
    let mut seen = seen.lock().unwrap();
    *seen.live.entry(name).or_default() -= 1;
}

/// Every byte of `from` to `to`, until `from` ends; past the point `to`
/// takes no more, `from` is still read to its end.
fn copy(from: &mut impl Read, to: &mut impl Write) {
    let mut buf = [0u8; 8192];
    let mut open = true;
    loop {
        match from.read(&mut buf) {
            Ok(0) | Err(_) => return,
            Ok(n) => {
                if open && to.write_all(&buf[..n]).is_err() {
                    open = false;
                }
            }
        }
    }
}
