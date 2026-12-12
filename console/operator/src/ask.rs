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

use std::io;
use std::os::fd::AsFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use tehas_core::plugin::gate::{self, Gated};

use crate::run::Ended;
use crate::service::{self, Answer, Ask, Stopped};

/// The door's own answer of one ask, for the asker: mapped from the
/// door's frame to the asker's endings. The one mapping, kept here where
/// the asker reads, so no caller shapes the reading on its own.
fn mapped(answer: Answer) -> Result<Vec<u8>, Stopped> {
    match answer {
        Answer::Returned(bytes) => Ok(bytes),
        Answer::Peer(why) => Err(Stopped::Peer(why)),
        Answer::Refused(why) => Err(Stopped::Refused(why)),
        Answer::Full => Err(Stopped::Ended(Ended::Full)),
        Answer::Trapped(cause) => Err(Stopped::Ended(Ended::Trapped(cause))),
        Answer::Failed(reason) => Err(Stopped::Ended(Ended::Failed(wasmtime::Error::msg(reason)))),
    }
}

/// The run's channel gifted over the asker's stream: one `SCM_RIGHTS`
/// hop, the one byte it must ride with and the descriptor with it. The
/// asker gifts its end of the socketpair and keeps none of it; the door
/// reads the byte and the descriptor together, before it runs.
fn send_channel(stream: &UnixStream, channel: &UnixStream) -> io::Result<()> {
    use rustix::net::{SendAncillaryBuffer, SendAncillaryMessage, SendFlags};
    let data = [0u8; 1];
    let iov = [std::io::IoSlice::new(&data)];
    let fds = [channel.as_fd()];
    let mut space = [std::mem::MaybeUninit::uninit(); rustix::cmsg_space!(ScmRights(1))];
    let mut control = SendAncillaryBuffer::new(&mut space);
    if !control.push(SendAncillaryMessage::ScmRights(&fds)) {
        return Err(io::Error::other("no room for the channel's descriptor"));
    }
    rustix::net::sendmsg(stream, &iov, &mut control, SendFlags::empty())
        .map_err(io::Error::from)
        .map(|_| ())
}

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
    let _ = send_channel(stream, channel);
    loop {
        match service::read_answer(stream) {
            Ok(Some((key, id, answer))) if key == a.key && id == a.id => return mapped(answer),
            // The door's own refusal of a peer or an ask it never read:
            // the door cannot know this ask's key when it answers, so it
            // answers at key 0 and id 0. A refusal read early can only
            // harden the ending, never soften it, so it is taken.
            Ok(Some((0, 0, answer))) if !matches!(answer, Answer::Returned(_)) => {
                return mapped(answer)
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
