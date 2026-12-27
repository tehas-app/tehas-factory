//! How a call ended, and the exit status each face gives it. A status is a
//! function of what happened, never of the form it was answered in, and 0
//! comes from an answer alone, but for the compatible face's write on a
//! read-only host.

use std::io::{Error, ErrorKind};
use std::path::PathBuf;

use tehas_adapter_api::sockets::Port;
use tehas_forge_supervise::allow::row_of;
use tehas_forge_supervise::rules::writes_on;
use tehas_forge_supervise::wire::Cause;
use tehas_ports::{Outcome, Refusal, Sent};

/// Whether a call reads or writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Read,
    Write,
    /// No row names the method. It may write, so its end is told as a
    /// write's, and nothing of it is a success.
    Unlisted,
}

impl Kind {
    /// The kind of `method` on `port`, by its row of the closed list.
    pub fn of(port: Port, method: &str) -> Kind {
        match row_of(port, method) {
            Some(row) if !writes_on(row.port) => Kind::Read,
            Some(_) => Kind::Write,
            None => Kind::Unlisted,
        }
    }
}

/// The two forms an outcome is answered in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// A frame of the outcome alone. A conflict's kind and a spent budget's
    /// pool are not in it, and the ports' reader fills them in.
    Frame,
    /// Typed, inside an `ok` answer.
    Typed,
}

/// Why there is no forge here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoForge {
    /// No socket.
    Missing,
    /// A socket that nothing listens on.
    Silent,
    /// A socket this user may not open.
    NoRight,
}

/// How a call ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// Answered.
    Ok,
    /// One of the ports' outcomes, with the supervisor's own cause where one
    /// came beside it.
    Outcome {
        outcome: Outcome,
        cause: Option<Cause>,
        form: Form,
    },
    /// The call went out and no whole answer came back, or one that does not
    /// read.
    NoReply,
    /// The call did not go out: nothing answers at `socket`.
    NoForge { why: NoForge, socket: PathBuf },
    /// The call did not go out: `socket` took no connection in time.
    NotConnected { socket: PathBuf },
}

pub const OK: u8 = 0;
/// The host said no. Also standard output that took no answer, a made
/// write's apart.
pub const FAILED: u8 = 1;
pub const USAGE: u8 = 2;
pub const SIGNED_OUT: u8 = 4;
pub const UNREAD: u8 = 5;
pub const NOT_SENT: u8 = 6;
pub const MAYBE_SENT: u8 = 7;
pub const SPENT: u8 = 8;
pub const FORBIDDEN: u8 = 9;
pub const UNSUPPORTED: u8 = 10;
pub const NO_FORGE: u8 = 11;
/// Interrupted, as a shell reports it.
pub const INTERRUPTED: u8 = 130;
/// Standard output closed before all was printed.
pub const CLOSED: u8 = tehas_core::exit::CLOSED;

/// The compatible face's status for checks that have not ended.
pub const PENDING: u8 = 8;
/// The compatible face's status for a line it does not serve.
pub const OUTSIDE: u8 = 64;

/// The native face's statuses, as its help and the manual list them.
pub const NATIVE: &[(u8, &str)] = &[
    (OK, "done"),
    (
        FAILED,
        "the host said no: not found, a conflict, or a refusal; or standard output could not be written, and no write was made",
    ),
    (
        USAGE,
        "wrong usage, or an input that cannot be read, is too large or does not end in time; nothing was sent",
    ),
    (SIGNED_OUT, "the credential is no longer good"),
    (
        UNREAD,
        "the answer could not be read whole: never read it as empty, and after a write read before you ask again, for it may have been made",
    ),
    (NOT_SENT, "unavailable, and not sent: ask again later"),
    (
        MAYBE_SENT,
        "unavailable, and maybe sent, or a write whose answer did not come whole, or that is made and whose answer could not be printed: read before you ask again",
    ),
    (SPENT, "the budget is spent; the line says until when"),
    (FORBIDDEN, "forbidden, or the host is read-only"),
    (UNSUPPORTED, "not served by this host's adapter"),
    (
        NO_FORGE,
        "no forge here: no socket, nothing listens on it, or no right to open it",
    ),
    (INTERRUPTED, "interrupted, as a shell reports it"),
    (
        CLOSED,
        "standard output closed before all was printed; after a write, a line says that it is made",
    ),
];

/// The compatible face's statuses, as its help and the manual list them.
pub const GH: &[(u8, &str)] = &[
    (OK, "done; also a write that a read-only host did not make"),
    (FAILED, "every other failure"),
    (SIGNED_OUT, "the credential is no longer good"),
    (
        UNREAD,
        "a list that is printed and lacks rows; the line on standard error counts them",
    ),
    (PENDING, "checks that have not ended"),
    (
        UNSUPPORTED,
        "a line that is not served here: nothing was changed, and asking again does not help",
    ),
    (OUTSIDE, "a line outside the subset"),
    (CLOSED, "standard output closed before all was printed"),
];

/// The native face's status where standard output did not take a text, the
/// answer of a write that is `made` or any other. [`FAILED`] would call a
/// made write refused.
pub fn unprinted(why: &Error, made: bool) -> u8 {
    match why.kind() {
        ErrorKind::BrokenPipe => CLOSED,
        _ if made => MAYBE_SENT,
        _ => FAILED,
    }
}

/// The native face's status for `end`.
pub fn native(end: &End, kind: Kind) -> u8 {
    let outcome = match end {
        End::Ok => return OK,
        End::Outcome { outcome, .. } => outcome,
        End::NoReply => {
            return match kind {
                Kind::Read => UNREAD,
                Kind::Write | Kind::Unlisted => MAYBE_SENT,
            }
        }
        End::NoForge { .. } => return NO_FORGE,
        End::NotConnected { .. } => return NOT_SENT,
    };
    match outcome {
        Outcome::Refused(Refusal::ReadOnly) | Outcome::Forbidden => FORBIDDEN,
        Outcome::Refused(Refusal::Unsupported) => UNSUPPORTED,
        Outcome::NotFound | Outcome::Conflict(_) | Outcome::Refused(_) => FAILED,
        Outcome::SignedOut => SIGNED_OUT,
        Outcome::Spent { .. } => SPENT,
        Outcome::Unavailable { sent: Sent::No, .. } => NOT_SENT,
        Outcome::Unavailable {
            sent: Sent::Maybe, ..
        } => MAYBE_SENT,
        Outcome::Unread(_) => UNREAD,
    }
}

/// The compatible face's status for `end`.
pub fn gh(end: &End, kind: Kind) -> u8 {
    match end {
        End::Ok => OK,
        End::Outcome { outcome, .. } => match (outcome, kind) {
            (Outcome::Refused(Refusal::ReadOnly), Kind::Write) => OK,
            (Outcome::Refused(Refusal::Unsupported), _) => UNSUPPORTED,
            (Outcome::SignedOut, _) => SIGNED_OUT,
            _ => FAILED,
        },
        End::NoReply | End::NoForge { .. } | End::NotConnected { .. } => FAILED,
    }
}
