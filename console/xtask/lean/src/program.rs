//! The test programs of a roster, some at once. Cargo runs each, as the runner of its target,
//! so the program gets the folder and the variables `cargo test` gives a test.
//! What it writes goes to files and not to cargo's pipes: a child it leaves
//! behind holds no pipe open, and each program's output stays its own.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::lean::{cases, is};

/// The command cargo runs a test program with:
/// `tehas-lean run-program <dir> <seconds> <at once> <program> [argument...]`.
pub const COMMAND: &str = "run-program";

/// What a program left in the roster's folder.
#[derive(Default)]
pub struct Left {
    pub stdout: String,
    pub stderr: String,
    /// Whether it ended with 0.
    pub ok: bool,
    /// Its tests by its own list, the ignored ones too.
    pub tests: Vec<String>,
    /// When it began and how long it took.
    pub ran: Option<(SystemTime, Duration)>,
}

fn file(dir: &Path, program: &Path, end: &str) -> PathBuf {
    // Cargo's name of a program ends in a hash of its own.
    let mut name = program.file_name().unwrap_or_default().to_os_string();
    name.push(end);
    dir.join(name)
}

/// None for a program that did not run.
pub fn left(dir: &Path, program: &Path) -> Option<Left> {
    let read = |end| fs::read(file(dir, program, end)).unwrap_or_default();
    file(dir, program, ".out").is_file().then(|| Left {
        stdout: String::from_utf8_lossy(&read(".out")).into_owned(),
        stderr: String::from_utf8_lossy(&read(".err")).into_owned(),
        ok: read(".end") == b"0",
        tests: listed_in(&read(".list")),
        ran: time_of(&String::from_utf8_lossy(&read(".time"))),
    })
}

/// The two times as [`watched`] writes them, in milliseconds.
fn time_of(text: &str) -> Option<(SystemTime, Duration)> {
    let (begun, took) = text.split_once(' ')?;
    let millis = |n: &str| n.parse().ok().map(Duration::from_millis);
    Some((UNIX_EPOCH + millis(begun)?, millis(took)?))
}

/// `run-program`: takes a place, hands the program and the place on to a
/// process of its own, and ends, so that cargo goes on to the next one.
pub fn hand_over(args: &[OsString]) -> u8 {
    let [dir, seconds, at_once, program @ ..] = args else {
        return 64;
    };
    let Some(at_once) = at_once.to_str().and_then(|n| n.parse().ok()) else {
        return 64;
    };
    let handed = place(Path::new(dir), at_once).and_then(|place| {
        // The folder and the variables are cargo's, and the process group is
        // lean's, which it ends as a whole.
        Command::new(std::env::current_exe()?)
            .arg(WATCH)
            .args([dir, seconds])
            .args(program)
            .stdin(place)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    });
    match handed {
        Ok(_) => 0,
        Err(e) => {
            eprintln!("{COMMAND}: {program:?}: {e}");
            1
        }
    }
}

fn place_file(dir: &Path, n: usize) -> std::io::Result<File> {
    File::create(dir.join(format!("place-{n}")))
}

/// The first free one of `at_once` places: a file whose lock the program's
/// process holds as its standard input until it ends, however it ends.
fn place(dir: &Path, at_once: usize) -> std::io::Result<File> {
    loop {
        for n in 0..at_once {
            let place = place_file(dir, n)?;
            match place.try_lock() {
                Ok(()) => return Ok(place),
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Until every place is free: all programs that were handed over have ended.
pub fn wait(dir: &Path, at_once: usize) -> std::io::Result<()> {
    (0..at_once).try_for_each(|n| place_file(dir, n)?.lock())
}

/// The command of a program's own process: `<dir> <seconds> <program>
/// [argument...]`, with its place as standard input.
pub const WATCH: &str = "watch-program";

/// `watch-program`: the program's own status, 1 for one ended at its limit.
pub fn watch(args: &[OsString]) -> u8 {
    let [dir, seconds, program, args @ ..] = args else {
        return 64;
    };
    let Some(seconds) = seconds.to_str().and_then(|s| s.parse().ok()) else {
        return 64;
    };
    // What fails here leaves no end, and the roster says so.
    watched(Path::new(dir), seconds, Path::new(program), args).unwrap_or(1)
}

fn watched(dir: &Path, seconds: u64, program: &Path, args: &[OsString]) -> std::io::Result<u8> {
    let list = Command::new(program).arg("--list").output()?;
    fs::write(file(dir, program, ".list"), list.stdout)?;
    let mut stdout = File::create(file(dir, program, ".out"))?;
    let mut stderr = File::create(file(dir, program, ".err"))?;
    let (begun, clock) = (SystemTime::now(), Instant::now());
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(stdout.try_clone()?)
        .stderr(stderr.try_clone()?)
        .spawn()?;
    let code = match ended(&mut child, Duration::from_secs(seconds))? {
        Some(status) => status.code().map_or(1, |c| u8::try_from(c).unwrap_or(1)),
        None => {
            let said = fs::read_to_string(file(dir, program, ".out")).unwrap_or_default();
            let mut lines = String::from("\n");
            for test in unfinished(program, &said)? {
                lines += &format!("test {test} ... FAILED\n");
            }
            stdout.write_all(lines.as_bytes())?;
            writeln!(stderr, "ended after {seconds} seconds")?;
            1
        }
    };
    let begun = begun.duration_since(UNIX_EPOCH).unwrap_or_default();
    let time = format!("{} {}", begun.as_millis(), clock.elapsed().as_millis());
    fs::write(file(dir, program, ".time"), time)?;
    fs::write(file(dir, program, ".end"), code.to_string())?;
    Ok(code)
}

/// How the child ended, or None when it was killed at `limit`.
fn ended(child: &mut Child, limit: Duration) -> std::io::Result<Option<ExitStatus>> {
    let begun = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if begun.elapsed() >= limit {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The tests of `program` with no verdict in `said`, the ignored ones apart.
fn unfinished(program: &Path, said: &str) -> std::io::Result<Vec<String>> {
    let ignored = listed(program, &["--ignored".as_ref()])?;
    let done = cases(said);
    let mut all = listed(program, &[])?;
    all.retain(|t| !ignored.contains(t) && !done.iter().any(|c| is(&c.name, t)));
    Ok(all)
}

fn listed(program: &Path, args: &[&OsStr]) -> std::io::Result<Vec<String>> {
    let out = Command::new(program).arg("--list").args(args).output()?;
    Ok(listed_in(&out.stdout))
}

/// The tests in what libtest prints for `--list`.
pub fn listed_in(stdout: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(stdout).into_owned();
    let tests = text.lines().filter_map(|l| l.strip_suffix(": test"));
    tests.map(str::to_string).collect()
}
