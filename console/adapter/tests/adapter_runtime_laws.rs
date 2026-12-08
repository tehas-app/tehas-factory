//! The runtime laws of the adapter host (plugin spec 10.9, tehas-factory
//! #3339, review round 1): nothing of a component's run is unbounded. The
//! engine has epoch interruption on and a ticker advances it, so an export
//! that loops is cut at the deadline of its call and answers the ports'
//! timeout with nothing sent; the store's bounds cut what a component may
//! hold, so one that grows its memory past them is trapped and answered,
//! and its place comes back either way.
//!
//! The components these laws run are written here, from the world's own
//! WIT under `api/adapter`: a core module whose exports the world names,
//! every method of which traps save the ones a law asks to loop or grow,
//! wrapped into a component the way a component's own build does it.

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tehas_adapter::config::Config;
use tehas_adapter::host;
use tehas_adapter::peer::Peer;
use tehas_adapter_api::operator;
use tehas_adapter_api::sockets::Socket;
use tehas_ports::{self as p, Actor, At, Bound, Caller, Filter, Outcome, Scope, Site};
use wit_parser::abi::{AbiVariant, WasmType};
use wit_parser::{FunctionKind, Handle, Resolve, SizeAlign, Type, TypeDefKind, WorldId};

const C: Caller = Caller::new("test.runtime");

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A temporary directory of a case, removed when the case lets go of it;
/// the name stays short so a socket bound in it stays under the kernel's
/// path limit, however long the gate's TMPDIR is.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Temp {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The root a socket directory may sit under: the kernel gives a socket
/// path at most 107 bytes, and the name of the directory and of the
/// longest socket (fifteen bytes) leave room only under a short root. The
/// gate's TMPDIR can be longer than that, so where it is, the cases bind
/// under `/tmp`: a short fixed name, removed by the case as ever.
fn socket_root() -> PathBuf {
    let dir = std::env::temp_dir();
    if dir.as_os_str().len() + 40 < 107 {
        dir
    } else {
        PathBuf::from("/tmp")
    }
}

fn temp() -> Temp {
    let dir = socket_root().join(format!(
        "ah-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a temporary directory");
    Temp(dir)
}

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn own_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

fn secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The config of a host serving in `sock_dir`, with this very process
/// standing for the login user.
fn test_config(id: &str, sock_dir: &Path, component: PathBuf) -> Config {
    Config {
        id: id.to_string(),
        sock_dir: sock_dir.to_path_buf(),
        component,
        run: sock_dir.to_path_buf(),
        peer: Peer {
            login_uid: own_uid(),
            login_name: "tehas-user".to_string(),
            group: format!("tehas-{id}"),
            group_gid: fs::metadata(sock_dir)
                .expect("the socket directory answers")
                .gid(),
        },
        group_text: String::new(),
    }
}

fn runtime(cfg: &Config) -> Arc<host::Runtime> {
    Arc::new(host::Runtime::open(&cfg.component, "adapter", &cfg.id).expect("the engine starts"))
}

/// The port's timeout with nothing sent: what a cut call answers.
const TIMEOUT: Outcome = Outcome::Unavailable {
    why: p::Passing::Timeout,
    sent: p::Sent::No,
};

// The fixture: the world's own WIT makes the component; each kind says
// how `[method]tickets.list` behaves. The other methods trap, so only a
// law's own export runs.
enum Kind {
    /// The export loops: only the epoch can end the call.
    Loop,
    /// The export grows its memory past the store's bound: the limiter
    /// ends the call, and the answer is the adapter's own fault.
    Grow,
}

fn dir(path: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn wasm_type(t: WasmType) -> &'static str {
    match t {
        WasmType::I32 | WasmType::Pointer | WasmType::Length => "i32",
        WasmType::I64 | WasmType::PointerOrI64 => "i64",
        WasmType::F32 => "f32",
        WasmType::F64 => "f64",
    }
}

/// Whether the answer is an `own` handle, alone (false) or as a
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

/// The name of the resource whose own handle the answer carries, alone
/// or as a `result`'s value: the maker calls that resource's `new`.
fn resource_name(resolve: &Resolve, ty: &Type) -> Option<String> {
    let Type::Id(id) = ty else { return None };
    let name = |id| resolve.types[id].name.clone();
    match &resolve.types[*id].kind {
        TypeDefKind::Handle(Handle::Own(id)) => name(*id),
        TypeDefKind::Result(r) => r.ok.as_ref().and_then(|ok| resource_name(resolve, ok)),
        TypeDefKind::Type(inner) => resource_name(resolve, inner),
        _ => None,
    }
}

/// The core module of the fixture: one export per function the site
/// interface holds, its types the world's own, and a bump allocator for
/// the answers. `realms` and the site's plain answers are zeroed memory,
/// which reads as the empty list or string; the resource makers answer an
/// own handle; `list` runs as `kind` asks; every other method traps.
fn module(resolve: &Resolve, kind: &Kind) -> String {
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
    let mut funcs = String::new();
    let mut imports = String::new();
    for (_, resource) in iface.types.iter() {
        let name = resolve.types[*resource].name.clone().expect("a named type");
        if !matches!(resolve.types[*resource].kind, TypeDefKind::Resource) {
            continue;
        }
        writeln!(
            funcs,
            "(func (export \"{site_name}#[dtor]{name}\") (param i32))"
        )
        .unwrap();
        writeln!(
            imports,
            "(import \"[export]{site_name}\" \"[resource-new]{name}\"\n\
             \x20 (func $new_{name} (param i32) (result i32)))"
        )
        .unwrap();
    }
    for (_, f) in iface.functions.iter() {
        let export = resolve.wasm_signature(AbiVariant::GuestExport, f);
        let params: Vec<&str> = export.params.iter().map(|t| wasm_type(*t)).collect();
        let params = params.join(" ");
        let makes_a_handle = matches!(
            f.kind,
            FunctionKind::Static(_) | FunctionKind::Constructor(_)
        );
        let is_method = f.name.starts_with("[method]") || f.name.starts_with("[constructor]");
        if f.name == "realms" {
            // The one realm the fixture serves: a host that answers no
            // realm is treated as down by the caller, and every law
            // begins by opening a handle.
            writeln!(
                funcs,
                "(func (export \"{site_name}#realms\") (result i32) (local $r i32) (local $b i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const 8)))\n\
                 \x20 (local.set $b (call $alloc (i32.const 4)))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const 8))\n\
                 \x20 (memory.fill (local.get $b) (i32.const 0) (i32.const 4))\n\
                 \x20 (i32.store (local.get $r) (local.get $b))\n\
                 \x20 (i32.store offset=4 (local.get $r) (i32.const 1))\n\
                 \x20 (local.get $r))"
            )
            .unwrap();
            continue;
        }
        if !makes_a_handle && !is_method {
            // The site's own answers: zeroed memory, which reads as the
            // empty list or string of nothing.
            let size = sizes
                .size(f.result.as_ref().expect("an answer"))
                .size_wasm32();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        if makes_a_handle {
            // The resource maker: the ok tag and a handle born of the
            // resource's own `new`, the same count of one for each; the
            // host passes it back unopened, opaque.
            let ty = f.result.as_ref().expect("an answer");
            let size = sizes.size(ty).size_wasm32();
            let (in_result, err) = owned(resolve, ty).expect("a maker answers a handle");
            assert!(in_result, "{} answers a handle in a result", f.name);
            let resource = resource_name(resolve, ty).expect("the handle's resource");
            let offset = sizes
                .payload_offset(wit_parser::Int::U8, [Some(&Type::U32), Some(&err)])
                .size_wasm32();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (i32.store offset={offset} (local.get $r) (call $new_{resource} (i32.const 1)))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        // The methods: the law's own export runs, every other traps.
        if f.name == "[method]tickets.list" {
            match kind {
                Kind::Loop => writeln!(
                    funcs,
                    "(func (export \"{site_name}#{}\") (param {params}) (result i32) \
                     (loop $l (br $l)) unreachable)",
                    f.name,
                )
                .unwrap(),
                Kind::Grow => writeln!(
                    funcs,
                    "(func (export \"{site_name}#{}\") (param {params}) (result i32)\n\
                     \x20 (drop (memory.grow (i32.const 65536)))\n\
                     \x20 unreachable)",
                    f.name,
                )
                .unwrap(),
            }
            continue;
        }
        writeln!(
            funcs,
            "(func (export \"{site_name}#{}\") (param {params}) (result i32) unreachable)",
            f.name,
        )
        .unwrap();
    }
    format!(
        "(module\n\
         {imports}\n\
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

/// The bytes of the fixture component of `kind`: the core module above,
/// with the world's types around it, as a component's own build wraps it.
fn component(kind: Kind) -> Vec<u8> {
    let mut resolve = Resolve::new();
    let (package, _) = resolve
        .push_dir(dir("../../api/adapter"))
        .expect("api/adapter resolves");
    let world: WorldId = resolve
        .select_world(&[package], Some("adapter"))
        .expect("the adapter world");
    let wat = module(&resolve, &kind);
    let mut core = wat::parse_str(&wat).unwrap_or_else(|e| panic!("{e}\n{wat}"));
    wit_component::embed_component_metadata(
        &mut core,
        &resolve,
        world,
        wit_component::StringEncoding::UTF8,
        false,
    )
    .expect("the world embeds");
    wit_component::ComponentEncoder::default()
        .module(&core)
        .expect("the module reads")
        .validate(true)
        .encode()
        .unwrap_or_else(|e| panic!("the fixture does not encode: {e:?}\n{wat}"))
}

fn bound(n: u32) -> Bound {
    Bound::new(n).expect("a bound")
}

// The laws.

#[test]
fn a_looping_export_is_cut_at_its_deadline_and_answered_as_timeout() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Loop)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch);
    // A view of two seconds: the list enters before it and the epoch
    // cuts it there, so the answer is the ports' timeout, unsent.
    let view = site.until(At::new(secs() + 2));
    let mut h = view
        .tickets(&full(), C)
        .expect("the handle opens before the deadline");
    let at = Instant::now();
    let got = h.list(&Filter::default(), bound(4));
    let took = at.elapsed();
    assert_eq!(got.err(), Some(TIMEOUT), "the cut call answers the timeout");
    assert!(
        took < Duration::from_secs(5),
        "the loop ran to its deadline and no further: {took:?}"
    );
    // The place it held came back with it: the next connection opens a
    // handle and is served.
    drop(h);
    drop(site);
    let next = operator::site_at(&sock, Socket::Dispatch);
    assert!(
        next.tickets(&full(), C).is_ok(),
        "a further connection is served after the cut"
    );
}

#[test]
fn after_eight_looping_calls_all_eight_places_come_back_and_a_ninth_is_served() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Loop)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let eight: Vec<_> = (0..host::MAX_LIVE)
        .map(|_| {
            let sock = sock.0.clone();
            std::thread::spawn(move || {
                let site = operator::site_at(&sock, Socket::Dispatch);
                let view = site.until(At::new(secs() + 2));
                let mut h = view
                    .tickets(&full(), C)
                    .expect("the handle opens before the deadline");
                assert_eq!(h.list(&Filter::default(), bound(4)).err(), Some(TIMEOUT));
            })
        })
        .collect();
    for thread in eight {
        thread.join().expect("every looping call came back cut");
    }
    // All eight held a place while they ran; each came back with its
    // cut. The place frees when the connection's thread ends, a moment
    // after the caller let go of it, so wait it out to a bound the host
    // itself never crosses.
    let mut served = false;
    let mut last = None;
    for _ in 0..100 {
        let ninth = operator::site_at(&sock, Socket::Dispatch);
        match ninth.tickets(&full(), C) {
            Ok(_) => {
                served = true;
                break;
            }
            Err(o) => last = Some(o),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(served, "the ninth call finds its places free: {last:?}");
    let ninth = operator::site_at(&sock, Socket::Dispatch);
    assert!(!ninth.realms().is_empty(), "the realm the fixture serves");
}

#[test]
fn a_component_past_its_memory_bound_is_answered_and_frees_its_place() {
    let sock = temp();
    fs::write(sock.join("adapter.wasm"), component(Kind::Grow)).expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let rt = runtime(&cfg);
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch);
    let mut h = site.tickets(&full(), C).expect("the handle opens");
    let got = h.list(&Filter::default(), bound(4));
    assert!(
        matches!(
            got.as_ref().err(),
            Some(Outcome::Unavailable {
                why: p::Passing::Server,
                ..
            })
        ),
        "the grow past the bound answers the adapter's own fault: {got:?}"
    );
    drop(h);
    drop(site);
    let next = operator::site_at(&sock, Socket::Dispatch);
    assert!(
        next.tickets(&full(), C).is_ok(),
        "the place of the trapped call came back"
    );
}
