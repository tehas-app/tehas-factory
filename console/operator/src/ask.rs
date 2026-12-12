//! How a gate reads one ask of the operator (floating part 1.2, decision
//! 32, and the rule of #4219 that ties a reply to its ask). The asker
//! asks the door once over `crate::service`'s wire and reads back the
//! run's answer's bytes, or the way the ask ended with none. The laws of
//! `tests/ask_laws.rs` and `tests/service_laws.rs` say what each part
//! must hold; a part writes its work only against a law that fails
//! without it.

use std::path::Path;
use std::time::Duration;

use tehas_core::plugin::gate::Gated;

use crate::service::{Ask, Stopped};

/// How a gate reads one ask of the operator: the bytes of an answer that
/// came back, or the way the ask ended with none. Every way of no answer
/// holds the act, whatever the grant's policy.
pub fn gate_of(answer: Result<&[u8], &Stopped>) -> Gated {
    let _ = answer;
    todo!("the one reading of an ask's ending, law by law")
}

/// Open the door: the asker's connection to the door's socket.
pub fn connect(path: &Path) -> Result<std::os::unix::net::UnixStream, Stopped> {
    let _ = path;
    todo!("a door nobody listens at is Down, never a pass")
}

/// One ask of the door, on a connection of its own, and the run's channel
/// to carry with it. An answer is read only when it carries this ask's
/// `key` and its id.
pub fn ask(
    stream: &mut std::os::unix::net::UnixStream,
    a: &Ask,
    channel: &std::os::unix::net::UnixStream,
    limit: Duration,
) -> Result<Vec<u8>, Stopped> {
    let _ = (stream, a, channel, limit);
    todo!("ask once, read only this ask's answer")
}
