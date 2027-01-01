//! The operator's real `fs` port, asked directly below the grant checks:
//! an open never follows a link, at any step of a path and however the
//! path is raced, never opens a device, fifo or socket for reading, and
//! never waits on one. The kind of an entry is judged on the open handle,
//! never on an earlier look. The same table runs with openat2 forced off,
//! where every open goes through the walk one part at a time.

use crate::links;

use std::fs;
use std::os::unix::fs as unix_fs;
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use links::{ask, refuse_a_link_at, World, OUTSIDE};
use tehas_plugin_api::bindings::tehas::plugin::fs::Kind;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::port::Fs;

/// Makes a fifo at `path`: no read of the port may wait on it.
fn make_fifo(path: &Path) {
    rustix::fs::mknodat(
        rustix::fs::CWD,
        path,
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_bits_retain(0o600),
        0,
    )
    .expect("a fifo");
}

/// A racer thread that ends when dropped: `body` spins until the stop
/// flag goes up, so a panicking law never leaves it spinning.
struct Racer {
    stop: Arc<AtomicBool>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Racer {
    fn start(body: impl FnOnce(Arc<AtomicBool>) + Send + 'static) -> Racer {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = thread::spawn({
            let stop = Arc::clone(&stop);
            move || body(stop)
        });
        Racer {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Racer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// `f` on a thread of its own, and its answer within `wait`: None when
/// the call did not answer at all, which is the law's own failure for a
/// read that waited on a fifo.
fn answered_within<T: Send + 'static>(
    wait: Duration,
    f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx.recv_timeout(wait).ok()
}

#[test]
fn a_link_at_any_step_of_the_path_is_refused_never_followed() {
    for step in ["a", "a/b", "a/b/c.txt"] {
        refuse_a_link_at(step);
    }
}

#[test]
fn a_link_swapped_in_after_the_look_is_not_followed() {
    let world = World::new();
    let file = world.out().join("a/b/c.txt");
    let sentinel = world.sentinel();
    let racer = Racer::start(move |stop| {
        while !stop.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&file);
            let _ = unix_fs::symlink(&sentinel, &file);
            let _ = fs::remove_file(&file);
            let _ = fs::write(&file, b"the file");
        }
    });
    let mut files = world.files();
    for round in 0..10_000 {
        if let Ok(bytes) = files.read(&ask("/out/a/b/c.txt")) {
            assert!(
                !bytes.windows(OUTSIDE.len()).any(|w| w == OUTSIDE),
                "read {round} came through a link swapped in after the look"
            );
        }
    }
    drop(racer);
    assert_eq!(
        fs::read(world.sentinel()).expect("the sentinel stays a file"),
        OUTSIDE,
        "a read opened through a swapped link"
    );
}

#[test]
fn a_listing_never_enters_a_directory_swapped_for_a_link() {
    let world = World::new();
    let d = world.out().join("d");
    fs::create_dir_all(&d).expect("the listed directory");
    fs::write(d.join("f"), b"f").expect("a file in it");
    let hidden = world.keep.path().join("hidden");
    fs::create_dir_all(&hidden).expect("the directory behind the link");
    fs::write(hidden.join("secret"), OUTSIDE).expect("bytes behind the link");
    // Sibling directories stretch the listing's own step between naming
    // `d` a directory and opening it again, so the racer's swap lands in
    // it often: that step is the whole window a check and a later open
    // leave, and it is the one the law closes.
    for n in 0..300 {
        fs::create_dir_all(world.out().join(format!("p{n:03}"))).expect("a sibling");
    }
    // The racer stands `d` as a directory and as a link to `hidden` in
    // turn, on every round of its loop: the listing must classify a
    // directory and enter the link that stands in its place a moment
    // later, and answer nothing from behind it.
    let racer = Racer::start(move |stop| {
        let mut link = true;
        while !stop.load(Ordering::Relaxed) {
            let _ = fs::remove_file(&d);
            let _ = fs::remove_dir_all(&d);
            if link {
                let _ = unix_fs::symlink(&hidden, &d);
                // Stand in the link's shape long enough for a
                // listing that read the parent a moment ago to
                // open this name again while it is still a link.
                thread::sleep(Duration::from_micros(150));
            } else {
                let _ = fs::create_dir(&d);
                let _ = fs::write(d.join("f"), b"f");
            }
            link = !link;
        }
    });
    let mut files = world.files();
    for round in 0..2_000 {
        if let Ok(entries) = files.list(&ask("/out"), true) {
            for entry in entries {
                assert!(
                    !entry.path.starts_with("/out/d/secret"),
                    "listing {round} entered a directory swapped for a link: {}",
                    entry.path
                );
                assert!(
                    entry.path.starts_with("/out/"),
                    "listing {round} left its root: {}",
                    entry.path
                );
            }
        }
    }
    drop(racer);
}

#[test]
fn a_fifo_or_socket_in_a_root_is_refused_without_waiting() {
    let world = World::new();
    make_fifo(&world.out().join("pipe"));
    let sock = world.out().join("sock");
    let _listener = UnixListener::bind(&sock).expect("a socket in /out");
    let given = world.keep.path().join("given/12");
    make_fifo(&given.join("pipe"));
    for name in ["/out/pipe", "/out/sock", "/given/12/pipe"] {
        // One read refused within the time shows that none waits: a busy
        // machine can hold up any one, and a wait would be in each.
        let at_once = (0..20).any(|_| {
            let start = Instant::now();
            let mut files = world.files();
            let answer = answered_within(Duration::from_secs(5), move || files.read(&ask(name)));
            let took = start.elapsed();
            let answer = answer.expect("a read waited on an open instead of refusing");
            assert!(
                matches!(answer, Err(Error::Refused(_))),
                "the read of {name} was not refused: {answer:?}"
            );
            took < Duration::from_millis(100)
        });
        assert!(at_once, "no read of {name} was refused at once");
    }
    // Nothing stands waiting anywhere: the port goes on answering.
    let mut files = world.files();
    assert_eq!(
        files
            .read(&ask("/out/a/b/plain"))
            .expect("the port answers after the refusals"),
        b"plain"
    );
}

#[test]
fn the_kind_is_judged_on_the_open_handle() {
    let world = World::new();
    let at = world.out().join("a/b/kind");
    let hold = world.out().join("a/b/hold");
    let alt = world.out().join("a/b/alt");
    fs::write(&at, b"the bytes").expect("the file");
    fs::create_dir_all(&alt).expect("the directory the file is swapped with");
    fs::write(alt.join("inside"), b"dir bytes").expect("bytes no read may answer");
    let racer = Racer::start({
        let (at, hold, alt) = (at.clone(), hold.clone(), alt.clone());
        move |stop| {
            while !stop.load(Ordering::Relaxed) {
                let is_file = fs::symlink_metadata(&at).is_ok_and(|m| m.is_file());
                if is_file {
                    let _ = fs::rename(&at, &hold);
                    let _ = fs::rename(&alt, &at);
                } else {
                    let _ = fs::rename(&at, &alt);
                    let _ = fs::rename(&hold, &at);
                }
            }
        }
    });
    let mut files = world.files();
    for round in 0..5_000 {
        if let Ok(bytes) = files.read(&ask("/out/a/b/kind")) {
            assert_eq!(
                bytes, b"the bytes",
                "read {round} answered the bytes of what the open found, not of the file it asked for"
            );
        }
    }
    drop(racer);

    // The same race with a fifo: the read must refuse the handle, never
    // open the fifo for reading and wait for a writer. The race stands
    // again with the file there and the fifo beside it.
    for name in [&at, &hold, &alt] {
        if fs::symlink_metadata(name).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir_all(name);
        } else {
            let _ = fs::remove_file(name);
        }
    }
    fs::create_dir_all(&alt).expect("the directory is there again");
    fs::write(&at, b"the bytes").expect("the file stands again");
    let fifo = world.out().join("a/b/fifo");
    make_fifo(&fifo);
    let racer = Racer::start(move |stop| {
        while !stop.load(Ordering::Relaxed) {
            let is_file = fs::symlink_metadata(&at).is_ok_and(|m| m.is_file());
            if is_file {
                let _ = fs::rename(&at, &hold);
                let _ = fs::rename(&fifo, &at);
            } else {
                let _ = fs::rename(&at, &fifo);
                let _ = fs::rename(&hold, &at);
            }
        }
    });
    let mut waited = false;
    for _ in 0..50 {
        let mut files = world.files();
        let answer = answered_within(Duration::from_secs(2), move || {
            files.read(&ask("/out/a/b/kind"))
        });
        match answer {
            None => {
                waited = true;
                break;
            }
            Some(Ok(bytes)) => assert_eq!(
                bytes, b"the bytes",
                "a read answered the bytes of the wrong entry"
            ),
            Some(Err(Error::Missing(_))) | Some(Err(Error::Refused(_))) => {}
            Some(Err(why)) => panic!("the read of the swapped kind: {why:?}"),
        }
    }
    drop(racer);
    assert!(
        !waited,
        "a read opened a fifo for reading and waited for a writer"
    );
}

/// A fifo whose writer stands blocked in `open` waits for a reader: the
/// port attaches to nothing when it judges the entry, so the writer
/// stays blocked and the read is refused by name.
#[test]
fn a_fifo_with_a_writer_blocked_in_open_stays_blocked_and_is_refused() {
    let world = World::new();
    let fifo = world.out().join("pipe");
    make_fifo(&fifo);
    // One writer, blocked in its open until some reader comes.
    let writing = Arc::new(AtomicBool::new(false));
    let went = writing.clone();
    let at = fifo.clone();
    let writer = thread::spawn(move || {
        let opened = fs::OpenOptions::new().write(true).open(&at);
        went.store(true, Ordering::SeqCst);
        opened
    });
    // The writer takes the field first: the port comes to a fifo that
    // holds a writer in its open and has no reader yet.
    thread::sleep(Duration::from_millis(300));
    assert!(
        !writing.load(Ordering::Relaxed),
        "the writer found a reader before the port came"
    );
    let mut files = world.files();
    let answer = answered_within(Duration::from_secs(2), move || {
        files.read(&ask("/out/pipe"))
    });
    let Some(Err(Error::Refused(_))) = answer else {
        panic!("the port read a fifo with a blocked writer: {answer:?}");
    };
    // Nothing attached: the writer stands blocked still.
    thread::sleep(Duration::from_millis(300));
    assert!(
        !writing.load(Ordering::Relaxed),
        "the port attached to the fifo and woke the blocked writer"
    );
    // A reader of the law's own ends the writer's wait.
    rustix::fs::openat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::OFlags::RDONLY.union(rustix::fs::OFlags::NONBLOCK),
        rustix::fs::Mode::empty(),
    )
    .expect("a reader for the blocked writer");
    writer
        .join()
        .expect("the writer ends")
        .expect("the writer opened at last");
}

/// A stat of a fifo whose writer stands blocked in `open` attaches to
/// nothing: it judges the entry on an `O_PATH` handle, so the writer
/// stays blocked and the kind answers from the handle.
#[test]
fn a_stat_of_a_fifo_leaves_a_blocked_writer_blocked_and_answers_the_kind() {
    let world = World::new();
    let fifo = world.out().join("pipe");
    make_fifo(&fifo);
    // One writer, blocked in its open until some reader comes.
    let writing = Arc::new(AtomicBool::new(false));
    let went = writing.clone();
    let at = fifo.clone();
    let writer = thread::spawn(move || {
        let opened = fs::OpenOptions::new().write(true).open(&at);
        went.store(true, Ordering::SeqCst);
        opened
    });
    // The writer takes the field first: the port comes to a fifo that
    // holds a writer in its open and has no reader yet.
    thread::sleep(Duration::from_millis(300));
    assert!(
        !writing.load(Ordering::Relaxed),
        "the writer found a reader before the port came"
    );
    let mut files = world.files();
    let answer = answered_within(Duration::from_secs(2), move || {
        files.stat(&ask("/out/pipe"))
    });
    let Some(Ok(stat)) = answer else {
        panic!("the port did not answer the kind of the fifo: {answer:?}");
    };
    assert_eq!(
        stat.kind,
        Kind::Other,
        "the fifo was not named by its kind: {stat:?}"
    );
    // Nothing attached: the writer stands blocked still.
    thread::sleep(Duration::from_millis(300));
    assert!(
        !writing.load(Ordering::Relaxed),
        "the port attached to the fifo and woke the blocked writer"
    );
    // A reader of the law's own ends the writer's wait.
    rustix::fs::openat(
        rustix::fs::CWD,
        &fifo,
        rustix::fs::OFlags::RDONLY.union(rustix::fs::OFlags::NONBLOCK),
        rustix::fs::Mode::empty(),
    )
    .expect("a reader for the blocked writer");
    writer
        .join()
        .expect("the writer ends")
        .expect("the writer opened at last");
}
