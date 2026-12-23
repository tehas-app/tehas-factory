//! A session's caller's token (#3426): a person's user token of the App
//! that expires, which the caller gives on standard input and keeps
//! fresh. The factory never renews it: the caller writes it again before
//! it expires. It is kept for its login in the one place, the login's
//! directory `state/adapter-logins/<login>`: the token, its end
//! `token.expires`, the name git signs with `user` and the id of the
//! account the provider said it is `account`, each mode 600,
//! each put in place in its own rename, the end first, so a keep that
//! cannot write the end changes nothing. In directories only this
//! account reads. The same directory is the mount source of the
//! session's container, which reads the files read-only
//! (console/core/src/sandbox.rs): the record and what the container
//! reads are the same files, and nothing else holds a copy:
//! forge.sock of the session reads them again for each call ([`Lent`]).
//! The account's id is no secret, and a container cannot write it. The
//! shapes of the tokens taken are the entry's, from the release's
//! default entries (`token_shapes`), no constant of this program's, and
//! only the shapes its entry marks as a person's (`person`) are taken.
//! Where a line a person reads names the provider it speaks the entry's
//! label. The token never goes on a command line, in an argument, in an
//! environment or into a line this program prints.
//!
//! The person brings the token; nothing is minted here. Whose it is comes
//! from one question: `me` of the identity port on a handle opened as the
//! person, the brought token lent to that call alone and the factory's
//! own credential never with it (console/adapter-api/src/lend.rs).
//!
//! A token is kept only while a session of its login runs: a session
//! runs while it holds the login's session lock. The session makes the
//! one place empty under that lock and waits for the first token, and
//! its end removes it under the lock of the login's writes
//! (console/ops/src/clean.rs), which every hand takes, so no write puts
//! a token back after the end. A write asks whether a session runs only
//! under that lock of the writes, first before it reads the token and
//! again before it keeps it, so one writer's question is never taken by
//! another for a session, and a session that ends in between keeps
//! nothing: with no running session at either ask the token has nowhere
//! to be kept, nothing is written, and the command ends 3. `tehasbot
//! clean` and the start of a session remove what a session killed before
//! its end left in the one place, so a dead session cannot shadow the
//! next one.
//!
//!   console dev token <login> < token    check whose it is, then keep it
//!
//! Exit: 0 kept; 1 the provider could not be asked, the lock of the
//! login's writes could not be taken, or the file could not be written;
//! 3 no session of the login runs, the token kept for none; 64 not a
//! login, no token, no token in a shape the entry marks as a person's, a
//! token the provider does not take as the login's, or a token the
//! answer says is another's; 78 the settings or the shipped entries.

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
use tehas_core::plugin::vetted::TokenShape;
use tehas_core::sandbox::caller_login_ok;
use tehas_ops::clean;
use tehas_ports::{Account, AccountId, At, Got, Outcome, PersonToken, Secret, Token};

/// The most bytes of a token.
const MAX: usize = 1024;

/// How long a token whose caller named no end stands: a person's token
/// of the shipped entries lives about eight hours, and the caller writes
/// it again before it goes.
const HORIZON: i64 = 8 * 3600;

/// What names the login a token is, with one question to the provider:
/// the login to ask as, the token lent to the asking, the account the
/// answer says the token is whose.
pub type Whose = dyn Fn(&str, &str) -> Got<Account>;

/// The provider's own words, read from its entry of the release's
/// default entries: the label a person reads, and the shapes of the
/// tokens the entry takes.
pub struct Kind {
    pub label: String,
    pub shapes: Vec<TokenShape>,
}

/// The github entry's label and token shapes, from the shipped defaults.
/// None when the entries hold no github entry that speaks both. Only the
/// shapes the entry marks as a person's kind are taken: the list of
/// shapes tells tokens apart, it does not say what a person may bring.
pub fn kind() -> Option<Kind> {
    crate::wiring::github_words().map(|(label, shapes)| Kind {
        label,
        shapes: shapes.into_iter().filter(|s| s.person).collect(),
    })
}

/// The login as tehas folds it, when it can name a token directory.
pub fn login_of(given: &str) -> Option<String> {
    let folded = accounts::folded(given);
    caller_login_ok(&folded).then_some(folded)
}

/// Whether `text` is a token of one of the `shapes` the entry names. The
/// rest of the line is taken only where the prefix matches: a line
/// shorter than a prefix is no token, never a panic.
fn shaped(text: &[u8], shapes: &[TokenShape]) -> bool {
    shapes.iter().any(|s| {
        text.strip_prefix(s.prefix.as_bytes()).is_some_and(|rest| {
            u64::from(s.least) <= text.len() as u64 && rest.iter().all(|b| s.rest.holds(*b))
        })
    })
}

/// The token on `input`: one line of ASCII letters, digits, `_`, `-` and
/// `.`, its end of line optional, in one of the shapes the entry names;
/// a second line, when there is one, its end in epoch seconds. Err is
/// the line for standard error, which never holds the token.
pub fn read(input: impl Read, kind: &Kind) -> Result<(String, i64), String> {
    let mut bytes = Vec::new();
    input
        .take((MAX + 40) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "could not read the token from standard input".to_string())?;
    let text = bytes.strip_suffix(b"\n").unwrap_or(&bytes);
    let text = text.strip_suffix(b"\r").unwrap_or(text);
    let lines: Vec<&[u8]> = text.split(|b| *b == b'\n').collect();
    let token = lines[0];
    if kind.shapes.is_empty() {
        return Err(format!(
            "the {} entry names no such kind: a person brings only a user token of the adapter's app that expires",
            kind.label
        ));
    }
    if token.is_empty() {
        return Err("no token on standard input".to_string());
    }
    let shaped_line = token
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    if token.len() > MAX || !shaped_line || lines.len() > 2 {
        return Err(
            "not a token on standard input: one line of letters, digits, _, - and .".to_string(),
        );
    }
    let until = match lines.get(1) {
        None => tehas_core::time::now() + HORIZON,
        Some(secs)
            if !secs.is_empty() && secs.len() <= 12 && secs.iter().all(|c| c.is_ascii_digit()) =>
        {
            secs.iter()
                .map(|c| i64::from(c - b'0'))
                .fold(0, |sum, d| sum * 10 + d)
        }
        Some(_) => {
            return Err(
                "not a token on standard input: one line of letters, digits, _, - and ."
                    .to_string(),
            )
        }
    };
    if until <= tehas_core::time::now() {
        return Err(not_a_token(&kind.label));
    }
    if !shaped(token, &kind.shapes) {
        return Err(not_a_token(&kind.label));
    }
    Ok((String::from_utf8_lossy(token).into_owned(), until))
}

/// The refusal of a line that is no token of the provider's kinds. It
/// names the provider and no bytes of what was given.
fn not_a_token(label: &str) -> String {
    format!("not a {label} token on standard input: one of the shapes its entry names")
}

/// The id of the account `token` is, where that is `login`'s (folded), by
/// one question to the provider. Err is the exit status and the line for
/// standard error.
pub fn belongs(
    login: &str,
    token: &str,
    whose: &dyn Fn(&str, &str) -> Got<Account>,
    kind: &Kind,
) -> Result<String, (u8, String)> {
    let unasked = || {
        (
            1,
            format!("{} could not be asked whose the token is", kind.label),
        )
    };
    match whose(login, token) {
        Ok(theirs) if accounts::folded(theirs.login.as_str()) == login => theirs
            .id
            .map(|id| id.as_str().to_string())
            .filter(|id| account_ok(id))
            .ok_or_else(unasked),
        Ok(theirs) => Err((
            64,
            format!("the token is {}'s, not {login}'s", theirs.login.as_str()),
        )),
        Err(Outcome::SignedOut | Outcome::Forbidden) => Err((
            64,
            format!(
                "{} does not take the token given for {login}; it may have expired",
                kind.label
            ),
        )),
        Err(_) => Err(unasked()),
    }
}

/// Whether `id` stands on the one line of the file `account`.
fn account_ok(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_graphic())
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

/// The one place of `login`'s token, made as a directory only this
/// account reads: the record of its caller's token and the mount source
/// of its session's container, the same two files for both.
pub fn open(home: &Home, login: &str) -> io::Result<()> {
    ensure_logins(home)?;
    private_dir(&home.login_token_dir(login), true)
}

/// Keeps `token` as `login`'s in the one place, beside its end, the id
/// `account` the provider proved it to be and the name git signs it with (the one word of
/// [`tehas_ops::github::GIT_ACCESS_TOKEN`], as the App's token carries
/// beside its own): the end goes first, then the name and the account, and
/// the token itself last, each put in place in its own rename, so the session and
/// its container read the old files or the new ones, never half. A keep
/// that cannot write the end changes nothing, none ever puts a new token
/// beside the old end, and no session finds a new token whose name is
/// not there: a token not kept leaves the one before it. The token file.
pub fn keep(
    home: &Home,
    login: &str,
    token: &str,
    until: i64,
    account: &str,
) -> io::Result<PathBuf> {
    ensure_logins(home)?;
    let dir = home.login_token_dir(login);
    private_dir(&dir, true)?;
    file::write_atomic(
        &dir.join("token.expires"),
        format!("{until}\n").as_bytes(),
        0o600,
        &Temp::Unique,
    )?;
    file::write_atomic(
        &dir.join("user"),
        format!("{}\n", tehas_ops::github::GIT_ACCESS_TOKEN).as_bytes(),
        0o600,
        &Temp::Unique,
    )?;
    file::write_atomic(
        &dir.join(ACCOUNT),
        format!("{account}\n").as_bytes(),
        0o600,
        &Temp::Unique,
    )?;
    file::write_atomic(
        &dir.join("token"),
        format!("{token}\n").as_bytes(),
        0o600,
        &Temp::Unique,
    )?;
    Ok(dir.join("token"))
}

/// The token kept for `login` in the one place, when one is there and is
/// a token, with its end.
pub fn kept(home: &Home, login: &str, kind: &Kind) -> Option<(String, i64)> {
    let dir = home.login_token_dir(login);
    let whole = fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir());
    let text = fs::read(dir.join("token")).ok().filter(|_| whole)?;
    let (token, _) = read(text.as_slice(), kind).ok()?;
    let until = fs::read_to_string(dir.join("token.expires")).ok()?;
    let until = until.trim();
    if until.is_empty() || until.len() > 12 || !until.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    until.parse::<i64>().ok().map(|u| (token, u))
}

/// The file of the id of the account a kept token was proved to be.
const ACCOUNT: &str = "account";

/// The person's token of a running session, for its forge.sock: read from
/// the login's one place at each call and kept by nothing here.
pub struct Lent {
    home: Home,
    login: String,
    /// The account the provider proved the session's first token to be.
    account: String,
    kind: Kind,
}

impl Lent {
    /// The token that stands for the login now, for one call: None where
    /// none does, where it is past its end, and where it was proved to be
    /// another account than the session's. The files are read under the
    /// lock of the login's writes, so the end and the account are the
    /// token's own.
    pub fn now(&self) -> Option<PersonToken> {
        let _writes = clean::login_write_lock(&self.home, &self.login).ok()?;
        let (token, until) = kept(&self.home, &self.login, &self.kind)?;
        let file = self.home.login_token_dir(&self.login).join(ACCOUNT);
        let account = fs::read_to_string(file).ok()?;
        let same = account.strip_suffix('\n') == Some(self.account.as_str());
        (same && until > tehas_core::time::now()).then(|| {
            PersonToken::new(
                Token::new(Secret::new(token), At::new(until)),
                AccountId::new(self.account.clone()),
            )
        })
    }
}

/// The directory of the logins' locks made, as every taker of one of
/// them makes it first: `state/adapter-logins`, mode 700.
fn ensure_logins(home: &Home) -> io::Result<()> {
    fs::create_dir_all(home.state_dir())?;
    private_dir(&home.token_dir(TokenDir::Logins), true)
}

/// The lock of the one session that acts with `login`'s token, taken now
/// or not at all: `state/adapter-logins/<login>.lock`, never through a
/// link. None when another holds it. Err is the line for standard error.
pub fn lock(home: &Home, login: &str) -> Result<Option<Held>, String> {
    ensure_logins(home).map_err(|e| e.to_string())?;
    clean::take_login_session_lock(home, login)
}

/// Whether a session of `login` runs: it holds the login's session lock.
fn running(home: &Home, login: &str) -> bool {
    lock::probe(&clean::login_session_lock(home, login)) == Probe::Held
}

/// A session that acts as a login: its lock held, the one place made
/// empty and filled with its caller's first token. What stands there goes
/// when the session ends, or when this drops first.
#[derive(Debug)]
pub struct Session {
    home: Home,
    login: String,
    /// The account its first token was proved to be; empty until then.
    account: String,
    lock: Option<Held>,
}

impl Session {
    /// The login's token for the session's forge.sock, in the shapes of
    /// `kind`.
    pub fn lent(&self, kind: Kind) -> Lent {
        Lent {
            home: self.home.clone(),
            login: self.login.clone(),
            account: self.account.clone(),
            kind,
        }
    }

    /// The end: the one place removed under the lock of the login's
    /// writes, which stays held until the session lock is given back:
    /// a give waiting on that lock asks under it and finds no session
    /// running, so nothing comes back after the end. True when nothing
    /// stays.
    pub fn end(mut self) -> bool {
        self.close()
    }

    /// The end of the one place: the writes' lock taken, the removal
    /// under it, the session lock given back while the writes' lock is
    /// still held, and the writes given back last. When the writes'
    /// lock cannot be taken, the session lock goes first and the
    /// removal follows: a give that could take the writes' lock asks
    /// then and finds no session.
    fn close(&mut self) -> bool {
        match clean::login_write_lock(&self.home, &self.login) {
            Ok(writes) => {
                let gone = clean::remove_login_token_under(&self.home, &self.login, &writes);
                self.lock = None;
                drop(writes);
                gone
            }
            Err(_) => {
                self.lock = None;
                clean::remove_login_token(&self.home, &self.login)
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        if self.lock.is_some() {
            let _ = self.close();
        }
    }
}

/// The start of a session that acts as `login`: what sessions killed
/// before their end left is removed, the login's lock taken, the one
/// place made empty, and the caller's first token waited for up to
/// `wait` and checked with the provider; what was found stands in the
/// one place, which its container mounts. The wait asks `stop` at each
/// of its turns and ends the session through its one end when stopped.
/// Err is the exit status, said: 78 another session of the login is
/// open or a directory cannot be made; 64 no token was given in time,
/// or the provider does not take it as the login's; 1 the provider
/// could not be asked; 130 the wait was stopped. What was made goes
/// with the Err.
pub fn start(
    home: &Home,
    login: &str,
    wait: Duration,
    whose: &Whose,
    kind: &Kind,
    stop: &dyn Fn() -> bool,
) -> Result<Session, u8> {
    // What a session killed before its end left in the one place goes
    // first: its login's lock stands unheld, as `tehasbot clean` asks.
    for (shown, gone) in clean::sweep_login_tokens(home, false) {
        if gone {
            tehas_core::outln!("tehas dev: removed {shown}, a caller's token no session holds");
        } else {
            eprintln!("tehas dev: could not remove {shown}, a caller's token no session holds");
        }
    }
    // Under the lock of the writes, and while no session of the login
    // can be answered for: the one place is made empty before the
    // session's lock is taken, so no keep is ever emptied after it.
    let dir = home.login_token_dir(login);
    let made_empty = |e: &dyn std::fmt::Display| -> u8 {
        eprintln!("tehas dev: {} could not be made empty: {e}", dir.display());
        78
    };
    {
        ensure_logins(home).map_err(|e| made_empty(&e))?;
        let _writes = clean::login_write_lock(home, login).map_err(|e| made_empty(&e))?;
        if running(home, login) {
            eprintln!("tehas dev: a session that acts as {login} is open, not starting another");
            return Err(78);
        }
        if fs::remove_dir_all(&dir).is_err_and(|e| e.kind() != io::ErrorKind::NotFound)
            || fs::symlink_metadata(&dir).is_ok()
        {
            return Err(made_empty(&"what stands there could not be removed"));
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
    let mut session = Session {
        home: home.clone(),
        login: login.to_string(),
        account: String::new(),
        lock: Some(held),
    };
    // The session's lock is held: a keep can now be answered for, and
    // nothing empties what one stands in.
    if open(home, login).is_err() {
        return Err(made_empty(&"the directory could not be made"));
    }
    let secs = wait.as_secs();
    tehas_core::outln!(
        "tehas dev: waiting up to {secs} seconds for the token of {login}: its caller gives it to console dev token {login}"
    );
    let deadline = Instant::now() + wait;
    let (token, _) = loop {
        if stop() {
            // A caught signal during the wait: the session goes through
            // its one end and the command answers 130.
            session.end();
            tehas_core::outln!("tehas dev: stopped while waiting for the token of {login}");
            return Err(130);
        }
        if let Some(found) = kept(home, login, kind) {
            break found;
        }
        if Instant::now() >= deadline {
            eprintln!(
                "tehas dev: no token of {login} was given within {secs} seconds, not starting a session"
            );
            return Err(64);
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    session.account = belongs(login, &token, whose, kind).map_err(|(rc, why)| {
        eprintln!("tehas dev: {why}, not starting a session");
        rc
    })?;
    Ok(session)
}

/// `console dev token <login>`, the token on standard input.
pub fn command(given: &str, whose: impl FnOnce(&str) -> Option<Box<Whose>>) -> u8 {
    let say = |line: &str| eprintln!("console dev token: {line}");
    let Some(login) = login_of(given) else {
        // Never the word itself: who mistypes a token into the login's
        // place must not see it back on the screen.
        say("not a login: the word given in its place names none");
        return 64;
    };
    if let Err(rc) = crate::settings::loaded(&["TEHAS_REPO"]) {
        return rc;
    }
    let Some(home) = Home::from_env() else {
        say("TEHAS_HOME is not set");
        return 78;
    };
    let Some(kind) = kind() else {
        say("the release's default entries name no provider and no token shapes");
        return 78;
    };
    // Whether a session of the login runs, asked under the lock of the
    // login's writes, as the write asks again; given back before the
    // token is read or the provider asked. With none running the token
    // has nowhere to be kept.
    match ask_session(&home, &login) {
        Ok(true) => {}
        Ok(false) => {
            say(&no_session(&login));
            return 3;
        }
        Err(e) => {
            say(&format!(
                "could not ask whether a session acts as {login}: {e}"
            ));
            return 1;
        }
    };
    let (token, until) = match read(io::stdin().lock(), &kind) {
        Ok(found) => found,
        Err(why) => {
            say(&why);
            return 64;
        }
    };
    let Some(whose) = whose(&env::var("TEHAS_REPO").unwrap_or_default()) else {
        say("TEHAS_REPO is not owner/name");
        return 78;
    };
    let account = match belongs(&login, &token, &*whose, &kind) {
        Ok(account) => account,
        Err((rc, why)) => {
            say(&why);
            return rc;
        }
    };
    match write_kept(&home, &login, &token, until, &account) {
        Ok(Some(file)) => {
            tehas_core::outln!(
                "console dev token: kept the token of {login} in {}",
                file.display()
            );
            0
        }
        Ok(None) => {
            say(&no_session(&login));
            3
        }
        Err(e) => {
            say(&format!("could not keep the token of {login}: {e}"));
            1
        }
    }
}

/// The person's line for a token with nowhere to be kept: it names that
/// no session of the login runs.
fn no_session(login: &str) -> String {
    format!("no session of {login} runs, the token is kept for none")
}

/// Whether a session of `login` runs: it holds the login's session lock,
/// asked under the lock of the login's writes, which the session's end
/// holds while it removes. The answer is given back before the token is
/// read or the provider asked, so no writer's question is ever taken by
/// another for a session.
fn ask_session(home: &Home, login: &str) -> io::Result<bool> {
    ensure_logins(home)?;
    match clean::login_write_lock(home, login) {
        Ok(_writes) => Ok(running(home, login)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

/// [`keep`] under the lock of the login's writes, which the session's
/// end holds while it removes the one place. The session is asked again
/// under that lock and the keep obeys that second answer. Ok(None): the
/// second ask found none running, as one that ended while the token was
/// on its way, and nothing was written.
fn write_kept(
    home: &Home,
    login: &str,
    token: &str,
    until: i64,
    account: &str,
) -> io::Result<Option<PathBuf>> {
    ensure_logins(home)?;
    let _writes = clean::login_write_lock(home, login)?;
    if !running(home, login) {
        return Ok(None);
    }
    keep(home, login, token, until, account).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::fs::inotify::{self, ReadFlags, WatchFlags};
    use rustix::io::Errno;
    use std::cell::Cell;
    use std::mem::MaybeUninit;
    use std::os::fd::OwnedFd;
    use tehas_core::plugin::vetted::TokenRest;
    use tehas_core::testdir::TestDir;
    use tehas_ports::{Passing, Sent};

    fn mode(p: &Path) -> u32 {
        fs::symlink_metadata(p).unwrap().permissions().mode() & 0o777
    }

    /// A kind of the shipped shapes: the entry's words, and one shape of
    /// letters and digits of at least sixteen, marked as a person's kind.
    fn kind() -> Kind {
        Kind {
            label: "GitHub".to_string(),
            shapes: vec![TokenShape {
                prefix: "ghu_".to_string(),
                rest: TokenRest::Alnum,
                least: 16,
                person: true,
            }],
        }
    }

    /// A watch on `dirs` for [`seen`].
    fn watched(dirs: &[PathBuf]) -> OwnedFd {
        let fd = inotify::init(inotify::CreateFlags::NONBLOCK).unwrap();
        let of = WatchFlags::OPEN | WatchFlags::CLOSE_WRITE;
        for dir in dirs {
            inotify::add_watch(&fd, dir, of | WatchFlags::DELETE | WatchFlags::MOVED_TO).unwrap();
        }
        fd
    }

    /// What was done to the locks, the token and the one place since the
    /// last ask, in the order the kernel saw it.
    fn seen(fd: &OwnedFd) -> Vec<String> {
        let mut buf = [MaybeUninit::uninit(); 4096];
        let mut events = inotify::Reader::new(fd, &mut buf);
        let mut all = Vec::new();
        while let Some(e) = match events.next() {
            Err(Errno::AGAIN) => None,
            read => Some(read.expect("the file events are read")),
        } {
            let lost = e.events().contains(ReadFlags::QUEUE_OVERFLOW);
            assert!(!lost, "the kernel's queue of file events ran over");
            let name = e.file_name().map_or("", |n| n.to_str().unwrap());
            let did = match e.events() {
                f if f.contains(ReadFlags::DELETE) => "gone",
                f if f.contains(ReadFlags::MOVED_TO) => "in place",
                f if !name.ends_with(".lock") || f.contains(ReadFlags::ISDIR) => continue,
                f if f.contains(ReadFlags::OPEN) => "open",
                _ => "closed",
            };
            if name.ends_with(".lock") || ["alice", "token"].contains(&name) {
                all.push(format!("{did} {name}"));
            }
        }
        all
    }

    /// The id every token of these laws is proved to be, but where one says.
    const ID: &str = "7";

    fn account(login: &str) -> Account {
        let person = tehas_ports::AccountKind::Person;
        let realm = tehas_ports::Realm::CodeHost;
        let mut account = Account::new(realm, tehas_ports::Login::new(login), person);
        account.id = Some(AccountId::new(ID));
        account
    }

    fn one(text: &[u8]) -> Result<String, String> {
        read(text, &kind()).map(|(token, _)| token)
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
        assert_eq!(
            one(b"ghu_abc123def456789\n").unwrap(),
            "ghu_abc123def456789"
        );
        assert_eq!(one(b"ghu_abc123def456789").unwrap(), "ghu_abc123def456789");
        assert_eq!(
            one(b"ghu_abc123def456789\r\n").unwrap(),
            "ghu_abc123def456789"
        );
        assert_eq!(one(b"").unwrap_err(), "no token on standard input");
        assert_eq!(one(b"\n").unwrap_err(), "no token on standard input");
        let long = "a".repeat(MAX + 1);
        for bad in [
            "ghu_abc123def456789\nghu_abc123def456789\n",
            "ghu abc123def456789\n",
            "ghu_\"x123def456789\n",
            "ghu_\\x123def456789\n",
            "ghu_é123def456789\n",
            long.as_str(),
        ] {
            let why = one(bad.as_bytes()).unwrap_err();
            assert!(why.starts_with("not a token"), "{bad:?}: {why}");
            assert!(!why.contains("ghu_"), "{why}");
        }
        let longest = format!("ghu_{}", "a".repeat(MAX - 4));
        assert_eq!(one(longest.as_bytes()).unwrap().len(), MAX);
    }

    #[test]
    fn a_token_stands_in_the_shape_the_entry_names_and_takes_its_end() {
        // The second line, when the caller knows it: the token's end.
        let (token, until) = read(
            format!("ghu_abc123def456789\n{}\n", tehas_core::time::now() + 60).as_bytes(),
            &kind(),
        )
        .unwrap();
        assert_eq!(token, "ghu_abc123def456789");
        assert!(until > tehas_core::time::now());
        // A token of another shape, too short or of another kind, is
        // refused; the refusal names the provider and not the bytes.
        for other in [
            "ghp_classiclongenough",
            "ghs_app",
            "abc1234567890123",
            "GHU_abc123def456789",
            "ghu_short",
        ] {
            let why = one(format!("{other}\n").as_bytes()).unwrap_err();
            assert_eq!(
                why, "not a GitHub token on standard input: one of the shapes its entry names",
                "{other}"
            );
            assert!(!why.contains(other), "{why}");
        }
        // An end already gone is no token either.
        assert!(one(b"ghu_abc123def456789\n1\n").is_err());
    }

    /// Only the kind a person may bring is taken: the shape its entry
    /// marks, the user token of the App that expires. Of two shapes the
    /// entry carries, the read of a brought token takes the marked one
    /// and refuses the rest in the entry's own words, naming no bytes.
    #[test]
    fn only_a_user_token_of_an_app_that_expires_is_taken() {
        let marked = TokenShape {
            prefix: "per_".to_string(),
            rest: TokenRest::Alnum,
            least: 16,
            person: true,
        };
        let unmarked = TokenShape {
            prefix: "tok_".to_string(),
            rest: TokenRest::Alnum,
            least: 16,
            person: false,
        };
        let kind = Kind {
            label: "Fixture".to_string(),
            shapes: vec![marked.clone()],
        };
        let long = "a".repeat(16);
        let token = format!("{}{}", marked.prefix, long);
        assert_eq!(
            read(format!("{token}\n").as_bytes(), &kind).unwrap().0,
            token,
            "the marked shape, the person's kind, is taken"
        );
        for other in [
            format!("{}{}", unmarked.prefix, long),
            format!("{}{}", marked.prefix, "a".repeat(8)),
            format!("{}{}", marked.prefix.to_uppercase(), long),
            format!("{}{}", unmarked.prefix.to_uppercase(), long),
        ] {
            let why = read(format!("{other}\n").as_bytes(), &kind).unwrap_err();
            assert_eq!(
                why,
                format!(
                    "not a {} token on standard input: one of the shapes its entry names",
                    kind.label
                ),
                "{other}"
            );
            assert!(!why.contains(&other), "{why}");
        }
    }

    /// A shape the entry carries but does not mark is no kind a person
    /// may bring: the list of shapes tells tokens apart, the mark says
    /// what a person may bring. Over the shapes the release ships, every
    /// token of an unmarked shape is a shaped token of the entry and is
    /// refused by the read of a brought one, in the entry's own words.
    /// An entry that marks none refuses every token with the line that
    /// says it names no such kind.
    #[test]
    fn a_shape_without_the_mark_is_refused() {
        let (label, shapes) = crate::wiring::github_words()
            .expect("the release ships the github entry and its shapes");
        assert!(!shapes.is_empty());
        let marked: Vec<TokenShape> = shapes.iter().filter(|s| s.person).cloned().collect();
        assert!(
            !marked.is_empty(),
            "the shipped entry marks the kind a person may bring"
        );
        let kind = Kind {
            label: label.clone(),
            shapes: marked,
        };
        for s in shapes.iter().filter(|s| !s.person) {
            let token = format!("{}{}", s.prefix, "a".repeat(usize::from(s.least)));
            assert!(
                shaped(token.as_bytes(), &shapes),
                "{token} is a shape the entry carries"
            );
            let why = read(format!("{token}\n").as_bytes(), &kind).unwrap_err();
            assert_eq!(
                why,
                format!("not a {label} token on standard input: one of the shapes its entry names"),
                "an unmarked shape is refused though the entry names it"
            );
            assert!(!why.contains(&token), "{why}");
        }
        let none = Kind {
            label: label.clone(),
            shapes: Vec::new(),
        };
        assert_eq!(
            read(&b"per_anythinglong0000\n"[..], &none).unwrap_err(),
            format!(
                "the {label} entry names no such kind: a person brings only a user token of the adapter's app that expires"
            )
        );
    }

    /// A line shorter than a shape's prefix is no token and never a panic,
    /// across the shapes the release ships: the rest of a line is taken
    /// only where its prefix matches.
    #[test]
    fn a_line_shorter_than_a_shape_is_refused_and_never_panics() {
        // The shapes of the entry before the mark's filter: this law
        // speaks of every shape the release ships, marked or not, so it
        // takes them where they stand, not through the person's kind.
        let shipped = crate::wiring::github_words()
            .expect("the release ships the github entry and its shapes")
            .1;
        assert!(!shipped.is_empty());
        assert!(!shaped(b"", &shipped));
        let shortest = shipped.iter().map(|s| s.prefix.len()).min().unwrap();
        for len in 1..shortest {
            assert!(!shaped(&vec![b'g'; len], &shipped), "a line of {len} g's");
        }
        for s in &shipped {
            let short = &s.prefix.as_bytes()[..s.prefix.len() - 1];
            assert!(!shaped(short, &shipped), "one byte shy of {}", s.prefix);
        }
        // The read of such a line is a refusal, not a panic.
        assert_eq!(
            one(b"ab").unwrap_err(),
            "not a GitHub token on standard input: one of the shapes its entry names"
        );
    }

    #[test]
    fn a_token_belongs_when_the_provider_names_its_login_asked_once() {
        let asked = Cell::new(0);
        let answer = |a: Got<Account>| {
            let asked = &asked;
            move |login: &str, token: &str| {
                assert_eq!((login, token), ("alice", "ghu_t"));
                asked.set(asked.get() + 1);
                a.clone()
            }
        };
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Ok(account("Alice"))), &kind()),
            Ok(ID.to_string())
        );
        assert_eq!(asked.get(), 1);
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Ok(account("bob"))), &kind()),
            Err((64, "the token is bob's, not alice's".to_string()))
        );
        for refused in [Outcome::SignedOut, Outcome::Forbidden] {
            let (rc, why) = belongs("alice", "ghu_t", &answer(Err(refused)), &kind()).unwrap_err();
            assert_eq!(rc, 64);
            assert!(why.contains("does not take"), "{why}");
        }
        let gone = Outcome::Unavailable {
            why: Passing::Unreachable,
            sent: Sent::No,
        };
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Err(gone)), &kind())
                .unwrap_err()
                .0,
            1
        );
        // An account the answer gives no id is not proved.
        let mut unnamed = account("alice");
        unnamed.id = None;
        assert_eq!(
            belongs("alice", "ghu_t", &answer(Ok(unnamed)), &kind())
                .unwrap_err()
                .0,
            1
        );
        assert_eq!(asked.get(), 6);
    }

    #[test]
    fn a_token_is_kept_in_one_rename_in_directories_only_this_account_reads() {
        let d = TestDir::new("login-token-keep");
        let home = Home::new(d.path());
        let file = keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        assert_eq!(file, home.login_token_dir("alice").join("token"));
        assert_eq!(fs::read_to_string(&file).unwrap(), "ghu_abc123def456789\n");
        assert_eq!(mode(&file), 0o600);
        assert_eq!(
            fs::read_to_string(home.login_token_dir("alice").join("token.expires")).unwrap(),
            "4102444800\n"
        );
        assert_eq!(mode(&home.login_token_dir("alice")), 0o700);
        // A rewrite replaces it whole and leaves no file beside it.
        let before = fs::metadata(&file).unwrap().ino();
        keep(&home, "alice", "ghu_two000000000000", 4102444800, ID).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "ghu_two000000000000\n");
        assert_ne!(fs::metadata(&file).unwrap().ino(), before);
        let mut names: Vec<_> = fs::read_dir(file.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        assert_eq!(names, ["account", "token", "token.expires", "user"]);
        let found = kept(&home, "alice", &kind());
        assert_eq!(
            found.map(|(t, _)| t).as_deref(),
            Some("ghu_two000000000000")
        );
        assert_eq!(kept(&home, "bob", &kind()), None);
    }

    #[test]
    fn a_wider_directory_is_narrowed_and_a_link_is_refused() {
        let d = TestDir::new("login-token-dirs");
        let home = Home::new(d.path());
        open(&home, "alice").unwrap();
        let logins = home.token_dir(TokenDir::Logins);
        fs::set_permissions(&logins, fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(
            home.login_token_dir("alice"),
            fs::Permissions::from_mode(0o755),
        )
        .unwrap();
        keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        assert_eq!(mode(&logins), 0o700);
        assert_eq!(mode(&home.login_token_dir("alice")), 0o700);
        // A link at a login's name is no directory of this account: it is
        // refused, and nothing of what it points to is touched.
        let elsewhere = d.path().join("elsewhere");
        fs::create_dir_all(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, logins.join("bob")).unwrap();
        assert!(open(&home, "bob").is_err());
        assert!(keep(&home, "bob", "ghu_b0000000000000", 4102444800, ID).is_err());
        assert!(!elsewhere.join("token").exists());
        assert_eq!(kept(&home, "bob", &kind()), None);
    }

    #[test]
    fn what_is_kept_for_a_login_is_removed_whole_and_its_lock_taken_once() {
        let d = TestDir::new("login-token-remove");
        let home = Home::new(d.path());
        let held = lock(&home, "alice").unwrap();
        assert!(held.is_some());
        assert!(running(&home, "alice"));
        open(&home, "alice").unwrap();
        keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        assert!(clean::remove_login_token(&home, "alice"));
        assert!(!home.login_token_dir("alice").exists());
        assert!(clean::remove_login_token(&home, "alice"));
        assert!(home.token_dir(TokenDir::Logins).join("alice.lock").exists());
        drop(held);
        assert!(!running(&home, "alice"));
    }

    #[test]
    fn a_write_waits_for_the_end_and_puts_nothing_back_into_the_container() {
        let d = TestDir::new("login-token-end");
        let home = Home::new(d.path());
        // A session of the login runs: its lock is held, and its caller's
        // first token stands in the one place.
        let session = lock(&home, "alice").unwrap().unwrap();
        keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        assert_eq!(
            kept(&home, "alice", &kind()).map(|(t, _)| t).as_deref(),
            Some("ghu_abc123def456789")
        );
        // The session runs, and its end has begun: it holds the writes'
        // lock while it removes.
        let ending = clean::login_write_lock(&home, "alice").unwrap();
        // It shuts everyone else out: not even a shared lock is given.
        let writes = home.token_dir(TokenDir::Logins).join("alice.write.lock");
        let second = fs::File::open(writes).unwrap().try_lock_shared();
        assert!(matches!(second, Err(fs::TryLockError::WouldBlock)));
        let events = watched(&[home.token_dir(TokenDir::Logins)]);
        let writer = std::thread::spawn({
            let home = home.clone();
            move || write_kept(&home, "alice", "ghu_two000000000000", 4102444800, ID)
        });
        // The write has come to the writes' lock.
        while seen(&events).is_empty() && !writer.is_finished() {
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(session); // the session ends while the write waits for the lock
        drop(ending);
        // The keep asks again under the lock of the writes: none runs, so
        // nothing is kept, and the one place holds only the token it had.
        assert!(matches!(writer.join().unwrap(), Ok(None)));
        assert_eq!(
            kept(&home, "alice", &kind()).map(|(t, _)| t).as_deref(),
            Some("ghu_abc123def456789")
        );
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
        let never = || false;
        let start = start(
            &home,
            "alice",
            Duration::ZERO,
            &whose_is("alice"),
            &kind(),
            &never,
        );
        assert_eq!(start.unwrap_err(), 78);
        assert!(!home.login_token_dir("alice").exists());
        assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "left\n");
    }

    /// A wait that what the test does at the wait's turns ends, not the clock.
    const NEVER_REACHED: Duration = Duration::from_secs(86400);

    fn whose_is(login: &'static str) -> impl Fn(&str, &str) -> Got<Account> {
        move |_: &str, _: &str| Ok(account(login))
    }

    #[test]
    fn a_session_waits_for_its_first_token_and_its_end_removes_it() {
        let d = TestDir::new("login-token-session");
        let home = Home::new(d.path());
        let never = || false;
        // A session killed before its end left bob's in the one place;
        // nobody holds his lock.
        keep(&home, "bob", "ghu_bob0000000000000", 4102444800, ID).unwrap();
        // The first token comes at the wait's second turn.
        let turns = Cell::new(0);
        let gives = || {
            turns.set(turns.get() + 1);
            if turns.get() == 2 {
                let gave = write_kept(&home, "alice", "ghu_one0000000000000", 4102444800, ID);
                assert!(gave.unwrap().is_some());
            }
            false
        };
        let s = start(
            &home,
            "alice",
            NEVER_REACHED,
            &whose_is("Alice"),
            &kind(),
            &gives,
        )
        .unwrap();
        assert_eq!(turns.get(), 2);
        // The killed session's one place went with the start's sweep.
        assert!(!home.login_token_dir("bob").exists());
        // The session and its container read the same two files.
        assert_eq!(
            kept(&home, "alice", &kind()).map(|(t, _)| t).as_deref(),
            Some("ghu_one0000000000000")
        );
        assert_eq!(
            fs::read_to_string(home.login_token_dir("alice").join("token")).unwrap(),
            "ghu_one0000000000000\n"
        );
        // A second session of the login is refused, and takes nothing.
        let again = start(
            &home,
            "alice",
            Duration::ZERO,
            &whose_is("alice"),
            &kind(),
            &never,
        );
        assert_eq!(again.unwrap_err(), 78);
        assert_eq!(
            kept(&home, "alice", &kind()).map(|(t, _)| t).as_deref(),
            Some("ghu_one0000000000000")
        );
        assert!(s.end());
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
    }

    #[test]
    fn a_session_given_no_token_or_another_logins_ends_with_nothing_left() {
        let d = TestDir::new("login-token-refused");
        let home = Home::new(d.path());
        let never = || false;
        let none = start(
            &home,
            "alice",
            Duration::ZERO,
            &whose_is("alice"),
            &kind(),
            &never,
        );
        assert_eq!(none.unwrap_err(), 64);
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
        // A token planted at its name, as no write of the command could.
        let plants = || {
            keep(&home, "alice", "ghu_bob0000000000000", 4102444800, ID).unwrap();
            false
        };
        let bobs = start(
            &home,
            "alice",
            NEVER_REACHED,
            &whose_is("bob"),
            &kind(),
            &plants,
        );
        assert_eq!(bobs.unwrap_err(), 64);
        assert!(!home.login_token_dir("alice").exists());
        assert!(!running(&home, "alice"));
    }

    /// The wait for the first token asks its stop question at each of
    /// its turns: a start whose stop is asked during the wait ends
    /// at that turn, through the session's one end, and answers 130. The
    /// one place it made is gone and its session lock is given back.
    #[test]
    fn a_start_asked_to_stop_during_the_wait_answers_130_with_nothing_left() {
        let d = TestDir::new("login-token-stop");
        let home = Home::new(d.path());
        let asks = Cell::new(0);
        let stopped = || asks.replace(asks.get() + 1) >= 3;
        let rc = start(
            &home,
            "alice",
            NEVER_REACHED,
            &whose_is("alice"),
            &kind(),
            &stopped,
        )
        .unwrap_err();
        assert_eq!(rc, 130, "a stop asked during the wait answers 130");
        assert_eq!(
            asks.get(),
            4,
            "the wait asks at each turn, and the first yes ends it"
        );
        assert!(
            !home.login_token_dir("alice").exists(),
            "the one place went with the end"
        );
        assert_ne!(
            lock::probe(&clean::login_session_lock(&home, "alice")),
            Probe::Held,
            "the session lock is given back with the end"
        );
    }

    /// The real helper of the image answers from the kept directory:
    /// the name and the token go to git for the one origin of the entry
    /// and for nothing else (host/sandbox/tehas-git-credential). The
    /// kept directory is what the session's container mounts, so what
    /// the keep writes is what git asks the helper about.
    #[test]
    fn the_real_helper_answers_from_the_kept_directory_for_its_origin_only() {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let d = TestDir::new("login-token-helper");
        let home = Home::new(d.path());
        keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        let helper =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../host/sandbox/tehas-git-credential");
        let ask = |origin: &str, host: &str, dir: &Path| -> (Vec<u8>, i32) {
            let mut child = Command::new(&helper)
                .args([origin, "get"])
                .env("TEHAS_CREDENTIAL_DIR", dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .expect("the shipped helper runs");
            child
                .stdin
                .as_mut()
                .unwrap()
                .write_all(format!("protocol=https\nhost={host}\n\n").as_bytes())
                .unwrap();
            let out = child.wait_with_output().unwrap();
            (out.stdout, out.status.code().unwrap())
        };
        let dir = home.login_token_dir("alice");
        // The one origin: the kept name and the kept token, each whole.
        let (answer, rc) = ask("https://github.com", "github.com", &dir);
        assert_eq!(rc, 0);
        assert_eq!(
            String::from_utf8(answer).unwrap(),
            format!(
                "username={}\npassword=ghu_abc123def456789\n",
                tehas_ops::github::GIT_ACCESS_TOKEN
            )
        );
        // Another host, asked at the same origin: nothing at all, the
        // kept words never travel beyond the entry's origin.
        let (answer, rc) = ask("https://github.com", "github.example", &dir);
        assert_eq!((answer.as_slice(), rc), (&[][..], 0));
        // Without the name beside it the helper answers nothing, as it
        // did before the keep wrote one: git stops there, the prompt
        // closed, and that is why the keep writes the name too.
        fs::remove_file(dir.join("user")).unwrap();
        let (answer, rc) = ask("https://github.com", "github.com", &dir);
        assert_eq!((answer.as_slice(), rc), (&[][..], 0));
    }

    /// A write asks and lands under the lock of the writes, and the end
    /// gives that lock back after the session lock: a write lands before the
    /// removal or finds no session. Read from the kernel's events, so nobody
    /// has to win a race. A child another test forks could hold a lock's
    /// file open past its close: the law runs in a process of its own.
    #[test]
    fn nothing_the_caller_gives_returns_after_the_session_end() {
        const ALONE: &str = "LOGIN_TOKEN_END_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let law = "login_token::tests::nothing_the_caller_gives_returns_after_the_session_end";
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", law, "--nocapture"])
                .env(ALONE, "1")
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            let why = String::from_utf8_lossy(&out.stderr);
            assert!(
                out.status.success() && said.contains("1 passed"),
                "{said}{why}"
            );
            return;
        }
        let d = TestDir::new("login-token-end-again");
        let home = Home::new(d.path());
        let s = Session {
            home: home.clone(),
            login: "alice".to_string(),
            account: ID.to_string(),
            lock: lock(&home, "alice").unwrap(),
        };
        open(&home, "alice").unwrap();
        let place = home.login_token_dir("alice");
        let events = watched(&[home.token_dir(TokenDir::Logins), place.clone()]);
        let give = || write_kept(&home, "alice", "ghu_one0000000000000", 4102444800, ID).unwrap();
        let (taken, asked, given_back) = (
            "open alice.write.lock",
            "open alice.lock",
            "closed alice.write.lock",
        );
        assert!(give().is_some());
        assert_eq!(seen(&events), [taken, asked, "in place token", given_back]);
        assert!(s.end());
        let gone = ["gone token", "gone alice", "closed alice.lock"];
        assert_eq!(
            seen(&events),
            [taken, gone[0], gone[1], gone[2], given_back]
        );
        assert_eq!(give(), None);
        assert_eq!(seen(&events), [taken, asked, given_back]);
        assert!(!place.exists());
    }

    /// The end goes first and the token itself last: a keep that cannot
    /// write the end or the name touches no token, so a token not kept
    /// leaves the one before it and none ever stands before its name.
    #[test]
    fn a_keep_that_cannot_write_leaves_the_old_files_whole() {
        let d = TestDir::new("login-token-keep-fail");
        let home = Home::new(d.path());
        keep(&home, "alice", "ghu_abc123def456789", 4102444800, ID).unwrap();
        let dir = home.login_token_dir("alice");
        // The names that go before the token: a non-empty directory at
        // either holds its rename back, the keep answers an error, and
        // the token stands as it was.
        for before in ["token.expires", "user", "account"] {
            fs::remove_file(dir.join(before)).unwrap();
            fs::create_dir(dir.join(before)).unwrap();
            fs::write(dir.join(format!("{before}/kept")), "x\n").unwrap();
            assert!(
                keep(&home, "alice", "ghu_two000000000000", 4102444801, ID).is_err(),
                "{before}"
            );
            assert_eq!(
                fs::read_to_string(dir.join("token")).unwrap(),
                "ghu_abc123def456789\n",
                "the keep that cannot write {before} touched no token"
            );
            assert_eq!(mode(&dir.join("token")), 0o600);
            fs::remove_dir_all(dir.join(before)).unwrap();
        }
    }

    /// The token a session's forge.sock lends is what stands in the
    /// login's folder at that call: a new one is lent at once, and past its
    /// end, gone, or proved to be another account, none is.
    #[test]
    fn a_sessions_token_is_read_at_each_call_and_another_accounts_is_not_lent() {
        let d = TestDir::new("login-token-lent");
        let home = Home::new(d.path());
        let gives = || {
            write_kept(&home, "alice", "ghu_one0000000000000", 4102444800, ID).unwrap();
            false
        };
        let whose = whose_is("alice");
        let s = start(&home, "alice", NEVER_REACHED, &whose, &kind(), &gives).unwrap();
        let lent = s.lent(kind());
        let now = || {
            let person = lent.now()?;
            Some((
                person.token.secret.expose().to_string(),
                person.token.until.secs(),
                person.who.as_str().to_string(),
            ))
        };
        let of = |token: &str, until| Some((token.to_string(), until, ID.to_string()));
        assert_eq!(now(), of("ghu_one0000000000000", 4102444800));
        keep(&home, "alice", "ghu_two0000000000000", 4102444801, ID).unwrap();
        assert_eq!(now(), of("ghu_two0000000000000", 4102444801));
        // Another account's token under the same login: refused, never
        // followed, and the session's own is lent again after it.
        keep(&home, "alice", "ghu_two0000000000000", 4102444801, "8").unwrap();
        assert_eq!(now(), None);
        keep(&home, "alice", "ghu_two0000000000000", 4102444801, ID).unwrap();
        assert!(now().is_some());
        let place = home.login_token_dir("alice");
        for (file, held) in [
            ("token.expires", format!("{}\n", tehas_core::time::now())),
            ("token.expires", "soon\n".to_string()),
            ("account", String::new()),
            ("account", format!("{ID}8\n")),
            ("token", "ghs_of_the_apps_own_kind\n".to_string()),
        ] {
            let before = fs::read(place.join(file)).unwrap();
            fs::write(place.join(file), &held).unwrap();
            assert_eq!(now(), None, "{file}: {held:?}");
            fs::write(place.join(file), before).unwrap();
            assert!(now().is_some());
        }
        for file in ["token.expires", "account", "token"] {
            let before = fs::read(place.join(file)).unwrap();
            fs::remove_file(place.join(file)).unwrap();
            assert_eq!(now(), None, "without {file}");
            fs::write(place.join(file), before).unwrap();
        }
        // The session ended: nothing is lent past it.
        assert!(s.end());
        assert_eq!(now(), None);
    }

    /// The token of login A is never lent to a session of login B, though
    /// both sessions run: each reads its own login's folder, and A's files
    /// put into B's folder are another account's there.
    #[test]
    fn the_token_of_one_login_is_never_lent_to_the_session_of_another() {
        let d = TestDir::new("login-token-lent-two");
        let home = Home::new(d.path());
        let session = |login: &'static str, id: &'static str, token: &'static str| {
            let gives = || {
                write_kept(&home, login, token, 4102444800, id).unwrap();
                false
            };
            let whose = move |_: &str, _: &str| {
                let mut whose = account(login);
                whose.id = Some(AccountId::new(id));
                Ok(whose)
            };
            // The sweep of a start takes no running session's folder.
            start(&home, login, NEVER_REACHED, &whose, &kind(), &gives).unwrap()
        };
        let a = session("alice", "7", "ghu_alices0000000000");
        let b = session("bob", "8", "ghu_bobs000000000000");
        let secret = |lent: &Lent| lent.now().map(|p| p.token.secret.expose().to_string());
        let (of_a, of_b) = (a.lent(kind()), b.lent(kind()));
        assert_eq!(secret(&of_a).as_deref(), Some("ghu_alices0000000000"));
        assert_eq!(secret(&of_b).as_deref(), Some("ghu_bobs000000000000"));
        let place = |login| home.login_token_dir(login);
        for file in ["token.expires", "user", "account", "token"] {
            fs::copy(place("alice").join(file), place("bob").join(file)).unwrap();
        }
        assert_eq!(secret(&of_b), None);
        assert!(b.end());
        assert_eq!(secret(&of_b), None);
        assert!(secret(&of_a).is_some());
        assert!(a.end());
    }

    /// token_login keeps its own token in every case, behind an industry
    /// too. The served host says
    /// whose the brought token is, and the token command of this host is
    /// asked not at all: the holder's kept token never takes its place.
    #[test]
    fn token_login_keeps_its_own_token_behind_an_industry() {
        use std::sync::Arc;
        use tehas_adapter_api::serve::Served;
        use tehas_ports::fake::{FakeSite, World};
        let w = World::new().person("alice", "alice");
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the socket binds");
        let home = std::env::temp_dir().join(format!("login-law-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let record = home.join("asked");
        let bin = home.join("libexec/console");
        fs::create_dir_all(bin.parent().expect("the folder of the console")).expect("made");
        tehas_core::testing::write_exe(
            &bin,
            format!(
                "#!/bin/sh\necho \"$0 $*\" >> '{}'\nprintf '%s\\n' 'ghs_holder_line'",
                record.display()
            ),
        )
        .expect("the law's console stands");
        std::env::set_var("TEHAS_ADAPTER_SOCK_DIR", served.dir());
        std::env::set_var("TEHAS_CONSOLE_CMD", &bin);
        std::env::set_var("TEHAS_ADAPTER_UPSTREAM", "https://industry.example");
        // The upstream's name is asked in this process: the tests' resolver
        // answers it, never the machine's.
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let whose = crate::wiring::token_login("acme/widget").expect("the repo names one project");
        let answer = whose("alice", "ghu_own_token_letters0")
            .unwrap_or_else(|down| panic!("the served host answers whose the token is: {down:?}"));
        assert_eq!(
            answer.login.as_str(),
            "alice",
            "the person the served host knows"
        );
        assert!(answer.id.is_some(), "and the account's id with it");
        assert!(
            !record.exists(),
            "the holder's token never takes the brought one's place: the token command was asked not at all"
        );
        std::env::remove_var("TEHAS_ADAPTER_SOCK_DIR");
        std::env::remove_var("TEHAS_CONSOLE_CMD");
        std::env::remove_var("TEHAS_ADAPTER_UPSTREAM");
        drop(served);
        let _ = fs::remove_dir_all(&home);
    }

    /// Behind an industry the host is handed the upstream's name and
    /// nothing else, and lends the person's brought token alone: the
    /// names of the addresses that reach it are read from the one settle
    /// itself, not from a served fake that would take any call. The fake
    /// resolver answers the upstream's name, so no law stands on DNS.
    #[test]
    fn token_login_hands_the_host_the_upstream_names_only() {
        use std::net::IpAddr;
        use std::sync::Arc;
        use tehas_ports::PersonKey;
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://industry.example".to_string())
        };
        let resolve = |name: &str| -> Vec<IpAddr> {
            (name == "industry.example")
                .then(|| IpAddr::from([127, 0, 0, 1]))
                .into_iter()
                .collect()
        };
        let keys = crate::wiring::login_keys(
            &lookup,
            "alice".to_string(),
            "ghu_own_token_letters0".to_string(),
            Some(Arc::new(resolve)),
        )
        .expect("an upstream named lends a desk");
        let names: Vec<String> = keys
            .resolved(None)
            .into_iter()
            .map(|(host, _)| host)
            .collect();
        assert_eq!(
            names,
            vec!["industry.example".to_string()],
            "the host is handed the upstream's name and nothing else"
        );
        let brought = keys
            .person(&PersonKey::new("alice"))
            .expect("the person's own token rides along");
        assert_eq!(
            brought.token.secret.expose(),
            "ghu_own_token_letters0",
            "the token the person typed, never a kept one"
        );
        assert!(keys.lend().is_none(), "this desk lends no factory token");
    }

    /// The file's law stands on the login check too: the factory behind
    /// an industry whose env.sh the shell lacks takes no direct arm, the
    /// refusal names what is missing, and the entry's addresses go
    /// unsent with the brought token.
    #[test]
    fn token_login_behind_a_missing_env_sh_dials_nothing() {
        let dir = std::env::temp_dir().join(format!("login-refuse-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("the instance's folder");
        fs::write(
            dir.join("instance.env"),
            "TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_UPSTREAM=https://industry.example\n",
        )
        .expect("the file names the industry");
        let name = dir.to_str().expect("plain text").to_string();
        let lookup = |key: &str| (key == "TEHAS_INSTANCE_DIR").then(|| name.clone());
        let keys = crate::wiring::login_keys(
            &lookup,
            "alice".to_string(),
            "ghu_own_token_letters0".to_string(),
            None,
        );
        assert!(
            keys.is_none(),
            "a plain shell behind an industry takes no direct arm"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
