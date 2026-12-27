//! A host whose places are all taken, and a host that is not there: a read is
//! asked again for a while, a write never.

use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::sockets::{Socket, MAX_CYCLE};
use tehas_adapter_api::typed::encode;
use tehas_core::testdir::TestDir;
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::{fake::World, Got, Outcome, Passing, Sent};

use crate::common::{read, run_at, run_gh};
use crate::listener::{listen, Then};
use crate::served::Forge;

const WAIT: Duration = Duration::from_secs(20);

fn end(why: Passing, sent: Sent) -> Outcome {
    Outcome::Unavailable { why, sent }
}

/// The frame of an outcome alone.
fn frame(outcome: Outcome) -> Vec<u8> {
    wire::reply(&Reply::Outcome(outcome, None))
}

fn typed(outcome: Outcome) -> Vec<u8> {
    let got: Got<()> = Err(outcome);
    wire::reply(&Reply::Answer(encode(&got).unwrap()))
}

/// The host was not reached twice and then answers: the read is served, by
/// the same frame each time and on one connection.
#[test]
fn a_read_that_did_not_reach_the_host_is_asked_again() {
    let away = || Then::Say(frame(end(Passing::Unreachable, Sent::No)));
    let refused = Then::Say(typed(Outcome::NotFound));
    let at = listen(vec![away(), away(), refused]);
    let (status, _, err) = run_at(&at.sock, WAIT, "", &["blueprint", "view", "7"]);
    assert_eq!(status, 1, "{err}");
    assert!(err.contains("not-found"), "{err}");
    let frames = at.came().frames;
    assert_eq!(frames.len(), 3);
    assert!(frames.iter().all(|f| *f == frames[0]));
}

/// No other end is asked again, and no write is, whatever its end.
#[test]
fn no_other_end_and_no_write_is_asked_again() {
    let view = ["blueprint", "view", "7"];
    let comment = ["blueprint", "comment", "7", "--body-file", "-"];
    let away = end(Passing::Unreachable, Sent::No);
    for (args, reply) in [
        (&view[..], frame(end(Passing::Unreachable, Sent::Maybe))),
        (&view, frame(end(Passing::Timeout, Sent::No))),
        (&view, frame(end(Passing::Broken, Sent::Maybe))),
        (&view, frame(end(Passing::Server, Sent::No))),
        (&view, frame(Outcome::Forbidden)),
        (&view, typed(away.clone())),
        (&comment, frame(away)),
    ] {
        let at = listen(vec![Then::Say(reply)]);
        let since = Instant::now();
        let (status, out, _) = run_at(&at.sock, WAIT, "x", args);
        assert!(status != 0 && out.is_empty(), "{args:?}");
        assert!(since.elapsed() < Duration::from_secs(5), "{args:?}");
        assert_eq!(at.came().frames.len(), 1, "{args:?}");
    }
}

/// A host that stays away ends the read in the run's time, with its own
/// words; a socket that nothing serves is not asked again at all.
#[test]
fn a_host_that_stays_away_ends_the_read_in_time() {
    let away = || Then::Say(frame(end(Passing::Unreachable, Sent::No)));
    let at = listen((0..50).map(|_| away()).collect());
    let wait = Duration::from_secs(1);
    let since = Instant::now();
    let (status, _, err) = run_at(&at.sock, wait, "", &["blueprint", "view", "7"]);
    assert_eq!(status, 6, "{err}");
    assert!(err.contains("not-sent unreachable"), "{err}");
    assert!(since.elapsed() < Duration::from_secs(3));

    let dir = TestDir::short();
    let since = Instant::now();
    let none = run_at(&dir.join("f.sock"), WAIT, "", &["blueprint", "view", "7"]);
    assert_eq!(none.0, 11, "{}", none.2);
    assert!(since.elapsed() < Duration::from_secs(1));
}

/// The time is the one the manual gives, however long a call may take.
#[test]
fn a_read_is_asked_again_for_the_time_the_manual_says() {
    let code = read("console/forge/src/client.rs");
    let time = "const AGAIN: Duration = Duration::from_secs(20);";
    assert!(code.contains(time));
    assert!(code.contains("now + AGAIN.min(self.wait)"));
    let page = read("host/docs/tools-adapter.md");
    let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
    let says = "`unavailable not-sent unreachable` is asked again for up to 20 seconds";
    assert!(page.contains(says));
}

/// The cycles' places of the host in front of the folder `to`: a connection
/// past [`MAX_CYCLE`] is closed unread, as the host closes it. Each that is
/// taken is held a moment, so that the lines of the law meet.
struct Places {
    dir: TestDir,
    away: Arc<AtomicUsize>,
}

impl Places {
    fn before(to: &Path) -> Places {
        let dir = TestDir::short();
        let listener = UnixListener::bind(dir.join(Socket::Cycle.name())).unwrap();
        let (away, live) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (to, turned): (PathBuf, _) = (to.join(Socket::Cycle.name()), away.clone());
        std::thread::spawn(move || {
            for theirs in listener.incoming().map_while(Result::ok) {
                if live.fetch_add(1, Ordering::SeqCst) >= MAX_CYCLE {
                    live.fetch_sub(1, Ordering::SeqCst);
                    turned.fetch_add(1, Ordering::SeqCst);
                    continue;
                }
                let (to, live) = (to.clone(), live.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(30));
                    pass(theirs, UnixStream::connect(to).unwrap());
                    live.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Places { dir, away }
    }
}

/// Every byte of each to the other, until one ends.
fn pass(theirs: UnixStream, ours: UnixStream) {
    let copy = |mut from: UnixStream, mut into: UnixStream| {
        let _ = std::io::copy(&mut from, &mut into);
        let _ = from.shutdown(std::net::Shutdown::Both);
        let _ = into.shutdown(std::net::Shutdown::Both);
    };
    let (from, into) = (ours.try_clone().unwrap(), theirs.try_clone().unwrap());
    let back = std::thread::spawn(move || copy(from, into));
    copy(theirs, ours);
    let _ = back.join();
}

/// More cycles at once than the host has places for them, each with several
/// lines at once: every read is answered.
#[test]
fn no_read_of_several_cycles_at_once_is_lost_to_a_full_host() {
    let world = World::new().ticket(3, |t| t.title("The cycle's issue"));
    let places = std::cell::OnceCell::new();
    let cycles: Vec<Forge> = (0..MAX_CYCLE + 2)
        .map(|_| {
            Forge::through(&world, |to| {
                let one = places.get_or_init(|| Places::before(to));
                one.dir.to_path_buf()
            })
        })
        .collect();
    std::thread::scope(|scope| {
        for cycle in &cycles {
            for _ in 0..3 {
                scope.spawn(|| {
                    let line = ["issue", "view", "3", "--json", "title"];
                    for _ in 0..3 {
                        let (status, out, err) = run_gh(&cycle.sock, &line);
                        assert_eq!((status, err.as_str()), (0, ""));
                        assert!(out.contains("The cycle's issue"), "{out}");
                    }
                });
            }
        }
    });
    let away = places.get().unwrap().away.load(Ordering::SeqCst);
    assert!(away > 0, "the host was never full");
}
