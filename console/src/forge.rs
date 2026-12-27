//! forge.sock of a planning turn and of a dev session, on the App's token
//! or on a person's own: the supervisor their container asks port methods through, served in
//! this process on a thread of its own while the container runs. Its
//! pieces are the cycle's (`tehas_cycle::forge`): the socket in the
//! container's state at `<state>/forge/forge.sock`, mounted read-only at
//! /run/tehas/forge, its calls on the adapter host's cycles' socket, a
//! person's session's on the console's (`edge::rides`), by the
//! caller name `forge`, every write held to the project's id on record
//! under the home.
//!
//! A turn and a session on the App's token are served as `Ours(Session)` (`Who::Turn`), lent the lend's row:
//! what the token the container's git holds may do, with the reads of
//! actions, checks and statuses beside it. That token is in no reply and
//! no folder of a container, and the merges are refused by who asks
//! before anything is sent. Where the installation does not grant those
//! reads the session's own row is lent, and a line says so. No write rule holds them: the
//! relay's rules bind a cycle's writes alone.
//!
//! Where the host names an upstream no token of the factory's is held and
//! none is lent: a turn's and an App session's calls carry a scope word
//! (`tehas_cycle::forge::upstream`).
//!
//! A dev session on a person's token (`--login`) is served as that person
//! ([`start_person`]), every call with the person's own token, read from
//! the login's folder at that call ([`PersonLender`]) and lent to it
//! alone: never the lend's row, the session's or the App's. The host
//! serves it the methods of `PERSON_METHODS`, on the console's socket
//! alone, and its supervisor holds one connection there and only while a
//! call waits, so the person's own commands keep the console's place. What
//! it writes is the person's own: no marker of the factory's is set beside
//! it, and one in its text that counts from the factory alone counts for
//! nothing. The person is on the list, though, and what the dispatcher takes
//! from an account of the list it would take from this session: so no label
//! and no comment that starts work leaves it
//! (`tehas_forge_supervise::person`), and each write that was sent leaves a
//! line in the host's `state/person-writes.log`.
//!
//! Behind an upstream it is the same: the host carries a person's call there
//! as it does the login check's, with the person's token and no scope word.
//!
//! None is started where the console finds no adapter host, nor where its socket
//! cannot be bound (a path past a socket's bound among them, said in a
//! line). The folder is mounted all the same, and the container's connect
//! fails.
//!
//! The console sets no mark for it, the cycles' nor the dispatcher's: the
//! edge names its socket itself, and the console's own calls keep
//! their place.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::site;
use tehas_adapter_api::sockets::Socket;
use tehas_core::token_ask::Row;
use tehas_cycle::forge::{self, Supervisor};
use tehas_cycle::merges;
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_ports::{PersonKey, PersonToken, Token};

use crate::login_token::Lent;

/// How long the end waits for the accept loop once the container ended.
const END_WAIT: Duration = Duration::from_secs(5);

/// The lender of a turn's or a session's supervisor on the direct path.
pub struct SessionLender {
    /// The lend's row for a session, mounted in no container.
    pub session: Arc<dyn site::Lender>,
    /// The entry's hosts, resolved for each call; none where the entry
    /// cannot be read, and then the host holds the call.
    pub names: Option<Arc<dyn site::Lender>>,
}

impl Lender for SessionLender {
    fn token(&self, from: Source) -> Option<Token> {
        match from {
            Source::Turn => self.session.lend(),
            // A turn's and a session's calls are lent the lend's row alone.
            Source::App | Source::Lender | Source::Person => None,
        }
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        self.names
            .as_ref()
            .map_or_else(Vec::new, |names| names.resolved(None))
    }
}

/// The lender of the supervisor of the command `by`, from this host's
/// settings: the upstream's where the host names one, and no token is
/// asked.
pub fn lender(by: &'static str, lookup: &dyn Fn(&str) -> Option<String>) -> Arc<dyn Lender> {
    forge::upstream(lookup).unwrap_or_else(|| {
        Arc::new(SessionLender {
            session: forge::held_lend(by, Row::Session, lookup),
            names: forge::names(by),
        })
    })
}

/// The lender of a person's session: the person's own token and no other,
/// read anew at each call, and the addresses that reach the provider.
pub struct PersonLender {
    /// The login's token as it stands at the call.
    pub own: Lent,
    /// The upstream's hosts where the host names one, else the entry's.
    pub names: Option<Arc<dyn site::Lender>>,
}

impl Lender for PersonLender {
    fn token(&self, _from: Source) -> Option<Token> {
        None
    }

    fn person(&self) -> Option<PersonToken> {
        self.own.now()
    }

    fn resolved(&self) -> Vec<(String, Vec<IpAddr>)> {
        self.names
            .as_ref()
            .map_or_else(Vec::new, |names| names.resolved(None))
    }
}

/// The supervisor of the dev session `by` that acts as `login`, whose token
/// is `own`: as [`start`], its calls asked as that person. None, said in
/// one line through `say`, where it is not served.
pub fn start_person(
    by: &'static str,
    state: &Path,
    home: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
    login: &str,
    own: Lent,
    say: &dyn Fn(&str),
) -> Option<Serving> {
    let none = |why: &str| {
        say(&format!(
            "{by}: {why}, so the container has no code host command"
        ));
    };
    let sock_dir = match tehas_core::features::adapter_sock_dir(lookup) {
        Ok(Some(dir)) => PathBuf::from(dir),
        Ok(None) => {
            none("this host has no adapter host");
            return None;
        }
        Err(why) => {
            none(&format!("forge.sock is not served: {why}"));
            return None;
        }
    };
    // As the login check settles it: the upstream's addresses where one is
    // named, and no direct path where the instance's file says there is one.
    let names = match tehas_adapter_api::stamp::lender(Socket::Console, lookup) {
        Some(upstream) => Some(upstream),
        None => {
            if let Err(why) = tehas_core::features::direct_allowed(lookup) {
                none(&format!("forge.sock is not served: {why}"));
                return None;
            }
            forge::names(by)
        }
    };
    let who = Who::Person(PersonKey::new(login));
    // Its merges have rows as a cycle's have, which name the person.
    let repo = lookup("TEHAS_REPO").unwrap_or_default();
    let merges = merges::journal(by, home, &repo, merges::By::Person(login.to_string()), None);
    let lender = Arc::new(PersonLender { own, names });
    match forge::serve(state, sock_dir, home, who, None, merges, lender) {
        Ok(supervisor) => Some(Serving {
            by,
            supervisor: Some(supervisor),
        }),
        Err(why) => {
            none(&format!("forge.sock is not served: {why}"));
            None
        }
    }
}

/// A supervisor served while the value lives. Dropped, on every way out of
/// its command, a panic included, it is ended and its socket unlinked.
pub struct Serving {
    by: &'static str,
    supervisor: Option<Supervisor>,
}

impl Serving {
    /// Where its socket stands on this host.
    pub fn sock(&self) -> Option<&Path> {
        self.supervisor.as_ref().map(Supervisor::sock)
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        if let Some(supervisor) = self.supervisor.take() {
            if !supervisor.end(Instant::now() + END_WAIT) {
                eprintln!(
                    "{}: forge.sock did not stop in time; its socket is gone",
                    self.by
                );
            }
        }
    }
}

/// The supervisor of the command `by` (`tehas plan`, `tehas dev`), its
/// socket in the folder `state/forge`, its calls on the adapter host the
/// console finds through `lookup`, its writes held to the project's id on
/// record under `home`; None, said in one line where it is refused, where
/// it is not served.
pub fn start(
    by: &'static str,
    state: &Path,
    home: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
    lender: impl FnOnce() -> Arc<dyn Lender>,
) -> Option<Serving> {
    let sock_dir = match tehas_core::features::adapter_sock_dir(lookup) {
        Ok(Some(dir)) => PathBuf::from(dir),
        Ok(None) => return None,
        Err(why) => {
            eprintln!("{by}: forge.sock is not served: {why}");
            return None;
        }
    };
    match forge::serve(state, sock_dir, home, Who::Turn, None, None, lender()) {
        Ok(supervisor) => Some(Serving {
            by,
            supervisor: Some(supervisor),
        }),
        Err(why) => {
            eprintln!("{by}: forge.sock is not served, the container runs without it: {why}");
            None
        }
    }
}

#[cfg(test)]
mod tests;
