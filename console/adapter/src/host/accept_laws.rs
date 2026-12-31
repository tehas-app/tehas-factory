//! The laws of the adapter's accept loop: a passing error is told and
//! accepted again, while an error that cannot pass comes back to the
//! caller.

use std::cell::Cell;
use std::io;
use std::rc::Rc;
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

/// What the loop did with a clock that each accept sets. The lines are
/// read from the writer handed to the loop, so no law waits for time.
fn run_at(
    accepts: Vec<(io::Result<u32>, Duration)>,
) -> (Option<i32>, usize, Vec<u32>, usize, String) {
    let base = Instant::now();
    let at = Rc::new(Cell::new(base));
    let accept_at = Rc::clone(&at);
    let now_at = Rc::clone(&at);
    let (mut asked, mut served, mut pauses) = (0, Vec::new(), 0);
    let mut accepts = accepts.into_iter();
    let mut lines = Vec::new();
    let err = accept_loop_with(
        || {
            asked += 1;
            let (result, elapsed) = accepts.next().expect("the loop asked past its last accept");
            accept_at.set(base + elapsed);
            result
        },
        |stream| served.push(stream),
        || pauses += 1,
        || now_at.get(),
        &mut lines,
    )
    .expect_err("the lasting error ends the law");
    (
        err.raw_os_error(),
        asked,
        served,
        pauses,
        String::from_utf8(lines).expect("the lines are UTF-8"),
    )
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

#[test]
fn a_continuing_failure_is_told_at_most_once_a_minute() {
    let failure = errno_error(Errno::MFILE);
    let accepts = vec![
        (Err(errno_error(Errno::MFILE)), Duration::ZERO),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(59)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(60)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(61)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(120)),
        (Ok(7), Duration::from_secs(125)),
        (Err(errno_error(LASTING)), Duration::from_secs(126)),
    ];
    let (code, asked, served, pauses, lines) = run_at(accepts);
    assert_eq!(
        (code, asked, served, pauses),
        (Some(LASTING.raw_os_error()), 7, vec![7], 5)
    );
    let first = format!("adapter: accept: EMFILE: {failure}; accepting again\n");
    let repeat = |count| {
        format!("adapter: accept: EMFILE: {failure}; {count} failures since the last line; accepting again\n")
    };
    let recovery = "adapter: accept: socket accepts again after 125s since the first failure\n";
    assert_eq!(
        lines,
        format!("{first}{}{}{recovery}", repeat(2), repeat(2))
    );
}

#[test]
fn each_failure_name_keeps_its_own_count_until_a_connection() {
    let mfile = errno_error(Errno::MFILE);
    let nfile = errno_error(Errno::NFILE);
    let accepts = vec![
        (Err(errno_error(Errno::MFILE)), Duration::ZERO),
        (Err(errno_error(Errno::NFILE)), Duration::from_secs(1)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(2)),
        (Err(errno_error(Errno::NFILE)), Duration::from_secs(30)),
        (Err(errno_error(Errno::NFILE)), Duration::from_secs(61)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(62)),
        (Ok(7), Duration::from_secs(63)),
        (Err(errno_error(Errno::MFILE)), Duration::from_secs(64)),
        (
            Err(io::Error::from(ErrorKind::Interrupted)),
            Duration::from_secs(65),
        ),
        (Ok(8), Duration::from_secs(66)),
        (Err(errno_error(LASTING)), Duration::from_secs(67)),
    ];
    let (code, asked, served, pauses, lines) = run_at(accepts);
    assert_eq!(
        (code, asked, served, pauses),
        (Some(LASTING.raw_os_error()), 11, vec![7, 8], 7)
    );
    let first = |name, failure: &io::Error| {
        format!("adapter: accept: {name}: {failure}; accepting again\n")
    };
    let repeat = |name, failure: &io::Error| {
        format!(
            "adapter: accept: {name}: {failure}; 2 failures since the last line; accepting again\n"
        )
    };
    let expected = format!(
        "{}{}{}{}{}{}{}",
        first("EMFILE", &mfile),
        first("ENFILE", &nfile),
        repeat("ENFILE", &nfile),
        repeat("EMFILE", &mfile),
        "adapter: accept: socket accepts again after 63s since the first failure\n",
        first("EMFILE", &mfile),
        "adapter: accept: socket accepts again after 2s since the first failure\n"
    );
    assert_eq!(lines, expected);
}

#[test]
fn a_connection_without_a_shortage_and_an_interrupt_write_no_lines() {
    let accepts = vec![
        (Ok(7), Duration::ZERO),
        (
            Err(io::Error::from(ErrorKind::Interrupted)),
            Duration::from_secs(1),
        ),
        (Ok(8), Duration::from_secs(2)),
        (Err(errno_error(LASTING)), Duration::from_secs(3)),
    ];
    let (code, asked, served, pauses, lines) = run_at(accepts);
    assert_eq!(
        (code, asked, served, pauses, lines.as_str()),
        (Some(LASTING.raw_os_error()), 4, vec![7, 8], 0, "")
    );
}

#[test]
fn accept_loop_pauses_for_three_failures_and_serves() {
    let accepts = vec![
        Err(errno_error(Errno::MFILE)),
        Err(errno_error(Errno::MFILE)),
        Err(errno_error(Errno::MFILE)),
        Ok(7),
        Err(errno_error(LASTING)),
    ];
    assert_eq!(
        run(accepts),
        (Some(LASTING.raw_os_error()), 5, vec![7], 3),
        "three pauses, then the connection is served"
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
