//! The fixture the adapter host's runtime laws run on: a component of
//! the world's own WIT under `api/adapter` whose exports the laws ask to
//! loop, grow, answer or trap, the plain component the neutral host's
//! laws load, made from the same WIT by the same hand and none of the
//! adapter's own, and the short-named temporary directories the sockets
//! of a served host bind in.

use std::fmt::Write as _;
use std::fs;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tehas_adapter::config::Config;
use tehas_adapter::host;
use tehas_adapter::peer::Peer;
use tehas_adapter_api::bindings::tehas::adapter::{
    blobs as wb, http as wh, log as wl, outcome as w,
};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::Adapter;
use tehas_ports::{self as p, Actor, At, Bound, Caller, Scope};
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};
use wit_parser::abi::{AbiVariant, WasmType};
use wit_parser::{FunctionKind, Handle, Resolve, SizeAlign, Type, TypeDefKind, WorldId, WorldItem};

pub const C: Caller = Caller::new("test.runtime");

/// The address the fixture's remote text sits at, past the second page
/// of the module's memory so the bump allocator never reaches it.
const DATA: i32 = 100_000;

/// What the asking kinds' one request names, as a granted origin and a
/// route of the call would: the origin's id, the method and the path,
/// the three strings back to back at [`ASKED_AT`].
pub const ASKED: (&str, &str, &str) = ("up", "GET", "/items");
/// Where the asking request's strings sit, past the remote text.
const ASKED_AT: i32 = DATA + 1024;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A temporary directory of a case, removed when the case lets go of it:
/// the gate runs the workspace's tests in a TMPDIR that must be left empty.
/// The name stays as short as the counter and the pid allow: a case that
/// binds sockets puts them directly in it, and the kernel gives a socket
/// path at most 107 bytes, however long the gate's TMPDIR is.
pub struct Temp(pub PathBuf);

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

pub fn temp() -> Temp {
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

pub fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

pub fn own_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

pub fn secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// The config of a host serving in `sock_dir`, with this very process
/// standing for the login user and the socket directory's own group
/// standing for the instance's.
pub fn test_config(id: &str, sock_dir: &Path, component: PathBuf) -> Config {
    Config {
        id: id.to_string(),
        sock_dir: sock_dir.to_path_buf(),
        component,
        run: sock_dir.to_path_buf(),
        peer: Peer::Login {
            login_uid: own_uid(),
            login_name: "tehas-user".to_string(),
            group: format!("tehas-{id}"),
            group_gid: fs::metadata(sock_dir)
                .expect("the socket directory answers")
                .gid(),
        },
        group_text: String::new(),
        repo: None,
        upstream: None,
        settings_row: false,
        agent: None,
    }
}

pub fn runtime(cfg: &Config) -> Arc<host::Runtime> {
    runtime_hosts(cfg, &[])
}

/// As [`runtime`], with the hosts the served site names: a remote crosses
/// only a URL whose host is one of them. The laws' own route file and
/// release stand in for the installed ones: the release's shipped words
/// name the shipped component and its shipped table, and a fixture
/// component is neither, so the host opens on the same production path
/// with the laws' words, as the host's own laws do.
pub fn runtime_hosts(cfg: &Config, site_hosts: &[&str]) -> Arc<host::Runtime> {
    let hosts: Vec<String> = site_hosts.iter().map(|h| (*h).to_string()).collect();
    let dir = cfg.component.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir.join("dist")).expect("the dist directory");
    fs::write(dir.join("dist/routes.json"), LAWS_TABLE).expect("the routes file goes");
    let bytes = fs::read(&cfg.component).unwrap_or_default();
    let (pin, defaults) = laws_release(&bytes);
    // A table that binds the instance's word asks the host for its
    // repository: the served laws are not laws of that setting, so the
    // fixture stands at a repository where its config names none.
    let repository = cfg.repo.as_deref().unwrap_or("acme/widgets");
    Arc::new(
        host::Runtime::open(
            &cfg.component,
            &cfg.id,
            &hosts,
            Some(repository),
            &host::Release {
                pin: &pin,
                defaults: &defaults,
            },
        )
        .expect("the engine starts"),
    )
}

/// The text of `api/adapter/component.pin`, and the bytes of
/// `api/plugins-default`: the release the laws rewrite.
const COMPONENT_PIN: &str = include_str!("../../../../api/adapter/component.pin");
const DEFAULT_ENTRIES: &[u8] = include_bytes!("../../../../api/plugins-default");

/// The laws' list of operations, the fixture that stands for the entry's
/// documents.
const LAWS_OPS: &[u8] = include_bytes!("../fixtures/laws-operations.json");

/// The route table installed beside the fixture component: one read of
/// the instance's repository under the laws' reach, of an operation the
/// laws' list names, and no port method of its own.
const LAWS_TABLE: &str = include_str!("../fixtures/laws-table.json");

/// The reach the laws' entry holds: the one root of the one origin, on
/// the instance's repository.
const LAWS_REACH: &str = include_str!("../fixtures/laws-reach.json");

/// The runtime of the laws that install their own route table and their
/// own reach, as [`runtime_hosts`] does for the laws' fixture files: the
/// installed `dist/routes.json` is `table`, the release is rewritten to
/// its hash and to the reach `reach`, and the production `open` answers
/// with the runtime or its reason, so a law reads the hold of a table
/// and a reach it chose, not the fixture's.
pub fn runtime_words(cfg: &Config, table: &str, reach: &str) -> Result<Arc<host::Runtime>, String> {
    let dir = cfg.component.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir.join("dist")).expect("the dist directory");
    fs::write(dir.join("dist/routes.json"), table).expect("the routes file goes");
    let bytes = fs::read(&cfg.component).unwrap_or_default();
    let (pin, defaults) = laws_release_words(&bytes, table, reach);
    // The laws' table binds the instance's word, as the carrier's does.
    let repository = cfg.repo.as_deref().unwrap_or("acme/widgets");
    host::Runtime::open(
        &cfg.component,
        &cfg.id,
        &[],
        Some(repository),
        &host::Release {
            pin: &pin,
            defaults: &defaults,
        },
    )
    .map(Arc::new)
}

/// The pin and default entries rewritten to the laws' installed files:
/// the pin's component sha and the entry's wasm hash become the
/// component's own, the entry's routes hash that of the installed file,
/// and the entry gains the label, the origins, the reach and the
/// operations a default adapter's entry must hold. As the host's own
/// `laws_release` writes them, read here because the entry's fields are
/// the production `open`'s subject.
fn laws_release(wasm: &[u8]) -> (String, Vec<u8>) {
    laws_release_words(wasm, LAWS_TABLE, LAWS_REACH)
}

/// As [`laws_release`], on the table and reach a law names: the routes
/// hash and the entry's reach are the law's own words.
fn laws_release_words(wasm: &[u8], table: &str, reach: &str) -> (String, Vec<u8>) {
    use tehas_core::features::AdapterPin;
    let real = AdapterPin::parse(COMPONENT_PIN).expect("the pin reads");
    let sha = tehas_core::sum::sha256_hex(wasm);
    let routes = tehas_core::sum::sha256_hex(table.as_bytes());
    let pin = COMPONENT_PIN.replace(real.component.as_str(), &sha);
    let mut all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    let entry = all["entries"][0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    entry["routes_sha256"] = serde_json::json!(routes);
    entry["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(&sha);
    entry.insert("label".to_string(), serde_json::json!("adapter"));
    entry.insert(
        "operations".to_string(),
        serde_json::from_str(&laws_ops()).expect("the laws' list is JSON"),
    );
    entry.insert(
        "origins".to_string(),
        serde_json::json!([{"id": "api", "host": "api.example.com", "credential": true}]),
    );
    entry["git_root"] = serde_json::Value::Null;
    entry.insert(
        "reach".to_string(),
        serde_json::from_str(reach).expect("the reach reads"),
    );
    (pin, all.to_string().into_bytes())
}

/// The laws' whole list as text, each operation by the sha256 the list
/// gives it: the documents the entry holds, read whole by whoever needs
/// it as a value.
fn laws_ops() -> String {
    let all: serde_json::Value = serde_json::from_slice(LAWS_OPS).expect("the laws' list reads");
    let mut map = serde_json::Map::new();
    for op in all["operations"]
        .as_array()
        .expect("the list of operations")
    {
        let name = op["name"].as_str().expect("an operation names itself");
        map.insert(name.to_string(), op["sha256"].clone());
    }
    serde_json::Value::Object(map).to_string()
}

/// As [`laws_release`], with the one entry named `plugin`: the naming
/// law's release, where the default adapter's name travels with the
/// entry and with nothing else beside it.
pub fn release_named(wasm: &[u8], plugin: &str) -> (String, Vec<u8>) {
    let (pin, bytes) = laws_release(wasm);
    let mut all: serde_json::Value =
        serde_json::from_slice(&bytes).expect("the rewritten entries are JSON");
    all["entries"][0]["plugin"] = serde_json::json!(plugin);
    (pin, all.to_string().into_bytes())
}

/// The plugin name the release's default entries give the default
/// adapter, read from the file and named by nothing else.
pub fn default_name() -> String {
    let all: serde_json::Value =
        serde_json::from_slice(DEFAULT_ENTRIES).expect("the default entries are JSON");
    all["entries"][0]["plugin"]
        .as_str()
        .expect("the entry names its plugin")
        .to_string()
}

pub fn bound(n: u32) -> Bound {
    Bound::new(n).expect("a bound")
}

/// The ports' timeout with nothing sent: what a cut call answers.
pub const TIMEOUT: p::Outcome = p::Outcome::Unavailable {
    why: p::Passing::Timeout,
    sent: p::Sent::No,
};

/// The same timeout where the gate had made a request in the call.
pub const TIMEOUT_MAYBE: p::Outcome = p::Outcome::Unavailable {
    why: p::Passing::Timeout,
    sent: p::Sent::Maybe,
};

// The fixture: the world's own WIT makes the component; each kind says
// how the exports of the law's own subject behave. The other methods
// trap, so only a law's own export runs.
#[derive(Clone)]
pub enum Kind {
    /// `[method]tickets.list` loops: only the epoch can end the call.
    Loop,
    /// `[method]tickets.list` grows the instance's memories past the
    /// bound summed over all of them: the limiter refuses the second
    /// growth, and the export traps where it asked.
    Grow,
    /// The named export loops: `open` the tickets maker, `mark-name` the
    /// site's, `propose` the write's, `dtor` the tickets destructor, `cite`
    /// the tickets cite.
    LoopIn(&'static str),
    /// `[method]code-host.remote` answers this text.
    Remote(&'static str),
    /// The asking kinds: `[method]tickets.list` asks the host's `http`
    /// once and then loops, `[method]tickets.count` asks once and answers
    /// the count `0`, and `[method]tickets.what-is` loops without asking.
    Ask,
    /// The site's `realms` loops: only the bound of the making ends it.
    Boot,
    /// As [`Kind::Grow`], and `[static]board.open` loops too: one host
    /// for both.
    GrowBoard,
    /// The sink kind: each road that streams a file,
    /// `[method]blueprints.fetch`, `[method]code-host.download` and
    /// `[method]code-host.archive`, asks the host's `http` once, as
    /// [`Kind::Ask`] does, and answers the empty outbound for the host
    /// to send (tehas-app/tehas-factory#5588).
    Sink,
    /// The freeing kind: the tickets destructor counts each handle it
    /// frees, and `[method]tickets.count` answers that count, one digit.
    Freed,
    /// The paging kind: `[method]tickets.list` asks the host's `http`
    /// again and again, whatever it answers, until the epoch cuts it.
    Pages,
    /// The persisted kind: `[method]tickets.what-is` and
    /// `[method]tickets.count` each ask the host's `http` one request of
    /// the persisted operation named here, a POST on the origin `api` to
    /// [`PERSISTED`] of its name and no variable of the adapter's own, and
    /// answer zeroed memory.
    Persisted(&'static str),
    /// The graphql kind: every method of a handle that answers asks the
    /// host's `http` one request of the persisted operation named here, a
    /// POST on the origin `api` to [`GRAPHQL`], as the GitHub adapter
    /// asks it, and answers zeroed memory.
    Graphql(&'static str),
    /// The rest kind: every method of a handle that answers asks the
    /// host's `http` one request on the origin `api` of the method and
    /// path template named here, with these args, and answers zeroed
    /// memory.
    Rest {
        method: String,
        path: String,
        args: &'static [(&'static str, &'static str)],
    },
    /// The board left to the host: `[static]board.open` answers
    /// `refused(unsupported)`, and `[method]tickets.ticket` answers ticket
    /// #7 whatever was asked, its link [`LEFT_LINK`] and the rest zeroed.
    /// Every other read traps, so a join that reads a blueprint fails.
    LeftBoard,
    /// The plain kind, of the fixture that is not the GitHub adapter's:
    /// `[method]tickets.cite` answers [`PLAIN_ANSWER`], a lone text, and
    /// every other answer is the site's plain one. It asks nothing, so
    /// no request shape of the GitHub adapter's and no word of its names
    /// stands in the component's bytes.
    Plain,
    /// The naming kind: the site's `configure-instance` records the words
    /// it is given into the module's own memory, `[static]tickets.open`
    /// records the opening of a handle, and `mark-name` answers what was
    /// recorded in order, so a law reads the namings and their order
    /// against the first handle. A world that does not name the export
    /// yet gets the same recording export written for it: extra exports
    /// are the one thing a component may always carry.
    Names,
    /// The kind that says a limit is used up: `credential.mint` asks the
    /// `GET` row of the path template named here, reads nothing of the
    /// answer, and ends `spent` until [`SPENT_UNTIL`].
    Spent(String),
}

/// The second [`Kind::Spent`] says its limit ends at, whatever the answer
/// said.
pub const SPENT_UNTIL: i64 = 7;

/// The words the naming's world adds, as `api/adapter/adapter.wit` holds
/// them once the site gained the naming: each stands in its file once,
/// and [`component_built_before`] takes each whole out.
const NAMING_RECORD: &str = concat!(
    "  /// What the host says of the one project this component serves. The\n",
    "  /// component builds its web words from these: the cite of an item, its\n",
    "  /// page, the page that files a ticket, the files a text links to on the\n",
    "  /// site's own store, and the meter. It holds them as the host gives\n",
    "  /// them, and reads no word of its own into one.\n",
    "  record instance-words {\n",
    "    /// The repository's owner, as the host spells it.\n",
    "    owner: string,\n",
    "    /// The repository's name, as the host spells it.\n",
    "    name: string,\n",
    "  }\n",
    "\n",
);

/// The naming function's words, doc comment and all, as the site holds
/// them once the site gained the naming.
const NAMING_FUNC: &str = concat!(
    "  /// The words of the one project this copy serves, named by the host\n",
    "  /// before the first handle opens. A host that names none keeps every\n",
    "  /// web word of the site answering unwired: an empty cite, no link,\n",
    "  /// the reserved new ticket link, no file named in a text, and no row\n",
    "  /// in the meter. A host names the project once; what it names a\n",
    "  /// second time changes nothing, and the words are held as it gives\n",
    "  /// them.\n",
    "  configure-instance: func(words: instance-words);\n",
    "\n",
);

/// The naming's use of the record, as the site's use list spells it.
const NAMING_USE: &str = "instance-words, ";

/// Where the naming kind counts its recorded bytes, and where those
/// bytes lie: past the counter's word and its room, clear of the bump
/// allocator, which reaches here only with a hundred pages of answers.
const NAMING_COUNT: i32 = DATA;
const NAMING_LOG: i32 = DATA + 64;

/// The link of the ticket the board left to the host reads.
pub const LEFT_LINK: &str = "https://x.test/7";

/// The case of `name` among a variant's cases or an enum's.
fn case(resolve: &Resolve, ty: &Type, name: &str) -> (usize, Vec<Option<Type>>) {
    let Type::Id(id) = ty else {
        panic!("a variant or an enum");
    };
    let cases: Vec<(String, Option<Type>)> = match &resolve.types[*id].kind {
        TypeDefKind::Variant(v) => v.cases.iter().map(|c| (c.name.clone(), c.ty)).collect(),
        TypeDefKind::Enum(e) => e.cases.iter().map(|c| (c.name.clone(), None)).collect(),
        TypeDefKind::Type(inner) => return case(resolve, inner, name),
        _ => panic!("a variant or an enum"),
    };
    let at = cases.iter().position(|(n, _)| n == name).expect("the case");
    (at, cases.into_iter().map(|(_, t)| t).collect())
}

/// The offset of a record's field `name`, and its type.
fn field(resolve: &Resolve, sizes: &SizeAlign, ty: &Type, name: &str) -> (usize, Type) {
    let Type::Id(id) = ty else {
        panic!("a record");
    };
    let r = match &resolve.types[*id].kind {
        TypeDefKind::Record(r) => r,
        TypeDefKind::Type(inner) => return field(resolve, sizes, inner, name),
        _ => panic!("a record"),
    };
    let offsets = sizes.field_offsets(r.fields.iter().map(|f| &f.ty));
    let at = r
        .fields
        .iter()
        .position(|f| f.name == name)
        .expect("the field");
    (offsets[at].0.size_wasm32(), r.fields[at].ty)
}

/// A `result`'s ok and err types, and the offset of its payload.
fn result_of(resolve: &Resolve, sizes: &SizeAlign, ty: &Type) -> (Type, Type, usize) {
    let Type::Id(id) = ty else {
        panic!("a result");
    };
    let TypeDefKind::Result(r) = &resolve.types[*id].kind else {
        panic!("a result");
    };
    let (ok, err) = (r.ok.expect("an ok"), r.err.expect("an err"));
    let at = sizes.payload_offset(wit_parser::Int::U8, [Some(&ok), Some(&err)]);
    (ok, err, at.size_wasm32())
}

/// The export of the board left to the host, for `f`, or None for an
/// export it leaves as any kind does.
fn left_board(resolve: &Resolve, sizes: &SizeAlign, f: &wit_parser::Function) -> Option<String> {
    if !matches!(
        f.name.as_str(),
        "[static]board.open" | "[method]tickets.ticket"
    ) {
        return None;
    }
    let ty = f.result.as_ref()?;
    let size = sizes.size(ty).size_wasm32();
    let (ok, err, payload) = result_of(resolve, sizes, ty);
    let body = match f.name.as_str() {
        "[static]board.open" => {
            let (refused, cases) = case(resolve, &err, "refused");
            let why = sizes.payload_offset(wit_parser::Int::U8, cases.iter().map(Option::as_ref));
            let refusal = cases[refused].expect("refused names its refusal");
            let (unsupported, _) = case(resolve, &refusal, "unsupported");
            format!(
                "(i32.store8 (local.get $r) (i32.const 1))\n\
                 (i32.store8 offset={payload} (local.get $r) (i32.const {refused}))\n\
                 (i32.store8 offset={} (local.get $r) (i32.const {unsupported}))",
                payload + why.size_wasm32()
            )
        }
        "[method]tickets.ticket" => {
            let (digest, digest_ty) = field(resolve, sizes, &ok, "digest");
            let (key, key_ty) = field(resolve, sizes, &digest_ty, "key");
            let (link, _) = field(resolve, sizes, &digest_ty, "link");
            let (number, cases) = case(resolve, &key_ty, "number");
            assert_eq!(number, 0, "a zeroed key is a number");
            let text = sizes.payload_offset(wit_parser::Int::U8, cases.iter().map(Option::as_ref));
            let key = payload + digest + key + text.size_wasm32();
            let link = payload + digest + link;
            format!(
                "(i32.store offset={key} (local.get $r) (i32.const {DATA}))\n\
                 (i32.store offset={} (local.get $r) (i32.const 1))\n\
                 (i32.store offset={link} (local.get $r) (i32.const {}))\n\
                 (i32.store offset={} (local.get $r) (i32.const {}))",
                key + 4,
                DATA + 1,
                link + 4,
                LEFT_LINK.len(),
            )
        }
        _ => return None,
    };
    Some(format!(
        "(local.set $r (call $alloc (i32.const {size})))\n\
         (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
         {body}\n\
         (local.get $r)"
    ))
}

/// The path the persisted kind's request is a POST to.
pub const PERSISTED: &str = "/api/query";

/// The path the graphql kind's request is a POST to: the GitHub
/// adapter's endpoint.
pub const GRAPHQL: &str = "/graphql";

/// The name the plain component carries in a custom section of the
/// component: its own name, an entry's plugin named by no word of it.
pub const PLAIN_NAME: &str = "plain-site";

/// The word the plain component's cite answers: the marker a law reads
/// back to see the component answering as itself.
pub const PLAIN_ANSWER: &str = "plain-answer";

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

/// The size of a `result`'s answer and the offsets of a string value's
/// pointer and length, past the tag: the value must be a string type, as
/// `git-remote` is.
fn string_result(resolve: &Resolve, sizes: &SizeAlign, ty: &Type) -> (usize, usize, usize) {
    let Type::Id(id) = ty else {
        panic!("the remote answer is a result");
    };
    let TypeDefKind::Result(r) = &resolve.types[*id].kind else {
        panic!("the remote answer is a result");
    };
    let ok = r.ok.expect("a value");
    let err = r.err.unwrap_or(Type::Bool);
    let offset = sizes
        .payload_offset(wit_parser::Int::U8, [Some(&ok), Some(&err)])
        .size_wasm32();
    (sizes.size(ty).size_wasm32(), offset, offset + 4)
}

/// The text as the WebAssembly text holds it.
fn wat_quote(text: &str) -> String {
    let mut out = String::from("\"");
    for b in text.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            _ => out.push(char::from(b)),
        }
    }
    out.push('"');
    out
}

/// The world's `http.request` as an export calls it: the name of its
/// interface, the count of its flat arguments (the outbound and the
/// return pointer last), and the size of the answer the host lowers into
/// that pointer.
fn http_request(resolve: &Resolve, sizes: &SizeAlign) -> (String, usize, usize) {
    let http = resolve
        .interfaces
        .iter()
        .find(|(_, i)| i.name.as_deref() == Some("http"))
        .map(|(id, _)| id)
        .expect("the world has an http");
    let iface = &resolve.interfaces[http];
    let f = iface
        .functions
        .values()
        .find(|f| f.name == "request")
        .expect("http holds request");
    let name = resolve.id_of(http).expect("http's name");
    let export = resolve.wasm_signature(AbiVariant::GuestImport, f);
    let anssize = sizes
        .size(f.result.as_ref().expect("an answer"))
        .size_wasm32();
    (name, export.params.len(), anssize)
}

/// The flat arguments of the asking request: the outbound's origin,
/// method and path as [`ASKED`] names them, its lists empty and no body,
/// and the answer's place in `$a`, last.
fn asked_args(params: usize) -> String {
    // The outbound lowers flat: three strings and three lists of two
    // words each, the body's case and its two words, then the pointer.
    assert_eq!(
        params, 16,
        "the outbound lowers flat, as these laws write it"
    );
    let (origin, method, path) = ASKED;
    let mut at = ASKED_AT;
    let mut args = Vec::new();
    for text in [origin, method, path] {
        args.push(format!("(i32.const {at}) (i32.const {})", text.len()));
        at += i32::try_from(text.len()).expect("a short text");
    }
    args.extend((0..9).map(|_| "(i32.const 0)".to_string()));
    args.push("(local.get $a)".to_string());
    args.join(" ")
}

/// The body of the persisted kind's request of operation `op`: its name
/// and no variable of the adapter's own.
pub fn persisted_body(op: &str) -> String {
    format!("{{\"operation\":\"{op}\",\"variables\":{{}}}}")
}

/// The flat arguments of the persisted kind's request: the origin `api`,
/// `POST` and `path`, back to back at [`ASKED_AT`], its lists empty, and
/// the body of `len` bytes after them; the answer's place in `$a`, last.
fn persisted_args(params: usize, path: &str, len: usize) -> String {
    assert_eq!(
        params, 16,
        "the outbound lowers flat, as these laws write it"
    );
    let mut at = ASKED_AT;
    let mut args = Vec::new();
    for text in ["api", "POST", path] {
        args.push(format!("(i32.const {at}) (i32.const {})", text.len()));
        at += i32::try_from(text.len()).expect("a short text");
    }
    args.extend((0..6).map(|_| "(i32.const 0)".to_string()));
    args.push(format!("(i32.const 1) (i32.const {at}) (i32.const {len})"));
    args.push("(local.get $a)".to_string());
    args.join(" ")
}

/// Where the rest kind's list of args sits: each a key and a value, four
/// words, pointing into its texts at [`ASKED_AT`].
const ARGS_AT: i32 = ASKED_AT + 512;

/// The rest kind's request: the stores that lay its args out at
/// [`ARGS_AT`], and its flat arguments, the origin `api`, `method` and
/// `path` and the args, its query and headers empty and no body, the
/// answer's place in `$a`, last.
fn rest_args(params: usize, method: &str, path: &str, pairs: &[(&str, &str)]) -> (String, String) {
    assert_eq!(
        params, 16,
        "the outbound lowers flat, as these laws write it"
    );
    let len = |s: &str| i32::try_from(s.len()).expect("a short text");
    let mut at = ASKED_AT;
    let mut args = Vec::new();
    for text in ["api", method, path] {
        args.push(format!("(i32.const {at}) (i32.const {})", len(text)));
        at += len(text);
    }
    let mut stores = String::new();
    let mut slot = ARGS_AT;
    for (k, v) in pairs {
        for text in [k, v] {
            writeln!(
                stores,
                "\x20 (i32.store (i32.const {slot}) (i32.const {at}))\n\
                 \x20 (i32.store (i32.const {}) (i32.const {}))",
                slot + 4,
                len(text)
            )
            .unwrap();
            slot += 8;
            at += len(text);
        }
    }
    args.push(format!("(i32.const {ARGS_AT}) (i32.const {})", pairs.len()));
    args.extend((0..7).map(|_| "(i32.const 0)".to_string()));
    args.push("(local.get $a)".to_string());
    (stores, args.join(" "))
}

/// The recording export of the naming kind, the words of one repository
/// lowered as four i32s: each naming joins the log with `owner/name;`,
/// the count of logged bytes held at [`NAMING_COUNT`]. The words cross as
/// texts the host wrote into the instance's own memory, which the copy
/// copies whole behind the `N` that marks the naming.
fn naming_export(site_name: &str, params: &str) -> String {
    format!(
        "(func (export \"{site_name}#configure-instance\") (param {params}) (local $c i32)\n\
         \x20 (local.set $c (i32.load (i32.const {NAMING_COUNT})))\n\
         \x20 (i32.store8 (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (i32.const 78))\n\
         \x20 (local.set $c (i32.add (local.get $c) (i32.const 1)))\n\
         \x20 (memory.copy (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (local.get 0) (local.get 1))\n\
         \x20 (local.set $c (i32.add (local.get $c) (local.get 1)))\n\
         \x20 (i32.store8 (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (i32.const 47))\n\
         \x20 (local.set $c (i32.add (local.get $c) (i32.const 1)))\n\
         \x20 (memory.copy (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (local.get 2) (local.get 3))\n\
         \x20 (local.set $c (i32.add (local.get $c) (local.get 3)))\n\
         \x20 (i32.store8 (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (i32.const 59))\n\
         \x20 (local.set $c (i32.add (local.get $c) (i32.const 1)))\n\
         \x20 (i32.store (i32.const {NAMING_COUNT}) (local.get $c)))"
    )
}

/// The credential interface `world` exports, each function a trap: most
/// laws ask no component for a credential, but a component of the world
/// carries the interface whole. The mint of [`Kind::Spent`] alone answers;
/// `http` is that kind's, as [`http_request`] gives it. Nothing where the
/// world does not name it.
fn credential_exports(
    resolve: &Resolve,
    sizes: &SizeAlign,
    world: WorldId,
    http: Option<(usize, usize, &str)>,
) -> String {
    let mut funcs = String::new();
    for item in resolve.worlds[world].exports.values() {
        let WorldItem::Interface { id, .. } = item else {
            continue;
        };
        if resolve.interfaces[*id].name.as_deref() != Some("credential") {
            continue;
        }
        let name = resolve.id_of(*id).expect("the credential's name");
        for f in resolve.interfaces[*id].functions.values() {
            let sig = resolve.wasm_signature(AbiVariant::GuestExport, f);
            assert_eq!(
                (sig.params.as_slice(), sig.results.as_slice()),
                (&[][..], &[WasmType::Pointer][..]),
                "{} takes nothing and answers by one address",
                f.name
            );
            if let Some(http) = http.filter(|_| f.name == "mint") {
                let body = spent_mint(resolve, sizes, f, http);
                writeln!(
                    funcs,
                    "(func (export \"{name}#mint\") (result i32)\n{body})"
                )
                .unwrap();
                continue;
            }
            writeln!(
                funcs,
                "(func (export \"{name}#{}\") (result i32) unreachable)",
                f.name
            )
            .unwrap();
        }
    }
    funcs
}

/// The mint of [`Kind::Spent`]: it asks its row, then answers the error
/// `spent` until [`SPENT_UNTIL`], the pool the first of its cases.
fn spent_mint(
    resolve: &Resolve,
    sizes: &SizeAlign,
    f: &wit_parser::Function,
    (params, anssize, path): (usize, usize, &str),
) -> String {
    let ty = f.result.as_ref().expect("an answer");
    let size = sizes.size(ty).size_wasm32();
    let Type::Id(id) = ty else {
        panic!("a result");
    };
    let TypeDefKind::Result(r) = &resolve.types[*id].kind else {
        panic!("a result");
    };
    let err = r.err.expect("an err");
    let word = sizes
        .payload_offset(wit_parser::Int::U8, [r.ok.as_ref(), Some(&err)])
        .size_wasm32();
    let (spent, cases) = case(resolve, &err, "spent");
    let of = sizes
        .payload_offset(wit_parser::Int::U8, cases.iter().map(Option::as_ref))
        .size_wasm32();
    let (until, _) = field(
        resolve,
        sizes,
        &cases[spent].expect("spent names its end"),
        "until",
    );
    let (stores, args) = rest_args(params, "GET", path, &[]);
    format!(
        "\x20 (local $a i32) (local $r i32)\n\
         {stores}\
         \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
         \x20 (call $http {args})\n\
         \x20 (local.set $r (call $alloc (i32.const {size})))\n\
         \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
         \x20 (i32.store8 (local.get $r) (i32.const 1))\n\
         \x20 (i32.store8 offset={word} (local.get $r) (i32.const {spent}))\n\
         \x20 (i64.store offset={} (local.get $r) (i64.const {SPENT_UNTIL}))\n\
         \x20 (local.get $r)",
        word + of + until
    )
}

/// The core module of the fixture: one export per function the site
/// interface holds, its types the world's own, and a bump allocator for
/// the answers. `realms` and the site's plain answers are zeroed memory,
/// which reads as the empty list or string; the resource makers answer an
/// own handle; `untold` answers the empty list, but of the plain kind; the
/// exports of the law's subject run as `kind` asks; every other method
/// traps.
fn module(resolve: &Resolve, world: WorldId, kind: &Kind) -> String {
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
    let mut data = String::new();
    // The asking kind calls the host's `http` once before it runs on.
    let http = matches!(
        kind,
        Kind::Ask
            | Kind::Sink
            | Kind::Pages
            | Kind::Persisted(_)
            | Kind::Graphql(_)
            | Kind::Rest { .. }
            | Kind::Spent(_)
    )
    .then(|| http_request(resolve, &sizes))
    .map(|(name, params, anssize)| {
        let flat = vec!["i32"; params].join(" ");
        writeln!(
            imports,
            "(import \"{name}\" \"request\"\n\
             \x20 (func $http (param {flat})))"
        )
        .unwrap();
        let asked = match kind {
            Kind::Persisted(op) => wat_quote(&format!("apiPOST{PERSISTED}{}", persisted_body(op))),
            Kind::Graphql(op) => wat_quote(&format!("apiPOST{GRAPHQL}{}", persisted_body(op))),
            Kind::Rest { method, path, args } => {
                let args: String = args.iter().map(|(k, v)| format!("{k}{v}")).collect();
                wat_quote(&format!("api{method}{path}{args}"))
            }
            Kind::Spent(path) => wat_quote(&format!("apiGET{path}")),
            _ => {
                let (origin, method, path) = ASKED;
                format!("\"{origin}{method}{path}\"")
            }
        };
        writeln!(data, "(data (i32.const {ASKED_AT}) {asked})").unwrap();
        (params, anssize)
    });
    if matches!(kind, Kind::LeftBoard) {
        writeln!(
            data,
            "(data (i32.const {DATA}) {})",
            wat_quote(&format!("7{LEFT_LINK}"))
        )
        .unwrap();
    }
    for (_, resource) in iface.types.iter() {
        let name = resolve.types[*resource].name.clone().expect("a named type");
        if !matches!(resolve.types[*resource].kind, TypeDefKind::Resource) {
            continue;
        }
        if name == "tickets" && matches!(kind, Kind::Freed) {
            // The digit `count` answers, one more for each handle freed.
            writeln!(
                funcs,
                "(func (export \"{site_name}#[dtor]{name}\") (param i32)\n\
                 \x20 (i32.store8 (i32.const {DATA})\n\
                 \x20   (i32.add (i32.load8_u (i32.const {DATA})) (i32.const 1))))"
            )
            .unwrap();
        } else if name == "tickets" && matches!(kind, Kind::LoopIn("dtor")) {
            writeln!(
                funcs,
                "(func (export \"{site_name}#[dtor]{name}\") (param i32) (loop $l (br $l)))"
            )
            .unwrap();
        } else {
            writeln!(
                funcs,
                "(func (export \"{site_name}#[dtor]{name}\") (param i32))"
            )
            .unwrap();
        }
        writeln!(
            imports,
            "(import \"[export]{site_name}\" \"[resource-new]{name}\"\n\
             \x20 (func $new_{name} (param i32) (result i32)))"
        )
        .unwrap();
    }
    let mut named = false;
    for (_, f) in iface.functions.iter() {
        let export = resolve.wasm_signature(AbiVariant::GuestExport, f);
        let params: Vec<&str> = export.params.iter().map(|t| wasm_type(*t)).collect();
        let params = params.join(" ");
        if f.name == "configure-instance" {
            named = true;
            assert_eq!(
                params, "i32 i32 i32 i32",
                "the words of one repository cross as two texts"
            );
            if matches!(kind, Kind::Names) {
                writeln!(funcs, "{}", naming_export(site_name, &params)).unwrap();
            } else {
                // The export of a copy that carries it but reads it no
                // further: named or not, it answers the same.
                writeln!(
                    funcs,
                    "(func (export \"{site_name}#configure-instance\") (param {params}))"
                )
                .unwrap();
            }
            continue;
        }
        if f.name == "mark-name" && matches!(kind, Kind::Names) {
            // The readback of the naming kind: the answer is the recorded
            // log itself, its bytes and their count from the module's
            // own memory, which the law reads as the site's word. The
            // mark's flat case words pass through unread; a lone text
            // answer crosses as one pointer to the pair of its pointer
            // and length, as the site's own plain answers do.
            assert_eq!(export.results.len(), 1, "a lone text crosses as its place");
            let pair = NAMING_COUNT + 8;
            writeln!(
                funcs,
                "(func (export \"{site_name}#mark-name\") (param {params}) (result i32)\n\
                 \x20 (i32.store (i32.const {pair}) (i32.const {NAMING_LOG}))\n\
                 \x20 (i32.store offset=4 (i32.const {pair}) (i32.load (i32.const {NAMING_COUNT})))\n\
                 \x20 (i32.const {pair}))"
            )
            .unwrap();
            continue;
        }
        let makes_a_handle = matches!(
            f.kind,
            FunctionKind::Static(_) | FunctionKind::Constructor(_)
        );
        let is_method = f.name.starts_with("[method]") || f.name.starts_with("[constructor]");
        let left = matches!(kind, Kind::LeftBoard)
            .then(|| left_board(resolve, &sizes, f))
            .flatten();
        if let Some(body) = left {
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n{body})",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "realms" && matches!(kind, Kind::Boot) {
            // The making asks the realms once: looping there holds the
            // making until its own bound cuts it.
            writeln!(
                funcs,
                "(func (export \"{site_name}#realms\") (result i32) (loop $l (br $l)) unreachable)"
            )
            .unwrap();
            continue;
        }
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
        if f.name.ends_with(".untold") && !matches!(kind, Kind::Plain) {
            // The handles of these laws are the factory's own, which tell
            // all: the empty list. The host asks it before a handle's first
            // read. The plain kind reads nothing, and keeps the trap.
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const 8)))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const 8))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        let loop_export = match kind {
            Kind::LoopIn("open") => f.name == "[static]tickets.open",
            Kind::LoopIn("mark-name") => f.name == "mark-name",
            Kind::LoopIn("propose") => f.name == "[method]code-host-writes.propose",
            Kind::LoopIn("board-open") => f.name == "[static]board.open",
            Kind::LoopIn("cite") => f.name == "[method]tickets.cite",
            Kind::GrowBoard => f.name == "[static]board.open",
            Kind::Ask => f.name == "[method]tickets.what-is",
            Kind::Loop => f.name == "[method]tickets.list",
            _ => false,
        };
        if loop_export {
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) \
                 (loop $l (br $l)) unreachable)",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]code-host.remote" {
            // The remote answers its text alone: the ok tag and a string
            // the module's own data holds.
            let Some(text) = (match kind {
                Kind::Remote(text) => Some(*text),
                _ => None,
            }) else {
                writeln!(
                    funcs,
                    "(func (export \"{site_name}#{}\") (param {params}) (result i32) unreachable)",
                    f.name,
                )
                .unwrap();
                continue;
            };
            let (size, at, len_at) =
                string_result(resolve, &sizes, f.result.as_ref().expect("an answer"));
            writeln!(data, "(data (i32.const {DATA}) {})", wat_quote(text)).unwrap();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (i32.store offset={at} (local.get $r) (i32.const {DATA}))\n\
                 \x20 (i32.store offset={len_at} (local.get $r) (i32.const {}))\n\
                 \x20 (local.get $r))",
                f.name,
                text.len(),
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.list" && matches!(kind, Kind::Grow | Kind::GrowBoard) {
            // Two growths no memory of its own could refuse: the first
            // takes its memory just under the bound, the second a second
            // memory past what the bound leaves for both. Refused, it
            // traps where it asked; given leave, it answers the empty.
            let size = sizes
                .size(f.result.as_ref().expect("an answer"))
                .size_wasm32();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (drop (memory.grow (i32.const 640)))\n\
                 \x20 (if (i32.eq (memory.grow $m2 (i32.const 640)) (i32.const -1))\n\
                 \x20   (then unreachable))\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.list" && matches!(kind, Kind::Ask) {
            // The asking export: it asks the host's `http` one request,
            // and runs on past the deadline of its own call after the
            // answer came back.
            let Some((http_params, anssize)) = &http else {
                unreachable!("the asking kind asks")
            };
            let args = asked_args(*http_params);
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $a i32)\n\
                 \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                 \x20 (call $http {args})\n\
                 \x20 (loop $l (br $l))\n\
                 \x20 unreachable)",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.list" && matches!(kind, Kind::Pages) {
            // The paging export: one request after another, the answer
            // of each written over the last, and no end of its own.
            let Some((http_params, anssize)) = &http else {
                unreachable!("the paging kind asks")
            };
            let args = asked_args(*http_params);
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $a i32)\n\
                 \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                 \x20 (loop $l (call $http {args}) (br $l))\n\
                 \x20 unreachable)",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.count" && matches!(kind, Kind::Ask) {
            // The asking export that is in time: it asks the host's
            // `http` one request, and answers the count `0` as it is
            // told, the digit held in the module's own data.
            let Some((http_params, anssize)) = &http else {
                unreachable!("the asking kind asks")
            };
            let (size, at, len_at) =
                string_result(resolve, &sizes, f.result.as_ref().expect("an answer"));
            writeln!(data, "(data (i32.const {DATA}) \"0\")").unwrap();
            let args = asked_args(*http_params);
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32)\n\
                 \x20 (local $a i32) (local $r i32)\n\
                 \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                 \x20 (call $http {args})\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (i32.store offset={at} (local.get $r) (i32.const {DATA}))\n\
                 \x20 (i32.store offset={len_at} (local.get $r) (i32.const 1))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.count" && matches!(kind, Kind::Freed) {
            // The count of handles the destructor freed, the digit held
            // in the module's own data from `0`.
            let (size, at, len_at) =
                string_result(resolve, &sizes, f.result.as_ref().expect("an answer"));
            writeln!(data, "(data (i32.const {DATA}) \"0\")").unwrap();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (i32.store offset={at} (local.get $r) (i32.const {DATA}))\n\
                 \x20 (i32.store offset={len_at} (local.get $r) (i32.const 1))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        if f.name == "[method]tickets.cite" && matches!(kind, Kind::Plain) {
            // The plain component's own word: the cite answers the
            // marker, a lone text crossing as the place of its pointer
            // and length, as the site's plain answers do.
            assert_eq!(export.results.len(), 1, "a lone text crosses as its place");
            writeln!(data, "(data (i32.const {DATA}) \"{PLAIN_ANSWER}\")").unwrap();
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32)\n\
                 \x20 (local.set $r (call $alloc (i32.const 8)))\n\
                 \x20 (i32.store (local.get $r) (i32.const {DATA}))\n\
                 \x20 (i32.store offset=4 (local.get $r) (i32.const {}))\n\
                 \x20 (local.get $r))",
                f.name,
                PLAIN_ANSWER.len(),
            )
            .unwrap();
            continue;
        }
        let persisted = match (kind, f.name.as_str()) {
            (Kind::Persisted(op), "[method]tickets.what-is" | "[method]tickets.count") => {
                Some((*op, PERSISTED))
            }
            (Kind::Graphql(op), name) if name.starts_with("[method]") && f.result.is_some() => {
                Some((*op, GRAPHQL))
            }
            _ => None,
        };
        if let Some((op, path)) = persisted {
            // The persisted export: it asks the host's `http` the one
            // request of the operation, then answers zeroed memory.
            let Some((http_params, anssize)) = &http else {
                unreachable!("the persisted kind asks")
            };
            let size = sizes
                .size(f.result.as_ref().expect("an answer"))
                .size_wasm32();
            let args = persisted_args(*http_params, path, persisted_body(op).len());
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32)\n\
                 \x20 (local $a i32) (local $r i32)\n\
                 \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                 \x20 (call $http {args})\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        if let (Kind::Rest { method, path, args }, Some(answer)) = (kind, &f.result) {
            if f.name.starts_with("[method]") {
                // The rest export: it asks the host's `http` the one
                // request, then answers zeroed memory.
                let Some((http_params, anssize)) = &http else {
                    unreachable!("the rest kind asks")
                };
                let size = sizes.size(answer).size_wasm32();
                let (stores, args) = rest_args(*http_params, method, path, args);
                writeln!(
                    funcs,
                    "(func (export \"{site_name}#{}\") (param {params}) (result i32)\n\
                     \x20 (local $a i32) (local $r i32)\n\
                     {stores}\
                     \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                     \x20 (call $http {args})\n\
                     \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                     \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                     \x20 (local.get $r))",
                    f.name,
                )
                .unwrap();
                continue;
            }
        }
        if matches!(kind, Kind::Sink)
            && [
                "[method]blueprints.fetch",
                "[method]code-host.download",
                "[method]code-host.archive",
            ]
            .contains(&f.name.as_str())
        {
            // The sink's request: it asks the host's `http` one request of
            // its own, then answers the ok tag and an outbound of empty
            // strings and lists and no body, zeroed memory. The three
            // roads that stream a file fetch the same shape (tehas-app/
            // tehas-factory#5588).
            let Some((http_params, anssize)) = &http else {
                unreachable!("the sink kind asks")
            };
            let size = sizes
                .size(f.result.as_ref().expect("an answer"))
                .size_wasm32();
            let args = asked_args(*http_params);
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32)\n\
                 \x20 (local $a i32) (local $r i32)\n\
                 \x20 (local.set $a (call $alloc (i32.const {anssize})))\n\
                 \x20 (call $http {args})\n\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (local.get $r))",
                f.name,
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
            // The naming kind records the opening of the first handle too,
            // its `O;` joining the log after the naming's words.
            let names = matches!(kind, Kind::Names) && f.name == "[static]tickets.open";
            let (locals, record) = if names {
                (
                    " (local $c i32)",
                    format!(
                        "\x20 (local.set $c (i32.load (i32.const {NAMING_COUNT})))\n\
                         \x20 (i32.store8 (i32.add (i32.const {NAMING_LOG}) (local.get $c)) (i32.const 79))\n\
                         \x20 (i32.store8 (i32.add (i32.const {NAMING_LOG}) (i32.add (local.get $c) (i32.const 1))) (i32.const 59))\n\
                         \x20 (i32.store (i32.const {NAMING_COUNT}) (i32.add (local.get $c) (i32.const 2)))\n"
                    ),
                )
            } else {
                ("", String::new())
            };
            writeln!(
                funcs,
                "(func (export \"{site_name}#{}\") (param {params}) (result i32) (local $r i32){locals}\n\
                 {record}\
                 \x20 (local.set $r (call $alloc (i32.const {size})))\n\
                 \x20 (memory.fill (local.get $r) (i32.const 0) (i32.const {size}))\n\
                 \x20 (i32.store offset={offset} (local.get $r) (call $new_{resource} (i32.const 1)))\n\
                 \x20 (local.get $r))",
                f.name,
            )
            .unwrap();
            continue;
        }
        // Every other method traps.
        writeln!(
            funcs,
            "(func (export \"{site_name}#{}\") (param {params}) (result i32) unreachable)",
            f.name,
        )
        .unwrap();
    }
    if matches!(kind, Kind::Names) && !named {
        // A world that does not name the export yet: the copy of the
        // naming kind built from it still carries the recording export,
        // which a host may name through or not, and an extra export is
        // the one thing a component may always carry.
        writeln!(funcs, "{}", naming_export(site_name, "i32 i32 i32 i32")).unwrap();
    }
    let spent = match (kind, http) {
        (Kind::Spent(path), Some((params, anssize))) => Some((params, anssize, path.as_str())),
        _ => None,
    };
    funcs.push_str(&credential_exports(resolve, &sizes, world, spent));
    format!(
        "(module\n\
         {imports}\n\
         (memory (export \"memory\") 2)\n\
         (memory $m2 2)\n\
         {data}\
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
pub fn component(kind: Kind) -> Vec<u8> {
    let mut resolve = Resolve::new();
    let (package, _) = resolve
        .push_dir(dir("../../api/adapter"))
        .expect("api/adapter resolves");
    let world: WorldId = resolve
        .select_world(&[package], Some("adapter"))
        .expect("the adapter world");
    encode(&resolve, world, kind)
}

/// The bytes of the fixture component of `kind` as built before the site
/// gained the naming: the world's WIT read with the naming's words taken
/// out of `adapter.wit`, so the component's own type carries no such
/// export and its module asks for none. Where the WIT does not hold the
/// naming's words yet, this is [`component`] whole.
pub fn component_built_before(kind: Kind) -> Vec<u8> {
    let old = temp();
    for file in [
        "adapter.wit",
        "blobs.wit",
        "credential.wit",
        "http.wit",
        "log.wit",
    ] {
        let text = fs::read_to_string(dir("../../api/adapter").join(file))
            .unwrap_or_else(|why| panic!("{file} does not read: {why}"));
        let text = match file {
            "adapter.wit" => unname(&text),
            _ => text,
        };
        fs::write(old.join(file), text).expect("the unnamed wit is written");
    }
    let mut resolve = Resolve::new();
    let (package, _) = resolve.push_dir(&old.0).expect("the unnamed wit resolves");
    // The strip worked: the world taken for the build names no naming,
    // neither the site's function nor the outcome's record. Were the
    // wit's words ever to part from the constants above without this
    // law noticing, the build would still be a build of the naming, and
    // the law below would pass on a copy that never lacked the export.
    for (_, iface) in resolve.interfaces.iter() {
        assert!(
            !iface
                .functions
                .iter()
                .any(|(_, f)| f.name == "configure-instance"),
            "the stripped world still names the site its words"
        );
        assert!(
            !iface
                .types
                .iter()
                .any(|(_, t)| resolve.types[*t].name.as_deref() == Some("instance-words")),
            "the stripped world still carries the words of an instance"
        );
    }
    let world: WorldId = resolve
        .select_world(&[package], Some("adapter"))
        .expect("the adapter world");
    encode(&resolve, world, kind)
}

/// The naming's words, whole, taken out of `adapter.wit`'s text. Each
/// stands once where the WIT names it and nowhere where it does not yet,
/// so the same read gives the world as built before the naming whether
/// or not the WIT has joined it.
fn unname(text: &str) -> String {
    let mut text = text.to_string();
    for piece in [NAMING_RECORD, NAMING_FUNC, NAMING_USE] {
        assert!(
            text.matches(piece).count() <= 1,
            "the naming's words stand more than once, or in a shape no law here reads"
        );
        text = text.replace(piece, "");
    }
    text
}

/// The bytes of the fixture that is not the GitHub adapter's: the same
/// world's WIT as [`component`], the [`Kind::Plain`] answers whose cite
/// names [`PLAIN_ANSWER`], and the component carrying [`PLAIN_NAME`] in
/// a custom section of its own. No word of the GitHub adapter's names
/// stands in its bytes, and the laws of the neutral host load it.
pub fn plain() -> Vec<u8> {
    let mut resolve = Resolve::new();
    let (package, _) = resolve
        .push_dir(dir("../../api/adapter"))
        .expect("api/adapter resolves");
    let world: WorldId = resolve
        .select_world(&[package], Some("adapter"))
        .expect("the adapter world");
    encode_named(&resolve, world, Kind::Plain, PLAIN_NAME)
}

/// As [`encode`], with the component carrying `name` in a custom section
/// of its own: the section holds the name it gives the component by.
fn encode_named(resolve: &Resolve, world: WorldId, kind: Kind, name: &str) -> Vec<u8> {
    let mut bytes = encode(resolve, world, kind);
    // A component's custom section: its id, its length, the name of the
    // section, and what it holds.
    let mut section = leb(u32::try_from(name.len()).expect("a short name"));
    section.extend_from_slice(name.as_bytes());
    section.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes.extend(leb(u32::try_from(section.len()).expect("a short section")));
    bytes.extend(section);
    bytes
}

/// The number as unsigned LEB128, the wasm way of counting a section.
fn leb(mut n: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

/// The core module of `kind` wrapped into a component of `world`, as a
/// component's own build does.
fn encode(resolve: &Resolve, world: WorldId, kind: Kind) -> Vec<u8> {
    let wat = module(resolve, world, &kind);
    let mut core = wat::parse_str(&wat).unwrap_or_else(|e| panic!("{e}\n{wat}"));
    wit_component::embed_component_metadata(
        &mut core,
        resolve,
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

// The shim's own surface: laws whose subject is the shim, not the served
// socket, run a component over `Adapter` directly, on an engine with the
// host's epoch ticker. The wire is not their subject, and the caller's
// quiet limit (five seconds, `caller::QUIET`) is not the bound they test.

/// What a direct pass's data was told, in order: each arm of the call
/// now entering, and each request it was asked, with the end and the
/// count of requests made since the arm as the request found them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Armed(At),
    Asked { end: Option<At>, made: bool },
}

/// The store's data of a direct pass: the files of a given call, the
/// store's limits, and a gate that lets no request out. It counts each
/// request it is asked as made, from the last arm on, as the host's gate
/// counts one that left.
pub struct ShimData {
    pub files: Files,
    pub limits: StoreLimits,
    /// The time the call in flight was armed to end by.
    pub end: Option<At>,
    /// The same end, shared, so a law reads it while the pass holds the
    /// store.
    pub armed: Arc<Mutex<Option<At>>>,
    /// Whether a request was asked since the last arm.
    pub made: bool,
    /// Every arm and request, shared as `armed` is.
    pub seen: Arc<Mutex<Vec<Seen>>>,
    /// What the shim named as each entry armed, shared as `armed` is.
    pub named: Arc<Mutex<Vec<Named>>>,
    /// The mark of the handle each entry entered on, one record per arm
    /// of an entry, in order (`Given::stranger`, the one place the mark
    /// reaches the data: tehas-app/tehas-factory#5588).
    pub marks: Arc<Mutex<Vec<bool>>>,
}

/// What the shim names as an entry arms: the port method, by its name in
/// the route table, and the call's typed values by name (`Given::bounded`).
pub type Entered<'a> = Option<(&'a str, &'a dyn Fn(&str) -> Option<Vec<String>>)>;

/// What the shim named at an entry: the port method, and the values of
/// its argument `number`; None for an entry of no port method.
pub type Named = Option<(String, Option<Vec<String>>)>;

impl ShimData {
    pub fn new() -> Self {
        ShimData {
            files: Files::default(),
            limits: StoreLimitsBuilder::new().build(),
            end: None,
            armed: Arc::new(Mutex::new(None)),
            made: false,
            seen: Arc::new(Mutex::new(Vec::new())),
            named: Arc::new(Mutex::new(Vec::new())),
            marks: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl Default for ShimData {
    fn default() -> Self {
        Self::new()
    }
}

impl wh::Host for ShimData {
    /// These laws send no request: one asked is recorded and answered
    /// unreachable, unsent.
    fn request(&mut self, _req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        self.seen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(Seen::Asked {
                end: self.end,
                made: self.made,
            });
        self.made = true;
        Err(wh::Error::Unavailable(w::Sent::No))
    }
}

/// A sink asked of this data reads its answer whole, as the host's fake
/// answers do: these laws send no request.
impl tehas_adapter_api::shim::Sinks for ShimData {}

impl wb::Host for ShimData {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.files, file, at, len)
    }
}

impl wl::Host for ShimData {
    fn log(&mut self, _line: String) {}
}

impl Given for ShimData {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn bounded(&mut self, end: At, call: Entered<'_>) {
        self.named
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(call.map(|(method, values)| (method.to_string(), values("number"))));
        self.end = Some(end);
        self.made = false;
        *self.armed.lock().unwrap_or_else(|p| p.into_inner()) = Some(end);
        self.seen
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(Seen::Armed(end));
    }

    fn stranger(&mut self, bare: bool) {
        self.marks
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(bare);
    }

    fn made_request(&self) -> bool {
        self.made
    }

    fn ends_by(&self) -> Option<At> {
        self.end
    }
}

impl AsMut<dyn ResourceLimiter> for ShimData {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        &mut self.limits
    }
}

/// The engine (with the host's ticker on it), the component of `kind`,
/// the linker of the world's imports, and the store of `data`: a law
/// whose subject is the making of the pass calls `Adapter::new` itself.
pub fn rig<T>(data: T, kind: Kind) -> (Engine, Component, Linker<T>, Store<T>)
where
    T: AsMut<dyn ResourceLimiter> + wh::Host + wb::Host + wl::Host + Given + Send + 'static,
{
    let mut config = wasmtime::Config::new();
    config.wasm_component_model(true);
    config.epoch_interruption(true);
    let engine = Engine::new(&config).expect("the engine starts");
    let tick = engine.clone();
    std::thread::spawn(move || loop {
        tick.increment_epoch();
        std::thread::sleep(tehas_adapter_api::shim::TICK);
    });
    let component = Component::new(&engine, component(kind)).expect("the fixture compiles");
    let mut linker = Linker::new(&engine);
    wh::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("the gate links");
    wb::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("the blobs link");
    wl::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("the log links");
    let store = Store::new(&engine, data);
    (engine, component, linker, store)
}

/// The pass of `kind` over the shim, on `data`.
pub fn shim<T>(data: T, kind: Kind) -> (Engine, Adapter<T>)
where
    T: AsMut<dyn ResourceLimiter> + wh::Host + wb::Host + wl::Host + Given + Send + 'static,
{
    let (engine, component, linker, store) = rig(data, kind);
    let adapter = Adapter::new(
        store,
        &component,
        &linker,
        Arc::new(p::SameItem),
        None,
        Arc::new(None),
    )
    .expect("it instantiates");
    (engine, adapter)
}
