//! The `fs`, `log`, `git` and `model` host functions (spec part 1 and
//! part 5), each linked through `Imports` under the deadline of its row of
//! `HOST_CALLS` and none of its own choosing. Every rule of `tehas_plugin_api::grant`
//! passes on the run's thread, in the prepare step, before the call is
//! made: a call the grants do not cover, or a path that is not one,
//! answers its named error and spends no call. The port work, which can
//! block, runs inside the call, on a thread of its own and under the
//! deadline: the checks that ask the port (no link on the way, the issue
//! spent) share `tehas_plugin_api::host`, written once, and then the port
//! answers. The `git` and `model` ports of a real run are the run's
//! channel to core (`crate::channel::CoreChannel`): what passes the rules
//! is forwarded there inside the call, and what does not is never
//! written to it. Each `git.*` answer's bytes are charged to the run's
//! read pool before the plugin sees the answer.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use tehas_core::plugin::channel::LOG_MAX;
use tehas_plugin_api::bindings::tehas::plugin::fs::Entry;
use tehas_plugin_api::bindings::tehas::plugin::git::{Change, Commit, TreeEntry};
use tehas_plugin_api::bindings::tehas::plugin::model::ChatRequest;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Access, Grants, RepoPath, Rev, RunPath, Sha};
use tehas_plugin_api::host::{granted_entries, open_path, Host};
use tehas_plugin_api::port::{Fs, Git, Log, Model};

use crate::imports::Imports;

/// A call its rules let through: the port to run it on, the budgets to
/// spend from, and the path it was granted.
struct Prepared<P> {
    path: RunPath,
    ports: P,
    budget: Budget,
}

impl<P: Fs> Prepared<P> {
    /// The call, on the call's thread: the checks that ask the port, then
    /// the port's answer.
    fn run<R>(
        mut self,
        ask: impl FnOnce(&mut P, &RunPath) -> Result<R, Error>,
    ) -> Result<R, Error> {
        open_path(&mut self.ports, &self.budget, &self.path)?;
        ask(&mut self.ports, &self.path)
    }

    /// The listing of a directory, its entries kept to what the run's
    /// grants cover.
    fn list(mut self, recursive: bool, grants: &Grants) -> Result<Vec<Entry>, Error> {
        open_path(&mut self.ports, &self.budget, &self.path)?;
        let entries = self.ports.list(&self.path, recursive)?;
        Ok(granted_entries(grants, &self.path, entries))
    }
}

/// The rules of a call, on the run's thread: the parse, the grants and
/// the issue budget, all of `tehas_plugin_api::host::Host::path_rules`.
/// Err answers the call with its named error and makes no call at all.
fn rules<P: Fs + Clone>(
    host: &mut Host<P>,
    text: &str,
    access: Access,
) -> Result<Prepared<P>, Error> {
    let path = host.path_rules(text, access)?;
    Ok(Prepared {
        path,
        ports: host.ports().clone(),
        budget: host.budget(),
    })
}

/// Links every `fs.*` function of the world, answering from the run's
/// port (the operator's real one reads the narrow view and the run's own
/// directories, `crate::files`). The port is asked only after every rule
/// of `tehas_plugin_api::grant` has passed.
pub fn add_fs<P: Fs + Clone + Send + Sync + 'static>(
    imports: &mut Imports<Host<P>>,
) -> wasmtime::Result<()> {
    imports.func("fs.read", |host: &mut Host<P>, (text,): (String,)| {
        let call = rules(host, &text, Access::Read)?;
        Ok((move || call.run(|ports, path| ports.read(path)), || ()))
    })?;
    imports.func(
        "fs.list",
        |host: &mut Host<P>, (text, recursive): (String, bool)| {
            let call = rules(host, &text, Access::Read)?;
            let grants = host.grants().clone();
            Ok((move || call.list(recursive, &grants), || ()))
        },
    )?;
    imports.func("fs.stat", |host: &mut Host<P>, (text,): (String,)| {
        let call = rules(host, &text, Access::Read)?;
        Ok((move || call.run(|ports, path| ports.stat(path)), || ()))
    })?;
    imports.func(
        "fs.write",
        |host: &mut Host<P>, (text, data): (String, Vec<u8>)| {
            let call = rules(host, &text, Access::Write)?;
            Ok((
                move || call.run(|ports, path| ports.write(path, data)),
                || (),
            ))
        },
    )?;
    imports.func("fs.remove", |host: &mut Host<P>, (text,): (String,)| {
        let call = rules(host, &text, Access::Write)?;
        Ok((move || call.run(|ports, path| ports.remove(path)), || ()))
    })?;
    Ok(())
}

/// The bytes of a `git.*` answer that the run's read pool pays for,
/// defined once here for all ten rows: the bytes of the answer as the
/// plugin receives it, the bytes of every string in it among them.
trait AnswerBytes {
    fn answer_bytes(&self) -> usize;
}

impl AnswerBytes for String {
    fn answer_bytes(&self) -> usize {
        self.len()
    }
}

impl AnswerBytes for Vec<u8> {
    fn answer_bytes(&self) -> usize {
        self.len()
    }
}

impl AnswerBytes for bool {
    fn answer_bytes(&self) -> usize {
        1
    }
}

impl AnswerBytes for Vec<TreeEntry> {
    fn answer_bytes(&self) -> usize {
        self.iter().map(|t| t.path.len() + t.sha.len()).sum()
    }
}

impl AnswerBytes for Vec<Change> {
    fn answer_bytes(&self) -> usize {
        self.iter().map(|c| c.path.len()).sum()
    }
}

impl AnswerBytes for Vec<Commit> {
    fn answer_bytes(&self) -> usize {
        self.iter()
            .map(|c| {
                c.sha.len()
                    + c.subject.len()
                    + c.author.len()
                    + c.paths.iter().map(|p| p.len()).sum::<usize>()
            })
            .sum()
    }
}

impl AnswerBytes for Vec<String> {
    fn answer_bytes(&self) -> usize {
        self.iter().map(String::len).sum()
    }
}

/// The read pool charge of a `git.*` answer, between the port and the
/// plugin: an answer the pool holds is spent and passes on, and an
/// answer past it is dropped and the call answers `budget`, which fails
/// the call, not the run. An error from the port charges nothing and
/// passes unchanged.
fn charged<T: AnswerBytes>(budget: &Budget, answer: Result<T, Error>) -> Result<T, Error> {
    match answer {
        Ok(answer) => budget.charge_read(answer.answer_bytes()).map(|()| answer),
        Err(error) => Err(error),
    }
}

/// A `git.*` call its rules let through: the run's `git` port to ask,
/// and the run's read pool to charge the answer to.
struct GitCall<P> {
    git: P,
    budget: Budget,
}

/// The rules of every `git.*` call, on the run's thread: the grant (a
/// `git.*` call needs `product` or `history`), then the run's `git` port
/// to call and its read pool to charge. The arguments are parsed by the
/// caller after it, each with the parser of `tehas_plugin_api::grant`, so
/// a revision is never an option and a path is never one that leaves the
/// tree or a pathspec magic. Err answers the call, nothing is sent and
/// nothing is charged.
fn git_port<P: Git + Clone>(host: &mut Host<P>) -> Result<GitCall<P>, Error> {
    host.grants().git()?;
    Ok(GitCall {
        git: host.ports().clone(),
        budget: host.budget(),
    })
}

/// Links all ten `git.*` functions of the world, each forwarded inside its
/// call to the run's `git` port (a real run's is its channel to core,
/// `crate::channel::CoreChannel`) once its rules have passed, and each
/// answer charged to the run's read pool before the plugin sees it. A
/// `git.log` asks at most `LOG_MAX` commits, whatever it names.
pub fn add_git<P: Git + Clone + Send + Sync + 'static>(
    imports: &mut Imports<Host<P>>,
) -> wasmtime::Result<()> {
    imports.func("git.head", |host: &mut Host<P>, (): ()| {
        let mut call = git_port(host)?;
        Ok((move || charged(&call.budget, call.git.head()), || ()))
    })?;
    imports.func("git.default-branch", |host: &mut Host<P>, (): ()| {
        let mut call = git_port(host)?;
        Ok((
            move || charged(&call.budget, call.git.default_branch()),
            || (),
        ))
    })?;
    imports.func(
        "git.diff",
        |host: &mut Host<P>, (base, head): (String, String)| {
            let mut call = git_port(host)?;
            let (base, head) = (Rev::parse(&base)?, Rev::parse(&head)?);
            Ok((
                move || charged(&call.budget, call.git.diff(&base, &head)),
                || (),
            ))
        },
    )?;
    imports.func(
        "git.show",
        |host: &mut Host<P>, (rev, path): (String, String)| {
            let mut call = git_port(host)?;
            let (rev, path) = (Rev::parse(&rev)?, RepoPath::parse(&path)?);
            Ok((
                move || charged(&call.budget, call.git.show(&rev, &path)),
                || (),
            ))
        },
    )?;
    imports.func(
        "git.tree",
        |host: &mut Host<P>, (rev, path): (String, String)| {
            let mut call = git_port(host)?;
            let (rev, path) = (Rev::parse(&rev)?, RepoPath::parse(&path)?);
            Ok((
                move || charged(&call.budget, call.git.tree(&rev, &path)),
                || (),
            ))
        },
    )?;
    imports.func("git.blob", |host: &mut Host<P>, (sha,): (String,)| {
        let mut call = git_port(host)?;
        let sha = Sha::parse(&sha)?;
        Ok((move || charged(&call.budget, call.git.blob(&sha)), || ()))
    })?;
    imports.func(
        "git.is-ancestor",
        |host: &mut Host<P>, (ancestor, rev): (String, String)| {
            let mut call = git_port(host)?;
            let (ancestor, rev) = (Rev::parse(&ancestor)?, Rev::parse(&rev)?);
            Ok((
                move || charged(&call.budget, call.git.is_ancestor(&ancestor, &rev)),
                || (),
            ))
        },
    )?;
    imports.func("git.status", |host: &mut Host<P>, (): ()| {
        let mut call = git_port(host)?;
        Ok((move || charged(&call.budget, call.git.status()), || ()))
    })?;
    imports.func(
        "git.log",
        |host: &mut Host<P>, (rev, path, max): (String, Option<String>, u32)| {
            let mut call = git_port(host)?;
            let rev = Rev::parse(&rev)?;
            let path = path.as_deref().map(RepoPath::parse).transpose()?;
            let max = max.min(LOG_MAX);
            Ok((
                move || charged(&call.budget, call.git.log(&rev, path.as_ref(), max)),
                || (),
            ))
        },
    )?;
    imports.func("git.files", |host: &mut Host<P>, (rev,): (String,)| {
        let mut call = git_port(host)?;
        let rev = Rev::parse(&rev)?;
        Ok((move || charged(&call.budget, call.git.files(&rev)), || ()))
    })?;
    Ok(())
}

/// Links `model.chat`. Its rules run on the run's thread, all of
/// `Host::chat_rules`: the grant of `model:<tokens>`, the request's shape,
/// and the whole call held before it is sent: the prompt's tokens (its
/// bytes over three, rounded up) and the token ask, reserved from the
/// budget, and a call whose whole is more than the run has left answers
/// `budget` with nothing sent and nothing reserved. A call they stop is
/// never sent. A call past the run's host call cap is refused before its
/// rules run, so it reserves nothing.
/// The call itself asks
/// the run's `model` port (a real run's is its channel to core) inside the
/// row's deadline. The run settles the reservation on its own thread,
/// once it has received the answer inside its deadline: a call that
/// answers in time gives back what it reserved and did not use, and a
/// call that failed keeps its reservation spent. A call the core side
/// refused before its model saw it, with `not-granted`, `budget` or
/// `refused`, settles with none of it used: the run is not charged for a
/// call that never reached the model, the way a call its own rules
/// stopped is never sent. A call the run stopped
/// waiting for is never settled and keeps its reservation spent too. A
/// call that never starts reserves nothing in the end: its whole
/// reservation comes back, whether the run had no time left for it, its
/// calls past their deadline held its places, or its thread would not
/// start.
pub fn add_model<P: Model + Clone + Send + Sync + 'static>(
    imports: &mut Imports<Host<P>>,
) -> wasmtime::Result<()> {
    imports.func_never_started(
        "model.chat",
        |host: &mut Host<P>, (request,): (ChatRequest,)| {
            let (asked, reserved) = host.chat_rules(&request)?;
            let mut model = host.ports().clone();
            let budget = host.budget();
            // What the call used rides to the hook beside the answer: a
            // call that did not answer Ok is charged its whole reservation,
            // the run paying for the call it made, not for what came back.
            // A refusal that never reached the model is the exception: the
            // core's served end answered it, so the call spends nothing.
            let used = Arc::new(AtomicU32::new(reserved));
            let call_used = used.clone();
            // A call that never started is settled with none of it used:
            // the whole reservation comes back (`crate::deadline`).
            let back = budget.clone();
            Ok((
                move || {
                    let answer = model.chat(asked);
                    let took = match &answer {
                        Ok(a) => a.tokens,
                        Err(Error::NotGranted(_) | Error::Budget(_) | Error::Refused(_)) => 0,
                        Err(_) => reserved,
                    };
                    call_used.store(took, Ordering::Release);
                    answer
                },
                move || budget.settle_tokens(reserved, used.load(Ordering::Acquire)),
                move || back.settle_tokens(reserved, 0),
            ))
        },
    )
}

/// Links `log.log`, which answers nothing: its line goes to the run's
/// port (`crate::lines`), and an error or a timeout of the call is
/// dropped as `Imports::quiet` drops it.
pub fn add_log<P: Log + Clone + Send + Sync + 'static>(
    imports: &mut Imports<Host<P>>,
) -> wasmtime::Result<()> {
    imports.quiet("log.log", |host: &mut Host<P>, (line,): (String,)| {
        let mut ports = host.ports().clone();
        Ok(move || {
            ports.log(line);
            Ok(())
        })
    })
}
