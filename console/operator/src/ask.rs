//! How a gate reads one ask of the operator (docs/specs/
//! 2026-11-25-plugins-operator-floating.md, part 1.2; decision 32, and the
//! rule of #4219 that ties a reply to its ask). The asker asks the door
//! once over `crate::service`'s wire and reads back the run's answer's
//! bytes, or the way the ask ended with none: `gate_of` is the one reading
//! of that ending, so no caller shapes the hold on its own and lets a
//! failure through. The reply is tied to its ask by the ask's `key` and
//! call id: an answer that does not carry both is dropped, never kept, so
//! a reply left over from an earlier ask, as an operator restart may leave
//! one, never reads as this ask's answer. The laws are in
//! `tests/ask_laws.rs` and `tests/service_laws.rs`.

use std::path::Path;
use std::time::Duration;

use tehas_core::plugin::gate::{self, Gated};

use crate::service::{self, Ask, Stopped};

/// How a gate reads one ask of the operator: the bytes of an answer that
/// came back, or the way the ask ended with none. Only bytes that read as
/// an allow of this api allow (part 1.2); every way of no answer, the
/// door's own included, holds the act, whatever the grant's policy.
pub fn gate_of(answer: Result<&[u8], &Stopped>) -> Gated {
    match answer {
        Ok(bytes) => gate::gated(gate::Reply::Returned(bytes)),
        Err(stopped) => gate::gated(gate::Reply::NoAnswer(stopped.no_answer())),
    }
}

/// Open the door: the asker's connection to the door's socket. Err names
/// it `Down`: nobody is listening where the door should be, which is no
/// answer (part 1.2), never a pass.
pub fn connect(path: &Path) -> Result<std::os::unix::net::UnixStream, Stopped> {
    std::os::unix::net::UnixStream::connect(path).map_err(|_| Stopped::Down)
}

/// One ask of the door, on a connection of its own, and the run's channel
/// to carry with it: the asker keeps the other end of `channel` and
/// answers its frames as core does (the git rows and the model row). An
/// answer is read only when it carries this ask's `key` and its id: any
/// other is dropped and the read goes on. The connection ending before a
/// matching answer, or an answer that comes cut, is `Crashed`; silence
/// past `limit` is `Late`; the answer's own bytes come back as `Ok`.
pub fn ask(
    stream: &mut std::os::unix::net::UnixStream,
    a: &Ask,
    channel: &std::os::unix::net::UnixStream,
    limit: Duration,
) -> Result<Vec<u8>, Stopped> {
    stream
        .set_read_timeout(Some(limit))
        .map_err(|_| Stopped::Crashed)?;
    // The ask and its channel go out whole; a write that fails names
    // nothing to the asker, whose reading of the connection decides the
    // ending: a door that refused the peer has its answer queued before
    // the close, and what cannot be read is no answer.
    let _ = service::write_ask(stream, a);
    let _ = service::send_channel(stream, channel);
    loop {
        match service::read_answer(stream) {
            Ok(Some((key, id, answer))) if key == a.key && id == a.id => {
                return service::mapped(answer)
            }
            // The door's own refusal of a peer or an ask it never read:
            // the door cannot know this ask's key when it answers, so it
            // answers at key 0 and id 0. A refusal read early can only
            // harden the ending, never soften it, so it is taken.
            Ok(Some((0, 0, answer))) if !matches!(answer, service::Answer::Returned(_)) => {
                return service::mapped(answer)
            }
            // A reply of another ask, whole or left from before a
            // restart: dropped, and the read goes on (the rule of
            // #4219).
            Ok(Some(_)) => continue,
            Ok(None) => return Err(Stopped::Crashed),
            Err(stopped) => return Err(stopped),
        }
    }
}
