//! How a command of the workspace runs a program: under a bound, with what it
//! printed and how it ended, and what a failed call of the state store says.
//! The poll's calls and a cycle's go through here, so the two read one failure
//! the same way.

use crate::broken_off::Said;
use crate::exit;
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// The refused status, in the i32 shape a call's exit status comes in. The
/// number has its owner in `crate::exit`.
const SETTINGS_RC: i32 = exit::SETTINGS as i32;

/// Between the TERM and the KILL of a bounded call: a program that reads a
/// signal gets this long.
pub const GRACE: Duration = Duration::from_secs(10);

/// The bound of a cycle's calls of the site that name none of their own: long
/// past any answer, so a call that hangs ends.
pub const SITE_BOUND: Duration = Duration::from_secs(120);

/// The most calls of one `store batch`. The store refuses a request of more
/// calls with 64, and the poll asks in runs of this size.
pub const STORE_BATCH_CALLS: usize = 512;

/// What a call gave: its exit status and what it printed, or None when it
/// could not be run or ran out of time.
pub struct Ran {
    pub status: Option<i32>,
    pub out: String,
    pub err: String,
    /// Set when a bounded read gave up on the answer at its ceiling, which is
    /// the answer of a program that printed more than the caller would hold.
    pub truncated: bool,
    /// Set when a stream of the program could not be read to its end: an
    /// empty `out` is then no answer of the program's, and the call is owed
    /// another try.
    pub unread: bool,
}

/// What stands behind the name of a program that could not be started.
const NOT_STARTED: &str = " could not be run";

impl Ran {
    fn of(program: &str, ended: Option<Ended>) -> Ran {
        let Some(ended) = ended else {
            return Ran {
                status: None,
                out: String::new(),
                err: format!("{program}{NOT_STARTED}"),
                truncated: false,
                unread: false,
            };
        };
        let text = |stream: &Stream| String::from_utf8_lossy(&stream.bytes).into_owned();
        Ran {
            status: ended.status,
            out: text(&ended.out),
            err: text(&ended.err),
            truncated: ended.out.over,
            unread: !ended.out.read || !ended.err.read,
        }
    }

    pub fn ok(&self) -> bool {
        self.status == Some(0)
    }

    /// Whether it ended well and was read to its end.
    pub fn whole(&self) -> bool {
        self.ok() && !self.unread
    }

    /// What it printed, where it is whole.
    pub fn answer(self) -> Option<String> {
        self.whole().then_some(self.out)
    }

    /// [`Ran::answer`] as `$(...)` of a shell gives it, without the ends of line
    /// behind it.
    pub fn printed(self) -> Option<String> {
        let mut said = self.answer()?;
        said.truncate(said.trim_end_matches('\n').len());
        Some(said)
    }

    /// The status as `timeout` in a shell gives it: 124 past the bound, and for one
    /// that ended well and was not read to its end. One that did not start has 127, also
    /// where it may not be executed, for which timeout has 126.
    pub fn code(&self) -> i32 {
        match self.status {
            Some(0) if self.unread => 124,
            Some(rc) => rc,
            None if self.not_started() => 127,
            None => 124,
        }
    }

    /// Whether there was no such program, or it could not be started.
    pub fn not_started(&self) -> bool {
        self.status.is_none() && self.out.is_empty() && self.err.ends_with(NOT_STARTED)
    }
}

/// Run a program with a bound, its standard input closed.
pub fn run(program: &str, args: &[String], bound: Duration) -> Ran {
    run_input(program, args, None, bound)
}

/// Run a program with a bound, given `input` on its standard input.
pub fn run_input(program: &str, args: &[String], input: Option<&str>, bound: Duration) -> Ran {
    run_input_env(program, args, input, bound, &[])
}

/// run_input for the attachment checker's child: the environment is cleared
/// and only [`crate::attach_env::NAMES`] passes, so no token or key of the
/// caller's environment rides the start. The pairs of `extra` are set after
/// that: the caller's own words for the child, never the parent's.
pub fn run_input_closed_env(
    program: &str,
    args: &[String],
    input: Option<&str>,
    bound: Duration,
    extra: &[(&OsStr, &OsStr)],
) -> Ran {
    run_capped(
        Path::new(program),
        args,
        input,
        Caps {
            bound,
            grace: GRACE,
            ceiling: None,
        },
        extra,
        true,
    )
}

/// The pairs of text become the pairs of the child's environment.
fn pairs<'a>(extra: &'a [(&str, &str)]) -> Vec<(&'a OsStr, &'a OsStr)> {
    extra
        .iter()
        .map(|(k, v)| (k.as_ref(), v.as_ref()))
        .collect()
}

/// The asker's start: a bounded call of a named program with its standard
/// input closed, its answer and its cause piped for the reading, and the
/// environment as it stands plus the caller's `extra`.
pub fn run_bound(
    program: &Path,
    args: &[String],
    bound: Duration,
    extra: &[(&OsStr, &OsStr)],
) -> Ran {
    run_capped(
        program,
        args,
        None,
        Caps {
            bound,
            grace: GRACE,
            ceiling: None,
        },
        extra,
        false,
    )
}

/// run_bound with the child's environment cleared and held to exactly
/// `extra`: the ask of a caller that hands in its own environment, as the
/// setup road hands its vars to the token command.
pub fn run_bound_closed(
    program: &Path,
    args: &[String],
    bound: Duration,
    extra: &[(&OsStr, &OsStr)],
) -> Ran {
    run_capped(
        program,
        args,
        None,
        Caps {
            bound,
            grace: GRACE,
            ceiling: None,
        },
        extra,
        true,
    )
}

/// run_input with extra variables in the child's environment, each a name and
/// its value. A poll gives every gh call it makes the token it took once.
pub fn run_input_env(
    program: &str,
    args: &[String],
    input: Option<&str>,
    bound: Duration,
    extra: &[(&str, &str)],
) -> Ran {
    run_full(program, args, input, bound, GRACE, extra)
}

/// run_input_env with the grace its caller gives. A program that ignores TERM,
/// as gh does in a report that ignores it, is killed when the grace ends.
pub fn run_full(
    program: &str,
    args: &[String],
    input: Option<&str>,
    bound: Duration,
    grace: Duration,
    extra: &[(&str, &str)],
) -> Ran {
    run_capped(
        Path::new(program),
        args,
        input,
        Caps {
            bound,
            grace,
            ceiling: None,
        },
        &pairs(extra),
        false,
    )
}

/// A command that its caller made, run to its end or its bound.
pub fn read(cmd: Command, bound: Duration) -> Ran {
    read_grace(cmd, bound, GRACE)
}

/// The same with the grace its caller gives.
pub fn read_grace(cmd: Command, bound: Duration, grace: Duration) -> Ran {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let caps = Caps {
        bound,
        grace,
        ceiling: None,
    };
    Ran::of(&program, run_read(cmd, None, caps))
}

/// [`read`] for a command that a person waits for at a terminal: it stays in the group
/// of who asks, so a Ctrl-C ends it too. At its bound the program alone is ended, and
/// what it left running is not.
pub fn read_beside(mut cmd: Command, bound: Duration) -> Ran {
    let program = cmd.get_program().to_string_lossy().into_owned();
    let caps = Caps {
        bound,
        grace: GRACE,
        ceiling: None,
    };
    Ran::of(&program, run_in(&mut cmd, None, caps, false))
}

/// The times and the cap of one capped run, riding together: the bound, the
/// grace between TERM and KILL, and the ceiling on the bytes of the answer
/// when there is one.
pub(crate) struct Caps {
    pub bound: Duration,
    pub grace: Duration,
    pub ceiling: Option<u64>,
}

/// run_full, its standard output held to the ceiling of its `caps` when there
/// is one. What comes past it is read and dropped, so the program is not
/// held up.
fn run_capped(
    program: &Path,
    args: &[String],
    input: Option<&str>,
    caps: Caps,
    extra: &[(&OsStr, &OsStr)],
    closed: bool,
) -> Ran {
    let mut cmd = Command::new(program);
    cmd.args(args);
    if closed {
        crate::attach_env::close(&mut cmd);
    }
    for (k, v) in extra {
        cmd.env(k, v);
    }
    Ran::of(&program.display().to_string(), run_read(cmd, input, caps))
}

/// What a stream of a program gave: as much as is kept, whether there was more, and
/// whether it was read to its end.
#[derive(Default)]
pub(crate) struct Stream {
    pub bytes: Vec<u8>,
    pub over: bool,
    pub read: bool,
    closed: bool,
}

/// How a program ended, as [`wait`] says it, and what it printed.
pub(crate) struct Ended {
    pub status: Option<i32>,
    pub out: Stream,
    pub err: Stream,
}

/// Run `cmd` and read what it prints, `ceiling` bytes of its standard output at most.
/// None when it could not be started. It comes back at the latest a grace after its
/// bound and the time a KILL takes, whatever the program leaves running: a helper that
/// holds its streams gets a TERM with the group at the bound and a KILL a grace later,
/// and one in a session of its own is not waited for.
pub(crate) fn run_read(mut cmd: Command, input: Option<&str>, caps: Caps) -> Option<Ended> {
    use std::os::unix::process::CommandExt;
    // A group of its own, as run_grace_env: a program that starts another one
    // leaves it holding the pipes when it goes, so the group is signalled
    // rather than the child alone.
    run_in(cmd.process_group(0), input, caps, true)
}

/// `cmd` run and read, `leads` a group of its own or not.
fn run_in(cmd: &mut Command, input: Option<&str>, caps: Caps, leads: bool) -> Option<Ended> {
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .ok()?;
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let text = text.to_string();
        std::thread::spawn(move || {
            use std::io::Write;
            let _ = stdin.write_all(text.as_bytes());
            // The pipe is closed when the words are written: a reader that
            // waits for the end of the request would wait for this otherwise.
            let _ = stdin.flush();
            drop(stdin);
        });
    }
    let began = Instant::now();
    let out = Reading::of(child.stdout.take(), caps.ceiling);
    let err = Reading::of(child.stderr.take(), Some(MOST_ERR));
    let status = wait(&mut child, caps.bound, caps.grace, leads);
    // One that did not heed the TERM: its group has had it, and its grace.
    let forced = began.elapsed() >= caps.bound.saturating_add(caps.grace);
    let read_by = |end: Duration| {
        while !(out.ended() && err.ended()) {
            let left = end.saturating_sub(began.elapsed());
            if left.is_zero() {
                return false;
            }
            std::thread::sleep(left.min(Duration::from_millis(2)));
        }
        true
    };
    let group = format!("-{}", child.id());
    let mut whole = [true; 2];
    if !read_by(caps.bound) {
        // What a helper that is ended had still to say is not known, on the
        // stream that it held.
        whole = [out.ended(), err.ended()];
        let mut killed = caps.bound.saturating_add(caps.grace);
        // A program that ran out of its time has had the TERM.
        if leads && status.is_some() && !forced {
            killed = began.elapsed().saturating_add(caps.grace);
            signal("-TERM", &group);
        }
        if leads && !read_by(killed) {
            signal("-KILL", &group);
            read_by(began.elapsed() + KILLED);
        }
    }
    let taken = |reading: &Reading, whole: bool| {
        let mut stream = reading.taken();
        stream.read &= whole;
        stream
    };
    Some(Ended {
        status,
        out: taken(&out, whole[0]),
        err: taken(&err, whole[1]),
    })
}

/// The most that is kept of what a program says on its standard error.
const MOST_ERR: u64 = 4 << 20;

/// How long the streams of a group that was killed may take to end.
const KILLED: Duration = Duration::from_secs(1);

/// A stream that is read on a thread of its own, which nobody has to wait for.
struct Reading(Arc<Mutex<Stream>>, std::thread::JoinHandle<()>);

impl Reading {
    fn of(from: Option<impl Read + Send + 'static>, most: Option<u64>) -> Reading {
        let kept = Arc::new(Mutex::new(Stream::default()));
        let to = Arc::clone(&kept);
        let thread = std::thread::spawn(move || match from {
            Some(mut from) => drain(&mut from, most, &to),
            None => locked(&to).read = true,
        });
        Reading(kept, thread)
    }

    fn ended(&self) -> bool {
        self.1.is_finished()
    }

    /// What it has read by now. What still comes is dropped.
    fn taken(&self) -> Stream {
        let closed = Stream {
            closed: true,
            ..Stream::default()
        };
        std::mem::replace(&mut locked(&self.0), closed)
    }
}

fn locked(stream: &Mutex<Stream>) -> MutexGuard<'_, Stream> {
    stream.lock().unwrap_or_else(|e| e.into_inner())
}

/// Read all of a stream into `to`, which keeps `most` bytes of it. What comes past
/// them is dropped, so the program is not held up.
fn drain(from: &mut impl Read, most: Option<u64>, to: &Mutex<Stream>) {
    let most = most.map_or(usize::MAX, |most| {
        usize::try_from(most).unwrap_or(usize::MAX)
    });
    let mut part = vec![0; 64 << 10];
    loop {
        match from.read(&mut part) {
            Ok(0) => return locked(to).read = true,
            Ok(n) => {
                let mut to = locked(to);
                if to.closed {
                    continue;
                }
                let kept = n.min(most - to.bytes.len());
                to.bytes.extend_from_slice(&part[..kept]);
                to.over |= kept < n;
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return,
        }
    }
}

/// How long the output of a command that has ended is still read: what a program that
/// it left behind holds open is not waited for beyond this.
pub(crate) const AFTER: Duration = Duration::from_secs(5);

/// The status of a command as a shell gives it.
fn shells(status: std::process::ExitStatus) -> i32 {
    use std::os::unix::process::ExitStatusExt;
    status
        .code()
        .unwrap_or_else(|| 128 + status.signal().unwrap_or(0))
}

/// What was read of a stream until a moment.
struct Told {
    said: Vec<u8>,
    /// There was more than it was to keep.
    cut: bool,
    /// The stream had ended by then.
    whole: bool,
}

/// A stream that is read on a thread of its own while its command runs, `most` bytes of
/// it at most. Past them it is closed, so a command that goes on writing gets a SIGPIPE
/// and no reader.
struct Heard {
    said: Arc<Mutex<(Vec<u8>, bool)>>,
    over: std::sync::mpsc::Receiver<std::io::Result<()>>,
}

impl Heard {
    fn of(mut from: impl Read + Send + 'static, most: usize) -> Heard {
        let said = Arc::new(Mutex::new((Vec::new(), false)));
        let (done, over) = std::sync::mpsc::channel();
        let into = Arc::clone(&said);
        std::thread::spawn(move || {
            let mut part = [0u8; 8192];
            let ended = loop {
                match from.read(&mut part) {
                    Ok(0) => break Ok(()),
                    Ok(n) => {
                        let mut kept = into.lock().unwrap_or_else(|e| e.into_inner());
                        let room = most - kept.0.len();
                        kept.0.extend_from_slice(&part[..n.min(room)]);
                        if n > room {
                            kept.1 = true;
                            break Ok(());
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => break Err(e),
                }
            };
            drop(from);
            let _ = done.send(ended);
        });
        Heard { said, over }
    }

    /// What was read by `until`. Err: a read failed, which is no answer.
    fn by(self, until: Instant) -> std::io::Result<Told> {
        let left = until.saturating_duration_since(Instant::now());
        let whole = match self.over.recv_timeout(left) {
            Ok(ended) => ended.map(|()| true)?,
            Err(_) => false,
        };
        let mut said = self.said.lock().unwrap_or_else(|e| e.into_inner());
        Ok(Told {
            said: std::mem::take(&mut said.0),
            cut: said.1,
            whole,
        })
    }
}

/// `from` read, `most` bytes of it at most, until `child` has ended and [`AFTER`] is
/// over: its status, and what [`Heard::by`] gives. What the command itself wrote is in
/// the pipe when it ends, so only the words of a program that it left behind can be
/// missing.
fn until_its_end(
    child: &mut std::process::Child,
    from: impl Read + Send + 'static,
    most: usize,
) -> std::io::Result<(i32, Told)> {
    let heard = Heard::of(from, most);
    let status = child.wait()?;
    Ok((shells(status), heard.by(Instant::now() + AFTER)?))
}

/// Both streams of a command as one text, `most` bytes of it at most, with its status
/// and whether the text was cut. Its own end ends the wait: a program that it left
/// behind keeps the pipe open, and is not waited for. Err: it could not be started. The
/// command has a limit of its own, or the person who waits for it is one.
pub fn both_until_its_end(cmd: &mut Command, most: usize) -> std::io::Result<(i32, Vec<u8>, bool)> {
    let (from, to) = std::io::pipe()?;
    cmd.stdout(to.try_clone()?).stderr(to);
    let child = cmd.spawn();
    // The command holds the writers; the read ends only once they are closed.
    cmd.stdout(Stdio::null()).stderr(Stdio::null());
    let (rc, told) = until_its_end(&mut child?, from, most)?;
    Ok((rc, told.said, told.cut))
}

/// The same of its standard output alone, all of it, and whether the output ended too:
/// where it did not, a program that was left behind holds it, and there may be more.
pub fn out_until_its_end(cmd: &mut Command) -> std::io::Result<(i32, Vec<u8>, bool)> {
    let mut child = cmd.stdout(Stdio::piped()).spawn()?;
    let Some(from) = child.stdout.take() else {
        return Err(std::io::Error::other("it has no output to read"));
    };
    let (rc, told) = until_its_end(&mut child, from, usize::MAX)?;
    Ok((rc, told.said, told.whole))
}

/// Why an answer is none, though its command ended well.
pub const HELD: &str =
    "a program that it left running holds its output, so its answer may not be whole";

/// The answer of a command, its standard output, and what it said on its standard error.
/// Err also where it ended well and its output did not end with it: such an answer may not
/// be whole. A program left behind may hold the standard error for as long as it likes. Both
/// are read until the command has ended and [`AFTER`] is over, and no longer.
pub fn answer_until_its_end(cmd: &mut Command) -> std::io::Result<(i32, Vec<u8>, Said)> {
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (Some(out), Some(err)) = (child.stdout.take(), child.stderr.take()) else {
        return Err(std::io::Error::other("it has no output to read"));
    };
    let (answer, words) = (Heard::of(out, usize::MAX), Heard::of(err, usize::MAX));
    let rc = shells(child.wait()?);
    let until = Instant::now() + AFTER;
    let answer = answer.by(until)?;
    if rc == 0 && !answer.whole {
        return Err(std::io::Error::other(HELD));
    }
    let words = words.by(until)?;
    let said = Said::of(&words.said, words.whole && answer.whole);
    Ok((rc, answer.said, said))
}

/// The same of its standard error, each line given to `each` as it comes. `each` may take
/// its time: every line that came until [`AFTER`] is over reaches it, and none later, so
/// a program that was left behind and goes on talking holds nobody.
pub fn errors_until_its_end(cmd: &mut Command, mut each: impl FnMut(&str)) -> std::io::Result<i32> {
    use std::io::BufRead;
    use std::sync::mpsc::RecvTimeoutError::{Disconnected, Timeout};
    let mut child = cmd.stderr(Stdio::piped()).spawn()?;
    let (to, lines) = std::sync::mpsc::channel();
    if let Some(from) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(from)
                .split(b'\n')
                .map_while(Result::ok)
            {
                if to.send((Instant::now(), line)).is_err() {
                    return;
                }
            }
        });
    }
    let mut until: Option<Instant> = None;
    loop {
        match lines.recv_timeout(Duration::from_millis(50)) {
            Ok((came, _)) if until.is_some_and(|until| came > until) => break,
            Ok((_, line)) => each(&String::from_utf8_lossy(&line)),
            Err(Timeout) if until.is_some_and(|until| Instant::now() > until) => break,
            Err(Timeout) => {}
            Err(Disconnected) => break,
        }
        if until.is_none() && child.try_wait()?.is_some() {
            until = Some(Instant::now() + AFTER);
        }
    }
    child.wait().map(shells)
}

/// run_input_env with a ceiling on what the program prints. Its standard output
/// is read only up to `ceiling` bytes plus one: an answer that goes past the
/// ceiling is of no use to the poll, and the poll does not hold it. A program
/// that prints no end of bytes is killed by the bound, as any other is.
/// `store batch` is the program this exists for: it bounds its request and not
/// its answer, and one legal read of the store can print the whole of a brief.
pub fn run_input_bounded(
    program: &str,
    args: &[String],
    input: Option<&str>,
    bound: Duration,
    extra: &[(&str, &str)],
    ceiling: u64,
) -> Ran {
    run_capped(
        Path::new(program),
        args,
        input,
        Caps {
            bound,
            grace: GRACE,
            ceiling: Some(ceiling),
        },
        &pairs(extra),
        false,
    )
}

/// Run a program with a bound and no pipe: nothing it leaves running can hold
/// the poll. Its output goes to `out`, or nowhere.
pub fn run_quiet(
    program: &str,
    args: &[String],
    out: Option<std::fs::File>,
    bound: Duration,
) -> Option<i32> {
    // As the bash runs its host commands: timeout -k 5.
    run_grace(program, args, out, bound, Duration::from_secs(5))
}

/// run_quiet with the grace between TERM and KILL its caller gives, as
/// `timeout -k <grace>`. The program runs in a group of its own, and the
/// signals go to the group, as timeout sends them: what it started goes too.
pub fn run_grace(
    program: &str,
    args: &[String],
    out: Option<std::fs::File>,
    bound: Duration,
    grace: Duration,
) -> Option<i32> {
    run_grace_env(program, args, out, bound, grace, &[])
}

/// run_grace with extra variables in the child's environment, each a name and
/// its value, as `run_input_env` gives them: the poll gives the commands it
/// starts at its end the token it took once, so their gh calls run no token
/// program of their own.
pub fn run_grace_env(
    program: &str,
    args: &[String],
    out: Option<std::fs::File>,
    bound: Duration,
    grace: Duration,
    extra: &[(&str, &str)],
) -> Option<i32> {
    use std::os::unix::process::CommandExt;
    let mut cmd = Command::new(program);
    cmd.args(args);
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(out.map_or_else(Stdio::null, Stdio::from))
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    wait(&mut child, bound, grace, true)
}

/// The first look at a child that has not ended comes 1 ms on, and each
/// look after it waits twice as long, up to 20 ms: most children a poll starts
/// end in a few ms and are seen then, and a long one is looked at 50 times a
/// second, as with a fixed tick of 20 ms.
const FIRST_TICK: Duration = Duration::from_millis(1);
const LAST_TICK: Duration = Duration::from_millis(20);

/// The child's exit status, 128 and the signal for one a signal ended, as
/// a shell gives it; None when it outlived its bound and was stopped. With
/// `group`, the child leads a group of its own and the group is signalled.
pub fn wait(
    child: &mut std::process::Child,
    bound: Duration,
    grace: Duration,
    group: bool,
) -> Option<i32> {
    use std::os::unix::process::ExitStatusExt;
    let began = Instant::now();
    let target = if group {
        format!("-{}", child.id())
    } else {
        child.id().to_string()
    };
    let mut tick = FIRST_TICK;
    loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code().or_else(|| s.signal().map(|g| 128 + g)),
            Ok(None) if began.elapsed() < bound => {
                std::thread::sleep(tick);
                tick = (tick * 2).min(LAST_TICK);
            }
            _ => {
                // As timeout -k: TERM first, so a docker client stops its
                // container, and KILL when it is still there after the grace.
                signal("-TERM", &target);
                let gone = Instant::now();
                while gone.elapsed() < grace {
                    if let Ok(Some(_)) = child.try_wait() {
                        // Out of time and ended by TERM: timeout's 124.
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                if let Ok(Some(_)) = child.try_wait() {
                    break None;
                }
                if group {
                    signal("-KILL", &target);
                }
                let _ = child.kill();
                let _ = child.wait();
                // One that had to be killed: timeout -k answers 137.
                break Some(137);
            }
        }
    }
}

/// Send `signal` to `target`, a process or, with a `-` before it, a group.
fn signal(signal: &str, target: &str) {
    let _ = Command::new("kill")
        .args([signal, "--", target])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// The first word of the store's line, as every caller takes it:
/// the text after `store: `, of lowercase letters, digits of the alphabet, `_`
/// and `-`. Nothing when the line is not the store's own, which is the case a
/// refusal of rc 1 turns into `garbled` rather than a word of nothing.
pub fn word_of(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("store: ")?;
    let end = rest
        .find(|c: char| !(c.is_ascii_lowercase() || c == '_' || c == '-'))
        .unwrap_or(rest.len());
    if end == 0 {
        return None;
    }
    Some(&rest[..end])
}

/// What one run of the store gave: the exit and the word and line to report,
/// for the answer of a single call and of a batch alike. 124 and 137 are the
/// timeout, 126 and 127 the program that is not there, and a refusal of 1
/// always names its word. This is the one place that reads it. `what` is the
/// verb, or `batch`, in the lines.
pub fn store_failure(
    what: &str,
    r: &Ran,
    bound: Duration,
    store: &str,
) -> Option<(i32, String, String)> {
    let secs = bound.as_secs();
    let named = |rc: i32, word: &str, line: String| Some((rc, word.to_string(), line));
    match r.status {
        // The program could not be run at all: the answer of the bash's own
        // `command -v` test, which is the one a poll whose store was never
        // installed can give.
        None => named(
            1,
            "timeout",
            format!("store: timeout: {what} did not answer in {secs} s"),
        ),
        Some(126 | 127) => named(
            SETTINGS_RC,
            "absent",
            format!("store: absent: {store} could not be run"),
        ),
        // Its answer was lost on the way and not refused: busy's and
        // timeout's rc, so the caller asks again.
        Some(_) if r.unread => named(
            1,
            "timeout",
            format!("store: timeout: {what}'s answer could not be read"),
        ),
        Some(0) => None,
        Some(rc @ (1 | 64 | SETTINGS_RC)) => {
            // The bash merges the error stream into the answer, so either of
            // them carries the store's own line.
            let text = if r.err.is_empty() { &r.out } else { &r.err };
            let first = text.lines().next().unwrap_or("").to_string();
            match word_of(&first) {
                // A refusal always names its word; the caller's branch hangs on
                // it, so one that does not is no answer to read.
                None if rc == 1 => named(
                    SETTINGS_RC,
                    "garbled",
                    format!("store: garbled: {what} refused without a word: {first}"),
                ),
                None => named(
                    SETTINGS_RC,
                    "garbled",
                    format!("store: garbled: {what} exited {rc}"),
                ),
                Some(word) => {
                    let word = word.to_string();
                    named(rc, &word, first)
                }
            }
        }
        Some(124 | 137) => named(
            1,
            "timeout",
            format!("store: timeout: {what} did not answer in {secs} s"),
        ),
        Some(rc) => named(
            SETTINGS_RC,
            "garbled",
            format!("store: garbled: {what} exited {rc}"),
        ),
    }
}

/// Whether the program of the store is an executable file, as `-f` and `-x`
/// read it: the answer of a poll whose store was never
/// installed is `absent`, and nothing else.
pub fn store_executable(store: &str) -> bool {
    crate::file::runnable(std::path::Path::new(store))
}

/// The failure of a store call: {failed, word, rc, line}.
pub fn store_failed(rc: i32, word: &str, line: &str) -> Value {
    json!({"failed": true, "rc": rc, "word": word, "line": crate::text::trim(line)})
}

/// The store's answer to one verb, or its failure: {failed, word, rc, line}.
pub fn store(
    program: &str,
    args: &[&str],
    bound: Duration,
    grace: Duration,
    extra: &[(&str, &str)],
) -> Result<Value, Value> {
    let verb = args.first().copied().unwrap_or("");
    store_answering(program, args, verb, bound, grace, extra)
}

/// [`store`] for a verb whose answer names another word.
pub fn store_answering(
    program: &str,
    args: &[&str],
    answer: &str,
    bound: Duration,
    grace: Duration,
    extra: &[(&str, &str)],
) -> Result<Value, Value> {
    let verb = args.first().copied().unwrap_or("");
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let r = run_full(program, &args, None, bound, grace, extra);
    // The exit ladder is the batch's and the bash's, in one place.
    if let Some((rc, word, line)) = store_failure(verb, &r, bound, program) {
        return Err(store_failed(rc, &word, &line));
    }
    let v: Value = serde_json::from_str(r.out.trim()).unwrap_or(Value::Null);
    // The bash reads the answer with stderr merged: anything there makes it no
    // answer.
    if r.err.is_empty()
        && !r.out.trim().contains('\n')
        && v.get("api") == Some(&json!(1))
        && v.get("ok") == Some(&json!(true))
        && v.get("verb").and_then(Value::as_str) == Some(answer)
    {
        Ok(v)
    } else {
        Err(store_failed(
            SETTINGS_RC,
            "garbled",
            &format!("store: garbled: {verb} answered 0 without its answer"),
        ))
    }
}

/// tehas_store_try: asked again, `wait` apart, only when the store answered 1
/// busy or timeout.
pub fn store_try(
    tries: u32,
    wait: Duration,
    mut call: impl FnMut() -> Result<Value, Value>,
) -> Result<Value, Value> {
    let mut i = 1;
    loop {
        let r = call();
        match &r {
            Err(f)
                if i < tries
                    && f.get("rc") == Some(&json!(1))
                    && matches!(
                        f.get("word").and_then(Value::as_str),
                        Some("busy" | "timeout")
                    ) =>
            {
                i += 1;
                std::thread::sleep(wait);
            }
            _ => return r,
        }
    }
}

/// The project's id on record of setup's record (#3437, `store
/// project-pin --show`), read from the state store of `home` for the
/// pinned handles of the program's wiring: `Ok(Some(id))` where an id
/// stands on record, `Ok(None)` where none pins (an instance set up
/// before the record, or one whose store is not there at all), and `Err`
/// with a line where a store that is there could not be read or answered
/// no id. The read of the programs' mains that take no edge to tehas-ops,
/// which holds its own read with the telling of the reason for the
/// console's wiring (`tehas_ops::operator::project_pin`).
pub fn project_pin(home: &std::path::Path) -> Result<Option<tehas_ports::ProjectId>, String> {
    use crate::verb::Verb;
    let program = home.join("libexec").join("store");
    let program = program.to_string_lossy().to_string();
    if !store_executable(&program) {
        return Ok(None);
    }
    let given = home
        .to_str()
        .ok_or_else(|| "the home names no directory the store can be asked in".to_string())?;
    let words = Verb::ProjectPinShow.args();
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    match store_try(3, Duration::from_secs(1), || {
        store(
            &program,
            &args,
            Duration::from_secs(20),
            Duration::from_secs(2),
            &[("TEHAS_HOME", given)],
        )
    }) {
        Ok(answer) => match &answer["id"] {
            Value::Null => Ok(None),
            Value::String(id) => Ok(Some(tehas_ports::ProjectId::new(id))),
            _ => Err("the store's answer held no id to read".to_string()),
        },
        Err(no) => Err(no
            .get("line")
            .and_then(Value::as_str)
            .unwrap_or("the store did not answer")
            .to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(x: &[&str]) -> Vec<String> {
        x.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn one_store_batch_is_at_most_512_calls() {
        assert_eq!(STORE_BATCH_CALLS, 512);
    }

    #[test]
    fn a_bounded_call_holds_no_more_than_its_ceiling() {
        let bound = Duration::from_secs(20);
        let r = run_input_bounded(
            "head",
            &a(&["-c", "200000000", "/dev/zero"]),
            None,
            bound,
            &[],
            10,
        );
        assert_eq!((r.status, r.out.len(), r.truncated), (Some(0), 10, true));
        // A ceiling inside a character cuts there, not at a panic.
        let r = run_input_bounded("printf", &a(&["ééé"]), None, bound, &[], 3);
        assert_eq!((r.out.as_str(), r.truncated), ("é\u{fffd}", true));
        let r = run_input_bounded("printf", &a(&["é"]), None, bound, &[], 3);
        assert_eq!((r.out.as_str(), r.truncated), ("é", false));
    }

    #[test]
    fn a_stream_that_fails_is_unread_and_not_empty() {
        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("the pipe failed"))
            }
        }
        let drained = |mut from: Box<dyn Read>, most| {
            let to = Mutex::new(Stream::default());
            drain(&mut from, most, &to);
            let Stream {
                bytes, over, read, ..
            } = to.into_inner().unwrap();
            (String::from_utf8(bytes).unwrap(), over, read)
        };
        let said = |s: &str, over, read| (s.to_string(), over, read);
        assert_eq!(drained(Box::new(Failing), None), said("", false, false));
        let four = || Box::new("said".as_bytes());
        assert_eq!(drained(four(), None), said("said", false, true));
        assert_eq!(drained(four(), Some(4)), said("said", false, true));
        assert_eq!(drained(four(), Some(3)), said("sai", true, true));
        // An answer with a byte that is not UTF-8 is kept, not lost whole.
        let r = run("printf", &a(&["ok\\377"]), Duration::from_secs(5));
        assert_eq!((r.out.as_str(), r.unread), ("ok\u{fffd}", false));
        let r = run("true", &[], Duration::from_secs(5));
        assert_eq!((r.out.as_str(), r.unread), ("", false));
    }

    #[test]
    fn a_store_answer_that_could_not_be_read_is_asked_again() {
        let lost = Ran {
            status: Some(0),
            out: String::new(),
            err: String::new(),
            truncated: false,
            unread: true,
        };
        let bound = Duration::from_secs(5);
        let (rc, word, line) = store_failure("show", &lost, bound, "store").unwrap();
        assert_eq!((rc, word.as_str()), (1, "timeout"));
        assert_eq!(line, "store: timeout: show's answer could not be read");
        let refused = Ran {
            status: Some(78),
            ..lost
        };
        assert_eq!(
            store_failure("show", &refused, bound, "store").unwrap().1,
            "timeout"
        );
        let absent = Ran {
            status: Some(127),
            ..refused
        };
        assert_eq!(
            store_failure("show", &absent, bound, "store").unwrap().1,
            "absent"
        );
    }

    #[test]
    fn a_call_past_its_bound_is_cut_off() {
        let r = run("sleep", &a(&["5"]), Duration::from_millis(100));
        assert_eq!(r.status, None);
        assert!(run("true", &[], Duration::from_secs(5)).ok());
    }

    #[test]
    fn a_bound_call_ends_what_the_program_started() {
        // The shape of the orphan of issue #1755: gh runs under the shim and
        // a grandchild of it holds the answer's pipe open after its parent is
        // gone. A signal to the child alone leaves the grandchild reading the
        // request, the reader joined here never ends, and the poll waits for
        // the grandchild instead of its bound. So the child leads a group and
        // the whole group is signalled.
        let d = crate::testdir::TestDir::new("bound-group");
        // The script of the call, written whole by the test rather than by a
        // shell, so no quoting of a heredoc is involved.
        let script = d.join("holds-stdout-of-bound-group.sh");
        crate::testing::write_exe(
            &script,
            "#!/bin/bash\n\
             sleep 60 &\n\
             echo started\n\
             wait\n",
        )
        .unwrap();

        let began = Instant::now();
        let r = run_full(
            "bash",
            &a(&[script.to_str().unwrap()]),
            Some("the request"),
            Duration::from_secs(1),
            Duration::from_millis(500),
            &[],
        );
        let elapsed = began.elapsed();
        // Out of time and ended by the group's TERM: `wait`'s None, as for any
        // call that does not answer its bound. The readers ended too, which is
        // the point: they see the end of the pipes once the group is gone, so
        // the call returns in the bound and the grace, not whenever the
        // grandchild decides to. The margin is the poll of `wait`, 20 ms at most.
        assert_eq!(r.status, None);
        assert!(
            elapsed < Duration::from_secs(3),
            "the call took {elapsed:?}"
        );
        // What the script printed before it was cut off came back, so the pipes
        // were read and not thrown away with the group.
        assert_eq!(r.out, "started\n");

        // The sleep is gone: its command line names the script of the call,
        // which no other process of the host has.
        let left = Command::new("pgrep")
            .args(["-f", script.to_string_lossy().as_ref()])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        assert!(
            left.status.code() == Some(1) && left.stdout.is_empty(),
            "a sleep of the group survived: {}",
            String::from_utf8_lossy(&left.stdout)
        );
    }

    /// A helper that lives on after its program holds the streams of the call.
    #[test]
    fn a_call_comes_back_whatever_its_program_left_running() {
        for (script, status, unread) in [
            // The program ended well, and its helper heeds a TERM or does not.
            ("sleep 20 & echo out; exit 3", Some(3), true),
            // One that ends in time is read whole.
            ("(sleep 0.3; echo out) & exit 3", Some(3), false),
            ("(trap '' TERM; sleep 20) & echo out; exit 3", Some(3), true),
            // The program ran out of time and its helper did not go with it.
            ("(trap '' TERM; sleep 20) & echo out; sleep 20", None, true),
            // A helper in a session of its own gets no signal.
            ("setsid sleep 7 & echo out", Some(0), true),
        ] {
            let began = Instant::now();
            let r = run_full(
                "bash",
                &a(&["-c", script]),
                None,
                Duration::from_secs(1),
                Duration::from_secs(1),
                &[],
            );
            let took = began.elapsed();
            assert!(took < Duration::from_secs(5), "{script}: {took:?}");
            assert_eq!((r.status, r.out.as_str()), (status, "out\n"), "{script}");
            assert_eq!(r.unread, unread, "{script}");
        }
    }

    /// A helper is asked to end before it is ended, and has the grace for it.
    #[test]
    fn a_helper_gets_a_term_and_the_grace() {
        let trap = "trap 'sleep 0.5; echo left; exit' TERM";
        let script = format!("({trap}; echo out; while :; do sleep 0.1; done) & exit 0");
        let second = Duration::from_secs(1);
        let r = run_full("bash", &a(&["-c", &script]), None, second, 5 * second, &[]);
        assert_eq!((r.status, r.out.as_str()), (Some(0), "out\nleft\n"));
    }

    /// One that does not heed it is ended by force: it does no more after the call.
    #[test]
    fn a_helper_that_ignores_the_term_is_killed() {
        let d = crate::testdir::TestDir::new("call-helper");
        let file = d.join("writes");
        let at = file.display();
        let script = format!("(trap '' TERM; while echo x >>'{at}'; do sleep 0.05; done) & exit 0");
        let ms = Duration::from_millis(500);
        let r = run_full("bash", &a(&["-c", &script]), None, ms, ms, &[]);
        assert_eq!((r.status, r.unread), (Some(0), true));
        let size = || std::fs::metadata(&file).unwrap().len();
        let written = size();
        assert!(written > 0);
        std::thread::sleep(ms);
        assert_eq!(size(), written, "the helper lives on");
    }

    /// One grace is all: a program that had to be ended by force has used it up, also
    /// for a helper that nobody reaches.
    #[test]
    fn a_program_that_ignores_the_term_gives_its_helper_no_second_grace() {
        let script = "trap '' TERM; setsid sleep 30 & while :; do sleep 0.1; done";
        let (bound, grace) = (Duration::from_millis(300), Duration::from_secs(4));
        let began = Instant::now();
        let r = run_full("bash", &a(&["-c", script]), None, bound, grace, &[]);
        assert_eq!((r.status, r.unread), (Some(137), true));
        assert!(began.elapsed() < 2 * grace, "{:?}", began.elapsed());
    }

    #[test]
    fn the_status_of_a_call_is_that_of_timeout() {
        let sh = |script: &str, bound: u64| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            read_grace(cmd, Duration::from_secs(bound), Duration::from_secs(1)).code()
        };
        assert_eq!(sh("exit 0", 30), 0);
        assert_eq!(sh("exit 3", 30), 3);
        assert_eq!(sh("exec sleep 60", 1), 124);
        assert_eq!(sh("sleep 60 & exit 0", 1), 124, "not read to its end");
        assert_eq!(sh("sleep 60 & exit 3", 5), 3, "its own word stands");
        assert_eq!(read(Command::new("/nonexistent"), GRACE).code(), 127);
    }

    /// A command that ended is not waited for past its own end, whatever it left
    /// running; what it had said until then is there.
    #[test]
    fn a_command_that_ended_is_not_waited_for_whatever_it_left_running() {
        let sh = |script: &str| {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            cmd
        };
        let began = Instant::now();
        let left = "sleep 90 & echo out; echo err >&2; exit 3";
        let (rc, said, cut) = both_until_its_end(&mut sh(left), 100).unwrap();
        assert_eq!((rc, said, cut), (3, b"out\nerr\n".to_vec(), false));
        let (rc, said, whole) = out_until_its_end(sh(left).stderr(Stdio::null())).unwrap();
        assert_eq!((rc, said, whole), (3, b"out\n".to_vec(), false));
        let (_, said, whole) = out_until_its_end(&mut sh("echo out")).unwrap();
        assert_eq!((said, whole), (b"out\n".to_vec(), true));
        // One that ends soon after the command is waited for, and the answer is whole.
        let late = "{ sleep 1; echo late; } & echo out";
        let (_, said, whole) = out_until_its_end(&mut sh(late)).unwrap();
        assert_eq!((said, whole), (b"out\nlate\n".to_vec(), true));
        // An answer beside its words: the words may be held, a good answer may not.
        let words = "sleep 90 >/dev/null & echo out; echo err >&2";
        let (rc, said, words) = answer_until_its_end(&mut sh(words)).unwrap();
        assert_eq!((rc, said), (0, b"out\n".to_vec()));
        assert_eq!(words, Said::of(b"err\n", false));
        let held = "sleep 90 2>/dev/null & echo out";
        assert!(answer_until_its_end(&mut sh(held)).is_err());
        let (rc, _, words) = answer_until_its_end(&mut sh(left)).unwrap();
        assert_eq!((rc, words), (3, Said::of(b"err\n", false)));
        // Both streams are held, and the wait for them is one.
        let once = || {
            let began = Instant::now();
            let _ = answer_until_its_end(&mut sh(left)).unwrap();
            began.elapsed() < AFTER * 2 - Duration::from_secs(1)
        };
        assert!((0..3).any(|_| once()));
        let (_, _, words) = answer_until_its_end(&mut sh("echo err >&2")).unwrap();
        assert_eq!(words, Said::of(b"err\n", true));
        let mut lines = Vec::new();
        let rc = errors_until_its_end(sh(left).stdout(Stdio::null()), |l| lines.push(l.into()));
        assert_eq!((rc.unwrap(), lines), (3, vec!["err".to_string()]));
        // One that a signal ended has the status that a shell gives it: `timeout -k` ends so.
        let (rc, _, _) = both_until_its_end(&mut sh("kill -KILL $$"), 100).unwrap();
        assert_eq!(rc, 137);
        // One that it left talking, for a minute and a half, does not hold the reader either.
        let talks = "for i in $(seq 900); do echo more >&2; sleep 0.1; done & exit 4";
        let rc = errors_until_its_end(sh(talks).stdout(Stdio::null()), |_| {});
        assert_eq!(rc.unwrap(), 4);
        assert!(
            began.elapsed() < Duration::from_secs(80),
            "{:?}",
            began.elapsed()
        );
        // Who prints the lines may take longer for them than that: none is lost.
        let mut slow = Vec::new();
        let five = "sleep 90 & for i in 1 2 3 4 5; do echo $i >&2; done; exit 5";
        let rc = errors_until_its_end(sh(five).stdout(Stdio::null()), |line| {
            std::thread::sleep(AFTER / 2);
            slow.push(line.to_string());
        });
        assert_eq!((rc.unwrap(), slow.join(" ")), (5, "1 2 3 4 5".into()));
        let (_, said, cut) = both_until_its_end(&mut sh("echo abcdef"), 4).unwrap();
        assert_eq!((said, cut), (b"abcd".to_vec(), true));
        // One that has just the room it needs is whole.
        let (_, said, cut) = both_until_its_end(&mut sh("printf abcd"), 4).unwrap();
        assert_eq!((said, cut), (b"abcd".to_vec(), false));
        // The same of a text that comes in two parts, neither of them past it alone.
        let parts = "echo abc; sleep 1; echo def";
        let (_, said, cut) = both_until_its_end(&mut sh(parts), 5).unwrap();
        assert_eq!((said, cut), (b"abc\nd".to_vec(), true));
        // A read that fails is no answer, though the program ended well.
        struct Breaks;
        impl Read for Breaks {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("it broke"))
            }
        }
        let mut child = sh("exit 0").spawn().unwrap();
        assert!(until_its_end(&mut child, Breaks, 4).is_err());
        // One that a signal broke off is asked again.
        struct Again(bool);
        impl Read for Again {
            fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
                if std::mem::take(&mut self.0) {
                    return Err(std::io::ErrorKind::Interrupted.into());
                }
                Ok(0)
            }
        }
        let mut child = sh("exit 0").spawn().unwrap();
        assert!(until_its_end(&mut child, Again(true), 4).unwrap().1.whole);
        assert!(both_until_its_end(&mut Command::new("/nonexistent"), 4).is_err());
        assert!(out_until_its_end(&mut Command::new("/nonexistent")).is_err());
        assert!(errors_until_its_end(&mut Command::new("/nonexistent"), |_| {}).is_err());
    }

    /// Errors that were not read to their end count as well.
    #[test]
    fn errors_that_a_helper_holds_are_unread() {
        let script = "setsid sleep 5 >/dev/null & echo out";
        let ms = Duration::from_millis(300);
        let r = run_full("bash", &a(&["-c", script]), None, ms, ms, &[]);
        assert_eq!(
            (r.status, r.out.as_str(), r.unread),
            (Some(0), "out\n", true)
        );
    }

    /// Each stream is told by itself: the one that no helper held was read whole.
    #[test]
    fn the_stream_that_no_helper_held_was_read_to_its_end() {
        for (script, read) in [
            ("sleep 5 >/dev/null & echo out; echo err >&2", (true, false)),
            (
                "sleep 5 2>/dev/null & echo out; echo err >&2",
                (false, true),
            ),
            ("sleep 5 & echo out; echo err >&2", (false, false)),
            ("echo out; echo err >&2", (true, true)),
        ] {
            let mut cmd = Command::new("bash");
            cmd.args(["-c", script]);
            let caps = Caps {
                bound: Duration::from_millis(500),
                grace: Duration::from_secs(5),
                ceiling: None,
            };
            let ended = run_read(cmd, None, caps).unwrap();
            assert_eq!(ended.out.bytes, b"out\n", "{script}");
            assert_eq!(ended.err.bytes, b"err\n", "{script}");
            assert_eq!((ended.out.read, ended.err.read), read, "{script}");
        }
    }

    /// A command that stays beside its caller is in the caller's group, and ends by its
    /// bound all the same. What it left running holds the call no longer than that.
    #[test]
    fn a_command_beside_its_caller_shares_its_group_and_ends_in_time() {
        let sh = |script: &str| {
            let mut cmd = Command::new("bash");
            cmd.args(["-c", script]);
            cmd
        };
        let group = "ps -o pgid= -p $$ | tr -d ' '";
        let long = Duration::from_secs(60);
        let own = Command::new("ps")
            .args(["-o", "pgid=", "-p", &std::process::id().to_string()])
            .output()
            .unwrap();
        let own = String::from_utf8(own.stdout).unwrap();
        let beside = read_beside(sh(group), long).printed();
        assert_eq!(beside.as_deref(), Some(own.trim()));
        assert_ne!(read(sh(group), long).printed(), beside);
        let ms = Duration::from_millis(400);
        for script in [
            "exec sleep 30",
            "setsid sleep 3 & echo half",
            "sleep 3 & echo half",
        ] {
            let began = Instant::now();
            assert_eq!(read_beside(sh(script), ms).answer(), None, "{script}");
            assert!(began.elapsed() < Duration::from_secs(2), "{script}");
        }
    }

    /// An answer is what a program said that ended well and was read to its end.
    #[test]
    fn an_answer_is_whole_or_none() {
        let said = |program: &str, script: &str| {
            let mut cmd = Command::new(program);
            cmd.args(["-c", script]);
            let ms = Duration::from_millis(400);
            read_grace(cmd, ms, ms)
        };
        for (script, answer) in [
            ("echo out", Some("out\n")),
            ("printf 'a\\nb\\n\\n'", Some("a\nb\n\n")),
            ("echo out; exit 3", None),
            ("setsid sleep 3 & echo out", None),
            ("echo out; sleep 3", None),
        ] {
            let ran = said("bash", script);
            assert!(!ran.not_started(), "{script}");
            assert_eq!(ran.answer().as_deref(), answer, "{script}");
            let printed = said("bash", script).printed();
            assert_eq!(printed.as_deref(), answer.map(str::trim_end), "{script}");
        }
        assert!(said("/nonexistent/bash", "").not_started());
    }

    /// Nothing is kept of a stream once the call has come back.
    #[test]
    fn a_stream_that_was_taken_is_kept_no_more() {
        use std::io::Write;
        let (from, mut to) = std::io::pipe().unwrap();
        let reading = Reading::of(Some(from), None);
        to.write_all(b"said").unwrap();
        let began = Instant::now();
        let hung = || began.elapsed() > Duration::from_secs(60);
        while locked(&reading.0).bytes.len() < 4 {
            assert!(!hung(), "what was said is not read");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(reading.taken().bytes, b"said");
        to.write_all(b"more").unwrap();
        drop(to);
        while !reading.ended() {
            assert!(!hung(), "the end is not read");
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(locked(&reading.0).bytes.is_empty());
    }

    #[test]
    fn a_store_that_is_busy_is_asked_again_and_a_refusal_is_not() {
        let busy = || Err(json!({"failed": true, "rc": 1, "word": "busy"}));
        let mut n = 0;
        let r = store_try(3, Duration::ZERO, || {
            n += 1;
            busy()
        });
        assert!(r.is_err());
        assert_eq!(n, 3);
        let mut n = 0;
        let _ = store_try(3, Duration::ZERO, || {
            n += 1;
            Err(json!({"failed": true, "rc": 1, "word": "unapproved"}))
        });
        assert_eq!(n, 1);
    }
}
