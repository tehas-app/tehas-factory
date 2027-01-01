//! `xtask cached-step`: run one step of the gate, or replay the pass it had
//! on the same inputs.
//!
//!   xtask cached-step --name <step> [--inputs <pathspec>]... [--tool <cmd>]...
//!       [--env <VAR>]... -- <command>...
//!   xtask cached-step --name <step> --apart
//!
//! The key is a hash of the step's name, the command line (the checkout's path
//! in it written as `<root>`), the files of each input pathspec as git would
//! commit them now (changed and untracked ones included, through a copy of the
//! index), the first line of `<tool> --version` of each tool, the value of
//! each setting and the host's name. A known step (`select::step`) brings its
//! own inputs, tools and settings; the flags add to them.
//!
//! On a hit it prints `kept: passed at <time> on the same inputs`, then what
//! the command printed when it passed, runs nothing and exits 0. On a miss it
//! runs the command, its output and errors to its stdout, and keeps that
//! output when the command exited 0, printed no line that starts with
//! SKIPPED, and the inputs are the same after the run as before it. The pool
//! is `<git common dir>/tehas-verify/steps/`, shared by the worktrees of one
//! clone and no further; an entry older than 7 days goes.
//!
//! TEHAS_VERIFY_FRESH set, to anything but `tree`, runs the command and keeps
//! nothing; so does a step that is never kept. `tree` is what
//! scripts/verify.sh sets once its whole-tree pool has been asked. The command
//! runs with TEHAS_VERIFY_FRESH=1, so a gate inside it keeps nothing.
//! `--apart` prints the nextest filter of the step's tests that are never
//! kept, for the caller to run apart, or nothing.
//!
//! Exit: the command's status, 0 on a hit; 64 a word it does not take or a
//! step with no inputs.

use crate::select;
use sha2::{Digest, Sha256};
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const KEEP_DAYS: u64 = 7;
const NOT_KEPT: &str = "SKIPPED";

#[derive(Default)]
struct Args {
    name: String,
    inputs: Vec<String>,
    tools: Vec<String>,
    env: Vec<String>,
    apart: bool,
    command: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(w) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{w} needs a value"));
        match w.as_str() {
            "--name" => a.name = value()?,
            "--inputs" => a.inputs.push(value()?),
            "--tool" => a.tools.push(value()?),
            "--env" => a.env.push(value()?),
            "--apart" => a.apart = true,
            "--" => {
                a.command = it.cloned().collect();
                break;
            }
            _ => return Err(format!("no word {w}")),
        }
    }
    if a.name.is_empty() {
        return Err("--name is needed".into());
    }
    if a.command.is_empty() && !a.apart {
        return Err("a command is needed after --".into());
    }
    Ok(a)
}

const USAGE: &str = "usage: xtask cached-step --name <step> [--inputs <pathspec>]... \
    [--tool <cmd>]... [--env <VAR>]... -- <command>...";

pub fn run(args: &[String]) -> u8 {
    let mut a = match parse(args) {
        Ok(a) => a,
        Err(why) => {
            eprintln!("cached-step: {why}\n{USAGE}");
            return 64;
        }
    };
    let root = top().unwrap_or_else(|| PathBuf::from("."));
    let known = select::step(&root, &a.name);
    if a.apart {
        if let Some(filter) = known.as_ref().and_then(|s| s.apart) {
            tehas_core::outln!("{filter}");
        }
        return 0;
    }
    let mut never = None;
    if let Some(s) = known {
        a.inputs.splice(0..0, s.inputs);
        a.tools.splice(0..0, s.tools.iter().map(|t| t.to_string()));
        a.env.splice(0..0, s.env.iter().map(|e| e.to_string()));
        never = s.never;
    }
    if a.inputs.is_empty() {
        eprintln!(
            "cached-step: the step {} has no inputs: name them with --inputs",
            a.name
        );
        return 64;
    }
    let fresh = std::env::var("TEHAS_VERIFY_FRESH").is_ok_and(|v| !v.is_empty() && v != "tree");
    let pool = (!fresh && never.is_none())
        .then(common)
        .flatten()
        .map(|c| c.join("tehas-verify/steps"));
    let key = pool.as_ref().and_then(|_| key(&root, &a));
    let (Some(pool), Some(key)) = (pool, key) else {
        return code(run_command(&a.command, None));
    };
    let entry = pool.join(&key);
    if let Ok(kept) = fs::read(&entry) {
        if let Some((head, output)) = split_entry(&kept) {
            tehas_core::outln!("kept: passed at {head} on the same inputs");
            put(output);
            return 0;
        }
    }
    let mut output = Vec::new();
    let status = run_command(&a.command, Some(&mut output));
    let rc = code(status);
    if rc == 0 && !says_not_kept(&output) && self::key(&root, &a).as_deref() == Some(&key) {
        store(&pool, &key, &output);
    }
    rc
}

/// Where the checkout starts, as git says.
fn top() -> Option<PathBuf> {
    let out = crate::notes::git(Path::new("."), &["rev-parse", "--show-toplevel"])?;
    Some(PathBuf::from(out.trim_end()))
}

fn common() -> Option<PathBuf> {
    let args = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
    let out = crate::notes::git(Path::new("."), &args)?;
    Some(PathBuf::from(out.trim_end()))
}

/// Whether an output holds a line that starts with SKIPPED: a check that
/// did not run is never kept as passed.
fn says_not_kept(output: &[u8]) -> bool {
    output
        .split(|b| *b == b'\n')
        .any(|l| l.trim_ascii_start().starts_with(NOT_KEPT.as_bytes()))
}

/// The files of `pathspecs` as git would commit them now: `ls-files -s` over
/// a copy of the index with every change and untracked file added to it.
fn listing(root: &Path, pathspecs: &[String]) -> Option<String> {
    let index = crate::notes::git(
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    )?;
    let copy = std::env::temp_dir().join(format!(
        "tehas-step-index.{}.{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()?
            .as_nanos()
    ));
    // A new repository has no index yet: add -A makes one.
    let _ = fs::copy(index.trim_end(), &copy);
    // The copy keeps the times of the checkout's index, so git trusts what
    // it recorded of a file and does not read it again.
    if let Ok(m) = fs::metadata(index.trim_end()).and_then(|m| m.modified()) {
        let _ = fs::File::options()
            .write(true)
            .open(&copy)
            .and_then(|f| f.set_modified(m));
    }
    let env: [(&str, &OsStr); 1] = [("GIT_INDEX_FILE", copy.as_os_str())];
    let mut ls = vec!["ls-files", "-s", "-z", "--"];
    ls.extend(pathspecs.iter().map(String::as_str));
    let out = with_env(&env, || {
        crate::notes::git(root, &["add", "-A"])?;
        crate::notes::git(root, &ls)
    });
    let _ = fs::remove_file(&copy);
    out
}

/// `f` with `env` set in this process, for the git it starts, and unset after.
fn with_env<T>(env: &[(&str, &OsStr)], f: impl FnOnce() -> T) -> T {
    for (k, v) in env {
        std::env::set_var(k, v);
    }
    let out = f();
    for (k, _) in env {
        std::env::remove_var(k);
    }
    out
}

/// The first line `<tool> --version` prints, on stdout or else on stderr.
fn version(tool: &str) -> String {
    let mut words = tool.split_whitespace();
    let Some(first) = words.next() else {
        return "none".into();
    };
    match Command::new(first).args(words).arg("--version").output() {
        Ok(o) => {
            let text = if o.stdout.is_empty() {
                o.stderr
            } else {
                o.stdout
            };
            let text = String::from_utf8_lossy(&text);
            format!("{} {}", o.status, text.lines().next().unwrap_or(""))
        }
        Err(e) => format!("none: {}", e.kind()),
    }
}

fn host() -> String {
    fs::read_to_string("/proc/sys/kernel/hostname")
        .or_else(|_| fs::read_to_string("/etc/hostname"))
        .map(|h| h.trim().to_string())
        .unwrap_or_default()
}

/// The key of a run of `a` in the checkout at `root`, None when git cannot
/// list the inputs.
fn key(root: &Path, a: &Args) -> Option<String> {
    let mut h = Sha256::new();
    let mut line = |s: &str| {
        h.update(s.as_bytes());
        h.update(b"\n");
    };
    line(&format!("step {}", a.name));
    let at = root.to_string_lossy();
    for w in &a.command {
        line(&format!("word {}", w.replace(at.as_ref(), "<root>")));
    }
    for p in &a.inputs {
        line(&format!("input {p}"));
    }
    let listed = listing(root, &a.inputs)?;
    line(&format!("files {:x}", Sha256::digest(listed.as_bytes())));
    // A plain path git leaves out, as it ignores it, is read as it is.
    for p in a.inputs.iter().filter(|p| !p.starts_with(':')) {
        let path = root.join(p);
        if path.is_file() && !listed.contains(&format!("\t{p}\0")) {
            let bytes = fs::read(&path).ok()?;
            line(&format!("ignored {p} {:x}", Sha256::digest(&bytes)));
        }
    }
    for t in &a.tools {
        line(&format!("tool {t}: {}", version(t)));
    }
    for e in &a.env {
        match std::env::var_os(e) {
            Some(v) => line(&format!("env {e}={}", v.to_string_lossy())),
            None => line(&format!("env {e} unset")),
        }
    }
    line(&format!("host {}", host()));
    Some(format!("{:x}", h.finalize()))
}

/// Run the command, its stdout and stderr both to this stdout as they come,
/// and into `keep` as well when it is given. Without `keep` this process
/// becomes the command, so what it starts has the parent it would have had.
fn run_command(command: &[String], keep: Option<&mut Vec<u8>>) -> io::Result<ExitStatus> {
    let mut cmd = Command::new(&command[0]);
    cmd.args(&command[1..]).env("TEHAS_VERIFY_FRESH", "1");
    let Some(keep) = keep else {
        return Err(std::os::unix::process::CommandExt::exec(&mut cmd));
    };
    let (mut reader, writer) = io::pipe()?;
    cmd.stdout(writer.try_clone()?).stderr(writer);
    let mut child = cmd.spawn()?;
    // The pipe's ends the command holds are its own now: the read ends when
    // the command and all it started have let go of them.
    drop(cmd);
    let mut out = io::stdout().lock();
    let mut buf = [0u8; 65536];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                let _ = out.write_all(&buf[..n]);
                let _ = out.flush();
                keep.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    child.wait()
}

/// `$?` of a command: its status, 128 and the signal that killed it, 127 for
/// one not found and 126 for one that cannot run.
fn code(s: io::Result<ExitStatus>) -> u8 {
    use std::os::unix::process::ExitStatusExt;
    let n = match s {
        Ok(s) => s.code().unwrap_or_else(|| 128 + s.signal().unwrap_or(0)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 127,
        Err(_) => 126,
    };
    u8::try_from(n).unwrap_or(1)
}

/// An entry: `passed <time>` on its first line, then the output.
fn split_entry(kept: &[u8]) -> Option<(String, &[u8])> {
    let end = kept.iter().position(|b| *b == b'\n')?;
    let head = std::str::from_utf8(&kept[..end]).ok()?;
    Some((head.strip_prefix("passed ")?.to_string(), &kept[end + 1..]))
}

/// Keep the output under its key, moved there whole, and let the old go.
fn store(pool: &Path, key: &str, output: &[u8]) {
    if fs::create_dir_all(pool).is_err() {
        return;
    }
    prune(pool, SystemTime::now());
    let tmp = pool.join(format!(".{key}.{}", std::process::id()));
    let mut text = format!("passed {}\n", utc(SystemTime::now())).into_bytes();
    text.extend_from_slice(output);
    if fs::write(&tmp, &text).is_ok() && fs::rename(&tmp, pool.join(key)).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

/// Remove what was written more than KEEP_DAYS before `now`.
fn prune(pool: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(pool) else {
        return;
    };
    let age = Duration::from_secs(KEEP_DAYS * 86400);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| now.duration_since(t).is_ok_and(|d| d > age));
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn put(bytes: &[u8]) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(bytes);
    let _ = out.flush();
}

/// A time as `YYYY-MM-DDTHH:MM:SSZ`.
fn utc(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (days, rest) = (secs / 86400, secs % 86400);
    // Howard Hinnant's days-from-civil, the other way.
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_written_in_utc() {
        let t = UNIX_EPOCH + Duration::from_secs(1_798_761_600 + 3723);
        assert_eq!(utc(t), "2027-01-01T01:02:03Z");
        assert_eq!(utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(utc(leap), "2000-02-29T00:00:00Z");
    }

    #[test]
    fn a_line_that_starts_with_skipped_is_never_kept() {
        assert!(says_not_kept(b"ok\n    SKIPPED a_law: no manager\n"));
        assert!(says_not_kept(b"SKIPPED: shellcheck is not installed\n"));
        assert!(!says_not_kept(b"ok\n3 passed, 1 skipped\n"));
    }

    #[test]
    fn an_entry_is_its_time_then_the_output() {
        let (head, out) = split_entry(b"passed 2027-01-01T00:00:00Z\nline\n").unwrap();
        assert_eq!(
            (head.as_str(), out),
            ("2027-01-01T00:00:00Z", &b"line\n"[..])
        );
        assert!(split_entry(b"failed x\n").is_none());
    }

    #[test]
    fn the_words_are_read() {
        let w = |s: &[&str]| s.iter().map(|w| w.to_string()).collect::<Vec<_>>();
        let a = parse(&w(&[
            "--name", "n", "--inputs", "a", "--tool", "t", "--", "x", "--name",
        ]))
        .unwrap();
        assert_eq!(
            (a.name.as_str(), a.inputs, a.tools),
            ("n", w(&["a"]), w(&["t"]))
        );
        assert_eq!(a.command, w(&["x", "--name"]));
        assert!(parse(&w(&["--name", "n"])).is_err());
        assert!(parse(&w(&["--", "x"])).is_err());
        assert!(parse(&w(&["--name"])).is_err());
        assert!(parse(&w(&["--name", "n", "--apart"])).is_ok());
    }
}
