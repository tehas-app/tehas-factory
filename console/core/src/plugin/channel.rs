//! The channel between the operator and core (plugin spec 2.0.0, part 5:
//! `git.*` and `model.chat` are core's; the operator forwards each call
//! over the run's socket and core answers it). One frame per request and
//! one per answer, each a fixed head and a body:
//!
//! - the head is the version, the call's tag, the call's id and the
//!   body's length, ten bytes, the numbers little endian;
//! - a request's body is the call's arguments, each in the shape the
//!   call asks (a revision is never an option, a path is plain, relative
//!   and never a pathspec magic, a hash is hex);
//! - an answer's body is a tag, then either the call's answer in the
//!   shape its row of the world gives, or a reason under one of the
//!   world's seven named errors.
//!
//! The channel has one version and reads no other. Every length, count
//! and depth is bounded before a byte of it is taken, a count is never
//! larger than the bytes left could hold, and a buffer is read whole:
//! a frame that is cut short, holds bytes past its shape, names a
//! version or a call the channel does not carry, or claims more than a
//! cap is refused with its [`Bad`] and never panics. The decoders are
//! pure and total, so a corpus of hostile bytes walks them
//! (`fuzz/corpora/core_channel/`, read by the test module `corpus`
//! below). The laws (`laws` below) sit inside this module too, so what
//! only they reach (the caps of the layout, the version, the buffer's
//! frame reader) stays private to it.
//!
//! The layout is written here once: the operator's port and core's
//! responders (`crate::plugin::gitcall`, `crate::plugin::modelcall`)
//! both speak it through these types. The socket is the run's own, from
//! the run's wiring, which is its whole authentication: a frame carries
//! no credential, no endpoint, no model name and no path of the host.
//!
//! A run's socket has two served ends: [`serve`] for the ends that
//! answer what they are asked, and [`serve_granted`] for the end that
//! first refuses what the run was not granted, keeps core's own tally
//! of the run's grant, its own read pool and the plugin's day
//! (`crate::plugin::day`), and cuts a peer that stalls or floods. Its
//! pre-send check answers what a chat fails before anything of it may
//! have reached the model, so a failure past the send keeps its whole
//! hold. The laws of that end stand in `laws` below.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::grammar::is_hex;
use crate::plugin::day::DayBook;
use crate::plugin::modelcall;

/// The one version of the channel. A frame of any other is refused.
const VERSION: u8 = 1;

/// The fixed head of a frame: version, call, id and body length.
const HEADER_LEN: usize = 10;

/// The most bytes a frame's body may hold: 16 MiB.
const BODY_MAX: usize = 16 << 20;

/// The largest bytes or text one answer may carry, as a file's bytes or
/// a diff: a frame's body with room for its tag and length.
pub const ANSWER_MAX: usize = BODY_MAX - 64;

/// The longest revision, path, hash, branch, author or subject.
pub const TEXT_MAX: usize = 4096;

/// The longest revision: a ref name as git bounds it in practice.
const REV_MAX: usize = 255;

/// The longest reason an error may carry. A responder's longer reason is
/// cut to it; a frame that claims more is refused.
const REASON_MAX: usize = 16 << 10;

/// The most entries of one listing: a tree, the changes, the files, or
/// the paths of one commit.
const LIST_MAX: usize = 1 << 20;

/// The most commits one `git.log` answers.
pub const LOG_MAX: u32 = 1000;

/// The most messages of one `model.chat` request.
pub const MESSAGES_MAX: usize = 64;

/// The most bytes of all the messages of one `model.chat` request
/// together: the prompt's size.
pub const PROMPT_MAX: usize = 1 << 20;

/// The prompt bytes one token stands for: the divisor of
/// [`prompt_tokens`] below.
const BYTES_PER_TOKEN: usize = 3;

/// The tokens a prompt holds: its content bytes over three, rounded up.
/// The one rule both core and the operator use, so the hold before a
/// call and the figure for an answer with no usage figures are the same
/// number.
pub fn prompt_tokens<'a>(contents: impl IntoIterator<Item = &'a str>) -> u64 {
    let size = contents
        .into_iter()
        .fold(0usize, |size, content| size.saturating_add(content.len()));
    u64::try_from(size.div_ceil(BYTES_PER_TOKEN)).unwrap_or(u64::MAX)
}

/// The most tokens one `model.chat` may ask for its answer, the bound of
/// the security spec. The operator keeps the same bound in `chat_rules`
/// (its `TOKENS_MAX` in the plugin-api's `host.rs`), so an ask over it
/// never reaches the channel: core refuses one too.
const TOKENS_MAX: u32 = 16384;

/// Why bytes are not a frame, a request or an answer of the channel. A
/// decoder answers this and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bad {
    /// Fewer bytes than the shape needs.
    Truncated,
    /// Bytes past the end of the shape.
    Trailing,
    /// A version other than `VERSION`.
    Version,
    /// A call the channel does not carry.
    Call,
    /// A length or a count over its cap.
    TooLarge,
    /// A tag, a flag or text that is not of the shape.
    Malformed,
    /// An argument the call does not take: an option, a range, a path
    /// that leaves the tree, a pathspec magic, a hash that is not one.
    Shape,
}

impl Bad {
    /// The refusal's name.
    pub fn name(&self) -> &'static str {
        match self {
            Bad::Truncated => "truncated",
            Bad::Trailing => "trailing",
            Bad::Version => "version",
            Bad::Call => "call",
            Bad::TooLarge => "too-large",
            Bad::Malformed => "malformed",
            Bad::Shape => "shape",
        }
    }
}

/// One call the channel carries: the ten rows of `git.*` and `model.chat`
/// of `api/wit/functions.txt`, in that order. The tag is the place here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Head,
    Diff,
    Show,
    Tree,
    Blob,
    IsAncestor,
    DefaultBranch,
    Status,
    Log,
    Files,
    Chat,
}

impl Call {
    /// Every call, in tag order.
    pub const ALL: [Call; 11] = [
        Call::Head,
        Call::Diff,
        Call::Show,
        Call::Tree,
        Call::Blob,
        Call::IsAncestor,
        Call::DefaultBranch,
        Call::Status,
        Call::Log,
        Call::Files,
        Call::Chat,
    ];

    /// The call's row of the world.
    pub fn name(&self) -> &'static str {
        match self {
            Call::Head => "git.head",
            Call::Diff => "git.diff",
            Call::Show => "git.show",
            Call::Tree => "git.tree",
            Call::Blob => "git.blob",
            Call::IsAncestor => "git.is-ancestor",
            Call::DefaultBranch => "git.default-branch",
            Call::Status => "git.status",
            Call::Log => "git.log",
            Call::Files => "git.files",
            Call::Chat => "model.chat",
        }
    }

    /// The call of a row, or None. Only the laws ask it.
    #[cfg(test)]
    fn from_name(name: &str) -> Option<Call> {
        Call::ALL.into_iter().find(|call| call.name() == name)
    }

    fn tag(&self) -> u8 {
        Call::ALL
            .iter()
            .position(|call| call == self)
            .expect("every call is in ALL") as u8
    }

    fn from_tag(tag: u8) -> Option<Call> {
        Call::ALL.get(usize::from(tag)).copied()
    }
}

/// One frame: the call, its id, and the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    pub call: Call,
    /// The call's id: an answer carries its request's.
    pub id: u32,
    pub body: Vec<u8>,
}

impl Frame {
    /// The frame's bytes. A body over `BODY_MAX` is no frame.
    pub fn encode(&self) -> Result<Vec<u8>, Bad> {
        if self.body.len() > BODY_MAX {
            return Err(Bad::TooLarge);
        }
        let mut bytes = Vec::with_capacity(HEADER_LEN + self.body.len());
        bytes.push(VERSION);
        bytes.push(self.call.tag());
        bytes.extend_from_slice(&self.id.to_le_bytes());
        bytes.extend_from_slice(&(self.body.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&self.body);
        Ok(bytes)
    }

    /// The frame `bytes` holds, whole: no byte short and none over. The
    /// stream's reader is `read_frame`; this one is the laws' and the
    /// corpus's, which hold the two to the same answers.
    #[cfg(test)]
    fn decode(bytes: &[u8]) -> Result<Frame, Bad> {
        let (call, id, len) = header(bytes.get(..HEADER_LEN).ok_or(Bad::Truncated)?)?;
        let body = &bytes[HEADER_LEN..];
        if body.len() < len {
            return Err(Bad::Truncated);
        }
        if body.len() > len {
            return Err(Bad::Trailing);
        }
        Ok(Frame {
            call,
            id,
            body: body.to_vec(),
        })
    }
}

/// The call, id and body length of a frame's head, checked: the version,
/// the call, and the length within [`BODY_MAX`].
fn header(head: &[u8]) -> Result<(Call, u32, usize), Bad> {
    let mut r = Reader::new(head);
    if r.u8()? != VERSION {
        return Err(Bad::Version);
    }
    let call = Call::from_tag(r.u8()?).ok_or(Bad::Call)?;
    let id = r.u32()?;
    let len = r.len(BODY_MAX)?;
    r.end()?;
    Ok((call, id, len))
}

/// Why a frame could not be read from a stream.
#[derive(Debug)]
pub enum Broken {
    /// The stream ended before a frame began.
    Closed,
    /// The stream failed, or ended inside a frame.
    Io(io::Error),
    /// The bytes are not a frame.
    Bad(Bad),
}

/// The next frame on a stream. The head is checked before a byte of the
/// body is read, and the body is read as it comes, never held in a
/// buffer of the size the head claims.
pub fn read_frame(stream: &mut impl Read) -> Result<Frame, Broken> {
    let mut head = [0u8; HEADER_LEN];
    let mut got = 0;
    while got < HEADER_LEN {
        match stream.read(&mut head[got..]) {
            Ok(0) if got == 0 => return Err(Broken::Closed),
            Ok(0) => return Err(Broken::Bad(Bad::Truncated)),
            Ok(n) => got += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(Broken::Io(e)),
        }
    }
    let (call, id, len) = header(&head).map_err(Broken::Bad)?;
    let mut body = Vec::new();
    stream
        .by_ref()
        .take(len as u64)
        .read_to_end(&mut body)
        .map_err(Broken::Io)?;
    if body.len() < len {
        return Err(Broken::Bad(Bad::Truncated));
    }
    Ok(Frame { call, id, body })
}

/// One frame out, flushed.
fn write_frame(stream: &mut impl Write, frame: &Frame) -> io::Result<()> {
    let bytes = frame
        .encode()
        .map_err(|bad| io::Error::new(io::ErrorKind::InvalidInput, bad.name()))?;
    stream.write_all(&bytes)?;
    stream.flush()
}

/// The role of a `model.chat` message: the world's `role`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    /// The role's name, as the world names it.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Role::System => "system",
            Role::User => "user",
            Role::Assistant => "assistant",
        }
    }
}

/// One message of a `model.chat` request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub role: Role,
    pub content: String,
}

/// A `model.chat` request: the run's messages and its token ask. It has
/// no place for an endpoint, a model name or a key: those are the
/// instance's settings, held by core.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chat {
    pub messages: Vec<Message>,
    pub max_tokens: u32,
}

impl Chat {
    /// Whether the request is one the channel carries: one to
    /// [`MESSAGES_MAX`] messages of at most [`PROMPT_MAX`] bytes in all,
    /// and a token ask of one to 16384, the bound above. Err names why
    /// not.
    pub fn check(&self) -> Result<(), Bad> {
        if self.messages.is_empty() || self.max_tokens == 0 || self.max_tokens > TOKENS_MAX {
            return Err(Bad::Shape);
        }
        if self.messages.len() > MESSAGES_MAX {
            return Err(Bad::TooLarge);
        }
        let mut size = 0usize;
        for message in &self.messages {
            size = size.saturating_add(message.content.len());
        }
        if size > PROMPT_MAX {
            return Err(Bad::TooLarge);
        }
        Ok(())
    }
}

/// One request: a call and its arguments. The text arguments are checked
/// for their shapes when a request is encoded and again when it is
/// decoded, so neither end takes one the other would refuse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Head,
    Diff {
        base: String,
        head: String,
    },
    Show {
        rev: String,
        path: String,
    },
    Tree {
        rev: String,
        path: String,
    },
    Blob {
        sha: String,
    },
    IsAncestor {
        ancestor: String,
        rev: String,
    },
    DefaultBranch,
    Status,
    Log {
        rev: String,
        path: Option<String>,
        max: u32,
    },
    Files {
        rev: String,
    },
    Chat(Chat),
}

impl Request {
    /// The request's call.
    pub fn call(&self) -> Call {
        match self {
            Request::Head => Call::Head,
            Request::Diff { .. } => Call::Diff,
            Request::Show { .. } => Call::Show,
            Request::Tree { .. } => Call::Tree,
            Request::Blob { .. } => Call::Blob,
            Request::IsAncestor { .. } => Call::IsAncestor,
            Request::DefaultBranch => Call::DefaultBranch,
            Request::Status => Call::Status,
            Request::Log { .. } => Call::Log,
            Request::Files { .. } => Call::Files,
            Request::Chat(_) => Call::Chat,
        }
    }

    /// The body of the request, refused when an argument is not of the
    /// shape its call takes.
    pub fn encode(&self) -> Result<Vec<u8>, Bad> {
        let mut w = Writer::default();
        match self {
            Request::Head | Request::DefaultBranch | Request::Status => {}
            Request::Diff { base, head } => {
                w.text(rev(base)?, REV_MAX)?;
                w.text(rev(head)?, REV_MAX)?;
            }
            Request::Show { rev: at, path } | Request::Tree { rev: at, path } => {
                w.text(rev(at)?, REV_MAX)?;
                w.text(repo_path(path)?, TEXT_MAX)?;
            }
            Request::Blob { sha: hash } => w.text(sha(hash)?, 64)?,
            Request::IsAncestor { ancestor, rev: at } => {
                w.text(rev(ancestor)?, REV_MAX)?;
                w.text(rev(at)?, REV_MAX)?;
            }
            Request::Log { rev: at, path, max } => {
                w.text(rev(at)?, REV_MAX)?;
                match path {
                    None => w.u8(0),
                    Some(path) => {
                        w.u8(1);
                        w.text(repo_path(path)?, TEXT_MAX)?;
                    }
                }
                if *max > LOG_MAX {
                    return Err(Bad::TooLarge);
                }
                w.u32(*max);
            }
            Request::Files { rev: at } => w.text(rev(at)?, REV_MAX)?,
            Request::Chat(chat) => {
                chat.check()?;
                w.u32(chat.max_tokens);
                w.count(chat.messages.len(), MESSAGES_MAX)?;
                for message in &chat.messages {
                    w.u8(role_tag(message.role));
                    w.text(&message.content, PROMPT_MAX)?;
                }
            }
        }
        w.done()
    }

    /// The request of `call` that `body` holds, whole and in its shapes.
    pub fn decode(call: Call, body: &[u8]) -> Result<Request, Bad> {
        let mut r = Reader::new(body);
        let request = match call {
            Call::Head => Request::Head,
            Call::DefaultBranch => Request::DefaultBranch,
            Call::Status => Request::Status,
            Call::Diff => Request::Diff {
                base: r.rev()?,
                head: r.rev()?,
            },
            Call::Show => Request::Show {
                rev: r.rev()?,
                path: r.repo_path()?,
            },
            Call::Tree => Request::Tree {
                rev: r.rev()?,
                path: r.repo_path()?,
            },
            Call::Blob => Request::Blob { sha: r.sha()? },
            Call::IsAncestor => Request::IsAncestor {
                ancestor: r.rev()?,
                rev: r.rev()?,
            },
            Call::Log => {
                let rev = r.rev()?;
                let path = match r.u8()? {
                    0 => None,
                    1 => Some(r.repo_path()?),
                    _ => return Err(Bad::Malformed),
                };
                let max = r.u32()?;
                if max > LOG_MAX {
                    return Err(Bad::TooLarge);
                }
                Request::Log { rev, path, max }
            }
            Call::Files => Request::Files { rev: r.rev()? },
            Call::Chat => {
                let max_tokens = r.u32()?;
                let count = r.count(MESSAGES_MAX, 5)?;
                let mut messages = Vec::with_capacity(count);
                let mut size = 0usize;
                for _ in 0..count {
                    let role = match r.u8()? {
                        0 => Role::System,
                        1 => Role::User,
                        2 => Role::Assistant,
                        _ => return Err(Bad::Malformed),
                    };
                    let content = r.text(PROMPT_MAX - size)?;
                    size += content.len();
                    messages.push(Message { role, content });
                }
                let chat = Chat {
                    messages,
                    max_tokens,
                };
                chat.check()?;
                Request::Chat(chat)
            }
        };
        r.end()?;
        Ok(request)
    }
}

fn role_tag(role: Role) -> u8 {
    match role {
        Role::System => 0,
        Role::User => 1,
        Role::Assistant => 2,
    }
}

/// A revision: a name or a hash with `~` and `^`, never an option (a
/// leading `-`), a range (`..`), an empty part (`//`), a path (`:`) or a
/// reflog (`@{`). The rule of `tehas_plugin_api::grant::Rev`, held at
/// both ends of the channel.
pub(crate) fn rev(text: &str) -> Result<&str, Bad> {
    if text.len() > REV_MAX {
        return Err(Bad::TooLarge);
    }
    let ok = !text.is_empty()
        && !text.starts_with('-')
        && !text.contains("..")
        && !text.contains("//")
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._/-~^".contains(&b));
    ok.then_some(text).ok_or(Bad::Shape)
}

/// A path in the product's tree: empty for the root, else relative, with
/// no empty part, no `.` or `..`, no control character, and never a
/// pathspec magic (a leading `:`), so git reads it as the path it is.
fn repo_path(text: &str) -> Result<&str, Bad> {
    if text.is_empty() {
        return Ok(text);
    }
    if text.len() > TEXT_MAX {
        return Err(Bad::TooLarge);
    }
    let ok = !text.starts_with('/')
        && !text.starts_with(':')
        && !text.chars().any(char::is_control)
        && text
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..");
    ok.then_some(text).ok_or(Bad::Shape)
}

/// A hash: 40 or 64 lower-case hex digits.
pub(crate) fn sha(text: &str) -> Result<&str, Bad> {
    is_hex(text, 40, 64)
        .then_some(text)
        .filter(|t| t.len() == 40 || t.len() == 64)
        .ok_or(Bad::Shape)
}

/// One of the world's seven named errors (`api/wit/plugin.wit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorName {
    NotGranted,
    Refused,
    Missing,
    Budget,
    TooLarge,
    Timeout,
    Unavailable,
}

impl ErrorName {
    /// Every named error, in the world's order: the tag is the place
    /// here, plus one.
    pub const ALL: [ErrorName; 7] = [
        ErrorName::NotGranted,
        ErrorName::Refused,
        ErrorName::Missing,
        ErrorName::Budget,
        ErrorName::TooLarge,
        ErrorName::Timeout,
        ErrorName::Unavailable,
    ];

    /// The error's name, as the world names it.
    pub fn name(&self) -> &'static str {
        match self {
            ErrorName::NotGranted => "not-granted",
            ErrorName::Refused => "refused",
            ErrorName::Missing => "missing",
            ErrorName::Budget => "budget",
            ErrorName::TooLarge => "too-large",
            ErrorName::Timeout => "timeout",
            ErrorName::Unavailable => "unavailable",
        }
    }
}

/// What a tree entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blob,
    Tree,
    Commit,
}

/// One entry of a `git.tree` answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub kind: Kind,
    pub sha: String,
}

/// How a path of a `git.status` answer changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    Renamed,
    Other,
}

/// One change of a `git.status` answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    pub kind: ChangeKind,
}

/// One commit of a `git.log` answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub author: String,
    /// Seconds since the Unix epoch.
    pub time: i64,
    pub paths: Vec<String>,
}

/// The answer of a `model.chat` call: the world's `chat-answer`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatAnswer {
    pub text: String,
    pub tokens: u32,
}

/// The answer of a call, in the shape its row of the world gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// `git.head` (a hash), `git.default-branch` (a revision) and
    /// `git.diff`.
    Text(String),
    /// `git.show` and `git.blob`.
    Bytes(Vec<u8>),
    /// `git.is-ancestor`.
    Yes(bool),
    Tree(Vec<Entry>),
    Changes(Vec<Change>),
    Commits(Vec<Commit>),
    /// `git.files`.
    Paths(Vec<String>),
    Chat(ChatAnswer),
}

/// One answer frame's content: the call's answer, or a named error and
/// its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    Answer(Answer),
    Failure(ErrorName, String),
}

impl Reply {
    /// The body of the reply to `call`. Refused as [`Bad::Malformed`]
    /// when the answer is not the shape of the call's, and as
    /// [`Bad::TooLarge`] when a part is over its cap. A reason over
    /// `REASON_MAX` is cut to it.
    pub fn encode(&self, call: Call) -> Result<Vec<u8>, Bad> {
        let mut w = Writer::default();
        match self {
            Reply::Failure(error, reason) => {
                let tag = ErrorName::ALL
                    .iter()
                    .position(|e| e == error)
                    .expect("every error is in ALL");
                w.u8(tag as u8 + 1);
                w.text(cut(reason, REASON_MAX), REASON_MAX)?;
            }
            Reply::Answer(answer) => {
                w.u8(0);
                encode_answer(&mut w, call, answer)?;
            }
        }
        w.done()
    }

    /// The reply to `call` that `body` holds, whole and in its shapes.
    pub fn decode(call: Call, body: &[u8]) -> Result<Reply, Bad> {
        let mut r = Reader::new(body);
        let reply = match r.u8()? {
            0 => Reply::Answer(decode_answer(&mut r, call)?),
            tag => {
                let error = *ErrorName::ALL
                    .get(usize::from(tag) - 1)
                    .ok_or(Bad::Malformed)?;
                Reply::Failure(error, r.text(REASON_MAX)?)
            }
        };
        r.end()?;
        Ok(reply)
    }
}

/// `text` cut to at most `max` bytes, on a character's edge.
fn cut(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut at = max;
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    &text[..at]
}

fn encode_answer(w: &mut Writer, call: Call, answer: &Answer) -> Result<(), Bad> {
    match (call, answer) {
        (Call::Head, Answer::Text(text)) => w.text(sha(text)?, 64),
        (Call::DefaultBranch, Answer::Text(text)) => w.text(rev(text)?, REV_MAX),
        (Call::Diff, Answer::Text(text)) => w.text(text, ANSWER_MAX),
        (Call::Show | Call::Blob, Answer::Bytes(bytes)) => w.bytes(bytes, ANSWER_MAX),
        (Call::IsAncestor, Answer::Yes(yes)) => {
            w.u8(u8::from(*yes));
            Ok(())
        }
        (Call::Tree, Answer::Tree(entries)) => {
            w.count(entries.len(), LIST_MAX)?;
            for entry in entries {
                w.u8(match entry.kind {
                    Kind::Blob => 0,
                    Kind::Tree => 1,
                    Kind::Commit => 2,
                });
                w.text(sha(&entry.sha)?, 64)?;
                w.text(listed(&entry.path)?, TEXT_MAX)?;
            }
            Ok(())
        }
        (Call::Status, Answer::Changes(changes)) => {
            w.count(changes.len(), LIST_MAX)?;
            for change in changes {
                w.u8(match change.kind {
                    ChangeKind::Added => 0,
                    ChangeKind::Modified => 1,
                    ChangeKind::Deleted => 2,
                    ChangeKind::Renamed => 3,
                    ChangeKind::Other => 4,
                });
                w.text(listed(&change.path)?, TEXT_MAX)?;
            }
            Ok(())
        }
        (Call::Log, Answer::Commits(commits)) => {
            w.count(commits.len(), LOG_MAX as usize)?;
            for commit in commits {
                w.text(sha(&commit.sha)?, 64)?;
                w.u64(commit.time as u64);
                w.text(&commit.author, TEXT_MAX)?;
                w.text(&commit.subject, TEXT_MAX)?;
                w.count(commit.paths.len(), LIST_MAX)?;
                for path in &commit.paths {
                    w.text(listed(path)?, TEXT_MAX)?;
                }
            }
            Ok(())
        }
        (Call::Files, Answer::Paths(paths)) => {
            w.count(paths.len(), LIST_MAX)?;
            for path in paths {
                w.text(listed(path)?, TEXT_MAX)?;
            }
            Ok(())
        }
        (Call::Chat, Answer::Chat(chat)) => {
            w.text(&chat.text, ANSWER_MAX)?;
            w.u32(chat.tokens);
            Ok(())
        }
        _ => Err(Bad::Malformed),
    }
}

fn decode_answer(r: &mut Reader<'_>, call: Call) -> Result<Answer, Bad> {
    Ok(match call {
        Call::Head => Answer::Text(r.sha()?),
        Call::DefaultBranch => Answer::Text(r.rev()?),
        Call::Diff => Answer::Text(r.text(ANSWER_MAX)?),
        Call::Show | Call::Blob => Answer::Bytes(r.bytes(ANSWER_MAX)?.to_vec()),
        Call::IsAncestor => Answer::Yes(match r.u8()? {
            0 => false,
            1 => true,
            _ => return Err(Bad::Malformed),
        }),
        Call::Tree => {
            let count = r.count(LIST_MAX, 10)?;
            let mut entries = Vec::with_capacity(count);
            for _ in 0..count {
                let kind = match r.u8()? {
                    0 => Kind::Blob,
                    1 => Kind::Tree,
                    2 => Kind::Commit,
                    _ => return Err(Bad::Malformed),
                };
                entries.push(Entry {
                    sha: r.sha()?,
                    path: r.listed()?,
                    kind,
                });
            }
            Answer::Tree(entries)
        }
        Call::Status => {
            let count = r.count(LIST_MAX, 6)?;
            let mut changes = Vec::with_capacity(count);
            for _ in 0..count {
                let kind = match r.u8()? {
                    0 => ChangeKind::Added,
                    1 => ChangeKind::Modified,
                    2 => ChangeKind::Deleted,
                    3 => ChangeKind::Renamed,
                    4 => ChangeKind::Other,
                    _ => return Err(Bad::Malformed),
                };
                changes.push(Change {
                    path: r.listed()?,
                    kind,
                });
            }
            Answer::Changes(changes)
        }
        Call::Log => {
            let count = r.count(LOG_MAX as usize, 64)?;
            let mut commits = Vec::with_capacity(count);
            for _ in 0..count {
                let sha = r.sha()?;
                let time = r.u64()? as i64;
                let author = r.text(TEXT_MAX)?;
                let subject = r.text(TEXT_MAX)?;
                let paths_count = r.count(LIST_MAX, 5)?;
                let mut paths = Vec::with_capacity(paths_count);
                for _ in 0..paths_count {
                    paths.push(r.listed()?);
                }
                commits.push(Commit {
                    sha,
                    subject,
                    author,
                    time,
                    paths,
                });
            }
            Answer::Commits(commits)
        }
        Call::Files => {
            let count = r.count(LIST_MAX, 5)?;
            let mut paths = Vec::with_capacity(count);
            for _ in 0..count {
                paths.push(r.listed()?);
            }
            Answer::Paths(paths)
        }
        Call::Chat => Answer::Chat(ChatAnswer {
            text: r.text(ANSWER_MAX)?,
            tokens: r.u32()?,
        }),
    })
}

/// A path an answer lists: a path of the tree, never the root.
fn listed(text: &str) -> Result<&str, Bad> {
    match repo_path(text)? {
        "" => Err(Bad::Shape),
        path => Ok(path),
    }
}

/// Whether an answer may list `path`: a responder leaves out of a
/// listing a path the channel would refuse to carry.
pub(crate) fn carried(path: &str) -> bool {
    listed(path).is_ok()
}

/// Answers each request read from `stream` with `respond`, one at a time
/// and in order, until the stream ends. A frame whose head is read but
/// whose body is not a request of its call is answered `refused` and
/// runs nothing; an answer the responder made over a cap is answered
/// `too-large`, and one not of the call's shape `unavailable`. A frame
/// that cannot be read ends the stream: Err says why, and the operator's
/// end answers its waiting call `unavailable`.
pub fn serve<S: Read + Write>(
    stream: &mut S,
    mut respond: impl FnMut(&Request) -> Reply,
) -> Result<(), Broken> {
    loop {
        let frame = match read_frame(stream) {
            Ok(frame) => frame,
            Err(Broken::Closed) => return Ok(()),
            Err(e) => return Err(e),
        };
        let reply = match Request::decode(frame.call, &frame.body) {
            Ok(request) => respond(&request),
            Err(bad) => Reply::Failure(
                ErrorName::Refused,
                format!(
                    "{}: not a request of the channel ({})",
                    frame.call.name(),
                    bad.name()
                ),
            ),
        };
        reply_frame(stream, &frame, reply)?;
    }
}

/// Encodes `reply` for `frame`'s call and writes it back on `stream`. An
/// answer over a cap is answered `too-large`, and one not of the call's
/// shape `unavailable`, with the same words either end would read.
fn reply_frame<S: Write>(stream: &mut S, frame: &Frame, reply: Reply) -> Result<(), Broken> {
    let body = match reply.encode(frame.call) {
        Ok(body) => body,
        Err(bad) => {
            let error = match bad {
                Bad::TooLarge => ErrorName::TooLarge,
                _ => ErrorName::Unavailable,
            };
            Reply::Failure(
                error,
                format!(
                    "{}: the answer is not one the channel carries ({})",
                    frame.call.name(),
                    bad.name()
                ),
            )
            .encode(frame.call)
            .expect("a short failure encodes")
        }
    };
    let answer = Frame {
        call: frame.call,
        id: frame.id,
        body,
    };
    write_frame(stream, &answer).map_err(Broken::Io)?;
    Ok(())
}

/// What a run was granted, in the core's terms: whether it may ask the
/// git calls, and the tokens of its model grant, if it holds one. The
/// operator's grants read across to this; the core side answers a call a
/// run was not granted `not-granted` and never runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowed {
    /// The run holds a product or a history grant, so the git calls run.
    pub git: bool,
    /// The run's model grant, or None when it holds none.
    pub tokens: Option<u32>,
}

/// What the core's served end of a run's socket lets the peer do, so a
/// law can drive the loop with its own small numbers and clock.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long one frame may take, from its first byte to its last:
    /// every read past the first is armed with only the time this
    /// deadline has left, so no frame leans on a fresh timeout per
    /// read, and the answer to a frame that came in time is written
    /// under the whole deadline, armed once more when the frame is
    /// whole.
    pub frame_deadline: Duration,
    /// The hard cap on the frames in any one second: a sliding
    /// one-second window, and the stream is cut past it. Not an
    /// average: a burst over the cap is a flood at once.
    pub frames_per_sec: u32,
    /// How many frames the peer may send over one socket.
    pub frames_max: u32,
    /// The bytes of git answers the core gives a run over its socket.
    pub read_max: u64,
}

impl Limits {
    /// The limits of a run's socket, as the core's served end uses them.
    pub const RUN: Limits = Limits {
        frame_deadline: Duration::from_secs(10),
        frames_per_sec: 1000,
        frames_max: 10_000,
        read_max: 256 << 20,
    };
}

/// The cut of a peer that sent a frame too slowly: a named timeout, so
/// the operator's end answers its waiting call the way an I/O fault does.
fn slow() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "slow")
}

/// The cut of a peer that sent too many frames.
fn flooded() -> Broken {
    Broken::Io(io::Error::new(io::ErrorKind::QuotaExceeded, "flood"))
}

/// The clock of the served loop and the peer's arm for it: `stand` says
/// where the clock stands; `arm` sets how long a blocked read waits
/// before the frame is cut and, once the frame is whole, how long the
/// write of its answer may block, and None leaves it waiting. The laws
/// give their own, so no law waits on a real ten seconds.
pub(crate) struct Ticker {
    now: Box<dyn FnMut() -> Instant>,
    arm: Box<dyn FnMut(Option<Duration>)>,
}

impl Ticker {
    pub(crate) fn new(
        now: impl FnMut() -> Instant + 'static,
        arm: impl FnMut(Option<Duration>) + 'static,
    ) -> Ticker {
        Ticker {
            now: Box::new(now),
            arm: Box::new(arm),
        }
    }

    fn stand(&mut self) -> Instant {
        (self.now)()
    }

    fn arm(&mut self, left: Option<Duration>) {
        (self.arm)(left);
    }
}

/// The chat checks a driver brings: Some is the refusal to answer for a
/// chat that fails the pre-send checks, None the reply of the call.
type ChatChecks = Box<dyn FnMut(&Chat) -> Option<Reply>>;

/// What the caller drives the served loop with, as one thing: the clock
/// and the socket's arm in `ticker`, and the chat's pre-send checks in
/// `pre_send`, so the laws drive both with their own. Named apart from
/// the public `crate::driver::Driver`, which drives runs.
pub(crate) struct ServeDriver {
    ticker: Ticker,
    pre_send: ChatChecks,
}

impl ServeDriver {
    pub(crate) fn new(
        ticker: Ticker,
        pre_send: impl FnMut(&Chat) -> Option<Reply> + 'static,
    ) -> ServeDriver {
        ServeDriver {
            ticker,
            pre_send: Box::new(pre_send),
        }
    }
}

/// Counts the frames of one served stream against `limits`.
struct Meter {
    limits: Limits,
    seen: u64,
    window: VecDeque<Instant>,
    start: Option<Instant>,
    ticker: Ticker,
}

impl Meter {
    /// The stream waits unbounded between frames.
    fn begin(&mut self) {
        self.start = None;
        self.ticker.arm(None);
    }

    /// One frame was read whole: the count and rate say whether the peer
    /// keeps its limits.
    fn frame_done(&mut self) -> Result<(), Broken> {
        self.seen += 1;
        if self.seen > u64::from(self.limits.frames_max) {
            return Err(flooded());
        }
        let now = self.ticker.stand();
        while self
            .window
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= Duration::from_secs(1))
        {
            self.window.pop_front();
        }
        self.window.push_back(now);
        if self.window.len() as u64 > u64::from(self.limits.frames_per_sec) {
            return Err(flooded());
        }
        Ok(())
    }
}

/// The read of a served stream while a frame is on its way: the frame's
/// deadline runs from its first byte to its last. Before every read the
/// arm is set to only the time the deadline has left, a left of nothing
/// counts as past the deadline, and after one the age is checked again:
/// a frame that takes the whole deadline, in one read or in many, is
/// cut as a timeout and never answered. The write of the answer is not
/// under this rule: the loop re-arms the whole deadline once the frame
/// is whole and before the reply is written, so the frame's last read
/// leaves nothing of the deadline to the answer.
struct Timed<'a, S> {
    stream: &'a mut S,
    meter: &'a mut Meter,
}

impl<S: Read> Read for Timed<'_, S> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        match self.meter.start {
            Some(start) => {
                let since = self.meter.ticker.stand().saturating_duration_since(start);
                let Some(left) = self.meter.limits.frame_deadline.checked_sub(since) else {
                    return Err(slow());
                };
                if left.is_zero() {
                    return Err(slow());
                }
                self.meter.ticker.arm(Some(left));
                let read = self.stream.read(to).map_err(|e| match e.kind() {
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => slow(),
                    _ => e,
                })?;
                if self.meter.ticker.stand().saturating_duration_since(start)
                    > self.meter.limits.frame_deadline
                {
                    return Err(slow());
                }
                Ok(read)
            }
            None => {
                let read = self.stream.read(to)?;
                if read > 0 {
                    let at = self.meter.ticker.stand();
                    self.meter.start = Some(at);
                    let left = self.meter.limits.frame_deadline;
                    self.meter.ticker.arm(Some(left));
                }
                Ok(read)
            }
        }
    }
}

/// The next hold key: the process id in the high 32 bits and a process
/// wide counter in the low 32, every served chat taking the next value.
/// The counter starts from the nanoseconds within the current second,
/// read from the clock once at first use (`subsec_nanos`), so keys of
/// one process never meet and two processes of one id almost never do:
/// a core restarted under the id of a process that died with an open hold
/// takes keys of its own, not that hold's.
fn next_key() -> u64 {
    static CHATS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    static START: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    let seed = *START.get_or_init(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|since| since.subsec_nanos())
            .unwrap_or(0)
    });
    let at = CHATS
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        .wrapping_add(seed);
    (u64::from(std::process::id()) << 32) | u64::from(at)
}

/// The bytes an answer costs the run's read pool.
fn answer_bytes(answer: &Answer) -> u64 {
    match answer {
        Answer::Text(text) => text.len() as u64,
        Answer::Bytes(bytes) => bytes.len() as u64,
        Answer::Yes(_) => 1,
        Answer::Tree(entries) => entries
            .iter()
            .map(|entry| entry.path.len() as u64 + entry.sha.len() as u64)
            .sum(),
        Answer::Changes(changes) => changes.iter().map(|change| change.path.len() as u64).sum(),
        Answer::Commits(commits) => commits
            .iter()
            .map(|commit| {
                commit.sha.len() as u64
                    + commit.subject.len() as u64
                    + commit.author.len() as u64
                    + commit
                        .paths
                        .iter()
                        .map(|path| path.len() as u64)
                        .sum::<u64>()
            })
            .sum(),
        Answer::Paths(paths) => paths.iter().map(|path| path.len() as u64).sum(),
        Answer::Chat(_) => 0,
    }
}

/// Settles a held chat against what the model answered, the way the
/// operator's budget does: the difference either way, never below zero.
/// `asked` is the figure the call held, the prompt's tokens beside the
/// ask, the same one the day was reserved at.
fn settle_left(left: &mut Option<u32>, asked: u32, used: u64) {
    let Some(held) = left else { return };
    let used = u32::try_from(used).unwrap_or(u32::MAX);
    *held = held
        .saturating_add(asked.saturating_sub(used))
        .saturating_sub(used.saturating_sub(asked));
}

/// Answers each request read from a run's socket, refusing what the run
/// was not granted before any of it reaches `respond`, until the stream
/// ends. A chat runs only on a model grant, and only while the figure
/// the call holds, the prompt's tokens beside the token ask, fits the
/// run's grant, the core's own tally of the run's held and spent tokens,
/// and the plugin's day in `day`. It settles against the day with what
/// the model answered, with nothing of its hold when the pre-send check
/// refused it before anything may have been sent, and with its whole
/// hold when the call itself failed: a failure past the send may have
/// reached the model, and fail closed means keeping the charge. A git
/// call runs only on a git grant, and while its answer fits the core's
/// read pool of `limits`. A frame whose
/// head is read but whose body is not a request of its call is answered
/// `refused` and runs nothing. A peer that sends a frame too slowly or
/// too many of them is cut: the stream ends with a named I/O fault, the
/// way a broken socket does. Library code: no host program calls this
/// yet, and the plugin switch stays off; the refusal layer sits beside
/// `serve`, which keeps its shape for the operator's served end.
pub fn serve_granted(
    stream: &mut UnixStream,
    allowed: &Allowed,
    plugin: &str,
    day: &DayBook,
    limits: &Limits,
    pre_send: impl FnMut(&Chat) -> Option<Reply> + 'static,
    respond: impl FnMut(&Request) -> Reply,
) -> Result<(), Broken> {
    let armed = stream.try_clone().map_err(Broken::Io)?;
    let arm = move |left: Option<Duration>| {
        let _ = armed.set_read_timeout(left);
        let _ = armed.set_write_timeout(left);
    };
    serve_granted_on(
        stream,
        allowed,
        plugin,
        day,
        limits,
        ServeDriver::new(Ticker::new(Instant::now, arm), pre_send),
        respond,
    )
}

/// The served loop of `serve_granted` over any stream, driven by
/// `driver`: the clock and the socket's arm there, and the chat's
/// pre-send checks there too, so the laws drive it with their own. The
/// wiring gives `pre_send` as `crate::plugin::modelcall::refused_before_send`
/// for the instance's own upstream: its refusal answers without the call
/// reaching `respond`, and everything `respond` itself answers failed
/// after the send may have left.
pub(crate) fn serve_granted_on<S: Read + Write>(
    stream: &mut S,
    allowed: &Allowed,
    plugin: &str,
    day: &DayBook,
    limits: &Limits,
    driver: ServeDriver,
    mut respond: impl FnMut(&Request) -> Reply,
) -> Result<(), Broken> {
    let ServeDriver {
        ticker,
        mut pre_send,
    } = driver;
    let mut meter = Meter {
        limits: *limits,
        seen: 0,
        window: VecDeque::new(),
        start: None,
        ticker,
    };
    let mut pool = limits.read_max;
    let mut left = allowed.tokens;
    loop {
        meter.begin();
        let frame = match read_frame(&mut Timed {
            stream: &mut *stream,
            meter: &mut meter,
        }) {
            Ok(frame) => frame,
            Err(Broken::Closed) => return Ok(()),
            Err(e) => return Err(e),
        };
        meter.frame_done()?;
        // The frame is whole: the answer is written under the whole
        // frame deadline, not under what the frame's last read left.
        meter.ticker.arm(Some(limits.frame_deadline));
        let request = match Request::decode(frame.call, &frame.body) {
            Ok(request) => request,
            Err(bad) => {
                let reply = Reply::Failure(
                    ErrorName::Refused,
                    format!(
                        "{}: not a request of the channel ({})",
                        frame.call.name(),
                        bad.name()
                    ),
                );
                reply_frame(stream, &frame, reply)?;
                continue;
            }
        };
        match &request {
            Request::Chat(chat) => {
                let Some(grant) = allowed.tokens else {
                    let reply = Reply::Failure(
                        ErrorName::NotGranted,
                        "model.chat: the run holds no model grant".to_string(),
                    );
                    reply_frame(stream, &frame, reply)?;
                    continue;
                };
                let held = modelcall::hold(chat);
                let asked = u32::try_from(held).unwrap_or(u32::MAX);
                let why = if held > u64::from(grant) {
                    Some(format!(
                        "model.chat: the call holds {held} tokens, past the run's grant of {grant}"
                    ))
                } else {
                    match left {
                        Some(remaining) if remaining >= asked => None,
                        Some(remaining) => Some(format!(
                            "model.chat: the call holds {held} tokens and the run has {remaining} left of its grant"
                        )),
                        None => Some("model.chat: the run's grant is spent".to_string()),
                    }
                };
                if let Some(why) = why {
                    let reply = Reply::Failure(ErrorName::Budget, why);
                    reply_frame(stream, &frame, reply)?;
                    continue;
                }
                left = left.map(|remaining| remaining.saturating_sub(asked));
                let hold = next_key();
                if let Err(refusal) = day.reserve(plugin, grant, hold, held, SystemTime::now()) {
                    settle_left(&mut left, asked, 0);
                    let reply = Reply::Failure(ErrorName::Budget, format!("model.chat: {refusal}"));
                    reply_frame(stream, &frame, reply)?;
                    continue;
                }
                let (reply, reached) = match pre_send(chat) {
                    Some(refusal) => (refusal, false),
                    None => (respond(&request), true),
                };
                let used = match &reply {
                    Reply::Answer(Answer::Chat(answer)) => u64::from(answer.tokens),
                    // Past the send a failure may have reached the
                    // model: fail closed and keep the whole hold, as an
                    // answer with no usage figures already does.
                    _ if reached => held,
                    _ => 0,
                };
                day.settle(plugin, hold, used, SystemTime::now());
                settle_left(&mut left, asked, used);
                reply_frame(stream, &frame, reply)?;
                continue;
            }
            other => {
                if !allowed.git {
                    let reply = Reply::Failure(
                        ErrorName::NotGranted,
                        format!("{}: the run holds no git grant", other.call().name()),
                    );
                    reply_frame(stream, &frame, reply)?;
                    continue;
                }
                let reply = respond(&request);
                if let Reply::Answer(answer) = &reply {
                    let cost = answer_bytes(answer);
                    if cost > pool {
                        pool = 0;
                        let reply = Reply::Failure(
                            ErrorName::Budget,
                            format!(
                                "{}: the run's read pool of {} bytes is spent",
                                other.call().name(),
                                limits.read_max
                            ),
                        );
                        reply_frame(stream, &frame, reply)?;
                        continue;
                    }
                    pool -= cost;
                }
                reply_frame(stream, &frame, reply)?;
            }
        }
    }
}

/// The bytes of a body being written, each length checked against its
/// cap as it is written.
#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn u32(&mut self, value: u32) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn count(&mut self, count: usize, max: usize) -> Result<(), Bad> {
        if count > max {
            return Err(Bad::TooLarge);
        }
        self.u32(count as u32);
        Ok(())
    }

    fn bytes(&mut self, bytes: &[u8], max: usize) -> Result<(), Bad> {
        self.count(bytes.len(), max)?;
        if self.0.len().saturating_add(bytes.len()) > BODY_MAX {
            return Err(Bad::TooLarge);
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn text(&mut self, text: &str, max: usize) -> Result<(), Bad> {
        self.bytes(text.as_bytes(), max)
    }

    fn done(self) -> Result<Vec<u8>, Bad> {
        if self.0.len() > BODY_MAX {
            return Err(Bad::TooLarge);
        }
        Ok(self.0)
    }
}

/// A body being read: each take checked against the bytes left, each
/// length against its cap before anything is taken.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    fn left(&self) -> usize {
        self.bytes.len() - self.at
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Bad> {
        if n > self.left() {
            return Err(Bad::Truncated);
        }
        let taken = &self.bytes[self.at..self.at + n];
        self.at += n;
        Ok(taken)
    }

    fn u8(&mut self) -> Result<u8, Bad> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, Bad> {
        let four: [u8; 4] = self.take(4)?.try_into().map_err(|_| Bad::Truncated)?;
        Ok(u32::from_le_bytes(four))
    }

    fn u64(&mut self) -> Result<u64, Bad> {
        let eight: [u8; 8] = self.take(8)?.try_into().map_err(|_| Bad::Truncated)?;
        Ok(u64::from_le_bytes(eight))
    }

    /// A length, within `max`.
    fn len(&mut self, max: usize) -> Result<usize, Bad> {
        let len = self.u32()? as usize;
        if len > max {
            return Err(Bad::TooLarge);
        }
        Ok(len)
    }

    /// A count of items of at least `least` bytes each: within `max`,
    /// and never more than the bytes left could hold, so no list is
    /// made larger than its bytes.
    fn count(&mut self, max: usize, least: usize) -> Result<usize, Bad> {
        let count = self.len(max)?;
        if count.saturating_mul(least) > self.left() {
            return Err(Bad::Truncated);
        }
        Ok(count)
    }

    fn bytes(&mut self, max: usize) -> Result<&'a [u8], Bad> {
        let len = self.len(max)?;
        self.take(len)
    }

    fn text(&mut self, max: usize) -> Result<String, Bad> {
        let bytes = self.bytes(max)?;
        std::str::from_utf8(bytes)
            .map(str::to_string)
            .map_err(|_| Bad::Malformed)
    }

    fn rev(&mut self) -> Result<String, Bad> {
        let text = self.text(REV_MAX)?;
        rev(&text)?;
        Ok(text)
    }

    fn repo_path(&mut self) -> Result<String, Bad> {
        let text = self.text(TEXT_MAX)?;
        repo_path(&text)?;
        Ok(text)
    }

    fn listed(&mut self) -> Result<String, Bad> {
        let text = self.text(TEXT_MAX)?;
        listed(&text)?;
        Ok(text)
    }

    fn sha(&mut self) -> Result<String, Bad> {
        let text = self.text(64)?;
        sha(&text)?;
        Ok(text)
    }

    fn end(&self) -> Result<(), Bad> {
        match self.left() {
            0 => Ok(()),
            _ => Err(Bad::Trailing),
        }
    }
}

#[cfg(test)]
mod corpus;

#[cfg(test)]
mod laws;

/// The one rule that counts a prompt's tokens, as core and the operator
/// share it.
#[cfg(test)]
mod prompt_tests {
    use super::prompt_tokens;

    #[test]
    fn an_empty_prompt_holds_no_tokens() {
        assert_eq!(prompt_tokens(Vec::<&str>::new()), 0);
    }

    #[test]
    fn a_multibyte_two_message_prompt_counts_its_bytes() {
        // "ééé" is six bytes and three characters, "abcd" four of each:
        // the ten bytes together are four tokens, where characters or the
        // last message alone would give three or two.
        assert_eq!(prompt_tokens(["ééé", "abcd"]), 4);
    }

    #[test]
    fn the_edges_of_a_three_byte_token_round_up() {
        assert_eq!(prompt_tokens(["abc"]), 1);
        assert_eq!(prompt_tokens(["abcd"]), 2);
    }

    #[test]
    fn many_messages_sum_their_bytes_past_the_page() {
        // A thousand messages of five bytes: five thousand bytes are
        // 1667 tokens, rounded up.
        assert_eq!(prompt_tokens(["xxxxx"; 1000]), 1667);
    }
}
