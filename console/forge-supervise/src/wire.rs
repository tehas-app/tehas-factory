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
//! profile's `MAX_FRAME`. A reply has no such room to leave: it may fill
//! `MAX_FRAME`, and its reader judges its length by that bound.

use std::io::Read;

use tehas_adapter_api::caller::{end_of, read_end, End};
use tehas_adapter_api::frame::{Body, Item, Kind, MAX_FRAME};
use tehas_adapter_api::sockets::Port;
use tehas_ports::{Outcome, Sent, Unread};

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

/// Why bytes are not one frame, an ask or a reply. Each ends the
/// connection: past a fault the next frame's start is not known.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// A length of 0, or past the bound, [`FORGE_MAX`] for an ask and
    /// [`MAX_FRAME`] for a reply: refused before the body.
    Length,
    /// Fewer bytes than the length named.
    Truncated,
    /// Bytes the profile's reader does not admit.
    Unreadable,
    /// A byte past the map, inside the length or after it.
    Trailing,
    /// An ask that is not a map of exactly [`MEMBERS`], or a reply that
    /// is no map, or whose chunk is no bytes or stands beside an end.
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

/// One item of the profile, and not a byte more.
fn whole(bytes: &[u8]) -> Result<Body, Refused> {
    let (read, end) = Body::read(bytes, 0, 0).map_err(|_| Refused::Unreadable)?;
    if end != bytes.len() {
        return Err(Refused::Trailing);
    }
    Ok(read)
}

/// The ask a frame's body holds: one map of the profile, exactly the
/// three members, and not a byte more.
pub fn body(bytes: &[u8]) -> Result<Ask, Refused> {
    let Item::Map(entries) = whole(bytes)?.item_of() else {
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

/// Which of the supervisor's rules forbade a write, a cycle's or a person's
/// session's, that the upstream does not serve the call yet, or why a merge
/// was not sent, where the outcome alone would not tell a client the line for
/// it: a closed set, the supervisor's own, never the host's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    /// The cycle has made its writes.
    Spent,
    /// A comment on an issue neither the cycle's nor one it created.
    CommentScope,
    /// An edit of an issue the cycle did not create.
    EditScope,
    /// The upstream does not know the call's scope word yet: no grant is
    /// missing. A call that may go under a narrower word went under that one
    /// too before this is told.
    NotServed,
    /// A label of the factory's, from a person's session.
    PersonMark,
    /// A comment that approves or starts work, from a person's session.
    PersonStart,
    /// A comment that asks a park's retry, from a person's session.
    PersonRetry,
    /// A merge the factory's journal could not record: not sent.
    NotRecorded,
    /// A merge of a change that has an earlier one whose end is not known:
    /// this one was not sent, and the change may be merged.
    EarlierMerge,
    /// A cycle's merge that the instance's setting does not allow.
    MergeSetting,
    /// A cycle's merge that the repository's file does not ask for.
    MergeFile,
    /// A cycle's merge that neither of the two lets through.
    MergeBoth,
    /// A cycle's merge into another branch than the one it is allowed for.
    MergeBase,
    /// A cycle's merge of a pull request that is not known as its own.
    MergeOwn,
    /// A cycle's merge while a hold stands, or where that could not be read.
    MergeHeld,
}

impl Cause {
    /// Every cause, in order.
    pub const ALL: [Cause; 15] = [
        Cause::Spent,
        Cause::CommentScope,
        Cause::EditScope,
        Cause::NotServed,
        Cause::PersonMark,
        Cause::PersonStart,
        Cause::PersonRetry,
        Cause::NotRecorded,
        Cause::EarlierMerge,
        Cause::MergeSetting,
        Cause::MergeFile,
        Cause::MergeBoth,
        Cause::MergeBase,
        Cause::MergeOwn,
        Cause::MergeHeld,
    ];

    /// The one word of the cause on the wire.
    pub fn word(self) -> &'static str {
        match self {
            Cause::Spent => "spent",
            Cause::CommentScope => "comment-scope",
            Cause::EditScope => "edit-scope",
            Cause::NotServed => "not-served",
            Cause::PersonMark => "person-mark",
            Cause::PersonStart => "person-start",
            Cause::PersonRetry => "person-retry",
            Cause::NotRecorded => "not-recorded",
            Cause::EarlierMerge => "earlier-merge",
            Cause::MergeSetting => "merge-setting",
            Cause::MergeFile => "merge-file",
            Cause::MergeBoth => "merge-both",
            Cause::MergeBase => "merge-base",
            Cause::MergeOwn => "merge-own",
            Cause::MergeHeld => "merge-held",
        }
    }

    /// Whether the cause may stand beside `outcome`: a merge not recorded
    /// beside one not sent, an earlier merge beside a maybe, and every other
    /// beside `forbidden`.
    pub fn rides(self, outcome: &Outcome) -> bool {
        let sent = match outcome {
            Outcome::Unavailable { sent, .. } => Some(*sent),
            _ => None,
        };
        match self {
            Cause::NotRecorded => sent == Some(Sent::No),
            Cause::EarlierMerge => sent == Some(Sent::Maybe),
            _ => *outcome == Outcome::Forbidden,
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
    /// It is not yet a success: the item is the port's `Got<T>` and may
    /// hold an outcome, so it is decoded before anything counts it as one.
    Answer(Item),
    /// One of the ports' outcomes: the host's, or the supervisor's own
    /// refusal, with the supervisor's own [`Cause`] where a rule of its own
    /// forbade it, the upstream does not serve the call yet, or the journal
    /// held a merge. The host's
    /// diagnostic cause never rides with it.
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

/// One reply read from `r`, the other way of [`reply`]: the head, its
/// length judged by [`MAX_FRAME`] before the body, then exactly the body.
/// Nothing unreadable is an answer: an end with neither an answer nor an
/// outcome, and an outcome word this copy does not know, are
/// `Unread(Inconsistent)`. The host's `cause` text is dropped.
pub fn read_reply(r: &mut dyn Read) -> Result<Reply, Refused> {
    let mut head = [0u8; 4];
    r.read_exact(&mut head).map_err(|_| Refused::Truncated)?;
    let len = usize::try_from(u32::from_be_bytes(head)).map_err(|_| Refused::Length)?;
    if len == 0 || len > MAX_FRAME {
        return Err(Refused::Length);
    }
    let mut bytes = vec![0u8; len];
    r.read_exact(&mut bytes).map_err(|_| Refused::Truncated)?;
    let body = whole(&bytes)?;
    if !matches!(body.item_of(), Item::Map(_)) {
        return Err(Refused::Members);
    }
    if let Some(chunk) = body.get("chunk") {
        return match chunk {
            Item::Bytes(bytes) if !body.has("ok") && !body.has("outcome") => {
                Ok(Reply::Chunk(bytes))
            }
            _ => Err(Refused::Members),
        };
    }
    // `read_end` sees only an outcome that is text: any other beside an
    // `ok` would read as the answer.
    if body.has("outcome") && body.text("outcome").is_none() {
        return Ok(Reply::Outcome(Outcome::Unread(Unread::Inconsistent), None));
    }
    Ok(match read_end(&body) {
        End::Answer(item) => Reply::Answer(item),
        End::Outcome(outcome, _) => {
            let rule = body.text(RULE).and_then(Cause::of);
            let rule = rule.filter(|cause| cause.rides(&outcome));
            Reply::Outcome(outcome, rule)
        }
    })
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
