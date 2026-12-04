//! The probe: a component that implements the adapter's world by asking
//! the same world of its host, written from the WIT itself. Each function
//! of `site` it exports calls the one of the same name it imports, with the
//! same arguments, and answers what came back, so every value crosses the
//! component boundary twice. The test's host answers the imports from the
//! ports' fakes; the shim reads the exports as the ports' traits. A law
//! that holds on the fake holds through the component only if nothing is
//! lost on the way.

#![allow(dead_code)]

use std::fmt::Write as _;
use std::sync::{Arc, OnceLock};

use tehas_adapter_api::bindings::tehas::adapter::outcome as w;
use tehas_adapter_api::{cross, Adapter};
use tehas_ports::{Caller, Identity, Outcome, Site, WebLink};
use wasmtime::component::{Component, HasSelf, Linker, Resource, ResourceTable};
use wasmtime::{Config, Engine, Store};
use wit_parser::abi::{AbiVariant, WasmType};
use wit_parser::{FunctionKind, Handle, Resolve, SizeAlign, Type, TypeDefKind};

mod bindings {
    wasmtime::component::bindgen!({
        path: "../../api/adapter",
        inline: "
            package tehas:adapter-probe;
            world probe {
                import tehas:adapter/site@2.0.0;
                export tehas:adapter/site@2.0.0;
            }
        ",
        world: "tehas:adapter-probe/probe",
        imports: { default: trappable },
        with: {
            "tehas:adapter/outcome": tehas_adapter_api::bindings::tehas::adapter::outcome,
        },
    });
}

use bindings::tehas::adapter::site as imported;

const SITE: &str = "tehas:adapter/site@2.0.0";
const PROBE: &str = "
    package tehas:adapter-probe;
    world probe {
        import tehas:adapter/site@2.0.0;
        export tehas:adapter/site@2.0.0;
    }
";

fn api() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../api/adapter")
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
    let mut imports = String::new();
    let mut funcs = String::new();
    for (n, (_, resource)) in iface.types.iter().enumerate() {
        let name = resolve.types[*resource].name.clone().expect("a named type");
        if !matches!(resolve.types[*resource].kind, TypeDefKind::Resource) {
            continue;
        }
        writeln!(
            imports,
            "(import \"{SITE}\" \"[resource-drop]{name}\" (func $drop{n} (param i32)))\n\
             (import \"[export]{SITE}\" \"[resource-new]{name}\" (func $new{n} (param i32) (result i32)))"
        )
        .unwrap();
        writeln!(
            funcs,
            "(func (export \"{SITE}#[dtor]{name}\") (param i32) (call $drop{n} (local.get 0)))"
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
            "(import \"{SITE}\" \"{}\" (func $f{n} (param {})))",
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
            "(func (export \"{SITE}#{}\") (param {}) (result i32) (local $r i32)\n\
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

/// The probe, built once: its engine and its component.
fn probe() -> &'static (Engine, Component) {
    static PROBE_COMPONENT: OnceLock<(Engine, Component)> = OnceLock::new();
    PROBE_COMPONENT.get_or_init(|| {
        let mut resolve = Resolve::new();
        resolve
            .push_dir(api())
            .unwrap_or_else(|e| panic!("api/adapter does not resolve: {e:?}"));
        let package = resolve
            .push_str("probe.wit", PROBE)
            .expect("the probe's world");
        let world = resolve
            .select_world(&[package], Some("probe"))
            .expect("the probe world");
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
        (engine, component)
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
}

/// The probe's host: the site it asks, and the handles it made.
pub struct Host {
    site: Arc<dyn Site>,
    lie: Lie,
    table: ResourceTable,
}

fn handle<'a>(
    table: &'a mut ResourceTable,
    r: &Resource<imported::Identity>,
) -> wasmtime::Result<&'a mut Box<dyn Identity + Send>> {
    Ok(table.get_mut(&Resource::<Box<dyn Identity + Send>>::new_borrow(r.rep()))?)
}

impl Host {
    fn lied(&self) -> wasmtime::Result<()> {
        if matches!(self.lie, Lie::Trap) {
            return Err(wasmtime::format_err!("the probe's host traps"));
        }
        Ok(())
    }
}

fn got<T, U>(answer: Result<T, Outcome>, to: impl FnOnce(T) -> U) -> Result<U, w::Outcome> {
    answer.map(to).map_err(|o| cross::to::outcome(&o))
}

impl w::Host for Host {}

impl imported::Host for Host {
    fn realms(&mut self) -> wasmtime::Result<Vec<w::Realm>> {
        Ok(self
            .site
            .realms()
            .iter()
            .map(|r| cross::to::realm(*r))
            .collect())
    }
}

impl imported::HostIdentity for Host {
    fn open(
        &mut self,
        by: w::Actor,
        caller: w::Caller,
    ) -> wasmtime::Result<Result<Resource<imported::Identity>, w::Outcome>> {
        let caller = Caller::new(Box::leak(caller.into_boxed_str()));
        match self.site.identity(&cross::from::actor(by), caller) {
            Ok(h) => {
                let r = self.table.push(h)?;
                Ok(Ok(Resource::new_own(r.rep())))
            }
            Err(o) => Ok(Err(cross::to::outcome(&o))),
        }
    }

    fn take_reports(
        &mut self,
        h: Resource<imported::Identity>,
    ) -> wasmtime::Result<Vec<w::Report>> {
        self.lied()?;
        let reports = handle(&mut self.table, &h)?.take_reports();
        Ok(reports.iter().map(cross::to::report).collect())
    }

    fn me(
        &mut self,
        h: Resource<imported::Identity>,
    ) -> wasmtime::Result<Result<w::Account, w::Outcome>> {
        self.lied()?;
        if let Lie::Me(o) = &self.lie {
            return Ok(Err(cross::to::outcome(o)));
        }
        Ok(got(handle(&mut self.table, &h)?.me(), |a| {
            cross::to::account(&a)
        }))
    }

    fn standing(
        &mut self,
        h: Resource<imported::Identity>,
        who: w::AccountId,
    ) -> wasmtime::Result<Result<w::Standing, w::Outcome>> {
        self.lied()?;
        let who = tehas_ports::AccountId::new(who);
        Ok(got(
            handle(&mut self.table, &h)?.standing(&who),
            cross::to::standing,
        ))
    }

    fn account(
        &mut self,
        h: Resource<imported::Identity>,
        who: w::AccountId,
    ) -> wasmtime::Result<Result<w::Account, w::Outcome>> {
        self.lied()?;
        let who = tehas_ports::AccountId::new(who);
        Ok(got(handle(&mut self.table, &h)?.account(&who), |a| {
            cross::to::account(&a)
        }))
    }

    fn account_by_login(
        &mut self,
        h: Resource<imported::Identity>,
        login: w::Login,
    ) -> wasmtime::Result<Result<w::Account, w::Outcome>> {
        self.lied()?;
        let login = tehas_ports::Login::new(login);
        Ok(got(
            handle(&mut self.table, &h)?.account_by_login(&login),
            |a| cross::to::account(&a),
        ))
    }

    fn is_organisation(
        &mut self,
        h: Resource<imported::Identity>,
        name: w::Login,
    ) -> wasmtime::Result<Result<bool, w::Outcome>> {
        self.lied()?;
        let name = tehas_ports::Login::new(name);
        Ok(got(
            handle(&mut self.table, &h)?.is_organisation(&name),
            |b| b,
        ))
    }

    fn assignable(
        &mut self,
        h: Resource<imported::Identity>,
        who: w::AccountId,
    ) -> wasmtime::Result<Result<bool, w::Outcome>> {
        self.lied()?;
        let who = tehas_ports::AccountId::new(who);
        Ok(got(handle(&mut self.table, &h)?.assignable(&who), |b| b))
    }

    fn sign_in_link(
        &mut self,
        h: Resource<imported::Identity>,
        state: w::SignInState,
    ) -> wasmtime::Result<Result<w::WebLink, w::Outcome>> {
        self.lied()?;
        if let Lie::WebLink(text) = &self.lie {
            return Ok(Ok(text.clone()));
        }
        let state = tehas_ports::SignInState::new(state);
        Ok(got(
            handle(&mut self.table, &h)?.sign_in_link(&state),
            |l: WebLink| l.as_str().to_string(),
        ))
    }

    fn drop(&mut self, h: Resource<imported::Identity>) -> wasmtime::Result<()> {
        self.table
            .delete(Resource::<Box<dyn Identity + Send>>::new_own(h.rep()))?;
        Ok(())
    }
}

/// An adapter of one pass, through the probe, over `site`.
pub fn adapter(site: impl Site + 'static, lie: Lie) -> Adapter<Host> {
    let (engine, component) = probe();
    let mut linker = Linker::new(engine);
    bindings::Probe::add_to_linker::<_, HasSelf<_>>(&mut linker, |h| h).expect("the world links");
    let mut store = Store::new(
        engine,
        Host {
            site: Arc::new(site),
            lie,
            table: ResourceTable::new(),
        },
    );
    let instance = linker
        .instantiate(&mut store, component)
        .expect("the probe instantiates");
    Adapter::new(store, &instance).expect("the probe answers the world")
}
