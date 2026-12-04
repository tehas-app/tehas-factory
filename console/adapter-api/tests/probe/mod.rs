//! The probe: a component that implements the adapter's world by asking
//! the same world of its host, written from the WIT itself. Each function
//! of `site` it exports calls the one of the same name it imports, with the
//! same arguments, and answers what came back, so every value crosses the
//! component boundary twice. The test's host answers the imports from the
//! ports' fakes; the shim reads the exports as the ports' traits. A law
//! that holds on the fake holds through the component only if nothing is
//! lost on the way.

mod code_host;
mod tickets;

use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::{cross, Adapter};
use tehas_ports::{
    AccountId, Actor, Caller, Got, Identity, Login, Outcome, SignInState, Site, Took, Unread, Whole,
};
use wasmtime::component::{Component, Linker, Resource, ResourceTable, ResourceType};
use wasmtime::{Config, Engine, Store, StoreContextMut};
use wit_parser::abi::{AbiVariant, WasmType};
use wit_parser::{FunctionKind, Handle, Resolve, SizeAlign, Type, TypeDefKind};

fn dir(path: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn wasm(t: WasmType) -> &'static str {
    match t {
        WasmType::I32 | WasmType::Pointer | WasmType::Length => "i32",
        WasmType::I64 | WasmType::PointerOrI64 => "i64",
        WasmType::F32 => "f32",
        WasmType::F64 => "f64",
    }
}

/// Whether a function's answer is an `own` handle, alone (false) or as a
/// `result`'s value (true, with the `result`'s error type).
fn owned(resolve: &Resolve, ty: &Type) -> Option<(bool, Type)> {
    let Type::Id(id) = ty else { return None };
    match &resolve.types[*id].kind {
        TypeDefKind::Handle(Handle::Own(_)) => Some((false, *ty)),
        TypeDefKind::Result(r) => match &r.ok {
            Some(Type::Id(ok)) => match &resolve.types[*ok].kind {
                TypeDefKind::Handle(Handle::Own(_)) => Some((true, r.err.unwrap_or(Type::Bool))),
                _ => None,
            },
            _ => None,
        },
        TypeDefKind::Type(inner) => owned(resolve, inner),
        _ => None,
    }
}

/// The probe's core module, as WAT, from the site interface of `resolve`.
fn module(resolve: &Resolve) -> String {
    let site = resolve
        .interfaces
        .iter()
        .find(|(_, i)| i.name.as_deref() == Some("site"))
        .map(|(id, _)| id)
        .expect("the world has a site");
    let mut sizes = SizeAlign::default();
    sizes.fill(resolve).expect("the sizes of the world");
    let iface = &resolve.interfaces[site];
    let site_name = resolve.id_of(site).expect("the site's name");
    let site_name = site_name.as_str();
    let mut imports = String::new();
    let mut funcs = String::new();
    for (n, (_, resource)) in iface.types.iter().enumerate() {
        let name = resolve.types[*resource].name.clone().expect("a named type");
        if !matches!(resolve.types[*resource].kind, TypeDefKind::Resource) {
            continue;
        }
        writeln!(
            imports,
            "(import \"{site_name}\" \"[resource-drop]{name}\" (func $drop{n} (param i32)))\n\
             (import \"[export]{site_name}\" \"[resource-new]{name}\" (func $new{n} (param i32) (result i32)))"
        )
        .unwrap();
        writeln!(
            funcs,
            "(func (export \"{site_name}#[dtor]{name}\") (param i32) (call $drop{n} (local.get 0)))"
        )
        .unwrap();
    }
    let new_of = |resource: &str| {
        iface
            .types
            .iter()
            .enumerate()
            .find(|(_, (name, _))| name.as_str() == resource)
            .map(|(n, _)| n)
            .expect("the resource of the answer")
    };
    for (n, (_, f)) in iface.functions.iter().enumerate() {
        let import = resolve.wasm_signature(AbiVariant::GuestImport, f);
        let export = resolve.wasm_signature(AbiVariant::GuestExport, f);
        let params: Vec<&str> = export.params.iter().map(|t| wasm(*t)).collect();
        let import_params: Vec<&str> = import.params.iter().map(|t| wasm(*t)).collect();
        writeln!(
            imports,
            "(import \"{site_name}\" \"{}\" (func $f{n} (param {})))",
            f.name,
            import_params.join(" "),
        )
        .unwrap();
        let args: String = (0..params.len())
            .map(|i| format!("(local.get {i})"))
            .collect();
        let answer = f.result.as_ref();
        let resource = match &f.kind {
            FunctionKind::Static(r) | FunctionKind::Method(r) => resolve.types[*r].name.clone(),
            _ => None,
        };
        assert!(import.retptr, "{} answers through memory", f.name);
        let ty = answer.expect("an answer");
        let size = sizes.size(ty).size_wasm32();
        let mut fix = String::new();
        if let Some((in_result, err)) = owned(resolve, ty) {
            let new = new_of(resource.as_deref().expect("a resource's own function"));
            if in_result {
                let offset = sizes
                    .payload_offset(wit_parser::Int::U8, [Some(&Type::U32), Some(&err)])
                    .size_wasm32();
                write!(
                    fix,
                    "(if (i32.eqz (i32.load8_u (local.get $r))) (then \
                     (i32.store offset={offset} (local.get $r) \
                     (call $new{new} (i32.load offset={offset} (local.get $r))))))"
                )
                .unwrap();
            } else {
                write!(
                    fix,
                    "(i32.store (local.get $r) (call $new{new} (i32.load (local.get $r))))"
                )
                .unwrap();
            }
        }
        writeln!(
            funcs,
            "(func (export \"{site_name}#{}\") (param {}) (result i32) (local $r i32)\n\
             \x20 (local.set $r (call $alloc (i32.const {size})))\n\
             \x20 (call $f{n} {args} (local.get $r))\n\
             \x20 {fix}\n\
             \x20 (local.get $r))",
            f.name,
            params.join(" "),
        )
        .unwrap();
    }
    format!(
        "(module\n{imports}\
         (memory (export \"memory\") 1)\n\
         (global $top (mut i32) (i32.const 1024))\n\
         (func $realloc (export \"cabi_realloc\") (param i32 i32 i32 i32) (result i32) (local $p i32)\n\
         \x20 (local.set $p (i32.and (i32.add (global.get $top) (i32.sub (local.get 2) (i32.const 1)))\n\
         \x20   (i32.sub (i32.const 0) (local.get 2))))\n\
         \x20 (global.set $top (i32.add (local.get $p) (local.get 3)))\n\
         \x20 (block $room\n\
         \x20   (br_if $room (i32.le_u (global.get $top) (i32.mul (memory.size) (i32.const 65536))))\n\
         \x20   (drop (memory.grow (i32.add (i32.const 1)\n\
         \x20     (i32.div_u (i32.sub (global.get $top) (i32.mul (memory.size) (i32.const 65536)))\n\
         \x20       (i32.const 65536))))))\n\
         \x20 (local.get $p))\n\
         (func $alloc (param i32) (result i32)\n\
         \x20 (call $realloc (i32.const 0) (i32.const 0) (i32.const 8) (local.get 0)))\n\
         {funcs})\n"
    )
}

/// The probe, built once: its engine, its component, and the name of the
/// interface it imports and exports.
fn probe() -> &'static (Engine, Component, String) {
    static PROBE_COMPONENT: OnceLock<(Engine, Component, String)> = OnceLock::new();
    PROBE_COMPONENT.get_or_init(|| {
        let mut resolve = Resolve::new();
        resolve
            .push_dir(dir("../../api/adapter"))
            .unwrap_or_else(|e| panic!("api/adapter does not resolve: {e:?}"));
        let (package, _) = resolve
            .push_dir(dir("tests/probe/wit"))
            .expect("the probe's world");
        let world = resolve
            .select_world(&[package], Some("probe"))
            .expect("the probe world");
        let site = resolve
            .interfaces
            .iter()
            .find(|(_, i)| i.name.as_deref() == Some("site"))
            .map(|(id, _)| id)
            .expect("the world has a site");
        let site = resolve.id_of(site).expect("the site's name");
        let wat = module(&resolve);
        let mut core = wat::parse_str(&wat).unwrap_or_else(|e| panic!("{e}\n{wat}"));
        wit_component::embed_component_metadata(
            &mut core,
            &resolve,
            world,
            wit_component::StringEncoding::UTF8,
            false,
        )
        .expect("the world embeds");
        let bytes = wit_component::ComponentEncoder::default()
            .module(&core)
            .expect("the module reads")
            .validate(true)
            .encode()
            .unwrap_or_else(|e| panic!("the probe does not encode: {e:?}\n{wat}"));
        let mut config = Config::new();
        config.wasm_component_model(true);
        let engine = Engine::new(&config).expect("an engine");
        let component = Component::new(&engine, bytes).expect("the probe compiles");
        (engine, component, site)
    })
}

/// What the test's host answers in place of the fake.
#[derive(Clone, Default)]
pub enum Lie {
    /// The fake's own answers.
    #[default]
    None,
    /// `sign-in-link` answers this text.
    WebLink(String),
    /// `me` answers this outcome.
    Me(Outcome),
    /// Every call of a handle traps.
    Trap,
    /// Making a handle traps.
    TrapOpen,
    /// `count` answers this text.
    Count(String),
    /// `several` answers the fake's answers without the first key asked,
    /// and with a key that was not asked.
    Several,
    /// `new-ticket-link` answers this text.
    NewTicketLink(String),
    /// `file` answers these bytes.
    File(Vec<u8>),
    /// `resolve-tag` answers this text.
    ResolveTag(String),
    /// Every list read with a bound or a first n, and a ticket's history,
    /// answers each item the fake gives twice.
    Twice,
    /// `ticket` answers the ticket's whole history, whatever was asked.
    WholeHistory,
}

/// The probe's host: the site it asks, and the handles it made.
pub struct Host {
    site: Arc<dyn Site>,
    lie: Lie,
    table: ResourceTable,
    /// The handles made and not yet dropped.
    held: Arc<AtomicUsize>,
}

/// The host's identity handle, as the probe holds it.
struct Held;

/// The host's tickets handle, as the probe holds it.
pub(crate) struct HeldTickets;

/// The host's code host handle, as the probe holds it.
pub(crate) struct HeldCodeHost;

type Handles = Box<dyn Identity + Send>;

impl Host {
    /// The handle `rep` names, of type `H`, unless the host lies by
    /// trapping.
    pub(crate) fn handle<H: 'static>(&mut self, rep: u32) -> wasmtime::Result<&mut H> {
        if matches!(self.lie, Lie::Trap) {
            return Err(wasmtime::format_err!("the probe's host traps"));
        }
        Ok(self.table.get_mut(&Resource::<H>::new_borrow(rep))?)
    }

    /// What the host answers in place of the fake.
    pub(crate) fn lie(&self) -> &Lie {
        &self.lie
    }

    /// Makes a handle of the site, as a resource of `R` holding an `H`.
    pub(crate) fn open<R: 'static, H: Send + 'static>(
        &mut self,
        by: w::Actor,
        caller: String,
        make: impl FnOnce(&dyn Site, &Actor, Caller) -> Got<H>,
    ) -> wasmtime::Result<Result<Resource<R>, w::Outcome>> {
        let caller = Caller::new(Box::leak(caller.into_boxed_str()));
        if matches!(self.lie, Lie::TrapOpen) {
            return Err(wasmtime::format_err!("the probe's host traps"));
        }
        Ok(
            match make(self.site.as_ref(), &cross::from::actor(by), caller) {
                Ok(h) => {
                    self.held.fetch_add(1, Ordering::SeqCst);
                    Ok(Resource::<R>::new_own(self.table.push(h)?.rep()))
                }
                Err(o) => Err(cross::to::outcome(&o)),
            },
        )
    }

    /// Drops the handle `rep` names, of type `H`.
    pub(crate) fn drop_handle<H: 'static>(&mut self, rep: u32) -> wasmtime::Result<()> {
        self.table.delete(Resource::<H>::new_own(rep))?;
        self.held.fetch_sub(1, Ordering::SeqCst);
        Ok(())
    }
}

/// A port's answer as the world writes it.
pub(crate) fn got<T, U>(answer: Got<T>, to: impl FnOnce(T) -> U) -> (Result<U, w::Outcome>,) {
    (answer.map(to).map_err(|o| cross::to::outcome(&o)),)
}

/// Each item twice, where the host lies so.
fn twice<T: Clone>(lie: &Lie, items: Vec<T>) -> Vec<T> {
    if !matches!(lie, Lie::Twice) {
        return items;
    }
    items.into_iter().flat_map(|i| [i.clone(), i]).collect()
}

/// A whole list's answer, each item twice where the host lies so.
pub(crate) fn twice_whole<T: Clone>(lie: &Lie, answer: Got<Whole<T>>) -> Got<Whole<T>> {
    answer.map(|w| Whole::new(twice(lie, w.into_items())))
}

/// The items taken, each twice where the host lies so.
pub(crate) fn twice_took<T: Clone>(lie: &Lie, answer: Got<Took<T>>) -> Got<Took<T>> {
    answer.map(|mut t| {
        t.items = twice(lie, t.items);
        t
    })
}

/// A list read and its `more`, a whole list's always false.
pub type Read<T> = Got<(Vec<T>, bool)>;

/// A whole list's answer as a `Read`.
pub fn of_whole<T>(answer: Got<Whole<T>>) -> Read<T> {
    answer.map(|w| (w.into_items(), false))
}

/// A `Took` answer as a `Read`.
pub fn of_took<T>(answer: Got<Took<T>>) -> Read<T> {
    answer.map(|t| (t.items, t.more))
}

/// What a list read asked of n answers, read straight from the fake and
/// through a host that answers each item twice (`Lie::Twice`): asked for
/// as many as the fake holds, twice that is `Unread(Cut)`; asked for twice
/// as many, it is the fake's answer with each item twice.
pub fn held_to_what_was_asked<T: Clone + PartialEq + std::fmt::Debug>(
    what: &str,
    mut direct: impl FnMut(u32) -> Read<T>,
    mut through: impl FnMut(u32) -> Read<T>,
) {
    let (items, _) = direct(50).unwrap_or_else(|o| panic!("{what}: {o:?}"));
    let held = u32::try_from(items.len()).expect("a small world");
    assert!(held > 0, "{what}: the world gives it nothing");
    assert_eq!(
        through(held),
        Err(Outcome::Unread(Unread::Cut)),
        "{what}: {held} asked"
    );
    let (items, more) = direct(2 * held).unwrap_or_else(|o| panic!("{what}: {o:?}"));
    let items = twice(&Lie::Twice, items);
    assert_eq!(
        through(2 * held),
        Ok((items, more)),
        "{what}: {} asked",
        2 * held
    );
}

/// A value the probe was given, read as the port's, or a trap.
pub(crate) fn arg<T>(read: Got<T>) -> wasmtime::Result<T> {
    read.map_err(|o| wasmtime::format_err!("the probe was given what does not read: {o:?}"))
}

pub(crate) type Ctx<'a> = StoreContextMut<'a, Host>;

/// The world's imports, answered from the host's site: each function by the
/// name the WIT gives it, its types the world's own, which wasmtime checks
/// against the probe's imports when it links them.
fn link(linker: &mut Linker<Host>, site: &str) -> wasmtime::Result<()> {
    let mut i = linker.instance(site)?;
    i.resource(
        "identity",
        ResourceType::host::<Held>(),
        |mut s: Ctx<'_>, rep| s.data_mut().drop_handle::<Handles>(rep),
    )?;
    i.func_wrap("realms", |s: Ctx<'_>, (): ()| {
        let realms: Vec<w::Realm> = s
            .data()
            .site
            .realms()
            .iter()
            .map(|r| cross::to::realm(*r))
            .collect();
        Ok((realms,))
    })?;
    i.func_wrap(
        "[static]identity.open",
        |mut s: Ctx<'_>, (by, caller): (w::Actor, String)| {
            let opened = s
                .data_mut()
                .open::<Held, Handles>(by, caller, |site, by, caller| site.identity(by, caller))?;
            Ok((opened,))
        },
    )?;
    i.func_wrap(
        "[method]identity.take-reports",
        |mut s: Ctx<'_>, (h,): (Resource<Held>,)| {
            let reports = s.data_mut().handle::<Handles>(h.rep())?.take_reports();
            let reports: Vec<w::Report> = reports.iter().map(cross::to::report).collect();
            Ok((reports,))
        },
    )?;
    i.func_wrap(
        "[method]identity.me",
        |mut s: Ctx<'_>, (h,): (Resource<Held>,)| {
            let host = s.data_mut();
            let lie = host.lie.clone();
            let handle = host.handle::<Handles>(h.rep())?;
            if let Lie::Me(o) = lie {
                return Ok(got::<w::Account, _>(Err(o), |a| a));
            }
            Ok(got(handle.me(), |a| cross::to::account(&a)))
        },
    )?;
    i.func_wrap(
        "[method]identity.standing",
        |mut s: Ctx<'_>, (h, who): (Resource<Held>, String)| {
            let answer = s
                .data_mut()
                .handle::<Handles>(h.rep())?
                .standing(&AccountId::new(who));
            Ok(got(answer, cross::to::standing))
        },
    )?;
    i.func_wrap(
        "[method]identity.account",
        |mut s: Ctx<'_>, (h, who): (Resource<Held>, String)| {
            let answer = s
                .data_mut()
                .handle::<Handles>(h.rep())?
                .account(&AccountId::new(who));
            Ok(got(answer, |a| cross::to::account(&a)))
        },
    )?;
    i.func_wrap(
        "[method]identity.account-by-login",
        |mut s: Ctx<'_>, (h, login): (Resource<Held>, String)| {
            let answer = s
                .data_mut()
                .handle::<Handles>(h.rep())?
                .account_by_login(&Login::new(login));
            Ok(got(answer, |a| cross::to::account(&a)))
        },
    )?;
    i.func_wrap(
        "[method]identity.is-organisation",
        |mut s: Ctx<'_>, (h, name): (Resource<Held>, String)| {
            let answer = s
                .data_mut()
                .handle::<Handles>(h.rep())?
                .is_organisation(&Login::new(name));
            Ok(got(answer, |b| b))
        },
    )?;
    i.func_wrap(
        "[method]identity.assignable",
        |mut s: Ctx<'_>, (h, who): (Resource<Held>, String)| {
            let answer = s
                .data_mut()
                .handle::<Handles>(h.rep())?
                .assignable(&AccountId::new(who));
            Ok(got(answer, |b| b))
        },
    )?;
    i.func_wrap(
        "[method]identity.sign-in-link",
        |mut s: Ctx<'_>, (h, state): (Resource<Held>, String)| {
            let host = s.data_mut();
            let lie = host.lie.clone();
            let handle = host.handle::<Handles>(h.rep())?;
            if let Lie::WebLink(text) = lie {
                return Ok((Ok::<_, w::Outcome>(text),));
            }
            let answer = handle.sign_in_link(&SignInState::new(state));
            Ok(got(answer, |l| l.as_str().to_string()))
        },
    )?;
    tickets::link(&mut i)?;
    code_host::link(&mut i)?;
    Ok(())
}

/// An adapter of one pass, through the probe, over `site`.
pub fn adapter(site: impl Site + 'static, lie: Lie) -> Adapter<Host> {
    counted(site, lie, Arc::default())
}

/// `adapter`, counting in `held` the handles its host holds.
pub fn counted(site: impl Site + 'static, lie: Lie, held: Arc<AtomicUsize>) -> Adapter<Host> {
    let (engine, component, name) = probe();
    let mut linker = Linker::new(engine);
    link(&mut linker, name).expect("the world links");
    let mut store = Store::new(
        engine,
        Host {
            site: Arc::new(site),
            lie,
            table: ResourceTable::new(),
            held,
        },
    );
    let instance = linker
        .instantiate(&mut store, component)
        .expect("the probe instantiates");
    Adapter::new(store, &instance).expect("the probe answers the world")
}
