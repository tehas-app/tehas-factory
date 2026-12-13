//! gh in a cycle's container: `tehas-gh sandbox [words]`, which the image's
//! gh (host/sandbox/gh-shim) execs when the host mounted this program at
//! [`tehas_core::sandbox::GH_BIN`]. The rules are the host's own
//! ([`crate::gh_shim`]), so a read-only instance refuses the same calls on
//! both sides of the container's wall (tehas-app/tehas-factory#4860).
//!
//! In order:
//!
//! - The token. When the host gives the container the GitHub App's token
//!   directory, every call reads the token the host keeps fresh there, so a
//!   cycle that runs past the hour of one token still pushes and comments.
//!   Without it, gh runs with the GH_TOKEN the container was given.
//! - A read-only instance (TEHAS_READ_ONLY=1, #608): a call that is not a
//!   known read ([`crate::gh_shim::reads`]) is not run. It says what it would
//!   have been and exits 0, so the cycle goes on. A refused `pr create` leaves
//!   its title, branch and body in the workspace's git directory
//!   ([`tehas_core::read_only::PR_FILE`]).
//! - A cycle's issue writes (`issue create`, `edit`, `comment`) go through the
//!   host (console/cycle/src/relay.rs): the cycle's token reads issues and
//!   cannot write them. The request is a directory of this process's own: the
//!   arguments, each ended by a NUL, the body file copied, and `ready` made
//!   last. The host answers in `res.<pid>`, `done` made last, and is waited
//!   for TEHAS_RELAY_WAIT seconds [120].
//! - A call that reads standard input runs once, as gh itself.
//! - Any other call runs with both streams held; a call GitHub refused for a
//!   rate limit ([`crate::gh_shim::rate_limited`]) runs once more after
//!   TEHAS_GH_RETRY_WAIT seconds [60]. One retry only, and only that call.
//!
//! TEHAS_GH_BIN names the real gh [/usr/bin/gh] and TEHAS_RELAY_DIR the relay
//! [/run/tehas/relay]; both are seams for the tests, and the image sets
//! neither.
//!
//! Exit: gh's own, or the host's for a relayed call; 0 for a call a read-only
//! instance refused; 1 when the token file is there and cannot be read, or the
//! host did not answer the relay; 127 gh cannot be run.

use crate::gh_shim::{rate_limited, reads, reads_stdin, retry_wait};
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read as _, Write as _};
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// Where the host mounts the App's token, as a file named `token`.
const TOKEN: &str = "/run/tehas/github/token";
/// The image's own gh, which the image's shim stands in front of.
const REAL_GH: &str = "/usr/bin/gh";

/// `tehas-gh sandbox [words]`.
pub fn main(words: &[OsString]) -> u8 {
    let args: Vec<String> = words
        .iter()
        .map(|w| w.to_string_lossy().into_owned())
        .collect();
    let real = env_path("TEHAS_GH_BIN").unwrap_or_else(|| PathBuf::from(REAL_GH));
    let mut gh = Command::new(&real);
    gh.args(words);
    match token(Path::new(TOKEN)) {
        Ok(Some(t)) => {
            gh.env("GH_TOKEN", t);
        }
        Ok(None) => {}
        Err(e) => {
            let _ = writeln!(
                io::stderr(),
                "gh: the token file {TOKEN} cannot be read: {e}"
            );
            return 1;
        }
    }
    if !container_reads(&args) {
        // Told by its first two words, as the shell shim told it: what a
        // cycle's log has always shown. Said on standard error only: the
        // host's read-only log is the host's, and no container writes it.
        if tehas_core::read_only::on() {
            let _ = writeln!(
                io::stderr(),
                "{}",
                tehas_core::read_only::line(&first_words(&args))
            );
            if is_pr_create(&args) {
                leave_pr(&args);
            }
            return 0;
        }
    }
    let relay = env_path("TEHAS_RELAY_DIR")
        .unwrap_or_else(|| PathBuf::from(tehas_core::sandbox::RELAY_DIR));
    if relay.is_dir() && relayed(&args) {
        return relay_call(&relay, words, &args);
    }
    if reads_stdin(&args) {
        let e = gh.exec();
        let _ = writeln!(io::stderr(), "gh: {}: {e}", real.display());
        return 127;
    }
    let first = match held(&mut gh) {
        Ok(o) => o,
        Err(e) => {
            let _ = writeln!(io::stderr(), "gh: {}: {e}", real.display());
            return 127;
        }
    };
    let out = if rate_limited(code(&first), &first.stderr) {
        let wait = retry_wait(std::env::var("TEHAS_GH_RETRY_WAIT").ok().as_deref());
        let _ = writeln!(
            io::stderr(),
            "gh-shim: rate limited, trying once more in {} s",
            wait.as_secs()
        );
        std::thread::sleep(wait);
        match held(&mut gh) {
            Ok(o) => o,
            Err(e) => {
                let _ = writeln!(io::stderr(), "gh: {}: {e}", real.display());
                return 127;
            }
        }
    } else {
        first
    };
    let _ = io::stdout().write_all(&out.stdout);
    let _ = io::stderr().write_all(&out.stderr);
    u8::try_from(code(&out)).unwrap_or(1)
}

/// The host's read rule ([`reads`]), held tighter for an `api` call the way
/// the shell shim held it (tehas-app/tehas-factory#4879): a short word whose
/// first letter after the i's is not q, t, X, f or F is a flag the rule does not
/// read, the header flag among them, so the call counts as a write. No call
/// site of the host passes one to the api command.
fn container_reads(args: &[String]) -> bool {
    let unread = |a: &String| {
        let Some(r) = a.strip_prefix('-') else {
            return false;
        };
        if r.is_empty() || r.starts_with('-') {
            return false;
        }
        !matches!(
            r.trim_start_matches('i').chars().next(),
            None | Some('q' | 't' | 'X' | 'f' | 'F')
        )
    };
    reads(args) && !(args.first().is_some_and(|a| a == "api") && args[1..].iter().any(unread))
}

fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// The token in `file` with its trailing newlines cut, None when the host
/// gave the container no token there, or none this user may read: gh then
/// runs with the GH_TOKEN the container was given. A file that may be read
/// and still fails is an error.
pub(crate) fn token(file: &Path) -> io::Result<Option<String>> {
    match fs::read(file) {
        Ok(b) => Ok(Some(
            String::from_utf8_lossy(&b)
                .trim_end_matches(['\n', '\r'])
                .to_string(),
        )),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::PermissionDenied
            ) =>
        {
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

// A call no kind of write names, in its first two words: `gh secret set`.
fn first_words(args: &[String]) -> String {
    let mut s = String::from("gh");
    for a in args.iter().take(2) {
        s.push(' ');
        s.push_str(a);
    }
    s
}

fn is_pr_create(args: &[String]) -> bool {
    args.first().map(String::as_str) == Some("pr")
        && args.get(1).map(String::as_str) == Some("create")
}

/// The calls the host makes for a cycle.
pub(crate) fn relayed(args: &[String]) -> bool {
    args.first().map(String::as_str) == Some("issue")
        && matches!(
            args.get(1).map(String::as_str),
            Some("create" | "edit" | "comment")
        )
}

/// The value of the last of a flag's forms in `args`: `-F v`, `--body-file v`
/// or `--body-file=v` for the body file.
fn body_file(args: &[String]) -> Option<String> {
    let mut file = None;
    let mut prev = "";
    for a in args {
        if matches!(prev, "-F" | "--body-file") {
            file = Some(a.clone());
        } else if let Some(v) = a.strip_prefix("--body-file=") {
            file = Some(v.to_string());
        }
        prev = a;
    }
    file
}

fn flag(args: &[String], short: &str, long: &str) -> Option<String> {
    let mut v = None;
    let mut prev = "";
    for a in args {
        if prev == short || prev == long {
            v = Some(a.clone());
        }
        prev = a;
    }
    v
}

/// The pull request a read-only cycle would have opened, left as
/// `tehas-read-only-pr.md` in the workspace's git directory. Nothing is said
/// when it cannot be written: the refusal stands either way.
fn leave_pr(args: &[String]) {
    let Some(root) = std::env::var_os("PI_ENSEMBLE_WORKSPACE_ROOT").filter(|r| !r.is_empty())
    else {
        return;
    };
    let git = |words: &[&str]| -> Option<String> {
        let o = Command::new("git")
            .arg("-C")
            .arg(&root)
            .args(words)
            .stderr(Stdio::null())
            .output()
            .ok()?;
        o.status
            .success()
            .then(|| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) else {
        return;
    };
    let title = flag(args, "-t", "--title").unwrap_or_default();
    let head = flag(args, "-H", "--head")
        .or_else(|| git(&["branch", "--show-current"]))
        .unwrap_or_default();
    let body = match flag(args, "-F", "--body-file") {
        Some(f) if f == "-" => {
            let mut s = String::new();
            let _ = io::stdin().read_to_string(&mut s);
            s
        }
        Some(f) => fs::read_to_string(f).unwrap_or_default(),
        None => format!("{}\n", flag(args, "-b", "--body").unwrap_or_default()),
    };
    let _ = fs::write(
        Path::new(&dir).join(tehas_core::read_only::PR_FILE),
        format!("# {title}\n\nBranch: {head}\n\n{body}"),
    );
}

/// One relayed call: the request made, the host's answer waited for and
/// passed on as gh's own.
fn relay_call(relay: &Path, words: &[OsString], args: &[String]) -> u8 {
    let pid = std::process::id();
    let req = relay.join(format!("req.{pid}"));
    let res = relay.join(format!("res.{pid}"));
    let _ = fs::remove_dir_all(&req);
    let _ = fs::remove_dir_all(&res);
    if let Err(e) = request(&req, words, args) {
        let _ = writeln!(io::stderr(), "gh-shim: the relay request: {e}");
        return 1;
    }
    let wait = std::env::var("TEHAS_RELAY_WAIT")
        .ok()
        .and_then(|w| w.trim().parse::<u64>().ok())
        .unwrap_or(120);
    let mut n = 0;
    while !res.join("done").exists() {
        if n >= wait {
            let _ = fs::remove_dir_all(&req);
            let _ = writeln!(io::stderr(), "gh-shim: the host did not answer the relay");
            return 1;
        }
        std::thread::sleep(Duration::from_secs(1));
        n += 1;
    }
    let out = fs::read(res.join("out")).unwrap_or_default();
    let err = fs::read(res.join("err")).unwrap_or_default();
    let rc = fs::read_to_string(res.join("rc")).unwrap_or_default();
    let _ = fs::remove_dir_all(&res);
    let _ = io::stdout().write_all(&out);
    let _ = io::stderr().write_all(&err);
    let rc = rc.trim();
    if rc.is_empty() || !rc.bytes().all(|b| b.is_ascii_digit()) {
        return 1;
    }
    rc.parse::<u8>().unwrap_or(1)
}

fn request(req: &Path, words: &[OsString], args: &[String]) -> io::Result<()> {
    fs::create_dir(req)?;
    let mut a = Vec::new();
    for w in words {
        a.extend_from_slice(w.as_bytes());
        a.push(0);
    }
    fs::write(req.join("args"), a)?;
    match body_file(args).as_deref() {
        Some("-") => {
            let mut b = Vec::new();
            io::stdin().read_to_end(&mut b)?;
            fs::write(req.join("body"), b)?;
        }
        Some(f) => {
            fs::write(req.join("body"), fs::read(f)?)?;
        }
        None => {}
    }
    fs::write(req.join("ready"), b"")
}

fn held(gh: &mut Command) -> io::Result<Output> {
    gh.stdin(Stdio::inherit())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
}

fn code(o: &Output) -> i32 {
    o.status
        .code()
        .or_else(|| o.status.signal().map(|s| 128 + s))
        .unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn a_short_flag_the_rule_does_not_read_is_a_write_in_the_container() {
        assert!(!container_reads(&s(&[
            "api",
            "-H",
            "Accept:x",
            "repos/o/r/issues"
        ])));
        assert!(!container_reads(&s(&[
            "api",
            "-iH",
            "Accept:x",
            "repos/o/r/issues"
        ])));
        assert!(container_reads(&s(&["api", "-i", "repos/o/r/issues"])));
        assert!(container_reads(&s(&[
            "api",
            "-q",
            ".x",
            "repos/o/r/issues"
        ])));
        assert!(container_reads(&s(&["api", "-XGET", "repos/o/r/issues"])));
        assert!(container_reads(&s(&["issue", "view", "1", "-R", "o/r"])));
    }

    #[test]
    fn only_issue_create_edit_and_comment_go_to_the_host() {
        for w in [
            &["issue", "create"][..],
            &["issue", "edit", "7"],
            &["issue", "comment", "7"],
        ] {
            assert!(relayed(&s(w)), "{w:?}");
        }
        for w in [
            &["issue", "view", "7"][..],
            &["issue", "close", "7"],
            &["pr", "comment", "3"],
            &[],
        ] {
            assert!(!relayed(&s(w)), "{w:?}");
        }
    }

    #[test]
    fn the_body_file_is_read_in_each_of_its_forms() {
        assert_eq!(
            body_file(&s(&["issue", "comment", "7", "-F", "b.md"])).as_deref(),
            Some("b.md")
        );
        assert_eq!(
            body_file(&s(&["issue", "comment", "7", "--body-file", "-"])).as_deref(),
            Some("-")
        );
        assert_eq!(
            body_file(&s(&["issue", "comment", "7", "--body-file=x"])).as_deref(),
            Some("x")
        );
        assert_eq!(body_file(&s(&["issue", "comment", "7", "-b", "x"])), None);
    }

    #[test]
    fn a_token_file_loses_its_trailing_newlines_and_none_is_no_token() {
        let d = tehas_core::testdir::TestDir::new("github-gh-sandbox-token");
        let f = d.path().join("token");
        assert_eq!(token(&f).unwrap(), None);
        fs::write(&f, "ghs_x\n\n").unwrap();
        assert_eq!(token(&f).unwrap().as_deref(), Some("ghs_x"));
    }

    #[test]
    fn a_call_no_write_names_is_told_by_its_first_two_words() {
        assert_eq!(first_words(&s(&["secret", "set", "X"])), "gh secret set");
        assert_eq!(first_words(&s(&[])), "gh");
    }
}
