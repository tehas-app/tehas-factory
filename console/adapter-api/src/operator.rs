//! Where a program takes its ports: from the operator, and only from there
//! (10.6, tehas-factory #3325). Each program names its own caller socket;
//! the directory the sockets are in is given by the operator in the
//! program's environment, as [`SOCK_DIR`]. With no directory given, or no
//! host answering in it, the program's site answers every handle with the
//! ports' own outcome for a host that cannot be reached, so nothing is
//! read as allow and nothing is written (hard rule 2, 10.7).
//!
//! There is one way in. A test hands a program under test the directory
//! of a `serve::Served` answering from the ports' fake, through the same
//! name, and the program reaches it by the same path as on a host.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tehas_ports as p;

use crate::caller::Down;
use crate::site::AdapterSite;
use crate::sockets::Socket;

/// The name the operator gives a program its socket directory by. It is
/// internal, no setting: the instance's units set it, and a test sets it
/// for the program it runs.
pub const SOCK_DIR: &str = "TEHAS_ADAPTER_SOCK_DIR";

/// The socket directory `lookup` gives, or why there is none.
pub fn sock_dir(lookup: &dyn Fn(&str) -> Option<String>) -> Result<PathBuf, Down> {
    match lookup(SOCK_DIR) {
        Some(dir) if !dir.trim().is_empty() => Ok(PathBuf::from(dir)),
        _ => Err(Down {
            why: format!("the operator gave no adapter socket directory ({SOCK_DIR})"),
        }),
    }
}

/// The site of `socket`'s caller over the directory `lookup` gives, its
/// realms asked at once: `Down` when no directory is given or no host
/// answers. The program that must stop before any work (the plugin gate)
/// stops on the `Down`.
pub fn connect_with(
    lookup: &dyn Fn(&str) -> Option<String>,
    socket: Socket,
) -> Result<AdapterSite, Down> {
    let dir = sock_dir(lookup)?;
    AdapterSite::connect(&dir, socket)
}

/// [`connect_with`] over the process's environment.
pub fn connect(socket: Socket) -> Result<AdapterSite, Down> {
    connect_with(&|name| std::env::var(name).ok(), socket)
}

/// The ports of `socket`'s caller: the operator's site, or, when it cannot
/// be reached, a site whose every handle answers as a host that cannot be
/// reached does. This is what each program's wiring takes its `Site` from.
pub fn site(socket: Socket) -> Arc<dyn p::Site> {
    site_with(&|name| std::env::var(name).ok(), socket)
}

/// [`site`] over `lookup`.
pub fn site_with(lookup: &dyn Fn(&str) -> Option<String>, socket: Socket) -> Arc<dyn p::Site> {
    match connect_with(lookup, socket) {
        Ok(site) => Arc::new(site),
        Err(down) => Arc::new(Unreached { why: down.why }),
    }
}

/// [`site`] at a directory given outright, for a caller that has it.
pub fn site_at(dir: &Path, socket: Socket) -> Arc<dyn p::Site> {
    match AdapterSite::connect(dir, socket) {
        Ok(site) => Arc::new(site),
        Err(down) => Arc::new(Unreached { why: down.why }),
    }
}

/// The operator's site when it could not be reached: no realm, no meter,
/// and every handle `Unavailable(Unreachable)`, not sent (10.7). It keeps
/// why, for the program's own words.
#[derive(Debug, Clone)]
pub struct Unreached {
    /// Why the site could not be reached.
    pub why: String,
}

fn unreached<T>() -> p::Got<T> {
    Err(p::Outcome::Unavailable {
        why: p::Passing::Unreachable,
        sent: p::Sent::No,
    })
}

impl p::Site for Unreached {
    fn realms(&self) -> &[p::Realm] {
        &[]
    }
    fn tickets(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::Tickets + Send>> {
        unreached()
    }
    fn ticket_writes(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::TicketWrites + Send>> {
        unreached()
    }
    fn blueprints(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::Blueprints + Send>> {
        unreached()
    }
    fn blueprint_writes(
        &self,
        _: &p::Actor,
        _: p::Caller,
    ) -> p::Got<Box<dyn p::BlueprintWrites + Send>> {
        unreached()
    }
    fn code_host(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::CodeHost + Send>> {
        unreached()
    }
    fn code_host_writes(
        &self,
        _: &p::Actor,
        _: p::Caller,
    ) -> p::Got<Box<dyn p::CodeHostWrites + Send>> {
        unreached()
    }
    fn identity(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::Identity + Send>> {
        unreached()
    }
    fn board(&self, _: &p::Actor, _: p::Caller) -> p::Got<Box<dyn p::Board + Send>> {
        unreached()
    }
    fn meter(&self) -> Vec<p::MeterRow> {
        Vec::new()
    }
    fn mark_name(&self, _: &p::Mark) -> String {
        String::new()
    }
    fn until(&self, _: p::At) -> Arc<dyn p::Site> {
        Arc::new(self.clone())
    }
}
