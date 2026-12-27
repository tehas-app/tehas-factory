//! A limit on what std gives none for: an open, a read and a connect may
//! each wait for good.

use std::io;
use std::sync::mpsc;
use std::thread::Builder;
use std::time::Duration;

/// What `effect` gives within `wait`; None where it gave nothing. Its
/// thread then stays until the wait ends, or with the program, and what it
/// gives after that is dropped: hand it nothing that it could send.
pub fn within<T: Send + 'static>(
    wait: Duration,
    effect: impl FnOnce() -> io::Result<T> + Send + 'static,
) -> Option<io::Result<T>> {
    let (give, given) = mpsc::channel();
    let thread = Builder::new().spawn(move || {
        let _ = give.send(effect());
    });
    match thread {
        Ok(_) => given.recv_timeout(wait).ok(),
        Err(why) => Some(Err(why)),
    }
}
