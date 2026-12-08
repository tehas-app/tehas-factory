//! The host of the adapter's world (10.5, 10.6): the engine and component
//! read once, one instance per caller's pass (`Served` answers each
//! connection on its own thread; here each pass is one connection, and
//! its instance drops when it ends, so nothing is shared between passes
//! or callers), and the accept loop that brings a connection to the
//! served side of `tehas-adapter-api`.
//!
//! Before a frame of a connection is read, its peer passes the one
//! audited check of [`crate::peer`]. Past [`MAX_LIVE`] live instances of
//! the adapter a further connection is closed unread, as #4346 asks of
//! what one caller may hold. With no component the host keeps serving:
//! every call answers as a host that cannot be reached, so no caller
//! reads a value and nothing is ever sent (10.7).
//!
//! The component runs under the store's limits (10.9): [`MEMORY`] of wasm
//! memory per memory, [`MEMORIES`] memories, [`TABLES`] tables of at most
//! [`TABLE_ELEMENTS`] elements, [`INSTANCES`] core instances, and the
//! answer budgets the shim holds itself. Nothing of its run is unbounded
//! either: the engine has epoch interruption on, one ticker thread
//! advances it by [`shim::TICK`], and the shim arms every entry of the
//! component with the call's deadline, the earlier of the caller's and
//! the view's: a component that runs past it is cut there and its call
//! answers the ports' timeout with nothing sent. The
//! `http` import answers from a gate with no granted origins: the
//! adapter's settings, its upstream and its tokens come with each call
//! once the selector lands (10.5, #3338), and until then every request
//! the adapter asks for is refused as off its routes, which is the same
//! answer the gate gives a request past its grant today.

use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::bindings::tehas::adapter::{blobs as wb, http as wh, log as wl};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::http::grant::{Grant, Limits};
use tehas_adapter_api::http::wire::{Fault, Incoming, Keys, Outgoing, Wire};
use tehas_adapter_api::http::Gate;
use tehas_adapter_api::operator::Unreached;
use tehas_adapter_api::{serve, shim, sockets, Adapter};
use tehas_ports::{self as p, At, SameItem, Sent, Token};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};

use crate::config::Config;
use crate::peer;

/// The memory of one instance of the adapter (10.9).
pub const MEMORY: usize = 64 << 20;

/// The linear memories of one instance: the adapter's own and the few the
/// component model builds beside it, no more. Each is held to [`MEMORY`]
/// and the unit's `MemoryMax` is the hard ceiling over all eight live
/// instances; a wider count would only let a component make memories to
/// reach that ceiling through several small ones. (Measured on the host's
/// own fixture component; raise it only with the count of memories a real
/// adapter's component shows it needs.)
const MEMORIES: usize = 4;
/// The tables of one instance, function tables of the component model's
/// own and none the ports' answers ride, and the elements of one of them:
/// 65536 at eight bytes is half a MiB, past which a component growing a
/// table to hold an answer is trapped where it should have answered too
/// large (10.9).
const TABLES: usize = 16;
/// The elements of one table (see [`TABLES`]).
const TABLE_ELEMENTS: usize = 1 << 16;
/// The core instances of one pass: the adapter's own and the component
/// model's for its builtins. wasmtime's default of 10000 lets a component
/// make instances to multiply every bound above.
const INSTANCES: usize = 64;

/// The instances at once in the adapter host (10.9): past it a further
/// connection is closed unread, so one caller cannot make instances of
/// the adapter, and threads with them, without end (10.5, #4346).
pub const MAX_LIVE: usize = 8;

/// What one pass's log may hold before the rest of it is dropped (the
/// caps of part 1.4, kept small until the settings name it).
const LOG_LIMIT: u64 = 1 << 20;

/// The way out, until the settings give the grant it sends under: a
/// gate with no origin asks it for nothing, and it sends nothing.
struct NoWire;

impl Wire for NoWire {
    fn send(&mut self, _: &Outgoing<'_>) -> Result<Incoming, Fault> {
        Err(Fault::Unavailable(Sent::No))
    }
}

/// The keys, until core gives the host a way to mint: there are none, so
/// no secret of the host's is one the gate watches for.
struct NoKeys;

impl Keys for NoKeys {
    fn factory(&mut self, _: &str) -> Option<Token> {
        None
    }

    fn secret_in(&self, _: &[u8]) -> bool {
        false
    }
}

/// The caps of 10.9, as the gate reads them.
fn limits() -> Limits {
    Limits {
        request: Duration::from_secs(20),
        margin: Duration::from_secs(1),
        answer: 16 << 20,
        body: 8 << 20,
        call: 100,
        pass: 1000,
        redirects: 2,
        unsent: 64,
        renew: Duration::from_secs(300),
    }
}

/// The store's data of one pass: the request gate of the instance in
/// flight, the files of the write call in flight, the limits of the
/// instance's memory, and the count of what its log has taken.
pub struct Data {
    gate: Gate<NoWire, NoKeys>,
    files: Files,
    limits: StoreLimits,
    logged: u64,
    instance: String,
    /// The time the call in flight must end by, set as the shim enters
    /// it: the earlier of the caller's deadline and the host's bound of
    /// one call (10.9).
    until: Option<At>,
}

impl Data {
    fn new(plugin: &str, instance: &str) -> Result<Data, String> {
        Ok(Data {
            gate: Gate::new(
                plugin,
                instance,
                Grant::new(Vec::new(), &[], &[])?,
                limits(),
                NoWire,
                NoKeys,
            ),
            files: Files::default(),
            limits: StoreLimitsBuilder::new()
                .memory_size(MEMORY)
                .memories(MEMORIES)
                .tables(TABLES)
                .table_elements(TABLE_ELEMENTS)
                .instances(INSTANCES)
                .build(),
            logged: 0,
            instance: instance.to_string(),
            until: None,
        })
    }
}

impl wh::Host for Data {
    fn request(&mut self, req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        // A request of the call in flight asked past its time was not
        // sent and never will be: the gate holds every request to the
        // deadline the call began with, and past the call's own time the
        // answer is the ports' timeout with nothing sent (10.9, the
        // paging case of 10.3: a component that enters just before its
        // deadline and then pages reads its first past-deadline request
        // as unsent).
        if self.until.is_some_and(|end| end.secs() <= now_secs()) {
            return Err(wh::Error::Timeout(w::Sent::No));
        }
        wh::Host::request(&mut self.gate, req)
    }
}

impl wb::Host for Data {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.files, file, at, len)
    }
}

impl wl::Host for Data {
    fn log(&mut self, line: String) {
        if self.logged < LOG_LIMIT {
            self.logged = self.logged.saturating_add(line.len() as u64 + 1);
            eprintln!("adapter[{}]: {line}", self.instance);
        }
    }
}

impl Given for Data {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn bounded(&mut self, end: At) {
        self.until = Some(end);
    }
}

/// The wall clock, seconds since the epoch.
fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

impl AsMut<dyn ResourceLimiter> for Data {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        &mut self.limits
    }
}

/// The engine of the host and its one component, compiled once at start
/// (10.9: the engine and module are precompiled for each instance, not
/// compiled per pass). A component that will not read or compile is kept
/// as why, and the host serves without one.
pub struct Runtime {
    engine: Engine,
    component: Option<Arc<Component>>,
    why: Option<String>,
    plugin: String,
    instance: String,
}

impl Runtime {
    /// The runtime of the component at `component`, named `plugin` of the
    /// instance `instance` for the gate's records.
    pub fn open(component: &Path, plugin: &str, instance: &str) -> Result<Runtime, String> {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        // Nothing of a component's run is unbounded (10.9): the shim arms
        // every entry with the call's deadline, the epoch cuts the
        // component there, and this ticker is the clock that reaches the
        // deadline. One thread for the engine's life, one stride each;
        // the process ends with the host's.
        config.epoch_interruption(true);
        let engine = Engine::new(&config).map_err(|why| format!("no engine: {why}"))?;
        let tick = engine.clone();
        std::thread::spawn(move || loop {
            tick.increment_epoch();
            std::thread::sleep(shim::TICK);
        });
        let (made, why) = match std::fs::read(component)
            .map_err(|why| format!("the component {} does not read: {why}", component.display()))
            .and_then(|bytes| {
                Component::new(&engine, bytes)
                    .map_err(|why| format!("the component does not compile: {why}"))
            }) {
            Ok(component) => (Some(Arc::new(component)), None),
            Err(why) => (None, Some(why)),
        };
        Ok(Runtime {
            engine,
            component: made,
            why,
            plugin: plugin.to_string(),
            instance: instance.to_string(),
        })
    }

    /// Why there is no component, where there is none.
    pub fn held(&self) -> Option<&str> {
        self.why.as_deref()
    }
}

/// The world's imports, which the component may ask and nothing else:
/// the host's loader holds that rule of the component itself
/// (`imports::check`, whose use joins the gate's vetting of the entry).
fn link(linker: &mut Linker<Data>) -> wasmtime::Result<()> {
    wh::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    wb::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    wl::add_to_linker::<_, HasSelf<_>>(linker, |d| d)?;
    Ok(())
}

/// One pass's instance of the adapter: its store, its imports linked, the
/// host's links for the board the adapter leaves to the host.
pub fn instance(rt: &Runtime) -> Result<Adapter<Data>, String> {
    let component = rt
        .component
        .as_ref()
        .ok_or_else(|| rt.held().unwrap_or("no component").to_string())?;
    let mut linker = Linker::new(&rt.engine);
    link(&mut linker).map_err(|why| why.to_string())?;
    let store = Store::new(&rt.engine, Data::new(&rt.plugin, &rt.instance)?);
    Adapter::new(store, component, &linker, Arc::new(SameItem))
        .map_err(|why| format!("the adapter does not answer: {why}"))
}

/// One of the [`MAX_LIVE`] places, freed when the connection's thread
/// ends.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Bind the five sockets of `cfg` and answer each from one instance of
/// the adapter of its own, made by `make` per connection (10.6: a pass
/// is one instance, dropped when the pass ends). The peer check and the
/// place bound of #4346 come before any frame is read.
pub fn bind_and_serve_with(
    cfg: &Config,
    make: impl Fn() -> Arc<dyn p::Site> + Send + Sync + 'static,
) -> std::io::Result<Vec<JoinHandle<()>>> {
    let make = Arc::new(make);
    // One count for the host, not one per socket: the cap of 10.9 is
    // what the host holds at once, whatever socket they came from.
    let live = Arc::new(AtomicUsize::new(0));
    let mut threads = Vec::new();
    for (socket, listener) in sockets::bind(&cfg.sock_dir)?.into_bound() {
        let want = cfg.peer.clone();
        let group = cfg.group_text.clone();
        let make = make.clone();
        let live = live.clone();
        threads.push(std::thread::spawn(move || {
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => accept(stream, socket, &want, &group, &make, &live),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(_) => return,
                }
            }
        }));
    }
    Ok(threads)
}

/// Bind and serve over the runtime's component: one instance of the
/// adapter per connection, or, where the adapter is held, a site that
/// answers as a host that cannot be reached (10.7).
pub fn bind_and_serve(cfg: &Config, rt: Arc<Runtime>) -> std::io::Result<Vec<JoinHandle<()>>> {
    bind_and_serve_with(cfg, move || match instance(&rt) {
        Ok(adapter) => Arc::new(adapter) as Arc<dyn p::Site>,
        Err(why) => Arc::new(Unreached {
            why: format!("the adapter is held: {why}"),
        }) as Arc<dyn p::Site>,
    })
}

/// One connection, seen from the listener: refused on sight if its peer
/// is not the login user holding the instance's group, or if the host
/// already holds its instances; answered on a thread of its own else.
fn accept<F>(
    stream: UnixStream,
    socket: sockets::Socket,
    want: &peer::Peer,
    group: &str,
    make: &Arc<F>,
    live: &Arc<AtomicUsize>,
) where
    F: Fn() -> Arc<dyn p::Site> + Send + Sync + 'static,
{
    if let Err(why) = peer::check(&stream, want, group) {
        eprintln!("adapter: {} closed a connection: {why}", socket.name());
        return;
    }
    if live.fetch_add(1, Ordering::Relaxed) >= MAX_LIVE {
        live.fetch_sub(1, Ordering::Relaxed);
        eprintln!(
            "adapter: {} holds its {} instances; a connection was closed unread",
            socket.name(),
            MAX_LIVE
        );
        return;
    }
    let make = make.clone();
    let live = live.clone();
    std::thread::spawn(move || {
        let _slot = Slot(live);
        let site = make();
        serve::answer(stream, socket, site.as_ref());
    });
}
