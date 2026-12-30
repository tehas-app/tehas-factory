//! The laws of the adapter's accept loop: a passing error is told and
//! accepted again, while an error that cannot pass comes back to the
//! caller.

use std::io;
use std::time::Duration;

use rustix::io::Errno;

use super::*;

fn errno_error(errno: Errno) -> io::Error {
    io::Error::from_raw_os_error(errno.raw_os_error())
}

#[test]
fn the_accept_pass_list_names_its_errors_and_no_other() {
    for (errno, name) in ACCEPT_PASSES {
        assert_eq!(
            accept_pass(&errno_error(errno)),
            Some(name),
            "the accept error {} is not named {name}",
            errno.raw_os_error()
        );
    }
    assert_eq!(accept_pass(&errno_error(Errno::ACCESS)), None);
    assert_eq!(accept_pass(&io::Error::other("no errno at all")), None);
    assert!(ACCEPT_BACKOFF <= Duration::from_secs(1));
}

/// What the loop did of the connections `accepts` gives, one for each
/// accept: the error it ended with, the accepts asked, the connections
/// served and the pauses taken. Counted where the loop does each, so no
/// clock decides.
fn run(accepts: Vec<io::Result<u32>>) -> (Option<i32>, usize, Vec<u32>, usize) {
    let (mut asked, mut served, mut pauses) = (0, Vec::new(), 0);
    let mut accepts = accepts.into_iter();
    let err = accept_loop(
        || {
            asked += 1;
            accepts.next().expect("the loop asked past its last accept")
        },
        |stream| served.push(stream),
        || pauses += 1,
    )
    .expect_err("the lasting error ends the law");
    (err.raw_os_error(), asked, served, pauses)
}

const LASTING: Errno = Errno::ACCESS;

#[test]
fn a_passing_accept_error_is_retried_and_then_serves() {
    let accepts = vec![
        Err(errno_error(Errno::MFILE)),
        Ok(7),
        Err(errno_error(LASTING)),
    ];
    assert_eq!(
        run(accepts),
        (Some(LASTING.raw_os_error()), 3, vec![7], 1),
        "one pause, then the connection after the error is served"
    );
}

#[test]
fn an_interrupt_is_asked_again_without_a_pause() {
    let accepts = vec![
        Err(io::Error::from(ErrorKind::Interrupted)),
        Ok(7),
        Err(errno_error(LASTING)),
    ];
    assert_eq!(
        run(accepts),
        (Some(LASTING.raw_os_error()), 3, vec![7], 0),
        "no pause, and the connection after the interrupt is served"
    );
}

#[test]
fn a_lasting_accept_error_comes_back_without_another_accept() {
    let accepts = vec![Err(errno_error(LASTING)), Ok(7)];
    assert_eq!(
        run(accepts),
        (Some(LASTING.raw_os_error()), 1, vec![], 0),
        "the loop asked again after a lasting error"
    );
}

/// The pause the listeners take is the one named, no shorter: a sleep never
/// ends before its time.
#[test]
fn the_pause_of_the_listeners_is_the_one_named() {
    let start = std::time::Instant::now();
    accept_pause();
    assert!(start.elapsed() >= ACCEPT_BACKOFF);
}
