//! The host functions a run's component imports (H2). A host function is
//! linked only here, under a function of the world (`api/wit/functions.txt`)
//! and with the deadline of its row in `HOST_CALLS`, not one of its own
//! choosing. It prepares its call on the run's thread from the run's data
//! alone, and the call runs through `Run::call`, on a thread of its own and
//! cut to the run's end. No host function holds the run's store, so none
//! can touch the run's limits, and its call runs under the deadline. Its
//! prepare step runs on the run's thread, outside any deadline, so it must
//! only read the run's data and the arguments: no I/O, no waiting on a
//! lock and no sleep.

use std::time::Duration;

use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use wasmtime::component::{ComponentNamedList, ComponentType, Lift, Linker, Lower};
use wasmtime::StoreContextMut;

use crate::deadline::{FS_CALL, GIT_CALL, MODEL_CALL};
use crate::limits::MAX_TIME;
use crate::run::{Operator, Run};

/// The full name of the world's interface `name`: `tehas:plugin/driver@2.0.0`.
pub(crate) use tehas_plugin_api::bindings::interface;

/// Every function of the world and its deadline (H2), which the run's end
/// cuts. Part 1.4 gives `fs.*`, `wasm.load`, `git` and `model.chat`. It has
/// no row for the rest: `run.module` and a module's calls run under the
/// run's own limits (part 1.1), so they have its time, and a log line is a
/// write, so it has a file's.
pub const HOST_CALLS: [(&str, Duration); 22] = [
    ("fs.read", FS_CALL),
    ("fs.list", FS_CALL),
    ("fs.stat", FS_CALL),
    ("fs.write", FS_CALL),
    ("fs.remove", FS_CALL),
    ("git.head", GIT_CALL),
    ("git.diff", GIT_CALL),
    ("git.show", GIT_CALL),
    ("git.tree", GIT_CALL),
    ("git.blob", GIT_CALL),
    ("git.is-ancestor", GIT_CALL),
    ("git.default-branch", GIT_CALL),
    ("git.status", GIT_CALL),
    ("git.log", GIT_CALL),
    ("git.files", GIT_CALL),
    ("model.chat", MODEL_CALL),
    ("run.module", MAX_TIME),
    ("wasm.load", FS_CALL),
    ("wasm.module.call", MAX_TIME),
    ("wasm.module.copy-in", MAX_TIME),
    ("wasm.module.copy-out", MAX_TIME),
    ("log.log", FS_CALL),
];

/// The deadline of a function of the world.
fn deadline(name: &str) -> Option<Duration> {
    HOST_CALLS
        .iter()
        .find(|(function, _)| *function == name)
        .map(|(_, deadline)| *deadline)
}

/// Where a function of the world is linked: its interface's instance, and
/// its name there, a resource's method as `[method]<resource>.<method>`.
fn place(name: &str) -> Option<(String, String)> {
    deadline(name)?;
    let (face, function) = name.split_once('.')?;
    let function = match function.contains('.') {
        true => format!("[method]{function}"),
        false => function.to_string(),
    };
    Some((interface(face)?, function))
}

/// The host functions of a run whose data is `T`.
pub struct Imports<T: 'static> {
    linker: Linker<Run<T>>,
}

impl<T: 'static> Imports<T> {
    pub fn new(operator: &Operator) -> Imports<T> {
        Imports {
            linker: Linker::new(operator.engine()),
        }
    }

    /// Links the function `name` of the world, which answers `result<R,
    /// error>`. `prepare` takes the call's arguments and the run's data and
    /// answers the call to make and a hook besides, or the error that
    /// stops it; the call answers within the function's deadline or is
    /// `timeout`. The run's thread runs the hook once it has received the
    /// answer inside the deadline, before the answer goes back to the
    /// plugin; a call the run abandoned at its deadline never runs it.
    /// Rows with nothing to hand on answer pass `|| ()`. `prepare` runs on
    /// the run's thread, outside any deadline, so it must not block: no
    /// I/O, no waiting on a lock and no sleep. Those belong in the call it
    /// answers.
    pub fn func<P, R, J, H>(
        &mut self,
        name: &str,
        prepare: impl Fn(&mut T, P) -> Result<(J, H), Error> + Send + Sync + 'static,
    ) -> wasmtime::Result<()>
    where
        P: ComponentNamedList + Lift + 'static,
        R: ComponentType + Lower + Send + 'static,
        J: FnOnce() -> Result<R, Error> + Send + 'static,
        H: FnOnce(),
    {
        self.func_never_started(name, move |data, params| {
            prepare(data, params).map(|(call, handed)| (call, handed, || ()))
        })
    }

    /// Links the function `name` of the world as [`func`](Self::func)
    /// links one, for a row with something to hand back when its call
    /// never starts: `prepare` answers the call, the hook for an answer
    /// the run received, and a hook for each path where the call never
    /// starts. The two hooks never both run for one call.
    pub(crate) fn func_never_started<P, R, J, H, N>(
        &mut self,
        name: &str,
        prepare: impl Fn(&mut T, P) -> Result<(J, H, N), Error> + Send + Sync + 'static,
    ) -> wasmtime::Result<()>
    where
        P: ComponentNamedList + Lift + 'static,
        R: ComponentType + Lower + Send + 'static,
        J: FnOnce() -> Result<R, Error> + Send + 'static,
        H: FnOnce(),
        N: FnOnce(),
    {
        let (deadline, interface, function) = Self::of_world(name)?;
        self.linker.instance(&interface)?.func_wrap(
            &function,
            move |mut store: StoreContextMut<'_, Run<T>>, params: P| {
                let run = store.data_mut();
                // A refusal of the rules spends no host call: the counter
                // is only reached when a call is actually made. A call
                // past the cap is refused before prepare runs, so its
                // rules reserve nothing.
                let answer = match run.call_left() {
                    Ok(()) => {
                        prepare(run.data_mut(), params).and_then(|(call, handed, never_started)| {
                            run.call(deadline, call, handed, never_started)
                        })
                    }
                    Err(err) => Err(err),
                };
                Ok((answer,))
            },
        )
    }

    /// Links the function `name` of the world that answers nothing, as
    /// `log.log`: it is held as `func` holds one, and an error or a
    /// timeout is dropped.
    pub fn quiet<P, J>(
        &mut self,
        name: &str,
        prepare: impl Fn(&mut T, P) -> Result<J, Error> + Send + Sync + 'static,
    ) -> wasmtime::Result<()>
    where
        P: ComponentNamedList + Lift + 'static,
        J: FnOnce() -> Result<(), Error> + Send + 'static,
    {
        let (deadline, interface, function) = Self::of_world(name)?;
        self.linker.instance(&interface)?.func_wrap(
            &function,
            move |mut store: StoreContextMut<'_, Run<T>>, params: P| {
                let run = store.data_mut();
                // Nothing to answer: the world gives the plugin no error
                // here. The call still counts against the run's cap. A
                // call past the cap is refused before prepare runs, so it
                // prepares and reserves nothing.
                if run.call_left().is_ok() {
                    let prepared = prepare(run.data_mut(), params);
                    let _ = prepared.and_then(|call| run.call(deadline, call, || (), || ()));
                }
                Ok(())
            },
        )
    }

    fn of_world(name: &str) -> wasmtime::Result<(Duration, String, String)> {
        match (deadline(name), place(name)) {
            (Some(deadline), Some((interface, function))) => Ok((deadline, interface, function)),
            _ => wasmtime::bail!("{name:?} is not a function of the world"),
        }
    }

    /// The imports of a linker made whole elsewhere: the test world's,
    /// which links the world and the fake to a `Host` of the fakes
    /// (`crate::cases`).
    pub(crate) fn from_linker(linker: Linker<Run<T>>) -> Imports<T> {
        Imports { linker }
    }

    pub(crate) fn linker_mut(&mut self) -> &mut Linker<Run<T>> {
        &mut self.linker
    }

    pub(crate) fn linker(&self) -> &Linker<Run<T>> {
        &self.linker
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::deadline::{FS_CALL, GIT_CALL, MODEL_CALL};
    use crate::limits::MAX_TIME;

    #[test]
    fn a_name_is_its_interface_and_its_function() {
        let driver = interface("driver").expect("the world names its package");
        let (package, version) = driver.split_once("/driver@").unwrap();
        assert_eq!(version, "2.0.0");
        assert!(package.ends_with(":plugin"), "{package}");
        let at = |interface: &str, function: &str| {
            Some((format!("{package}/{interface}@2.0.0"), function.to_string()))
        };
        assert_eq!(place("fs.read"), at("fs", "read"));
        assert_eq!(place("wasm.load"), at("wasm", "load"));
        assert_eq!(
            place("wasm.module.copy-in"),
            at("wasm", "[method]module.copy-in")
        );
        for outside in ["fs.chmod", "fs", "head", "", ".", "fs.read.x"] {
            assert_eq!(place(outside), None, "{outside}");
        }
    }

    #[test]
    fn a_function_has_its_rows_deadline() {
        assert_eq!(deadline("fs.read"), Some(FS_CALL));
        assert_eq!(deadline("wasm.load"), Some(FS_CALL));
        assert_eq!(deadline("git.log"), Some(GIT_CALL));
        assert_eq!(deadline("model.chat"), Some(MODEL_CALL));
        assert_eq!(deadline("run.module"), Some(MAX_TIME));
        assert_eq!(deadline("wasm.module.call"), Some(MAX_TIME));
        assert_eq!(deadline("log.log"), Some(FS_CALL));
        assert_eq!(deadline("fs.chmod"), None);
        assert_eq!(HOST_CALLS.len(), 22);
    }
}
