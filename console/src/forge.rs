//! forge.sock of a planning turn and of a dev session on the App's token:
//! the supervisor their container asks port methods through, served in
//! this process on a thread of its own while the container runs. Its
//! pieces are the cycle's (`tehas_cycle::forge`): the socket in the
//! container's state at `<state>/forge/forge.sock`, mounted read-only at
//! /run/tehas/forge, its calls on the adapter host's cycles' socket by the
//! caller name `forge`, every write held to the project's id on record
//! under the home.
//!
//! Both are served as `Ours(Session)` (`Who::Turn`), lent the lend's row:
//! what the token the container's git holds may do, with the reads of
//! actions, checks and statuses beside it. That token is in no reply and
//! no folder of a container, and the merges are refused by who asks
//! before anything is sent. Where the installation does not grant those
//! reads the session's own row is lent, and a line says so. No write rule holds them: the
//! relay's rules bind a cycle's writes alone.
//!
//! It is served on the direct path alone: where the host names an
//! upstream it is not started, and a line says so. It is not started
//! either where the console finds no adapter host, nor where its socket
//! cannot be bound (a path past a socket's bound among them, said in a
//! line). A dev session on a person's token is given none: the host
//! serves a person's credential on the console's socket alone, which a
//! supervisor never rides. The folder is mounted all the same, and the
//! container's connect fails.
//!
//! The console sets no mark for it, the cycles' nor the dispatcher's: the
//! edge names the cycles' socket itself, and the console's own calls keep
//! their place.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tehas_adapter_api::site;
use tehas_core::token_ask::Row;
use tehas_cycle::forge::{self, Supervisor};
use tehas_forge_supervise::lend::{Lender, Source, Who};
use tehas_ports::Token;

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
/// settings.
pub fn lender(by: &'static str, lookup: &dyn Fn(&str) -> Option<String>) -> SessionLender {
    SessionLender {
        session: forge::held_lend(by, Row::Session, lookup),
        names: forge::names(by),
    }
}

/// A supervisor served while the value lives. Dropped, on every way out of
/// its command, a panic included, it is ended and its socket unlinked.
pub struct Serving {
    by: &'static str,
    supervisor: Option<Supervisor>,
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
    lender: impl FnOnce() -> SessionLender,
) -> Option<Serving> {
    if forge::upstream(lookup) {
        eprintln!(
            "{by}: forge.sock is served on the direct path alone, and this host names an upstream: the container runs without it"
        );
        return None;
    }
    let sock_dir = match tehas_core::features::adapter_sock_dir(lookup) {
        Ok(Some(dir)) => PathBuf::from(dir),
        Ok(None) => return None,
        Err(why) => {
            eprintln!("{by}: forge.sock is not served: {why}");
            return None;
        }
    };
    match forge::serve(
        &state.join(forge::DIR),
        sock_dir,
        home,
        Who::Turn,
        None,
        Arc::new(lender()),
    ) {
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
