//! `call::wait` on a child: a child that ends is seen within a few ms, and
//! the bound, the TERM with its grace and the KILL hold as `timeout -k`
//! gives them, with its exit statuses.

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use tehas_core::call::wait;

const MS: Duration = Duration::from_millis(1);

/// A child in a group of its own, its output on a pipe when `piped`.
fn start(program: &str, args: &[&str], piped: bool) -> Child {
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(if piped { Stdio::piped() } else { Stdio::null() })
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap()
}

/// Ends what is left of a child's group when the test is done, red or not.
struct Group(u32);

impl Drop for Group {
    fn drop(&mut self) {
        let _ = Command::new("kill")
            .args(["-KILL", "--", &format!("-{}", self.0)])
            .stderr(Stdio::null())
            .status();
    }
}

/// `wait` on a child of `bash -c script`, how it ended and how long it took.
fn waited(script: &str, bound: Duration, grace: Duration) -> (Option<i32>, Duration) {
    let mut child = start("bash", &["-c", script], false);
    let _group = Group(child.id());
    let began = Instant::now();
    let status = wait(&mut child, bound, grace, true);
    (status, began.elapsed())
}

#[test]
fn a_child_that_ends_at_once_is_seen_within_a_few_ms() {
    let mut took: Vec<Duration> = (0..21)
        .map(|_| {
            let mut child = start("true", &[], false);
            let began = Instant::now();
            assert_eq!(wait(&mut child, Duration::from_secs(5), MS, true), Some(0));
            began.elapsed()
        })
        .collect();
    took.sort();
    // The median: one slow start of the host does not decide it. Under the
    // old fixed tick of 20 ms it was 20 ms; a starved runner has room.
    assert!(took[10] < 19 * MS, "seen after {:?}", took);
    // Its own status, or 128 and the signal, as a shell gives them.
    let (status, _) = waited("exit 3", Duration::from_secs(5), MS);
    assert_eq!(status, Some(3));
    let (status, _) = waited("kill -USR1 $$", Duration::from_secs(5), MS);
    assert_eq!(status, Some(128 + 10));
}

/// One that never ends and heeds the TERM is stopped at its bound: the
/// timeout's None, well before the grace is up.
#[test]
fn a_child_that_never_ends_is_stopped_at_its_bound() {
    let bound = 400 * MS;
    let (status, took) = waited("exec sleep 60", bound, Duration::from_secs(3));
    assert_eq!(status, None);
    assert!(
        bound <= took && took < bound + 300 * MS,
        "stopped after {took:?}"
    );
}

/// One that ignores the TERM has the whole grace, then the KILL: 137.
#[test]
fn a_child_that_ignores_the_term_is_killed_after_the_grace() {
    let (bound, grace) = (300 * MS, 600 * MS);
    let script = "trap '' TERM; while :; do sleep 0.05; done";
    let (status, took) = waited(script, bound, grace);
    assert_eq!(status, Some(137));
    assert!(
        bound + grace <= took && took < bound + grace + 400 * MS,
        "killed after {took:?}"
    );
}

/// One that ends on the TERM within the grace is not killed: the timeout's
/// None, once it has ended.
#[test]
fn a_child_that_ends_within_the_grace_is_not_killed() {
    let (bound, grace) = (300 * MS, Duration::from_secs(3));
    let script = "trap 'sleep 0.3; exit 5' TERM; while :; do sleep 0.05; done";
    let (status, took) = waited(script, bound, grace);
    assert_eq!(status, None);
    assert!(
        bound + 300 * MS <= took && took < bound + grace,
        "ended after {took:?}"
    );
}

/// A child whose own child holds its pipe open: the wait is for the child,
/// not for the pipe. When the child ended it is seen at once; when it ran
/// out of time, the KILL goes to the group and the pipe is closed.
#[test]
fn a_child_whose_own_child_holds_the_pipe_is_waited_for_alone() {
    let mut child = start("bash", &["-c", "sleep 60 & echo started; exit 3"], true);
    let _group = Group(child.id());
    let began = Instant::now();
    assert_eq!(wait(&mut child, Duration::from_secs(5), MS, true), Some(3));
    assert!(
        began.elapsed() < Duration::from_secs(1),
        "{:?}",
        began.elapsed()
    );

    let (bound, grace) = (300 * MS, 300 * MS);
    let script = "trap '' TERM; sleep 60 & echo started; wait";
    let mut child = start("bash", &["-c", script], true);
    let _group = Group(child.id());
    let mut pipe = child.stdout.take().unwrap();
    let (to, read) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut all = String::new();
        let _ = pipe.read_to_string(&mut all);
        let _ = to.send(all);
    });
    assert_eq!(wait(&mut child, bound, grace, true), Some(137));
    // Only the KILL of the group ends the sleep that ignores the TERM and
    // holds the pipe; the reader sees its end when it is gone.
    let said = read.recv_timeout(Duration::from_secs(2));
    assert_eq!(said.as_deref(), Ok("started\n"), "the pipe is still held");
}
