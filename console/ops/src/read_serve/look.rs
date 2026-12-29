//! The look at the state of the read interface: before its port opens and each
//! minute while it is open (docs/specs/2026-12-24-read-interface.md, "An old
//! state is noticed" and "The kept log decides which keys were taken out").
//!
//! A look reads, compares and only then writes the time to `alive`. One bad
//! look says nothing yet, as a command at work can cause it: the state is bad
//! when a second one, a moment later, is bad too.

use std::fs;
use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use tehas_core::home::Home;
use tehas_core::read_folder::{alive_text, LockError, ReadFile, ReadFolder, Standing, LOCK_WAIT};
use tehas_core::{clock, exit, time};

use super::{folders, holds_no_socket, say, Refused};
use crate::read_cert::State;
use crate::read_key;

const EVERY: Duration = Duration::from_secs(60);
/// Longer than a command needs between the log's line and the list's.
const APART: Duration = Duration::from_secs(2);

/// Why the port is shut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Bad {
    /// The system does not call its clock synchronised, so nothing was
    /// compared. That passes by itself: a new start waits for it.
    Clock(String),
    /// A person has something to do first.
    State(String),
    /// The container has another folder than the one that stands there now. A
    /// new start judges that one and gives it to the container.
    Moved(String),
}

impl Bad {
    fn refused(self) -> Refused {
        match self {
            Bad::Clock(why) | Bad::Moved(why) => (exit::FAILED, why),
            Bad::State(why) => (exit::SETTINGS, why),
        }
    }
}

/// The time in Unix seconds, and whether the system trusts its clock.
pub struct Clock {
    pub now: Box<dyn Fn() -> i64 + Send>,
    pub synchronised: Box<dyn Fn() -> bool + Send>,
}

impl Clock {
    pub fn of_host() -> Clock {
        Clock {
            now: Box::new(time::now),
            synchronised: Box::new(clock::synchronised),
        }
    }
}

/// The folders that the container is given, each with its device and inode. A
/// mount holds the folder and not its name, while the look and every command go
/// by the name. So with another folder in the place of `read/` a key that is
/// taken out there would go on reading here.
///
/// It is made before the container starts: a folder that is changed before the
/// mount is then found as well as one that is changed after it.
///
/// The program and the folder of the socket are not among them. A changed one
/// does not reach the container, which goes on with the program and the socket
/// that it began with, and no key is asked for in either. An update that
/// changes the program starts the unit again.
pub(super) struct Mounted(Vec<(PathBuf, (u64, u64))>);

impl Mounted {
    pub(super) fn of(folders: &[PathBuf]) -> io::Result<Mounted> {
        let known = |folder: &PathBuf| Ok((folder.clone(), which(folder)?));
        folders
            .iter()
            .map(known)
            .collect::<Result<_, _>>()
            .map(Mounted)
    }

    /// Whether each still stands under its name.
    fn stand(&self) -> Result<(), Bad> {
        let moved = |(folder, known): &&(PathBuf, _)| which(folder).ok() != Some(*known);
        match self.0.iter().find(moved) {
            None => Ok(()),
            Some((folder, _)) => Err(Bad::Moved(format!(
                "the port is closed: {} is not the folder any more that the read server was started with",
                folder.display()
            ))),
        }
    }
}

fn which(folder: &PathBuf) -> io::Result<(u64, u64)> {
    fs::metadata(folder).map(|found| (found.dev(), found.ino()))
}

/// Whether the port may be open on this state.
fn fits(state: &State) -> Result<(), Bad> {
    let Some(why) = state.shut() else {
        return Ok(());
    };
    let why = format!("the port {why}");
    Err(match state.standing() {
        Standing::Clock => Bad::Clock(why),
        _ => Bad::State(why),
    })
}

fn once(home: &str, clock: &Clock) -> Result<(), Bad> {
    let at = Home::of_text(home);
    let folder = ReadFolder::of(&at);
    let synchronised = (clock.synchronised)();
    fits(&State::of(&folder, (clock.now)(), synchronised))?;
    if !read_key::settle_here(&at) {
        return Err(Bad::State(
            "the port stays shut: the keys cannot be trusted. tehas read-key list says why and what to do".to_string(),
        ));
    }
    holds_no_socket(&folders(home))
        .map_err(|why| Bad::State(format!("the port stays shut: {why}")))?;
    keep_time(&folder, clock, synchronised)
}

/// Write the time to `alive`, but only over one that fits it: the clock may
/// have jumped since the look, and then the look is bad. Where nothing was
/// written yet, the command that makes the first key or certificate writes it.
/// A time that cannot be written is said and is no bad look: it grows old.
fn keep_time(folder: &ReadFolder, clock: &Clock, synchronised: bool) -> Result<(), Bad> {
    let unwritten = |why: String| {
        say(&format!(
            "the time is not written to {}, and after an hour without it the port is shut: {why}",
            folder.path(ReadFile::Alive).display()
        ));
    };
    let locked = match folder.lock(LOCK_WAIT) {
        Ok(locked) => locked,
        Err(LockError::Busy) => {
            unwritten("another command holds the folder's lock".to_string());
            return Ok(());
        }
        Err(LockError::Io(e)) => {
            unwritten(e.to_string());
            return Ok(());
        }
    };
    let now = (clock.now)();
    let state = State::of(folder, now, synchronised);
    fits(&state)?;
    if state.standing() == Standing::Good {
        let done = locked.write(ReadFile::Alive, alive_text(now).as_bytes());
        done.unwrap_or_else(|e| unwritten(e.to_string()));
    }
    Ok(())
}

/// The looks at one home. The fields are open for the tests, which bring looks
/// and times of their own.
pub struct Looks {
    pub every: Duration,
    pub apart: Duration,
    pub look: Box<dyn FnMut() -> Result<(), Bad> + Send>,
}

impl Looks {
    pub fn of(home: &str, clock: Clock) -> Looks {
        let home = home.to_string();
        Looks {
            every: EVERY,
            apart: APART,
            look: Box::new(move || once(&home, &clock)),
        }
    }

    /// Good when one of two looks is, a moment apart.
    fn twice(&mut self) -> Result<(), Bad> {
        (self.look)().or_else(|_| {
            thread::sleep(self.apart);
            (self.look)()
        })
    }

    /// Wait for a clock that can be trusted, then say whether the port may
    /// open, or why not.
    pub(super) fn opens(&mut self) -> Result<(), Refused> {
        let mut is_said = false;
        loop {
            match self.twice() {
                Ok(()) => return Ok(()),
                Err(Bad::Clock(why)) if !is_said => {
                    say(&why);
                    is_said = true;
                }
                Err(Bad::Clock(_)) => {}
                Err(bad) => return Err(bad.refused()),
            }
            thread::sleep(self.apart * 4);
        }
    }

    /// Look on a thread of its own: a look may wait for a lock or a disk, and
    /// the watch over the two parts must not. The first look comes at once: the
    /// state was judged before the folders of the container were put down.
    pub(super) fn each_minute(mut self, mounted: Mounted) -> io::Result<Watching> {
        let mut look = self.look;
        self.look = Box::new(move || mounted.stand().and_then(|()| look()));
        let (ready, open) = UnixStream::pair()?;
        let (stop, stopped) = mpsc::channel::<()>();
        let (tell, found) = mpsc::channel();
        thread::Builder::new()
            .name("look".to_string())
            .spawn(move || {
                // It closes with the thread, however that ends.
                let _open = open;
                loop {
                    if let Err(bad) = self.twice() {
                        let _ = tell.send(bad.refused());
                        return;
                    }
                    if stopped.recv_timeout(self.every) != Err(RecvTimeoutError::Timeout) {
                        return;
                    }
                }
            })?;
        Ok(Watching {
            ready,
            found,
            _stop: stop,
        })
    }
}

/// The looks while the port is open. They end with the value. To wait on: it is
/// ready when they have ended, which is when the port has to close.
pub(super) struct Watching {
    ready: UnixStream,
    found: Receiver<Refused>,
    _stop: Sender<()>,
}

impl Watching {
    /// What two looks found, if they did.
    pub(super) fn found(&self) -> Option<Refused> {
        self.found.try_recv().ok()
    }
}

impl AsFd for Watching {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.ready.as_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::testdir::TestDir;
    use tehas_core::time::iso;

    const HOUR: i64 = 3600;

    /// A home with the folders of a start and a certificate made at `now`.
    fn home(name: &str, now: i64) -> (TestDir, String) {
        let (dir, home) = new_home(name);
        crate::read_cert::plant(dir.path(), now);
        (dir, home)
    }

    fn new_home(name: &str) -> (TestDir, String) {
        let dir = TestDir::new(name);
        let home = dir.path().display().to_string();
        for folder in folders(&home) {
            fs::create_dir_all(&folder).unwrap();
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        (dir, home)
    }

    fn alive(home: &str) -> PathBuf {
        ReadFolder::of(&Home::of_text(home)).path(ReadFile::Alive)
    }

    fn put_time(home: &str, at: i64) {
        let folder = ReadFolder::of(&Home::of_text(home));
        let locked = folder.lock(LOCK_WAIT).unwrap();
        locked
            .write(ReadFile::Alive, alive_text(at).as_bytes())
            .unwrap();
    }

    fn clock(now: i64, synchronised: bool) -> Clock {
        Clock {
            now: Box::new(move || now),
            synchronised: Box::new(move || synchronised),
        }
    }

    /// Looks that find these in turn, and then nothing bad.
    fn found(these: Vec<Result<(), Bad>>) -> Looks {
        let mut these = these.into_iter();
        Looks {
            every: Duration::from_millis(1),
            apart: Duration::from_millis(1),
            look: Box::new(move || these.next().unwrap_or(Ok(()))),
        }
    }

    fn bad(why: &str) -> Result<(), Bad> {
        Err(Bad::State(why.to_string()))
    }

    #[test]
    fn a_look_is_bad_when_the_next_one_is_too() {
        assert_eq!(found(vec![bad("a"), Ok(()), bad("b")]).twice(), Ok(()));
        assert_eq!(found(vec![bad("a"), bad("b")]).twice(), bad("b"));
    }

    /// The harm: a machine whose clock is right a minute after its start has no
    /// read interface until a person comes.
    #[test]
    fn a_start_waits_for_the_clock_and_for_nothing_else() {
        let clock = || Err(Bad::Clock("clock".to_string()));
        let mut looks = found(vec![clock(), clock(), clock(), clock()]);
        assert_eq!(looks.opens(), Ok(()));
        let mut looks = found(vec![clock(), clock(), bad("old"), bad("old")]);
        assert_eq!(looks.opens(), Err((78, "old".to_string())));
    }

    /// The harm: a restored machine makes its own fresh time and takes old keys.
    #[test]
    fn a_time_that_does_not_fit_is_bad_and_is_not_written_over() {
        let now = time::now();
        let (_dir, home) = home("look-old", now);
        for (at, why) in [
            (now - HOUR - 60, "more than an hour ago"),
            (now + 360, "still to come"),
        ] {
            put_time(&home, at);
            let Err(Bad::State(said)) = once(&home, &clock(now, true)) else {
                panic!("{why}")
            };
            assert!(said.contains(why), "{said}");
            assert!(said.contains("tehas read confirm"), "{said}");
            assert_eq!(fs::read_to_string(alive(&home)).unwrap(), alive_text(at));
        }
        fs::remove_file(alive(&home)).unwrap();
        let Err(Bad::State(said)) = once(&home, &clock(now, true)) else {
            panic!("no time")
        };
        assert!(said.contains("no written time"), "{said}");
        assert!(!alive(&home).exists());
    }

    #[test]
    fn a_time_that_fits_is_written_anew_and_a_new_home_gets_none() {
        let now = time::now();
        let (_dir, used) = home("look-good", now - HOUR + 60);
        assert_eq!(once(&used, &clock(now, true)), Ok(()));
        let written = fs::read_to_string(alive(&used)).unwrap();
        assert_eq!(written.trim_end(), iso(now));

        let (_dir, empty) = new_home("look-new");
        assert_eq!(once(&empty, &clock(now, true)), Ok(()));
        assert!(!alive(&empty).exists());
    }

    #[test]
    fn with_a_clock_that_is_not_synchronised_nothing_is_compared_or_written() {
        let now = time::now();
        let (_dir, home) = home("look-clock", now - 60);
        let found = once(&home, &clock(now, false));
        assert!(matches!(found, Err(Bad::Clock(_))), "{found:?}");
        let written = fs::read_to_string(alive(&home)).unwrap();
        assert_eq!(written.trim_end(), iso(now - 60));
    }

    /// The harm: the clock is put right between the look and the write, and
    /// the fresh time hides the old state from every later look.
    #[test]
    fn the_time_is_compared_again_as_it_is_written() {
        let now = time::now();
        let (_dir, home) = home("look-jump", now);
        let asked = Cell::new(0);
        let jumps = Clock {
            now: Box::new(move || {
                asked.set(asked.get() + 1);
                now + if asked.get() > 1 { 2 * HOUR } else { 0 }
            }),
            synchronised: Box::new(|| true),
        };
        let found = once(&home, &jumps);
        assert!(matches!(found, Err(Bad::State(_))), "{found:?}");
        let written = fs::read_to_string(alive(&home)).unwrap();
        assert_eq!(written.trim_end(), iso(now));
    }

    #[test]
    fn keys_that_cannot_be_trusted_and_a_pipe_in_a_folder_are_bad() {
        let now = time::now();
        let (dir, home) = home("look-keys", now);
        crate::read_key::plant_closed(dir.path());
        let Err(Bad::State(said)) = once(&home, &clock(now, true)) else {
            panic!("closed")
        };
        assert!(said.contains("tehas read-key list"), "{said}");
        let folder = ReadFolder::of(&Home::of_text(&home));
        fs::remove_file(folder.path(ReadFile::Keys)).unwrap();
        assert_eq!(once(&home, &clock(now, true)), Ok(()));

        let pipe = dir.join("logs/p");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let Err(Bad::State(said)) = once(&home, &clock(now, true)) else {
            panic!("a pipe")
        };
        assert!(said.contains("named pipe"), "{said}");
    }

    #[test]
    fn a_bad_state_is_78_and_a_wrong_clock_1_so_that_a_new_start_waits_for_it() {
        let why = || "why".to_string();
        assert_eq!(Bad::State(why()).refused(), (78, why()));
        assert_eq!(Bad::Clock(why()).refused(), (1, why()));
        assert_eq!(Bad::Moved(why()).refused(), (1, why()));
    }

    /// The harm: a machine that wakes with its memory keeps old keys for as long
    /// as nobody looks, or a command at work closes the port.
    #[test]
    fn it_looks_each_minute_and_twice_two_seconds_apart() {
        let looks = Looks::of("/nowhere", clock(0, true));
        assert_eq!(looks.every, Duration::from_secs(60));
        assert_eq!(looks.apart, Duration::from_secs(2));
    }

    /// The harm: the container has a folder that no command changes any more.
    #[test]
    fn a_folder_that_is_gone_or_another_is_not_the_one_that_was_mounted() {
        let (dir, home) = new_home("look-mounted");
        for folder in folders(&home) {
            let mounted = Mounted::of(&folders(&home)).unwrap();
            assert_eq!(mounted.stand(), Ok(()));
            // The root of each file system can have the same inode.
            let mut elsewhere = Mounted::of(&folders(&home)).unwrap();
            let known = elsewhere.0.iter_mut().find(|(at, _)| *at == folder);
            known.unwrap().1 .0 += 1;
            assert!(matches!(elsewhere.stand(), Err(Bad::Moved(_))));
            let aside = dir.join("aside");
            fs::rename(&folder, &aside).unwrap();
            let gone = mounted.stand();
            assert!(matches!(gone, Err(Bad::Moved(_))), "{folder:?}");
            fs::create_dir(&folder).unwrap();
            assert_eq!(mounted.stand(), gone);
            fs::remove_dir(&folder).unwrap();
            fs::rename(&aside, &folder).unwrap();
            assert_eq!(mounted.stand(), Ok(()));
        }
    }
}
