//! A session's caller's token (#3426): a GitHub App user access token of a
//! person, which the caller gives on standard input and keeps fresh. The
//! factory never renews it: the caller writes it again before it expires.
//! It is kept for its login in `state/github-logins/<login>/token`, written
//! in one rename with mode 600, in directories only this account reads.
//! The session's container reads it there through a read-only mount
//! (console/core/src/sandbox.rs), the image's gh and git's helper each
//! time they need it. It never goes on a command line or in an environment.
//!
//!   console dev token <login> < token    check whose it is, then keep it
//!
//! Exit: 0 kept; 1 GitHub could not be asked, or the file could not be
//! written; 64 not a login, no token, or a token GitHub does not take as
//! the login's; 78 the settings.

use std::env;
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use tehas_core::accounts;
use tehas_core::file::{self, Temp};
use tehas_core::home::{Home, TokenDir};
use tehas_core::lock::{self, Held};
use tehas_core::sandbox::caller_login_ok;
use tehas_ports::{Got, Outcome};

/// The most bytes of a token.
const MAX: usize = 1024;

/// What names the login a token is, with one question to GitHub.
pub type Whose = dyn Fn(&str) -> Got<String>;

/// The login as tehas folds it, when it can name a token directory.
pub fn login_of(given: &str) -> Option<String> {
    let folded = accounts::folded(given);
    caller_login_ok(&folded).then_some(folded)
}

/// The token on `input`: one line of ASCII letters, digits, `_`, `-` and
/// `.`, its end of line optional. Err is the line for standard error, which
/// never holds the token.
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
/// 700, or narrowed to it. A link or anything else at its name is refused.
fn private_dir(dir: &Path) -> io::Result<()> {
    match fs::DirBuilder::new().mode(0o700).create(dir) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => {}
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

/// Keeps `token` as `login`'s: written beside the token file and renamed
/// over it, so the session reads the old token or the new one, never half
/// of one. The file it is in.
pub fn keep(home: &Home, login: &str, token: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(home.state_dir())?;
    private_dir(&home.token_dir(TokenDir::Logins))?;
    let dir = home.login_token_dir(login);
    private_dir(&dir)?;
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

/// What is kept for `login` removed: its directory, token and all. True
/// when nothing of it stays.
pub fn remove(home: &Home, login: &str) -> bool {
    let dir = home.login_token_dir(login);
    match fs::remove_dir_all(&dir) {
        Ok(()) => true,
        Err(e) => e.kind() == io::ErrorKind::NotFound,
    }
}

/// The lock of the one session that acts with `login`'s token, taken now
/// or not at all: `state/github-logins/<login>.lock`. None when another
/// holds it. Err is the line for standard error.
pub fn lock(home: &Home, login: &str) -> Result<Option<Held>, String> {
    private_dir(&home.token_dir(TokenDir::Logins)).map_err(|e| e.to_string())?;
    let path = home
        .token_dir(TokenDir::Logins)
        .join(format!("{login}.lock"));
    lock::try_lock(&path)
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
    match keep(&home, &login, &token) {
        Ok(file) => {
            tehas_core::outln!(
                "console dev token: kept the token of {login} in {}",
                file.display()
            );
            0
        }
        Err(e) => {
            say(&format!("could not keep the token of {login}: {e}"));
            1
        }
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
        assert_eq!(read("a".repeat(MAX).as_bytes()).unwrap().len(), MAX);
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
        keep(&home, "alice", "ghu_one").unwrap();
        assert_eq!(mode(&logins), 0o700);
        let elsewhere = d.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, logins.join("bob")).unwrap();
        assert!(keep(&home, "bob", "ghu_b").is_err());
        assert!(!elsewhere.join("token").exists());
        assert_eq!(kept(&home, "bob"), None);
    }

    #[test]
    fn what_is_kept_for_a_login_is_removed_whole_and_its_lock_taken_once() {
        let d = TestDir::new("login-token-remove");
        let home = Home::new(d.path());
        keep(&home, "alice", "ghu_one").unwrap();
        let held = lock(&home, "alice").unwrap();
        assert!(held.is_some());
        assert!(remove(&home, "alice"));
        assert!(!home.login_token_dir("alice").exists());
        assert!(remove(&home, "alice"));
        assert!(home.token_dir(TokenDir::Logins).join("alice.lock").exists());
    }
}
