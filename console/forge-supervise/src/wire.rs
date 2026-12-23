//! The frame a container writes on forge.sock, and the frames it is
//! answered with. A frame is a 4-byte big-endian length, then that many
//! bytes of the wire profile's CBOR (`tehas_adapter_api::frame`): a map of
//! exactly three members, `port`, `method` and `args`, and nothing after
//! it. The length is judged before any byte of the body is read. The
//! profile's reader refuses a key twice at any depth, a non-minimal head
//! and a nesting past its bound; this reader refuses any other member,
//! a missing one, and a byte past the map.
//!
//! Everything else a call carries upstream (the token, the scope, the
//! handle, the request id, the addresses, the clock keys and the bot) is
//! the supervisor's own, so this frame leaves room for it under the
//! profile's `MAX_FRAME`.

use std::io::Read;

use tehas_adapter_api::caller::end_of;
use tehas_adapter_api::frame::{Body, Item, Kind, MAX_FRAME};
use tehas_adapter_api::sockets::Port;
use tehas_ports::Outcome;

/// The most bytes of the supervisor's own members of one upstream call:
/// the token's handle, the scope, the handle, the request id, the
/// addresses, the clock keys, the bot and the frame's own header.
pub const OWN_MAX: usize = 64 << 10;

/// The most bytes of a container's frame body: what the profile's frame
/// holds once the supervisor's own members have their room.
pub const FORGE_MAX: usize = MAX_FRAME - OWN_MAX;

/// The longest method word a frame may name.
pub const METHOD_MAX: usize = 64;

/// The three members of a frame, each exactly once.
pub const MEMBERS: [&str; 3] = ["port", "method", "args"];

/// One ask of a container: a port, a method word and its arguments as
/// the profile's items, not yet read as the method's types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub port: Port,
    pub method: String,
    pub args: Item,
}

/// Why bytes are not one frame. Each closes the container's connection:
/// past a fault the next frame's start is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A length of 0, or past [`FORGE_MAX`]: refused before the body.
    Length,
    /// Fewer bytes than the length named.
    Truncated,
    /// Bytes the profile's reader does not admit.
    Unreadable,
    /// A byte past the map, inside the length or after it.
    Trailing,
    /// Not a map of exactly [`MEMBERS`].
    Members,
    /// A port word that names no port.
    Port,
    /// A method that is no text, empty or past [`METHOD_MAX`].
    Method,
}

/// Whether a frame may name `len` bytes of body: more than none, and no
/// more than [`FORGE_MAX`].
pub fn admits_len(len: u32) -> bool {
    usize::try_from(len).is_ok_and(|len| len > 0 && len <= FORGE_MAX)
}

/// Whether `keys`, a map's keys in order, are exactly [`MEMBERS`], each
/// once, in any order.
pub fn exact(keys: &[&str]) -> bool {
    keys.len() == MEMBERS.len()
        && MEMBERS
            .iter()
            .all(|m| keys.iter().filter(|k| **k == *m).count() == 1)
}

/// The ask a frame's body holds: one map of the profile, exactly the
/// three members, and not a byte more.
pub fn body(bytes: &[u8]) -> Result<Ask, Refused> {
    let (read, end) = Body::read(bytes, 0, 0).map_err(|_| Refused::Unreadable)?;
    if end != bytes.len() {
        return Err(Refused::Trailing);
    }
    let Item::Map(entries) = read.item_of() else {
        return Err(Refused::Members);
    };
    let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    if !exact(&keys) {
        return Err(Refused::Members);
    }
    let member = |name: &str| {
        entries
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
            .ok_or(Refused::Members)
    };
    let port = member("port")?
        .text()
        .and_then(Port::parse)
        .ok_or(Refused::Port)?;
    let method = match member("method")? {
        Item::Text(m) if !m.is_empty() && m.len() <= METHOD_MAX => m,
        _ => return Err(Refused::Method),
    };
    Ok(Ask {
        port,
        method,
        args: member("args")?,
    })
}

/// The ask of a whole frame: its 4-byte length, exactly that many bytes,
/// and nothing after.
pub fn decode(bytes: &[u8]) -> Result<Ask, Refused> {
    let head: [u8; 4] = bytes
        .get(..4)
        .and_then(|h| h.try_into().ok())
        .ok_or(Refused::Truncated)?;
    let len = length(head)?;
    let rest = &bytes[4..];
    if rest.len() < len {
        return Err(Refused::Truncated);
    }
    if rest.len() > len {
        return Err(Refused::Trailing);
    }
    body(rest)
}

/// The body length a frame's head names, judged before any body byte.
pub fn length(head: [u8; 4]) -> Result<usize, Refused> {
    let len = u32::from_be_bytes(head);
    if !admits_len(len) {
        return Err(Refused::Length);
    }
    usize::try_from(len).map_err(|_| Refused::Length)
}

/// One frame read from `r`: the head, its length judged, then exactly the
/// body. A length refused reads no byte past the head.
pub fn read_ask(r: &mut dyn Read) -> Result<Ask, Refused> {
    let mut head = [0u8; 4];
    r.read_exact(&mut head).map_err(|_| Refused::Truncated)?;
    let len = length(head)?;
    let mut bytes = vec![0u8; len];
    r.read_exact(&mut bytes).map_err(|_| Refused::Truncated)?;
    body(&bytes)
}

/// The frame of an ask, as a container writes it.
pub fn encode(ask: &Ask) -> Vec<u8> {
    framed(&Body::map(vec![
        ("port".to_string(), Item::Text(ask.port.name().to_string())),
        ("method".to_string(), Item::Text(ask.method.clone())),
        ("args".to_string(), ask.args.clone()),
    ]))
}

/// The member of an outcome's frame that carries the supervisor's own
/// [`Cause`].
pub const RULE: &str = "rule";

/// Which of a cycle's rules forbade a write, where `forbidden` alone would
/// not tell a client the relay's line for it: a closed set, the
/// supervisor's own, never the host's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The cycle has made its writes.
    Spent,
    /// A comment on an issue neither the cycle's nor one it created.
    CommentScope,
    /// An edit of an issue the cycle did not create.
    EditScope,
}

impl Cause {
    /// Every cause, in order.
    pub const ALL: [Cause; 3] = [Cause::Spent, Cause::CommentScope, Cause::EditScope];

    /// The one word of the cause on the wire.
    pub fn word(self) -> &'static str {
        match self {
            Cause::Spent => "spent",
            Cause::CommentScope => "comment-scope",
            Cause::EditScope => "edit-scope",
        }
    }

    /// The cause a word names, where it names one.
    pub fn of(word: &str) -> Option<Cause> {
        Cause::ALL.into_iter().find(|c| c.word() == word)
    }
}

/// What a container is answered: bytes of a stream as they come, then
/// the call's one end, its typed answer or an outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// A piece of the call's stream.
    Chunk(Vec<u8>),
    /// The method's typed answer, as the host gave it.
    Answer(Item),
    /// One of the ports' outcomes: the host's, or the supervisor's own
    /// refusal, with the supervisor's own [`Cause`] where a rule of the
    /// cycle forbade it. The host's diagnostic cause never rides with it.
    Outcome(Outcome, Option<Cause>),
}

/// Whether a frame of `kind` from the host gives the container anything:
/// the end, and a chunk of a stream the call was asked as one. A callback,
/// an ack, a cancel or a call gives it nothing, and nor does a chunk of
/// any other call.
pub fn passes(kind: Kind, stream: bool) -> bool {
    match kind {
        Kind::End => true,
        Kind::Chunk => stream,
        Kind::Call | Kind::Ack | Kind::Cancel | Kind::Callback => false,
    }
}

/// The frame of a reply: a 4-byte length and the body, `{chunk}` for a
/// piece of a stream, `{ok}` for an answer, and the host's end words for
/// an outcome, with the [`RULE`] member where a cause is given.
pub fn reply(r: &Reply) -> Vec<u8> {
    let body = match r {
        Reply::Chunk(bytes) => Body::map(vec![("chunk".to_string(), Item::Bytes(bytes.clone()))]),
        Reply::Answer(item) => Body::map(vec![("ok".to_string(), item.clone())]),
        Reply::Outcome(outcome, cause) => {
            let end = end_of(outcome, None);
            match (cause, end.item_of()) {
                (Some(cause), Item::Map(mut entries)) => {
                    entries.push((RULE.to_string(), Item::Text(cause.word().to_string())));
                    Body::map(entries)
                }
                _ => end,
            }
        }
    };
    framed(&body)
}

/// A body behind its 4-byte length.
fn framed(body: &Body) -> Vec<u8> {
    let bytes = body.encoded();
    let len = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    let mut out = Vec::with_capacity(4 + bytes.len());
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes);
    out
}

#[cfg(test)]
mod tests;
