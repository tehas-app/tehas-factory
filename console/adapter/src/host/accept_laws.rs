//! The laws of the adapter's accept loop: a passing error is told and
//! accepted again, while an error that cannot pass comes back to the
//! caller.

use std::io;
use std::time::{Duration, Instant};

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

#[test]
fn a_passing_accept_error_is_retried_and_then_serves() {
    let mut calls = 0usize;
    let mut served = 0usize;
    let start = Instant::now();
    let err = accept_loop(
        || {
            calls += 1;
            match calls {
                1 => Err(errno_error(Errno::MFILE)),
                2 => {
                    served += 1;
                    Ok(())
                }
                _ => Err(errno_error(Errno::ACCESS)),
            }
        },
        |()| {},
    )
    .expect_err("the lasting error ends the law");
    assert_eq!(err.raw_os_error(), Some(Errno::ACCESS.raw_os_error()));
    assert_eq!(calls, 3, "the passing error was not accepted again");
    assert_eq!(served, 1, "the connection after the error was not served");
    assert!(
        start.elapsed() >= ACCEPT_BACKOFF,
        "the passing error took no pause"
    );
}

#[test]
fn an_interrupt_is_asked_again_without_a_pause() {
    let mut calls = 0usize;
    let mut served = 0usize;
    let start = Instant::now();
    let err = accept_loop(
        || {
            calls += 1;
            match calls {
                1 => Err(io::Error::from(ErrorKind::Interrupted)),
                2 => {
                    served += 1;
                    Ok(())
                }
                _ => Err(errno_error(Errno::ACCESS)),
            }
        },
        |()| {},
    )
    .expect_err("the lasting error ends the law");
    assert_eq!(err.raw_os_error(), Some(Errno::ACCESS.raw_os_error()));
    assert_eq!(calls, 3, "the interrupt was not asked again");
    assert_eq!(served, 1);
    assert!(
        start.elapsed() < ACCEPT_BACKOFF,
        "the interrupt took the passing error's pause"
    );
}

#[test]
fn a_lasting_accept_error_comes_back_without_another_accept() {
    let mut calls = 0usize;
    let err = accept_loop(
        || {
            calls += 1;
            Err(errno_error(Errno::ACCESS))
        },
        |()| {},
    )
    .expect_err("the lasting error comes back");
    assert_eq!(err.raw_os_error(), Some(Errno::ACCESS.raw_os_error()));
    assert_eq!(calls, 1, "the loop asked again after a lasting error");
}
