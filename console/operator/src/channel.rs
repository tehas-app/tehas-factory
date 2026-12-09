//! The operator's end of a run's channel to core (plugin spec 2.0.0, part
//! 5: `git.*` and `model.chat` are core's). The run's `git` and `model`
//! ports are one [`CoreChannel`] on the run's socket: each call is one
//! request frame out and one answer frame back, in the frames of
//! `tehas_core::plugin::channel`, the codec both ends speak.
//!
//! The port holds the socket and nothing else: no path, no clone, no
//! endpoint, no model name and no key. The socket is the run's own, from
//! the run's wiring, which is its whole authentication. A call holds the
//! socket from its request to its answer, so a run's calls go one at a
//! time, and a call abandoned at its deadline still reads its own answer
//! on its own thread before the next call may write. An answer must
//! carry its request's call and id. Anything that breaks the channel's
//! rules (a frame that is not one, an answer to another call, a socket
//! that fails or stops talking) breaks the channel for the rest of the
//! run: that call and every later one answer `unavailable` and nothing
//! more is written or read, so no answer is ever taken for another's.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tehas_core::plugin::channel::{self, Answer, Broken, Call, ErrorName, Frame, Reply, Request};
use tehas_plugin_api::bindings::tehas::plugin::git::{
    Change, ChangeKind, Commit, ObjectKind, TreeEntry,
};
use tehas_plugin_api::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest, Role};
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::grant::{RepoPath, Rev, Sha};
use tehas_plugin_api::port::{Git, Model};

use crate::deadline::{GIT_CALL, MODEL_CALL};

/// How long the port waits on its socket before it breaks the channel:
/// past the longest deadline of a call, so only a core that stopped
/// talking reaches it. The run cut the call at its own deadline long
/// before; this only lets the socket and the call's thread go.
const STALL: Duration = MODEL_CALL.saturating_add(GIT_CALL);

/// The run's `git` and `model` ports: core's answers over the run's
/// socket. Clones share the socket, the next id and the broken mark.
///
/// The port is made from a socket only, never from a repository:
///
/// ```compile_fail
/// let _ = tehas_operator::CoreChannel::new(std::path::Path::new("/srv/clone"));
/// ```
#[derive(Clone)]
pub struct CoreChannel {
    shared: Arc<Shared>,
}

struct Shared {
    socket: Mutex<UnixStream>,
    next: AtomicU32,
    broken: AtomicBool,
}

impl CoreChannel {
    /// The port on the run's socket to core.
    pub fn new(socket: UnixStream) -> CoreChannel {
        CoreChannel {
            shared: Arc::new(Shared {
                socket: Mutex::new(socket),
                next: AtomicU32::new(1),
                broken: AtomicBool::new(false),
            }),
        }
    }

    /// One call: the request out, its answer back. A request that is not
    /// of its call's shape is refused before a byte is written.
    fn ask(&self, request: Request) -> Result<Answer, Error> {
        let call = request.call();
        let name = call.name();
        let body = request.encode().map_err(|bad| {
            let why = format!("{name}: not a request of the channel ({})", bad.name());
            match bad {
                channel::Bad::TooLarge => Error::TooLarge(why),
                _ => Error::Refused(why),
            }
        })?;
        let mut socket = self.lock();
        if self.shared.broken.load(Ordering::Acquire) {
            return Err(unavailable(name, "the channel to the core is broken"));
        }
        let id = self.shared.next.fetch_add(1, Ordering::Relaxed);
        let answer = exchange(&mut socket, Frame { call, id, body });
        match answer {
            Ok(Reply::Answer(answer)) => Ok(answer),
            Ok(Reply::Failure(error, reason)) => Err(named(error, reason)),
            Err(why) => {
                self.shared.broken.store(true, Ordering::Release);
                Err(unavailable(name, &why))
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, UnixStream> {
        self.shared
            .socket
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The request written and its answer read. Err: why the channel broke.
fn exchange(socket: &mut UnixStream, request: Frame) -> Result<Reply, String> {
    let _ = socket.set_write_timeout(Some(STALL));
    let _ = socket.set_read_timeout(Some(STALL));
    let bytes = request
        .encode()
        .map_err(|bad| format!("the request is no frame ({})", bad.name()))?;
    socket
        .write_all(&bytes)
        .and_then(|()| socket.flush())
        .map_err(|e| format!("the channel to the core: {e}"))?;
    let answer = channel::read_frame(socket).map_err(|e| match e {
        Broken::Closed => "the core closed the channel".to_string(),
        Broken::Io(e) => format!("the channel to the core: {e}"),
        Broken::Bad(bad) => format!("the core broke the channel ({})", bad.name()),
    })?;
    if answer.call != request.call || answer.id != request.id {
        return Err("the core answered another call".to_string());
    }
    Reply::decode(answer.call, &answer.body)
        .map_err(|bad| format!("the core broke the channel ({})", bad.name()))
}

/// An error as the core named it, in the world's own seven.
fn named(error: ErrorName, reason: String) -> Error {
    match error {
        ErrorName::NotGranted => Error::NotGranted(reason),
        ErrorName::Refused => Error::Refused(reason),
        ErrorName::Missing => Error::Missing(reason),
        ErrorName::Budget => Error::Budget(reason),
        ErrorName::TooLarge => Error::TooLarge(reason),
        ErrorName::Timeout => Error::Timeout(reason),
        ErrorName::Unavailable => Error::Unavailable(reason),
    }
}

fn unavailable(name: &str, why: &str) -> Error {
    Error::Unavailable(format!("{name}: {why}"))
}

/// An answer of another shape than its call's: the core broke the
/// channel's rules, which `Reply::decode` already holds it to, so this
/// is never reached by a core that speaks the channel.
fn unshaped(call: Call) -> Error {
    unavailable(call.name(), "the core answered another shape")
}

fn path_text(path: &RepoPath) -> String {
    path.as_rel().joined()
}

impl Git for CoreChannel {
    fn head(&mut self) -> Result<String, Error> {
        match self.ask(Request::Head)? {
            Answer::Text(sha) => Ok(sha),
            _ => Err(unshaped(Call::Head)),
        }
    }

    fn default_branch(&mut self) -> Result<String, Error> {
        match self.ask(Request::DefaultBranch)? {
            Answer::Text(branch) => Ok(branch),
            _ => Err(unshaped(Call::DefaultBranch)),
        }
    }

    fn diff(&mut self, base: &Rev, head: &Rev) -> Result<String, Error> {
        let request = Request::Diff {
            base: base.as_str().to_string(),
            head: head.as_str().to_string(),
        };
        match self.ask(request)? {
            Answer::Text(diff) => Ok(diff),
            _ => Err(unshaped(Call::Diff)),
        }
    }

    fn show(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<u8>, Error> {
        let request = Request::Show {
            rev: rev.as_str().to_string(),
            path: path_text(path),
        };
        match self.ask(request)? {
            Answer::Bytes(bytes) => Ok(bytes),
            _ => Err(unshaped(Call::Show)),
        }
    }

    fn tree(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<TreeEntry>, Error> {
        let request = Request::Tree {
            rev: rev.as_str().to_string(),
            path: path_text(path),
        };
        match self.ask(request)? {
            Answer::Tree(entries) => Ok(entries
                .into_iter()
                .map(|entry| TreeEntry {
                    path: entry.path,
                    kind: match entry.kind {
                        channel::Kind::Blob => ObjectKind::Blob,
                        channel::Kind::Tree => ObjectKind::Tree,
                        channel::Kind::Commit => ObjectKind::Commit,
                    },
                    sha: entry.sha,
                })
                .collect()),
            _ => Err(unshaped(Call::Tree)),
        }
    }

    fn blob(&mut self, sha: &Sha) -> Result<Vec<u8>, Error> {
        let request = Request::Blob {
            sha: sha.as_str().to_string(),
        };
        match self.ask(request)? {
            Answer::Bytes(bytes) => Ok(bytes),
            _ => Err(unshaped(Call::Blob)),
        }
    }

    fn is_ancestor(&mut self, ancestor: &Rev, rev: &Rev) -> Result<bool, Error> {
        let request = Request::IsAncestor {
            ancestor: ancestor.as_str().to_string(),
            rev: rev.as_str().to_string(),
        };
        match self.ask(request)? {
            Answer::Yes(yes) => Ok(yes),
            _ => Err(unshaped(Call::IsAncestor)),
        }
    }

    fn status(&mut self) -> Result<Vec<Change>, Error> {
        match self.ask(Request::Status)? {
            Answer::Changes(changes) => Ok(changes
                .into_iter()
                .map(|change| Change {
                    path: change.path,
                    kind: match change.kind {
                        channel::ChangeKind::Added => ChangeKind::Added,
                        channel::ChangeKind::Modified => ChangeKind::Modified,
                        channel::ChangeKind::Deleted => ChangeKind::Deleted,
                        channel::ChangeKind::Renamed => ChangeKind::Renamed,
                        channel::ChangeKind::Other => ChangeKind::Other,
                    },
                })
                .collect()),
            _ => Err(unshaped(Call::Status)),
        }
    }

    fn log(&mut self, rev: &Rev, path: Option<&RepoPath>, max: u32) -> Result<Vec<Commit>, Error> {
        let request = Request::Log {
            rev: rev.as_str().to_string(),
            path: path.map(path_text),
            max: max.min(channel::LOG_MAX),
        };
        match self.ask(request)? {
            Answer::Commits(commits) => Ok(commits
                .into_iter()
                .map(|commit| Commit {
                    sha: commit.sha,
                    subject: commit.subject,
                    author: commit.author,
                    time: commit.time as f64,
                    paths: commit.paths,
                })
                .collect()),
            _ => Err(unshaped(Call::Log)),
        }
    }

    fn files(&mut self, rev: &Rev) -> Result<Vec<String>, Error> {
        let request = Request::Files {
            rev: rev.as_str().to_string(),
        };
        match self.ask(request)? {
            Answer::Paths(paths) => Ok(paths),
            _ => Err(unshaped(Call::Files)),
        }
    }
}

impl Model for CoreChannel {
    /// One `model.chat` call: the run's messages and its token ask, and
    /// nothing else, as the codec shapes them; the model's text and the
    /// tokens it used back.
    fn chat(&mut self, request: ChatRequest) -> Result<ChatAnswer, Error> {
        let chat = channel::Chat {
            messages: request
                .messages
                .into_iter()
                .map(|message| channel::Message {
                    role: match message.role {
                        Role::System => channel::Role::System,
                        Role::User => channel::Role::User,
                        Role::Assistant => channel::Role::Assistant,
                    },
                    content: message.content,
                })
                .collect(),
            max_tokens: request.max_tokens,
        };
        match self.ask(Request::Chat(chat))? {
            Answer::Chat(answer) => Ok(ChatAnswer {
                text: answer.text,
                tokens: answer.tokens,
            }),
            _ => Err(unshaped(Call::Chat)),
        }
    }
}
