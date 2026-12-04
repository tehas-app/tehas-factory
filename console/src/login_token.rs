//! A session's caller's token (#3426): a GitHub App user access token of a
//! person, which the caller gives on standard input and keeps fresh. The
//! factory never renews it: the caller writes it again before it expires.
//! It is kept for its login in `state/github-logins/<login>/token`, written
//! in one rename with mode 600, in directories only this account reads.
//! The session's container reads it there through a read-only mount
//! (console/core/src/sandbox.rs), the image's gh and git's helper each
//! time they need it. It never goes on a command line or in an environment.
//!
//! A token is kept only while a session of its login runs: the session
//! makes the login's directory under its lock and waits for the first
//! token, and its end removes the directory under the lock of the login's
//! writes (console/ops/src/clean.rs), which every write takes, so no write
//! puts a token back after the end. A write asks whether the session runs
//! only under that lock, first before it reads the token and again before
//! it keeps it, so one writer's question is never taken by another for a
//! session. `tehasbot clean` and the start of a
//! session remove what a session killed before its end left.
//!
//!   console dev token <login> < token    check whose it is, then keep it
//!
//! Exit: 0 kept; 1 GitHub could not be asked, the lock of the login's
//! writes could not be taken, or the file could not be written; 3 no session of the login runs, nothing kept; 64 not a login,
//! no token, not a GitHub App user access token, or a token GitHub does
//! not take as the login's; 78 the settings.

use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tehas_core::accounts;
use tehas_core::file::{self, Temp};
use tehas_core::home::{Home, TokenDir};
use tehas_core::lock::{self, Held, Probe};
use tehas_core::sandbox::caller_login_ok;
use tehas_ops::clean;
use tehas_ports::{Got, Outcome};

/// The most bytes of a token.
const MAX: usize = 1024;

/// How a GitHub App user access token starts, the one kind of token taken:
/// it is the person's as the App acts for them, and it expires.
const PREFIX: &[u8] = b"ghu_";

/// What names the login a token is, with one question to GitHub.
pub type Whose = dyn Fn(&str) -> Got<String>;

/// The login as tehas folds it, when it can name a token directory.
pub fn login_of(given: &str) -> Option<String> {
    let folded = accounts::folded(given);
    caller_login_ok(&folded).then_some(folded)
}

/// The token on `input`: one line of ASCII letters, digits, `_`, `-` and
/// `.`, its end of line optional, that starts with `ghu_`, as a GitHub App
/// user access token does. Err is the line for standard error, which never
/// holds the token.
pub fn read(input: impl Read) -> Result<String, String> {
    let mut bytes = Vec::new();
    input
        .take(MAX as u64 + 3)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read the token from standard input".to_string())?;
    let text = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
    let text = text.strip_suffix(b"\r").unwrap_or(text);
    if text.is_empty() {
        return Err("no token on standard input".to_string());
    }
    let shaped = text
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    if text.len() > MAX || !shaped {
        return Err(
            "not a token on standard input: one line of letters, digits, _, - and .".to_string(),
        );
    }
    if !text.starts_with(PREFIX) {
        return Err(
            "not a GitHub App user access token on standard input: it starts with ghu_".to_string(),
        );
    }
    Ok(String::from_utf8_lossy(text).into_owned())
}

/// Whether `token` is `login`'s (folded), by one question to GitHub. Err is
/// the exit status and the line for standard error.
pub fn belongs(
    login: &str,
    token: &str,
    whose: &dyn Fn(&str) -> Got<String>,
) -> Result<(), (u8, String)> {
    match whose(token) {
        Ok(theirs) if accounts::folded(&theirs) == login => Ok(()),
        Ok(theirs) => Err((64, format!("the token is {theirs}'s, not {login}'s"))),
        Err(Outcome::SignedOut | Outcome::Forbidden) => Err((
            64,
            format!("GitHub does not take the token given for {login}; it may have expired"),
        )),
        Err(_) => Err((
            1,
            "GitHub could not be asked whose the token is".to_string(),
        )),
    }
}

/// `dir` as a directory of this account that only it reads: made with mode
/// 700 when `make`, or narrowed to it. A link or anything else at its name
/// is refused.
fn private_dir(dir: &Path, make: bool) -> io::Result<()> {
    if make {
        match fs::DirBuilder::new().mode(0o700).create(dir) {
            Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let m = fs::symlink_metadata(dir)?;
    let me = tehas_core::sandbox::user();
    let me = me.split(':').next().and_then(|u| u.parse().ok());
    if !m.is_dir() || me != Some(m.uid()) {
        return Err(io::Error::other(format!(
            "{} is not a directory of this account",
            dir.display()
        )));
    }
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

/// The directories of `login`'s token made, as its session makes them under
/// its lock before the first token: `state/github-logins` and the login's.
pub fn open(home: &Home, login: &str) -> io::Result<()> {
    fs::create_dir_all(home.state_dir())?;
    private_dir(&home.token_dir(TokenDir::Logins), true)?;
    private_dir(&home.login_token_dir(login), true)
}

/// Keeps `token` as `login`'s: written beside the token file and renamed
/// over it, so the session reads the old token or the new one, never half
/// of one. The login's directory is never made here: it is its session's,
/// and NotFound when there is none. The file it is in.
pub fn keep(home: &Home, login: &str, token: &str) -> io::Result<PathBuf> {
    private_dir(&home.token_dir(TokenDir::Logins), false)?;
    let dir = home.login_token_dir(login);
    private_dir(&dir, false)?;
    let file = dir.join("token");
    file::write_atomic(&file, format!("{token}\n").as_bytes(), 0o600, &Temp::Unique)?;
    Ok(file)
}

/// The token kept for `login`, when one is there and is a token.
pub fn kept(home: &Home, login: &str) -> Option<String> {
    let dir = home.login_token_dir(login);
    let whole = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    let text = fs::read(dir.join("token")).ok().filter(|_| whole)?;
    read(text.as_slice()).ok()
}

/// The lock of the one session that acts with `login`'s token, taken now
/// or not at all: `state/github-logins/<login>.lock`, never through a link.
/// None when another holds it. Err is the line for standard error.
pub fn lock(home: &Home, login: &str) -> Result<Option<Held>, String> {
    fs::create_dir_all(home.state_dir()).map_err(|e| e.to_string())?;
    private_dir(&home.token_dir(TokenDir::Logins), true).map_err(|e| e.to_string())?;
    clean::take_login_session_lock(home, login)
}

/// Whether a session of `login` runs: it holds the login's session lock.
fn running(home: &Home, login: &str) -> bool {
    lock::probe(&clean::login_session_lock(home, login)) == Probe::Held
}

/// A session that acts as a login: its lock held and its directory made.
/// The directory goes when the session ends, or when this drops first.
#[derive(Debug)]
pub struct Session {
    home: Home,
    login: String,
    lock: Option<Held>,
}

impl Session {
    /// The end: the login's directory removed under the lock of its writes,
    /// then the session lock given back. True when nothing of it stays.
    pub fn end(mut self) -> bool {
        let gone = clean::remove_login_token(&self.home, &self.login);
        self.lock = None;
        gone
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.lock.is_some() {
            let _ = clean::remove_login_token(&self.home, &self.login);
            self.lock = None;
        }
    }
}

/// The start of a session that acts as `login`: what sessions killed before
/// their end left is removed, the login's lock taken, its directory made
/// empty, and the caller's first token waited for up to `wait` and checked
/// with GitHub. Err is the exit status, said: 78 another session of the
/// login is open or the directory cannot be made; 64 no token was given in
/// time, or GitHub does not take it as the login's; 1 GitHub could not be
/// asked. What was made goes with the Err.
pub fn start(home: &Home, login: &str, wait: Duration, whose: &Whose) -> Result<Session, u8> {
    for (shown, gone) in clean::sweep_login_tokens(home, false) {
        if gone {
            tehas_core::outln!("tehas dev: removed {shown}, a caller's token no session holds");
        } else {
            eprintln!("tehas dev: could not remove {shown}, a caller's token no session holds");
        }
    }
    let held = match lock(home, login) {
        Ok(Some(held)) => held,
        Ok(None) => {
            eprintln!("tehas dev: a session that acts as {login} is open, not starting another");
            return Err(78);
        }
        Err(why) => {
            eprintln!("tehas dev: {why}");
            return Err(78);
        }
    };
    let session = Session {
        home: home.clone(),
        login: login.to_string(),
        lock: Some(held),
    };
    let dir = home.login_token_dir(login);
    if !clean::remove_login_token(home, login) || open(home, login).is_err() {
        eprintln!("tehas dev: {} could not be made empty", dir.display());
        return Err(78);
    }
    let secs = wait.as_secs();
    tehas_core::outln!(
        "tehas dev: waiting up to {secs} seconds for the token of {login}: its caller gives it to console dev token {login}"
    );
    let deadline = Instant::now() + wait;
    let token = loop {
        if let Some(token) = kept(home, login) {
            break token;
        }
        if Instant::now() >= deadline {
            eprintln!(
                "tehas dev: no token of {login} was given within {secs} seconds, not starting a session"
            );
            return Err(64);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    belongs(login, &token, whose).map_err(|(rc, why)| {
        eprintln!("tehas dev: {why}, not starting a session");
        rc
    })?;
    Ok(session)
}

/// `console dev token <login>`, the token on standard input.
pub fn command(given: &str, whose: impl FnOnce(&str) -> Option<Box<Whose>>) -> u8 {
    let say = |line: &str| eprintln!("console dev token: {line}");
    let Some(login) = login_of(given) else {
        say(&format!("not a GitHub login: {given}"));
        return 64;
    };
    if let Err(rc) = crate::settings::loaded(&["TEHAS_REPO"]) {
        return rc;
    }
    let Some(home) = Home::from_env() else {
        say("TEHAS_HOME is not set");
        return 78;
    };
    let none = || {
        say(&format!(
            "no session acts as {login}, so its token is not kept; start the session first"
        ));
        3
    };
    // Asked under the lock of the login's writes, as the write asks again,
    // so no writer's question is ever taken for a session; given back
    // before the token is read or GitHub asked.
    match session_runs(&home, &login) {
        Ok(Some(_writes)) => {}
        Ok(None) => return none(),
        Err(e) => {
            say(&format!(
                "could not ask whether a session acts as {login}: {e}"
            ));
            return 1;
        }
    }
    let token = match read(io::stdin().lock()) {
        Ok(token) => token,
        Err(why) => {
            say(&why);
            return 64;
        }
    };
    let Some(whose) = whose(&env::var("TEHAS_REPO").unwrap_or_default()) else {
        say("TEHAS_REPO is not owner/name");
        return 78;
    };
    if let Err((rc, why)) = belongs(&login, &token, &*whose) {
        say(&why);
        return rc;
    }
    match keep_for_session(&home, &login, &token) {
        Ok(Some(file)) => {
            tehas_core::outln!(
                "console dev token: kept the token of {login} in {}",
                file.display()
            );
            0
        }
        Ok(None) => none(),
        Err(e) => {
            say(&format!("could not keep the token of {login}: {e}"));
            1
        }
    }
}

/// Whether a session of `login` runs, asked under the lock of the login's
/// writes: that lock, held, when one does. Every writer asks only under it,
/// so a probe of the session lock by one writer is never taken by another
/// for a session that holds it.
fn session_runs(home: &Home, login: &str) -> io::Result<Option<Held>> {
    let writes = match clean::login_write_lock(home, login) {
        Ok(held) => held,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    Ok(running(home, login).then_some(writes))
}

/// [`keep`] under the lock of the login's writes, which the session's end
/// holds while it removes the directory, and only while a session of the
/// login runs, asked under that lock: a session that ended since gets
/// nothing back. None when no session runs.
fn keep_for_session(home: &Home, login: &str, token: &str) -> io::Result<Option<PathBuf>> {
    let Some(_writes) = session_runs(home, login)? else {
        return Ok(None);
    };
    match keep(home, login, token) {
        Ok(file) => Ok(Some(file)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tehas_core::testdir::TestDir;
    use tehas_ports::{Passing, Sent};

    fn mode(p: &Path) -> u32 {
        fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_login_is_folded_and_must_name_one_directory() {
        assert_eq!(login_of("Alice").as_deref(), Some("alice"));
        assert_eq!(login_of("a-b").as_deref(), Some("a-b"));
        for bad in ["", "../a", "a/b", "-a", "a.b", "a b"] {
            assert_eq!(login_of(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_token_is_one_line_and_the_refusal_never_holds_it() {
        assert_eq!(read(&b"ghu_abc123\n"[..]).unwrap(), "ghu_abc123");
        assert_eq!(read(&b"ghu_abc123"[..]).unwrap(), "ghu_abc123");
        assert_eq!(read(&b"ghu_abc123\r\n"[..]).unwrap(), "ghu_abc123");
        assert_eq!(read(&b""[..]).unwrap_err(), "no token on standard input");
        assert_eq!(read(&b"\n"[..]).unwrap_err(), "no token on standard input");
        let long = "a".repeat(MAX + 1);
        for bad in [
            "ghu_a\nghu_b\n",
            "ghu a\n",
            "ghu_\"x\n",
            "ghu_\\x\n",
            "ghu_\u{e9}\n",
            long.as_str(),
        ] {
            let why = read(bad.as_bytes()).unwrap_err();
            assert!(why.starts_with("not a token"), "{bad:?}: {why}");
            assert!(!why.contains("ghu_"), "{why}");
        }
        let longest = format!("ghu_{}", "a".repeat(MAX - 4));
        assert_eq!(read(longest.as_bytes()).unwrap().len(), MAX);
    }

    #[test]
    fn only_a_github_app_user_access_token_is_taken() {
        for other in [
            "ghp_classic",
            "gho_oauth",
            "github_pat_fine",
            "ghs_app",
            "abc",
            "GHU_x",
        ] {
            let why = read(format!("{other}\n").as_bytes()).unwrap_err();
            assert_eq!(
                why, "not a GitHub App user access token on standard input: it starts with ghu_",
                "{other}"
            );
            assert!(!why.contains(other), "{why}");
        }
        assert_eq!(read(&b"ghu_x\n"[..]).unwrap(), "ghu_x");
    }

    #[test]
    fn a_token_belongs_when_github_names_its_login_asked_once() {
        let asked = Cell::new(0);
        let answer = |a: Got<String>| {
            let asked = &asked;
            move |token: &str| {
                assert_eq!(token, "ghu_t");
                asked.set(asked.get() + 1);
                a.clone()
            }
        };
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Ok("Alice".into()))),
            Ok(())
        );
        assert_eq!(asked.get(), 1);
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Ok("bob".into()))),
            Err((64, "the token is bob's, not alice's".to_string()))
        );
        for refused in [Outcome::SignedOut, Outcome::Forbidden] {
            let (rc, why) = belongs("alice", "ghu_t", &answer(Err(refused))).unwrap_err();
            assert_eq!(rc, 64);
            assert!(why.contains("does not take"), "{why}");
        }
        let gone = Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        };
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Err(gone))).unwrap_err().0,
            1
        );
        assert_eq!(asked.get(), 5);
    }

    #[test]
    fn a_token_is_kept_in_one_rename_in_directories_only_this_account_reads() {
        let d = TestDir::new("login-token-keep");
        let home = Home::new(d.path());
        // The login's directory is its session's: no write makes it.
        let missing = keep(&home, "alice", "ghu_one").unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        assert!(!home.login_token_dir("alice").exists());
        open(&home, "alice").unwrap();
        let file = keep(&home, "alice", "ghu_one").unwrap();
        assert_eq!(file, home.login_token_dir("alice").join("token"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "ghu_one\n");
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(&home.token_dir(TokenDir::Logins)), 0o700);
        assert_eq!(mode(&home.login_token_dir("alice")), 0o700);
        // A rewrite replaces it whole and leaves no file beside it.
        let before = fs::metadata(&file).unwrap().ino();
        keep(&home, "alice", "ghu_two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "ghu_two\n");
        assert_ne!(fs::metadata(&file).unwrap().ino(), before);
        let names: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["token"]);
        assert_eq!(kept(&home, "alice").as_deref(), Some("ghu_two"));
        assert_eq!(kept(&home, "bob"), None);
    }

    #[test]
    fn a_wider_directory_is_narrowed_and_a_link_is_refused() {
        let d = TestDir::new("login-token-dirs");
        let home = Home::new(d.path());
        let logins = home.token_dir(TokenDir::Logins);
        fs::create_dir_all(&logins).unwrap();
        fs::set_permissions(&logins, fs::Permissions::from_mode(0o755)).unwrap();
        open(&home, "alice").unwrap();
        assert_eq!(mode(&logins), 0o700);
        let alice = home.login_token_dir("alice");
        fs::set_permissions(&alice, fs::Permissions::from_mode(0o755)).unwrap();
        keep(&home, "alice", "ghu_one").unwrap();
        assert_eq!(mode(&alice), 0o700);
        let elsewhere = d.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, logins.join("bob")).unwrap();
        assert!(open(&home, "bob").is_err());
        assert!(keep(&home, "bob", "ghu_b").is_err());
        assert!(!elsewhere.join("token").exists());
        assert_eq!(kept(&home, "bob"), None);
    }

    #[test]
    fn what_is_kept_for_a_login_is_removed_whole_and_its_lock_taken_once() {
        let d = TestDir::new("login-token-remove");
        let home = Home::new(d.path());
        let held = lock(&home, "alice").unwrap();
        assert!(held.is_some());
        assert!(running(&home, "alice"));
        open(&home, "alice").unwrap();
        keep(&home, "alice", "ghu_one").unwrap();
        assert!(clean::remove_login_token(&home, "alice"));
        assert!(!home.login_token_dir("alice").exists());
        assert!(clean::remove_login_token(&home, "alice"));
        assert!(home.token_dir(TokenDir::Logins).join("alice.lock").exists());
        drop(held);
        assert!(!running(&home, "alice"));
    }

    #[test]
    fn a_write_waits_for_the_end_and_puts_nothing_back_after_it() {
        let d = TestDir::new("login-token-end");
        let home = Home::new(d.path());
        // No session: nothing kept, though a directory was left.
        open(&home, "alice").unwrap();
        assert_eq!(keep_for_session(&home, "alice", "ghu_one").unwrap(), None);
        assert_eq!(kept(&home, "alice"), None);
        // A session runs, and its end has begun: it holds the writes' lock.
        let session = lock(&home, "alice").unwrap().unwrap();
        assert_eq!(
            keep_for_session(&home, "alice", "ghu_one").unwrap(),
            Some(home.login_token_dir("alice").join("token"))
        );
        let ending = clean::login_write_lock(&home, "alice").unwrap();
        let writer = std::thread::spawn({
            let home = home.clone();
            move || keep_for_session(&home, "alice", "ghu_two").unwrap()
        });
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(kept(&home, "alice").as_deref(), Some("ghu_one"));
        fs::remove_dir_all(home.login_token_dir("alice")).unwrap();
        drop(session);
        drop(ending);
        assert_eq!(writer.join().unwrap(), None);
        assert!(!home.login_token_dir("alice").exists());
    }

    #[test]
    fn the_session_lock_is_never_taken_through_a_link() {
        let d = TestDir::new("login-token-lock-link");
        let home = Home::new(d.path());
        let logins = home.token_dir(TokenDir::Logins);
        fs::create_dir_all(&logins).unwrap();
        let elsewhere = d.path().join("elsewhere.lock");
        std::os::unix::fs::symlink(&elsewhere, logins.join("alice.lock")).unwrap();
        assert!(lock(&home, "alice").is_err());
        assert!(!elsewhere.exists());
        // A link to a file that is there: refused the same, the file as it was.
        fs::write(&elsewhere, "left\n").unwrap();
        assert!(lock(&home, "alice").is_err());
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "left\n");
        // A session's start through it is refused, and makes nothing.
        let start = start(&home, "alice", Duration::ZERO, &whose_is("alice"));
        assert_eq!(start.unwrap_err(), 78);
        assert!(!home.login_token_dir("alice").exists());
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "left\n");
    }

    fn whose_is(login: &'static str) -> impl Fn(&str) -> Got<String> {
        move |_: &str| Ok(login.to_string())
    }

    #[test]
    fn a_session_waits_for_its_first_token_and_its_end_removes_it() {
        let d = TestDir::new("login-token-session");
        let home = Home::new(d.path());
        // A session killed before its end left bob's; nobody holds his lock.
        open(&home, "bob").unwrap();
        let writer = {
            let home = home.clone();
            std::thread::spawn(move || {
                let dir = home.login_token_dir("alice");
                for _ in 0..500 {
                    if running(&home, "alice") && dir.is_dir() {
                        let _w = clean::login_write_lock(&home, "alice").unwrap();
                        return keep(&home, "alice", "ghu_one").is_ok();
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                false
            })
        };
        let s = start(&home, "alice", Duration::from_secs(10), &whose_is("Alice")).unwrap();
        assert!(writer.join().unwrap());
        assert!(!home.login_token_dir("bob").exists());
        assert_eq!(kept(&home, "alice").as_deref(), Some("ghu_one"));
        // A second session of the login is refused, and takes nothing.
        let again = start(&home, "alice", Duration::ZERO, &whose_is("alice"));
        assert_eq!(again.unwrap_err(), 78);
        assert_eq!(kept(&home, "alice").as_deref(), Some("ghu_one"));
        assert!(s.end());
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
    }

    #[test]
    fn a_session_given_no_token_or_another_logins_ends_with_nothing_left() {
        let d = TestDir::new("login-token-refused");
        let home = Home::new(d.path());
        let none = start(&home, "alice", Duration::ZERO, &whose_is("alice"));
        assert_eq!(none.unwrap_err(), 64);
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
        // A token planted at its name, as no write of the command could.
        let planted = std::thread::spawn({
            let home = home.clone();
            move || {
                for _ in 0..500 {
                    if home.login_token_dir("alice").is_dir() {
                        return keep(&home, "alice", "ghu_bob").is_ok();
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                false
            }
        });
        let bobs = start(&home, "alice", Duration::from_secs(10), &whose_is("bob"));
        assert!(planted.join().unwrap());
        assert_eq!(bobs.unwrap_err(), 64);
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
    }
}
