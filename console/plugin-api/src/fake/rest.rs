//! The model, `run.module`, the WebAssembly modules and the log, in
//! memory: queued answers, arranged exits, modules whose exports are plain
//! functions over numbers, and the lines the run logged.

use std::collections::BTreeMap;

use super::{missing, Fake};
use crate::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest};
use crate::bindings::tehas::plugin::run::Exit;
use crate::bindings::tehas::plugin::types::Error;
use crate::budget::Budget;
use crate::grant::{refused, EntryPath, Name};
use crate::port::{Log, Model, Run, Wasm};

/// One `run.module` call: the entry and what it was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub entry: String,
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// An export of a fake module: numbers in, numbers out.
pub type Export = fn(&[f64]) -> Vec<f64>;

/// A fake WebAssembly module: its memory and its exports. `wasm.load`
/// gives each run a copy, so instances share nothing.
#[derive(Clone, Debug, Default)]
pub struct Module {
    memory: Vec<u8>,
    exports: BTreeMap<String, Export>,
}

impl Module {
    /// A module with `pages` of 64 KiB of zeroed memory and no exports.
    pub fn new(pages: u32) -> Module {
        Module {
            memory: vec![0; pages as usize * 65536],
            exports: BTreeMap::new(),
        }
    }

    pub fn export(mut self, name: &str, f: Export) -> Module {
        self.exports.insert(name.to_string(), f);
        self
    }

    /// The range `offset..offset + len` of the memory, when it is inside.
    fn range(&self, offset: u32, len: usize) -> Result<std::ops::Range<usize>, Error> {
        let start = offset as usize;
        match start.checked_add(len) {
            Some(end) if end <= self.memory.len() => Ok(start..end),
            _ => Err(refused(format!(
                "{len} bytes at {offset} are past the module's {} bytes of memory",
                self.memory.len()
            ))),
        }
    }
}

impl Model for Fake {
    fn chat(&mut self, req: ChatRequest) -> Result<ChatAnswer, Error> {
        self.asked.push(req);
        self.failing("model.chat")?;
        self.answers
            .pop_front()
            .ok_or_else(|| Error::Unavailable("the fake model has no answer queued".into()))
    }
}

impl Run for Fake {
    fn module(
        &mut self,
        entry: &EntryPath,
        argv: Vec<String>,
        env: Vec<(String, String)>,
        _budget: &Budget,
    ) -> Result<Exit, Error> {
        let path = entry.as_rel().joined();
        self.ran.push(Ran {
            entry: path.clone(),
            argv,
            env,
        });
        self.failing("run.module")?;
        self.entries
            .get(&path)
            .cloned()
            .ok_or_else(|| missing(format!("no entry {path} in dist/")))
    }
}

impl Wasm for Fake {
    type Instance = Module;

    fn load(&mut self, name: &Name) -> Result<Module, Error> {
        self.failing("wasm.load")?;
        self.modules
            .get(name.as_str())
            .cloned()
            .ok_or_else(|| missing(format!("no module {} in dist/wasm/", name.as_str())))
    }

    fn call(
        &mut self,
        instance: &mut Module,
        name: &str,
        args: Vec<f64>,
    ) -> Result<Vec<f64>, Error> {
        self.failing("wasm.module.call")?;
        match instance.exports.get(name) {
            Some(f) => Ok(f(&args)),
            None => Err(missing(format!("the module exports no {name}"))),
        }
    }

    fn copy_in(&mut self, instance: &mut Module, offset: u32, data: Vec<u8>) -> Result<(), Error> {
        self.failing("wasm.module.copy-in")?;
        let range = instance.range(offset, data.len())?;
        instance.memory[range].copy_from_slice(&data);
        Ok(())
    }

    fn copy_out(&mut self, instance: &mut Module, offset: u32, len: u32) -> Result<Vec<u8>, Error> {
        self.failing("wasm.module.copy-out")?;
        let range = instance.range(offset, len as usize)?;
        Ok(instance.memory[range].to_vec())
    }
}

impl Log for Fake {
    fn log(&mut self, line: String) {
        self.logged.push(line);
    }
}
