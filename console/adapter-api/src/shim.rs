//! The ports' traits over one pass's instance of an adapter.

use tehas_ports::{Actor, Caller, Got, Identity, Realm};
use wasmtime::component::Instance;
use wasmtime::Store;

/// One pass's instance of an adapter.
pub struct Adapter<T: 'static> {
    _store: Store<T>,
}

impl<T: Send + 'static> Adapter<T> {
    /// The adapter of a pass, from its instance.
    pub fn new(store: Store<T>, _instance: &Instance) -> wasmtime::Result<Adapter<T>> {
        Ok(Adapter { _store: store })
    }

    /// The realms it serves.
    pub fn realms(&self) -> &[Realm] {
        todo!()
    }

    /// An identity handle.
    pub fn identity(&self, _by: &Actor, _caller: Caller) -> Got<Box<dyn Identity + Send>> {
        todo!()
    }
}
