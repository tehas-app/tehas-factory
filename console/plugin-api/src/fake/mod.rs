//! The fakes: a second implementation of the ports, in memory, for a
//! plugin's tests (`tehas plugin test`) and for the laws of `crate::host`.
//! A test arranges the host, runs its driver through `crate::host::Host`,
//! and reads back what the run did. The arranging and reading follow the
//! test world's `fake` interface (`api/wit/test.wit`, the floating file's
//! part 2), so `tehas plugin test` links them as they are.
//!
//! The fakes answer only what a port answers: the grants, the path rules
//! and the budgets stay with `Host`, which the operator shares. So a fake
//! fails with `missing`, `refused`, `too-large` or `unavailable` on its
//! own, and with any of the seven errors when a test asks it to (`fail`).
//!
//! - `fs`: the run's files under their roots, and links.
//! - `git`: a history of commits, with the narrow view's left-out paths.
//! - `rest`: the model's queued answers, `run.module`'s entries, the
//!   WebAssembly modules and the log.
//! - `test`: the test world over a `Host` of these: the world's imports,
//!   the `fake` interface, and the reader of a test's grants.

mod fs;
mod git;
mod rest;
mod test;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest};
use crate::bindings::tehas::plugin::run::Exit;
use crate::bindings::tehas::plugin::types::Error;
use crate::grant::{refused, EntryPath, Name, RunPath};

pub use git::{CommitSpec, FileChange};
pub use rest::{Export, Module, Ran};
pub use test::{add_to_linker, AskReader, Asks, Case, WitCommitSpec, WitFileChange, FAKE};

/// The functions a test may make fail, as `api/wit/functions.txt` names
/// them.
const FUNCTIONS: &str = include_str!("../../../../api/wit/functions.txt");

/// The functions of the world that answer no error, so a failure a test
/// arranged for them could never reach the run.
const NO_ERROR: &[&str] = &["log.log"];

/// The cap on one file a run writes: the `/state` quota of the operator's
/// limits (normative part 1.4), which `cap` lowers for a test.
const WRITE_CAP: usize = 256 << 20;

/// The host as a test arranges it, and what the run did to it.
#[derive(Debug)]
pub struct Fake {
    files: BTreeMap<String, Vec<u8>>,
    links: BTreeSet<String>,
    history: git::History,
    answers: VecDeque<ChatAnswer>,
    failures: BTreeMap<String, Error>,
    entries: BTreeMap<String, Exit>,
    modules: BTreeMap<String, Module>,
    write_cap: usize,
    writes: Vec<String>,
    asked: Vec<ChatRequest>,
    ran: Vec<Ran>,
    logged: Vec<String>,
    /// How a test's grants are read, for `fake.grants`; none outside a test.
    asks: Option<Asks>,
}

impl Default for Fake {
    fn default() -> Fake {
        Fake {
            files: BTreeMap::new(),
            links: BTreeSet::new(),
            history: git::History::default(),
            answers: VecDeque::new(),
            failures: BTreeMap::new(),
            entries: BTreeMap::new(),
            modules: BTreeMap::new(),
            write_cap: WRITE_CAP,
            writes: Vec::new(),
            asked: Vec::new(),
            ran: Vec::new(),
            logged: Vec::new(),
            asks: None,
        }
    }
}

impl Fake {
    /// An empty host: no files, history, answers, failures, writes or log
    /// lines.
    pub fn new() -> Fake {
        Fake::default()
    }

    /// Back to the start (`fake.reset`). The grants are the `Host`'s, so a
    /// test builds a new `Host` for new ones.
    pub fn reset(&mut self) {
        *self = Fake::default();
    }

    /// Puts a file at a run path under any root, read-only ones included.
    /// A path outside the roots, or with `..`, is refused.
    pub fn file(&mut self, path: &str, data: Vec<u8>) -> Result<(), Error> {
        let path = RunPath::parse(path)?;
        self.files.insert(path.as_str().to_string(), data);
        Ok(())
    }

    /// Makes a run path a symbolic link: listed with the kind `other`, and
    /// refused by `Host` when a call goes through it.
    pub fn link(&mut self, path: &str) -> Result<(), Error> {
        let path = RunPath::parse(path)?;
        self.links.insert(path.as_str().to_string());
        Ok(())
    }

    /// Queues the next answer of `model.chat`.
    pub fn answer(&mut self, next: ChatAnswer) {
        self.answers.push_back(next);
    }

    /// What `run.module` of the `dist/` entry `path` answers.
    pub fn entry(&mut self, path: &str, exit: Exit) -> Result<(), Error> {
        let path = EntryPath::parse(path)?;
        self.entries.insert(path.as_rel().joined(), exit);
        Ok(())
    }

    /// A WebAssembly module the manifest lists, for `wasm.load`. Each load
    /// is a fresh instance of it.
    pub fn module(&mut self, name: &str, module: Module) -> Result<(), Error> {
        let name = Name::parse(name)?;
        self.modules.insert(name.as_str().to_string(), module);
        Ok(())
    }

    /// The cap on one written file, in bytes: a write over it fails
    /// `too-large`.
    pub fn cap(&mut self, bytes: usize) {
        self.write_cap = bytes;
    }

    /// Makes the next call of a function fail with `err`. `name` is as in
    /// `api/wit/functions.txt`; another name is refused, and so is a
    /// function that answers no error (`log.log`), since its failure could
    /// never fire.
    pub fn fail(&mut self, name: &str, err: Error) -> Result<(), Error> {
        if !functions().any(|f| f == name) {
            return Err(refused(format!("{name:?} is no function of the world")));
        }
        if NO_ERROR.contains(&name) {
            return Err(refused(format!("{name} answers no error to fail with")));
        }
        self.failures.insert(name.to_string(), err);
        Ok(())
    }

    /// The bytes the run wrote at a path. Missing when it wrote none there,
    /// or removed them since.
    pub fn written(&self, path: &str) -> Result<Vec<u8>, Error> {
        match self.files.get(path) {
            Some(data) if self.writes.iter().any(|w| w == path) => Ok(data.clone()),
            _ => Err(missing(format!("the run wrote nothing at {path}"))),
        }
    }

    /// The paths the run wrote or removed, in order.
    pub fn writes(&self) -> &[String] {
        &self.writes
    }

    /// The requests `model.chat` was given, in order, those a test made fail
    /// included.
    pub fn asked(&self) -> &[ChatRequest] {
        &self.asked
    }

    /// The `run.module` calls, in order, those a test made fail included.
    pub fn ran(&self) -> &[Ran] {
        &self.ran
    }

    /// The run's log lines, in order.
    pub fn logged(&self) -> &[String] {
        &self.logged
    }

    /// The failure a test arranged for this call, once.
    fn failing(&mut self, name: &str) -> Result<(), Error> {
        match self.failures.remove(name) {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}

/// The names of `api/wit/functions.txt`.
fn functions() -> impl Iterator<Item = &'static str> {
    FUNCTIONS
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

fn missing(why: impl Into<String>) -> Error {
    Error::Missing(why.into())
}
