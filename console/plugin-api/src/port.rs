//! The ports: one trait for each interface of the world, in tehas's terms
//! (R2). The operator implements them for real (#3298) and `fake/` in
//! memory. A port is called only through `crate::host::Host`, after the
//! grant and path rules of `crate::grant` have passed, so it never sees an
//! ungranted call or a path with `..`. It answers its own failures as the
//! world's `error`.

use crate::bindings::tehas::plugin::fs::{Entry, FileStat};
use crate::bindings::tehas::plugin::git::{Change, Commit, TreeEntry};
use crate::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest};
use crate::bindings::tehas::plugin::run::Exit;
use crate::bindings::tehas::plugin::types::Error;
use crate::budget::Budget;
use crate::grant::{EntryPath, Name, RepoPath, Rev, RunPath, Sha};

/// The run's files under its roots.
pub trait Fs {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error>;
    /// The entries under a directory. A link is listed with the kind
    /// `other`, and reading through it is refused.
    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error>;
    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error>;
    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error>;
    fn remove(&mut self, path: &RunPath) -> Result<(), Error>;
    /// Whether this path itself is a symbolic link. `false` when it does
    /// not exist. A port that cannot tell (a disk error other than "not
    /// there") answers its error, and the call is refused: the check
    /// fails closed. The check runs before the call and the port acts
    /// after it, so a real port opens without following a link as well
    /// and never relies on this answer alone.
    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error>;
}

/// The product's history, answered by core from its own clone with the
/// narrow view's left out paths gone, not through the view.
pub trait Git {
    fn head(&mut self) -> Result<String, Error>;
    fn default_branch(&mut self) -> Result<String, Error>;
    fn diff(&mut self, base: &Rev, head: &Rev) -> Result<String, Error>;
    fn show(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<u8>, Error>;
    fn tree(&mut self, rev: &Rev, path: &RepoPath) -> Result<Vec<TreeEntry>, Error>;
    fn blob(&mut self, sha: &Sha) -> Result<Vec<u8>, Error>;
    fn is_ancestor(&mut self, ancestor: &Rev, rev: &Rev) -> Result<bool, Error>;
    fn status(&mut self) -> Result<Vec<Change>, Error>;
    fn log(&mut self, rev: &Rev, path: Option<&RepoPath>, max: u32) -> Result<Vec<Commit>, Error>;
    fn files(&mut self, rev: &Rev) -> Result<Vec<String>, Error>;
}

/// The factory's model. `req.max_tokens` is already within the run's
/// budget; the answer says how many tokens it used.
pub trait Model {
    fn chat(&mut self, req: ChatRequest) -> Result<ChatAnswer, Error>;
}

/// Another entry of the plugin's `dist/` in a fresh instance under the
/// run's grants. The instance is built with `Host::with_budget` and this
/// `budget`, so it spends only what the run has left.
pub trait Run {
    fn module(
        &mut self,
        entry: &EntryPath,
        argv: Vec<String>,
        env: Vec<(String, String)>,
        budget: &Budget,
    ) -> Result<Exit, Error>;
}

/// The manifest's WebAssembly modules, each instance the port's own value.
pub trait Wasm {
    type Instance: Send + 'static;

    fn load(&mut self, name: &Name) -> Result<Self::Instance, Error>;
    fn call(
        &mut self,
        instance: &mut Self::Instance,
        name: &str,
        args: Vec<f64>,
    ) -> Result<Vec<f64>, Error>;
    fn copy_in(
        &mut self,
        instance: &mut Self::Instance,
        offset: u32,
        data: Vec<u8>,
    ) -> Result<(), Error>;
    fn copy_out(
        &mut self,
        instance: &mut Self::Instance,
        offset: u32,
        len: u32,
    ) -> Result<Vec<u8>, Error>;
}

/// The run's log.
pub trait Log {
    fn log(&mut self, line: String);
}
