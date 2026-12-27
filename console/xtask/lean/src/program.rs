//! One test program of a roster. Cargo runs it, as the runner of its target,
//! so the program gets the folder and the variables `cargo test` gives a test.
//! What it writes goes to files and not to cargo's pipes: a child it leaves
//! behind holds no pipe open, and each program's output stays its own.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

use crate::lean::cases;

/// The command cargo runs a test program with:
/// `tehas-lean run-program <dir> <seconds> <program> [argument...]`.
pub const COMMAND: &str = "run-program";

/// What a program left in the roster's folder.
#[derive(Default)]
pub struct Left {
    pub stdout: String,
    pub stderr: String,
    /// Whether it ended with 0.
    pub ok: bool,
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
    })
}

/// `run-program`: the program's own status, 1 for one ended at its limit.
pub fn run(args: &[OsString]) -> u8 {
    let [dir, seconds, program, args @ ..] = args else {
        return 64;
    };
    let Some(seconds) = seconds.to_str().and_then(|s| s.parse().ok()) else {
        return 64;
    };
    match watched(Path::new(dir), seconds, Path::new(program), args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("{COMMAND}: {}: {e}", program.display());
            1
        }
    }
}

fn watched(dir: &Path, seconds: u64, program: &Path, args: &[OsString]) -> std::io::Result<u8> {
    let mut stdout = File::create(file(dir, program, ".out"))?;
    let mut stderr = File::create(file(dir, program, ".err"))?;
    let mut child = Command::new(program)
        .args(args)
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
    fs::write(file(dir, program, ".end"), code.to_string())?;
    Ok(code)
}

/// How the child ended, or None when it was killed at `limit`. It stays in
/// cargo's process group, which lean ends as a whole.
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
    all.retain(|t| {
        let panics = format!("{t} - should panic");
        !ignored.contains(t) && !done.iter().any(|c| c.name == *t || c.name == panics)
    });
    Ok(all)
}

fn listed(program: &Path, args: &[&OsStr]) -> std::io::Result<Vec<String>> {
    let out = Command::new(program).arg("--list").args(args).output()?;
    Ok(String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.strip_suffix(": test"))
        .map(str::to_string)
        .collect())
}
