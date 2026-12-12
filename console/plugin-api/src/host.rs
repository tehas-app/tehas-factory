//! The one implementation of the world's imports: each call is held to the
//! run's grants and the path rules of `crate::grant`, then handed to a port.
//! A call that fails the rules returns its error before the port is asked
//! anything, and the port sees only parsed, granted arguments.
//!
//! The rules are functions a caller may take in two steps, as the
//! operator's host functions must (its link to the world runs the checks
//! that touch no port on the run's thread and the rest inside the call,
//! under the call's deadline): [`Host::path_rules`] and [`open_path`].
//! `path` is their whole. A budget is checked and spent in one step under
//! its one lock, so calls that run at once cannot pass its cap.

use wasmtime::component::{Resource, ResourceTable};

use crate::bindings::tehas::plugin::{fs, git, log, model, run, types, wasm};
use crate::budget::{Budget, Spent, MODULES};
use crate::grant::{refused, Access, EntryPath, Grants, RepoPath, Rev, Root, RunPath, Sha};
use crate::port::{Fs, Git, Log, Model, Run, Wasm};
use types::Error;

/// A run's side of the world: its grants, its ports, and its budgets.
pub struct Host<P> {
    grants: Grants,
    ports: P,
    budget: Budget,
    table: ResourceTable,
}

impl<P> Host<P> {
    /// A run's top instance, with the whole of its budgets.
    pub fn new(grants: Grants, ports: P) -> Host<P> {
        let budget = Budget::new(&grants);
        Host::with_budget(grants, ports, budget)
    }

    /// A `run.module` child, spending from the budget its port was handed.
    pub fn with_budget(grants: Grants, ports: P, budget: Budget) -> Host<P> {
        Host {
            grants,
            ports,
            budget,
            table: ResourceTable::new(),
        }
    }

    pub fn ports(&self) -> &P {
        &self.ports
    }

    pub fn ports_mut(&mut self) -> &mut P {
        &mut self.ports
    }

    /// The run's grants.
    pub fn grants(&self) -> &Grants {
        &self.grants
    }

    /// The run's budgets. A clone is the same pool.
    pub fn budget(&self) -> Budget {
        self.budget.clone()
    }

    /// The run's grants from now on, with the whole of their budgets: a
    /// test's `fake.grants` and `fake.reset`.
    pub fn regrant(&mut self, grants: Grants) {
        self.budget = Budget::new(&grants);
        self.grants = grants;
    }

    /// The tokens of `model:<tokens>` the run has not spent.
    pub fn tokens_left(&self) -> u32 {
        self.budget.tokens_left()
    }
}

impl<P: Fs> Host<P> {
    /// The path, once the grants cover it, it holds no link and, under
    /// `/given`, the run has issues left.
    fn path(&mut self, text: &str, access: Access) -> Result<RunPath, Error> {
        let path = self.path_rules(text, access)?;
        self.open(&path)?;
        Ok(path)
    }

    /// The checks of `path` that touch no port: the parse, the grants and
    /// whether the issue budget has room. [`open_path`] adds the rest and
    /// spends the issue, checking the budget again as it does, and `path`
    /// is their whole.
    pub fn path_rules(&self, text: &str, access: Access) -> Result<RunPath, Error> {
        let path = RunPath::parse(text)?;
        self.grants.fs(&path, access)?;
        if let Root::Given(Some((issue, _))) = path.root() {
            issue_left(&self.budget.spent(), *issue)?;
        }
        Ok(path)
    }

    /// The checks of `path` that ask the port: no link on the way, and the
    /// issue spent against `files:<n>`.
    fn open(&mut self, path: &RunPath) -> Result<(), Error> {
        open_path(&mut self.ports, &self.budget, path)
    }

    /// Only the granted names of `/feed` and `/live`, and of `/given` only
    /// the issues: a file's name is read under its issue, which counts
    /// against `files:<n>`, so a listing of `/given` gets no further.
    fn granted_entries(&self, path: &RunPath, entries: Vec<fs::Entry>) -> Vec<fs::Entry> {
        granted_entries(self.grants(), path, entries)
    }
}

/// The checks of `path` that ask the port, for a caller that holds the
/// port and the budgets apart from a `Host`: no link on the way, and the
/// issue spent. The issue is checked and spent under one lock, so calls
/// that passed [`Host::path_rules`] together still read at most the
/// issues of `files:<n>`.
pub fn open_path<P: Fs + ?Sized>(
    ports: &mut P,
    budget: &Budget,
    path: &RunPath,
) -> Result<(), Error> {
    if let Some(link) = first_link(ports, path)? {
        return Err(refused(format!("{link} is a link")));
    }
    take_issue(budget, path)
}

/// The first of `path`'s parts below the root that the port says is a
/// link: no call may go through it. A part the port cannot answer for
/// stops the call with the port's error.
fn first_link<P: Fs + ?Sized>(ports: &mut P, path: &RunPath) -> Result<Option<RunPath>, Error> {
    for part in path.below_root() {
        if ports.is_link(&part)? {
            return Ok(Some(part));
        }
    }
    Ok(None)
}

/// Whether the run may read `issue`: one it read already, or a new one
/// while `files:<n>` has room.
fn issue_left(spent: &Spent, issue: u32) -> Result<(), Error> {
    if !spent.given.contains(&issue) && spent.given.len() as u64 >= u64::from(spent.given_max) {
        return Err(Error::Budget(format!(
            "files:{}: the run has read its issues",
            spent.given_max
        )));
    }
    Ok(())
}

/// The issue of a `/given` path checked and spent against `files:<n>` in
/// one step, under the budget's lock. Ask it only once the call is let
/// through: a refused call has read no issue.
fn take_issue(budget: &Budget, path: &RunPath) -> Result<(), Error> {
    if let Root::Given(Some((issue, _))) = path.root() {
        let mut spent = budget.spent();
        issue_left(&spent, *issue)?;
        spent.given.insert(*issue);
    }
    Ok(())
}

/// Only the granted names of `/feed` and `/live`, and of `/given` only
/// the issues.
pub fn granted_entries(grants: &Grants, path: &RunPath, entries: Vec<fs::Entry>) -> Vec<fs::Entry> {
    match path.root() {
        Root::Given(None) => entries
            .into_iter()
            .filter(|e| {
                RunPath::parse(&e.path).is_ok_and(
                    |p| matches!(p.root(), Root::Given(Some((_, rel))) if rel.parts().is_empty()),
                )
            })
            .collect(),
        Root::Feed(None) | Root::Live(None) => entries
            .into_iter()
            .filter(
                |e| match RunPath::parse(&e.path).map(|p| p.root().clone()) {
                    Ok(Root::Feed(Some(n))) => grants.has_feed(n.as_str()),
                    Ok(Root::Live(Some(l))) => grants.has_live(l),
                    _ => false,
                },
            )
            .collect(),
        _ => entries,
    }
}

type Answer<T> = wasmtime::Result<Result<T, Error>>;

impl<P> types::Host for Host<P> {}

impl<P: Fs> fs::Host for Host<P> {
    fn read(&mut self, path: String) -> Answer<Vec<u8>> {
        Ok(self
            .path(&path, Access::Read)
            .and_then(|p| self.ports.read(&p)))
    }

    fn list(&mut self, path: String, recursive: bool) -> Answer<Vec<fs::Entry>> {
        Ok(self.path(&path, Access::Read).and_then(|p| {
            let entries = self.ports.list(&p, recursive)?;
            Ok(self.granted_entries(&p, entries))
        }))
    }

    fn stat(&mut self, path: String) -> Answer<fs::FileStat> {
        Ok(self
            .path(&path, Access::Read)
            .and_then(|p| self.ports.stat(&p)))
    }

    fn write(&mut self, path: String, data: Vec<u8>) -> Answer<()> {
        Ok(self
            .path(&path, Access::Write)
            .and_then(|p| self.ports.write(&p, data)))
    }

    fn remove(&mut self, path: String) -> Answer<()> {
        Ok(self
            .path(&path, Access::Write)
            .and_then(|p| self.ports.remove(&p)))
    }
}

impl<P: Git> git::Host for Host<P> {
    fn head(&mut self) -> Answer<String> {
        Ok(self.grants.git().and_then(|()| self.ports.head()))
    }

    fn default_branch(&mut self) -> Answer<String> {
        Ok(self.grants.git().and_then(|()| self.ports.default_branch()))
    }

    fn diff(&mut self, base: String, head: String) -> Answer<String> {
        Ok(self.grants.git().and_then(|()| {
            let (base, head) = (Rev::parse(&base)?, Rev::parse(&head)?);
            self.ports.diff(&base, &head)
        }))
    }

    fn show(&mut self, rev: String, path: String) -> Answer<Vec<u8>> {
        Ok(self.grants.git().and_then(|()| {
            let (rev, path) = (Rev::parse(&rev)?, RepoPath::parse(&path)?);
            self.ports.show(&rev, &path)
        }))
    }

    fn tree(&mut self, rev: String, path: String) -> Answer<Vec<git::TreeEntry>> {
        Ok(self.grants.git().and_then(|()| {
            let (rev, path) = (Rev::parse(&rev)?, RepoPath::parse(&path)?);
            self.ports.tree(&rev, &path)
        }))
    }

    fn blob(&mut self, sha: String) -> Answer<Vec<u8>> {
        Ok(self
            .grants
            .git()
            .and_then(|()| self.ports.blob(&Sha::parse(&sha)?)))
    }

    fn is_ancestor(&mut self, ancestor: String, rev: String) -> Answer<bool> {
        Ok(self.grants.git().and_then(|()| {
            let (ancestor, rev) = (Rev::parse(&ancestor)?, Rev::parse(&rev)?);
            self.ports.is_ancestor(&ancestor, &rev)
        }))
    }

    fn status(&mut self) -> Answer<Vec<git::Change>> {
        Ok(self.grants.git().and_then(|()| self.ports.status()))
    }

    fn log(&mut self, rev: String, path: Option<String>, max: u32) -> Answer<Vec<git::Commit>> {
        Ok(self.grants.git().and_then(|()| {
            let rev = Rev::parse(&rev)?;
            let path = path.as_deref().map(RepoPath::parse).transpose()?;
            self.ports.log(&rev, path.as_ref(), max)
        }))
    }

    fn files(&mut self, rev: String) -> Answer<Vec<String>> {
        Ok(self
            .grants
            .git()
            .and_then(|()| self.ports.files(&Rev::parse(&rev)?)))
    }
}

/// The most messages of one `model.chat` request.
pub const MESSAGES_MAX: usize = 64;

/// The most bytes of all the messages of one `model.chat` request
/// together: the prompt's size. The operator's channel to core carries no
/// more (`tehas_core::plugin::channel::PROMPT_MAX`, the same number).
pub const PROMPT_MAX: usize = 1 << 20;

/// The most tokens one `model.chat` may ask for its answer, the bound of
/// the security spec (`max_tokens` is required, at most 16384). An ask
/// past it is `refused` before anything is reserved.
const TOKENS_MAX: u32 = 16384;

impl<P> Host<P> {
    /// The rules of a `model.chat` call, before the model is asked: the
    /// grant of `model:<tokens>`, then the request's shape (one message
    /// at least and a token at least, `refused` without, and a token ask
    /// of at most 16384, `refused` past it with the bound named; at most
    /// [`MESSAGES_MAX`] messages of at most [`PROMPT_MAX`] bytes in all,
    /// `too-large` past them), then the run's tokens. The whole call is
    /// held before it is sent: `prompt_tokens` of the messages beside the
    /// token ask (core's rule,
    /// `tehas_core::plugin::channel::prompt_tokens`: the prompt's bytes
    /// over three, rounded up), and a call
    /// whose whole is more than the run has left answers `budget`, is
    /// never sent and reserves nothing. The ask is sent whole, never cut
    /// to what is left. Err answers the call and asks no one, and spends
    /// nothing. Ok is the request to ask and the tokens held for it,
    /// taken from the budget in the same step under its lock, so calls
    /// that run at once cannot pass the grant. The caller ends the call
    /// with [`Budget::settle_tokens`], whose charge is then the answer's
    /// usage, the prompt among it, replacing the hold. The operator runs
    /// this on the run's thread, in the prepare step, and asks later,
    /// inside the call's deadline.
    pub fn chat_rules(&self, req: &model::ChatRequest) -> Result<(model::ChatRequest, u32), Error> {
        let tokens = self.grants.model()?;
        if req.messages.is_empty() || req.max_tokens == 0 {
            return Err(refused(
                "model.chat: a request asks one message and one token at least",
            ));
        }
        if req.max_tokens > TOKENS_MAX {
            return Err(refused(format!(
                "model.chat: a token ask is at most {TOKENS_MAX}"
            )));
        }
        let size = req
            .messages
            .iter()
            .fold(0usize, |size, m| size.saturating_add(m.content.len()));
        if req.messages.len() > MESSAGES_MAX || size > PROMPT_MAX {
            return Err(Error::TooLarge(format!(
                "model.chat: a prompt is at most {MESSAGES_MAX} messages of {PROMPT_MAX} bytes"
            )));
        }
        let held = u32::try_from(tehas_core::plugin::channel::prompt_tokens(
            req.messages.iter().map(|m| m.content.as_str()),
        ))
        .expect("a bounded prompt has bounded tokens")
        .saturating_add(req.max_tokens);
        let mut spent = self.budget.spent();
        if held > spent.tokens_left {
            return Err(Error::Budget(format!(
                "model:{tokens}: the call holds {held} tokens of prompt and ask, and the run has {} left",
                spent.tokens_left
            )));
        }
        spent.tokens_left -= held;
        Ok((req.clone(), held))
    }
}

impl<P: Model> model::Host for Host<P> {
    fn chat(&mut self, req: model::ChatRequest) -> Answer<model::ChatAnswer> {
        let (asked, reserved) = match self.chat_rules(&req) {
            Ok(rules) => rules,
            Err(e) => return Ok(Err(e)),
        };
        let answer = self.ports.chat(asked);
        // A call that passed the rules and did not answer Ok keeps its
        // whole reservation spent.
        let used = answer.as_ref().map_or(reserved, |a| a.tokens);
        self.budget.settle_tokens(reserved, used);
        Ok(answer)
    }
}

impl<P: Run> run::Host for Host<P> {
    fn module(
        &mut self,
        path: String,
        argv: Vec<String>,
        env: Vec<(String, String)>,
    ) -> Answer<run::Exit> {
        Ok(EntryPath::parse(&path)
            .and_then(|entry| self.ports.module(&entry, argv, env, &self.budget)))
    }
}

impl<P: Wasm> wasm::Host for Host<P> {
    fn load(&mut self, name: String) -> Answer<Resource<wasm::Module>> {
        let loaded = self.grants.module(&name).and_then(|n| {
            reserve_module(&self.budget)?;
            self.ports.load(&n).inspect_err(|_| {
                // A load that failed made no instance: its place goes back.
                self.budget.spent().modules -= 1;
            })
        });
        let instance = match loaded {
            Ok(instance) => instance,
            Err(e) => return Ok(Err(e)),
        };
        let held = self.table.push(instance)?;
        Ok(Ok(Resource::new_own(held.rep())))
    }
}

/// A place among the run's [`MODULES`], checked and taken in one step
/// under the budget's lock, before the load: loads that run at once, in
/// the run and its `run.module` children, cannot pass the cap.
fn reserve_module(budget: &Budget) -> Result<(), Error> {
    let mut spent = budget.spent();
    if spent.modules >= MODULES {
        return Err(Error::Budget(format!(
            "wasm.load: the run has loaded its {MODULES} modules"
        )));
    }
    spent.modules += 1;
    Ok(())
}

impl<P: Wasm> Host<P> {
    fn instance(
        &mut self,
        module: &Resource<wasm::Module>,
    ) -> wasmtime::Result<(&mut P, &mut P::Instance)> {
        let held = Resource::<P::Instance>::new_borrow(module.rep());
        Ok((&mut self.ports, self.table.get_mut(&held)?))
    }
}

impl<P: Wasm> wasm::HostModule for Host<P> {
    fn call(
        &mut self,
        module: Resource<wasm::Module>,
        name: String,
        args: Vec<f64>,
    ) -> Answer<Vec<f64>> {
        let (ports, instance) = self.instance(&module)?;
        Ok(ports.call(instance, &name, args))
    }

    fn copy_in(
        &mut self,
        module: Resource<wasm::Module>,
        offset: u32,
        data: Vec<u8>,
    ) -> Answer<()> {
        let (ports, instance) = self.instance(&module)?;
        Ok(ports.copy_in(instance, offset, data))
    }

    fn copy_out(
        &mut self,
        module: Resource<wasm::Module>,
        offset: u32,
        len: u32,
    ) -> Answer<Vec<u8>> {
        let (ports, instance) = self.instance(&module)?;
        Ok(ports.copy_out(instance, offset, len))
    }

    fn drop(&mut self, module: Resource<wasm::Module>) -> wasmtime::Result<()> {
        self.table
            .delete(Resource::<P::Instance>::new_own(module.rep()))?;
        Ok(())
    }
}

impl<P: Log> log::Host for Host<P> {
    fn log(&mut self, line: String) -> wasmtime::Result<()> {
        self.ports.log(line);
        Ok(())
    }
}
