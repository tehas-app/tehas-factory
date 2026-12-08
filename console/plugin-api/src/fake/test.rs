//! The test world, `plugin-test` (`api/wit/test.wit`), over a `Host` of
//! the fakes, so `tehas plugin test` links a test component to them as
//! they are: the world's imports through `Host`, which holds every call of
//! the run to its grants, and the `fake` interface, whose arranging goes to
//! the `Fake` and whose grants go to the `Host`. The fake's functions are
//! linked here by their names in `FAKE`, and a law holds the list to the
//! WIT (`tests/fake_world.rs`); the records it and `tests` cross with are
//! the WIT's, field by field.
//!
//! The words of a test's grants are read by the host's reader of asks
//! (`Asks`), which the operator hands over: the plugin api holds the
//! grants a run gets, not the list of words a manifest may ask.

use wasmtime::component::{ComponentType, HasSelf, Lift, Linker, Lower};
use wasmtime::StoreContextMut;

use super::{CommitSpec, Fake, FileChange};
use crate::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest};
use crate::bindings::tehas::plugin::types::Error;
use crate::bindings::{interface, Plugin};
use crate::grant::{refused, Grant, Grants, Name};
use crate::host::Host;

/// The host's reader of one ask: the grant it gives a run, none for an ask
/// that gives a run nothing to reach, or why the word is no ask.
pub type AskReader = fn(&str) -> Result<Option<Grant>, String>;

/// How a test's grants are read, and the manifest's own: its asks and the
/// modules it lists, which every set of grants keeps.
#[derive(Clone, Debug)]
pub struct Asks {
    reader: AskReader,
    first: Vec<String>,
    modules: Vec<Name>,
}

impl Asks {
    pub fn new(reader: AskReader, first: Vec<String>, modules: Vec<Name>) -> Asks {
        Asks {
            reader,
            first,
            modules,
        }
    }

    /// The grants of `words`, with the manifest's modules.
    pub fn grants(&self, words: &[String]) -> Result<Grants, Error> {
        let mut out: Vec<Grant> = self.modules.iter().cloned().map(Grant::Module).collect();
        for word in words {
            match (self.reader)(word) {
                Ok(grant) => out.extend(grant),
                Err(why) => return Err(refused(format!("{word}: {why}"))),
            }
        }
        Ok(Grants::new(out))
    }

    /// The grants of the manifest's own asks, where every case starts.
    pub fn first(&self) -> Result<Grants, Error> {
        self.grants(&self.first)
    }
}

/// The functions of the interface `fake`, as `api/wit/test.wit` names
/// them, in its order.
pub const FAKE: [&str; 11] = [
    "grants",
    "file",
    "commit",
    "leave-out",
    "answer",
    "fail",
    "written",
    "writes",
    "asked",
    "logged",
    "reset",
];

/// A change to one file in a commit, as `fake.commit` is given it.
#[derive(ComponentType, Lift, Lower, Clone, Debug, PartialEq)]
#[component(record)]
pub struct WitFileChange {
    pub path: String,
    pub data: Option<Vec<u8>>,
}

/// A commit, as `fake.commit` is given it.
#[derive(ComponentType, Lift, Lower, Clone, Debug, PartialEq)]
#[component(record)]
pub struct WitCommitSpec {
    pub subject: String,
    pub author: String,
    pub time: f64,
    pub changes: Vec<WitFileChange>,
}

/// One case of a test, as `tests.run` answers it: its name, and why it
/// failed, none when it passed.
#[derive(ComponentType, Lift, Lower, Clone, Debug, PartialEq, Eq)]
#[component(record)]
pub struct Case {
    pub name: String,
    pub failure: Option<String>,
}

impl Host<Fake> {
    /// The fakes' host for a test of a plugin whose asks `asks` reads: the
    /// manifest's grants, and an empty host.
    pub fn for_tests(asks: Asks) -> Result<Host<Fake>, Error> {
        let grants = asks.first()?;
        let fake = Fake {
            asks: Some(asks),
            ..Fake::default()
        };
        Ok(Host::new(grants, fake))
    }

    /// `fake.grants`: the grants of a test's asks, in place of the
    /// manifest's.
    pub fn test_grants(&mut self, asks: &[String]) -> Result<(), Error> {
        let Some(reader) = self.ports().asks.clone() else {
            return Err(refused("this host reads no asks"));
        };
        reader.grants(asks).map(|g| self.regrant(g))
    }

    /// `fake.reset`: back to the manifest's grants and an empty host. The
    /// asks stay: a host made with `for_tests` read them once.
    pub fn test_reset(&mut self) {
        let asks = self.ports().asks.clone();
        self.ports_mut().reset();
        if let Some(asks) = asks {
            let first = asks.first().unwrap_or_default();
            self.ports_mut().asks = Some(asks);
            self.regrant(first);
        }
    }
}

/// Links the test world to the `Host` of the fakes that `host` finds in a
/// store's data: the world `plugin` as bindgen writes it, then each
/// function of `fake`.
pub fn add_to_linker<T: 'static>(
    linker: &mut Linker<T>,
    host: fn(&mut T) -> &mut Host<Fake>,
) -> wasmtime::Result<()> {
    Plugin::add_to_linker::<T, HasSelf<Host<Fake>>>(linker, host)?;
    let face = interface("fake").expect("the world names its package");
    let mut fake = linker.instance(&face)?;
    fake.func_wrap(
        FAKE[0],
        move |mut s: StoreContextMut<'_, T>, (asks,): (Vec<String>,)| {
            Ok((host(s.data_mut()).test_grants(&asks),))
        },
    )?;
    fake.func_wrap(
        FAKE[1],
        move |mut s: StoreContextMut<'_, T>, (path, data): (String, Vec<u8>)| {
            Ok((host(s.data_mut()).ports_mut().file(&path, data),))
        },
    )?;
    fake.func_wrap(
        FAKE[2],
        move |mut s: StoreContextMut<'_, T>, (spec,): (WitCommitSpec,)| {
            let spec = CommitSpec {
                subject: spec.subject,
                author: spec.author,
                time: spec.time,
                changes: spec
                    .changes
                    .into_iter()
                    .map(|c| FileChange {
                        path: c.path,
                        data: c.data,
                    })
                    .collect(),
            };
            Ok((host(s.data_mut()).ports_mut().commit(spec),))
        },
    )?;
    fake.func_wrap(
        FAKE[3],
        move |mut s: StoreContextMut<'_, T>, (path,): (String,)| {
            Ok((host(s.data_mut()).ports_mut().leave_out(&path),))
        },
    )?;
    fake.func_wrap(
        FAKE[4],
        move |mut s: StoreContextMut<'_, T>, (next,): (ChatAnswer,)| {
            host(s.data_mut()).ports_mut().answer(next);
            Ok(())
        },
    )?;
    fake.func_wrap(
        FAKE[5],
        move |mut s: StoreContextMut<'_, T>, (name, err): (String, Error)| {
            Ok((host(s.data_mut()).ports_mut().fail(&name, err),))
        },
    )?;
    fake.func_wrap(
        FAKE[6],
        move |mut s: StoreContextMut<'_, T>, (path,): (String,)| {
            Ok((host(s.data_mut()).ports().written(&path),))
        },
    )?;
    fake.func_wrap(FAKE[7], move |mut s: StoreContextMut<'_, T>, (): ()| {
        Ok((host(s.data_mut()).ports().writes().to_vec(),))
    })?;
    fake.func_wrap(FAKE[8], move |mut s: StoreContextMut<'_, T>, (): ()| {
        let asked: Vec<ChatRequest> = host(s.data_mut()).ports().asked().to_vec();
        Ok((asked,))
    })?;
    fake.func_wrap(FAKE[9], move |mut s: StoreContextMut<'_, T>, (): ()| {
        Ok((host(s.data_mut()).ports().logged().to_vec(),))
    })?;
    fake.func_wrap(FAKE[10], move |mut s: StoreContextMut<'_, T>, (): ()| {
        host(s.data_mut()).test_reset();
        Ok(())
    })?;
    Ok(())
}
